## Context

`add-lean-live-tree` (archived as `2026-12-14-add-lean-live-tree`) made a jfb row two slots, inline
or written as the stateless `RowView`, and folded every stateless placement into a *level* on the
slot its body makes (its D10). Its D8 gates ran on the owner's Mac on 2026-12-14 (its *As built*,
part 14). Gate 3 and gate 4 passed. Gate 1 and gate 2 missed, and the owner accepted the misses and
asked for this change, measured against that gate as its baseline.

The baseline, from `packages/web/bench/jfb/results/2026-12-14-mac-steps.md` (medians of five gate
runs; engine steps by `runtime/typescript/bench/steps.mjs`, least of 40 warm rounds):

| row | `nx-sink` / React | `RowView` / `nx-sink` | steps inline warm | steps `RowView` warm |
| --- | --- | --- | --- | --- |
| create 1k | 1.07x | 1.10x | 2.19 ms | 2.97 ms |
| replace 1k | 1.02x | 1.11x | 2.85 ms | 3.82 ms |
| append 1k | 1.10x | 1.08x | 2.67 ms | 3.46 ms |
| create 10k | 0.76x | 1.06x | 27.18 ms | 36.28 ms |
| update, select, swap, remove, clear | | 1.00 to 1.04x | | |
| heap, 1k rows | 1.23x (5.74 MB) | 1.09x (6.27 MB) | 1.89 MB | 2.55 MB |

`rowprop` select (every row's prop changes) is slower than on `main`: 1.94 against 1.79 ms warm and
10.01 against 8.55 cold. This change leaves it (see *Later*).

The profile of the same day (`lean-live-tree/profile-2026-12-14.md` in the project files, cloud
Linux, ratios only) found:

- Style, layout and paint are equal for React and both NX apps. The misses are script and GC.
- The gate's forced last-resort GC makes V8 drop optimized code that embeds weak objects (maps or
  constants) that die in the GC ("embedded weak objects cleared"): 34 code objects on the `RowView`
  path, 13 inline. The `RowView` ones are almost all level functions. On cloud the 6th create's
  engine time, not counting GC, goes from 11.4 to 23.1 ms for `RowView` and from 8.0 to 9.7 ms
  inline. On the Mac, a run without the forced GC moved `RowView` / `nx-sink` from 1.09 to 1.04x on
  create and 1.10 to 1.06x on replace, but only 1.08 to 1.07x on append, and create 10k stayed at
  1.07x.
- `componentFragment` (`place.ts`) adds about 3.1 ms per 1k rows (profiled, Node): `runProp` 1.28
  (`exactProp` 0.53, `engine.record` 0.52), `newComponent` 0.39 (`depthOf`, `insert`, `addLevel`,
  `number`, `adopt`), the `start`, `holdBody`, `placeBody` and `instantiateAt` wrappers about 0.5,
  `aliasesOf` 0.14, `folds` 0.07.
- The heap gap is about 650 B a row: `LevelW` 117 B, its `props`, `plain` and `aliases` arrays
  186 B, the prop's computation record 78 B, its `cells` 57 B, a second `readers` list 62 B, the
  plain entry's `values` 54 B and the plain entries 62 B.
- Append is not split in the profile. The code (`rerunFor`, `flush.ts`) re-checks and re-indexes
  every existing row. The Mac steps bound it: inline append 1k is 2.67 ms and create 1k 2.19 ms
  warm, so the re-check and the evaluation of the 1,000 old keys together are at most 0.48 ms
  (0.49 for `RowView`), about 0.02x of the 23.3 ms gate row.

The owner's Mac measurements of the same day split the `RowView` gap per 1k rows into the
`selected` prop (about 1.0 ms on create, 1.2 on replace, 1.0 on append, 0.18 MB) and the placement
(about 1.3, 0.9 and 0.9 ms, 0.28 MB).

## Goals / Non-Goals

**Goals:**

