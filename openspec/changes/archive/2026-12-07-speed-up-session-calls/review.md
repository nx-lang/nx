# Review: speed-up-session-calls

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/reactive-runtime/spec.md`, against the main
spec `openspec/specs/reactive-runtime/spec.md` (`A failed call changes nothing`, `The engine mutates only caches it
can rebuild`, `A session frees a string when no live value holds it`, `The metered build reports deterministic
counts by source site`).  
**Reviewed code:** `crates/nx-ir-runtime/src/session/` — `live.rs`, `mod.rs`, `flush.rs`, `items.rs`, `engine.rs`,
`encode.rs`, `place.rs`, `dispatch.rs`, `probe.rs`; `crates/nx-ir-runtime/src/kept.rs` (the store's shape only).  
**Kind of review:** the plan only. Nothing is implemented, so every finding is about the proposal, the design, the
tasks or the spec delta. `openspec validate speed-up-session-calls --strict` passes.

The four decisions the owner made (undo journal, marks outside the slot pages, type keys in a vector, no SipHash on
session-made ids) all hold against the code. The findings are about what the plan leaves out or states wrongly.

## Findings

### ✅ Verified - RF1 The scenario "Marks copy no page" cannot happen as written, and would fail if it could
- **Severity:** High
- **Evidence:**
  - A dispatch marks only `Mark::Run`: its one way to mark is `Engine::write` (`flush.rs:74-94`, the mark at
    `flush.rs:91`). `Mark::Check`, the only mark that "verifies unchanged", comes from `mark_watchers` alone, which
    runs in `set_environment` (`mod.rs:457`) and inside a flush (`flush.rs:111`, `flush.rs:835`, `flush.rs:841`,
    `place.rs:2302`). So "a dispatch marks a computation whose kept result verifies unchanged" names no reachable
    case.
  - A `Run` mark always runs the computation, and `Live::record` then writes its record through `comp_mut`
    (`live.rs:1043-1097`), which copies the page. That copy is a real write, not a flag.
  - A `Check` mark that verifies still writes the slot: `take_mark` stores `comp.verified = revision` through
    `comp_mut` (`flush.rs:265-270`). With the marks moved out, this write still copies the page of every computation
    that verifies, which is the case the scenario wants free.
  - "or of any slot above it": the dispatch writes the state cell through `cell_mut` (`live.rs:828`, `flush.rs:83`),
    which copies the page of the component instance that holds the cell. That instance is usually above the
    computation that reads it.
- **Recommendation:** Rewrite the scenario around a case that exists, for example: `set_environment` changes a root
  value, a computation that read it is marked `Check`, and the flush finds its inputs hold. Then decide `verified`:
  move it beside the marks (or skip the write when the revision is unchanged), or say in the scenario that the
  verified computation's own page is written. Drop "any slot above it", or limit it to "a slot the calls wrote
  nothing else in". Add the `verified` write to design decision 2 and to task 3.1 either way.
- **Fix:** Rewrote the scenario as "A computation that verifies copies only its own page": `set_environment` changes a
  root value, the reader is marked `Check`, the flush finds its record holds, and no slot page but that computation's
  is copied. Decided to keep `comp.verified` in the record (design decision 2): it is what the next check compares
  revisions against (`kept.rs:628-660`), so skipping it would cause extra reruns and change the recorded metered
  counts, and moving it out needs an entry per computation. "Any slot above it" is dropped. Task 3.1 keeps the write,
  task 3.3 tests the scenario.
- **Verification:** The scenario is now built on `set_environment` and a `Check` mark, "any slot above it" is gone, and decision 2 gives a sound reason to keep `comp.verified` in the record (`kept.rs` compares input revisions with it; `flush.rs:265-270`, `place.rs:583-585`). Task 3.1 keeps the write and 3.3 tests it. The scenario's WHEN still names a case whose record cannot hold; that is new finding RF11, which follows from the example this review suggested.

### ✅ Verified - RF2 A token vector grows with every token ever sent, and the handle slab's fallback grows the same way
- **Severity:** Medium
- **Evidence:**
  - Tokens are not dense over time. `encode.rs:273-281` gives a new token from `next_token` each time a handler
    value is encoded, and removes the old one from `tokens`. Only `reset` starts them over (`flush.rs:1797-1798`).
    Today's `HashMap<u32, u32>` holds one entry per live handler. A vector indexed by token (design decision 4) holds
    one entry per token ever issued since the last reset, so a handler that is sent again on each event (one that
    captures the state the event changes) grows the session without bound. The main spec asks the opposite of the
    string table (`A long session's string table stays bounded`).
  - The design's statement "the ids are dense" is true of the ids handed out, not of the ids live.
  - The `held` slab has the same problem in its fallback: "the slab hands out fresh ids and leaves holes" is one
    `Option<Held>` per handler ever held.
  - That fallback's condition can be settled now. A handle is never written: `Wire::Handler` carries the token, the
    side and the action (`encode.rs:282-286`). Reusing a handle cannot change a batch. What reuse can change is which
    handler a queued `Sv::Handler { handle }` names: `encode` looks the handle up when the batch is written
    (`encode.rs:276`), after the flush has released and held handlers (`flush.rs:1388`, `place.rs:83-96`), and a
    realized item keeps ops with handles in `Realized::pending` (`live.rs:339`).
