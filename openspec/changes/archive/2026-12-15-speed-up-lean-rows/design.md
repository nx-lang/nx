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

**Addendum (2026-12-15, after the gate; the owner's direction): the heap without compiled code.**
The gate's heap figures after 1k rows are `JSHeapUsedSize`, which counts V8's compiled code, and
part 7 shows that the `RowView` heap difference of the gate run is that code, not what the session
holds. From here:

- `bench-jfb.mjs` reports beside `JSHeapUsedSize` a second heap, the JS heap without compiled code.
  At the same moment, right after `JSHeapUsedSize` is read and with nothing run between, it takes a
  heap snapshot (`HeapProfiler.takeHeapSnapshot`) and sums the self sizes of its nodes, less those
  of type `code` (bytecode, baseline and optimized machine code and what V8 keeps beside them: the
  DevTools summary's "(compiled code)") and of type `native` (Blink's C++ objects, outside the V8
  heap that `JSHeapUsedSize` counts). The snapshot's code is reported too. A heap snapshot was
  chosen over V8's heap statistics by space: CDP gives a page no per-space statistics, and code is
  not only in code space (bytecode arrays live in old space), while the snapshot types each object.
  Each figure is kept per run as the rows are: the median of a run's measurements, then the median
  of the runs' medians.
- NX against NX compares the heap without compiled code: gate 2's heap (`nx-sink-rowview` /
  `nx-sink`, which the report now prints) and gate 4's heap (the change against the base). NX
  against React (D12's memory gate, gate 1's comparisons) keeps `JSHeapUsedSize`, as
  js-framework-benchmark measures it.
- `steps.mjs` reads the heap in five warm processes of their own (`--heap-runs`), the timed one and
  four that run the same warm rounds untimed, and reports the median of the readings, with each
  reading in its JSON. One reading is two-moded on the Mac (part 7).

The delta spec names no heap measure, so it is unchanged. The gate run of part 7 predates this; a
later gate reads the new figures.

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
   mark its results as diagnostic. The gate keeps the forced GC. *Resolved 2026-12-14:* the owner
   accepted the recommendation.
3. **D5 (select-all-props).** Resolved 2026-12-14: the owner moved it to *Later*.
4. **Bundle budget.** `add-lean-live-tree` grew the guarded session bundle by about 10.8 KB gzipped
   against `main`. *Recommendation:* no more than +1 KB gzipped for this change, reported; more
   goes to the owner. *Resolved 2026-12-14:* the owner accepted the recommendation.
5. **Append target.** 1.05x React on append needs work outside this change (dispatch and
   evaluator, inline allocation): D2 can give at most about 0.5 ms of the 2 ms gap.
   *Recommendation:* the goal is 1.08x or better in the gate session and 0.25 ms off the inline
   append step, and the rest is decided from the profile in *As built*. The owner sets the
   numbers. *Resolved 2026-12-14:* the owner accepted 1.08x React or better on append 1k in the
   gate session and 0.25 ms off `steps.mjs` inline append 1k, warm least.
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

## As built

All numbers in these parts are from the cloud container (4 vCPU Linux, Node 22.23.5, Chromium from
`/opt/pw-browsers/chromium`), about 3x the owner's Mac in Node. `steps.mjs` numbers are the warm
least of 40 rounds, then the median of four runs of each build taken in turn (base, change, base,
change, ...), with the range of the four; run-to-run noise is about ±5%. They are indicative only;
the gate is the Mac run of section 7.

### Part 1: baseline and profile

**Base.** `c83fd616` (open question 1), the merge of PR #107; this branch adds only OpenSpec files
on top of it before section 2. `pnpm test` in `runtime/typescript` is green on it, and `node
build.mjs` gives the committed `dist` byte for byte. `steps.mjs`, inline and `RowView` (`rowprop`
is not measured), warm least in ms and heap after 1k rows in KB:

| step | inline | `RowView` |
| --- | --- | --- |
| create 1k | 7.07 (6.89 to 7.17) | 9.55 (9.42 to 9.70) |
| replace 1k | 9.32 (9.11 to 9.53) | 12.56 (11.91 to 12.85) |
| append 1k | 8.34 (8.10 to 8.47) | 10.86 (10.53 to 10.94) |
| create 10k | 91.31 (88.37 to 94.09) | 121.89 (118.65 to 125.30) |
| heap, 1k rows | 2,040 KB | 2,512 KB |

**Append (task 1.2).** CPU profile of the measured step only (`/tmp/prof/scripts/drive.mjs`, the
readable guarded bundle, 150 iterations, 100 µs sampling, so times are about 1.25x), inline, an
append of 1k rows to 1k against a create of 1k from no rows, in ms per step:

