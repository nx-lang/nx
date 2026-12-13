## 1. Compiler marks, format and readers

- [x] 1.1 Bring static types to the template extractor (`crates/nx-codegen/src/ir_templates.rs` works
      from the node table, which holds no expression types): pass the type checker's type for each
      hole's node, and set no mark where it is unknown.
- [x] 1.2 Set bit 0 (*scalar*) and bit 1 (*alias*) as `ir-templates` defines; list
      `template-marks-v1` exactly when a module has a mark (`nx-ir` required features, explain's
      `requires` line).
- [x] 1.3 Rust and TypeScript templates readers: accept the marks only where the validation list
      allows them, refuse every other bit or place with `nx-ir-templates`, and check the feature
      against the marks.
- [x] 1.4 Link check of each alias mark from declared types in both runtimes, failing with
      `nx-ir-templates-link` naming the template and the prop.
- [x] 1.5 `nxlang ir explain` prints `scalar` and `alias` after a hole's kind.
- [x] 1.6 Refused images under `specs/ir-templates/refused/` (and `refused/link/`): scalar on a many-valued
      value hole, scalar on a hole of a component or record tnode, scalar on a field a spread sets, scalar on an items hole whose node is an
      `if`, alias on a stream tnode, alias on a field a spread sets, alias on a prop read from a
      member path, an unknown bit, a mark without the feature, and an alias whose declared types
      differ.
- [x] 1.7 Regenerate the IR corpus images; check that every value and operation count of the
      value-evaluation APIs is unchanged.
- [x] 1.8 `docs/nx-ir-format.md`: the marks and `template-marks-v1`.

## 2. Rust engine

- [x] 2.1 `live.rs`: expanded placement slots (creating scope, capture and stamp cells, around,
      carried `$env`, prop and default computations, whole evaluation, emit table, component
      identity; no state cells; the body a block position, held directly when it is one construction); value entries held in template instances.
- [x] 2.2 `place.rs`: classify components by "declares state"; place expanded placements for template
      constructions, leaf items, descriptors in data and a stateless root component; aliases with no
      computation; component depth counts placements (`place.rs:1813` walks slots).
- [x] 2.3 Constructions held directly at a block position: the held slot watches the provide scopes
      around it and carries around and stamps as the leaf did (`flush.rs:838-888`); one live item.
- [x] 2.4 Value entries: evaluate as ordinary evaluation does; the op the block or leaf would write;
      `nx-ir-templates-scalar` after the entry's hole run.
- [x] 2.5 Dispatch: expanded placements as owners for emit routing, effects' component names, provide
      scope matching by owner and handler-run sites.
- [x] 2.6 Reload: paths with a step per expanded placement; matching and the report over component
      instances and expanded placements; a component that gains or loses its state.
- [x] 2.7 Meter: the table of design D6, and live item counts as before.
- [x] 2.8 Before rewriting goldens: run every session script and check that batches and live item
      counts are the same as the current goldens; then write the goldens and render-once records
      again under `NX_UPDATE_CORPUS=1`, with a generated list of the scripts whose counts moved and
      the reason for each.
- [x] 2.9 New session scripts: the `RowView` rows page (selection, update, swap, remove, clear); a
      stateful component under a stateless one, through a reload; a component that gains state and
      one that loses it across a reload; a stateless component that renders itself; a stamped
      stateless component; a held construction under a changing provide; a stateless component with
      a spread and an alias-marked prop on the same tnode; an expanded placement dropped with its branch; a fuel limit that stops inside a
      value entry; a false scalar mark.
- [x] 2.10 A structure census both runtimes expose to their tests (slots by kind, value entries,
      prop cells), checked by the scripts of 2.9 against the counts the spec scenarios state.
- [x] 2.11 Stress test and nightly thorough run pass with the new goldens.

## 3. TypeScript engine

- [x] 3.1 `live.ts`, `place.ts`, `flush.ts`, `dispatch.ts`, `identity.ts`, `meter.ts`: the same model
      as 2.1 to 2.7, and the census of 2.10.
- [x] 3.2 Part C3's deferral for a value entry whose node is an `if` with an exact condition and
      literal branches (D5), keeping the retry rule; and for prop computations whose read is exact.
- [x] 3.3 The runtime's tests: session scripts, render-once records, limit probes, session API and
      audit, and the stress replay of the Rust-emitted scripts, reloads included, all against the
      new goldens. Every reload script, the lean ones of 2.9 among them, runs in both runtimes
      since `add-typescript-hot-reload` was merged in (*As built*, part 6).

## 4. Bench, gates and docs

- [x] 4.1 Keep `app-rowview.nx` and the `nx-sink-rowview` column from the spike in `bench-jfb.mjs`;
      fold the spike's Node scripts into the runtime bench and remove the spike folder.
- [x] 4.2 Engine steps in Node (warm and cold tier) before and after, inline and `RowView`, recorded
      in *As built*.
- [ ] 4.3 The gate run of D8 on the owner's Mac (Remote Control, with the owner's go-ahead), with a
      baseline run of `main` in the same session; results in `packages/web/bench/jfb/results/`, and
      a written account of any miss.
- [x] 4.4 Docs: the session reference page (stateless components keep no instance; what that means
      for devtools and reload), and D10 of the archived `add-typescript-session` design pointed at
      this change and at the marking problem it records.
- [ ] 4.5 Independent review loop on the implementation (`/openspecex-review`, fix, verify) before
      the owner's OK; sync and archive on the same PR.
- [x] 4.6 The TypeScript speed pass after the Mac gate run (*As built*, part 7): every change under
      "TypeScript session optimizations change no output", with no golden written again; checked by
      `pnpm test` in `runtime/typescript` and `packages/web`, the stress replay, and
      `session-shortcuts.test.mjs`, which holds each held fragment and exact prop made with no run
      to the run over every session script and the stress runs (review RF30 to RF33).
