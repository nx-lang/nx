## Why

`add-lean-live-tree` (archived 2026-12-14) folded stateless placements and cut the live tree to two
slots a row. Its D8 re-gate on the owner's Mac (`packages/web/bench/jfb/results/
2026-12-14-mac-steps.md`, `2026-12-14-mac-lean.json`, `2026-12-14-mac-main-baseline.json`) still
missed two gates, and the owner accepted the misses:

- Gate 1: `nx-sink` is 1.07x React on create 1k and 1.10x on append 1k. Replace passes at 1.02x.
- Gate 2: `nx-sink-rowview` is 1.10x `nx-sink` on create, 1.11x on replace, 1.08x on append, 1.06x
  on create 10k and 1.09x on the heap (6.27 MB against 5.74).

The profile of the same day (`lean-live-tree/profile-2026-12-14.md` in the project files) and the
owner's Mac measurements put the misses in three places:

1. **Append re-checks every row.** A keyed list that only gains rows at its end goes through the
   general path of `rerunFor` (`flush.ts`): a key map of every old row, a write of every old row's
   item and index, a length per row, a longest increasing run and a move plan that moves nothing.
   Its cost is not measured yet. On the Mac an inline append of 1k rows to 1k is 0.48 ms slower
   than a create of 1k (2.67 against 2.19 ms warm), and that difference also holds the loop's
   evaluation of the 1,000 old keys, which stays. So the most this item can give is under 0.5 ms
   of the 23.3 ms row, about 0.02x. Task 1.2 measures it.
2. **The level path is fragile under the gate's forced GC.** bench-jfb forces a last-resort major
   GC before each measured iteration, as upstream does. After it V8 drops optimized code for 34
   functions on the `RowView` path against 13 inline. Almost all are level functions (`level`,
   `levelAt`, `writableLevel`, `addLevel`, `aliasesOf`, the `LevelW` getters). Without the forced GC
   the `RowView` gap on the Mac halves on create (1.09 to 1.04x) and replace (1.10 to 1.06x), but
   not on append (1.08 to 1.07x) or create 10k (1.07x). The suspects are object spreads in
   `cloneSlot` and `cloneLevel`, a reserved slot that gains `levels` after it is made, and fields
   whose type changes. A `RowView` row also keeps about 650 B more than an inline row: the `LevelW`
   record and its three arrays (about 303 B) and the prop's computation, cells and readers (about
   200 B).
3. **Each placement does work the declaration could do once.** `componentFragment` (`place.ts`)
   costs about 3.1 ms per 1k rows in the Node profile: `runProp` 1.28 ms, `newComponent` 0.39, the
   `holdBody` wrappers about 0.5, `aliasesOf` and `folds` about 0.2. On the Mac the `RowView` gap
   per 1k rows is the `selected` prop (about 1.0 ms create, 1.2 replace, 1.0 append, 0.18 MB) and
   the placement (about 1.3, 0.9 and 0.9 ms, 0.28 MB).

## What Changes

- **Append without re-indexing.** When a keyed `for` reruns and its new keys start with exactly
  the keys its rows hold, in order, the old rows keep their positions. The rerun writes each old
  row's item cell (a write of an equal value changes nothing, as today), builds the new rows, and
  writes one splice at the old length, or none when the new rows hold no items. It builds no key
  map, no move plan and no length table.
- **Stable shapes on the level path.** Records on the level path are made in their final shape,
  with every field set in one order and of one type: the reserved slot (made with `levels` set), a
  slot's shell copy (a copy function per kind), a level's copy (`carried` set in the constructor
  only). No object spread on these paths.
- **Conditional: fewer objects per level.** Packed `props`, `plain` and `aliases` lists, no list
  for a level of up to two props, no `values` list for an exact prop's plain entry, and an alias
  kept as a cell kind and number. Each is kept only if it saves at least 100 B a row on the heap
  (design D3). Every level accessor gains a branch, other cases pay a little, and merged prop
  entries or codegen would do it better later. The heap gate needs about 243 B less a row, so it
  may miss without them; a miss goes to the owner.
- **Lighter per-placement work.** The fold decision (per fold bounds), the first level's
  computation count and the static part of `aliasesOf` are cached per declaration and construction
  node. The wrappers get values their callers have instead of looking them up again. The component
  depth of a loop's rows is walked once per build of the loop, if the profile shows it is worth it.
- **Conditional: the exact prop's record written directly.** Kept only if it saves at least 0.2 ms
  per 1k rows on `RowView` create (design D4). It repeats `engine.record`'s logic and could drift
  from it.
- **Profile first, then build, then measure.** Each item starts from a profile that confirms where
  the time goes. The Mac gate runs once at the end, with the owner's go-ahead. A goal that still
  misses after one profile-guided round goes to the owner in writing, with no further rounds.

Every change is a TypeScript session optimization. No batch, fuel count, meter count, census,
identity path, reload report or render-once record moves, and no golden is written again. The Rust
engine is unchanged.

Not in this change: folding a simple prop into its reader (D10's merged prop entries in
`add-lean-live-tree`). It would renumber cells and computations in both runtimes and move the Rust
goldens. It is a later option, best done with compiled templates (codegen, stage 5).

Also not in this change: the select-all-props regression (`rowprop` select 1.79 to 1.94 ms warm,
8.55 to 10.01 cold on the Mac). A fix adds caches inside the decision of which runs are deferred
and charged, so fuel could move, for about 0.15 ms. The owner moved it to *Later* on 2026-12-14.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `typescript-ir-runtime`: "TypeScript session optimizations change no output" names the append
  shortcut, the census and the metered check of that shortcut against the general path's plan.

## Impact

- TypeScript: `runtime/typescript/src/session/` (`flush.ts`, `live.ts`, `place.ts`, `lean.ts`,
  `engine.ts`), its tests and `bench/steps.mjs`.
- Bench: `packages/web/scripts/bench-jfb.mjs` may gain a diagnostic switch that skips the forced GC.
  The gate keeps the forced GC.
- Rust, goldens, the IR format and every host API: unchanged.
- Bundle: the guarded session bundle may grow a little; the growth is reported.
