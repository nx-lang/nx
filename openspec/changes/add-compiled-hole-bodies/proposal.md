## Why

The TypeScript session is now close to React on the keyed js-framework-benchmark, but not to Solid.
On the owner's Mac on 2026-12-15 (`packages/web/bench/jfb/results/2026-12-15-mac-steps.md` and
`2026-12-15-mac-speed.json`), the inline app `nx-sink` is about 1.18x Solid over the seven rows
other than update and swap (create 1.19x, replace 1.25x, append 1.14x, create 10k 1.16x, remove
1.14x, select 1.05x, clear 1.32x). Style and layout are equal. The gap is script: create 1k spends
about 5.7 ms in script against Solid's 2.1 ms. The JS heap after 1k rows is 5.7 MB against 3.0 MB,
and the bundle is 132 KB gzipped against 4.8 KB.

Every NX expression still runs through the IR evaluator: hole bodies, the functions they call (the
app's `make`, `updated`, `swapped`, `without`) and the action handlers. An earlier measurement found
generated JavaScript 140 to 230 times faster than the TypeScript IR evaluator on plain code. The
plan's stage 5 ("codegen holes") is the step that uses this: the session engine stays as it is, and
generated functions take the evaluator's place behind the internal `HoleBodies` interface that
stage 1 put there for this purpose (`add-typescript-render-once`, D5).

`add-lean-live-tree` (D9) and `speed-up-lean-rows` both name compiled code as the next lever, and
the owner asked for its spec and a rough scope on 2026-12-15. ReachMe, the main product, runs this
runtime in the browser, in a Cloudflare Durable Object and in a previewer, so the design has to say
which of those may run compiled code.

## What Changes

- **A spike first.** Before the full build, a short spike splits the jfb script time by phase and
  hand-writes the compiled code for `app.nx` (its functions, handlers and row holes, and optionally
  its row template). It measures the gain and projects the gates. The owner decides go or no-go
  from its report (design D13).
- **A generator from the IR.** A new entry, `@nx-lang/ir-runtime/compile`, turns a prepared and
  linked program into one JavaScript module. Its input is the IR image and its templates section,
  read by the runtime's own reader, so the generated code follows the interpreter. It does not use
  the HIR-based emitter behind `nxlang codegen --target javascript`. A small CLI writes the module
  at build time.
- **What is compiled.** Every hole body the engine asks `HoleBodies` for, every NX function those
  bodies reach, and every action handler run at dispatch. A body the generator cannot compile falls
  back to the evaluator, one body at a time. Compiled template instantiation is a conditional part,
  built only if the spike shows it pays.
- **How a session loads it.** `startSession`, `renderOnce` and `reload` take an optional `compiled`
  option: the module's export. The module names the image it was made from and the version of the
  helper interface it calls. A mismatch fails the call with `nx-ir-compiled`.
- **No output moves.** Compiled code writes the same batches, values, failures, fuel and meter
  counts as the interpreter, and the same census, identity paths and reload reports. It charges the
  same coarse fuel events at the same points. The conformance suites run every session script and
  render-once record through compiled bodies, in the guarded and the metered build.
- **Trust.** Compiled code runs with the host's authority, so only programs the host builds and
  ships itself are compiled. A program that arrives at run time (a customer's flow, a previewer
  edit, AI output) stays on the evaluator or the wasm engine. The runtime never calls `eval` or
  `new Function`, so it runs under a strict CSP and in Workers.
- **Hot reload and the previewer.** A reload may carry a new module for the new image, or none, and
  then runs on the evaluator. The previewer stays interpreted.
- **Gates.** On the owner's Mac with the jfb protocol (forced GC kept): create, replace and append
  1k at or under 1.10x Solid, and the seven-row geometric mean at or under 1.12x Solid (1.05x is a
  target). Heap and bundle are reported, with no-growth gates for NX against NX (design D11).
- **Deferred.** A direct DOM build with no op stream, merged prop entries, an unguarded build and
  dropping the evaluator from the client bundle are later changes or conditional parts. The design
  says why for each.

## Capabilities

### New Capabilities

- `compiled-hole-bodies`: generating JavaScript for a program's hole bodies, functions and handlers
  from its IR, loading it into a TypeScript session, its equivalence with the evaluator, its trust
  rule and its conformance.

### Modified Capabilities

None. The session's outputs are unchanged, so `typescript-ir-runtime` and `reactive-runtime` keep
their requirements. The `compiled` option is specified in the new capability.

## Impact

- TypeScript: a new `runtime/typescript/src/compile/` (the generator), a helper module the
  generated code imports (`@nx-lang/ir-runtime/compiled`), a compiled `HoleBodies`, a handler hook
  in `session/dispatch.ts`, a function-call hook in `evaluate.ts`, and the `compiled` option in
  `session/index.ts`. Package entries and a `nx-ir-compile` bin in `runtime/typescript/package.json`.
- Tests: the session, render-once and stress runners gain a compiled mode; a coverage report.
- Bench: `packages/web/bench/jfb` gains compiled apps (`nx-sink-compiled`,
  `nx-sink-rowview-compiled`); `runtime/typescript/bench/steps.mjs` gains `--bodies compiled`.
- Docs: a page on compiled bodies, their trust rule and how to build them.
- Unchanged: Rust, the IR format, the value stream, every golden, `nxlang codegen`, `sdk-wasm`,
  `DomSink` and every host API except the new option.
- Bundle: the compiled app adds its module; the size is reported.
