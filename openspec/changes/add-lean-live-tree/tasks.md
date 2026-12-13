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

## 5. Fold stateless placements (design D10, the general rule)

- [ ] 5.1 Before any engine change, record the baseline: run every session script, render-once
      record and identity golden in both runtimes, and save a stress emit
      (`NX_SESSION_STRESS_EMIT`) and the review's differential traces at the commit before the fold.
- [ ] 5.2 Rust `live.rs`: every slot that can hold levels (a block, a template instance, a component
      instance) is a shell over two kinds of handle: the list of its levels, outermost first, each
      level behind its own `Arc`, and its *own part* behind one (the instance's `made`, `plain`,
      `holes`, `entries`, `held`, `realized`, `keyed` and the rest; the `Block`; the `Component`),
      so that a level's write copies the shell and that level and no own part (D10, *Copying a
      written slot*; every slot of those kinds has that shape, folded or not). A reserved slot has
      levels and no own part. Each level holds the component identity and `ns`, its `Made` (level
      0's stored; every other level's, and a template or component instance own part's, derived as
      D10 lists, with an empty around; a record or union case instance keeps its stored `Made`),
      carried `$env`, the emit table, the alias source list, prop entries (value, readers and
      computation record in one; no entry for an alias), its own watcher set, and the held record
      of the position that holds it when that position is held (the shared empty one when it read
      and captured nothing). `ScopeRef` and `CellRef` name a level's scopes and cells; a component
      instance's own cells name the slot with no level. An environment source in `Comp.sources` is
      a slot or a level, and `sources_of` walks the levels as the slots they replace, between the
      own part and the slot's parent, for each own part (D10, *Environment sources and watchers*:
      an instance's and a component instance's own computations start at the slot, a block's own
      computation and a provide block's overrides at the innermost level, a held record above its
      position, the layers closed at a data instance, `whole` under a realized item). The kept
      fragment is rebuilt from level 0's or a derived `Made` where it is read (call depth 0, no
      `deferred`). A leaf holds a folded placement by its own part: `Placed::Instance` for a
      template instance, `Placed::Component` for a component instance and for a block, whose items
      `placed_len`, `refs`, `refs_into`, the offset walk and `again_block` read from the block
      itself.
- [ ] 5.3 Rust `place.rs` and `lean.rs`: compute each declaration's fold once from the linked image
      (folds, or keeps its slot on a cycle: the walk follows only bodies held directly that
      construct a stateless authored component with a body, with a visited set; an unresolved,
      abstract or bodyless target, a stateful component and any other body end the walk with a
      fold; nothing fails), and fold only placements made from a fragment (the root and a
      descriptor in data keep their slots). Keep the order of D10's *Building*: `instantiate`'s
      stream lookup and `maxInstanceDepth` check for every level and for a template or component
      instance own part, then resolve, `Made`, the body check and the `maxComponentDepth` check,
      then reserve the slot (for level 0) or add the level, then the prop, default and handler hole
      runs, the emit table, the `component` event, the state defaults' run, the reload seed's
      lookup and the body position. The innermost body position builds its own part into the
      reserved slot: a template instance; a component instance with its own checks, props,
      `start` and a body position of its own below the slot; or, through `new_block`'s fields and
      `fill`, an if, for, sequence, provide or leaf block (an empty body's block, and the fallback
      leaf, included). `depth` counts every level of a slot as a component step and a component
      instance own part as one more, and counts a slot as an instance only when its own part is a
      template instance (a reserved slot counts as none). A build that fails between levels, or
      before the own part, leaves a reserved slot, which a drop handles.
- [ ] 5.4 Rust `flush.rs` and `tables.rs`: run a slot's computations in the order of the slots they
      replace (each level's held record and computations, then the own part's in today's order:
      `rerun`'s for an instance or a component instance, `rerun_block`'s for a block), including
      marks a level puts on the own part in the same visit; `computations()` and the marks index
      them in that order. A block's rerun replaces its content and never its slot or levels.
      `mark_watchers` and `mark_entries` take a level as the source; `take_mark`, `environment_of`
      and `around_of` take the place of a computation as a slot and a level. `carry` of a fragment
      at the outer position writes level 0's `Made` and marks level 0's watchers, and never reaches
      `carry_around` for the slot; `carry_around` reaches a slot with levels that a template places
      through the item that holds it, whatever its `Placed` kind, and carries to level 0. Drop the
      levels with the end slot, in the order tokens were retired, nodes freed and counts lowered
      before (each level, then the own part as its slot was dropped). Update `items.rs`'s reading
      of held items, `kept_made`, the leaf match of a folded placement a leaf placed, and
      `root_value` and `reset`, which find the root component as a component slot with no levels
      and no held record.
