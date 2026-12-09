## Context

Stage 1 (`add-typescript-render-once`) ported the template engine's first build to TypeScript
(`runtime/typescript/src/session/`, about 5,500 lines): the stream schema and stream-template
derivation, the node-id allocator, the string and handler-token tables, the live tree for one
build, the place-scoped environment, the encoder, fuel, guards and the meter, with a guarded and a
metered bundle of one source. Its first batches are byte-identical to Rust's `Session::start` for
all 70 session scripts, and `renderOnce` matches all 460 render-once records. The engine reaches the
evaluator through `$internals` and evaluates every IR node through the internal `HoleBodies`
interface. Two things the first build did not need were left out: the emit table (which handler a
component instance binds to each emit) and the dependency records of kept results.

The Rust session (`crates/nx-ir-runtime/src/session/`, about 18,100 lines) is specified by
`reactive-runtime`. Its update half lives in `flush.rs` (marking, tree-order visit, checks of
records, drop and free), `dispatch.rs`, `items.rs` (realized items), `identity.rs` (component
identity paths), `tables.rs` (stream tables, handler table, marks and the journal that rollback and
undo replay), `undo.rs`/`rollback.rs` (their tests), and `reload.rs`/`reloading.rs` (stage 3).
`sdk-wasm`'s `NxSession` (`bindings/wasm/src/host.ts:348`) is its JavaScript face.

The session scripts in `specs/value-stream/runtime/` are the contract: 70 scripts, of which 19 hold
a `reload` step, 3 an `undoFlush` and 14 a `realizeItem`. Each records the batches end to end in
`.nxcs` and, per step, the mirror value, realized items, effects, stale tokens, failures,
discarded inputs, live nodes, fuel and the meter report.

The plan's stages:

| Stage | Change | Content |
| --- | --- | --- |
| 1 | `add-typescript-render-once` (archived) | templates reader and link checks; the first build |
| 2 | `add-typescript-session` (this) | the live session, sinks, the DOM sink, the memory guard |
| 3 | `add-typescript-hot-reload` | `reload` with the per-component state rule |
| 4 | `move-previewer-to-session` | the enhanced previewer on the TypeScript session |
| 5 | codegen holes | generated JavaScript supplies hole bodies |

## Goals / Non-Goals

**Goals:**

- A public TypeScript session that a host can swap with `sdk-wasm`'s `NxSession` with no change but
  the import and the start call.
- Every step of every session script up to its first `reload` reproduced byte for byte, count for
  count; a seeded differential stress run that agrees with Rust.
- A direct DOM sink that competes with React 19 and Solid on the keyed js-framework-benchmark rows,
  under the gate of D12.
- The memory guard of RF36 in both runtimes: a runaway build fails at a bounded size.
- `renderOnce` closer to `evaluateFunction` (D13 targets).

**Non-Goals:**

- `reload` (stage 3). The session holds its program behind one field and its per-component state
  by identity path, as Rust does, so stage 3 adds the reload pass without restructuring; nothing in
  this change depends on the program being fixed for the session's life.
- A public hole-body API (stage 5). The interface stays internal; this stage adds read recording
  to its context.
- The previewer (stage 4), realized items in the DOM sink, and intrinsic elements with event
  handlers (open question 6).
- Rust performance work. Findings that change no output are recorded for a later Rust change (D10).
- Changing the value-evaluation APIs, the whole-value component lifecycle or their counts.

## Decisions

### D1. The public API is `sdk-wasm`'s `NxSession`, minus `reload`

```ts
// @nx-lang/ir-runtime/session (and /session/metered)
export function startSession(program: NxPreparedProgram, options: NxSessionStart): NxSession;
export function startSession<R>(
  program: NxPreparedProgram, options: NxSessionStart & { sink: NxSink<R> }): NxSession<R>;

export interface NxSessionStart {
  root: string;
  arguments?: Readonly<Record<string, unknown>>;
  environment?: Readonly<Record<string, unknown>>;
  limits?: NxSessionLimits;   // Rust's names; no maxStackBytes (stage 1 D7)
  keepUndo?: boolean;
}

export interface NxSession<R = Uint8Array> {
  readonly firstBatch: R;
  dispatch(batch: Uint8Array): NxSessionDispatched;
  dispatchActions(actions: readonly NxActionDispatch[]): NxSessionDispatched;   // D7
  setArguments(values: Readonly<Record<string, unknown>>): void;
  setEnvironment(values: Readonly<Record<string, unknown>>): void;
  realizeItem(options: NxRealizeItemOptions): number;
  releaseItem(item: number): void;
  itemFailures(): readonly NxSessionItemFailure[];
  flush(): R | undefined;
  reset(): R;
  undoFlush(): readonly string[];
  readonly liveNodes: number;
  readonly fuelSpent: number;
  dispose(): void;
  [Symbol.dispose](): void;
}
```

