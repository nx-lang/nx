## Context

The reactive template runtime is specified by `reactive-runtime` and implemented in Rust
(`crates/nx-ir-runtime/src/session/`, about 18,100 lines on top of the shared evaluator). The
TypeScript runtime (`runtime/typescript/src/index.ts`, 7,773 lines) evaluates values, runs the
whole-value component lifecycle, keeps derived results within one call (#78), validates and skips
`keys-v1` and `record-keys-v1`, and skips the templates section without validating it.

The plan (doc: https://claude.ai/artifact/2SxinYGvVNmgLWteDi59Bd) builds the session in TypeScript
in stages that mirror the Rust change's:

| Stage | Change | Content |
| --- | --- | --- |
| 1 | `add-typescript-render-once` (this) | templates reader, instantiation, fragments, scopes, place-scoped environment, keys, components in place, sinks, hole bodies, fuel, guards, meter, `renderOnce`, first batch |
| 2 | `add-typescript-session` | cells, revisions, blocks that update, reconciliation, handlers, dispatch, flush, string frees, kept results, rollback, stress run against Rust |
| 3 | `add-typescript-hot-reload` | `reload` with the per-component state rule |
| 4 | `move-previewer-to-session` | the enhanced previewer on the TS session |
| 5 | codegen holes | generated JavaScript supplies hole bodies |

What pins the behavior is already in the repository and names no runtime: the render-once records
(`specs/value-stream/render-once/<program>.json`, fuel and meter report for every entrypoint and
lifecycle start) and the session scripts (`specs/value-stream/runtime/<program>/`, whose `start`
records the first batch's bytes, the mirror value, the fuel, the live nodes and the meter report).

## Goals / Non-Goals

**Goals:**

- `renderOnce` returns what Rust's `render_once` returns, for every corpus entrypoint.
- The first batch is byte-identical to a Rust session's `start` for every session script.
- Fuel and meter reports are equal, event for event, so the two runtimes stop at the same place.
- The engine's structure is the one stage 2 extends: nothing built here is thrown away when cells,
  flush and dispatch arrive.
- Hole bodies are pluggable from the first line, so codegen needs no engine change.

**Non-Goals:**

- Anything that runs after the first build (stage 2).
- A public `Session` API. The first batch is reachable through the encoder sink in tests and in an
  internal export; the public session API arrives in stage 2, shaped like `@nx-lang/sdk-wasm`'s
  `NxSession` so hosts can move between the two.
- Changing the value-evaluation APIs, the whole-value lifecycle or their operation counts.
- Speed beyond "no slower than the value evaluator on the same program". Tuning is later.

## Decisions

### D1. Split `index.ts` first, as a pure move

One commit moves code into modules (`image.ts` reader, `link.ts`, `evaluate.ts`, `environment.ts`,
`host.ts` boundary values and input measure, `lifecycle.ts`, `limits.ts`, `color.ts` and `math.ts`
as now) with `index.ts` re-exporting the same names. No behavior or name changes, so the diff can be
reviewed as a move. The engine then lives beside them in `session/`, file for file with Rust's
(`model.ts`, `place.ts`, `engine.ts`, `encode.ts`, `meter.ts`, `options.ts`), so a reader can hold
the two side by side and stage 2 adds `live.ts`, `flush.ts`, `dispatch.ts` and the rest.

*Alternative:* add the engine to `index.ts`. Rejected: the file is already past what one reader
holds, and the session would roughly triple it.

### D2. The templates reader ports Rust's checks, and linking ports the link checks

`NxIrImage` validates the templates section when it validates the other sections, before answering
anything, with every check of `ir-templates` ("A reader validates the templates section"), and fails
with `nx-ir-templates`. The section's tables are read in place through the image's `Uint32Array`
views, as the other tables are, so nothing is decoded up front. Linking runs the shared resolver's
checks and fails with `nx-ir-templates-link`, as `Program::link` does. An image with no templates
section links and evaluates as today; `renderOnce` refuses it with `nx-ir-templates`, naming the
module.

A refusal is a behavior change for a host that held a damaged image the compiler never writes; it
closes the gap `ir-templates` accepted until this phase. The refused-image fixtures the Rust reader
tests run through both readers.

### D3. One engine, with the live tree built even when nothing is kept

As in Rust, `renderOnce` builds the live tree (template instances, scopes, component instances,
provide scopes, in arrays addressed by index), writes it to the sink, and drops it. Building the tree
is what makes the live-node count, the instance depth and the batch cells exact, and it is the same
code `start` runs in stage 2. Records of what each hole read are not kept (tracking off); kept
derived results follow the within-call rule and are dropped when the call returns, so the meter
counts equal a session's `start`.

The engine's internal value form is the TypeScript runtime's canonical value, so the evaluator's
results need no conversion. Fields of stream nodes are addressed by the index their stream type
gives (`reactive-runtime`, "The reactive path addresses fields by index"): no name lookup on the
path from a hole to the sink.

### D4. Output goes to a sink

```ts
interface NxSink {
  instance(node: number, template: TemplateRef, fields: FieldWrites): void;
  set(node: number, field: number, value: NxCanonicalValue | NodeRef): void;
  // stage 2 adds list ops, replace, free and the realized-item ops
  end(): void;
}
```

The encoder sink writes the value-stream batch through `@nx-lang/value-stream`'s writer, which is
already byte-identical to Rust for dispatch batches and is extended to producer batches; the value
sink builds the rendered value and backs `renderOnce`. `@nx-lang/ir-runtime` gains its first runtime
dependency, `@nx-lang/value-stream`, which itself has none. A host that renders in-process
(a DOM sink, a React adapter over a mirror) never pays for bytes.

*Alternative:* copy the encoder into `ir-runtime`. Rejected: two TypeScript encoders of one format
would be a third thing to keep in step.

*Alternative:* encode always and decode on the host. Rejected for in-process hosts: it costs an
encode and a decode per op for nothing. Bytes stay the contract across a boundary and in parity
tests.

### D5. Hole bodies behind one interface

Every computation the engine runs (a hole, a block's condition or items, a leaf, an override's
value, a derived value) is run through `HoleBodies.run(site, context)`. The context is how a body
reads: `context.prop(index)`, `context.state(index)`, `context.env(id)`, `context.argument(index)`,
`context.local(...)`, and how it charges what the engine counts (calls and iterations). In this
change the only implementation wraps the TypeScript IR evaluator: `run` evaluates the site's node
with the context as its scope. Tracking is off, so the context only reads; stage 2 records reads
through the same calls.

Generated JavaScript (stage 5) implements the same interface with one function per site. That is
the whole of what codegen has to provide, and why this boundary is fixed now rather than later.

### D6. Fuel and the meter without build-time specialization

JavaScript has no build-time specialization, so the engine always counts fuel (one subtraction and
one comparison per event, as Rust's guard meter) and reports to a meter only when the options carry
one: `meter?: NxMeterReport`, filled when the call ends, whether it returns or throws, as `usage` is.
The report's form is the corpus form, so the runner compares it with the recorded JSON directly.
Wall-clock time is not reported.

`maxFuel` (10,000,000), `maxInstanceDepth` (500), `maxLiveNodes` (1,000,000), `maxBatchCells`
(16,777,216), `maxCallDepth`, the fixed expression-nesting bound and `maxInputSize` apply with
Rust's defaults and names. A value that is not a non-negative safe integer is `nx-ir-options`.
`maxOperations` does not apply: a render takes fuel, not an operation budget, as in Rust.

### D7. No stack budget in TypeScript

Rust's `maxStackBytes` measures native stack use. JavaScript cannot measure its stack. The TypeScript
engine has no such option; an exhausted stack is the engine limit the runtime already reports
(`nx-ir-resource-limit` naming `engine`). Corpus records whose Rust result names `maxStackBytes` are
expected to fail in TypeScript with either `maxInstanceDepth`, `maxFuel` or `engine`, and the runner
checks only that the call fails with `nx-ir-resource-limit` and returns no value. No corpus entrypoint
reaches it today.

### D8. Conformance runner

`runtime/typescript/test/render-once.test.mjs`:

- for every `specs/value-stream/render-once/<program>.json` entry, prepares the program from
  `specs/ir-conformance/<program>/expected/*.nxir`, calls `renderOnce` with a meter, and compares
  fuel and the report;
- for every session script, runs the script's start through the encoder sink and compares the
  bytes with the head of the `.nxcs` file up to the first batch's end, and the value a `HostMirror`
  reads, the fuel, the live nodes and the meter with `expected.json`'s `start`;
- for every corpus entrypoint, compares `renderOnce`'s value with ordinary evaluation where the
  build model applies (`reactive-runtime`, "The session is validated against ordinary
  evaluation").

A difference names the program, the entrypoint and the first differing byte or site. It runs in the
package's `test` script and so in CI.

### D9. Process: TypeScript leads, Rust follows in the same change

For this and every later stage: a behavior change is specified once, the corpus records are
regenerated by the Rust runner as today, and both runtimes must pass before a change is archived.
When the TypeScript side finds that Rust is wrong, the fix and a new corpus entry land in the same
change. Stage 1 adds no behavior, so it expects no Rust change.

## Risks / Trade-offs

- **Byte parity is strict.** Op order, node-id runs and string-table order must match exactly.
  → The rules are procedural in `value-stream` and `reactive-runtime`, the goldens pin them, and the
  runner reports the first differing byte.
- **Two engines to keep in step from now on.** → One spec, runtime-neutral scripts, and the rule in
  D9. Stage 2 adds a seeded differential stress run against the Rust session.
- **The evaluator is reused through a new scope interface.** A mistake there changes values. → The
  corpus and emitted-IR tests run unchanged, and the build model compares every entrypoint.
- **Refusing malformed templates sections** could break a host holding a damaged image. → The
  compiler never writes one; the change log says so.
- **Package size** grows by an estimated 15–25 KB gzipped. → Measured in the tasks and recorded.

## Migration Plan

Nothing moves. `renderOnce` is new; every existing API behaves as before except the refusal in D2.

## Open Questions

1. Should the first batch be exposed publicly in this change (for example
   `renderOnce(..., { sink })`), or stay internal until the session API in stage 2? Recommended:
   internal, so the public sink interface is designed once with stage 2's ops.
2. `@nx-lang/value-stream` as a dependency (D4) or a writer copied into `ir-runtime`? Recommended:
   the dependency.