- [ ] 5.5 Rust `dispatch.rs`, `identity.rs`, `reload.rs` and `reloading.rs`: the owner as a slot
      and a level (emit routing, effects' component names, handler-run sites, the environment of
      the owner's place), and a component instance own part as the owner of its own body; identity
      paths built with the steps of D10's table (level 0's `Item` or `Node` as its placement slot
      had them, each later level's body `Node`, `Item` and `Component`, then the own part's:
      `Instance`, `Component`, or a block's `Node` alone); `creator_of`, `enclosing_instance` and
      `Build.placed` take a slot and a level; one reload step per level, then the component
      instance own part's, with the walk treating each level as an enclosing instance in turn and
      a level as a path step only (state is the component instance's).
- [ ] 5.6 Census: a `folded` count in Rust's `Census` and TypeScript's `censusOf`. `placements` and
      `slots()` count slots only, and `held` counts held positions. Edit by hand the `census` keys
      of the `lean-live-tree` scripts by the fold and nothing else: `placements` and `slots` fall
      by the number folded, and `folded` rises by it (under the general rule this reaches every
      script with a stateless placement made from a fragment: `Card`, `RowLabel`, `Gains`,
      `Badge`, `DateLabel`, `Greeter`, `Forward` and the rest, not only `RowView` and `Tree`). Add
      `folded` to the census keys listed in `specs/value-stream/README.md`, and say there that
      `held` counts held positions and `placements` the placement slots kept (a stateless root,
      descriptors in data, declarations on a cycle).
- [ ] 5.7 Batch, count, identity and render-once goldens stay unchanged: run every session script
      and render-once record, default and `--features metered`, first with
      `NX_COMPARE_WITHOUT_COUNTS=1` and then whole, with no `NX_UPDATE_CORPUS`. `golden_moves.rs`
      reports no move, the identity goldens under `specs/value-stream/identity/` match, and `git
      status` shows no file changed but the census keys of 5.6. A move is a D10 question for the
      owner, not a rewrite. List in *As built* every script and probe that reaches
      `maxStackBytes` (`tree`, `statefulTree`, `session-audit/main.nx--Linked.nesting`, and any
      other that names it) with what each does after the fold.
- [ ] 5.8 TypeScript `live.ts`, `place.ts`, `lean.ts`, `flush.ts`, `engine.ts`, `identity.ts`,
      `dispatch.ts`, `items.ts` and `reload.ts`: the same model as 5.2 to 5.6 for every end slot
      kind, including levels as environment sources (`aroundUnder`, watchers), `cloneSlot` copying
      the shell and the level list shallowly, and a level or the own part on its first write in the
      call (a block's own part stays the spread it is today), `depthOf` counting levels and own
      parts as 5.3 does, and the metered `dump`'s levels. `heldFragment`, `exactProp` and part C3's
      deferral reach levels: the level's case of `runsToSame` reads the level's entry directly and
      costs what `entryRunsToSame` does, with no `propsOf` lookup per reader.
      `session-shortcuts.test.mjs` still compares every held fragment, derived `Made` and exact
      prop of a level with the run (state any fall of `Rendered.heldFragments` in *As built*).
- [ ] 5.9 New session scripts in `lean-live-tree` (and the `.v2` twin, appended so no earlier golden
      moves), each with its `census`. Element ends: a `RowView` row of two slots; a handler in a
      folded placement whose emit reaches the page; a folded `Frame` over a stateful `Counter`
      through a reload, its report and paths unchanged; a chain of two stateless components folded
      into one `td`; a folded row removed; a stateless component that renders itself through a
      folded `div` (`maxComponentDepth` at the same event). Other ends, one script each: a body
      that is an `if` whose branch switches both ways; a `for` body whose rows are added, removed
      and moved; a body of several roots; an `envProvide` body whose override changes; an empty
      body placed in a list; an external component body (`Card` over `Panel`); a record or union
      case body held directly; a stateful component body (`Frame` over `Counter`) with a prop
      change, a handler made in the `Counter`'s body and one made in its construction, and a
      reload; a chain that ends at an if block; a stateless `Tree` that recurses through an `if`
      body and one through a stateful component (`maxComponentDepth` at the same event). Also,
      for the cases of D10 and review RF45: a body that is a construction of its own component,
      and a two-declaration cycle, and a declaration in front of a cycle (slots kept,
      `maxComponentDepth` at the same event); a body naming an abstract component (folds, fails
      where it did); the self-construction and cycle scripts with `maxStackBytes` raised as `tree`
      runs; a folded chain of two placed where the instances above it number `maxInstanceDepth`
      (fails at the outer placement's check, before its resolve) and one less (builds; a template
      instance placed in a hole of the `td` fails there); a folded placement held as a provide's
      body whose override changes, whose `tr` makes a handler and places a stateless component
      from its template (only the level's own computations run; nothing carried to the template's
      component), and the same with an `if` body (the condition checked, not run); a folded
      placement an element's template places, whose instance's around changes (`carry_around`),
      once with an instance end and once with a block end; a stamped fragment of a folded
      component passed as content and placed under another provide; a folded placement whose props
      are evaluated whole, with one prop changing; a level's default that reads an earlier prop; a
      body that goes from one element to an `if` and back across two reloads (path and report
      unchanged); a stateless component that gains state, and one that loses it, across a reload,
      with element and `if` bodies; a folded placement as the body of a realized item and as an
      item of a realized list, with an instance end and a for block end; a stateless root and a
      descriptor in data whose bodies are elements (slots kept). Write their goldens from Rust
      once (`NX_UPDATE_CORPUS=1`), then check that they are the same with the fold switched off (a
      test only switch, or the commit of 5.1).
- [ ] 5.10 Stress: the Rust stress test and its TypeScript replay with reloads, and the nightly
      thorough run, all pass. The stress roots gain one folded chain under a provide, one inside a
      realized item, one level on an if block whose branch switches and one on a stateful
      component instance, so that the fold is compared there too. The replay of 5.1's emit gives
      the same results after the fold.
- [ ] 5.11 Bench: `runtime/typescript/bench/steps.mjs` before and after the fold, inline and
      `RowView`, warm and cold tier, heap and census, with bytes per row by part as part 7's third
      finding gave them, and the jfb harness in Chromium for `nx-sink` and `nx-sink-rowview`,
      recorded in *As built* against D10's expected gains. Two pages of 1,000 rows for the general
      rule in `steps.mjs` (Node only, not gates): rows of a stateless component over an external
      component, and rows of a stateless component whose body is an `if`, create and heap before
      and after. A selection and an update of every row's prop, and a flush that rewrites many
      leaf blocks, before and after, in Rust's own engine-steps benches and in `steps.mjs`, with no
      regression beyond noise (D10, *Copying a written slot*; open question 9). Before the Mac run,
      profile a selection on both apps in the container and record where `RowView`'s extra select
      time is (D10, *Expected gains*; open question 3).
- [ ] 5.12 Docs: the session reference page says that a stateless component keeps no slot of its
      own, that it is a level on the slot its body makes (an element's or external component's
      instance, a block, a stateful component's instance), what keeps a slot (a stateless root, a
      descriptor in data, a cycle), and what still names it (reload paths, effects, the metered
      report). Also `crates/nx-ir-runtime` and `runtime/typescript` READMEs where they list the
      census.
- [ ] 5.13 Independent review loop on section 5 (`/openspecex-review`, fix, verify).
- [ ] 5.14 The Mac re-gate: task 4.3 is run once, after 5.1 to 5.13 and after the owner has answered
      open question 3 if the container shows select still above 5%, with D8's gates unchanged, a
      baseline run of `main` in the same session, and the engine steps on the same machine. The
      results go in `packages/web/bench/jfb/results/`, with a written account of any miss.
