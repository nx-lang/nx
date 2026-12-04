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

## 4. Stage B: tracking and flush

- [ ] 3.1 Add the arena, scopes, cells and owners; hold a component instance's props as cells and
      its emit table; add the same-fragment test the engine uses wherever it compares cells
      (moved from stage A, with the cell and emit-table parts of 3.5 and the fragment equality of
      3.2: a build that updates nothing has no reader for them; see design.md, Implementation
      notes)
- [ ] 4.0 Instantiate by one computation per hole, each hole addressed by its stream field index;
      delete the one-level evaluation of a stream node's construction, the reads of hole values by
      field name and the name search in a data type's table (`instance()`, `TypeTable::index`),
      so "The reactive path addresses fields by index" holds; keep the values, the op order and
      the bytes of the build goldens
- [ ] 4.1 Record reads per computation in the direct-input form; reverse indexes from cells, root
      values, override cells and kept results
- [ ] 4.2 Move kept derived results from the tree to the session (variants, revisions, validity
      check, cutoff)
- [ ] 4.3 Implement `flush`: mark through cells and kept-result edges, pre-order pass with
      dirty-subtree flags, record check before a run
- [ ] 4.4 Reconcile leaves by position; if blocks by selected branch; drop content (instances, state,
      tokens, nodes)
- [ ] 4.5 Reconcile for blocks by position: item and index cells, trailing splice
- [ ] 4.6 Write update ops in the fixed order: list offsets; a leaf's `LIST_SET`s and tail splice; an
      if block's one splice; data replaced whole; whole-value `SET` and `ROOT` with kept nodes placed
      again; `FREE` last. Add a golden for each case
- [ ] 4.7 Override cells for provide scopes and stamps; formula capture computations; readers marked
      through cells
- [ ] 4.8 `set_arguments` and `set_environment` with boundary checks and the equality cutoff
- [ ] 4.9 Write the rebuild model: identity paths (block steps, a leaf item's template and creating
      scope, a data item by value with steps inside it, the component's declaration last), a build at
      the start, at `flush` and at `reset` only, and a test-only hook that sets component state by
      path. Add the identity tests (branch switch, keyed reorder, positional shift, a leaf position
      that changes component) and the rebuilt-session test
- [ ] 4.10 Data equality with fragments inside, and replacing data with what it holds. Add as model
      tests and goldens: the two scenarios of a record built by a function from its arguments (a
      sibling field changes, the record stays equal); the record written with its element inline,
      which keeps state; and a component body that places `{tab.body}` (state kept) against one that
      places `{tab}` (state dropped)

## 5. Stage B: handlers, dispatch and failure

- [ ] 5.1 Handler computations: reads of captured cells, written overrides for flagged nodes, equality
      and token keep or replace
- [ ] 5.2 `dispatch`: whole-batch decode, owner lookup, live state, the environment rule between
      flushes (flush-computed cells as left, sources live, nothing kept), deep forcing of every
      returned value, result routing in order, emits depth-first, effects, stale for retired and
      unknown tokens alike
- [ ] 5.3 State cells with the equality cutoff on patch
- [ ] 5.4 Undo journal for cells, arena, records, kept results, outbound stream tables and counts;
      failed dispatch and failed flush restore; buffered batch; the inbound dispatch sequence is not
      restored; the failure lists discarded inputs, and the tests assert the list
- [ ] 5.5 `Session::reset`: flush pending inputs without a batch, then write the build; a failed reset
      behaves as a failed flush
- [ ] 5.6 Output guards (`maxLiveNodes`, `maxBatchCells`) and instance depth

## 6. Stage B: stream rules

- [ ] 6.1 Change the node allocator to runs per length in `nx-value-stream`; update
      `docs/nx-value-stream.md`; test that existing goldens are unchanged, and count comparisons in
      the fragmentation case
- [ ] 6.2 Count string holders and write the freed section; test the counter and select-a-row cases
- [ ] 6.3 Convert each corpus lifecycle to a session script; add update goldens for them and for the
      `rows` program (create, select, update every tenth, swap, append, clear)

## 7. Stage B: keyed rows (needs `add-type-keys`, which must be merged before this change is archived)

- [ ] 7.1 Read the `for` node's key operand, which `add-type-keys` already links, captures and
      feature-lists (emit nothing new); evaluate each item's key once per run, with the item and index
      bound, before matching, its reads recorded by the iterable's computation; the `key` Meter hook
      and its fuel by the comparison rule for scalar, list and record keys; `nx-ir-duplicate-key`
      printing the key as written, naming the item's type or the loop, and suggesting `key i`
- [ ] 7.2 Keyed reconcile: removes, the stated increasing-subsequence rule, `LIST_MOVE`, inserts
- [ ] 7.3 Tests: append, swap (two moves), rotate (one move), reverse, a moved row of several items,
      component state kept across a reorder, `key i` matching as position does; goldens for each
- [ ] 7.4 Add keyed rows to the stress program
- [ ] 7.5 If `add-type-keys` will not be merged before archive, move the keyed requirement text and
      scenarios out of this change into it
- [ ] 7.6 Tests: duplicate scalar, composite and record keys, written and from a type's clause; the
      `key` event's fuel for each kind of key; a keyed image without `keys-v1` refused by `start`; the
      `keys` corpus program's `operations.json` unchanged
- [ ] 7.7 Document in `docs/nx-ir-format.md` when a session evaluates a key and what it costs, and that
      a list of keyed items must not repeat a key, with `key i` as the opt-out

## 8. Stage B: remove the instance tree

- [ ] 8.1 Delete `tree.rs`, its exports, the tree-only lifecycle entries and options, and
      `renders_at_every_check`; rewrite the `max_component_depth` docs in `eval.rs` for the session;
      assert `Session: Send` where `lib.rs` asserted `InstanceTree`
- [ ] 8.2 Rewrite `ir_instance_tree_tests.rs` as session scripts against the model; drop tests of keys,
      visits, passes and rebinding
- [ ] 8.3 Rewrite the stress test as `ir_session_stress` against the rebuild model, with
      `NX_SESSION_STRESS_*`, random failures and the no-op-op check; include runs of taps and
      environment changes with no flush between them, leaves whose item changes component, and
      records that hold components; positional rows until section 7
- [ ] 8.4 Update `.github/workflows/thorough.yml` and the `InstanceTree` example in
      `scripts/verify-crates.mjs`

## 9. Stage C: metering

- [ ] 9.1 Add `SiteMeter` and the meter report, sorted by module, kind and index, with `hole` and
      `node` sites as the spec assigns them
- [ ] 9.2 Record reports in the runtime goldens for every script and for `render_once` of every corpus
      entrypoint; build and test with `--features metered` in CI
- [ ] 9.3 Add the rows page and a corpus build as workloads of the performance harness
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

## 11. Documentation

- [ ] 11.1 Rewrite the runtime crate README's tree sections for the session, with a compiled example
- [ ] 11.2 Update `docs/nx-ir-format.md` (cost, handlers, environment, Rust runtime) and
      `docs/nx-value-stream.md` (allocator, string frees, session op order, runtime goldens)
- [ ] 11.3 Update `specs/future.md`, `specs/value-stream/README.md` and the wasm SDK README
- [ ] 11.4 Run `openspec validate add-reactive-template-runtime --strict`
- [ ] 11.5 As part of the archive step, in the same commit, edit by hand what a delta cannot: the
      Purpose of `reactivity` ("the records the instance tree keeps" becomes "a session keeps") and
      of `component-instance-tree` (retired, pointing to `reactive-runtime`)
