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

## 4b. Fix a leaf's `LIST_SET` of a listed body (review RF68; design D10, open question 11)

- [x] 4b.1 Rust: in `reconcile` (`flush.rs`), build a replaced item's ops from `refs_into` of the
      incoming item, and write `Change::Set` with its one entry only when the old item was one item
      and `refs_into` gave exactly one; otherwise write the splice from `refs_into`. A placement
      whose body is a listed block of one item now writes its one node, not a list of one node.
- [x] 4b.2 TypeScript: the same change in `flush.ts`, and its `dist`.
- [x] 4b.3 A corpus program, `leaf-listed-body`, with session scripts written by Rust and matched
      byte for byte by TypeScript, each batch applied to the host mirror by both runners: `Picked`
      replaces `<b>none</b>` beside a static sibling with `Items` of one row (one `LIST_SET` of
      the row's node), of two rows (a splice of the two nodes) and back; `Shapes` does the same
      where the leaf is an element's only child and among an external component's children,
      beside an `if` block. A Rust unit test,
      `a_leaf_replaced_by_a_listed_body_of_one_item_sets_the_item`, checks the ops.
- [x] 4b.4 Run the session suites of both runtimes and the value-stream tests: no existing golden
      moves.

## 5. Fold stateless placements (design D10, the general rule)

- [x] 5.1 Before any engine change, record the baseline: run every session script, render-once
      record and identity golden in both runtimes, and save a stress emit
      (`NX_SESSION_STRESS_EMIT`) and the review's differential traces at the commit before the fold.
      Write the new session scripts of 5.9 and their goldens there too, with the unfolded engine,
      so that the fold is checked against them (5.9).
- [x] 5.2 Rust `live.rs`: every slot that can hold levels (a block, a template instance, a component
      instance) is a shell over two kinds of handle: the list of its levels, outermost first, each
      level behind its own `Arc`, and its *own part* behind one (the instance's `made`, `plain`,
      `holes`, `entries`, `held`, `realized`, `keyed` and the rest; the `Block`; the `Component`),
      so that a level's write copies the shell and that level and no own part (D10, *Copying a
      written slot*; every slot of those kinds has that shape, folded or not). A reserved slot has
      levels and no own part. Each level holds the component identity and `ns`, its `Made` (level
      0's stored; every other level's, and a template or component instance own part's, derived as
      D10 lists, with an empty around, where its fragment is the plain one, and stored otherwise;
      a record or union case instance keeps its stored `Made`; *As built* part 10, 1, review RF71),
      carried `$env`, the emit table, the alias source list, its props as cells beside plain
      computations, as a placement slot's (an alias keeps an empty placeholder cell; D10's merged
      prop entries were not built: *As built* part 8, deviation 2, review RF71), the fixed group computation when its
      construction has fixed nodes (uncharged, recording its reads, one value per fixed node;
      review RF60), its own watcher set, and the held record of the position that holds it when
      that position is held (the shared empty one when it read and captured nothing), with the
      position's `listed` flag (and level 0's `ctx` and `within`) on the level beside the record's
      handle, never in the shared record, written again on each rerun (review RF58). References name a level as D10's *References to a level* gives:
      `ScopeRef` gains a `level: u16` (`u16::MAX` for the own part) in its padding, a level's
      captures and props are `CellRef::Level(Id, u32)` numbered through the slot's levels
      (each level's captures, then every prop its declaration declares, aliases included; each
      level stores its first number), a level's computations take indices from `LEVEL = 0x80000`, and
      `Comp.sources` holds `Source { id, level }`; a component instance's own cells name the slot
      with no level, and an own part's computation indices are today's (a slot with levels has
      fewer than `LEVEL`, which 5.3's prepare-time test makes a rule; debug-assert it as a check).
      `Live::computations(id)` returns `Computations { own, levels }`, the two index ranges of D10's
      *Enumerating a slot's computations* (review RF56), never one count. An environment source in `Comp.sources` is
      a slot or a level, and `sources_of` walks the levels as the slots they replace, between the
      own part and the slot's parent, for each own part (D10, *Environment sources and watchers*:
      an instance's and a component instance's own computations start at the slot, a block's own
      computation and a provide block's overrides at the innermost level, a held record above its
      position, the layers closed at a data instance, `whole` under a realized item). The kept
      fragment is rebuilt from level 0's or a derived `Made` where it is read (call depth 0, no
      `deferred`). A leaf holds every folded placement as `Placed::Component`, an instance end
      included (*As built* part 8, deviation 3, review RF71). Every reader that takes a slot and
      branches on its kind answers for the position it is asked about, a level first and the own
      part's kind second (D10, *Which position a slot answers for*): `listed_of`, `block_values`,
      `block_value`, `frame_of`, `item_of`, `fail_item`, `compose`, and `placed_len`, `refs`,
      `refs_into`, the offset walk and `again_block` of a `Placed::Component`, which read the
      content of level 0's body position (level 1, or the own part: a block itself, a component
      instance as a held construction). A level's body is pending until the next level or the own
      part is in the slot, and the walks' body test holds for it as for `PENDING`.
