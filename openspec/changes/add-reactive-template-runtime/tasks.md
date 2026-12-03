Stages A, B and C are separate pull requests into `feature/template-runtime` (design Decision 22).
Each leaves the workspace green.

## 1. Stage A: shared resolver and link checks

- [ ] 1.1 Add the construction resolver to `nx-ir` over image cells: target, case constness, field
      and prop lists, emits, content field and occurrence, defaults, literal-is-value
- [ ] 1.2 Move the template extractor (`nx-codegen`), the reader's validation, `ir explain`, the
      stream-template derivation and the test expander onto it; delete their copies
- [ ] 1.3 Test that corpus images and change-stream goldens are byte-identical after 1.2
- [ ] 1.4 Add the link-time checks with `nx-ir-templates-link`, and tests under
      `allow_version_mismatch` for each assumption `ir-templates` lists
- [ ] 1.5 Refuse a session over an image with no templates section (`nx-ir-templates`)

## 2. Stage A: Meter and guards

- [ ] 2.1 Add the `Meter` trait, `Site`, `GuardMeter`, and the `ActiveMeter` alias behind the
      `metered` feature
- [ ] 2.2 Add `SessionOptions` with `max_fuel`, `max_instance_depth`, `max_live_nodes`,
      `max_batch_cells` and the existing depth, range, stack, input and component limits
- [ ] 2.3 Add the limit names `maxFuel`, `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells`
- [ ] 2.4 Call the `call` and `iteration` hooks from the evaluator when it runs for the engine,
      leaving operation counting for the value-evaluation APIs unchanged; test the corpus counts

## 3. Stage A: build path

- [ ] 3.1 Add the arena, scopes, cells and owners
- [ ] 3.2 Make template roots yield fragments in the engine: captures, stamps, type checks without
      forcing, forcing, fragment equality
- [ ] 3.3 Derive stream templates per module and namespace at first use, with field-index tables
- [ ] 3.4 Instantiate templates: hole computations in hole order, spread and default holes, static
      props, content cells
- [ ] 3.5 Create component instances: prop cells, state defaults, emit table, body at a block
      position, component depth
- [ ] 3.6 Build blocks without updates: if, for by position, provide scopes, sequences, leaves
- [ ] 3.7 Resolve environments by position: provide scopes, stamps, place chain; inline `envProvide`
      stamping
- [ ] 3.8 Write the first batch: creation order, `INSTANCE`, the data path through the reference
      producer's code, `ROOT`, types, templates and strings in first-use order
- [ ] 3.9 Add `Session::start` (build only) and `Program::render_once`
- [ ] 3.10 Write the model (bare lifecycle, no cache) and test every corpus entrypoint and lifecycle
      start: mirror value equals the model; `render_once` equals the first batch's read-back
- [ ] 3.11 Add build goldens under `specs/change-stream/runtime/` and run both mirrors over them

## 4. Stage B: tracking and flush

- [ ] 4.1 Record reads per computation in the direct-input form; reverse indexes from cells, root
      values, override cells and kept results
- [ ] 4.2 Move kept derived results from the tree to the session (variants, revisions, validity
      check, cutoff)
- [ ] 4.3 Implement `flush`: mark, pre-order pass with dirty-subtree flags, record check before a run
- [ ] 4.4 Reconcile leaves by position; if blocks by selected branch; drop content (instances, state,
      tokens, nodes)
- [ ] 4.5 Reconcile for blocks by position: item and index cells, trailing splice
- [ ] 4.6 Write update ops in the fixed order: list offsets, `LIST_SET`, `LIST_SPLICE`, whole-value
      `SET`, `FREE` last
- [ ] 4.7 Override cells for provide scopes and stamps; formula capture computations; readers marked
      through cells
- [ ] 4.8 `set_arguments` and `set_environment` with boundary checks

## 5. Stage B: handlers, dispatch and failure

- [ ] 5.1 Handler computations: reads of captured cells, written overrides for flagged nodes, equality
      and token keep or replace
- [ ] 5.2 `dispatch`: whole-batch decode, owner lookup, live state, environment of the owner with
      captured overrides, result routing in order, emits depth-first, effects, stale tokens
- [ ] 5.3 State cells with the equality cutoff on patch
- [ ] 5.4 Undo journal for cells, arena, records, kept results, stream tables and counts; failed
      dispatch and failed flush restore; buffered batch
- [ ] 5.5 `Session::reset`
- [ ] 5.6 Output guards (`maxLiveNodes`, `maxBatchCells`) and instance depth

## 6. Stage B: stream rules

- [ ] 6.1 Change the node allocator to runs per length in `nx-change-stream`; update
      `docs/nx-change-stream.md`; test that existing goldens are unchanged and the fragmentation case
      does not scan
- [ ] 6.2 Count string holders and write the freed section; test the counter and select-a-row cases
- [ ] 6.3 Add update goldens: corpus lifecycles and the rows page (create, select, update every
      tenth, swap, append, clear)

## 7. Stage B: keyed rows (needs `add-type-keys`)

- [ ] 7.1 Read the `for` node's key operand; evaluate keys in the row scope; `nx-ir-duplicate-key`
- [ ] 7.2 Keyed reconcile: removes, the stated increasing-subsequence rule, `LIST_MOVE`, inserts
- [ ] 7.3 Tests: append, swap (two moves), rotate (one move), reverse, component state kept across a
      reorder; goldens for each

## 8. Stage B: remove the instance tree

- [ ] 8.1 Delete `tree.rs`, its exports, the tree-only lifecycle entries and options, and
      `renders_at_every_check`
- [ ] 8.2 Rewrite `ir_instance_tree_tests.rs` as session scripts against the model; drop tests of keys,
      visits, passes and rebinding
- [ ] 8.3 Rewrite the stress test as `ir_session_stress` with `NX_SESSION_STRESS_*`, random failures
      and the no-op-op check
- [ ] 8.4 Update `.github/workflows/thorough.yml`, `scripts/verify-crates.mjs` and the dependency test

## 9. Stage C: metering

- [ ] 9.1 Add `SiteMeter` and the meter report, sorted by module, kind and index
- [ ] 9.2 Record reports in the runtime goldens for every script and for `render_once` of every corpus
      entrypoint; build and test with `--features metered` in CI
- [ ] 9.3 Add the rows page and a corpus build as workloads of the performance harness
- [ ] 9.4 Add the test counter for name lookups and `NxValue` conversions in a flush

## 10. Stage C: exposure

- [ ] 10.1 Add the `nx_session_*` exports to `nx-ffi`, regenerate the header, raise the ABI version,
      and test a counter end to end from C-shaped calls
- [ ] 10.2 Add the session exports to the wasm module and the `Session` wrapper to
      `@nx-lang/sdk-wasm`; raise the ABI version; report the module's size change
- [ ] 10.3 Test in the SDK's suite: build a counter, apply batches with `DomApplier`, dispatch, flush
- [ ] 10.4 Check the WebAssembly builds of the runtime with the change-stream crate in CI

## 11. Documentation

- [ ] 11.1 Rewrite the runtime crate README's tree sections for the session, with a compiled example
- [ ] 11.2 Update `docs/nx-ir-format.md` (cost, handlers, environment, Rust runtime) and
      `docs/nx-change-stream.md` (allocator, string frees, session op order, runtime goldens)
- [ ] 11.3 Update `specs/future.md`, `specs/change-stream/README.md` and the wasm SDK README
- [ ] 11.4 Run `openspec validate add-reactive-template-runtime --strict`