- **Recommendation:** Keep `tokens` a map with a cheap hasher for `u32` (an identity or multiplicative hasher, no
  new crate needed), or a vector with a moving base that drops the dead prefix. For `held`, state that handles are
  internal, and make a released handle reusable only after the flush that released it has encoded its batch (and
  put it back on a rollback). Add a test like the string one: 10,000 taps that each send a handler again leave the
  token and handle tables no larger than after the first.
- **Fix:** Design decision 4 now keeps `tokens` a map (one entry per live handler) with an in-crate multiplicative
  `IdHasher`, and makes only `held` a slab. States handles are internal (never in a batch); a released handle waits on
  a `released` list and joins the free list only after the flush that released it has encoded its batch, journaled so
  a rollback restores it; a debug assertion in `encode` checks each handle it looks up is held. Added the 10,000-taps
  test (task 4.4) and a spec scenario "Resent handlers keep the tables bounded".
- **Verification:** Decision 4 keeps `tokens` a map with `IdHasher`, makes only `held` a slab, states that a handle is never in a batch, and delays reuse of a released handle until a batch has been encoded, journaled. Task 4.4 and the scenario "Resent handlers keep the tables bounded" guard it. With place-then-release in one flush the slab settles at two entries per resent handler, which the scenario's "no more than after the first such flush" allows.

### ✅ Verified - RF3 The journal's record kinds do not cover the writes the code makes, and half of them happen outside the engine
- **Severity:** Medium
- **Evidence:** The design lists "the key inserted, the old value removed or overwritten, the old counter" and says
  "the engine borrows the tables mutably for the call". Against the code:
  - `Engine::reset` clears `strings`, `types`, `templates` and `tokens`, zeroes `next_string` and `next_token`, and
    rewrites every `held` entry's token (`flush.rs:1792-1801`). A reset that fails must restore all of it (`reset`
    doc at `mod.rs:792-793`, `fail_flush` at `mod.rs:732-738`). A per-entry record makes a reset cost the whole
    table twice. Neither the design nor the tasks mention `reset`, and `type_keys` must be cleared with `types`.
  - `encode` drops freed strings with `HashMap::retain` (`encode.rs:575-576`) and edits entries in place:
    `entry.pinned |= pinning`, `entry.id = Some(next)` (`encode.rs:133-138`), `held.token.replace(token)`
    (`encode.rs:276-279`), counts through `get_mut` (`encode.rs:176-177`, `encode.rs:194-196`).
  - All of `encode`'s writes run in `batch()` (`mod.rs:98-134`), after `engine.finish()` (`mod.rs:81`), and `batch`
    can still fail on `max_batch_cells` (`mod.rs:128-134`) or an unencodable value. A guard that lives as long as
    the engine's borrow ends before these writes.
- **Recommendation:** In design decision 1, list the write methods the tables need (insert, remove, edit an entry
  with its old value, counters, and a whole-table swap for `reset` that moves the old maps into one record). Say the
  guard is held by `Session::call`'s caller until the session takes the result, so it covers `batch()`. Add a task
  and a test for a reset that fails after `Engine::reset` (a low `max_batch_cells` does it) and one for a flush
  whose batch is refused after `encode` wrote ids.
- **Fix:** Design decision 1 lists the journal's records (insert, remove with old entry, edit with old value incl.
  `pinned`/`id`/`count`/held `token`, counters, a noted-string push, and one whole-table `Reset` record that moves the
  old maps out with `mem::take` and restores held tokens from the old token map; `type_keys` cleared with `types`).
  `encode` goes through the journal, no `retain`/`get_mut`. A `TablesGuard` opened by each public call is borrowed by
  the engine and by `batch()` after `engine.finish()`; the commit is after `batch()`. Tasks 2.1, 2.3, 2.4; tests for a
  reset failing after `Engine::reset` and a batch refused after `encode` wrote ids (task 2.7).
- **Verification:** Decision 1 lists insert, remove, edit, counter, the whole-table `Reset` record (with `type_keys`, and tokens of held handlers restored from the old token map) and the noted-string push. `encode` writes through the journal, and the guard spans `batch()`. Tasks 2.1, 2.3, 2.4 and the tests of 2.7 cover the failing reset and the refused batch. Where the flush's guard opens is new finding RF12.

