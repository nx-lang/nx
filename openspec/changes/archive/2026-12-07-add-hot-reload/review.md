# Review: add-hot-reload

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/reactive-runtime/spec.md`,
`specs/sdk-wasm/spec.md`, `specs/fiddle-nx-rust-language/spec.md`, against the main specs of the same names.  
**Reviewed code:** `crates/nx-ir-runtime/src/session/` (`mod.rs`, `live.rs`, `flush.rs`, `engine.rs`, `tables.rs`,
`identity.rs`, `place.rs`, `items.rs`, `dispatch.rs`, `rollback.rs`, `meter.rs`), `module.rs`, `normalize.rs`,
`value.rs`, `kept.rs`, `environment.rs`; `crates/nx-api/src/session.rs`; `crates/nx-ffi/src/lib.rs`;
`bindings/wasm/native/src/lib.rs`, `bindings/wasm/src/{abi,host}.ts`; `bindings/dotnet`; the session script runner and
the rebuild model (`crates/nx-ir-runtime/tests/`); the golden replay tests of `packages/value-stream`, `packages/web`
and `crates/nx-value-stream`.  
**Kind of review:** the plan only. Nothing is implemented, so every finding is about the proposal, the design, the
tasks or the spec deltas. `openspec validate add-hot-reload --strict` passes, every requirement's first line holds
`SHALL`, and every MODIFIED requirement keeps the scenarios the main spec has.

The owner's decisions (reload per component as in React Fast Refresh, subtree resets, reset all, the report, wrapping
keeps state, a one-level `undo_flush` on #99's journal, a failed reload changes nothing) are not questioned here. The
findings are about where the plan does not yet specify them so that they can be built and checked.

**What holds against the code.** `undo_flush` as designed restores the right things. The old `flushed` snapshot
brings back the tree, cells, records, kept results, the revision counter, the batch `sequence`, the node runs and the
realized items with their free ids, since all of them are in `Live` (`live.rs:1-14`). The journal undone to `0`
brings back strings and counts, types, templates, tokens, held handlers and the free and released handle lists: every
one of those writes is a `Record` (`tables.rs:241-282`), `Record::Freed` included, so a handle whose reuse waited for
the batch is taken off the free list again. Marks are journaled and empty at both ends. A `Record::Reset` undone after
later sends is safe, because the `Sent` records after it are undone first (`tables.rs:783-872`). Guards and the item
guard only undo to positions at or above `settled` (`tables.rs:978`, `items.rs:1010-1027`), and `settle` runs with no
guard open (`mod.rs:858`, `mod.rs:902`). `fail_flush` undoing to `settled` leaves the slot's segment alone. A reload
that builds aside as `rebuilt` does (`mod.rs:734-790`) touches no field of the session before the swap. State values
are data (`place.rs:2341-2369` forces every fragment), and root arguments and environment values are held in host
form, so both can be given to another program.

## Findings

### ✅ Verified - RF1 The state declaration check does not cover every type a kept value can have
- **Severity:** High
- **Evidence:**
  - Design decision 4 and the requirement "A reload keeps a component's state when its state declaration is
    unchanged" keep a value when the field's declared type "resolves to the same qualified names and every
    declaration it names is unchanged in turn". A kept state skips the new program's normalization (`place.rs:2374-2382`
    replaces the initialized state whole), so this check is the only thing between an old value and a new type.
  - A field typed by an abstract record holds values of records that extend it: `normalize_nominal` accepts "a
    derived record, which is acceptable wherever its base is and is normalized against its own schema"
    (`normalize.rs:358-370`, `resolve_subtype` at `normalize.rs:507`), and the reference says an abstract record "is
    an open set: any module may declare another record that extends it" (`reference/syntax/types.md:490`). The
    declaration of `Entity` does not name `User`. When `User` gains a field, a state field `current: Entity` that
    holds a `User` passes the check and keeps a value the new program's `User` does not describe.
  - A field typed `object` (`Type::Primitive`, `docs/nx-ir-format.md:93`) names no declaration at all and can hold
    any record or union case.
  - The image holds a type alias as a name only (`docs/nx-ir-format.md:270`, `DeclarationKind::TypeAlias` at
    `module.rs:346` and `module.rs:1387`), while a nominal type entry may name "a record, union or type alias"
    (`docs/nx-ir-format.md:94`). So "every alias it names compared by structure" has nothing to compare at run time:
    either the compiler has replaced the alias already, and the clause is empty, or `type Count = int` changed to
    `string` is invisible to the check. The plan does not say which.
- **Recommendation:** Keep the declaration rule as the owner chose it, and close it over what a value can be: the
  comparison follows `bases` downward as well (every record or union case that extends an abstract record the type
  names, in any linked module), and a field whose type reaches `object` keeps its value only when the value's own
  `$type` declarations are unchanged. A cheaper equivalent to consider: after the declaration check passes, also walk
  the kept value and compare the declaration of each record and case in it across the two programs. For aliases,
  state in design decision 4 how an alias reaches the image, and add a corpus twin that changes only an alias's
  target. Add tests to task 2.5 for a derived record that gains a field and for an `object` field.
- **Fix:** Decision 4 and the requirement now check in two parts. Statically, by structure over image type entries, every reachable named record and union, including every record or case extending an abstract record the type reaches, in any linked module. At reload, by value: each kept value is normalized against the new declared type and the declaration of every record and case it holds is compared, which covers `object` fields; any failure resets the component. Aliases need no rule: the compiler resolves them in field types before emitting (`build_type_ref_resolving_aliases`, `builder.rs:3757-3768`). Scenarios and tests (task 2.7) added for an alias retarget, a derived record gaining a field and an `object` field; tasks 2.2 and 2.3 split the two checks.
- **Verification:** Decision 4, the requirement and tasks 2.2 and 2.3 now check in two parts, and both can be built:
  the static part follows `bases` to every record or case that extends an abstract record the type reaches
  (`Shape::bases`, `module.rs`), and the value check covers `object` fields by the `$type` of what the value holds.
  The alias claim is true: `build_type_ref_resolving_aliases` (`nx-codegen/src/builder.rs:3757-3768`) resolves an
  alias in a field type before the type is emitted. Three scenarios and tests (2.7) cover the cases.

### ✅ Verified - RF2 The rebuild model the plan describes does not exist, and the one that exists cannot check the carry rule
- **Severity:** High
- **Evidence:**
  - Design decision 10, task 3.2 and the requirement "The rebuild model follows reloads and undone flushes" describe
    a model with its own history: "it maps its state map through reload paths with decision 4's rule ... swaps its
    program", and for an undo "goes back to the state map, source cells and realized items it held after the build
    before the last one".
  - The model is `Session::rebuilt` (`mod.rs:734-790`), called on the session under test at each check
    (`tests/common/model.rs:65-74`, `tests/session_scripts.rs`, `tests/session_stress.rs:116`). It takes its seeds
    from that session's own `now.live.states()` and its own program. It holds nothing between steps.
  - So after a `reload` step the model is built from the state the reload already carried. It checks that the reload
    batch agrees with the session's state. It cannot tell a reload that kept the wrong state, or reset too much, from
    a correct one. Only the hand-written tests of task 2.5 and the goldens pin the rule.
  - For `undoFlush` the existing check is in fact enough for the output (the runner's mirror never applied the undone
    batch, and it must read the model's value), but not for "the session holds what it held before": that needs the
    clone comparison of task 1.5.
  - No task adds `reload` or `undo_flush` to `tests/session_stress.rs`, the randomized run that exercises the model
    (it draws `flush` and `reset` at `session_stress.rs:232-257`).
- **Recommendation:** Reword the requirement, decision 10 and task 3.2 to what can be built: after a `reload` or an
  `undoFlush` step the session is checked against `rebuilt()` as after any step. Then add oracles that do check the
  rule, both cheap: (a) in the stress run, `reload` with the same program and no option must leave `states()` equal
  for every instance outside realized items whose state holds no handler or function, and its mirror must read what a
  `reset`'s reads; (b) in the stress run, `undo_flush` after a random flush or reset must leave `states()`, the
  tables and the marks equal to a clone taken at the earlier flush, and the old mirror must pass `check`. Say in the
  design that the per-component rule itself is pinned by the tests of 2.5 and the goldens' reports, not by the model.
- **Fix:** The rebuild-model requirement is replaced by "Reloads and undone flushes are checked against the rebuild model and stress oracles": after a `reload` or `undoFlush` step the session is checked against `rebuilt()` as after any step, and the rule itself is pinned by the per-case tests and the goldens' reports. The stress run draws both, with oracles (a) a same-program reload keeps `states()` outside realized items for handler- and function-free states, with an empty report and a batch that reads as a reset's, and (b) `undo_flush` leaves `states()`, tables and marks equal to a clone at the earlier flush, and the old mirror passes `check`. Decision 10 and tasks 3.1 and 3.4.
- **Verification:** The requirement is replaced by one that says what `rebuilt()` can and cannot check, decision 10
  and task 3.1 agree, and task 3.4 adds both draws to `session_stress.rs`. Oracle (b) is sound. Oracle (a) as worded
  does not hold in three cases the stress run will draw; that is new finding RF13.

### ✅ Verified - RF3 A reload with pending inputs takes its seeds from a tree those inputs have not reached
- **Severity:** Medium
- **Evidence:**
  - Design decision 2, step 2: "Take the seeds from `now` ... with the inputs not yet flushed included, since they
    are in the state cells". The cells are current, but the tree is not: an input writes cells and marks and runs no
    hole (`flush.rs:74-94`), so `now.live` still has the instances of the last flush.
  - Reload paths count instances in that tree. With `if a { <C/> } <C/>` and a pending dispatch that sets `a` to
    false, the old tree has two `C` (ordinals 0 and 1) and the new build has one (ordinal 0), which takes the state
    of the branch instance that a flush would have dropped. The instance that stays loses its state and is reported
    `unmatched`. The edit changed nothing here; only the pending input did.
  - `reset` avoids this: it "SHALL first bring the live tree up to date as `flush` does" (`mod.rs:880-883`). The
    reload requirement has no such step, and its scenario "A reload takes the inputs that were not flushed" uses a
    lone counter, where the two readings agree.
- **Recommendation:** Decide and state it. Simplest: reload first runs `engine.update` on a copy of `now` under the
  old program, as `reset` does, writes no batch for it, and takes the seeds from that copy; the copy and its table
  writes are dropped with an uncommitted guard, so the session and what `undo_flush` restores stay as they are. Say
  what happens when that update fails (the old program may hold the bug the edit fixes): either the reload fails with
  that diagnostic, or it falls back to the seeds of the tree as it stands. Add a scenario with a pending input that
  removes an instance, and a corpus script for it.
- **Fix:** Reload now first runs `engine.update` under the old program on a copy of `now`, with an uncommitted guard and no batch, and takes the seeds from that copy (decision 2, step 2; requirement text). If that update fails, the reload goes on with the seeds from `now` as it stands, since the old program may hold the bug the edit fixes. Scenario "A pending input that removes an instance" and tests in 2.7 and 2.8.
- **Verification:** Decision 2 step 2, the requirement and task 2.5 run `engine.update` under the old program on a
  copy with an uncommitted guard, which `TablesGuard::drop` undoes (`tables.rs:964-981`), and fall back to the tree as
  it stands when the update fails. The scenario "A pending input that removes an instance" and tests in 2.7 and 2.8
  cover it, a panic in the update included.

### ✅ Verified - RF4 Only the nearest key is in a reload path, so rows of nested keyed loops swap state
- **Severity:** Medium
- **Evidence:** A step holds "the key of the nearest keyed `for` row between the enclosing instance and this one" and
  an ordinal among instances "with the same key" (design decision 3, the requirement's first sentence). With an outer
  loop keyed `a1`, `a2` and an inner loop keyed `b1`, `b2` inside one component, the four instances get `(b1, 0)`,
  `(b2, 0)`, `(b1, 1)`, `(b2, 1)`. After the outer rows are reordered, `(b1, 0)` is the instance under `a2`: it takes
  the state that belonged to `a1`'s. Decision 5 promises that "rows that moved keep their state". The live tree has
  every row on the way up (`Row::key`, `live.rs:281-287`; the identity path already walks them all,
  `identity.rs:170-186`), so nothing is missing to do better.
- **Recommendation:** A step holds the keys of all keyed rows between the enclosing instance and this one, outermost
  first, and the ordinal counts instances with the same component and the same key list. Add a nested keyed case to
  task 2.5 and to the corpus twins. Use `identity::signature` and not `written` for the key text: `written` prints an
  int `1` and a float `1.0` alike and a union case without its union (`identity.rs:51-83`).
- **Fix:** A step now holds the keys of every keyed row between the enclosing instance and this one, outermost first, compared and written with `identity::signature`, and the ordinal counts the same component with the same key list (decision 3, requirement). Nested-keyed scenario, test and corpus twin added.
- **Verification:** A step holds every key between the enclosing instance and this one, outermost first, written by
  `identity::signature`, and the ordinal counts the same component with the same key list (decision 3, decision 5, the
  requirement, task 2.1). The nested scenario, a test and a corpus twin are there.

### ✅ Verified - RF5 Instances inside realized items are not kept out of the seeds, the ordinals or the report
- **Severity:** Medium
- **Evidence:** A reload releases every realized item (decision 7), and takes "each component instance's state" from
  `now` (decision 2, task 2.1 `Live::reload_states()`). The existing `Live::states` walks every slot, those under a
  realized item included (`identity.rs:264-279`, `Step::Realized` at `identity.rs:187`). An instance in a realized
  item has enclosing instances outside it, so it has a reload path like any other. As written it (a) counts in the
  ordinals of its component under that enclosing instance and can shift or take the place of an instance outside the
  item, and (b) is otherwise an "old instance that held state and that no new instance took", so every stateful row
  of a virtualized list lands in `unmatched` on every reload, which makes the fiddle's note useless.
- **Recommendation:** State that reload paths, seeds and ordinals leave out everything under a realized item, and
  that the report does not list those instances (realized items "start over" is already said once, in the docs and
  decision 7). Add a test: a templated list with stateful rows realized, a label edit, and a report with empty lists.
- **Fix:** Everything under a realized item is left out of reload paths, seeds, ordinals and the report (decision 7, both reload requirements). Scenario "Stateful realized rows are not reported" and test in 2.7; task 2.1's walk stops at realized items.
- **Verification:** Decision 7, both reload requirements and task 2.1 leave everything under a realized item out of
  the paths, seeds, ordinals and report. The scenario "Stateful realized rows are not reported" pins the empty report.

### ✅ Verified - RF6 An undone batch in `<script>.nxcs` breaks the three suites that replay the file into one mirror
- **Severity:** Medium
- **Evidence:** The script requirement keeps "the batches the session writes, end to end, in `<script>.nxcs`" and
  adds only that after an `undoFlush` step "the runner's mirror SHALL be the one it held before the undone batch".
  Three other tests read each `.nxcs` and apply every batch in order to one mirror or applier:
  `packages/value-stream/test/goldens.test.ts:93-112` (one batch per step with `batch: true`, then "a batch belongs to
  no step"), `packages/web/test/goldens.test.ts:76-92` (`DomApplier` over the whole stream) and
  `crates/nx-value-stream/tests/goldens.rs:547-565`. An undone batch followed by the next batch has the same sequence
  number twice, and a mirror that applied the first refuses the second. Neither the delta nor the tasks say whether
  the undone batch is in the file, how a step marks it, or that these suites change.
- **Recommendation:** Pick one and write it into the requirement and `specs/value-stream/README.md`: keep the undone
  batch in `.nxcs` (it is the bytes a second runtime must reproduce) and record `"undone": true` on its step, with
  the replaying suites applying it to a copy of the mirror and dropping the copy; or leave it out of `.nxcs` and pin
  it in the expected file. Add tasks for the three suites. The reload batch needs nothing: it is a reset batch and
  the same mirror takes it (`packages/value-stream/src/mirror.ts:836-864`), so "a fresh mirror" in the reload
  scenario can read "the runner's mirror".
- **Fix:** The undone batch stays in `<script>.nxcs`; the expected file marks its step `"undone": true`; the three replay suites apply it to a copy of the mirror and drop the copy (scripts requirement, new scenario, decision 10, task 3.3). The reload script scenario now uses the runner's mirror.
- **Verification:** The requirement, decision 10 and tasks 3.1 to 3.3 keep the undone batch in `.nxcs` and mark its
  step `"undone": true`, and the reload scenario uses the runner's mirror. The value-stream suite can do this as
  written (`State.clone`, `mirror.ts:118`; `HostMirror: Clone`, `mirror.rs:118`). The `packages/web` suite cannot copy
  a `DomApplier`; that is new finding RF15 (Low).

### ✅ Verified - RF7 The undo slot holds more than "one interval of memory", and nothing lets a host drop it
- **Severity:** Medium
- **Evidence:**
  - Decision 1's cost list has the pages the interval wrote and one more journal segment, and estimates "a few KiB
    per event". But `Live` is not all pages: "What a call still copies whole is the slot free list and the free item
    ids on their first write, the node id runs, and the kept-results store when the call keeps results"
    (`live.rs:11-14`). Every flush keeps results and so copies the store (`mod.rs:86-93`, `live.rs:656-661`); the
    store is plain maps over every kept variant of the session (`kept.rs:91-111`). Today the old copy dies at
    `flushed = now.clone()` (`mod.rs:860`). Moved into the slot, it lives until the next successful flush. So every
    session holds a second whole kept-results store, free list and node runs all the time, in proportion to the
    session and not to the event.
  - After a reload the slot is the whole old session: program, caches, tree and tables. It stays until the next
    successful flush, reset or reload. A flush with no input returns early (`mod.rs:825-831`) and does not replace
    it, so a page that reloads and then sits idle holds two programs.
  - Task 1.1 defines `settle` as "drains the records before `settled` and sets it to the journal's length". `start`,
    `rebuilt` and the reload's build call `settle` on a new `Journaled` (`mod.rs:388`, `mod.rs:761`), so the whole
    first build's journal, one record per table entry, would be kept as a segment that nothing can undo ("A `start`
    cannot be undone").
  - Open question 4 recommends no option, on the ground that "the cost is one interval of memory".
- **Recommendation:** Correct the cost section, and have task 1.6 measure the slot with the kept store, the free list
  and the runs counted, on a session with many kept results, not only on the large-tables case. Make `start`,
  `rebuilt` and the reload's new tables clear the journal (`settled` `0`, no records) instead of settling. Given the
  cost is per session on every host, including ones that will never call `undo_flush`, add
  `SessionOptions::keep_undo` now (default on for the fiddle's sake, or off with the player turning it on): with it
  off, `settle` clears as today, the old `flushed` is dropped, and `undo_flush` fails with `nx-session-undo`. It is
  one flag at the two places the slot is filled. At the least, give hosts a way to drop the slot after they have
  applied a reload batch.
- **Fix:** Added `SessionOptions::keep_undo`, off by default, with `keepUndo` in the C and wasm start request and the SDK's `startSession` (decision 1a, undo requirement with a "No undo by default" scenario, C ABI and SDK deltas); without it `settle` clears as today and `undo_flush` fails with `nx-session-undo`. The fiddle player turns it on (fiddle delta, task 7.1). `start`, `rebuilt` and the reload's build now clear the journal instead of settling (decision 1, task 1.1). The cost section now names the second kept-results store, free lists and node runs, and the whole old session after a reload; task 1.6 measures them on a session with many kept results. Open question 4 now asks only about an early `drop_undo`.
- **Verification:** `keep_undo` is off by default, as the owner chose, and that is consistent everywhere: proposal,
  decisions 1, 1a, 2 (step 5) and 9, the undo requirement with "No undo by default", the C ABI and SDK deltas
  (`keepUndo`), the script requirement, the fiddle delta and task 7.1, tasks 1.1 to 1.5, 2.5, 2.9, 3.1, 3.4, 4.1 to
  4.4 and 5.1. Every undo scenario starts with `keep_undo`. Without it `settle` clears and the old `flushed` is
  dropped, as the code does today. `start`, `rebuilt` and the reload's build clear the journal. The cost section now
  names the kept-results store, the free lists, the runs and the old session after a reload, and task 1.6 measures
  them. Decision 1a says the flag is read "at the two places the slot is filled"; there are three (`flush`, `reset`,
  `reload`) and `settle`, which the tasks have right.

### ✅ Verified - RF8 The C ABI version bump refuses the .NET binding, and no task updates it
- **Severity:** Medium
- **Evidence:** `bindings/dotnet/src/NxLang.Sdk/Interop/NxNativeLibrary.cs:16` has `SupportedAbiVersion = 16` and
  refuses any other value at load (`NxNativeLibrary.cs:53-56`). Task 4.2 raises `NX_FFI_ABI_VERSION` to `17`,
  regenerates `nx.h` and updates the C README. The proposal's Impact list and the tasks do not name the .NET binding.
  The spec's "no managed wrapper is required by this change" is about wrapping the new exports, and is still true.
- **Recommendation:** Add to task 4.2: set `SupportedAbiVersion` to `17` and run the .NET binding's tests. Add
  `bindings/dotnet` to the proposal's Impact.
- **Fix:** Task 4.2 sets `SupportedAbiVersion` to `17` in `NxNativeLibrary.cs` and runs the .NET tests; task 6.1 includes them; decision 9 and the proposal's Impact name `bindings/dotnet`.
- **Verification:** Task 4.2 sets `SupportedAbiVersion` to `17` and runs the .NET tests, task 6.1 includes them, and
  decision 9 and the proposal's Impact name `bindings/dotnet`.

### ✅ Verified - RF9 The report's form is not specified, though goldens, a second runtime and the fiddle depend on it
- **Severity:** Medium
- **Evidence:**
  - Every entry is "a reload path written out". No artifact says how a path is written. The expected files record
    the report, and "a second runtime SHALL reproduce ... every recorded report", so the text is a contract.
  - Task 7.2 shows `Reset: TodoList` from `changed`. With path strings the player must parse the last step out of
    each one.
  - `below` is "instances that started over only because an instance above them did". It does not say whether an
    instance with no state, or one that is new in this program, is listed; `unmatched` is limited to instances "that
    held state", `changed` and `below` are not.
  - `specs/sdk-wasm/spec.md` describes the report as "(`all`, `changed`, `below`, `unmatched`, each a list of reload
    paths)", but `all` is a flag.
  - `nx_session_reload_report` answers for "the last successful reload". After `undo_flush` undoes that reload the
    plan does not say what it answers; `Undo::Reload` (decision 2, step 5) does not list the stored report.
- **Recommendation:** Give the written form in the requirement (for example `Page/TodoList["a"]#0/Row#2`, with the
  module identity only where two modules declare the name), or better make each entry an object
  `{ "component", "module", "path" }` so hosts need no parsing. Limit `changed` and `below` to matched instances that
  held state. Fix the SDK sentence. Say that an undone reload's report is gone (the call answers as before any
  reload) or is restored with the rest.
