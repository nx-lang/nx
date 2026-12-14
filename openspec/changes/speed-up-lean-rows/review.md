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

### 🔴 Open - RF13 The scenario "A shortcut that differs from the general path fails the test" has no way to be exercised
- **Severity:** Low
- **Evidence:** Nothing plants a wrong shortcut, so the scenario holds by reading the code only. The existing held-fragment and
  exact-prop checks have the same property.
- **Recommendation:** Either a metered-only fault switch that makes the shortcut write a wrong splice once, or accept it as it is for
  the other two checks. Left for the owner; not fixed.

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