### ✅ Verified - RF4 A flush still walks every string of the session, so the proposal's main claim does not hold after the change
- **Severity:** Medium
- **Evidence:** Each batch scans the whole string table twice to find what to free: `sent.strings.values().filter(…)`
  and `sent.strings.retain(…)` (`encode.rs:568-576`). This is per flush and grows with the session, which is the
  cost the proposal sets out to remove ("these costs grow with the session", and the capability line "a call's cost
  follows what it writes, not the size of the session's tables"). It is not a copy, so the counted test in tasks 1.2
  and 5.2 will not see it, and the scenario "A one-hole dispatch copies no table" passes with it in place. The
  `retain` also has to change anyway: with private fields it must journal each entry it removes (RF3).
- **Recommendation:** Have the method that counts a string out note each entry that reaches zero, and have the free
  step visit only those (checking the count again, since the spec keeps a string that returns within the batch).
  Add it to tasks section 2, and count "table entries visited" as well as copied in the guard test, or add a bench
  case with many held strings.
- **Fix:** Fixed rather than narrowed: design decision 1a and task 2.8 replace the two whole-table scans with a
  journaled list of strings noted when their count reaches zero (or inserted unheld by `string_id`); the free step
  re-checks each and keeps freed ids sorted, so batches stay identical. The counted test counts string entries visited
  (tasks 1.2, 5.2) and the spec forbids visiting every string.
- **Verification:** Decision 1a and task 2.8 replace both scans with a journaled list of noted strings, re-checked in the free step, with the freed ids sorted. Checked against `encode.rs:568-576`: an unheld, unpinned entry can arise only from a count reaching zero or from `string_id` inserting it, both noted, and none outlives a batch, so the freed section is the same. The spec forbids the scan and the counted test counts entries visited (tasks 1.2, 5.2).

### ✅ Verified - RF5 The panic test the plan names cannot test table rollback
- **Severity:** Medium
- **Evidence:** `probe::panic_point()` is the first line of `Session::call` (`mod.rs:365`), before the copy of the
  tree is taken and before an engine exists (`mod.rs:366-375`). A panic there has written nothing, so the test in
  the design's risks ("A test panics a call through the existing `probe::panic_point` and checks the tables") and
  in task 2.3 passes whether or not the drop guard works. The spec scenario asks for "a call writes to the tables
  and then panics".
- **Recommendation:** Add a second probe that panics after a table write inside the call (after the first journaled
  write, or at a named point in `place.rs` `hold` and in `encode`), and use it for task 2.3. Run it for `dispatch`,
  `realize_item`, `flush` and `reset`, and check the tables, the journal length and the marks, then a later flush
  against the rebuild model.
- **Fix:** Added `probe::panic_after_writes(n)`, panicking on the n-th journaled write of a call. The test counts a
  call's writes and panics at several n, the last ones inside `encode` in `batch()`, for `realize_item`, `flush` and
  `reset`, checking tables, journal length and marks and a later flush against the rebuild model; `dispatch` writes no
  table, so its journal length is checked unchanged (design Risks, task 2.6).
- **Verification:** `probe::panic_after_writes(n)` panics on the n-th journaled write, up to writes inside `encode`, for `realize_item`, `flush` and `reset` (design Risks, task 2.6). `dispatch` writing no table matches the code: a handler's run only writes cells (`dispatch.rs:252`). The test's expectation for a panicking flush is right; the design's guard does not yet give it (RF12).

### ✅ Verified - RF6 Sparse hash sets put hashing on the flush's walk and make each item guard cost the number of marks
- **Severity:** Medium
- **Evidence:**
  - The proposal removes SipHash from maps keyed by ids the session hands out (hotspot 4), and decision 2 adds three
    hash sets keyed by slot ids and `CompRef`s, with no hasher named.
  - The flush reads the flags for every child of every slot it enters, twice: on entry (`flush.rs:139-143`) and in
    the "marked a computation it had already passed" check (`flush.rs:171-176`), and again per realized item
    (`items.rs:1485`). Under a `for` block with 10,000 rows and one marked row that is about 40,000 lookups in two
    sets. Today each is an index into a page.
  - "A clone of `Live` clones them, which costs the number of marks" is right, but the marks are not always a
    handful: `set_environment` marks every watcher of the root that reads a changed value (`mod.rs:457`,
    `live.rs:1124-1154`), and every guarded item step clones `Live` (`items.rs:999`), so a flush costs (items with
    work) x (marks). Today a guard costs the page pointers.
  - The design compares sparse sets with a flat bitset only. `live.rs` already has the third form: `Pages<T>`, used
    for `generations: Pages<u32>` (`live.rs:502`). Slot flags in a `Pages<u8>` beside the slots keep the clone at
    one pointer per page, cost a 256-byte copy with no reference counts on a write, and need no hash. That is still
    "marks outside the slot pages".
- **Recommendation:** Keep `marked` and `below` as two bits per slot in a `Pages<u8>`, and keep only the
  per-computation `Mark` in a small map, read only for a slot whose `marked` bit is set. If the sets stay, name a
  non-SipHash hasher for them, state that nothing iterates them to choose an order (batches must stay
  byte-identical), and add a bench case with many marks and many guarded items.
- **Fix:** Took the review's form: `marked`/`below` are two bits per slot in a `Pages<u8>` beside the slots (indexed
  reads on the flush walk, clone one pointer per page, 256-byte copy on write, no refcounts), and only per-computation
  marks sit in a `HashMap<CompRef, Mark, IdHasher>` read only for a marked slot. The design explains why over sparse
  sets and a bitset, states nothing iterates the map to choose order, and the bench gets a many-marks,
  many-guarded-items case (task 1.1).
- **Verification:** Decision 2 uses `flags: Pages<u8>` beside the slots and a `HashMap<CompRef, Mark, IdHasher>` read only for a marked slot, says why over sparse sets and a flat bitset, and states that nothing iterates the map to choose an order. Task 1.1 adds the many-marks, many-guarded-items bench case.
- **Owner decision (Bret, 2026-12-06):** The flag-page form is reversed. All mark storage moves to three maps that
  hold only what is marked (marked slots, slots with a marked slot below, each marked computation's mark by
  `CompRef`), with `IdHasher`, out of `Live` and into the session beside the tables, written through the same journal
  and guards. Why: with the marks journaled outside `Live`, neither a call's copy of `Live` nor an item guard's
  snapshot copies them, which removes the bulk case this finding raised (a `set_environment` marking many watchers
  made every guarded item step pay for every mark) without flag pages. The flush walk stays the only source of order;
  the cost is a hash lookup per child on the walk and journal entries in proportion to the marks, which task 1.1's
  bench measures. Design decision 2, Risks, tasks 3.1-3.4 and the spec delta are rewritten to match.