- **Fix:** New requirement "A reload reports every instance that started over": `all` is a boolean; each entry is `{ component, module, path }`; the written path form is given (`Page#0/TodoList["a"]#0`, `module::Name` only on a name clash, keys by `identity::signature`); `changed` and `below` list only matched instances that held state; order is stated; the report is kept with the session, and an undone reload restores the previous report or none. Decision 2, the SDK sentence and the C ABI text match; the fiddle task reads `component`.
- **Verification:** The new requirement gives `all` as a boolean, entries as `{ component, module, path }`, the
  written path form, the order of each list, and what an undone reload does to the report; decision 2, the SDK
  sentence, the C ABI text and tasks 1.3, 2.4, 2.7 and 7.2 agree. One case the new definitions leave inconsistent is
  new finding RF14 (Low).

### ✅ Verified - RF10 Metered counts are named from the session's current program, which a reload and its undo change
- **Severity:** Low
- **Evidence:** `take_meter_report` names each counted site from `self.program` when the report is taken
  (`mod.rs:987-989`, `meter.rs:358-380`); a site is a module index and a declaration or node index (`Site`). Counts
  of the old program not yet taken when a reload succeeds would be named from the new program, and decision 1's
  "fuel, metered counts: unchanged" leaves the reload build's counts to be named from the old program after an undo.
  The script runner takes the report at each step (`tests/session_scripts.rs:220-225`), so the goldens are not
  affected, but the main requirement "The metered build reports deterministic counts by source site" is not in the
  delta: it lists an entry in `flushes` "for each flush" and does not say whether a reload adds one or what an undo
  does to it.
