# Review: add-typescript-render-once

Reviewed 2026-12-09 against the proposal, design, tasks and the three spec deltas. Spec only; no code
exists yet. Evidence is from the repository as checked out. The `openspec` CLI is not installed in
the review environment, so `openspec validate --strict` was not run; hygiene was checked by hand.

## Summary

The direction is sound and the deltas are mostly well formed: the two `MODIFIED` requirements of
`ir-templates` copy the full original text, every requirement's first line holds `SHALL`, and the
numbers quoted from the goldens (`components` `labels` fuel 8, the `components` script) are right.

The proposal is not ready to accept as written, for four reasons:

1. It misdescribes what Rust's `render_once` is. In Rust it is `Session::start`'s build, encoded,
   applied to a `HostMirror` and read back. There is no value sink and no tracking-off path. Every
   render-once record holds the batch's `ops` and `cells`, and `maxBatchCells` is checked on the
   encoded bytes, so a `renderOnce` that goes through a sink that writes no bytes cannot meet the
   meter or the guard it is specified to meet (RF1, RF2).
2. Stage 1 is much larger than the tasks say. The Rust build path leans on `nx-value-stream`'s
   schema, stream-template derivation and node-id allocator and on `nx-ir`'s construction resolver,
   none of which exist in TypeScript, and the TypeScript mirror has no value read-back and no
   reference producer for the build model (RF3, RF4).
3. Several things the conformance runner is told to use do not exist in a runtime-neutral form: the
   "refused-section fixtures" are in-memory mutations inside a Rust test, and no fixture records the
   value `render_once` returns (RF5, RF6).
4. Deltas are missing for requirements the change contradicts: the closed list of limit names, the
   `usage` members, `maxComponentDepth`, and the existing TypeScript test that asserts a damaged
   templates section is skipped (RF7, RF8, RF9).

Recommendations on the two open questions are in RF19 and RF20: keep the encoder sink internal, and
take `@nx-lang/value-stream` as a dependency only together with a fix for the committed `dist`.

## Findings

### RF1. `renderOnce` through a value sink cannot produce the recorded meter or enforce `maxBatchCells`

- **Severity:** High
- **Confidence:** High
- **Location:** design.md D3, D4; specs/typescript-ir-runtime/spec.md "The TypeScript engine writes
  its output to a sink" and "TypeScript renderOnce runs under fuel and guards and reports a meter";
  proposal.md "A sink for output"
- **Problem:** The delta says `renderOnce` "SHALL use a sink that builds the rendered value", and D4
  says an in-process host "never pays for bytes". But the meter report that `renderOnce` must equal
  holds the encoded batch's size. Every successful render-once record has
  `"flushes": [{ "cells": N, "ops": M }]` (for example `specs/value-stream/render-once/components.json`,
  `main.nx::labels`: `cells` 75, `ops` 3), and Rust computes it as `bytes.len() / 4`
  (`crates/nx-ir-runtime/src/session/mod.rs:169-181`). `maxBatchCells` is likewise checked on the
  encoded bytes (`mod.rs:141-153`), and Rust's `render_once` always encodes
  (`mod.rs:1360-1395`). A sink that builds a value and writes no cells can report neither number and
  cannot fail with `maxBatchCells` where Rust does. The scenario "The meter equals the record" is
  therefore unmeetable with the sink the same delta mandates. Counting cells exactly without
  encoding means reproducing the string section, type entries, template entries and escapes, which is
  the encoder.
- **Recommended fix:** In stage 1 make `renderOnce` do what Rust does: build, encode the first
  batch, apply it to `HostMirror`, and return the mirror's value. Keep the sink as an internal seam
  if wanted, but drop the value sink from the requirement, or state that a non-encoding sink is a
  later optimization that reports no `flushes` and applies no `maxBatchCells`, and is not what
  `renderOnce` uses. Remove "never pays for bytes" as a stage 1 property.

### RF2. The description of Rust's `render_once` is wrong, and the sink does not match the build's ops

