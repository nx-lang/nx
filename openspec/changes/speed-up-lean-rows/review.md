# Review: speed-up-lean-rows

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/typescript-ir-runtime/spec.md` (at d9e5f6ee), against the evidence
`lean-live-tree/profile-2026-12-14.md` (project files) and `packages/web/bench/jfb/results/2026-12-14-mac-steps.md`.  
**Reviewed code:** `runtime/typescript/src/session/flush.ts` (`rerunFor`, `sameRows`, `sameKey`, `write`, `adjust`, `changedAt`),
`place.ts` (`runFor`, `matchKeys`, `buildRow`, `newComponent`, `folds`, `componentFragment`, `runProp`, `exactProp`), `live.ts` (slot
types, `LevelW`, `cloneSlot`, `cloneLevel`, `buildInto`, `addLevel`, `depthOf`), `lean.ts` (`aliasesOf`, `originOf`), `engine.ts`
(`record`, `recheck`, `shortcutCheck`, `foldBounds`), `test/session-shortcuts.test.mjs`, `bench/steps.mjs`. This is a spec review: no
implementation exists yet. The Rust engine was not read line by line: the TypeScript general path already matches Rust's goldens, so
the append shortcut was checked against the TypeScript general path.

**Scope change after the review (2026-12-14).** The owner moved D5 (select-all-props) to *Later*,
made D3's fewer objects per level and D4's direct record for the exact prop conditional on a
measured bar, and resolved open questions 3 and 7. The task groups after 4 were renumbered (old 6
to 9 are now 5 to 8). Task numbers below are those of the reviewed version.

## Findings

### 🟡 Fixed - RF1 D2 writes a splice even when the new rows hold no items, where the general path writes nothing
- **Severity:** High
- **Evidence:** The general path pushes the insert splice only when `insert.length > 0` and calls `changedAt` only when
  `changes.length > 0` (`flush.ts:906-924`). `changedAt` writes a `root` op under the root and marks a realized item dirty even for an
  empty change list (`flush.ts:1342-1356`). D2 step 3 said "write one splice" without a condition, so rows with empty bodies (a row
  that is one false `if`) would add an op to the batch.
- **Recommendation:** No splice and no `changedAt` when the new rows give no refs; a spec scenario and a test.
- **Fix:** D2 steps 3 and 4 rewritten; proposal bullet; delta spec sentence and scenario "Appended rows that hold no items"; task 2.5.

### 🟡 Fixed - RF2 D2 does not say how the block is written, and a push onto the old `rows` list would corrupt undo
- **Severity:** Medium
- **Evidence:** `cloneSlot`'s default case is a shallow copy (`live.ts:780`), so a block of an older generation and the journal share
  the `content.rows` list; the general path always assigns a new list (`flush.ts:917-920`). "Builds no … table" invites an in-place
  push. The design also did not name `adjust` and `changedAt`, which carry the level, realized-item and root cases.
- **Recommendation:** State a new `rows` list through `writableBlock`, `len`, `listed`, `adjust`, `changedAt`.
- **Fix:** D2 step 3 and the paragraph after step 4.

### 🟡 Fixed - RF3 D2's equivalence rests on three facts it does not state, and its check is not well defined
- **Severity:** Medium
- **Evidence:** (a) With a repeated key the general path's table would match a new position to an old row (`flush.ts:794-803`); it is
  safe only because `runFor` refuses a repeat first (`matchKeys`, `place.ts:399-420`). (b) Skipping the index write needs the index
  cell to hold the position. (c) The shortcut reads `block.len`; the general path sums `rowLen`. Also "computes the general path's
  change list for the same rows" cannot rerun the general path, which writes cells and builds rows (counts items, charges iterations).
- **Recommendation:** State the three facts; split a pure planner out of `rerunFor`; check changes, rows and length against it, and
  assert (b) and (c).
- **Fix:** D2 "The shortcut rests on three facts", the rewritten check paragraph, tasks 2.1 and 2.3. With these, repeated keys, changed
  items, failed rows, realized items, reload, undo and a list under a level all give the general path's output.

### 🟡 Fixed - RF4 The "0.9 ms per 1k-row append" is not in the cited profile, and the append goal could not be failed
- **Severity:** Medium
- **Evidence:** The profile has no append split (its only 0.9 ms is GC on create). The Mac steps bound the re-check plus the old keys'
  evaluation at 2.67 - 2.19 = 0.48 ms, about 0.02x of the 23.3 ms row, and part of that stays in `runFor`. "Improves toward 1.05x"
  names no number. D2 also takes the same time off both columns, so it cannot move Gate 2's append ratio.
- **Recommendation:** Correct the figure; give the goal a number; say Gate 2's append depends on D3 and D4.
- **Fix:** Proposal item 1, design *Context*, *Goals* (1.08x and 0.25 ms, proposed), D2's last paragraph, open question 5, task 1.2.
  The numbers need the owner's yes.

### 🟡 Fixed - RF5 D3's heap target counts savings the gate's `RowView` cannot take
- **Severity:** Medium
- **Evidence:** `RowView` declares two props; its alias reads the row's own item cell (`lean.ts:334-375`, census `aliases: 1000`), so
  the `aliases` list differs per row and cannot be shared, and "a level with one prop and one plain computation" is not this level
  (`place.ts:1475-1502`). The gate needs 6.27 to 6.03 MB, about 243 B a row; the candidates left give about 180 to 240.
- **Recommendation:** Budget the candidates against 243 B before building; put a shortfall to the owner.
- **Fix:** D3 "Fewer objects per level" rewritten with a table; risk added; open question 7; tasks 1.4 and 3.5; proposal bullet.
- **Later:** On 2026-12-14 the owner made these candidates conditional (at least 100 B a row each). A heap miss is reported, and the
  change is not widened (open question 7, resolved).

### 🟡 Fixed - RF6 D3's "`levels` is never `undefined`" contradicts the code and would change every inline instance
- **Severity:** Medium
- **Evidence:** `InstanceW` and `ComponentW` already hold `levels: undefined` in their literals (`live.ts:436-441, 518`); only the
  reserved literal lacks it (`place.ts:1366-1369`). `levels === undefined` is what separates level numbers from own-part numbers
  (`live.ts:1545, 1633, 1643, 2002`). A marker there risks numbering, the one thing D3 must not touch. The `held`/`made` markers
  were "where the readers allow", with no test of when.
- **Recommendation:** Only the reserved slot changes; keep `undefined` for no levels; markers only for a field the D1 trace names.
- **Fix:** D3 suspects and rule; tasks 3.1 and 3.3.

### 🟡 Fixed - RF7 D4's cached fold decision ignores the fold bounds
- **Severity:** Medium
- **Evidence:** `folds` reads `engine.foldBounds` (`place.ts:1407-1423`), which is process-wide and lowered by session scripts
  (`engine.ts:704-716, 1237`), while `Statics` outlives a session. A decision cached per declaration, node and capture count would be
  stale in the `foldBounds` scripts or after them.
- **Recommendation:** Use the cache only under `FOLD_BOUNDS`, with a metered comparison.
- **Fix:** D4 `folds` bullet; task 4.1; proposal bullet.

### 🟡 Fixed - RF8 D4's "depth from the level below" has nothing to read and no gain on the gate rows
- **Severity:** Medium
- **Evidence:** `LevelW` holds no depth (`live.ts:588-625`); `depthOf` walks (`live.ts:2150`). The gate's level is the first on a new
  reserved slot (`place.ts:1364-1370`), so there is no level below it, and a depth field would add heap to every row against D3.
- **Recommendation:** Walk once per loop build and carry it, or drop the item if the profile shows it is small.
- **Fix:** D4 `depthOf` bullet; task 4.3; proposal bullet.

### 🟡 Fixed - RF9 The `rowprop` goal cannot be judged by D6
- **Severity:** Medium
- **Evidence:** "Back to `main`'s time" has no tolerance, and D6 ran `steps.mjs` only for the base and the change, not `main`.
- **Recommendation:** Run `main` in the same session; set a tolerance.
- **Fix:** *Goals* (1.03x of `main`'s least, warm and cold), D6 step 2, tasks 5.3 and 8.2.
- **Later:** Moot since 2026-12-14: D5 moved to *Later*, with its goal, tasks and `main` run.

### 🟡 Fixed - RF10 The append tests are too thin, and the required count is met by any first build
- **Severity:** Medium
- **Evidence:** The shortcut's condition holds for a build from no rows, so "require appended reruns" passes with no real append. The
  unit test listed four cases and none of: empty rows, a repeated key, a list under a level, a realized item, a failing row, undo,
  reload. No task covered a script set that never appends.
- **Recommendation:** Count appends onto held rows; list the cases; add a script if none reaches it.
- **Fix:** D2 check paragraph; tasks 2.4 and 2.5; delta spec ("SHALL fail if no script appended to a list that held rows", scenario
  "An appended key that repeats").

### 🟡 Fixed - RF11 "A shortcut of this kind" in the delta spec does not say which shortcuts must be checked
- **Severity:** Low
- **Evidence:** The sentence follows the exact-hole and reference-equality allowances, which have no general-path check.
- **Fix:** Now "That append shortcut SHALL be checked against the general path's plan".

### 🟡 Fixed - RF12 Task order: owner decisions and intermediate test runs
- **Severity:** Low
- **Evidence:** 1.1, 1.6, 6.4 and 8.3 depend on open questions 1, 2, 4 and 5 with no task to get the answers; conformance ran only
  in group 6; 3.1 to 3.3 were unconditional though D1 makes them depend on the trace. D4's direct record did not say it keeps the
  mark and the links of `engine.record` (`engine.ts:1661-1672`).
- **Fix:** Tasks 1.0, 2.1, 3.1, 3.5, 4.4; D4 record bullet.

### ✅ Verified - RF13 The scenario "A shortcut that differs from the general path fails the test" has no way to be exercised
- **Severity:** Low
- **Evidence:** Nothing plants a wrong shortcut, so the scenario holds by reading the code only. The existing held-fragment and
  exact-prop checks have the same property.
- **Recommendation:** Either a metered-only fault switch that makes the shortcut write a wrong splice once, or accept it as it is for
  the other two checks. Left for the owner; not fixed.
- **Fix:** Built with RF-C1 (`ccd5c4da`): the metered-only switch `$session.setAppendFault(offset)` moves the shortcut's splice.
- **Verification:** (2026-12-15 05:56 pass) `session-append` plants it through a reload and a flush, and `session-shortcuts` runs
  `lean-live-tree/main.nx--Listing` with it and requires the check's error named by the step; both pass, and the guarded bundle
  holds none of the switch.

## Questions
- Open question 5: are 1.08x React on append and 0.25 ms off the inline append step the right numbers for the append goal? D2's ceiling
  is about 0.5 ms of a 2 ms gap.
- Open question 7: resolved 2026-12-14. A heap miss is reported to the owner; the change is not widened.
- RF13: is a planted-fault switch for the shortcut check wanted?

## Summary
- D2 is sound once it omits the empty splice, writes a new row list and states the three facts it rests on; with them it gives the
  general path's batch, fuel and meter in every case examined.
- D3's shape work does not touch numbering as rewritten. Its heap target is at the edge of what is reachable without the merged prop
  entry, and its deopt mechanism is still an inference that task 1.3 must confirm.
- D2 cannot bring append near 1.05x React (ceiling about 0.02x) and does not move Gate 2's append ratio.
- 12 of 13 findings fixed in the artifacts; `openspec validate speed-up-lean-rows --strict` passes.

## New Findings Discovered During 2026-12-15 00:56 Review

**Scope of this pass.** The implementation, `git diff c83fd616...35e64971` without the OpenSpec folder: `flush.ts` (`planRows`,
`appended`, `appendRows`, `checkAppended`), `live.ts` (`LevelW`'s field form, `part*` accessors, `insertReserved`, `newRecord`),
`place.ts` (`folds`, `startsChain`, `recordExact`, `checkExactRecord`, `start`), `lean.ts` (`aliasSlots`, `buildPosition`),
`engine.ts`, `session.ts`, `test/session-append.test.mjs`, `test/session-shortcuts.test.mjs`, `bench-jfb.mjs`, and *As built*.

**What was run.** `pnpm test` in `runtime/typescript` (green; 208 of 208 scripts, 45 appended reruns and 3,402 direct records
checked) and in `packages/web` with `CHROME` set (6 of 6); the replay of the 804 Rust stress scripts and `session-shortcuts` over a
quarter of them (36 appended reruns, 4,510 direct records). `node build.mjs` gives the committed `dist`. No golden and no Rust file
is in the diff. The bundle sizes of part 5 were measured again and agree (+1,242 B gzipped, guarded).

**Probes, not committed.** (a) A differential run of this build against the base's committed `dist` on a program of folded
components with 0, 1, 2, 3 and 5 props, aliases, a default, three literal props in one computation, chains of two and three levels,
in ten keyed lists, over append, change, select, remove, clear, undo and reload scripts, also with the fold bounds lowered and put
back between sessions of one prepared program (so the statics' fold answers are reused after a lowered run): every batch, failure,
fuel count, meter report and `$session.dump` equal, 290 appended reruns and 490 direct records checked. (b) A count of the level
forms the session scripts reach: field-form levels of every count pattern in use (one and two props, with and without aliases), wide
levels, copies of both, and the change from the field form to the wide one (three times). So the storage of 3.5 is held to Rust's
goldens in both forms.

**Read and found sound.** `appendRows` writes what the general path writes for the same input: the same writes in the same order,
the same `buildRow` calls, a new `rows` list (the old one is copied), no `changedAt` for no refs, and `before` read from a `len`
no build changes (`adjust` is called by reruns only; the first build of a nested loop is `place.ts`'s, with no `adjust`).
`insertReserved` leaves the slot `insert` and `addLevel` left. `recordExact` leaves `Engine.record`'s record, mark and readers for
a computation that holds `NO_COMP`. `chainStarts` and `aliasSlots` live in a program's `Statics` (a reload's program has its own),
and the first is used only under `FOLD_BOUNDS`.

### ✅ Verified - RF14 *As built* understates what 3.5 costs under the forced GC, and does not put the choice before the owner
- **Severity:** Medium
- **Evidence:** Part 3's own table: create after the forced GC is 37.8 ms on the base, 25.0 with 3.1 and 38.9 with 3.1 and 3.5,
  and the marks go from a median of 4 back to 40. That is all of 3.1's create gain, where the text says "3.5 trades part of 3.1's
  create gain". Gate 2's create row is measured under that GC, and heap is the one part of gate 2 the design already expects to miss.
  The 100 B bar is cleared in Node only (147 to 159 B); the same part says Chromium, where the gate runs, saves about half. A level
  with more than two computations (two props and a handler, for one: most of the wide levels the session scripts build) is stored wide
  and is heavier than on the base (`LevelW` 120 to 164 B, and the `wide` object), which no part says. 3.5 is also the likely cause
  of the `rowprop` cold regression and +607 of the +1,242 B. *Left for the owner* lists the fallback, the bundle and `rowprop`, but
  not whether 3.5 stays.
- **Recommendation:** Say it plainly in part 3 and add the choice to *Left for the owner*: keep 3.5 with the fallback (open
  question 6), keep it without, or take it out (which also brings the bundle under budget). No code change in this review.
- **Fix:** `design.md` part 3 now says 3.5 gives back all of 3.1's create gain under the forced GC, with the numbers, that Chromium's saving is about 75 B a row (under the bar there), and that a wide level is heavier than on the base; *Left for the owner* has the choice for 3.5 with what speaks for and against it. No code changed: whether 3.5 stays is the owner's.
- **Verification:** Part 3 and *Left for the owner* read as recommended, and the numbers quoted are the table's (medians 4 and 40; 37.8, 25.0, 38.9 ms). The decision itself stays with the owner.

### ✅ Verified - RF15 Part 5 says taking out 4.4 would bring the bundle under budget; by its own numbers it would not
- **Severity:** Low
- **Evidence:** +1,242 B less 4.4's 158 B is +1,084 B, 60 B over the 1,024 B budget (`design.md`, part 5, bundle size).
- **Recommendation:** Correct the sentence: 4.4 alone leaves it 60 B over; 3.5 alone (+607) brings it to about +635 B.
- **Fix:** Part 5 now says 4.4 alone leaves about +1,084 B (60 B over) and 3.5 alone about +635 B; *Left for the owner* says the same.
- **Verification:** The sums are right: 1,242 - 158 = 1,084 and 1,242 - 607 = 635, against 1,024.

### ✅ Verified - RF16 Task 1.0's text is broken by a note pasted into it
- **Severity:** Low
- **Evidence:** `tasks.md` 1.0 reads "Get the owner' *Dropped: `depthOf` is 0.010 to 0.022 ms per 1k rows (As built, part 1).*s
  answers"; the note belongs to 4.3, which has it already.
- **Recommendation:** Remove the pasted note.
- **Fix:** The pasted note is out of task 1.0.
- **Verification:** Task 1.0 reads whole; 4.3 keeps its note.

### ✅ Verified - RF17 No test appends rows that hold items under a realized item
- **Severity:** Low
- **Evidence:** D2 step 4 names the realized item (`changedAt` marks it dirty). `session-append.test.mjs`'s realized case appends
  rows that hold no items only, so the dirty mark after a shortcut append is compared with the general path nowhere by name (a
  session script may reach it; nothing requires one to).
- **Recommendation:** Add the case to `session-append.test.mjs`: a realized item whose loop gains rows with items, shortcut on and
  off.
- **Fix:** `session-append.test.mjs` has the case "an append of rows that hold items under a realized item" (`FullGroups`): one appended rerun, inserting items, the batch holds the new rows' labels, and every step's batch, fuel, meter and dump equal the general path's. 10 of 10 pass. Part 2 and part 5 of *As built* name it.
- **Verification:** The case runs in `pnpm test` (10 of 10), takes the shortcut once with items inserted, and the general path gives the same batch, fuel, meter and dump. `pnpm test` in `runtime/typescript` is green after it.

## Questions (2026-12-15 pass)
- RF14: does 3.5 stay? The reviewer's view: take it out unless the owner says yes to the fallback. It clears its bar in Node only,
  gives back 3.1's create gain under the gate's GC, is 607 B of a bundle 218 B over budget, and makes `rowprop` select cold about 9%
  slower. With the fallback it keeps the heap and the create gain, at the price of a V8-specific pin.
  *Answered 2026-12-15: the owner took 3.5 out (a commit on top); the guarded bundle is +644 B gzipped, under budget
  (design.md, As built, part 6).*
- 4.4 is at its bar (0.20 to 0.25 ms per 1k rows in the container, about 0.07 ms on the Mac) for 158 B; the metered check holds
  every direct record to `Engine.record`. The reviewer's view: it may stay, and it is the first to go if the gate shows no gain.

## Summary (2026-12-15 pass)
- No behavioural defect found: the append shortcut, the reserved slot's shape, the field form of a small level, the two caches and
  the direct record give the base's batches, fuel, meter and dumps in every case run, and Rust's goldens are untouched.
- Four findings, one Medium (how *As built* states 3.5's cost) and three Low.
- Verified the same day: RF14 to RF17 fixed and verified; no open finding of this pass. The owner's choices for 3.5, the fallback and
  the bundle budget are in *Left for the owner*.

## New Findings Discovered During 2026-12-15 05:17 Review

**Scope of this pass.** Two pieces that landed after the last pass: `6b1f1b1b` (3.5 taken out of the TypeScript session; 16 files)
and `d2bb764a` (the owner's scope trim of proposal, design, tasks and this report), with *As built* parts 3 to 6 and the tasks
against the code at `5ede45d5`. RF13 was looked at again.

**The removal, by diff.** Against the base `c83fd616`, `live.ts` now differs by two added methods only (`Live.insertReserved`,
`Live.newRecord`): `LevelW`, `cloneLevel`, `cloneSlot`, `levelAt`, `levelCount`, `levelComps`, `#cellW`, `compOf`, `#setComp`,
`propRef`, the census, dump, identity and reload walks are the base's text, so a level of 0, 1, 2, 3 or more props, with
aliases or captures, is stored and read as on the base. `flush.ts` and `session.ts` are byte for byte what they were before
section 3 (`git diff fcc98200^ HEAD` is empty for both), `engine.ts` differs from the base by the `shortcutCheck` counters, the
exported `differenceOf` and the two `Statics` caches, `lean.ts` by `aliasSlots` and `buildPosition`'s level argument, `place.ts`
by `insertReserved`'s call, the `folds` cache, `recordExact` with its check, and `start`'s part. No `part*` accessor, `WideLevel`,
`counts`, `wide`, field of the field form or `LevelW.copy` is left in `src`, `test`, `bench` or `packages/web` (the only hits
are in the ignored `bench/out/`). `recordExact` and `runProp` write `written.plain[index]` in place, as the base's `runProp`
did, on a part from `writableComponentAt` (a copy of an older generation's level has its own `plain`, `cloneLevel`).
`insertReserved` makes the level `addLevel` made for a first level (generation, `NO_*` lists, cells and computations 0).
No golden and no test file is in `6b1f1b1b`.

**What was run.** `pnpm test` in `runtime/typescript`: green (208 of 208 scripts, 5,466 steps, 4,046 identity comparisons,
`session-append` 10 of 10), and after its `node build.mjs` the tree is clean, so the committed `dist` is the source's.
`packages/web` with `CHROME=/opt/pw-browsers/chromium`: 51 of 51 and 6 of 6. A fresh Rust stress emit (release, metered, the
default seeds; 804 scripts) replays 804 of 804 (123,636 steps), and `session-shortcuts` over a quarter of it passes (201
scripts, 4,510 direct records, 36 appended reruns; 45 in the session scripts). Bundles measured again: guarded 209,164 /
67,077 B and metered 232,155 / 74,820 B, part 6's numbers. `openspec validate speed-up-lean-rows --strict` passes.

**The scope trim.** Proposal, design (*Goals*, *Non-Goals*, *Scope decisions*, D1's stop rule, D3, D4, D5's stub, D6, risks,
open questions 3 and 7, *Later*), tasks (renumbered 5 to 8; 1.0's references 5.4 and 7.3; 3.5 and 4.4 with their bars; 8.1)
and this report's notes agree with each other; the delta spec never named D5 and needs no change. No reference to a `main`
run, to `rowprop` as a goal or to an old task number is left outside this report's first pass, which says its numbers are
the reviewed version's.

### ✅ Verified - RF18 Part 3 still says 3.1 fixed create under the forced GC; part 6's larger sample says it did not
- **Severity:** Low
- **Evidence:** `design.md`, part 3, "So 3.1 does what part 1 predicted on create and replace", from five runs (median 4
  marks, 25.0 ms). Part 6 has twenty runs of 3.1 alone (median 28.5 marks, two modes) and calls the 4 "the low mode's luck";
  create after the GC is the base's without 3.5 (26.1 against 26.2 ms). The Mac gate agrees (`RowView` create 1.09x against
  1.10x). A reader of part 3 alone takes 3.1 as a create fix.
- **Recommendation:** A sentence in part 3 that points to part 6's correction.
- **Fix:** Part 3 now says, after that sentence, that the create half did not hold up on a larger sample and names part 6.
- **Verification:** The sentence is there and its numbers are part 6's (28.5 marks over twenty runs; 26.1 against 26.2 ms).

### ✅ Verified - RF19 The proposal says the spec names "checks of each shortcut"; the delta spec requires the append shortcut's check only
- **Severity:** Low
- **Evidence:** `proposal.md`, *Modified Capabilities*, against the delta spec's "That append shortcut SHALL be checked"
  (RF11 narrowed it). The held-fragment, exact-prop and direct-record checks exist in the package but are not the spec's.
- **Recommendation:** Reword the proposal line.
- **Fix:** The line now reads "names the append shortcut, the census and the metered check of that shortcut against the general
  path's plan".
- **Verification:** The proposal and the delta spec say the same; `openspec validate --strict` passes.

### ✅ Verified - RF20 The gate run is committed, but tasks 7.1 and 7.2 are unticked and *As built* has no gate result
- **Severity:** Low
- **Evidence:** `5ede45d5` adds `2026-12-15-mac-speed.json`, `2026-12-15-mac-main-baseline.json` and `2026-12-15-mac-steps.md`
  (gate 1's append goal and gate 4 pass; gate 2 misses on create 1.09x, replace 1.06x and the heap 1.11x). `tasks.md` 7.1 to
  7.3 and 8.1 are open, and `design.md` has no part for the gate, so the artifacts do not yet say that goal 1 of *Goals* missed
  or whether D1's one further round is taken.
- **Recommendation:** Tick 7.1 and 7.2, write the gate result and the judgement of 7.3 (the stop rule) into *As built*. Left to
  the session that ran the gate: the judgement needs the owner, and this pass did not see the go-ahead.
- **Fix:** *As built*, part 7, has the gate result, the heap and create analyses and the stop rule's question, put to the owner
  with the recommendation to accept without another round; tasks 7.1 to 7.3 are ticked, 8.x left for later.
- **Verification:** *As built*, part 7, has the gate table, the heap and create analyses and the stop rule put to the owner; its ratios are the steps report's (append 1.05x, create 1.09x, replace 1.06x, heap 1.11x; `RowView` heap 6.32 against 6.27 MB on the base, 1.008x, from the two JSON files). Tasks 7.1 to 7.3 are ticked, 8.x open. The owner's decision on the further round stays a question, not a finding.

### RF13, looked at again
The scenario was exercised by hand in this pass: with the shortcut's splice moved by one in the metered bundle (a planted fault,
not committed), `session-append` fails 5 of its cases, `session-shortcuts` fails, and `session-scripts` fails 12 scripts, each
naming the script and the step ("lean-live-tree/main.nx--Listing step 1 (flush): ... An appended rerun is not the general
path's: plan.changes[0].at differs."). So the check does what the scenario says. A switch that plants the fault in the metered
build would add code and a second way to fail for a property the two older shortcut checks also hold by reading. The
reviewer's view: leave it as it is, and close RF13 as accepted when the owner agrees.

## Questions (2026-12-15 05:17 pass)
- RF20: who writes the gate result into *As built*, and is the one further round of D1's stop rule taken for gate 2?
- RF13: may it be closed as accepted?

## Summary (2026-12-15 05:17 pass)
- The removal of 3.5 is complete: the level storage and every reader of it are the base's text, nothing of the field form is
  left, `dist` is the source's, no golden moved, and all tests and the stress replay pass.
- The scope trim is consistent across proposal, design, tasks, delta spec and this report.
- Three Low findings: two in the artifacts' wording, fixed and verified; one (the gate result is not in the artifacts yet)
  left open for the session that ran the gate.

## Findings of the independent Codex review (2026-12-15)

**Source.** `review-codex-impl.md` (Codex, against `d3230f81`), ten findings, numbered here RF-C1 to RF-C10 by its numbering. All
ten are fixed below, with no golden written again, no Rust file touched, and every batch, fuel count and meter count the same:
the session scripts, the identity records and the full Rust stress replay (`/tmp/stress-rv`, 804 scripts) pass against the
unchanged goldens.

### ✅ Verified - RF-C1 A planner mismatch can be silently swallowed during reload (Codex #1)
- **Severity:** High
- **Evidence:** `checkAppended` failed through `internal()`, an `NxIrRuntimeError`, which `#reloadStates` catches and falls back
  from; a planted wrong splice offset reloaded as if nothing were wrong.
- **Fix:** `shortcutFailed` in `engine.ts` (metered build only) throws a plain `Error` named `NxShortcutCheckError`: no
  `NxIrRuntimeError`, which a reload's update, an item failing alone or a kept-variant check recovers from, and no `RangeError`,
  which an item turns into the `engine` limit. Every metered shortcut assertion uses it: the append check, the direct-record
  check, `Engine.recheck` (fragments and exact props), the kept fold-decision check and `sameRebuilt`. The session runner
  rethrows it named by the script and the step (`named` in `session-runner.mjs`, at a step and at the start). A metered-only
  fault switch, `$session.setAppendFault(offset)`, moves the shortcut's splice: `session-append.test.mjs` shows the reload with a
  pending append and a flush both fail with the check's error, and `session-shortcuts.test.mjs` runs
  `lean-live-tree/main.nx--Listing` with the fault and requires "lean-live-tree/main.nx--Listing step 1 (flush): An appended
  rerun is not the general path's: plan.changes[0].at differs.".
- **Verification:** Every metered shortcut assertion (`checkAppended`, `checkExactRecord`, `Engine.recheck`, the kept fold answer, `sameRebuilt`) goes through `shortcutFailed`. Each `catch` of the session modules was read: all that recover test `instanceof NxIrRuntimeError` (or `RangeError`, `Unfit`), so a plain `Error` passes through them; the sink's catch wraps any error, and no check runs under it. By mutation (not committed): with `checkAppended`'s last failure back on `internal`, `session-append` fails ("the reload: expected the shortcut check to fail ..., found no failure") and `session-shortcuts` fails; restored, both pass.

### ✅ Verified - RF-C2 The failed-append tests compare the wrong fuel and meter counts (Codex #2)
- **Severity:** Medium
- **Fix:** `both` in `session-append.test.mjs` takes `$session.takeFailedCall` after each step (and clears it before) and records,
  for a failed step, every diagnostic whole (code, message, note, location, limit) with the failed run's fuel and sites; the run
  with the shortcut is compared with the run without on all of it. The duplicate-key cases require `nx-ir-duplicate-key` and a
  failed run that charged fuel; the failing row build requires `nx-ir-division-by-zero` explicitly.
- **Verification:** `both` clears and takes `takeFailedCall` around each step and compares `failed` (all diagnostics whole, the failed run's fuel and sites) between the two runs; the three failing cases require their codes and a failed run that charged fuel. Passes.

### ✅ Verified - RF-C3 The direct-record checker repairs incorrect marks before inspecting them (Codex #3)
- **Severity:** Medium
- **Fix:** `recordExact` counts the engine's links before the direct write (metered, under the check). `checkExactRecord` then reads
  the direct write first: its mark is clean, no link was added, each cell read lists the computation. Only then does it put back
  the plain computation the direct write replaced and run `Engine.record` from that state, comparing its record, links and
  readers with the direct write's, and puts the direct write back. A metered-only fault, `$session.setExactRecordFault(true)`,
  marks the computation where the direct path clears it: `session-shortcuts.test.mjs` requires `hot-reload/main.nx--Page` to fail
  at its start with "An exact prop's record written directly leaves its computation marked." (232 scripts and probes fail over the
  session scripts with the fault, none without).
- **Verification:** The check reads the mark, the link count (taken before the direct write) and the readers before `Engine.record` runs, then runs it with the replaced plain computation put back. By mutation (not committed): a link pushed by the direct path fails the scripts with "An exact prop's record written directly added a link."; the committed fault switch shows the mark. Note: `Engine.record` runs after the direct record and readers are already written, so it is not a run against the wholly original state (Codex's "ideally"); the direct write's own state is read first, which is what the finding needed.

### ✅ Verified - RF-C4 The reload test never exercises an append during reload (Codex #4)
- **Severity:** Medium
- **Fix:** The case "a reload that carries a pending append, its undo, and the append after it" dispatches an append, reloads with
  it pending, undoes the reload (whose reset runs the pending append under the old program), taps an append, and reloads a second
  pending append. Per step the appended reruns are required ([0, 3, 0, 3, 3, 3, 0, 3], the reloads' 3 from their speculative
  update), and the batches, reload reports, fuel, meter, failures and dumps are compared with the shortcut off.
- **Verification:** The case dispatches without a flush before each reload and requires the appended reruns per step, [0, 3, 0, 3, 3, 3, 0, 3], with the reload reports, batches, fuel, meter and dumps compared with the shortcut off, and the reload undone. Passes.

### ✅ Verified - RF-C5 Shared-program fold-cache isolation lacks a regression test (Codex #5)
- **Severity:** Medium
- **Fix:** `runScript` takes an optional linked program. `session-shortcuts.test.mjs` runs `Chained` on one linked program under the
  default bounds, `levels` 1, `levelCells` 1, `levelComputations` 5 and the default again, then on a second program in the order
  `levelCells` 1, default, `levelComputations` 5, `levels` 1, default, each held to its own recording (batch bytes, fuel, meter,
  census with `folded`, identity). With the lowered-bound bypass in `folds` disabled by hand, the test fails at
  "Chained.fold-levels-1 [one program] step 1 (flush): census folded is 2, expected 1".
- **Verification:** By mutation (not committed): with the lowered-bound bypass of `folds` disabled, the one-program run fails at `Chained.fold-levels-1 [one program] start` on the metered kept-answer check; with that check disabled too, it fails at step 1 with "census folded is 2, expected 1". Restored, both orders pass.

### ✅ Verified - RF-C6 Several claimed append-path cases can pass without exercising their intended path (Codex #6)
- **Severity:** Low
- **Fix:** `shortcutCheck.appendedOntoNone` counts appended reruns onto no held rows; `Flat` requires per step onto-none 1, then
  onto held rows 1, then none for the shrink. The record-key and `-0` cases require a successful step that wrote a batch, and the
  `-0` case requires the row of 0 to leave and a new row of -0 in its place while the row of 1 stays. The comment now says the
  general path keeps 0 and -0 in tables of their own (`plainKey`), so the row is replaced. Every case also requires the run
  without the shortcut to take it zero times.
- **Verification:** By mutation (not committed): with `appended` refusing a rerun onto no held rows, `Flat` fails ("found [[0,0],[0,1],[0,0]], expected [[1,0],[0,1],[0,0]]"). The record-key and `-0` cases require a written batch, and the `-0` case the replaced row; the comment is right.

### ✅ Verified - RF-C7 The full stress replay does not enable the append planner check (Codex #7)
- **Severity:** Low
- **Fix:** Code made to match the delta spec: `shortcutCheck.appendPlans` holds each appended rerun to `planRows` apart from the
  dearer fragment and prop checks, and `session-stress.test.mjs` turns it on for the whole replay, reports the appended reruns,
  and fails a whole-directory replay that appended to no held list. Over `/tmp/stress-rv`: 804 of 804, 126 appended reruns onto
  held rows and 16 onto none held to the plan. `session-shortcuts` keeps its quarter for the dearer checks.
- **Verification:** Replayed here over `/tmp/stress-rv` with `appendPlans` on: 804 of 804 scripts, 126 appended reruns onto held rows and 16 onto none held to the plan; `session-shortcuts` over the same directory passes (36 in its quarter). A failure of the check is caught per script and fails the replay.

### ✅ Verified - RF-C8 The final-shape claim is broader than the implementation (Codex #8)
- **Severity:** Low
- **Fix:** *As built*, part 3, item 1, now says the reserved slot gains no member after it is made, that a block slot still gains
  `levels` in `Live.buildInto` when it takes a reserved shell's place (292 times over the scripts), and that giving the block
  literal `levels` was not built or measured.
- **Verification:** Part 3, item 1, claims the final shape for reserved slots only; `newBlock`'s literal has no `levels`, as it says.

### ✅ Verified - RF-C9 The design attributes the wrong create measurement to `insertReserved` alone (Codex #9)
- **Severity:** Low
- **Fix:** Part 3's parenthesis gives 3.1 alone 30.5 ms against the base's 26.2 ms, and the 26.1 ms to the build as kept (3.1 with
  section 4, without 3.5), and says 3.1 alone is not shown to recover create under the GC.
- **Verification:** Part 3's numbers are part 6's table: 3.1 alone 30.5 ms, the base 26.2 ms, the build as kept 26.1 ms.

### ✅ Verified - RF-C10 The gate report describes the heap aggregation incorrectly (Codex #10)
- **Severity:** Nit
- **Fix:** `2026-12-15-mac-steps.md` now says the heap is the median of the five run medians, each the median of that run's five
  measurements.
- **Verification:** The report's sentence is what `overRuns` computes: the median of the runs' medians.

### What was run (2026-12-15, after the fixes)
`pnpm test` in `runtime/typescript`: green (208 of 208 scripts, 4,046 identity comparisons, `session-append` 11 of 11, the planted
faults and the one-program fold-bounds runs in `session-shortcuts`). `packages/web` with `CHROME=/opt/pw-browsers/chromium`: 51 of
51 and 7 of 7 (the harness's new heap test among them). The stress replay with the append plan check on: 804 of 804.
`openspec validate speed-up-lean-rows --strict` passes. The guarded bundle is 209,174 B (+10 B, dead declarations of the metered
checks; 67,082 B gzipped at level 9, +1 B).

## New Findings Discovered During 2026-12-15 05:56 Verification

**Scope.** RF20 and RF-C1 to RF-C10 (verified above, by reading and by mutations that were not committed), RF13 (closed by
RF-C1's switch), the bench commit `4695dd45` and the test hooks of `ccd5c4da` (`setAppendFault`, `setExactRecordFault`,
`NxShortcutCheckError`, `shortcutCheck.appendPlans`). RF1 to RF12, the spec review's, were not in this pass.

**The hooks and the guarded build.** The guarded bundle `dist/src/session/index.js` (209,174 B) holds none of
`NxShortcutCheckError`, `setAppendFault`, `setExactRecordFault`, `appendPlans`, `appendedOntoNone` or any check's message; the
metered bundle holds each. In the source the faults are read only under `metered`, `sessionInternals` is `undefined` in the
guarded build, and the package exports only the two session bundles and the root entry. `git diff c83fd616..HEAD --stat -- crates
specs/value-stream specs/ir-conformance` is empty: no golden and no Rust file changed.

**`4695dd45`.** `heapWithoutCode` reads the snapshot's `node_fields` and type table as V8 writes them and sums by type; the
snapshot is taken at once after `JSHeapUsedSize`, which the D12 gate still reads. `steps.mjs` reads the heap before the census
in the child, so the timed process's reading is like the others'. An observation, no finding: the snapshot (with V8's
collections for it) now comes before `measureUserAgentSpecificMemory()`, so that reported figure is not strictly the one of
earlier result files; no gate reads it.

### ✅ Verified - RF21 `steps.mjs --heap-runs` takes a fraction
- **Severity:** Nit
- **Evidence:** `bench/steps.mjs` required only `Number(--heap-runs) >= 1`, so `--heap-runs 2.5` took three readings and
  printed "the median of 2.5 readings".
- **Fix:** The option must be a whole number of 1 or more.
- **Verification:** `--heap-runs 2.5` and `0` are refused with the message; `--heap-runs 2` runs and reports.

### What was run (2026-12-15 05:56 pass)
`pnpm test` in `runtime/typescript`: green (no `not ok`). `packages/web` with `CHROME=/opt/pw-browsers/chromium`: 51 of 51 and 7
of 7. The stress replay over `/tmp/stress-rv` with the append plan check: 804 of 804, 126 and 16 appended reruns held to the
plan; `session-shortcuts` over it passes. Five mutations of the source, each caught by its test and none committed.
`openspec validate speed-up-lean-rows --strict` passes.
