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
TypeScript runtime reads the templates section and builds a root's output through the template
engine once. It matches the Rust runtime on the value, the first batch's bytes, the fuel and the
meter report for every corpus entrypoint and every session script's start. It is a spec for review;
no code is written until the owner accepts it.

## What Changes

- **Split `runtime/typescript/src/index.ts`** (7,773 lines) into modules: reader, link, evaluator,
  environment, values and host boundary, component lifecycle, limits. A pure move, before anything
  is added; the public exports are unchanged.
- **The TypeScript runtime reads and validates the templates section** with the checks the Rust
  reader makes, and refuses a malformed section with `nx-ir-templates`, and a template whose
  assumptions about a linked declaration no longer hold with `nx-ir-templates-link`. The gap the
  `ir-templates` spec accepted "until phase 4" closes. An image without the section still evaluates
  through the value-evaluation APIs.
- **`renderOnce(program, root, arguments?, options?)`**: one template engine builds the root, with
  every authored component rendered in place, and returns the rendered value. It is the TypeScript
  form of `Program::render_once`: the same instantiation, fragments, scopes, place-scoped
  environment, keys and kept results during the call, and nothing kept after it.
- **A sink for output.** The engine writes what it builds to a sink. This change has two: a value
  sink, which `renderOnce` returns, and the value-stream encoder, which writes the first batch byte
  for byte as a Rust session's `start` does. A later direct-DOM or React sink plugs in the same way.
- **Hole bodies behind an interface.** Every hole, block, leaf and derived value is run through one
  `HoleBodies` interface. This change supplies it from the existing TypeScript IR evaluator. Generated
  JavaScript supplies it later (stage 5), with no change to the engine.
- **Fuel, guards and the meter.** The session's events (instantiation, hole run, derived run,
  component, call, iteration, key) cost fuel under `maxFuel`, with `maxInstanceDepth`,
  `maxLiveNodes`, `maxBatchCells`, the call depth and the input limit. An optional `meter` object in
  the options receives the meter report in the terms of `reactive-runtime`, as `usage` receives
  operation counts today.
- **Conformance.** A Node runner checks `renderOnce` against every `specs/value-stream/render-once/`
  record (fuel and meter) and the start of every session script in `specs/value-stream/runtime/`
  (batch bytes, mirror value, fuel, live nodes, meter). The build model's comparison with ordinary
  evaluation runs for every corpus entrypoint.

Not in this change: anything incremental (cells, revisions, blocks that update, dispatch, flush,
string frees, kept results across flushes: stage 2, `add-typescript-session`), hot reload (stage 3),
realized items, undo, moving the previewer (stage 4), codegen (stage 5). The value-evaluation APIs
and the whole-value component lifecycle, with their operation counts, stay as they are; ReachMe
uses them.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `typescript-ir-runtime`: reads and validates the templates section; `renderOnce`; the sink and
  hole-body interfaces; fuel, guards and the meter report; the render-once conformance runner.
- `ir-templates`: the reader-validation and "no behavior change" requirements name both runtimes;
  the TypeScript runtime refuses a malformed section instead of skipping it.
- `reactive-runtime`: evaluate once is a capability of both IR runtimes, and the render-once records
  and session-script starts bind the TypeScript runtime too.

## Impact

- **Packages:** `@nx-lang/ir-runtime` (new modules, `renderOnce`, the options `maxFuel`,
  `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells` and `meter`), `@nx-lang/value-stream` (a
  cell writer the engine encodes through, if the design's choice stands).
- **Size:** `@nx-lang/ir-runtime` is about 37 KB minified and gzipped today; this change is
  expected to add 15–25 KB. Measured in the tasks.
- **Tests:** a render-once runner in `runtime/typescript/test`; the corpus and emitted-IR tests run
  unchanged.
- **Docs:** `runtime/typescript/README.md`, `docs/nx-ir-format.md` (*TypeScript runtime*),
  `specs/future.md` (*The TypeScript runtime has no session* narrows to what stage 2 adds).
- **Rust:** none, unless parity finds a Rust bug; a fix found that way lands in this change with
  its own task.
