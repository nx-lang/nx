## Why

ReachMe, the main product built on NX, runs the JavaScript runtime in three places: the browser
client, the Cloudflare conversation worker and the chat-link editor. All three stay on JavaScript.
The reactive template runtime (`reactive-runtime`) exists only in Rust, so a JavaScript host can
reach it only through the 2.15 MB-gzipped `@nx-lang/sdk-wasm` module, and `@nx-lang/ir-runtime`
still renders a component's whole body on every dispatch and returns whole values.

Bret's decision (2026-12-09): build the session in TypeScript first and iterate on it there, with
the enhanced previewer as its first host, applying what it teaches back to Rust, and with the
runtime-neutral conformance suite keeping the two engines in step. The TypeScript engine is also
the runtime generated JavaScript will run on later, so hole bodies sit behind an interface from the
start.

This change is stage 1 of that plan, the counterpart of the Rust change's stage A (*build*): the
TypeScript runtime reads the templates section and builds a root once, exactly as Rust's
`render_once` does: build the live tree, encode the first batch, and read the value back through a
mirror. It must match Rust on the value, the batch's bytes, the fuel and the meter report. It is a
spec for review; no code is written until the owner accepts it.

## What Changes

The change lands as two pull requests, each green on its own (design D10).

**Part A: reader**

- **Split `runtime/typescript/src/index.ts`** (7,773 lines) into modules, a pure move with the
  same exports.
- **The TypeScript runtime reads and validates the templates section** with every check of the
  Rust reader, refusing a malformed section with `nx-ir-templates`, and runs the shared
  construction resolver and the link checks, refusing with `nx-ir-templates-link`. The gap
  `ir-templates` accepted "until phase 4" closes. An image without the section still evaluates
  through the value-evaluation APIs.
- **Runtime-neutral refused images.** The Rust tests write the templates-section mutations they
  refuse today in memory as image files under `specs/ir-templates/refused/`, and both readers run
  them.

**Part B: build**

- **`renderOnce(program, root, arguments?, options?)`**, exported from a second entry,
  `@nx-lang/ir-runtime/session`: the TypeScript form of `Program::render_once`. It builds the live
  tree with the template engine (instantiation, fragments, scopes, components rendered in place,
  place-scoped environment, provide scopes, keys, handlers in the output, kept results for the
  call), encodes the first batch with the stream schema and the stream-template derivation, and
  returns the value a `HostMirror` reads back from it.
- **Ported from `nx-value-stream` and the session:** the stream schema, stream-template derivation,
  node-id allocator, the id and handler-token tables, and the encoder (through
  `@nx-lang/value-stream`'s writer).
- **Fuel, guards and the meter** with Rust's names and defaults: `maxFuel`, `maxInstanceDepth`,
  `maxComponentDepth`, `maxLiveNodes`, `maxBatchCells`, `maxCallDepth`, `maxRangeLength`,
  `maxInputSize`, and `usage.fuel`. Metering is specialized at build time: the `session` entry,
  which clients ship, charges fuel and has no meter code at all; `session/metered`, for tests and
  tooling, also fills an optional `meter` object with the meter report.
- **Conformance.** The render-once records gain the rendered value (written by the Rust runner).
  A Node runner checks `renderOnce` against every render-once record (value, fuel, meter) and the
  start of every session script (batch bytes, mirror value, fuel, live nodes, meter).
- **Hole bodies behind an internal interface**, supplied by the TypeScript IR evaluator; generated
  JavaScript supplies them in stage 5. The interface is not part of the public API yet.

Not in this change: anything after the first build (cells, revisions, blocks that update, dispatch,
flush, string frees, kept results across flushes: stage 2, `add-typescript-session`), hot reload
(stage 3), realized items, undo, moving the previewer (stage 4), codegen (stage 5), and a public
sink or session API. The value-evaluation APIs and the whole-value component lifecycle, with their
operation counts, stay as they are; ReachMe uses them.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `typescript-ir-runtime`: reads and validates the templates section; `renderOnce`; fuel, guards,
  the meter report and `usage.fuel`; the new limit names; the render-once conformance runner.
- `ir-templates`: both runtimes validate the section and run the link checks; refused images are
  files both readers run.
- `reactive-runtime`: evaluate once binds every runtime that implements it; the render-once records
  hold the rendered value; a number at an untyped position is written by its value.
- `value-stream`: the tag of a number at an untyped position depends on the number alone (open
  question 3, option (a)).
- `rust-ir-runtime`: the limits it shares with the TypeScript runtime now include the session's.

## Impact

- **Packages:** `@nx-lang/ir-runtime` (modules, the templates reader, a `session` entry with
  `renderOnce`), which takes `@nx-lang/value-stream` as a dependency of the `session` entry only.
- **Rust:** `crates/nx-codegen` tests write the refused images; the render-once corpus runner
  records each entry's value; any parity fix (D9). The session's value placement, its template statics
  and the reference producer write an integral float within ±2^53 at an untyped position as an int
  (open question 3, decided as (a)); nothing else changes unless parity finds a bug.
- **CI:** the Rust job that runs the cost differential over the committed TypeScript `dist` keeps
  working because the root entry imports nothing new; the `runtime-performance` job builds
  `@nx-lang/value-stream` first for the `renderOnce` workload, and `compare.mjs` supplies it (D4).
- **Size:** measured in the tasks, for the root entry and the `session` entry separately.
- **Tests:** `corpus.test.mjs`'s damaged-templates case changes from "skipped" to "refused or read
  as valid"; a render-once runner in `runtime/typescript/test`.
- **Docs:** `runtime/typescript/README.md`, `docs/nx-ir-format.md` (*TypeScript runtime* and the
  limit list), `specs/value-stream/README.md`, `specs/future.md`.