The option, result and failure types (`NxSessionLimits`, `NxSessionDispatched`, `NxSessionEffect`,
`NxRealizeItemOptions`, `NxSessionItemFailure`) have `sdk-wasm`'s names and members, and the
values crossing the API are the TypeScript runtime's canonical host values, which read canonical
JSON as `sdk-wasm` takes it. A failed call throws `NxIrRuntimeError` with the diagnostic Rust
reports (code, `limit`, and the discarded inputs in the note, written as `sdk-wasm` writes them:
`["dispatch 3", "realizeItem 2"]`). `NxSession<Uint8Array>` is assignable to `sdk-wasm`'s
`NxSession` minus `reload`, which a type test checks. The metered entry's session also has
`takeMeterReport()`, Rust's `take_meter_report`.

`renderOnce` stays, and stays equal to `start`'s first build (D13 changes how its value is made).

*Alternative:* a new API designed for JavaScript. Rejected: the owner wants hosts to move between
the two runtimes, and the previewer (stage 4) is written against `NxSession`.

### D2. Module layout follows Rust's files

New and grown files in `runtime/typescript/src/session/`, named after Rust's so they read side by
side: `flush.ts` (mark, visit, check, drop, free, the live checks), `dispatch.ts`, `items.ts`,
`identity.ts`, `journal.ts` (Rust's `Journal` in `tables.rs`), `session.ts` (`startSession`, the
`NxSession` class), `sink.ts` (D4), `bytes.ts` (the byte sink, from stage 1's `encode.ts`),
`value-sink.ts` (D13), and `static-reads.ts` (D10). `engine.ts`, `live.ts`, `place.ts`, `tables.ts`
and `bodies.ts` grow their update halves. The DOM sink lives in `packages/web/src/session/` (D11).

### D3. The reactive core is ported as Rust has it

- **Cells and revisions.** One revision counter per session; each input that changes a source
  advances it once. A cell holds a value and the revision it last changed at. A write of a value
  the same as the one held, as a host would see it written, changes nothing (the equality cutoff).
- **Computations.** Every hole, block condition, block items, leaf and override is a computation
  with a record of the cells, environment values and kept-result edges it read, in read order,
  recorded through `HoleBodies`' context (which gains `read` hooks; stage 1's bodies already route
  every read through it). The hole-to-computation mapping is `reactive-runtime`'s.
- **Marking and the visit.** `flush` marks from the changed sources through the records'
  subscriber lists and edges, evaluating nothing, then visits marked computations in the live
  tree's pre-order; a marked computation checks its record first and runs only when an input does
  not hold. Realized items are visited after their instance, by ascending id.
- **Kept results across flushes.** Variants per classification, each with its changed-at and
  verified-at revisions and its record of direct inputs; validation by the rule of
  `reactive-runtime`, stopping at the first input that does not hold; a variant dropped when no
  record references it. These are the *dependency records* stage 1 left out.
- **Blocks.** If blocks keep a branch untouched when the same branch is selected; for blocks match
  rows by key with Rust's list-op rule (the fewest `LIST_SPLICE`, `LIST_SET` and `LIST_MOVE` its
  rule gives); provide blocks are scopes of override cells; sequences are blocks of blocks.
- **Op order and frees.** The fixed op order of `reactive-runtime`, string counts and frees in the
  byte sink (D4), node frees last in ascending id.

The port is file by file and test by test: each Rust unit test in the session modules that is not
about reload or the stack budget gets a TypeScript counterpart or is covered by a named script.

### D4. A sink receives a flush's ops after it succeeds