- **Recommendation:** Have `reload` and an undone reload name the pending counts with the program they were counted
  under before the swap (keep them as named lines), state that a reload adds one `flushes` entry as `reset` does, and
  add the sentence to the metered requirement as a MODIFIED delta.
- **Fix:** Decision 8a and a MODIFIED delta of "The metered build reports deterministic counts by source site": a reload adds one flush entry; when a reload or an undone reload changes the program, pending counts are first named from the program they were counted under and kept for the next report; an undone call's counts stay. Scenario and task 2.6 added.
- **Verification:** Decision 8a, the MODIFIED metered requirement with its scenario and task 2.6 name pending counts
  from the program they were counted under, add one flush entry for a reload, and keep an undone call's counts. One
  thing to settle when it is built, not a finding: the report is "sorted by module in link order", and a report that
  merges lines named under two programs has two link orders; the goldens never see it, since the runner takes the
  report at each step.

### ✅ Verified - RF11 The design says the wasm exports catch panics; they do not
- **Severity:** Low
- **Evidence:** Decision 2: "a failure or a panic in them leaves it exactly as it was (the C and wasm exports already
  catch panics)". `bindings/wasm/native/src/lib.rs:9-10`: "The target is `wasm32-wasip1`, where panics abort. There is
  deliberately no `catch_unwind`: a panic or an out-of-bounds access traps and ends the instance". Only the C ABI
  catches (`crates/nx-ffi/src/lib.rs:1030-1033`). The `sdk-wasm` delta's "a failed `reload` or `undoFlush` SHALL leave
  it as it was" is true of a call that returns diagnostics, not of a trap.