| part | create | append | append - create |
| --- | --- | --- | --- |
| `rerunFor`, inclusive | 6.88 | 7.58 | +0.70 |
| of it `buildRow` | 6.25 | 6.18 | -0.07 |
| of it `runFor` (iterable and keys) | 0.17 | 0.27 | +0.10 |
| of it `rerunFor` self (key maps, the loops, lengths, the plan) | 0.28 | 0.75 | +0.47 |
| of it `write` (each old row's item and index) | 0.04 | 0.12 | +0.08 |
| of it `increasing` (the move plan's run) | 0.00 | 0.07 | +0.07 |
| dispatch (`make` builds a list of 2,000) | 1.76 | 2.10 | +0.34 |

So of the 0.70 ms the rerun adds, `runFor` is 0.10 (14%), well under half: D2 goes ahead as
designed. The rest of the step's difference is the dispatch, which D2 does not touch. `RowView`
splits the same way (`rerunFor` +0.95, `runFor` +0.07).

**Deopts after the forced GC (task 1.3).** `--trace-deopt-verbose` on the readable jfb page
(`dpage-readable.mjs`, the gate's `last-resort` GC after five creates), marks "embedded weak objects
cleared" at the GC: `RowView` 43 on create and 29 on replace (rows kept), inline 7 and 18. Node
reproduces it (`/tmp/sl/scripts/gcdeopt.mjs`: five creates, the same GC, then the measured step;
`--trace-deopt`, reason "weak objects"), noisy because the count depends on which functions were
optimized at the GC: `RowView` create 3 to 43 (median 22), replace 2 to 33 (median 32), append 50 to
54; inline create 12 to 16, replace 0 to 10.

`--log-maps` (V8's current name for `--trace-maps`) logs maps as they are made and transitioned, not which code embeds which, so the maps were named by elimination: a
diagnostic copy of the base's readable bundle keeps the last object of one shape alive in a global
(the fallback of D3 as an experiment, never shipped), and the marks are counted again (five runs
each, `RowView`):

| kept alive | create, marks | replace, marks |
| --- | --- | --- |
| nothing (base) | 3, 43, 18, 22, 25 | 33, 30, 32, 2, 32 |
| a `LevelW` (its constructor's last instance) | 38, 18, 37, 3, 3 | 31, 34, 29, 2, 32 |
| **the reserved slot once `addLevel` gave it `levels`** | 3, 3, 18, 19, 16 | 14, 14, 1, 15, 13 |
| a `cloneSlot` result of each kind, with and without levels | 37, 22, 21, 42, 23 | 34, 33, 33, 19, 15 |
| every slot `insert` and `buildInto` store, by kind | 16, 14, 19, 19, 5 | 13, 13, 2, 1, 14 |
| all four | 18, 14, 16, 2, 2 | 11, 15, 15, 15, 14 |

So the map that dies is the reserved slot's after `addLevel` adds `levels` to it: the literal's map
lives in its allocation site, but the map it transitions to is held only weakly, and no object has
it once `buildInto` writes the row's instance over the shell, so every full GC that does not retain
maps (a `last-resort` one) clears it. Keeping it alive takes out of the list `record`,
`writableLevel`, `writableComponentAt`, `walkScopes`, `start`, `originOf`, `newComponent`,
`heldCompAt`, `compOf`, `#setComp`, `namesLevel`, `levelAt`, `level`, `componentAt`, `buildInto`,
`setEmits`, `adopt`, `dropSlot`, `levelComp`, `levelComps`, the `LevelW` getters, `clearSlot`,
`#cellW` and `madeAt`: the level path the profile named. What stays is what inline also has
(`_NxFragment`, `runEntry`, `place`, `madeOf`, `itemsOf`, `isFormula`, `heldFragment`,
`buildPosition`, `scan`, `replay`), plus `componentFragment`, `instantiateAt`, `aliasesOf` and
`folds` on `RowView`, none of which keeping a slot or a level alive changes. Ordered list for D3:

1. The reserved slot gains `levels` after it is made (task 3.1): supported, built first.
2. `cloneSlot`'s spreads and `cloneLevel` (task 3.2): keeping their results alive changes no count,
   so the list does not support it.
3. `held` and `made` changing kind (task 3.3): no deopt in the trace names a field ("dependent
   field type" marks are 6 in the whole page, none at the GC), so it is not built.

**Heap by shape (task 1.4).** `v8.writeHeapSnapshot` after three creates of 1k rows, by
constructor and first retainer (`snapret.py`), `RowView` against inline, base, bytes per row (Node,
no pointer compression):

| object | B/row |
| --- | --- |
| `LevelW` | 120 |
| `LevelW.props`, `.plain`, `.aliases`: 3 x (array 32 + elements 32) | 192 |
| the prop's computation record (`comp`) | 80 |
| its `cells` and the second `readers` list | 56 + 56 |
| the plain entry's `values` list | 56 |
| plain entries and cell records (`Object <- Array.[]`, +3,506 objects) | 148 |

D3's budget for the gate's `RowView` level (two props, an alias and `selected`):

| candidate | saves, B/row | against the 100 B bar |
| --- | --- | --- |
| one packed list for `props`, `plain` and `aliases` (array 32 + elements 16 + 6 x 8 in place of 192) | about 96 | under |
| no list for a level of up to two props: six fields on the level (+48) in place of the three lists | about 144 | over: built first |
| an exact prop's plain entry with its one value, no `values` list | about 56 | under |
| an alias as a cell kind and number in place of its ref | at most 30 here (the ref is a number already; what goes is its slot in the list, counted above) | under |

Together at most about 144 + 56 + 30 = 230 B a row, under the 243 the heap gate needs, and only the
second clears the bar on its own. So the heap gate may miss even with every candidate (open question
7); the miss goes to the owner, and the change is not widened. The candidates under the bar are not
built: their budget is the most each can give, so none can reach 100 B.

**`componentFragment` (task 1.5).** `RowView`, profiled as above, inclusive ms per step (create /
replace / append): `componentFragment` 7.56 / 7.95 / 7.81, of which `start` 4.78 / 5.28 / 5.19
(the row's body, `buildPosition`), `runProp` 1.48 / 1.42 / 1.52 (`exactProp` 0.64 / 0.52 / 0.56,
`engine.record` about 0.6), `newComponent` 0.52 / 0.45 / 0.45 (`number` 0.12, `addLevel` 0.08,
`insert` 0.03, `adopt` 0.03, `depthOf` 0.02), `aliasesOf` 0.15 / 0.17 / 0.10, `folds` 0.07 / 0.06 /
0.08, `madeOf` 0.07, `resolveReference` 0.09. `depthOf` anywhere in the step: 0.022 / 0.010 / 0.016
ms, under D4's 0.05 ms bar, so the depth carry (task 4.3) is dropped. The wrappers' own time:
`start` 0.07 to 0.13, `holdBody` 0.11, `placeBody` 0.10, `instantiateAt` 0.33; of what they look up
again, `heldCompAt` 0.02 to 0.05, `shareHeld` 0.03 to 0.04 and `streamOf` under the sampling.

**The diagnostic switch (task 1.6).** `bench-jfb.mjs --no-forced-gc` skips the forced `last-resort`
collection before each measured iteration (the memory sample keeps its own collection). With
`--gate` it is refused (exit 2). Its result has `protocol.forcedGc: false` and a `diagnostic` member,
and the report starts with "Diagnostic run, not a gate number".

### Part 2: append without re-indexing

**Built as designed.** `flush.ts`:

- `planRows`, the general path's plan split out of `rerunFor`: from the old rows, the new rows,
  which are new, which old rows stay and each row's length, it gives the removal splices, the moves,
  the splices of new rows, the rows that leave, the kept rows in their new order and the length
  before and after. It writes nothing and builds nothing. The general path calls it; `pnpm test`
  was green with the split alone, before the shortcut.
- `appended` and `appendRows`, after `sameRows`: a keyed loop with more items than rows whose first
  keys are the rows' keys by `sameKey` (a build from no rows included) writes each old row's item
  cell, builds the new rows with `buildRow`, collects their refs, writes a new `rows` list (the old
  one is copied, never pushed to), `listed`, `len` (old `len` plus the refs) and `adjust`, and
  calls `changedAt` with one splice at the old `len` only when there are refs. The doc comment
  states the three facts it rests on.
- `checkAppended`, in the metered build under `shortcutCheck.on`: asserts each old row's index cell
  holds its position and the block's old `len` is the sum of its rows' lengths, runs `planRows` for
  the same rows and fails unless its changes, rows that leave, kept order and lengths are the
  shortcut's (`differenceOf`, now exported from `engine.ts`), and counts `appended` (onto at least
  one held row) and `appendedEmpty` (no item inserted).
- `$session.setAppendShortcut(false)` (metered build) turns the shortcut off, as `setDeferral`
  does for the deferral, so a test can run the general path on the same input.

**Tests.** `session-shortcuts.test.mjs` reports the two counts and fails if no session script (and,
with `NX_SESSION_STRESS_DIR`, no stress script) appended onto held rows: 45 appended reruns onto
held rows in the session scripts, 0 inserting no item, all held to `planRows`. Since scripts do
append to held keyed lists (`session-updates` 6, `lean-live-tree-cases` 10, `lean-live-tree` 2,
`session-audit` 2, the rest in the limit probes' sweeps), no script and no golden was added. The new `test/session-append.test.mjs` (in `pnpm test`) compiles one program and
runs each case twice, with the shortcut on and checked and with it off, and compares every step's
batch, failure, fuel, meter report and `$session.dump`; it also requires the shortcut to have been
taken as often as the case says: plain keys in a hole, rows whose bodies are empty (`ol`, no op
written) and a list under the level `Listing` folds into (6 appended reruns, 2 inserting none); an
append that changes an old row's item; a new key that an old row holds and two new rows of one key
(`nx-ir-duplicate-key`, no batch, then an append that takes the shortcut); a new row whose build
fails (`10 / 0`, same failure, fuel, meter and state); an undone append and the same append again
(`keepUndo`); a reload, then an append; at the root, onto no rows (`Flat` from 0) and onto rows, of
rows with items and with none (`Bare`); record keys and a held key `0` given `-0` (general path, 0
appended; the same rows with `0` take the shortcut); and a realized item's loop of rows that hold no
items (1 appended, inserting none) and of rows that hold items (1 appended; the item is written
again with the new rows, review RF17). A NaN key cannot be written: the compiler refuses a float key,
and an int is never NaN; `sameKey` refuses one anyway (`NaN !== NaN`).

**Measured (task 2.6).** `steps.mjs`, eight runs of each build taken in turn (two sets of four),
warm least, ms:

| step | base | change | change - base |
| --- | --- | --- | --- |
| inline append 1k | 8.34 and 8.14 | 7.81 and 7.66 | -0.53 and -0.48 (about -6%) |
| `RowView` append 1k | 10.86 and 10.81 | 9.91 and 10.10 | -0.95 and -0.71 |
| inline replace 1k (general path) | 9.32 and 9.35 | 9.77 and 9.46 | +0.45 and +0.11 (noise: the second set's ranges overlap) |
| inline create 1k (a build from no rows: the shortcut) | 7.07 and 7.14 | 7.11 and 7.04 | within noise |

On the Mac, at about a third of these times, the inline append gain would be about 0.16 to 0.18 ms,
short of the 0.25 ms goal (open question 5). That is judged in the gate session (task 7.3); what is
left of the append's extra cost over a create is the dispatch's `make` over 2,000 rows and the loop's
evaluation of the old keys in `runFor`, both outside D2.

### Part 3: stable shapes, and fewer objects per level

**Built, in the order of part 1's list.**

1. **The reserved slot made with its first level (task 3.1).** `Live.insertReserved` makes the
   first `LevelW` (cells and computations from 0) and inserts the reserved slot as one literal with
   `levels` a member, set to it; `newComponent` calls it to start a chain and `addLevel` only for a
   later level. The reserved slot gains no member after it is made. A block slot still can: `newBlock`
   makes its literal without `levels`, and `Live.buildInto` sets `levels` on it when the block takes
   the place of a reserved shell (a folded stateless component whose body is a `for`; 292 times over
   the session scripts, review-codex-impl #8). Giving the block literal `levels` from the start was
   not built or measured, so the final-shape claim covers reserved slots only.
2. **`cloneSlot` per kind and `cloneLevel` (task 3.2): not built.** Part 1's list does not support
   it: keeping a clone of every kind alive changed no count on create or replace, and on append
   (where old rows are copied) keeping clones alive left 49 to 54 marks against 48 to 54. The
   spreads stay.
3. **A frozen marker for `held` or `made` (task 3.3): not built.** No deopt names either field; no
   reader was changed. `levels` keeps `undefined` for a slot with no levels.

**The trace again (task 3.4).** Marks "weak objects" at the forced GC in Node (`gcdeopt.mjs`, five
runs each, sorted), and the measured step's time after the GC, `RowView`:

| build | create, marks | replace, marks | append, marks | create / replace / append, ms (median) |
| --- | --- | --- | --- | --- |
| base | 6, 39, 43, 44, 48 | 31, 31, 31, 32, 33 | 48, 49, 50, 51, 54 | 37.8 / 46.5 / 62.2 |
| 3.1 | 3, 3, 4, 16, 38 | 13, 13, 14, 14, 14 | 47, 47, 48, 49, 50 | 25.0 / 37.1 / 60.4 |
| 3.1 and 3.5 (as committed) | 38, 39, 40, 42, 43 | 12, 14, 15, 15, 17 | 53, 53, 54, 56, 57 | 38.9 / 38.6 / 63.3 |
| 3.1 and 3.5, one `LevelW` kept alive (diagnostic only) | 3, 15, 16 | | 22, 22, 23 | 26.9 / - / 47.3 |

Inline is unchanged (create 2 to 16, replace 0 to 11, append 19 to 20). In Chromium, the readable
page's marks at the GC moved from 0, 47, 44 to 18, 17, 49 on create and from 29, 22, 16 to 20, 20,
20 on replace with 3.1; the page's engine time for the 6th create is too noisy here to tell the
builds apart (medians of seven pages: base 32.2 ms, 3.1 38.9, 3.1 and 3.5 32.1 on create; 38.0,
30.1 and 28.4 on replace).

So 3.1 does what part 1 predicted on create and replace. (The create half did not hold up on a
larger sample: part 6 has twenty runs of 3.1 alone with a median of 28.5 marks, in two modes, and
create after the GC at 30.5 ms against the base's 26.2 ms. The 26.1 ms of part 6 is the build as
kept, 3.1 with section 4 and without 3.5, so create after the GC came back to the base's only with
section 4's lighter placement work in it, and 3.1 alone is not shown to recover it (review-codex-impl
#9). The replace half did hold.) What is left
is the map of `LevelW` itself: it is a class instance's map, reached from the constructor's initial map through
transitions that hold it weakly, and once `clear` drops the last level nothing keeps it. Append
already showed it with 3.1 alone (keeping one `LevelW` alive took its marks from 48 to 21), and 3.5
puts more of the level path on that map (`partProp`, `partPlain`, `setPartPlain` and the getters
read its fields), so create's marks come back. Keeping one `LevelW` alive is D3's fallback, which
needs the owner's yes (open question 6): **not built; it is the owner's call**, with the numbers
above (create back to about 3.1's, append from 63 to 47 ms in this harness). Without it, 3.5 gives back
all of 3.1's create gain under the forced GC in this harness (37.8 ms on the base, 25.0 with 3.1,
38.9 with 3.5; a median of 4 marks back to 40) and keeps 3.1's replace gain, for its heap. Gate 2's
create row is measured under that GC, so whether 3.5 stays was put to the owner (review RF14),
who took it out on 2026-12-15 (part 6).

**Fewer objects per level (task 3.5): the second candidate built, measured, then taken out.** It
cleared its bar and was committed with 3.1 (`fcc98200`); on 2026-12-15 the owner decided to take it
out (review RF14), and *Part 6* has the numbers without it. What follows is what was built and
measured. Part 1's budget put
only "no list for a level of up to two props" over the 100 B bar; it was built first, and the
others were not (each at most 56 B). A `LevelW` holds its prop cells, plain entries and alias refs
as six fields (`cell0`, `cell1`, `plain0`, `plain1`, `alias0`, `alias1`) with their counts in one
number (`counts`, two bits each), or in `wide` (three lists) once any list has more than two. The
`props`, `plain` and `aliases` members of the part are getters and setters: a getter of the field
form makes a new list (so the cold readers, the census, the dump, identity, reload, keep working
unchanged) and a setter stores into the fields. The hot readers and the two writers of one plain
entry go through `partProp`, `partPropCount`, `partPlain`, `partPlainCount`, `partAlias`,
`partAliasCount` and `setPartPlain` (`live.ts`), which read the fields of a level and the lists of a
component instance: `#cellW`, `levelCellIndex`'s cell, `compOf`, `#setComp`, `heldCompAt`,
`levelComps`, `propRef`, `propRunsToSame`, the level rerun count and the forgetting of a dropped
slot's levels (`flush.ts`), the body scope's prop count (`lean.ts`), `walkScopes` (`engine.ts`),
`propValue`, `setEmits` and `runProp`'s write (`place.ts`). `cloneLevel` copies the fields
(`LevelW.copy`). No cell or computation number changed; the census, identity and reload goldens
pass unchanged.

Its measurement against the bar: the heap snapshot by shape after three creates of 1k rows went
from 11,809 to 11,662 KB (-147 B a row; `LevelW` 120 to 164 B, three lists of 64 B gone), and
`steps.mjs` heap after 1k rows from 2,458 to 2,299 KB (-159 B a row, four runs each). Both clear
100 B. In Chromium, with pointer compression, the saving per row is about half (the lists' words are
4 bytes there): about 75 B a row where the gate runs, under the bar, which D3 sets on the Node
measures. A level with more than two prop cells, plain entries or alias refs (two props and a
handler, for one) is stored wide and is heavier than on the base: its `LevelW` is 164 B against 120,
and it holds the `wide` object besides its three lists. The gate's `RowView` is not one; many of
the levels the session scripts build are.

**Measured (task 3.6).** `steps.mjs`, four runs of each in turn, warm least, ms, against section 2:

| step | section 2 | section 3 |
| --- | --- | --- |
| `RowView` create 1k | 9.41 (9.34 to 9.71) | 9.58 (9.45 to 9.73) |
| `RowView` replace 1k | 12.48 (12.29 to 12.67) | 12.51 (12.28 to 12.77) |
| `RowView` append 1k | 10.12 (9.83 to 10.37) | 10.15 (10.08 to 10.32) |
| `RowView` heap, 1k rows | 2,458 KB | 2,299 KB |
| inline create, replace, append | 6.98, 9.47, 7.73 | 7.12, 9.40, 7.83 |
| inline heap | 1,898 KB | 1,910 KB |

`steps.mjs` forces no GC, so 3.1 does not show in it; the first try of 3.5 made the setters rebuild
all three lists and cost 0.9 ms on `RowView` replace, and the setters now write only their own
fields. The heap gate needs 6.03 MB on the Mac (243 B a row less than 6.27); 3.5 gives about 150 B in
Node and less in Chromium, so the heap part of gate 2 may still miss (open question 7).

### Part 4: lighter per-placement work

**Built.**

- **`folds` (task 4.1).** Under `FOLD_BOUNDS` the answer for a placement that starts a chain is
  kept per construction node (`Statics.chainStarts`, by module, template and node, which fix the
  declaration and level 0's computations), with the capture count it was found for; a lowered
  bound (`setFoldBounds`) computes it every time, as before, since the statics outlive the script
  that lowered it. The metered build computes it again on every kept answer and fails on a
  difference. The `foldBounds` scripts pass unchanged.
- **`aliasesOf` (task 4.2).** Which props are aliases and the slot each one's node reads is kept per
  `PropHoles` (`Statics.aliasSlots`); only the walk to each slot's cell (`originOf`) runs per row.
- **The depth carry (task 4.3): dropped.** Part 1 measured `depthOf` at 0.010 to 0.022 ms per 1k
  rows, under the 0.05 ms bar.
- **The exact prop's record (task 4.4, conditional): built and kept.** `recordExact` (`place.ts`)
  writes the record of an exact prop in a build directly when the computation still has the empty
  record and read cells alone (no input, not overridden, not captured): `Live.newRecord` joins the
  computation to each cell's readers and gives the record `Live.record` would, the mark is cleared,
  no link is added (none is due with no input on either side), and the plain entry is written once
  with the record and the value (before, `Engine.record` wrote it with the old values and `runProp`
  wrote it again). Under `shortcutCheck` the metered build runs `Engine.record` again over it from
  the same reads and fails unless the record is the same, no link was added, the mark is clear and
  every cell lists the computation; `session-shortcuts.test.mjs` counts them (3,402, every exact
  prop) and requires one. Its measurement against the bar, `steps.mjs` `RowView` create warm least,
  without and with it: four runs in one order, 9.59 against 9.29 ms (-0.30; inline, which has no
  prop, moved -0.30 too in that set), then six runs in both orders, 9.29 against 9.04 (-0.25;
  inline -0.05). So about 0.20 to 0.25 ms per 1k rows: at the bar, and kept. It repeats
  `Engine.record`'s logic for this one case, which the metered check holds to it.
- **The wrappers (task 4.5).** Of what part 1 named, the part `componentFragment` just made is
  passed to `start` (no `componentAt` again), and `start` passes a level to `buildPosition` (no
  `live.level` again for its body's `Made`). `heldCompAt`, `shareHeld` and `streamOf` look up
  what the callee makes or keys by its own arguments (0.02 to 0.05 ms each), so nothing is passed
  for them; `depthOf` is part 4.3's.

**Measured (task 4.6).** `steps.mjs`, warm least, ms, four runs of each in turn:

| step | section 3 | 4.1, 4.2, 4.5 | and 4.4 |
| --- | --- | --- | --- |
| `RowView` create 1k | 9.70 (9.22 to 10.05) | 9.59 (9.03 to 9.78) | 9.29 (9.25 to 9.63) |
| `RowView` replace 1k | 12.72 (12.18 to 14.08) | 12.55 (12.35 to 14.11) | 12.41 (12.32 to 12.49) |
| `RowView` append 1k | 10.32 (10.03 to 10.67) | 10.21 (10.04 to 10.83) | 9.83 (9.70 to 9.96) |
| `RowView` heap | 2,288 KB | 2,321 KB | 2,298 KB |
| inline create, replace, append | 7.29, 10.24, 8.09 | 7.33, 10.00, 8.25 | 7.03, 9.77, 7.60 |

This set was noisier than the others (inline, which none of section 4 touches, moved by as much as
`RowView`); the six balanced runs of 4.4 above are the better measure of it. 4.1, 4.2 and 4.5 are
within the noise on their own, as part 1's profile predicted (`folds` 0.07 ms, `aliasesOf` 0.10 to
0.17 ms per 1k rows profiled).

### Part 5: conformance, stress and size

**Tests (task 5.1).** `pnpm test` in `runtime/typescript`: green, every session script (208 of 208,
5,466 steps on three runs), identity comparison (4,046), render-once record and API check byte for
byte with Rust's goldens, and the new `session-append.test.mjs` (10 of 10). No golden was written
again and no census moved. `pnpm test` in `packages/web`: 51 of 51, and 4 of 6 in the browser
tests with 2 skipped for want of playwright's own Chromium; with `CHROME=/opt/pw-browsers/chromium`
all 6 pass.

**The Rust stress emit (task 5.2).** `NX_SESSION_STRESS_EMIT=/tmp/stress1 cargo test --release -p
nx-ir-runtime --features metered --test session_stress` (the default four seeds of 40 steps) passes
and writes 804 scripts; `session-stress.test.mjs` replays all 804 (123,636 steps on three runs,
2,666 failing steps compared as such), all equal. `session-shortcuts.test.mjs` over a quarter of
them passes: 201 scripts, 18,965 held fragments and 4,510 exact props compared with the run, 4,510
exact props' records written directly and held to `Engine.record`'s, and 36 appended reruns onto
held rows in the stress replay (45 in the session scripts), each held to `planRows`.

**A longer stress run (task 5.3).** Six seeds of 60 steps from base seed 9001 (release, metered):
Rust passes in 87 s and writes 1,206 scripts; the TypeScript replay passes 1,206 of 1,206 (285,426
steps on three runs).

**Bundle size (task 5.4).** Minified, then gzipped at level 9, bytes:

| bundle | base | change | delta |
| --- | --- | --- | --- |
| guarded session `dist/src/session/index.js` | 207,119 / 66,433 | 211,439 / 67,675 | +4,320 / **+1,242** |
| metered session `dist/src/session/metered.js` | 228,852 / 73,614 | 234,430 / 75,451 | +5,578 / +1,837 |
| jfb `nx-sink` page (esbuild production) | 403,807 / 131,713 | 408,136 / 132,878 | +4,329 / +1,165 |

With 3.5 the guarded bundle grew 1,242 B gzipped, **218 B over the owner's 1 KB budget** (open
question 4): reported to the owner; with 3.5 taken out it is under (part 6). By section,
gzipped: D2 +226, 3.1 +41, 3.5 +607 (the level's fields, its getters and setters and the `part*` accessors), 4.1, 4.2 and 4.5 +210, 4.4 +158. Taking out 4.4
(at its bar) alone leaves it at about +1,084 B, still 60 B over; taking out 3.5 alone brings it to
about +635 B, under the budget.

**Before and after, the whole change (with 3.5, as of section 5; part 6 has it without).**
`steps.mjs`, four runs of each in turn, warm least, ms (this set ran on a faster moment of the container than the earlier parts: compare within the table):

| step | inline base | inline change | `RowView` base | `RowView` change |
| --- | --- | --- | --- | --- |
| create 1k | 5.13 | 5.11 | 6.79 | 6.50 (-4%) |
| replace 1k | 6.97 | 6.96 | 9.23 | 8.78 (-5%) |
| append 1k | 6.07 | 5.60 (-8%) | 7.84 | 6.96 (-11%) |
| create 10k | 66.83 | 63.29 | 89.09 | 82.75 (-7%) |
| heap, 1k rows | 2,052 KB | 1,954 KB | 2,518 KB | 2,291 KB (-9%) |

`RowView` over inline goes from 1.32 to 1.27 on create, 1.32 to 1.26 on replace, 1.29 to 1.24 on
append and 1.23 to 1.17 on the heap in Node, where no GC is forced; the gate's forced GC is what
3.1 and the fallback of part 3 are about, and only the Mac gate (section 7) says where the ratios
land. The inline append's -0.47 ms here is about -0.16 ms at the Mac's speed, short of the 0.25 ms
goal; that is judged in the gate session.

**Left for the owner.**

- D3's fallback (one `LevelW` kept alive): not built without the owner's yes (open question 6);
  part 3 measures what it would give, and part 6 says why it still bears on create.
- `rowprop` select (out of scope, *Later*): with 3.5 it was about +9% cold against the base; without
  it, it is within the noise (part 6).

### Part 6: 3.5 taken out (2026-12-15)

**The owner's decision.** Of the three choices review RF14 put (keep 3.5 with the fallback, keep it
without, take it out), the owner took it out on 2026-12-15, the reviewer's recommendation: it
cleared its 100 B bar in Node only (147 to 159 B a row; about 75 B in Chromium, where the gate
needs 243), gave back 3.1's create gain under the gate's forced GC, was 607 B of a guarded bundle
218 B over budget, made a level with more than two entries of a kind heavier than on the base, and
was the likely cause of the `rowprop` cold regression. It is taken out by a commit on top of
section 6, not by rewriting history: `LevelW` holds its `props`, `plain` and `aliases` lists as on
the base again, and the `part*` accessors, `setPartPlain`, `WideLevel` and `LevelW.copy` are gone,
their readers back to the lists (`recordExact`, from 4.4, reads and writes `plain` directly). 3.1
(`Live.insertReserved`), D2, D4's caches and 4.4 are kept.

**Tests.** `pnpm test` in `runtime/typescript`: green, 208 of 208 session scripts (5,466 steps on
three runs), 3,402 exact props' records written directly and held to `Engine.record`'s, 45 appended
reruns held to `planRows`, `session-append.test.mjs` 10 of 10. `packages/web`: 51 of 51, and 6 of 6
browser tests with `CHROME=/opt/pw-browsers/chromium`. The stress emit of task 5.2 (`/tmp/stress1`)
replays 804 of 804 (123,636 steps), and `session-shortcuts` over a quarter of it 201 of 201 (4,510
exact props, 36 appended reruns). No golden was written again and no census moved.

**`steps.mjs`.** Six runs of each build, the order alternated (base, with 3.5, without; then the
other way), warm least, ms, median of the six with their range. This container was noisier than in
the earlier parts (ranges of ±10%): compare within the table.

| step | base `c83fd616` | with 3.5 (`f3c9b080`) | without 3.5 |
| --- | --- | --- | --- |
| inline create 1k | 6.28 (5.60 to 6.65) | 6.04 (5.29 to 6.44) | 6.29 (5.83 to 6.45) |
| inline replace 1k | 8.06 (7.36 to 9.44) | 8.37 (6.96 to 9.07) | 8.50 (7.57 to 9.21) |
| inline append 1k | 7.15 (6.65 to 8.15) | 6.78 (6.23 to 7.10) | 7.00 (6.40 to 7.57) |
| inline heap, 1k rows | 1,944 KB | 1,955 KB | 1,920 KB |
| `RowView` create 1k | 8.20 (7.01 to 8.81) | 7.90 (7.00 to 8.21) | 7.62 (6.39 to 7.90) |
| `RowView` replace 1k | 11.17 (9.37 to 12.00) | 10.43 (8.90 to 11.53) | 10.86 (10.21 to 11.32) |
| `RowView` append 1k | 9.62 (8.17 to 10.19) | 8.54 (7.34 to 9.03) | 8.32 (7.19 to 8.81) |
| `RowView` heap, 1k rows | 2,485 KB | 2,301 KB | 2,469 KB |
| `rowprop` select, cold least | 24.41 (23.21 to 27.18) | 27.46 (23.89 to 28.75) | 24.98 (21.50 to 26.67) |
| `rowprop` select, warm least | 5.44 | 5.28 | 5.51 |

So the `RowView` heap goes back to about the base's (-16 KB, against -184 KB with 3.5): the heap
part of gate 2 is expected to miss (open question 7), as it was with 3.5. The times are within the
noise of the builds with and without 3.5; `rowprop` select cold, +12% with 3.5 in this set, is
within the noise of the base without it.

**The deopt marks under the forced GC** (`gcdeopt.mjs` as in part 3, readable guarded bundle,
`RowView`; the marks "weak objects" at the GC and the measured step's ms after it, medians):

| build | runs | create, marks | create, ms | replace, marks | append, marks | replace / append, ms |
| --- | --- | --- | --- | --- | --- | --- |
| base | 5 | 19 (4 to 45) | 26.2 | 31 | 49 | 48.9 / 64.7 |
| with 3.5 (`f3c9b080`) | 25 | 37 (15 to 42; 2 runs under 30) | 32.8 | 15 | 52 | 33.5 / 53.7 |
| without 3.5 | 25 | 34 (3 to 39; 12 runs at 15 or under) | 26.1 | 14 | 44 | 34.5 / 49.7 |
| 3.1 alone (`fcc98200` without 3.5, no section 4) | 20 | 28.5 (3 to 43; 10 runs at 20 or under) | 30.5 | | | |

Create's marks are two-moded in every build: about 3 to 20 when the `LevelW` map survives the GC,
about 35 to 43 when it dies (the high runs list the `LevelW` getters, `get linked`, `get module`,
`get declaration`, with `walkScopes`, `compOf`, `#cellW` and the level path of part 1). With 3.5
nearly every run is high; without it about half are low, and the median create after the GC is the
base's (26.1 against 26.2 ms; 32.8 with 3.5). Part 3's 3.1 median of 4 was five runs, and twenty
runs of 3.1 alone here give 28.5: it was the low mode's luck, not a second effect. Replace keeps
3.1's gain (31 marks to 14, 48.9 ms to 34.5). What decides create is the `LevelW` map, which only
D3's fallback (open question 6) holds; that stays the owner's call.

**Bundle size.** Minified, gzipped at level 9, bytes:

| bundle | base | with 3.5 | without 3.5 | without - base |
| --- | --- | --- | --- | --- |
| guarded session `dist/src/session/index.js` | 207,119 / 66,433 | 211,439 / 67,675 | 209,164 / 67,077 | +2,045 / **+644** |
| metered session `dist/src/session/metered.js` | 228,852 / 73,614 | 234,430 / 75,451 | 232,155 / 74,820 | +3,303 / +1,206 |
| jfb `nx-sink` page (esbuild production) | 403,807 / 131,713 | 408,136 / 132,878 | 405,859 / 132,310 | +2,052 / +597 |

The guarded bundle is 644 B gzipped over the base, **380 B under the owner's 1 KB budget** (open
question 4; part 5 estimated +635); taking 3.5 out saved 598 B gzipped.

### Part 7: the Mac gate (2026-12-15)

The owner ran D6's protocol on the Mac in one session: the gate on the base `c83fd616` and on the
change `6b1f1b1b`, then `steps.mjs` for both (`packages/web/bench/jfb/results/2026-12-15-mac-steps.md`,
with `2026-12-15-mac-speed.json` and `2026-12-15-mac-main-baseline.json`). Tasks 7.1 and 7.2.

**The goals (task 7.3).**

| goal | result |
| --- | --- |
| Gate 1: `nx-sink` append 1k at or under 1.08x React | **Pass**: 1.05x (1.10x on 2026-12-14) |
| Gate 1: `steps.mjs` inline append 1k, warm least, at least 0.25 ms under the base | **Pass**: 2.40 against 2.66 ms, -0.26 ms |
| Gate 1 target (reported, not a goal): create, replace, append at or under 1.05x React | create 1.06x, a miss; replace 1.01x and append 1.05x meet it |
| Gate 2: `RowView` within 5% of `nx-sink` on every row and the heap | **Miss** on create 1.09x, replace 1.06x and the heap 1.11x; create 10k (1.051x) and append (1.046x) pass as printed, narrowly |
| Gate 4: no row, nor the heap, more than 3% slower than the base | **Pass**: the worst is 1.020x (`nx-sink` remove) |

**The heap.** Heap snapshots by shape after 1k rows hold the same per-row objects on the base and
on the change: no object the session keeps per row differs between them. The browser heap's
difference is V8's compiled code: the `RowView` page holds about 49 KB more of it on the change,
optimized code for `aliasesOf`, `buildPosition` and a scope lookup. That is what gate 2's and gate 4's heap ratios saw, and why D6 now has a heap without
compiled code (D6's addendum). In `steps.mjs` one heap reading is two-moded on the Mac, about 1.63
or 2.15 MB for `RowView` in either build, so the `RowView` / inline heap ratio's move from 1.22x to
1.28x is noise: one reading of each build fell in a different mode. `steps.mjs` now reports the
median of five readings.

**Create.** `RowView` create's script time in the gate run fell from 7.92 to 7.53 ms, but the GC
and other work took most of that back: the row is only 0.31 ms faster than the base, so gate 2's
create ratio barely moved (1.10x to 1.09x).

**The stop rule (D1).** Goal 1's append goals pass and gate 4 passes; gate 2 misses on create,
replace and the heap, the heap as the design foresaw once 3.5 was taken out (open question 7), and
by a measure that counts compiled code. D1 allows one profile-guided round on a miss. **The
decision is the owner's.** The recommendation is to accept the result without another round: the
heap miss is compiled code, not the session's storage, and the script time a round would take off
create is mostly eaten by the GC and other work, as this round's was.
Tasks 8.x (*As built* complete, sync, archive) wait for that decision.

### Part 8: the owner's decision

On 2026-12-15 the owner accepted the result without another profile-guided round (task 7.3, D1's
stop rule): gate 1 create (1.06x React) and gate 2 create (1.09x), replace (1.06x) and heap
(about 1.12x without compiled code) stay missed. What is left on create and the heap is the prop's
own computation and cells per `RowView` row and V8's handling of level code under the forced GC;
merged prop entries or compiled templates (*Later*) are the levers for it.
