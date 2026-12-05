Stages A, B and C are separate pull requests into `feature/template-runtime` (design Decision 22).
Each leaves the workspace green.

## 0. Stage A: publish `nx-value-stream`

- [x] 0.1 Remove `publish = false` from `nx-value-stream`; add it to `runtimeCrates` and
      `internalDependencies` in `scripts/runtime-crates.mjs`, in dependency order
- [x] 0.2 Check that its packaged manifest leaves out the path-only development dependencies on
      `nx-program` and `nx-codegen`, and that the packaged crate builds alone
- [x] 0.3 Update `build.yml` (packaging, the WebAssembly check and its error text), `release.yml`,
      `package-publish.yml`, `pr-artifact-comment.yml`, `scripts/verify-crates.mjs` and the runtime
      crate's dependency test for four crates
- [x] 0.4 Update `docs/deployment-setup.md` and `docs/deployment.md` (trusted-publisher policy and
      first publication of the new crate name)
- [x] 0.5 Only then add the `nx-value-stream` dependency to `nx-ir-runtime`

## 1. Stage A: shared resolver and link checks

- [x] 1.1 Add the construction resolver to `nx-ir` over a small module interface: target, case
      constness, field and prop lists, emits, content field and occurrence, defaults,
      literal-is-value. Implement the interface for image cells and for the codegen model
- [x] 1.2 Move the template extractor (`nx-codegen`), the reader's validation, `ir explain`, the
      stream-template derivation and the test expander onto it; delete their copies; add the
      table-driven test that runs fixture modules through both implementations
- [x] 1.3 Test that corpus images and value-stream goldens are byte-identical after 1.2
- [x] 1.4 Add the link-time checks with `nx-ir-templates-link`, and tests under
      `allow_version_mismatch` for each assumption `ir-templates` lists
- [x] 1.5 Refuse a session over an image with no templates section (`nx-ir-templates`)

## 2. Stage A: Meter and guards

- [x] 2.1 Add the `Meter` trait, `Site`, `GuardMeter`, and the `ActiveMeter` alias behind the
      `metered` feature
- [x] 2.2 Add `SessionOptions` with `max_fuel`, `max_instance_depth`, `max_live_nodes`,
      `max_batch_cells` and the existing depth, range, stack, input and component limits
- [x] 2.3 Add the limit names `maxFuel`, `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells`
- [x] 2.4 Call the `call` and `iteration` hooks from the evaluator when it runs for the engine,
      leaving operation counting for the value-evaluation APIs unchanged; test the corpus counts

## 3. Stage A: build path

- [x] 3.2 Make template roots yield fragments in the engine: captures, stamps, type checks without
      forcing, forcing
- [x] 3.3 Derive stream templates per module and namespace at first use, with field-index tables
- [x] 3.4 Instantiate templates: hole computations in hole order, spread and default holes, static
      props, content cells
- [x] 3.5 Create component instances: props, state defaults, body at a block position, component
      depth
- [x] 3.6 Build blocks without updates: if, for by position, provide scopes, sequences, leaves
- [x] 3.7 Resolve environments by position: provide scopes, stamps, place chain; inline `envProvide`
      stamping
- [x] 3.8 Write the first batch: creation order, `INSTANCE`, a data encoder from the runtime's `Value`
      with per-type field-index tables (no `NxValue`, no call into the reference producer), `ROOT`,
      types, templates and strings in first-use order; place component instances for descriptors
      inside forced data
- [x] 3.9 Add `Session::start` (build only) and `Program::render_once`, which keeps derived results
      for the call; add a compile-time `Send` assertion for `Session`
- [x] 3.10 Write the build model (value evaluation and the bare lifecycle at initial state) and test
      every corpus entrypoint and lifecycle start: mirror value equals the model; `render_once`
      equals the first batch's read-back, in value, meter counts and fuel
- [x] 3.11 Define the session script format and its runner; document it in
      `specs/value-stream/README.md`; add build goldens under `specs/value-stream/runtime/` and run
      both mirrors over them
- [x] 3.12 Write the `rows` corpus program (`specs/ir-conformance/rows/`, `RowView` an authored
      component) and `rows-function` (`RowView` a function)
- [x] 3.13 Measure the stack budget from the start of the session call; test the self-rendering
      function on a thread with a small stack

