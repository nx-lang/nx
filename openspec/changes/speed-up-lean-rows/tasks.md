## 1. Baseline and profile (design D1)

- [x] 1.0 Get the owner's answers to open questions 1, 2, 4 and 5 (base revision, the no-GC switch,
      the bundle budget, the append numbers) and write them into `design.md`. 1.1, 1.6, 5.4 and 7.3
      use them. *Answered by the owner (Bret, 2026-12-14), accepting the recommendations:* Q1 base
      `c83fd616`; Q2 yes, `--no-forced-gc`, refused with `--gate`, its results marked diagnostic;
      Q4 bundle budget +1 KB gzipped, more is reported; Q5 append goal 1.08x React or better in the
      gate session and 0.25 ms off the inline append step.
- [x] 1.1 Record the base: the commit this change starts from (open question 1), `pnpm test` in
      `runtime/typescript` green, and `bench/steps.mjs` (two runs) in the container for both apps
      (`rowprop` is not measured: select-all-props moved to *Later*).
- [x] 1.2 Profile append on the readable bundle (`NX_SESSION_READABLE=1`): split what an append of
      1k rows to 1k costs over a create of 1k between `runFor`, the key maps, the writes, the
      lengths and the move plan. Report back before 2.x if more than half of it is in `runFor`
      (design D2).
- [x] 1.3 Trace the deopts after the forced GC on the readable jfb page (`--trace-deopt-verbose`,
      `--trace-maps`) for inline and `RowView` create and replace. List each deopted function with
      the map or constant it embedded. Order D3's fixes by that list.
- [x] 1.4 Heap snapshot of 1k `RowView` and inline rows, by shape, as in part 10 of
      `add-lean-live-tree`. From it, write D3's budget: what each candidate of the table saves per
      `RowView` row. If the total is under 243 B a row, the heap gate may miss; say so in *As
      built* and go on (open question 7, resolved).
- [x] 1.5 Profile `componentFragment` and its callees for `RowView` create, replace and append.
- [x] 1.6 If open question 2 is yes: add `--no-forced-gc` to `packages/web/scripts/bench-jfb.mjs`,
      refused with `--gate`, its results marked diagnostic.
- [x] 1.7 Write the profile's findings into *As built*, part 1.

## 2. Append without re-indexing (design D2)

- [x] 2.1 `flush.ts`: split the general path's plan out of `rerunFor` as a function with no write
      and no build, used by the general path. `pnpm test` green before 2.2.
- [x] 2.2 `flush.ts`: the *appended* shortcut in `rerunFor`, after `sameRows`, in the order D2
      gives: a new `rows` list, no splice and no `changedAt` when the new rows hold no items.
- [x] 2.3 The metered shortcut check: call the planner for each appended rerun and fail unless its
      changes, rows and length are the shortcut's; assert each old row's index cell holds its
      position and the block's old `len` is its rows' sum.
- [x] 2.4 `session-shortcuts.test.mjs`: count appended reruns onto at least one held row and those
      that inserted no item; require the first above zero on the session scripts and the stress
      replay; report both. If no session script appends to a held keyed list, add one (its golden
      written by the unchanged Rust engine).
- [x] 2.5 Tests of the append, each against the general path (the shortcut check on) and, where a
      session script covers it, Rust's golden: plain keys; record keys and a `-0` or NaN key
      (general path); an old row whose item changed; a key that repeats, among the new keys and
      against an old key (`nx-ir-duplicate-key`, no op written); new rows whose bodies are empty
      (no op), at the root, under a realized item and in a hole; a list inside a folded component
      (under a level); a new row whose build fails (the same failure, fuel and meter, and the
      session as before); undo of a flush that appended, then the same append again; a reload
      whose build appends; an append onto no rows.
- [x] 2.6 Measure: `steps.mjs` append, inline and `RowView`, before and after.

## 3. Stable shapes, and conditionally fewer objects per level (design D3)

- [x] 3.1 The reserved slot made with `levels` in its literal, set to its first level; no field
      added after it is made. 3.1 to 3.3 are built in the order of 1.3's list, and one that the
      list does not support is reported and not built.
- [x] 3.2 `cloneSlot` per kind, writing the kind's fields in order, no spread; `cloneLevel` with
      `carried` set only in the constructor. *Not built: part 1's list does not support it (As built,
      part 3).*
- [x] 3.3 A shared frozen marker for `held` or `made` only where 1.3's trace names the field; list
      every reader changed in *As built*. `levels` keeps `undefined` for a slot with no levels. *Not built:
      the trace names no field (As built, part 3).*