### ✅ Verified - RF7 Marks are cleared today by replacing a record, and the plan drops them only for a freed slot
- **Severity:** Medium
- **Evidence:** With `mark` a field of `Comp`, writing a record clears it without a line of code. Three places do
  so on a slot that stays: `Live::record` sets `comp.mark = Mark::Clean` (`live.rs:1095`); a healed realized item
  takes `realized.comp = Comp::default()` (`items.rs:1509`); `take_mark` replaces the mark (`flush.rs:229`). Design
  decision 2 and task 3.2 cover "a slot freed while marked" only. A mark left in the map after one of these makes
  the next flush fail with "A flush left a computation of a slot it ran marked" (`flush.rs:160-162`) or run a
  computation twice.
- **Recommendation:** In decision 2, list every place a mark is cleared (`record`, `take_mark`, a record replaced in
  place, `remove`) and give `Live` one method for it. Have `remove` drop the marks of all of the slot's computations
  before the slot is taken, since `computations(id)` reads the slot (`live.rs:947-960`). Add a debug check after a
  successful flush that all three sets are empty.
- **Fix:** Design decision 2 lists every clearing site and routes them through `Live::clear_mark`: `record`,
  `take_mark`, the healed item's `realized.comp = Comp::default()`, `forget` (with its call sites), and `remove`,
  which clears all of the slot's computations before the slot is taken and zeroes its flag byte. Debug assertions
  where computations are rebuilt and after a successful flush (task 3.2).
- **Verification:** Decision 2 and task 3.2 route `record`, `take_mark`, the healed item's record, `forget` and `remove` through `Live::clear_mark`, with debug checks where computations are built and after a flush. The `forget` call sites exist; after the merge of `feature/template-runtime` the three in `items.rs` are at 1115, 1158 and 1221 (the design says 1105, 1148, 1211), and other `items.rs` and `mod.rs` references are off by 10 to 20 lines. Worth a pass when the change is applied, not a finding.

### ✅ Verified - RF8 The plan does not say when a successful call commits its table writes
- **Severity:** Medium
- **Evidence:** "A guard undoes back to the call start when it is dropped without a commit" assumes success means
  the session takes the result. Three calls succeed and may discard the tree they got: `set_arguments` takes it only
  `if changed` (`mod.rs:405-408`), `realize_item` only `if new` (`mod.rs:497-500`), `release_item` only `if held`
  (`mod.rs:509-512`). Today that also discards the call's copy of the tables. With the tables written in place, a
  commit on success keeps table writes whose tree was thrown away.
  Also, `Session` derives `Clone` (`mod.rs:276-277`) and the tests tap handlers in a clone: the clone must copy the
  tables and the journal, or its next failed flush cannot go back.
- **Recommendation:** Tie the commit to the line that takes the tree (`self.now.live = live`), and undo in the other
  branch. State that a clone of a session copies the tables and the journal whole, and add a test: clone, fail a
  flush in the clone, compare both with the rebuild model.
- **Fix:** The commit is on the line that takes the tree: `set_arguments` if changed, `realize_item` if new,
  `release_item` if held, `dispatch`/`set_environment` on success, `flush`/`reset` after `batch()`; otherwise the
  guard undoes. `Session: Clone` copies tables and journal whole; test clones, fails a flush in the clone, compares
  both with the rebuild model (design decision 1, tasks 2.4, 2.5, 2.7).
- **Verification:** Decision 1 ties the commit to the line that takes the tree for each public call and undoes in the other branch; `Session: Clone` copies the tables and the journal. Tasks 2.4, 2.5 and 2.7 (existing item, unchanged arguments, a clone that fails a flush) cover it.

### ✅ Verified - RF9 The spec delta has a scenario that compares against the wrong session, and a build that the main spec does not define
- **Severity:** Medium
- **Evidence:**
  - "A failed flush undoes its table writes": "the next successful flush SHALL write the same batch a session that
    never ran the failed flush writes". A session that never ran the failed flush still holds the inputs that made
    it fail, so its next flush is the failing one. The session to compare with is one that never took the discarded
    inputs (`A failed call changes nothing`, main spec lines 1005-1016).
  - "the counted build SHALL report": the main spec has a *metered* build, whose counts must be the same in a second
    runtime and are recorded in the corpus (main spec lines 1139-1148). Counts of copied pages and table entries
    belong to this implementation. If they go into the meter report they break that requirement and the recorded
    reports; if they do not, the scenario names a build that does not exist. The existing home for such counts is
    `probe.rs` under `cfg(test)` (`probe::guard`, `probe.rs:113-125`).
  - "A one-hole dispatch copies no table": "only the slot pages the flush writes for the changed hole" leaves out
    the page the dispatch writes for the state cell.
  - The requirement's title, "A call copies only what it writes", and the capability line promise more than the
    body requires (see RF10).
- **Recommendation:** Compare with "a session that was never given the inputs the failed flush discarded". Replace
  "the counted build" with wording that does not name a build, such as "the call SHALL copy no entry of …", and say
  in the design that the test counts through `probe.rs`, outside the meter report. Add the dispatch's own cell page
  to the first scenario. Retitle the requirement to what it requires.
- **Fix:** Spec delta rewritten: the failed-flush scenario compares with a session never given the discarded inputs;
  no build is named ("neither call SHALL copy an entry of …"), and the design says the counts come from `probe.rs` in
  the test build, outside the metered report (which must stay unchanged); the one-hole scenario allows the page of the
  dispatch's state cell; the requirement is retitled "A call copies no id table and no slot page only to mark it",
  with SHALL on its first line, and the proposal's capability line narrowed to match.