- Gate 2: `nx-sink-rowview` at or under 1.05x `nx-sink` on each of the nine rows and on the JS heap
  after 1k rows: the ratio of the medians of the five gate runs of the change, in D6's session,
  as the steps report prints it (two decimals). D2 takes the same time off both columns of the
  append row, so that row's ratio moves only by D3 and D4. The heap part may miss if D3's
  conditional storage changes are not built (open question 7). Then the miss is reported to the
  owner, and the change is not widened.
- Gate 1's append row improves: `nx-sink` / React on append 1k is at or under 1.08x in D6's run of
  the change (1.10x on 2026-12-14), and `steps.mjs` inline append 1k, warm least, is at least
  0.25 ms under the base's in the same session. Both numbers are proposals for the owner (open
  question 5); D2's ceiling is about 0.5 ms (see *Context*). 1.05x on create, replace and append
  is a target, reported and not a goal.
- No row of the nine, and not the heap, more than 3% slower than the baseline (gate 4, with this
  change's base in place of `main`); `nx-wasm` gets the same check against its own column.

**Non-Goals:**

- Any change to a batch, fuel count, meter count, census, identity path, reload report, render-once
  record or other golden. Each must stay byte-identical with what Rust writes. A fix that would move
  one is out of scope.
- Folding a simple prop into its reader (D10's merged prop entries). It renumbers level cells and
  computations in both runtimes, changes the bounds `foldBounds` scripts pin, and moves the Rust
  goldens. It is a later option and overlaps with compiled templates (codegen, stage 5), which would
  compile the prop into its reader anyway.
- A Rust engine change. `nx-wasm` is checked only for gate 4.
- Dispatch and evaluator work (the `make` action's `normalizeFields`, ranked 6 in the profile),
  general allocation cuts in inline `instance` (ranked 5) and the bundle (ranked 7). They are
  listed under *Later*.
- The select-all-props regression (`rowprop` select). Listed under *Later*.
- A change to the gate protocol. The forced GC stays, as upstream's does.

## Decisions

**Scope decisions.** The owner trimmed the scope on 2026-12-14. Committed: D2, the final shapes of
D3, and D4's caches and passed-down values. Conditional, each built only if its measured gain
clears a stated bar: D3's fewer objects per level (every level accessor gains a branch, other cases
pay a little, and merged prop entries or codegen would do it better later) and D4's direct record
for the exact prop (it repeats `engine.record`'s logic and could drift from it). D4's depth carry
stays conditional, as before. D5 moved to *Later*: it adds caches inside the decision of which runs
are deferred and charged, so fuel could move, for a gain of about 0.15 ms. A conditional item that
is not built is recorded in *As built* with its measurement.

### D1. Profile first, and a stop rule

Each item starts with a profile that names where its time goes, taken on the readable bundle
(`NX_SESSION_READABLE=1`) with the scripts of the 2026-12-14 profile, and recorded in *As built*.
An item whose profile does not show the cost this design assumes is reported and not built.

For D3, the profile must name the maps that die. The first run uses `--trace-deopt-verbose` and
`--trace-maps` (or `--trace-maps-details`) on the readable jfb page with the forced GC, and lists
the deopted functions with the map or constant each embedded. The fixes of D3 are then made in the
order of that list.

**Stop rule.** After D2 to D4 and the Mac gate run, one more profile-guided
round is allowed for any goal that misses. If a goal still misses after it, the change stops. The
misses go to the owner in writing in *As built*, with what the profile shows is left, as
`add-lean-live-tree` did. No further round starts without the owner's go-ahead.

### D2. Append without re-indexing

`rerunFor` (`flush.ts`) has one shortcut today: `sameRows`, when the loop gives the rows it holds,
each where it is. Everything else takes the general path: a key map of every old row, a write of
each row's item and index, a length per old and new row, the rows that are gone, a longest
increasing run, a move plan, and the splices of new rows.

A second shortcut, *appended*, applies when:

- the loop has keys, and gives more items than the block holds rows (`looped.count > old.length`);
- each of the first `old.length` keys is the key the row at that position holds, compared as
  `sameRows` compares them (`sameKey`: one text, boolean or number). A key of any other kind takes
  the general path.

A build from no rows (`old.length` of 0) meets both and takes the shortcut too.

The shortcut rests on three facts, each stated here so that a later edit cannot lose it silently:

- *The loop's keys are distinct.* `runFor` refuses a repeated key (`matchKeys`, `place.ts`,
  `nx-ir-duplicate-key`) before `rerunFor` chooses a path, on both paths. So no new key is the key
  of an old row, and the general path's key table would match each old row to its own position and
  each new key to nothing.
- *A row's index cell holds its position.* A row is built with it and the general path writes it;
  `sameRows` and this shortcut leave it.
- *A block's `len` is the sum of its rows' lengths.* `adjust` keeps it when a row's body changes.
  The general path does not read `len`; this shortcut does.

The metered check below asserts the second and third for every appended rerun.

Then, in this order, which is the general path's order for the same input:

1. For each old row, in position order, write its item cell. Its index is its position, so its
   index cell is not written (the general path's write of an equal index changes nothing). Its key
   is the one it holds, so it is not written.
2. Build the new rows, in position order, with `buildRow`.
3. Collect the new rows' refs in order (`blockRefs` of each row's body). The block's content
   becomes a new `rows` list, the old rows then the new ones, written through `writableBlock`:
   the old list is never pushed to, since a tree of an older generation and the undo journal
   share it. The block's `len` is the old `len` plus the number of refs, its `listed` flag is the
   loop's, and `adjust` is called with the number of refs.
4. If there is at least one ref, call `changedAt` with one splice at the block's old `len`,
   removing nothing and inserting the refs. If the new rows hold no items (each body is empty),
   write no change and do not call `changedAt`, as the general path does not: under the root
   `changedAt` writes a `root` op, and under a realized item it marks the item dirty, even for an
   empty list of changes.

The shortcut calls the same `write`, `buildRow`, `adjust` and `changedAt` as the general path, so a
list under a level, under a realized item or at the root goes where the general path sends it, a
new row that fails fails at the same point with the same writes and counts before it, and a reload
or an undo sees the same slots.

The general path gives the same changes for this input. No row is gone, so no removal splice. The
kept rows are in their old order, so the increasing run holds them all and no move is written. The
new rows are one run at the end, so one splice at the sum of the old rows' lengths, which is the
block's old length, and none when the run inserts nothing. So the batch, the marks, the fuel and
the meter are the same. Rust's goldens are what the general path already matches, so equality
with the general path is equality with Rust.

The metered build checks it. The general path's plan (the rows that leave, the moves, the splices
of new rows, the new length) is split out of `rerunFor` as a function of the old rows, the new
rows, which of them are new and the rows' lengths, with no write and no build in it; the general
path calls it, so there is one planner. Under `$session.shortcutCheck.on` (the switch of
`Engine.recheck`, review RF31 of `add-lean-live-tree`), each appended rerun also calls the planner
for the same rows and fails unless the planner's change list, row list and length are the
shortcut's. It does not build a row twice. It also asserts that each old row's index cell holds
its position and that the block's old `len` is the sum of its old rows' lengths.
`session-shortcuts.test.mjs` counts appended reruns in two counters, those onto at least one held
row and those that inserted no item, requires the first to be above zero on the session scripts
and on the stress replay, and reports both. If no session script appends to a held keyed list, one
is added; its golden is written by the unchanged Rust engine, and no existing golden changes.

What this does not remove: `runFor` still evaluates the iterable and every key. The profile of D1
says how much of the append's extra cost that is. If more than half of it is in `runFor`, the design is reported back
before going further: skipping the old keys' evaluation would need to know the iterable's prefix is
unchanged, which is a separate decision.

Rust keeps its own path. Its append is not on a gate (`nx-wasm` append is 0.97x `main`).

### D3. Stable shapes on the level path

The suspects, from the profile and the code (`live.ts`, `place.ts`):

- `cloneSlot` copies a shell with an object spread, `{ ...slot, ...base, levels: … }`. A spread
  makes an object whose map depends on the source's, and a slot with levels gets a different
  property order from one without.
- `cloneLevel` builds a `LevelW` through its constructor, which is stable, but `LevelW`'s
  `carried` has a class field initializer and a constructor write, and the getters read through
  `info`.
- `newComponent` inserts the reserved slot as a literal with no `levels`; `addLevel` then adds
  `levels` to it, a map transition on every row. `buildInto` later writes an instance or component
  over it. Those two literals already have `levels: undefined` as a member (`InstanceW`,
  `ComponentW`), so the only slot that gains the member late is the reserved one.
- Fields whose type changes over a slot's life: `levels` (`undefined`, one `LevelW` or an array),
  `held` (`undefined`, then a record), `made` (`undefined` or a `Made`).

The rule: every record on the level path is made in its final shape, with every field present from
its first write, in one order, and each field of one kind of value.

- The reserved slot is made with `levels` as a member of its literal, set to its first level, which
  `newComponent` makes before the insert (the first level's cells and computations start at 0, so
  it needs nothing of the slot). It does not gain a field later.
- `cloneSlot` copies each kind with a function that writes the kind's fields in its declared order,
  not a spread. The same for `cloneLevel`, with `carried` set in the constructor only.
- `levels` stays `LevelW | LevelW[] | undefined` (part 9, deviation 2, saves an array per row). A
  slot with no levels keeps `undefined`: that test is what tells a level's computation numbers
  from the own part's (`isLevelComp`, `levelOfComp`, `#cellW`, `levelCount`), and every inline
  instance has no level. No marker stands in for it.
- For `held` and `made`, a shared frozen marker in place of `undefined` (for example a `NO_HELD`
  record) is used only for a field that D1's trace names as the cause of a deopt. Then every
  reader of that field that tests `undefined` is listed in *As built* and changed to test the
  marker, and the census, identity and reload goldens show that none was missed.

If the D1 trace shows that a map dies even in its final shape (no live object holds it after the
GC), the fallback is to keep one module-level instance of each final shape alive. That is a V8
detail, not a design, so it is used only if the trace says so, and it is stated in *As built*.

**Conditional: fewer objects per level.** Each candidate below is built only if it saves at least
100 B a `RowView` row (0.1 MB per 1k rows) on the heap after 1k rows, by a heap snapshot by shape
and `steps.mjs` heap. Heap is the measure because heap is what these change. A candidate that
misses the bar is taken out again, and *As built* records it with its measurement. The reasons for
the bar: every level accessor gains a branch, other cases pay a little for it, and merged prop
entries or codegen would do it better later.

The numbering stays as it is: a level numbers its captures, then every
declared prop, an alias's placeholder included (part 8, deviation 2), and its computations from its
`comps`. What changes is only how a level stores them:

The gate's `RowView` is the case to fit: two declared props (`row`, an alias, and `selected`), so a
`props` list of two cells (the alias's is the shared `ALIASED`), a `plain` list of two entries
(the alias's is the shared unrun one) and an `aliases` list of two. The alias reads the row's own
item cell (`originOf`, `lean.ts`), so its cell ref differs in every row: a shared `aliases` list
does not apply to it, and neither does a form for a level of one prop.

The gate needs 6.27 MB to come to 6.03 (1.05 x 5.74), about 243 B a row. The candidates, with the
most each can give by the 2026-12-14 snapshot:

| candidate | at most, B/row |
| --- | --- |
| `props`, `plain` and `aliases` in one packed list on the level (two list objects fewer) | about 124 |
| no list at all for a level of up to two props: the cells, entries and alias refs as fields of the level | about 186, less the fields added |
| an exact prop's plain entry holds its one value, with no `values` list | 54 |
| an alias kept as the creator's cell kind and number, fixed per node, with the creator found from the level's `made` | up to 62, only with the row above |

The prop's computation record, its cells and its readers (about 200 B) stay: removing them is the
merged prop entry, a non-goal. So the reachable total is about 180 to 240 B a row, at or just under
what the gate needs. Task 1.4 writes this budget from a fresh snapshot before any of it is built.
If the candidates built come to less than 243 B a row, or none clears the bar, the heap gate may
miss. That miss is reported to the owner, and the change is not widened (open question 7).
A level's accessors (`levelAt`, `levelCellIndex`, `propsAt`, `propValue`, `cloneLevel`, the census
and identity walks) are the readers to change; none of them numbers a cell or a computation
differently. Each step is measured with a heap snapshot by shape, as in part 10.

### D4. Lighter per-placement work

In `componentFragment` and below:

- **`folds`.** The declaration's fold is cached already (`Statics.fold`). The first level's
  computation count (`holeCount + 2` of the construction's template node) is cached per template
  and node. The decision for a placement that starts a chain depends on the declaration, the
  node, its capture count and the fold bounds. The bounds are process-wide and a session script
  lowers them (`setFoldBounds`, `engine.foldBounds`), while the statics outlive a session. So the
  cached decision is used only under the bounds of every build (`FOLD_BOUNDS`); under lowered
  bounds `folds` computes as today. The metered build computes it both ways and fails on a
  difference.
- **`aliasesOf`.** Which props are aliases, and of which cell of the creator, is fixed by the node
  and the declaration. That part is computed once per node and kept in the statics. Only the cell
  refs are made per row.
- **`depthOf` for a level.** A level holds no depth, and a field for one would cost heap in every
  row. The gate's level is also the first on its slot, so there is no level below it to count
  from. What repeats is the walk from each row of one loop to the root, which gives the same depth
  for every row. So the depth of a loop block is walked once per build or rerun of the loop and
  carried in the build's context to the placements directly under its rows (a row's body at the
  row's position); any other placement walks as today. If task 1.5 shows `depthOf` under 0.05 ms
  per 1k rows, this item is dropped. The metered build checks the carried depth against the walk
  at every placement. `maxComponentDepth` fails at the same placement, with the same diagnostic.
- **Conditional: the exact prop's record.** `exactProp` knows its cells (the slots of the static
  read, each a cell of the scope), so it can write its record directly, without the general
  `engine.record` path's work. It still clears the computation's mark and still links its inputs
  when the old or the new record has any, as `engine.record` does. The metered shortcut check
  compares the record, the mark and the links with what `engine.record` leaves. This repeats
  `engine.record`'s logic and could drift from it, so it is kept only if it saves at least 0.2 ms
  per 1k rows on `RowView` create, by `steps.mjs` warm least (two runs of each build, in turn).
  Time is the measure because it saves no heap. If it misses the bar, it is taken out again and
  *As built* records it with its measurement.
- **The wrappers.** `start`, `holdBody`, `placeBody` and `instantiateAt` each look up things the
  caller has (`streamOf`, `heldCompAt`, `depthOf`). The profile of D1 names which are repeated, and
  those are passed down instead.

None of these changes what is placed, in which order, or what is charged.

### D5. Select-all-props: moved to *Later*

The owner moved this item out of scope on 2026-12-14 (see *Scope decisions* and *Later*). The
number is kept so that D6 keeps its name.

### D6. Measuring

The same Mac protocol as D8 of `add-lean-live-tree`, on the owner's Mac, in one session:

1. `bench-jfb.mjs --gate --apps react,solid,nx-wasm,nx-sink,nx-sink-rowview` on the base (the
   commit this change starts from), then on the change.
2. `node runtime/typescript/bench/steps.mjs` with `--repository` for both, as in
   `2026-12-14-mac-steps.md`.

Gate 4 compares with the base run of the same session, not with the 2026-12-14 file (review RF14 of
`add-lean-live-tree`: a file from another day drifts more than 3%). The 2026-12-14 file is the
reference for where the gaps start.

During the work, before and after numbers come from `steps.mjs` (two runs of each build, taken in
turn) and the readable-page scripts of D1, in the container. They are indicative only. A diagnostic
run without the forced GC is allowed to confirm D3 (see open question 2), but it is never a gate
number.

The results go to `packages/web/bench/jfb/results/` as JSON and a steps report, as for 2026-12-14.

## Risks / Trade-offs

- **The deopts may not be from shapes.** The mechanism is inferred; `--trace-deopt` does not name
  the objects. → D1 names them first. If they are not maps on the level path, D3 is reported back.
- **V8 behaviour differs between versions.** A fix that works for Chromium 156 may not hold in the
  next one. → The fixes are plain ones (final shapes, no spreads) that every engine prefers, not
  flags or tricks; the fallback of D3 is stated as V8-specific.
- **Shortcut drift.** A shortcut that is right today can drift from the general path. → Each one
  is checked against the general path in the metered build, on every script and on the stress
  replay.
- **Append may stay above 1.05x React.** The append shortcut removes the re-check, not the loop's
  evaluation of every key, and inline append also pays general engine allocation. → Append's goal
  is an improvement; 1.05x is a target, and a miss goes to the owner.
- **The heap gate may be out of reach.** The candidates of D3 add up to about 180 to 240 B a row
  against the 243 the gate needs, the largest needs a second form of a level, and each is built
  only if it clears its bar. → Budgeted in task 1.4 before it is built; a heap miss is reported to
  the owner, and the change is not widened (open question 7).
- **A conditional item is half built and left in.** → Each is measured against its bar right after
  it is built; one that misses is taken out before the next starts, and *As built* says so.
- **Bundle growth.** Per-kind copy functions and caches add code. → Measured and reported; see open
  question 4.

## Migration Plan

None. No format, API or golden changes. The change can be reverted commit by commit.

## Open Questions

1. **Base revision.** Settled: PR #107 merged on `main` as `c83fd616` (2026-12-14), which is the
   gate's base. It differs from the 2026-12-14 gate commit (`9f587f4b`) only in OpenSpec files,
   bench results and a path in an opt-in test.
2. **A diagnostic switch for the forced GC.** The 2026-12-14 no-GC Mac run was ad hoc.
   *Recommendation:* add `--no-forced-gc` to `bench-jfb.mjs`, refused together with `--gate`, and
   mark its results as diagnostic. The gate keeps the forced GC.
3. **D5 (select-all-props).** Resolved 2026-12-14: the owner moved it to *Later*.
4. **Bundle budget.** `add-lean-live-tree` grew the guarded session bundle by about 10.8 KB gzipped
   against `main`. *Recommendation:* no more than +1 KB gzipped for this change, reported; more
   goes to the owner.
5. **Append target.** 1.05x React on append needs work outside this change (dispatch and
   evaluator, inline allocation): D2 can give at most about 0.5 ms of the 2 ms gap.
   *Recommendation:* the goal is 1.08x or better in the gate session and 0.25 ms off the inline
   append step, and the rest is decided from the profile in *As built*. The owner sets the
   numbers.
6. **The fallback of D3 (keeping instances alive to pin maps).** *Recommendation:* allowed only if
   the trace shows final shapes are not enough, and only with the owner's yes, since it ties the
   code to a V8 detail.
7. **The heap gate if the storage changes fall short.** Resolved 2026-12-14: D3's fewer objects
   per level are conditional, so the heap gate may miss, by about 1.06x or more if none is built.
   The miss is reported to the owner in *As built*. The change is not widened to the merged prop
   entry, which moves Rust's goldens and is a non-goal here.

## Later

- Merged prop entries (a simple prop folded into its reader), with compiled templates (codegen).
- The select-all-props regression (`rowprop` select, 1.94 against 1.79 ms warm and 10.01 against
  8.55 cold). The cold profile put it in `runsToSame` (`flush.ts`) through `levelOfComp`,
  `propRunsToSame` and `entryRunsToSame`, in `environmentOf` and `environmentUnder`, and in the
  level accessors. A fix adds caches inside the decision of which runs are deferred and charged, so
  fuel could move, for a gain of about 0.15 ms. Moved here by the owner on 2026-12-14.
- Inline engine allocation (`instance`, `Live.record`, `runEntry`; ranked 5 in the profile).
- The `make` action's normalization in dispatch (ranked 6).
- The bundle: level accessors folded into the component accessors; the templates checker (ranked 7).