- [x] 3.4 Re-run 1.3's trace. Record the deopt counts before and after. Use the fallback of D3 only
      with the owner's yes (open question 6). *The fallback is not used; its effect is measured for
      the owner in As built, part 3.*
- [x] 3.5 Conditional: fewer objects per level, by 1.4's budget: the candidates of D3's table,
      largest first. No cell or computation number changes. `pnpm test` green after each. Measure
      each by a heap snapshot by shape and `steps.mjs` heap; keep it only if it saves at least 100 B
      a `RowView` row, and otherwise take it out and record it and its measurement in *As built*.
      *Built and measured ("no list for a level of up to two props": -147 to -159 B a row in Node,
      about -75 B in Chromium); not kept: taken out on 2026-12-15 by the owner's decision (review
      RF14), with the numbers without it (As built, parts 3 and 6).*
- [x] 3.6 Measure: heap snapshot by shape, `steps.mjs` heap and create, before and after.

## 4. Lighter per-placement work (design D4)

- [x] 4.1 Cache the first level's computation count and the chain-start fold decision per
      declaration and node, used only under `FOLD_BOUNDS`; the metered build compares it with the
      computed decision. The `foldBounds` session scripts stay green.
- [x] 4.2 Cache the static part of `aliasesOf` per node; make only the cell refs per row.
- [x] 4.3 The depth of a loop's rows walked once per build of the loop and carried to the
      placements under its rows, if 1.5 shows `depthOf` at 0.05 ms per 1k rows or more; the
      metered build checks it against `depthOf` at every placement. *Dropped: `depthOf` is 0.010 to
      0.022 ms per 1k rows (As built, part 1).*
- [x] 4.4 Conditional: the exact prop's record written directly; the metered shortcut check compares
      the record, the mark and the links with `engine.record`'s. Keep it only if `steps.mjs`
      `RowView` create, warm least, is at least 0.2 ms per 1k rows faster; otherwise take it out
      and record it and its measurement in *As built*. *Kept: about 0.20 to 0.25 ms (As built,
      part 4).*
- [x] 4.5 Pass down what the `start`, `holdBody`, `placeBody` and `instantiateAt` wrappers look up
      again, as 1.5 names.
- [x] 4.6 Measure: `steps.mjs` `RowView` create, replace and append, before and after.

## 5. Conformance and stress

- [x] 5.1 `pnpm test` in `runtime/typescript` and `packages/web`: every session script, identity
      comparison, render-once record and API check, byte for byte with Rust's goldens. No golden is
      written again; the census is unchanged.
- [x] 5.2 Replay the Rust stress emit (`NX_SESSION_STRESS_EMIT`, then `NX_SESSION_STRESS_DIR`),
      and `session-shortcuts` over a quarter of it.
- [x] 5.3 A longer stress run (several seeds, as part 13 of `add-lean-live-tree`) replayed in
      TypeScript.
- [x] 5.4 Bundle size of the guarded and metered session bundles, before and after (open question 4).

## 6. Review loop

- [x] 6.1 Independent review of the implementation (`/openspecex-review`), findings in `review.md`.
- [x] 6.2 Fix the findings (`/openspecex-review-fix`).
- [x] 6.3 Verify the fixes (`/openspecex-review-verify`). Repeat 6.1 to 6.3 until no open finding
      above Low.

## 7. Mac gate (design D6)

- [x] 7.1 Ask the owner for the go-ahead to run the gate on the Mac.
- [x] 7.2 Run D6's protocol: the gate on the base and on the change, then `steps.mjs` for both,
      in one session. Commit the JSON and the steps report under `packages/web/bench/jfb/results/`.
- [x] 7.3 Judge the goals by the numbers in *Goals*. On a miss, one profile-guided round (D1's stop rule), then the gate again
      with the owner's go-ahead. A miss after that goes to the owner in writing in *As built*.
      *Judged in As built, part 7: gate 1's append goals and gate 4 pass, gate 2 misses on create,
      replace and the heap. The stop rule's further round is the owner's to decide; the
      recommendation is to accept the result without another round.*

## 8. Sync and archive

- [ ] 8.1 Write *As built* in `design.md`: each item's profile, what was built, deviations,
      before and after numbers, and the gate result. For each conditional item (3.5's candidates,
      4.3, 4.4) say whether it was built, with the measurement against its bar.
      *So far: 3.5 built, then taken out (part 6); 4.3 dropped; 4.4 kept (part 4).*
- [ ] 8.2 Sync the delta spec into `openspec/specs/typescript-ir-runtime/spec.md`.
- [ ] 8.3 Archive the change once the owner accepts the result.