- **Verification:** The failed-flush scenario compares with a session never given the discarded inputs; no build is named and the design puts the counts in `probe.rs`, outside the metered report, which the requirement now says stays the same; the one-hole scenario allows the state cell's page; the title and the proposal's capability line say what the body requires. `openspec validate --strict` passes.

### ✅ Verified - RF10 Other whole copies made on every call are neither fixed nor listed
- **Severity:** Low
- **Evidence:** The non-goals name the kept store and the node runs "if profiling … shows the same pattern". The
  code shows it without profiling, and shows more:
  - `self.caches.clone()` on every call (`mod.rs:372`) copies four hash maps whole: `streams`, `derived`, `props`,
    `captures` (`engine.rs:955-962`).
  - The kept store is copied whole by every keeping call (each flush, each `realize_item`): `call` holds a second
    `Arc` to it (`mod.rs:69`) and then calls `Arc::make_mut` (`mod.rs:84`).
  - `free: Arc<Vec<Id>>` is copied whole by the first slot a call inserts or removes (`live.rs:659`, `live.rs:690`),
    `items_free` likewise (`live.rs:598-613`), and `runs` by the first allocation and by `batch` (`place.rs:68`,
    `mod.rs:119`).
  - The header of `live.rs` (lines 9-11) still says a call copies the slot vector and each shared table.
- **Recommendation:** List these in the design's non-goals with their lines, have the counted test report them so
  the bench shows what is left, and name them in task 5.5 for `specs/future.md`. The free list and the caches are
  small fixes and may be worth doing in this change. Update the `live.rs` header in task 2.1.
- **Fix:** The design's non-goals now list each remaining copy with its lines as an explicit follow-up: the per-call
  `caches.clone()` (program-sized), the kept store's whole copy by each keeping call (largest, first follow-up),
  `free`/`items_free`, and `runs`. The counted test reports them (task 1.2), task 5.5 records them in
  `specs/future.md`, and task 2.1 updates the `live.rs` header.
- **Verification:** The non-goals list the cache clone, the kept store, the free lists and the node runs with their lines as follow-ups, the counted test reports them (task 1.2), task 5.5 records them in `specs/future.md`, and task 2.1 updates the `live.rs` header. Leaving them out of this change is the owner's call and is stated plainly.

## New Findings Discovered During 2026-12-06 07:08 Verification

### ✅ Verified - RF11 The rewritten scenario "A computation that verifies copies only its own page" still names a record that cannot hold
- **Severity:** Medium
- **Evidence:** The WHEN is "`set_environment` changes a root value that a computation read … and the next flush
  finds that the computation's record holds". A computation that read a root value holds an `Input::Root` for it,
  and `input_holds` returns `Stale` when that value's revision is newer than the record's (`kept.rs:658`), which
  `change_roots` has just made true (`kept.rs:124-133`). So the record of a direct reader of the changed value never
  holds: it runs, and `record` writes its page for a real reason. The cases where a `Check` mark verifies are others
  (`reads_any`, `live.rs:1160-1172`, and `input_holds`): the computation read the value under a provide of its place
  that sets it, so its input is an `Input::Override` whose lookup still gives the same value; or it holds an edge to
  a kept result (`Input::Edge`, or `Input::Root` with edges) and a different root value changed. The example in RF1's
  recommendation was loose in the same way.
- **Recommendation:** Word the WHEN as one of the cases that verify, for example: "`set_environment` changes a root
  value `theme`, and a computation that reads `theme` under a `provide` that sets it is marked to be checked; the
  next flush finds its record holds". Use the same case in task 3.3.
- **Fix:** The scenario's WHEN is now a case that verifies: `set_environment` changes root value `locale`, and a
  computation that did not read `locale` but holds an edge to a kept result that did not read it either is marked to
  be checked and found to hold. Decision 2 says why a direct reader never verifies (`kept.rs:124-133`, `kept.rs:658`)
  and names the two cases that do (edge to a kept result when another root value changed; an override read under a
  `provide` above). Task 3.3 tests both.
- **Verification:** The WHEN now names a case that verifies: `locale` changes, and a computation that did not read it holds an edge to a kept result that did not read it either. `reads_any` marks any record with an `Input::Edge` (`live.rs:1165`), and `edge_holds` finds the edge valid when the variant validates and last changed at or before the record's revision (`kept.rs:746-757`), so the record holds and only `comp.verified` is written. Decision 2 explains why a direct reader never verifies and names both cases that do; task 3.3 tests both.

### ✅ Verified - RF12 A flush guard opened at the last flush makes a panicking flush undo more of the tables than of the tree
- **Severity:** Medium
- **Evidence:** Decision 1 says "A failed `flush` or `reset` opens its guard at length `0`, the last successful
  flush, so dropping it is the same step that `fail_flush` takes". A flush cannot know it will fail, so this means
  every flush and reset guard opens at `0`. A panic then drops the guard and undoes the tables to the last flush,
  while nothing restores the tree: `fail_flush` does not run on a panic, and `now` stays as it was before the call
  (`mod.rs` `Session::call`, and the test `a_call_that_panics_leaves_the_session_as_it_was`). The design's own
  answer says `realize_item` writes string counts and held handlers between flushes. After such a call, a panicking
  flush leaves a tree that holds the realized content and tables that no longer count its strings or hold its
  handlers. That contradicts the spec scenario "A panicking call leaves the tables" (equal to what they held before
  the call) and task 2.6 ("as before the call").