- **Severity:** High
- **Confidence:** High
- **Location:** proposal.md "What Changes" (`renderOnce`, "A sink for output"); design.md D3 ("As
  in Rust..."), D4 (`NxSink`)
- **Problem:**
  - D3 says "As in Rust, `renderOnce` builds the live tree ... writes it to the sink, and drops it"
    and "Records of what each hole read are not kept (tracking off)". Rust has no sink and no
    tracking-off path: `render_once_reported` makes the same `call(..., true, |engine, machine|
    engine.root(...))` as `Session::start` (`session/mod.rs:425-447` and `1360-1380`), then encodes
    and reads the value from a mirror (`mod.rs:1383-1391`). The spec text "with read tracking off"
    (`openspec/specs/reactive-runtime/spec.md:19`) is not how the code is built, so there is no
    Rust behavior to port for it.
  - The returned value is a mirror read-back, so its exact form is the mirror's: content fields by
    the element content rule, an empty content field absent, constant cases as strings, a handler as
    `{ "$type": "ActionHandler", action, token }` with `token` the session's numeric token as a
    decimal string (`crates/nx-value-stream/src/mirror.rs:383-392`). The delta requires the value to
    "equal what the Rust runtime's `render_once` returns" without saying this, and the TypeScript
    lifecycle's tokens have another form (`h<generation>-<n>`).
  - The `NxSink` of D4 has `instance`, `set` and `end`. The Rust build path writes exactly three
    ops: `Root`, `Create` and `Instance` (`session/place.rs:2556`, `998`, `1352`); it writes no
    `Set`. A root that is a scalar, a list or a data record, open records, and data nodes have no
    way through the interface as drawn.
- **Recommended fix:** Rewrite D3 and D4 from the code: the build writes symbolic ops (`Root`,
  `Create`, `Instance`) that the encoder numbers in order of first use (`session/encode.rs:1-8`).
  State the value's form as "what `HostMirror` reads from the first batch", including the handler
  token form. Decide explicitly whether stage 1 builds with tracking on (as `start` does, and as
  stage 2 needs) or off, and if off, add a stage 2 obligation that `start` and `renderOnce` still
  agree in fuel and meter.

### RF3. Stage 1 omits the stream schema, stream-template derivation and id tables, which the first batch requires

- **Severity:** High
- **Confidence:** High
- **Location:** proposal.md "Impact" ("a cell writer the engine encodes through"); design.md D4;
  tasks.md 3.4, 3.5
- **Problem:** A first batch is not written from IR templates directly. The Rust engine builds a
  `Schema` from the linked modules (`session/engine.rs:211`, `Schema::from_modules`), derives stream
  templates from IR templates (`engine.rs` imports `nx_value_stream::templates::{derive, Derivation,
  Derived, HoleSource, StreamTemplate}`), sends types in the schema's order through `TypeIds`
  (`session/encode.rs:155-198`), types static entries against declared field types
  (`encode.rs:254-260`), and allocates node ids in runs (`nx_value_stream::NodeRuns`,
  `session/live.rs`). Those live in `crates/nx-value-stream/src/schema.rs` (841 lines),
  `templates.rs` (997 lines) and `alloc.rs` (175 lines). `packages/value-stream/src` has only
  `wire.ts`, `mirror.ts`, `encode.ts` and `dispatch.ts` (2,516 lines): no schema, no derivation, no
  allocator. The `value-stream` requirement "Stream templates are derived from IR templates by a
  fixed rule" (`openspec/specs/value-stream/spec.md:406`) has no TypeScript implementation. The
  handler-token, string-id (with the pinned/unpinned distinction, `encode.rs:141-147`), type-id and
  template-id tables of `session/tables.rs` are needed too, since 57 of the 70 `expected.json` files
  hold handlers in their output. None of this is in the tasks, in D4, or in the proposal's impact.
  The stage table in design.md also lists "handlers" under stage 2 only.
- **Recommended fix:** Add tasks and a design decision for: the stream schema from linked images,
  the derivation of stream templates, the node-id allocator, and the session id tables (strings,
  types, templates, handler handles and tokens), and say which package each lives in. State that
  stage 1 makes handler values (token, action type) without running them. Re-estimate size and
  effort (RF4).

### RF4. The size and effort estimates do not match what must be ported

- **Severity:** Medium
- **Confidence:** Medium
- **Location:** proposal.md "Impact" (15-25 KB); design.md "Risks / Trade-offs"; tasks.md 2.1, 2.2,
  3.x, 4.1
- **Problem:** The Rust code stage 1 mirrors is roughly: the templates reader
  (`crates/nx-ir/src/templates.rs`, 1,734 lines with tests) and the shared construction resolver
  (`crates/nx-ir/src/construct.rs`, 955); the schema, derivation and allocator of RF3 (about 2,000);
  the build path (`session/engine.rs` 2,217, `place.rs` 2,611, parts of `live.rs` 1,095 and
  `tables.rs` 1,073, `encode.rs` 628, `meter.rs` 561, `options.rs` 107); and the test-only build
  model (`session/model.rs`, 630) with a reference producer it compares through
  (`crates/nx-value-stream/src/producer.rs`, 1,273; `model.rs:8` imports `ReferenceProducer`). The
  existing 7,773-line `index.ts` is the stated 37 KB. An addition on the order of the above is
  unlikely to be 15-25 KB, and every host pays for the reader's checks even if it never calls
  `renderOnce`. Task 4.1 folds the build model, which needs a TypeScript reference producer or a
  typed conversion to the tagged form, into one line.
- **Recommended fix:** Split stage 1 into two changes or two reviewed milestones: (a) the module
  split, the templates reader, the resolver and link checks; (b) the build, encoder and conformance.
  Give the build model its own task with its comparison rule (RF6). Replace the size estimate with a
  budget that is checked, and say whether the engine is reachable without loading it (RF20).

### RF5. The "refused-section fixtures" do not exist as files

- **Severity:** High
- **Confidence:** High
- **Location:** design.md D2 ("The refused-image fixtures the Rust reader tests run through both
  readers"); tasks.md 2.3; specs/ir-templates/spec.md scenario "The TypeScript runtime refuses a
  section the Rust reader refuses"
- **Problem:** The Rust refusals are produced in memory: `crates/nx-codegen/src/ir_templates_tests.rs`
  compiles a source, mutates the `NxIrTemplates` model in a closure and re-encodes it
  (`open_damaged`, `assert_refused`, lines 643-660; the cases from line 706). No directory under
  `specs/` holds refused images (the only `refused` directory is `specs/value-stream/refused`, which
  is value-stream batches). The scenario names "any image of the Rust reader's refused-section
  fixtures", so it has nothing to run on, and the proposal says "Rust: none".
- **Recommended fix:** Add a Rust task that writes each refused image and its expected message
  fragment to a runtime-neutral directory (for example `specs/ir-conformance/refused-templates/`),
  checked by the Rust test and read by the TypeScript test, and add a requirement or scenario that
  the directory exists. Correct "Rust: none" in the proposal. The same applies to link refusals
  (`nx-ir-templates-link`), which need a pair of images compiled against different revisions.

### RF6. No fixture records the value `render_once` returns, and the TypeScript mirror cannot read a value

- **Severity:** High
- **Confidence:** High
- **Location:** design.md Goals ("returns what Rust's `render_once` returns, for every corpus
  entrypoint"), D8; specs/reactive-runtime/spec.md (ADDED); specs/typescript-ir-runtime/spec.md
  "TypeScript runtime passes the render-once conformance"
- **Problem:**
  - A render-once record is `{ "fuel", "meter" }` or `{ "failure" }`
    (`session/model.rs:384-403`; `specs/value-stream/README.md` "Meter reports"). It holds no value
    and no bytes. The `reactive-runtime` delta nevertheless calls the records the contract for "the
    rendered value". For the 449 record entries (29 of them failures) only fuel, sites, op count and
    cell count can be compared; values are pinned only for the 70 session scripts.
  - The records cover function entrypoints only. `build_the_corpus` inserts a record for each
    `entrypoints` entry and none for `lifecycles` (`model.rs:482-530`); `handlers.json` has keys
    `main.nx::clearNote` and `main.nx::root` and none for its four lifecycle components. The
    proposal and design repeat the README's "every entrypoint and lifecycle start", which is not
    what is recorded.
  - The scenario "a `HostMirror` that applies them SHALL read the value `renderOnce` returns" needs
    a value read-back. The Rust mirror has `read_value` (`crates/nx-value-stream/src/mirror.rs:240`);
    the TypeScript `HostMirror` has only `readTagged` (`packages/value-stream/src/mirror.ts:894`).
  - The build-model comparison in Rust goes model value → reference producer → mirror → tagged
    (`model.rs:336-344`), with rules for roots the model cannot express and for a model that ends at
    `maxCallDepth` (`model.rs:262-272`, `318-330`), and an exact list of two inexpressible roots
    (`model.rs:556-560`). D8 says only "where the build model applies".
- **Recommended fix:** Record the tagged value (and, cheaply, the first batch's bytes or a hash) in
  each render-once record from the Rust runner; this is a Rust test change and a regenerated
  corpus, to be listed as such. Add `readValue` to the TypeScript mirror or define the comparison
  on the tagged form. Either drop the TypeScript build model from stage 1 (the recorded values then
  pin the result) or specify it fully: how the model's value is compared, and the same exemptions as
  Rust. Fix "lifecycle start" in the proposal, the design and `specs/value-stream/README.md`.

### RF7. Missing deltas: limit names, `usage`, and the Rust-only limits

- **Severity:** High
- **Confidence:** High
- **Location:** specs/typescript-ir-runtime/spec.md (no MODIFIED section); proposal.md "Modified
  Capabilities"
- **Problem:** The change adds behavior that existing requirements exclude, with no delta:
  - "TypeScript runtime resource-limit diagnostics name the limit"
    (`openspec/specs/typescript-ir-runtime/spec.md:1067-1073`) lists the names as a closed set:
    `maxOperations`, `maxCallDepth`, `maxRangeLength`, `maxExpressionNesting`, `engine`. The change
    adds `maxFuel`, `maxInstanceDepth`, `maxLiveNodes` and `maxBatchCells`.
  - "TypeScript runtime reports what a call used" (`spec.md:1221-1228`) says the runtime removes
    and sets `operations` and `inputSize`. The change adds `usage.fuel` (delta, last sentence of the
    fuel requirement; tasks 3.6) and does not say whether `fuel` is removed at the start, what it
    holds after a throw, or how the "cannot write both members" refusal reads with three.
  - "Rust runtime resource-limit diagnostics name the limit"
    (`openspec/specs/rust-ir-runtime/spec.md:476-484`) calls `maxComponentDepth`, `maxInstanceDepth`,
    `maxFuel`, `maxLiveNodes` and `maxBatchCells` "the limits only the Rust runtime has". That
    becomes false.
  - `docs/nx-ir-format.md:2104-2114` says the same in prose ("the three only this runtime has").
- **Recommended fix:** Add `MODIFIED` deltas, with full text, for the two `typescript-ir-runtime`
  requirements and a `rust-ir-runtime` delta for the third, and name the docs line in task 5.2.

### RF8. `maxComponentDepth` and `maxRangeLength` are left out, so the two runtimes stop at different events

- **Severity:** High
- **Confidence:** High
- **Location:** specs/typescript-ir-runtime/spec.md "TypeScript renderOnce runs under fuel and
  guards and reports a meter"; design.md D6; tasks.md 3.1
- **Problem:** `SessionOptions` has `max_component_depth` (100) and `max_range_length`
  (`session/options.rs:52-58`), the build enforces the component depth
  (`session/place.rs:1773-1779`), `reactive-runtime` lists "the component depth" among the guards
  (`openspec/specs/reactive-runtime/spec.md:1176-1178`), and the script format lists both options
  (`specs/value-stream/README.md`, the `options` row). The delta's option list is `maxFuel`,
  `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells`, `maxCallDepth`, `maxInputSize`. The
  TypeScript runtime has no component-depth limit today (no `maxComponentDepth` in
  `runtime/typescript/src/index.ts`). A root 101 component instances deep fails in Rust with
  `maxComponentDepth` and would build in TypeScript, which contradicts the goal that the two "stop
  at the same place". The delta's own fuel scenario says "under a raised range length", which needs
  the `maxRangeLength` option it does not list. Rust also bounds value nesting at the boundary
  (`maxValueNesting`, `rust-ir-runtime/spec.md:480`), which the change does not mention.
- **Recommended fix:** Add `maxComponentDepth` (100) and `maxRangeLength` to the options and to
  task 3.1, with a scenario for the 101st nested instance. Say what happens with `maxValueNesting`
  (port it or list it as an accepted difference). Say what `renderOnce` does when given
  `maxOperations` or `origins` (ignore or refuse with `nx-ir-options`).

### RF9. "The corpus tests run unchanged" contradicts the refusal the change introduces

- **Severity:** Medium
- **Confidence:** High
- **Location:** proposal.md "Impact" ("the corpus and emitted-IR tests run unchanged"); design.md
  "Risks" ("The corpus and emitted-IR tests run unchanged"); tasks.md 2.3
- **Problem:** `runtime/typescript/test/corpus.test.mjs:298-391` builds each corpus image with its
  templates section removed and with cells of it overwritten, and fails unless the damaged image
  gives the same outcome as the intact one (`withSection !== damagedSection` is `not ok`, line 389).
  Its comment says "this runtime skips it until it reads templates". Once the reader refuses a
  damaged section that test must change to "refused with `nx-ir-templates`, or equal".
- **Recommended fix:** Add a task to rewrite that sweep, and correct the two sentences. Keep the
  "without the section" half, which the delta still requires.

### RF10. An integer outside the safe range cannot match its record

- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/typescript-ir-runtime/spec.md "TypeScript runtime passes the render-once
  conformance" ("every entry"); design.md D3 ("the engine's internal value form is the TypeScript
  runtime's canonical value")
- **Problem:** `specs/ir-conformance/host-values/program.json:14` has the case `held#wideInteger`
  with the argument `{ "$type": "nx.int", "value": "9007199254740993" }`. Rust holds it as an `i64`
  and the session writes a wire int (`session/place.rs:802`, `Sv::Int`); its record is fuel 1 with
  `cells` 32 (`specs/value-stream/render-once/host-values.json`). The TypeScript runtime is required
  to treat that shape as a record at `object` and to hold no integer outside the safe range
  (`openspec/specs/typescript-ir-runtime/spec.md:1118-1130`). Encoded as a record it cannot come to
  the same cells; I did not decode the batch, so the exact difference is inferred. An integer
  literal outside the safe range fails in TypeScript with `nx-ir-number` where Rust renders. The
  wire writer already takes `bigint` (`packages/value-stream/src/dispatch.ts:82`), so the format is
  not the obstacle; the value form is.
- **Recommended fix:** Add a rule: either the encoder writes an `nx.int`-shaped record at an
  untyped position as a wire int (and the mirror's read-back turns it back), or the runner has a
  named list of entries it does not compare, with the reason. State the rule for literals too.

### RF11. Int versus float at untyped positions is not decidable from a JavaScript number

- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md D3, "Risks" (byte parity)
- **Problem:** At a field with no declared numeric type (an element's properties are kind `any`,
  `SchemaField::any` in `crates/nx-value-stream/src/schema.rs`; fields typed `object`; open-record
  entries) Rust writes the tag from the value's variant: `Value::Int` → `Sv::Int`, `Value::Float` →
  `Sv::Float` (`session/place.rs:802-803`). The TypeScript runtime "carries every number as a
  JavaScript number" (`typescript-ir-runtime/spec.md:1119`), so `2` and `2.0` are one value and an
  integral float at such a position has no tag to write. No script golden shows the case today (the
  integral floats in the `design-tokens-theme` start are all at declared float fields), so the
  goldens would pass while the runtimes differ. `-0.0` and NaN at such positions have the same
  question.
- **Recommended fix:** Decide and write down how the TypeScript engine knows a number's kind at an
  untyped position (from the IR node's static type, or by carrying a kind through the evaluator),
  and add a corpus root with an integral float, `-0.0` and NaN in an element property and in an
  `object` field so the goldens pin it.

### RF12. The hole-body scenario asserts something false, and the interface's coverage is incomplete

- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/typescript-ir-runtime/spec.md "The TypeScript engine runs every computation
  through one hole-body interface"; design.md D5; tasks.md 4.2
- **Problem:**
  - The scenario says "every site in the meter report SHALL be among the sites recorded" by a
    substitute `HoleBodies`. A meter report has `template` sites (instantiation), `component` sites
    (one per instance) and `function` sites (calls inside a body), none of which is a site a hole
    body is asked to run. `specs/value-stream/render-once/components.json` `main.nx::root` has two
    `template` sites and one `component` site.
  - The requirement lists "every hole, block condition, block items, leaf, override value and
    derived value" and says the engine "SHALL NOT evaluate IR nodes on any other path". It leaves
    out a `for` block's key, a component's state defaults (the meter counts loops in them at the
    `component` site, `specs/value-stream/README.md` "Meter reports"), root parameter defaults,
    handler construction and its captures, and a component that takes its props "as one computation
    of the whole descriptor" (`reactive-runtime/spec.md:1269-1272`).
  - A body's result may be a fragment or a handler, which are engine values, and kept derived
    results need the reads of a derived run recorded even with tracking off (the TypeScript rule is
    at `runtime/typescript/src/index.ts:5165-5174`). D5 says "the context only reads".
  - The test delegates to the evaluator, so it shows the seam exists, not that generated code can
    sit behind it. Fixing the interface as a normative requirement before stage 2 (tracking) and
    stage 5 (codegen) have used it risks rework.
- **Recommended fix:** Restrict the scenario to `hole`, `node` and `value` sites, or drop the
  clause. Complete the list of computations. Keep the interface internal and not normative in
  stage 1: require only that the engine has one call site per kind of computation, and let stage 5
  fix the contract.

### RF13. The meter on a failed call is specified against the recorded form

- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md D6; specs/typescript-ir-runtime/spec.md fuel requirement ("set, when the
  call ends, whether it returns or throws, the meter report")
- **Problem:** `specs/value-stream/README.md` says "A call that fails reports nothing: no site count
  and no entry", and a failed render-once record is `{ "failure" }` alone. Rust returns no report on
  an error. The delta has the TypeScript runtime set the report on a throw too, without saying what
  it holds, and gives `usage.fuel` no meaning for a failed call. The failure form is also one string,
  `"nx-ir-resource-limit:maxCallDepth"` (`session/model.rs:255-260`), not "code and limit" as two
  members.
- **Recommended fix:** Say that a call that throws leaves `meter` with no members (or with an empty
  report), define `usage.fuel` after a throw as the fuel charged before the failure and mark it as
  not compared with any record, and describe the failure string the runner compares.

### RF14. The stack-limit allowance is one-sided and names a limit TypeScript does not have

- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/reactive-runtime/spec.md scenario "A stack limit may be reported
  differently"; design.md D7
- **Problem:** The scenario lets the TypeScript render fail "naming `maxStackBytes`,
  `maxInstanceDepth`, `maxFuel` or `engine`", but D7 says the TypeScript engine has no
  `maxStackBytes`. The allowance covers only a call Rust ends with `maxStackBytes`. The reverse is
  not covered: a root Rust builds (instance depth under 500) that exhausts the JavaScript stack in a
  browser or worker with a small stack, giving `engine`. No corpus entry reaches either case, so the
  scenario has no test input.
- **Recommended fix:** Remove `maxStackBytes` from the TypeScript list. Add a hand-written test (the
  `Tree(n + 1)` root of `reactive-runtime/spec.md:1203`) and state the reverse case: an `engine`
  failure where Rust succeeds is allowed, returns no value, and is not a conformance failure.

### RF15. The conformance runner's inputs are underspecified

- **Severity:** Low
- **Confidence:** High
- **Location:** design.md D8; tasks.md 4.1
- **Problem:** A record key is `module::function` or `module::function#case`, and the arguments,
  root environment and entry module come from `specs/ir-conformance/<program>/program.json`:
  positional `arguments` zipped with the function's parameter names, `environment` by name, and the
  program linked from `module` (`session/model.rs:482-505`). D8 says only that the runner "prepares
  the program from `expected/*.nxir`". For scripts, the options (`maxLiveNodes: 16` in
  `realized-items/main.nx--Roster-cap.json`), the root environment and canonical-value arguments
  must be applied, and "the head of the `.nxcs` file up to the first batch's end" needs the
  header's cell count (`splitBatches` in `packages/value-stream/src/wire.ts`).
- **Recommended fix:** State these in D8. Also add `specs/value-stream/README.md` to task 5.2: it
  says which suites read the goldens and does not name the TypeScript runner.

### RF16. File names do not line up with Rust as D1 claims

- **Severity:** Low
- **Confidence:** High
- **Location:** design.md D1; tasks.md 3.4
- **Problem:** D1 says `session/` is "file for file with Rust's (`model.ts`, `place.ts`,
  `engine.ts`, ...)" and task 3.4 puts the live tree in `session/model.ts`, with `live.ts` arriving
  in stage 2. In Rust the live tree is `session/live.rs`, and `session/model.rs` is the test-only
  build model (`#[cfg(test)] mod model;`, `session/mod.rs:1398`; its header: "The build model").
  Task 3.3 adds `session/bodies.ts`, which D1's list omits, and D1 has no file for the id tables
  (`tables.rs`).
- **Recommended fix:** Use `live.ts` for the live tree from stage 1 and keep `model` for the build
  model in the tests. List `bodies.ts` and `tables.ts` in D1.

### RF17. Validation at prepare adds cost for hosts that never render through templates

- **Severity:** Low
- **Confidence:** Low
- **Location:** design.md D2, Non-Goals (speed); tasks.md 5.1
- **Problem:** The reader's checks run in `prepareNxIrModule` for every host, including the three
  ReachMe hosts the proposal says keep using the value APIs. The speed non-goal and task 5.1
  measure `renderOnce` against `evaluateFunction` only. `typescript-ir-runtime` requires a change's
  effect on speed to be measured against its base revision (`spec.md:1576`), and the harness times
  phases, prepare among them. Speculative as to size: no measurement exists yet.
- **Recommended fix:** Add the prepare phase to task 5.1, with a stated bound, and record the
  result.

### RF18. OpenSpec and documentation style

- **Severity:** Low
- **Confidence:** High
- **Location:** all three spec deltas; design.md
- **Problem:** Hygiene is mostly right: first lines hold `SHALL`; both `MODIFIED` requirements carry
  the full original text with the changed sentences and the replaced scenario; the `reactive-runtime`
  addition is `ADDED`. Remaining points:
  - Nine lines exceed the repository's 120-character target, seven of them requirement first lines
    (for example `specs/typescript-ir-runtime/spec.md:47`, 205 characters; `specs/ir-templates/spec.md:4`,
    137). The first-line rule forces some length, but each can be a shorter sentence.
  - design.md "Context" cites a plan at an external artifact URL. A reader of the repository cannot
    rely on it; the stage table already carries what matters.
  - The proposal's "Modified Capabilities" omits `rust-ir-runtime` (RF7) and, if the writer is
    extended, `value-stream`.
  - Existing main-spec requirement "The Rust runtime runs a program in two modes of one engine"
    still says evaluate once is Rust's; the `ADDED` requirement is acceptable, but a cross-reference
    in it would help a reader find both.
- **Recommended fix:** Shorten the first lines, drop or inline the external link, and complete the
  capability list.

### RF19. Open question 1: keep the encoder sink internal

- **Severity:** Low
- **Confidence:** High
- **Location:** design.md Open Questions 1
- **Problem:** Not a defect; a recommendation. The build writes only `Root`, `Create` and
  `Instance` (RF2), so a public sink designed now would not have the update ops, and the first
  batch alone is of no use to a host without `dispatch` and `flush`. The package exports only `.`
  (`runtime/typescript/package.json`), and the tests run from `dist` and can import the module by
  path.
- **Recommended fix:** Internal, as the design recommends. Go one step further: make no sink
  interface normative in stage 1 (see RF1), and let stage 2 publish the session API shaped like
  `NxSession`.

### RF20. Open question 2: take the dependency, but not from the committed entry module as it stands

- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md D4, Open Questions 2; tasks.md 3.5, 3.6
- **Problem:** A dependency is the right layering: `nx-ir-runtime` depends on `nx-value-stream` in
  Rust, the package is already publishable and is published in dependency order by manifest
  (`scripts/workspace-packages.mjs`), and `encodeBatch` already writes producer batches
  "byte-identical to the Rust encoder" (`packages/value-stream/src/encode.ts:1-4`, `76`), so D4's
  "is extended to producer batches" is out of date. But two things break if `dist/src/index.js`
  gains a bare import of `@nx-lang/value-stream`:
  - `runtime/typescript/dist` is committed and the Rust tests run it as committed
    (`crates/nx-codegen/tests/cost_differential.rs:7`, `87`; `.github/workflows/build.yml:283-295`).
    In CI `cargo test --workspace` runs at line 249, before `pnpm -r build` at line 282, and
    `packages/value-stream/dist` is not committed (`.gitignore:200`, `/packages/*/dist/`). The import
    would not resolve to built files.
  - `runtime/typescript/bench/compare.mjs:130-136` extracts only `runtime/typescript/dist/src` from
    the base revision into a temporary directory and imports it there, where no `node_modules`
    exists. A later change measured against a base that has the import cannot load the base.
  The `preview-session` spec also says its package "depends on `@nx-lang/ir-runtime` alone"
  (`openspec/specs/preview-session/spec.md:13`), which then has a transitive dependency.
- **Recommended fix:** Take the dependency, and keep the evaluator's entry free of it: put the
  engine behind a second entry (`@nx-lang/ir-runtime/session`, exporting `renderOnce`) so
  `index.js` keeps only relative imports, the cost runner and the bench keep working, and hosts
  that only evaluate do not load the engine. Otherwise add tasks to commit or pre-build
  `packages/value-stream/dist` before the Rust tests, and to make `compare.mjs` extract the
  dependency. Add the missing writer pieces (schema, derivation, allocator; RF3) to
  `@nx-lang/value-stream` only if the DOM applier's hosts should not pay for them; otherwise they
  belong in `ir-runtime`. Note the D1 split itself is safe for `compare.mjs`, which extracts the
  whole `dist/src` directory.

## Verdict

**Not ready to accept. Revise and re-review.** The plan is the right one, but RF1-RF3 and RF5-RF8
change what stage 1 builds and what it is tested against, and RF20 decides the package layout. The
smallest sound stage 1 is: split the file; port the reader, resolver and link checks against
runtime-neutral refused images; then build, encode and read back through the mirror exactly as
Rust's `render_once` does, with the schema and derivation ported, checked against records that also
hold the value.

## Fixes (Opus, 2026-12-09)

| ID | Fix |
| --- | --- |
| RF1 | `renderOnce` always encodes; the meter's flush entry and `maxBatchCells` come from the batch (design D3, TS delta). |
| RF2 | `renderOnce` = build, encode, `HostMirror` read, as Rust; ops named `Root`/`Create`/`Instance`; value form stated (handler `token` = mirror token as a string). No public sink. |
| RF3 | Schema, derivation, allocator, tables and handler tokens are in D3 and tasks 3.3–3.4, 3.6; handlers built in the first batch. |
| RF4 | Size estimate dropped; measured per entry (task 5.1). Split into two PRs, part A reader and part B build (D10). |
| RF5 | Rust task 2.1 writes refused images to `specs/ir-templates/refused/` with `refused.json`; ir-templates delta requires both readers to run them; proposal Impact names the Rust work. |
| RF6 | Records gain the rendered value (Rust task 4.1, reactive-runtime delta); records cover function entrypoints only; comparison via `readTagged`; build model not ported (D8). |
| RF7 | MODIFIED deltas for the TS limit-name list, `usage` (`fuel`), and `rust-ir-runtime`'s limit names; docs task names the limit list. |
| RF8 | `maxComponentDepth` and `maxRangeLength` added; `maxValueNesting` stays Rust-only; `maxOperations` and `origins` ignored (D6). |
| RF9 | Task 2.4 changes `corpus.test.mjs`'s damage sweep; proposal Impact says so. |
| RF10 | Expected-differences list tied to the documented 2^53 divergence (D8). |
| RF11 | Open question 3 with a recommendation; task 4.2 adds goldens either way. |
| RF12 | Hole-body interface internal and non-normative; computation list completed; test checks only `hole` and `node` sites (D5, task 4.4). |
| RF13 | Meter and `usage.fuel` set only when the call returns; failures compared as `code:limit` (D6, TS delta). |
| RF14 | Stack scenario rewritten; both directions covered in D7. |
| RF15 | Runner inputs from `program.json` and script options/environment (D8, TS delta); `specs/value-stream/README.md` in task 5.2. |
| RF16 | File names follow Rust (`live.ts`, `tables.ts`, `bodies.ts`; no `model.ts`) (D1). |
| RF17 | Task 2.5 measures the prepare phase. |
| RF18 | Lines wrapped; requirement first lines shortened; external link removed from design; `rust-ir-runtime` in capabilities. |
| RF19 | No sink is normative in stage 1 (open question 1, non-goals). |
| RF20 | `session` entry imports `@nx-lang/value-stream`; root entry keeps relative imports (D4, task 3.8). |

## Verification (Fable, 2026-12-09)

Checked the revised proposal, design, tasks and four spec deltas against each finding and the code
it cited. `openspec validate add-typescript-render-once --strict` (CLI 1.2.0) passes. The five
`MODIFIED` requirements were compared word by word with `openspec/specs/`: each holds the full
original text and scenarios, and every difference is an intended edit (one of them, `maxInputSize`
added to the TypeScript limit names, corrects the original and matches
`runtime/typescript/src/index.ts:3172`). Every requirement's first line holds `SHALL`. The only
line over 120 characters in the change's files is `specs/typescript-ir-runtime/spec.md:151`, which
is copied from the main spec (`spec.md:1249`).

Counts: 11 verified, 9 partially fixed, 0 not fixed. Three new findings (RF21-RF23).

| ID | Status | Note |
| --- | --- | --- |
| RF1 | Verified | `renderOnce` always encodes; the flush entry and `maxBatchCells` come from the batch (D3, TS delta). |
| RF2 | Partially fixed | Build, encode, mirror read and the three ops are right. D3 still says "read tracking off" under "as Rust does it"; Rust has no such switch (`call`'s flag is `keeping`, `mod.rs:64-86`), and no stage 2 duty to keep `start` and `renderOnce` equal is stated. |
| RF3 | Verified | Schema, derivation, allocator, tables, tokens in D3 and tasks 3.3-3.4. Nits: task 3.4 puts the node-id allocator in `tables.rs` (it is `nx_value_stream::NodeRuns`, held in `live.rs`) and does not name the type-id and template-id tables. |
| RF4 | Verified | Estimate dropped, two PRs (D10), build model not ported. Size is measured, with no budget. |
| RF5 | Partially fixed | Refused images are files both readers run. Link refusals (`nx-ir-templates-link`) still have no runtime-neutral fixture, so task 2.3 has nothing to test against in TypeScript. |
| RF6 | Partially fixed | Records gain the value and are said to cover function entrypoints. How the runner compares a tagged record with `renderOnce`'s host value is not defined (RF22); task 5.2 does not fix the README's "and lifecycle start". |
| RF7 | Verified | Three `MODIFIED` deltas with full text; `usage.fuel` removed at the start and set on return; docs limit list in task 5.2. |
| RF8 | Partially fixed | Options and D6 cover `maxComponentDepth`, `maxRangeLength`, `maxValueNesting`, `maxOperations`, `origins`. The TS delta has no scenario for the 101st nested instance, so task 4.5 writes no test for it. |
| RF9 | Verified | Task 2.4, D2 and proposal Impact change the damage sweep; the "unchanged" sentences are gone. |
| RF10 | Verified | Expected-differences list tied to the documented divergence (`docs/nx-ir-format.md:858-860`, `2064-2069`). Nit: D8 calls `held#wideInteger` a case of the `host-values` script; it is a record entry. |
| RF11 | Partially fixed | Left to open question 3, which is fair, but task 4.2's goldens omit `-0.0` and NaN, and option (a) would send a Rust `i64` beyond 2^53 as a float and needs `value-stream` and corpus deltas the change does not list. |
| RF12 | Partially fixed | Interface is internal and no longer normative. D5's list still omits handler construction and captures and props taken as one descriptor; the test's `node` sites include block bodies (README "Meter reports"), which D5 does not list as hole bodies. |
| RF13 | Verified | Meter and `usage.fuel` only on return; a throw leaves `meter` empty. Failure form is misdescribed (RF23). |
| RF14 | Partially fixed | `maxStackBytes` removed from the TS list. The reverse case is in D7 only, no hand-written test was added, and D7's "failures to report" disagrees with the deltas' MAY. |
| RF15 | Partially fixed | Module, entrypoint, arguments and script inputs stated. The root `environment` of a `program.json` entrypoint (17 of 449 have one) is not named for records in D8 or the TS delta. |
| RF16 | Verified | `live.ts`, `tables.ts`, `bodies.ts`; no `model.ts` (D1). |
| RF17 | Partially fixed | Task 2.5 measures and records the prepare phase; no bound is stated. |
| RF18 | Verified | Lines wrapped, link removed, `rust-ir-runtime` listed. The optional cross-reference was not added. |
| RF19 | Verified | No sink is normative (non-goals, open question 1). |
| RF20 | Verified | `session` entry holds the dependency; root entry keeps relative imports (D4, task 3.8). The bench is not covered (RF21). |

### RF21. The `renderOnce` bench workload cannot load the `session` entry where the bench runs

- **Severity:** Medium
- **Confidence:** High
- **Location:** tasks.md 5.1; design.md D4; proposal.md "Impact" (CI)
- **Problem:** D4 and the proposal say the bench keeps working because the root entry imports
  nothing new. Task 5.1 then adds a `renderOnce` workload to `runtime/typescript/bench`, which must
  import `dist/src/session/…`, and that imports `@nx-lang/value-stream`. The `runtime-performance`
  job installs nothing ("It needs Node and nothing else: every revision's build and corpus images
  are committed", `.github/workflows/build.yml:354-395`): there is no `node_modules`, and
  `packages/value-stream/dist` is not committed (`.gitignore:200`), so the import fails for the
  working tree in `run.mjs` and `compare.mjs`. For the base side `compare.mjs:130` extracts only
  `runtime/typescript/dist/src` into a temporary directory, so from stage 2 on the base's `session`
  entry cannot load either. This is RF20's second bullet moved from the root entry to the new
  workload. Also, `tsc` for `runtime/typescript` now needs `packages/value-stream/dist/src/index.d.ts`,
  so the command the CI message gives (`pnpm --filter @nx-lang/ir-runtime build`,
  `build.yml:292`) fails on a fresh checkout until the dependency is built.
- **Recommended fix:** Decide in D4 how the bench reaches the engine and add the tasks: either the
  job runs `pnpm install` and builds `@nx-lang/value-stream`, and `compare.mjs` also extracts or
  builds the base's dependency; or the `renderOnce` workload runs only in `run.mjs` under the
  workspace and is left out of the base comparison until that is done. Change the CI hint to
  `pnpm --filter @nx-lang/ir-runtime... build`.

### RF22. The value comparison is undefined, and the host form cannot carry what the records pin

- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md D3 ("pinned by the records"), D8; specs/typescript-ir-runtime/spec.md
  "TypeScript runtime renders a root once…" and "…passes the render-once conformance";
  specs/reactive-runtime/spec.md (ADDED)
- **Problem:** The records hold the value "in the goldens' tagged form", and `renderOnce` returns
  the canonical host form. The two are not comparable as they stand:
  - The tagged form tells an int from a float (`{ "int": "1" }`, `{ "float": "<hex>" }`,
    `packages/value-stream/src/mirror.ts:934-937`); the host form is one JavaScript number. A
    comparison on the returned value cannot see the difference open question 3 is about.
  - The tagged form numbers handler tokens by first appearance (`mirror.ts:961-967`,
    `crates/nx-value-stream/src/mirror.rs:249-260`), so no record pins the `token` string D3 says
    the records pin. Only a script's batch bytes hold real tokens, and scripts start components.
  - D8 names `readTagged` for scripts only. For records it says the runner "compares the value"
    without saying it reads the engine's mirror, which `renderOnce` does not return.
  - "The value SHALL equal the value Rust's `render_once` returns" cannot be tested: Rust returns
    an `NxValue` from `read_value`, which no fixture records, and the scenario "Records hold the
    rendered value" says the record holds "the value `render_once` returned" while the requirement
    says the tagged form (`read_tagged`), which `Rendered` does not carry (`mod.rs:1389-1394`).
- **Recommended fix:** Define the record comparison on the tagged read of the first batch: the
  runner calls an internal entry that returns the batch (or the mirror) with the value, and
  compares `readTagged()` with the record. State the host form as a fixed conversion of that read,
  tested by hand-written cases for the `token` string and numbers. Reword the scenario to "the
  tagged read of the first batch", and say the Rust runner reads it from the batch, not from
  `Rendered.value`.

### RF23. The recorded failure form is `code`, with `:limit` only for a resource limit

- **Severity:** Low
- **Confidence:** High
- **Location:** specs/reactive-runtime/spec.md (ADDED, "the failure as `code:limit`");
  specs/typescript-ir-runtime/spec.md conformance requirement; design.md Context, D6, D8
- **Problem:** The Rust runner writes `code:limit` only when the diagnostic has a limit and the
  bare code otherwise (`session/model.rs:253-259`). Of the 29 recorded failures, 28 are bare codes
  (`nx-ir-constraint` 11, `nx-ir-division-by-zero` 7, and others) and one is
  `nx-ir-resource-limit:maxCallDepth`. The new normative text describes every failure as
  `code:limit`.
- **Recommended fix:** Write "the failure as its diagnostic code, followed by `:` and the limit's
  name for a resource limit" in the two requirements and in D8.

### Verdict after verification

The revision fixes what made the first version unacceptable (RF1, RF3, RF7, RF9, RF20) and is
close. Before acceptance: define the value comparison (RF22, with RF6), decide how the bench loads
the `session` entry (RF21), and settle the small gaps in RF2, RF5, RF8, RF14 and RF15. RF11 waits
on the owner's answer to open question 3.

## Fixes, round 2 (Opus, 2026-12-09)

| ID | Fix |
| --- | --- |
| RF2 | D3: "keeping nothing beyond the call (Rust's `keeping` flag off)"; stage 2 keeps `renderOnce` equal to `start`'s first batch. |
| RF5 | Link pairs under `specs/ir-templates/refused/link/` (D2, task 2.1, 2.4). |
| RF6, RF22 | Conformance compares the mirror's tagged read of the TypeScript batch with the recorded tagged value; the host form is lossy by design and tested by hand-written cases; tokens in records numbered by first appearance; TS delta's equality restated on the tagged read; README task fixes "lifecycle start". |
| RF8 | Scenario for `maxComponentDepth` in the TS delta. |
| RF11 | Option (a) restated: only integral floats within ±2^53 become ints; ints stay ints; `-0.0`, NaN, infinities stay floats; deltas added before implementation; task 4.2 goldens include `-0.0`, NaN and a float beyond 2^53. |
| RF12 | D5 list adds block and row bodies, handler construction and captures, props taken as one descriptor; the test checks hole sites and node sites of listed computations. |
| RF14 | D7: both outcomes are allowed (MAY); a hand-written unbounded-recursion test. |
| RF15 | Root `environment` from `program.json` used for records (D8, TS delta). |
| RF17 | Over 10% slower prepare needs a stated reason (D2, task 2.5). |
| RF21 | `runtime-performance` builds value-stream first; `compare.mjs` supplies its `dist` for both revisions and skips the workload on a base without the entry (D4, task 5.1, proposal Impact). |
| RF23 | Failure form: the code, plus `:` and the limit's name when the diagnostic names one (D6, D8, deltas). |
| Nits | Allocator is `NodeRuns` held in `live.rs` (D3, task 3.4); `wideInteger` is an entry of the `held` record (D8). |

## Verification, round 2 (Fable, 2026-12-09)

Checked only the nine partly fixed findings, RF21-RF23 and the two nits against the revised files
and the code. `openspec validate add-typescript-render-once --strict` (CLI 1.2.0) passes. Every
requirement's first line holds `SHALL`. The only line over 120 characters is
`specs/typescript-ir-runtime/spec.md:159`, copied unchanged from the main spec (`spec.md:1249`).
Round 2 added one false claim about the code (RF2), one mismatch between design and tasks (RF12)
and one between design and a delta (RF24).

Counts: 7 verified, 7 partially fixed, 0 not fixed. One new finding (RF24). Everything left is a
wording or one-line fix; none changes what stage 1 builds.

| ID | Status | Note |
| --- | --- | --- |
| RF2 | Partially fixed | The stage 2 duty is stated (D3). But D3 now says holes are evaluated with "Rust's `keeping` flag off", which is false: `render_once_reported` passes `true`, as `start` does (`session/mod.rs:1372-1380`, `438-446`; the flag picks `Machine::for_engine_keeping`, `mod.rs:78-82`). Say "with the same build as `start`, and the live tree and tables dropped when the call returns". |
| RF5 | Partially fixed | Link pairs are in D2 and tasks 2.1, 2.4, and the TypeScript linker has `allowVersionMismatch` (`index.ts:1197`). The `ir-templates` delta does not mention them and its scenario contradicts them (RF24). |
| RF6 | Verified | Comparison is defined on the tagged read (D8, TS delta); records are for function entrypoints; task 5.2 fixes the README's "lifecycle start". |
| RF8 | Verified | Scenario "Component nesting is bounded" matches the guard (`session/place.rs:1773`, `>=` against 100). |
| RF11 | Verified | Option (a) is restated so an `i64` stays an int; task 4.2 goldens cover `-0.0`, NaN and a float beyond 2^53; deltas are promised before implementation. The TypeScript evaluator already keeps `-0` out of ints (`index.ts:7680`). The choice waits on the owner. |
| RF12 | Partially fixed | D5's list now has handlers, captures, props and block and row bodies. Task 4.4 still says "every `hole` and `node` site", while D5 limits the test to `node` sites of listed computations; and the list still omits four of the README's `node` site kinds (a sequence element, a provide body, a component's or the root's body, an `envContent` node; `specs/value-stream/README.md:210`). Complete the list and make task 4.4 say what D5 says. |
| RF14 | Partially fixed | `maxStackBytes` is gone and D7 states both directions. D7 credits both to "the deltas' MAY", but both deltas' MAY cover only a call Rust ends with `maxStackBytes`; the reverse rests on the existing engine-limit requirement (`typescript-ir-runtime/spec.md:1093-1096`) and is at odds with the `reactive-runtime` delta's "SHALL match the render-once records". D7's hand-written test has no task and no scenario (task 4.5 covers scenarios only). |
| RF15 | Verified | Root `environment` from `program.json` is in D8 and the TS delta, as the Rust runner reads it (`session/model.rs:492-499`). |
| RF17 | Verified | 10% bound in D2 and task 2.5; the harness has a `prepare` phase (`bench/core.mjs:116`). |
| RF21 | Verified | D4, task 5.1 and the proposal cover the job, `compare.mjs` and a base without the entry. Nits: the build hint D4 means is printed by the build job's verify step (`build.yml:292`), not by `runtime-performance`, and no task changes it; the job's comment "needs Node and nothing else" (`build.yml:359`) becomes false and the job needs `pnpm install`. |
| RF22 | Partially fixed | The comparison is the tagged read on both sides, and the host form is said to be lossy. Left: the `reactive-runtime` scenario still says the record holds "the value `render_once` returned" (an `NxValue`; `Rendered` carries no batch or tagged read, `mod.rs:1389-1394`), and task 4.1 does not say how the Rust runner gets the tagged read; D3's "hand-written cases" for the host form (the `token` string, numbers) have no task or scenario. |
| RF23 | Partially fixed | Both deltas, D6 and D8 are right. design.md Context (line 25) still says "a failure as `code:limit`". |
| Nit: allocator | Verified | `NodeRuns`, held in `live.rs` (`session/live.rs:486`), in D3 and task 3.4. |
| Nit: `wideInteger` | Partially fixed | D8 now says "the `host-values` script's `held` record's `wideInteger` entry". It is the entry `main.nx::held#wideInteger` of the render-once record `render-once/host-values.json` (line 103); the `host-values` script (`runtime/host-values/main.nx--Counter`) has no such case. |

### RF24. The `ir-templates` delta does not hold the link pairs, and its scenario refuses them at prepare

- **Severity:** Low
- **Confidence:** High
- **Location:** specs/ir-templates/spec.md "A reader validates the templates section" (the paragraph
  on `specs/ir-templates/refused/` and the scenario "The TypeScript runtime refuses a section the
  Rust reader refuses"); design.md D2; tasks.md 2.1, 2.4
- **Problem:** Round 2 puts the link pairs under `specs/ir-templates/refused/link/` (D2, task 2.1).
  The delta's paragraph still describes that directory as "the malformed sections the Rust tests
  refuse" which "both readers SHALL refuse", and the scenario says that for "any image under
  `specs/ir-templates/refused/`" `prepareNxIrModule` SHALL throw. The images of a link pair are
  well formed: each prepares, and only linking fails, with `nx-ir-templates-link`
  (`crates/nx-ir-runtime/src/program.rs:92-93`). Read as written, the scenario fails on every file
  under `link/`. The delta also does not say that a pair is linked with the version check off
  (`allow_version_mismatch`, as the Rust test does at
  `crates/nx-codegen/src/ir_templates_tests.rs:1508`), without which linking fails for the version
  first.
- **Recommended fix:** In the delta, add a sentence for the link pairs (kept under
  `specs/ir-templates/refused/link/`, named in `refused.json` with the entry module, linked with
  the version check off, and refused by both runtimes at link with `nx-ir-templates-link`), limit
  the existing scenario to the images outside `link/`, and add a scenario for a pair in the
  TypeScript runtime (`linkNxIrProgram` with `allowVersionMismatch`).

### Verdict after round 2

Ready for the owner once the wording fixes above are made: correct the `keeping` claim (RF2), add
the link pairs to the delta (RF24), align task 4.4 with D5 (RF12), give D7's and D3's hand-written
tests a task (RF14, RF22), and fix the three stale phrases (RF22 scenario, RF23 Context line, the
`wideInteger` reference). Open question 3 is the owner's.

## Fixes, round 3 (Opus, 2026-12-09)

| ID | Fix |
| --- | --- |
| RF2 | D3 now says holes keep derived results for the call as `start` does; both pass the same `keeping` flag. |
| RF5, RF24 | `ir-templates` delta: link pairs under `refused/link/`, linked with the version check off, refused with `nx-ir-templates-link` by both runtimes (new scenario); the prepare scenario excludes `link/`. |
| RF12 | D5 names every `node`-site block kind from `specs/value-stream/README.md`; task 4.4 matches D5. |
| RF14 | D7: Rust-`maxStackBytes` case is the deltas' MAY; the reverse is the existing `engine` limit, not a conformance case; hand-written test is task 4.4a. |
| RF22 | Records hold a `HostMirror` tagged read of `Session::start`'s first batch (task 4.1, D8, reactive-runtime scenario); host-form cases are task 4.4a. |
| RF23 | Context's failure form corrected. |
| Nits | `wideInteger` named as the render-once entry `main.nx::held#wideInteger`; D4 and task 5.1 name the build job's verify-step hint and the `runtime-performance` comment. |

## Verification, round 3 (Fable, 2026-12-09)

Checked only the six partly fixed findings, RF24 and the nits of round 2 against the revised files
and the code. `openspec validate add-typescript-render-once --strict` (CLI 1.2.0) passes. Every
requirement's first line holds `SHALL`. The only line over 120 characters is still
`specs/typescript-ir-runtime/spec.md:159`, copied unchanged from the main spec. Round 3 added no
contradiction between the files. It carried one wrong job name into D4 and task 5.1, which came
from my round 2 note (RF25).

Counts: 8 verified, 1 partially fixed, 0 not fixed. One new finding (RF25), a wording fix.

| ID | Status | Note |
| --- | --- | --- |
| RF2 | Verified | D3 says holes keep derived results for the call as `start` does. Both calls pass `true` for `keeping` (`session/mod.rs:443`, `1377`), and the main spec says the same (`reactive-runtime/spec.md:19-21`). |
| RF5, RF24 | Verified | The `ir-templates` delta keeps link pairs under `refused/link/`, links them with the version check off and refuses them with `nx-ir-templates-link`; the prepare scenario excludes `link/`; the new scenario covers both runtimes. It agrees with D2 and tasks 2.1, 2.4. |
| RF12 | Verified | D5 names the README's six `node`-site block kinds (`specs/value-stream/README.md:210`), with the override as its own item. Task 4.4 says what D5 says. |
| RF14 | Verified | D7 credits only the Rust-`maxStackBytes` case to the deltas' MAY, which is what both deltas say; the reverse is the existing `engine` limit and is said not to be a conformance case. The hand-written test is task 4.4a. |
| RF22 | Verified | The `reactive-runtime` scenario, D8 and task 4.1 record a `HostMirror` tagged read of `Session::start`'s first batch. The runner's file already starts a session and reads the mirror for each entry (`session/model.rs:291`, `343`), and `read_tagged` exists (`nx-value-stream/src/mirror.rs:249`). Host-form cases are task 4.4a. |
| RF23 | Verified | Context (design.md:24-25) gives the code, with `:` and the limit's name when the diagnostic names one. No `code:limit` is left in the change. |
| Nit: `wideInteger` | Verified | D8 names the render-once entry `main.nx::held#wideInteger` of `render-once/host-values.json` (line 103). |
| Nit: D4 CI wording | Partially fixed | The line numbers are right (`build.yml:292`, `:359`) and task 5.1 covers both edits. The job is misnamed (RF25). |

### RF25. D4 and task 5.1 place the verify step in "the build job"; it is in the `rust` job

- **Severity:** Low
- **Confidence:** High
- **Location:** design.md D4 (line 132); tasks.md 5.1
- **Problem:** The step "Verify the committed TypeScript runtime build is current"
  (`.github/workflows/build.yml:288-296`) is a step of the `rust` job (`build.yml:223`). The
  workflow also has a job named `build` (`build.yml:29`), which has no such step. D4 calls the same
  job "the Rust job" five lines earlier (design.md:124), so the text now names one job two ways,
  and task 5.1 sends the implementer to the wrong job. My round 2 note on RF21 used "the build
  job's verify step", and round 3 copied it. D4's sentence is also in the present tense ("prints
  build instructions that name the dependency's build first"), though the hint today names only
  `pnpm --filter @nx-lang/ir-runtime build` (`build.yml:292`).
- **Recommended fix:** In D4 and task 5.1, write "the Rust job's verify step", and in D4 say the
  hint "is changed to name the dependency's build first".

### Verdict after round 3

Ready for the owner. RF25 is a two-line wording fix and changes nothing that is built. Open
question 3 is the owner's.

## Fixes, round 4 (Opus, 2026-12-09)

| ID | Fix |
| --- | --- |
| RF25 | D4 and task 5.1 name the Rust job's verify step, and D4 says its build hint is changed to name the dependency's build first. |

## New Findings Discovered During 2026-12-09 12:10 Review (implementation, Opus)

### Scope

**Reviewed artifacts:** proposal.md, design.md (with its *As built* notes), tasks.md, the five spec
deltas.  
**Reviewed code:** the branch against its merge base with `origin/main` (`0e8d4fb`):
`runtime/typescript/src/**` (the split, `templates.ts`, `construct.ts`, `src/session/*`),
`build.mjs`, the committed `dist`, `test/*.mjs`, `bench/*`, `.github/workflows/build.yml`,
`crates/nx-value-stream` (`float_as_int`, the reference producer), `crates/nx-ir-runtime/src/session`
(`render_once`, `place.rs`, `encode.rs`), the docs and the corpus changes.

**What was run:**

- `cd runtime/typescript && pnpm test`: passes (2,615 `ok` lines, none `not ok`); the render-once
  runner reports every record and script start equal, with an empty expected-differences list.
- `cargo test -p nx-value-stream -p nx-ir-runtime --features nx-ir-runtime/metered`,
  `cargo test -p nx-codegen ir_templates`,
  `cargo test -p nx-api --features metered --test codegen_parity ir_session`: all pass.
- `openspec validate add-typescript-render-once --strict`: valid.
- **Committed `dist`:** moved `runtime/typescript/dist` aside, ran `node build.mjs`, and
  `diff -rq` against the committed copy and `git status --ignored` are both empty. The root entry
  imports nothing; the guarded and metered bundles import only `../index.js` (`$internals`) and
  `@nx-lang/value-stream`, so one `NxIrImage` and one evaluator are shared. The guarded bundle has
  no `flushes`, no event-name table and an empty `report` method.
- **Differential sweep of the templates reader, the link checks and the first batch.** Every cell
  of the templates section of every corpus image (no size cap) was overwritten with
  0, 1, 2, 0xffffffff, 0x7ffffff0, 0x40000000, 0x80000000, and with the cell ±1: 363,861 images.
  Each was prepared, linked with the program's intact modules and, where it linked, `Session::start`
  / `$session.render` run for every argument-less entrypoint of the module. Rust (a scratch binary
  over the workspace crates) and TypeScript gave identical outcomes on every image: 354,706 refused
  with `nx-ir-templates`, the same link refusals, and the same batch hash or failure code and limit
  for every render. No non-`NxIrRuntimeError` was thrown.
- **Hand-written parity probes** (compiled with `nxlang codegen --target nx-ir`, rendered by both
  runtimes, comparing batch bytes, fuel and failure code and limit): Q3 cases (`1`, `1.0`, `3.5`,
  `n / 2.0`, `-0.0`, `+inf`, `1.0e300`, an integral float at `object` fields, a generic `T=float64`
  field, lists in `object`), components in a `for`, duplicate keys, and each of `maxFuel`,
  `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`, `maxBatchCells`: all byte-identical,
  with equal fuel and equal failures, except RF27.

### ✅ Verified - RF26 The `runtime-performance` job never times `renderOnce`: the working tree's session entry cannot resolve `@nx-lang/value-stream`
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The job installs with `pnpm install --frozen-lockfile --filter @nx-lang/value-stream`
  (`.github/workflows/build.yml:385`). That links no `node_modules` into `runtime/typescript`, so
  `runtime/typescript/dist/src/session/index.js` cannot import `@nx-lang/value-stream`.
  `compare.mjs:138-146` gives a `node_modules` only to the base revision's temporary copy, and
  `bench/runtime.mjs` swallows the import error. Reproduced in a fresh worktree of `HEAD` with the
  job's two commands, then `node runtime/typescript/bench/compare.mjs --base origin/main`. It
  prints "The session entry of …/runtime/typescript/dist/src could not be loaded … Cannot find
  package '@nx-lang/value-stream'", and every `render` row is "not comparable: the working tree's
  runtime has no renderOnce". `run.mjs` ("Time every call") loads the same `dist` and is affected
  the same way. D4 and task 5.1 say both revisions get the dependency. The `renderOnce` workload
  added for this change is never measured in CI, and nothing fails.
- **Recommendation:** Install with `--filter "@nx-lang/ir-runtime..."`, which links the
  dependency into the runtime package and builds it. Alternatively, have `compare.mjs`/`run.mjs`
  give the head side the same temporary `node_modules`. Make a head side whose `session` entry
  exists but fails to load a failure of the job, not a warning.
- **Fix:** The job installs with `--filter "@nx-lang/ir-runtime..."`, which links
  `@nx-lang/value-stream` into the runtime package, and then builds it (`build.yml:387-388`).
  `loadSide` returns a `problem` for a build whose `session` entry is there and does not load, and
  `run.mjs` and `compare.mjs` print it and exit with 2, for either side (`bench/measure.mjs`,
  `bench/runtime.mjs`). Checked with a copy of `dist` that has no `node_modules`: `run.mjs` exits
  with 2 and names the package it could not find. (`ce8dcff`)
- **Verification:** In a fresh worktree of `bea655b`, the job's two commands
  (`pnpm install --frozen-lockfile --filter "@nx-lang/ir-runtime..."`, then the value-stream
  build) link `runtime/typescript/node_modules/@nx-lang/value-stream`, and the working tree's
  `dist/src/session/index.js` loads and exports `renderOnce`. `compare.mjs --base origin/main`
  then times every `render` row on the head side (the rows are "not comparable" only because the
  base has no `renderOnce`). With the link removed, `run.mjs` and `compare.mjs` both exit with 2
  and print the missing package. The job comment matches. Verified.

### ✅ Verified - RF27 `renderOnce` fails with `nx-ir-resource-limit`/`engine` for a non-integral number at an `int` field, where Rust writes a float
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `writesAsInt` returns `true` for any number when the hint is `DECLARED_INT`
  (`runtime/typescript/src/session/schema.ts:72-78`), and `numberValue` then calls `BigInt(value)`
  (`src/session/encode.ts:68-69`). That throws a `RangeError` for `1.5`, `Infinity` or `NaN`, which
  the evaluator reports as the engine limit. Rust passes a `Value::Float` at any hint through
  `float_as_int` and writes a non-integral float as a float (`crates/nx-ir-runtime/src/session/
  place.rs:803`). Neither runtime's host reading refuses a fraction at an `int` parameter
  (`evaluateFunction` returns it). Failing case, run in both runtimes:
  `type R = { a:float64 b:int c:object }`,
  `let rec(x:float64, y:int) = { <R a={x} b={y} c={x} /> }`, arguments `{ "x": 3, "y": 1.5 }`.
  Rust `render_once` returns fuel 1, and the batch holds `b` as
  `{"float":"3ff8000000000000"}`. TypeScript `renderOnce` throws `nx-ir-resource-limit`, limit
  `engine`, "The number 1.5 cannot be converted to a BigInt because it is not an integer". TS
  `evaluateFunction(rec, [3, 1.5])` returns `b: 1.5`. The outcome differs, and the diagnostic
  wrongly blames an engine limit. The batch-parity requirement and D3 do not allow this, and it is
  not among the divergences `docs/nx-ir-format.md` lists.
- **Recommendation:** At an `int` hint write an int only for a safe integer (or a `bigint`), and a
  float otherwise. This is what Rust writes for every value a JavaScript number can hold, short of
  the documented wide-integer case. Add the case to `test/session.test.mjs`, and to the corpus if
  Rust's behavior is meant to be pinned.
- **Fix:** `writesAsInt` answers `Number.isInteger(value)` at an `int` position, so a
  fraction, NaN or an infinity there is written as the float it is, and an integral number as an
  int whatever its size and its sign of zero (`src/session/schema.ts`). The case is in the corpus
  for both runtimes: `host-values` gains `typedFields(whole:int, real:float64)` with the cases
  `ints` and `fraction` (`[1.5, 3]`), whose render-once record, written by Rust and compared by the
  TypeScript runner, holds `whole` as `{"float":"3ff8000000000000"}` with fuel 1
  (`specs/value-stream/render-once/host-values.json`). `session-encode.test.mjs` checks the rule at
  an int position for `1`, `-0`, `2^60`, `1.5`, NaN and the infinities. (`3c18ec7`) That commit
  left the reference producer's goldens stale, which failed
  `cargo test -p nx-value-stream --test goldens`; they are regenerated in `7ded167`.
- **Verification:** Re-ran the probe in both runtimes. The review's `rec(x:float64, y:int)` with
  `{ "x": 3, "y": 1.5 }`: TypeScript `renderOnce` now returns `b` as `1.5` (it threw
  `nx-ir-resource-limit`/`engine` at `e94a8b7`). For Rust, temporary
  `typedFields` cases were added to the corpus, recorded by Rust (`NX_UPDATE_CORPUS=1`), compared
  by the TypeScript runner and then reverted: `1.5` and `-2.25` give `{"float":…}` with fuel 1 in
  both, `4.0` gives the int `4` in both, and `-0.0` gives the int `0` in both. The committed
  `fraction` case passes in `pnpm test`, and the producer goldens pass. The fractional case this
  finding names is fixed. The fix keeps an integral number beyond `2^53` as an int, where the
  recommendation said a safe integer only; that case is RF34.

### ✅ Verified - RF28 A render refused for its options leaves the previous `usage.fuel` and `meter` report in place
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `render` reads the limits (`src/session/index.ts:74`) and clears `meter` (`:75`)
  before `evaluate` (`:90`), which is where `usage` is cleared. With `usage = { fuel: 99 }` and
  `maxFuel: -1`, the call throws `nx-ir-options` and `usage` still holds `{ fuel: 99 }`. With a
  `meter` filled by an earlier successful render and `maxFuel: -1`, `meter.sites` is still
  there after the refusal. The value APIs clear `usage` even when they refuse options
  (`evaluateFunction(…, { maxOperations: -1, usage: { operations: 5, fuel: 3 } })` leaves `{}`).
  The README says "a render that throws leaves the object empty", and the delta says a call that
  throws leaves `meter` empty.
- **Recommendation:** Remove `usage.fuel` and the meter's members first, before any option is
  validated, or validate the session limits inside `evaluate`. Add the two cases to
  `session-meter.test.mjs`.
- **Fix:** `render` clears `meter` and reads the limits inside a `try`, and a call refused
  there removes `operations`, `inputSize` and `fuel` from `usage` and `sites` and `flushes` from
  `meter` before it throws (`src/session/index.ts`, `dropReports`). `session.test.mjs` has the
  cases: a refused limit after a render that reported leaves both objects empty, a refused `meter`
  leaves `usage` empty, and the guarded build clears `usage` the same way. (`c27ba7e`)
- **Verification:** `render` now reads the meter and the limits inside a `try` whose `catch`
  calls `dropReports` (operations, inputSize and fuel from `usage`; sites and flushes from `meter`
  in the metered build) before rethrowing; every later refusal is inside `evaluate`, which clears
  `usage` itself. `session.test.mjs` "a render refused for its options leaves no earlier report"
  covers a refused limit after a reported render, a refused `meter`, and the guarded build; it
  passes in `pnpm test`. Verified.

### 🟢 Accepted - RF29 Prepare is over D2's 10% bound, linking is slower too, and no reason is stated in the PR
- **Severity:** Medium (owner decision, as D2 requires)
- **Confidence:** High for the direction, Medium for the exact ratios (one local run of
  `node bench/compare.mjs --rounds 5 --samples 30` against `0e8d4fb`, Node 22, 4 of 5 rounds
  agreeing on every row named)
- **Evidence:**

  | Step | Base | Now | Ratio |
  | --- | --- | --- | --- |
  | large-catalog / prepare / 2 images, warm | 837 µs | 1.00 ms | 1.22x |
  | large-catalog / prepare / 2 images, cold | 11.2 ms | 15.4 ms | 1.50x |
  | question-flow / prepare / 4 images, warm | 499 µs | 798 µs | 1.65x |
  | question-flow / prepare / 4 images, cold | 7.22 ms | 12.7 ms | 1.76x |
  | large-catalog / link, warm | 514 ns | 780 ns | 1.22x |
  | large-catalog / link, cold | 423 µs | 4.26 ms | 10.06x |
  | question-flow / link, cold | 364 µs | 1.97 ms | 5.40x |
  | question-flow / initialize / Flow, warm (unlimited, limited) | 17.0, 17.9 µs | 22.3, 24.1 µs | 1.26x, 1.20x |

  D2 says a prepare slowdown over 10% needs a stated reason in the PR before it merges, and
  task 2.5 is checked. The PR body (nx-lang/nx#104) still describes the proposal "with no code
  yet" and records no measurement. The cold link cost (the template link checks compiled and run
  in a fresh isolate) and the 20-26% slower `initializeComponent` are on the value-evaluation path
  that hosts which never render pay. The initialize row may be the evaluator's new engine hooks
  (D4 *As built*).
- **Recommendation:** Owner to accept or reject the cost with these numbers. If it is accepted, state
  the reason in the PR as D2 requires. If not, candidates are validating the section lazily (on the
  first link or `renderOnce`) or caching the link checks per module pair.
- **Status:** Open for the owner's decision. The checks were made cheaper where a profile showed
  a cost, and the cost that remains is the checks themselves.
  - *What changed.* A check of one image's templates allocated more than thirty typed arrays
    outside the engine's heap, each costing about what checking a small template does. The reader
    and the link checks now take the buffers of the check before them (`ee7d17c`).
  - *Measured*, against the merge base's build (`0e8d4fb`) on a shared container whose rounds
    disagree by up to a factor of two. `node bench/compare.mjs --base-runtime <base> --report-only`,
    7 rounds of 40 samples, three runs now and two of the reviewed build (`e94a8b7`); each cell is
    the range of the runs' medians:

    | Step | Reviewed | Now |
    | --- | --- | --- |
    | large-catalog / prepare, warm | 1.16x to 1.30x | 1.02x to 1.35x |
    | large-catalog / prepare, cold | 1.07x to 1.49x | 1.25x to 1.40x |
    | question-flow / prepare, warm | 1.54x to 1.58x | 1.55x to 1.95x |
    | question-flow / prepare, cold | 1.87x to 2.22x | 1.58x to 1.90x |
    | large-catalog / link, cold | 14.8x to 15.8x (4.95 to 6.37 ms) | 12.9x to 13.5x (4.61 to 5.30 ms) |
    | question-flow / link, cold | 6.2x to 7.6x (2.16 to 2.51 ms) | 5.6x to 7.4x (2.09 to 2.69 ms) |
    | link of the same modules again, warm | 1.00x to 1.43x (under 1.4 µs) | 0.87x to 1.27x (under 1.3 µs) |
    | question-flow / initialize, warm | 1.02x to 1.07x | 0.85x to 1.58x |
    | load of the runtime module | 1.14x to 1.17x | 1.08x to 1.23x |

    The harness cannot tell the reviewed build from this one on this machine (head to head, no
    prepare, link or initialize row is named in either direction). Timed in one process in
    alternating blocks, taking the fastest block: prepare of `question-flow` is 457 µs at the
    base, 788 µs as reviewed and 756 µs now (1.72x to 1.65x); of `large-catalog` 930 µs, 1.50 ms
    and 1.42 ms (1.61x to 1.53x). A link of modules not linked before, in a warm isolate, is 5 µs,
    222 µs and 191 µs for `question-flow` and 3 µs, 672 µs and 572 µs for `large-catalog`.
    `initializeComponent` is 17.6 µs at the base, 18.3 to 18.5 µs as reviewed and 18.4 to 18.6 µs
    now, 1.04x to 1.06x and not the 1.2x of the review's run. `node bench/run.mjs` now: prepare
    866 µs (`question-flow`) and 1.24 ms (`large-catalog`) warm, 16 to 17 ms cold; link 2.5 ms and
    4.9 ms cold.
  - *Where the time is.* The section's checks are 28% of a `question-flow` prepare, and their
    profile is flat: no line is over 1.1% of the prepare. They are not the whole difference from
    the base: by the alternating-block numbers above (457 µs to 756 µs) the difference is 40% of
    the prepare, so the checks are about seven tenths of it and the profile does not attribute
    the rest. (Corrected after round 5's verification: this sentence said the checks were "the
    whole difference from the base".)
    The link checks run the reader's checks again for the templates that hold a node of a linked
    declaration, and describe each linked declaration they name: 62 declarations and 2,847 fields
    for `large-catalog`, 41 and 235 for `question-flow`. Reading a field's type only when a check
    asks for it, and a union's cases only when one is named, was tried and measured no faster, so
    it is not in the change. A module that passed against the same modules is already not checked
    again (`checkedTemplates` in `src/link.ts`).
  - *What remains for the owner.* D2's 10% bound on prepare is not met and will not be by tuning:
    meeting it needs the checks to cost a quarter of what they do. Either accept prepare at 1.2x to
    1.9x and a first link at 0.2 to 0.7 ms warm and 2 to 5 ms cold, and state the reason in the PR
    as D2 requires (the reason and the numbers are in D2, *As measured*), or change what D2
    decides: check the section at the first link or `renderOnce` and not at prepare, or leave the
    link checks out when the linked module's version is the one recorded. Both change the specs'
    requirements, and the second changes Rust too, so neither is made here. The PR body still
    records no measurement.
- **Verification (status note only, left Open as asked):** The note and D2's *As measured*
  agree: the warm and cold prepare ranges, the first-link times (191 µs and 572 µs warm, 2.1 to
  2.7 ms and 4.6 to 5.3 ms cold, and their ratios), the alternating-block prepare ratios
  (788/457 = 1.72, 756/457 = 1.65, 1.50/0.93 = 1.61, 1.42/0.93 = 1.53) and `initializeComponent`
  at 4 to 6% (18.4 to 18.6 against 17.6 µs). `ee7d17c` and `checkedTemplates` in `src/link.ts`
  are as described. One sentence does not add up: the note says the section's checks are 28% of
  a `question-flow` prepare, "which is the whole difference from the base", but its own
  alternating-block numbers (457 µs to 756 µs) put the difference at 40% of the prepare. D2 does
  not repeat that claim. The numbers were not re-measured here. The PR body still records no
  measurement, as the note says. Still Open for the owner.
- **Verification, round 6 (status note only, left Open as asked):** The corrected sentence adds
  up: (756 − 457) / 756 = 40% of the prepare, and 28 / 40 is seven tenths. The rest of the note
  is unchanged, and D2 never made the claim. Still Open for the owner.

### 🟢 Accepted - RF30 `renderOnce` is 2-9 times slower than `evaluateFunction` on the same program, below the design's stated floor
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Design Non-Goals: "Speed beyond 'no slower than the value evaluator on the same
  program'". So that floor is a goal. Measured warm, 500 iterations after 200 of warm-up, guarded
  entry:

  | Program / root | `evaluateFunction` | `renderOnce` | Ratio |
  | --- | --- | --- | --- |
  | question-flow / definition | 0.228 ms | 0.578 ms | 2.5x |
  | large-catalog / root | 0.883 ms | 1.810 ms | 2.0x |
  | components / root | 0.007 ms | 0.064 ms | 8.7x |

  The harness agrees: large-catalog render 1.85 ms against evaluate 977 µs, and question-flow
  883 µs against 157 µs. One contributor in the guarded bundle: each hole run still builds its
  `sites` array and computes the site index. `holeRun` there is only the fuel charge, but the call
  sites in `dist/src/session/index.js` still build `{what:…, sites:[F]}` and `sites:[c]`, because
  the `body` descriptor of D5 carries them.
- **Recommendation:** Either profile and close the gap before archiving, or have the owner restate
  the non-goal, for example "within N times the evaluator" with the numbers above. Record it in the
  design either way.
- **Status:** Open for the owner's decision. The gap is smaller and is not closed.
  - *What changed.* Profiles of the three renders showed the time in encoding the batch and
    reading it back, not in the build. A typed array outside the engine's heap costs about 2 µs to
    allocate, and the cell writer allocated six for a batch of 156 cells: a writer now takes the
    cells of one that finished, encodes strings where they go and copies once. The mirror keys an
    instance's entries by number, gives a node one map and checks the end without copying its
    nodes. The session reads the mirror without a shape object for each field, and a string's id is
    one number (`0ec4228`, with a wire test of the reused writer in `c187cce`). The batch bytes,
    the fuel and the meter are unchanged: the render-once runner and the producer goldens pass. In
    the guarded bundle a hole run's site is the constant `NO_SITE`; the one-element `sites` array
    the review names is still built, and is not a cost a profile shows.
  - *Measured*, warm, guarded entry, each call in blocks after warm-up, the fastest block of 11,
    over 3 or 4 runs of each build:

    | Program / root | `evaluateFunction` | `renderOnce` as reviewed | `renderOnce` now |
    | --- | --- | --- | --- |
    | components / root | 2.6 to 3.0 µs | 26 to 28 µs, 9.6x to 10.6x | 16 to 17 µs, 5.7x to 6.1x |
    | question-flow / definition | 120 to 126 µs | 439 to 447 µs, 3.65x | 341 to 346 µs, 2.7x |
    | large-catalog / root | 795 to 836 µs | 1.16 to 1.19 ms, 1.4x | 1.00 to 1.11 ms, 1.25x to 1.4x |

    The harness, this build against the reviewed one (two runs of 7 rounds): the warm render is
    0.79x to 0.81x for `question-flow` and 0.74x to 0.93x for `large-catalog`, with rounds from
    0.5x to 1.8x. The review's own method (the median of 7 blocks of 500 after 200 calls) gives
    3.0x to 4.4x, 1.4x and 5.4x to 7.0x now against 3.0x to 3.4x, 1.7x and 6.8x to 9.1x for the
    reviewed build, and moves by a third between two runs of one build on this machine.
  - *Where the time is now* (`question-flow`): the build 34%, the encoder 24%, decoding the batch
    and applying it to the mirror 24%, the read under 10%. No function is over 5.2% of the render
    and no line over 2.5%, so there is no next single step.
  - *What remains for the owner.* A render does the evaluation's work and then encodes, applies
    and reads back, as D3 decides, so it stays slower than the evaluator while that holds; the
    small program is worst because a render defines its types and templates in each batch. Either
    restate the non-goal, for example "within 3 times the evaluator on the harness's programs, and
    within 10 µs of it on a program that small", or take the direct sink for in-process hosts,
    which D3 leaves to stage 2. The numbers are in D3, *As measured*; the non-goal's wording is not
    changed.
- **Verification (status note only, left Open as asked):** D3's *As measured* table is the
  note's table, and its profile split (the build a third, the encoder a quarter, decoding and
  applying a quarter, the read under a tenth, no function over 5.2%) matches the note. The ratios
  follow from the ranges given. The guarded bundle still builds one-element `sites` arrays
  (`sites:[F]`, `sites:[r]` in `dist/src/session/index.js`), as the note says. The non-goal is
  unchanged, as stated. A style nit: `design.md:151` is a 148-character prose line. The numbers
  were not re-measured here. Still Open for the owner.

### ✅ Verified - RF31 The root entry grew 71% gzipped over the change, but the design records only part B's 3.9 KB, and the PR records no sizes
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The root entry was minified with esbuild and gzipped at level 9 for each commit's
  committed `dist/src/index.js`. Merge base (`0e8d4fb`): 29,960 bytes. After part A's bundle
  (`3fd3e7d`, templates reader and `construct.ts`): 47,294. `HEAD`: 51,246. D4 *As built* gives
  only 46,994 to 50,913 "over part B", and the Risks list says the root entry is "3.9 KB more". The
  ~17 KB (+57%) that part A adds for every host, including those that never call `renderOnce`, is
  not stated anywhere. Task 5.1 ("Record the size … before and after in the PR") and task 2.5 are
  checked, but the PR body records neither.
- **Recommendation:** State the before and after for the whole change in D4 and the Risks list,
  and update the PR body with the sizes and the prepare measurement (RF29).
- **Fix:** D4 has a *Sizes* table: the root entry at the merge base (29,960, and 37,060
  for the four files it then was as one bundle), after part A (47,294), as reviewed (51,246) and
  after the review fixes (51,445), with the session bundles (22,928 guarded, 23,823 metered), each
  minified with esbuild and gzipped at level 9. It gives the growth file against file (72%) and
  like for like (14,385 bytes, 39%: 10.2 KB for part A's reader, resolver and link checks, 4.2 KB
  for part B's hooks), and the Risks list says the same. D2 and D3 have the measurements of RF29
  and RF30. (`cdac892`, and the commit that records these fixes) The PR body is not changed by
  this fix: it still describes the proposal, and the owner's update of it should take the sizes
  from D4 and the prepare and link numbers from D2.
- **Verification:** D4 has the *Sizes* table and the Risks list states the whole-change growth.
  Re-measured with the package's esbuild (`--minify --target=es2022`) and `gzip -9` on each
  committed `dist/src/index.js`: 29,777 at `0e8d4fb`, 47,009 at `3fd3e7d`, 50,928 at `e94a8b7`
  and 51,158 now. Each is about 285 bytes under the table (a different gzip build), and the
  differences agree within 30 bytes. The arithmetic holds: 51,445 − 37,060 = 14,385 (39%), and
  51,445 / 29,960 = 1.72. A small misattribution: "10.2 KB for part A … and 4.2 KB for part B's
  hooks" gives the hooks the 199 bytes the fixes added (the checks' kept buffers, part A's code);
  the table itself gives the hooks 3,952 bytes. Not worth reopening. The PR body is unchanged, as
  the fix says, and is left to the owner. Verified.
- **Fix (the misattribution noted above):** D4 and the Risks list now give 10.4 KB for part A's
  reader, resolver and link checks (10,234 bytes and the 199 the review fixes added for the
  checks' kept buffers) and 4.0 KB (3,952 bytes) for part B's hooks, where they said 10.2 KB
  and 4.2 KB. The "10.2 KB … 4.2 KB" in the fix note above is the split as it then stood. The
  148-character line of D3 is wrapped too.
- **Verification, round 6:** D4 and the Risks list say 10.4 KB and 4.0 KB; 10,234 + 199 = 10,433
  and 10,433 + 3,952 = 14,385, the like-for-like total. The D3 change is a reflow only (no word
  changed, RF30's text intact). Still Verified.

### ✅ Verified - RF32 The README says `maxBatchCells` counts 8-byte cells; a cell is 4 bytes
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `runtime/typescript/README.md:184` says "in 8-byte cells". Both runtimes count
  `bytes / 4` (`src/session/index.ts:101`; `crates/nx-ir-runtime/src/session/mod.rs:141`). The
  wire format is 32-bit cells.
- **Recommendation:** Write "in 4-byte cells", or "cells of the value stream" with a link to its
  format.
- **Fix:** The README says `maxBatchCells` counts 4-byte cells. (`6a22265`)
- **Verification:** `runtime/typescript/README.md:184` says "in 4-byte cells"; no "8-byte cell"
  remains outside this report. Verified.

### ✅ Verified - RF33 The "Component nesting is bounded" scenarios hold for Rust only in an optimized build
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The `typescript-ir-runtime` delta says a component rendering itself 101 levels deep
  under the defaults fails naming `maxComponentDepth` "as Rust's `render_once` does". The
  `rust-ir-runtime` delta's "A tree nested too deeply names its own limit" says the same of a
  session. `component <Deep n:int /> = { if n == 0 { <b /> } else { <i><Deep n={n - 1} /></i> } }`
  with `n = 101` and default options gives `maxStackBytes` in a debug build of the Rust runtime
  (the one `cargo test` runs in CI) and `maxComponentDepth` in a release build. TypeScript gives
  `maxComponentDepth` (`test/session.test.mjs:146`). The Rust test of the limit sets
  `max_component_depth: 5` (`crates/nx-api/tests/codegen/ir_session_tests.rs:795-810`), so nothing
  checks the scenario as written. This is the D7 direction that the deltas allow, but the scenario
  text asserts parity that the CI build of Rust does not have.
- **Recommendation:** Word the Rust half of each scenario for an optimized build or a raised
  `maxStackBytes`, or test it in Rust with `max_stack_bytes` raised.
- **Fix:** The two scenarios state the stack budget. The `rust-ir-runtime` scenario holds "under
  the default `maxComponentDepth` and a `maxStackBytes` the nesting stays within", and allows
  either limit under the default budget in a build whose levels use more stack. The
  `typescript-ir-runtime` scenario names `maxComponentDepth` with the value `100`, and says Rust
  fails the same way under a `maxStackBytes` the nesting stays within. A Rust test renders 100 and
  101 levels with the default `max_component_depth` and a raised `max_stack_bytes`, expects
  `maxComponentDepth` with the value 100, and under the default budget expects one of the two
  limits (`crates/nx-api/tests/codegen/ir_session_tests.rs`). (`7d47935`)
- **Verification:** Both scenarios now state the stack budget and agree with each other.
  `the_default_component_depth_is_a_hundred_where_the_stack_allows` renders 100 levels and fails
  at 101 with `maxComponentDepth`/100 under a raised `max_stack_bytes` (on a thread with a 256 MiB
  stack), and accepts either limit under the defaults; it passes in the debug build of
  `cargo test -p nx-api --features metered --test codegen_parity`. TypeScript's case in
  `session.test.mjs` passes. Verified.

### Questions

- RF29 and RF30 are the owner's call: accept the prepare, link and initialize cost and the
  render-to-evaluate ratio with these numbers, or ask for tuning before the change is archived.

### Summary

The engine's parity with Rust is strong. Every render-once record and session-script start
matches. A 363,861-image mutation sweep of the templates section gives identical refusals, link
refusals and first batches in both runtimes. Hand-written probes of the Q3 rule, the guards and keys
are byte-identical, and the committed `dist` is exactly what a clean build writes. The bundles
share one evaluator and the guarded one has no meter. Eight findings are open:

- One parity bug (RF27): a fractional number at an `int` field.
- A CI gap that leaves the new bench workload unmeasured (RF26).
- Two performance gaps against the design's own bounds (RF29, RF30).
- Report and documentation fixes (RF28, RF31, RF32, RF33).

## Verification, round 5 (Fable, 2026-12-09)

Checked against `bea655b`. Run:

- `cd runtime/typescript && pnpm test`: passes, no `not ok`.
- `cargo test -p nx-value-stream -p nx-ir-runtime --features nx-ir-runtime/metered`: passes.
- `cargo test -p nx-api --features metered --test codegen_parity`: 379 passed.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-render-once
  --strict`: valid.
- `pnpm -r build`, then `git status --porcelain --ignored runtime/typescript/dist`: empty.
- RF26 in a fresh worktree with the job's commands; the RF27 probe in both runtimes, with
  temporary corpus cases recorded by Rust and compared by the TypeScript runner, then reverted.

| ID | Result |
| --- | --- |
| RF26 | Verified |
| RF27 | Verified for the fractional case; the integral case beyond `2^53` is RF34 |
| RF28 | Verified |
| RF29 | Open for the owner; the status note is accurate except one sentence |
| RF30 | Open for the owner; the status note and D3 are accurate |
| RF31 | Verified, with a 199-byte misattribution noted |
| RF32 | Verified |
| RF33 | Verified |

## New Findings Discovered During 2026-12-09 14:05 Verification

### ✅ Verified - RF34 An integral number outside the 64-bit range at an `int` field is written wrapped, or fails as `nx-ir-templates`
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `writesAsInt` answers `Number.isInteger(value)` at an `int` position
  (`runtime/typescript/src/session/schema.ts`), and `numberValue` then writes `BigInt(value)`
  (`src/session/encode.ts:69`) whatever its size. A number at or beyond `2^63` is integral, so it
  reaches the encoder as an int that does not fit 64 bits. Probed with
  `type T = { whole:int }`, `let rec(y:int): T = { <T whole={y} /> }` and
  `let big(x:int): T = { <T whole={x * x} /> }`:

  | Call | TypeScript `renderOnce` | Rust `render_once` |
  | --- | --- | --- |
  | `rec`, `y = 1e20` | returns `whole: 7766279631452242000` (1e20 wrapped to 64 bits), no error | float `4415af1d78b58c40` (1e20) |
  | `rec`, `y = 1e300` | `nx-ir-templates`: "The rendered output is not a value stream: an int at cell 41 is 0, which is sent as a small int." | float `7e37e43c8800759c` |
  | `rec`, `y = 1.152921504606847e18` (`2^60` as a JSON float) | int | float `43b0000000000000` |
  | `big`, `x = 2^40` | `nx-ir-templates`, the same message | int `0` (wrapping multiply) |

  The Rust column for the host values is from temporary `typedFields` corpus cases recorded with
  `NX_UPDATE_CORPUS=1`, which the TypeScript runner then reported as 3 failures; the cases were
  reverted. `evaluateFunction(rec, [1e300])` returns `1e300`. So the TypeScript runtime returns a
  wrong value silently for `1e20`, and for larger numbers its encoder writes a batch its own
  reader rejects, reported as a malformed templates section, which blames the image.
  `docs/nx-ir-format.md` (*Rust runtime*) lists that TypeScript integer arithmetic loses
  precision past `2^53`, not a wrapped value or an `nx-ir-templates` failure. This is not a
  regression of the round-4 fixes: `e94a8b7` gives the same results for these four calls. RF27's
  fix kept "an integral number … as an int whatever its size", where RF27's recommendation said a
  safe integer only.
- **Recommendation:** At an `int` position write an int only for an integral number in the safe
  range, as `float_as_int` does for a Rust float, and a float otherwise. That matches Rust for
  every host-passed number and keeps the batch valid for a computed int past `2^53`, which the docs
  already list as a divergence. If an int is wanted there instead, refuse a number outside the
  64-bit range with a diagnostic that names the value (for example `nx-ir-number`), and never wrap
  it. Add `1e20` and `1e300` to the `typedFields` cases and a computed `int` past `2^63` to
  `session-encode.test.mjs`.
- **Fix:** `writesAsInt` answers true at an `int` position only for an integral number from
  `-2^53` to `2^53` (`runtime/typescript/src/session/schema.ts`), so `numberValue` never calls
  `BigInt` on a wider one: nothing wraps, and no host value is reported as `nx-ir-templates`.
  `-0` at an `int` position stays the int `0`. (`d6621a1`)
  - *What Rust does, and why.* Rust is unchanged; none of the four rows is a Rust bug.
    A host's float at an `int` parameter is bound by `normalize::integral`, which makes an
    integral float within `2^53 - 1` an `Int` (`4.0` is `4`, `-0.0` is `0`) and leaves every
    other float a float. The encoder then writes a float by `float_as_int`, which exempts only
    the `float` and `float32` positions: integral and within `±2^53` is an int, so `±2^53`
    are ints, and `2^53 + 2`, `2^60`, `1e20`, `1e300` and `1.5` are the floats the host passed.
    `x * x` with `x = 2^40` is the int `0` because `eval.rs` computes `mul` with `wrapping_mul`
    (`2^80 mod 2^64 = 0`), and an `Int` is written as an int at every position. That is the
    behavior `rust-ir-runtime`'s spec requires ("wrapping at 64 bits, where the TypeScript
    runtime … loses precision where arithmetic passes 2^53"), `primitive-type-names` defers
    checked arithmetic to a later change, and `docs/nx-ir-format.md` (*Rust runtime*) lists it.
    So TypeScript does not match that row, and cannot: it holds `2^80` as a number and writes
    the float `2^80`. The two agree for every number a host passes and for every computed int
    within the safe range.

    | Call | Rust | TypeScript now |
    | --- | --- | --- |
    | `rec`, `y = 1e20` | float `4415af1d78b58c40` | the same float |
    | `rec`, `y = 1e300` | float `7e37e43c8800759c` | the same float |
    | `rec`, `y = 2^60` as a float | float `43b0000000000000` | the same float |
    | `rec`, `y = ±2^53`, `4.0`, `-0.0` | ints `±9007199254740992`, `4`, `0` | the same ints |
    | `big`, `x = 2^26` | int `4503599627370496` | the same int |
    | `big`, `x = 94906266` | int `9007199326062756` | float `9007199326062756` (documented divergence) |
    | `big`, `x = 2^40` | int `0` (wrapping multiply) | float `2^80` (documented divergence) |

  - *Tests.* `host-values` gains the `typedFields` cases `wholeFloat`, `negativeZero`,
    `safeLimit`, `negativeSafeLimit`, `beyondSafe`, `twoToThe60`, `beyond64Bits` and `huge`,
    and the functions `squared` (case `safe`) and `negated` (case `zero`, which TypeScript
    computes as `-0`). They were recorded by Rust with the documented `NX_UPDATE_CORPUS=1`
    commands (`codegen_parity ir_corpus`, `every_corpus_root`, `session_scripts`, `goldens`) and
    the TypeScript corpus and render-once runners compare them. The corpus cannot hold a product
    beyond `2^53`, where the runtimes differ by design, so each runtime tests its own side:
    `a_computed_int_beyond_the_safe_range_is_a_wrapping_64_bit_int` and
    `a_float_a_host_passes_at_an_int_field_is_an_int_only_within_the_safe_range` in
    `crates/nx-api/tests/codegen/ir_session_tests.rs`, and "a whole number beyond 2^53 at an int
    field is the float it is, and never wraps" in `session.test.mjs`, which reads the batch's
    tag through a mirror. `session-encode.test.mjs` checks the rule up to `Number.MAX_VALUE`.
  - *Docs.* `docs/nx-value-stream.md` (*Values*) and `docs/nx-ir-format.md` (*Rust runtime*) say
    what each runtime writes at an `int` field, and `specs/value-stream/README.md` names the
    cases.
  - *Done in 16381207.* The `value-stream` delta says "at a typed position an int SHALL
    be written as an int and a float as a float", which reads as though a float at an `int` field
    stays a float. Neither runtime does that, and the reference producer does not either: all
    three write a float there by the untyped rule, as `reactive-runtime`'s delta says ("a
    position whose declared item type is not `float` or `float32`"). The sentence should name
    only `float` and `float32` as the positions where a float always stays one.
- **Verification:** `writesAsInt` (`src/session/schema.ts`) now refuses an int tag for any
  number that is not integral or is past `±2^53`, at every position but `float`/`float32`, and
  keeps `-0` an int only at an `int` position. Re-ran the round-5 probes against the built
  `dist` with a scratch script outside the repo (`$session.render`, the batch read through a
  `HostMirror`) on the `host-values` program: host `1e20`, `-1e20`, `1e300`, `2^60`, `2^63` and
  `2^53 + 2` are the floats `4415af1d78b58c40`, `c415af1d78b58c40`, `7e37e43c8800759c`,
  `43b0000000000000`, `43e0000000000000` and `4340000000000001`; `±2^53` are the ints
  `±9007199254740992`; `-0.0` is the int `0` and `4.0` the int `4`. No value wraps and none fails
  as `nx-ir-templates`, and each value equals `evaluateFunction`'s. Computed: `squared(2^26)` is
  the int `4503599627370496`; `squared(2^40)` is the float `2^80` (`44f0000000000000`) and
  `squared(94906266)` the float `9007199326062756`. On the Rust side, re-recording the corpus with
  `NX_UPDATE_CORPUS=1 cargo test -p nx-api --features metered --test codegen_parity` left the
  tree unchanged, so the new `typedFields`, `squared` and `negated` records (the same tags as the
  table above) are Rust's output; `a_computed_int_beyond_the_safe_range_is_a_wrapping_64_bit_int`
  passes with `squared(2^40)` as the int `0`. The 2^40 divergence is documented accurately: the
  `rust-ir-runtime` spec's one exception (integers outside the safe range wrap at 64 bits in Rust,
  lose precision in TypeScript) and `docs/nx-ir-format.md` (*Rust runtime*), which now names
  `2^40 * 2^40` as the int `0` in Rust and the float `2^80` in TypeScript, both match what each
  runtime does. `16381207` rewrote the `value-stream` delta's sentence: `float`/`float32` always
  float; at `int` an int is an int and a float is the int of its value when integral and within
  `±2^53` (`-0.0` as `0`), otherwise a float. That matches both runtimes and the records, so the
  *Not changed, for the owner* bullet above is now stale (the change was made). One sentence of
  the same paragraph still has no exception for a computed int beyond `2^53` (RF35). Nit:
  `docs/nx-value-stream.md` line 126, added by the fix, is 110 characters.

## Verification, round 6 (Fable, 2026-12-09)

Checked against `16381207`. Run:

- `cd runtime/typescript && pnpm test`: passes, no `not ok`.
- `cargo test -p nx-value-stream -p nx-ir-runtime --features nx-ir-runtime/metered`: passes.
- `cargo test -p nx-api --features metered --test codegen_parity`: 381 passed; with
  `NX_UPDATE_CORPUS=1` it leaves the tree unchanged.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-render-once
  --strict`: valid.
- `pnpm -r build`, then `git status --porcelain --ignored runtime/typescript/dist`: empty.
- The RF34 probes in both runtimes, as in RF34's verification.

| ID | Result |
| --- | --- |
| RF29 | Open for the owner; the corrected note is accurate |
| RF30 | Open for the owner; unchanged, D3 reflowed only |
| RF31 | Still Verified; the corrected split adds up |
| RF34 | Verified |
| RF35 | New, Low |

## New Findings Discovered During 2026-12-09 14:38 Verification

### 🟢 Fixed - RF35 The `value-stream` delta still says an int is written as an int beyond `2^53`, which the TypeScript runtime no longer does
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `specs/value-stream/spec.md` (the change's delta), *A number at an untyped position
  is written by its value*: "An int SHALL be written as an int at every position, beyond `2^53`
  too." Since `d6621a1`, the TypeScript runtime writes an int the program computed beyond `2^53`
  as a float: `squared(2^40)` at an `int` field is the float `2^80`, and `squared(94906266)` the
  float `9007199326062756`, where Rust writes ints. That is the divergence the `rust-ir-runtime`
  spec and `docs/nx-ir-format.md` allow, but the `value-stream` requirement states no exception,
  and the RF34 fix's own test ("a whole number beyond 2^53 at an int field is the float it is")
  pins behavior the sentence forbids. Before the fix TypeScript wrote `BigInt` of the number and
  so met the sentence, by wrapping.
- **Recommendation:** Qualify the sentence the way `rust-ir-runtime` does, for example "An int
  SHALL be written as an int at every position, beyond `2^53` too, except that a runtime whose
  numbers carry no int variant writes a computed int beyond `2^53` as the float it holds", or
  point to the `rust-ir-runtime` exception. Also drop or mark done RF34's *Not changed, for the
  owner* bullet, which `16381207` addressed.

**RF35 fix (Opus, 2026-12-09).** The sentence now reads "An int SHALL be written as an int at every
position, beyond `2^53` too, except in a runtime whose numbers carry no int variant, where a computed
int beyond `2^53` is a float and SHALL be written as one." The stale RF34 bullet is marked done, and
`docs/nx-value-stream.md` line 126 is wrapped. Wording only; no code changed.

## New Findings Discovered By CI (2026-12-09, PR 104 "Build and test")

### ✅ Verified - RF36 A loop that does not end exhausts the heap before the fuel stops it
- **Severity:** High
- **Confidence:** High
- **Evidence:** CI's "Build and test" job died in `runtime/typescript` `pnpm test` with "JavaScript
  heap out of memory" at about 4 GB, in `test/session.test.mjs`, "a loop that does not end stops at
  the fuel": `renderOnce` of `let root(n:int) = { for i in 0..n { <i /> } }` with `n` 100,000,000
  under the default limits. `node --max-old-space-size=4096 test/session.test.mjs` reproduces it;
  it passed locally only because the default heap there is 8.6 GB.
  - Each iteration costs two units of fuel (the iteration and the instantiation), so `maxFuel`
    (10,000,000) stops the loop after 5,000,000 iterations. Each iteration left about 1.1 KB in
    the live tree and the op list: the row, its body block and leaf, the fragment, the instance
    slot with what it was made of, and the `INSTANCE` op (a heap snapshot counts nine objects and
    five arrays a row). That is about 540 MB a million units of fuel, and about 5.5 GB by the time
    the fuel ran out.
  - `maxLiveNodes` (1,000,000) was passed at iteration 1,000,001 but is checked when the build
    ends, and `maxBatchCells` after the batch is encoded, so neither stopped the build.
  - The Rust session does the same, and costs more. `check_live` runs at the end of `start`'s
    build and of `update` (`session/flush.rs`), and `max_batch_cells` on the encoded bytes
    (`session/mod.rs`); the fuel fires first, with `maxFuel`. A probe calling
    `Program::render_once` on the same program measured a peak of 9.8 GB resident: about 1.5 KB an
    iteration, 7.5 GB by the end, and 2.4 GB for the range, which Rust builds as a list of
    100,000,000 values before the loop runs (TypeScript reads a range's items one at a time). No
    Rust test runs this case. So TypeScript checked no limit later than Rust does; both hold
    everything the fuel lets them build.
- **Recommendation:** Keep the failure Rust reports (`maxFuel`, 10,000,000) and stop holding
  output the call can no longer return.

**RF36 fix (Fable, 2026-12-09).** Nothing a first build does takes a node away, so once the output
is past `maxLiveNodes` the call can only fail: at the event the fuel runs out at, at an error of
the program, or at the end with `maxLiveNodes`. From there the engine (`Engine.pastLiveNodes`,
set by `Engine.count`) runs every evaluation and makes every charge as before, and keeps nothing
more: the ops written so far are dropped and no op is added, a loop keeps no row and a leaf no
placed item, and no handler is held. What a render holds is then bounded by `maxLiveNodes` and
not by the fuel. No limit moved and no failure changed: the same limit, the same value, at the
same event.

- The CI case under the default limits: the heap peaks at about 1.1 GB (the million nodes the
  limit allows) where it needed about 5.5 GB, and the test passes with `--max-old-space-size=4096`
  and with `2048`. The test is unchanged.
- New test, "a loop that does not end stops at the fuel in a small heap": the same render with
  `maxLiveNodes` 100,000 in a child `node --max-old-space-size=256`, on the guarded build, fails
  with `maxFuel` 10,000,000. Before the fix that process died of the heap. It also passes at 128.
- New test, "past maxLiveNodes a build keeps nothing, and fails as it would have": a program with
  data nodes, a component, a handler and a nested loop, with `maxLiveNodes` 5, fails with `maxFuel`
  at every fuel below what the build takes, with `maxLiveNodes` at that fuel, and with the
  program's own error (a division by zero in row 40) exactly as the render under the limit does.
- `README.md` and the `maxLiveNodes` doc comment say that the limit bounds a render's memory and
  that a host with little memory lowers it.

**Not fixed, for the owner.** Two things remain that no change to the TypeScript engine alone can
settle, because the failure must stay the one Rust reports:

- With the default limits a render may still hold about a gigabyte in TypeScript, since a million
  live nodes is allowed. A browser tab or a 128 MB worker is safe only if the host lowers
  `maxLiveNodes` (and the cost of a node, about 1.1 KB for a one-element instance in a loop, could
  be reduced but not by the order of magnitude the default would need).
- A loop that makes no nodes, `for i in 0..n { i }`, is bounded by nothing but the fuel: one unit
  and about 700 bytes a row in TypeScript, about 1 KB in Rust, so about 7 GB and 10 GB at the
  default `maxFuel`. Neither `maxLiveNodes` nor `maxBatchCells` is known to be passed before the
  batch is encoded.

Proposed spec change (not made): in `reactive-runtime`, have both runtimes check `maxLiveNodes` as
the nodes are counted, during the build, in place of after the batch, and count the rows and the
items a build places against a limit checked the same way (either `maxLiveNodes` itself, renamed
for what it then counts, or a new `maxLiveItems`). A runaway loop would then fail at the output
limit, after a bounded number of rows, in both runtimes and with the same name; the test above
would expect `maxLiveNodes` in place of `maxFuel`. Rust should also iterate a range without
building it, or charge `maxRangeLength` against what a host can hold: the default of one million
is 24 MB, but a host that raises it pays 24 bytes an item before the first iteration.
- **Verification:** Checked against `5d809a8b`. `Engine.count` sets `pastLiveNodes` and drops the
  ops; past it `create`, `instance`, `fillLeaf`, the loop and the handler table keep nothing, and
  only pure work is skipped (`refs`, `holeValue`, `compose`, `Tables.hold`, none of which charges
  fuel or fails); every evaluation, charge, `ids` allocation, key match and depth check still
  runs, and `buildRoot` always ends in `maxLiveNodes` or an earlier failure, so `encode` and the
  meter report never see the emptied state. `Engine` is built only by `renderOnce`, so the "a
  first build removes no node" premise holds. Differential probe, scratch files outside the repo
  (removed): 16 programs, each rendered under its base options, with `maxLiveNodes` 1,000,000, and
  at every `maxFuel` from 0 to past what it takes (15,117 calls), through the fixed `dist`, the
  pre-fix `dist` of `27465812` and Rust `Program::render_once_reported` (a temporary
  `nx-ir-runtime` test reading the same `.nxir`). The programs pass `maxLiveNodes` (5 to 10, or 0)
  and then end in `maxFuel`, `maxLiveNodes`, `maxInstanceDepth` (recursive function),
  `maxComponentDepth` (recursive component), `maxRangeLength`, `maxCallDepth`, `maxBatchCells`,
  `nx-ir-division-by-zero`, `nx-ir-boundary-type` and `nx-ir-boundary-field` (an argument
  descriptor placed after the limit), `nx-ir-duplicate-key` (a keyed loop after the limit), or
  succeed; they include the fix's component/handler/nested-loop program, rows of external
  components with handlers, a held argument handler, rows of authored components, a text-only
  loop and a loop exactly at the limit. 0 mismatches: the code, limit name and value, and message
  agree in all three, and successes have the same value and fuel as before and the same fuel as
  Rust. Agreement at every `maxFuel` means the failing event is the same as well. Also:
  `node --max-old-space-size=4096 test/session.test.mjs` passes (17 ok); the CI case under default
  limits in a 2048 MB heap fails with `maxFuel` 10,000,000 at 1.1 GB resident; full
  `cd runtime/typescript && pnpm test` passes (exit 0, no `not ok`; render-once conformance "472
  render-once records and 70 session script starts: 542 pass, 0 fail"); after that build
  `git status` is clean, so the committed `dist` matches a clean build. The README's memory bound
  is broader than what the fix gives (RF37).

## Verification, round 7 (Fable, 2026-12-09)

| ID | Result |
| --- | --- |
| RF36 | Verified |
| RF37 | New, Medium |

## New Findings Discovered During 2026-12-09 15:03 Verification

### 🟢 Fixed - RF37 `maxLiveNodes` does not bound a runaway loop whose result is a value, as the README says it does
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The README paragraph added by `5d809a8b` says that what a render holds "grows with
  the nodes up to the limit and not with the fuel", and that at `maxLiveNodes` `100_000` "a
  runaway loop spends its ten million units of fuel inside a 256 MB heap", naming only a loop
  that makes no nodes as the exception. The fix covers a loop that is a block of the output. The
  same loop behind a call, `let mk(n:int) = { for i in 0..n { <i /> } }` and
  `let root(n:int) = <div>{mk(n)}</div>`, makes nodes but is evaluated as a value: the whole list
  of fragments is built before any of it is placed, so `pastLiveNodes` cannot help. With
  `n` 100,000,000, `maxRangeLength` 200,000,000 and `maxLiveNodes` 100,000, it dies of the heap in
  `node --max-old-space-size=256`, where the plain loop fails with `maxFuel` at 217 MB resident.
  Under the default limits it peaks at 2.1 GB resident both before and after the fix, so the fix
  did not make it worse, and the failure (`maxFuel` 10,000,000) is the one Rust reports. A loop
  nested in a loop's row (`for i in 0..1000 { for j in 0..n { <i /> } }`) is bounded (209 MB).
- **Recommendation:** Narrow the README sentence and the `maxLiveNodes` doc comment to a loop
  that is part of the output, and name a loop whose list is computed as a value (a function's
  result, a binding, an argument) alongside the loop that makes no nodes as bounded only by
  `maxFuel`. The spec change proposed under RF36 does not cover this case either; counting the
  items a list value holds is a separate question for the owner.

**RF37 fix (Opus, 2026-12-09).** The README paragraph now says `maxLiveNodes` bounds only what is
placed, and names a loop whose result is built whole before it is placed (`<div>{rows(n)}</div>`)
beside a loop that makes no nodes as bounded only by the fuel. The `maxLiveNodes` doc comment in
`session/options.ts` says the same. Documentation only.

**RF29 and RF30 (Bret, 2026-12-09).** Accepted as measured: the bounds in design.md (Non-goals and D2
*Accepted bound*) now state the measured costs.
