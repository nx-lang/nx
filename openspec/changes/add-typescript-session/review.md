# Review: add-typescript-session

Reviewed 2026-12-09 at `7a18c056`, as a proposal: no implementation exists, so the findings are
about feasibility, correctness against the code as checked out, missing deltas and testability.
`openspec validate add-typescript-session --strict` (CLI 1.2.0) reports the change valid.

## Scope

**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, and the deltas for `dom-applier`,
`reactive-runtime`, `rust-ir-runtime`, `sdk-wasm` and `typescript-ir-runtime`.

**Reviewed code:** `crates/nx-ir-runtime/src/session/` (`mod.rs`, `flush.rs`, `place.rs`,
`items.rs`, `live.rs`, `tables.rs`, `encode.rs`, `meter.rs`, `rollback.rs`, `undo.rs`),
`crates/nx-ir-runtime/src/eval.rs`, `crates/nx-ir-runtime/tests/`, `crates/nx-api/src/session.rs`,
`crates/nx-api/tests/codegen/ir_session*.rs`, `bindings/wasm/src/host.ts` and `types.ts`,
`packages/web/src/dom.ts` and `scripts/`, `runtime/typescript/src/session/` and `test/`,
`specs/value-stream/runtime/` and `render-once/`, `.github/workflows/`, and the main specs the
deltas modify.

**Checked and found right:**

- Every `MODIFIED` requirement copies its main-spec text whole; the only differences are the
  intended ones (compared sentence by sentence against `openspec/specs/`). No `ADDED` requirement
  repeats a name the main specs hold.
- 70 session scripts; 19 hold a `reload`, 3 an `undoFlush`, 14 a `realizeItem`. Cutting at the
  first `reload` drops 48 of 563 steps and keeps 4 of the 5 `undoFlush` steps, 49 of 50
  `realizeItem` steps and all 5 resets, so undo and realized items keep script coverage.
- The guarded `session` bundle is 22,941 bytes gzipped (`dist/src/session/index.js`), the Rust
  session 18,125 lines, the TypeScript one 5,533, and `NxSession` is at `host.ts:348`.
- Rust counts a node in `alive()` and uncounts it in `free()` during the call
  (`place.rs:59`, `flush.rs:1363`), and checks only at the end (`flush.rs:183`, `1809`,
  `place.rs:2560`, `items.rs:839`, `1746`), as D9 and task 1.2 say. A reset counts from zero
  (`flush.rs:1789`), so the in-flight check works there.
- Rust builds before it drops: an `if` block builds the new branch and then drops the old
  (`flush.rs:541-558`), and a `for` block drops its removed rows last (`flush.rs:801-803`). Open
  question 2 describes it correctly.
- No render-once record fails with `maxBatchCells` (open question 8): the 29 failing records are
  constraint, division, argument, boundary, `maxCallDepth`, function-value and environment-cycle
  failures.
- 45 to 55 KB for the guarded bundle is plausible: the part still to port is roughly the size of
  what stage 1 ported.

## Findings

### ✅ Verified - RF1 D5 says Rust restores a failed call from a journal; Rust restores the live tree from a copy-on-write snapshot, and the TypeScript mechanism is not designed
- **Severity:** High
- **Confidence:** High
- **Evidence:** `design.md:197-206` (D5): "Writes to source cells, tables and marks are made in
  place and journaled, as `tables.rs` does. A failed `dispatch` ... replays its own journal
  entries backwards". In Rust only the id tables and the marks are journaled. The live tree
  (slots, cells, computations, records, blocks, rows, kept results, node-id runs) is restored by
  putting back a kept copy: `Session` holds `now` and `flushed` (`mod.rs:344-351`), `Held` is
  documented as "what a failed flush restores by putting back the copy it kept"
  (`mod.rs:262-270`), `fail_flush` is `self.now = self.flushed.clone(); self.tables.undo_all()`
  (`mod.rs:901-903`), and `undoFlush` keeps a third `Held` (`mod.rs:920-925`). That copy is cheap
  because the arena is in shared pages of 256 entries with each slot shared until first written
  (`live.rs:1-14`). Nothing in the proposal says how TypeScript does this. A journal that covers
  only "source cells, tables and marks" does not restore a flush that failed half-way, which has
  already rewritten computations, records, rows and kept results; and with part A a guard now
  fires in the middle of a build, so a half-built tree is the normal failed state. Persistent
  pages in JavaScript cost a copy on every first write, on the create rows the gate measures. The
  Rust tests that prove rollback compare against `session.clone()` (`rollback.rs:81-85`), which
  TypeScript will not have.
- **Recommendation:** Rewrite D5 to say what Rust does, then choose and specify the TypeScript
  mechanism: an undo log of every live-tree write (what is logged, what a successful flush pays,
  how `undoFlush` keeps the previous log) or copy-on-write slots. State how a restored session is
  proven equal to the one before the call without `Clone` (for example a test-only structural
  dump compared before and after a failed call, run by the stress replay's tight `maxLiveNodes`
  runs). Size it in the tasks: task 6.2 is one line for the riskiest part of the port.
- **Fix:** D5 is rewritten: it describes Rust's mechanism (each call on a snapshot put in only on success,
  `now`/`flushed` `Held` copies over 256-entry copy-on-write pages, `fail_flush`, the journaled id
  and string tables, handler table and marks, the third `Held` for undo) and specifies TypeScript's
  as the same: pages with generation stamps, a fork per call, a `writable(id)` write barrier with
  page and shallow slot copies, what create and update rows pay, constant-time settle, and how each
  call kind fails and how `undoFlush` restores. The undo-log alternative is recorded as rejected.
  Restores are proven without `Clone` by `$session.dump` before and after every failed step (tests,
  scripts and stress replay), with `$session.clone` and `setLimits` for the ported `rollback.rs`
  and `undo.rs` tests (open question 11, thread decision). Task 6.2 became tasks 5.1-5.7 and 10.2;
  the live-session delta gains "A failed flush restores the whole session".
- **Verification:** D5 now describes what Rust does, checked line by line: `call` runs on a snapshot
  (`mod.rs:64`), `Held` and `now`/`flushed` (`mod.rs:262-270`, `344-351`), `fail_flush`
  (`mod.rs:901-903`), the undo slot (`Undo::Flush`, `settle`), 256-entry pages and the parts copied
  whole (`live.rs:1-14`), and the journaled strings, types, templates, handlers and marks
  (`tables.rs` `Record`). The TypeScript mechanism (generation-stamped pages, a fork per call,
  `writable(id)`) is specified and sound, the undo-log alternative is recorded, and tasks 5.1-5.7
  and 10.2 size it. Three defects in what the fix added are filed separately: the restore proof
  compares with the wrong state (RF21), `undoFlush`'s details (RF27), and the ported tests that need
  more than `dump`, `clone` and `setLimits` (RF28).

### ✅ Verified - RF2 "A sink receives ops only after the call has succeeded" cannot hold for the byte sink, and the state D4 gives the sink is journaled engine state
- **Severity:** High
- **Confidence:** High
- **Evidence:** `design.md:171-174` and the delta "The TypeScript engine writes its ops through a
  sink" say a failed call writes nothing to the sink, "so a sink never needs to undo", and that
  the byte sink owns the string table, string counts and frees and the `maxBatchCells` check
  (also task 3.2). Three things in the code contradict that:
  - `maxBatchCells` is known only after encoding (`mod.rs:141-153`), and encoding can itself fail
    with `nx-ir-templates` (`mod.rs:127-130`; `runtime/typescript/src/session/encode.ts:52`). So
    for the default sink the call's success depends on the sink, after it received the ops.
  - Strings are counted out by the engine while it drops content, not by the encoder
    (`flush.rs:1376-1396`, `release` and `count_strings`), and the string, type, template and
    token tables are journaled so a failed flush and `undoFlush` restore them
    (`tables.rs:237-262`, `mod.rs:356`). A sink that owns them takes part in rollback and undo.
  - The sink interface gives the byte sink no way to count a string out: `set` carries no old
    value and `free` names top nodes only (`flush.rs:1363-1366`).
  Also unspecified: what the session is when a sink throws during replay (a `DomSink` factory
  that throws leaves the DOM half applied and the engine committed).
- **Recommendation:** Keep the byte encoder inside the engine's commit, sharing the journaled
  tables as Rust's does, and make `NxSink` the contract for sinks that cannot fail the call. Say
  that the tables and string counts stay in the engine and are skipped when `writesBatches` is
  false. Specify a throwing sink: the call fails, the session is marked broken until `reset`, as
  `DomApplier` does for a batch it cannot apply (`dom-applier`, "mark the session broken until a
  reset"). Drop "never needs to undo" or scope it to those sinks.
- **Fix:** D4 is redesigned around a commit inside the engine: one walk numbers types, templates and
  tokens through the journaled tables, refuses what the wire cannot carry for every sink, and on
  the byte path writes the bytes and checks `maxBatchCells`; only then does the call succeed. The
  byte path is the engine's own writer, not an `NxSink`; the string table and counts are journaled
  engine state, kept only on the byte path. A sink receives ops only after the commit, and a sink
  that throws fails the call with `nx-session-sink` and breaks the session until `reset`, as
  `DomApplier` does. "Never needs to undo" is gone. New delta requirement "The TypeScript engine
  numbers and checks its ops before a call succeeds"; the sink requirement and tasks 4.1-4.4 follow.
- **Verification:** D4's commit matches Rust's `batch` (`mod.rs:104-153`): the encoder numbers
  through the call's guard, a refused batch or one over `maxBatchCells` fails the call, and only
  then does the sequence advance. The byte path is no longer an `NxSink`, the string table and
  counts are journaled engine state, a throwing sink breaks the session until `reset`, and "never
  needs to undo" is gone. The delta requirement and tasks 4.1-4.4 follow. The example the commit's
  check gives is wrong (RF22).

### ✅ Verified - RF3 The gate is a hard archive rule in one place and the owner's call in another, and it is written into a normative requirement
- **Severity:** High
- **Confidence:** High
- **Evidence:** `specs/dom-applier/spec.md:82-86`: "The change that adds `DomSink` SHALL be archived
  only when a run on a machine the owner names meets ..."; `design.md:387`: "The change is archived
  when the gate's required result is met". Against that, `design.md:400`: "If a row misses, the PR
  reports it and the owner decides", and task 10.4: "a missed row goes to the owner before the
  change is archived". The requirement is also about the change, not the system: once archived
  it stays in `openspec/specs/dom-applier` as a rule no test can check and no later change can
  meet or break. The same holds for "the change that adds a session SHALL report them against
  stated targets" (`typescript-ir-runtime` delta, optimizations requirement), and D13's
  "Required" column (`design.md:351-355`) appears in no requirement and names no consequence.
- **Recommendation:** Keep in the spec what stays true: the harness exists, what it measures and
  reports, and that CI reports without failing. Move the thresholds and the archive rule to
  `design.md` and the tasks, and state one rule for a miss (for example: the owner accepts in
  writing in `design.md` *As built*, or the change stays open).
- **Fix:** The `dom-applier` requirement is now "The repository benchmarks the DOM paths against React 19
  and Solid": the harness exists, what it measures, checks and reports, and that CI reports without
  failing. Thresholds, the archive rule and a single rule for a miss (the change stays open until
  the gate is met or the owner accepts the miss in writing in *As built*) are in D12, and D13's
  "Required" column is a "Gate" column under the same rule. The `typescript-ir-runtime`
  optimizations requirement now says the harness measures and reports, with no change-scoped
  "SHALL report against targets".
- **Verification:** The `dom-applier` requirement now holds only what stays true (the harness, what
  it measures and reports, CI report-only); no requirement holds an archive rule or a threshold. D12
  has one rule for a miss, D13's column is "Gate" under the same rule, and D15 and open question 10
  agree with it.

### ✅ Verified - RF4 The gate is measured last, and the one number available today says the create rows are at risk
- **Severity:** High
- **Confidence:** Medium
- **Evidence:** Stage 1's `renderOnce` of the `rows` corpus program's `Page` takes a median of
  35 ms for 1,000 rows and 399 ms for 10,000 in Node 22 on this review machine (Xeon 2.1 GHz,
  31 and 25 runs; `evaluateFunction` of `make(1, 1000)` is 2.9 ms of it). Stage 1 attributed
  about a third of a render to the build and half to encoding, decoding and applying (stage 1
  review RF30), so the build alone is around 12 µs a row before any read record, subscriber list,
  journal entry or DOM node exists. React's whole create-1k row, script and paint, is of that
  order on comparable hardware. Create 1k, replace, create 10k and append are four of the nine
  rows, and rule 3 allows no row above 1.10 times React. D15 measures the gate in PR C, after
  parts A and B have ported and stabilized the whole engine, and D10 defers the variants that
  would change the build's cost (typed-array live tree, codegen). D13's table has no target for
  the first build of rows. Separately, nothing measures what `DomSink` saves over the byte path:
  `DomApplier` already clones templates (`dom-applier`, "The DOM applier clones templates"), so
  D10's "template cloning" is not a new variant, and the existing rows benchmark puts the stream
  path within about 10% of vanilla on creates (`packages/web/scripts/bench-rows.mjs:20-31`).
- **Recommendation:** Land the harness first, before part B, with four columns: React 19, Solid,
  NX through `sdk-wasm` and `DomApplier` (runnable today), and later NX on `DomSink`. Add an
  engine-only target to D13 for building `rows` `Page` with 1,000 rows. Before part B's port,
  spike `DomSink` on stage 1's first build for the create rows, which needs only the sink seam,
  and record the result in the design. If the spike misses, the owner can change the gate or the
  plan before the port, not after.
- **Fix:** A new part H lands the harness right after part A, with columns for React 19, Solid, NX on
  `sdk-wasm` + `DomApplier`, NX's stage-1 first build on the byte path + `DomApplier`, and later
  NX on `DomSink`; the `DomApplier` columns stay in every report so `DomSink`'s gain is known
  (thread decision 13). H includes a spike (minimal sink seam and a `DomSink` prototype for the
  create rows) and an engine-only first-build target in D13 relative to React's create-1k script
  time, and is an owner checkpoint before B1 (D12, tasks 3.1-3.7). D10 now says `DomApplier`
  already clones templates; Context states the 35 ms / 399 ms measurement.
- **Verification:** Part H is second in D15 with tasks 3.1-3.7: the harness, the `DomApplier`
  columns kept in every report, the spike on stage 1's first build, the engine-only first-build row
  in D13 and the owner's checkpoint before B1. `packages/web` already has `playwright-core` and
  `scripts/bench-rows.mjs` to extend. D10 says `DomApplier` already clones templates.

### ✅ Verified - RF5 `NxSession<Uint8Array>` is not assignable to `sdk-wasm`'s `NxSession` as specified, and a host swap changes more than the import
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** D1 and the delta's scenario "A host swaps the wasm SDK for the TypeScript session"
  require assignability and "no other change".
  - `itemFailures()` returns `NxSessionItemFailure` whose `diagnostics` are `sdk-wasm`'s
    `NxDiagnostic`, with a required `labels` (`bindings/wasm/src/types.ts:180-210`, `765-770`).
    The TypeScript runtime's `NxIrDiagnostic` has no `labels`
    (`runtime/typescript/src/image.ts:788-810`), so the type test of task 3.4 fails unless the session returns another diagnostic type.
  - D1 puts the discarded inputs "in the note". `NxIrDiagnostic` has no `note` member, and no
    delta adds one.
  - `sdk-wasm` throws `NxEvaluationError` (`host.ts:344-346`); the TypeScript session throws
    `NxIrRuntimeError`. A host's `catch` and `instanceof` change.
  - `sdk-wasm` allows `dispose` more than once (`host.ts:439`) and throws
    `NxDisposedResourceError` after it; the delta says only "a call after it SHALL throw".
  - `NxSessionLimits` in `sdk-wasm` has `maxStackBytes` (`types.ts:650-674`); D1 omits it and
    does not say whether a host that passes it is refused with `nx-ir-options` or ignored.
  - "Each member SHALL have the name, the arguments, the result and the failure rule of the
    member of `NxSession` with that name" is empty for `dispatchActions`, `liveNodes` and
    `fuelSpent`, which `sdk-wasm` does not have.
- **Recommendation:** Add `note` to `NxIrDiagnostic` in the `typescript-ir-runtime` delta. Decide
  the item-failure diagnostic shape (give `NxIrDiagnostic` an optional `labels`, or state that the
  two interfaces differ there and test assignability of the rest). State the error class, the
  double `dispose` and the `maxStackBytes` rule, and reword the goal to "the same members and
  call sequence; error classes and diagnostics are each runtime's own".
- **Fix:** D1 and the live-session requirement are reworded to "the same members, arguments and call
  sequence; errors and diagnostics are the runtime's own". `NxIrDiagnostic` gains `note` (new
  requirement "TypeScript runtime diagnostics carry a note"); `itemFailures()` returns
  `NxIrItemFailure` with `NxIrDiagnostic`s and the type test checks assignability to
  `Omit<NxSession, "reload" | "itemFailures">`; the error class (`NxIrRuntimeError`), repeatable
  `dispose` with `nx-session-disposed` afterwards, and `maxStackBytes` (checked, then ignored) are
  stated. The members `sdk-wasm` lacks are no longer described by reference to it. Tasks 5.4,
  5.5, 5.8.
- **Verification:** Checked against `bindings/wasm/src/host.ts:348-441` and `types.ts:650-778`:
  every member of `Omit<NxSession, "reload" | "itemFailures">` is in D1's interface with the same
  arguments and result, so the type test of task 5.8 can pass, and `maxStackBytes`, the error class,
  repeatable `dispose` and `NxIrDiagnostic.note` (`image.ts:788-810` has none today) are stated. The
  note's written form is misquoted (RF26).

### ✅ Verified - RF6 `NxSink` and `SinkValue` do not cover the ops and values the engine writes
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `design.md:146-195` against `crates/nx-ir-runtime/src/session/encode.rs:26-106`:
  - `SOp::Create` holds `ty: Option<TypeKey>`, sparse `fields: Vec<(u32, Sv)>` and
    `named: Vec<(Arc<str>, Sv)>` for an open record. `create(node, type: number, fields)` has no
    untyped form and no names.
  - `Sv` has `Function { module, name }` and `Open` (entries by name). `SinkValue`'s list (case,
    handler, node reference, list, inline record, `absent`, `empty`) has neither.
  - Type, template and token numbers are given by the encoder in order of first use while it
    walks the ops, nested values included (`encode.rs:1-8`, `307`), not by the engine. D4 moves
    that numbering to the engine without saying when it happens or that a failed encode takes it
    back.
  - "The engine SHALL write the ops of each start, flush, reset and realization"
    (`specs/typescript-ir-runtime/spec.md:190`) and D4's "(or start, reset, realization)":
    a realization writes no op; the next flush writes its `ITEM_REALIZE` (`reactive-runtime`
    main spec, `realize_item`, "which the next flush writes").
  - "replay allocates nothing per op" does not fit `fields: readonly SinkValue[]` and "small
    frozen objects" for every list, record and handler.
- **Recommendation:** Derive the interface from `SOp` and `Sv` one to one and list both in the
  design. Say that numbering happens during replay, in op order, before each sink call, and is
  journaled. Remove "realization" from the list of calls that write.
- **Fix:** D4's interface is derived one to one from `SOp` and `Sv`: `create` and `createOpen`, sparse
  fields, and `SinkValue` cases for `open` and `function` (it is stage 1's `Sv`). Numbering happens
  in the commit, in op order, through the journaled tables, so a failed commit takes it back; a
  `SinkFrame` maps schema keys and handles to the ids given, so replay passes the op log's own
  objects and allocates no op. "Realization" is removed from the calls that write ops (the next
  flush writes `ITEM_REALIZE`). Unwrapped scalars are now a C1 measurement, not a contract, and the
  "no wrapper" sentence is dropped from the delta.
- **Verification:** `NxSink` and `SinkValue` match `SOp` and `Sv` case for case (`encode.rs:26-106`,
  and stage 1's `encode.ts:20-47`): `createOpen`, sparse fields, `open` and `function`. Numbering is
  in the commit, in op order, through the journaled tables. `realizeItem` writes no op, as Rust's
  does. Unwrapped scalars are a C1 measurement.

### ✅ Verified - RF7 The benchmark harness is underspecified where it decides the result, and one part cannot be built as written
- **Severity:** Medium
- **Confidence:** Medium (High for the items marked so)
- **Evidence:** `design.md:309-338`, the delta "The DOM sink is gated against React 19 and Solid".
  - "all bundled with esbuild" (`design.md:315`): Solid's JSX is compiled by its Babel preset
    (`babel-preset-solid`); esbuild's JSX transform does not produce it. High confidence.
  - Memory: "`performance.measureUserAgentSpecificMemory` or the heap from the trace"
    (`design.md:328`) are two metrics. The first needs a cross-origin isolated page and is
    coarse; js-framework-benchmark forces a collection and reads the used JS heap over the
    DevTools protocol.
  - Runs: D12 says 15 runs per row and one gate run; open question 5 says five full runs with the
    median taken; the requirement says "a run". A 1.10 per-row bound needs the statistic fixed.
  - The NX app's shape is open. NX intrinsic elements take no handlers (`dom-applier`, "External
    components render through host factories"), so the row's label link and remove link are
    host factories, each replacing a comment placeholder per instance. Then "update every 10th"
    times a factory's `update`, not the sink's text path, and create rows pay two factory calls
    a row. The design does not say what the factories may do.
  - Row data: the upstream apps draw random labels in JavaScript. NX has no random source; the
    corpus `rows` program computes labels in NX (`specs/ir-conformance/rows/main.nx:8-11`).
    Whether NX builds data in NX or takes it from the host changes the create rows.
  - Select: `selected={row.id == selected}` runs one computation per row
    (`specs/ir-conformance/rows/main.nx:44`), where Solid's keyed app uses a selector. Worth
    stating as accepted or designing around.
  - js-framework-benchmark's keyed check (replace makes new row nodes, swap moves two, remove
    removes one) is not required of the NX app.
- **Recommendation:** Pin in D12: the build of each vendored app (vendor upstream's built output,
  or add Babel and the Solid preset as dev dependencies), one memory method, the run protocol and
  statistic, the NX app's source with what each factory renders, where row data comes from, and
  a keyed check. Report in the result which DOM the factories built and which the sink built.
- **Fix:** D12 now pins: the vendored apps are upstream's built output (Solid needs
  `babel-preset-solid`) with `vendor.mjs` to rebuild; one memory method (forced collection over
  the DevTools protocol, `JSHeapUsedSize`); the protocol (fresh page per iteration, 15 or 5
  iterations per full run, gate run = five full runs, median of medians, machine/browser/commit
  recorded); the NX app's shape (rows and label text rendered by NX, one `Command` factory for
  the clickable elements placing NX content inside, so label updates use the sink's text path);
  row data from the host (thread decision 12); select's per-row hole accepted and reported; and
  js-framework-benchmark's keyed checks. The harness requirement requires the keyed check and the
  report of which DOM the factories built.
- **Verification:** D12 pins the vendored built output with `vendor.mjs`, one memory method, the run
  protocol and statistic, row data from the host, select's per-row hole and the keyed checks, and
  the requirement asks for the keyed check and the factories' DOM in the report. One item does not
  hold as written: the `Command` factory's label does not take the sink's text path (RF23).

### ✅ Verified - RF8 The Rust tests to port are not where D3 and task 6.5 say
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `design.md:143-144` and `tasks.md:90-92` name "the Rust session unit tests in
  `flush.rs`, `items.rs`, `dispatch.rs`, `rollback.rs` and `undo.rs`". `flush.rs`, `items.rs` and
  `dispatch.rs` hold no `#[test]`. The session's tests are 15 in `mod.rs`, 10 in `rollback.rs`,
  11 in `undo.rs`, 1 in `tables.rs`, 2 in `model.rs`, 2 in `tests/session_items.rs`, and 73 in
  `crates/nx-api/tests/codegen/` (`ir_session_tests.rs` 33, `ir_session_update_tests.rs` 35,
  `ir_session_meter_tests.rs` 5), which compile NX source. The `rollback.rs` and `undo.rs` tests
  clone the session and change `session.options` after start (`rollback.rs:81-85`, `120-123`),
  which the public TypeScript API does not allow.
- **Recommendation:** Name the real suites, about 110 tests, and say for each suite whether it is
  ported, covered by a named script, or left out and why. Say what test-only access the
  TypeScript session gives (stage 1 has `$session` in the metered entry) for options changed
  after start and for comparing a session's state.
- **Fix:** D3 now lists the real suites with their counts (`mod.rs` 15, `rollback.rs` 10, `undo.rs` 11,
  `tables.rs` 1, `model.rs` 2, `tests/session_items.rs` 2, `nx-api` codegen 33 + 35 + 5) and what
  happens to each: ported, ported through `$session.clone`/`setLimits` (D5), or kept in Rust with
  an audit that maps each `nx-api` test to a covering script and adds a Rust-written script where
  none exists. Tasks 8.2, 8.3, 9.2, 10.2.
- **Verification:** Counted again: `mod.rs` 15, `rollback.rs` 10, `undo.rs` 11, `tables.rs` 1,
  `model.rs` 2, `tests/session_items.rs` 2, and 33 + 35 + 5 in `nx-api`; `flush.rs`, `items.rs` and
  `dispatch.rs` hold none. D3's table and tasks 8.2, 8.3, 9.2 and 10.2 use them. What the table
  leaves out is RF28.

### ✅ Verified - RF9 What `maxLiveItems` counts is not defined closely enough for two runtimes to stop at the same event, and "plus that one" is wrong
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - "the rows of every for block and the items of every leaf" (`reactive-runtime` delta, D9): in
    `for i in 0..n { i }` each iteration makes a row and a leaf with one item, so the count rises
    by two and the scenario fails after 2,000,000 iterations, not 4,000,000. The rationale "a
    million rows of three leaves" (open question 1) counts a row as one plus three. Neither says
    whether an empty leaf, a block's own slot, or the item list a value hole places
    (`<div>{names}</div>`, task 4.6) counts. The hole list is the same memory and is unbounded
    by either limit.
  - "never holds more than the limit allows plus that one"
    (`specs/reactive-runtime/spec.md:25-27`): an instance counts all its template's nodes at
    once, `self.alive(info.template.tnodes.len() as u64)` (`place.rs:1343`), so the excess is up
    to a template's size. The TypeScript scenario's "a million and one nodes" holds only because
    `<i />` is one node.
  - The defaults do not bound memory for the hosts the proposal names. Stage 1 measured about
    1.1 KB a node in TypeScript and 1.5 KB in Rust (stage 1 review RF36), so the default
    `maxLiveNodes` allows about 1.1 GB and `maxLiveItems` 1.4 to 2.8 GB, against a 128 MB
    Durable Object.
- **Recommendation:** Define the count by the live-tree structures (one per `Row`, one per `Item`
  of a `Leaf`, and decide hole lists), give the arithmetic in the scenario, and replace "plus
  that one" with "plus the nodes of the instance or the item being created". Say in the
  requirement or the README that the defaults are a ceiling against runaway programs and that a
  host with a small heap lowers both; consider a documented profile for workers.
- **Fix:** D9 and the `reactive-runtime` "Guards are always on" delta define `maxLiveItems` by live-tree
  structures (one per row, one per leaf item with empty leaves counting none, one per item a value
  hole places; block slots and instances not counted). "Plus that one" is replaced by "plus the
  nodes of that instance or the items of that value". Scenarios give the arithmetic (iteration
  2,000,001; the 1,000,001st `<i />`). The requirement and D9 say the defaults are a ceiling
  against runaway programs and that a small-heap host lowers both; the READMEs get a worker profile
  from per-node and per-item costs measured in part A (tasks 1.11, 2.5).
- **Verification:** The unit, the arithmetic (iteration 2,000,001; the 1,000,001st `<i />`), "plus
  the nodes of that instance or the items of that value", the ceiling wording and the worker profile
  (tasks 1.11, 2.5) are in D9 and the delta. `place.rs:999` and `1343` are the two places the node
  count rises, as D9 says. The third counted structure names nothing the live tree holds apart from
  leaf items (RF25).

### ✅ Verified - RF10 Task 1.4's memory test sits on the number it bounds and is not portable
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `tasks.md:13-16`: a `100_000_000` range that fails with `maxLiveNodes` "and whose
  peak resident memory stays under 1.5 GB". Stage 1 measured about 1.5 KB an iteration in Rust
  (review RF36: 7.5 GB for 5,000,000 iterations), so a million nodes is about 1.5 GB: the bound
  is the expected value. Peak resident memory needs a per-platform reading (AGENTS.md asks for
  cross-platform care), and the existing runaway test avoids the default limits because of debug
  build time (`crates/nx-api/tests/codegen/ir_session_tests.rs:829-842` uses `max_fuel: 200_000`).
  The `rust-ir-runtime` scenario's "its peak memory SHALL hold no list of 100,000,000 values" has
  the same problem.
- **Recommendation:** Test the property directly: with `maxLiveNodes` lowered (say 1,000) and the
  range at 100,000,000, assert with a counting allocator in its own test binary, as
  `crates/nx-ir-runtime/tests/allocation.rs` does, that the call allocates less than a small
  fixed bound, on every platform. Rewrite the scenario the same way.
- **Fix:** Task 1.5 is now a test alone in its own binary with a counting allocator, as
  `tests/allocation.rs` does: `maxLiveNodes: 1000`, a 100,000,000 range, failing with
  `maxLiveNodes` and allocating under 16 MiB on every platform. The `rust-ir-runtime` scenario is
  rewritten the same way.
- **Verification:** Task 1.5 and the `rust-ir-runtime` scenario test the property with a counting
  allocator in its own binary, as `tests/allocation.rs` does, with `maxLiveNodes` 1,000 and a 16 MiB
  bound, on every platform.

### ✅ Verified - RF11 "Iterate a range without building it" is narrower in the code and wider in the requirement than the tasks say
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `loop_items` has one caller, `run_for` (`place.rs:351`), not "`place.rs` and the
  other callers" (task 1.4); the evaluator's `eval_for` already iterates a range by position
  (`eval.rs:1992-2014`). The work is in `Looped { items, keys }` and what consumes it. A keyed
  range loop evaluates every key into a `Vec` before any row is matched (`place.rs:355-367`),
  which `reactive-runtime` requires (keys are evaluated before rows, a repeated key fails). That
  contradicts the new requirement's "SHALL NOT allocate a list of the range's integers or of
  values standing for them before the first iteration" and "What a range loop holds while it
  runs SHALL grow with the iterations it has run". A rerun also needs the new items to match
  rows.
- **Recommendation:** Scope the requirement to a range loop with no key on its first build, or
  say that the keys of a keyed loop are the one list allowed. Name `Looped` and the rerun path
  in task 1.4.
- **Fix:** The `rust-ir-runtime` requirement is now "iterates an unkeyed range without building it": an
  unkeyed range loop allocates no list on its first build or rerun; a keyed range loop evaluates
  every key first, as `reactive-runtime` requires, and that list is the only one growing with the
  range. A scenario for the keyed case is added. D9 and task 1.4 name `loop_items`' one caller
  (`run_for`), `Looped`, and the rerun's matching of rows.
- **Verification:** `loop_items` (`eval.rs:1933`) has one caller, `place.rs:351`, and keys are
  listed only when the loop has a `key` (`place.rs:355-367`). The requirement is scoped to an
  unkeyed range, a keyed one keeps its key list, and task 1.4 names `Looped` and the rerun.

### ✅ Verified - RF12 `listen` cannot carry an action's values, is not on `DomApplier`, and contradicts a requirement that has no delta
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `listen(element, type, field)` (`specs/dom-applier/spec.md:56-63`) is to "dispatch
  its handler field's token with the action the factory gives", but the signature takes no
  action. `ExternalContext.dispatch(field, args)` builds the action from `args` by the action
  type's field names (`packages/web/src/dom.ts:59-69`, `1040-1066`); an input's value or a
  picked id needs the same at event time. The main requirement "External components render
  through host factories and own their events" says "The factory's DOM events reach NX only
  through that function", which `listen` breaks, with no `MODIFIED` delta. Task 9.1 has the two
  share the "factory contract", but a factory that calls `listen` fails under `DomApplier`, so
  the equivalence test cannot use one set of factories. Events that do not bubble (`focus`,
  `blur`, `mouseenter`) cannot be delegated by a bubbling listener at the container.
- **Recommendation:** Make it `listen(element, type, field, args?: (event) => Record<string,
  DispatchArg>)`, say whether the container listens in the capture phase, add `listen` to
  `ExternalContext` for both `DomApplier` and `DomSink`, and modify the existing requirement.
- **Fix:** `listen(element, type, field, args?)` with `args(event)` giving the action's values; one
  capture-phase container listener per type so non-bubbling events delegate; `listen` added to
  `ExternalContext` for both `DomApplier` and `DomSink`, so one set of factories runs under both
  (D11, task 12.2). The main requirement "External components render through host factories and
  own their events" gets a MODIFIED delta with `listen`, and scenarios for delegation, a
  non-bubbling event and an input's value.
- **Verification:** `listen(element, type, field, args?)` is on `ExternalContext` for both, the main
  requirement has its MODIFIED delta with the whole main text kept, and the scenarios cover
  delegation, a non-bubbling event and an input's value. The walk from the target changes what a
  non-bubbling event means (RF24).

### ✅ Verified - RF13 `mountSession` has nowhere to put effects, stale tokens or a failed flush
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `design.md:302-305` and the delta: `mountSession(program, start, container,
  options?)` flushes "in a microtask after the dispatches of one task". A dispatch the sink makes
  through `dispatchActions` returns `NxSessionDispatched`, whose effects are how a page learns of
  an action no handler took (`bindings/wasm/src/types.ts:741-779`); nothing says where they go.
  A flush in a microtask that fails throws with no caller to catch it, and a dispatch whose
  handler fails throws inside a DOM event listener. A microtask runs when the listener returns,
  so it is after each listener, not "after the dispatches of one task". D11 says the `session`
  entry "imports `@nx-lang/ir-runtime/session` types and the sink contract"
  (`design.md:306-307`), but `mountSession` must call `startSession`, a value import, and the
  design does not say which bundle (guarded or metered) it takes.
- **Recommendation:** Give `options` `onEffects`, `onStale` and `onError` (or have the caller pass
  `startSession` and a scheduler), define the flush point exactly, and say that the entry
  imports the guarded `startSession` at run time, which makes the peer required for that entry.
- **Fix:** D11 and the DOM-sink requirement give `mountSession` options `factories`, `flush`,
  `onDispatched` (effects and stale tokens), `onError` (default `globalThis.reportError`; nothing
  throws into a listener) and `startSession`. The flush point is defined (one microtask queued by
  the first dispatch after a flush; with the platform's checkpoint that is when the dispatching
  listener returns). The `session` entry imports the guarded `startSession` at run time, so the
  peer is required for that entry and marked optional for the package; the packages requirement
  says so.
- **Verification:** `MountOptions` has `factories`, `flush`, `onDispatched`, `onError` and
  `startSession`; the flush point is defined; the entry's run-time import and the peer (required by
  the entry, optional for the package) are in D11, task 12.4 and the packages requirement. Small
  leftovers are in RF29.

### ✅ Verified - RF14 Requirements the change contradicts have no delta
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - `reactive-runtime`, realized items: `realize_item` "SHALL check ... `max_live_nodes` counting
    what it adds" (`openspec/specs/reactive-runtime/spec.md:1565-1568`) and the scenario "A
    realized item past the node cap is refused alone" (`:1648-1651`, "would leave more live
    nodes"). D9 counts a realization's content against `maxLiveItems` too and checks as it
    grows; the requirement is not modified.
  - `typescript-ir-runtime`, "TypeScript runtime passes the render-once conformance"
    (`:1885-1897`): the runner compares "the mirror's tagged read of the batch". With D13 the
    guarded `renderOnce` makes no batch, and the requirement does not say the runner reads the
    metered build's batch or how the value sink's host-form value is compared with a tagged
    record.
  - `dom-applier`, "External components render through host factories and own their events"
    (RF12).
  - `typescript-ir-runtime`: `NxIrDiagnostic` gains `note` (RF5).
- **Recommendation:** Add the four `MODIFIED` requirements.
- **Fix:** Added MODIFIED deltas, each copying the full main text: `reactive-runtime` "A host realizes one
  item of an element's function-valued property" (both live limits checked as it grows, plus a
  `maxLiveItems` scenario); `typescript-ir-runtime` "TypeScript runtime passes the render-once
  conformance" (metered batch for the tagged comparison, guarded value and fuel against the
  host-form records); `dom-applier` "External components render through host factories and own
  their events" (RF12). `NxIrDiagnostic.note` is an ADDED requirement, since no main requirement
  lists the diagnostic's members to modify.
- **Verification:** Each MODIFIED requirement was compared word by word with `openspec/specs/`: the
  three added deltas keep the whole main text and differ only where intended, and no ADDED
  requirement repeats a main name. `NxIrDiagnostic.note` as an ADDED requirement is right, since no
  main requirement lists the diagnostic's members.

### ✅ Verified - RF15 The guarded and metered `renderOnce` take different paths, and can fail differently
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** D13: the guarded build builds the value from the ops; "the metered build still
  encodes". The encoder refuses some values with `nx-ir-templates`
  (`runtime/typescript/src/session/encode.ts:52`), and stage 1's RF27 and RF34 were failures at
  encoding for numbers an `int` field cannot hold. A value sink that does not encode returns a
  value where the metered build, the mirror path and Rust fail. The requirement "both SHALL
  write identical batches and spend identical fuel" does not cover failures, and conformance
  runs on the metered entry only (D14), so the path clients ship is checked only by task 8.3's
  comparison "for every record and script start", none of which fails at encoding.
- **Recommendation:** Require the value sink to refuse what the encoder refuses, with the same
  code, and add those cases to the comparison of task 8.3. Run the render-once records through
  the guarded entry as well (value and fuel; it has no report).
- **Fix:** The commit's checks run for every sink, so the value sink refuses what the encoder refuses,
  with the same code (D4, D13, the renderOnce delta and a new scenario). Task 11.3 compares the two
  paths on the encoder-refused values of stage 1 RF27/RF34 too, and task 11.4 runs the render-once
  records through the guarded entry (value and fuel), which the MODIFIED render-once conformance
  requirement now requires.
- **Verification:** The rule is right: the commit's numbering and checks run for every sink (D4,
  D13), task 11.4 runs the records through the guarded entry, and the MODIFIED conformance
  requirement requires it. The scenario and the test the fix added name a failure that no longer
  exists (RF22).

### ✅ Verified - RF16 Four pull requests is the wrong cut: B is the whole port, C mixes four things, and D splits documents from the behavior they describe
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `design.md:378-387`. Part B is every update path of an 18,000-line engine, the
  public API, the conformance runner and the stress emitter in one review, green only when all
  70 scripts pass. The new requirement "A session binds every runtime that implements it" already
  lets a runner cut a script at the first step kind it lacks, so B can land in steps. Part C
  holds engine optimizations, the value sink, `DomSink` and a harness with two vendored apps.
  Part A changes which limit a runaway loop names (BREAKING) and task 2.2 edits the README, while
  the changelog waits for part D; AGENTS.md asks for documentation with the change.
- **Recommendation:** Six or seven: A (guards, both runtimes, goldens, their documents); H (the
  harness with React, Solid and NX on `sdk-wasm` plus `DomApplier`, RF4); B1 (sink seam, session
  shell, dispatch, flush, blocks, rollback of a failed call, scripts cut at `realizeItem`,
  `undoFlush` and `reload`); B2 (realized items); B3 (reset, undo, the stress emitter and
  replay); C1 (engine variants and the value sink); C2 (`DomSink`, `mountSession`, the gate run).
  Each carries its own documentation.
- **Fix:** D15 is now seven parts: A (guard, goldens, peak pairs, probes, their documents); H (harness and
  spike, owner checkpoint); B1 (sink seam and commit, shell, core, dispatch, rollback, runner cut at
  `realizeItem`/`reset`/`undoFlush`/`reload`); B2 (realized items); B3 (reset, undo, stress, nightly);
  C1 (engine variants, value sink, D13); C2 (`DomSink`, `listen`, `mountSession`, gate run). Each
  part carries its documents; tasks are regrouped by part and part D is gone. The repository has
  no package changelog, so part A's PR states the breaking change and the READMEs document it.
- **Verification:** D15 has seven parts in the order A, H, B1, B2, B3, C1, C2, each with its green
  condition and its documents, and the tasks are grouped the same way. The proposal says seven. A
  sentence about a changelog is left over (RF29).

### ✅ Verified - RF17 "Both runtimes fail at the same event" is not something a script records
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** A failed step's expected entry is `{ "batch": false, "failure": { "code",
  "limit" } }` with no fuel and no count
  (`specs/value-stream/runtime/realized-items/main.nx--Roster-cap.expected.json`), and a failed
  call restores the session. So a script shows only which limit fired. D9's "a corpus script near
  the limit pins it" pins the peak only if the limit is set between the count after the flush
  and the peak during it. Task 1.7 expects `Roster-cap` to change; its failing step already
  records `maxLiveNodes` and nothing else, so it probably will not. Stage 1 proved "same event"
  by a differential probe at every `maxFuel` (review RF36, verification). The stress replay runs
  4 seeds in CI; the nightly run (`.github/workflows/thorough.yml`, 500 seeds) is Rust only.
- **Recommendation:** Add two scripts for the same flush that replaces content, with
  `maxLiveNodes` at the peak (succeeds) and one below (fails), and the same pair for
  `maxLiveItems`. Keep a differential probe over `maxFuel`, `maxLiveNodes` and `maxLiveItems`
  for a few programs as a test. Add the TypeScript replay to the nightly run.
- **Fix:** D14 adds peak pairs (scripts at a replacing flush's peak and one below, for both live limits,
  task 1.7) and a differential probe over `maxFuel`, `maxLiveNodes` and `maxLiveItems` written by
  Rust to `specs/value-stream/runtime/probes/` and replayed by TypeScript (tasks 1.8, 2.4, 8.1);
  the session-binding requirement now binds probe outcomes, with a scenario; `reactive-runtime`
  gains "A flush that replaces content counts its peak". The nightly `thorough.yml` replays its
  seeds through TypeScript (task 10.5). Task 1.10 no longer expects `Roster-cap` to change.
- **Verification:** Peak pairs (task 1.7), the probe written by Rust and replayed by TypeScript
  (tasks 1.8, 2.4, 8.1), the probe scenario in the session-binding requirement, "A flush that
  replaces content counts its peak", and the nightly replay (task 10.5; `thorough.yml` runs 500
  seeds) are all there. Task 1.10 no longer expects `Roster-cap` to change.

### ✅ Verified - RF18 `dispatchActions` and the host's own dispatch batches share one sequence with no rule for mixing them
- **Severity:** Low
- **Confidence:** High
- **Evidence:** A dispatch batch must carry exactly the session's next inbound number
  (`mod.rs:697-705`). `dispatchActions` takes that number itself (D7). A host that also sends
  bytes, as `DomApplier` does with its own counter (`packages/web/src/dom.ts:1061-1065`), is then
  refused, as the delta's scenario shows, and the session exposes no member to read the next
  number (Rust has `next_dispatch_sequence`, `mod.rs:1309`). `dispatchActions`' action is "a host
  value" while a factory passes `DispatchArg`s by field name; the conversion and its failure
  (`nx-ir-dispatch` or a boundary code) are not stated.
- **Recommendation:** Expose the next inbound sequence on the session, or state that a session
  takes one of the two forms. Specify the action's form and what a value that does not fit the
  action type fails with.
- **Fix:** The session exposes `nextDispatchSequence` (Rust's `next_dispatch_sequence`), so byte and
  in-process dispatches mix on one session (D7, a new scenario, task 7.4). The action is a
  canonical host value of the action type; one that does not fit fails with `nx-ir-dispatch`, one
  past the input limit with `nx-ir-resource-limit`; the DOM sink builds it from `DispatchArg`s by
  field name.
- **Verification:** `nextDispatchSequence` is Rust's `next_dispatch_sequence` (`mod.rs:1309`). The
  action's form and its failures match `dispatch` (`mod.rs:697-745`: a record of another type fails
  with `nx-ir-dispatch`, the input limit is measured before the call). The mixing scenario and task
  7.4 cover it.

### ✅ Verified - RF19 Small wrong or unchecked statements
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `design.md:8`: "all 460 render-once records". The records hold 472 entries in 49 files, 443
    that render and 29 that fail; stage 1's runner reports 472.
  - `tasks.md:3-5` and `proposal.md:110`: the options parse "in `nx-ffi`". The limits are parsed
    in `crates/nx-api/src/session.rs:51-80` (`OptionsRequest`); `nx-ffi` passes JSON through.
  - Task 11.2's list omits documents that name the limits or the check's timing:
    `sites/website/src/content/docs/reference/concepts/sessions.md:77`,
    `docs/nx-value-stream.md:355` (the guards that fail a whole flush), `bindings/wasm/README.md:460`,
    `crates/nx-ir-runtime/README.md`, and the doc comments at
    `crates/nx-ir-runtime/src/error.rs:48-49`, `place.rs:57-58` and `bindings/wasm/src/types.ts:655`
    ("after a batch").
  - `design.md:192-195`, D4: "which is the gap stage 1 measured (RF30)". RF30 measured
    `renderOnce` against `evaluateFunction` in Node; it did not measure `DomApplier`.
  - D10's "holes whose reads are unconditional" and "scope slots" are not defined against the
    templates section (which holes qualify, and whether a call into a pure function disqualifies
    one), so task 8.1 cannot be checked.
  - "A token the session no longer holds SHALL dispatch nothing" (`DomSink` delegation): the
    session reports such a token in `stale`; say whether the sink surfaces it.
- **Recommendation:** Correct each.
- **Fix:** 472 entries (443 render, 29 fail, 49 files) in Context; the options parse is in
  `crates/nx-api/src/session.rs` (`OptionsRequest`) in task 1.1 and the proposal; task 2.5 lists
  `sessions.md:77`, `nx-value-stream.md:355`, `bindings/wasm/README.md:460`, the
  `nx-ir-runtime` README and the doc comments at `error.rs:48-49`, `place.rs:57-58` and
  `types.ts:655`; D4's RF30 claim is replaced by "not measured yet; the harness measures it"; D10
  defines an exact hole (scope slots only, read on every path, no call of any kind, no environment
  read); stale tokens from `DomSink` dispatches go to `onDispatched`.
- **Verification:** All six corrected: 472 entries in Context; the options parse in
  `crates/nx-api/src/session.rs` (`OptionsRequest`, line 51) in task 1.1 and the proposal; the
  documents and doc comments in task 2.5; D4's RF30 sentence; D10's definition of an exact hole;
  stale tokens to `onDispatched`.

### ✅ Verified - RF20 Open questions: where the recommendations hold and where they need more
- **Severity:** Low
- **Confidence:** Medium
- **Evidence and recommendation:**
  1. *A new limit.* Agree: counting rows into `maxLiveNodes` would change every recorded
     `liveNodes`. Define the unit first (RF9).
  2. *Peak within a call.* Agree, with the consequence written down: because Rust builds before
     it drops, a flush that replaces all rows needs twice the rows' nodes, so the usable size of
     a page that is replaced whole is half the limit. Pin both sides (RF17).
  3. *Where `DomSink` lives.* Agree with `@nx-lang/web/session`. The peer is required for that
     entry (RF13).
  4. *`undoFlush` now.* Agree only once RF1 is settled: it "falls out" of a mechanism the design
     has not chosen. Coverage is real (4 undo steps before any reload).
  5. *Which machine.* Agree; put the protocol in D12 and record machine, browser version and
     commit with the result (RF7).
  6. *Intrinsic handlers.* Agree to defer, but then the benchmark's interactive DOM is built by
     host factories; say so in the report (RF7).
  7. *Lists computed as values.* Agree; note that a hole's placed list is also uncounted (RF9).
  8. *Rust drops the check in `render_once`.* Agree; verified that no record fails with it.
  9. *Size budget.* Agree to report only.
  10. *Thresholds.* The geometric means are a reasonable pair. The per-row 1.10 and the memory
      rule are the ones likely to miss (RF4): a live tree with a cell and a record per hole
      against React's fibers is untested. Decide the rule for a miss before the work (RF3).
- **Fix:** Open questions rewritten with the review's points: 1 cites D9's unit; 2 states the half-limit
  consequence and the peak pairs; 3 the required peer; 4 depends on D5's undo slot, in B3; 5 the
  D12 protocol; 6 that factories build the clickable DOM and the report says so; 7 that a hole's
  placed list counts toward `maxLiveItems`; 10 the decided rule for a miss and H's checkpoint.
  Questions 11 to 13 record the thread's decisions as recommendations for the owner.
- **Verification:** Open questions 1 to 10 carry the review's points and 11 to 13 record the
  thread's decisions as recommendations for the owner.

## New Findings Discovered During 2026-12-09 18:28 Verification

Verified at `aec7dfef`. `openspec validate add-typescript-session --strict` (CLI 1.2.0) reports the
change valid. All twenty findings are verified; the nine below are defects in what the fixes added.

### ✅ Verified - RF21 The restore proof compares a failed step with the state before it, which is not what a failed flush, reset or dispatch leaves
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** D5 (`design.md:343-344`): "Every test of a failed call compares `dump` before and
  after it"; D14 (`design.md:618-619`), the conformance requirement
  (`specs/typescript-ir-runtime/spec.md:303-304`, "is what it was before the step"), the scenario
  "A failed flush restores the whole session" (`:236-239`, two dumps around the flush "SHALL be
  equal") and tasks 8.1 and 10.5 say the same. `dump` holds `now`, `flushed`, the journal's
  positions, the sequences and the pending inputs. Against that:
  - A failed flush or reset does not put back the state before the call. It sets
    `now = flushed`, undoes the journal to the last successful flush and takes the pending inputs
    (`mod.rs:901-908`). A flush with no pending input returns at once and cannot fail
    (`mod.rs:944-949`), so every failing flush starts with inputs in `now` and ends without them:
    the two dumps always differ. `reactive-runtime`, "A failed call changes nothing", requires
    this ("SHALL restore the session to what it held after its last successful flush").
  - A dispatch whose handler fails is still taken: `inbound` advances
    (`mod.rs:772-776`, "The batch is taken whether or not its handlers succeeded"), and the main
    spec says "The inbound dispatch sequence and the epoch SHALL NOT be restored".
  - Rust's own tests compare a failed flush with a clone taken after the last successful flush,
    not before the failing call (`rollback.rs:72-99`, `toggled` returns "the session as it was
    after its last flush").
  The runner as specified fails on the first failing flush of the corpus (`Roster-cap`).
- **Recommendation:** State the expected dump per call kind. After a failed `flush` or `reset`:
  the dump taken after the last successful flush, start, reset or undo, except the inbound
  sequence, which keeps its value, and the undo slot, which is unchanged. After a failed
  `setArguments`, `setEnvironment` or `realizeItem`: the dump before the call. After a failed
  `dispatch`: the dump before the call with the inbound sequence one higher when the batch was
  taken, and unchanged when it was refused. Correct D5, D14, the requirement, the scenario and
  tasks 8.1 and 10.5; the runner keeps the dump of the last successful flush to compare with.
- **Fix:** D5 now states what each failed call leaves, from `mod.rs`: a failed `flush` or `reset`
  restores the state after the last successful start, flush, reset or undo, keeps the undo slot,
  the epoch and the inbound sequence (`mod.rs:901-908`); a taken dispatch whose handler fails
  advances the inbound sequence (`mod.rs:772-776`); every other failure leaves the state before
  the call. Tests compare the dump after a failure with the dump of the last successful flush and
  the current inbound sequence for flush and reset (as `rollback.rs`' `toggled` clone does), with
  the dump before plus one inbound for a taken dispatch, and with the dump before otherwise. D14,
  the conformance requirement, the risk line, tasks 5.6, 8.1 and 10.5 say the same; the scenario is
  now "A failed flush restores the last flushed state" (inbound two higher, both dispatches
  discarded), and a new scenario, "A dispatch whose handler fails is still taken", pins the
  dispatch case.
- **Verification:** D5, D14, the conformance requirement, both scenarios and tasks 5.6, 8.1 and 10.5 now state
  what Rust leaves: `fail_flush` sets `now = flushed`, undoes the journal to the settled position
  and takes the inputs, touching neither the undo slot, the epoch, `inbound` nor the item failures
  (`mod.rs:901-908`); a taken dispatch advances `inbound` before its handler's error is returned
  and pushes no input (`mod.rs:772-776`); `set_arguments`, `realize_item` and a slotless
  `undo_flush` return before they change anything. One sentence of `proposal.md` still has the
  old rule (RF31).

### ✅ Verified - RF22 "The value sink refuses what the encoder refuses" names a failure that stage 1 removed
- **Severity:** Medium
- **Confidence:** High (Medium that no encoder refusal is reachable from a linked image)
- **Evidence:** The scenario (`specs/typescript-ir-runtime/spec.md:51-54`): "WHEN a root places a
  number in an `int` field that the wire cannot carry THEN the guarded `renderOnce`, the metered
  `renderOnce` and `startSession` SHALL each fail with `nx-ir-templates`". D4 step 2 gives the same
  example ("such as an `int` field's number outside its range") and task 11.3 tests "the values
  the encoder refuses (stage 1 RF27, RF34), which fail with the same code on both". Stage 1's
  RF27 and RF34 were bugs, and their fix removed the failure: `writesAsInt` answers true only for
  an integral number within `±2^53` (`runtime/typescript/src/session/schema.ts:84-92`), so every
  other number at an `int` position is written as a float, as Rust's `float_as_int` writes it
  ("nothing wraps, and no host value is reported as `nx-ir-templates`", stage 1 review RF34 fix).
  A runtime that met the scenario would fail where Rust returns a value. The int-or-float choice
  is made when the `Sv` is built, before the encoder, so every sink already receives the same
  value. What the encoders still refuse are broken invariants: a field the type lacks, a type that
  names itself, a type named before it was sent (`encode.ts:101`, `140`, `153`; `encode.rs:268`,
  `452`). This review's RF15 evidence gave the wrong example; the fix made it a requirement.
- **Recommendation:** Replace the scenario with what holds: a number an `int` field cannot hold as
  an int (`1.5`, `1e20`) gives the same value, a float, from the guarded `renderOnce`, the metered
  one and a `HostMirror`'s read of `startSession`'s first batch. Keep the rule that the commit's
  checks run for every sink, say that they guard invariants, and test them by handing the commit
  an op log that breaks one (a field index the type lacks) on the byte path and on a sink. Correct
  D4's example and task 11.3.
- **Fix:** The scenario is replaced by two: "A number an int field cannot hold as an int is a float
  on every path" (`1.5` and `1e20` give floats from both `renderOnce`s and the mirror's read of
  `startSession`, none failing) and "The commit's checks run for every sink" (a package test's op
  log with a field index its type lacks fails with `nx-ir-templates` on the byte path and on a
  sink). The commit requirement names the encoder's invariant refusals (a field the type lacks, a
  type that names itself, a type used before it is sent), says they guard invariants a linked image
  does not break, and that the int-or-float choice is made when the value is built. D4 step 2, D13
  and task 11.3 drop the `int` example the same way; parity is unchanged.
- **Verification:** The `int` refusal is gone from the scenario, the commit requirement, D4 step 2, D13 and
  task 11.3, and the float scenario holds: stage 1's test passes `1e20` and the like where a
  parameter says `int` and reads floats (`runtime/typescript/test/session.test.mjs:379-386`,
  `writesAsInt`, `schema.ts:84-92`). The scenario that replaced the refusal names a trigger
  neither encoder refuses (RF30).

### ✅ Verified - RF23 The benchmark's `Command` factory does not put a label update on the sink's text path
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** D12 (`design.md:530-534`): the factory "creates the `<button>` or `<a>` ... and
  places its NX content (the label text) inside, so a label update goes through the sink's text
  path and not through a factory's `update`". A factory receives its node's fields as `HostField`
  values, where a string is a string and only a node is a DOM node (`packages/web/src/dom.ts:36-46`,
  `988-993`). A label string in `Command`'s content is a field of the `Command` node: changing it
  marks the node dirty and calls the view's `update(fields)` at the end of the batch
  (`dom.ts:323`), and the factory sets the text itself. So "update every 10th" times 100 factory
  updates, which is what RF7 asked the design to settle. The text path applies only to a text
  child of an NX intrinsic element.
- **Recommendation:** Choose one and write the app's markup in D12. (a) Keep `tr`, `td` and `a`
  intrinsic and use one external component around the rows whose factory makes the `tbody`, takes
  the rows as content nodes and calls `listen(tbody, "click", ...)` with `args(event)` reading the
  row's id from the target; the label is then a text child of an intrinsic `a`, and 1,000 rows
  make no factory call. (b) Keep `Command` per link and say that label updates go through
  `update`, and report it. Variant (a) also removes two factory calls a row from the create rows.
- **Fix:** Variant (a). D12 now gives the app's shape with a markup sketch: every `tr`, `td` and
  `a` intrinsic, the label a text child of the intrinsic `a`, each `tr` with `data-id`; one `Rows`
  factory makes the `tbody`, takes the rows as content and keeps its children in order in
  `update`, and `listen`s for clicks with `args` reading the id from the target's `tr`; a `Command`
  factory per top-bar button with a fixed label. It says why (a factory has no content setter,
  `dom.ts:36-46`, `347-353`), that "update every 10th" and select make no factory call, and that
  create, replace, append, swap, remove and clear call `Rows`' `update` once a batch, which the
  report states. Tasks 3.2 (with a test that update every 10th calls no `update`) and 13.1 and open
  question 6 follow; a `dom-applier` scenario covers the bubbling delegation the app uses.
- **Verification:** D12's shape holds against `dom.ts`: only an element type has a content setter
  (`defineType`, `:347-353`), a `SET` or list op on an external node marks that node alone dirty
  (`:629-631`, `:667-668`), and dirty views are updated once at the end of the batch (`:322-325`).
  A label or class change addresses the `a` or the `tr`, not `Rows`, so it calls no factory. NX
  takes `data-` attributes (`examples/nx/complex.nx:88`) and content on an external component
  (`specs/ir-conformance/components/main.nx:4`). Tasks 3.2 and 13.1 and open question 6 follow.

### ✅ Verified - RF24 Delegating to the nearest listening ancestor changes what a non-bubbling event means
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The MODIFIED requirement (`specs/dom-applier/spec.md:33-35`) and D11: one
  capture-phase listener at the container, and "on an event SHALL dispatch for the nearest
  listening element from the target up to the container", for every type, `focus`, `blur` and
  `mouseenter` named. A capture listener at the container does see these events, with the element
  they were fired at as the target. But walking up from the target gives a listening ancestor an
  event a listener on it would never receive: `listen(panel, "mouseenter", ...)` dispatches each
  time the pointer enters any descendant of the panel, and `listen(form, "focus", ...)` dispatches
  when an input inside gains focus (the meaning of `focusin`). The scenario tests only the case
  where the target is the listening element.
- **Recommendation:** For a type that does not bubble, dispatch only when the target is itself a
  listening element; walk to ancestors only for types that bubble. Say how the applier tells them
  apart (`event.bubbles`). Add a scenario: a wrapper that listens for `focus` receives nothing
  when a child input gains focus.
- **Fix:** The `dom-applier` requirement and D11 now dispatch for the nearest listening ancestor only
  for an event that bubbles (`event.bubbles`), and for one that does not only when the target
  itself listens. New scenarios: a wrapper listening for `focus` gets nothing when an inner input
  gains focus; a `tbody` listening for `click` gets a click on a link in a row. Tasks 12.2 and 12.5
  follow.
- **Verification:** The requirement, D11, the two new scenarios and tasks 12.2 and 12.5 dispatch to an
  ancestor only for an event with `event.bubbles`, and to the target alone otherwise.

### ✅ Verified - RF25 `maxLiveItems`' third unit is not a structure apart from leaf items
- **Severity:** Low
- **Confidence:** High
- **Evidence:** D9 and the "Guards are always on" delta count "one for each item a leaf holds" and
  also "one for each item a value hole places as several items (`<div>{names}</div>`)". A value
  hole of a stream tnode is a block position (`openspec/specs/reactive-runtime/spec.md:280`), an
  instance holds "the block of each stream hole" (`live.rs:151-152`), and the content of that block
  for `{names}` is a leaf with one `Item` per name (`BlockKind::Leaf`, `place.rs:747-766`; the
  main spec's "A leaf in a value hole", `:900`). So the three names are leaf items already, and
  the third bullet either counts them twice or counts nothing. Task 1.3 asks for a unit test "for
  each structure counted". The only other list the live tree holds is `Placed::List`, a list
  inside data that holds a node, which the bullet does not describe.
- **Recommendation:** Drop the third bullet and say that a value hole's items are the items of its
  leaf, or name the structure meant (`Placed::List` entries) and give its arithmetic. State what
  `<div>{names}</div>` with three names counts.
- **Fix:** The third bullet is dropped from D9 and from the `reactive-runtime` delta: a value hole's
  several items are its leaf's items (`BlockKind::Leaf`, `place.rs:747-766`) and are counted once,
  as that leaf's; `<div>{names}</div>` with three names counts three. D9 also says `Placed::List`
  is not counted (its nodes are). The proposal's summary and task 1.3 (with a unit test for the
  three-name case) follow.
- **Verification:** D9, the `reactive-runtime` delta, the proposal and task 1.3 count rows and leaf items
  only, with the three-name case stated; `fill_leaf` makes one `Item` per value
  (`place.rs:747-766`). Task 2.2 and open questions 1 and 7 keep the old wording (RF31).

### ✅ Verified - RF26 The note of a failed flush is not written as `sdk-wasm` writes it
- **Severity:** Low
- **Confidence:** High
- **Evidence:** D1, the live-session requirement, "TypeScript runtime diagnostics carry a note" and
  task 5.5 say the note holds the discarded inputs "written as `sdk-wasm` writes them
  (`["dispatch 3", "realizeItem 2"]`)". That array is what `undoFlush` returns. The note is a
  sentence: `Discarded inputs: dispatch 3, realizeItem 2.`, appended to the diagnostic's own note
  when it has one (`crates/nx-api/src/session.rs:163-175`). A host that reads the note from both
  runtimes gets two forms if TypeScript follows the example.
- **Recommendation:** Quote the sentence form, say it follows any note the diagnostic already
  carries, and keep the array for `undoFlush` only.
- **Fix:** D1, the live-session requirement's wording, the note requirement, its scenario
  (`Discarded inputs: setArguments, dispatch 0.`) and task 5.5 now give `sdk-wasm`'s sentence form
  `Discarded inputs: dispatch 3, realizeItem 2.`, placed after the diagnostic's own note and a
  space (`crates/nx-api/src/session.rs:163-175`); the array form is kept for `undoFlush` only.
- **Verification:** D1, the live-session requirement, the note requirement, its scenario and task 5.5 give
  the sentence `flush_failure` writes (`crates/nx-api/src/session.rs:163-175`), and the array is
  kept for `undoFlush`. One difference stays and is allowed by the scenario's "ends with":
  `sdk-wasm`'s diagnostic has `In <declaration>.` as its own note before the sentence, where
  `NxIrDiagnostic` has `declaration` as a member and no note of its own.

### ✅ Verified - RF27 D5 describes `undoFlush` more narrowly than Rust does it
- **Severity:** Low
- **Confidence:** High
- **Evidence:** D5 (`design.md:330-332`) and task 10.2: `undoFlush` "undoes the journal's last
  flush segment, and returns the inputs that flush had flushed". Rust undoes both segments, the
  records since the flush and the flush's interval (`tables.rs:397-402`); returns the inputs the
  flush flushed followed by those taken after it (`mod.rs:1234`); puts back the item failures of
  the flush before (`mod.rs:1229`); and gives back the epoch and the inbound sequence only when
  the undone call was a reset (`mod.rs:1230-1233`). The undo slot is also emptied by the call, so
  a second undo fails with `nx-session-undo`.
- **Recommendation:** Write the four points into D5 and task 10.2, and add the item failures to
  what `dump` holds.
- **Fix:** D5 now lists what `undoFlush` does, from `mod.rs:1205-1236`: it takes the slot (a second
  undo fails with `nx-session-undo`); puts `Held` back as `now` and `flushed`; undoes both journal
  segments back to the flush before (`tables.rs:397-402`); puts back that flush's item failures;
  gives back the epoch and inbound sequence only for an undone reset; and returns the undone
  flush's inputs followed by those taken after it. Task 10.2 says the same, and `dump` holds the
  item failures.
- **Verification:** D5 and task 10.2 match `undo_flush` (`mod.rs:1207-1245`) point by point: the slot is
  taken, `Held` is put back twice, `tables.undo_flush` undoes to record 0 (`tables.rs:397-402`),
  the item failures are put back, the epoch and `inbound` only for a reset, and the slot's inputs
  are returned with the pending ones appended. `dump` holds the item failures.

### ✅ Verified - RF28 D3's table says suites are ported that need more test access than `$session` gives
- **Severity:** Low
- **Confidence:** High
- **Evidence:** D3 ports `mod.rs` "except those about reload or the stack budget" and
  `rollback.rs` and `undo.rs` "through `$session.clone` and `$session.setLimits`". Many of those
  tests rest on `probe.rs`, counters and fault injection that belong to the Rust implementation:
  panic injection (`rollback.rs:243-327`, `undo.rs:239-261`, `mod.rs`
  `a_call_that_panics_leaves_the_session_as_it_was`), table-write counts (`rollback.rs:129`,
  `162`, `345`), slot-page copy counts (`rollback.rs:397-449`; `mod.rs` `one_tap_copies`,
  `one_hole_copies`) and name-hash, name-scan and conversion counts (`mod.rs`
  `a_flush_hashes_no_name...`, `a_dispatch_hashes_a_fixed_number_of_names`). Task 8.2's reasons
  for leaving a test out are "reload, stack budget, or a later part". The page-copy tests are the
  ones that would prove D5's write barrier copies one page and not more. `reloading.rs` (24
  tests) is absent from the table.
- **Recommendation:** Add a column or a note per suite for the probe-dependent tests: which get a
  TypeScript counterpart through a test-only probe in the metered entry (a thrown non-diagnostic
  error at a chosen point, page and slot copy counts), and which stay Rust-only because they
  measure Rust's maps. List `reloading.rs` as stage 3.
- **Fix:** D3's table lists `reloading.rs` (24) as stage 3 and points to a new list of the probe
  tests: fault injection, table-write counts and page and slot copy counts are ported through a
  test-only `$session.probe` in the metered entry (counts, and a fault point that throws a
  non-diagnostic `Error` after a chosen number of table writes or at the next call); name-hash,
  name-scan, field-build and conversion counts stay Rust-only; the per-item guard count is ported
  if the TypeScript engine guards per item, otherwise listed. D5's `$session` and tasks 5.7 and
  8.2 add the probe and the new reason for leaving a test out.
- **Verification:** D3's table lists `reloading.rs` and the probe list names tests that exist
  (`rollback.rs:243-327`, `397-449`; `undo.rs:239`; `mod.rs`'s `one_tap_copies`,
  `a_one_hole_dispatch_and_flush_copy_no_table`, `a_flush_hashes_no_name_...`,
  `a_dispatch_hashes_a_fixed_number_of_names`, `the_probe_counts_a_conversion_at_the_api`,
  `a_flush_guards_the_items_it_works_in_and_not_each_kept_item`). `$session.probe` is in D5 and
  task 5.7, and task 8.2 has the Rust-only reason.

### ✅ Verified - RF29 Small leftovers of the fixes
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `design.md:693` (Migration Plan): "part A's changelog entry says so"; task 2.5 and the RF16
    fix: "the repository has no package changelog". The repository has one changelog,
    `src/vscode/CHANGELOG.md`, which records runtime changes by release, breaking ones included
    (0.13.0, "Reactive sessions"). It is written at release, so no entry is due in part A, but the
    two statements disagree and neither is accurate.
  - The `rust-ir-runtime` delta "resource-limit diagnostics name the limit" still lists
    `maxBatchCells` among the limits "for evaluating once", while this change frees `render_once`
    from it.
  - `onError` defaults to `globalThis.reportError`, which Node 22 does not define (checked on
    v22.23.5), where the jsdom tests of task 12.5 and any non-browser host run.
  - `MountOptions.factories` against `DomApplierOptions.components` (`dom.ts:83`) for the same
    record of factories.
  - No task covers `realizeItem` refused with `nx-session-item` on a sink that takes no items; it
    is in the sink requirement but in no scenario, and task 8.5 covers scenarios.
- **Recommendation:** Correct the Migration Plan sentence and name the changelog and when its
  entry is written; reword the Rust requirement so `maxBatchCells` applies to a session's batches
  only; give `onError` a defined fallback (`console.error`, or rethrow in a new task); use one
  option name; add the refusal to task 9.1 or a scenario.
- **Fix:** (1) The Migration Plan says part A's PR states the breaking change and that
  `src/vscode/CHANGELOG.md`, the repository's one changelog, is written per release, so the
  release that ships this adds the entry and no part writes one; task 2.5 says the same. (2) The
  `rust-ir-runtime` delta lists five limits for evaluating once and a session, and binds
  `maxBatchCells` to a session's batches only. (3) `onError` falls back to `globalThis.reportError`
  where defined and `console.error` otherwise (D11, the `dom-applier` requirement, task 12.3 with a
  Node test). (4) `MountOptions.factories` is renamed `components`, as `DomApplierOptions` names it,
  in D11, the requirement and task 12.3. (5) Task 9.1 and a new scenario, "A sink that takes no items
  refuses a realization", cover `realizeItem` refused with `nx-session-item`.
- **Verification:** All five hold: the Migration Plan and task 2.5 agree on `src/vscode/CHANGELOG.md`; the
  `rust-ir-runtime` delta names five limits for both and binds `maxBatchCells` to a session's
  batches; `onError` has the `console.error` fallback in D11, the requirement and task 12.3;
  `MountOptions.components` is used throughout (`DomApplierOptions.components`, `dom.ts:83`); and
  task 9.1 and the new scenario cover the `nx-session-item` refusal.

## New Findings Discovered During 2026-12-09 18:41 Verification

Verified at `a5153e5c`. `openspec validate add-typescript-session --strict` (CLI 1.2.0) reports the
change valid. RF21 to RF29 are verified; the two below are defects in what their fixes added.

### ✅ Verified - RF30 The scenario "The commit's checks run for every sink" names a trigger neither encoder refuses
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The scenario (`specs/typescript-ir-runtime/spec.md:57-60`): "WHEN a package test
  hands the commit an op log that names a field index its type lacks ... THEN both SHALL fail with
  `nx-ir-templates`". Task 11.3 has the same test, and D4 step 2 and the commit requirement
  (`:263-264`) list "a field the type lacks" as a refusal of an op log. Neither encoder checks a
  field index of an op or of a record value: `fields` passes each index through
  (`runtime/typescript/src/session/encode.ts:205-207`, `crates/nx-ir-runtime/src/session/encode.rs:239-244`),
  and `encodeBatch` writes what it is given. The "has no field" refusal is in `typeStatic`
  (`encode.ts:98-101`, `encode.rs:450-452`): a static record of a stream template that names, by
  name, a field its type does not have, met when the template is defined at its first `instance`
  op (`encode.ts:227`). So a commit ported from the encoder accepts the scenario's op log, and one
  that met the scenario would hold a check Rust's encoder does not have, against the requirement's
  "as Rust's encoder's do". This review's RF22 recommendation gave the wrong trigger.
- **Recommendation:** Name a trigger the encoders refuse. From an op log alone: an `instance` op
  whose template holds a static record with a field name its type lacks (TypeScript's op carries
  the template, `encode.ts:250-251`). With a broken schema: a type that names itself through its
  union or an action type. Reword "a field the type lacks" in the requirement and D4 as "a static
  record with a field its type lacks", and correct the scenario and task 11.3.
- **Fix:** Checked both encoders. The refusals they share are a template's static record naming a
  field its type lacks (`encode.ts:98-101`, `encode.rs:450-452`) and a type that names itself
  through its union or an action type (`encode.ts:140`, `nx-value-stream/src/schema.rs:300-304`);
  neither checks a `create` op's or a record value's field index. TypeScript's "named before it was
  sent" (`encode.ts:153`) and Rust's non-template instance (`encode.rs:268`) are one-sided guards.
  D4 step 2 now lists the two shared refusals with their lines, says neither encoder checks a
  field index, and names the one-sided guards as no refusal of an op log; the commit requirement
  lists "a template's static record that names a field its type lacks, a type that names itself
  through its union or an action type" (the "type used before it is sent" item is gone); the
  scenario and task 11.3 now hand the commit an `instance` op whose template holds a static record
  naming a field its type lacks.

### ✅ Verified - RF31 Three places keep the wording RF21 and RF25 replaced
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `proposal.md:70` (Conformance): "and a session unchanged by every failed step". D5 and D14
    now say a failed flush leaves the last flushed state and a taken dispatch advances the inbound
    sequence, so a session is changed by most failed steps.
  - Task 2.2: "count rows, leaf items and a value hole's placed items against `maxLiveItems`", and
    open question 1: "counting rows, leaf items and a value hole's placed items". Both list three
    units, where D9 and task 1.3 count two and say the third is the second.
  - Open question 7: "A value hole's placed list is counted by `maxLiveItems` (D9)", beside D9's
    "A `Placed::List` ... is not counted".
- **Recommendation:** In the proposal, "and the session's state after every failed step, as D5
  gives it". In task 2.2 and question 1, "rows and leaf items (a value hole's items among them)".
  In question 7, "the items a value hole places are leaf items and are counted".
- **Fix:** `proposal.md` Conformance now reads "and the session's state after every failed step,
  as D5 gives it"; task 2.2 and open question 1 count "rows and leaf items (a value hole's items
  among them)"; open question 7 says "The items a value hole places are leaf items and are counted
  by `maxLiveItems` (D9)".

## Questions

- Is a TypeScript session expected to be cloneable for tests, as Rust's is? RF1 and RF8 depend on
  the answer.
- For the gate, may the NX app take row data from the host, or must it build it in NX?
- Should `DomSink` exist if the harness shows NX through the byte path and `DomApplier` already
  within the gate, or is it required regardless?

**Answers (thread decisions, recorded in `design.md` open questions 11 to 13 as recommendations
for the owner):**

- Cloneable for tests: follow Rust's mechanism (copy-on-write snapshots and journaled tables, D5),
  with a test-only `$session.clone`, `dump` and `setLimits` in the metered entry.
- Gate app data: the NX app may take row data from the host; row rendering, keys and updates go
  through NX.
- `DomSink`: required in stage 2 regardless (owner's decision); the byte path with `DomApplier` is
  measured beside it as a baseline.

## Summary

The deltas are well formed and the facts about the corpus, sizes and Rust's guard code are mostly
right. The proposal is not ready to implement as written, for three reasons.

1. Two mechanisms at the centre of the port are described as Rust has them and are not: failed
   calls are restored from a copy-on-write snapshot of the live tree, not a journal (RF1), and
   the encoder can fail a call and owns journaled state, so the sink seam as drawn does not hold
   for the default sink (RF2, RF6).
2. The benchmark gate is contradictory about what a miss means, is specified inside a permanent
   requirement, is measured after all the engine work, and has details open that decide its
   result (RF3, RF4, RF7). The one measurement available now, 35 ms to build 1,000 rows in
   stage 1, says to measure first.
3. Several requirements cannot be met or tested as written: the type-assignability claim (RF5),
   the memory test (RF10), the lazy-range rule for keyed loops (RF11), "same event" (RF17), and
   four main-spec requirements that need deltas (RF14).

Part A is close: RF9, RF10, RF11 and RF17 are wording and test changes. Parts B and C need RF1,
RF2 and RF4 answered in the design before the tasks are sized.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF1 | High | High | D5 misdescribes Rust's rollback; TypeScript's is not designed |
| RF2 | High | High | The byte sink can fail a call and owns journaled state |
| RF3 | High | High | Gate is both a hard archive rule and the owner's call, inside a requirement |
| RF4 | High | Medium | Gate measured last; stage 1 builds 1,000 rows in 35 ms; `DomSink`'s gain unmeasured |
| RF5 | Medium | High | `NxSession` not assignable to `sdk-wasm`'s; errors, `note`, `dispose` differ |
| RF6 | Medium | High | `NxSink` and `SinkValue` miss open records, function values, numbering |
| RF7 | Medium | Medium | Harness: Solid build, memory metric, run protocol, app shape, data |
| RF8 | Medium | High | The Rust tests to port are in other files; they need clone and option access |
| RF9 | Medium | High | `maxLiveItems` unit undefined; "plus that one" wrong; defaults exceed small hosts |
| RF10 | Medium | Medium | The 1.5 GB memory test bounds the expected value and is not portable |
| RF11 | Medium | High | Lazy-range rule conflicts with keyed loops; one caller, not several |
| RF12 | Medium | High | `listen` has no action values, is not on `DomApplier`, lacks a delta |
| RF13 | Medium | High | `mountSession`: no path for effects, stale tokens or a failed flush |
| RF14 | Medium | High | Four contradicted requirements have no delta |
| RF15 | Medium | Medium | Guarded and metered `renderOnce` can fail differently |
| RF16 | Medium | Medium | Four PRs: split B and C, land the harness first, keep docs with code |
| RF17 | Medium | High | "Same event" is not recorded by scripts; nightly stress is Rust only |
| RF18 | Low | High | `dispatchActions` and byte dispatches share a sequence with no rule |
| RF19 | Low | High | 460 records is 472; options parse is in `nx-api`; documents missed |
| RF20 | Low | Medium | Open questions: agree with most; 4 and 10 depend on RF1, RF3 and RF4 |

## Verification 2026-12-09 18:28

At `aec7dfef`. Every fix was checked against the proposal, the design, the tasks and the deltas, and
its claims against `crates/nx-ir-runtime/src/session/`, `crates/nx-api`, `bindings/wasm`,
`packages/web`, `runtime/typescript` and `openspec/specs/`. `openspec validate --strict` passes.

- **Verified (20):** RF1 to RF20.
- **Reopened (0).**
- **New (9):** RF21 to RF29, each a defect in text a fix added. RF21 to RF23 should be settled
  before the tasks are started: RF21 and RF22 are requirements a correct port cannot meet, and
  RF23 decides what the gate's update row measures.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF21 | Medium | High | Restore proof compares with the state before a failed step; a failed flush restores the last flushed state, and a failed dispatch is still taken |
| RF22 | Medium | High | The "encoder refuses" scenario names an `int` failure stage 1 removed; Rust writes a float |
| RF23 | Medium | Medium | `Command`'s label is a factory field, so label updates run `update`, not the text path |
| RF24 | Low | High | Nearest-ancestor delegation gives non-bubbling events bubbling meaning |
| RF25 | Low | High | `maxLiveItems`' value-hole unit is the leaf's items again, or nothing |
| RF26 | Low | High | The note's form is a sentence in `sdk-wasm`, not the array quoted |
| RF27 | Low | High | `undoFlush`: both journal segments, later inputs, item failures, epoch only for a reset |
| RF28 | Low | High | Probe-dependent Rust tests are listed as ported with no probe in TypeScript |
| RF29 | Low | High | Changelog sentence, `maxBatchCells` for evaluate once, `reportError` in Node, option name, a missing task |

## Verification 2026-12-09 18:41

At `a5153e5c`. Each fix of RF21 to RF29 was checked against the proposal, the design, the tasks and
the deltas, and its claims against `crates/nx-ir-runtime/src/session/`,
`crates/nx-api/src/session.rs`,
`packages/web/src/dom.ts` and `runtime/typescript/src/session/`. `openspec validate --strict`
passes.

- **Verified (9):** RF21 to RF29.
- **Reopened (0).**
- **New (2):** RF30 and RF31. RF30 should be settled before task 11.3 is started: its scenario
  fails on a commit ported from the encoder.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF30 | Medium | High | No encoder refuses an op's field index; the refusal is a template's static record with a field name its type lacks |
| RF31 | Low | High | `proposal.md:70` still says "unchanged by every failed step"; task 2.2 and questions 1 and 7 keep the three-unit wording |

**RF30 and RF31 verification (coordinator, 2026-12-09).** The cited refusals exist as stated
(`encode.ts:98-101`, `encode.rs:450-452`); `proposal.md` no longer says the session is unchanged by
every failed step; D9's `Placed::List` wording and open questions 1 and 7 agree.

## New Findings Discovered During 2026-12-09 22:06 Review

Implementation review of **part A** (the memory guard in both runtimes), commits
`92e6f7a9..ec874237`, against D9, D14, tasks 1 and 2 and the deltas of `reactive-runtime`,
`rust-ir-runtime`, `typescript-ir-runtime` and `sdk-wasm`. No code was changed.

**Reviewed code:** `crates/nx-ir-runtime/src/{eval.rs,error.rs,session/{place,flush,items,live,mod,options,probe,rollback,undo}.rs}`,
`crates/nx-ir-runtime/tests/{session_scripts,session_stress}.rs`, `crates/nx-api/src/session.rs`,
`crates/nx-api/tests/{range_allocation.rs,codegen/ir_session_tests.rs}`,
`crates/nx-api/examples/session_bench.rs`, `runtime/typescript/src/session/{engine,place,index,options}.ts`
with the committed `dist`, `runtime/typescript/test/*.mjs`, `runtime/typescript/bench/memory.mjs`,
`bindings/wasm/{src/types.ts,test/session.test.ts,README.md}`, the READMEs and `docs/`, the peak
scripts and the probes under `specs/value-stream/runtime/`, and design.md's *As built* and
*Measured* text.

**What was run, at `ec874237`:**

- `cargo test -p nx-ir-runtime`, the same with `--features metered`, `cargo test -p nx-api --test
  codegen_parity` (381 pass) and `--test range_allocation`: all pass.
- `runtime/typescript`: `pnpm test` passes (472 render-once records, 74 script starts, 9 limit
  probes, 0 expected differences). A clean `node build.mjs` leaves `git status` clean, so the
  committed `dist` is the build of the sources.
- `openspec validate add-typescript-session --strict`: valid.
- **A crossed sweep of my own, both runtimes.** Ten programs (a loop of nodes, a loop of items, a
  bare loop, nested loops, a keyed range, a value hole placed twice, a list built as a value, data
  records, branches inside rows, components inside rows), each started under every pair of
  `maxLiveNodes` 0 to 39 and `maxLiveItems` 0 to 59, and under `maxFuel` 0 to 399 against four
  pairs of tight live limits: 40,010 starts. Rust's `Session::start` (and `render_once`, which
  agreed with it at every pair) and TypeScript's `$session.render` gave the same outcome in every
  case: the same limit name and value on a failure, and the same fuel, live nodes and live items
  on a success. In Rust `live_items` equalled `counted_live_items` at every success.
- **Rust flushes of my own.** `page(n)` started at 3, set to 100,000,000 and flushed under
  `maxLiveNodes` and `maxLiveItems` of 1,000: the unkeyed loops fail naming the live limit having
  allocated 2.4 MiB and 1.5 MiB in all; then 5, 1 and a `reset` leave `live_items` equal to the
  walk each time. The keyed loop evaluates keys until the fuel ends, as D9 says it does.
- **Mutations of the Rust engine**, each run against the session unit tests, `session_scripts`,
  `session_stress` and the session tests of `codegen_parity`: taking `maxLiveItems` out of
  `whole_call` fails the `realized-items` probe; counting a replaced leaf item at its net (a lower
  peak in `reconcile`) fails the probes; a miscount fails the walk check in `session_scripts`. The
  one that survived is RF32.

Not run: `bindings/wasm`'s tests (no wasm toolchain here; the new test reads correctly), and the
Rust `session_bench` before/after of task 1.12, whose numbers I did not re-measure. By reading, part
A adds one add and one compare for each node created and each row or leaf item created or dropped,
and `probe::live` compiles to nothing outside `cfg(test)`, so "within noise" is plausible.

**Verdict.** The implementation is correct as far as I could drive it: both runtimes fail at the
same event with the same limit, the counts are right, ranges are lazy on the first build and on a
rerun, the keyed path still lists its keys first, no golden changed, and a successful run's bytes,
fuel and value are what they were. No High finding. The findings below are a gap in what the
committed tests pin, and documents.

### ✅ Verified - RF32 No committed test pins the order of a live count against the fuel, or of the two live counts against each other, in Rust or across the runtimes
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** D9's "same event" depends on where each count rises among the charges:
  `build_row` counts the row before the iteration is charged (`place.rs:516-518`), `fill_leaf`
  counts a leaf's items before any is placed (`place.rs:790`), `emit_instance` counts after the
  holes (`place.rs:1379`). Moving `self.items_alive(1)?` in `build_row` to after
  `machine.metered(... iteration ...)` passes every Rust test (`--lib session`, `session_scripts`,
  `session_stress`, `codegen_parity session`). The limit probes sweep one limit at a time with the
  other two at their defaults (`session_scripts.rs:786-808`), so they cannot see which of two tight
  limits fires first; `a_loop_that_makes_no_node_stops_at_the_item_limit` (`mod.rs:2115`) checks
  the item peak, not the fuel. TypeScript does pin it, for itself only
  (`session.test.mjs`: "the fuel of three rows is enough to reach it", and the fuel sweep against
  `maxLiveNodes: 5`). So Rust could drift from TypeScript at these three points with every
  committed test green; my crossed sweep found no difference today.
- **Recommendation:** Add a crossed sweep to the probes: for each probed script, `maxFuel` across
  its range under a tight `maxLiveNodes` and a tight `maxLiveItems` (and the two live limits
  against each other), recorded as the single-limit sweeps are and replayed by TypeScript. A Rust
  unit test mirroring the TypeScript fuel-of-three-rows check would be the minimum.
- **Fix:** (3c0500d2) `probe` in `tests/session_scripts.rs` now also writes `crossed` sweeps to each
  probe: `maxFuel` under each value of `maxLiveNodes`, and of `maxLiveItems`, under which the start
  fails, and under both one below the least the start passes; and `maxLiveItems` under each value
  of `maxLiveNodes` below the least under which every call gives what it gives under the defaults
  (208 sweeps in the three probes). Rust compares every call's outcome; `render-once.test.mjs`
  replays each start at every listed value and the value below it. Checked by mutation: moving
  `items_alive(1)` after the iteration charge in `build_row`, or a new leaf's count after its
  items are placed in `fill_leaf`, fails `the_limit_probes_are_recorded`; the first in
  `place.ts` fails four crossed replays. Documented in `specs/value-stream/README.md` and D14's
  *As built*. Regenerated with `NX_UPDATE_CORPUS=1 cargo test -p nx-ir-runtime --features
  metered --test session_scripts`; the probe diffs are additions only.
- **Verification:** Satisfactory. The three probes hold 208 crossed sweeps (15, 93 and 100), of the four
  kinds the fix names, and the diff of the probes is additions only. Mutations of my own at
  `873ee793`: in Rust, moving `items_alive(1)` after the iteration charge in `build_row`, counting a
  new leaf's items after they are placed in `fill_leaf`, and counting an instance's nodes before
  its holes are filled each fail `the_limit_probes_are_recorded` (the first two with and without
  `metered`); the unit tests and `session_stress` still pass under them, so the probes are what
  pins the order. In TypeScript, the row mutation in `place.ts` fails eight crossed replays of
  `rows` and `session-updates` and one test of `session.test.mjs`, and the leaf mutation fails
  crossed replays of `realized-items`. The runner refuses a corpus of under 100 crossed sweeps.

### ✅ Verified - RF33 The scripts record no live-item count, so the two runtimes' counts are never compared on a success
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `expected.json` records `liveNodes` for the start and each step and the TypeScript
  runner compares it; `liveItems` appears in no file under `specs/`. Rust checks its counter
  against a walk of its own tree (`session_scripts.rs:165`), and TypeScript returns
  `Rendered.liveItems`, but nothing compares one runtime's count with the other's except through
  the outcome of a limit on three probed scripts. A TypeScript count that was off by a constant on
  some structure the three scripts lack would pass. It matters more from part B1, when
  TypeScript's count also falls.
- **Recommendation:** Record `liveItems` beside `liveNodes` in each script's `expected.json` (start
  and steps) and compare it in the TypeScript runner; add it to D14's list of what is compared.
  This regenerates every expected file once, so it is cheapest to do before B1's runner lands.
- **Fix:** (3c0500d2) `wrote` records `liveItems` beside `liveNodes` for the start and each batch
  step, regenerated by the same command (75 expected files; the diff adds only `liveItems` lines,
  no `.nxcs` changed). `render-once.test.mjs` compares it at each start and
  `session-bundles.test.mjs` between the two builds; the README, design.md's two lists of what is
  compared, and `typescript-ir-runtime`'s two requirements name it. Steps are compared from B1,
  when the session runner lands.
- **Verification:** Satisfactory. The diff of the expected files is 291 added `liveItems` lines and
  nothing else, no `.nxcs` changed, `wrote` records it for the start and each batch step (Rust
  compares the whole expected file, and its walk check still stands), `render-once.test.mjs`
  compares it at each of the 74 starts and `session-bundles.test.mjs` between the builds; the
  README, design.md and both requirements of `typescript-ir-runtime` name it. Steps compared from
  B1, as stated.

### ✅ Verified - RF34 The worker profile's "holds at most about 30 MB" is the live tree only, and a render at the profile needs more than 40 MB
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `runtime/typescript/README.md` ("holds at most about 30 MB in this runtime with
  both limits reached, and about 45 MB in the Rust runtime") and `crates/nx-ir-runtime/README.md`
  ("hold at most about 45 MB") compute the figure from `bench/memory.mjs` and
  `session_bench --memory`, which measure what the engine's live tree holds after the build, on
  the `rows` page. A call also holds its ops, its batch, the mirror and the value it returns, and
  a node's or an item's cost depends on the program (a row's nested blocks are not counted; an
  item's value can be large). Measured here: `renderOnce` of `rows` `Page` with `count: 4990`
  (24,950 nodes and about 35,000 items, inside the profile) runs out of heap under
  `--max-old-space-size=40` and succeeds under 48, where the same script at `count: 10` runs under
  8. The profile still fits a 128 MB worker with room, so the advice stands; the bound stated does
  not.
- **Recommendation:** Say what the number is: about 30 MB (45 MB in Rust) for the live tree of a
  page shaped like `rows`, with a render or a flush needing more while it runs (about half as much
  again in TypeScript on that page), and drop "at most". The same wording in design.md's
  *Measured (task 1.11)*.
- **Fix:** (3439bbd9) Both READMEs and design.md's *Measured (task 1.11)* drop "at most", say the
  per-node figures are the live tree, that a call needs more while it runs and that cost depends on
  the program, and give measured whole-render numbers on `rows` at 4,990 rows (24,960 nodes, 34,936
  items): TypeScript's live tree 25 MB, a whole `renderOnce` needs a 41 MB heap (7 MB for ten
  rows); Rust's started session 38 MB, its start peaks at 43 MB, `render_once` at 87 MB.
  `bench/memory.mjs` now finds the least `--max-old-space-size` for the render, and `session_bench
  --memory` tracks the allocator's peak, so both numbers are reproducible.
- **Verification:** Satisfactory. Both READMEs and design.md drop "at most" and say what the figures
  are. Both benches re-run here: `bench/memory.mjs` gives 24,960 nodes, 34,936 items, a live tree
  of 24.9 MB and a least heap of 40 MB (8 MB for ten rows) against the 41 and 7 written;
  `session_bench --memory` gives 37.8 MB held, 42.8 MB at the start's peak and 86.7 MB for
  `render_once`. The Rust peak counts a `realloc` as old and new together, so it is an upper
  figure, which suits the advice.

### ✅ Verified - RF35 The TypeScript speed numbers recorded for task 1.12 do not reproduce; the step is noise in both directions
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** design.md records "`question-flow` render 700 µs and 571 µs at 0.79" and
  "`large-catalog` render ... 0.95". Three runs here of `node bench/compare.mjs --base 92e6f7a9
  --report-only` (5, 9 and 9 rounds) gave `question-flow / render` median ratios of 1.16 (named
  slower), 1.03 and 1.05, with round ratios from 0.66 to 1.94, and `large-catalog / render` 0.99,
  0.87 and 1.01. Nothing part A does to a render that stays inside its limits explains a 21%
  gain or a 16% loss (it removes a few `pastLiveNodes` tests and adds a count per row and leaf),
  so both are the machine. `dist/src/index.js` is byte-identical to the base's, as stated.
- **Recommendation:** Record the TypeScript result as "within the noise of this machine (round
  ratios from about 0.7 to 1.9 on `question-flow` render)" and not as a ratio below one. If a
  real number is wanted, measure on a quiet machine with more rounds.
- **Fix:** (3439bbd9) design.md's *Measured (task 1.12)* records the TypeScript result as within the
  noise of the machine, in both directions, listing the first run's 0.95 and 0.79 beside the
  review's 0.99/0.87/1.01 and 1.16/1.03/1.05 and single rounds of about 0.7 to 1.9, and claims no
  ratio. Not re-measured.
- **Verification:** Satisfactory. *Measured (task 1.12)* claims no ratio, gives both sets of runs
  and the range of single rounds, and says what a real number would need. Not re-measured.

### ✅ Verified - RF36 The allocation test covers the first build only; the requirement also covers a rerun
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `rust-ir-runtime`'s requirement says a range loop with no key allocates no list
  "on its first build or when a rerun matches its rows". `tests/range_allocation.rs` starts a
  session and nothing else. `rerun_for` was changed for this (`flush.rs:616-650`, the `from_of`
  closure and the capped capacities), and a later change that listed positions again there would
  pass every test. By hand the rerun is right: 2.4 MiB allocated for a flush that grows the loop
  from 3 to 100,000,000 and fails at `maxLiveNodes` 1,000.
- **Recommendation:** In the same test binary, start at a small `n`, `set_arguments` to
  100,000,000, flush, and assert the limit named and the same 16 MiB bound.
- **Fix:** (3439bbd9) `range_allocation`'s one test also starts `page(3)`, sets `n` to 100,000,000,
  flushes, and asserts the flush fails at `maxLiveNodes` 1,000 allocating under 16 MiB. Checked by
  mutation: listing the rerun's positions in `rerun_for` fails it ("the rerun allocated 802115685
  bytes").
- **Verification:** Satisfactory. The test starts `page(3)`, sets `n` to 100,000,000, flushes, and
  asserts `maxLiveNodes` 1,000 and under 16 MiB for the flush alone (the count is taken around
  `flush`); it passes. The mutation was not repeated; by reading, a rerun that listed positions
  would allocate hundreds of MiB inside the measured call.

### ✅ Verified - RF37 Three doc comments were damaged by the edits
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (a) `eval.rs:2599-2603`: `LoopItems` was inserted between `integer_range`'s doc
  comment and the function, so the comment "The start and the number of integers of a `Range`
  record..." now documents `LoopItems`, and `integer_range` (`eval.rs:2687`) has none. (b)
  `session/mod.rs:102` is a 152-character doc-comment line, against AGENTS.md's wrap at 120. (c)
  `tests/session_scripts.rs`, the doc comment of `probe`, has a line of the same kind ("...the
  least under which every call gives what it gives under the defaults is run, and each value at
  which a call's outcome").
- **Recommendation:** Move the three lines back above `integer_range`; rewrap the other two.
- **Fix:** (3439bbd9) (a) The `Range` doc comment is back above `integer_range`; (b) `batch`'s doc
  comment in `session/mod.rs` is rewrapped; (c) `probe`'s doc comment was rewritten for RF32
  (3c0500d2) and wraps at 100. No doc-comment line over 120 characters remains in the touched files.
- **Verification:** Satisfactory for the three places: the `Range` comment is on `integer_range`,
  `LoopItems` keeps its own, `batch`'s comment wraps under 100, and `probe`'s is rewritten. The
  fix's last sentence is not quite true: `crates/nx-api/examples/session_bench.rs:26`, in the
  paragraph 3439bbd9 edited, is 131 characters. It predates part A; see RF39.

### ✅ Verified - RF38 Task 2.5 is ticked, but the pull request does not state the breaking change
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Task 2.5 ends "The PR states the breaking change (the limit a runaway loop
  names)". The body of nx-lang/nx#105 has one line on part A ("`maxLiveNodes` is checked as nodes
  are counted, and a new `maxLiveItems` ... Evaluate once is no longer bound by `maxBatchCells`")
  and does not say that anything breaks. Three things a host can observe changed: a runaway loop
  now fails naming `maxLiveNodes` or `maxLiveItems` where it named `maxFuel`; a call that ends
  inside `maxLiveNodes` but passes it while it builds before it drops now fails; and
  `render_once`/`renderOnce` past `maxBatchCells` now succeeds.
- **Recommendation:** Add a "Breaking changes" paragraph to the PR body naming the three, for the
  release's changelog entry to be written from.
- **Status:** Left open here: the PR body is updated by the coordinator, not by this fix pass.
- **Verification:** Satisfactory. The body of nx-lang/nx#105 (read with `gh api`) has a "Breaking
  changes in part A" list naming the three: the limit a runaway loop names (with `maxLiveItems`'
  default), the peak within a call failing where it succeeded, and evaluate once not bound by
  `maxBatchCells`. The second names a flush only, where a start or a render can meet it too; good
  enough for a changelog entry. The Summary's "It has no code yet" is stale; see RF39.

### Summary of this review

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF32 | Medium | High | No committed test pins a live count's order against the fuel or the other live count in Rust or across runtimes; a moved row count passes every Rust test |
| RF33 | Low | High | Scripts record no `liveItems`, so the runtimes' counts are never compared on a success |
| RF34 | Low | High | Worker profile's "at most about 30 MB" is the live tree only; a render at the profile needs over 40 MB of heap |
| RF35 | Low | Medium | Task 1.12's TypeScript ratios (0.79, 0.95) do not reproduce; the step is noise both ways |
| RF36 | Low | High | `range_allocation` tests the first build only; the requirement also covers a rerun (correct by hand) |
| RF37 | Low | High | `integer_range`'s doc comment now sits on `LoopItems`; two doc-comment lines over 120 characters |
| RF38 | Low | High | Task 2.5 is ticked but the PR body does not state the breaking changes |

**RF38 fix (coordinator, 2026-12-09).** The PR #105 body now states part A's three breaking changes (the
limit a runaway loop names, the peak failing a call, evaluate once not bound by `maxBatchCells`).

## New Findings Discovered During 2026-12-09 22:50 Verification

### ✅ Verified - RF39 Small leftovers of the fixes of RF32 to RF38
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (a) `crates/nx-api/examples/session_bench.rs:26` is a doc-comment line of 131
  characters, against AGENTS.md's wrap at 120, in the paragraph the fix of RF34 edited (its lines
  28 and 29); RF37's fix says no such line remains in the touched files. The line is older than
  part A. (b) `specs/value-stream/README.md:123`, written by the fix of RF33 ("holds, `liveItems`,
  the rows and leaf items it holds, and `fuel`, ..."), is 139 characters in a file wrapped at 100.
  (c) The body of nx-lang/nx#105 still opens "It has no code yet", above a Progress section that
  says part A is implemented and lists its breaking changes.
- **Recommendation:** Rewrap the two lines; drop or reword the sentence in the PR body (the
  coordinator's edit, as RF38's was). None blocks part A.

## Verification 2026-12-09 22:50

At `873ee793`. Each fix of RF32 to RF38 was checked in the code and the documents, and RF38 in the
pull request's body. No code was changed; every mutation was reverted and the tree left clean.

**Run:** `cargo test -p nx-ir-runtime`, the same with `--features metered`, `cargo test -p nx-api
--test codegen_parity` (381 pass) and `--test range_allocation`: all pass. `runtime/typescript`:
`pnpm test` passes (472 render-once records, 74 script starts, 9 limit probes and 208 crossed
sweeps, 0 expected differences), and `dist` removed and rebuilt with `node build.mjs` leaves
`git status` clean. `openspec validate add-typescript-session --strict`: valid. Both memory
benches re-run (RF34). Five mutations of the count order, three in Rust and two in TypeScript, each
fail the committed probes (RF32).

- **Verified (7):** RF32 to RF38.
- **Reopened (0).**
- **New (1):** RF39, three small leftovers; none blocks part A.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF39 | Low | High | A 131-character doc line in `session_bench.rs`, a 139-character line in `specs/value-stream/README.md`, and "It has no code yet" in the PR body |

**RF39 fix (coordinator, 2026-12-09).** (a) and (b) rewrapped under 120 characters; (c) the PR body's
Summary no longer says the PR has no code. Formatting and PR text only.

## New Findings Discovered During 2026-12-10 00:35 Review

Implementation review of **part H** (the js-framework-benchmark harness and the early measurement),
commits `16ca9702..8fc686dd`, against D12, D13, D15, tasks 3.1 to 3.7 and the `dom-applier` delta's
benchmark requirement. No code was changed.

**Reviewed code:** `packages/web/scripts/bench-jfb.mjs`, `packages/web/bench/jfb/{app.nx,app.test.mjs,vendor.mjs}`,
`packages/web/bench/jfb/nx/*.js`, `packages/web/bench/jfb/vendor/**` (licenses, `vendor.json`, pages),
`packages/web/bench/jfb/results/*.json`, `packages/web/{package.json,README.md}`,
`.github/workflows/build.yml` (`dom-performance`), `runtime/typescript/src/session/index.ts` with the
committed `dist`, `runtime/typescript/README.md`, and design.md's *As built (part H)*.

**What was run, at `8fc686dd`:**

- `runtime/typescript`: `pnpm test` passes, and its rebuild of `dist` leaves `git status` clean (dist
  parity holds). `packages/web`: `pnpm test` passes, the three tests of `bench/jfb/app.test.mjs`
  among them. `openspec validate add-typescript-session --strict`: valid.
- `node bench/jfb/vendor.mjs` (network, `npm ci`, the upstream builds): it rewrote `vendor/` and
  `git status` stayed clean, so the vendored React 19 and Solid output, stylesheet, licenses and
  `vendor.json` are byte for byte what the upstream toolchain builds at `c821254606`.
- The harness, with `CHROME` naming the preinstalled Chromium 158.0.8127.88: `--check` (all five
  columns pass, about 6 s), and a short pass, `--iterations 3 --memory 2` (2 min 34 s). The short
  pass gave: create 1k React 60.5, Solid 49.1, sdk-wasm 67.9 (1.12x React), byte path 82.1 (1.36x),
  spike 71.0 (1.17x); create 10k 702.9, 528.0, 767.5, 748.7, 726.1 (one iteration each); JS heap
  4.68, 3.04, 3.82 + 20.7 wasm, 4.76, 4.20 MB, equal to the committed run to two decimals; the
  spike's DOM equal to `DomApplier`'s.
- The upstream driver at the pinned commit (`webdriver-ts/src`: `benchmarksCommon.ts`,
  `benchmarksPuppeteer.ts`, `forkedBenchmarkRunnerPuppeteer.ts`, `timeline.ts`, `isKeyed.ts`,
  `common.ts`) was read against the harness.
- Every number of *As built (part H)* was recomputed from `results/2026-12-10.json` and
  `results/2026-12-10-first-pass.json`.
- The check runs of `dom-performance` on GitHub for `ee1f1d0f`, `54664102` and `2bc974d5`: success,
  15 to 17 minutes each.

**What holds:**

- *Same rows, warm-ups and slowdowns as upstream.* The nine rows' init and run steps, the warm-up
  counts (5, 3 for update every 10th), the slowdowns (4x for update, select, swap and clear, 2x for
  remove), 15 iterations, the retry rule of the page steps and the trace categories match the
  pinned commit. Each iteration is a fresh page.
- *Timing from the click to the paint.* `traceDuration` is upstream's `computeResultsCPU`: one
  `click` `EventDispatch`, the renderer's events only, the first `Commit` after the last click,
  animation frame, timer, layout or function call, and the same nine event names for script time.
  Upstream's animation-frame delay adjustment is left out; none of the five pages renders from a
  frame callback.
- *The keyed checks are real.* The detector and the three rules (`tradded >= 1000 && trremoved >=
  1000`; swap adds and removes with no new node; the stored `tr` is removed) are upstream's, and an
  app that fails is not timed. React, Solid and NX on `sdk-wasm` pass all three.
- *NX does the rows.* In the session column the host passes `{ first, labels }` and `make`,
  `updated`, `swapped`, `without`, the selection and the keys are NX's; update every 10th and
  select call no factory `update` (tested), and the label is a text child of an intrinsic `a`.
  The factories build seven elements; NX builds the other 8,015.
- *The numbers.* Every cell of the table, the ratios, both geometric means (1.09 / 1.58), the
  script times, the create parts, the engine-only figures, the bundle sizes and the first pass's
  69.1 / 81.9 are what the committed JSON holds. The JSON's commit, `2bc974d5`, has the harness of
  the head (only documents and results changed after it).
- *The checkpoint's conclusion.* The spike's create 1k was above 1.10x React in all three passes
  (1.25, 1.18, and 1.17 in this review's), so "above gate 3" does not rest on one noisy run.
- *CI.* `dom-performance` has `continue-on-error: true` as the three other report-only jobs have,
  a 60-minute limit and no job needs it; a keyed-check failure or a slow row does not change the
  exit code.
- *The runtime change.* `render` is the same code moved under `firstBuild`; `renderOnce` and the
  metered entry behave as before (the runtime's whole suite passes) and `dist` is the build of the
  source.
- *Licenses.* React, React DOM and scheduler (MIT), Solid (MIT), Bootstrap 3 with its glyph font
  (MIT) and js-framework-benchmark (Apache-2.0) each have their license file beside the vendored
  output, and `bench/` is outside the package's `files`.

### ✅ Verified - RF40 The tbody's keyed child list is reconciled by the benchmark's own `reconcile`, not by `DomApplier`, and the report does not say so

- **Severity:** Medium
- **Evidence:** The rows are the content of the external `Rows`, so `DomApplier` hands the factory
  the `tr` nodes and `Rows.update` places them (`packages/web/bench/jfb/nx/factories.js:14-34`,
  `75-165`): a hand-written head and tail scan, a longest-increasing-run move, and two fast paths
  (`textContent = ""` for a clear, one fragment for a create or a replace). `DomApplier`'s own list
  ops for an intrinsic parent (`packages/web/src/dom.ts:734-767`) never run for the table. So for
  create, replace, append, swap, remove and clear the "NX sdk-wasm + DomApplier" column times
  benchmark code written for these nine rows on the part the keyed benchmark is about, and part
  C2's `DomSink` column will too. D12 chose the shape and says the per-batch `update` call is
  something "the report states"; the markdown and JSON state only which elements the factories
  created (`bench-jfb.mjs:820-826`), and *As built* names `reconcile` without saying it stands in
  for the applier. Upstream marks such implementations (its note on manual DOM manipulation).
- **Recommendation:** State it in the report and in *As built*: which rows call `Rows.update`, and
  that the tbody's insert, move, remove and clear are the factory's. Decide whether the gate run
  may use the fast paths, and consider a second NX page whose `tr`s are children of an intrinsic
  `tbody` (clicks taken by a listener on the table's factory parent), so one column measures the
  package's own list ops.
- **Fix:** (6e07de93, 78babb1c) Stated, not changed (as the owner asked): *As built (part H)* has a
  paragraph saying the tbody's insert, move, remove and clear on create, replace, append, swap,
  remove and clear are `Rows.update`'s hand-written `reconcile` (head and tail scan,
  longest-increasing-run move, clear and one-fragment fast paths) and that `DomApplier`'s list ops
  never run for the table; the README's NX bullet and the generated report (a paragraph under the
  tables whenever the `nx-wasm` column runs) say the same. design.md's open question 14 asks the
  owner whether C2's gate run may keep it and recommends no (an intrinsic `tbody` placed by NX's own
  list ops via `DomSink`/`DomApplier`, clicks taken by a factory around the table); task 13.1
  follows the answer. The app is not rewritten.
- **Verification:** Satisfactory for what was asked (state it, do not rewrite the app). *As built
  (part H)*, the README's NX bullet and the generated report all say that `Rows.update`'s
  `reconcile` places the tbody's rows on create, replace, append, swap, remove and clear and that
  `DomApplier`'s list ops do not; the paragraph is in the report of this verification's smoke run.
  Open question 14 puts the gate run's shape to the owner and task 13.1 follows the answer. The
  measurement itself is unchanged, so the question stays the owner's before part C2.

### ✅ Verified - RF41 D12 calls `JSHeapUsedSize` js-framework-benchmark's memory method; the pinned commit measures something else

- **Severity:** Medium
- **Evidence:** At `c821254606`, `forkedBenchmarkRunnerPuppeteer.ts:249-251` runs `window.gc(...)`,
  waits 40 ms and reads `performance.measureUserAgentSpecificMemory()`; the `Performance.getMetrics`
  / `JSHeapUsedSize` lines are commented out. The harness does what D12's text says
  (`bench-jfb.mjs:656-659`), so it follows the design, but D12, task 3.3 and the README's "the
  benchmark's method" are wrong about upstream, and the values are not comparable with published
  results. It matters for gate 4: the JS heap leaves out DOM memory and, for `sdk-wasm`, the 20.7 MB
  of WebAssembly memory (reported beside it), which upstream's measure would count.
- **Recommendation:** Either measure as upstream does (the harness's server then sends the
  cross-origin isolation headers the API needs) and keep `JSHeapUsedSize` as a second figure, or
  keep the method and reword D12, task 3.3 and the README to "the JS heap after a forced
  collection", saying what it leaves out.
- **Fix:** (78babb1c, 6e07de93) D12's protocol, task 3.3 and the README now call it the JS heap
  after a forced collection, say that upstream at `c821254606` runs `window.gc()`, waits 40 ms and
  reads `performance.measureUserAgentSpecificMemory()`, that the values are not comparable with
  published results, and that the heap leaves out DOM and WebAssembly memory. The harness also
  records upstream's measure: its server sends COOP/COEP headers on every response, so pages are
  cross-origin isolated, and `measureMemory` adds `userAgent` (MB, null if not isolated or not
  settled within 30 s) beside `heap` and `wasm`; the report has a row for each. A one-iteration
  check read 4.9 / 3.3 / 4.1 / 5.3 / 4.6 MB (React, Solid, sdk-wasm, byte path, spike); Chromium
  158's figure for the sdk-wasm page does not count its 20.7 MB of WebAssembly memory either, which
  the comment, report and *As built* say.
- **Verification:** Satisfactory. D12, task 3.3 and the README call the figure the JS heap after a
  forced collection and say what upstream reads at `c821254606` (checked again in
  `forkedBenchmarkRunnerPuppeteer.ts:249-251`). The server's COOP/COEP headers isolate the pages,
  and the smoke run recorded `userAgent` for all five columns: 4.91, 3.14, 4.06, 5.26 and 4.69 MB,
  with no WebAssembly memory in sdk-wasm's 4.06. *As built* quotes Solid at 3.3 and the spike at 4.6
  from the fixer's run; the difference is run to run. The harness reads the measure straight after a
  synchronous major `gc()` where upstream waits 40 ms; with a second figure labelled as such that is
  fine.

### ✅ Verified - RF42 One failed iteration ends the whole run with no report

- **Severity:** Medium
- **Evidence:** `measureRow`, `measureMemory` and the page steps throw on a trace without exactly
  one click, on no commit, and on a check that does not hold within about 7 s
  (`bench-jfb.mjs:259-267`, `564`, `580`). Nothing catches it: the `finally` closes the browser, the
  error leaves the script, and neither the JSON nor the markdown is written (`bench-jfb.mjs:879-1003`).
  Upstream records the failed benchmark and goes on. A gate run is about 2,200 pages; one flake on
  the last loses all five runs, and in CI the job turns red with an empty summary and no artifact.
- **Recommendation:** Catch per row and app, retry the iteration a small number of times, record
  the failures in the JSON and the report, and write both whatever happened.
- **Fix:** (78babb1c) `attempt()` in `bench-jfb.mjs` wraps every keyed check, row iteration, memory
  sample, the factory-DOM read and the probe: up to 3 tries (`ATTEMPTS`, recorded in
  `protocol.attempts`), each failed try pushed to the JSON's `failures` (`app`, `row`/`step`, `run`,
  `iteration`, `attempt`, `dropped`, first line of the error), and the iteration dropped after the
  third. A cell with no successful iteration is left out. Any other error is caught as
  `result.fatal`; the JSON and markdown are written either way, with the failures listed, and the
  exit code is 1 only for a fatal error. Seen working in the smoke run (below, RF43).
- **Verification:** Satisfactory. Checked with a temporary copy of the script (deleted afterwards)
  in which one `measureRow` call threw once and Solid's select threw always: the first was retried
  and its cell kept both iterations, the second was tried three times per iteration and dropped,
  Solid's select cell was left empty, the JSON's `failures` held all seven attempts with `dropped`
  on the two last, the report listed them, both files were written and the exit code was 0. An error
  outside `attempt` is kept as `result.fatal`, written, and exits 1 (read, not run).

### ✅ Verified - RF43 The trace is stopped 40 ms after the row's check where upstream waits 100 ms, and a missing commit falls back silently

- **Severity:** Low
- **Evidence:** `bench-jfb.mjs:625` sleeps 40 ms before `stopTracing`; upstream waits 100 ms
  (`forkedBenchmarkRunnerPuppeteer.ts:145`). The row's check can hold before the paint (React's
  swap has about 220 ms of layout and paint after 38 ms of script at 4x). When no commit follows
  the last event, `traceDuration` takes the last commit after the click without a note
  (`bench-jfb.mjs:578`), which would read short; upstream logs it. Nothing in the committed runs
  suggests it happened, but the JSON could not show it.
- **Recommendation:** Wait 100 ms as upstream does, and count the fallbacks per cell in the JSON.
- **Fix:** (78babb1c, 6e07de93) The trace now stops 100 ms after the check. The commit fallback was
  not turned into a failure, against the guidance, because the smoke run (`--iterations 1 --memory
  1`) showed that would drop React's replace, select, remove and clear in every try: in each, one
  commit follows the click and a `FunctionCall` comes after it, and upstream in that case logs and
  takes the last commit. So the fallback stays (now only when there is at least one commit after the
  click; none still throws), each iteration records it, each cell carries `fallbacks` and
  `fallbackEvents` in the JSON, and the report marks the cell `[k/n fb]` with a legend. *As built*
  says React's values on those four rows are timed that way and that the committed run could not
  show it. The owner may still prefer failing; that is a one-line change in `traceDuration`.
- **Verification:** Satisfactory, and the departure from the recommendation is sound. Upstream's
  `computeResultsCPU` (`timeline.ts:221-240` at the pinned commit) takes the last of click,
  animation frame, timer, layout and function call, looks for a commit after it, and when there is
  none logs "No commit event found according to filter" and takes the last commit after the click;
  it throws only when no commit follows the click at all. `traceDuration` now does exactly that, so
  failing the iteration would have been stricter than upstream and would drop rows upstream reports.
  The smoke run shows the same four React cells falling back (`[1/1 fb]` on replace, select, remove
  and clear; none for Solid or NX). A temporary copy that printed the late event showed it is
  React's own: a `FunctionCall` in `react-hooks/dist/main.js` of 0.02 to 0.07 ms that starts 0.05 to
  0.7 ms after the only commit ends, so the last commit is the click's paint and the time does not
  read short. The trace stops 100 ms after the check (`forkedBenchmarkRunnerPuppeteer.ts:145`). Each
  cell's `fallbacks` and `fallbackEvents` are in the JSON and the report's legend explains the mark.

### ✅ Verified - RF44 The NX rows are not the benchmark's markup, the harness's check lets that pass, and the parser gap behind it has no task

- **Severity:** Low
- **Evidence:** Upstream's `checkTRcorrect` requires `aria-hidden="true"` on the remove glyph and
  fails the framework without it. The harness reads it into `markup.ariaHidden` and leaves it out
  of `keyed` for every app (`bench-jfb.mjs:510`, `532`), so the check is weaker than upstream's for
  React and Solid too. NX cannot write the attribute: `<span aria-hidden="true" />` and
  `<tr data-id={id} />` are syntax errors (confirmed with the SDK). *As built* says so, but D12's
  body and its sketch still give each `tr` a `data-id` (`design.md:693`, `717`), the anchors carry `lbl`
  and `remove` classes upstream's rows do not have, and no task or issue tracks hyphenated
  attribute names, which any real page needs (`aria-*`, `data-*`).
- **Recommendation:** Require `ariaHidden` for the apps that can write it and name NX's exception
  in the report's keyed line; add a task (or an issue the design links) for hyphenated attribute
  names before the gate run; bring D12's body in line with what was built.
- **Fix:** (78babb1c, 6e07de93) Workaround kept. The keyed check now requires `aria-hidden` of the
  apps marked `ariaHidden` (React, Solid, the test page) and the report's keyed line names the NX
  apps as the exception and why. D12's body no longer gives each `tr` a `data-id` (it says why and
  how `Rows` reads the id), the sketch drops `data-id={row.id}`, shows the glyph `span`, and
  explains the `lbl`/`remove` classes. `specs/future.md` has a new section, *Hyphenated Attribute
  Names On Elements* (confirmed again with the SDK: `aria-hidden=` and `data-id=` are syntax errors,
  `ariaHidden=` parses; the grammar's `markup_identifier` admits `-`), and task 13.1 writes both
  attributes if it has landed.
- **Verification:** Satisfactory. `markupHolds` requires `aria-hidden` of React, Solid and the test
  page; the report's keyed line names `nx-wasm`, `nx-ts` and `nx-sink` as excused and why (seen in
  the smoke run). D12's body and sketch no longer carry `data-id`, `specs/future.md` has the section
  on hyphenated attribute names, and task 13.1 writes both attributes once they parse.

### ✅ Verified - RF45 The spike's seam ships in the published session entries, typed in the public declarations and untested there

- **Severity:** Low
- **Evidence:** `runtime/typescript/src/session/index.ts:317-401` exports `FirstBuildSink`,
  `FirstBuildFrame` and `FirstBuilt` from `@nx-lang/ir-runtime/session` (40 lines of
  `dist/src/session/index.d.ts`; `@internal` is not stripped) and adds `$session.start`, 677 bytes
  in each of `index.js` and `metered.js`. No test of the runtime package calls it; only the
  harness's pages do. Its `"batch"` mode writes a batch with no `maxBatchCells` check and
  `firstBuild` reports failures as "the arguments renderOnce is given". The name is the one the
  design gives part B1's `start` (`design.md:135`). Public behavior is unchanged, and the README says `$session` is not an
  API.
- **Recommendation:** Do not export the three interfaces from the entry (a type-only import in the
  spike needs none), add one test that `start` in its three modes gives the ops, fuel and batch of
  `renderOnce`'s build, and add to part B1's tasks that the commit replaces this seam.
- **Fix:** (cf6c413b) `FirstBuildSink`, `FirstBuildFrame` and `FirstBuilt` moved to
  `runtime/typescript/src/session/first-build.ts` (marked internal, test-only), which no package
  entry exports; `session/index.d.ts` imports them only for `start`'s signature.
  `test/session.test.mjs` adds "$session.start gives the ops, fuel and batch of a render's first
  build in each mode" (the `rows` `Page` with 50 rows: `"ops"` matches the render's fuel and live
  nodes, `"batch"` gives the render's batch byte for byte and is not bound by `maxBatchCells`, a
  recording sink gets one call per op between `begin` and `end`). The README marks
  `$session`/`$session.start` internal and test-only and says why the declarations are not stripped:
  `stripInternal` was tried and also strips `$internals`, the `NxEnvironment` constructor and an
  `environment` re-export from `internals.d.ts`. Task 4.2 says part B1's sink replaces the seam.
  `start`'s doc comment names the missing `maxBatchCells` check. dist rebuilt
  (`first-build.{js,d.ts}` added with `-f`); the bundles are unchanged.
- **Verification:** Satisfactory. `src/session/first-build.ts` holds the three interfaces and
  `package.json`'s `exports` name only `.`, `./session` and `./session/metered`, so no entry exports
  them; `dist/src/session/index.d.ts` imports two of them as types for `start`'s signature only.
  Between `8fc686dd` and the head the only changes under `dist` are `first-build.{js,d.ts}` (the
  `.js` is an empty module) and 41 lines of `session/index.d.ts`: the bundles `index.js` and
  `metered.js` are byte for byte the same, and `pnpm test`'s rebuild leaves `git status` clean. The
  new check in `session.test.mjs` runs and passes in all three modes. The README says the seam is
  internal and why `stripInternal` is not used; task 4.2 replaces it.

### ✅ Verified - RF46 `packages/web`'s tests now need `bindings/wasm` built, by a path the package does not declare

- **Severity:** Low
- **Evidence:** `package.json`'s `test` runs `bench/jfb/app.test.mjs`, which imports
  `../../../../bindings/wasm/dist/src/node.js` (`app.test.mjs:15-16`). `@nx-lang/sdk-wasm` depends
  on `@nx-lang/web`, so the package cannot declare it, and `pnpm --filter @nx-lang/web test` on a
  tree where only this package's dependencies are built fails on a missing module instead of
  testing the applier. It passes in CI because the whole workspace is built first.
- **Recommendation:** Skip the test with a message when the SDK's build is absent, or run it from
  `bindings/wasm`'s tests, which already depend on both packages.
- **Fix:** (78babb1c) A devDependency is not possible (`@nx-lang/sdk-wasm` depends on
  `@nx-lang/web`), so `app.test.mjs` checks for the SDK's build: without it, its two SDK tests are
  skipped with a message naming `pnpm --filter "@nx-lang/sdk-wasm..." build`, and with `CI` set the
  file fails instead, so CI cannot pass it silently. The `reconcile` test still runs. The README's
  Development section documents the dependency. Checked by moving `bindings/wasm/dist` away: 1 pass
  and 2 skipped, and a failure under `CI=1`.
- **Verification:** Satisfactory. With `bindings/wasm/dist` moved away, `node --test
  bench/jfb/app.test.mjs` gave 1 pass and 2 skipped with the message naming the build command, exit
  0; with `CI=true` the file threw at load and the run failed (0 pass, 1 fail, exit 1). GitHub sets
  `CI=true`, so a workflow cannot pass the two tests by skipping them. The build was moved back.

### ✅ Verified - RF47 The first-build columns do less than a create through a session, in one way *As built* does not name

- **Severity:** Low
- **Evidence:** `nx/ts.js` and `nx/sink.js` pass finished `RowData` records as `Main`'s `rows`
  (`labels.js:64-71`), so `make(first, labels)`, which the session column and D12's "row data in the
  action" run in NX, is not in their time; they also keep no session state and rebuild the top bar
  on each click. *As built* gives the last two and the memory caveat. Their keyed check ("create
  only") holds for any page that renders again. The direction is safe for the checkpoint (a lower
  bound that still misses 1.10x), but the two columns' create rows are not the same work as the
  other three's.
- **Recommendation:** Say in *As built* and in the report's column notes that the rows arrive as
  records, or pass `{ first, labels }` to a root that calls `make`.
- **Fix:** (78babb1c, 6e07de93) *As built* now says the two columns get finished `RowData` records
  (`buildRows`), so `make(first, labels)` is not in their time, that they keep no session state and
  rebuild the top bar, and that their "create only" check is one any re-rendering page passes. The
  report has a paragraph saying the same whenever either column runs.
- **Verification:** Satisfactory. *As built* and the report's paragraph under the tables (seen in
  the smoke run) say the two first-build columns get finished `RowData` records, keep no session
  state and rebuild the top bar, and *As built* says what their "create only" check does and does
  not show.

### ✅ Verified - RF48 The per-row ratios are quoted to two decimals from one run whose spread is wider than their differences

- **Severity:** Low
- **Evidence:** *As built* gives sdk-wasm "1.20 to 2.11 ... select the worst" and a ratio for each
  row. This review's pass in the same kind of container gave 1.52 for select (React 17.6 against
  14.8), 1.48 for update every 10th (1.33), 1.47 for clear (1.38), 1.12 for create 1k (1.20) and
  0.35 for swap (0.26); the first pass has sdk-wasm's create 1k at 66.5 against React's 69.1 (0.96).
  The text says the container is noisy and that this is not the gate run, and the conclusions it
  draws hold in every pass, but a reader of the ratio list cannot tell which digits mean anything.
- **Recommendation:** Give the ratios to one decimal or with the range the passes span, and say
  that the first pass put sdk-wasm's create 1k under React's.
- **Fix:** (6e07de93) *As built* quotes the ratios as rough, to one decimal, with the range the
  passes span where they differ (select 1.5 to 2.1, update every 10th 1.3 to 1.5, clear 1.4 to 1.5,
  create 1k 1.0 to 1.2, swap 0.3 to 0.4), says that the first pass put sdk-wasm's create 1k under
  React's (66.5 to 69.1), and gives the spike's create 1k as about 1.2x in every pass (1.25, 1.18,
  1.17). The generated report keeps two decimals, which gate 3's 1.10 needs.
- **Verification:** Satisfactory. *As built* gives the ratios to one decimal with the passes'
  ranges, says the first pass put sdk-wasm's create 1k under React's, and gives the spike's create
  1k for each of the three passes. This verification's one-iteration smoke run sits inside those
  ranges where one iteration can say anything (spike create 1k 1.19x React, sdk-wasm 1.13x).

### ✅ Verified - RF49 Small points of the harness, CI and attribution

- **Severity:** Low
- **Evidence:** (a) `bench-jfb.mjs` carries upstream's detector script, row steps and trace rule
  (Apache-2.0) with "as js-framework-benchmark's ... makes them" and no pointer to
  `vendor/LICENSE-js-framework-benchmark` or note that they were changed, which `labels.js` has.
  (b) The scenario "An app that is not keyed is not reported" has no test; the path was read, not
  run. (c) `dom-performance` takes 15 to 17 minutes, the longest job of the workflow, on every
  push of a pull request, and the workflow cancels no superseded run (two were running for
  `a0dae5e7` and `8fc686dd` at once). (d) The JSON records the commit but not whether the tree was
  clean, and `--gate` on the day of another run overwrites `results/<date>.json`. (e) With several
  runs the memory value is the median of all samples pooled, where D12 says the median over the
  runs. (f) D13's table says its targets are measured with `runtime/typescript/bench`; part H's
  engine-only figure is timed in the page, at 0.1 ms clock steps. (g) `index.ts` has two blank
  lines before the seam's section.
- **Recommendation:** (a) Add the license line to the script's header. (b) Add a page that renders
  rows without keys and assert the harness reports no time for it. (c) Add a `concurrency` group
  that cancels in progress, or run the job on `main` and on request. (d) Record `git status`'s
  state and refuse to overwrite a result. (e), (f) Bring the code or the design's words in line.
  (g) Remove one.
- **Fix:** (78babb1c, cf6c413b, 6e07de93) (a) The script's header names js-framework-benchmark,
  Apache-2.0, `vendor/LICENSE-js-framework-benchmark` and that the parts were changed. (b)
  `bench/jfb/test/nonkeyed.html` (rewrites rows in place, upstream markup) is a test-only app
  (`--apps nonkeyed`); `bench/jfb/harness.test.mjs` runs the harness on it and asserts the check
  fails (`run` and `swap` false), no row or memory is timed, and the report says FAILED. Part of
  `pnpm test`, skipped without Chromium; the `dom-performance` job runs it first with
  `NX_JFB_REQUIRE_BROWSER=1`. The harness builds the NX pages only when an NX app runs, so the test
  needs no SDK. (c) `dom-performance` has a job-level `concurrency` group of its own,
  `dom-performance-${{ github.ref }}`, with `cancel-in-progress` only on `pull_request`, so no other
  job is affected and branch pushes finish. (d) The JSON has `dirty` (from `git status --porcelain`)
  and the report says "with uncommitted changes"; without `--out` the file is `<date>.json`, or
  `<date>-2.json` and on when that exists (checked). (e) Memory is now one median per run per
  measure and the value the median of those (`runMedians` recorded), as D12 says. (f) D13 says the
  `rows` `Page` target is timed in the page by the probe at the browser's 0.1 ms steps, not by
  `runtime/typescript/bench`. (g) The extra blank line in `index.ts` is gone.
- **Verification:** Satisfactory for (a) to (g). (a) The header names the source, license file and
  that the parts were changed. (b) `harness.test.mjs` passes here with Chromium (1.7 s), is skipped
  without one and fails with `NX_JFB_REQUIRE_BROWSER=1` and no browser; where it can fail CI is
  RF50. (c) The `concurrency` key is inside the `dom-performance` job, the only one in the workflow;
  its group name is that job's alone and no job `needs` it, so no other job is cancelled or skipped.
  Pull-request pushes trigger only `pull_request` (the `push` trigger is `main`, `v*.*` and
  `validate/*`), so the cancellation covers this PR's case; what it does on those three branches is
  RF51. (d) The smoke run's JSON has `dirty: false`, the temporary-copy run `dirty: true`;
  `freshResultFile` was read. (e) `overRuns` takes the median of the runs' medians and records
  `runMedians`. (f) D13 says where the figure is timed. (g) One blank line.

### Questions (part H)

- D13's engine-only target is written for the `rows` corpus program's `Page`, which misses by 2.5x
  (19.2 ms against 7.75); *As built* adds that `app.nx`'s `Main` with host rows takes 6.7 ms and
  meets it. Which program does the owner hold the target to at part C1?
- RF40: may the gate run's NX app keep a hand-written reconcile with a clear and a replace fast
  path in the `Rows` factory, or must the list ops be the package's? (Now design.md's open
  question 14, recommending the package's list ops.)
- The spec's scenario asks for a median for each of the nine rows for every app; the two TypeScript
  columns have two until part C2, as D15 plans. Is that recorded anywhere a reader of the CI
  summary sees it, other than the empty cells?

### Summary of this review

Part H does what tasks 3.1 to 3.7 say. The harness follows the pinned upstream driver in its rows,
warm-ups, slowdowns, keyed rules and trace timing; the vendored apps rebuild byte for byte; the CI
job reports and cannot fail the workflow; the runtime change leaves `renderOnce` and `dist` parity
intact; and every number in *As built* is in the committed JSON, with the checkpoint's conclusion
(the spike's create 1k above 1.10x React) reproduced in a third pass. Ten findings are open, none
High. Three are Medium: the tbody's child list is reconciled by benchmark code and the report does
not say it (RF40), the memory figure is not upstream's method although D12 says it is (RF41), and
one failed iteration loses the whole run (RF42). RF40 and RF41 should be settled before the gate
run of part C2 and RF42 before a five-run gate run is attempted; none blocks the owner's checkpoint.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF40 | Medium | High | The tbody's keyed list is placed by the benchmark's own `reconcile` in the `Rows` factory, not by `DomApplier`, and the report does not state it |
| RF41 | Medium | High | D12 calls `JSHeapUsedSize` upstream's memory method; the pinned commit uses `measureUserAgentSpecificMemory()` |
| RF42 | Medium | High | One failed iteration aborts the run and writes no JSON or markdown |
| RF43 | Low | Medium | The trace stops 40 ms after the check (upstream 100 ms) and a missing commit falls back silently |
| RF44 | Low | High | NX's rows lack `aria-hidden` and `data-id`, the harness's markup check is informational for every app, and hyphenated attribute names have no task |
| RF45 | Low | High | The spike's seam and three interfaces ship in the public session entries, untested in the runtime package |
| RF46 | Low | High | `packages/web`'s tests need `bindings/wasm` built through an undeclared path |
| RF47 | Low | High | The first-build columns skip `make` (rows arrive as records), which *As built* does not name |
| RF48 | Low | High | Per-row ratios quoted to two decimals from one run; a second pass moves them by up to 0.6 |
| RF49 | Low | High | Attribution line, an untested refusal path, CI minutes without cancellation, result-file hygiene, two wording mismatches, a blank line |

## New Findings Discovered During 2026-12-10 01:03 Verification

### 🟡 Fixed - RF50 The test that a non-keyed app is not reported can fail no workflow

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `bench/jfb/harness.test.mjs` is skipped when no Chromium is found
  (`harness.test.mjs:19-25`). The workflow installs Chromium in one job only, `dom-performance`
  (`build.yml:463`), which has `continue-on-error: true` (`build.yml:447`); the `build` job that
  runs the workspace's tests has no browser and sets no `CHROME`, so there `pnpm test` skips it.
  A change that makes the harness time an app that fails the keyed checks therefore turns the
  report-only job red and leaves the workflow green. The spec's scenario "An app that is not keyed
  is not reported" has a test, but nothing that must pass depends on it.
- **Recommendation:** Run the test where a failure counts: install Chromium in one leg of `build`
  (Linux) and set `NX_JFB_REQUIRE_BROWSER` there, or give it a small job of its own without
  `continue-on-error`. Or say in task 3.6 and the README that the check is report-only in CI.
- **Fix:** Documented as report-only: the `packages/web` README now says the harness test runs in
  CI only in the report-only `dom-performance` job and should be run locally when the harness
  changes. Installing Chromium in `build` was judged not worth its time for a benchmark-only check.

### 🟡 Fixed - RF51 On `main`, `v*.*` and `validate/*` the new concurrency group cancels a waiting `dom-performance` job

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `build.yml:451-453` gives the job the group `dom-performance-${{ github.ref }}`
  with `cancel-in-progress` false on a push. A group holds one running and one pending job: with
  two pushes to `main` inside the job's 15 to 17 minutes the second waits, and a third cancels the
  second's waiting job. The comment above the key says only that a running job is left to finish.
  The cancelled job is not a failure, so `continue-on-error` does not cover it, and that push's
  run on the branch then shows as cancelled although every other job passed; its commit gets no
  benchmark report. Jobs of the same ref also run one after another. Not seen running: this is
  GitHub's documented behavior of a group, read against the workflow.
- **Recommendation:** Keep the group to pull requests, for example `group: dom-performance-${{
  github.event_name == 'pull_request' && github.ref || github.run_id }}`, so a push's job has a
  group of its own; or say in the comment that a waiting job on a branch is replaced.
- **Fix:** The group is now `dom-performance-${{ github.event_name == 'pull_request' &&
  github.ref || github.run_id }}`, so only pull-request runs share a group; the comment says so.

## Verification 2026-12-10 01:03

At `1501adc0`. Each fix of RF40 to RF49 was checked in the code, the documents and the workflow,
and against the upstream driver at `c821254606` (`timeline.ts` and
`forkedBenchmarkRunnerPuppeteer.ts`, fetched again). No code was changed; two temporary copies of
`bench-jfb.mjs` were deleted, `bindings/wasm/dist` was moved back, and the tree was left clean.

**Run:** `runtime/typescript`: `npm test` passes, with the new `$session.start` check, and its
rebuild of `dist` leaves `git status` clean. `packages/web`: `npm test` with `CHROME` naming
Chromium 158.0.8127.88 passes, the four tests of `app.test.mjs` and `harness.test.mjs` among them.
`openspec validate add-typescript-session --strict`: valid. A smoke run of the harness,
`--iterations 1 --memory 1` (2 min 29 s, exit 0, no failed attempt, `dirty: false`): all five keyed
checks pass, every cell is filled, both memory figures are recorded for every column, and React's
replace, select, remove and clear carry `[1/1 fb]`. A run with injected failures (RF42), a run that
printed the event behind each fallback (RF43), and `app.test.mjs` without the SDK's build, with and
without `CI` (RF46).

- **Verified (10):** RF40 to RF49.
- **Reopened (0).**
- **New (2):** RF50 and RF51, both Low and both about CI; neither blocks the owner's checkpoint.

RF40's fix states the shape and does not change it: whether the gate run may keep the factory's
`reconcile` is design.md's open question 14, still the owner's to answer before part C2.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF50 | Low | High | `harness.test.mjs` is skipped in `build` (no Chromium) and runs only in `dom-performance`, which cannot fail the workflow |
| RF51 | Low | Medium | On a branch push the concurrency group cancels a waiting `dom-performance` job, which the comment does not say |

## New Findings Discovered During 2026-12-10 04:09 Review

Part B1's implementation (tasks 4 to 8; `0a2c7ebf` to `72121ca4`, after `36e07424`), against the
Rust session (`crates/nx-ir-runtime/src/session/`) as reference: `runtime/typescript/src/session/`
(`session.ts`, `commit.ts`, `sink.ts`, `live.ts`, `journal.ts`, `kept.ts`, `flush.ts`,
`dispatch.ts`, `identity.ts`, `probe.ts`, the update halves of `engine.ts` and `place.ts`), the
equality change of `src/evaluate.ts`, the tests (`session-api`, `session-scripts`,
`session-audit`, `session-journal`, `session-bundles`, the type test), the `session-audit` corpus
program and `tests/session_scripts.rs`, the `packages/web` bench pages, and the documents
(`README.md`, `docs/nx-ir-format.md`, `specs/value-stream/README.md`, design *As built (part B1)*,
`session-test-audit.md`). No code was changed; the probes are scripts outside the repository.

**Run at `72121ca4`:** `runtime/typescript` `pnpm test` passes (3,039 checks);
`cargo test -p nx-ir-runtime --features metered --test session_scripts` passes (4 tests);
`packages/web` `pnpm test` passes (3, 1 skipped: no Chromium); `openspec validate
add-typescript-session --strict`: valid.

**What holds.** The write barrier: every slot write goes through `writable(id)`, cells, `made`,
`plain`, `emits` and `holes` are copied with the slot, `content` arrays are replaced, the free
list, node runs and kept store are copied whole on first write, and `Variant`s are immutable. A
fault that is no diagnostic undoes the call's table writes and keeps `now`, the inputs and the
inbound sequence in every call; a `RangeError` becomes the `engine` limit, so a JavaScript stack
overflow does not wedge a session. `dispatch` and `dispatchActions` refuse what Rust's dispatch
refuses, before the batch is taken (`#fits` checks the `$type` only, as Rust's does), and measure
input before taking it. The new equality matches Rust's `formulas_equal` (identity with the
fingerprint, the compared locals, `$env` and `around`), and a probe of `diff` over records holding
non-deferred markup (`diff(<Holder body=<b/>/>, <Holder body=<b/>/>)` and the same record twice)
gives the same result through `renderOnce` and ordinary evaluation. The bench pages use
`startSession` as the spec's sink contract says. The guarded bundle holds no `probe`, `setLimits`,
`takeMeterReport` or meter attribution.

### ✅ Verified - RF52 A failed call leaves the schema extended, and a later batch's type entry carries the extension where Rust's does not
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The engine is shared by every call of a session, and its schema with it:
  `Engine.elementType` and `elementField` (`engine.ts:943-949`) clone the program's schema once
  (`#writable`, `#ownSchema`) and from then on write it in place, and nothing restores it when a
  call fails. Rust keeps the schema in `Caches`, which a call gets a copy of and the session takes
  back only on success (`took`, `mod.rs:513-518`; `call`, `mod.rs:64-76`). *As built (part B1)*
  says "nothing a host sees depends on" the schema's keys, but a stream type entry lists every
  field the schema holds for the type when the commit first sends it (`commit.ts:226-246`), so an
  element field added by a call that failed is written by the next call that sends the type.
  Probe over `environment-placed-content`'s `frame(piece: object)`: start with `piece: "x"`;
  `setArguments({ piece: { $type: "b", zzz: 1 } })`, `maxBatchCells` 5, `flush` fails
  (`nx-ir-resource-limit`); limits back; `setArguments({ piece: { $type: "b", yyy: 2 } })`,
  `flush`. The `b` type entry has four fields (`zzz` among them, and `yyy` at index 3 where it
  would be 2) and the batch is 248 bytes; the same steps without the failed flush give three
  fields and 220 bytes. Rust drops the failed flush's caches, so it writes the latter. No dump
  check sees it: `$session.dump` holds no schema, and no script has a host record of an element
  with a field its templates never name under a failed call. `$session.clone` shares the engine
  too, so a clone's call extends the original's schema (Rust's `Clone` copies the caches).
- **Recommendation:** Make the schema part of the call's state, as Rust's `Caches` are: at a
  call's start note the schema in force and reset `#ownSchema`, so a call that extends it clones
  it first; on failure (diagnostic or not) put the noted schema back, and keep the new one only
  when the call is taken. The derivation caches (`#streams`, `#derived`) are deterministic, but
  can follow the same rule for symmetry. Add the probe as a package test (byte path and sink
  path), give `clone` its own schema, and correct the *As built* bullet "The schema is not rolled
  back".
- **Fix:** `Engine.noteCaches` / `restoreCaches` (`engine.ts`) make the schema and the derivation
  caches part of a call: every call notes them at its start and resets the schema's ownership, so
  an extension copies the schema first, and a failed call (a diagnostic, a fault that is none, a
  flush or reset whose batch was refused) puts the noted ones back (`Session.#run`, `flush`,
  `reset`). A copy of a session gets an engine of its own with the other's caches and counts.
  `$session.dump` now holds `caches` (the schema's extensions over the program's, and the
  derivations), so every dump check of the scripts sees a schema that diverged. Test:
  `session-api`, "a failed flush takes back the element fields it added to the schema, on both
  paths (RF52)": the reviewer's `frame` probe on the byte path (`maxLiveNodes` and
  `maxBatchCells`) and on a sink that records the fields it is told, a planted fault, and a copy
  whose flush leaves the original's dump and next batch unchanged. It fails with the restore
  taken out. *As built* corrected.
- **Verification:** Verified at `a48ab18f`. Every failing path restores the noted caches: `#run`'s catch
  covers a failed `dispatch`/`dispatchActions` (taken or not), `setArguments` and `setEnvironment`,
  a fault that is no diagnostic included; `flush` and `reset` note them again outside `#run`, so a
  refused batch (`#write`'s `maxBatchCells`, a commit that throws) is covered too. The first build
  notes nothing, and fails whole. What a failed flush keeps matches Rust: `fail_flush`
  (`mod.rs:914`) keeps `self.caches` as the inputs since the last flush left them, and TypeScript
  restores to the flush's start, which is the same. The scripts runner compares the whole dump after
  every failed step (`session-scripts.test.mjs:452-470`, `firstDifference` over every key), so the
  new `caches` entry is compared; the dump has no `$`-keyed filter that drops it. A temporary copy
  of the runner (deleted) that also compared `caches` around every successful input found no input
  in any script that changes them, as expected: only placement and derivation (flush, reset, start)
  extend the schema. The `session-api` RF52 test passes, and `copyCaches` gives a copy its own
  engine with the schema unowned on both sides. Cost: `noteCaches` is one small object and a flag
  per call, and a call that extends the schema clones it once; the byte path's 1k create and update
  times in the bench below are unchanged within noise. One gap in the runner, not in the fix, is
  RF59.

### ✅ Verified - RF53 A sink's `begin` can be given a lower sequence than the byte path's batch, against the spec, and the test that would catch it leaves the sequence out
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `Session.#write` (`session.ts:428-430`) advances `live.sequence` on the byte path
  whenever a batch is written, a flush whose only content is string frees included, and on the
  sink path only when there are ops. *As built (part B1)* states the consequence ("The sequence a
  sink's `begin` is given can therefore run behind the byte path's from there on"), but the spec
  delta still requires "Node ids, type and template ids, handler tokens, realized item ids, the
  epoch and the sequence SHALL be the same for every sink and for the byte path"
  (`specs/typescript-ir-runtime/spec.md`, the sink requirement). The recording-sink test that
  checks the spec's "Every sink sees the same ops" compares `[epoch, reset]` of the frame and not
  its `sequence` (`test/session-api.test.mjs:286`), so it passes over the divergence; the metered
  report's `flushes` entry differs between the paths for the same call too (`session.ts:438`). The
  README's *Sinks* and `docs/nx-ir-format.md` do not mention it.
- **Recommendation:** Decide which holds. Either amend the spec delta (and README, *Sinks*; and
  `docs/nx-ir-format.md`) to say a sink's sequence counts the calls that gave it ops, and add a
  test that pins a strings-only flush on both paths; or keep the requirement and advance the sink
  path's sequence by the byte path's rule. Either way the frame comparison should include the
  sequence, with the expected offset if it is the former.
- **Fix:** The spec's rule is kept: the sink path advances the sequence exactly as the byte path
  does. The engine counts strings on every path (`Engine.bytes` is gone), and the sink's commit
  numbers, pins and frees strings in the byte path's order (`Walk.number`, `numberOp`, the sink
  branch of `type`), so `Committed.says` is the same on both paths; `Session.#write` advances the
  sequence by it, and the metered report's `flushes` entry uses it. A call whose batch would hold
  string frees alone tells the sink nothing and takes its number. Tests (`session-api`): the
  recording-sink test now compares the frame's sequence, the sequence the next output takes, the
  string table and the meter's ops on both paths after every output of every script; a new check
  pins a frees-only commit on both paths at `commit`, since no script or audit program produces
  such a batch (probed: none in `session-api`, `session-scripts`, `session-audit`). D4, *As
  built*, the README's *Sinks* and `sink.ts` say so. Cost: a sink's session now keeps string
  counts and walks its ops' strings at commit.
- **Verification:** Verified. The sink branch of `Walk.type` sends the entry's strings in the byte branch's
  order (module, name, fields, cases), `number`/`numberOp` cover string, function, open-record and
  `createOpen` names, and `commit` frees the unheld strings on the sink path and sets `says` from
  the reset, the ops and the frees, which is the byte path's "batch is not `undefined`" (with no op
  there can be no new string, type or template). `#write` advances the sequence by `says` alone and
  `#deliver` reports `flushes` by it. The recording-sink test now compares the frame's sequence, the
  next sequence, the string table and the meter's ops after every output of every script, which
  would catch any ordering drift. **Design:** keeping the spec's rule is the right call (it is what
  `sdk-wasm` and a host replaying batches and sink frames side by side rely on), and D4, *As
  built*, the README's *Sinks*, `sink.ts` and tasks 4.1 and 6.3 now say the sink keeps string counts; the
  other "no string table" phrases left (proposal, `dom-applier` spec) are about `DomSink`'s own
  state, not the session's, and still hold. **Cost:** a quick Node bench of the JFB app
  (`packages/web/bench/jfb/build/app.nxir`, a no-op sink, three alternating runs against the
  committed `dist` of `2d6fcb01`): sink path, create 1k rows 16.6-16.9 ms before, 17.3-18.1 ms
  after (about +4 %, 0.7 ms), update every 10th row 6.25-6.42 ms before, 6.34-6.56 ms after (about
  +1 %); byte path unchanged within noise (create 17.8-18.6 ms, update 6.4-6.7 ms on both). At 10k
  rows the runs were too noisy (GC) to separate. That is an acceptable price for the spec's rule.
  **Frees-only test:** adequate. The case is reached by no script, the audit corpus or any
  construction I could find (a dropped value gives a `set` or `free` op), so a session-level test
  would need a planted fault; the commit-level check pins the one new branch (`unheld.length > 0`
  with no op) on both paths over one table, and the session's wiring of it is the single `says`
  test that every script output already exercises.

### ✅ Verified - RF54 The guarded bundle ships the clone and dump code, and its public `startSession` clones a session it is given
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The copy path of `$session.clone` is the `Session` constructor's own first branch
  (`session.ts:267-289`: `if (program instanceof Session)`), and `startSession` calls that
  constructor with whatever it is given (`session.ts:960-962`). In the guarded bundle,
  `startSession(existing, { root: "anything", keepUndo: true, limits: "junk" })` returns a second
  session that shares `existing`'s trees and engine and ignores every option (probe over
  `session-updates`' `Toggle` with `dist/src/session/index.js`: no error, `firstBatch` the same
  object). The class's dump writer (`#plain`, with its `$program` and `$seen` keys), `Live.dump`,
  `KeptStore.dump` and `Journaled.dump` and `clone` are methods, which esbuild keeps under
  `METERED=false`: `$program`, `$seen` and `free:[` are in `dist/src/session/index.js`. *As built*
  and the README say "the guarded bundle holds none of their code"; `session-bundles.test.mjs`
  checks meter marks and `session-api.test.mjs:482` the keys of `$session`, neither of which sees
  this. The clone also shares the engine (meter counts, schema, caches), where Rust's `Clone`
  copies them (see RF52).
- **Recommendation:** Take the copy path out of the public constructor: build a clone in
  `Session.internals.clone` (inside the `metered ? … : undefined` literal) from a private static
  factory or a module-private token argument, so `startSession` never reaches it, and give the
  clone its own schema and meter. Move the dump writers behind `metered` (free functions the
  `internals` literal calls, or a module only the metered build imports) so the guarded bundle
  drops them. Add marks for them to `session-bundles.test.mjs` and a check that
  `startSession(session, …)` is refused.
- **Fix:** The copy path left the public constructor: a copy is made from `Copy`, a class
  `session.ts` keeps to itself, which the constructor looks for only under `metered`, so no value
  a host passes `startSession` is one and the guarded bundle holds neither the class nor the
  branch. `startSession` takes a prepared program or module, as design D1 and `sdk-wasm`'s
  `startSession` do, and refuses anything else with `nx-ir-options` in both builds. A copy has
  its own `Engine`, with the other's schema (shared until either extends it), derivations and
  meter counts, as Rust's `Clone` copies the caches and counts. The dump and copy code moved
  behind `metered`: `Session`'s dump writer is two free functions only the `internals` literal
  calls, and `Live`, `KeptStore`, `Journaled` (`dump`, `clone`), `NodeRuns` and `Engine` each
  give theirs through a static `internals` that is `undefined` in the guarded build. Verified in
  the built `dist/src/session/index.js`: no `$program`, `$seen`, `$map`, `$bytes`, `nextFresh:`,
  `orphans:`, `journal:[`, `extended:`, journal copy or copy token (the bundle is 3.3 kB smaller);
  what is left of `clone` there is `Schema.clone` and `NodeRuns.clone`, which the engine uses.
  `session-bundles` checks those marks in both bundles and `session-api` that both builds refuse
  `startSession(session, …)`.
- **Verification:** Verified in the built `dist/src/session/index.js` (127,170 bytes): none of `$program`,
  `$seen`, `$map`, `$bytes`, `nextFresh:`, `orphans:`, `journal:[`, `extended:`, `copyCaches`,
  `Copy` or `this.of=`; every `static internals` is `void 0`; the four `clone` hits are
  `Schema.clone`, `NodeRuns.clone` and their two calls (`#writable`, `writableRuns`); the meter's
  `saveCounts`/`restoreCounts` are the guarded meter's empty methods. `session-bundles` checks
  these marks in both bundles. `startSession(session, …)` gives `nx-ir-options` in both builds
  (`session-api.test.mjs:553`). Accepted inputs: `startSession(program | module, options)`, a
  prepared program (`entry`) or a prepared module (`artifact`), which is design D1; `sdk-wasm`'s
  `startSession(options)` is a method of the program artifact, so it takes the same thing, the
  program, by its receiver. A forged object with an `entry` or `artifact` key still throws a raw
  `TypeError` rather than `nx-ir-options`, as `renderOnce` does with one; a typed API needs no
  more.

### ✅ Verified - RF55 `dispose` keeps the session's trees, tables and engine
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `dispose` (`session.ts:781-784`) sets `#disposed` and drops `#first`; `#now`,
  `#flushed`, `#tables`, `#inputs` and `#engine` (with the program's statics and the last call's
  op log) stay referenced. The spec delta says "`dispose` SHALL release everything the session
  holds", and the README says it "Releases what the session holds". A host that keeps a disposed
  session object (a component's ref, a map of sessions) keeps the whole live tree alive.
- **Recommendation:** Drop the references in `dispose` (make the fields optional, or point them at
  shared empty values), and add a test that a disposed session holds no `Live` (a `WeakRef` with
  `--expose-gc`, or the dump's size through `$session`).
- **Fix:** `dispose` drops `#now`, `#flushed`, `#tables`, `#engine`, `#program`, `#sink`, the
  pending inputs, the first batch and the metered build's flush list and dump cache; a second
  call does nothing. Every other member is refused with `nx-session-disposed` before it reads
  any of them, the `$session` readers (`dump`, `clone`, `liveItems`, `identity`, `setLimits`)
  included; a copy of a disposed session is refused rather than made. Test (`session-api`):
  weak references to the arguments record, a host record the live tree holds, a pending input
  and the sink are collected once the session is disposed while the session object is kept, on
  both paths, and are not while a session is live.
- **Verification:** Verified. `dispose` drops `#now`, `#flushed`, `#tables`, `#engine`, `#program`, `#sink`,
  the inputs, the first batch, the flush list and the dump cache; every member, `firstBatch` and
  the `$session` readers included, is refused with `nx-session-disposed` first, and a second
  `dispose` returns. The `WeakRef` test (both paths) passes. Only `#root` and `#limits`, a string
  and a small record, stay.

### ✅ Verified - RF56 The equality change alters ordinary evaluation with no operation budget, and no test of ordinary evaluation covers it
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `valuesEqual` now takes `known` (`evaluate.ts:2288-2340`), so with no
  `maxOperations` (`budgeted(context)` is `undefined`) two markup formulas compare by computation,
  leaving out a state local only handler bodies read, where before they compared as records. That
  matches Rust, but it changes `==`, `diff` and patterns in ordinary evaluation, not only in a
  session. The corpus runner evaluates under a budget (`test/corpus.test.mjs:197`, `360`: `2 **
  40`), and the `session-audit` records that found the bug run through the session; no test runs
  ordinary evaluation without a budget over two formulas that differ only in a handler-only local.
  The audit's text and the commit say "a render with no budget", which understates the scope.
- **Recommendation:** Add a `runtime.test.ts` case that compares two such formulas through
  `evaluateFunction` with and without `maxOperations` and expects the same result, and say in the
  audit's finding 1 that ordinary evaluation changed too.
- **Fix:** `test/session-audit.test.mjs`, "ordinary evaluation compares two markup formulas by
  computation with and without an operation budget (RF56)": two formulas of one markup node that
  differ only in a state field a handler body reads (the one a component hands its host, and
  the same with another value of the field), and two that differ in a field the markup reads,
  through `evaluateFunction` with no `maxOperations` and with one, over `diff` (the same answer
  on both, `[]` and `["body"]`) and `==` over the records (the same on both; it runs the markup).
  The test is there and not in `runtime.test.ts` because it needs compiled NX, which that file's
  hand-written images do not have. With the evaluator of `3a39eb13` the first `diff` gives
  `["body"]` with no budget and `[]` with one. Finding 1 of `session-test-audit.md` now says
  ordinary evaluation changed too.
- **Verification:** Verified. `session-audit.test.mjs` runs the two pairs of formulas through
  `evaluateFunction` with and without `maxOperations`, over `diff` and `==`, and expects the same
  answers; the place (compiled NX, so not `runtime.test.ts`) is justified. `session-test-audit.md`
  finding 1 says ordinary evaluation changed.

### ✅ Verified - RF57 The documents describe part B1 inaccurately in places
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (a) `runtime/typescript/README.md:977`, the `src/session/` row, still calls the
  directory "The template engine's first build", lists `encode.ts`, which is gone, and leaves out
  `session.ts`, `commit.ts`, `sink.ts`, `flush.ts`, `journal.ts`, `dispatch.ts` and `probe.ts`.
  (b) The README and `docs/nx-ir-format.md` say a failed call leaves the session as it was and
  that every batch is the Rust session's, which RF52 contradicts, and the README's *Sinks* says
  `begin` is given "the sequence" with no word of RF53. (c) D3's table says the `nx-api` session
  tests "stay in Rust: they compile NX source, which TypeScript cannot", while
  `test/session-audit.test.mjs` now compiles NX through `cargo run -q -p nx-cli` (without
  `--locked`, so it may update `Cargo.lock` in CI, unlike the workflow's other cargo commands),
  which makes `runtime/typescript`'s `pnpm test` need a Rust toolchain; the README's testing notes
  do not say so.
- **Recommendation:** Update the README row; correct (b) with RF52 and RF53's outcome; reword
  D3's table row to point at `session-test-audit.md`; pass `--locked` and say in the README that
  the package's tests build `nx-cli`.
- **Fix:** (a) The README's `src/session/` row describes the session and lists every module, and
  the layout table gained the rows for `session-scripts`, `session-api` and `session-journal`
  that it lacked. (b) With RF52 and RF53 fixed the parity claims hold; the README (*A live
  session*, *Sinks*) and `docs/nx-ir-format.md` now say that a failed call takes its schema
  extensions back and that a sink's call takes a sequence number exactly when the byte path's
  batch would. (c) D3's row for `ir_session_tests.rs` points at `session-test-audit.md` and
  `test/session-audit.test.mjs`. `session-audit.test.mjs` and `session.test.mjs` pass `--locked`
  to `cargo run`, and the README says `pnpm test` needs a Rust toolchain and which tests build
  `nx-cli`. Not changed: `emitted-ir`, `math` and `graphics` tests, which are older than this
  change, still run `cargo` without `--locked`.
- **Verification:** Verified. (a) The README's `src/session/` row lists every module and the layout table has the
  three test rows. (b) The README and `docs/nx-ir-format.md` say a failed call takes back its
  schema extensions and that a sink's call takes a sequence number when the byte path's batch
  would; with RF52 and RF53 verified those claims hold. (c) D3's row points at
  `session-test-audit.md`; `session.test.mjs` and `session-audit.test.mjs` pass `--locked`, and
  the README says `pnpm test` needs a Rust toolchain. The older tests left without `--locked` are
  outside this change.

### ✅ Verified - RF58 The write barrier's types cover the slots but not the kept store or the node runs
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** *As built* says the barrier "is enforced by types", and the lint
  (`test/session-api.test.mjs:648-680`) looks for casts that defeat the slot views. But
  `Live.kept` (`live.ts:404`) returns the mutable `KeptStore`, and `Live.runs` (`live.ts:493`,
  unused) the mutable `NodeRuns`, both shared with `flushed` until `keptMut()` or `writableRuns`
  copies them; `engine.live.kept.link(...)` or `.sweep()` would compile and write the last
  flushed tree's store. Today every write goes through `keptMut()` (`engine.ts:1514-1564`) and
  `writableRuns` (`session.ts:414`), so this is a guard that is missing, not a bug.
- **Recommendation:** Type `kept` as a read-only view (an interface with the read methods only),
  drop or narrow `runs`, and extend the lint to `kept` and `runs`.
- **Fix:** `Live.kept` returns `KeptView` (`kept.ts`), an interface with the read members only
  (`revision` read-only, `rootRevision`, `variant`, `variantsOf`, `swept`, `leaves`); the store
  to write is `keptMut()`'s. `Live.runs` is gone, so the runs leave `live.ts` through
  `writableRuns` alone. `type-tests/session-barrier.ts` (compiled by `pnpm test`) holds the
  writes that must not compile. The lint in `session-api` now also bars a cast to `KeptStore` or
  `NodeRuns`, a store write or a revision write on `.kept`, and `live.runs`; checks that
  `keptMut` and `writableRuns` are the only members of `Live` that return the store or the runs
  and that each copies a shared one; and runs its new patterns over samples.
- **Verification:** Verified. `Live.kept` returns `KeptView` (read members only, `revision` read-only),
  `Live.runs` is gone, `type-tests/session-barrier.ts` holds the writes that must not compile and
  is compiled by `pnpm test` (`tsconfig.types.json`), and the lint covers casts to `KeptStore` and
  `NodeRuns`, writes through `.kept` and `live.runs`. `KeptView.leaves` returns a `Set`, but it is
  computed per call, not shared state.

## Questions
- RF53: should the spec keep "the sequence SHALL be the same for every sink", which costs the sink
  path string counts, or say a sink's sequence is its own? *(Answered by the fix: the spec is kept;
  the cost is measured under RF53's verification.)*

## Summary
- Part B1 is a careful port: the scripts, the dump checks after every failed step, the probes and
  the ported Rust tests pass, and the barrier, the journal and the fault handling hold under
  reading. Two parity gaps lie where the scripts cannot reach: a failed call's schema extension
  survives into later bytes (RF52), and a sink's sequence lags the byte path's against the spec
  (RF53). The guarded bundle still carries the clone and dump code, and its public `startSession`
  clones a session (RF54). The rest is small: `dispose` (RF55), a test for the equality change in
  ordinary evaluation (RF56), the documents (RF57) and the barrier's types (RF58).

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF52 | Medium | High | A failed call's element-field extension stays in the shared schema and is written in a later type entry; Rust drops it |
| RF53 | Medium | High | A sink's `begin` sequence can lag the byte path's, against the spec; the sink test leaves the sequence out |
| RF54 | Medium | High | Guarded bundle keeps clone and dump code; `startSession(session, …)` clones a session, ignoring options |
| RF55 | Low | High | `dispose` keeps the trees, tables and engine referenced |
| RF56 | Low | Medium | Equality change alters ordinary evaluation without a budget; no ordinary-evaluation test |
| RF57 | Low | High | README `src/session/` row stale; documents overstate parity; D3 row and the `nx-cli` build in `pnpm test` |
| RF58 | Low | Medium | `Live.kept` and `Live.runs` hand out mutable shared objects; lint does not cover them |

## New Findings Discovered During 2026-12-10 04:34 Verification

### ✅ Verified - RF59 The scripts runner expects a failed flush to leave the caches of the last successful flush, where Rust and the fix leave those of the flush's start

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** After a failed `flush` or `reset` the runner wants `{ ...flushed, inbound }`
  (`test/session-scripts.test.mjs:457-461`), `flushed` being the dump after the last step that
  left no input, and since RF52 that dump holds `caches`. Rust's `fail_flush` (`mod.rs:914-921`)
  puts back `now` and the tables but keeps `self.caches`, which hold what every successful input
  since the last flush added; RF52's fix restores to the caches noted at the flush's start, the
  same thing. So the runner's expected `caches` is right only while no input between two flushes
  extends the schema or makes a derivation. That holds today: a temporary copy of the runner
  (deleted) that compared `caches` around every successful input found none that changes them in
  any script, since only placement and derivation (start, flush, reset) do. It stops holding once
  an input places content, which `realizeItem` does in Rust and will in part C (the runner already
  stops the `realized-items` scripts at their first `realizeItem`): a script whose `realizeItem`
  derives a stream before a failed flush would be reported as a difference that is in fact parity.
- **Recommendation:** Take the expected `caches` of a failed flush or reset from the dump before
  the step (`JSON.parse(before).caches`), not from `flushed`, and say why in the D5 comment there;
  or note in the runner that the comparison assumes no input fills the caches, for part C to revisit.
- **Fix:** The runner takes the expected `caches` of a failed `flush` or `reset` from the dump
  before the failed step (`{ ...flushed, inbound, caches: JSON.parse(before).caches }`), with a
  comment that names Rust's `fail_flush`. Every other part of the expected state is still the
  last flush's. All 102 scripts pass with it.

## Verification 2026-12-10 04:34

At `a48ab18f`. Each fix of RF52 to RF58 was checked in the code, the built bundles and the
documents, against the Rust session (`crates/nx-ir-runtime/src/session/mod.rs`) for RF52. No code
was changed; a temporary copy of the scripts runner was deleted and the probes and bench scripts
live outside the repository.

**Run:** `runtime/typescript` `pnpm test` passes (exit 0; its rebuild of `dist` leaves `git status`
clean). `cargo test --locked -p nx-ir-runtime --features metered --test session_scripts` passes
(4 tests). `packages/web` `pnpm test` passes (3, 1 skipped: no Chromium). `openspec validate
add-typescript-session --strict`: valid. A Node bench of the JFB app over `startSession` and
`dispatchActions`/`flush`, byte path and a no-op sink, against the committed build of `2d6fcb01`
(numbers under RF53).

- **Verified (7):** RF52 to RF58.
- **Reopened (0).**
- **New (1):** RF59, Low: a test-runner assumption that holds today and stops holding with part C's
  items.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF59 | Low | Medium | After a failed flush the runner expects the last flush's `caches`; parity is the flush's start, which differs once an input fills the caches |

## New Findings Discovered During 2026-12-10 06:25 Review

Review of the implementation of parts B2 and B3 (tasks 9 and 10; commits `d6aaf87c` to
`25fc07af`), against the Rust session (`crates/nx-ir-runtime/src/session/`) as the reference.

**Reviewed code:** `runtime/typescript/src/session/items.ts`, the B2/B3 changes to `session.ts`,
`engine.ts` (`sameAsItself`, `sameWritten`, the call's item state), `flush.ts`, `live.ts`
(`snapshot`/`restore`), `journal.ts` (`settle`, `undoFlush`, `undoTo`), `place.ts`;
`test/session-runner.mjs`, `test/session-stress.test.mjs`, `test/session-api.test.mjs` (the
ported `session_items.rs`, `undo.rs` and `rollback.rs` tests); `crates/nx-ir-runtime/tests/session_stress.rs`
and `tests/common/scripts.rs`; `.github/workflows/build.yml` and `thorough.yml`; the README,
`docs/nx-ir-format.md`, `specs/value-stream/README.md`, `specs/future.md`, D5, D14 and *As built
(part B2)* and *(part B3)*.

**Checked and found right:** `guarded` restores the same logs as Rust's (`items.rs:1004-1054`),
keeping the node runs and the kept store and moving the step's taken runs to the orphans;
`failItem`, `rebuildItem`, `visitItem`, `visitItems`, `matchItems` and `releaseItem` follow
Rust's order and conditions (Rust's `lost_state`/`failed_on` are read only by the reload seeds,
which are stage 3); `finish` orders `ITEM_RELEASE` by chain as Rust's `finish` does
(`engine.rs:1176-1188`); `undoFlush` matches `mod.rs:1239-1270` for the flush case (slot taken
first, both journal segments, failures put back, epoch and inbound only for a reset, inputs
appended); an empty flush clears the item failures and leaves the slot, as Rust's does;
`Journaled.settle(true)` keeps one segment, so `keepUndo` retains one earlier `Held` and one
journal interval, as Rust does; the held-environment identity short-cuts in `#lookup`/`around`/
`place` are Rust's `held_alike` `ptr_eq`. Rust's session `same` is uncharged
(`Meter::uncharged`, `flush.rs:60-68`), so `sameAsItself` caching changes no fuel. The shard
selector (`(found - 1) % n === i` over one sorted order) splits a directory exactly.

**Run:** `runtime/typescript` `pnpm test`: exit 0. `cargo test --locked -p nx-ir-runtime
--features metered`: exit 0 (the stress test 31 s in a debug build). The CI emit step locally
(debug, 4 seeds, 408 scripts): 78 s, replayed in 35 s, 408 of 408 pass, 3 stopped at
`maxStackBytes`. `openspec validate add-typescript-session --strict`: valid.

### ✅ Verified - RF60 The replay never compares the inbound dispatch sequence with Rust's, and after an undo it does not check it at all

- **Severity:** Low
- **Confidence:** High
- **Evidence:** The expected files record no `nextDispatchSequence` (a step holds `batch`,
  `effects`, `stale`, `meter`, `fuel`, ...), and the runner encodes every byte-path dispatch with
  `sequence: session.nextDispatchSequence` (`test/session-runner.mjs:454`), so a wrong inbound
  sequence is self-consistent and never fails a step. The dump checks do not close the gap: after
  a failed flush the wanted state takes `inbound: after.inbound` (`:593`, checked only to be
  unmoved), after a taken failed dispatch the `+1` is derived from TypeScript's own
  `nextDispatchSequence` (`:575`), and after a successful `undoFlush` the wanted state takes
  `inbound: after.inbound` (`:616`) with the comment that it "is the undo's own to give back or
  keep". So an undo that gave back the inbound sequence for an undone flush (D5: only a reset gives
  it back), or failed to for an undone reset, passes all 408 CI scripts and the nightly's ~51,000.
  Only the hand-written `undo.rs` ports check it (`test/session-api.test.mjs:1644`, `1680-1684`).
  Rust's emitter does compare `next_dispatch_sequence` (`session_stress.rs:334-352`), but against
  its own run, not TypeScript's.
- **Recommendation:** In the runner, after an undo, want `inbound` to be `undoable.inbound` when
  the undone call was a `reset` and the dump before the step's otherwise (the runner knows which
  step `lastWrote` names). Better, have `tests/common/scripts.rs` record `nextDispatchSequence`
  (and `nextSequence`) in each expected step, and compare them in the runner.
- **Fix:** The better option: `Runner::step` (`crates/nx-ir-runtime/tests/common/scripts.rs`)
  records `nextDispatchSequence` in every step's entry, and `test/session-runner.mjs` compares the
  session's with it after every step, on all three runs, failed steps and undos included. The 102
  committed expected files were regenerated (`NX_UPDATE_CORPUS=1`, `--features metered`) and differ
  by that member alone; `specs/value-stream/README.md` describes it. The outbound `nextSequence`
  is not recorded: it is in every batch's header, which is compared byte for byte. Mutation check:
  an `undoFlush` that gives the inbound sequence back for a flush too passes the committed scripts
  (none dispatches between a flush and its undo) and fails the stress replay, 11 scripts in one of
  four shards of the default seeds ("the next dispatch sequence is 1, expected 2").
- **Verification:** Verified at `31a72a2e`. `Runner::step` writes `nextDispatchSequence` after
  `run_step` on every step, and `session-runner.mjs` compares it after `meter`, on the path a failed
  step and an undo take too; a script without the member fails rather than skipping. The committed
  expected files: a script that loads each of the 93 changed files before and after `0e29f49d`,
  drops `nextDispatchSequence` and compares, finds no other difference, and no step without the
  member (the other 9 of the 102 have no steps); no later commit touches them. A release-built
  stress emitter's scripts (below, RF63) carry the member and replay with it.

### ✅ Verified - RF61 `sameAsItself` caches on an immutability that host `object` values do not have, and the design's "paid once a value" holds only for values without markup

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `wholesome` (`src/session/engine.ts:1965-1989`) records a value as holding no
  fragment and no NaN forever, on the comment "A value does not change once it is made". Values
  the runtime builds are not mutated, but a value at an `object`-typed position is the host's own
  object: `readHostValue` returns plain data as passed (`src/host.ts:283-285`) and
  `normalizePrimitiveValue("object")` returns it unchanged (`src/evaluate.ts:2756-2757`), so the
  session's cell holds the host's object. A host that mutates it and passes it again to
  `setArguments` is compared by identity and found unchanged, where Rust compares its own copy
  and writes the change. The identity shortcut predates part B3, but B3's comment states the
  invariant as fact and makes the stale answer permanent. Separately, a value that holds a
  fragment is never cached (only `true` results are), so a content value with markup is walked on
  every self-comparison until its first fragment, which contradicts *As built (part B3)*'s "the walk
  is paid once a value"; it is Rust's cost too (`kept.rs:379`), and no bench number was recorded
  for the change.
- **Recommendation:** Either copy (or freeze) `object`-typed host values when they are read into a
  session, or say in the comment and the README that a host must not mutate a value it passed. Fix
  the design sentence to "once a value that holds no markup", and record the harness's update-rows
  number before and after `1c415e47`.
- **Fix:** By the owner's decision the `WeakSet` is gone: nothing tells a value the session built
  from one that holds a host's object, so `sameAsItself` (`src/session/engine.ts`) walks on every
  comparison of an object with itself, as Rust's `same_written` does, and its comment says why.
  The walk no longer allocates. New test in `test/session-api.test.mjs`: an object that gains a
  NaN after it was first compared is no longer the same as itself (it was, with the set). The
  identity short-cut itself is documented rather than closed: the README (*A live session*) says a
  session holds what it is passed and a host passes a new object for a changed value; copying at
  the boundary was left (design.md says why). *As built (part B3)*'s "paid once a value" is
  corrected. Bench, recorded in design.md: `rows/Page`, 1,000 rows, dispatch and flush, three runs
  each: update every tenth row 8.4 to 8.8 ms with the set, 8.4 to 9.4 ms without, 7.8 to 11.3 ms
  before `1c415e47` (all within the run-to-run spread; an ad-hoc Node script, not the browser
  harness of part H, which was not run); a 1,000-row list compared with itself takes 20 µs and a
  10,000-row one 200 µs, per comparison, where the set made it free after the first.
- **Verification:** Verified at `31a72a2e`. The `WeakSet` and `wholesome` are gone;
  `sameAsItself` (`src/session/engine.ts`) walks every time, without allocating, and its comment
  says why. No remaining claim of caching: `src/`, the README, `docs/` and design.md say the walk
  is made on every comparison (design.md's part B3 paragraph now says the set was taken out, and
  *As built (the 2026-12-10 06:25 review)* says "paid once a value" was true of none). The new
  test passes. The documented host-mutation gap is judged separately in RF65.

### ✅ Verified - RF62 A realized item that overflows the JavaScript stack fails the whole flush, where Rust fails the item alone, and no document says so

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `guarded` (`src/session/items.ts:652-657`) rethrows anything that is not an
  `NxIrRuntimeError`; a `RangeError` from a deep item becomes `nx-ir-resource-limit`/`engine` only
  at the call's `evaluate` (`src/evaluate.ts:476`), so the flush fails and discards every input.
  Rust's `whole_call` (`items.rs:87-96`) leaves `maxStackBytes` out, so there the item is emptied
  and listed in `itemFailures` and the flush commits, which the `reactive-runtime` delta requires
  ("A realized item whose content meets `maxStackBytes` in a flush SHALL fail alone"). The
  `typescript-ir-runtime` delta allows "another `nx-ir-resource-limit`" where Rust names
  `maxStackBytes`, and `docs/nx-ir-format.md` *The stack* describes only renders, so the change in
  kind (a failed flush instead of an item failure) is undocumented. The stress replay cannot see
  it: it stops each script at the first Rust `maxStackBytes` step.
- **Recommendation:** In `guarded`, turn a `RangeError` into the `engine`-limit `NxIrRuntimeError`
  and treat it as an item failure (it is not one of `WHOLE_CALL`), with a test that a realized item
  nested past the engine's stack fails alone; or, if a whole-flush failure is intended, say so in
  *The stack* and in the README's *Realized items*.
- **Fix:** The item fails alone, by the owner's decision: `guarded` (`src/session/items.ts`) turns a
  `RangeError` into the `engine`-limit `NxIrRuntimeError` (`engineLimit`, shared with `evaluate`)
  and handles it as any item failure; a `RangeError` during the rollback itself still fails the
  whole call. `guarded` now also restores `evaluation.nesting`, which any item failure left
  raised for the rest of the flush (found while fixing; a throw was assumed to end the
  evaluation). New test in `test/session-api.test.mjs`: a real stack overflow planted in the hole
  one realized item reads empties that item alone with the limit `engine`, the flush writes its
  batch, the other items keep their content, and the item is built again when its item changes;
  it fails without the fix. Documented in `docs/nx-ir-format.md` (*The stack*), the README
  (*Realized items*), the `typescript-ir-runtime` delta and design.md.
- **Verification:** Verified at `31a72a2e`. `guarded` maps a `RangeError` to `engineLimit`
  (`engine` is not among `wholeCall`'s guards), rethrows the original otherwise, and puts back
  `evaluation.nesting` before the rollback, which is right: `evalNode` raises and lowers the count
  around each node with no `finally`, so a throw out of an item left its open nodes counted. A
  `RangeError` thrown by the rollback itself is outside the `try` and still fails the whole call,
  as the comment says. The new test passes. One leftover is stale documentation of the count
  (RF66).

### ✅ Verified - RF63 The nightly replay fails on a known difference: in a release build Rust stops `hot-reload/Nested` with `maxValueNesting`, which the replay does not treat as expected

- **Severity:** High
- **Confidence:** High
- **Evidence:** The replay's one expected difference is a step that names `maxStackBytes`
  (`test/session-stress.test.mjs:74`). Rust's other stack-shaped, Rust-only limit is
  `maxValueNesting` (256 levels of a host value or of component state, `value.rs:609-617`,
  `error.rs:44`), which TypeScript does not bound (`docs/nx-ir-format.md:1494-1497`). Which of the
  two fires first depends on the build: a debug build runs out of stack first, a release build
  reaches 256 levels first. Seed `91234000` of `hot-reload/main.nx--Nested`, 100 steps: the debug
  emitter records `maxStackBytes` at step 46 (the replay stops there); the release emitter, with
  the nightly's `CARGO_PROFILE_RELEASE_*` settings, records `maxValueNesting` at step 122, and the
  replay fails: `step 122 (dispatch): the dispatch ran, expected {"code":"nx-ir-resource-limit",
  "limit":"maxValueNesting"}`. Eight release seeds of 100 steps from `91234000`, replayed with
  four shards: 813 of 816 scripts pass, and all three failures are `Nested` (seeds `91234000`,
  `91234002`, `91234004`). `thorough.yml` emits with `--release` and 100 steps, so its first chunk of
  50 seeds almost surely fails and the nightly goes red on every run. *As built (part B3)*'s
  429,000 steps were written by a debug build, which is why it was not seen; the PR job is also
  debug and 40 steps.
- **Recommendation:** Treat a step Rust failed naming `maxValueNesting` like `maxStackBytes` in
  the replay (stop the script there, count it in the summary), and name both in the test's header,
  `specs/value-stream/README.md` (*The stress replay*) and *As built (part B3)*; or bound state
  nesting at 256 in the TypeScript session. Either way extend `docs/nx-ir-format.md` (line 1497),
  which names only the host-boundary case, to component state. Re-run a release-built sample before
  relying on the nightly.
- **Fix:** Parity, by the owner's decision: the TypeScript session bounds component state at 256
  levels as Rust's `Depths::check` does (`levelsOf` in `src/session/dispatch.ts`, called from
  `patch` on the fields the patch supplies), failing with `nx-ir-resource-limit`,
  `{ name: "maxValueNesting", value: 256 }` and Rust's message, so the replay needs no second
  expected difference. Reproduced with a release-built emitter at the nightly's settings (seeds
  91234000 to 91234005, 100 steps, 612 scripts): 3 `Nested` scripts failed before (seeds 91234000,
  91234002, 91234004), 612 of 612 pass after. New test in `test/session-api.test.mjs` (63 taps of
  `hot-reload/Nested` pass, the 64th fails naming the limit, is taken, and changes nothing else; in
  process too). `docs/nx-ir-format.md` (*Input size* and the session paragraph), the README, the
  `NxIrLimit` and `Limit` doc comments and the `rust-ir-runtime` and `typescript-ir-runtime` deltas
  say that the bound covers component state in both sessions; the host boundary stays unbounded in
  TypeScript. Recorded in design.md, *As built (the 2026-12-10 06:25 review)*.
- **Verification:** Verified at `31a72a2e`. `levelsOf` matches Rust's `Depths::levels_of`
  (`value.rs:637-700`): the same check site (after `normalizeFields`, before any write, on the
  fields the patch supplies only, `session/dispatch.rs:229-233`), the same count (a list, a record
  and a handler each a level, a handler's `captured` and its `environment` list walked, a fragment,
  a function and a scalar one level), the same failure test at entry (`depth > 256`) and on a
  remembered value (`depth + known - 1 > 256`), and the same diagnostic: `nx-ir-resource-limit`,
  `{ name: "maxValueNesting", value: 256 }`, "A value nests more than 256 levels deep.". The two
  differences change no answer: TypeScript remembers every object for the patch where Rust
  remembers only shared allocations (a memo of a value's own levels, which do not depend on where
  it sits), and it skips a record's `$type` key, which Rust keeps outside `fields`. Rust also asks
  the stack at each level; TypeScript's overflow is the `engine` limit. A release-built emitter at
  the nightly's settings (`--release`, both `CARGO_PROFILE_RELEASE_*`, `--features metered`, 100
  steps, no reloads) on 8 new seeds from 57310000: emitted in 80 s, 816 scripts, replayed with four
  shards, 816 of 816 pass; `hot-reload/Nested` seed 57310006 records `maxValueNesting` at steps
  107, 108, 113 and 114 and passes, so the new bound is exercised by the replay.

### ✅ Verified - RF64 The nightly's new half roughly doubles its run with little margin under the new limit, and a Rust failure in the no-reload run is not named by seed

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Measured here on 4 cores with the nightly's release settings, 8 seeds of 100
  steps: the stress run 20 s, the emitting run 60 s, the four-shard replay 56 s. Scaled to 500
  seeds: about 21 min, 62 min and 58 min, so with the builds about 2.5 h of the 240 min limit,
  and the emit and replay alternate rather than overlap (`thorough.yml`, the replay step's loop).
  A slower runner leaves little margin. When `cargo test` fails inside the replay loop (a Rust
  failure of the no-reload run, whose random stream differs from the first run's once a reload
  would have been drawn, `session_stress.rs:641-645`), `steps.replay.conclusion` is `failure`, so
  "Name the failing seed" is skipped (`if: failure() && steps.replay.conclusion != 'failure'`) and
  the summary says only that "the Rust run that writes the scripts failed", without the seed that
  `stress.log`'s grep would have named.
- **Recommendation:** Tee the emitting run's output to a log and let the seed step grep it too (or
  print the seed line in the replay summary). Record the measured nightly time in *As built (part
  B3)* after the first run; if it is near the limit, run the next chunk's emit while the previous
  chunk replays, or replay with `nproc` shards.
- **Fix:** `thorough.yml`: the writing run's output goes to `emit.log`; "Name the failing seed"
  runs on any failure (`if: failure()`) and reads `stress.log`, then `emit.log`, giving the
  no-reload settings in the command for the second; the scripts step says nothing when no script
  differs. Both steps were run locally against logs of each case (a failing emit, a differing
  script, neither, a seed with no step, a failing stress run). The emit of the next fifty now runs
  in the background while `nproc` processes replay the current one. Run locally with the nightly's
  release settings: 24 seeds of 100 steps in fifties of six, 2,448 of 2,448 scripts pass, 259 s
  (10.8 s a seed, against 14.5 s in turn), so about 90 min for 500 seeds and about 2 h for the
  job, of 240 min. The limit stays. The nightly itself has not run: its real time is to be recorded
  after the first scheduled run.
- **Verification:** Verified at `31a72a2e`. The YAML parses, both scripts pass `bash -n`, and
  the replay step and the seed step were run as GitHub runs them (`bash -eo pipefail`) with stub
  `cargo` and `node`, 230 seeds in fifties: with no failure every chunk is written in the
  background and replayed in turn (the last a chunk of 30); with the writing run of the chunk from
  150 failing, the chunk from 100 is replayed first, then the step ends naming that run, and the
  seed step finds the seed and step in `emit.log` and gives the no-reload command; with a replay
  failing, the step ends and the seed step says nothing. `stress.log`'s passing header
  (`session stress: seed`) is not matched by the grep (`session stress, seed`). When the replay
  fails the next chunk's writing run is still in the background; GitHub ends orphan processes at
  the job's end, so this is harmless. The reproduce command for the writing run names a debug
  build, which RF63 showed may not reach the same failure (RF67).

### Questions (2026-12-10 06:25 review)

- RF62: is a whole-flush failure for a realized item that overflows the JavaScript stack the
  intended reading of "MAY fail with another `nx-ir-resource-limit`", or should the item fail
  alone as in Rust?
- RF63: should the TypeScript session bound component-state nesting at 256 (parity) or should the
  replay keep `maxValueNesting` as a second expected difference?
- **Answers (owner, 2026-12-10):** RF62: the item fails alone, as in Rust and as the
  `reactive-runtime` delta requires. RF63: parity, the TypeScript session bounds component state
  at 256 levels with Rust's failure, and the replay keeps one expected difference. Both are
  recorded in design.md, *As built (the 2026-12-10 06:25 review: RF60 to RF64)*.

### Summary (2026-12-10 06:25 review)

- Parts B2 and B3 port `items.rs` and the undo slot closely: the guarded step, item failure and
  heal, matching by key, nested release order, `undoFlush` and `reset` follow Rust line for line
  where checked, and the scripts, the ported tests, `pnpm test`, the Rust tests and 408 debug-built
  stress scripts pass. The one serious problem is CI: a release-built emitter, which the nightly
  uses, records `maxValueNesting` for `hot-reload/Nested`, and the replay fails on it (3 of 8 seeds
  here), so the nightly will fail on every run (RF63). The rest is Low: the inbound sequence is
  never compared with Rust's in the replay (RF60), the `sameAsItself` cache's immutability claim
  and cost note (RF61), a realized item's stack overflow failing the whole flush (RF62), and the
  nightly's time and failure naming (RF64).

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF60 | Low | High | Replay never compares the inbound dispatch sequence with Rust's; after an undo it is not checked at all |
| RF61 | Low | Medium | `sameAsItself`'s WeakSet assumes immutability that host `object` values lack; "paid once a value" holds only without markup |
| RF62 | Low | Medium | A realized item overflowing the JS stack fails the whole flush (Rust: the item alone); undocumented |
| RF63 | High | High | Nightly (release) emitter records `maxValueNesting` on `hot-reload/Nested`; the replay treats only `maxStackBytes` as expected and fails |
| RF64 | Low | Medium | Nightly's new half ~2.5 h of 240 min, emit and replay serialized; a Rust failure in the no-reload run is not named by seed |

### Fixes (2026-12-10, RF60 to RF64)

All five findings are fixed and await verification by the reviewer; none is left open.

| ID | Status | Fix |
| --- | --- | --- |
| RF60 | ✅ Verified | Every expected step records `nextDispatchSequence`; the TypeScript runner compares it after every step |
| RF61 | ✅ Verified | The `WeakSet` is removed; the walk is made each time and no longer allocates; bench recorded in design.md |
| RF62 | ✅ Verified | `guarded` fails the item alone on a `RangeError`, and restores the nesting count after any item failure |
| RF63 | ✅ Verified | Component state is bounded at 256 levels in the TypeScript session, naming `maxValueNesting`; release seeds 91234000, 91234002 and 91234004 pass |
| RF64 | ✅ Verified | The nightly names a failing seed of either Rust run, and writes the next fifty while it replays the current one |

One thing the fixes found beside the findings, fixed with RF62: an item failure of any kind left
`evaluation.nesting` raised for the rest of its flush. One thing left as documented behaviour, not
closed (RF61): a host that changes an object after passing it to a session and passes the same
object again is not seen to have changed it; the README says to pass a new object.

## New Findings Discovered During 2026-12-10 07:22 Verification

### ✅ Verified - RF65 A host's object held by reference reaches further than the documented case; copying at the boundary is needed for parity

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** RF61's fix documents one consequence of the session holding a host's plain object
  as passed (`readHostValue` returns it when nothing was left out, `src/host.ts:282-285`): the same
  object, changed and passed again, is found unchanged, where Rust compares with its own copy. The
  README (*A live session*) makes it a rule ("Do not change one after passing it"). But the same
  aliasing has effects a host that never passes the object again also meets, and that the README
  does not name: the cell keeps the host's object, so a later flush that evaluates a site reading
  it for another reason reads the changed value with nothing invalidated, giving output part old
  and part new; `undoFlush` puts back a value the host passed before the undone flush as the
  object now is, changed since, where Rust puts back its copy as it was;
  and `maxInputSize` was measured at the call, so growing the object afterwards bypasses it. Each
  is a difference from Rust a host can reach through ordinary JavaScript (mutating state it owns),
  and each is silent. Nothing detects the misuse, and the stress replay cannot: scripts are JSON,
  read fresh. (The three effects follow from the code read; no test was written for them.) The
  design's reason to leave the copy, four paths and the order measure-then-copy, is weak:
  `readHostValue` already has a `fresh` mode that copies every array and plain object, the walk it
  makes is the measuring walk's size, and a dispatch already reads its batch with `fresh` when it
  keeps origins by object.
- **Recommendation:** For parity, read the arguments, the environment values and the in-process
  actions with `readHostValue(…, true)` (after the measure, as the design says) so the session holds
  only its own objects, as Rust does, and drop the README rule; or, if the cost is not wanted,
  `Object.freeze` what is held in the metered build so the tests and a debugging host see the
  misuse, and name all three effects in the README, not only the passed-again case.
- **Fix (2026-12-10):** The copy. `ownHostValue` (`src/host.ts`) copies every array and plain
  object of the arguments, the environment's root values and the actions of `dispatchActions`,
  in `Session.#run` after the input is measured and before anything reads it; a value the reading
  would refuse is left as passed, so the refusal and its path are unchanged. Measured (design.md,
  *As built (the 2026-12-10 07:22 review)*): 68 µs for 1,000 row records, 0.3% of the first build
  with host rows in Node and 0.5% of the browser's, and create 1k and update through the session
  within 2% of the build without it, in both directions; under the 3% the owner set, so nothing
  is frozen instead. `session-api` has the test ("a session holds copies of what it is given"):
  the three effects, an environment value, an in-process action held by state, and the refusals;
  it fails on the build before the fix. The RF55 test now requires that a live session holds no
  object its host passed. The README's rule is replaced by what the session does.

### ✅ Verified - RF66 `Evaluation.nesting`'s comment still says a throw abandons the whole evaluation

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `src/evaluate.ts:148-151`: "A throw abandons the whole evaluation, so a failed call
  needs no unwinding." Since RF62's fix a realized item's failure is caught by `guarded`, the flush
  goes on, and `guarded` puts the count back (`src/session/items.ts:657`, `669`); the comment
  states the assumption that RF62's side bug came from.
- **Recommendation:** Say that a throw out of `evalNode` leaves the count raised, and that a
  caller that catches and goes on (`guarded`) puts it back.
- **Fix (2026-12-10):** The comment on `Evaluation.nesting` (`src/evaluate.ts`) now says that a
  throw out of `evalNode` leaves the count raised, that nothing unwinds it, and that a caller that
  catches a failure and goes on with the same evaluation (`guarded` in `session/items.ts`) puts
  back the count it noted. A comment only; no behaviour changed.

### ✅ Verified - RF67 The nightly's reproduce command for a failing writing run names a debug build

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** "Name the failing seed" (`thorough.yml`) gives, for a failure in `emit.log`,
  `NX_SESSION_STRESS_NO_RELOAD=1 NX_SESSION_STRESS_EMIT=<dir> NX_SESSION_STRESS_SEED=… cargo test
  -p nx-ir-runtime --features metered --test session_stress`, a debug build, where the run that
  failed was `--release` with both `CARGO_PROFILE_RELEASE_*` settings. RF63 showed the two builds
  stop `hot-reload/Nested` at different limits and steps (`maxStackBytes` at 46 in debug,
  `maxValueNesting` at 122 in release, seed 91234000), so a failure past where a debug build runs
  out of stack does not reproduce with the command given. The stress run's command has the same
  shape; the file header says "best with `--release`", but the summary, which is what a reader
  copies, does not.
- **Recommendation:** Give `--release` and the two `CARGO_PROFILE_RELEASE_*` settings in both
  reproduce commands of the summary (or a debug command and a note that a stack-bound failure may
  need the release one).
- **Fix (2026-12-10):** "Name the failing seed" (`thorough.yml`) gives `cargo test --release` with
  `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true` and `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true`
  for a failure of either Rust run (the stress run and the run that writes the scripts share the
  one command template), and says under it that a debug build may stop a deep program at another
  step with another limit. The two commands in the file's header are the release ones too, and the
  header says that the test's own message gives the command without `--release`. The step was run
  here against a log of a writing-run failure (seed 91234000, step 122) and its summary read. The
  message the Rust test itself prints (`session_stress.rs`) is unchanged: it cannot know its
  build's profile settings.

## Verification 2026-12-10 07:22

At `31a72a2e`. Each fix of RF60 to RF64 was checked in the code, the workflow and the documents,
against the Rust session (`crates/nx-ir-runtime/src/session/`, `value.rs`'s `Depths`). No code was
changed; the comparison and simulation scripts live outside the repository. RF59 (Fixed at the
04:34 verification) was not in this verification's scope and stays as it is.

**Run:** `runtime/typescript` `pnpm test`: exit 0, no `not ok`, `git status` clean after it.
`cargo test --locked -p nx-ir-runtime --features metered`: exit 0 (the stress test 272 s in a
debug build). A release-built emitter (the nightly's settings) on 8 new seeds from 57310000, 100
steps: 816 of 816 scripts replay. `openspec validate add-typescript-session --strict`: valid.

- **Verified (5):** RF60 to RF64.
- **Reopened (0).**
- **New (3):** RF65, Low: a host's object held by reference has effects beyond the documented
  passed-again case, and copying at the boundary is needed for parity. RF66, Low: a stale comment
  on `Evaluation.nesting`. RF67, Low: the nightly's reproduce command for the writing run is a
  debug build.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF65 | Low | Medium | Host objects held by reference: stale partial re-evaluation, undo restoring the changed object and a `maxInputSize` bypass, beyond the documented case; copy at the boundary |
| RF66 | Low | High | `Evaluation.nesting`'s comment says a throw abandons the evaluation; `guarded` now catches and restores |
| RF67 | Low | Medium | The nightly summary's reproduce command for the writing run is a debug build; release and debug stop at different limits |

### Fixes (2026-12-10, RF65 to RF67)

All three findings are fixed and await verification by the reviewer.

| ID | Status | Fix |
| --- | --- | --- |
| RF65 | 🟡 Fixed | The session copies arguments, environment values and in-process actions at its boundary; 68 µs per 1,000 records, measured under 1% of a create |
| RF66 | 🟡 Fixed | `Evaluation.nesting`'s comment says a throw leaves the count raised and `guarded` puts it back |
| RF67 | 🟡 Fixed | The summary's and the header's reproduce commands are the release build's, with both profile settings |

## New Findings Discovered During 2026-12-10 09:26 Review

Review of the implementation of part C1 (tasks.md section 11; commits `92bb997e` to `fa5d4634`)
and of the fixes of RF65 to RF67 (`87d149f6`, `92bb997e`), against the Rust session
(`crates/nx-ir-runtime/src/session/`) as the reference and design.md D10, D12, D13 and the owner
decisions of 2026-12-10.

**Reviewed code:** `runtime/typescript/src/session/static-reads.ts`, `value-sink.ts`,
`mirror-value.ts`, the C1 changes to `engine.ts` (`Engine.exact`, `frameOf`/`walkScopes`, `run`),
`place.ts` (`runExact`, `runIf`, `runLeaf`), `live.ts` (shared empty reader and watcher sets),
`environment.ts` (`inEnvironment`, lazy `Track`), `commit.ts` (the checking walk and its
`checked` cache), `session/index.ts` (`render`, `$session`), `session.ts` (dropping ops, RF65's
`ownHostValue` calls), `host.ts` (`ownHostValue`, `copyAsPassed`), `evaluate.ts` (RF66);
`bench/core.mjs`, `bench/memory.mjs`, `bench/runtime.mjs`; `test/session-static-reads.test.mjs`,
`test/render-once.test.mjs` (sink against mirror, `sameGuarded`), the RF65 test in
`test/session-api.test.mjs`; `.github/workflows/thorough.yml` (RF67); design.md *As built (part
C1)* and *Findings for Rust*; the README's `renderOnce` paragraph.

**Run:** `runtime/typescript` `pnpm test`: exit 0, no `not ok`, `git status` clean after it.
`node bench/run.mjs --samples 150 --cold 0` and an interleaved script of my own (outside the
repository) for the D13 ratios; `packages/web` `bench-jfb.mjs --iterations 3 --memory 1` with
Chromium 1243 (results under *Questions and numbers* below).

**Exact reads against the ordinary path (no finding).** Checked case by case against
`evalNodeKind`/`evalBinary`/`primitiveText`/`readMember`: `add`, `sub`, `mul` and the orderings
have no overflow check on the ordinary path either, so an unsafe integer, `NaN` and `-0` come out
the same (`-0 + 0`, `neg 0`, `NaN < x`); `eq`/`ne` on two primitives of one type is `===` there too
(`valuesEqual`), and its charges are made only under `maxOperations`, which also turns exact reads
off (`remaining !== Infinity`); a member not stored, of a list, a fragment or a markup formula
answers `INEXACT`; the nesting test (`nesting + depth > MAX`) is the ordinary one's at the deepest
node; the closures have no side effect, so a fallback starts from the state the ordinary path
starts from, and the hole's `holeRun` is charged once on either path, before evaluation. Under a
provide the ordinary path's `inEnvironment` pushes the place's entries (`bundleEntriesOf`, which can
fail), which the exact path skips; those entries are made by `overrideEntry`, which validates them
when the override runs, so the skipped failure is unreachable. The memo handling in
`Engine.exact` is the net effect of `#moveTo` there and back. Slots under a provide are bound by the
same `walkScopes` as `frameOf`. I found no input on which an exact read gives another value, op
order, fuel or failure.

**Caches (no finding).** The value sink's `plans` (`WeakMap<StreamTemplate, Plan>`) holds only what
the template itself holds (schema keys and field indices it was derived with); types are looked
up in the render's schema at use. The checking commit's `checked` (`WeakMap<Schema,
WeakSet<StreamTemplate>>`) is used only by a render's commit (`bytes` and `defining` both false);
a schema object is extended only after `#writable()` copied it, and an extension never changes an
existing key's type, so a template that passed stays valid for that schema object. A reloaded
program has new `Statics`, templates and schema, so neither cache can answer for it.

**Guarded `$session.render` returns no batch (no finding).** Every reader of `.batch` from it is
the metered build (`render-once`, `session`, `session-static-reads`, `session-bundles` checks the
guarded one is `undefined`); `bench/memory.mjs` uses the guarded entry and does not read the batch;
`packages/web` does not use `$session`.

### ✅ Verified - RF68 The byte `dispatch` path copies the actions it decoded itself, against the comment, and `inProcess` is never false

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `#dispatched(passed, stale, inProcess = false)` copies the actions with
  `ownHostValue` when `inProcess`, with the comment "An in-process action is the host's object; a
  byte dispatch's was decoded here" (`src/session/session.ts:840-843`). Both callers pass `true`:
  `dispatchActions` (`:802`) and the byte `dispatch` (`:772`), whose values `dispatchValue` has just
  built from the wire. So the default is dead, the comment is wrong, and the byte path (the
  `DomApplier` column) pays a copy RF65's fix says it does not make (design.md *As built (the
  2026-12-10 07:22 review)*: "the actions of `dispatchActions`").
- **Recommendation:** Pass `false` (or drop the argument) from `dispatch`, and drop the default so
  each caller says which it is.
- **Fix:** The byte `dispatch` passes `false` and `#dispatched`'s `inProcess` has no default, so each
  caller says which it is; the comment says an in-process action is copied and a decoded one is
  the session's own already (`src/session/session.ts`).
- **Verification:** `#dispatched(passed, stale, inProcess: boolean)` has no default; the byte
  `dispatch` passes `false` and `dispatchActions` `true` (`src/session/session.ts:773`, `:805`), and the
  comment says which is copied and why. `dist` is rebuilt to match. The `session-api` tests of RF65
  (an in-process action held by state) still pass.

### ✅ Verified - RF69 The memory bench measures the engine with exact reads turned off

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `bench/memory.mjs`'s `held` reaches the engine by passing its own hole bodies
  (`run(body, context, given) { engine = given; ... }`), and the engine takes exact reads only when
  `engine.bodies === irBodies` (`src/session/place.ts:194`, `:276`). So the figures *As built (part
  C1)* quotes from it (178 bytes a live node, 127 a live item) are of a build in which every hole
  runs the ordinary way, not of what ships, and the bench's header does not say so. The
  `leastHeap` part (`renderOnce` in a child process) is unaffected.
- **Recommendation:** Reach the engine without replacing the bodies (a metered-build hook, or
  `$session.render` returning the engine for tests), or say in the bench and in *As built* that
  its per-node figures are of the ordinary path, and measure the difference once.
- **Fix:** `bench/memory.mjs` no longer passes bodies of its own: it wraps the `run` of the IR's own
  bodies (`$session.bodies`) in place for the call and puts it back, so `engine.bodies === irBodies`
  holds and exact reads are taken; its header says why. Measured both ways once in this container:
  `rows` page 1,000 to 10,000, 8,058,088 bytes held with exact reads and 8,057,744 with them off
  (179 bytes a node and 128 an item either way), so the figures *As built (part C1)* quotes stand
  for the shipped path, and *As built* now says so.
- **Verification:** `bench/memory.mjs`'s `held` wraps `$session.bodies.run` in place and restores it in
  a `finally`, and calls `$session.render` without bodies, so `engine.bodies === irBodies` holds and
  exact reads are taken; the header says why. *As built (part C1)* says the figures are the shipped
  path's and gives the both-ways measurement.

### ✅ Verified - RF70 The exact-read tests never compare an exact read with ordinary evaluation on the values where the two could part, skip every read with a number literal, and cannot see whether exact reads ran

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `test/session-static-reads.test.mjs` checks what a read answers against
  `reference`, the test's own restatement of `static-reads.ts` (the same `INEXACT` rules,
  `Object.hasOwn`, `typeof` tests and `===`), not against `evalNode` over the same frame, so a rule
  both get wrong passes; and the frames hold only `7`, `"seven"`, `true`, `2.5`, a list, a `$content`
  record and `null`: no `NaN`, `-0`, unsafe integer, fragment or handler, the values the focus of
  this review is about. `reference` returns `undefined` for a `number` node and every caller passes
  it up, and the loop `continue`s on `undefined`, so a read holding a number literal anywhere
  (`i + 1`, `x * 2`, `n > 0`) is never checked. The third check renders every entrypoint with and
  without exact reads and compares outcomes, which is the strong test, but nothing in it (or in any
  other test; no test file names `Engine.exact`) asserts that an exact read was taken: a change that
  stopped the engine from taking them (the `engine.bodies === irBodies` guard, a derivation that
  answers `undefined`) would pass all three checks. My own case-by-case reading found no difference
  (see above), so this is about guarding it.
- **Recommendation:** Compare each sampled read with ordinary evaluation of the node over the same
  frame (the evaluator's `evalNode` with a context whose frame is it, an `INEXACT` answer being
  allowed only where evaluation fails or gives a value the read does not handle), with `NaN`, `-0`,
  `2 ** 53 + 2`, strings against numbers and a fragment among the leaves, and evaluate number
  literals instead of skipping them; and count in the metered build the holes and conditions run
  exactly, and require the count to be above zero on the corpus.
- **Fix:** `test/session-static-reads.test.mjs` has a new check that runs every sampled read beside
  the evaluator's own `evalNode` (`dist/src/evaluate.js`, no engine attached) over the same frame,
  24 seeded frames a read, with leaves `NaN`, `-0`, `0`, `2 ** 53 + 2` and its negative, both
  infinities, `1e21`, `5e-324`, strings against numbers, lists, a `$content` record, a fragment
  (`NxFragment`) and a handler: a read that answers must answer `Object.is` the evaluator's value,
  and one the evaluator fails on must answer `INEXACT`. It requires answers that are `NaN`, `-0`,
  an integer outside the safe range, a fragment and a handler to have occurred (47,338 answered the
  same, 2,216 failed in both, 902 left to the evaluator). The older check keeps `reference` but
  evaluates a number literal with `evalNode` instead of skipping the read, with `NaN`, `-0` and
  `2 ** 53 + 2` among its leaves, and requires more than 100 literals read. Every exact read of a
  slot is sampled now (the first 4,000 nodes were, most of them constants). The metered build
  counts the exact reads that answer (`Engine.exactReads`, on `$session.render`'s result as
  `exactReads`; `undefined` in the guarded build), and the with-and-without check requires more
  than 100 over the engine's own bodies and none over the bodies that turn them off (226 on the 516
  entry points). No difference between an exact read and `evalNode` was found. Mutations tried:
  `Object.is` for `===` in `equality` and a clamped `add` each fail both checks; `0 - value` for
  `-value` in `neg` fails neither, because no exact read of the corpus negates a slot (a corpus
  gap, not a test gap: the check would see it on such a read).
- **Verification:** `test/session-static-reads.test.mjs` now runs each sampled read beside the
  evaluator's own `evalNode` (no engine, no operation budget) over 24 seeded frames with `NaN`, `-0`,
  `±(2 ** 53 + 2)`, the infinities, `1e21`, `5e-324`, numeric strings, lists, a `$content` record, an
  `NxFragment` and a made handler; an answer must be `Object.is` the evaluator's value and an
  evaluator failure must be `INEXACT`, and it requires answers of each awkward kind to occur. This
  run: 47,338 answered the same, 902 left to the evaluator, 2,216 failed in both; answers of `NaN`
  3,420, `-0` 2,104, unsafe integers 6,758, fragments 1,068, handlers 1,059. Every exact read of a
  slot is sampled; the older check evaluates number literals (more than 100 required) instead of
  skipping them. `Engine.exactReads` is counted in the metered build only and surfaced as
  `Rendered.exactReads` (`undefined` in the guarded build); the with-and-without check requires
  more than 100 over the IR's bodies and 0 over `plainBodies` (226 this run). The `neg` gap the fix
  names (no corpus read negates a slot) is a corpus gap, stated as such. `pnpm test` exit 0.

### ✅ Verified - RF71 D10 and the task list still say what part C1 did not do, and the gate misses have no open question for the owner

- **Severity:** Low
- **Confidence:** High
- **Evidence:** D10's "In stage 2" list (`design.md:592-603`) still has "Static slot reads,
  per-instance dirty bitmasks" and "the hole records no slot reads"; *As built (part C1)* says the
  mask was not built and that an exact hole records its static cells, and tasks 11.1 and 11.5 are
  ticked `[x]` with "Done in part" and "above their gates" in their notes. D12's rule is that a
  miss stays open until the owner accepts it in writing in *As built*; *As built (part C1)* records
  that `question-flow` and `components` are above their gates on the harness's own steps (and met
  on an interleaved measurement), that both tracked `rows` targets and gate 3 are missed, and "Both
  are in the table so the owner can choose which the gate reads", but *Open Questions* (which ends
  at 14) has no entry asking it, so nothing tracks the choice. Smaller points of the same section:
  "6,885 of 13,180 template nodes derive as exact" counts every node of every module's node table,
  not template nodes (the test's `counts.nodes`), and of the 6,885 only 2,019 read a slot; "no fuel
  limit is set for the evaluation (`remaining` is infinite)" names the operation budget
  (`maxOperations`, which a session and a render never set) as fuel, which in a session is
  `maxFuel` and is always set.
- **Recommendation:** Move the bitmask in D10 from stage 2 to *Later* (with *As built*'s reason)
  or reopen the task part as its own unchecked item; add an open question asking the owner which
  measurement D13's gate reads and whether the C1 misses (harness-step ratios, `rows` targets, gate
  3 before C2) are accepted; and correct the two wordings.
- **Fix:** D10's stage 2 item is "Static slot reads" (an exact hole runs without a frame or a read
  track, its record taken from the image), and the per-instance bitmask is under *Later* with *As
  built*'s reason and what it would save; task 11.1's note says so. *Open Questions* 15 asks which
  measurement D13's gates read (recommended: `bench/run.mjs --interleave`, RF73) and 16 lists the
  C1 misses for the owner's written decision (gate 3 on create 1k, gate 4 on the JS heap now that
  the bench pages keep a session alive, the D13 readings, the tracked `rows` figures, the bitmask),
  marked pending the owner's decision on gate 3. The two wordings are corrected: "6,885 of the
  13,180 nodes in the modules' node tables", and the condition named as the operation budget
  (`maxOperations`, `remaining`), with `maxFuel` said to be always set. The misses themselves stay
  open for the owner; nothing here accepts them.
- **Verification:** D10's stage 2 item is "Static slot reads" with a note that the bitmask was moved,
  and *Later* has "Per-instance dirty bitmasks for exact holes" with the reason (`design.md:594-620`);
  task 11.1's note says so and points at question 16. Questions 15 and 16 exist, 16 is marked pending
  and lists gate 3, gate 4, the D13 readings, the tracked `rows` figures and the bitmask without
  accepting any. The two wordings are corrected (`design.md:1581-1586`). One stale line on gate 4
  is left in *As built (part H)*, RF75.

### ✅ Verified - RF72 The tier explanation of the in-page create-1k gap is not what a measurement in the page shows: after the five warm-ups the click is near its steady state

- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** *As built (part C1)* says the click's script is three to five times the probe's
  because "after the benchmark's five warm-up clicks most of the engine is still in baseline and
  Maglev code", citing 89 Maglev compilations in one trace and Node's times with tiers turned off,
  and it draws from this that "less garbage will not do it" and that the count of work per row must
  be cut. Node's per-tier times reproduce here (`app.nx` `Main`, 1,000 host rows, no-op sink, Node
  22.23: about 12 to 14 ms with TurboFan, 47 to 53 with `--maglev --no-turbofan`, 47 to 63 with
  `--no-opt`; the design has 16, 54 and 70), but they show what each tier costs, not which tier the
  click runs in. Two measurements say the click is mostly past tier-up: the design's own build of a
  fresh process, builds 6 to 8 (the five warm-ups' position), is 16.8 ms, near TurboFan's 16, and I
  get 13 to 18 ms; and in the page (the `nx-sink` page the harness builds, Chromium 1243, no
  tracing, `#run` then `#clear` clicked with 100 ms idle between, three pages), the sixth `#run`
  click takes 25 to 37 ms, where clicks 20 to 40 take 23 to 27 ms (medians), so the sixth click is
  within about 1.0 to 1.4 times the steady state. That steady click (about 25 ms, attached
  document, labels made) is itself well under the 56 to 57 ms of script the traced click is given,
  and about 9 ms over the probe's build with the spike's sink into a detached container (15.9 ms in
  my run). So most of the gap is something other than tiering: the traced run's own cost (the
  `disabled-by-default-devtools.timeline` category instruments every call), the collector work the
  trace shows (15 ms of scavenges and marking in a 57 ms click), and building into the live
  document. The conclusion drawn for the remaining work, and the *Findings for Rust* line "allocation
  cuts do not move a click measured after five warm-ups in a browser; that finding is V8's tiers",
  rest on the tier reading.
- **Recommendation:** Measure the click without tracing and with it (the harness can time the
  click handler with `performance.now()` around a synchronous `click()`, as above, beside the
  traced row) and split the traced script into the build, the sink's DOM work and the rest; then
  restate the cause in *As built* and in *Findings for Rust*, or keep the tier explanation with the
  measurement that shows the sixth click far from its steady state.
- **Fix:** Measured, and the cause is neither the tiers alone nor the trace. The benchmark forces
  a last-resort collection before the timed click; the first-build pages disposed their session
  as soon as it was built, so at that collection nothing of the engine's was alive and V8 marked
  74 optimized functions "embedded weak objects cleared" (`--trace-deopt`), and the click then
  finished 93.5 Maglev and 17 TurboFan compilations (React's: 5 and 1.5). The engine's part of the
  handler, untraced: 41.3 ms after the last-resort collection, 33.7 after a plain major one, 18.5
  to 19.8 after a minor one or none, 13.1 after 30 warm-ups and none, 41.6 after 30 warm-ups and
  the collection. Tracing costs under 3 ms (handler 46.8 untraced, 49.6 traced). The review's
  point holds in part: with no collection the sixth click is 20 ms of engine to the thirty-first's
  13. `bench/jfb/nx/sink.js` and `ts.js` now keep the shown session until the next build replaces
  it, as React, Solid and the sdk-wasm column keep theirs; with it the collection clears no weak
  objects and the harness's create 1k goes from 1.42x React (107.1 / 75.5 ms, script 54.1 / 16.0)
  to 1.23x (89.2 / 72.4, script 33.7 / 15.4), four alternating passes of 5 iterations; create 10k
  1.14x to 0.99x. The memory row now counts the live session: JS heap 6.05 MB against React's
  4.68, where 4.10 was of a disposed session, so gate 4 is not met either (open question 16).
  *As built (part C1)* has a new section, *Where the create-1k time goes*, with the evidence, the
  fairness argument and the remaining click by part (script 34.3 ms to React's 15.7: engine 19.1,
  sink 8.3, attach 1.2, scavenges 5.3 in 6 against React's 2.8 in 2; layout and paint equal); "less
  garbage will not do it" is withdrawn (allocation is about 0.4 ms of scavenges a megabyte in this
  protocol), the three items that might together reach 1.10x are listed with rough effort, and the
  *Findings for Rust* line is rewritten. Gate 3 is still missed. No further cheap fix was found: a
  session pinned forever gains nothing over the kept one (26.9 against 28.7 ms). The harness's
  report and the web README say the pages keep their session.
- **Verification:** The new explanation holds and the change is a fair comparison.
  *Mechanism.* I reproduced it outside the browser: Node 22.23 `--expose-gc --trace-deopt`, `app.nx`
  `Main` on the byte path, five create/clear pairs, `gc()`, then a create of 1,000 rows (script
  outside the repository). Disposing each session at once, the collection marks 30 to 85 functions
  "embedded weak objects cleared" and the create takes 24 to 63 ms (four runs); keeping the shown
  session as `sink.js` now does, 8 or 9 and 17 to 22 ms. So code is discarded because the engine's
  maps die with the session, as the design says.
  *Fairness.* React's column keeps its root and fibers across clicks, Solid's its signals and the
  sdk-wasm column its session; a page showing a build holds the session that made it. Before the
  timed click the kept session is the one of the `#clear` render (no rows), so what is kept alive is
  the engine's shapes, not work or caches for the timed create; the previous session is disposed
  inside the timed click, which costs NX, not helps it. The cost is reported where it belongs: the
  memory row now counts a live 1,000-row session, and gate 4 is stated as not met.
  *Numbers* (`bench-jfb.mjs --iterations 5 --memory 1`, Chromium 1243, at `ace116f4`). The full run:
  create 1k React 90.1, spike 101.0 (1.12x), byte path 99.3 (1.10x); script 17.6 / 41.6 / 39.9; create
  10k 1.01x spike, 0.94x byte path; JS heap React 4.68, spike 6.05, byte path 7.06 (the design: 6.05
  and 7.05). Then four runs of `--apps react,nx-sink --rows 01_run1k`, alternating the committed
  page with a temporary copy that disposes at once (restored after): kept 1.29x and 0.99x, script
  34.9 and 35.1 ms to React's 14.4 and 17.9, heap 6.06 and 6.05 MB; disposed 1.58x and 1.06x, script
  58.6 and 50.7 to 17.5 and 18.8, heap 4.10 MB. The script drop of about 20 ms and the heap figures
  reproduce; the ratio moves with React's time (67 to 99 ms here), as the design says. The design's
  1.23x and 33.7 ms script sit inside what I get.
  *Where the create-1k time goes* adds up (19.1 + 8.3 + 1.2 + 5.3 = 33.9 of 34.3 ms; gap 18.6 ms;
  5.3 ms of scavenges for 14.4 MB is the stated 0.4 ms a megabyte), and the per-part split is not
  something I re-traced. *What would close it* is labelled as estimates. The rewritten *Findings for
  Rust* line ("about half of the in-page script gap was V8's", 55.2 to 34.3 against React's 15.7)
  follows from the table, and the allocation point is carried as the part that ports. Questions 15
  and 16 and the gate-4 claim (6.05 MB against 4.68, 1.29x, not met) match the run. The harness's
  gate line and the web README say the session is kept.

### ✅ Verified - RF73 The measurement on which D13's gates are met is not in the repository

- **Severity:** Low
- **Confidence:** High
- **Evidence:** D13's table in *As built (part C1)* gives two readings of each `renderOnce` /
  `evaluateFunction` ratio, the harness's isolated steps (`bench/run.mjs`, above the gates for
  `question-flow` and `components`) and "the two interleaved in one process" (all three gates met),
  and the README quotes the range. The second comes from no committed script or bench mode, so
  the reading on which the gates pass cannot be re-run from the repository, and the owner's choice
  between the two is between a reproducible number and one that is not. Re-measured here with a
  script of my own (outside the repository; warm 30 pairs, then 150 samples of interleaved
  batches): `large-catalog` 0.64x, `question-flow` 1.66x, `components` `labels` 3.3x and `root`
  2.9x; the harness (`--samples 150 --cold 0`): 0.75x, 1.74x, 7.6x and 10.3x
  (`components` `root` 24.2 / 2.34 µs, where *As built* has 15.9 / 2.36). Both readings agree with
  the design's in direction; the harness's `components` ratio moves by more than a third between
  runs.
- **Recommendation:** Add the interleaved measurement to the harness (a `--interleave` mode of
  `bench/run.mjs` or a `bench/render-ratio.mjs`), name it in *As built* beside the numbers, and give
  the `components` ratios with the spread of a few runs.
- **Fix:** `bench/run.mjs --interleave` (`measureInterleaved` and `renderPairs` in
  `bench/measure.mjs`, `sampleWarm`'s `together` in `bench/sample.mjs`): for each root with an
  `evaluate` and a `render` step, the two are warmed in turn and sampled in turn in one isolate, in
  each of 5 isolates, and the median, least and largest ratio are reported and written to
  `bench/out/render-ratio.json`. `bench/core.test.mjs` checks the pairing and one measurement.
  Three runs (150 samples): `large-catalog` 0.76 to 0.80x, `question-flow` 1.52 to 1.67x,
  `components` `labels` 3.5 to 3.6x and `root` 3.97 to 4.01x (single isolates 3.1 to 6.2x). D13's
  table, the README and task 11.5 name the mode and carry these numbers; `components` `root` is
  on its 4x gate, not under it as the uncommitted script's 3.4x had it, which *As built* and open
  question 15 now say. (Warming each call alone first and only sampling in turn gave 4.9 to 5.2x
  for `components`: the ratio depends on the engine having seen both before it optimizes either,
  so the mode warms them together.)
- **Verification:** `node bench/run.mjs --interleave` exists (`renderPairs`, `measureInterleaved`,
  `sampleWarm(..., together)`), writes `bench/out/render-ratio.json`, and `bench/core.test.mjs`
  checks the pairing and one measurement (both pass in `pnpm test`). Five runs here (four at 150
  samples, one at the default 200): `large-catalog` 0.76 to 0.80x and `question-flow` 1.53 to 1.67x,
  as the design has; `components` `labels` 3.61 to 4.35x and `root` 4.06 to 4.56x, above the
  design's 3.5 to 3.6x and 4.0x, with single isolates from 3.28 to 5.03x and 3.72 to 9.05x. The
  measurement is now in the repository, which is what RF73 asked; the reading of `components` it
  gives is RF74.

### Verification of RF59 and RF65 to RF67 (2026-12-10 09:26)

- **RF59, Verified.** `test/session-runner.mjs:590-600`: after a failed `flush` or `reset` the
  expected `caches` (and `itemFailures`) are taken from the dump before the step, with the comment
  naming Rust's `fail_flush` (`mod.rs:914-921`, which restores `now` and the tables and keeps the
  caches). All 102 scripts pass.
- **RF65, Verified.** `ownHostValue` (`src/host.ts`) copies every array and plain object (a
  `__proto__` member defined, not assigned; handlers, functions and non-plain objects kept), and
  `Session.#run` calls it after the input is measured and before anything reads it, for
  `startSession`'s arguments and environment, `setArguments`, `setEnvironment` and dispatched
  actions; a value the reading refuses is left as passed, so the refusal and its path are the same.
  The `session-api` test covers the three effects, an environment value, an in-process action held
  by state and the refusals. (The byte `dispatch` copies too, which is RF68, not a parity issue.)
- **RF66, Verified.** `Evaluation.nesting`'s comment (`src/evaluate.ts:148-152`) says a throw leaves
  the count raised and `guarded` puts it back.
- **RF67, Verified.** `thorough.yml`: the summary's reproduce command and both header commands are
  `cargo test --release` with both `CARGO_PROFILE_RELEASE_*` settings (the job's own `env`), the
  writing run's command keeps `--features metered` and its two variables, and the note on debug
  builds is there.

### Questions and numbers (2026-12-10 09:26 review)

- Which reading does D13's gate take, and are the C1 misses accepted (RF71, RF73)? The owner's.
- **Numbers re-run.** `bench/run.mjs --samples 150 --cold 0` (Node 22.23, 4 shared cores): `rows`
  first build 27.6 ms byte path / 27.7 sink (design 28.5 / 29.3), `renderOnce` 25.2 (27.3), select
  8.62 (7.29), nothing marked 11.0 ns (9.75). `bench-jfb.mjs --iterations 3 --memory 1` at
  `fa5d4634`: create 1k React 74.5, spike 125.3 (1.68x; the design's end-of-part run 1.83x), script
  15.7 / 56.0 (16.0 / 57.4); create 10k 1.11x; probe build of `app.nx`'s 1,000 rows 7.81 ms (9.5),
  with the spike 15.9 (about 19); `rows` `Page` in the page 20.2 ms (23.2); JS heap 4.10 MB against
  React's 4.68. The claimed figures reproduce within this container's noise, mine a little faster.
  Gate 3 is missed as the design says. The minified `nx-sink` page is 336.8 KB (264.6 at part H's
  checkpoint), of which part C1's share was not measured.

### Summary (2026-12-10 09:26 review)

Part C1 is careful work: exact reads are a sound subset of ordinary evaluation (no case found where
value, op order, fuel or failure differ, including `NaN`, `-0`, unsafe integers, members not
stored and slots under a provide), the value sink's and the checking commit's caches are keyed on
objects that cannot change under them, and the guarded build's missing batch breaks no caller. The
findings are about evidence more than behaviour: the tier explanation of the in-page gap does not
hold up in the page (RF72, Medium), the measurement that meets D13's gates is not committed
(RF73), the exact-read tests cannot fail on the cases they are meant to guard (RF70), the memory
bench measures with exact reads off (RF69), the documents still promise the bitmask and leave the
gate choice untracked (RF71), and one wasted copy on the byte dispatch (RF68). RF59 and RF65 to
RF67 are verified.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF68 | Low | High | The byte `dispatch` copies its own decoded actions; `inProcess` is never false and the comment is wrong |
| RF69 | Low | High | `bench/memory.mjs` replaces the hole bodies, which turns exact reads off, so its per-node figures are not of the shipped path |
| RF70 | Low | High | Exact-read tests compare with a restatement of the rule, never with `evalNode`, skip reads with number literals, use no `NaN`/`-0`/unsafe values, and cannot see whether exact reads ran |
| RF71 | Low | High | D10 still lists the bitmask in stage 2; no open question for the gate reading and the C1 misses; two inaccurate wordings |
| RF72 | Medium | Medium | In the page the sixth click is near steady state; the "still in baseline and Maglev" explanation and the conclusion drawn from it are not supported |
| RF73 | Low | High | The interleaved measurement that meets D13's gates is not in the repository |

## New Findings Discovered During 2026-12-10 10:52 Verification

### ✅ Verified - RF74 The interleaved `components` ratios do not stay in the range D13's table gives, and `root` is above its gate in every run here

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** D13's table, the README (`runtime/typescript/README.md:985`), task 11.5 and open
  questions 15 and 16 give `components` `labels` 3.5 to 3.6x ("under the gate") and `root` 4.0x
  (3.97, 3.99, 4.01: "at the gate") from three runs of `bench/run.mjs --interleave`. Five runs here at
  `ace116f4` (Node 22.23, 4 shared cores; four at `--samples 150`, one at the default): `labels`
  4.35, 3.82, 3.67, 3.61, 3.97x and `root` 4.27, 4.52, 4.06, 4.56, 4.20x, so `root` is above the 4x gate
  in all five and `labels` above it in one. The isolates' ratios inside a run spread further
  (`labels` 3.28 to 5.03x, `root` 3.72 to 9.05x), and the evaluation alone moved from 1.95 to 5.47 µs
  between runs. `large-catalog` (0.76 to 0.80x) and `question-flow` (1.53 to 1.67x) reproduce the
  design's ranges. So the reading question 15 recommends does not, on this container, decide
  `components` the way the documents say: the three-run range understates the spread, and "at the
  gate" is a reading of one machine's runs.
- **Recommendation:** Give the `components` rows as the range of more runs (or of all isolates) and
  say that on a shared machine they straddle the gate; in question 15/16 state that `components`
  `root` may be above 4x on this reading too, and either raise `--samples` or report a p95 of the
  isolates' ratios for roots of a few microseconds, so the owner chooses with the spread in view.
- **Fix:** Six more runs of `bench/run.mjs --interleave --samples 150` at `d1fbf507`: `labels` 3.78,
  4.09, 3.88, 4.28, 4.55, 4.52x and `root` 4.49, 4.49, 5.00, 4.03, 5.37, 4.26x (isolates 2.76 to
  11.36x and 3.61 to 13.44x); `large-catalog` 0.77 to 0.84x and `question-flow` 1.58 to 1.65x. With
  the design's three and the review's five, 14 runs: `labels` 3.5 to 4.55x (above 4x in 6) and
  `root` 3.97 to 5.37x (above 4x in 11). D13's table in *As built (part C1)* gives that range and
  says both rows straddle the gate, `root` above it in 11 of 14; a paragraph *The spread (RF74)*
  gives every run and the isolates' range and says a root of a few microseconds moves by more than
  the gate's margin on a shared machine; the *Findings for Rust* line, task 11.5, open questions 15
  and 16 and the runtime README carry the same range, and question 15 says that choosing the
  interleaved reading does not by itself meet the `components` gate.

### ✅ Verified - RF75 *As built (part H)* still says gate 4 is met, from a page that had disposed its session

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `design.md:913`: "Memory, as the JS heap, meets gate 4 (4.20 MB to React's 4.68),
  though for a first build only." The part H pages disposed each session as soon as it was built,
  which RF72's fix shows is not what a page does; *Where the create-1k time goes* and question 16 now
  say a live session is 6.05 MB (1.29x React), but part H's line has no pointer to that. A reader of
  the checkpoint section takes gate 4 as met.
- **Recommendation:** Keep the historical figure and add "(of a disposed session; with the session
  kept, 6.05 MB, not met: *Where the create-1k time goes*)", as the gate-3 table in part C1 did for
  its rows.
- **Fix:** *As built (part H)*'s checkpoint line keeps the historical figure and adds that it is of
  a page that had disposed its session, and that with the session kept the JS heap is 6.05 MB, 1.29x
  React's, so gate 4 is not met, pointing to *As built (part C1)*, *Where the create-1k time goes*.

## Verification 2026-12-10 10:52

Verified RF68 to RF73 (commits `2511d30c`, `b39c6cb4`, `3ac65b90`, `8b42704e`, `ace116f4`).

- `runtime/typescript` `pnpm test`: exit 0, no `not ok` (the static-reads line: 6,885 of 13,180
  nodes, 226 exact reads ran; beside `evalNode` 47,338 / 902 / 2,216; `bench/core.test.mjs`'s two
  interleave checks pass). `git status` clean after it.
- `packages/web` `pnpm test` with `CHROME` set to Chromium 1243: exit 0, 19 and 4 tests, 0 fail.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-session --strict`:
  valid.
- `bench-jfb.mjs --iterations 5 --memory 1`: create 1k React 90.1, spike 101.0 (1.12x), byte path
  99.3 (1.10x); script 17.6 / 41.6 / 39.9 ms; create 10k 1.01x / 0.94x; JS heap 4.68 / 6.05 / 7.06 MB.
  Kept against disposed (two passes each, `--apps react,nx-sink --rows 01_run1k`): 1.29x and 0.99x
  against 1.58x and 1.06x; script about 35 ms against 51 to 59; heap 6.05 against 4.10 MB.
- `bench/run.mjs --interleave`, five runs: see RF73's verification and RF74.
- The RF72 mechanism reproduced in Node with `--trace-deopt` (weak-object deopts 30 to 85 disposed,
  8 to 9 kept), see RF72's verification.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF74 | Low | Medium | Interleaved `components` ratios spread wider than D13's table says; `root` above its 4x gate in all five runs here |
| RF75 | Low | High | *As built (part H)* still says gate 4 is met, from a page that disposed its session |

### Fixes (2026-12-10, RF74 and RF75)

Both findings are fixed and await verification by the reviewer.

| ID | Status | Fix |
| --- | --- | --- |
| RF74 | 🟡 Fixed | 14 interleaved runs: `components` `labels` 3.5 to 4.55x and `root` 3.97 to 5.37x, above 4x in 11 of 14; the design, tasks and README say it straddles the gate |
| RF75 | 🟡 Fixed | *As built (part H)*'s gate-4 line says its figure is of a disposed session and points to the 6.05 MB live-session figure |

## New Findings Discovered During 2026-12-10 12:19 Review

Scope of this pass: the implementation of part C2 (tasks 12.1 to 12.6, 13.1 and 13.3; commits
`8582db8a` to `2938a4b3`, head `2938a4b3`), and the verification of RF74 and RF75 (`3f90c149`).

**Reviewed artifacts:** `design.md` (D11, D12, D15, *As built (part C2)*, open questions 14 to 16),
`tasks.md` (12, 13), `specs/dom-applier/spec.md`, `AGENTS.md`.
**Reviewed code:** `packages/web/src/session/{dom-sink,mount,index}.ts`, `src/shared.ts`,
`src/dom.ts`, `src/index.ts`, `package.json`, `pnpm-lock.yaml`, `test/session.test.ts`,
`test/dom.test.ts`, `bench/jfb/{app.nx,app.test.mjs}`, `bench/jfb/nx/{factories,sink,ts,probe}.js`,
`scripts/bench-jfb.mjs`, `README.md`, `.github/workflows/build.yml`.

**Verification of RF74 and RF75.** RF74: D13's table (`design.md:1658`), *The spread (RF74)*
(`design.md:1678-1688`), task 11.5 (`tasks.md:249-250`), open questions 15 and 16
(`design.md:2148-2149`, `2162-2163`) and `runtime/typescript/README.md:985-987` all give `labels`
3.5 to 4.55x and `root` 3.97 to 5.37x, above 4x in 11 of 14 runs, and say `components` straddles its
gate; no "at the gate" or "3.5 to 3.6x" wording is left. The 14 runs were not made again in this
pass. RF75: *As built (part H)*'s checkpoint line now says its 4.20 MB is of a page that had disposed
its session and that the live session's 6.05 MB does not meet gate 4. Both verified.

How the new findings were found: besides reading, probe programs compiled with `@nx-lang/sdk-wasm`
were run on the byte path with `DomApplier` and under `mountSession` (`flush: "sync"`) in jsdom, and
the two containers compared after every step by a structural dump (namespace of every element, each
text node and comment on its own, attributes, and the `value`, `checked` and `selected` properties),
with the factories' make, update and dispose calls compared too. The dumps were the same for: SVG
with a `class` hole, boolean and absent attributes, `value` / `checked` / `selected` on `input`,
`select`, `option` and `textarea`; holes that are an element's only content holding a string, an
int, an empty string, nothing, an element, and changing between those; mixed static and hole
content with two list holes in one parent; keyed lists with static siblings, swaps, inserts at the
front, removals, a clear, a refill, label updates after moves (the clone's hole paths), an external
component in every row and an external with content; and a reset in the middle. No DOM difference
was found. The findings below are what remains.

### ✅ Verified - RF76 A mounted session cannot be taken down: `session.dispose()` leaves the factory views undisposed, the container's content and its capture listeners in place, and every later event an error

- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `mountSession` returns only the session (`src/session/mount.ts:61-103`), and
  `NxSession.dispose()` drops its sink without a call (`runtime/typescript/src/session/session.ts:1063-1077`).
  `DomSink.dispose()` exists (`dom-sink.ts:242-245`) but nothing a host holds reaches it. Probed
  under jsdom: after `session.dispose()` no factory `dispose` had run, the container still held the
  whole page, and a click on a listened button gave `onError` an `nx-session-disposed` error (as
  did a microtask flush queued before the dispose). `test/session.test.ts:682-697` relies on that
  last behaviour for its `console.error` case, so it is tested as intended. A factory's `dispose`
  is where it stops timers and subscriptions (`README.md:109-110`); a host that mounts and unmounts
  (the previewer's hot reload, a route change) leaks every view, and must clear the container and
  swallow errors itself. The same holds for a start that fails: a factory that throws in the first
  build makes `mountSession` throw `nx-session-sink` with the views already made never disposed
  (probed), and the caller has no object to clean up with. `DomSink.dispose()` also leaves the
  `Delegation`'s listeners on the container (`shared.ts:183`; there is no removal), so a second
  mount into the same container adds a second set.
- **Recommendation:** Give the host a teardown. Either `mountSession` returns something with an
  `unmount()` (dispose the session, cancel the queued flush, `sink.dispose()`, remove the
  delegated listeners), or the sink is told when its session is disposed. Make a dispatch after
  the teardown send nothing instead of reporting. On a failed start, dispose what the sink built
  before rethrowing. Say in D11 and the README which it is, and test that `dispose` runs.
- **Fix:** `mountSession` returns an `NxMount` (`{ session, unmount(), [Symbol.dispose] }`), as the owner chose; `unmount` disposes the session, cancels a queued flush, calls `DomSink.dispose()` (every view disposed once, container emptied, `Delegation.dispose()` removes the capture listeners, dispatches disconnected) and is idempotent; a dispatch after it sends and reports nothing. A start that throws disposes the views already made and empties the container before rethrowing. D11, the `dom-applier` delta (two scenarios), *As built (part C2)* and the README say so. The `console.error` test now fails a flush by fuel; new tests: unmount, a remount adding one listener set, a failed start (`test/session.test.ts`).
- **Verification:** At `bc0e038f`. `mountSession` returns `NxMount` (`mount.ts`); `unmount` is guarded by `unmounted`, disposes the session, then `DomSink.dispose()` (dispatcher dropped, `clear()`, `Delegation.dispose()`); the queued flush returns at once. Probed in jsdom besides the three new tests: every view disposed once, container empty, `removeEventListener` called once per listened type, a second `unmount` and `[Symbol.dispose]` do nothing, a click and a kept context after it send and report nothing, an `unmount` from `onDispatched` is clean, and a failed start disposes what it made, empties the container and removes the listeners (`sink.dispose()`). D11 (signature, *Teardown*), the `dom-applier` delta (requirement and *Unmounting disposes the views*), `design.md`'s interface listing and the README agree with the code and with each other. Two edges are new findings: `unmount` called from a factory's `update` (RF84) and `context.listen` after `unmount` (RF87).

### ✅ Verified - RF77 The size table gives `@nx-lang/ir-runtime/session` as 158 KB, which is one file; the entry bundled is 327 KB (106 KB gzipped)

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `design.md:2026-2027` give the guarded entry as 157,986 / 50,967 bytes and the
  metered one as 174,396 / 56,561. Those are the files `dist/src/session/index.js` and `metered.js`
  minified alone. Each imports the package's root module (`dist/src/index.js`, 156 KB minified:
  the reader and the evaluator) and `wire.js`, `encode.js`, `dispatch.js`. Bundled and minified
  with esbuild the guarded entry is 326,750 / 106,266 and the metered one 366,379 / 118,573, which
  is what the harness's own page shows (345,310 with `DomSink` and the factories, `design.md:2028`).
  The other rows reproduce exactly here: root entry 33,253 / 10,957, `@nx-lang/web/session` with
  the runtime external 17,390 / 6,045, the `nx-sink` page 345,310 and `nx-ts` 352,228. A reader of
  task 13.3's table takes a session to cost a page 158 KB plus 17 KB; it costs about twice that.
- **Recommendation:** Give the two rows as bundled entries (or add the bundled figures beside the
  single-file ones and name what the single file leaves out), in the design and wherever the PR
  quotes them.
- **Fix:** *As built (part C2)*'s size table now gives every row as a bundled entry: the guarded `@nx-lang/ir-runtime/session` 326,750 / 106,266 and the metered 366,379 / 118,573 (esbuild, minify, gzip 9; matching this review), says what the old single-file figures left out, adds `@nx-lang/web/session` with the runtime bundled (343,482 / 111,618 at `112d5e3c`), a column after the RF76 to RF81 fixes (root 33,697 / 11,131, session entry with the runtime external 18,021 / 6,307, with it 344,115 / 111,860; the harness's `nx-sink` page 345,943 / 112,684 and `nx-ts` 352,672 / 114,282, from the harness's own report), and a sentence on what a `DomSink` page carries (about 344 KB / 112 KB). The PR description, if it quotes the old rows, is not edited here (no GitHub changes in this pass).
- **Verification:** The size table's rows are bundled entries, and every figure of its last two columns that this pass rebuilt with esbuild (minify, gzip 9) at `bc0e038f` reproduces to the byte: root 33,697 / 11,131; `@nx-lang/web/session` with the runtime external 18,021 / 6,307 and bundled 344,115 / 111,860; guarded runtime 326,750 / 106,266; metered 366,379 / 118,573. The paragraph names what the old rows left out, and no 158 KB figure is left outside that sentence. The two harness-page rows were not rebuilt in this pass.

### ✅ Verified - RF78 The equivalence test compares `innerHTML`, which cannot see what `DomSink` does differently: text-node boundaries, placeholders, properties and namespaces

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `test/session.test.ts:306-309` asserts `viaSink.innerHTML === viaApplier.innerHTML`.
  Serialization joins adjacent text nodes and drops empty ones, does not show `value`, `checked` or
  `selected` (which `DomSink` sets from its own per-clone list, `dom-sink.ts:371-373`, and defers
  for `select`), and prints an element the same whatever its namespace. The sink's list ops reach a
  text item by child index (`dom-sink.ts:430`, `631`), so a placeholder left behind or a second text
  node shifts every later index, yet the serialized DOM stays equal until an op lands on the wrong
  child. *As built (part C2)* records exactly that slip: a first version made two text nodes per
  row and removed the placeholders, and the equivalence test passed; the fix came with a one-off
  `createTextNode` count (`session.test.ts:468-478`) for one template shape. The structural probes
  of this review found no difference today, so this is a gap in what the test would catch, not a
  bug.
- **Recommendation:** Compare a structural dump instead of `innerHTML` (node kind, namespace, each
  text node's data on its own, attributes, and the three properties on form elements), and add a
  handful of programs to the compared set that the session scripts may not hold: SVG, form
  properties with a `select`, a sole-content hole that changes between text, nothing and an
  element, and two list holes in one parent.
- **Fix:** `bothWays` compares `structure()` (`test/structure.ts`): one line per node with the element's namespace, sorted attributes and the `value` / `checked` / `selected` properties of form elements, and every text node and comment on its own line with its data. New `test/equivalence.test.ts` compiles a program with the SDK (skipped without `bindings/wasm/dist`, failing under CI, as `app.test.mjs` does) and compares both paths after every argument change and a reset for SVG with attribute holes, `input`/`select`/`option`/`textarea` properties, a sole-content hole cycling through text, an element, an int and `""`, a hole with no else, and two list holes with static text and a hole between them; plus a check that the dump distinguishes split text, an HTML vs SVG `circle` and a typed `value`, which `innerHTML` does not. No difference found. D11, the `dom-applier` delta and the README say "node by node" instead of "serializes identically".
- **Verification:** `bothWays` and `test/equivalence.test.ts` compare `structure()`. Mutated to check: with `DomSink`'s built `fragmentOf` changed to append an empty text node after every text item (same `innerHTML`), both equivalence tests fail with "the two containers differ" at the first compared step (`Forms start`, `environment-reuse ... start`); restored, 42 of 42 pass. The dump prints namespace, sorted attributes, `.value` / `.checked` / `.selected` and each text node and comment on its own line. D11, the delta and the README say "node by node".

### ✅ Verified - RF79 With `flush: "sync"`, a factory that dispatches from `update` is called again for every nested flush: one field change gave 616 `update` calls, a stack overflow and a broken session

- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `DomSink.end()` calls each dirty view's `update` while iterating `this.dirty` and
  clears the set only after the loop (`dom-sink.ts:483-486`). Under `flush: "sync"`,
  `mountSession` flushes inside the dispatch (`mount.ts:95-96`), so a `context.dispatch` made in an
  `update` runs a whole nested `begin` ... `end` inside the outer `end`'s loop. The nested `end`
  finds the outer call's views still in `dirty` and calls their `update` again. Probed: two
  `Cmd`s, `a` showing `n` and `b` showing `m`; `a`'s `update` dispatches `b`'s handler once per
  call (`m + 1`). One click on `a` changes `a`'s field once. With the default flush the page ends at
  `1/1` and `update` ran once. With `"sync"` it ended at `1/616`: `a`'s `update` ran once per nested
  flush until the stack overflowed, `onError` received `nx-session-sink`, and the session stayed
  broken until `reset`. Nothing in D11 or the README forbids a dispatch in `update` (a view that
  reports a measured size does it), and `this.frame` and `pendingSelects` are also swapped under
  the outer call by the nested one. The nested `session.flush()` inside a sink's call is itself
  never tested.
- **Recommendation:** In `end()` take the dirty set before the loop (`const dirty = this.dirty;
  this.dirty = new Set()`), so a view is updated once per call; and in `mountSession` do not flush
  inside a flush: under `"sync"`, when a flush is running, mark that another is wanted and run it
  when the running one returns. Test a dispatch made in `update` under both modes (same final DOM,
  one `update` per change).
- **Fix:** `DomSink.end()` (and `DomApplier`'s batch end) takes the dirty set before the `update` loop; `mountSession` never flushes inside a flush: under `"sync"` a dispatch during a flush marks another flush, run once when the running one returns. Tested under both modes on `rows` with a row command whose `update` dispatches an append: one `update`, flush depth 1, six rows, no error (fails with both fixes reverted; the depth check fails with the mount guard alone reverted). D11 and the README allow a dispatch from `update` and say how it is flushed.
- **Verification:** No recursion in either mode: `DomSink.end()` and `DomApplier`'s batch end take the dirty set before the loop, and `mountSession`'s `flush` marks `again` while one runs (`"sync"`) or queues the next microtask (`queued` is cleared at the start of a flush, so a dispatch made during it is never dropped). Both tests pass (one `update`, depth 1, six rows). Taking the set first cannot lose an update: a field changed during the loop is added to the new set and updated by the flush that follows. What it does lose is the old loop's skipping of a view freed during the loop (RF84), and the guard covers only the flushes the mount itself starts (RF85); both are new, Low findings, and the reported defect (616 calls, stack overflow, broken session) is gone.

### ✅ Verified - RF80 Delegation silently misses or misroutes a listened element that is outside the container or inside a shadow tree, and the default flush runs between the listeners of one user event

- **Severity:** Low
- **Confidence:** High (the first two probed in jsdom, the third in headless Chromium 158)
- **Evidence:** `Delegation.handle` walks `parentNode` from `event.target` and only for events that
  reach the container's capture listener (`shared.ts:187-204`).
  - *Outside the container.* A factory that appends a dialog or menu to `document.body` and calls
    `listen` on it gets no dispatch and no error: `listen` accepts any element. Probed: a click on
    such a `dialog` dispatched nothing.
  - *Shadow tree.* An event from inside a shadow root reaches the container retargeted to the
    host, so the listened inner element is never found and the walk goes on to the next listening
    ancestor. Probed: `listen(inner, "click", "onGo")` on a button in a shadow root inside a `Wrap`
    that also listens for `click`: the click on `inner` dispatched `Wrap`'s handler, not its own.
  - *Order within one event.* The capture listener runs first, and for an event the user causes the
    platform runs its microtask checkpoint as soon as that listener returns, before the target's
    own listeners. So under the default flush the DOM is flushed before a factory's own listener on
    the same element sees the event, and a `listen` plus a factory's own `addEventListener` that
    calls `context.dispatch` take two flushes, not one. In Chromium, with a capture listener at a
    container that queues a microtask and a listener on the button: a real click (through the
    DevTools protocol) ran capture, the microtask, then the button's listener; `button.click()`
    from script ran capture, the button's listener, then the microtask. The tests click from
    script (jsdom), so they show the second order only. The README's "every dispatch
    made before it runs ... shares one flush" (`README.md:171-173`) and D11's "once the event
    listener that dispatched returns" are true of one listener only.
  The nearest-listener rule (an outer element listening for the same type is not told) and
  `stopPropagation` are as D11 and the README say; probed and they hold. A non-bubbling event, an
  event whose target is a text node and a capture-phase `stopPropagation` above the container also
  behave as documented.
- **Recommendation:** Walk `event.composedPath()` up to the container when the event is composed,
  so an open shadow tree's elements are found. For an element that is not in the container when
  its event would fire there is nothing to delegate to: say so in the README (and D11), and
  consider a development-time warning from `listen`. Add to the README that the delegated dispatch
  and, for a user's event, its flush come before the element's own listeners.
- **Fix:** `Delegation.handle` walks `event.composedPath()` up to the container (and takes `path[0]` as a non-bubbling event's target), so an element in an open shadow root is found; a closed shadow root and non-composed events are documented as not delegated. An element outside the container is documented (README *Delegated events*, D11 *Delegation limits*) as sending nothing, with the factory's own `addEventListener` as the way; no warning was added. The README now gives both orders of the default flush against the element's own listeners. Tests: jsdom (`test/dom.test.ts`: the shadow-root click and focus reach the inner element, the host's own click the wrapper, an outside dialog sends nothing; fails with the old `parentNode` walk) and Chromium via playwright-core (`test/browser/delegation-order.test.mjs`, added to `pnpm test` and CI's `dom-performance` step).
- **Verification:** `Delegation.handle` walks `event.composedPath()` to the container: the nearest listener inside an open shadow root is found before the host's wrapper, a non-bubbling event takes `path[0]`, and a closed root's event is seen at its host as documented. Mutated to check: with the built `handle` walking `parentNode` from `event.target` again, the shadow-root test in `dom.test.ts` fails. `test/browser/delegation-order.test.mjs` passes in Chromium 1243 with `CHROME` set (both orders), is skipped with a reason when no Chromium is found (probed with `CHROME` unset and playwright's browser path absent: `pnpm test` exit 0, 2 skipped), and throws only under `NX_JFB_REQUIRE_BROWSER`, which only the `dom-performance` job sets (`continue-on-error`, after its own Chromium install and a build that makes `packages/web/dist`); the build job's `pnpm test` skips it. So the order is asserted in CI only in a job that cannot fail the workflow, which is as the harness test already is. README and D11 give the limits and both orders.

### ✅ Verified - RF81 A factory `dispose` that throws during a reset leaves the old page on screen with every control dead, disposes the other views twice, and repeats on each reset

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `DomSink.clear()` marks every node freed, then calls each view's `dispose` in a loop
  and only afterwards empties `views`, `nodes` and the tables (`dom-sink.ts:496-516`); it does not
  empty the container (`DomApplier.clear()` does, `dom.ts:267`). Probed with three `Cmd`s whose
  second throws once in `dispose`: `session.reset()` threw `nx-session-sink`; the container still
  showed the three buttons; a click on one did nothing and reported nothing to `onError` (its
  node is freed, so `dispatchFrom` returns `false`); the second `reset` called `dispose` again on
  the view the first had already disposed, then succeeded. A `dispose` that throws every time makes
  every reset fail, so the session can never be mended, which is the one way out D11 gives.
  `DomApplier.clear()` has the same loop.
- **Recommendation:** In `clear()` (both classes) empty the tables first and dispose from a copy,
  each `dispose` in its own `try`, rethrowing the first error after all have run (or reporting it),
  so a reset always leaves a consistent sink; and empty the container in `DomSink.clear()` as
  `DomApplier` does, so a failed reset does not leave dead controls on screen. Test it.
- **Fix:** `clear()` in `DomSink` and `DomApplier` marks the views freed, empties every table, disposes from a copy with each `dispose` in its own `try`, empties the container, finishes the reset, then reports the first error to the new `onError` option (`DomSinkOptions`, set by `mountSession` to its own; `DomApplierOptions`; default `reportError` / `console.error`). Tested in both: the reset succeeds, each view is disposed once, the error is reported once, the new page's controls work, and the next reset disposes each new view once.
- **Verification:** `clear()` in both classes marks the views freed, replaces every table, then `disposeAll` on a copy, then empties the container, then reports. Both tests pass; probed under `mountSession` with a view whose `dispose` throws every time: the reset succeeds with one report and the new page built, every view is disposed, and `unmount` afterwards does not throw and removes the listeners. No double dispose was found on any path (`release` removes from `views` before disposing; `dispose()` after a `clear()` finds none). One point on the order is a new finding: the report is made inside `clear()`, before the reset has built the new page, not after the reset finished as D11 and the option's comment say (RF86).

### ✅ Verified - RF82 The gate app finds a row's id by reading the DOM in app code, which js-framework-benchmark marks as manual event delegation; the report does not say so

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `bench/jfb/nx/factories.js:19-28`: the `DataTable` factory's `args` takes
  `event.target.closest("a")`, checks `table.contains(link)`, reads the id with
  `BigInt(link.closest("tr").firstChild.textContent)` and tells select from remove by a class.
  The delegation itself is the package's (`listen`), as Solid's and React's is their framework's,
  but the step from the event to the row is hand-written for this table, where React's and Solid's
  apps bind the row's id per row through the framework. Upstream lists that as a deviation of an
  implementation (its "manual event delegation" note, issue 801 as I recall it; the number is
  from memory). It saves the per-row handler work the two compared apps do on every create row,
  the rows nearest the gate. Otherwise the app is fair by upstream's keyed rules as far as this
  review could check: the harness's keyed checks pass for all three NX columns (`full`), the `tbody`
  and all 8,000 row elements per 1k rows are NX's, no factory `update` runs for any row, there is
  no `reconcile` and no fast path left in `factories.js`, swap is rows 1 and 998, update appends
  ` !!!` to every 10th, and every column holds one session for the page. The harness's report says
  that `DataTable` "takes the rows' clicks with one `listen`" but not that the id is read from the
  first cell; *As built (part C2)* says the latter and gives the reason (no hyphenated attributes,
  NX elements take no handlers).
- **Recommendation:** Add the sentence to the harness's report under the table (the id and the
  kind of click are read from the DOM by the factory, upstream's manual-event-delegation note),
  so a published table carries it; nothing to change in the app until NX elements can carry a
  handler or a `data-id`.
- **Fix:** `scripts/bench-jfb.mjs`'s markdown report adds, under the main table when an NX column ran, that `DataTable`'s `args` reads the row id from the first cell and the kind of click from the link's class in the app's factory, where React's and Solid's apps bind the id through the framework, and that upstream marks this as manual event delegation (no issue number given, since the review's was from memory). The README's harness section says the same; *As built (part C2)* lists it. No change to the app.
- **Verification:** `scripts/bench-jfb.mjs` adds the paragraph under the table whenever an `nx-` column ran, the README's harness section and *As built (part C2)* say the same, and the app is unchanged.

### ✅ Verified - RF83 *As built (part C2)* reads create 1k as 0.90x React and "met", and the sink's gain as "about 2.9 ms (36%)"; its own script times and this review's passes put both lower

- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Two passes of `bench-jfb.mjs --iterations 3 --memory 1` at `2938a4b3` on this
  container (headless Chromium 158.0.8127.88, 4 cores of a Xeon at 2.30 GHz, clean tree; the second
  ran beside a few short jsdom probes):

  | | design (3 passes of 5) | pass 1 | pass 2 |
  | --- | --- | --- | --- |
  | geometric mean, `DomSink` / React 19 | 1.16 (1.07 to 1.18) | 1.13 | 1.15 |
  | geometric mean, `DomSink` / Solid | 1.72 (1.57 to 1.84) | 1.77 | 1.60 |
  | create 1k, React / `DomSink` (ms) | 83.5 / 75.4 = 0.90 | 74.1 / 75.8 = 1.02 | 63.9 / 83.5 = 1.31 |
  | create 1k script, React / `DomSink` (ms) | 17.7 / 24.1 | 15.5 / 26.1 | 12.7 / 26.3 |
  | create 10k ratio to React | 1.06 | 0.99 | 0.91 |
  | clear ratio to React | 1.10 | 1.03 | 1.16 |
  | update every 10th / select / remove ratio | 1.33 / 3.60 / 1.78 | 2.01 / 2.42 / 1.19 | 1.76 / 2.34 / 1.48 |
  | JS heap after 1k, `DomSink` / React (MB) | 6.62 / 4.68 | 6.62 / 4.68 | 6.63 / 4.68 |
  | sink's own time on create 1k, spike / `DomSink` (ms) | 7.1 to 8.3 / 5.1 to 6.3 | 6.27 / 5.04 | 10.14 / 8.02 |

  The table reproduces: the geometric means, the heap, the sizes, the keyed checks (all five apps
  `full`), the probe's DOM equality and the shape of every row. Two readings drawn from it do not:
  - *Gate 3, create 1k.* `design.md:2001-2002` lists create 1k as met at 0.90. That ratio rests on
    React's median of 83.5 ms in those passes (61.4 to 95.5); here React's was 74.1 and 63.9 and the
    ratio 1.02 and 1.31, with `DomSink`'s own time in the same place (75 to 84 ms). The script times
    in the design's own paragraph say the same thing in every pass: `DomSink` spends 24 to 26 ms of
    script where React spends 13 to 18, and the two pages lay out and paint the same 1,000 rows, so
    a quiet machine is more likely to show about 1.1 to 1.2x than 0.90. Clear (1.10 in the design,
    1.03 and 1.16 here) is on the line in the same way. The paragraph does say "indicative only",
    but "met by create 1k (0.90)" and the summary "the create rows are near React's" will be read
    as a result.
  - *The sink's gain.* "About 2.9 ms (36%) less" (`design.md:1959`) is the best of the pairings: the
    three passes give 2.0, 3.0 and 1.9 ms, the four unminified pages 0.7, 2.0, 1.9 and 2.2, and this
    review's two 1.2 and 2.1. About 2 ms, or a fifth to a third of the spike's time, is what the
    figures support.
  The rest of *Where the remaining time is* holds on these passes: the flush rows miss, their script
  is the engine's (update every 10th 61 ms on `DomSink` against 35 to 47 on sdk-wasm for the same
  ops), and memory misses by the same 1.41x.
- **Recommendation:** In the gate paragraph give create 1k, create 10k and clear as "within the
  noise of 1.10x here, not decided" with the range of the ratio across passes (0.90 to 1.31 for
  create 1k with this review's two), and point to the script times as the steadier reading. Give
  the sink's gain as about 2 ms with its range. No change to open question 16.
- **Fix:** *As built (part C2)*: the gate paragraph now says gate 3 is met by swap only; create 1k, create 10k and clear are within the noise of 1.10x, not decided, with the review's ranges; a new *Create 1k (RF83)* paragraph gives create 1k as about 1.0 to 1.3x React (noise), names the 83.5 ms React median it rested on and the review's 1.02 and 1.31, and points to the script times (24 to 26 ms against 13 to 18) to expect about 1.1 to 1.2x on a quiet machine; the closing sentence says the create rows are within the noise and the flush rows clearly above. The sink's gain reads "about 2 ms (0.7 to 3.0 across the pairings, a fifth to a third of the spike's time)" with the per-pass figures. Open question 16's summary of part C2's passes now gives create 1k the same way; its question and recommendation are unchanged. The table itself is left as measured.
- **Verification:** The gate paragraph gives gate 3 as met by swap only, with create 1k, create 10k and clear within the noise and not decided; *Create 1k (RF83)* names the 83.5 ms React median, the review's 1.02 and 1.31 and the script times; the sink's gain reads about 2 ms (0.7 to 3.0) with the per-pass figures; open question 16's summary matches. No "met by create 1k", "2.9 ms" or "36%" is left. The benchmark was not run again in this pass. (The prose's "about 1.0 to 1.3x" leaves the table's own 0.90 to the sentence before it, which is enough.)

## Verification 2026-12-10 12:19 (part C2)

- `pnpm install --frozen-lockfile` at the repository root: "Lockfile is up to date", exit 0. The
  hand-edited `pnpm-lock.yaml` adds only the `@nx-lang/ir-runtime` dev dependency link of
  `packages/web`; `packages/web` `pnpm run verify:package` packs, installs and imports both entry
  points (`.` and `./session`), with the peer rewritten from `workspace:^`.
- `packages/web` `pnpm test` with `CHROME` set to Chromium 1243: exit 0; 32 tests and 5 tests
  (`app.test.mjs`, `harness.test.mjs`), 0 failed, 0 skipped.
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-session --strict`:
  valid.
- `bench-jfb.mjs --iterations 3 --memory 1`, two passes: RF83.
- Sizes with esbuild (minify, gzip level 9): RF77.
- As built's counts: 102 session scripts, 68 without a realized item, undo or reload step, 544
  steps: reproduced.
- Checked and found sound, with no finding: the three paths of `app.test.mjs`; `null` from `args`;
  `listen` on `DomApplier` and `DomSink` sharing one `Delegation`; freed and reset contexts; a
  refused dispatch not flushed; a throwing `onDispatched`; ints handed to `dispatchActions` as
  numbers. On that last one, probed with an action of `int`, `float64`, `string`, `boolean` and
  `int+` fields: `DomApplier` on the byte path and `DomSink` gave the same state or the same
  refusal for every case tried (a number for an int field, a `bigint` for a float field, wrong
  kinds, a list of either, a `DispatchValue`) except an int beyond the safe integers, which
  `DomSink` refuses (`nx-ir-dispatch`) and the byte path takes rounded (2^60 arrived as
  1152921504606847000), as the deviation says. Outside part C2, seen while probing: the TypeScript
  engine takes any number for an `int` field at the boundary on both paths (3.5 and `NaN` were
  stored and shown; `normalizePrimitiveValue` checks integers only for `int32`), `encodeDispatch`
  wraps an int outside 64 bits, an argument given as `undefined` throws a `TypeError` out of
  `context.dispatch` on both paths, and an action field the type does not have is a throw from
  `context.dispatch` under `DomApplier` and an `onError` report under `mountSession`.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF76 | Medium | High | A mounted session has no teardown: `session.dispose()` leaves views undisposed, the container and its listeners in place, and later events as errors; a failed start leaks its views too |
| RF77 | Low | High | The size table's `@nx-lang/ir-runtime/session` rows are single files (158 KB); the bundled entry is 327 KB / 106 KB gzipped |
| RF78 | Low | High | The equivalence test compares `innerHTML`, blind to text-node boundaries, placeholders, properties and namespaces |
| RF79 | Medium | High | Under `flush: "sync"` a dispatch made in a factory's `update` re-runs `update` for every nested flush: 616 calls from one change, a stack overflow and a broken session |
| RF80 | Low | High | Delegation misses a listened element outside the container, misroutes one inside a shadow tree, and a user's event is flushed before the element's own listeners run |
| RF81 | Low | High | A `dispose` that throws during reset leaves a dead page on screen, double-disposes the other views and repeats on every reset |
| RF82 | Low | Medium | The gate app reads the row id from the DOM in app code (upstream's manual event delegation note); the report does not say so |
| RF83 | Low | Medium | Create 1k "met at 0.90x React" and the sink's "2.9 ms (36%)" are the favourable end of the noise; the table itself reproduces |

## Questions (part C2)

- Should `mountSession` return the session alone, as D11 writes it, or something that can unmount
  (RF76)? The owner's, since it changes D11's signature.
- Is a dispatch from a factory's `update` meant to be allowed (RF79)? If not, the README should
  forbid it and the sink should refuse it rather than recurse.
- **Answered by the owner (2026-12-10):** `mountSession` returns a handle that can unmount
  (`NxMount`, `{ session, unmount() }`); a dispatch from `update` is allowed and must never recurse
  (flushed once after the running flush). Both are recorded in D11.

## Summary (part C2)

RF74 and RF75 are verified. `DomSink` renders what `DomApplier` renders in every case this review
could construct, compared node by node rather than by serialization, including the cases the tests
do not reach; the lockfile, the `./session` export, the optional peer and the package check are
right; the gate app is a fair keyed implementation with NX's own list ops placing the rows and one
disclosure missing from the report (RF82); and the benchmark table reproduces on this container.
The two findings that matter are in `mountSession`'s life cycle, not in the DOM work: there is no
way to take a mount down (RF76), and `flush: "sync"` recurses when a factory dispatches from
`update` (RF79). The rest are documentation and test-strength points.

### Fixes (2026-12-10, RF76 to RF83)

All eight findings are fixed; the 12:56 verification below verified them.

| ID | Status | Fix |
| --- | --- | --- |
| RF76 | ✅ Verified | `mountSession` returns `NxMount` with an idempotent `unmount` (session, views, container, listeners); a failed start disposes its views |
| RF77 | ✅ Verified | The size table gives bundled entries: guarded runtime 326,750 / 106,266, metered 366,379 / 118,573, plus a column after the fixes |
| RF78 | ✅ Verified | Equivalence compares a structural dump; SDK-compiled programs add SVG, form properties, sole-content holes and two list holes |
| RF79 | ✅ Verified | `end()` takes the dirty set first; `mountSession` flushes after a running flush, never inside it; tested in both modes |
| RF80 | ✅ Verified | Delegation walks the composed path (open shadow roots); limits and both flush orders documented; Chromium order test |
| RF81 | ✅ Verified | `clear()` in both classes empties its tables first, disposes each view once past a throw, and reports the first error to `onError` |
| RF82 | ✅ Verified | The harness report and README carry the manual-event-delegation note |
| RF83 | ✅ Verified | *As built* gives create 1k as about 1.0 to 1.3x React (noise, expect 1.1 to 1.2x) and the sink's gain as about 2 ms (0.7 to 3.0) |

## New Findings Discovered During 2026-12-10 12:56 Verification

### ✅ Verified - RF84 The `update` loop no longer skips a view freed while it runs: `unmount` from a factory's `update` reports `nx-session-sink` after the unmount, and under `DomApplier` a nested batch's freed views are updated after their `dispose`

- **Severity:** Low
- **Confidence:** High (both probed in jsdom at `bc0e038f`)
- **Evidence:** `DomSink.end()` (`dom-sink.ts:500-504`) and `DomApplier`'s batch end
  (`dom.ts:327-331`) now loop over a set taken before the loop. `release` and `clear()` remove a
  freed view from `this.dirty`, which is no longer the set being walked, and the loop does not
  look at `freed`.
  - *`unmount` during a flush.* `rows` with 30 rows under `mountSession`; the first row's `update`
    calls `mount.unmount()` (a view that closes its page). `unmount` returns, the container is
    emptied, and the loop goes on to the next dirty view, whose `hostFields` throws
    `type 2 is not defined` out of the sink's `end`: `onError` receives `nx-session-sink` after the
    unmount, in both flush modes. D11, the delta and the README say a mount taken down reports
    nothing. An `unmount` from `onDispatched` is clean.
  - *A nested batch under `DomApplier`.* A host that applies the reply inside `send`, as
    `bench/jfb/nx/wasm.js:22-27` and `ts.js:16` do, applies a batch inside the outer batch's loop
    when an `update` dispatches. With the same 30 rows and the first row's `update` dispatching
    `Clear`: the nested batch disposed all 30 row views, and the outer loop then called `update`
    on rows 11 and 21, after their `dispose`. Before `3b7ee61a` the loop walked `this.dirty`, from
    which `releaseNode` deletes, so a freed view was skipped; this is new with the RF79 fix. A
    factory that touches what its `dispose` released (an observer, a chart) throws there, which
    breaks the applier.
- **Recommendation:** In both loops skip a record that is freed (`if (rec.freed) continue`, checked
  per iteration), and add the two cases to the tests. That keeps "once per call" and restores
  "never after `dispose`".
- **Fix:** Both loops (`DomSink.end()`, `DomApplier.applyContents`) skip a record whose `freed` is
  set, checked per iteration. New tests in `session.test.ts`: *an unmount from a factory's update
  ends the flush and reports nothing* (`sync` and `microtask`; 30 rows, the first `update`
  unmounts: one `update`, no `update` after `dispose`, no report, container empty) and *under
  DomApplier, a nested batch's freed views get no update after their dispose* (a `send` that
  applies the reply synchronously; the first `update` dispatches `Clear`). All three fail without
  the fix.
- **Verification:** Fixed. Both loops check `freed` per iteration (`dom-sink.ts` `finish`,
  `dom.ts` `applyContents`), and every free sets it (`release`, `releaseNode`, both `clear()`s).
  Probed on `rows` with 30 rows in both flush modes: an `unmount` from the first `update` gives one
  `update`, none after a `dispose`, no report and an empty container; the same from an `update`
  inside a flush the host called on `mount.session` (the host's `flush` returns without throwing);
  an `unmount` from a view's `dispose` during a `Clear` is clean too. The dirty set holds records,
  not ids, so a nested batch that frees an id and makes it again cannot be mistaken. Removing the
  two checks from the built files fails the three new tests. An `unmount` from a factory call
  (not from `update`) during a flush still reports: RF88.

### ✅ Verified - RF85 "Never inside it" holds only for flushes the mount starts: under `flush: "sync"` a dispatch from `update` during a flush the host called runs a nested `session.flush()`

- **Severity:** Low
- **Confidence:** High (probed; the nested flush gave the right DOM in the case tried)
- **Evidence:** The guard is `mountSession`'s own `flushing` flag (`mount.ts:93-118`), set only by
  its `flush`. A host drives `mount.session` directly for `setArguments`, `setEnvironment`,
  `dispatchActions`, `flush` and `reset`. Probed on `rows` under `"sync"`: with a dispatch pending
  and the host calling `mount.session.flush()`, the changed row's `update` dispatched and the
  mount flushed inside the host's flush (depth 2). The result was right (one `update`, six rows, no
  error), because `end()` takes its set first; but `this.frame` and `pendingSelects` are still
  swapped under the outer call, which RF79 named, and the delta's "A dispatch made while a flush
  runs SHALL be flushed after that flush returns, never inside it", D11's "never flushes inside a
  flush" and the README's sentence are not true of this path. The test's depth check wraps
  `session.flush` but only ever enters it through the mount. Under `"microtask"` the depth is 1.
  A factory that dispatches while it is being made during a host's `reset()` or flush is the same
  path and was not probed.
- **Recommendation:** Let the sink say when it is inside a call (set a flag in `begin`, clear it
  after `end`'s loop, or have `mountSession` wrap the session's `flush` and `reset`), and have the
  mount's `flush` defer on that instead of on its own flag, running the extra flush when the
  outer call has returned (a microtask is enough for a host-called flush). Or narrow the three
  sentences to "a flush `mountSession` runs". Test a host-called flush under `"sync"`.
- **Fix:** The guard, not the wording. `DomSink` has a `writing` getter, set in `begin` and
  cleared in `end`'s `finally` (and in `dispose`). `mountSession`'s `"sync"` dispatch now runs the
  flush at once only when neither the mount's flush (`again`, as before) nor any session call is
  writing; while the sink is `writing` outside the mount's flush (a factory's `update` in the
  host's `flush`, a factory made in the host's `reset`) it queues the microtask flush. The queued
  flush ignores `writing`, since a microtask runs on an empty stack (a call that threw before its
  `end` cannot leave a flush deferred for good). New test *under sync, a dispatch during a flush or
  reset the host calls is flushed after it returns* wraps both `session.flush` and `session.reset`
  for depth (deepest 1), and checks that the append is not applied until the microtask, after the
  host's flush and after the host's reset; it fails without the fix (6 rows inside the host's
  flush). `mountSession`'s comment, the README, D11 and the `dom-applier` delta (requirement and a
  new scenario) now say "a flush or reset the mount or the host runs"; `writing` is listed with
  the additions beyond D11 and in the README.
- **Verification:** Fixed. Read for a dispatch that is lost or never flushed; found none.
  `flushNow` has three ways out, and each ends in a flush: `again` is read by the loop that is on
  the stack, `queue()` leaves a microtask pending whenever `queued` is set (`runQueued` clears it
  before it runs, so a dispatch made in that flush queues another), and `run()` flushes at once.
  The queued flush does not read `writing`, so a flag left set cannot hold it back. Probed under
  `"sync"`: a dispatch from `update` in the host's flush is applied in the microtask (depth 1), and
  a click before that microtask flushes both at once, the microtask then finding nothing; a chain
  of three dispatches from `update` in the mount's own flush is all applied before the click
  returns. `writing` stays set only after a sink method threw (a factory or an `update` that
  throws), which also breaks the session, so until the host's `reset` every dispatch is refused
  and reported; the reset's `begin` and `end` clear the flag, and the next `"sync"` click flushes
  at once (probed). An `unmount` from inside a call clears it and stops every later flush. With the
  `writing` branch removed from the built file the new test fails. One path remains and is noted
  only: `end()` clears the flag before it reports a kept `dispose` error (and `begin` reports one
  before it sets the flag), so an `onError` handler that itself dispatches through a factory's
  context during the host's `reset` flushes inside that reset (probed: depth 2, right DOM). A
  handler holding a factory's context is not a case worth a finding; reporting after the flag is
  cleared or set the other way round would close it.

### ✅ Verified - RF86 A throwing `dispose` is reported before the reset has built the new page, not after it, and an `onError` that throws there fails the reset

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `clear()` calls `this.report` as its last statement in both classes
  (`dom-sink.ts:536-540`, `dom.ts:287-291`), and `clear()` runs at the start of the reset
  (`begin`, `dom-sink.ts:266-268`; before `applyContents`, `dom.ts:232-234`). Probed under
  `mountSession`: when `onError` received the `dispose` error the container had 0 children and 0
  buttons; the 8 buttons came after. D11 says the reset "finishes the reset; the first error then
  goes to the sink's `onError`", the options' comments say "after every other view has been
  disposed and the reset finished / applied", and the fix note and both tests' names say "after
  the reset"; the tests read `errors` once `reset()` has returned and cannot tell. It matters when
  the handler acts on what it is told: an `onError` that shows the error in the page writes into a
  container the reset then overwrites, and one that throws (a test's handler that rethrows)
  throws out of the sink's `begin`, so the reset fails with `nx-session-sink` (probed: note
  `onError threw`) although every view was disposed; the next reset succeeds.
- **Recommendation:** Keep the first error in a field and report it when the reset's call ends
  (`end()` in the sink, after `applyContents` in the applier, and after `delegation.dispose()` in
  `DomSink.dispose()`), inside a `try` so a throwing handler cannot break the reset. Or change the
  three texts to say the report comes once the views are disposed and the container emptied,
  before the new page is built.
- **Fix:** `clear()` keeps the first `dispose` error instead of reporting it. `DomSink` reports it
  in `end()`'s `finally` (after the `update` loop), in `dispose()` after `Delegation.dispose()`, and
  at the next `begin` if a call failed before its `end`; `DomApplier.applyBatch` reports it in a
  `finally` after `applyContents`. Both go through the new `reportSafely` (`shared.ts`), which sends
  a throwing handler's error to `defaultReport`, so the reset and the unmount succeed. The two
  existing tests now record the page's button count when the report comes (the new page's), and
  two new tests (*an onError that throws on a dispose's report ...* in `dom.test.ts` and
  `session.test.ts`) check that the reset (and the unmount) succeed and the handler's error goes to
  `console.error`. All four fail without the fix. D11, both options' comments, the README and the
  `dom-applier` delta (the DOM sink requirement) say the report comes once the new page is built.
- **Verification:** Fixed. `clear()` keeps the first error in both classes; `DomSink` reports it
  in `end()`'s `finally`, in `dispose()` after the listeners are removed, and at the next `begin`;
  `DomApplier.applyBatch` reports it in the `finally` after `applyContents`. Probed under
  `mountSession`: the handler sees the new page's 8 buttons, and a handler that throws fails
  neither the reset nor the unmount, its error going to `console.error`. Two mutations of the
  built files (reporting inside `clear()`; `reportSafely` rethrowing) fail the four tests. Noted
  only: when the reset's own call fails after `clear()` (a factory throws while the new page is
  built), the kept error is reported at the start of the next call, before that call's page.

### ✅ Verified - RF87 `context.listen` called after `unmount` puts a capture listener back on the container

- **Severity:** Low
- **Confidence:** High (probed)
- **Evidence:** `Delegation.dispose()` removes the listeners and clears `types`, but the object
  stays usable, and a context a factory kept still reaches `delegation.listen`
  (`dom-sink.ts:1081-1088`), which does not look at `rec.freed`. Probed: after `mount.unmount()`,
  `context.listen(element, "keydown", ...)` from a kept context called
  `container.addEventListener("keydown", ..., true)`. Nothing is dispatched (the record is freed),
  but the container keeps a listener, and through its closure the sink, for as long as the
  container lives; a view that calls `listen` from a late callback (an image's `load`, a timer)
  does this on every unmount. The same holds after a reset for a freed node's context, where the
  listener is merely unused. `DomApplier` has no teardown at all, so its listeners always stay;
  that was not part of RF76 and is noted only.
- **Recommendation:** Make `listen` do nothing for a freed record (as `dispatch` returns `false`),
  or have `Delegation.dispose()` mark itself disposed and ignore later `listen` calls. One
  assertion in the unmount test covers it.
- **Fix:** A context's `listen` returns at once when its record is freed, in `DomSink` and
  `DomApplier` alike (so after a free, a reset or the unmount); `ExternalContext.listen`'s comment
  says so. The unmount-listeners test calls `listen` from a kept context after `unmount` and
  checks that no `addEventListener` is made; `dom.test.ts`'s kept-context test checks that a
  pre-reset context's `listen` leaves `listenedTypes` empty.
- **Verification:** Fixed. `listen` returns for a freed record in both classes. Probed with kept
  contexts under `mountSession`: after a reset, after the row's free (`Clear`) and after `unmount`
  (also from inside `update`) a `listen` makes no `addEventListener` call and `dispatch` returns
  `false`; a live context's `listen` still adds its type. Removing the two guards from the built
  files fails *a context kept from before a reset sends nothing* and the unmount-listeners test.

## Verification 2026-12-10 12:56 (RF76 to RF83)

At `bc0e038f` (fix commits `3b7ee61a`, `c490a0e3`, `ed23e863`, `c797efa4`, `bc0e038f`). Each fix
was checked in the code, the tests, the workflow and the documents. No code was changed; the probe
tests and the two mutations (made to the built `dist` files and restored) are not in the
repository, and `git status` was clean after each.

**Run:**
- `pnpm install --frozen-lockfile` at the repository root: exit 0, nothing to change.
- `packages/web` `pnpm test` with `CHROME=/opt/pw-browsers/chromium-1243/chrome-linux64/chrome`:
  exit 0; 42 of 42 and 6 of 6, 0 skipped.
- `packages/web` `pnpm test` with `CHROME` unset: exit 0; 42 of 42, and 4 of 6 with 2 skipped
  ("no Chromium at ...chromium-1248..."; playwright-core's own build is not installed here). The
  same with playwright's browser path absent; with `NX_JFB_REQUIRE_BROWSER=1` and no browser the
  order test fails, as meant.
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-session --strict`:
  valid.
- Mutations: an empty text node after each text item in `DomSink` fails both equivalence tests
  (RF78); a `parentNode` walk in `Delegation.handle` fails the shadow-root test (RF80).
- Sizes rebuilt with esbuild: RF77's five entry rows reproduce exactly.
- Not run again: the benchmark (RF83 is a wording fix) and the two harness-page sizes.

- **Verified (8):** RF76, RF77, RF78, RF79, RF80, RF81, RF82, RF83.
- **Reopened (0).**
- **New (4):** RF84 to RF87, all Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF84 | Low | High | The `update` loop does not skip a view freed during it: `unmount` from `update` reports `nx-session-sink` after the unmount; under `DomApplier` with a synchronous `send`, views a nested batch disposed are updated afterwards (new with the RF79 fix) |
| RF85 | Low | High | Under `"sync"`, a dispatch from `update` during a flush the host called on `mount.session` flushes inside it; "never inside it" holds only for the mount's own flushes |
| RF86 | Low | High | A throwing `dispose` is reported with the container empty, before the reset builds the new page, where D11 and the comments say after; an `onError` that throws there fails the reset |
| RF87 | Low | High | `context.listen` after `unmount` adds a capture listener back to the container |

## New Findings Discovered During 2026-12-10 13:10 Verification

### ✅ Verified - RF88 An `unmount` from a factory call during a flush still reports `nx-session-sink` after the unmount

- **Severity:** Low
- **Confidence:** High (probed in jsdom at `4979c627`, both flush modes)
- **Evidence:** RF84's fix skips freed views in the `update` loop, which runs last in the call. A
  factory that takes the mount down while it is being made (a redirect component whose factory
  navigates, and the host unmounts the page on navigation) does so in the middle of the call's ops:
  `sink.dispose()` empties the node and type tables, the session goes on writing the rest of the
  ops into the emptied sink, a sink method throws, and `run()`'s `catch` (`mount.ts:97-101`) passes
  the error to `onError` without looking at `unmounted`. Probed on `rows` with 3 rows: the first
  `Command` made by `Append` calls `mount.unmount()`; the container ends empty, and `onError`
  receives "The sink threw while it was given the call's ops, so its output is part-applied. Call
  reset() to write the output again." after the unmount, under `"sync"` and `"microtask"`. The
  host is told to reset a mount it has taken down. An `unmount` from `update` or from a view's
  `dispose` reports nothing.
- **Recommendation:** In `run()`, drop a flush's error when `unmounted` is set (the mount is gone,
  and the error is only the torn-down sink), and add the factory case to the unmount test. A host
  that drives `mount.session.flush()` itself and unmounts from a factory still gets the throw; say
  so in the README or leave it.
- **Fix:** `run()` in `mount.ts` drops a flush's error once `unmounted` is set. New test in
  `test/session.test.ts`, "an unmount from a factory's make during a flush reports nothing", under
  `"sync"` and `"microtask"`: the first `Command` made by `Append` unmounts; `onError` receives
  nothing and the container ends empty. Both cases fail without the fix. A host that drives
  `mount.session.flush()` itself still gets the throw, as the recommendation allows.
- **Verification:** At `3d1e4189`. With the `if (!unmounted)` taken out of `run()` (`mount.ts:102`)
  and the package rebuilt, both cases of "an unmount from a factory's make during a flush reports
  nothing" fail and every other unmount test passes; with it back, all pass. The fix drops only an
  error caught after `unmounted` is set, and a flush ends at its first throw, so an error raised
  before the unmount is never dropped. Probed in jsdom on `rows`, under `"sync"` and
  `"microtask"`: a factory that throws with no unmount still reports `nx-session-sink` once; a
  factory that throws while the host's `onError` unmounts still reports it once (the report comes
  first) and the container ends empty; an unmount with no throw reports nothing. One case is
  dropped by design: a factory that unmounts and then throws its own error in the same `make`
  reports nothing, which is the same torn-down flush. The probes are not in the repository.

## Verification 2026-12-10 13:10 (RF84 to RF87)

At `4979c627` (fix commits `87d714cf`, `eba6c4f7`, `4979c627`). Each fix was checked in the code,
the tests and the documents (README, D11, the `dom-applier` delta). No code was changed; the probe
tests and the five mutations (made to the built `dist` files and restored) are not in the
repository, and `git status` was clean afterwards.

**Run:**
- `packages/web` `pnpm test` with `CHROME=/opt/pw-browsers/chromium-1243/chrome-linux64/chrome`:
  exit 0; 48 of 48 and 6 of 6, 0 skipped.
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.
- `OPENSPEC_TELEMETRY=0 npx -y @fission-ai/openspec@1.2.0 validate add-typescript-session --strict`:
  valid.
- Mutations: no `freed` check in the two loops fails the three RF84 tests; no `writing` branch
  fails the RF85 test; no `listen` guard fails two tests; a report inside `clear()` and a
  rethrowing `reportSafely` fail the four RF86 tests.

- **Verified (4):** RF84, RF85, RF86, RF87.
- **Reopened (0).**
- **New (1):** RF88, Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF88 | Low | High | An `unmount` from a factory call (not `update`) during a flush leaves the session writing into the emptied sink; `onError` receives `nx-session-sink` after the unmount |

## New Findings Discovered During 2026-12-11 08:53 Review

Scope of this pass: part C3 (tasks 14.1 to 14.7; code commits `7c582e09` to `2b465658`, documents
`d2d6c0cd`, head `d2d6c0cd`).

**Reviewed artifacts:** `design.md` (D10, D14, *As built (part C3)*), `tasks.md` (14), `AGENTS.md`.
**Reviewed code:** `runtime/typescript/src/session/{flush,journal,session,engine,live,place,bodies,dispatch}.ts`,
`runtime/typescript/src/evaluate.ts`, the committed `dist`, `specs/value-stream/runtime/rows/main.nx--Page.deferred-fuel.*`,
`crates/nx-ir-runtime/src/value.rs` (`Depths`) for comparison.

**How it was checked.** Besides reading, counterexamples were run through both runtimes. Probe
programs were added to a scratch copy of the corpus (`specs/ir-conformance/zz-*`, compiled with
`NX_UPDATE_CORPUS=1 cargo test -p nx-api --test codegen_parity ir_corpus`), session scripts for them
were written, the Rust runtime wrote their goldens (`NX_UPDATE_CORPUS=1 cargo test -p nx-ir-runtime
--features metered --test session_scripts`, with a temporary `catch_unwind` so that a script whose
rebuild model fails under its limits is dropped rather than stopping the run), and the TypeScript
runtime replayed them with `test/session-stress.test.mjs`. All of it was removed afterwards; the
committed goldens did not change, and `git status` was clean. Scripts run:

- 792 scripts on a page of keyed rows, each with a nested component (`if item.id == sel` and
  `{item.id}`) and a second keyed list reading the state directly, plus a 40-row branch behind a
  flag: select hit and miss, relabel (deferrals made by the flush's own row writes), swap with a
  selection change (keyed moves), a remove with a selection change, reset, `undoFlush` after each
  kind, and a sweep of `maxFuel` (30 to 208) against `maxLiveNodes` (60 to 100 and none).
- 186 scripts where twenty `if sel == n` holes are deferred ahead of a branch whose keyed loop fails
  with `nx-ir-duplicate-key`, under `maxFuel` 20 to 200; then the same with the holes placed so the
  flush visits them first (below).

Every script gave Rust's batches, fuel, meter report, failures and dumps. No case was found in which
a deferred run's result differs from the run it replaces, or in which fuel or meter counts of a
successful call differ. What was found is below.

**Speed.** The engine-step claims hold. A Node script driving `Main` of `bench/jfb/app.nxir` on a
no-op sink, the 3501f5e3 `dist` against `d2d6c0cd`'s, least of 100 rounds warm, two passes each (ms):
create 1k 8.0/9.5 to 6.9/6.7, replace 12.0/11.6 to 9.5/10.6, update every 10th 3.5/3.4 to 1.8/1.5,
select 3.2/3.2 to 0.8/0.9, swap 3.4/3.3 to 1.7/1.7, remove 3.0/3.1 to 2.0/1.8, append 10.5/10.9 to
7.7/7.7, clear 7.7/7.5 to 5.7/5.2, create 10k 102/121 to 97/94. With `--no-opt --no-maglev` (30
rounds) select 12.2 to 2.3, and replace 57.5/62.6 to 50.8/59.4, so the cold-tier replace rise in
the table is noise, as the design says. No row regressed.

### ✅ Verified - RF89 A dispatch the Rust runtime refuses with `maxValueNesting` is taken: `levelsOf` counts a record of primitives as one level and does not check its fields' depth

- **Severity:** Medium
- **Confidence:** High (reproduced on both runtimes; passes at `3501f5e3`, fails at `d2d6c0cd`)
- **Evidence:** 42f11f65 added a shortcut to `levelsOf` (`runtime/typescript/src/session/dispatch.ts:235-247`):
  a record whose fields are all primitives returns `1` at once. Rust's `Depths::levels_of`
  (`crates/nx-ir-runtime/src/value.rs:648-705`), which the function's comment says it is, walks the
  record's fields at `depth + 1`, so a primitive field at depth 257 fails, and gives the record
  `2` levels. So in TypeScript the innermost flat record of a state value may sit one level deeper
  than in Rust, and a remembered value's levels are one fewer. Probe: `type Link = { v:int next?:Link }`,
  `state { head?:Link }`, and a `Command` whose handler is `<State.Update head=<Link v={1} next={head} /> />`,
  dispatched 258 times. Rust (with `maxStackBytes` and the test thread's stack raised so the stack
  limit does not fire first) refuses the 256th dispatch with `maxValueNesting`; at `d2d6c0cd` the
  replay stops with "step 255 (dispatch): the dispatch ran, expected {"code":"nx-ir-resource-limit",
  "limit":"maxValueNesting"}"; the same script passes with the `3501f5e3` `dist`. This is a failure
  that is no longer byte-identical to Rust, which D14 and *As built (part C3)* say the part keeps.
  The design lists it as a speed item ("a flat record's dispatch levels need no map",
  `design.md:2272-2273`) and says nothing of the limit.
- **Recommendation:** Keep the shortcut's speed but not its answer: return `2` for a record with at
  least one field besides `$type` (and `1` for one with none), and fail when `depth + 1 >
  MAX_VALUE_NESTING` and the record has such a field, exactly as walking its fields would. Add the
  probe as a session script (the 256-step chain, or a shorter one under a `MAX_VALUE_NESTING`
  boundary already in the corpus), so the boundary is pinned for both runtimes.
- **Fix:** The shortcut answers what the walk of the record's fields answers: one level for a
  record with no field besides `$type`, otherwise two levels after failing with `maxValueNesting`
  when `depth + 1` is past the limit; the record is still not remembered. Pinned by a committed
  script at the full depth: `session-audit` gains `Linked` (`type Link = { v:int next?:Link }`),
  and `main.nx--Linked.nesting` taps 255 times, flushes, and has the 256th and a 257th tap
  refused with `maxValueNesting`, goldens written by Rust. The script sets `maxStackBytes` to 16
  MiB, and `tests/session_scripts.rs` runs the scripts and the identity records on a thread with
  a 64 MiB stack (`on_a_deep_stack`), since Rust's dispatch of that value needs more stack than
  the default budget and a test thread give. With the old `levelsOf` the script fails at step 256
  ("the dispatch ran, expected ... maxValueNesting"); with the fix it passes.
- **Verification:** The shortcut now gives what Rust's `Depths::levels_of` gives for a record whose
  values are all scalars: one level with no field besides `$type`, otherwise two, refusing when
  `depth + 1` is past the limit (Rust walks the fields at `depth + 1`). Records holding lists or
  records still take the walk, whose inner flat records take the same shortcut. Checked against Rust
  beyond `Linked`: five probe components in a scratch copy of `session-audit`, each tapped 263 times
  with flushes, goldens written by Rust (`metered`), replayed by `test/session-scripts.test.mjs`.
  The probes: a chain whose level holds a record of one scalar (`{ p:{ a:int } next? }`, refused at
  tap 255); one whose level holds a record whose only field is an absent optional (256); a
  two-item list per level whose first item holds the previous list (`{ v kids?:TT+ }`, 128); a
  chain whose level holds a list of two flat records (254); and one whose level holds a record with
  no field (256). With `maxStackBytes` 16 MiB, TypeScript matches each script at every step.
  The 64 MiB thread does not mask a Rust/TypeScript difference. Rust's `Stack::within` measures
  from the call's base against `maxStackBytes`, so the thread's size changes no outcome under a
  budget; it only lets the 16 MiB budget exist without overflowing. The same probes under the default
  limits fail in Rust with `maxStackBytes` at tap 75 or 76 while TypeScript takes the dispatch. That
  is the documented stack difference (stage 1 D7, the `typescript-ir-runtime` delta: TypeScript
  "SHALL have no stack budget"), which raising the budget keeps out of the committed script. Every
  other script and identity record writes the same bytes on the new thread (an `NX_UPDATE_CORPUS=1`
  run changed nothing else), and `the_limit_probes_are_recorded`, which sets `PROBING`, still runs
  on its own thread. The probes were removed afterwards.

### ✅ Verified - RF90 The retry of a failed flush that owed runs is not covered: removing it passes every committed test, and a reproducer is easy to write

- **Severity:** Low
- **Confidence:** High (mutation and reproducer run)
- **Evidence:** `#updated` (`runtime/typescript/src/session/session.ts:600-619`) is what keeps a
  failure where Rust's is when deferral moved fuel to the end of the flush. With its `catch` made to
  rethrow always (so no retry), `test/session-scripts.test.mjs` still passes all 103 scripts, and so
  did the 978 probe scripts above: no committed script and none of the first probes has a flush whose
  failure changes. *As built* says so ("Known limit of the coverage", `design.md:2298-2300`), but
  explains it as needing "work that reaches a second limit" in tree order. A program failure is
  enough, and the order that matters is the order the flush visits an instance's holes (the IR
  template's hole list, `info.order`), which is not source order: with twenty `{if sel == n {...}}`
  holes inside `<i>` elements and the failing branch a direct child, the branch is visited first and
  no window exists; with the twenty holes direct children of the `div` and the branch nested in
  `<section><b><u>`, the holes are visited first. That probe (dispatch `sel=200 big=true`, the
  branch a 30-row loop and then `for i in 0..3 key (i - i)`): Rust fails the flush with `maxFuel`
  for `maxFuel` 46 to 114 and with `nx-ir-duplicate-key` from 115; TypeScript's first attempt meets
  the duplicate key at fuel 95 with 20 runs owed. With the retry the 31 scripts (`maxFuel` 90 to 120,
  with a reset and two `undoFlush` steps) pass; without it the scripts for 95 to 114 fail ("found
  nx-ir-duplicate-key, expected nx-ir-resource-limit").
- **Recommendation:** Commit such a script (a program and a `maxFuel` in the window, plus one each
  side of it) so that the retry is pinned, and correct the coverage note in *As built*: the case
  needs a deferred run that the flush visits before a failure of any kind, and the visit order is
  the template's hole order.
- **Fix:** `session-audit` gains `Owed`: twenty `if sel == n` holes that are direct children of
  the `div`, and under `<section><b><u>` a branch with a 30-row loop and a loop whose rows share
  a key. Rust fails its flush with `maxFuel` up to 116 and with `nx-ir-duplicate-key` from 117.
  Committed: `main.nx--Owed` (no limit) and `Owed.fuel-96`, `fuel-97`, `fuel-116` and `fuel-117`,
  one each side of both edges of the window, each with a second flush, a reset and a flush after
  the failure. With the `catch` of `#updated` made to rethrow always, the scripts for 97 to 116
  of a sweep of 30 to 130 fail (the first attempt gives the repeated key where Rust gives
  `maxFuel`), so `fuel-97` and `fuel-116` fail; with the retry all pass. *As built (part C3)* now
  says what the case needs (a deferred run visited before a failure of any kind, in the
  template's hole order) and names the scripts.
- **Verification:** Mutation run on the committed files: with the `catch` of `#updated` in
  `src/session/session.ts` made to rethrow always and the package rebuilt, `test/session-scripts.test.mjs`
  fails `session-audit/main.nx--Owed.fuel-97` and `Owed.fuel-116` at step 1 ("found
  nx-ir-duplicate-key, expected nx-ir-resource-limit"); `Owed`, `fuel-96` and `fuel-117` pass, as
  the edges say. Restored, all pass. The *As built (part C3)* note says what the case needs.

### ✅ Verified - RF91 The `charged` journal record keeps the live deferred set, so a session copy made by `$session.clone` can owe the other session's runs after an `undoFlush`

- **Severity:** Low
- **Confidence:** High (reproduced; affects the metered test copy only)
- **Evidence:** `takeDeferred` (`runtime/typescript/src/session/journal.ts:504-514`) journals
  `{ k: "charged", old }` with the set object itself, and undoing it makes that object the live
  `#deferred` again (`journal.ts:686-688`), which later `defer` calls then add to. The copy that
  `Journaled.internals.clone` makes shares the records shallowly (`journal.ts:815-816`; only
  `release` records are copied), so two copies share that set. Probe on the keyed-rows page with
  `keepUndo`: create and flush, a selection miss and flush, `clone`; the original then undoes and
  relabels and flushes (its writes go into the shared set); the clone undoes, and its dump holds 12
  deferred runs that a session brought to the same point by itself does not hold. Its next selection
  flush spends 32 fuel against the reference's 20. `$session.clone` stands for Rust's `Clone` in the
  package's tests, so a test built on it can see counts no session has.
- **Recommendation:** Journal a copy (`{ k: "charged", old: new Set(old) }`), or copy `charged`
  records in `clone` as `release` records are; add the clone-and-undo case to the clone test of
  `session-api.test.mjs`.
- **Fix:** Undoing a `charged` record makes a copy of its set the live one, so the record's set
  is never written again and no two sessions share a live set; the record's type is now a
  `ReadonlySet`. The copy is made at the undo and not in `takeDeferred`, which every flush that
  owed a run calls. `session-api.test.mjs` gains "a copy of a session owes no run of the
  session's after each undoes a flush (RF91)" on the `rows` page: it fails without the fix (the
  copy's dump holds a run the session's later flush owed) and passes with it.
- **Verification:** With the undo reverted to install `record.old` itself, the new test fails
  ("the copy: the session against the one at the flush before"); with the fix it passes.
  `takeDeferred` leaves the journaled set out of the tables (`#deferred = new Set()`), and the
  journal undo is the only other path that installs a set (`defer`, `#undefer` and the
  `deferred`/`undeferred` undo all write the live set). `internals.clone` copies `#deferred`. So no
  path shares a live deferred set. Two sibling records install a journaled object in the same way:
  `checked` (the noted strings) and `reset` (the string, type, template and token tables). Those are
  RF93.

### ✅ Verified - RF92 Task 14's notes break the file's line length, and two small duplications came with the reader lists

- **Severity:** Low
- **Confidence:** High
- **Evidence:** The `*(...)*` notes put in front of tasks 14.1, 14.3, 14.4 and 14.5 make
  `tasks.md:297`, `306`, `310` and `312` 146 to 162 characters; the rest of the file keeps to 120
  (one line before part C3 does not). `markWatchers` (`journal.ts:613`) counts a `Refs` with its
  own `Array.isArray` test where `refsCount` (`live.ts`) exists for it, and `MarkedTree.watchersOf`
  spells the `Refs` type out again.
- **Recommendation:** Rewrap the four task lines; use `refsCount` and the `Refs` type in
  `journal.ts`.
- **Fix:** The four task lines, and the one before part C3 (`tasks.md:252`), are rewrapped: no
  line of `tasks.md` is over 120 characters. `Refs`, `refsCount` and `refsSorted` moved from
  `live.ts` to `journal.ts`, beside `CompRef`, because `live.ts` imports `journal.ts` and not the
  other way; `markWatchers` uses the two functions and `MarkedTree.watchersOf` the type.
- **Verification:** No line of `tasks.md` is over 120 characters. `Refs`, `refsCount` and
  `refsSorted` are defined once in `journal.ts`; `live.ts` and `flush.ts` import them,
  `markWatchers` uses both functions, and `MarkedTree.watchersOf` returns `Refs | undefined`. The new
  prose in `design.md`, the corpus README and `session-audit/main.nx` keeps the line lengths.

## New Findings Discovered During 2026-12-11 09:39 Verification

### ✅ Verified - RF93 The `checked` and `reset` journal records install their objects on undo too, so a copy made by `$session.clone` shares them with the session

- **Severity:** Low
- **Confidence:** High (both reproduced; metered test copy only)
- **Evidence:** RF91's fix copies the set a `charged` record installs. Two other records do the
  same thing with a live object. `freeStrings` journals `{ k: "checked", noted }` with the
  `#noted` array, and undoing the record makes it the live one again (`journal.ts`,
  `this.#noted = record.noted`). The array is then pushed to (`#note`) and popped (the `noted`
  undo). `reset()` journals the old `#strings`, `#types`, `#typeKeys`, `#templates`, `#noted` and
  `#tokens`, and undoing it installs each of them (`journal.ts`, the `reset` case). `internals.clone`
  copies the records shallowly, so a session and its copy hold the same objects. Probes in
  `session-api.test.mjs`, on the `rows` page with `keepUndo`:
  - `checked`: Update, flush; `before = clone`. Update, flush; `copy = clone`. Then
    `session.undoFlush()`, Clear and flush on the session, and `copy.undoFlush()`. The copy's dump
    holds four noted strings ("large blue chair !!!", ...), while `before`'s holds none, so
    `assertUndone(copy, before)` fails. The copy's next flush still matches here, because a noted
    string whose count is not 0 is skipped.
  - `reset`: Update, flush; `before = clone`. `session.reset()`; `copy = clone`. Both undo. The
    session dispatches Update and flushes, which adds strings to the shared string table. The
    copy's dump then changes (`assertUndone` fails), and its next Update flush differs in bytes from
    `before`'s: it sends no string definitions, because the session already gave the strings ids
    in the shared table.
- **Recommendation:** Copy what the undo installs, as RF91 does: `[...record.noted]` for `checked`,
  and new maps and arrays for the `reset` record's tables. Alternatively, copy these records in
  `internals.clone`, as `release` records are. Add the reset case, and the checked case with
  `assertUndone`, beside the RF91 test.
- **Fix:** The test copy now copies every journal record whose undo installs or changes an object
  of the tables: `internals.clone` maps its records through `copiedRecord` (`journal.ts`), which
  gives `release` its own `held` (as before), `checked` its own `noted` list and `reset` its own
  string, type, template, noted and token tables. The guarded bundle stays without it (the RF54
  bundle mark now names the new code). Two tests beside RF91's, one per record, fail without the
  fix and pass with it.
- **Verification:** `copiedRecord` covers every record whose undo installs or changes a live
  object. Of the 19 kinds, `release` (its `Held`, whose `token` `sent` and `reset` undos set),
  `checked` (the `noted` list) and `reset` (the string, type, template, noted and token tables, the
  type keys) install one and are copied. `charged` installs a set too, but its undo copies it
  (RF91). The others install a number, a `SentString` (replaced whole, never changed), or delete
  or add keys in tables the copy has of its own. The guarded `session/index.js` holds none of the
  copy code (no `case"release":return{`, `case"checked":return{`, `noted:[...` or
  `typeKeys:[...`), and the metered bundle holds all of it, so the RF54 mark tests something. With
  `clone` put back to copy only `release`, both new tests fail. Without the `checked` case only the
  noted-strings test fails. Without the `reset` case the reset test fails, and so does
  "startSession checks its options, and a disposed session refuses every call".

## Verification 2026-12-11 09:39 (RF89 to RF92)

At `1ed410ac`. Each fix was checked in the code, the tests and the documents. The probes (scratch
components and scripts in `session-audit`, test cases in `session-api.test.mjs`) and the
mutations (to `session.ts` and `journal.ts`, rebuilt) are not in the repository. The goldens
check: with `Owed` taken out of `session-audit` and the corpus, producer and render-once goldens
written again by Rust, `main.nx--dropped.nxcs` and `render-once/session-audit.json` came back to
the parent's bytes. Everything else that differed was the module fingerprint. So every
regenerated `session-audit` golden changed only for `Linked` and `Owed`. `git status` was clean
afterwards.

**Run:**
- `cargo test -p nx-ir-runtime --test session_scripts`: 5 passed; with `--features metered`:
  5 passed.
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.
- `packages/web` `pnpm test`: exit 0; 50 of 50, and 4 of 6 with the 2 browser tests skipped (no `CHROME`).
- `openspec validate add-typescript-session --strict`: valid.

- **Verified (4):** RF89, RF90, RF91, RF92.
- **Reopened (0).**
- **New (1):** RF93, Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF93 | Low | High | Undoing a `checked` or `reset` journal record installs the recorded array or tables, which a `$session.clone` copy shares; after both undo, one's writes show in the other's dump and, for `reset`, in its batch |

## Questions (part C3)

- Is a value nesting boundary in the corpus (RF89) wanted as a committed script at depth 256, or is
  a shorter probe with a lowered limit preferred? There is no session option for
  `MAX_VALUE_NESTING`, so a script needs the full chain.

## Summary (part C3)

The deferral holds up. Over about 1,000 Rust-recorded scripts built to break it (keyed moves with a
selection change, removals, nested components fed by the flush's own writes, reset, undo after each
kind, and sweeps of fuel against live nodes), batches, fuel, meter counts, failures and dumps were
Rust's, and `runsToSame` never deferred a run whose result differs. The retry after a failed flush
is needed and works, but nothing committed exercises it (RF90). The one parity break of the part is
not in the deferral: the flat-record shortcut in `levelsOf` lets a dispatch past `maxValueNesting`
that Rust refuses (RF89). RF91 is in the metered test copy only, RF92 is housekeeping. The speedups
reproduce in Node engine steps, and no row regressed.

## Verification 2026-12-11 09:49 (RF93)

At `7c8c1870`. The fix was checked in the code, the tests and the bundles. The mutations (to
`journal.ts`, rebuilt) are not in the repository, and `git status` was clean afterwards. The RF93
fix note had been put after the part C3 summary; it now sits under RF93.

**Run:**
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.

- **Verified (1):** RF93.
- **Reopened (0).**
- **New (0).**

## New Findings Discovered During 2026-12-11 20:11 Review

Scope of this pass, at `3d1e4189`: commit `a3f424cf` (the `rows` and `rows-function` function root
renamed from `page` to `fourRows`, and the test `no_spec_paths_differ_only_by_case`); RF88's fix
(`0b8de718`), verified above; and the documents written after the last review: `design.md`
*As built (gate run, task 13.2)*, *D14. Part C3*, *As built (gate re-run after part C3, task
14.8)* and open question 16's decision, and `tasks.md` 13.2 and 14.8, checked against
`packages/web/bench/jfb/results/2026-12-11.json` and `2026-12-11-2.json`.

**What held.** The rename: no reference to the old root is left in the two programs, their
goldens, the tests, the benches, the TypeScript tests or the documents (the `page` roots that
remain belong to `session-updates`, `realized-items` and `hot-reload`). With `NX_UPDATE_CORPUS=1`
the corpus, session-script, model and value-stream goldens were written again by Rust and `git
status` stayed clean, so the regenerated goldens are what the code writes. `git ls-files | sort -f
| uniq -di` over the whole repository, and the same over every directory prefix, print nothing.
The documents: every figure in the two tables (totals, script ms, both ratio columns, heap), the
gate values (1.28, 1.05; 1.09, 0.92), the rows that miss gate 3 (six, then five), the `sdk-wasm`
ratios (1.40, 0.99), D14's script pairs, the engine-only figures (7.9 and 6.0 ms against 4.8 and
the 2.4 target) and the commits (`0b8de718`, `765e9297`) match the JSON. Question 16's "five rows
at 1.11 to 1.26x" and "6.53 MB against 4.65" match, and nothing contradicts *As built (part C3)*
except as RF96 and RF97 say.

### ✅ Verified - RF94 The re-run's `remove a row` slowdown is described as run-to-run noise, and the JSON says it is not

- **Severity:** Medium
- **Confidence:** High (from the two results files)
- **Evidence:** *As built (gate re-run after part C3, task 14.8)* says remove "went from 0.94 to
  1.15x, within its run-to-run range (11.8 to 17.0 ms)". 11.8 and 17.0 are the least and greatest
  of the 75 iterations (`apps.nx-sink.rows["06_remove-one-1k"].min` and `.max`), not a range of
  runs. The five run medians of the re-run are 16.23 to 16.45 ms; those of the 13.2 run are 13.91
  to 15.60. They do not overlap, and React's moved the other way (14.9 to 14.2). The script time
  does not explain it either: `DomSink`'s script in this row fell from 5.7 to 3.0 ms while its
  total rose from 14.0 to 16.4, and the TypeScript byte path rose the same way (14.1 to 16.7 ms)
  while `sdk-wasm` did not (16.7 to 16.1). So a row that passed gate 3 before part C3 misses it
  after, on both TypeScript columns, with less script, and the paragraph's next sentence ("The
  remaining gaps are script time in the engine") does not cover it. The owner accepted the misses
  on this text (question 16).
- **Recommendation:** Correct the sentence: give the run medians, and say the row is slower by
  about 2.4 ms in total with about 2.7 ms less script, cause not known. Then find the cause before
  the follow-ups are planned: a trace of the row at the 2x slowdown, 765e9297 against 0b8de718
  (a frame boundary crossed by work that moved out of the measured script, such as a later
  microtask or a longer layout, is the first thing to rule out). Tell the owner, since the
  acceptance read it as noise.
- **Fix:** *As built (gate re-run after part C3, task 14.8)* now gives the run medians and a
  paragraph on the cause. Measured in the development container, 0b8de718 against the head, each
  in its own tree: `DomSink` 65.4 to 53.8 ms (script 21.1 to 10.4) with style, layout, pre-paint
  and paint the same in both builds, no idle time and no timer, microtask, call or collection
  between the click and the commit, so the engine and the sink moved nothing out of the script.
  The slowdown does not reproduce where the frame does not wait. Where it does wait (rows past the
  100th hidden, no slowdown) the total follows the frame's slot: on React's page 2 ms of added
  script took the row from 11.9 to 10.0 ms, and the Mac's iterations are in groups 4 to 6 ms apart
  in every column. So the cause is the measure (click to commit against the frame tick), and
  nothing was changed in the engine or the sink. Not shown: a trace from the Mac, so which slot
  the 13.2 run's TypeScript columns met is inferred. For that the harness now writes each row's
  `parts` (style, layout, pre-paint, paint, collections, idle) and keeps traces with `--traces
  <dir>`. Question 16 says the acceptance read the row as noise and points to the section.
- **Verification:** Reopened, for the confidence of the conclusion only. What holds: the run
  medians, the script figures and "total less script is 13.3 to 14.2 ms in every column of both
  runs but two (8.3 and 8.6)" match the two JSON files, and that last fact is good evidence that
  the 13.2 run's TypeScript columns were the outliers, not the re-run's. The harness change is
  right (below). What does not hold is the certainty:
  - No setup showed the head slower than 0b8de718. In the container's normal run the head is
    faster (65.4 to 53.8 ms), and in the artificial one (rows past the 100th hidden, no slowdown)
    also faster (14.6 to 11.6) and faster than React, the opposite of the Mac. The artificial run
    shows that the total can fall as script rises; it does not show that this is what happened
    on the Mac.
  - "Every column of the 13.2 run is in groups about 4 to 6 ms apart" is true of the byte path
    (13.3 to 16.9, then 11 at 18.6 to 20.6) and `sdk-wasm` (10 at 11.6 to 13.6, most at 16 to 17,
    7 at 18.7 to 19.4). React's iterations (13.7 to 17.6, with 3 below and 3 above) and Solid's
    are a continuous spread with tails, and `DomSink`'s are 13.6 to 16.5 with 4 at 17.7 to 21.1.
  - So the design text's "So the cause is in the measure ..., not in the engine or the sink",
    "no change to them would bring the 0.94 back except running longer" and "The 1.15x is
    therefore a figure of this harness on this machine at this script time" state a hypothesis as
    a finding, and question 16 says the section "now gives the cause".
  Still to do: say that frame-slot timing is the likely explanation, consistent with the Mac's
  medians and with the container's artificial setup but not reproduced (no setup made the head
  slower) and to be confirmed by a Mac run with `parts`; narrow the groups sentence to the
  columns where it holds; drop "except running longer"; and in question 16 write "a likely
  cause". The rest of the paragraph can stay.
  The harness: `parts` and `idle` are computed from the trace after `stopTracing`, and the
  traces are written after it, outside the measured window, so the timings are as before (the
  total and script code is unchanged). A run of `--apps react,nx-sink --rows 06_remove-one-1k
  --iterations 3 --traces /tmp/tr` wrote six traces named `<app>-<row>-<n>.json` and `parts` per
  row (`DomSink` style 6.2, layout 10.7, pre-paint 17.9, paint 8.0, gc 1.2, idle 0.01 ms). Each
  part is the median over iterations taken separately, which the comment says. No test covers
  `parts` or `--traces` (`harness.test.mjs` checks neither); acceptable for a diagnostic. The
  README's new sentence leaves one line of 142 characters (the file has others).
- **Verification (2026-12-11, at `c2280c7b`):** The section now says "the likely cause, not
  reproduced on the Mac, ... to be confirmed on the Mac with `parts`", "If that reading holds, the
  1.15x is a figure of this harness ...", and "except running longer" is gone; question 16 says
  "a likely cause (RF94), not yet confirmed on the Mac". The groups sentence is narrowed to the
  byte path and `sdk-wasm`, and its counts match `2026-12-11.json` (rounded ms): `DomSink` 4 of
  75 at 18 to 21, the byte path 11 at 19 to 21, `sdk-wasm` 9 at 12 to 13 and 7 at 19, React 3 at
  11 to 12 and 4 at 18 to 20; in `2026-12-11-2.json` `DomSink` has one at 11.8 and the byte path
  one at 12.6. Total less script is 13.3 to 14.2 ms in eight columns and 8.3 and 8.6 in the two
  TypeScript columns of the 13.2 run. The README line is wrapped. Left over, as RF100: the
  edited lines were not rewrapped, and task 14.8 still says "is explained there".

### ✅ Verified - RF95 `no_spec_paths_differ_only_by_case` does not see directories that differ only by case, and cannot fail where the clash matters

- **Severity:** Low
- **Confidence:** High (read from the test; not run on a case-insensitive volume)
- **Evidence:** `lowered_paths` (`crates/nx-ir-runtime/tests/session_scripts.rs`, at the end)
  records files only, by their whole lowered relative path. Two directories that differ only by
  case clash only if they hold a file of the same name: `runtime/Rows/a.json` beside
  `runtime/rows/b.json` passes, and a macOS or Windows checkout still merges or refuses them.
  Directory names under `specs/` come from program names, as file names come from root names.
  The test also reads the disk, so on macOS and Windows (both in `build.yml`'s matrix) it can only
  pass: the file system has already kept one of the two. It works on the Linux job alone, which is
  enough to stop a merge but tells a macOS developer nothing. Two smaller points: `to_lowercase`
  is not the folding APFS and NTFS use (they also differ on Unicode normalization), which no ASCII
  name reaches; and the test covers `specs/` while living in `nx-ir-runtime`'s session-script
  tests, so the rest of the repository has no such check (it is clean today). The hazard the
  commit fixed is still one edit away: `session-updates`, `realized-items` and `hot-reload` each
  have a function `page`, and `hot-reload` has a component `Page` with scripts, so adding any of
  them to `FUNCTION_ROOTS` writes the pair again; on Linux the test then fails, as intended.
- **Recommendation:** Compare every path component, directories included (collect each
  directory's entries and fail when two lowered names match). To cover macOS and Windows and the
  whole repository, check `git ls-files` rather than the disk, in the test or as one CI step
  (`git ls-files | sort -f | uniq -di` plus the directory prefixes). Optionally make the script
  writer refuse a root whose name matches another root of the module but for case, so the error
  names the cause.
- **Fix:** The test takes the paths git tracks in the whole repository (`git ls-files -z`), so
  it can fail on macOS and Windows, and walks `specs/` only where git is not available.
  `case_clashes` records every directory prefix as well as every file, so `runtime/Rows/a.json`
  beside `runtime/rows/b.json` is named; `case_clashes_cover_files_and_directories` tests it.
  Not done: the Unicode folding of APFS and NTFS (no name reaches it) and a check in the script
  writer.
- **Verification:** `cargo test -p nx-ir-runtime --test session_scripts`: 6 passed. With
  `specs/ir-conformance/zzTest/a.txt` and `specs/ir-conformance/ZZtest/b.txt` staged, the test
  fails naming `["specs/ir-conformance/ZZtest", "specs/ir-conformance/zzTest"]`; with
  `GIT_DIR=/nonexistent` (git fails, so the disk walk) it fails on the same pair under `specs/`,
  and passes once they are removed. `case_clashes` records every prefix, so directories are
  covered at every depth, and the new unit test pins files, directories with no common file and
  nested pairs. One gap, RF99: in the git mode the two files left untracked pass.

### ✅ Verified - RF96 `design.md` has two decisions named D14

- **Severity:** Low
- **Confidence:** High
- **Evidence:** `### D14. Conformance and stress` (`design.md:1000`) and `### D14. Part C3: the
  speed work the gate run asked for` (`design.md:2185`). D15 is taken too (`design.md:1065`).
  "D14" is then cited for both: tasks 1.7, 1.8 and 8.1 and `design.md:525`, `1375`, `1422` and
  `2447` mean conformance; the heading of tasks section 14, task 14.8, `design.md:2266`, `2398`
  and question 16 mean part C3. "D14's stop rule" and "the selector-like variant of D14" resolve
  to the wrong section for a reader who takes the first heading.
- **Recommendation:** Rename the part C3 decision D16 and update its references (tasks section 14
  and 14.8, *As built (part C3)* item 3, *As built (gate re-run)* and question 16).
- **Fix:** The part C3 decision is D16, and so are its citations: tasks section 14 and 14.8,
  *As built (part C3)* item 3, *As built (gate re-run)* and question 16. The conformance D14 and
  its citations are as they were.

### ✅ Verified - RF97 Question 16's follow-ups do not match *As built (part C3)* or D10's *Later*

- **Severity:** Low
- **Confidence:** High
- **Evidence:** Question 16 names three follow-ups: "a lean session in which stateless components
  keep no instance, D10's packed live tree, and compiled handler bodies (stage 5)".
  - The lean session appears nowhere else in the change: not in *As built (part C3)*'s "Not
    done" list, not in D10's *Later*, not in `specs/future.md`. Nothing says what it is expected
    to gain or which gate it is for.
  - *As built (part C3)* says of update every 10th that "Stage-2 compilation of handler bodies
    would address it and is outside this change" (`design.md:2367`). This change is stage 2
    (`proposal.md:10`), and the proposal and question 16 put generated bodies in stage 5.
  - *As built (part C3)* says memory needs both less code in the page and the packed tree; the
    follow-ups name only the tree, and *As built (gate re-run)* likewise ("names a packed live
    tree ... as the fix"). About 1.3 MB of the 1.9 MB gap is compiled code by part C3's own
    profile, so the tree alone does not meet gate 4.
- **Recommendation:** Add the lean session to D10's *Later* (what it removes, the expected gain,
  the gate), write "compiled handler bodies (stage 5)" in *As built (part C3)* too, and say in
  the gate re-run paragraph and question 16 that gate 4 needs the code size as well as the tree.
- **Fix:** D10's *Later* has the lean session (what it removes, that the gain is not measured,
  gates 3 and 4, and that it is a specification change in both runtimes because fuel changes) and
  compiled handler bodies (stage 5); its typed-array item says gate 4 also needs less engine code.
  *As built (part C3)* says "Compiled handler bodies (stage 5)"; the gate re-run paragraph and
  question 16 say gate 4 needs both.
- **Verification:** Reopened for one figure. The lean session, compiled handler bodies (stage 5)
  and "gate 4 needs both" are in D10's *Later*, *As built (part C3)*, the gate re-run paragraph
  and question 16, and agree. But the new typed-array item says "about two thirds of the heap gap
  is slot records and one third is the engine's compiled code", and the lean-session item "slot
  records as two thirds of the heap gap". Part C3's own profile (*As built (part C3)*, *Heap*)
  gives about 1.3 MB of compiled code (2.09 against 0.81 MB) in a gap of about 1.9 (6.6 against
  4.7): two thirds code. The rest is the rows' extra 1.0 to 1.2 KB each, of which block slots and
  their arrays are only part, so "slot records" is not the whole of it either. The split was
  copied from *As built (part C3)*'s summary ("a gap that is one third compiled code and two
  thirds slot records", `design.md:2375`), which already contradicted the profile above it.
  Still to do: make the three places agree with the profile (about two thirds compiled code, the
  rest per-row records), or correct the profile if it is the one that is wrong.
- **Verification (2026-12-11, at `c2280c7b`):** The three places agree with the profile: D10's
  typed-array item ("about two thirds of the heap gap is the engine's compiled code and one third
  is slot records"), the lean-session item ("slot records as one third of the heap gap") and part
  C3's reading ("two thirds compiled code and one third slot records"), against *Heap*'s 1.3 MB
  of compiled code in a gap of about 1.9 MB. No other place in `design.md` gives a split ("slot
  records", "thirds", "heap gap" searched). "Slot records" still stands for all the per-row
  records of the remaining third, which is loose but not wrong in direction.

### ✅ Verified - RF98 Small inaccuracies in the two gate-run sections and their tasks

- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - *As built (gate re-run)* says "the same machine and browser as task 13.2". The CPU, cores,
    memory, Node and Chromium match, but the JSON's `machine.platform` is `darwin 27.0.0` for the
    first run and `darwin 27.2.0` for the second: the operating system changed between them, and
    React's and Solid's own totals moved by up to 6% (swap 70.5 to 66.4, create 10k 267.8 to 256.2
    and 176.7 to 167.5). The ratios stand; a comparison of absolute ms across the two runs does
    not, and the text does not say so. The harness writes `os.release()` there
    (`bench-jfb.mjs:985`), the kernel's release, which *As built (gate run)* gives as "macOS 27.0".
  - The heap row of the re-run table puts megabytes (6.59, 6.53) under the two "/ React" columns,
    whose other cells are ratios.
  - Task 13.2's note still says "the misses wait on open question 16"; the question is decided
    (not accepted, then part C3, then accepted). Task 14.8 is checked with no note of the result,
    unlike 13.2 and 14.1 to 14.7.
  - The window "2026-12-10 23:52 to 2026-12-11 01:26 ET" and the cause of the first file's
    `dirty: true` are not in the JSON and could not be checked; the results commit `5a0710c7` is
    dated 01:26 -0500.
- **Recommendation:** Say "the same machine, browser and Node, on a newer OS build" and that
  absolute ms are not comparable across the runs; leave the heap row's ratio cells empty or head
  the columns for it; update the 13.2 note and add one to 14.8 ("result in As built (gate re-run
  after part C3, task 14.8); the owner accepted the misses, question 16"). Consider recording
  the run's start and end time in the JSON.
- **Fix:** The re-run section says the same machine, browser and Node on a newer OS build, and
  that absolute ms are not comparable across the runs; the 13.2 section gives the kernel release
  as the JSON has it and says the window and the cause of `dirty` are not in the JSON. The heap
  row's ratio cells are empty and the text gives 6.59 before. Task 13.2's note is updated and 14.8
  has one. Not done: the run's start and end time in the JSON.
- **Verification:** The re-run section says the same machine, browser and Node on a newer OS
  build (`darwin 27.2.0` against `27.0.0`, as the JSON has them) and that absolute ms do not
  compare across the runs; the 13.2 section gives the kernel release and says the window and the
  `dirty` cause are not in the JSON. The heap row's ratio cells are empty and 6.59 is in the
  text. Task 13.2's note records the decision and 14.8 has a note with the result. Leaving the
  run's times out of the JSON is fine.

## Verification 2026-12-11 20:11 (RF88)

At `3d1e4189`. The mutation of `mount.ts` and the probe tests are not in the repository, and `git
status` was clean afterwards.

**Run:**
- `cargo test -p nx-ir-runtime --test session_scripts`: 5 passed; with `--features metered` and
  `NX_UPDATE_CORPUS=1`: 5 passed, no file changed.
- `NX_UPDATE_CORPUS=1` on `nx-api` `codegen_parity ir_corpus` (10 passed), `nx-ir-runtime --lib
  every_corpus_root` and `nx-value-stream --test goldens` (7 passed): no file changed.
- `cargo test -p nx-api --features metered --test codegen_parity render_once_reports`: 1 passed.
- `runtime/typescript` `pnpm test`: exit 0, no `not ok`.
- `packages/web` `pnpm test`: exit 0, no failure; 4 of 6 in the last group with the 2 browser
  tests skipped (no Chromium).
- `openspec validate`: not run (no `openspec` on this machine).

- **Verified (1):** RF88.
- **Reopened (0).**
- **New (5):** RF94 Medium; RF95, RF96, RF97, RF98 Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF94 | Medium | High | The gate re-run text calls remove's move from 0.94 to 1.15x React run-to-run noise, quoting the iteration min and max; the run medians do not overlap, and the row is slower with less script on both TypeScript columns |
| RF95 | Low | High | The case-clash test compares whole file paths only (directories that differ by case pass), reads the disk (so it can fail only on Linux) and covers `specs/` only |
| RF96 | Low | High | Two decisions are headed D14 (conformance and stress; part C3), and both are cited as D14 |
| RF97 | Low | High | Question 16's follow-ups: the lean session is recorded nowhere else, "Stage-2 compilation" against "stage 5", and gate 4 needs code size as well as the packed tree |
| RF98 | Low | High | The re-run was on a different OS build than "the same machine" says; megabytes under ratio columns; task 13.2's note is stale and 14.8 has none |

## New Findings Discovered During 2026-12-11 21:06 Verification

### ✅ Verified - RF99 The case-clash test no longer sees golden files that are not yet tracked

- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** `no_spec_paths_differ_only_by_case` takes `git ls-files -z` whenever git works,
  and that lists tracked files only. Before RF95's fix the test walked the disk, so on Linux a
  developer who added a root to `FUNCTION_ROOTS` and ran with `NX_UPDATE_CORPUS=1` saw the
  clash at once. Now it passes until the files are staged: with
  `specs/ir-conformance/zzTest/a.txt` and `specs/ir-conformance/ZZtest/b.txt` untracked the test
  passes, and it fails once they are added. CI checks the committed tree, so the merge is still
  stopped; the loss is the early, local signal at the moment the clash is written.
- **Recommendation:** Take `git ls-files -z --cached --others --exclude-standard`, which adds the
  untracked files that are not ignored; on a case-insensitive volume the untracked pair has
  already been merged, as before, and the tracked ones are still compared.
- **Fix:** `tracked_paths` takes `git ls-files -z --cached --others --exclude-standard`.
- **Verification (2026-12-11, at `c2280c7b`):** With `specs/ir-conformance/zzTest/a.txt` and
  `specs/ir-conformance/ZZtest/b.txt` untracked, `cargo test -p nx-ir-runtime --test
  session_scripts no_spec_paths` fails naming `["specs/ir-conformance/ZZtest",
  "specs/ir-conformance/zzTest"]`; with them removed the file passes (6) and `git status` is
  clean. `--exclude-standard` keeps ignored build output out of the comparison.

## Verification 2026-12-11 21:06 (RF94 to RF98)

At `5a578d19`. The planted directories were removed and `git status` was clean afterwards.

**Run:**
- `cargo test -p nx-ir-runtime --test session_scripts`: 6 passed; with a planted directory pair
  staged it fails, untracked it passes (RF99), and with `GIT_DIR=/nonexistent` (the disk walk)
  it fails on the pair and passes without it.
- `packages/web` `CHROME=/opt/pw-browsers/chromium pnpm test`: exit 0, no `not ok`, 6 of 6 in the
  last group.
- `node scripts/bench-jfb.mjs --apps react,nx-sink --rows 06_remove-one-1k --iterations 3
  --memory 1 --out /tmp/rf94.json --traces /tmp/tr`: six traces and `parts` per row.
- The remove row of `2026-12-11.json` and `2026-12-11-2.json` (run medians, per-iteration
  totals, script) read with Python against the design text.
- `openspec validate`: not run (no `openspec` on this machine).

- **Verified (3):** RF95, RF96, RF98.
- **Reopened (2):** RF94 (the cause is stated as found; it is a likely, unreproduced
  explanation), RF97 (the heap split is the wrong way round against part C3's profile).
- **New (1):** RF99 Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF99 | Low | High | The case-clash test reads tracked files only, so a clash just written by `NX_UPDATE_CORPUS=1` passes until it is staged |

## Fixes 2026-12-11 (RF94, RF97, RF99)

- **RF94:** *As built (gate re-run after part C3, task 14.8)* now calls frame-slot quantization a
  likely cause, not reproduced on the Mac, to be confirmed there with `parts`; the groups sentence
  names the byte path and `sdk-wasm` columns and calls the others' late iterations a few; "except
  running longer" is gone, and question 16 says "a likely cause". The README line RF94 added is
  wrapped at 100 characters.
- **RF97:** D10's *Later* (typed-array live tree), the lean-session bullet and the part C3
  reading now give the heap gap as about two thirds compiled code (1.3 of 1.9 MB) and one third
  slot records.
- **RF99:** `tracked_paths` takes `git ls-files -z --cached --others --exclude-standard`. Run:
  with `specs/ir-conformance/zzTest/a.txt` and `ZZtest/b.txt` untracked the test fails; removed,
  `cargo test -p nx-ir-runtime --test session_scripts` passes (6).

## New Findings Discovered During 2026-12-11 21:12 Verification

### 🟢 Verified - RF100 The RF94 fix left its edited lines unwrapped, and task 14.8 still says "explained"

- **Severity:** Low
- **Confidence:** High
- **Evidence:** In *As built (gate re-run after part C3, task 14.8)* the fix commit `c2280c7b`
  edited sentences in place without rewrapping: `design.md:2460` is 187 characters, `2469` is 115
  and `2475` is 107, in a file wrapped at 100, and `2465` and `2466` (not touched) keep a broken
  short line ("they finished in an earlier slot than a page with 0.3 to 3 ms of" / "script did").
  In `packages/web/README.md` the rewrap ends a line early at "DOM and WebAssembly memory, and
  beside it". `tasks.md:323` (task 14.8) still reads "Remove's slower total is explained there,
  RF94", which is the certainty RF94 took out of the design text and question 16.
- **Recommendation:** Rewrap the paragraph of the "Mac's figures" item and the closing paragraph
  of the section at 100, join the short README line, and write "a likely cause is given there"
  in task 14.8. Text only.

## Verification 2026-12-11 21:12 (RF94, RF97, RF99)

At `c2280c7b`. The planted directories were removed and `git status` was clean afterwards.

**Run:**
- `cargo test -p nx-ir-runtime --test session_scripts no_spec_paths` with an untracked directory
  pair that differs by case: fails on the pair. Without it, `cargo test -p nx-ir-runtime --test
  session_scripts`: 6 passed. `cargo fmt -p nx-ir-runtime --check`: clean.
- The remove row of `2026-12-11.json` and `2026-12-11-2.json` (per-iteration totals, medians,
  script) read with Python against the groups sentence.
- `git show c2280c7b` read whole; added lines over 120 characters: one (`design.md:2460`).
- `openspec validate`: not run (no `openspec` on this machine).

- **Verified (3):** RF94, RF97, RF99.
- **Reopened (0).**
- **New (1):** RF100 Low.

| ID | Severity | Confidence | Summary |
| --- | --- | --- | --- |
| RF100 | Low | High | Lines edited for RF94 are not rewrapped (one of 187 characters), and task 14.8 still says remove's slower total "is explained" |

## Fixes 2026-12-11 (RF100)

- **RF100:** The two RF94 paragraphs of *As built (gate re-run after part C3, task 14.8)* and the
  README paragraph on `parts` are rewrapped at 100 characters; task 14.8 now says remove's slower
  total "has a likely cause there, not yet confirmed".

## Verification 2026-12-11 (RF100)

At `8316b992`: no added line in design.md, tasks.md or the README is over 100 characters, and
task 14.8 says "a likely cause". Text-only, checked mechanically.

- **Verified (1):** RF100.