- **Recommendation:** Open every guard at the journal's current length, the call start. On an error from `flush` or
  `reset`, have `fail_flush` undo the journal to `0` in the same step that restores `flushed`. A panic then undoes
  to the call start, as the spec and task 2.6 ask. Make the task 2.6 test run a `realize_item` before the panicking
  flush, so the two points differ.
- **Fix:** Every guard, a flush's and a reset's too, opens at the call start; on an error from `flush` or `reset`,
  `fail_flush` undoes the journal to `0` in the same step that restores `now` from `flushed`. A panic undoes only to
  the call start, matching the spec scenario and task 2.6 (design decision 1, task 2.5). The task 2.6 test runs a
  `realize_item` before the panicking `flush`/`reset`, so the two positions differ. Also refreshed the `items.rs` line
  references in design.md and tasks.md after the merge (+10 from line 805); the `mod.rs` and other references were
  checked and still hold.
- **Verification:** Decision 1 and task 2.5 open every guard at the call start, and `fail_flush` undoes the journal to `0` in the step that restores `now` from `flushed`, so an error goes back to the last flush and a panic only to the call start, with tables and tree in step both ways. This matches the spec scenario "A panicking call leaves the tables". Task 2.6 and the design's risks run a `realize_item` before the panicking `flush` and `reset`, so the two positions differ. The refreshed `items.rs` references match the code (`forget` at 1115, 1158, 1221).

## New Findings Discovered During 2026-12-06 Check of the All-Maps Marks Update

Checked `e3fa6c22` (and the `StreamTables`/`HandlerTable` split of `ae0fba4a` where it touches the marks): design
decision 2, the guard text of decision 1, Risks, tasks 1.2, 2.5, 2.6, 3.1-3.4 and 5.2, the spec delta, the
proposal's bullet and the owner note under RF6, against `live.rs`, `flush.rs`, `items.rs` and `mod.rs`.

What holds:
- **Item guard.** A failed step restores `Live` from its snapshot and undoes the marks from the journal to the
  length it recorded. Both go back to the same point, as `*live = snapshot` does for both today (`items.rs:1009`,
  the restore below it). A whole-call error skips the step's undo and the call's guard undoes everything, as today.
- **Failed dispatch, discarded result, panic.** The guard holds `&mut Marks` and undoes to the call start. Today
  the same marks go with the discarded copy of `Live`, so the behaviour is the same.
- **`set_environment`.** Its marking moves inside the guard; if the `set_arguments` call after it fails
  (`mod.rs` `set_environment`), the marks are undone with it, as the marked copy is dropped today.
- **Failed flush.** `fail_flush` undoes the journal to `0`, which restores the marks of the last successful flush or
  of `start` by mechanism. Every mark since comes from an input the failure discards (`Engine::write`,
  `mark_watchers`, `mark_slot` in `realize_item` and `release_item`).
- **Order.** `visit`, `visit_item`, `holds_mark` and the three internal checks ask about the slot the walk is at
  (`flush.rs:119-181`, `items.rs:1495`); none needs to iterate a map.
- **Slot reuse.** `Live::remove` has one caller (`flush.rs:1438`), so one `free_slot` covers it; it clears first, and a rollback puts the slot back from the snapshot and
  the marks back from the journal.
- **Clone and rebuild model.** `Session: Clone` copies the marks (task 2.5, 3.3); `rebuilt` reads only states and
  item seeds from the tree and starts a session of its own.

