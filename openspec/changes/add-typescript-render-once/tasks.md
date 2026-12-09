## 1. Part A: split the runtime into modules

- [x] 1.1 Move `runtime/typescript/src/index.ts` into `image.ts`, `link.ts`, `evaluate.ts`,
      `environment.ts`, `host.ts`, `lifecycle.ts` and `limits.ts` (D1), with `index.ts` re-exporting
      the same names. No other change in the commit; the package's tests and the bench pass
      unchanged, and the published `.d.ts` exports the same names.

## 2. Part A: templates reader and link checks

- [x] 2.1 Rust: a test in `crates/nx-codegen` that writes each templates-section mutation the reader
      tests refuse as an image under `specs/ir-templates/refused/`, with `refused.json` naming the
      expected diagnostic, and link pairs under `specs/ir-templates/refused/link/` for
      `nx-ir-templates-link`; regenerated with `NX_UPDATE_CORPUS=1`, checked unchanged otherwise;
      the Rust runtime refuses every file.
- [x] 2.2 Read the templates section in place in `NxIrImage` and validate it with every check of
      `ir-templates` (D2), failing with `nx-ir-templates`; linear time, or `n log n` where entries are
      matched.
- [x] 2.3 Port the shared construction resolver and the link checks, failing linking with
      `nx-ir-templates-link` naming the module, the template and the declaration.
- [x] 2.4 A test that runs every refused image and link pair through the TypeScript runtime; change
      `corpus.test.mjs`'s templates damage sweep to "refused with `nx-ir-templates` or read as
      valid, never another error".
- [x] 2.5 Measure the prepare phase with the harness before and after, and record it in the PR; over
      10% slower needs a stated reason (D2).

## 3. Part B: the build

- [x] 3.1 `session/options.ts`: `maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`,
      `maxBatchCells`, `maxCallDepth`, `maxRangeLength`, `maxInputSize`, `meter`, with Rust's
      defaults and `nx-ir-options` for bad values; `maxOperations` and `origins` ignored (D6).
- [x] 3.2 `session/meter.ts`: fuel and the meter report in the records' form, set only for a call
      that returns; `usage.fuel`. Every attribution hook behind the `METERED` constant (D6).
- [x] 3.2a Package build: bundle the `session` entry twice with esbuild `define` (`METERED` false
      and true), minified, as `session` and `session/metered` in `exports`; a test that the guarded
      bundle holds no meter code, and that both write identical batches and fuel for the corpus.
      The constant is stripped and defined by the build, not by `define` alone (D6, *As built*).
- [x] 3.3 `session/schema.ts` and `session/derive.ts`: the stream schema and stream-template
      derivation, ported from `nx-value-stream`'s `schema.rs` and `templates.rs`.
- [x] 3.4 `session/tables.ts`: the string table in first-use order and handler tokens, as Rust's
      `session/tables.rs` numbers them; the node-id allocator in runs, as `nx_value_stream::NodeRuns`
      held by Rust's `live.rs`.
- [x] 3.5 `session/bodies.ts`: the internal hole-body interface over the TypeScript IR evaluator,
      covering every computation D5 lists.
- [x] 3.6 `session/live.ts`, `session/place.ts`, `session/engine.ts`: the live tree, instantiation,
      fragments, scopes, components rendered in place, provide scopes and the environment of each
      position, keys for `for` blocks, handlers in the output, kept results for the call (D3).
- [x] 3.7 `session/encode.ts`: `Root`, `Create` and `Instance` ops through `@nx-lang/value-stream`'s
      writer; `maxBatchCells` and `maxLiveNodes` checked on the batch.
- [x] 3.8 `renderOnce` in the `session` entry (`package.json` `exports["./session"]`): build,
      encode, `HostMirror` read, conversion to host values. Check that `dist/src/index.js` imports
      nothing outside the package (D4).

## 4. Part B: conformance

- [x] 4.1 Rust: the render-once corpus runner records each entry's value as a `HostMirror`'s tagged
      read of `Session::start`'s first batch for the entry;
      regenerate `specs/value-stream/render-once/`.
- [x] 4.2 Goldens for numbers at untyped positions (`1.0`, `1`, `-0.0`, NaN and an integral float
      beyond 2^53 at an element property and an `object` field), and the encoder rule open question 3
      settles, with its deltas, in Rust if (a) is chosen.
      NaN has no entrypoint: `results.json` cannot spell it, so `float_as_int`'s unit test and
      `writesAsInt`'s cover it, and `hand/` already holds a NaN float.
- [x] 4.3 `test/render-once.test.mjs`, using the metered entry, over the records and the session
      scripts' starts (D8), in the
      package's `test` script, with the expected-differences list.
- [x] 4.4 A test that wraps the default hole-body implementation and checks that every `hole` site,
      and every `node` site of a computation D5 lists, in the meter report was asked for.
- [x] 4.4a Hand-written tests of the host form `renderOnce` returns (an int, a float, a handler's
      `ActionHandler` record) and of an unbounded recursion of fragments failing with
      `nx-ir-resource-limit` and no value (D3, D7).
- [x] 4.5 Tests for every scenario of the spec deltas.
      The `renderOnce` scenarios are in `test/session.test.mjs`, `test/session-bundles.test.mjs` and
      `test/render-once.test.mjs`.
- [x] 4.6 Any Rust bug parity finds: fix, corpus entry and a line in the design (D9).
      Parity found none: all 460 records and all 70 script starts match with no expected difference.

## 5. Measure and document

- [x] 5.1 Record the size of the root entry and the `session` entry (minified, gzipped) before and
      after in the PR, and add a `renderOnce` workload to `runtime/typescript/bench`, compared with
      `evaluateFunction` on the same program. Build `@nx-lang/value-stream` first in the
      `runtime-performance` job, give `compare.mjs` a temporary `node_modules` with its `dist` for
      both revisions, skip the workload on a base without the `session` entry, and update the Rust
      job's printed build hint and the `runtime-performance` job's comment (D4).
- [x] 5.2 `docs/nx-ir-format.md` (*TypeScript runtime*, the limit names), `runtime/typescript/README.md`,
      `specs/value-stream/README.md` (records hold values, for function entrypoints only, not
      lifecycle starts; the TypeScript runner),
      `specs/future.md` (*The TypeScript runtime has no session* names what stage 2 adds).
- [x] 5.3 `openspec validate add-typescript-render-once --strict`.