- [x] 5.3 Rust `place.rs` and `lean.rs`: compute each declaration's fold once from the linked image,
      on its first use (*As built* part 8, deviation 4)
      (folds, or keeps its slot on a cycle or when the walk's end has `LEVEL` computations or
      more, counted from the end's tnode or construction, in every build, by the upper bound of
      *As built* part 8, deviation 5: twice a template instance's IR hole count plus one, a
      stateful component end's tnode IR hole count plus two, a block's 1 or 1 plus a provide's
      entries; review RF57, RF69, RF71: the walk
      follows only bodies held directly that construct a stateless authored component with a
      body, with a visited set; an unresolved,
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
      template instance (a reserved slot counts as none). Before level 0 reserves its slot, test
      the chain against the per-slot bounds (`0xFF` levels, `0x10000` level cells, `0x80000`
      level computations): store with each folding declaration's fold the sums over its walk from
      itself on (levels, the declared props of every level, aliases included, and the
      computations of every level after the first, each its body node's tnode IR hole count plus
      two, a held record and a fixed group always counted; *As built* part 8, deviation 5, review
      RF71), so the test at a placement adds level 0's captures and
      its site's computations (the placement tnode's IR hole count plus two) to the stored sums,
      decides no alias and walks no chain (review RF57, RF59, RF60); a
      chain past one keeps the outer placement's slot and tests the placement its body makes as a
      chain of its own. Add the test-only switch that lowers the three bounds (D10, the bounds
      paragraph; review RF69): an option compiled only for tests (`cfg(test)` or a test-only
      feature that `nx-ir-runtime`'s tests enable), set by `session_scripts.rs` from a script's
      `foldBounds` key in `options` (`levels`, `levelCells`, `levelComputations`), so the Rust
      runner, which writes the goldens, runs the bound scenario; list `foldBounds` as test-only in
      `specs/value-stream/README.md`'s `options` row.
      A build that fails between levels, or before the own part, leaves a
      reserved slot only until the rollback or the caught failure's snapshot removes it; no drop
      has a case for one.
- [x] 5.4 Rust `flush.rs` and `tables.rs`: run a slot's computations in the order of the slots they
      replace (each level's held record, prop and handler computations and fixed group, a fixed
      group's rerun recombining every prop with a fixed part and writing it with the cutoff, then
      the own part's in today's order:
      `rerun`'s for an instance or a component instance, `rerun_block`'s for a block), including
      marks a level puts on the own part in the same visit (an order of running, not of indices).
      `Marks::holds` (`tables.rs:213`) and `clear_slot` (`tables.rs:795`) walk both index ranges
      of `computations(id)`, the levels' from `LEVEL` and the own part's from 0, so a freed slot
      leaves no level mark behind (review RF56). A block's rerun replaces its content and never its slot or levels.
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
- [x] 5.5 Rust `dispatch.rs`, `identity.rs`, `reload.rs` and `reloading.rs`: the owner as a slot
      and a level (emit routing, effects' component names, handler-run sites, the environment of
      the owner's place), and a component instance own part as the owner of its own body; identity
      paths built with the steps of D10's table (level 0's `Item` or `Node` as its placement slot
      had them, each later level's body `Node`, `Item` and `Component`, then the own part's:
      `Instance`, `Component`, or a block's `Node` alone); `creator_of`, `enclosing_instance` and
      `Build.placed` take a slot and a level; one reload step per level, then the component
      instance own part's, with the walk treating each level as an enclosing instance in turn and
      a level as a path step only (state is the component instance's). `states`, `reload_states`
      and the rebuild model's seed map, built from `states`, list each level as an entry with no
      state, outermost first, at the place in tree order its placement slot had, then the own part
      when it is a component instance (D10, *Journal, undo and reload*; review RF53).
- [x] 5.6 Census: a `folded` count in Rust's `Census` and TypeScript's `censusOf`. `placements` and
      `slots()` count slots only, and `held` counts held positions. Edit by hand the `census` keys
      of the `lean-live-tree` scripts by the fold and nothing else: `placements` and `slots` fall
      by the number folded, and `folded` rises by it (under the general rule this reaches every
      script with a stateless placement made from a fragment: `Card`, `RowLabel`, `Gains`,
      `Badge`, `DateLabel`, `Greeter`, `Forward` and the rest, not only `RowView` and `Tree`). Add
      `folded` to the census keys listed in `specs/value-stream/README.md`, and say there that
      `held` counts held positions and `placements` the placement slots kept (a stateless root,
      descriptors in data, declarations on a cycle or with an end past `LEVEL`, and a
      placement kept at a per-slot bound).
- [x] 5.7 Batch, count, identity and render-once goldens stay unchanged: run every session script
      and render-once record, default and `--features metered`, first with
      `NX_COMPARE_WITHOUT_COUNTS=1` and then whole, with no `NX_UPDATE_CORPUS`. `golden_moves.rs`
      reports no move, the identity goldens under `specs/value-stream/identity/` match, and `git
      status` shows no file changed but the census keys of 5.6. A move is a D10 question for the
      owner, not a rewrite. The test-only copy probes (`Copies.slot_pages` in Rust, `slotCopy` and
      `pageCopy` in TypeScript) are no golden count: they move with the slot ids and the part
      copies and may be pinned again, each with its reason in *As built*. List in *As built* every
      script and probe that reaches native stack exhaustion, in each runtime: in Rust
      `maxStackBytes` (`tree`, `statefulTree`, `session-audit/main.nx--Linked.nesting`, and any
      other that names it), in TypeScript the `engine` limit from a stack `RangeError`
      (`engineLimit`, `evaluate.ts`; `guarded`, `items.ts`), with what each does after the fold.
      An `engine` outcome from any other `RangeError` is no exception and must not move (review
      RF64). (Rust's list is in *As built* part 8; TypeScript's, which is empty, in part 11,
      review RF74.)
- [x] 5.8 TypeScript `live.ts`, `place.ts`, `lean.ts`, `flush.ts`, `engine.ts`, `identity.ts`,
      `session.ts`, `dispatch.ts`, `items.ts` and `reload.ts`: the same model as 5.2 to 5.6 for every end slot
      kind, including levels as environment sources (`aroundUnder`, watchers, a source packed as
      `slot * 0x100 + (level + 1)`, a small integer while slot ids are below 2^22), `holdsMark` and
      `clearSlot` (`journal.ts:469`, `:655`) walking both index ranges through `MarkedTree`'s
      `ownComputations(id)` and `levelComputations(id)` (clearing each index's mark and deferral;
      review RF56), `ScopeRef.level` (`-1` for the own part, compared in
      `sameScope`), `CellKind.level = 7` with `n` in the 16-bit index field, a level's
      computations from `0x80000` in `compRef`, the positions of D10's *Which position a slot
      answers for* in `listedOf`, `blockValues` and the leaf readers, the per-slot bounds, and a
      test-only switch that lowers them for the bound scenario: an internal session option that
      the public `SessionOptions` type does not list, set by `session-runner.mjs` from the same
      `foldBounds` key of a script's `options` as 5.3's Rust switch.
      Copying per part (D10, *Copying a
      written slot*): a `generation` on each level and on each instance's and component instance's
      own part; `cloneSlot` copying the shell and the level list shallowly; `writableLevel(id, k)`
      and `writableOwn(id)` as the only ways to write a part, making the shell writable and then
      copying the part when its generation is not the tree's, with every site that wrote through
      `writableInstance(id)` or after `writable(id)` moved to them (a block's own part stays the
      spread it is today); the lint of `session-api.test.mjs` extended so these barriers are the
      only ways in and count their copies (the metered build freezes no part: the lint refuses a
      write past a barrier instead, *As built* part 9, deviation 3, review RF71). `depthOf` counting levels and own parts as 5.3
      does, and the metered `dump`'s levels. `heldFragment`, `exactProp` and part C3's
      deferral reach levels: the level's case of `runsToSame` reads the level's entry directly and
      costs what `entryRunsToSame` does, with no `propsOf` lookup per reader; `runsToSame`'s
      running guard compares the reader's slot and level with a running position
      (`runningLevel` beside `live.running`; built by review RF70, *As built* part 11), and `deferredSite` resolves an index from `LEVEL`
      through the level record to its construction and IR hole before it switches on the own
      part's kind (D10, *Flushing*; review RF63). The identity reporter in `session.ts` keys
      `written` and the `enclosing` lookup by slot and level, with `ReloadState` and
      `enclosingInstance` carrying the level (review RF61). The fixed group of a level as in 5.2
      and 5.4 (`place.ts`, `flush.ts`).
      `session-shortcuts.test.mjs` still compares every held fragment, derived `Made` and exact
      prop of a level with the run (state any fall of `Rendered.heldFragments` in *As built*;
      the placement from a derived `Made` is compared too since review RF73, *As built* part 11).
- [x] 5.9 New session scripts in `lean-live-tree` (and the `.v2` twin, appended so no earlier golden
      moves), each with its `census`. Element ends: a `RowView` row of two slots; a handler in a
      folded placement whose emit reaches the page; a folded `Frame` over a stateful `Counter`
      through a reload, its report and paths unchanged; a chain of two stateless components folded
      into one `td`; a folded row removed; a stateless component that renders itself through a
      folded `div` (`maxComponentDepth` at the same event). Other ends, one script each: a body
      that is an `if` whose branch switches both ways; a `for` body whose rows are added, removed
      and moved; a body of several roots; an `envProvide` body whose override changes; an empty
      body placed in a list; an external component body (`Card` over `Panel`); a record or union
      case body held directly; a stateful component body (`Frame` over `Counter`) with a prop
      change (`step={step}` no alias of the `Counter`: one prop run and one hole charge per change,
      writing the `Counter`'s own cell; review RF62), a handler made in the `Counter`'s body and
      one made in its construction, and a reload, with the identity report's `instances` and
      `enclosing` read in TypeScript (one path per level and for the `Counter`; review RF61); a chain that ends at an if block; a stateless `Tree` that recurses through an `if`
      body and one through a stateful component (`maxComponentDepth` at the same event). Also,
      for the cases of D10 and review RF45: a body that is a construction of its own component,
      and a two-declaration cycle, and a declaration in front of a cycle (slots kept,
      `maxComponentDepth` at the same event); a body naming an abstract component (folds, fails
      where it did), which the compiler refuses (`infer.rs`, `builder.rs`), so it is no session
      script: a hand-made image under `specs/ir-templates/run/`, made as the false scalar mark's
      is (`ir_templates_tests.rs`: compile `Shell` over a concrete `Missing`, then mark `Missing`
      abstract in the image), with its `run.json` entry extended to the diagnostic, the fuel and
      the meter events before the failure, recorded from the unfolded engine at 5.1 and checked in
      both runtimes (`templates.test.mjs`), the tree after the rollback included (review RF65); the depth scripts of `lean-live-tree-fixes` (`Depthed.depth-1`/`-2`, folded and unfolded) and
      `failed-call.json`, whose meter and fuel the folded run must match (review RF89, RF87); the self-construction and cycle scripts with `maxStackBytes` raised as `tree`
      runs; a folded chain of two placed where the instances above it number `maxInstanceDepth`
      (fails at the outer placement's check, before its resolve) and one less (builds; a template
      instance placed in a hole of the `td` fails there); a folded placement held as a provide's
      body whose override changes, whose `tr` makes a handler and places a stateless component
      from its template (only the level's own computations run; nothing carried to the template's
      component), and the same with a folded `Dark` whose `if` condition reads `env.colorMode` (the
      condition marked as a reader of the changed entry, never as a capturer); a folded
      placement an element's template places, whose instance's around changes (`carry_around`),
      once with an instance end and once with a block end; a stamped fragment of a folded
      component passed as content and placed under another provide; a folded placement whose props
      are evaluated whole, with one prop changing; a level's default that reads an earlier prop; a
      body that goes from one element to an `if` and back across two reloads (path and report
      unchanged); a stateless component that gains state, and one that loses it, across a reload,
      with element and `if` bodies; a folded placement as the body of a realized item and as an
      item of a realized list, with an instance end and a for block end: as a realized item's
      whole function body the construction is a leaf's item (`build_item` fills a block) and keeps
      its fragment, with no held position in the census for the outer position (the level's body
      position, the `tr`, counts one in `held`, as under a placement a leaf placed today; review
      RF69); as the row body of a `for` whose hole a
      realized list reads it is held, and the list reads the fragment rebuilt from level 0's
      `Made`, with its position in `held` (review RF67); a stateless root and a
      descriptor in data whose bodies are elements (slots kept). For the positions one slot answers
      for (D10, *Which position a slot answers for*; review RF49 and RF55): the fragment reaches a
      hole as a value (a prop of the enclosing component, so the hole is a leaf, not a held
      position) in an items hole beside a static sibling (`<div><p>head</p>{content}</div>`), so
      its sink is a list (`Sink::List`, `flush.rs`) and every change is a list op; the leaf first
      holds another item of one node (`<b>none</b>`), and an event replaces it with the placement
      made with one row, so that the op is one `LIST_SET` of the `div`'s children at offset 1
      whose value is `refs` of the incoming placement (`flush.rs:1107-1110`), each script asserting
      that op and its value against the unfolded golden (review RF66; a value hole holding only
      the leaf writes `SET` of the whole field, since list ops need both lengths at 2 or more, and
      is a check only): a chain of two (`Outer` over `Items`) that
      ends at a `for` (the value is the node); and a folded `Frame` over a stateful component whose
      body is a `for` (the node); and `Items` alone, as the contrast (the value is the row's one
      node, the item `refs_into` gives, as section 4b fixed it and `leaf-listed-body`'s `Picked`
      pins it unfolded: D10, *A leaf's `LIST_SET` of a listed body*; review RF68). For a held
      position normalized to a sequence of one (review RF58): a folded `Box` held at a field typed `object+` (`Framed`'s at
      `Panel.children`) on a page of its own whose `provide` above the `Box` reads a state cell
      (`env.surface={saved}`) that an event changes, so that the event reruns the held record
      (position 0 `listed` true, the body position false, at the build and after the event); and a
      root function whose result is a sequence and whose body is one folded construction, at the
      build only (no provide around it, so nothing reruns its held record; review RF69). Also a
      data record placed by a leaf whose field holds `Outer` with one row
      (`create`, `place.rs:1044`; the field is the node, no replacement
      needed); a folded `Items` held as the branch of an `if` in a value hole at an element's
      children (a field that is no sequence), with one row and
      with two; and a folded `Items` as a row body whose hole a realized list reads. For the two
      index ranges of a slot's computations (review RF56): a call that drops a folded `Badge`
      whose prop computation is marked and places another folded `Badge` that takes the freed id
      in the same flush (no run of a level computation but its build). Also the per-slot bounds
      with the test-only lowered bounds (`foldBounds`, 5.3 and 5.8), one at a time: levels, level
      cells and level computations, each just below and just at what a chain counts
      (the outer placement keeps its
      slot, the inner folds; at the bound the chain folds whole), and `Badge` in `Shown` and in
      `Spread` under one lowered cell bound (counted alike, by declared props; review RF59; the
      computation bound is not compared across them, since their level computations differ); the
      states and reload states of a folded `Cards` over a folded `Card` (an entry per level); a
      folded `Wrap` whose inline `RowData` reads `n`, with `Next` and then `Picked` dispatched,
      for the fixed group (review RF60); and an outer level's prop write that leaves an inner
      level's exact read unchanged, with TypeScript's deferral on and off (deferred though its
      slot is running, charged at the inner hole's site; review RF63).
      Writing the goldens is required to show that the fold moves nothing, and is done in this
      order: write each new script and its goldens at the commit of 5.1, with the unfolded engine
      (`NX_UPDATE_CORPUS=1`, from Rust once), commit them, and then, after the fold, run them with
      no `NX_UPDATE_CORPUS` and edit by hand only their `census` keys (`slots`, `placements`,
      `folded`, as 5.6 does). Any other difference is a move under 5.7. Under the general rule this
      comparison is the only evidence for the new end kinds, so it is not optional. A script that
      needs the fold to exist (the lowered bound) is written after the fold and compared with the
      same script with the bound off, census keys excepted.
- [x] 5.10 Stress: the Rust stress test and its TypeScript replay with reloads, and the nightly
      thorough run, all pass. The stress roots gain one folded chain under a provide, one inside a
      realized item, one level on an if block whose branch switches and one on a stateful
      component instance, so that the fold is compared there too. The replay of 5.1's emit gives
      the same results after the fold.
- [x] 5.11 Bench: `runtime/typescript/bench/steps.mjs` before and after the fold, inline and
      `RowView`, warm and cold tier, heap and census, with bytes per row by part as part 7's third
      finding gave them, and the jfb harness in Chromium for `nx-sink` and `nx-sink-rowview`,
      recorded in *As built* against D10's expected gains. Two pages of 1,000 rows for the general
      rule in `steps.mjs` (Node only, not gates): rows of a stateless component over an external
      component, and rows of a stateless component whose body is an `if`, create and heap before
      and after. A selection and an update of every row's prop (`steps.mjs`'s `rowprop` page,
      review RF70) before and after in `steps.mjs`, with no regression beyond noise (D10,
      *Copying a written slot*; open question 9; *As built* part 11). Before the Mac run, profile
      a selection on both apps in the container and record where `RowView`'s extra select time
      is (D10, *Expected gains*; open question 3).
- [ ] 5.11a Deferred (review RF74): the shell's own bytes per slot (D10, *Copying a written slot*;
      review RF52) in both runtimes, before and after, for the inline app as well as `RowView`;
      and a selection, an update of every row's prop and a flush that rewrites many leaf blocks in
      Rust's own engine-steps benches. `nx-ir-runtime` has no engine-steps bench to extend, and
      the Rust heap per row was not measured either (*As built* parts 9 and 10); writing one is
      tracked in `specs/future.md` (*A Steps Bench For The Rust Session Engine*). Neither is a
      gate: the Mac re-gate (5.14) measures the TypeScript session in Chromium.
- [x] 5.12 Docs: the session reference page says that a stateless component keeps no slot of its
      own, that it is a level on the slot its body makes (an element's or external component's
      instance, a block, a stateful component's instance), what keeps a slot (a stateless root, a
      descriptor in data, a cycle), and what still names it (reload paths, effects, the metered
      report). Also `crates/nx-ir-runtime` and `runtime/typescript` READMEs where they list the
      census.
- [x] 5.13 Independent review loop on section 5 (`/openspecex-review`, fix, verify). Done through
      RF92: every finding is verified or deferred (RF80, RF83) but RF90 to RF92, which are fixed
      (part 13 of *As built*) and await the verifier's check, all three Low and none a defect of an
      engine.
- [ ] 5.14 The Mac re-gate: task 4.3 is run once, after 5.1 to 5.13 and after the owner has answered
      open question 3 if the container shows select still above 5%, with D8's gates unchanged, a
      baseline run of `main` in the same session, and the engine steps on the same machine. The
      results go in `packages/web/bench/jfb/results/`, with a written account of any miss.