### 🟡 Fixed - RF13 The spec delta names the handler tables two ways and puts the failed-dispatch scenario under a requirement that says nothing of marks
- **Severity:** Low
- **Evidence:**
  - Decision 0 and task 2.0 say "token table" becomes "handler table" in the specs, and the MODIFIED requirement
    does so. The ADDED requirement in the same delta still says "the held-handler table or the token table", and its
    scenarios say "the stream, handler or token tables" and "the token table and the held-handler table".
  - The scenario "A failed dispatch leaves no marks" is added to `The engine mutates only caches it can rebuild`,
    whose text is about what a session may mutate and lists the caches without the marks, which now sit outside the
    live tree. The rule the scenario tests is in the ADDED requirement ("The tables and the marks SHALL be
    restored for a failed call…").
  - The scenario "A panicking call leaves the tables" checks the tables only, while the requirement and task 2.6
    also restore the marks.
- **Recommendation:** Use one name in the ADDED requirement and its scenarios ("the handler table", or "the handler
  table's held handlers and tokens"). Move "A failed dispatch leaves no marks" under the ADDED requirement, and add
  "the marks" to the caches the MODIFIED requirement lists. Add "and its marks" to the panicking-call scenario.

- **Fix (2026-12-06):** The ADDED requirement and its scenarios say "the handler table" throughout; "A failed dispatch leaves no marks" moved under the ADDED requirement; the panic scenario covers the tables and the marks.

## Questions
- Should the dispatch's stale-token check and the engine's `held` lookup (`mod.rs:576-585`, `dispatch.rs:20-27`) stay
  two lookups, or does the move of the tables into the session make one of them enough?
- Is a session expected to take many inputs with no flush? The journal then grows until the next flush, as `inputs`
  does today. `realize_item` is the call that writes tables between flushes.

## Summary
- Check of the all-maps marks update (`e3fa6c22`), 2026-12-06: the update is verified against the code. Journal and
  guard coverage of the marks (item guard, failed dispatch, failed flush, panic), ordering, slot reuse, clones, the
  rebuild model and the flush's internal checks all hold. One Low finding, RF13, is open: wording in the spec
  delta. It does not block implementation. `openspec validate speed-up-session-calls --strict` passes.
- Owner decision 2026-12-06: RF6's flag pages reversed; all marks move to journaled maps in the session beside the
  tables (see the note under RF6).
- Verification 2026-12-06 (second round): RF11 and RF12 verified. All twelve findings are verified, none is open,
  and no new finding was found. The plan is complete enough to implement. `openspec validate
  speed-up-session-calls --strict` passes.
- Fix round 2026-12-06 for RF11–RF12: the scenario names a record that verifies, and every guard opens at the call
  start with `fail_flush` undoing to the last flush; `items.rs` references refreshed after the merge.
- Verification 2026-12-06 07:08: RF1–RF10 verified against the revised proposal, design, tasks and spec delta and
  the code after the merge of `feature/template-runtime`. Two new findings, RF11 and RF12 (both Medium), are open:
  a scenario's wording and where the flush guard opens. Both are small edits to the plan; nothing else blocks
  implementation. `openspec validate speed-up-session-calls --strict` passes.
- Fix round 2026-12-06 for RF1–RF10: all ten findings fixed in the plan files; both review questions answered in
  `design.md` ("Questions answered").
- The direction is right and matches the code: the item guard in `items.rs:992-1054` already keeps the tables out of
  its snapshot and undoes them from a log, so the journal extends a pattern that is tested. The rebuild model
  (`rebuilt`, `Engine::fresh`), `set_environment`'s marked copy and the type-key vector raise no problem.
- Original review (superseded by the verification above): the plan was not complete enough to implement safely. Before work starts: fix the spec scenarios (RF1, RF9),
  decide the token and handle tables (RF2), and write down the journal's full set of writes with `reset`, `encode`
  and the commit point (RF3, RF8). RF5 and RF7 are tests and call sites the tasks miss. RF4 and RF6 decide whether
  the measured gain holds for large sessions.
- 10 findings: 1 High, 8 Medium, 1 Low.
- Fix 2026-12-06 for RF13 (spec wording), applied by the coordinator; a wording-only change.

## New Findings Discovered During 2026-12-06 23:45 Implementation Review

**Reviewed code:** commits `a000d6bf`, `899735da`, `17243d1b` against `origin/feature/template-runtime`:
`crates/nx-ir-runtime/src/session/` (`tables.rs`, `rollback.rs`, `mod.rs`, `flush.rs`, `items.rs`, `place.rs`,
`encode.rs`, `engine.rs`, `dispatch.rs`, `live.rs`, `probe.rs`), `crates/nx-api/examples/session_bench.rs`,
`specs/future.md`, and the change's `design.md` (Measurements, Deviations) and `tasks.md`.  
**Tests run:** `cargo test -p nx-ir-runtime` (and `--features metered`), `-p nx-value-stream`, `-p nx-ffi`,
`-p nx-api`: all pass.

Checked and found sound: every write to `StreamTables`, `HandlerTable` and `Marks` goes through a `Journaled`
method that records its undo (the fields are private to `tables.rs`); each undo record is exact under LIFO order
(`Hold` reused or new, `Release` with the `released` pop, `Freed` split, `Sent` with and without a held handle,
`Reset` restoring held tokens from the old token map); the commit points match the design (`set_arguments` if
changed, `realize_item` if new, `release_item` if held, `dispatch` on success, `set_environment`, and `flush`/
`reset` after `batch()`); `fail_flush` restores `now` and undoes to `0` together; the item guard undoes marks and
tables to its recorded position; `free_slot` clears a slot's marks before the id can be reused; no map iteration
drives order or output (`Reset` undo iterates the old token map, but only to set per-handle tokens); the
noted-strings list frees exactly the strings the old full scan freed (every count-0, unpinned string is noted by
the transition that made it so); handle reuse waits for `free_released` after `encode`; `Session: Clone` copies
the journal so a clone can undo its own failed flush. The counted test measures what it claims, and the bench
numbers are plausible for removing a 6,019-entry copy per flush. Deviations 1–8 are acceptable; deviation 4 (an
unheld handle gets a token with no map entry) gives the same dispatch result as before (stale) and changes no
batch.

### ✅ Verified - RF14 A panic inside the free step loses the noted-strings list, so the guard does not restore the tables
- **Severity:** Low
- **Evidence:** `tables.rs:470` takes `stream.noted` with `std::mem::take` before anything is journaled, then the
  loop pushes a `Record::String` for each removed string (`tables.rs:484`), and the `Record::Checked(noted)` that
  would give the list back is pushed only after the loop (`tables.rs:487`). A panic at one of the loop's writes
  (which `probe::journal_write` raises after `push`, `tables.rs:362-366`) unwinds with the taken list still in a
  local, so `undo_to` restores the removed strings but leaves `noted` empty. Those strings are then never visited
  by a later free step: they stay in the string table and their ids are never freed in a batch. That breaks the
  invariant `push` documents ("a panic here leaves a journal that undoes the write"). Confirmed with a temporary
  test (not committed): a `Journaled` with one noted string, guard opened, `panic_after_writes(1)`,
  `free_strings()`; after the unwind `noted.len()` is 0, not 1. `rollback.rs:214` panics only at writes
  `1, 2, w/2, w-1, w`, none of which lands inside the free loop in the tested calls, so
  `a_call_that_panics_after_writes_leaves_the_tables_and_the_marks` does not see it, although its doc
  (`rollback.rs:241-244`) says "wherever the panic falls". No non-probe panic is likely in that loop, so the impact is
  a hole in the guarantee and in the test, not a bug a host meets today.
- **Recommendation:** Journal the take before the loop: push `Record::Checked(noted.clone())` (or take the list
  through a record first and iterate a clone of the `Arc`s) so that every later record undoes on top of it, or
  iterate `&self.stream.noted` and take it only after the loop with the `Checked` push. Add a unit test in
  `tables.rs` like the one above, and in `panics_leave_the_tables` panic at every write from `1` to `w` for at least
  the flush case (or at the writes recorded by the free step), so the test matches its doc.

- **Fix (2026-12-07):** `free_strings` leaves the noted list in the tables while it removes the strings and takes
  it only after the loop, with the `Checked` record pushed straight after the take, so every write of the step
  undoes. `tables.rs` has the unit test `a_panic_inside_the_free_step_leaves_the_noted_strings`, which panics at
  each write of a free step of three strings. `panics_leave_the_tables` now panics at every write from `1` to `w`
  of each of the four calls, so the test's doc holds.

- **Verification:** `free_strings` (`tables.rs:466-495`) now iterates the list in place and takes it with
  `Record::Checked` only after the loop, so every record pushed before the take undoes on a list that is still whole,
  and a panic at the `Checked` push undoes that record first. No write in the loop changes `noted`. The new unit test
  `a_panic_inside_the_free_step_leaves_the_noted_strings` panics at each of the 4 writes and compares the whole
  tables; the same case failed before the fix in my earlier probe. `panics_leave_the_tables` now panics at every
  write `1..=w`, so its doc holds. The doc comment it rewrote is one 172-character line (RF16).

### ✅ Verified - RF15 `render_once` never commits its guard, so every call undoes the whole build's journal before dropping it
- **Severity:** Low
- **Evidence:** `mod.rs:1028-1040` (`render_once_reported`) opens `tables.guard()` on a fresh `Journaled`, runs the
  build and `batch()`, and returns without `guard.commit()`. `TablesGuard::drop` (`tables.rs:958-970`) then runs
  `undo_to(0)` over every record of the build (a hash insert or remove per string count, string id, type, template,
  handler and token), only for the tables to be dropped right after. Before this change the tables were simply
  dropped. `start` and `rebuilt` commit (`mod.rs:374-381`, `mod.rs:741-748`), so the one-shot path is the only one
  that pays. It is the ordinary render the session-versus-ordinary validation and hosts' one-shot renders use; the
  output is unchanged, only the cost.
- **Recommendation:** Call `guard.commit()` after `batch()` in `render_once_reported`, as `start` does (the tables
  are dropped with the function either way). Optionally note in `TablesGuard`'s doc that an uncommitted guard
  undoes its whole journal on drop, so a caller that throws the tables away should commit.

- **Fix (2026-12-07):** `render_once_reported` commits its guard after `batch()`, and `TablesGuard`'s doc says an
  uncommitted guard undoes its writes on drop, so a caller that throws the tables away commits.

- **Verification:** `render_once_reported` commits after `batch()` (`mod.rs:1041-1042`), before the mirror check,
  so its drop no longer undoes the build; the tables are dropped with the function either way. `TablesGuard`'s doc
  says so. The `debug_assert!` in `TablesGuard::drop` (`tables.rs:966-974`) fires on a still-borrowed cell except
  while unwinding, which avoids a double-panic abort. Tests pass: `cargo test -p nx-ir-runtime` (plain and
  `--features metered`) and `cargo test -p nx-value-stream`.

## New Findings Discovered During 2026-12-07 00:30 Verification

### ✅ Verified - RF16 The rewritten doc comment of `panics_leave_the_tables` is not wrapped
- **Severity:** Low
- **Evidence:** `rollback.rs:195` is one 172-character `///` line ("Runs `call` on clones of `session`, panicking
  at each of its journaled writes in turn, and checks each time ..."). AGENTS.md asks for doc comments wrapped at
  120 characters, and the rest of the file wraps at 100.
- **Recommendation:** Re-wrap the comment to the file's width.
- **Resolution:** Re-wrapped to three lines at the file's 100-character width (comment-only change).

### Summary of the implementation review
- The implementation matches the design and its deviations. Rollback is correct at every commit point I traced
  (failed, discarded, panicking and failed-flush calls, nested item guards, reset), the journal has no write that
  skips it, slot reuse inherits no mark, handle reuse waits for the batch, output order comes from the tree walk
  only, and all five test suites pass, with the metered build too.
- Two Low findings, no blocker: RF14 (a panic inside the free step loses the noted list, and the panic test's
  sample points miss it) and RF15 (`render_once` undoes its whole build journal for nothing).
- Not a finding but worth a line: `TablesGuard::drop` returns silently when the cell is still borrowed
  (`tables.rs:962-964`), which would leave the session with empty default tables. No current path keeps a borrow
  past the guard, so a `debug_assert!` there would be enough to keep it that way.
- Task 5.4 (fiddle presets on BretPC) and 6.1 (archive) remain open as `tasks.md` says.
- **Fixes (2026-12-07):** RF14 and RF15 are fixed, to be verified. `TablesGuard::drop` now has the
  `debug_assert!` for a cell still borrowed (it holds off while the thread is unwinding, where a second panic
  would abort).
- Verification 2026-12-07 00:30: RF14 and RF15 verified against `825065b7`, with the `TablesGuard::drop`
  `debug_assert!`; all three test runs pass. One new finding, RF16 (Low): a doc comment left unwrapped. Nothing
  blocks the change.
