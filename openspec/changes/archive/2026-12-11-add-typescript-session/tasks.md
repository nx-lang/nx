## 1. Part A: the memory guard in Rust

- [x] 1.1 `session/options.rs`: `max_live_items` (`maxLiveItems`, default 4,000,000) with its
      constant; the options parse in `crates/nx-api/src/session.rs` (`OptionsRequest`), which
      `nx-ffi` passes through as JSON; `bindings/wasm` (`NxSessionLimits`); the session scripts'
      `options`.
- [x] 1.2 Check `max_live_nodes` in `alive()` each time the count rises (`place.rs:59`), by what is
      created at once (an `INSTANCE` counts its template's nodes together), and remove the
      end-of-call checks it replaces (`flush.rs:183`, `1809`, `place.rs:2560`, `items.rs:839`,
      `1746`); keep the count's fall in `free()`. A unit test that a build stops at the node that
      passes the limit, holding at most the limit plus that instance's nodes.
- [x] 1.3 Count for-block rows and leaf items (D9's unit; a value hole's placed items counted once,
      as its leaf's; realized items' content included) in `live.rs`, rising where they are created
      and falling where they are dropped, checked against `max_live_items` the same way; list
      `maxLiveItems` among the guards that fail a whole flush in `items.rs` (not an item failure).
      Unit tests for each structure counted, for `<div>{names}</div>` with three names counting
      three, and for one not counted (a block's slot, an instance).
- [x] 1.4 Lazy ranges: `eval.rs` `loop_items` returns a range as its start and count; `Looped`
      gains a range form; `run_for` (`place.rs:351`, its one caller), the first build's rows and a
      rerun's matching of rows by position read positions and allocate no `Vec` of the integers.
      A keyed range loop keeps evaluating its keys into a list before any row is matched.
- [x] 1.5 `tests/range_allocation.rs`, alone in its binary with a counting allocator as
      `tests/allocation.rs` has: `for i in 0..n { <i /> }` with `n` = 100,000,000 under a raised
      `maxRangeLength` and `maxLiveNodes: 1000` fails naming `maxLiveNodes` and allocates less than
      16 MiB in all, on every platform.
- [x] 1.6 `render_once` does not check `max_batch_cells` (`mod.rs`); `start` and every flush still
      do. A test for each.
- [x] 1.7 Peak pairs (D14): for a flush that replaces content, the Rust runner measures the call's
      peak live nodes and writes one script with `maxLiveNodes` at the peak (succeeds) and one at
      the peak minus one (fails); the same pair for `maxLiveItems`.
- [x] 1.8 The differential probe (D14): a Rust test that sweeps `maxFuel`, `maxLiveNodes` and
      `maxLiveItems` over a few programs and writes each value's outcome to
      `specs/value-stream/runtime/probes/<program>.json`.
- [x] 1.9 Update the Rust tests that expect `maxFuel` for a runaway loop, the stress test's tight
      `maxLiveNodes` runs, and `session_bench.rs`.
- [x] 1.10 Regenerate `specs/value-stream/runtime/` and `render-once/` with `NX_UPDATE_CORPUS=1`
      and review every changed file in the PR (expected: the new scripts and probes; `Roster-cap`
      only if its failing step changes, which it probably does not).
- [x] 1.11 Measure the memory a live node and a live item cost in both runtimes (on `rows` at
      1,000 and 10,000 rows) and record it in *As built*, for the worker profile of 2.5.
- [x] 1.12 Measure part A's speed cost before and after in both runtimes (`session_bench --quick`
      and `bench/compare.mjs` against the merge base) and record it in the PR; the expected cost is
      within noise (a counter and a compare per node and per row), and a step more than 3% slower
      needs a stated reason.

## 2. Part A: the memory guard in TypeScript, and part A's documents

- [x] 2.1 `session/options.ts`: `maxLiveItems` with Rust's default and `nx-ir-options`.
- [x] 2.2 `Engine.count`: check `maxLiveNodes` as nodes are counted and fail at once; count rows
      and leaf items (a value hole's items among them) against `maxLiveItems`; remove the
      `pastLiveNodes` mode (RF36 fix).
- [x] 2.3 Update `test/session.test.mjs`'s runaway-loop tests to expect `maxLiveNodes` while
      creating the 1,000,001st node, and add the `maxLiveItems` case failing at iteration
      2,000,001; the small-heap test (`--max-old-space-size=256`) keeps passing.
- [x] 2.4 `test/render-once.test.mjs` and the script-start runner pass against the regenerated
      goldens; a runner replays the probes of 1.8 through `renderOnce` and the script starts.
- [x] 2.5 Documents: `runtime/typescript/README.md` (the limits, `maxLiveItems`, the check's
      timing, the `pastLiveNodes` paragraph removed, the defaults as a ceiling and a worker
      profile), `crates/nx-ir-runtime/README.md`, `bindings/wasm/README.md:460`,
      `docs/nx-ir-format.md` (the limit list), `docs/nx-value-stream.md:355` (the guards that fail
      a whole flush), `sites/website/src/content/docs/reference/concepts/sessions.md:77`, and the
      doc comments at `crates/nx-ir-runtime/src/error.rs:48-49`, `place.rs:57-58` and
      `bindings/wasm/src/types.ts:655` ("after a batch"). The PR states the breaking change (the
      limit a runaway loop names); `src/vscode/CHANGELOG.md`, the repository's one changelog, is
      written per release, so its entry is the release's and no part writes one.

## 3. Part H: the harness first, and an early measurement

- [x] 3.1 `packages/web/bench/jfb/`: React 19 (`react-hooks`) and Solid (`solid`) keyed apps
      vendored as built output at a pinned js-framework-benchmark commit, with licenses, pinned
      versions and `vendor.mjs`, which rebuilds them with the upstream toolchain (D12).
- [x] 3.2 The NX app (`app.nx`, `RowData` keyed by `id`, D12's shape: intrinsic `tr`, `td` and
      `a` with each label a text child of its `a`, one `Rows` factory making the `tbody` and
      taking clicks for every row, a `Command` factory per top-bar button; row data from the
      host's label generator), bundled with esbuild in production mode, on `sdk-wasm` with
      `DomApplier`; a test that "update every 10th" calls no factory's `update`.
- [x] 3.3 `scripts/bench-jfb.mjs` and `bench:jfb`: headless Chromium, the keyed checks, the nine
      rows, the upstream CPU slowdowns and warm-ups, trace-based timing from the click to the end
      of the paint, D12's full run and gate run, memory as the JS heap after a forced collection
      (`JSHeapUsedSize`, not upstream's `measureUserAgentSpecificMemory()`, which is recorded
      beside it; D12), bundle sizes, JSON and markdown output with the gate's four results and
      which DOM the factories built.
- [x] 3.4 CI `dom-performance` job, report-only, writing the table to the job summary.
- [x] 3.5 The create rows on stage 1's first build through the byte path and `DomApplier`, as a
      column of the report.
- [x] 3.6 Spike: a minimal sink seam on stage 1's first build and a `DomSink` prototype for
      `ROOT`, `CREATE` and `INSTANCE`, timed on create 1k and create 10k. The engine-only first
      build and commit of `rows` `Page` with 1,000 rows, against React 19's create-1k script time.
- [x] 3.7 Record the run in *As built* (machine, browser, commit, every column) and hand the owner
      the checkpoint of D12 before part B1 starts.

## 4. Part B1: the sink seam and the commit

- [x] 4.1 `session/commit.ts`: one walk of the op log that numbers types, templates and handler
      tokens at first use through the journaled tables, refuses what the wire cannot carry with
      `nx-ir-templates`, and, on the byte path only, writes the batch with its string table and
      frees and checks `maxBatchCells` (D4). Stage 1's encoder tests pass through it. (RF53: the
      sink path numbers, counts and frees strings too, so both paths take the same sequence.)
- [x] 4.2 `session/sink.ts`: `NxSink`, `SinkFrame`, `SinkValue` and the op log reused across
      calls; replay after a successful commit, passing the op log's own objects. It replaces part
      H's seam (`$session.start` and `session/first-build.ts`), and the benchmark pages move to it.
- [x] 4.3 A throwing sink: the call throws `nx-session-sink`, the session is broken, every call
      but `reset` and `dispose` is refused with `nx-session-sink`, and `reset` mends it.
- [x] 4.4 Tests: a recording sink sees the decoded byte batches' ops, in order, with the same ids;
      a failed commit (an unencodable value, `maxBatchCells`) writes nothing to the sink; the same
      calls fail on the byte path and on a recording sink; fuel is equal on both.

## 5. Part B1: the session shell, snapshots and rollback

- [x] 5.1 `live.ts`: pages of 256 slots, generations, node owners and realized items; a `Held`
      with its page directory and the parts copied whole on first write (free lists, node-id
      runs, the kept-results store when a call keeps results).
- [x] 5.2 The fork per call and the write barrier `writable(id)`: page and slot copies from older
      generations, arrays replaced and not mutated; a lint-style test that no module outside
      `live.ts` writes a slot without it.
- [x] 5.3 `journal.ts`: Rust's `Journaled`, with its guard per call, `settle`, `undoAll`, the
      flush segments for undo, and `tables.rs`' test ported.
- [x] 5.4 `session/session.ts`: `startSession` and the `NxSession` class with `sdk-wasm`'s member
      names, `nextDispatchSequence`, `liveNodes`, `fuelSpent`, `dispose` (repeatable; later calls
      throw `nx-session-disposed`) and `takeMeterReport` in the metered build; `maxStackBytes`
      checked and ignored; `keepUndo` with a sink refused with `nx-ir-options`.
- [x] 5.5 `NxIrDiagnostic.note`, and the discarded inputs of a failed flush in the first
      diagnostic's note as `sdk-wasm` writes them (`Discarded inputs: dispatch 3, realizeItem 2.`,
      after any note the diagnostic carries); `NxIrItemFailure`.
- [x] 5.6 Calls on forks: a failed input drops its fork and undoes its guard, and a taken dispatch
      whose handler fails still advances the inbound sequence; a failed flush sets
      `now = flushed`, undoes the journal and lists the discarded inputs, keeping the undo slot,
      the epoch and the inbound sequence; a successful flush settles in constant time.
- [x] 5.7 `$session` in the metered entry: `dump`, `clone` (tables and journal copied whole),
      `setLimits` and `probe` (table-write, page-copy and slot-copy counts; a fault point that
      throws after a chosen number of table writes or at the next call); the guarded bundle holds
      none of them.
- [x] 5.8 A type test that `NxSession<Uint8Array>` is assignable to `sdk-wasm`'s `NxSession`
      without `reload` and `itemFailures`, compiled in `runtime/typescript`'s tests against
      `bindings/wasm`'s `.d.ts`, and that `NxSessionLimits` objects pass unchanged.

## 6. Part B1: the reactive core

- [x] 6.1 `live.ts`: cells with changed-at revisions, the session's revision counter, the equality
      cutoff as a host would see a value written.
- [x] 6.2 `bodies.ts`: read hooks in the hole-body context (cells, root values, override cells,
      kept-result edges), recorded per computation in read order.
- [x] 6.3 `flush.ts`: marking through subscriber lists and edges; the pre-order visit (instances'
      holes in hole-list order, component bodies, blocks before content, overrides before bodies,
      rows in new order); record checks; computations created during the flush run at once; drop
      and free, with string counts released as content is dropped (on every path since RF53).
- [x] 6.4 Kept results across flushes: variants by classification, changed-at and verified-at
      revisions, records of direct inputs, validation stopping at the first input that does not
      hold, dropping unreferenced variants (the dependency records stage 1 left out).
- [x] 6.5 If blocks keep the same branch and switch with one splice; for blocks match rows by key
      with Rust's list-op rule; provide blocks as scopes of override cells; sequences.
- [x] 6.6 Value holes of several items change through `LIST_SET`, `LIST_SPLICE` and `LIST_MOVE`
      with the run set aside at the end; leaves by position; the root and value holes otherwise
      whole.
- [x] 6.7 The environment of a position updates (D8): root values as source cells, override cells,
      reads recorded by what supplied them.

## 7. Part B1: components, handlers and dispatch

- [x] 7.1 Component instances with prop and state cells and identity paths (`identity.ts`).
- [x] 7.2 The emit table per component instance; handler property holes as computations that read
      exactly what they capture; tokens numbered at commit and retired as `tables.rs` does them.
- [x] 7.3 `dispatch.ts`: decode a dispatch batch, check its sequence against
      `nextDispatchSequence`, run each handler against its owner, route emitted actions, update
      records and effects; stale tokens; input limits.
- [x] 7.4 `dispatchActions` as one dispatch batch with the next inbound sequence (D7): an action as
      a canonical host value; one that does not fit the action type fails with `nx-ir-dispatch`;
      a test that mixes byte batches and in-process dispatches on one session.
- [x] 7.5 `setArguments` and `setEnvironment` checked at the boundary, with the equality cutoff.

## 8. Part B1: conformance, ported tests and documents

- [x] 8.1 `test/session-scripts.test.mjs` (D14) on the metered entry, in the `test` script: every
      step of every script up to its first `realizeItem`, `reset`, `undoFlush` or `reload` step,
      with the list of scripts cut and where; `$session.dump` after every failed step compared
      with the state D5 expects for its kind (the last flushed dump with the current inbound
      sequence after a failed flush or reset; the dump before, inbound one higher, after a taken
      dispatch whose handler failed; the dump before otherwise); the peak pairs and the probes of
      1.7 and 1.8 replayed.
- [x] 8.2 Port the Rust session tests of D3's table that part B1 covers (`mod.rs`, `rollback.rs`,
      `model.rs`), the probe tests D3's second table ports through `$session.probe` among them,
      naming each test left out and why (reload, stack budget, a later part, or a Rust-only
      measure of Rust's maps and conversions); `reloading.rs` listed as stage 3.
- [x] 8.3 Audit the 78 `nx-api` codegen session tests: map each to the script that covers it, and
      add a script, written by the Rust runner, for each that none covers; the table in
      `session-test-audit.md`.
- [x] 8.4 Both bundles write identical batches and fuel for every script run; the guarded bundle
      still holds no meter code and no `$session` (`test/session-bundles.test.mjs`).
- [x] 8.5 Tests for every scenario of the spec deltas that part B1 implements, named in the PR.
- [x] 8.6 Any Rust bug parity finds: fix, script and a line in the design (stage 1 D9).
- [x] 8.7 `runtime/typescript/README.md` (`startSession`, sinks, the broken state, the differences
      from `sdk-wasm`: error class, item-failure diagnostics, `maxStackBytes`),
      `docs/nx-ir-format.md` (the codes `nx-session-sink` and `nx-session-disposed`, the
      diagnostic's `note`) and `specs/value-stream/README.md` (the TypeScript session runner and
      its cut list).

## 9. Part B2: realized items

- [x] 9.1 `items.ts`: `realizeItem`, `releaseItem`, matching by the item's record key, item failures
      that empty the item and let the flush go on, rebuild rules, `ITEM_REALIZE`, `ITEM_INDEX` and
      `ITEM_RELEASE` in order; the realization's content counted against both live limits as it
      grows; `realizeItem` on a sink that takes no items refused with `nx-session-item`, changing
      nothing.
- [x] 9.2 The runner stops cutting at `realizeItem`; `tests/session_items.rs` ported; the items
      cases of the audit (8.3) covered; README section on realized items.

## 10. Part B3: reset, undo and the differential stress

- [x] 10.1 `reset`: bring the tree up to date with no batch, then write a reset batch from the
      session's state in the next epoch, releasing realized items; a broken session mended by it.
- [x] 10.2 `undoFlush` with `keepUndo` on the byte path, as D5 lists it: the slot taken (a second
      undo fails with `nx-session-undo`); its `Held` put back as `now` and `flushed`; both journal
      segments undone, back to the flush before; that flush's item failures put back; the epoch
      and inbound sequence given back only for an undone reset; the undone flush's inputs
      returned, followed by those taken after it; `undo.rs`' tests ported through `$session.clone`.
- [x] 10.3 The runner cuts only at `reload`.
- [x] 10.4 Rust: `NX_SESSION_STRESS_EMIT=<dir>` and `NX_SESSION_STRESS_NO_RELOAD` in
      `tests/session_stress.rs`, writing each run as a script with its `.nxcs` and expected file.
- [x] 10.5 `test/session-stress.test.mjs` replays an emitted directory, with `$session.dump`
      checked after every failed step against the state D5 expects for its kind; CI's `rust` job
      emits four seeds per root and runs it;
      `.github/workflows/thorough.yml` emits its nightly seeds and replays them through TypeScript.
- [x] 10.6 `specs/value-stream/README.md` (stress replay), `specs/future.md` (what stage 3 adds).

## 11. Part C1: engine performance

- [x] 11.1 `static-reads.ts`: at derivation, each hole's exactness by D10's rule; per-instance dirty
      bitmasks for exact holes; dynamic records for the rest; unit tests hole by hole on the
      corpus programs. *Done in part: exact reads are derived, tested node by node and run without
      a frame or a track; the per-instance bitmask is not built (an exact hole still records its
      static cells) and is moved to D10's *Later*, for the reason and the remaining cost in the
      design's As built (part C1); open question 16 asks the owner to accept it.*
- [x] 11.2 Reference-first equality in the cutoff and in record checks. *Already there
      (`sameWritten` tests `===` first at every site); measured, nothing more to adopt.*
- [x] 11.3 `value-sink.ts`: `renderOnce` runs the commit's numbering and checks and replays to the
      value sink; the metered build also writes the batch for its report without the cells check.
      A test that the value equals the mirror path's for every record, every script start and
      numbers at `int` positions written as floats (`1.5`, `1e20`; stage 1 RF27, RF34); a test
      that an op log breaking an encoder invariant (an `instance` op whose template holds a static
      record naming a field its type lacks) fails the commit with `nx-ir-templates` on the byte
      path and on a sink. *As built the value sink reads the op log directly and a render's commit
      only checks (As built (part C1)).*
- [x] 11.4 The render-once runner also runs the guarded entry: value and fuel against the records
      in the host form.
- [x] 11.5 Bench workloads: D13's table on the runtime's harness, reported in the PR; whether
      unwrapped scalars in `SinkValue` pay off, measured and recorded. *The table is in As built
      (part C1); on the harness's isolated steps `question-flow` and `components` are above their
      gates; on the interleaved measurement the stage 1 figures came from (`bench/run.mjs
      --interleave`) `large-catalog` and `question-flow` are met and `components` straddles its
      4x gate on a shared machine (`root` 3.97 to 5.37x, above 4x in 11 of 14 runs; RF74); the
      two tracked `rows` targets are missed. Open questions 15 and 16 ask the
      owner which reading the gates take and whether the misses are accepted. Unwrapped scalars:
      bounded from the profile at 2.7%, not adopted.*
- [x] 11.6 The design's *Findings for Rust*: each variant that paid off, with numbers; README notes.

## 12. Part C2: the DOM sink

- [x] 12.1 `packages/web/src/session/`: `DomSink` sharing `DomApplier`'s setter table, namespaces
      and factory contract; the dense node table; template build once and clone with hole paths;
      text updated in place; reset disposing factory views.
- [x] 12.2 `listen(element, type, field, args?)` on `ExternalContext` in both `DomSink` and
      `DomApplier`: one capture-phase container listener per event type, the nearest listening
      element from the target for a bubbling event and the target alone for one that does not,
      `dispatchActions` in the sink and `encodeDispatch` in the applier; freed and reset contexts
      send nothing.
- [x] 12.3 `mountSession` with `components`, `flush` (`"microtask"` and `"sync"`), `onDispatched`,
      `onError` (falling back to `console.error` where `reportError` is not defined, tested under
      Node) and `startSession`, as D11 defines them.
- [x] 12.4 `package.json`: the `./session` export, `@nx-lang/ir-runtime` as a peer marked optional;
      a test that a bundle of the root entry holds no `ir-runtime` module.
- [x] 12.5 `test/session.test.ts` (jsdom): DOM equivalence with `DomApplier` after every flush and
      reset for every script with no realized item, undo or reload step, with one set of
      factories; the template-clone count; text updated in place; one listener per event type;
      a non-bubbling event delegated to its target and not to a listening ancestor; a throwing
      factory breaking the session until `reset`.
- [x] 12.6 `packages/web/README.md` (`DomSink`, `mountSession`, `listen`, capture-phase delegation).

## 13. Part C2: the gate run

- [x] 13.1 Move the NX app's `Rows` and `Command` factories to `listen`, add the NX `DomSink` and
      the TypeScript byte path with `DomApplier` columns. Place the tbody's rows as the owner
      answers open question 14 (recommended: NX's own list ops, not `Rows`' `reconcile`), and
      write `data-id` and `aria-hidden` if hyphenated attribute names have landed
      (`specs/future.md`). *As built: the `tbody` is intrinsic and NX's list ops place its rows
      (the owner's answer to question 14); a `DataTable` factory makes the `table` and takes the
      rows' clicks with one `listen`; hyphenated attributes have not landed, so the id is still
      read from the first cell and the glyph has no `aria-hidden`.*
- [x] 13.2 *(Run 2026-12-11 on the owner's Mac; result in As built (gate run, task 13.2); the
      owner did not accept the misses, part C3 followed, and the misses left after its re-run
      (task 14.8) are accepted: open question 16.)* Run the gate on the machine the owner names,
      commit the JSON under
      `packages/web/bench/jfb/results/`, and record the result in the PR and in *As built*; a miss
      follows D12's rule.
- [x] 13.3 Sizes (minified, gzipped) of the root entry, both `session` bundles and
      `@nx-lang/web/session`, before and after, in the PR.

## 14. Part C3: speed (D16)

- [x] 14.1 *(Findings in As built (part C3), Profile first.)* Profile before coding: CPU profiles
      of update every 10th, select, create 1k, replace, append and clear under the harness's
      slowdowns, and a heap snapshot of the live session of 1,000 rows; write the findings in
      *As built (part C3)*.
- [x] 14.2 *(Settled values keep their identity through a dispatch and a loop that keeps its rows
      writes only changed items; update's script time about halves. Clear is the DOM removal and
      did not move.)* Flush cost per changed row (update every 10th, clear).
- [x] 14.3 *(A run that gives what it holds is charged and not made; fuel and meter counts kept, so
      Rust is unchanged.)* Select costs the two rows that change (selector-like variant or
      per-instance bitmask).
- [x] 14.4 *(Readers as short lists, shorter scope walks, one-item fast paths: a fifth to a third
      warm, under a tenth at the tier the page runs; the rest needs another tree layout.)* Per-row
      build and teardown cost (create, replace, append).
- [x] 14.5 *(Reader sets became arrays; the heap moved 6.63 to 6.57 MB against React's 4.68. Gate 4
      is not met: see As built (part C3).)* Retained memory per row, aimed at the heap snapshot's
      retainers.
- [x] 14.6 *(Rust and every golden unchanged; one rows script added, written by Rust; a failed flush
      that deferred a run is retried with every run made.)* Conformance: session scripts, stress
      replay and render-once records unchanged, or Rust changed in the same commit with the goldens
      regenerated and the reason recorded.
- [x] 14.7 *(Tables in As built (part C3), from the development container.)* Before/after numbers
      for each item (Node engine steps and an indicative harness pass) in *As built (part C3)*.
- [x] 14.8 *(Run 2026-12-11 at 765e9297; result in As built (gate re-run after part C3, task
      14.8): gates 1 and 2 pass, gate 3 misses on five rows and gate 4 on memory; the owner
      accepted the misses, open question 16. Remove's slower total has a likely cause there, not
      yet confirmed, RF94.)*
      Re-run the gate on the owner's Mac; commit the JSON; misses go to the owner (D16's stop
      rule).

## 15. Every part

- [x] 15.1 `openspec validate add-typescript-session --strict`.
