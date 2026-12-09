## 1. Part A: the memory guard in Rust

- [ ] 1.1 `session/options.rs`: `max_live_items` (`maxLiveItems`, default 4,000,000) with its
      constant and the options parse in `nx-ffi`, `bindings/wasm` (`NxSessionLimits`) and the
      session scripts' `options`.
- [ ] 1.2 Check `max_live_nodes` in `alive()` each time the count rises (`place.rs`), and remove
      the end-of-call checks it replaces in `flush.rs`, `items.rs` and `place.rs`; keep the count's
      fall in `free()`. A unit test that a build stops at the node that passes the limit.
- [ ] 1.3 Count for-block rows and leaf items (realized items' content included) in `live.rs`,
      rising where they are created and falling where they are dropped, checked against
      `max_live_items` the same way; list `maxLiveItems` among the guards that fail a whole flush
      in `items.rs` (not an item failure).
- [ ] 1.4 `eval.rs` `loop_items`: return a range as its start and count and iterate positions in
      `place.rs` and the other callers, allocating no `Vec` of the integers (D9). A test with a
      `100_000_000` range under a raised `maxRangeLength` that fails with `maxLiveNodes` and whose
      peak resident memory stays under 1.5 GB.
- [ ] 1.5 `render_once` does not check `max_batch_cells` (`mod.rs`); `start` and every flush still
      do. A test for each.
- [ ] 1.6 Update the Rust tests that expect `maxFuel` for a runaway loop, the stress test's tight
      `maxLiveNodes` runs, and `session_bench.rs`; add a script near the limit to
      `specs/value-stream/runtime/` that pins where a flush that replaces content fails.
- [ ] 1.7 Regenerate `specs/value-stream/runtime/` and `render-once/` with `NX_UPDATE_CORPUS=1`
      and review every changed file in the PR (expected: `Roster-cap` and the new script only).

## 2. Part A: the memory guard in TypeScript

- [ ] 2.1 `session/options.ts`: `maxLiveItems` with Rust's default and `nx-ir-options`.
- [ ] 2.2 `Engine.count`: check `maxLiveNodes` as nodes are counted and fail at once; count rows
      and leaf items against `maxLiveItems`; remove the `pastLiveNodes` mode (RF36 fix) and its
      README paragraph.
- [ ] 2.3 Update `test/session.test.mjs`'s runaway-loop tests to expect `maxLiveNodes` and add the
      `maxLiveItems` case; the small-heap test (`--max-old-space-size=256`) keeps passing.
- [ ] 2.4 `test/render-once.test.mjs` and the script-start runner pass against the regenerated
      goldens.

## 3. Part B: the sink and the session's shell

- [ ] 3.1 `session/sink.ts`: `NxSink`, `SinkValue` and the op log reused across calls (D4); the
      engine replays a call's ops to the sink only after the call succeeds.
- [ ] 3.2 `session/bytes.ts`: the byte sink from stage 1's `encode.ts`, owning the string table,
      string counts and frees and the `maxBatchCells` check; stage 1's tests pass through it.
- [ ] 3.3 `session/session.ts`: `startSession` and the `NxSession` class with `sdk-wasm`'s member
      names, `liveNodes`, `fuelSpent`, `dispose`, and `takeMeterReport` in the metered build;
      option checks (`keepUndo` with a sink that writes no batch, `nx-ir-options`).
- [ ] 3.4 A type test that `NxSession<Uint8Array>` is assignable to `sdk-wasm`'s `NxSession` without
      `reload`, compiled in `runtime/typescript`'s tests against `bindings/wasm`'s `.d.ts`.

## 4. Part B: the reactive core

- [ ] 4.1 `live.ts`: cells with changed-at revisions, the session's revision counter, the equality
      cutoff as a host would see a value written.
- [ ] 4.2 `bodies.ts`: read hooks in the hole-body context (cells, root values, override cells,
      kept-result edges), recorded per computation in read order.
- [ ] 4.3 `flush.ts`: marking through subscriber lists and edges; the pre-order visit (instances'
      holes in hole-list order, component bodies, blocks before content, overrides before bodies,
      rows in new order, realized items after their instance by id); record checks; computations
      created during the flush run at once; drop and free.
- [ ] 4.4 Kept results across flushes: variants by classification, changed-at and verified-at
      revisions, records of direct inputs, validation stopping at the first input that does not
      hold, dropping unreferenced variants (the dependency records stage 1 left out).
- [ ] 4.5 If blocks keep the same branch and switch with one splice; for blocks match rows by key
      with Rust's list-op rule; provide blocks as scopes of override cells; sequences.
- [ ] 4.6 Value holes of several items change through `LIST_SET`, `LIST_SPLICE` and `LIST_MOVE`
      with the run set aside at the end; leaves by position; the root and value holes otherwise
      whole.
- [ ] 4.7 The environment of a position updates (D8): root values as source cells, override cells,
      reads recorded by what supplied them.

## 5. Part B: components, handlers and dispatch

- [ ] 5.1 Component instances with prop and state cells and identity paths (`identity.ts`).
- [ ] 5.2 The emit table per component instance; handler property holes as computations that read
      exactly what they capture; tokens numbered and retired as `tables.rs` does them.
- [ ] 5.3 `dispatch.ts`: decode a dispatch batch, check its sequence, run each handler against its
      owner, route emitted actions, update records and effects; stale tokens; input limits.
- [ ] 5.4 `dispatchActions` as one dispatch batch with the next inbound sequence (D7).
- [ ] 5.5 `setArguments` and `setEnvironment` checked at the boundary, with the equality cutoff.

## 6. Part B: realized items, rollback, reset and undo

- [ ] 6.1 `items.ts`: `realizeItem`, `releaseItem`, matching by the item's record key, item failures
      that empty the item and let the flush go on, rebuild rules, `ITEM_REALIZE`, `ITEM_INDEX` and
      `ITEM_RELEASE` in order.
- [ ] 6.2 `journal.ts`: in-place writes journaled as Rust's `tables.rs` does; a failed input undoes
      its own writes; a failed flush or reset undoes everything since the last successful flush
      and lists the discarded inputs.
- [ ] 6.3 `reset`: bring the tree up to date with no batch, then write a reset batch from the
      session's state in the next epoch, releasing realized items.
- [ ] 6.4 `undoFlush` with `keepUndo` on a batch-writing sink, returning the discarded inputs.
- [ ] 6.5 TypeScript counterparts of the Rust session unit tests in `flush.rs`, `items.rs`,
      `dispatch.rs`, `rollback.rs` and `undo.rs` that are not about reload or the stack budget, or
      a note naming the script that covers each.

## 7. Part B: conformance and stress

- [ ] 7.1 `test/session-scripts.test.mjs` (D14) on the metered entry: every step of every script up
      to its first `reload`, with the list of scripts cut short and where; in the `test` script.
- [ ] 7.2 Rust: `NX_SESSION_STRESS_EMIT=<dir>` and `NX_SESSION_STRESS_NO_RELOAD` in
      `tests/session_stress.rs`, writing each run as a script with its `.nxcs` and expected file.
- [ ] 7.3 `test/session-stress.test.mjs` replays an emitted directory; CI's `rust` job emits four
      seeds per root and runs it.
- [ ] 7.4 Both bundles write identical batches and fuel for every script; the guarded bundle still
      holds no meter code (`test/session-bundles.test.mjs`).
- [ ] 7.5 Tests for every scenario of the spec deltas, named in the PR.
- [ ] 7.6 Any Rust bug parity finds: fix, script and a line in the design (stage 1 D9).

## 8. Part C: engine performance

- [ ] 8.1 `static-reads.ts`: at derivation, each hole's static slot reads and whether they are
      exact; per-instance dirty bitmasks for exact holes; dynamic records for the rest (D10).
- [ ] 8.2 Reference-first equality in the cutoff and in record checks.
- [ ] 8.3 `value-sink.ts`: `renderOnce` builds its value from the ops; the metered build also
      encodes for its report without the cells check; a test that the value equals the mirror
      path's for every record and script start (D13).
- [ ] 8.4 Bench workloads: `renderOnce` against `evaluateFunction` on the harness programs, a row
      selection flush and an empty flush on `rows`; report against D13's table in the PR.

## 9. Part C: the DOM sink

- [ ] 9.1 `packages/web/src/session/`: `DomSink` sharing `DomApplier`'s setter table, namespaces
      and factory contract; the dense node table; template build once and clone with hole paths;
      text updated in place; reset disposing factory views.
- [ ] 9.2 Event delegation: `listen(element, type, field)` for factories, one container listener
      per event type, dispatch through `dispatchActions`; freed and reset contexts send nothing.
- [ ] 9.3 `mountSession` with microtask and synchronous flushing.
- [ ] 9.4 `package.json`: the `./session` export, `@nx-lang/ir-runtime` as an optional peer; a test
      that a bundle of the root entry holds no `ir-runtime` module.
- [ ] 9.5 `test/session.test.ts` (jsdom): DOM equivalence with `DomApplier` after every flush and
      reset for every script with no realized item, undo or reload step; the template-clone count;
      text updated in place; one listener per event type.

## 10. Part C: the benchmark gate

- [ ] 10.1 `packages/web/bench/jfb/`: the keyed NX app (`RowData` keyed by `id`, `Command` factories
      rendering js-framework-benchmark's markup), React 19 and Solid keyed apps vendored at a
      pinned commit with their licenses and pinned versions, built with esbuild in production mode.
- [ ] 10.2 `scripts/bench-jfb.mjs` and `bench:jfb`: headless Chromium, the nine rows, the upstream
      CPU slowdowns and warm-ups, trace-based timing from the click to the end of the paint, 15
      runs (5 for create 10k), memory after 1k rows, bundle sizes, JSON and markdown output with
      the gate's four results.
- [ ] 10.3 CI `dom-performance` job, report-only, writing the table to the job summary.
- [ ] 10.4 Run the gate on the machine the owner names, commit the JSON under
      `packages/web/bench/jfb/results/`, and record the result in the PR and in the design's
      *As built*; a missed row goes to the owner before the change is archived.

## 11. Part D: measure and document

- [ ] 11.1 Sizes (minified, gzipped) of the root entry, both `session` bundles and
      `@nx-lang/web/session`, before and after, in the PR.
- [ ] 11.2 `runtime/typescript/README.md` (`startSession`, sinks, limits, `maxLiveItems`),
      `packages/web/README.md` (`DomSink`, `mountSession`, `listen`), `docs/nx-ir-format.md` (the
      TypeScript runtime and the limit list), `specs/value-stream/README.md` (the TypeScript
      session runner and stress replay), `specs/future.md` (what stage 3 adds), the changelog (the
      runaway-loop limit name).
- [ ] 11.3 The design's *Findings for Rust*: each performance variant that paid off, with numbers.
- [ ] 11.4 `openspec validate add-typescript-session --strict`.
