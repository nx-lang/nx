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
10.01 against 8.55 cold.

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
- Append re-checks and re-indexes every existing row: about 0.9 ms per 1k-row append.

The owner's Mac measurements of the same day split the `RowView` gap per 1k rows into the
`selected` prop (about 1.0 ms on create, 1.2 on replace, 1.0 on append, 0.18 MB) and the placement
(about 1.3, 0.9 and 0.9 ms, 0.28 MB).

## Goals / Non-Goals

**Goals:**

- Gate 2: `nx-sink-rowview` within 5% of `nx-sink` on every row and on the JS heap.
- Gate 1's append row improves toward 1.05x React (from 1.10x). 1.05x is the target, and so are
  create and replace at or under 1.05x; only the improvement on append is a goal.
- No row of the nine, and not the heap, more than 3% slower than the baseline (gate 4, with this
  change's base in place of `main`); `nx-wasm` gets the same check against its own column.
- `rowprop` select back to `main`'s time, if the optional item D5 is built.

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
- A change to the gate protocol. The forced GC stays, as upstream's does.

## Decisions

### D1. Profile first, and a stop rule

Each item starts with a profile that names where its time goes, taken on the readable bundle
(`NX_SESSION_READABLE=1`) with the scripts of the 2026-12-14 profile, and recorded in *As built*.
An item whose profile does not show the cost this design assumes is reported and not built.

For D3, the profile must name the maps that die. The first run uses `--trace-deopt-verbose` and
`--trace-maps` (or `--trace-maps-details`) on the readable jfb page with the forced GC, and lists
the deopted functions with the map or constant each embedded. The fixes of D3 are then made in the
order of that list.

**Stop rule.** After D2 to D4 (and D5, if built) and the Mac gate run, one more profile-guided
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

Then, in this order, which is the general path's order for the same input:

1. For each old row, in position order, write its item cell. Its index is its position, so its
   index cell is not written (the general path's write of an equal index changes nothing). Its key
   is the one it holds, so it is not written.
2. Build the new rows, in position order, with `buildRow`.
3. Write one splice at the block's old length, removing nothing and inserting the new rows' refs
   in order. The block's new length is the old length plus the new rows' lengths. The block's
   `listed` flag is the loop's.

The general path gives the same changes for this input. No row is gone, so no removal splice. The
kept rows are in their old order, so the increasing run holds them all and no move is written. The
new rows are one run at the end, so one splice at the sum of the old rows' lengths, which is the
block's old length. So the batch, the marks, the fuel and the meter are the same.

The metered build checks it. Under `$session.shortcutCheck.on` (the check `Engine.recheck` already
runs for held fragments and exact props, review RF31 of `add-lean-live-tree`), each appended rerun
also computes the general path's change list for the same rows and fails on any difference, and
asserts that the block's old length is the sum of its old rows' lengths. `session-shortcuts.test.mjs`
requires appended reruns on the session scripts and on the stress replay, and reports how many.

What this does not remove: `runFor` still evaluates the iterable and every key. The profile of D1
says how much of the 0.9 ms that is. If most of it is in `runFor`, the design is reported back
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
  over it, with `levels` copied only when the shell had some.
- Fields whose type changes over a slot's life: `levels` (`undefined`, one `LevelW` or an array),
  `held` (`undefined`, then a record), `made` (`undefined` or a `Made`).

The rule: every record on the level path is made in its final shape, with every field present from
its first write, in one order, and each field of one kind of value.

- The reserved slot is made with `levels` set (to the first level, which `newComponent` already has
  in hand, or to a shared empty marker). It does not gain a field later.
- `cloneSlot` copies each kind with a function that writes the kind's fields in its declared order,
  not a spread. The same for `cloneLevel`, with `carried` set in the constructor only.
- A field that is `undefined` and later an object starts as a shared frozen marker of the same
  shape where the readers allow it (for example a `NO_HELD` record). Where a reader tells the two
  apart by `undefined`, it is changed to test the marker.
- `levels` stays `LevelW | LevelW[]` (part 9, deviation 2, saves an array per row), but is never
  `undefined` on a slot kind that can hold levels.

If the D1 trace shows that a map dies even in its final shape (no live object holds it after the
GC), the fallback is to keep one module-level instance of each final shape alive. That is a V8
detail, not a design, so it is used only if the trace says so, and it is stated in *As built*.

**Fewer objects per level.** The numbering stays as it is: a level numbers its captures, then every
declared prop, an alias's placeholder included (part 8, deviation 2), and its computations from its
`comps`. What changes is only how a level stores them:

- A level whose `aliases` list is the same for every row of a declaration and construction node
  (the same props are aliases, and each alias reads the same cell of the creator) shares one frozen
  list. Where the cell refs differ per row, the list stays per row.
- A level with one prop and one plain computation keeps them without a list of its own where the
  accessors allow (the single-level fast path of part 10 is the model).
- An exact prop's plain entry keeps its one value without a one-element `values` list, if the
  readers of `values` allow it.

Target: about 270 B less per `RowView` row, which brings the heap from 1.09x to about 1.05x. Each
step is measured with a heap snapshot by shape, as in part 10.

### D4. Lighter per-placement work

In `componentFragment` and below:

- **`folds`.** The declaration's fold is cached already (`Statics.fold`). The first level's
  computation count (`holeCount + 2` of the construction's template node) is cached per template
  and node. The decision for a placement that starts a chain depends only on the declaration, the
  node and its capture count, so it is cached per declaration and node, with the capture count in
  the key.
- **`aliasesOf`.** Which props are aliases, and of which cell of the creator, is fixed by the node
  and the declaration. That part is computed once per node and kept in the statics. Only the cell
  refs are made per row.
- **`depthOf` for a level.** A level added to a reserved slot is one component step below the level
  before it on the same slot. Its depth is that level's plus one, not a walk to the root. The
  metered build checks it against the walk. `maxComponentDepth` fails at the same placement, with
  the same diagnostic.
- **The exact prop's record.** `exactProp` knows its cells (the slots of the static read, each a
  cell of the scope), so it writes its record directly, without the general `engine.record`
  path's work. The metered shortcut check compares the record with the one `engine.record` writes.
- **The wrappers.** `start`, `holdBody`, `placeBody` and `instantiateAt` each look up things the
  caller has (`streamOf`, `heldCompAt`, `depthOf`). The profile of D1 names which are repeated, and
  those are passed down instead.

None of these changes what is placed, in which order, or what is charged.

### D5. Optional: the select-all-props regression

The cold profile put the `rowprop` regression in `runsToSame` (`flush.ts`, inclusive 1.40 to 4.66
ms) through `levelOfComp`, `propRunsToSame` and `entryRunsToSame`, in `environmentOf` and
`environmentUnder` walking levels, and in the level accessors. Candidates: pass the level that
`runsToSame` found to `propRunsToSame`; keep `levelOfComp`'s answer for a slot during one write's
reader loop; keep a level's environment for one row's rerun.

`runsToSame` decides which runs are deferred and charged without running. That decision must not
move for any reader. So D5 is built only if each candidate leaves the decision the same by
construction, and the metered build checks it: under the shortcut check, each `runsToSame` call is
answered by the fast path and by the path of the base, and any difference fails. If a candidate
cannot be made so, it is dropped and reported.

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
- **The deferral is subtle.** → D5 is optional, checked call by call, and dropped if it moves
  anything.
- **Append may stay above 1.05x React.** The append shortcut removes the re-check, not the loop's
  evaluation of every key, and inline append also pays general engine allocation. → Append's goal
  is an improvement; 1.05x is a target, and a miss goes to the owner.
- **Bundle growth.** Per-kind copy functions and caches add code. → Measured and reported; see open
  question 4.

## Migration Plan

None. No format, API or golden changes. The change can be reverted commit by commit.

## Open Questions

1. **Base revision.** The gate's base is the commit this change starts from (the archive of
   `add-lean-live-tree`, `8946972a`, or the merge of PR #107 on `main` if it lands first).
   *Recommendation:* whichever is on `main` when the change starts; the two differ only in OpenSpec
   files.
2. **A diagnostic switch for the forced GC.** The 2026-12-14 no-GC Mac run was ad hoc.
   *Recommendation:* add `--no-forced-gc` to `bench-jfb.mjs`, refused together with `--gate`, and
   mark its results as diagnostic. The gate keeps the forced GC.
3. **D5 (select-all-props).** *Recommendation:* build it only if D1's profile confirms the
   regression on the Mac protocol and each candidate passes the call-by-call check; otherwise leave
   it for a later change.
4. **Bundle budget.** `add-lean-live-tree` grew the guarded session bundle by about 10.8 KB gzipped
   against `main`. *Recommendation:* no more than +1 KB gzipped for this change, reported; more
   goes to the owner.
5. **Append target.** 1.05x React on append may need work outside this change (dispatch and
   evaluator, inline allocation). *Recommendation:* accept an improvement on append as this
   change's goal, and decide on the rest from the profile in *As built*.
6. **The fallback of D3 (keeping instances alive to pin maps).** *Recommendation:* allowed only if
   the trace shows final shapes are not enough, and only with the owner's yes, since it ties the
   code to a V8 detail.

## Later

- Merged prop entries (a simple prop folded into its reader), with compiled templates (codegen).
- Inline engine allocation (`instance`, `Live.record`, `runEntry`; ranked 5 in the profile).
- The `make` action's normalization in dispatch (ranked 6).
- The bundle: level accessors folded into the component accessors; the templates checker (ranked 7).