- **Recommendation:** Correct the sentence: the Rust API and the C ABI survive a panic in a reload; in the wasm module
  a panic ends the host, as for every other call.
- **Fix:** Decision 2 now says the Rust API and the C ABI survive a panic in a reload, and that in the wasm module a panic traps and ends the instance as for every call; the failed-reload requirement and the SDK delta say the same.
- **Verification:** Decision 2, the failed-reload requirement, the SDK delta and task 4.4 now say the Rust API and the
  C ABI survive a panic and the wasm module traps.

### ✅ Verified - RF12 Small gaps between the design and the tasks for the slot
- **Severity:** Low
- **Evidence:**
  - `Undo::Flush { held, inputs, item_failures, epoch, inbound }` (task 1.2) is filled by both `flush` and `reset`,
    and task 1.3 restores `epoch` and `inbound` only "when the undone call was a `reset`". The variant has nothing
    that says which it was. Comparing epochs fails at the top, since `reset` uses `saturating_add` (`mod.rs:876`).
  - The tests that pin the journal's length assume a settled journal is empty: `rollback.rs:320`
    (`position() == 0`), `tables.rs:1021`, and the `position() > 0` checks at `rollback.rs:91`, `152`, `264`. Task
    1.5 says the failed-flush tests "run again with a successful flush before them", but not that these assertions
    change to compare with `settled`.
  - Decision 1 says the early return of a flush with no input "changed nothing". It clears `item_failures` and the
    fuel (`mod.rs:826-827`). That is harmless for the slot, which keeps the failures from before the undone call, but
    the sentence is not what the code does.
- **Recommendation:** Add a `reset: bool` (or the kind of call) to `Undo::Flush`. Name the assertions to update in
  task 1.5 and expose the settled length to the tests. Reword the sentence to "changed nothing an undo restores".
- **Fix:** `Undo::Flush` gains `reset: bool` (decision 1, tasks 1.2 and 1.3). Task 1.5 names the assertions to move to `settled()` (`rollback.rs:320`, `tables.rs:1021`, `rollback.rs:91`, `152`, `264`) and task 1.1 exposes `settled()`. Decision 1 now says the early-return flush "changed nothing an undo restores".
- **Verification:** `Undo::Flush` has `reset: bool` (decision 1, tasks 1.2 and 1.3), task 1.1 exposes `settled()`,
  task 1.5 names the five assertions, and decision 1 says the early return "changed nothing an undo restores". That
  sentence is one 150-character line in `design.md`; re-wrap it with the next edit.

## New Findings Discovered During 2026-12-07 04:46 Verification

