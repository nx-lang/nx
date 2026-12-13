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

## 5. Fold stateless placements (design D10)

- [ ] 5.1 Before any engine change, record the baseline: run every session script, render-once
      record and identity golden in both runtimes, and save a stress emit
      (`NX_SESSION_STRESS_EMIT`) and the review's differential traces at the commit before the fold.
- [ ] 5.2 Rust `live.rs`: a template instance holds its folded levels, outermost first. Each level
      holds the component identity, its `Made` (an inner level's derived, not stored), carried
      `$env`, the emit table, prop entries (value, readers and computation record in one; no entry
      for an alias), and the held record of its position (the shared empty one when it read and
      captured nothing). `ScopeRef` and `CellRef` name a level's scopes and cells. The kept fragment
      is rebuilt from the outermost level's `Made` where it is read.
- [ ] 5.3 Rust `place.rs` and `lean.rs`: decide the fold from the declaration and the body's node.
      Reserve the slot at the point where the placement slot was inserted, add each level of a
      chain to it, and build the innermost body's template instance into that slot. Keep the
      `maxComponentDepth` check, the `component` event, the prop, default and handler hole runs, and
      the reload seed's lookup at their current points and order. If the body gives no fragment of
      its own, leave the slot as a placement slot (part 2's deviation 4).
- [ ] 5.4 Rust `flush.rs`: run a folded instance's computations in the order of the slots they
      replace (each level's held record and computations, then the instance's own), including marks
      a level puts on the instance in the same visit. Drop the levels with the instance, in the
      order tokens were retired, nodes freed and counts lowered before. Update `items.rs`'s reading
      of held items, `kept_made`, `carry` and the leaf match of a folded placement a leaf placed.
- [ ] 5.5 Rust `dispatch.rs`, `identity.rs`, `reload.rs` and `reloading.rs`: the owner as an
      instance and a level (emit routing, effects' component names, handler-run sites, the
      environment of the owner's place); identity paths built with the `Item`, `Node` and
      `Component` steps of each level; one reload step per level, with the walk treating each level
      as an enclosing instance in turn.
- [ ] 5.6 Census: a `folded` count in Rust's `Census` and TypeScript's `censusOf`. `placements` and
      `slots()` count slots only. Update the `census` keys of the `lean-live-tree` scripts by the
      fold and nothing else: `placements` and `slots` fall by the number folded, and `folded` rises
      by it.
- [ ] 5.7 Goldens stay unchanged: run every session script and render-once record, default and
      `--features metered`, first with `NX_COMPARE_WITHOUT_COUNTS=1` and then whole, with no
      `NX_UPDATE_CORPUS`. `golden_moves.rs` reports no move, the identity goldens under
      `specs/value-stream/identity/` match, and `git status` shows no golden written. A move is a
      D10 question for the owner, not a rewrite.
- [ ] 5.8 TypeScript `live.ts`, `place.ts`, `lean.ts`, `flush.ts`, `engine.ts`, `identity.ts`,
      `dispatch.ts`, `items.ts` and `reload.ts`: the same model as 5.2 to 5.6, including the
      metered `dump`'s levels. `heldFragment`, `exactProp` and part C3's deferral reach levels, and
      `session-shortcuts.test.mjs` still compares every held fragment and exact prop of a level with
      the run (state any fall of `Rendered.heldFragments` in *As built*).
- [ ] 5.9 New session scripts in `lean-live-tree` (and the `.v2` twin, appended so no earlier golden
      moves), each with its `census`: a `RowView` row of two slots; a handler in a folded placement
      whose emit reaches the page; a folded `Frame` over a stateful `Counter` through a reload, its
      report and paths unchanged; a chain of two stateless components folded into one `td`; a
      stateless component whose body is an `if` (placement slot kept); a folded row removed; a
      stateless component that renders itself through a folded `div` (`maxComponentDepth` at the
      same event); a stateless component that gains state, and one that loses it, across a reload,
      with element bodies so that one side folds. Write their goldens from Rust once
      (`NX_UPDATE_CORPUS=1`), then check that they are the same with the fold switched off (a test
      only switch, or the commit of 5.1).
- [ ] 5.10 Stress: the Rust stress test and its TypeScript replay with reloads, and the nightly
      thorough run, all pass. The replay of 5.1's emit gives the same results after the fold.
- [ ] 5.11 Bench: `runtime/typescript/bench/steps.mjs` before and after the fold, inline and
      `RowView`, warm and cold tier, heap and census, and the jfb harness in Chromium for
      `nx-sink` and `nx-sink-rowview`, recorded in *As built* against D10's expected gains.
- [ ] 5.12 Docs: the session reference page says that a stateless component whose body is one
      element keeps no slot of its own and what still names it (reload paths, effects, the
      metered report). Also `crates/nx-ir-runtime` and `runtime/typescript` READMEs where they list
      the census.
- [ ] 5.13 Independent review loop on section 5 (`/openspecex-review`, fix, verify).
- [ ] 5.14 The Mac re-gate: task 4.3 is run once, after 5.1 to 5.13, with D8's gates unchanged, a
      baseline run of `main` in the same session, and the engine steps on the same machine. The
      results go in `packages/web/bench/jfb/results/`, with a written account of any miss.
