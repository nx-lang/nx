## 1. Baseline and profile (design D1)

- [ ] 1.1 Record the base: the commit this change starts from (open question 1), `pnpm test` in
      `runtime/typescript` green, and `bench/steps.mjs` (two runs) in the container for both apps
      and `rowprop`.
- [ ] 1.2 Profile append on the readable bundle (`NX_SESSION_READABLE=1`): split the 0.9 ms per 1k
      rows between `runFor`, the key maps, the writes, the lengths and the move plan. Report back
      before 2.x if most of it is in `runFor` (design D2).
- [ ] 1.3 Trace the deopts after the forced GC on the readable jfb page (`--trace-deopt-verbose`,
      `--trace-maps`) for inline and `RowView` create and replace. List each deopted function with
      the map or constant it embedded. Order D3's fixes by that list.
- [ ] 1.4 Heap snapshot of 1k `RowView` and inline rows, by shape, as in part 10 of
      `add-lean-live-tree`.
- [ ] 1.5 Profile `componentFragment` and its callees for `RowView` create, replace and append.
- [ ] 1.6 If open question 2 is yes: add `--no-forced-gc` to `packages/web/scripts/bench-jfb.mjs`,
      refused with `--gate`, its results marked diagnostic.
- [ ] 1.7 Write the profile's findings into *As built*, part 1.

## 2. Append without re-indexing (design D2)

- [ ] 2.1 `flush.ts`: the *appended* shortcut in `rerunFor`, after `sameRows`, in the order D2 gives.
- [ ] 2.2 The metered shortcut check: compute the general path's change list for each appended
      rerun and fail on any difference; assert the block's old length is its rows' sum.
- [ ] 2.3 `session-shortcuts.test.mjs`: require appended reruns on the session scripts and the
      stress replay, and report their count. A unit test with plain keys, record keys (general
      path), an old row whose item changed, and an append of zero rows.
- [ ] 2.4 Measure: `steps.mjs` append, inline and `RowView`, before and after.

## 3. Stable shapes and fewer objects per level (design D3)

- [ ] 3.1 The reserved slot made with `levels` set; no field added after it is made.
- [ ] 3.2 `cloneSlot` per kind, writing the kind's fields in order, no spread; `cloneLevel` with
      `carried` set only in the constructor.
- [ ] 3.3 Fields of one kind of value on the level path (`held`, `made`, `levels`), with shared
      frozen markers where the readers allow it.
- [ ] 3.4 Re-run 1.3's trace. Record the deopt counts before and after. Use the fallback of D3 only
      with the owner's yes (open question 6).
- [ ] 3.5 Fewer objects per level: shared `aliases` lists, no own list for a level's one prop and
      plain computation where the accessors allow, no one-element `values` list for an exact prop.
      No cell or computation number changes.
- [ ] 3.6 Measure: heap snapshot by shape, `steps.mjs` heap and create, before and after.

## 4. Lighter per-placement work (design D4)

- [ ] 4.1 Cache the first level's computation count and the chain-start fold decision per
      declaration and node.
- [ ] 4.2 Cache the static part of `aliasesOf` per node; make only the cell refs per row.
- [ ] 4.3 A level's depth from the level below it; the metered build checks it against `depthOf`.
- [ ] 4.4 The exact prop's record written directly; the metered shortcut check compares it with
      `engine.record`'s.
- [ ] 4.5 Pass down what the `start`, `holdBody`, `placeBody` and `instantiateAt` wrappers look up
      again, as 1.5 names.
- [ ] 4.6 Measure: `steps.mjs` `RowView` create, replace and append, before and after.

## 5. Optional: select-all-props (design D5, open question 3)

- [ ] 5.1 Only if 1.x confirms the regression: the level fast paths of D5.
- [ ] 5.2 The metered check that each `runsToSame` answer equals the base path's.
- [ ] 5.3 Measure `rowprop` select, warm and cold. Drop any candidate that moves a deferral.

## 6. Conformance and stress

- [ ] 6.1 `pnpm test` in `runtime/typescript` and `packages/web`: every session script, identity
      comparison, render-once record and API check, byte for byte with Rust's goldens. No golden is
      written again; the census is unchanged.
- [ ] 6.2 Replay the Rust stress emit (`NX_SESSION_STRESS_EMIT`, then `NX_SESSION_STRESS_DIR`),
      and `session-shortcuts` over a quarter of it.
- [ ] 6.3 A longer stress run (several seeds, as part 13 of `add-lean-live-tree`) replayed in
      TypeScript.
- [ ] 6.4 Bundle size of the guarded and metered session bundles, before and after (open question 4).

## 7. Review loop

- [ ] 7.1 Independent review of the implementation (`/openspecex-review`), findings in `review.md`.
- [ ] 7.2 Fix the findings (`/openspecex-review-fix`).
- [ ] 7.3 Verify the fixes (`/openspecex-review-verify`). Repeat 7.1 to 7.3 until no open finding
      above Low.

## 8. Mac gate (design D6)

- [ ] 8.1 Ask the owner for the go-ahead to run the gate on the Mac.
- [ ] 8.2 Run D6's protocol: the gate on the base and on the change, then `steps.mjs` for both, in
      one session. Commit the JSON and the steps report under `packages/web/bench/jfb/results/`.
- [ ] 8.3 Judge the goals. On a miss, one profile-guided round (D1's stop rule), then the gate again
      with the owner's go-ahead. A miss after that goes to the owner in writing in *As built*.

## 9. Sync and archive

- [ ] 9.1 Write *As built* in `design.md`: each item's profile, what was built, deviations,
      before and after numbers, and the gate result.
- [ ] 9.2 Sync the delta spec into `openspec/specs/typescript-ir-runtime/spec.md`.
- [ ] 9.3 Archive the change once the owner accepts the result.