```ts
export interface NxSink<R> {
  readonly writesBatches: boolean;   // the byte sink: string ids, frees, maxBatchCells, undo
  readonly takesItems: boolean;      // realized-item ops
  begin(frame: { epoch: number; sequence: number; reset: boolean }): void;
  type(id: number, type: StreamType): void;          // first use, in batch order
  template(id: number, template: StreamTemplate): void;
  root(value: SinkValue): void;
  create(node: number, type: number, fields: readonly SinkValue[]): void;
  instance(base: number, template: number, holes: readonly SinkValue[]): void;
  set(node: number, field: number, value: SinkValue): void;
  listSplice(node: number, field: number, at: number, remove: number,
    insert: readonly SinkValue[]): void;
  listSet(node: number, field: number, at: number, value: SinkValue): void;
  listMove(node: number, field: number, from: number, to: number): void;
  itemRealize(item: number, node: number, field: number, value: SinkValue): void;
  itemIndex(item: number, index: number): void;
  itemRelease(item: number): void;
  free(node: number): void;
  end(): R | undefined;
}
```

- **Ops are buffered, then replayed.** The engine already builds a flush's ops in a list before
  encoding, because creation precedes placement and frees come last. A flush (or start, reset,
  realization) that fails writes nothing to the sink, so a sink never needs to undo. The op log is
  one array reused across flushes, so replay allocates nothing per op.
- **What stays in the engine:** node ids, type and template ids, handler tokens, realized-item ids
  and the epoch and sequence, because dispatch, conformance and every sink need the same numbers.
- **What a sink that writes batches adds:** the string table, string counts and frees, the cell
  count checked against `maxBatchCells`, and the snapshot `undoFlush` returns to. A sink that does
  not write batches pays for none of them: `maxBatchCells` bounds a batch a host must receive, and
  such a sink receives none. `keepUndo` with such a sink is refused with `nx-ir-options` at start,
  since the host cannot drop a DOM change it already made.
- **Realized items** need `takesItems`; `realizeItem` on a session whose sink does not take them
  fails with `nx-session-item` and changes nothing.
- **`SinkValue`** is the engine's placed-value form, chosen so that scalars cross with no wrapper:
  a JavaScript `string`, `boolean` or `number` for a string, bool or float, a `number` for an int in
  the safe range and a `bigint` beyond it (tagged by the field's declared type, or by the
  untyped-position rule), and small frozen objects for a case, a handler, a node reference, a
  list, an inline record, `absent` and `empty`. The byte sink encodes them through
  `@nx-lang/value-stream`'s writer as stage 1 does.

`startSession` without a sink uses the byte sink, so `firstBatch` and `flush` return `Uint8Array`s.