### ✅ Verified - RF13 The same-program reload oracle does not hold in three cases the stress run draws
- **Severity:** Medium
- **Evidence:** The requirement "Reloads and undone flushes are checked against the rebuild model and stress oracles",
  decision 10 and task 3.4 say a `reload` with the same program "SHALL leave `states()` equal for every instance outside
  realized items whose state holds no handler or function, with empty report lists, and its batch SHALL read what a
  `reset`'s batch reads". Against the plan's own rules:
  - With pending inputs, `states()` before the reload is the tree of the last flush, and the reload now updates first
    (RF3's fix). An instance a pending input adds or removes is in one map and not the other. The stress run draws a
    reload at any point, as it draws `reset` (`session_stress.rs:210-257`).
  - When that update fails, the reload goes on from the tree as it stands, where a `reset` fails
    (`mod.rs:880-883`, `mod.rs:910`). The run lowers `max_live_nodes` to make flushes fail (`session_stress.rs:157`), so
    there is often no `reset` batch to compare with, and the stale seeds may give other state.
  - An instance whose state holds a handler or a function fails the value check, so it is in `changed`, and every
    stateful instance below it is in `below` and starts over (decision 4, "A reload reports every instance that started
    over"). The report's lists are then not empty, and the instances below do not keep their state though their own
    state holds no handler. A `reset` keeps all of them, so the two batches read different values.
- **Recommendation:** State the oracle against a reference that has the same inputs: take a clone, `flush` it, and if
  that fails skip the comparison (or only require that the reload does not panic and passes `check`). Otherwise
  compare the reloaded session's `states()` and mirror with the flushed clone's `states()` and its `reset` batch, for
  the instances that are neither holders of a handler or function nor below one, and require `changed` to hold
  exactly those holders, `below` the stateful instances under them, and `unmatched` nothing. Update the requirement,
  decision 10 and task 3.4 together.
- **Fix:** The oracle now compares against a flushed clone with the same inputs: if that flush fails, the reload must only not panic and pass `check`. Otherwise, with *holders* the instances outside realized items whose state holds a handler or function, `changed` must be exactly the holders, `below` exactly the stateful instances under them, `unmatched` empty, every other instance must hold the flushed clone's state, and with no holder the reload batch must read as the clone's `reset` batch. The requirement (two scenarios), decision 10 and task 3.4 changed together.
- **Verification:** The requirement with its two scenarios, decision 10 and task 3.4 now compare with a flushed clone,
  skip the comparison when that flush fails, name the holders, and ask for the `reset` comparison only with no holder.
  All three cases of the finding are covered. Two things to settle when task 3.4 is written, neither a finding: the
  oracle does not say what holds when the reload itself returns an error (the session should then equal a clone taken
  before, as task 2.8 has it, and the model check does not apply to a session with pending inputs); and a holder under
  another holder is in `changed` by the report's word "only", so the value check has to be evaluated under a reset
  ancestor too, though decision 4 says the seeds below a reset are ignored.

### ✅ Verified - RF14 A stateless component that gains state resets its subtree but is in no list, so `below` names no cause
- **Severity:** Low
- **Evidence:** Task 2.7 tests "a stateless component gaining state resets its subtree", which the rule gives: the
  declaration changed, so the instance and everything below start over. The report requirement lists in `changed` only
  "matched instances that held state", and "an instance holds state when its component declares at least one state
  field". It does not say in which program. Read as the old one, the instance that caused the reset is not listed,
  and its stateful children are in `below`, defined as started over "only because an instance above them is in
  `changed` or `below`", which is then false. Read as the new one, a component that drops its last state field has
  the same gap the other way round.
- **Recommendation:** Say that an instance holds state when its component declares a state field in the old program or
  in the new one, so the root of every reset is in `changed`. Add the stateless-to-stateful report to the test of 2.7.
- **Fix:** An instance holds state when its component declares a state field in the old program or in the new one, so the root of every reset is in `changed` (report requirement, decision 2). Scenario "A stateless component that gains state" and the report check in task 2.7 added.
- **Verification:** The report requirement and decision 2 count a state field in the old or the new declaration, so
  the root of every reset is in `changed`. The scenario "A stateless component that gains state" and the report check
  in task 2.7 pin it.

### ✅ Verified - RF15 The `packages/web` replay suite cannot apply an undone batch "to a copy"
- **Severity:** Low
- **Evidence:** The script requirement says "a suite that replays a `.nxcs` file into one mirror or applier SHALL apply
  an undone batch to a copy and drop the copy", and task 3.3 lists `packages/web/test/goldens.test.ts`. That suite
  drives a `DomApplier` over a DOM container (`goldens.test.ts:76-92`, `test/support.ts` `applyStream`), and
  `DomApplier` has no way to copy itself and its nodes (`packages/web/src/dom.ts`). The suite also reads only the
  `.nxcs` files today, so it has to start reading the expected files to know which batch is undone.
  `crates/nx-value-stream/tests/goldens.rs:547-565` applies no session batch at all (it only checks that no stream
  defines a content type), so it needs no change.
- **Recommendation:** Let a suite skip an undone batch where it cannot copy its applier: "SHALL NOT apply an undone
  batch to the mirror or applier it goes on with; it MAY apply it to a copy". In task 3.3, have the web suite read the
  expected file and skip the batch, and drop the Rust goldens suite from the list or say it needs nothing.
- **Fix:** A replaying suite SHALL NOT apply an undone batch to the mirror or applier it goes on with, and MAY apply it to a copy (scripts requirement and its scenario). Decision 10 and task 3.3: the value-stream suite applies it to a copy; the web suite reads the expected file and skips it; `crates/nx-value-stream/tests/goldens.rs` applies no session batch and is dropped from the list. Also fixed the two slips: decision 1a now says the flag is read in `flush`, `reset`, `reload` and `settle`, and decision 1's long line is re-wrapped.
- **Verification:** The script requirement and its scenario now forbid applying an undone batch to the mirror or
  applier the suite goes on with and allow a copy; decision 10, task 3.3 and the proposal have the value-stream suite
  copy, the web suite read the expected file and skip, and the Rust goldens suite need nothing. The two slips are
  fixed too: decision 1a names `flush`, `reset`, `reload` and `settle`, and decision 1's line is wrapped. Task 3.4 now
  has one line over the file's width.

## New Findings Discovered During 2026-12-07 06:42 Implementation Review

**Reviewed code:** `git diff origin/feature/template-runtime...a0cb39ea`: `crates/nx-ir-runtime/src/session/`
(`mod.rs`, `reload.rs`, `identity.rs`, `tables.rs`, `encode.rs`, `place.rs`, `engine.rs`, `options.rs`, and the tests
in `reloading.rs`, `undo.rs`, `rollback.rs`), `tests/session_scripts.rs`, `tests/session_stress.rs`,
`crates/nx-api/src/session.rs`, `crates/nx-ffi/src/lib.rs` with `bindings/c/nx.h` and its README,
`bindings/dotnet` (`SupportedAbiVersion`), `bindings/wasm/native/src/lib.rs`, `bindings/wasm/src/{abi,host,types}.ts`
and `test/session.test.ts`, the golden replay suites of `packages/value-stream` and `packages/web`, the `hot-reload`
corpus pair and its scripts, `docs/nx-value-stream.md`, the runtime README and the website's *Sessions* page.  
**Tests run** (`CARGO_TARGET_DIR` shared): `cargo test -p nx-ir-runtime`, the same with `--features metered`, and
`-p nx-value-stream -p nx-api -p nx-ffi -p nx-sdk-wasm-native` all pass, with session stress included.

**What holds.** A reload touches no field of the session before `swap` (`mod.rs:1076-1180`): the pre-update runs on
a clone of `now` under a guard that is dropped uncommitted, the build uses a fresh `Journaled`, and the slot is filled
only after the batch is encoded. A panic unwinds through those guards, and `a_reload_that_panics_changes_nothing`
covers the update's writes and the build's. The fallback when the pre-update fails takes seeds from `now`, as
planned. Reload paths are consistent between the old walk (`identity.rs` `ReloadWalk`, which stops at
`Kind::Realized` and resets the key list at each component) and the build (`enclosing_instance`, which climbs to the
nearest component collecting row keys); every component goes through `start` (`place.rs:2296`), so a stateless parent
is placed and its children's paths match. The structural compare is coinductive and sound: a declaration is held
the same while compared, and `ask` forgets every assumption made under a question that ends false. `held` counts a
state field in the old or the new declaration (RF14). `settle(keep)` drains only the first segment, `undo_all`
stops at `settled`, `undo_to` asserts it, and the item guard records positions above it (`items.rs:1010-1027`). The
undo of a reset restores `epoch` and `inbound` from a slot filled before they change. ABI numbers agree across
`nx-ffi` (17), `nx.h`, .NET (17), wasm (15) and `abi.ts` (15).

**Deviations 1-11.** All acceptable. Deviation 8 is the right fix and not a weakening: `send_handler` already
handles a handle that is no longer held (`tables.rs:604-628`, the `None` branch, unchanged by this branch). It
consumes a fresh token, maps it to nothing and journals `Sent { old: None }`, so the token can neither dispatch nor
alias a reused handle, and the assertion contradicted that documented path. Skipping the op or the value would leave
the item's value incomplete. Deviation 7 leaves the put-back session with its journal's first segment and no slot.
That costs memory until its next flush and is harmless, because `fail_flush` still stops at `settled`. Deviation 6
(`PartialEq for Journaled` outside tests, hidden accessors) is acceptable for integration tests.

### ✅ Verified - RF16 The docs say the batch after an undo carries the dropped batch's epoch and sequence, which is false after an undone reset or reload
- **Severity:** Low
- **Evidence:** `docs/nx-value-stream.md:45-46` says "the next batch carries the same epoch and sequence number the
  dropped one did". `Session::undo_flush`'s doc (`crates/nx-ir-runtime/src/session/mod.rs:1200-1202`) says "the
  session's next batch carries the sequence number the undone one carried". An undone `reset` or `reload` dropped a
  reset batch in `epoch + 1` with sequence `0` (`mod.rs:992`, `mod.rs:1113`). The undo puts the epoch and the
  dispatch sequence back (`mod.rs:1228-1231`), and for a reload the whole old session. So the next batch is an
  ordinary batch in the old epoch, numbered after the last batch the host applied. Decision 1's table has it right.
  A host that reads the wire doc literally would expect a batch in the new epoch.
- **Recommendation:** Write it as the design does: the next batch follows the last batch the host applied. After an
  undone flush it carries the dropped batch's sequence number; after an undone reset or reload it is in the epoch
  before, as if the call had not run.
- **Fix:** `docs/nx-value-stream.md` and the `undo_flush` rustdoc now say the next batch follows the last batch the host applied: the dropped batch's sequence number after an undone flush, and an ordinary batch in the epoch before after an undone reset or reload.
- **Verification:** `docs/nx-value-stream.md:45-49` and the `undo_flush` rustdoc (`mod.rs:1200-1204`) now say the
  next batch follows the last batch the host applied, with both cases worded as decision 1 has them.

### ✅ Verified - RF17 Host docs state the value check and the slot's cost more narrowly than the code
- **Severity:** Low
- **Evidence:** The *Sessions* page (`sites/website/src/content/docs/reference/concepts/sessions.md:176-177`) says
  that a value holding "a function, a handler or markup never fits". The value check also refuses a component
  descriptor and a record or case whose type neither program declares (`reload.rs:495-517`: `is_component_name`,
  `!self.name(...)`; deviation 1), so an `object` field holding an undeclared element such as `<b />` resets the
  component, and the page does not say so. The SDK's `keepUndo` doc (`bindings/wasm/src/types.ts:686-688`) names only
  the second kept-results store. The runtime README (`README.md:504`) and the *Sessions* page also name the whole old
  program that is held after a reload.
- **Recommendation:** Add component descriptors and undeclared records to rule 3 on the *Sessions* page. In
  `types.ts`, add "and the whole old program after a reload" to `keepUndo`.
- **Fix:** Rule 3 of the *Sessions* page names component descriptors and records or cases whose type neither program declares, with the `<b />` example. The SDK's `keepUndo` doc adds the whole old program held after a reload.
- **Verification:** Rule 3 of the *Sessions* page (`sessions.md:175-179`) now names component descriptors and records
  or cases that neither program declares, with the `<b />` example, matching `reload.rs:495-517`. `keepUndo` in
  `types.ts:686-689` names the old program held after a reload.

### ✅ Verified - RF18 A limit reached while a kept state value is normalized resets the instance silently, as if its type changed
- **Severity:** Low
- **Evidence:** `reload_state` normalizes each kept value with `machine.normalize(...).ok()`
  (`crates/nx-ir-runtime/src/session/reload.rs:760-773`). `normalize` fails with a stack limit on a deep value
  (`normalize.rs:147-149`: `value_too_deep`) as well as with a type mismatch. Both errors become `None`, so the
  instance starts over and is listed in `changed`, as for a changed declaration. Decision 8 says the build's limits
  fail the reload with a named limit. Elsewhere in the build the same error propagates. A host can then tell a limit
  only from the report, as a state reset that has no cause.
- **Recommendation:** Treat only a type mismatch (the boundary-type diagnostic) as "does not fit". Propagate any other
  error from `normalize` (a limit, an internal error) out of the build, so the reload fails and changes nothing. Add
  a case to `a_failed_reload_changes_nothing` with a small `maxStackBytes` or a deep kept value.
- **Fix:** `reload_state` returns a `Result`. Only a boundary's refusal of the value (`nx-ir-boundary-*` or `nx-ir-function-value`, with no limit named; `reload::refused_by_type`) starts the instance over; any other error of `normalize` fails the reload, which changes nothing. Test `a_reload_out_of_stack_fails_and_resets_nothing` sweeps the stack budget: every reload either fails naming `maxStackBytes` with the session unchanged, or gives the report of a reload with stack to spare; it also pins the classifier on a stack-limit error and on a boundary-type error. The corpus has no recursive type, so no kept value is deep enough for its own check to be where the stack runs out; the sweep covers the build around it.
- **Verification:** The code fix is correct. `reload_state` returns a `Result` and propagates every error that
  `refused_by_type` does not classify (`reload.rs:768-778`). `place.rs:2385` passes it on with `?`. Every code that
  `normalize` raises for a value is `nx-ir-boundary-{type,constraint,field}` or `nx-ir-function-value`, and a limit is
  excluded by `limit.is_none()`. The regression test does not cover it, though. I re-ran the test against the old
  behavior: I changed the arm to also treat any limit as a refusal, and `a_reload_out_of_stack_fails_and_resets_nothing`
  still passed (1.27s). The 64-byte sweep never runs out of stack at the `normalize` call in `reload_state`, so the
  test pins only the classifier on two errors, not the path the finding is about. Reopened for the test only.
- **Recommendation:** Accept the author's offer. Add a corpus root whose state field has a recursive type, such as a
  linked list a tap extends. Then add a test that grows the kept value until checking it against the new type runs out
  of stack while the rest of the build does not, and assert that the reload fails naming `maxStackBytes`, that
  `changed` does not list the instance, and that the session is unchanged. Confirm the test fails with the arm mutated
  as above.
- **Fix (test):** The corpus pair gains the root `Nested`, whose state field is of the type `Chain = { next?: Chain }`
  and whose tap wraps the chain four deep. `a_kept_value_too_deep_to_check_fails_the_reload` measures the least stack
  a reload of the page needs with a chain one link long, grows a second session's chain to forty-eight links, and
  reloads it with twice that stack: the reload fails naming `maxStackBytes`, the session equals a clone taken before
  (so nothing is in `changed` and there is no report), and with the default stack the same reload keeps the chain
  with an empty report. With the arm put back to the old behavior (any error of `normalize` starts the instance
  over) the test fails: the reload succeeds and reports `changed: [Nested#0]`. The fix was then restored. The
  earlier sweep test stays. `Nested` has a session script, and the corpus images and the render-once
  goldens of the pair are regenerated; the producer goldens and every other script's batches are unchanged.
- **Verification (test):** Verified against `472d9284`. I repeated the mutation: with the arm also treating any limit
  as a refusal, `a_kept_value_too_deep_to_check_fails_the_reload` fails at its `expect_err` (`reloading.rs:626`)
  because the reload succeeds. With the fix in place the test passes. It now covers the `normalize` call in
  `reload_state` itself. The regenerated goldens are consistent with adding one root. In the render-once goldens, the
  ids move by the new declarations (templates 62 to 66, nodes +18). The `Nested` script records an initial render of
  18 operations and no batches. The v2 copy changes only the panel title.

## New Findings Discovered During 2026-12-07 08:13 Second Implementation Review

**Reviewed code:** `git diff origin/feature/template-runtime...5cf4d221`, read again without the first review's
conclusions: `crates/nx-ir-runtime/src/session/` (`mod.rs`, `reload.rs`, `identity.rs`, `tables.rs`, `place.rs`,
`encode.rs`, `items.rs`), `crates/nx-api/src/session.rs`, `crates/nx-ffi/src/lib.rs` with `bindings/c/nx.h`,
`bindings/wasm/native/src/lib.rs`, `bindings/wasm/src/{abi,host,types}.ts`, the script runner, the stress run, the
two TypeScript golden replay suites, and the host docs.  
**Tests run** (`CARGO_TARGET_DIR` shared, `CARGO_INCREMENTAL=0`): `cargo test -p nx-ir-runtime` and the same with
`--features metered` pass. `cargo clippy -p nx-ir-runtime --all-targets -- -D warnings` passes with and without
`metered`. The stress run passes with 24 seeds of 80 steps from base seed 1000 (1,680 runs, 7,705 reloads, 2,018
undone flushes, 2,699 undone resets). `bindings/wasm` type-checks and `test/session.test.ts` passes (13 tests)
against the built module. The golden suites of `packages/value-stream` and `packages/web` pass.

**No correctness bug found.** The three findings below are Low: one doc sentence, one test gap and one cosmetic
slip. What I tried to break, each with a temporary test that was removed afterward:

- **Undo with inputs taken after the undone call.** A flush, then a dispatch, an item realized and another released,
  then `undo_flush`: both journal segments are undone in one call, and the tables, marks, state, batch sequence, node
  count and realized items equal a clone taken at the flush before. The same after a `reset` followed by a dispatch
  and a realized item in the new epoch.
- **Deviation 7.** A reload undone, then the restored pending input flushed, then that flush undone: the session
  equals a clone taken before the pending input, with an empty journal. The flush after the undone reload drains the
  old first segment as it should.
- **A failed reload with a filled slot and pending inputs** (`Broken`, with `keep_undo`): the pre-update's guard starts
  above `settled`, the tables, journal position, `settled` and inputs are unchanged, and the undo that follows still
  goes back past the earlier flush.
- **Two reloads and one undo**, then a flush and its undo: one call is undone each time, and a third undo fails.
- **Matching across two programs compiled from source** (through `nx-api`): a component given as a property value
  beside one given as content, an authored wrapper that places `children`, a function root, unkeyed rows with a row
  removed, and a generic component. Tree order in the old walk agrees with build order in the new program in each.
- **The type and value check:** a union that gains a case, a union case whose payload gains a field, a case held in
  an `object` field, an external element held in a `Node` field and shown, a list of records with an optional field.
  Each reset or kept its state as the rule says, and the same-program reloads kept everything.

The compare's memo is sound where `ask` nests: `value` reaches `ask` only through `name`, and no `declared` is in
progress when an inner question starts, so a `true` it leaves cached was fully answered. Deviation 8 holds for a
second reason beside the first review's: a released handle joins the free list only in `batch`, after the encoder has
run (`mod.rs:125-126`), so no `hold` of the same flush can reuse a handle that an earlier op still names.

### ✅ Verified - RF19 The C and wasm docs say the reload report is `null` after an undone reload; it is the report held before
- **Severity:** Low
- **Evidence:** `bindings/c/nx.h:528-529`, `crates/nx-ffi/src/lib.rs:1421-1422` and
  `bindings/wasm/native/src/lib.rs:611-612` say the payload is `null` "for a session that has not reloaded, or whose
  reload was undone". An undone reload swaps the old `report` field back with the rest (`mod.rs:1041`,
  `mod.rs:1237-1243`), so after two reloads and one undo the call answers with the first reload's report. The test
  `an_undone_reload_brings_back_the_old_session` asserts exactly that (`reloading.rs:748-755`), and the Rust doc
  (`mod.rs:1180-1181`) and the spec ("an undone reload SHALL restore the report the session held before it, or none")
  say it correctly. A C host that reads `null` as "my reload was undone" is wrong on its second reload.
- **Recommendation:** In the three places write: "`null` for a session that has not reloaded. An undone reload puts
  back the report the session held before it, which is `null` when that reload was its first."
- **Fix:** `crates/nx-ffi/src/lib.rs` (and the regenerated `bindings/c/nx.h`) and `bindings/wasm/native/src/lib.rs` now say the payload is `null` for a session that has not reloaded, and that an undone reload puts back the report the session held before it, which is `null` when that reload was its first.
- **Verification:** `bindings/c/nx.h:528-530`, `crates/nx-ffi/src/lib.rs:1421-1423` and
  `bindings/wasm/native/src/lib.rs:611-613` now say `null` is for a session that has not reloaded, and that an undone
  reload puts back the report held before it. That is what `swap` does and what `reloading.rs:748-755` asserts.

### ✅ Verified - RF20 No kept test undoes a call after further inputs, or a flush that follows an undone reload
- **Severity:** Low
- **Evidence:** The requirement says "every input since that earlier flush SHALL be discarded and returned in order",
  those of the undone interval and those after it. Every test of `undo.rs` undoes directly after the call
  (`undo.rs:48-125`) or after a failed flush that has already undone the later inputs (`undo.rs:127`). The stress run
  undoes directly after its flush or reset (`session_stress.rs:397-412`) and never undoes a reload. So nothing kept
  runs `Journaled::undo_flush` over two non-empty segments in one call, and nothing kept runs a flush and its undo in
  the state deviation 7 describes (a first segment and no slot). Both paths are correct today: the temporary tests
  listed above pass. They are the paths a later change to `settle` or to the slot would break without a failing test.
- **Recommendation:** Keep three of the temporary tests in `undo.rs` and `reloading.rs`: an undone flush with a
  dispatch, a realized item and a released item taken after it; an undone reset with a dispatch after it; and an
  undone reload followed by a flush of the restored input and its undo, compared with a clone taken before that
  input. In the stress run, take a random input between the flush and its undo in some draws, and undo some reloads
  against the clone taken before them.
- **Fix:** Three tests are kept: `an_undone_flush_discards_the_inputs_taken_after_it` (a dispatch, a realized item and a released item after the flush; the journal holds two non-empty segments when the undo runs) and `an_undone_reset_discards_the_inputs_taken_after_it` in `undo.rs`, and `a_flush_after_an_undone_reload_is_undone` in `reloading.rs`, compared with a clone taken before the input. The stress run takes one more input before half of its undone flushes and resets (after a reset, from a mirror of the reset batch), and undoes a third of the reloads of sessions that keep an undo, at times after an input in the new epoch, against a clone taken before the reload. One run: 162 undone flushes and 170 undone resets, 153 of them after a later input, and 22 undone reloads; the test fails if either count is zero.
- **Verification:** The three tests are kept and pass. `an_undone_flush_discards_the_inputs_taken_after_it` asserts
  that both journal segments hold records before the undo and checks the order of the four discarded inputs.
  `a_flush_after_an_undone_reload_is_undone` runs the state of deviation 7 and compares with a clone taken before the
  input. The stress run now takes an input before half of its undos, from the reset batch's own mirror after a reset,
  and undoes one reload in three in the runs that keep an undo, against a clone taken before the reload. Its default
  settings assert that both happen.

### ✅ Verified - RF21 `take_meter_report` carries `#[cfg(feature = "metered")]` twice, with its doc comment split around the first
- **Severity:** Low
- **Evidence:** `crates/nx-ir-runtime/src/session/mod.rs:1318-1327`: the paragraph the change added sits between the
  existing attribute and a second copy of it. It compiles, and clippy with `-D warnings` accepts it under `metered`,
  so nothing fails. It reads as a merge slip.
- **Recommendation:** Move the added paragraph above the first attribute and delete the second.
- **Fix:** The added paragraph sits in the doc comment above the one `#[cfg(feature = "metered")]`; the second attribute is gone.
- **Verification:** `mod.rs:1318-1326` has one doc comment and one attribute. Clippy with `-D warnings` passes under
  `metered`.

## New Findings Discovered During 2026-12-07 Review of `liveTypingDelay` (cbd679d2)

### ✅ Verified - RF22 With no typing delay, opening a color's hex part fires edits with nothing typed
- **Severity:** Medium
- **Evidence:** `#openField` validated before `#openColorPart` set `colorPart`, so the draft was the bare rgb
  (`#336699` for `#33669980`), which differs from the value. At 300 ms that armed a timer the second validate
  cancelled; at 0 it fired a live edit, then the real value, and Escape then committed an unchanged value.
- **Recommendation:** Do not go live on the validate that opens a field.
- **Fix:** `#validate` takes `null` for no live edit; `#openField`'s opening validate passes it. A timer already
  running for a field opened again is left as it is. Test: "opens a color's hex with no typing delay and fires nothing
  until it is typed in".
- **Verification:** `index.ts:2497` passes `null` on the opening validate and `#validate` skips `#goLive` for it
  (`2566-2568`). At delay 0, opening and Escaping the hex of `#33669980`, `#abc` and `#abcd` now fires nothing (it
  fired two live edits and a commit on `cbd679d2`). A value waiting at 300 ms is not lost when the host draws again:
  typed `5`, tree set at 100 ms, `live 5` still fires at 300 ms, and Enter before the timer commits `5`.

### ✅ Verified - RF23 Escape does not cancel when the host draws again as it handles the reverting edit
- **Severity:** Medium (pre-existing for the arrows; delay 0 widened it to all typing)
- **Evidence:** `#cancel` and the unchanged branch of `#finishField` fired the revert before `#endSession`, so a
  host that set `tree` in its `nx-edit` handler had the editor opened again, and the reopening validate went live and
  committed the typed value.
- **Recommendation:** End the session before firing the revert.
- **Fix:** Both places now call `#endSession` first. Test: "with no typing delay and a host that draws on each live
  edit, Escape still takes the change back" (types two keys with the tree set on each live edit, then Escape).
- **Verification:** `#cancel` (`2749-2754`) and the unchanged branch of `#finishField` (`2709-2716`) end the session
  first. Both are the only callers of `#revertLive` with a session open; `#endSession` marks it closed before it moves
  focus, so the field's `blur` does nothing, and `#revertLive` reads only `#live`. With a host that sets `tree`, or
  `text` and `tree`, in its handler, Escape after typing gives one reverting edit and a closed field, and the arrows
  at 300 ms no longer commit after the revert (`COMMIT 4, COMMIT 6` on `cbd679d2`). A host that draws later, or not at
  all, sees the same edits as before; `nx-draft` now comes before the reverting edit, as it does before a commit.

### ✅ Verified - RF24 A composed entry goes live, and the field is drawn again, mid-composition
- **Severity:** Medium
- **Evidence:** No composition handling; at delay 0 each composition `input` fired a live edit, and a host drawing
  again would replace the field mid-composition (CJK input methods, dead keys).
- **Fix:** An `input` with `isComposing` validates without going live; `compositionend` validates with the delay.
  Test: "goes live with a composed entry once it is composed, not while composing".
- **Verification:** `index.ts:2473` passes `null` while `isComposing`, and `compositionend` (`2481-2485`) validates
  with the delay unless the session closed. Not run in a browser. One case is left, RF27.

### ✅ Verified - RF25 The setter throws on `undefined`, and a delay past the longest timer fires at once
- **Severity:** Low
- **Fix:** `undefined` or `null` puts back 300; values above 2,147,483,647 are refused with the other bad values.
  Test: "puts back the default typing delay for undefined, and refuses one no timer can wait".
- **Verification:** `index.ts:1212-1218`: `undefined` and `null` give 300; `NaN`, `Infinity`, `-1` and `2 ** 31` throw
  `RangeError` and leave the delay as it was.

### ✅ Verified - RF26 README wrap, a test only for a host that does not draw again, no field doc comment
- **Severity:** Low
- **Fix:** The README prose is rewrapped, with a paragraph and example on `liveTypingDelay`, composing, and drawing
  during a live edit; the field has a doc comment; RF23's test covers a host that draws on each live edit.
- **Verification:** The prose is rewrapped and says what the code does; the field has its doc comment; the host test
  draws on each live edit. The table's new row is still wider than its columns, which changes nothing rendered.

### ✅ Verified - RF27 A value waiting for a pause still goes live after composing begins
- **Severity:** Low
- **Evidence:** `packages/viewer/src/index.ts:2473`: an `input` with `isComposing` skips `#goLive`, which is also what
  clears the timer of the entry before it. At the default 300 ms, typing `5` and beginning to compose within the
  pause fires `live 5` mid-composition, and a host that draws on it replaces the field being composed in. Delay 0 has
  no timer, so the fiddle is not affected by this path. A host that draws later than the edit, as the playground does
  from an effect, can likewise set its tree while the next character is composed; `#render` does not wait.
- **Recommendation:** Clear `#live.timer` when composing begins (`compositionstart`, or the `isComposing` branch), since
  `compositionend` goes live with the whole entry. Consider holding a tree set mid-composition until `compositionend`.
- **Fix:** `compositionstart` clears the timer of a value waiting to go live on the same field; `compositionend` goes
  live with the whole entry. Test: "holds a typed entry waiting to go live while a composition starts". Holding a
  tree a host sets mid-composition, by its own timing, is not done: the host chooses when to draw, and no host here
  draws later than the edit with an input method in use.
- **Verification:** `index.ts:2481-2488` clears the timer on `compositionstart` when the value going live is this
  field's; `compositionend` then goes live with the whole entry, or with the entry typed before when the composition
  is cancelled. The test types `5`, starts composing at 100 ms and sees nothing live until `compositionend`. Not
  holding a tree set mid-composition is accepted as the host's timing. Not run in a browser.

## Summary
- The core of the plan holds against the code. `undo_flush` restores everything a failed flush restores plus the one
  interval before it, with no table copy, and its interaction with `fail_flush`, `reset`, the call guards, the item
  guard and delayed handle reuse is sound. Building a reload aside and swapping by moves gives the atomicity the
  owner asked for. The deltas validate strictly and drop no existing scenario.
- Two High findings, both about the reload rule and not about undo. RF1: the type check as worded misses values of
  derived records, `object` fields and aliases, so a kept value may not fit its new type. RF2: the rebuild model is
  described as something it is not, and as it is it cannot check which state a reload keeps; two cheap oracles in
  the stress run would.
- Seven Medium findings. Identity: pending inputs (RF3), nested keys (RF4), realized-item instances (RF5). Hosts and
  tests: the undone batch in `.nxcs` (RF6), the .NET ABI constant (RF8), the report's form (RF9). Cost: the slot holds
  a whole kept-results store and, after a reload, a whole program, which argues for `keep_undo` now (RF7).
- Three Low findings: metered counts across a reload (RF10), the wasm panic sentence (RF11), small slot details
  (RF12).
- Missing tasks, collected: the .NET `SupportedAbiVersion`; the three golden replay suites; `session_stress.rs` steps
  for reload and undo; a metered delta; clearing (not settling) the journal at `start`, `rebuilt` and reload; the
  rollback assertions on `position()`.
- Not findings: the C and wasm version numbers (`16` to `17`, `14` to `15`) match the code on this branch; root
  arguments and environment values are in host form and are safe to check against the new program; a stale dispatch
  after a reload is already reported, not refused (`mod.rs:615-620`); the mirror takes a reload batch as it takes a
  reset (`mirror.ts:836-840`), also after an undone reload, since the epoch goes back.
- **Verification 2026-12-07 04:46** against `2ce858a1`: RF1 to RF12 are verified. The owner's choice for RF7,
  `keep_undo` off by default with the fiddle's player turning it on, is stated the same way in the proposal, the
  design, all three deltas and the tasks. `openspec validate add-hot-reload --strict` passes. Three new findings come
  from the fixes: RF13 (Medium), the same-program reload oracle is false with pending inputs, after a failed
  pre-update and under an instance whose state holds a handler; RF14 (Low), the report has no place for a stateless
  component that gains state; RF15 (Low), the web suite cannot copy a `DomApplier`. None changes the design; each is
  a wording fix in the deltas and tasks.
- **Verification 2026-12-07** against `7a4f68a5`: RF13, RF14 and RF15 are verified, with the two wording slips of
  RF7 and RF12. All fifteen findings are now verified and no new one is added. `openspec validate add-hot-reload
  --strict` passes. The plan is ready to build; the notes under RF10 and RF13 are for the implementer.
- **Implementation review 2026-12-07 06:42** against `a0cb39ea`: three new Low findings and no Medium or High one.
  RF16: the wire doc and the `undo_flush` rustdoc misstate the next batch after an undone reset or reload. RF17: the
  host docs leave out part of the value check and part of the `keepUndo` cost. RF18: a limit reached while a kept value
  is normalized resets the instance silently instead of failing the reload. Reload atomicity, reload-path matching, the
  structural compare, the journal's two segments and the ABI and SDK surface hold. All eleven deviations are acceptable;
  deviation 8 is the right fix. Every requested test suite passes, metered included.
- **Fix verification 2026-12-07** against `e687fef9`: RF16 and RF17 are verified. The RF18 code fix is correct, but
  RF18 is reopened for its test: with the arm mutated back to treating a limit as a refusal, the new test still passes,
  because the stack sweep never runs out at the kept value's check. That test needs a corpus root with a recursive
  state type. There are no new findings. `cargo test -p nx-ir-runtime` passes with default features and with
  `--features metered`.
- **Fix verification 2026-12-07** against `472d9284`: RF18 is verified. The new test fails when the old behavior is
  restored and passes with the fix. There are no new findings. `cargo test -p nx-ir-runtime` passes with default
  features and with `--features metered`.
- **Second implementation review 2026-12-07 08:13** against `5cf4d221`: no correctness bug found, and three new Low
  findings. RF19: the C and wasm docs say the reload report is `null` after an undone reload, where it is the report
  held before. RF20: no kept test undoes a call after further inputs, or a flush that follows an undone reload; both
  paths pass temporary tests. RF21: a doubled `cfg` attribute on `take_meter_report`. Reload atomicity, the undo of
  two journal segments, deviation 7's journal, matching across programs compiled from source, the value check and
  both golden replay suites were tried with temporary tests and hold. `cargo test -p nx-ir-runtime` passes with
  default features and with `--features metered`, and an extended stress run passes.
- **Fix verification 2026-12-07** against `aaa4efd0`: RF19, RF20 and RF21 are verified, and there are no new
  findings. All twenty-one findings are now verified. `cargo test -p nx-ir-runtime` passes with default features and
  with `--features metered`, and clippy passes under `metered`.
- **Review 2026-12-07** of `cbd679d2` (`liveTypingDelay` on `<nx-viewer>`, deviation 12): three Medium findings
  (RF22 opening a color part goes live at delay 0, RF23 Escape with a host that draws during the edit, RF24 input
  method composition) and two Low (RF25, RF26). All five are fixed; each new test fails without its fix.
- **Fix verification 2026-12-07** against `be5bba29`: RF22 to RF26 are verified against the code and by running the
  review's experiments again on the built element: a host that does not draw, one that sets the tree in its handler
  and one that sets it in a microtask, each with Escape, Enter and typing back to the first value. Not going live on
  the opening validate loses no value waiting at 300 ms, and ending the session before the revert is safe for every
  caller. One new Low finding, RF27, is open. `pnpm test` in `packages/viewer` passes, 277 tests.
- **Fix verification 2026-12-07** against `14a78ac9`: RF27 is verified, with no new findings. All twenty-seven findings
  are now verified. `pnpm test` in `packages/viewer` passes, 278 tests.