## 3b. Stage A: the place rule of `place-scoped-environment` (#95)

Each task names the items of that change's "Changes #92 needs" it covers; design.md, "Changes from
`place-scoped-environment`", has the whole list.

- [x] 3.14 Merge `feature/template-runtime` with #94 and #95, keeping the engine's hooks beside the
      markup formulas in the evaluator
- [x] 3.15 Run a fragment's holes in the environment of its place (the placing instance's, with the
      fragment's stamps inside), keep `around` on the fragment for its handlers, and start a
      component body's handler captures empty (item 1); keep the environment a record or union
      case fragment was made in for its own holes (item 14)
- [x] 3.16 Yield the body's fragment for an `envContent` node, as one hole run at the node's site,
      and capture a markup formula inside a forced fragment (items 11, 13); test the resolver over
      a fixture and corpus programs with deferred markup, and the link checks over a template that
      holds one
- [x] 3.17 Force for a member read, a pattern that tests fields and `==`, and not for a pattern
      that tests no fields; force markup in the environment of the operation, with its stamps
      (item 15)
- [x] 3.18 Settle state defaults when a component instance is created (item 8, the build's part);
      place a markup formula that a host's value or forced data holds as the fragment of its
      markup, and accept `$content` records in a host-supplied descriptor's props (item 3)
- [x] 3.19 Pass `$content` records through the build model unchanged, and compare an empty content
      field with a missing one as one value (item 3)
- [x] 3.20 Replace the test of content that read where it was written by
      `markup_reads_the_environment_of_its_place`, with a top-level value, a helper function's
      result and a record's field placed under `Box`'s provide (item 2), and add tests for a
      fragment through two bodies, a record as data, text and a choice in content (item 16),
      forcing, a state default, and a host-supplied formula; pin the handler's captured overrides
      in the `environment-placed-handlers` build
- [x] 3.21 Regenerate the runtime goldens: `design-tokens-theme` `root` in fuel only, and new
      scripts for `environment-placed-handlers` and five roots of `environment-placed-content`
      (item 17)

## 4. Stage B: tracking and flush

- [x] 3.1 Add the arena, scopes, cells and owners; hold a component instance's props as cells and
      its emit table; add the same-fragment test the engine uses wherever it compares cells:
      template, creating scope, captures, stamps and `around` (#95 item 6)
      (moved from stage A, with the cell and emit-table parts of 3.5 and the fragment equality of
      3.2: a build that updates nothing has no reader for them; see design.md, Implementation
      notes)
- [x] 4.0 Instantiate by one computation per hole, each hole addressed by its stream field index;
      delete the one-level evaluation of a stream node's construction, the reads of hole values by
      field name and the name search in a data type's table (`instance()`, `TypeTable::index`),
      so "The reactive path addresses fields by index" holds; keep the values, the op order and
      the bytes of the build goldens
      (stage B: done, see design.md. A component's template node has one computation per hole,
      and `TypeTable::index` is gone. Two evaluations of a whole construction stay: a node with a
      spread, which is one group computation (for an authored component its props are then read
      from the descriptor by name), and a stream node's default that reads a field before it
      (`default_value`), which reads that default from the construction by name)
- [x] 4.1 Record reads per computation in the direct-input form; reverse indexes from cells, root
      values, override cells and kept results. Where this narrows a fragment's captures so a
      state field only a handler body reads is referenced live and not copied, the same-fragment
      test compares no such slot, as formula equality leaves it out. Stage A's `diff` and
      equality patterns already compare a deferred fragment as its formula (review RF45, RF49);
      keep the two tests in step
- [x] 4.2 Move kept derived results from the tree to the session (variants, revisions, validity
      check, cutoff). Keep a result that holds a fragment again, with the fragment's `around` and a
      data fragment's environment among its recorded reads; it holds the fragment and never an
      instance, so each place instantiates it (#95 item 10). Test a top-level value placed under
      two overrides across a flush
      (stage B: test `a_top_level_value_placed_under_two_overrides_follows_each_across_a_flush`. A
      result whose evaluation captured overrides or made data records them as the inputs `Around`
      and `Place`, so each place under other overrides keeps its own: tests
      `a_kept_fragment_is_made_again_when_the_override_around_it_changes` and
      `a_top_level_value_that_holds_markup_is_kept_across_flushes`. A result that holds a
      fragment or a handler is kept for the scope that made it alone, test
      `a_top_level_handler_two_components_use_belongs_to_each`. See design.md, Stage B)
- [x] 4.3 Implement `flush`: mark through cells and kept-result edges, pre-order pass with
      dirty-subtree flags, record check before a run
- [x] 4.4 Reconcile leaves by position; if blocks by selected branch; drop content (instances, state,
      tokens, nodes)
- [x] 4.5 Reconcile for blocks by position: item and index cells, trailing splice
- [x] 4.6 Write update ops in the fixed order: list offsets; a leaf's `LIST_SET`s and tail splice; an
      if block's one splice; data replaced whole; whole-value `SET` and `ROOT` with kept nodes placed
      again; `FREE` last. Add a golden for each case
      (stage B: the cases are in the goldens of `session-updates`, `rows` and `handlers`, not one golden
      for each. "Data replaced whole" for content that changes inside data cannot happen and its path
      is removed; see design.md, Stage B)
- [x] 4.7 Override cells for provide scopes and stamps; formula capture computations; readers marked
      through cells. A hole of a fragment placed by another instance is a reader under the scope
      around its place: an override change in the placing component marks it, and one around the
      position where the fragment was made does not (#95 items 1 and 12). A data fragment's holes
      read the cells of the environment it was made in (item 14). An expression in a component
      use's content is a hole of the scope that wrote the use (item 16). Test each: `Box`'s
      override changes and only the placed `b`'s hole runs; `Page`'s override changes and it does
      not; a record's `title` follows `Page`'s override while its `b` follows `Box`'s
      (stage B: a changed override, stamp or root value marks only the computations that watch the
      slot it is in and read a value it sets or captured it, in one pass; the three tests are in
      `ir_session_update_tests.rs`. See design.md, Stage B)
- [x] 4.8 `set_arguments` and `set_environment` with boundary checks and the equality cutoff
- [x] 4.9 Write the rebuild model: identity paths (block steps, a leaf item's template and creating
      scope, a data item by value with steps inside it, the component's declaration last), a build at
      the start, at `flush` and at `reset` only, and a test-only hook that sets component state by
      path. Add the identity tests (branch switch, keyed reorder, positional shift, a leaf position
      that changes component) and the rebuilt-session test. A fragment made in one scope and placed
      by another instance takes its steps from the placing instance (#95 item 9): test that a
      stateful component in content keeps its state while the placing component keeps the item and
      loses it when the placing component is replaced
      (stage B: the hook is `Session::rebuilt`, public, and it reads state by path from the session
      and sets none from outside. A leaf item's step holds the path of the scope that made its
      fragment. The tests compare the mirror, the state by path (`Session::states`) and what each
      handler does between the session and the model. The identity cases are in the scripts and the
      stress test over `session-updates` (`Toggle`, `Listing`, `Tabs`) and in
      `ir_session_update_tests.rs`, not tests of the paths themselves)
- [x] 4.10 Data equality with fragments inside, and replacing data with what it holds. Add as model
      tests and goldens: the two scenarios of a record built by a function from its arguments (a
      sibling field changes, the record stays equal); the record written with its element inline,
      which keeps state; and a component body that places `{tab.body}` (state kept) against one that
      places `{tab}` (state dropped)
      (stage B: the `Tabs` script of `session-updates` holds `{tab.body}`, a record written inline and
      placed whole, and a record built from values, which alone drops its state; test
      `a_record_built_from_values_is_replaced_whole_and_one_written_inline_is_not`)

## 5. Stage B: handlers, dispatch and failure

- [x] 5.1 Handler computations: reads of captured cells, written overrides for flagged nodes, equality
      and token keep or replace. A handler made by a hole of a fragment another instance placed
      captures the fragment's `around` and the provides inside the fragment, and its owner is the
      owner of the scope that made the fragment (#95 items 2 and 6)
- [x] 5.2 `dispatch`: whole-batch decode, owner lookup, live state, the environment rule between
      flushes (flush-computed cells as left, sources live, nothing kept), deep forcing of every
      returned value, which is the settling of `environment-values` and runs the formulas a forced
      value holds, in the handler's environment (#95 item 8), result routing in order, emits
      depth-first, effects, stale for retired and unknown tokens alike. Test, as dispatches: a
      handler in markup `Box` places still reads `"page"`; a tap in placed markup patches the
      builder and leaves `Box`'s state alone; markup a handler writes to state reads the handler's
      environment where it is later shown (the `environment-placed-handlers` lifecycle)
- [x] 5.3 State cells with the equality cutoff on patch
- [x] 5.4 Undo journal for cells, arena, records, kept results, outbound stream tables and counts;
      failed dispatch and failed flush restore; buffered batch; the inbound dispatch sequence is not
      restored; the failure lists discarded inputs, and the tests assert the list
      (stage B: by a copy-on-write snapshot of all of these, not a journal; see design.md, Stage B.
      Tests: `a_repeated_key_fails_the_flush_and_leaves_the_session_as_it_was`,
      `a_flush_that_reaches_a_guard_writes_nothing_and_drops_its_inputs`)
- [x] 5.5 `Session::reset`: flush pending inputs without a batch, then write the build; a failed reset
      behaves as a failed flush
- [x] 5.6 Output guards (`maxLiveNodes`, `maxBatchCells`) and instance depth

## 6. Stage B: stream rules

- [x] 6.1 Change the node allocator to runs per length in `nx-value-stream`; update
      `docs/nx-value-stream.md`; test that existing goldens are unchanged, and count comparisons in
      the fragmentation case
- [x] 6.2 Count string holders and write the freed section; test the counter and select-a-row cases
- [x] 6.3 Convert each corpus lifecycle to a session script; add update goldens for them and for the
      `rows` program (create, select, update every tenth, swap, append, clear). The
      `environment-placed-handlers` lifecycle and the `environment-placed-content` scripts get
      steps with the others (#95 item 17), and the `Framed` script gets a tap whose `saved` reads
      `"page"`. Decide in `value-stream` whether a session leaves out a component's empty content
      field, as an element's `content` reads back absent, and then drop `without_empty_content`
      from the model comparison (review RF47)
      (stage B: steps are written by hand, see design.md. `environment-placed-content` has no handler
      to tap and keeps no steps. Decided: a session sends a component's empty content field as
      `empty`, as it does an element's, and a mirror reads it back absent on both;
      `without_empty_content` is dropped (review RF47))

## 7. Stage B: keyed rows (`add-type-keys` is merged, #94)

- [x] 7.1 Read the `for` node's key operand, which `add-type-keys` already links, captures and
      feature-lists (emit nothing new); evaluate each item's key once per run, with the item and index
      bound, before matching, its reads recorded by the iterable's computation; the `key` Meter hook
      and its fuel by the comparison rule for scalar, list and record keys; `nx-ir-duplicate-key`
      printing the key as written, naming the item's type or the loop, and suggesting `key i`
- [x] 7.2 Keyed reconcile: removes, the stated increasing-subsequence rule, `LIST_MOVE`, inserts
- [x] 7.3 Tests: append, swap (two moves), rotate (one move), reverse, a moved row of several items,
      component state kept across a reorder, `key i` matching as position does; goldens for each
- [x] 7.4 Add keyed rows to the stress program
- [x] 7.5 If `add-type-keys` will not be merged before archive, move the keyed requirement text and
      scenarios out of this change into it (not needed: it is merged, and its `keys` corpus program
      builds in stage A by position)
- [x] 7.6 Tests: duplicate scalar, composite and record keys, written and from a type's clause; the
      `key` event's fuel for each kind of key; a keyed image without `keys-v1` refused by `start`; the
      `keys` corpus program's `operations.json` unchanged
      (stage B: the image without `keys-v1` is refused by the reader before a program links, so there
      is no session test of it; see design.md)
- [x] 7.7 Document in `docs/nx-ir-format.md` when a session evaluates a key and what it costs, and that
      a list of keyed items must not repeat a key, with `key i` as the opt-out

## 8. Stage B: remove the instance tree

- [x] 8.1 Delete `tree.rs`, its exports, the tree-only lifecycle entries and options, and
      `renders_at_every_check`; rewrite the `max_component_depth` docs in `eval.rs` for the session;
      assert `Session: Send` where `lib.rs` asserted `InstanceTree`. Delete what #95 added for the
      tree alone: the builder node noted on a formula and on a handler (`Note::builder`,
      `Handler::builder`, `Machine::running` and `building`), the formula tokens a tree render
      numbers and resolves, and the rebinding of handlers held in a formula's locals. The host form
      keeps its optional `token`, which is then ignored (#95 item 6)
      (stage B: done. A stored instance's formula note is now its refusal alone, and a dispatch of
      the bare lifecycle always renders, see design.md)
- [x] 8.2 Rewrite `ir_instance_tree_tests.rs` as session scripts against the model; drop tests of keys,
      visits, passes and rebinding. Of the tests #95 added there, keep as session tests: markup
      handed to a component reads its place; a handler in placed markup reads where it was written
      and runs against its builder; a change at the place runs the placed hole and not the builder.
      Drop the tests of formula tokens and of equal markup of two builders, which a creating scope
      settles
      (stage B: three of the tree's tests kept as session tests beside the keyed and failure scenarios;
      the rest is covered by the scripts and the stress test, see design.md)
- [x] 8.3 Rewrite the stress test as `ir_session_stress` against the rebuild model, with
      `NX_SESSION_STRESS_*`, random failures and the no-op-op check; include runs of taps and
      environment changes with no flush between them, leaves whose item changes component, and
      records that hold components; positional rows until section 7
      (stage B: it is `crates/nx-ir-runtime/tests/session_stress.rs`, over every scripted root. It
      draws environment values and arguments that differ, and one seed in three has a tight
      `maxLiveNodes` so flushes fail)
- [x] 8.4 Update `.github/workflows/thorough.yml` and the `InstanceTree` example in
      `scripts/verify-crates.mjs`

## 9. Stage C: metering

- [ ] 9.1 Add `SiteMeter` and the meter report, sorted by module, kind and index, with `hole` and
      `node` sites as the spec assigns them
- [ ] 9.2 Record reports in the runtime goldens for every script and for `render_once` of every corpus
      entrypoint; build and test with `--features metered` in CI. The reports show each
      `envContent` node as a hole run at its `node` site (#95 item 13)
- [ ] 9.3 Add the rows page and a corpus build as workloads of the performance harness, including a
      flush that changes one cell of a large rows page, to measure what copying on write costs per
      call (design.md, Stage B; `specs/future.md`, the session's copy-on-write rollback)
- [ ] 9.4 Add the test counter for name lookups and `NxValue` conversions in a flush

## 10. Stage C: exposure

- [ ] 10.1 Add the `nx_session_*` exports to `nx-ffi`, regenerate the header, raise the ABI version,
      and test a counter end to end from C-shaped calls
- [ ] 10.2 Add the session exports to the wasm module and the `Session` wrapper to
      `@nx-lang/sdk-wasm`; raise the ABI version; report the module's size change
- [ ] 10.2a Test the self-rendering function through the wasm module on `wasm32-wasip1` with a
      small stack: it fails naming `maxStackBytes` (moved from 3.13, which has no wasm host to
      run a session in before 10.2)
- [ ] 10.3 Test in the SDK's suite: build a counter, apply batches with `DomApplier`, dispatch, flush
- [ ] 10.4 Test that a session started through `nx-ffi` and through the SDK enters a root argument
      that holds a `$content` record and places it, and that the Rust and TypeScript mirrors and
      `DomApplier` read a reference-producer stream with a type of kind `6` beside a session's
      stream, which holds none (#95 item 18)

## 11. Documentation

- [ ] 11.1 Rewrite the runtime crate README's tree sections for the session, with a compiled example
- [ ] 11.2 Update `docs/nx-ir-format.md` (cost, handlers, environment, Rust runtime) and
      `docs/nx-value-stream.md` (allocator, string frees, session op order, runtime goldens). Say
      there that a session reads the environment by place as ordinary evaluation does, what an
      `envContent` node costs in fuel, and that a session's stream holds no `$content` node
- [ ] 11.3 Update `specs/future.md`, `specs/value-stream/README.md` and the wasm SDK README
- [ ] 11.4 Run `openspec validate add-reactive-template-runtime --strict`
- [ ] 11.5 As part of the archive step, in the same commit, edit by hand what a delta cannot: the
      Purpose of `reactivity` ("the records the instance tree keeps" becomes "a session keeps") and
      of `component-instance-tree` (retired, pointing to `reactive-runtime`)