*Alternative:* hand the DOM the byte batches and decode them (today's `DomApplier`). Kept as the
cross-thread path, but it pays for encoding, a string table and decoding on every flush, which is
the gap stage 1 measured (RF30).

### D5. Rollback, reset and undo use Rust's journal

Writes to source cells, tables and marks are made in place and journaled, as `tables.rs` does. A
failed `dispatch`, `setArguments`, `setEnvironment` or `realizeItem` replays its own journal
entries backwards; a failed `flush` or `reset` replays every entry since the last successful flush
and lists the discarded inputs. The inbound dispatch sequence and the epoch are not journaled.
`undoFlush` keeps, with `keepUndo` and a batch-writing sink only, the journal of the last successful
flush or reset until the next one, as Rust does. `reset` brings the tree up to date with no batch,
then writes a reset batch from the session's own state; on the DOM sink a reset clears the
container and builds again.

### D6. The emit table, handlers and tokens

A component instance keeps, in declaration order, the handler its place binds to each emit (Rust's
`live.rs` `emits`). A handler property hole is a computation that makes a handler and reads exactly
what it captures. Tokens are numbered as `tables.rs` numbers them and retired when no live value
holds the handler. A dispatch runs each handler against its owner's state and routes what it
returns: an emitted action to the handler bound for it, an update record to the owner's state
cells, anything else out as an effect.

### D7. `dispatchActions` is the in-process dispatch

`dispatchActions([{ token, action }])` is one dispatch batch with no bytes: it takes the next
inbound sequence number, is listed in a failed flush's discarded inputs by that number, and refuses
what `dispatch` would refuse. The DOM sink's factories call it, so a click encodes nothing. It is
not added to `sdk-wasm`, where a value has to cross into the module anyway.

### D8. The environment of a position is kept, and overrides are cells

Stage 1 computed each position's environment once. A provide block's override values become cells
written by their computations, root environment values become source cells, and an environment
read records the override cell or root value it found (or that none supplied it), so a change
reaches exactly the reads it supplies. Kept results classify their reads per position, as D3 says.

### D9. Memory guard: output counted as it grows, in both runtimes

- `maxLiveNodes` is checked each time the live-node count rises (a `CREATE`, an `INSTANCE`'s run, a
  realization's content), not after the batch. The count falls when content is dropped. Both
  runtimes drop and build in the engine's one order, so they fail at the same event; a corpus script
  near the limit pins it.
- `maxLiveItems` (default 4,000,000) counts the rows of every for block and the items of every leaf
  the session holds, realized items' content included, with the same rule. It bounds a loop that
  makes no node (`for i in 0..n { i }`, RF36) and the rows a host can be asked to hold.
- TypeScript's stage-1 `pastLiveNodes` mode (RF36 fix) is removed: a build now stops at the limit.
- Rust's `loop_items` returns the range's start and count and its callers iterate positions, as
  TypeScript's `count`/`item(i)` bodies already do, so a range costs nothing before the first
  iteration.
- A loop whose list is computed as a value and then placed (RF37) stays bounded by
  `maxRangeLength` per loop and by the fuel (open question 7).

The scenario "A loop that does not end stops at the fuel" becomes "... stops at the output limit",
failing with `maxLiveNodes` 1,000,000 after a million iterations.

### D10. Performance variants: what this stage does and what waits

Every variant here must leave the batches, fuel and meter counts unchanged; the conformance and
stress runs are their test.

In stage 2:

- **Static slot reads, per-instance dirty bitmasks.** Most holes read scope slots unconditionally;
  for them the static read set equals the dynamic record, so a slot change sets bits in the
  instance's mask instead of walking per-hole subscriber lists, and those holes record no slot
  reads. Holes with conditional reads, calls or environment reads keep dynamic records.
- **Reference-first equality.** `Object.is` before the structural comparison of the cutoff and of
  record checks; values are immutable, so it is exact. "Update every 10th" then compares 900
  unchanged rows by reference.
- **Template cloning and event delegation** in the DOM sink (D11).
- **One op log reused across flushes**, with no per-op objects on replay (D4).
- **A value sink for `renderOnce`** (D13).

Later, each in its own change:

- **Collection-granular invalidation via update-record paths.** It needs the update record's path
  carried from `State.Update` to the cells, a change to `update-records` semantics in both
  runtimes; measure against the gate first.
- **A typed-array live tree.** The arena is already index-addressed; a struct-of-arrays layout is
  an internal refactor to take when profiles show object overhead, easier after codegen (stage 5).
- **Resumable SSR.** It needs a serialized live tree and a hydration path in the DOM sink; with
  stage 4 or after.
- **A worker engine.** Already possible with the byte sink in a worker and `DomApplier` on the main
  thread; a packaged worker host is a separate change.

No VDOM and no proxies: the engine knows which field of which node changed and says so; values are
plain immutable data.

**Findings for Rust.** Each variant that pays off is written up in `design.md` under *As built* with
its measurement, for a later Rust change; none changes Rust in this change.

### D11. The DOM sink

`DomSink` (`@nx-lang/web/session`) implements `NxSink<void>` with `writesBatches` and `takesItems`
false. It renders what `DomApplier` renders, with the same setter table, namespaces, external
components and placeholders (`dom-applier`), so that for every session the DOM after each flush
serializes identically under both. It differs in how:

- **Templates:** on a template's first use it builds the static DOM once, with each hole's position
  as a path of child steps, and on `instance` clones it and walks the paths once.
- **Text in place:** a `LIST_SET` or `SET` that replaces a string with a string sets the text node's
  `data` instead of replacing the node.
- **Node table:** a dense array from node id to DOM node, grown by runs.
- **Events:** a factory gets `listen(element, type, field)`, which records the element's handler
  field in a `WeakMap`; the sink adds one listener per event type at the container and, on an event,
  walks from the target to the container, and calls `session.dispatchActions` for the first
  element that listens. `ExternalContext.dispatch` keeps working.
- **Flushing:** `mountSession(program, start, container, options?)` starts the session on a
  `DomSink` in the container, returns it, and flushes in a microtask after the dispatches of one
  task, or after each dispatch when asked (`flush: "sync"`), which the benchmark uses.

The `@nx-lang/web` root entry stays dependent on `@nx-lang/value-stream` only; the `session` entry
imports `@nx-lang/ir-runtime/session` types and the sink contract, an optional peer dependency.

### D12. Benchmark gate

**Where.** `packages/web/bench/jfb/`: the NX app (`app.nx` with an external `Command` for buttons
and the remove link, `RowData` keyed by `id`, factories that render js-framework-benchmark's markup
so its selectors hold), and the keyed React 19 (`react-hooks`) and Solid (`solid`) implementations
vendored from js-framework-benchmark at a pinned commit with their licenses, pinned versions, all
bundled with esbuild in production mode. The runner `scripts/bench-jfb.mjs` extends `bench-rows.mjs`:
headless Chromium through `playwright-core`, the CPU slowdown factors js-framework-benchmark uses for
each row, a Chrome trace per run measuring from the click event's start to the end of the following
paint, as that benchmark does, with its warm-up iterations, and 15 runs per row (5 for create 10k).

**Rows.** Create 1k; replace all 1k; update every 10th of 1k; select a row; swap rows 2 and 999;
remove a row; create 10k; append 1k to 1k; clear 1k.

**Required result (gates the change's archive):**

1. NX's geometric mean of per-row median ratios against Solid is at most 1.35;
2. NX's geometric mean against React 19 is at most 1.0;
3. no row's NX median is more than 1.10 times React 19's;
4. NX's memory after creating 1k rows (`performance.measureUserAgentSpecificMemory` or the heap
   from the trace) is at most React 19's.

**Reported target (not gating):** geometric mean against Solid at most 1.15; each row's ratio, the
bundle sizes (minified and gzipped) of the three apps, and startup time.

**How it runs.** Locally with `pnpm --filter @nx-lang/web bench:jfb`; in CI as a `dom-performance`
job that installs Chromium, runs the harness, writes the table to the job summary and never fails
the workflow (a shared runner is too noisy to hold a threshold, as `session-performance` says). The
gate is judged on a run on a quiet machine (open question 5), whose JSON is committed as
`packages/web/bench/jfb/results/<date>.json` and quoted in the PR.

### D13. `renderOnce` through a value sink, and the engine targets

`renderOnce` writes to a value sink that builds the canonical host value directly from the placed
values, so it no longer encodes a batch, applies it to a mirror and reads it back. Its value is the
same: a test compares it with the stage-1 path (byte sink, mirror, conversion) for every
render-once record and script start. It is not bound by `maxBatchCells`, in either runtime: nothing
receives a batch. The metered build still encodes, without the check, so its report's flush entry
holds the ops and cells the records hold.

Targets, measured with the runtime's harness (`runtime/typescript/bench`) and reported in the PR:

| Workload | Stage 1 | Required | Target |
| --- | --- | --- | --- |
| `renderOnce` / `evaluateFunction`, `large-catalog` | 1.25 to 1.4x | at most 1.3x | 1.1x |
| `renderOnce` / `evaluateFunction`, `question-flow` | 2.7x | at most 2.0x | 1.5x |
| `renderOnce` / `evaluateFunction`, `components` | 5.7 to 6.1x | at most 4x | 3x |
| A flush selecting a row of 1,000 (`rows`), byte sink | none | reported | under 0.15 ms |
| A flush with no marked computation | none | reported | under 5 µs |

### D14. Conformance and stress

`runtime/typescript/test/session-scripts.test.mjs`, on the metered entry: for every script, every
step up to its first `reload` step (the rest is stage 3, and a list in the runner names each script
it cuts and where), compares each batch's bytes with the `.nxcs` file (an undone batch too), the
mirror value, realized items and their values, item failures, effects, stale tokens, a failure's
code and discarded inputs, an undo's discarded inputs, live nodes, fuel and the meter report with
`expected.json`. It names the script, the step and the first differing byte, path or site. Its
expected-differences list starts empty.

Differential stress: `crates/nx-ir-runtime/tests/session_stress.rs` gains
`NX_SESSION_STRESS_EMIT=<dir>`, which writes each run's steps as a session script with its `.nxcs`
and expected file, leaving out reloads when `NX_SESSION_STRESS_NO_RELOAD` is set. A Node runner
replays them through TypeScript. CI runs four seeds per root in the `rust` job, then the runner.

DOM equivalence: `packages/web/test/session.test.ts`, under jsdom, runs every script that holds no
`realizeItem`, `undoFlush` or `reload` step on a `DomSink` and, beside it, applies the byte sink's
batches to a `DomApplier`, and compares the containers' serialized DOM after every flush and reset.

### D15. Four pull requests

| Part | Content | Green because |
| --- | --- | --- |
| A | memory guard in both runtimes, `maxLiveItems`, lazy ranges, goldens | both runners pass the goldens |
| B | the session on the byte sink, `startSession`, conformance, stress | every script passes up to its first reload |
| C | speed work, value sink, `DomSink`, `mountSession`, the harness | DOM equivalence; gate reported |
| D | documentation | n/a |

The change is archived when the gate's required result is met.

## Risks / Trade-offs

- **Byte parity over many flushes is harder than for one build.** List-op choice, frees, string
  reuse and token retirement all show in bytes. → The scripts pin each; the stress run finds what
  they miss; the runner reports the first differing byte.
- **The in-flight check changes where some calls fail.** A flush that replaces content close to the
  limit may now fail where it succeeded, if it builds before it drops. → The engine's order is
  pinned and shared; open question 2.
- **The DOM sink diverges from `DomApplier`.** → DOM equivalence after every flush, every script.
- **The gate may not be met.** React 19 and Solid are mature; NX pays for per-hole tracking.
  → Static reads and reference-first equality target the update rows; template cloning and direct
  text updates the create rows. If a row misses, the PR reports it and the owner decides.
- **Size.** The guarded `session` bundle roughly doubles. → Reported; open question 9.
- **Two sinks, two paths.** → One op log, one replay loop; each sink only interprets ops.

## Migration Plan

Nothing moves. `startSession` and `@nx-lang/web/session` are new. `renderOnce` returns the same
values; its only behavior change is that it no longer fails with `maxBatchCells`. The memory guard
changes the limit a runaway build names, in both runtimes; the changelog says so, and goldens are
regenerated by the Rust runner.

## Open Questions

1. **`maxLiveItems`: a new limit, or rows and items counted into `maxLiveNodes`?** Counting into
   `maxLiveNodes` would change the live-node counts every golden records and the meaning hosts know.
   **Recommended:** a new limit, `maxLiveItems`, default 4,000,000 (a million rows of three leaves).
2. **The in-flight check counts the peak within a call.** A flush that builds new rows before it
   drops old ones may fail near the limit where it used to succeed. **Recommended:** accept it; the
   limit is a memory bound and the peak is what memory sees.
3. **Where `DomSink` lives.** `@nx-lang/web/session` (with an optional peer on `ir-runtime`) or
   `@nx-lang/ir-runtime/dom`. **Recommended:** `@nx-lang/web/session`, beside `DomApplier`, whose
   setters it shares.
4. **`undoFlush` now or in stage 4?** It is part of `NxSession` and falls out of the journal that
   rollback needs; three scripts use it. **Recommended:** now, for batch-writing sinks only.
5. **Which machine judges the gate?** **Recommended:** a quiet machine the owner names (a
   self-hosted runner or a workstation with frequency scaling off), five full runs, the median
   taken; CI's job stays report-only.
6. **Intrinsic elements with event handlers** (`<button onClick=...>`), so that a page needs no
   external factory for a click. **Recommended:** not in this change; factories with delegation
   cover the benchmark, and it is a language change for its own proposal.
7. **A list computed as a value (RF37).** **Recommended:** leave it bounded by `maxRangeLength` and
   the fuel; consider a `maxListLength` on the evaluator in a later change.
8. **Rust's `render_once` drops the `maxBatchCells` check too.** **Recommended:** yes, so the two
   runtimes' records agree; no record fails with it today.
9. **A size budget for the `session` bundle.** **Recommended:** report only in this stage; set a
   budget after stage 5, when generated hole bodies move code out of the engine.
10. **The gate thresholds** (D12: 1.35 against Solid, 1.0 against React 19, no row over 1.10 times
    React 19, memory at most React 19's). **Recommended:** as written; tighten after stage 5.
