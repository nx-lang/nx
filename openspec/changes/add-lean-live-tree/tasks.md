## 1. Compiler marks and readers

- [ ] 1.1 Template lowering: set bit 0 (*scalar*) on value and items holes whose node's static type is
      scalar as `ir-templates` defines, and bit 1 (*alias*) on prop holes of authored component tnodes
      whose node is a bare read of a parameter, loop item, loop index, prop or state field with the
      prop's declared type.
- [ ] 1.2 Rust and TypeScript templates readers: accept the two bits where allowed, refuse every other
      bit and misplaced mark with `nx-ir-templates`; add refused images under
      `specs/ir-templates/refused/` for each case.
- [ ] 1.3 Regenerate the IR corpus images; check that every value and operation count of the
      value-evaluation APIs is unchanged.

## 2. Rust engine

- [ ] 2.1 `live.rs`: holders; entries in arrays on template instances (value, prop, default/spread,
      handler); a template instance held directly by a block position; no block slot for a scalar
      hole.
- [ ] 2.2 `place.rs`: stateless classification from the declaration; expanded placements with
      aliases, static entries, prop entries, default entries, content prop and handler entries; a
      fragment carrying `$env` entries keeps a component instance; component depth counts expanded
      placements.
- [ ] 2.3 Value entries: evaluate scalar holes as ordinary evaluation does; fail with
      `nx-ir-templates-scalar` on a value that is not scalar; alias check with
      `nx-ir-templates-alias`.
- [ ] 2.4 Per-holder dirty sets for exact entries from a per-template read table; no reader lists for
      exact entries; the flush's visit order unchanged.
- [ ] 2.5 Dispatch: expanded placements as owners for emit routing, effects' component names and
      handler-run sites.
- [ ] 2.6 Reload paths with a step per expanded placement; reload report unchanged.
- [ ] 2.7 Meter: the counting rule of D6 (`component` per placement; no event for aliases and directly
      held instances; one hole run per value entry); `maxLiveItems` counted as before.
- [ ] 2.8 Before rewriting goldens: run every session script and check batches byte-identical to the
      current goldens; then write the goldens and render-once records again under
      `NX_UPDATE_CORPUS=1`, with a generated list of the scripts whose counts moved and the reason.
- [ ] 2.9 New session scripts: the `RowView` rows page (selection, update, swap, remove, clear), a
      stateful component under a stateless one across a reload, a component that gains state across
      a reload, a stateless component that renders itself, an expanded placement dropped with its
      branch, and a fuel limit that stops inside value entries.
- [ ] 2.10 Stress test and nightly thorough run pass with the new goldens.

## 3. TypeScript engine

- [ ] 3.1 `live.ts`, `place.ts`, `flush.ts`, `dispatch.ts`, `identity.ts`, `meter.ts`, `derive.ts`: the
      same model as 2.1 to 2.7.
- [ ] 3.2 Part C3's deferral (`runsToSame`, `chargeDeferred`) on value entries and prop entries, with
      the retry rule kept.
- [ ] 3.3 The runtime's tests: session scripts, render-once records, limit probes, session API and
      audit, and the stress replay of the Rust-emitted scripts, all against the new goldens.

## 4. Bench, gates and docs

- [ ] 4.1 Keep `app-rowview.nx` and the `nx-sink-rowview` column from the spike in `bench-jfb.mjs`;
      remove the spike folder once its scripts are folded into the harness or the runtime bench.
- [ ] 4.2 Engine steps in Node (warm and cold tier) before and after, inline and `RowView`, recorded in
      *As built*.
- [ ] 4.3 The gate run of D8 on the owner's Mac (Remote Control, with the owner's go-ahead), results in
      `packages/web/bench/jfb/results/`, and a written account of any miss.
- [ ] 4.4 Docs: `docs/nx-ir-format.md` (the two marks), the session reference page (stateless
      components keep no instance; what that means for devtools and reload), and D10 of the archived
      `add-typescript-session` design pointed at this change.
- [ ] 4.5 Independent review loop on the implementation (`/openspecex-review`, fix, verify) before
      the owner's OK; sync and archive on the same PR.
