## Context

Stage 1 (`add-typescript-render-once`) ported the template engine's first build to TypeScript
(`runtime/typescript/src/session/`, about 5,500 lines): the stream schema and stream-template
derivation, the node-id allocator, the string and handler-token tables, the live tree for one
build, the place-scoped environment, the encoder, fuel, guards and the meter, with a guarded and a
metered bundle of one source. Its first batches are byte-identical to Rust's `Session::start` for
all 70 session scripts, and `renderOnce` matches all 472 entries of the render-once records (443
that render and 29 that fail, in 49 files). The engine reaches the evaluator through `$internals`
and evaluates every IR node through the internal `HoleBodies` interface. Two things the first
build did not need were left out: the emit table (which handler a component instance binds to
each emit) and the dependency records of kept results.

The Rust session (`crates/nx-ir-runtime/src/session/`, about 18,100 lines) is specified by
`reactive-runtime`. Its update half lives in `flush.rs` (marking, tree-order visit, checks of
records, drop and free), `dispatch.rs`, `items.rs` (realized items), `identity.rs` (component
identity paths), `tables.rs` (stream tables, handler table, marks and the journal of their
writes), `live.rs` (the live tree in copy-on-write pages), `mod.rs` (the session, its snapshots
and the calls), and `reload.rs`/`reloading.rs` (stage 3). `sdk-wasm`'s `NxSession`
(`bindings/wasm/src/host.ts:348`) is its JavaScript face.

The session scripts in `specs/value-stream/runtime/` are the contract: 70 scripts, of which 19 hold
a `reload` step, 3 an `undoFlush` and 14 a `realizeItem`. Each records the batches end to end in
`.nxcs` and, per step, the mirror value, realized items, effects, stale tokens, failures,
discarded inputs, live nodes, live items, fuel and the meter report. A failed step records only
its code and
the limit's name, not where in the call it failed.

The plan's stages:

| Stage | Change | Content |
| --- | --- | --- |
| 1 | `add-typescript-render-once` (archived) | templates reader and link checks; the first build |
| 2 | `add-typescript-session` (this) | the live session, sinks, the DOM sink, the memory guard |
| 3 | `add-typescript-hot-reload` | `reload` with the per-component state rule |
| 4 | `move-previewer-to-session` | the enhanced previewer on the TypeScript session |
| 5 | codegen holes | generated JavaScript supplies hole bodies |

One number frames the speed work. Stage 1's `renderOnce` of the `rows` corpus program's `Page`
takes a median of 35 ms for 1,000 rows and 399 ms for 10,000 in Node 22 on the review machine
(stage 1 review RF30 put about a third of a render in the build and half in encoding, decoding
and applying). That is of the order of React 19's whole create-1k row, so the create rows of the
gate are at risk before any update machinery exists. D15 measures them first.

## Goals / Non-Goals

**Goals:**

- A public TypeScript session with the same members, arguments and call sequence as `sdk-wasm`'s
  `NxSession` (without `reload`), so a host moves between the two by changing the import and the
  start call. Error classes and diagnostic types are each runtime's own (D1).
- Every step of every session script up to its first `reload` reproduced byte for byte, count for
  count; a seeded differential stress run that agrees with Rust.
- A direct DOM sink measured against React 19 and Solid on the keyed js-framework-benchmark rows,
  with the gate of D12, and against NX's own byte path through `DomApplier`, so its gain is known.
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

### D1. The public API has `sdk-wasm`'s `NxSession` members, minus `reload`

```ts
// @nx-lang/ir-runtime/session (and /session/metered)
export function startSession(program: NxPreparedProgram, options: NxSessionStart): NxSession;
export function startSession<R>(
  program: NxPreparedProgram, options: NxSessionStart & { sink: NxSink<R> }): NxSession<R>;

export interface NxSessionStart {
  root: string;
  arguments?: Readonly<Record<string, unknown>>;
  environment?: Readonly<Record<string, unknown>>;
  limits?: NxSessionLimits;   // Rust's names; maxStackBytes is checked and ignored
  keepUndo?: boolean;
}

export interface NxSession<R = Uint8Array> {
  readonly firstBatch: R;
  dispatch(batch: Uint8Array): NxSessionDispatched;
  dispatchActions(actions: readonly NxActionDispatch[]): NxSessionDispatched;   // D7
  readonly nextDispatchSequence: number;                                         // D7
  setArguments(values: Readonly<Record<string, unknown>>): void;
  setEnvironment(values: Readonly<Record<string, unknown>>): void;
  realizeItem(options: NxRealizeItemOptions): number;
  releaseItem(item: number): void;
  itemFailures(): readonly NxIrItemFailure[];
  flush(): R | undefined;
  reset(): R;
  undoFlush(): readonly string[];
  readonly liveNodes: number;
  readonly fuelSpent: number;
  dispose(): void;
  [Symbol.dispose](): void;
}

export interface NxIrItemFailure { item: number; diagnostics: readonly NxIrDiagnostic[] }
```

- **Types.** `NxSessionLimits`, `NxSessionDispatched`, `NxSessionEffect` and
  `NxRealizeItemOptions` have `sdk-wasm`'s names and members. The values crossing the API are the
  TypeScript runtime's canonical host values, which read canonical JSON as `sdk-wasm` takes it.
- **`maxStackBytes`.** `NxSessionLimits` takes it so that a host's limits object type-checks
  unchanged. It is checked like every limit (a non-negative safe integer, or `nx-ir-options`) and
  then ignored: the TypeScript runtime has no stack budget (stage 1 D7).
- **Failures.** A failed call throws `NxIrRuntimeError` with the diagnostic Rust reports: code and
  `limit`, and for a failed `flush` or `reset` the discarded inputs in the first diagnostic's new
  `note` member, written as `sdk-wasm` writes them: the sentence
  `Discarded inputs: dispatch 3, realizeItem 2.`, after the diagnostic's own note and a space
  when it has one (`crates/nx-api/src/session.rs:163-175`). The list form
  (`["dispatch 3", "realizeItem 2"]`) is what `undoFlush` returns.
  `NxIrDiagnostic` gains `note` for this (`typescript-ir-runtime` delta). `sdk-wasm` throws
  `NxEvaluationError`; a host's `catch` that tests the class changes, and the code and limit are
  read the same way from both.
- **Item failures.** `itemFailures()` returns `NxIrItemFailure`, whose diagnostics are the
  runtime's `NxIrDiagnostic`. `sdk-wasm`'s `NxDiagnostic` has a required `labels`, which the IR
  runtime has no source for; the member is the one place the two interfaces differ in type.
- **Dispose.** `dispose` may be called more than once; after it, every other member throws
  `NxIrRuntimeError` with `nx-session-disposed`, as `sdk-wasm` throws `NxDisposedResourceError`.
- **Assignability.** A type test checks that `NxSession<Uint8Array>` is assignable to
  `Omit<SdkNxSession, "reload" | "itemFailures">`, compiled against `bindings/wasm`'s `.d.ts`.
- The metered entry's session also has `takeMeterReport()`, Rust's `take_meter_report`.

`renderOnce` stays, and stays equal to `start`'s first build (D13 changes how its value is made).

*Alternative:* a new API designed for JavaScript. Rejected: the owner wants hosts to move between
the two runtimes, and the previewer (stage 4) is written against `NxSession`.

### D2. Module layout follows Rust's files

New and grown files in `runtime/typescript/src/session/`, named after Rust's so they read side by
side: `flush.ts` (mark, visit, check, drop, free, the live checks), `dispatch.ts`, `items.ts`,
`identity.ts`, `journal.ts` (Rust's `Journaled` in `tables.rs`), `session.ts` (`startSession`,
the `NxSession` class, the snapshots of D5), `commit.ts` (D4's commit pass, from stage 1's
`encode.ts`), `sink.ts` (the sink contract and replay), `value-sink.ts` (D13), and
`static-reads.ts` (D10). `engine.ts`, `live.ts` (pages and the write barrier of D5), `place.ts`,
`tables.ts` and `bodies.ts` grow their update halves. The DOM sink lives in
`packages/web/src/session/` (D11).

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
- **Op order and frees.** The fixed op order of `reactive-runtime`; string counts released as the
  engine drops content (Rust's `release` and `count_strings`, `flush.rs:1376-1396`), kept on
  every path (D4, *As built (part B1)*); node frees last in ascending id.

The port is file by file and test by test. The Rust session's tests are not in `flush.rs`,
`items.rs` or `dispatch.rs`, which hold none; they are:

| Suite | Tests | In TypeScript |
| --- | --- | --- |
| `session/mod.rs` | 15 | ported, except reload and stack-budget tests (listed); probe tests below |
| `session/rollback.rs` | 10 | ported, through `$session.clone` and `setLimits` (D5); probe tests below |
| `session/undo.rs` | 11 | ported likewise; reload cases wait for stage 3; probe tests below |
| `session/reloading.rs` | 24 | stage 3, with `reload` |
| `session/tables.rs` | 1 | ported as a unit test of `journal.ts` |
| `session/model.rs` | 2 | ported |
| `tests/session_items.rs` | 2 | ported |
| `nx-api` `ir_session_tests.rs` | 33 | audited one by one (task 8.3, [session-test-audit.md](session-test-audit.md)): held by the `session-audit` corpus program's records and scripts, or ported in `test/session-audit.test.mjs`, which compiles its NX through `nx-cli` |
| `nx-api` `ir_session_update_tests.rs` | 35 | likewise |
| `nx-api` `ir_session_meter_tests.rs` | 5 | likewise |

Many tests of `mod.rs`, `rollback.rs` and `undo.rs` rest on `probe.rs`, counters and fault
injection of the Rust implementation. The metered entry's `$session.probe` (D5) gives TypeScript
the ones that test the port's own mechanism, and the rest stay Rust-only, named in task 8.2's list:

- **Fault injection**, ported: `rollback.rs:243-327`, `undo.rs:239-261` and `mod.rs`'s
  `a_call_that_panics_leaves_the_session_as_it_was`. `$session.probe` throws a non-diagnostic
  `Error` after a chosen number of table writes or at the next call's entry, and the test checks
  the session as Rust's does.
- **Table-write counts**, ported (`rollback.rs:129`, `162`, `345`): the probe counts journaled
  table writes.
- **Page and slot copy counts**, ported (`rollback.rs:397-449`; `mod.rs`'s `one_tap_copies` and
  `a_one_hole_dispatch_and_flush_copy_no_table`): the probe counts page and shallow slot copies,
  which proves D5's barrier copies one page and no more.
- **Name-hash, name-scan, field-build and conversion counts**, Rust-only (`mod.rs`'s
  `a_flush_hashes_no_name_...`, `a_dispatch_hashes_a_fixed_number_of_names`,
  `the_probe_counts_a_conversion_at_the_api`): they measure Rust's maps and conversions.
- **Guard counts** (`mod.rs`'s `a_flush_guards_the_items_it_works_in_and_not_each_kept_item`):
  ported through a guard count if the TypeScript engine guards per item as Rust does; otherwise
  Rust-only and listed.

The 78 `nx-api` tests (38 in `ir_session_tests.rs`, 35 in `ir_session_update_tests.rs` and 5 in
`ir_session_meter_tests.rs`) are audited once: each is mapped to the script or the record that
covers its behavior, and one with none gets one in `specs/value-stream/`, written by the Rust
runner, so both runtimes run it. A test no corpus program can hold is ported by hand. The audit's
table is [session-test-audit.md](session-test-audit.md).

### D4. The engine numbers and checks a call's ops in its commit; a sink receives them after

A call buffers its ops in an op log, as Rust's `Finished::ops` and stage 1's encoder do: creation
precedes placement and frees come last. A call then *commits*, inside the engine and before it
counts as succeeded:

1. **Number.** One walk of the ops in order gives stream type, template and handler-token ids at
   first use, nested values included, as Rust's encoder does (`encode.rs:1-8`). The ids are
   written to the journaled tables through the call's guard, so a call that fails later in its
   commit takes them back.
2. **Check.** The same walk makes the encoder's checks (Rust's and stage 1's `nx-ir-templates`
   refusals), for every sink, so that every sink fails the same calls. Both encoders refuse a
   static record of a stream template that names, by name, a field its type lacks, met when the
   template is defined at its first `instance` op (`typeStatic`, `encode.ts:98-101`, `227`;
   `type_static`, `encode.rs:450-452`), and a type that names itself through its union or an
   action type (`encode.ts:140`; `send_type`, `nx-value-stream/src/schema.rs:300-304`). Neither
   checks the field index of a `create` op or of a record value: `fields` passes each index
   through (`encode.ts:205-207`, `encode.rs:239-244`). The commit makes those two refusals. Each
   encoder also keeps one guard the other lacks, and neither is a refusal of an op log:
   TypeScript's "named before it was sent" (`encode.ts:153`), which its own order of sending rules
   out, and Rust's instance of a derivation that is no stream template (`encode.rs:268`), which
   cannot arise where TypeScript's `instance` op carries its template. The two refusals guard
   invariants a linked image does not break, so no corpus program reaches them; a package test
   reaches them by handing the commit an `instance` op whose template holds such a record. A
   number at an `int` position is not one of them: since stage 1's RF27 and RF34 fixes it is
   written as a float when it is not an integer within `±2^53` (`writesAsInt`, `schema.ts:84-92`,
   as Rust's `float_as_int` does), a choice made when the value is built, so every sink receives
   the same value.
3. **Write, on the byte path only.** A session started without a sink writes the batch in the
   same walk: string ids from the journaled string table, string frees, the bytes; then checks
   the batch against `maxBatchCells` (Rust checks it after encoding, `mod.rs:141-153`).

Only then is the call a success: the tables' guard commits, `now` becomes the call's snapshot
(D5), and the sequence advances. A failure in any step is a failure of the call, restored as D5
says. The byte path is not an `NxSink`: it is the engine's own batch writer, and its string table
and string counts are journaled engine state, as `tables.rs` has them. A session started with a
sink writes no bytes, and is not bound by `maxBatchCells`, since no host receives a batch; it
keeps the string table and the string counts all the same, because a call takes a sequence number
when its batch would say anything, a string freed included (*As built (part B1)*). It numbers types, templates and tokens all the
same, because dispatch, conformance and every sink need the same numbers. Commit charges no fuel,
so the fuel of a call is the same on every path.

After a successful commit the engine *replays* the op log to the sink, if there is one:

```ts
export interface NxSink<R> {
  readonly takesItems: boolean;      // realized-item ops
  begin(frame: SinkFrame): void;
  type(id: number, type: StreamTypeEntry): void;          // at first use, in op order
  template(id: number, template: StreamTemplateEntry): void;
  root(value: SinkValue): void;
  create(node: number, type: number, fields: readonly (readonly [number, SinkValue])[]): void;
  createOpen(node: number, entries: readonly (readonly [string, SinkValue])[]): void;
  instance(base: number, template: number, values: readonly SinkValue[]): void;
  set(node: number, field: number, value: SinkValue): void;
  listSplice(node: number, field: number, at: number, remove: number,
    values: readonly SinkValue[]): void;
  listSet(node: number, field: number, at: number, value: SinkValue): void;
  listMove(node: number, field: number, from: number, to: number): void;
  itemRealize(item: number, node: number, field: number, index: number, value: SinkValue): void;
  itemIndex(item: number, index: number): void;
  itemRelease(item: number): void;
  free(node: number): void;
  end(): R | undefined;
}

export interface SinkFrame {
  readonly epoch: number;
  readonly sequence: number;
  readonly reset: boolean;
  typeId(key: number): number;       // a SinkValue's schema key to its stream type id
  token(handle: number): number;     // a handler's handle to its token
}

export type SinkValue =
  | { readonly tag: "absent" } | { readonly tag: "empty" }
  | { readonly tag: "bool"; readonly value: boolean }
  | { readonly tag: "int"; readonly value: bigint }
  | { readonly tag: "float"; readonly value: number }
  | { readonly tag: "string"; readonly value: string }
  | { readonly tag: "case"; readonly type: number; readonly index: number }
  | { readonly tag: "node"; readonly id: number }
  | { readonly tag: "list"; readonly items: readonly SinkValue[] }
  | { readonly tag: "record"; readonly type: number;
      readonly fields: readonly (readonly [number, SinkValue])[] }   // sparse, ascending
  | { readonly tag: "open"; readonly entries: readonly (readonly [string, SinkValue])[] }
  | { readonly tag: "handler"; readonly action: number; readonly handle: number }
  | { readonly tag: "function"; readonly module: string; readonly name: string };
```

- **One to one with Rust.** The sink calls are Rust's `SOp` cases and `SinkValue` is Rust's `Sv`
  (`encode.rs:26-106`), as stage 1's `encode.ts` already has them: an untyped `Create` is
  `createOpen`, sparse fields stay sparse, and `Function` and `Open` values are cases.
- **Replay allocates no op.** The sink receives the op log's own objects; the frame maps schema
  keys and handles to the ids the commit gave, so replay builds no new value. Whether scalars
  should cross unwrapped is a C1 measurement (D10), not a contract.
- **What writes ops.** A start, a flush and a reset write ops. `realizeItem` writes none: the next
  flush writes its `ITEM_REALIZE` (`reactive-runtime`, `realize_item`).
- **Realized items** need `takesItems`; `realizeItem` on a session whose sink does not take them
  fails with `nx-session-item` and changes nothing.
- **`keepUndo` with a sink** is refused with `nx-ir-options` at start: what `undoFlush` keeps is
  engine state (D5), but a sink cannot take back a change it already applied.
- **A sink that throws.** Replay runs after the call committed, so the engine cannot take the
  call back, and the sink's output is part-applied. The call throws `NxIrRuntimeError` with
  `nx-session-sink`, whose note carries the sink's message, and the session is *broken*, as
  `DomApplier` marks itself broken for a batch it cannot apply (`dom-applier`). A broken session
  refuses every call with `nx-session-sink` except `reset`, which writes the whole tree to the sink
  in a new epoch and mends it, and `dispose`. The sink's own `begin` of that reset starts it over.

`startSession` without a sink uses the byte path, so `firstBatch` and `flush` return
`Uint8Array`s.

*Alternative:* hand the DOM the byte batches and decode them (today's `DomApplier`). Kept as the
cross-thread path and as the harness's baseline (D12): it pays for a string table, encoding and
decoding on every flush. What that costs against `DomSink` is not measured yet; the harness
measures it (D15, part H).

### D5. Rollback and undo: copy-on-write snapshots of the live tree, as Rust, and a journal

**What Rust does.** Each call runs on a snapshot of the live tree and puts it in only when the
call succeeds (`call` in `mod.rs:64`). The session holds `now` (with every input since the last
flush) and `flushed` (the host's tree) as `Held` values: the arguments, the environment and the
live tree (`mod.rs:262-270`, `344-351`). The copy is cheap because the arena's slots, generations,
node owners and realized items are in shared pages of 256 entries, each slot shared until a call
first writes it (`live.rs:1-14`). A failed flush puts `flushed` back
(`self.now = self.flushed.clone()`) and undoes the tables from their journal
(`tables.undo_all()`, `mod.rs:901-903`). Only the id tables, the string table and counts, the
handler table and the marks are journaled; they are written in place through a guard per call
(`tables.rs:237-262`). With `keep_undo` the session keeps a third `Held`, the one before the last
flush, and the journal keeps that flush's segment (`mod.rs:920-925`).

**What TypeScript does: the same, in JavaScript objects.**

- **Pages.** `live.ts` keeps the slots, their generations, the node owners and the realized items
  in pages of 256 entries. A `Held` is `{ arguments, environment, live }`, where `live` holds a
  page directory (an array of pages) and the small parts Rust copies whole on first write: the
  slot free list, the free item ids, the node-id runs and, when the call keeps results, the
  kept-results store.
- **Forks and the write barrier.** Every call gets a new generation number and forks `now`: it
  copies the page directory, one reference per page. Each page and each slot carries the
  generation that owns it. Every write goes through `writable(id)`: a page from an older
  generation is copied (256 references) and owned; a slot from an older generation is copied
  shallowly and owned, and the arrays it holds (subscriber lists, records, rows' keys) are
  replaced, never mutated, unless the slot owns them by the same stamp. A slot or page the call
  creates is born owned and costs nothing more. No `Held` is written after its call ends.
- **What a call pays.** Creating rows pays one generation compare per write and no copy. An update
  pays one page copy for each page it writes and one shallow slot copy for each slot it writes,
  once per call. A successful flush or reset settles in constant time: `flushed = now`, and with
  `keepUndo` the old `flushed` moves into the undo slot. The harness's update rows measure it.
- **Tables.** `journal.ts` is Rust's `Journaled`: the stream tables (types, templates, strings
  and string counts), the handler table and the marks are written in place through a guard that
  commits or undoes the call's writes, with the segments Rust keeps for undo.
- **The calls.** A failed `dispatch`, `setArguments`, `setEnvironment` or `realizeItem` drops its
  fork and undoes its guard: `now` is untouched. A dispatch whose batch was taken (decoded, in the
  session's epoch and sequence, its values checked) advances the inbound sequence even when a
  handler fails, as Rust's does (`mod.rs:772-776`); one refused before that leaves it. A failed
  `flush` or `reset` drops its fork, sets `now = flushed`, undoes the whole journal back to the
  last successful flush, and takes and lists the pending inputs (`mod.rs:901-908`); the undo slot,
  the epoch and the inbound sequence keep their values. The inbound dispatch sequence and the
  epoch are not journaled; a successful reset changes both and the undo slot keeps the ones
  before it. `undoFlush`, with `keepUndo` and the byte path only, takes the undo slot, so a second
  undo fails with `nx-session-undo` and changes nothing, and does what Rust's does
  (`mod.rs:1205-1236`):
  - puts the slot's `Held` back as both `now` and `flushed`;
  - undoes both journal segments, the records since the undone flush and that flush's own
    interval, back to the flush before it (`tables.rs:397-402`);
  - puts back the item failures the flush before left (`mod.rs:1229`);
  - gives back the epoch and the inbound sequence only when the undone call was a reset
    (`mod.rs:1230-1233`); an undone flush leaves both;
  - returns the inputs the undone flush flushed followed by those taken after it
    (`mod.rs:1234`).

  `reset` brings the tree up to date with no batch, then writes a reset batch from the session's
  own state.
- **Proving a restore without `Clone`.** The metered entry's internal `$session` (not part of the
  API, absent from the guarded bundle) gives the package's tests:
  - `dump(session)`: a canonical structural dump of `now`, `flushed`, the undo slot, the tables,
    the journal's positions, the epoch, the sequences, the pending inputs and the item failures;
  - `clone(session)`: a fork that also copies the tables and the journal whole, as Rust's `Clone`
    does, for the `rollback.rs` and `undo.rs` tests that compare against a clone;
  - `setLimits(session, limits)`: the options change those tests make after start
    (`rollback.rs:81-85`, `120-123`);
  - `probe`: table-write, page-copy and slot-copy counts, and a fault point that throws a
    non-diagnostic `Error` after a chosen number of table writes or at the next call's entry, for
    the probe tests of D3's second table.

  Every test of a failed call compares the `dump` after it with the state Rust's session holds
  after the same failure, which is not always the state before the call:
  - after a failed `flush` or `reset`: the dump taken after the last successful start, flush,
    reset or `undoFlush`, with the inbound sequence it had before the failed call, since the
    dispatches taken since advanced it and nothing restores it. This is what Rust's tests compare
    with: a clone taken after the last flush (`rollback.rs:72-99`, `toggled`);
  - after a failed dispatch whose batch was taken: the dump before the call with the inbound
    sequence one higher;
  - after any other failed call (`setArguments`, `setEnvironment`, `realizeItem`, a dispatch
    refused before its batch was taken, an `undoFlush` with no slot): the dump before the call.

  The stress replay does the same for every failed step, including its tight-`maxLiveNodes` runs,
  and keeps the dump of the last successful start, flush, reset or undo to compare with.

*Alternative:* an undo log of every live-tree write. Rejected: it pays a log entry on every write
of a successful call, create rows included, to make failure cheap, where pages make success cheap
and failure free; and it would not be the mechanism the Rust scripts and tests were written
against.

### D6. The emit table, handlers and tokens

A component instance keeps, in declaration order, the handler its place binds to each emit (Rust's
`live.rs` `emits`). A handler property hole is a computation that makes a handler and reads exactly
what it captures. Tokens are numbered at commit, as Rust's encoder numbers them (`send_handler`,
`tables.rs`), and retired when no live value holds the handler. A dispatch runs each handler
against its owner's state and routes what it returns: an emitted action to the handler bound for
it, an update record to the owner's state cells, anything else out as an effect.

### D7. `dispatchActions` is the in-process dispatch

`dispatchActions([{ token, action }])` is one dispatch batch with no bytes. `action` is a canonical
host value of the handler's action type (a record with its `$type`, as `sdk-wasm` takes action
values). It takes the session's next inbound sequence number, is listed in a failed flush's
discarded inputs by that number, and refuses what `dispatch` would refuse: a value that does not
fit the action type fails with `nx-ir-dispatch`, as Rust's dispatch does, and a value past
`maxInputSize` with `nx-ir-resource-limit`. `nextDispatchSequence` (Rust's
`next_dispatch_sequence`) is the number the next dispatch batch must carry, so a host may mix byte
batches and in-process dispatches on one session. The DOM sink builds `action` from a factory's
`DispatchArg`s by the action type's field names, as `ExternalContext.dispatch` does, so a click
encodes nothing. It is not added to `sdk-wasm`, where a value has to cross into the module anyway.

### D8. The environment of a position is kept, and overrides are cells

Stage 1 computed each position's environment once. A provide block's override values become cells
written by their computations, root environment values become source cells, and an environment
read records the override cell or root value it found (or that none supplied it), so a change
reaches exactly the reads it supplies. Kept results classify their reads per position, as D3 says.

### D9. Memory guard: output counted as it grows, in both runtimes

- **`maxLiveNodes`** is checked each time the live-node count rises, not after the batch. The
  count rises by what is created at once: one for a `CREATE`, the template's nodes for an
  `INSTANCE` (`place.rs:1343` counts `tnodes.len()` together), and the content of a realization.
  It falls when content is dropped. So a call fails while creating the node or instance that takes
  the count above the limit, holding at most the limit plus that instance's nodes.
- **`maxLiveItems`** (default 4,000,000) counts live-tree structures that hold no node:
  - one for each `Row` a for block holds;
  - one for each item a `Leaf` holds: a leaf of one value is one, a leaf of a list of `n` items is
    `n`, an empty leaf is none.

  A value hole that places several items (`<div>{names}</div>`, task 6.6) is a block position
  whose content is a leaf with one item per value (`BlockKind::Leaf`, `place.rs:747-766`), so its
  items are that leaf's items and are not counted again: `<div>{names}</div>` with three names
  counts three. A `Placed::List` (a list inside data that holds a node) is not counted; its nodes
  are.

  A block's own slot, a template instance and a component instance are not counted: nodes bound
  them. Realized items' content counts the same way. The count rises and is checked like
  `maxLiveNodes`, by the items created at once, and a call holds at most the limit plus the items
  of the value being created.
- **Arithmetic.** In `for i in 0..n { i }` each iteration makes a row and a leaf of one item, two
  in all, so the call fails creating the row of iteration 2,000,001, holding 4,000,000. A million
  rows of three single-value leaves is 4,000,000, which the default allows.
- **Same event.** Both runtimes drop and build in the engine's one order, so they fail at the same
  event. Scripts record only which limit fired, so pairs of scripts pin the peak (task 1.7) and a
  differential probe checks the event (task 1.8).
- **The defaults are a ceiling against runaway programs, not a memory budget.** Stage 1 measured
  about 1.1 KB a node in TypeScript and 1.5 KB in Rust (stage 1 review RF36), so the default
  `maxLiveNodes` allows over a gigabyte. A host with a small heap, such as a 128 MB Durable Object,
  lowers both. The READMEs give a worker profile computed from the per-node and per-item cost
  measured in part A.
- TypeScript's stage-1 `pastLiveNodes` mode (RF36 fix) is removed: a build now stops at the limit.
- **Lazy ranges in Rust.** `loop_items` (`eval.rs:1933`, one caller, `run_for` in
  `place.rs:351`) returns a range as its start and count. `Looped { items, keys }` gains a range
  form, and what consumes it (the first build's rows, a rerun's matching of rows by position)
  reads positions, as TypeScript's `count`/`item(i)` bodies and the evaluator's `eval_for`
  (`eval.rs:1992-2014`) already do. A range loop with no key allocates nothing before its first
  iteration. A keyed range loop still evaluates every key into a list before any row is matched,
  as `reactive-runtime` requires (a repeated key fails before any row changes); that list is
  bounded by `maxRangeLength`.
- A loop whose list is computed as a value and then placed (RF37) stays bounded by
  `maxRangeLength` per loop and by the fuel (open question 7).

The scenario "A loop that does not end stops at the fuel" becomes "... stops at the output limit",
failing with `maxLiveNodes` 1,000,000 while creating the 1,000,001st node.

*As built (part A).* Rust counts in `Engine::alive` and `Engine::items_alive` (`place.rs`), each
checking its limit as the count rises, and `items_gone` lets items fall where they are dropped:
a row in `drop_slot`, a leaf's items when the leaf is dropped, and a changed leaf's replaced
items after `reconcile` has placed the new ones. The end-of-call checks (`check_live`) are gone.
The unit of counting is fixed where D9 left a choice: a new leaf counts all its items before it
places any (`fill_leaf`); a leaf that changes (`reconcile`) counts each item it places as it
places it, and its replaced items fall after, so its peak is the kept items, the new ones and the
old ones it replaces, not the old and the new lists whole; a row counts when it is inserted,
before its iteration is charged. TypeScript's `Engine.count` and `countItems` count at the same
events, and `pastLiveNodes` is gone. `Session::live_items` reports the count, and
`counted_live_items`, a walk of the tree, is checked equal to it after every step of every script
and every flush of the stress run, whose tight runs now also tighten `maxLiveItems` in half of
them. `content()` of `evaluation-cost` shows what is counted: 10 items, one for the root's leaf
and three for each of its three rows (the row, its leaf, and the `index` hole's leaf of the
`<item>` instance), and no instance or block. Ranges are `LoopItems::Range { start, count }`
(`eval.rs`); `rerun_for` matches an unkeyed loop by position without listing it, and the lists
that grow with the rows take a capacity of at most 1,024 for a range.
`tests/range_allocation.rs` lives in `nx-api`, which compiles the scenario's source, where
`nx-ir-runtime`'s own tests have only corpus images; the failed start allocates well under
16 MiB. Rendering once passes no cells limit to `batch`, and `$session.render` in TypeScript does
not check one either.

No golden changed: every existing script, batch and render-once record is the same after the
regeneration. `Roster-cap`, the one script that reaches `maxLiveNodes`, fails at the same step: its
second `realizeItem`, which takes the session from 15 nodes past 16, now while it builds and
before at the end of the call. The new files
are the four peak scripts and the three probes (D14).

*Measured (task 1.11).* The memory a build holds, by `session_bench --memory` (Rust, 64-bit
native, bytes the counting allocator holds for a started session) and `bench/memory.mjs`
(TypeScript, Node 22, heap the engine and its live tree hold after the build), each from the
difference between two sizes so fixed costs cancel:

| Workload | Rust | TypeScript |
| --- | --- | --- |
| `for i in 0..n { i }`, 10,000 to 100,000 rows: a live item | 455 bytes | 249 bytes |
| `rows` `Page`, 1,000 to 10,000 rows (45,000 nodes, 63,000 items): all of it over the nodes | 1,513 bytes a node | 999 bytes a node |
| The same with the items taken out at the cost above: a live node | 876 bytes | 651 bytes |

So the defaults allow about 2.7 GB in Rust and 1.6 GB in TypeScript. The worker profile the
READMEs give for a 128 MB worker is `maxLiveNodes` 25,000 and `maxLiveItems` 50,000, about 5,000
rows of the `rows` page. The figures above are the live tree after the build, and a call needs
more while it runs (review RF34): on `rows` at 4,990 rows (24,960 nodes, 34,936 items), measured
by the same two benches, TypeScript's live tree holds 25 MB and a whole `renderOnce` needs a heap
of 41 MB (7 MB for ten rows); Rust's started session holds 38 MB, its start peaks at 43 MB, and
`render_once`, which also builds a mirror and the value, at 87 MB. A node's and an item's cost
depend on the program, so the profile is advice, not a bound.

*Measured (task 1.12).* Before is the base of part A (`92e6f7a9`, whose runtimes are
`051e8807`'s), after is part A, on one 4-core Linux cloud machine, with the two `session_bench`
builds run alternately so drift falls on both. Rust, the median over rounds of each run's own
median (µs):

| Step | Rounds | Before | After | Change |
| --- | --- | --- | --- | --- |
| `rows`, 1,000 rows: create (start) | 31 | 17,799 | 17,787 | -0.1% |
| select a row: dispatch, flush | 31 | 599, 3,556 | 599, 3,571 | -0.1%, +0.4% |
| update every tenth row: flush | 31 | 2,449 | 2,397 | -2.1% |
| swap two rows: flush | 31 | 1,064 | 1,060 | -0.4% |
| append 1,000 rows: flush | 31 | 17,760 | 17,971 | +1.2% |
| clear: flush | 31 | 21,579 | 20,934 | -3.0% |
| create again: flush | 31 | 16,147 | 16,307 | +1.0% |
| large tables, 1,000 rows: build | 21 | 7,346 | 7,379 | +0.4% |
| large tables: one hole's dispatch, flush | 21 | 19.95, 21.73 | 19.67, 22.90 | -1.4%, +5.4% |
| undo, large tables: flush with `keep_undo`, `undo_flush` | 21 | 20.66, 5.53 | 20.94, 5.51 | +1.4%, -0.4% |
| undo, 1,000 kept results: flush, `undo_flush` | 21 | 195.2, 53.3 | 194.4, 52.8 | -0.4%, -1.1% |
| many marks, 2,000 labels: `set_environment`, flush | 11 | 910, 13,248 | 912, 13,264 | +0.2%, +0.1% |
| realized items, 2,000 of which 20: build, edit one item's flush | 11 | 3,656, 2,542 | 3,593, 2,531 | -1.7%, -0.4% |

`session_bench --quick` (21 rounds) agrees: every step within noise of a few microseconds; its
`corpus build` row now starts 74 scripts, the four peak scripts more, so it is not comparable.
One step is more than 3% slower: the large-tables one-hole flush, +5.4% (1.2 µs) in two runs of 11
and 21 rounds. That flush runs one property hole of an inline string and writes one `SET`: it
creates no node, row or item and drops none, so part A adds no work to it, and the same flush in
the undo workload's session (a tap on the same page) measures -3.4% and +5.9% in two runs; it is
code layout, not the counters. Fuel, cells and batch sizes are unchanged everywhere.

TypeScript, `node bench/compare.mjs --base-runtime <051e8807's dist/src> --report-only`: within
the noise of this machine, in both directions. A first run (7 rounds of 40 samples) gave median
ratios of 0.95 for `large-catalog` render and 0.79 for `question-flow` render; three more by the
review (`--base 92e6f7a9`, 5, 9 and 9 rounds, review RF35) gave 0.99, 0.87 and 1.01, and 1.16
(named slower), 1.03 and 1.05, with single rounds of `question-flow` render from about 0.7 to 1.9.
Nothing part A does to a render inside its limits explains a gain or a loss of that size: it
removes a few `pastLiveNodes` tests and adds a count per row and leaf. So no ratio is claimed; a
real number needs a quiet machine and more rounds. The one step named slower in the first run,
`question-flow / prepare / 4 images` at 1.07x, runs only the root entry, whose built file part A
does not change (`dist/src/index.js` is byte-identical to the base's).

### D10. Performance variants: what this stage does and what waits

Every variant here must leave the batches, fuel, meter counts and failures unchanged; the
conformance and stress runs are their test.

In stage 2:

- **Static slot reads.** At derivation, a hole of a stream template
  is *exact* when its body, as the templates section gives it, reads only slots of the template's
  scope (props, state, a loop's item and index, and `let` slots of that scope), reads every one of
  them on every path (no `if`, `match`, `&&`, `||` or `??` before a read), calls no function (any
  call disqualifies it in this stage, a pure one included) and reads no environment value. For an
  exact hole the static read set equals the dynamic record, so the hole is run without a frame or
  a read track and its record is taken from the image. Every other hole keeps its dynamic record.
  The derivation is a pure function of the image, unit-tested hole by hole on the corpus programs.
  (As first written this item also had per-instance dirty bitmasks in stage 2; part C1 did not
  build them and they are under *Later*.)
- **Reference-first equality.** `Object.is` before the structural comparison of the cutoff and of
  record checks; values are immutable, so it is exact. "Update every 10th" then compares 900
  unchanged rows by reference.
- **Template cloning and event delegation** in the DOM sink (D11). `DomApplier` already clones
  templates; what is new is that the sink does it with no decoding in between.
- **One op log reused across flushes**, with no per-op objects on replay (D4).
- **A value sink for `renderOnce`** (D13).

Later, each in its own change:

- **Per-instance dirty bitmasks for exact holes** (moved here from stage 2 by part C1, RF71; the
  owner confirms in open question 16). A slot change would set bits in the instance's mask instead
  of walking per-hole reader sets, and an exact hole would record no slot reads. The mask changes
  the order in which a flush meets its marked holes, which decides the order of ops in a batch and
  where the fuel runs out, so it has to be proved equal to Rust's first. What it would save:
  recording is about 5% of a cold build's samples, and the readers and cell lists about 15% of
  what a live session of 1,000 rows retains (*As built (part C1)*).
  `add-lean-live-tree` (`openspec/changes/add-lean-live-tree/`, or its archive) found a problem
  with it, recorded in its *Non-Goals*: a mask per instance or per holder is undefined for reads
  that cross rows, which is the jfb selection (the page's `selected` read by 1,000 rows), and the
  marks would have to be carried by the journal, rollback and undo. It stays here, with that
  problem to solve first.
- **Collection-granular invalidation via update-record paths.** It needs the update record's path
  carried from `State.Update` to the cells, a change to `update-records` semantics in both
  runtimes; measure against the gate first.
- **A typed-array live tree.** The arena is already index-addressed; a struct-of-arrays layout is
  an internal refactor to take when profiles show object overhead, easier after codegen (stage 5).
  If part H's spike shows the create rows miss, this is the first variant to reconsider. It is a
  follow-up of open question 16 for gate 4, which it does not meet alone: about two thirds of
  the heap gap is the engine's compiled code and one third is slot records (*As built (part
  C3)*), so the page also has to hold less engine code (stage 5 moves the interpreter and the
  validators out of it).
- **A lean session: stateless components keep no instance** (a follow-up of open question 16).
  A component with no state, no lifecycle handler and no environment override would be expanded
  where it is placed, and its holes owned by the nearest stateful component or loop row. It
  removes the instance record, its scope and prop slots and their reader lists for each such
  component, which is where per-row build time and retained memory go (*As built (part C3)*:
  slot construction in the build, and slot records as one third of the heap gap); the size of the
  gain is not measured yet. It is for gate 3's create, replace and append rows and for gate 4. The
  holes then run in another order and with another count, so fuel and meter counts change: it is
  a change to the session's specification in both runtimes, with the goldens written again, not
  a variant under this section's rule.
  Taken up by `add-lean-live-tree`: stateless components are expanded placements, holes that give
  one scalar are value entries, and a construction a block held is held by its slot, in both
  runtimes, with the goldens written again; its design records the measurements.
- **Compiled handler bodies** (stage 5, with the generated hole bodies; a follow-up of open
  question 16). What is left of update every 10th is the interpreter running the handler's loop
  (*As built (part C3)*).
- **Resumable SSR.** It needs a serialized live tree and a hydration path in the DOM sink; with
  stage 4 or after.
- **A worker engine.** Already possible with the byte path in a worker and `DomApplier` on the main
  thread; a packaged worker host is a separate change.

No VDOM and no proxies: the engine knows which field of which node changed and says so; values are
plain immutable data.

**Findings for Rust.** Each variant that pays off is written up in `design.md` under *As built* with
its measurement, for a later Rust change; none changes Rust in this change.

### D11. The DOM sink

`DomSink` (`@nx-lang/web/session`) implements `NxSink<void>` with `takesItems` false. It renders
what `DomApplier` renders, with the same setter table, namespaces, external components and
placeholders (`dom-applier`), so that for every session the DOM after each flush is the same under
both, node by node: namespaces, attributes, form properties, and each text node and comment on its
own (RF78: serialization would hide adjacent and empty text nodes, properties and namespaces). It differs in how:

- **Templates:** on a template's first use it builds the static DOM once, with each hole's position
  as a path of child steps, and on `instance` clones it and walks the paths once.
- **Text in place:** a `LIST_SET` or `SET` that replaces a string with a string sets the text node's
  `data` instead of replacing the node.
- **Node table:** a dense array from node id to DOM node, grown by runs.
- **Events:** a factory's context gains `listen(element, type, field, args?)`, where `args(event)`
  gives the action's `DispatchArg`s by field name (an input's value, a picked id), or `null` to
  send nothing for that event (added in part C2, so that one `listen` on a table can ignore a click
  that is on no link). It records the
  element's handler field and `args` for the event type in a `WeakMap` and adds no listener to the
  element. The sink adds one listener per event type at the container, in the capture phase, so that
  events that do not bubble (`focus`, `blur`, `mouseenter`) reach it too. On an event that bubbles
  (`event.bubbles`) it walks the event's composed path from the target to the container and
  dispatches for the first element that listens for that type. On one that does not, it dispatches only when the target itself
  listens, as a listener on the element would: a wrapper listening for `focus` or `mouseenter` is
  not told when a descendant gains focus or is entered. Capture runs before the element's own
  listeners, and a factory's `stopPropagation` does not stop a delegated dispatch; the README says
  so. `DomApplier` gains the same `listen`, delegated the same way and sending through
  `encodeDispatch`, so one set of factories runs under both and the equivalence test uses it.
  `ExternalContext.dispatch` keeps working in both.
- **Mounting and flushing:**

  ```ts
  export function mountSession(program: NxPreparedProgram, start: NxSessionStart,
    container: Element, options?: MountOptions): NxMount;

  export interface NxMount {
    readonly session: NxSession<void>;
    unmount(): void;             // idempotent; also [Symbol.dispose]
  }

  export interface MountOptions {
    components?: Readonly<Record<string, ExternalFactory>>;  // as DomApplierOptions names it
    flush?: "microtask" | "sync";                  // default "microtask"
    onDispatched?(dispatched: NxSessionDispatched): void;   // effects and stale tokens
    onError?(error: unknown): void;  // default: reportError where defined, else console.error
    startSession?: typeof startSession;            // the metered entry's, for tests
  }
  ```

  With `"microtask"`, the first dispatch after a flush queues one microtask, which flushes once;
  every dispatch made before it runs shares that flush. Under the platform's microtask checkpoint
  that is once the event listener that dispatched returns. With `"sync"` each dispatch is followed
  by its flush, which the benchmark uses. A dispatch's `NxSessionDispatched`, with its effects and
  its stale tokens, goes to `onDispatched`. A dispatch or flush that throws inside a listener or the
  microtask goes to `onError`; the session goes on as a failed call leaves it, and a broken session
  (D4) waits for the host to call `reset`.

  *Teardown (RF76, the owner's answer).* `mountSession` returns an `NxMount`, the session and its
  `unmount()`, rather than the session alone: `NxSession.dispose()` (like sdk-wasm's `NxSession`)
  drops its sink without a call, so a teardown that reaches the sink has to be the mount's, and a
  separate handle keeps the session's own interface unchanged. `unmount` disposes the session,
  cancels a queued flush, disposes every factory view (`DomSink.dispose()`), empties the container
  and removes the delegated listeners; a dispatch after it sends nothing and reports nothing, and a
  second call does nothing. A start that throws (a factory that throws in the first build)
  disposes the views it made and empties the container before rethrowing.

  *Dispatch from `update` (RF79, the owner's answer).* A factory's `update` may dispatch; it must
  never recurse. `DomSink.end()` takes its dirty set before calling the views' `update`s, so a view
  is updated once per call, and `mountSession` never flushes inside a flush: under `"sync"` a
  dispatch made while a flush runs is marked, and one more flush runs when the running one
  returns (under `"microtask"` it queues the next microtask). One field change gives one `update`.
  A view freed during the loop (an `update` that unmounts, or a batch a synchronous `send`
  applies from one under `DomApplier`) is skipped, so no `update` comes after a `dispose` (RF84).
  The guard covers the calls the host makes on `mount.session` too (RF85): `DomSink.writing` is
  set from `begin` until `end` returns, and a `"sync"` dispatch made while it is set, outside the
  mount's own flush (a factory's `update` in the host's `flush`, a factory made in the host's
  `reset`), is flushed in a microtask. A microtask runs on an empty stack, so it flushes even if a
  call that threw before its `end` left `writing` set. A kept context's `listen` adds nothing once
  its node is freed, the session reset or the mount taken down (RF87).

  *A `dispose` that throws (RF81, the owner's answer).* A reset empties the sink's tables before
  any view's `dispose` runs, calls every `dispose` (each once, going on past one that throws),
  empties the container, and keeps the first error. The reset goes on and builds the new page; the
  error goes to the sink's `onError` when the reset's call ends (`DomSinkOptions.onError`, which
  `mountSession` sets to its own; `reportError` or `console.error` by default): in the sink's `end`,
  after the views' `update`s, and in `DomSink.dispose()` after the listeners are removed.
  `DomApplier` does the same, reporting to `DomApplierOptions.onError` once the reset's batch is
  applied. An `onError` that throws there does not fail the reset: what it throws goes to the
  default report (RF86).

  *Delegation limits (RF80).* Only events that reach the container are delegated: a listened
  element outside the container (a dialog appended to `document.body`) sends nothing, which the
  README says. The walk follows `event.composedPath()` up to the container, so an element inside an
  open shadow root in the container is found; a closed shadow root's element is not (the event is
  seen at its host), and an event that is not composed does not leave its shadow tree. For an event
  the user causes, the platform's microtask checkpoint runs as soon as the capture listener returns,
  so the default flush comes before the element's own listeners; for an event dispatched from
  script it comes after all of them. "Once the event listener that dispatched returns" above means
  the container's listener; the README gives both orders.
- **Imports.** The `session` entry imports the guarded `startSession` from
  `@nx-lang/ir-runtime/session` at run time, so `@nx-lang/ir-runtime` is a peer dependency that
  entry requires. It is marked optional in `peerDependenciesMeta`, because the root entry, which
  stays dependent on `@nx-lang/value-stream` only, does not need it.

### D12. Benchmark harness and gate

**Where.** `packages/web/bench/jfb/`, run by `scripts/bench-jfb.mjs` (extending `bench-rows.mjs`)
as `pnpm --filter @nx-lang/web bench:jfb`.

**The apps.**

- **React 19 and Solid** are js-framework-benchmark's keyed `react-hooks` and `solid`
  implementations at a pinned commit. Their *built output* (`dist/`), built at that commit by the
  upstream toolchain (Solid's JSX needs `babel-preset-solid`, which esbuild does not replace), is
  vendored with their licenses, the pinned versions and `vendor.mjs`, which rebuilds it.
- **NX** is `app.nx`, bundled with esbuild in production mode with the runtime it uses. Its `Page`
  holds `rows: RowData[]` (keyed by `id`) and `selected: int` as state. Every `tr`, `td` and `a`
  of a row is an NX intrinsic element and the label is a text child of the intrinsic `a`. Each
  `tr` was to carry its row's id as `data-id`, but NX's parser does not yet take a hyphenated
  attribute name (`specs/future.md`), so `DataTable` reads the id from the row's first cell and the
  remove glyph has no `aria-hidden` (*As built*). A factory receives its node's fields as `HostField`
  values and an external component has no content setter (`packages/web/src/dom.ts:36-46`,
  `347-353`), so a label placed in a factory's content would be a field of that node and its
  change a call of the factory's `update`; with the label in an intrinsic `a`, a label update is a
  string `SET` in a text position and takes the sink's text path, and "update every 10th" makes no
  factory call. NX intrinsic elements take no handlers (`dom-applier`), so two external
  components carry the events:
  - `DataTable`, one instance, whose factory creates the `<table>` and holds its content, the
    intrinsic `<tbody>` whose `tr`s NX's own list ops place (open question 14), and calls
    `listen(table, "click", "onRowClicked", args)`, where `args(event)` reads the row's id from the
    first cell of the target's nearest `tr` and whether the target is the remove link, for one
    `RowClicked` action, and gives `null` (no dispatch) for a click on no link. No row operation
    changes a `DataTable` field, so no factory's `update` runs for any row of the benchmark. (Part
    H's app had a `Rows` factory that made the `tbody` and placed its rows with a hand-written
    `reconcile`; part C2 replaced it as question 14's answer says.)
  - `Command`, one per button of the top bar (`#run`, `#runlots`, `#add`, `#update`, `#clear`,
    `#swaprows`), whose factory creates the `<button>` with a label that never changes and listens
    for its click.

  ```nx
  external component <DataTable content body?:object+ emits { RowClicked { id:int remove:boolean } } />

  <DataTable onRowClicked={clicked}>
    <tbody>
      {for row in rows key row.id {
        <tr class={if row.id == selected { "danger" } else { "" }}>
          <td class="col-md-1">{row.id}</td>
          <td class="col-md-4"><a class="lbl">{row.label}</a></td>
          <td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove" /></a></td>
          <td class="col-md-6"></td>
        </tr>
      }}
    </tbody>
  </DataTable>
  ```

  The markup is a sketch of the shape (`clicked` stands for the page's handler); the `lbl` and
  `remove` classes, which upstream's rows do not
  have, let the click handler tell the two links apart. The `rows` corpus program has the same row
  markup. The report states
  which DOM the factories built (the `table` and the top-bar buttons) and which NX built (the
  `tbody` and every row).
- **Row data.** As the upstream apps do, the host builds row data in JavaScript with
  js-framework-benchmark's label generator and passes it in the action of the create, replace and
  append buttons. Row rendering, keys and every update (update every 10th, select, swap, remove,
  clear) go through NX handlers and the session.
- **Select** runs one `row.id == selected` hole per row, where Solid's app uses a selector. This
  is accepted and reported; a selector-like variant is a later change.
- **Keyed check.** Before timing, the harness runs js-framework-benchmark's keyed checks on every
  app (replace makes new row nodes, swap moves two, remove removes one) and refuses to report an
  app that fails them.

**Columns.** React 19; Solid; NX on `sdk-wasm` with `DomApplier`; NX on the TypeScript session's
byte path with `DomApplier`; NX on `DomSink`. The two `DomApplier` columns stay in every report,
so what `DomSink` saves over the byte path is always known.

**Rows.** Create 1k; replace all 1k; update every 10th of 1k; select a row; swap rows 2 and 999;
remove a row; create 10k; append 1k to 1k; clear 1k.

**Protocol.** Headless Chromium through `playwright-core`, with js-framework-benchmark's CPU
slowdown factor and warm-up iterations for each row. Each measured iteration is a fresh page; its
time is read from a Chrome trace, from the click event's start to the end of the following paint,
as that benchmark does. A *full run* measures 15 iterations of each row (5 for create 10k) for
each app and takes each row's median. A *gate run* is five full runs on one machine; a row's value
is the median of its five medians. Memory is the JS heap after a forced collection: after creating
1k rows, force a collection through the DevTools protocol (`HeapProfiler.collectGarbage`) and read
`JSHeapUsedSize` from `Performance.getMetrics`; its value is the median of the runs' medians. This
is not js-framework-benchmark's measure at the pinned commit, which runs `window.gc()`, waits
40 ms and reads `performance.measureUserAgentSpecificMemory()` (its `Performance.getMetrics` lines
are commented out), so the values are not comparable with published results; the JS heap also
leaves out DOM memory and, for `sdk-wasm`, the WebAssembly memory, which is reported beside it.
The harness records upstream's measure too, from a cross-origin isolated page, as a second
figure. The result records the machine, the browser version, the commit and whether the tree
differed from it.

**Gate (judged by the owner, not by a spec):**

1. NX on `DomSink`: geometric mean over the nine rows of the ratio to Solid at most 1.35;
2. the same against React 19 at most 1.0;
3. no row above 1.10 times React 19's value;
4. memory after 1k rows at most React 19's.

**Reported target (not gating):** geometric mean against Solid at most 1.15; each row's ratio, the
bundle sizes (minified and gzipped) of the apps, and startup time.

**A miss.** If a gate result misses, the change stays open until the work meets it or the owner
accepts the miss in writing in this design's *As built*, naming the result, the number and why.
The same rule holds for D13's gate column. Part H (D15) is a checkpoint: if its spike puts the
create rows above 1.10 times React 19, the owner decides before part B1 whether to change the gate
or the plan.

**CI.** A `dom-performance` job installs Chromium, runs one full run, writes the table to the job
summary and never fails the workflow (a shared runner is too noisy to hold a threshold, as
`session-performance` says). The gate run is made on a quiet machine the owner names (open
question 5); its JSON is committed as `packages/web/bench/jfb/results/<date>.json` and quoted in
the PR.

*As built (part H).* The harness is `packages/web/bench/jfb/` and `scripts/bench-jfb.mjs`
(`bench:jfb`, options `--runs`, `--gate`, `--iterations`, `--apps`, `--rows`, `--check`). React 19
(`react-hooks`: react and react-dom 19.2.0) and Solid (`solid-js` 1.9.3) are vendored as built at
js-framework-benchmark `c821254606`. `app.nx` has D12's shape: `Rows` declares a `content` field
for its rows and its `update` reorders the tbody's children (`reconcile`, longest increasing
run); `Command` makes each top-bar button. Its test (`bench/jfb/app.test.mjs`, under jsdom on
`sdk-wasm`) counts factory `update` calls: update every 10th and select call none, and create,
swap, remove and clear call `Rows`' once.

The tbody's keyed child list is placed by benchmark code, not by `DomApplier`. The rows are the
content of the external `Rows`, so `DomApplier` hands its factory the `tr` nodes NX built and
`Rows.update` places them with the hand-written `reconcile` of `bench/jfb/nx/factories.js`: a
head and tail scan, a longest-increasing-run move, and two fast paths (`textContent = ""` for a
clear, one fragment for a create or a whole replace). For create, replace, append, swap, remove
and clear, the insert, move, remove and clear of the tbody's children are that code's;
`DomApplier`'s own list ops for an intrinsic parent never run for the table. Update every 10th and
select change no `Rows` field. The report says so under its table. Whether the gate run may keep
this is open question 14; part C2's `DomSink` column inherits it until that is answered.

The two TypeScript columns time the create rows only, since stage 1 has no flush: `$session.start` gains a mode (internal, the spike's seam) that runs the
first build and stops at the op log (`"ops"`), writes the batch (`"batch"`), or replays the op log
to a sink, here `DomSinkSpike` (`bench/jfb/nx/dom-sink-spike.js`: `ROOT`, `CREATE` and `INSTANCE`,
each template built once and cloned, holes reached by paths). Its DOM for 1,000 rows equals
`DomApplier`'s. These two columns do less than a create through a session: the host passes
finished `RowData` records as `Main`'s `rows` (`labels.js`'s `buildRows`), so `make(first, labels)`,
which the session column runs in NX, is not in their time; they keep no session state and rebuild
the top bar on each click. Their keyed check ("create only") checks that a create makes every row
anew, which any page that renders again passes. NX's parser does not yet take a hyphenated
attribute name on an element (`<span aria-hidden="true" />` is "Invalid element syntax";
`specs/future.md` tracks it), so the `tr` carries no `data-id` (`Rows` reads the id from the row's
first cell) and the remove link's glyph `span` has no `aria-hidden`. The keyed check requires
upstream's `aria-hidden` of React and Solid and names NX's exception in the report.

After the review of part H the harness changed in ways the committed run predates: a failed
iteration (no single click in the trace, no commit, a check that does not hold) is retried up to
three times and then dropped, and every failed attempt is listed in the JSON and the report, which
are written whatever happens; the trace stops 100 ms after the row's check, as upstream's does
(it was 40 ms); an iteration whose last frame, timer, layout or function call has no commit after
it is timed to the last commit after the click, as upstream does, and each cell counts those
fallbacks; the JSON records whether the tree differed from the commit, and a default result file
of a day that has one gets a suffix. In a one-iteration check of those changes, React's replace,
select, remove and clear fell back in every iteration (a `FunctionCall` after the only commit),
so React's values on those rows are timed to that commit; the committed run could not show it.

The run (`results/2026-12-10.json`, made before those changes): one full run of 15 iterations (5 for create 10k) and 5 memory
samples, at commit `2bc974d5`, in headless Chromium 158.0.8127.88 in a shared cloud container (4
cores of an Intel Xeon at 2.10 GHz, 16 GB, Linux 6.18, Node 22.23). The container is noisy: each
cell is the median, in milliseconds, with the range of its iterations; a short pass the same day
(`results/2026-12-10-first-pass.json`, 3 iterations) put React's create 1k at 69.1 and the spike's
at 81.9 (1.18x). It is not D12's gate run, which waits for the owner's quiet machine.

| Row | React 19 | Solid | NX sdk-wasm + DomApplier | NX TS byte path + DomApplier | NX TS DomSink spike |
| --- | --- | --- | --- | --- | --- |
| create 1k | 67.0 (56.4-116.6) | 58.8 (49.6-67.0) | 80.3 (67.1-93.5) | 96.8 (82.6-115.9) | 83.7 (75.5-91.4) |
| replace all 1k | 81.8 (67.8-95.5) | 65.7 (53.5-70.4) | 98.3 (86.9-109.1) | | |
| update every 10th (4x) | 53.2 (37.7-69.2) | 44.1 (38.3-50.7) | 70.7 (60.6-81.6) | | |
| select a row (4x) | 14.8 (11.9-20.4) | 10.4 (8.6-19.6) | 31.3 (26.2-48.5) | | |
| swap rows (4x) | 262.1 (215.0-295.7) | 45.7 (33.2-56.5) | 68.7 (54.8-77.7) | | |
| remove a row (2x) | 33.2 (28.6-41.2) | 32.7 (24.7-52.3) | 41.9 (34.9-50.6) | | |
| create 10k | 778.8 (749.2-847.7) | 618.2 (550.2-635.5) | 774.0 (765.5-868.7) | 767.4 (724.0-840.8) | 797.9 (704.7-807.0) |
| append 1k to 1k | 74.2 (63.5-81.2) | 68.6 (60.0-114.1) | 89.3 (79.1-97.1) | | |
| clear 1k (4x) | 41.5 (24.5-51.4) | 28.8 (22.6-30.4) | 57.2 (46.6-79.4) | | |
| memory after 1k, JS heap (MB) | 4.68 | 3.04 | 3.82 + 20.7 wasm | 4.76 | 4.20 |
| startup to first button | 43.6 | 24.7 | 203.4 | 47.4 | 51.5 |
| bundle, minified / gzip (KB) | 194.6 / 61.2 | 11.6 / 4.8 | 69.1 / 20.5 + 6,593 / 2,237 wasm | 274.0 / 89.5 | 264.6 / 86.9 |

Ratios to React 19 / to Solid, from this one run and rough: the review's pass of the same kind
moved single rows by up to about 0.6, so read the first decimal only, and the ranges below are
those the passes span where they differ. sdk-wasm with `DomApplier`: create 1k 1.0 to 1.2 / 1.4
(the first pass put it under React's, 66.5 to 69.1), replace 1.2 / 1.5, update every 10th 1.3 to
1.5 / 1.6, select 1.5 to 2.1 / 3.0, swap 0.3 to 0.4 / 1.5, remove 1.3 / 1.3, create 10k 1.0 / 1.3,
append 1.2 / 1.3, clear 1.4 to 1.5 / 2.0; geometric means about 1.1 / 1.6 (React's swap, which
moves 998 rows, pulls the first down). The TypeScript byte path about 1.4 / 1.7 on create 1k and
1.0 / 1.2 on create 10k; the spike 1.2 to 1.3 / 1.4 and 1.0 / 1.3. Memory is the JS heap after a
forced collection (`JSHeapUsedSize`), not upstream's `measureUserAgentSpecificMemory()` (D12); it
leaves out DOM memory, and the sdk-wasm column's leaves out its 20.7 MB of WebAssembly memory.
Memory of the two TypeScript columns is a first build's, with no session state kept. The harness
now records upstream's measure as well; the one-iteration check read 4.9 (React), 3.3 (Solid), 4.1
(sdk-wasm), 5.3 (byte path) and 4.6 MB (spike), and Chromium 158's figure for the sdk-wasm page
does not count its WebAssembly memory either. The sdk-wasm bundle's module is the SDK's whole
compiler and runtime.

Script time in the trace's create 1k: React 15.5, Solid 7.3, sdk-wasm 25.4, byte path 41.5,
spike 27.8. Timed in the page into a detached container (40 runs, medians): the first build of
`app.nx`'s `Main` with 1,000 host rows takes 6.7 ms, the build and batch 6.3, those with
`DomApplier` 15.7, and the build with the spike 12.8; at 10,000 rows 85.5, 89.4, 165.6 and 164.3.
The sink saves `DomApplier`'s decoding and node table (about 3 ms of 16 at 1k; writing the batch
costs nothing measurable) but not the DOM work, which is about half of the script, and at 10k
the two are equal within the noise.

D13's engine-only target: the first build of the `rows` corpus program's `Page` with 1,000 rows
takes 19.2 ms (14.0 to 51.2), 19.3 with the batch, against half React's create-1k script, 7.75 ms.
It misses by 2.5x. That program builds its rows in NX and renders each through the authored
`RowView` with a `Command` per label; `app.nx`'s build of the same rows from the host, with
intrinsic cells, takes 6.7 ms and meets it.

*Owner decision (2026-12-10):* D13's engine-only target is measured on `app.nx`'s build with host
row data, the program the gate runs. The `rows` page stays a tracked figure that part C1 should
bring down, not a pass or fail target.

**The checkpoint (D12, D15).** The spike puts create 1k at about 1.2x React 19 in every pass (1.25
here, 1.18 in the short pass, 1.17 in the review's), above gate 3's 1.10; create 10k is at about
1.0x. By D12, the owner decides before part B1
whether to change the gate or the plan. What the numbers say: the per-row gap is in script, not
layout (the spike's script is 27.8 ms to React's 15.5 in a 67 ms row), and of it the engine's build
is about 7 ms and the DOM work of the sink about 6; the byte path's batch and its decoding, which
`DomSink` removes, are worth about 3 ms at 1k. To reach 1.10x on create 1k (about 74 ms here) the
script needs to drop by about 10 ms: the sink's DOM work (the spike is a first cut of D11's
template clone and path walk) and C1's engine work, not the sink alone.
The remaining seven rows cannot be judged until C2: the sdk-wasm column, the same tree with a flush
through WebAssembly, is at about 1.2 to 2 on them, select the worst. Memory, as the JS heap, meets
gate 4 (4.20 MB to React's 4.68), though for a first build only, and of a page that had disposed
its session: with the session of the build kept alive, as a page keeps it, the JS heap is 6.05 MB,
1.29x React's, and gate 4 is not met (*As built (part C1)*, *Where the create-1k time goes*; RF75).

*Owner decision at the checkpoint (2026-12-10):* proceed to part B1 and keep the gate as written.
Part C1 is the part meant to cut the engine's script time; if part C2's gate run still misses, the
miss goes in *As built* for the owner to accept or not, as D12 says.

### D13. `renderOnce` through a value sink, and the engine targets

`renderOnce` runs the build and the commit of D4 (numbering and the encoder's checks, so it fails
where the encoder fails, with the same code) and replays to a value sink that builds the canonical
host value directly, so the guarded build no longer encodes a batch, applies it to a mirror and
reads it back. Its value is the same: a test compares it with the stage-1 path (byte path, mirror,
conversion) for every render-once record, every script start, and numbers at `int` positions that
are written as floats (`1.5`, `1e20`, the values of stage 1 RF27 and RF34). It is not bound by
`maxBatchCells`, in either runtime: nothing receives a batch. The metered build still writes the
batch, without the check, so its report's flush entry holds the ops and cells the records hold. The
render-once runner checks the metered build against the records' tagged values and the guarded
build's value and fuel against the same records converted to the host form.

Targets, measured with the runtime's harness (`runtime/typescript/bench`) and reported in the PR,
except the first build and commit of `rows`' `Page`, which part H times in the page with
`bench-jfb.mjs`'s probe (`bench/jfb/nx/probe.js`, the browser's clock in 0.1 ms steps) to set it
beside React's script time in the same browser. A gate miss follows D12's rule.

| Workload | Stage 1 | Gate | Target |
| --- | --- | --- | --- |
| `renderOnce` / `evaluateFunction`, `large-catalog` | 1.25 to 1.4x | at most 1.3x | 1.1x |
| `renderOnce` / `evaluateFunction`, `question-flow` | 2.7x | at most 2.0x | 1.5x |
| `renderOnce` / `evaluateFunction`, `components` | 5.7 to 6.1x | at most 4x | 3x |
| First build and commit, `rows` `Page`, 1,000 rows | about 12 ms | reported | half React's create-1k script (H) |
| A flush selecting a row of 1,000 (`rows`), byte path | none | reported | under 0.15 ms |
| A flush with no marked computation | none | reported | under 5 µs |

### D14. Conformance and stress

`runtime/typescript/test/session-scripts.test.mjs`, on the metered entry: for every script, every
step up to its first step of a kind not yet implemented (`reload` at the end of this change;
`realizeItem`, `reset` and `undoFlush` too in earlier parts, D15), compares each batch's bytes with
the `.nxcs` file (an undone batch too), the mirror value, realized items and their values, item
failures, effects, stale tokens, a failure's code and discarded inputs, an undo's discarded
inputs, live nodes, live items, fuel and the meter report with `expected.json`. It names the
script, the step
and the first differing byte, path or site. A list in the runner names each script it cuts and
where. Its expected-differences list starts empty. After each failed step it checks the
session's `$session.dump` against the state D5 gives for that kind of call: for a failed flush or
reset, the dump kept after the last successful start, flush, reset or undo with the current
inbound sequence; for a taken dispatch whose handler failed, the dump before the step with the
inbound sequence one higher; for any other failed step, the dump before it.

**Same event.** Scripts record which limit fired, not where, so two more checks pin it:

- *Peak pairs.* For a flush that replaces content (and so builds before it drops), the Rust runner
  measures the call's peak live nodes and writes two scripts: one with `maxLiveNodes` at the peak,
  which succeeds, and one at the peak minus one, which fails. The same pair for `maxLiveItems`.
- *Differential probe.* For a few programs (`rows`, `session-updates`, a realized-items program),
  a Rust test sweeps `maxFuel`, `maxLiveNodes` and `maxLiveItems` across the values where a call's
  outcome changes and writes each value's outcome (success, or the limit that fired) to
  `specs/value-stream/runtime/probes/<program>.json`; the TypeScript runner replays the sweep and
  compares every outcome.

*As built (part A).* The peak pairs are `session-updates/main.nx--Toggle.peak-live-nodes.json`
and `.below-peak-live-nodes.json`, and the same for `live-items`: the runner (`peak_scripts` in
`tests/session_scripts.rs`) starts `Toggle` and flips its branch, finds the least limit under
which every call succeeds (7 nodes, 12 items; the flush ends at 5 nodes), checks that the peak
less one fails at the flush and not at the start, and writes both scripts. The probes sweep one
script each: `rows/main.nx--Page.json`, `session-updates/main.nx--Listing.json` and
`realized-items/main.nx--Things.json` (a script whose later steps name handlers and elements
that a failed flush can take away, as `Roster`'s do, cannot be swept, so `Things` stands for the
realized items). Each limit is swept from `0` up to the least value under which every call gives
what it gives under the defaults, and the file lists each value where an outcome changes with
every call's outcome. TypeScript's render-once runner replays the start of each at every listed
value and at the value below it, 9 sweeps; the steps wait for part B1. The start is the call that
needs the most fuel in all three scripts, so the fuel sweeps change only the start; fuel per
flush is pinned by the scripts' recorded fuel.

*Crossed sweeps (review RF32).* A sweep of one limit with the others at their defaults cannot see
which of two tight limits fires first, so a count moved past a charge (a row counted after its
iteration) passed every test. Each probe also holds `crossed` sweeps, written by the same test:
`maxFuel` under each value of `maxLiveNodes`, and of `maxLiveItems`, under which the start fails,
and under both at one below the least the start passes; and `maxLiveItems` under each value of
`maxLiveNodes` below the least under which every call gives what it gives under the defaults. The
three probes hold 208 of them; TypeScript replays each start as it replays the single sweeps.
Moving the row's count after its iteration charge, or a new leaf's count after its items are
placed, in Rust fails `the_limit_probes_are_recorded`; the first in TypeScript fails the replay.
The scripts record `liveItems` beside `liveNodes` (review RF33), and the render-once runner
compares it at each start.

**Differential stress.** `crates/nx-ir-runtime/tests/session_stress.rs` gains
`NX_SESSION_STRESS_EMIT=<dir>`, which writes each run's steps as a session script with its `.nxcs`
and expected file, leaving out reloads when `NX_SESSION_STRESS_NO_RELOAD` is set. A Node runner
replays them through TypeScript. CI runs four seeds per root in the `rust` job, then the runner;
the nightly `thorough.yml` run emits its 500 seeds and replays them through TypeScript too.

**DOM equivalence.** `packages/web/test/session.test.ts`, under jsdom, runs every script that
holds no `realizeItem`, `undoFlush` or `reload` step on a `DomSink` and, beside it, applies the
byte path's batches to a `DomApplier`, with one set of factories, and compares the containers'
DOM, node by node, after every flush and reset.

### D15. Seven pull requests, measured early

- **A. The memory guard.** Both runtimes, `maxLiveItems`, lazy ranges, the goldens, the peak
  pairs and the probes, with their documents. Green when both runners pass the goldens and probes.
- **H. The harness, and an early measurement.** D12's harness with React 19, Solid, NX on
  `sdk-wasm` with `DomApplier`, and NX's stage-1 first build on the byte path with `DomApplier`
  for the create rows; a spike of a minimal sink seam and a `DomSink` prototype for the create
  rows; the engine-only first-build target of D13; the result in *As built*. Green when the
  harness reports; the owner then has D12's checkpoint.
- **B1. The session's core.** The sink seam and commit (D4), the session shell, the reactive core,
  blocks, the environment, components, handlers, dispatch, `dispatchActions`, rollback (D5) and
  `$session`. The runner cuts each script at its first `realizeItem`, `reset`, `undoFlush` or
  `reload`. Green when every script passes up to its cut.
- **B2. Realized items.** Green when the runner no longer cuts at `realizeItem`.
- **B3. Reset, undo and stress.** `reset`, `undoFlush`, the stress emitter and replay, the nightly
  replay. Green when every script passes up to its first `reload` and the stress run agrees.
- **C1. Engine speed.** Static reads, reference-first equality, the value sink, D13's
  measurements. Green when conformance and stress are unchanged; D13 is reported.
- **C2. The DOM sink.** `DomSink`, `listen` in both appliers, `mountSession`, DOM equivalence, the
  gate run. Green on DOM equivalence, with the gate run recorded.

Each part carries the documentation of what it changes (AGENTS.md). The change is archived when
every part has landed and the gate of D12 and D13 is met or its misses are accepted as D12 says.

### As built (part B1)

Part B1 is `runtime/typescript/src/session/`: `session.ts` (`startSession` and the session shell),
`live.ts` (the tree by id in pages of 256, the write barrier, cells, records and the kept store),
`journal.ts` (Rust's `Journaled`), `kept.ts` (the store of Rust's `kept.rs`), `commit.ts` and
`sink.ts` (D4), `flush.ts` (Rust's `flush.rs`), `dispatch.ts`, `identity.ts` (Rust's
`identity.rs`), `probe.ts`, and the update halves of `engine.ts` and `place.ts`. `encode.ts` became
`commit.ts`, and part H's seam (`$session.start`, `first-build.ts`) is gone: the benchmark pages
start a session, and the `DomSink` spike is an `NxSink` (checked against `DomApplier` under jsdom
for 0, 1, 10 and 1,000 rows).

**Conformance.** `test/session-scripts.test.mjs` runs all 102 scripts of
`specs/value-stream/runtime/` up to the cut, 1,836 steps over three runs (the metered bundle, the
guarded bundle, and with dispatches sent through `dispatchActions`): every batch byte for byte,
the mirror's value, the fuel, the live nodes and items, the meter report, the effects and stale
tokens of every dispatch, every failure and its discarded inputs, and the session's dump after
every failed step. It also replays every sweep of the limit probes through the steps (217 sweeps,
739 runs). `reset` is implemented and its steps run; a script is cut at its first `realizeItem`,
`releaseItem`, `undoFlush` or `reload` step, which is every script of `realized-items` (13) and of
`hot-reload` (21). The other 68 scripts run whole. No Rust bug was found through parity, so task
8.6 changed nothing.

**Kept results (D3, task 6.4).** `session/kept.ts` is the store of Rust's `kept.rs`: variants by
id with the revision each last changed at and was last found valid at, the variants of each
result in the order they were kept, the reverse indexes (who holds an edge to a variant, who read
a root value), `changeRoots`, `link`, `unlink` and the sweep of variants nothing holds an edge to.
The engine holds what evaluates: `validate`, `edge_holds` and `keep` with its cutoff
(`Engine.#validate`, `#edgeHolds`, `#keep`), and `environment.ts` tracks edges as `reuse.rs` does
(a track's kind, the variants a read used, the inputs of a call's own layers, an override read's
lookup). A record of a computation or of a variant holds an edge to the variant it used, not that
variant's inputs. The store is part of the live tree: a call writes a copy, made whole at its
first write, and a call that fails drops it with its tree.

Three scripts over `environment-reuse`, recorded by the Rust runner, pin it. The program gained
one root for them, `toned`, a `span` with a hole for each of two kept defaults.
`main.nx--toned` sets `colorMode` to the value its default gives: `color`'s kept default read it,
so it is stale, is evaluated again to the same value and keeps the revision it last changed at,
and the flush spends one derived run and no hole run in both runtimes. Before the port this
runtime ran the hole as well, and the script failed at that step. Its later steps change the
value (one hole runs), change a root value neither default read (nothing runs), and clear the
roots. `main.nx--defaultTwice` does the same under a root that is a value, and
`main.nx--branchNotTaken` changes a root value a kept default read on no branch, then one it read,
and reads the default under a provide of the root's own; before the port each differed from Rust
in a later step (the fuel, the meter's sites). Three tests in `test/session-api.test.mjs` read the
store through `$session.dump`: the ported `rollback.rs` test below, the cutoff with a failed flush
that leaves the store as the last flush left it, and the sweep.

**Identity paths (task 7.1).** `session/identity.ts` is Rust's `identity.rs`: the identity path of
a slot (`pathOf`, with the scope that made a fragment and the item being placed), the state of
every instance by its path (`states`, `statesWritten`), and the reload paths (`reloadStates`,
`Ordinals`, `enclosingInstance`, `writtenReloadPath`), with `signature`, the text a path tells
data apart by. The engine numbers an instance among those its item placed, as Rust's `number`
does (`Engine.placing`, a slot's `ordinal`). Nothing in part B1 reads a path: a reload does, in
stage 3, through the engine's `seeded` hook. They are tested against Rust: the Rust runner writes
`specs/value-stream/identity/<program>.json`, the identity paths and reload paths of every
instance with its state after each script's start and after each step that changed them, from
`Session::states` and `Session::reload_instances`, which Rust's own tests compare a session with
its rebuild model and a reload's report by. `test/session-scripts.test.mjs` compares
`$session.identity` with the entry in force after the start and after every step it runs (1,428
comparisons), and checks each instance's reload path against `enclosingInstance`. Two things
differ from Rust's texts. This runtime holds an `int` and a `float` as one kind of number, so a
float that holds an integer is written as the integer is, where Rust writes its bits; no step
the runner runs holds one in a key or in state. A string's escapes follow Rust's `{:?}` for quotes, backslashes
and control characters, and not its table of other unprintable characters. A handler value gained
its node's index (`ActionHandlerValue.node`), which a path writes a handler by.

**What differs from the decisions above.**

- **A handler keeps no result (as Rust).** A dispatch and `setArguments` run with no kept store,
  as Rust's do (`keeping` in `mod.rs`): a handler takes no kept variant and keeps none.
- **A slot copy copies the slot's cells (D5).** The barrier copies a page (256 references) and
  then the slot; the slot copy also copies the cells the slot holds, with their reader sets, and
  the slot's watcher set, rather than replacing each array at its write. It is what Rust's
  `Arc::make_mut` of a slot does, and it is one copy per slot per call. `mod.rs`'s one-tap test
  holds here with Rust's numbers: a dispatch copies one page and a flush one, in a tree of 2,000
  counters.
- **The barrier is enforced by types, and tested as a lint (task 5.2).** The views a module reads
  the tree through are readonly, so a write that skips `writable(id)` does not compile; the test
  scans the session's source for what would defeat that (a cast to a writable slot, a mapped type
  that takes `readonly` off, a suppressed error, an `any`). The parts a fork shares whole are
  under the same rule (RF58): `Live.kept` is a `KeptView`, with no member that writes, and the
  store to write is `keptMut()`'s; the node id runs leave `live.ts` through `writableRuns` alone.
  `type-tests/session-barrier.ts` holds the writes that must not compile, and the lint bars a
  cast to `KeptStore` or `NodeRuns` and a store write on `.kept`.
- **Reads are recorded by the evaluator, not by `bodies.ts` (D3, task 6.2).** A computation's
  frame is built from the cells of its scope, and the evaluator notes each slot, state, capture and
  environment read of the running computation's frame (`Evaluation.renderFrame`, `renderRead`,
  the environment's tracks); `Engine.run` turns the notes into the record. `HoleBodies` gained no
  read hook: every body, the IR walker's included, reads through the frame.
- **The op log is a new array for each call (D4, task 4.2).** The sink is given the op log's own
  objects, with no copy and no allocation per op in replay; the array itself is not reused from
  one call to the next.
- **Cells carry no revision (D3, task 6.1).** A cell is a value and its readers, as Rust's is; the
  session's one revision counter is the kept store's, advanced by `setEnvironment`, and the
  changed-at and verified-at revisions are those of kept variants and of records. Marks, not
  revisions, say what a flush runs.
- **A check in the middle of an evaluation (task 6.4).** Rust validates a kept variant met in the
  middle of an evaluation in a forked machine that stands at the place. This runtime sets aside
  what is under way for the length of the check (the call's own layers, the evaluations and tracks
  under way, the provides around them and the call's own reuse) and puts it back, which gives the
  check the same state. The store keeps no revision for the host's own `$env` entries (`entered`
  in Rust): `setEnvironment` here takes root values only.
- **A fault that is no diagnostic leaves the session untouched.** An error thrown through a call
  that is not an `NxIrRuntimeError` (a planted fault, an engine bug) undoes the call's table writes
  and leaves `now`, the inputs and the inbound sequence as they were, a failed flush or reset
  included, as a panic of the Rust session does. Only a diagnostic makes a flush go back to
  `flushed`.
- **The schema is a call's, as Rust's `Caches` are (RF52).** A call notes the schema and the
  derivations in force when it starts (`Engine.noteCaches`); one that extends the schema with an
  element type or a field (an intrinsic the templates did not name), or derives a template outside
  the HTML namespace, works on a copy, and a call that fails, by a diagnostic or not, a flush
  whose batch was refused included, puts the noted ones back (`restoreCaches`). So a type entry a
  later batch writes holds no field of a call that failed. A copy of a session (`$session.clone`)
  has an engine of its own, and `$session.dump` writes the schema's extensions and the
  derivations under `caches`, so the scripts' dump checks see a difference there.
- **A sink's sequence is the byte path's (RF53).** On the byte path a flush whose only content is
  string frees writes a batch and takes a sequence number. For the spec's rule that the sequence
  is the same for every sink, a session with a sink keeps the string table and its counts too,
  against D4's first plan: the engine holds and releases strings on every path, and the sink's
  commit numbers, pins and frees them in the byte path's order with nothing allocated
  (`Walk.number`), so `Committed.says` is what the byte path's batch would be and the session
  advances the sequence by it. Such a call tells the sink nothing, so the sequences a sink is
  given may skip a number. `session-api` compares the frame's sequence, the sequence the next
  output takes and the string table on both paths after every output of every script, and pins a
  frees-only commit, which no script reaches.
- **`SinkFrame.token` is per call.** It maps the handles of the handlers the call sent. A sink
  reads a handler value's token while it is given the op that carries it.
- **A sink's failure.** The diagnostic's `note` is the sink's message, as the spec says, and its
  `message` says the output is part-applied.
- **`$session` in the guarded bundle.** `$session.render`, `bodies` and `metered` stay there, as
  in stage 1; `dump`, `clone`, `setLimits`, `probe`, `liveItems`, `identity` and `takeMeterReport`
  are in the metered bundle alone, and the guarded bundle holds none of their code (RF54): each
  class that a dump or a copy reads (`Session`, `Live`, `KeptStore`, `Journaled`, `NodeRuns`,
  `Engine`) gives it through a static `internals` literal that is `undefined` unless `metered`,
  the dump writer is a free function only that literal calls, and a copy is made from a
  module-private token the constructor looks for under `metered`. `startSession` takes a prepared
  program or module, as `sdk-wasm`'s does, and refuses anything else, a session included, with
  `nx-ir-options` in both builds. `test/session-bundles.test.mjs` looks for the dump's and the
  copy's marks in both bundles, and `test/session-api.test.mjs` for the refusal.
- **`dispose` drops every reference (RF55).** The trees, the tables, the engine, the program, the
  sink, the pending inputs and the first batch are let go of, and every other member, the
  `$session` readers included, is refused with `nx-session-disposed`. `session-api` holds what a
  session was given by weak references and collects.
- **The type test** is `type-tests/session-assignable.ts`, compiled by `tsconfig.types.json` in
  the `test` script against `bindings/wasm/src`, the source of `sdk-wasm`'s declarations, so it
  needs no build of that package.

**The audit of the `nx-api` session tests (task 8.3).**
[session-test-audit.md](session-test-audit.md) maps each of the 78 tests to what holds this
runtime to it. The corpus program `session-audit` holds the programs no other corpus program
held, as 44 render-once records and 25 session scripts the Rust runner recorded, and
`test/session-audit.test.mjs` ports by hand the 13 that no corpus program can hold, the
comparison of the session with ordinary evaluation over every shape of markup among them. 75 are
covered, one of them in part (the programs drawn at random, which are held to Rust's rebuild
model), and three do not apply: the 64-bit wrap, the stack budget, and the overrides a host
enters. The audit found two differences in this runtime, both fixed. `diff` over records that
hold deferred markup did not end: equality now compares a fragment an `envContent` node yielded
as the formula it stands for, as Rust's `values_equal` does, and compares two formulas by
computation with or without an operation budget. And a flush wrote a node again when a
computation gave an equal handler that was another object: `sameWritten` now compares two
handlers by node and capture, as Rust's `same_written` does.

**What part B1 leaves for later parts.**

- **`realizeItem`, `releaseItem`, `itemFailures`, `undoFlush`.** The members exist; the first two
  fail with `nx-session-item`, `undoFlush` with `nx-session-undo`, and `itemFailures` is empty,
  until parts B2 and B3. `keepUndo` is read and refused with a sink; the journal keeps the flush
  segments undo needs (`journal.ts`), and the session keeps no undo slot yet.

**Rust's session tests (task 8.2).** Ported to `test/session-api.test.mjs`, each under the Rust
test's name:

| Rust test | In TypeScript |
| --- | --- |
| `mod.rs` `a_handler_in_placed_markup_captures_the_overrides_where_it_was_written`, `a_handler_keeps_the_override_it_was_written_under_when_another_body_places_it` | ported, through the dump's handler table |
| `mod.rs` `a_flush_with_no_input_runs_nothing`, `a_call_that_panics_leaves_the_session_as_it_was`, `a_failed_flush_or_reset_reports_nothing`, `the_session_guards_default_as_the_capability_states` | ported |
| `mod.rs` `a_one_hole_dispatch_and_flush_copy_no_table` | ported for the page and slot copies (one page each); its `keep_undo` half waits for part B3, and its cache-entry and string-visit counts measure Rust's maps |
| `mod.rs` `fuel_is_charged_before_the_work_and_names_max_fuel`, `the_evaluator_reports_calls_and_iterations_to_the_engines_meter`, `a_build_stops_at_the_node_that_passes_the_limit`, `a_loop_that_makes_no_node_stops_at_the_item_limit`, `the_live_items_are_rows_and_leaf_items` | stage 1's: `test/session.test.mjs`, the render-once records of `evaluation-cost`, and the limit probes |
| `mod.rs` `a_flush_hashes_no_name_scans_no_field_builds_no_name_keyed_map_and_converts_no_value`, `a_dispatch_hashes_a_fixed_number_of_names`, `the_probe_counts_a_conversion_at_the_api`, `a_value_evaluation_counts_operations_and_no_fuel` | Rust-only: they measure Rust's maps, conversions and evaluator |
| `mod.rs` `a_flush_guards_the_items_it_works_in_and_not_each_kept_item` | part B2, with realized items |
| `mod.rs` `a_stack_budget_set_between_calls_applies_to_the_next_call` | left out: this runtime has no stack budget |
| `rollback.rs` `a_failed_flush_undoes_its_table_writes`, `a_failed_reset_puts_the_tables_back`, `a_clone_that_fails_a_flush_leaves_both_sessions_whole` | ported, without their `keep_undo` case (part B3) |
| `rollback.rs` `a_call_whose_result_is_discarded_leaves_the_tables` | its `set_arguments` half ported; its `realize_item` half is part B2's |
| `rollback.rs` `a_call_that_panics_after_writes_leaves_the_tables_and_the_marks` | ported for dispatch, flush and reset, a fault after each table write; its `realize_item` case is part B2's |
| `rollback.rs` `a_failed_dispatch_leaves_no_marks`, `a_computation_that_verifies_copies_only_its_own_page`, `a_computation_under_a_provide_that_sets_the_value_verifies_with_one_page`, `resent_handlers_keep_the_handler_table_bounded` | ported (the last over 3,000 rounds) |
| `rollback.rs` `a_failed_call_leaves_the_marks_it_found` | left out: it fails a call by the stack budget, on a realized item |
| `model.rs` (2) | stage 1's: the render-once records and `test/render-once.test.mjs` |
| `tables.rs` (1) | ported, `test/session-journal.test.mjs` |
| `undo.rs` (11), `tests/session_items.rs` (2) | parts B3 and B2 |
| `reloading.rs` (24) | stage 3 |

**The spec's scenarios part B1 implements (task 8.5),** and the test of each:

| Scenario (`typescript-ir-runtime`) | Test |
| --- | --- |
| Two dispatches and one flush give one batch | `session-api`: "spec: two dispatches and one flush give one batch" |
| A host swaps the wasm SDK for the TypeScript session | `type-tests/session-assignable.ts` |
| An in-process dispatch is one batch; A failed flush throws and the session goes on; A failed flush names what it discarded | `session-api`: "spec: an in-process dispatch is one batch, and a failed flush names what it discarded" |
| A host mixes byte and in-process dispatches | `session-api`: "a dispatch batch is checked against the session's epoch and sequence, and bytes and actions mix"; every script, run with `dispatchActions` |
| A failed flush restores the last flushed state | `session-api`: "spec: a failed flush restores the last flushed state"; `session-scripts`, the dump after every failed flush |
| A dispatch whose handler fails is still taken | `session-api`: "spec: a dispatch whose handler fails is still taken" |
| A disposed session refuses calls; A sink without batches refuses undo | `session-api`: "startSession checks its options, and a disposed session refuses every call" |
| A batch over the cells limit fails the flush | `session-api`: "rollback.rs: a_failed_flush_undoes_its_table_writes" |
| A failed flush writes nothing to the sink; The commit's checks run for every sink | `session-api`: "a call that fails writes nothing to the sink, and fails alike on both paths", "the commit refuses what the wire cannot carry on both paths, before any sink is told" |
| Every sink sees the same ops | `session-api`: "a recording sink sees the ops of the byte batches, in order, with the same ids, for the same fuel" (all 102 scripts) |
| A throwing sink breaks the session until a reset | `session-api`: "a sink that throws breaks the session until reset" |
| A session flush that holds too many rows names the item limit | `session-scripts`: the peak pairs of `session-updates` and the `maxLiveItems` sweeps of the probes |
| A script with a reload is run up to the reload; A probe pins where a limit fires (`reactive-runtime`) | `session-scripts`: the cut list and the probe sweeps |
| A byte difference in a later batch is located | `session-scripts` names the step, the byte and the cell |
| The client build carries no meter | `session-bundles` |

"A sink that takes no items refuses a realization" is part B2's: today every `realizeItem` fails
with `nx-session-item`.

### As built (part B2)

Part B2 is `runtime/typescript/src/session/items.ts`, Rust's `items.rs`: `realizeItem`,
`releaseItem`, the item's key (the key clause of its record type, which `image.ts` now keeps as
`keyFields`, or its position), the match of the realized items of a list against the list's new
items, `ITEM_REALIZE`, `ITEM_INDEX` and `ITEM_RELEASE` in Rust's order, and the item that fails
alone. A realized item stands under the template instance that holds its element, as the root
function stands under the root: its cells are the function's parameters and its content the block
of the function's body (`itemBlock` in `place.ts`), so its nodes and rows are counted against
`maxLiveNodes` and `maxLiveItems` where every other node and row is. A handler a function body
of an item made, outside any component, runs in the environment of the item's position (`itemOf`
in `dispatch.ts`), and an identity path names an item by its element, its template field and its
key.

**An item that fails alone.** A step of a flush that may fail for one item (`guarded` in
`items.ts`) takes a snapshot of the call's tree, which is a fork that shares every page
(`Live.snapshot`), notes the journal's position and the lengths of the call's logs, and on a
failure that is no limit of the whole call (`maxFuel`, `maxLiveNodes`, `maxLiveItems`,
`maxBatchCells`) puts all of it back and empties the item. The node id runs the step took stay
taken until the batch is written, as in Rust. `$session.probe.guards` counts the snapshots, for
Rust's test that a flush guards the items it has work in and not each item it keeps.

**The calls.** `realizeItem` and `releaseItem` run on a fork as every call does. A `realizeItem`
that finds the item realized, and a `releaseItem` of an id the session does not hold, drop the
fork and undo what they wrote to the tables, and are no input. `realizeItem` on a session whose
sink's `takesItems` is not `true` fails with `nx-session-item` before anything is read. A `reset`
releases every realized item.

**Conformance.** The runner no longer cuts at `realizeItem` or `releaseItem`: the 13 scripts of
`realized-items` run whole, on three runs, with the realized items the mirror reads and the item
failures compared after every flush, and the `realized-items` probe is replayed through its
steps. The recording sink of `session-api` runs the item steps of every script on both paths
(the ops, the ids of the items, the item failures).

**Rust's tests (task 9.2),** in `test/session-api.test.mjs` under the Rust tests' names:

| Rust test | In TypeScript |
| --- | --- |
| `tests/session_items.rs` `a_realized_item_is_what_calling_its_template_gives` | ported: `callFunction` of the template with each item of `Notes`, `Things`, `Scaled` and `Scraps`, 11 items |
| `tests/session_items.rs` `a_realized_item_reads_the_overrides_around_its_list` | ported; it also checks that the call from the host reads the root's value |
| `mod.rs` `a_flush_guards_the_items_it_works_in_and_not_each_kept_item` | ported, by `$session.probe.guards` |
| `rollback.rs` `a_call_whose_result_is_discarded_leaves_the_tables` | ported, both halves |
| `rollback.rs` `a_call_that_panics_after_writes_leaves_the_tables_and_the_marks` | ported as Rust has it: `realizeItem`, dispatch, flush and reset over `Roster`, with and without `keepUndo`, a fault at every table write; the `Toggle` cases of part B1 stay beside it |
| `rollback.rs` `a_failed_call_leaves_the_marks_it_found` | ported with the second `realizeItem` failed by `maxLiveNodes` in place of the stack budget, which this runtime does not have |

Rust's `assert_reads_as_the_model` compares a mirror with the rebuild model, which this runtime
does not have. The ported tests compare the mirror with a reset of a copy of the session, and,
since a reset releases the realized items, realize each again on the copy and compare the
contents by index; where an item holds state a new item would not start with, they compare the
ids alone. The bytes are compared with Rust's by the scripts and the stress replay.

The spec's scenario "A sink that takes no items refuses a realization" is `session-api`: "spec: a
sink that takes no items refuses a realization, and one that takes them is told them". The
scenarios of `reactive-runtime` for realized items are the Rust session's, recorded in the scripts
of `realized-items`, which now run whole.

No Rust bug was found through parity in part B2.

### As built (part B3)

**Undo.** `undoFlush` is D5's: the session keeps an undo slot when started with `keepUndo` (the
`Held` before the last successful flush or reset, the inputs that call flushed, the item failures
the flush before left, and the epoch and inbound sequence before it), `#settle` fills it, and
`undoFlush` takes it, undoes both journal segments (`Journaled.undoFlush`), puts the `Held` back
as `now` and `flushed`, gives back the epoch and the inbound sequence for a reset alone, and
returns the names of the undone call's inputs followed by those taken since. It copies no page,
no slot and no table. `undoFlush` has the probe's fault point at its entry, as Rust's has
`panic_point`.

**The runner** cuts only at `reload`: 19 of the 21 scripts of `hot-reload` are cut there, and the
other 83 scripts run whole, 2,340 steps over three runs. It starts a session with `keepUndo` when
its script has an `undoFlush` step, takes the mirror back to the one held before the undone batch,
and compares the names of the discarded inputs. Two checks go past what D5 and D14 list:

- *After an undo* the runner compares `$session.dump` with the dump it kept before the undone
  call: the one taken after the last call that settled a state (the start, a flush with an input,
  a reset or an undo), with the item failures the session held since, no undo slot, an empty
  journal, and the inbound sequence and the caches as they are. D5 gave a state for every failed
  call and none for an undo that succeeds.
- *The state a failed flush goes back to* is the dump kept after the last call that settled one:
  the start, a flush with an input, a reset or an undo, with the item failures and the caches the
  session held before the failed step. Part B1's runner kept the dump after any step that left no
  input pending. A `setArguments` of the values held is such a step, and it leaves `now` holding
  another object for an equal value; a dump names an object held twice, so that dump and the one
  after a failed flush, where `now` is `flushed` again, differed in form and not in state. The
  stress replay met it in some scripts of every seed set, after a failed flush and after an undo.

**Rust's `undo.rs` (task 10.2),** in `test/session-api.test.mjs`, each against a copy taken with
`$session.clone` at the flush the undo goes back to (`assertUndone`: the whole dump but the
inbound sequence and the caches, an empty journal, no mark, no input, no slot):

| Rust test | In TypeScript |
| --- | --- |
| `an_undone_flush_discards_the_tap`, `an_undone_flush_drops_the_items_it_wrote`, `an_undone_reset_gives_back_the_epoch`, `an_undone_flush_discards_the_inputs_taken_after_it`, `an_undone_reset_discards_the_inputs_taken_after_it`, `an_undo_after_a_failed_flush_undoes_the_flush_before`, `a_second_undo_fails_and_changes_nothing`, `a_panic_in_an_undo_changes_nothing`, `a_session_keeps_no_undo_by_default`, `an_item_realized_and_updated_in_one_flush_holds_live_handlers` | ported |
| `a_first_build_leaves_an_empty_journal` | ported for a start and for the flush interval the journal keeps; its rebuild-model case is left out, since this runtime has no rebuild model |
| `rollback.rs` `a_failed_flush_undoes_its_table_writes`, `a_failed_reset_puts_the_tables_back`, `a_clone_that_fails_a_flush_leaves_both_sessions_whole` | their `keep_undo` case added: each runs with and without it |
| `mod.rs` `a_one_hole_dispatch_and_flush_copy_no_table`, the `keep_undo` half | ported: the dispatch and the flush copy what they copy without it, and the undo copies no page, no slot and no part of the tree |

The reload cases of undo (an undone reload) are stage 3's.

**The stress emitter (task 10.4).** The script helpers of `tests/session_scripts.rs` moved to
`tests/common/scripts.rs`, and `tests/session_stress.rs` records each run's steps and, with
`NX_SESSION_STRESS_EMIT=<dir>`, runs them through that runner to write
`<dir>/<program>/<module>--<root>.seed-<seed>.json` with its `.nxcs` and expected file. A tap
names its token, an item its element among the mirror's, and a call the run only tried is a step
that fails. The script's session must end holding what the run's holds, or the test fails, which
holds the emitter to the run. `NX_SESSION_STRESS_NO_RELOAD` leaves the reloads out. The meter
reports are in the expected files only from a `metered` build, so the emitting runs use it.

**The replay (task 10.5).** `test/session-stress.test.mjs` runs every script of the directory
`NX_SESSION_STRESS_DIR` names through the runner of the conformance (`test/session-runner.mjs`,
which both tests share), three runs each, with the dump compared after every failed step and
every undo. It is in the package's `test` script, and without the variable says it has nothing to
replay. Its one expected difference is the stack (`docs/nx-ir-format.md`, *The stack*): a script
is replayed up to the first step Rust failed naming `maxStackBytes`, and the run says how many
were. `NX_SESSION_STRESS_SHARD=<i>/<n>` splits a directory between processes.

- *The pull request build.* The `rust` job runs the stress test once more, with the `metered`
  feature, `NX_SESSION_STRESS_EMIT` and `NX_SESSION_STRESS_NO_RELOAD`, at the default four seeds of
  40 steps (408 scripts), and gives the directory to `pnpm -r test`. D14 said the job's four seeds
  would be emitted; the job's own run has reloads, which the replay would cut at, so the scripts
  come from a second run of the same seeds without them.
- *The nightly run.* `thorough.yml` runs its seeds as before, then writes the same seeds without
  reloads and replays them, fifty seeds at a time, four processes to each fifty: 500 seeds of 100
  steps are about 51,000 scripts, more than a runner should hold at once or one process replay in
  the job's time. The job's limit went from 90 minutes to four hours. A difference names the
  script, and the summary says how to replay it.

**What the replay found.** Run here over the four default seeds of 40 steps (408 scripts), 24
seeds of 100 steps from seed 5000 (2,448 scripts) and 16 seeds of 60 steps from seed 777000
(1,632 scripts): every batch, count, failure and restored state is Rust's, over 429,000 steps,
each on three runs. 42 of the 4,488 scripts were stopped at a `maxStackBytes` step of a debug
build of the Rust test. Two differences were found on the way and
fixed, neither in Rust:

- *An object compared with itself.* `sameWritten` took one object for the same as itself. Rust's
  `same_written` walks the value, and a fragment or a NaN is the same as nothing, itself included,
  so a kept value that holds markup is written again where it is read again. Four of the 408
  scripts differed (`environment-placed-content/iconGiven`, `session-audit/Props`): a site of the
  meter, a fuel count. `sameWritten` now walks an object compared with itself to find whether it
  holds a fragment or a NaN (`sameAsItself` in `engine.ts`). As first built it remembered in a
  `WeakSet` the values it found to hold neither, which the review's RF61 took out: the walk is
  paid on every such comparison, as in Rust (*As built (the 2026-12-10 06:25 review)* below).
- *The runner's kept state,* above.

No Rust bug was found through parity in part B3. The 24 seeds took 15 minutes to write with a
debug build and 140 seconds to replay with four processes.

**Documents (task 10.6).** `runtime/typescript/README.md` (*Realized items*, *Undoing a flush*,
the members' table, the layout), `docs/nx-ir-format.md` (the session's members and the codes),
`specs/value-stream/README.md` (the cut list, *The stress replay*) and `specs/future.md` (what
stage 3 adds, under *The TypeScript session has no reload*).

### As built (the 2026-12-10 06:25 review: RF60 to RF64)

The review of parts B2 and B3 asked two questions, and the fixes took these decisions.

**Component state is bounded at 256 levels, as in Rust (RF63).** The TypeScript session checks a
state patch as Rust's `Depths::check` does (`levelsOf` in `session/dispatch.ts`): a field the patch
supplies may nest 256 levels, a list, a record and a handler's capture each a level, and the
dispatch that would pass it fails with `nx-ir-resource-limit` naming `maxValueNesting` with the
value 256, with Rust's message. The alternative was to make `maxValueNesting` a second expected
difference of the stress replay; parity was chosen because the bound is cheap, is a number and not
a property of a build, and keeps the replay's expected differences at the one that cannot be
closed (the stack). The walk remembers, for one patch, what each object was found to nest, so a
value held twice is walked once; unlike Rust's it cannot tell an allocation only one thing holds,
so it walks the supplied fields whole, which `normalizeFields` has just done too. The host boundary
(arguments, actions, effects) stays unbounded in TypeScript, as `docs/nx-ir-format.md` says.

Which limit Rust reaches first on `hot-reload/Nested` depends on its build: a debug build runs out
of stack (`maxStackBytes`, where the replay stops the script), a release build reaches 256 levels
first. *As built (part B3)*'s 429,000 steps were written by a debug build, so the nightly's release
build was the first to record `maxValueNesting`. Reproduced with the nightly's settings (release,
`CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS` and `_OVERFLOW_CHECKS`, 100 steps, seeds 91234000 to
91234005, 612 scripts): before the fix 3 scripts failed (`Nested`, seeds 91234000, 91234002 and
91234004, at steps 122, 117 and 108); after it 612 of 612 pass.

**A realized item that overflows the engine's stack fails alone (RF62).** The review asked
whether a whole-flush failure was the intended reading of "MAY fail with another
`nx-ir-resource-limit`". It is not: the `reactive-runtime` delta requires an item that meets
`maxStackBytes` in a flush to fail alone, and the engine's stack is this runtime's stack limit.
`guarded` (`session/items.ts`) turns a `RangeError` into the `engine`-limit diagnostic
(`engineLimit` in `evaluate.ts`, which the call's own handler shares) and treats it as any item
failure; `engine` is not among the guards of the whole call. The step's rollback runs where the
step began, far above where the stack ended; if it runs out again there, the error leaves and
fails the whole call. `guarded` also puts back `evaluation.nesting`, the count of nodes being
evaluated, which a throw left raised: before this an item failure of any kind left the count of
the failed item's open nodes on the rest of the flush, toward `maxExpressionNesting`. The test
plants a real overflow in the hole one item's content reads (`test/session-api.test.mjs`).

**The scripts record the inbound sequence (RF60).** `Runner::step` of `tests/common/scripts.rs`
writes `nextDispatchSequence` into every step's entry, and the TypeScript runner compares the
session's with it after every step, failed steps and undos included (`specs/value-stream/README.md`
describes the member). The runner still sends each byte dispatch with its session's own number,
since a script names no number; the comparison is what holds that number to Rust's. The 102
committed expected files were written again and differ by that member alone. Checked by moving the
undo's give-back of the inbound sequence out of its `reset` case: the committed scripts do not
see it (none dispatches between a flush and its undo; the ported `undo.rs` tests do), and the
stress replay fails 11 of the 102 scripts of one shard of the four default seeds.

**`sameAsItself` remembers nothing (RF61).** The `WeakSet` of values found to hold no fragment
and no NaN rested on "a value does not change once it is made", which holds for the values the
runtime builds and not for a host's: `readHostValue` returns plain data as it was passed, and an
`object`-typed position holds it, so a host could change an object the set already vouched for.
Nothing tells a value the session built from one that holds a host's object, so the set is gone
and the walk is made on every comparison of an object with itself, which is Rust's cost
(`same_written` walks too). The walk no longer allocates (`for`-`in` in place of `Object.values`).
*As built (part B3)* said the walk was "paid once a value"; that was true only of a value without
markup, and is now true of none. The README says that a session holds what it is given and that a
host passes a new object for a changed value: the same object passed again is the same as itself
unless it holds a NaN or markup, where Rust compares with its own copy. Copying host values at the
session's boundary would close that too; it was left, since the copy must come after the input
is measured and before anything reads it, on four paths, for a difference a host avoids by not
changing what it passed. The next review's RF65 asked for the copy, and it is made now (*As built
(the 2026-12-10 07:22 review)* below).

Measured here (Node 22, 4 cores, `rows/Page` with 1,000 rows through a session, in-process
dispatch and flush, median of 40 after 5 warm-up rounds, three runs each): update every tenth row
8.4 to 8.8 ms with the set, 8.4 to 9.4 ms without it, and 7.8 to 11.3 ms on the code before
`1c415e47`, which took one object for the same as itself with no walk; select a row 7.1 to 7.8,
7.3 to 7.9 and 6.9 to 10.1 ms; swap rows 6.9 to 7.5, 6.9 to 9.6 and 7.3 to 10.0 ms. The three are
inside one another's spread: the rows are small records, and a set lookup costs about what walking
one does. The walk alone, a list of rows compared with itself: 20 µs for 1,000 rows and 200 µs for
10,000 (82 and 810 µs with `Object.values`), against none once the set held it. A flush that reads
a large unchanged value again pays that per read. This was an ad-hoc Node script; the browser
harness of part H was not run for it.

**The nightly's differential half overlaps, and every failure names its seed (RF64).** The replay
step of `thorough.yml` writes a fifty of seeds in the background (the Rust test runs on one
thread) while a process for each core replays the fifty before it, where it wrote and replayed in
turn. What the writing run prints goes to `emit.log`, and "Name the failing seed" now runs after
any failure and reads that log after `stress.log`, so a Rust failure of the run without reloads
is named by seed, with `NX_SESSION_STRESS_NO_RELOAD`, `NX_SESSION_STRESS_EMIT` and the `metered`
feature in the command it gives; when no Rust run failed and a script differs, the scripts are
named and that step says nothing. Both summary steps were run here against logs of each case.

Measured here on 4 cores with the nightly's release settings, 100 steps: 24 seeds from 91234000
in fifties of six, 2,448 scripts, all passing, in 259 s, which is 10.8 s a seed with the first
fifty's writing and the last one's replay not overlapped; the review measured 14.5 s a seed
written and replayed in turn (60 s and 56 s for 8 seeds). For 500 seeds that is about 90 minutes
in place of about 120, so with the stress run (about 21 minutes) and the builds the job is about
two hours of its 240-minute limit, where it was about two and a half. The first scheduled run's
own time is not known yet. *As built (part B3)* says "four processes to each fifty"; it is one for
each core, with the next fifty being written beside them.

### As built (the 2026-12-10 07:22 review: RF65 to RF67)

**A session copies what it is given (RF65).** The arguments of `startSession` and `setArguments`,
the root values of `startSession`'s and `setEnvironment`'s environment and the actions of
`dispatchActions` are copied, every array and plain object, so the session holds no object of its
host's, as Rust's holds none. The copy is `ownHostValue` (`src/host.ts`): `readHostValue`'s
`fresh` reading, with a plain recursive copy for the usual value that reading returns as passed
(no deeper than 32 levels, nothing to refuse, nothing left out). It is made in `Session.#run`
once the call's input is measured and before the engine or the environment reads anything
(`Evaluation.environment` is set to the copy there), so the order of a call's failures is what it
was: a value the reading would refuse is left as passed, and the read that follows refuses it with
the path it always gave. A handler or a function value is kept as it is. The three effects the
finding names are closed and tested (`session-api`, "a session holds copies of what it is given"):
a later flush or re-binding reads the value as passed, an undo puts back the value as passed, and
what was measured against `maxInputSize` is what is held; the same object changed and passed again
is a changed value. The README's rule ("do not change one after passing it") is gone.

The alternative, freezing what the session holds in the metered build and documenting the
effects, was to be taken if the copy cost more than about 3% on create 1k or an update with host
row data. Measured here (Node 22.23, 4 cores, `app.nx`):

| | Time |
| --- | --- |
| `ownHostValue` of `{ rows }`, 1,000 `RowData` records (the first-build columns' arguments) | 68 µs (65 to 92) |
| the same through the `fresh` reading alone, before the plain copy was added | 118 µs |
| `ownHostValue` of a `Command.Clicked` action with 1,000 labels (the session column's create) | 3.7 µs |
| the walk `readHostValue` already made of `{ rows }` | 17 µs |
| first build of `Main` with 1,000 host rows, no-op sink, before the copy / with it | 24.7 / 24.4 ms, 24.5 / 24.0 ms (two runs of 200, the two builds alternating in one process) |
| create 1k through `dispatchActions` and a flush, before / with | 30.5 / 30.6 ms, 30.4 / 30.6 ms |
| update every 10th row (no host data in the action), before / with | 9.5 / 9.4 ms, 9.9 / 10.0 ms |

The copy is 0.3% of the first build it is part of in Node and 0.5% of the same build timed in the
browser's page by part H's probe (14.3 ms at this commit), and the whole-call times do not tell
the two builds apart (each ratio within 2% of 1, in both directions). After part C1 brought the
build down it is still under 3% (*As built (part C1)*). So the copy was chosen, and nothing is
frozen.

**The comment on `Evaluation.nesting` (RF66)** says what `guarded` relies on. **The nightly's
reproduce commands (RF67)** are the release build's, in the summary and in the file's header.

### As built (part C1)

**Where the engine's time went.** Measured before any change of this part (`d8db7551` with the
RF65 copy): a first build of `app.nx`'s `Main` with 1,000 host rows allocated 40.9 MB (a sampled
allocation profile that counts collected objects, Node 22.23), about 41 KB a row, and V8 ran
about 2.8 scavenges a build; the collector was 27% of the build's samples in Node and 16% of a
create-1k click's in the page, the largest single entry of either profile. In part H's harness at
that commit the spike's create 1k was 122.4 ms against React 19's 66.7 (1.84x; script 68.0 ms
against 15.3), and the probe's build of the same rows 14.3 ms: parts B1 to B3 had more than
doubled the 6.7 ms part H measured.

**Round 1** (the allocation profile's first entries):

- `frameOf` (`engine.ts`) was 9.6 MB of the 40.9: two arrays grown slot by slot, a closure, and for
  a row the whole frame of the scope above it built again and merged. It walks the scopes twice
  now, once for the length and once to fill, with no recursion: two allocations of the frame's
  length.
- `Engine.run` was 5.1 MB: a copy of the flags, a tuple for the scope, a list for the captured
  cells, a read list grown from nothing, a closure. Each is a local, a shared empty list, or one
  allocation of the right length. `inEnvironment` (`environment.ts`) sets no layers aside and
  builds none for a place with no entry, which is most places, and takes the work with its
  context, so a computation makes no closure for it.
- The readers of a cell and the watchers of a slot are one shared empty set until the first reader
  (`live.ts`): a build made a `Set` for every slot and every cell, about 9,000 for 1,000 rows.
- `NxIrImage.entry` keeps the typed-array view it makes for an entry: 1.8 MB of views a build.

After it: 28.5 MB a build; the build with a no-op sink in Node 18.8 ms against 22.7 before
(medians of four alternating runs of 200), CPU time 28.6 ms against 35.5.

**Round 2** (the next entries of the same profile): a block is the object its caller made and not
a copy of it, a hole's placement is kept by its derivation, a track makes its two lists when the
first read asks for one, and `normalizeFields` takes a typed record as passed and keeps a
declaration's field names. 21.6 MB a build.

**Exact reads (task 11.1, `static-reads.ts`).** At derivation a leaf hole, or the condition of a
plain `if`, is *exact* when its expression is made only of slot reads, member reads, boolean,
string and number literals, text of a boolean, a float or an int, `neg`, `not` and the strict
binary operators (`add`, `sub`, `mul`, the four orderings, `eq`, `ne`). Such an expression reads
every slot it names on every path, calls nothing and reads no environment value, which is D10's
rule; the derivation is narrower than the rule allows (no `let`, no record or list construction,
no division, whose failure carries a position), because what it buys is that the expression can be
compiled once to a closure over a scratch frame. An exact hole is then run with no frame built, no
evaluation context and no track: `Engine.exact` walks the scopes into the scratch frame, runs the
closure, and records the cells of the slots the image names, a list of exactly one or two for most
holes. A closure that meets anything it does not handle (a value of another kind, a nesting past
its bound, any failure) answers `INEXACT` and the hole runs the ordinary way from the start, so
the failure, its position and the fuel are the ordinary path's. Exact reads are taken only when
the bodies are the IR's own, the evaluation has no operation budget (`maxOperations`, which is
`remaining` and which a session and a render never set; the session's fuel, `maxFuel`, is always
set, and the hole's charge to it is made either way and is the same number) and the nesting bound
holds. On the corpus 6,885 of the 13,180 nodes in the modules' node tables derive as exact (every
node is counted, not only those a template places; 2,019 of the 6,885 read a slot) and 112 of 132
plain `if`s have an exact condition; `test/session-static-reads.test.mjs` checks the derivation
node by node against the rule walked by the test itself, checks each read's answer over frames,
and renders all 516 render-once entry points with exact reads and with them off, comparing value
and fuel.

After it a build allocates 15.4 MB, and the build of a fresh process (builds 6 to 8 after start,
12 processes, the protocol nearest the benchmark's five warm-ups) takes 16.8 ms against 20.5 before
exact reads and 28.9 at the start of the part.

*Not done: the per-instance dirty bitmask.* An exact hole still records its static cells as a
list on the hole, and a slot change still walks the cell's readers. The mask would replace
`readers` sets with a bit per hole in the instance and change the order in which a flush meets
its marked holes; that order decides the order of ops in a batch and where the fuel runs out, so
it has to be proved equal to Rust's before it is taken, and it was not attempted in this part.
What it would still save, measured: recording is about 5% of a cold build's samples and the
readers and cell lists about 15% of what a live session of 1,000 rows retains.

**Lists of exactly what they hold, and a call's ops dropped once delivered.** Captures, a hole
list and a cells list are allocated at their final length (a list grown by `push` keeps room for
more), and a session sets `engine.ops` to a new list once a call's ops are written or handed to
the sink, where it kept the first build's ops for its lifetime. A build allocates 14.4 MB, and a
live session of 1,000 `app.nx` rows retains 3.75 MB where it retained 5.45.

**Reference-first equality (task 11.2): nothing to adopt.** Every cutoff and record check already
went through `sameWritten`, which tests `===` before anything else (`flush.ts`, `engine.ts` and
`place.ts`). It cannot answer on identity alone: a value equal to itself by
reference may hold a NaN or a fragment, which are never the same as themselves, and Rust walks
them. A build with the `===` test removed measured the same within noise on three alternating
runs (update every 10th row 7.40 / 7.32, 7.70 / 9.01, 8.08 / 8.29 ms with and without; select
6.0 / 6.4, 6.7 / 6.1, 6.1 / 5.9), and `sameWritten` is 1.9% of an update flush's samples. A memo
of "this value holds no NaN and no fragment" per record was considered and not taken for the same
reason: there is nothing measurable to win.

**The value sink (tasks 11.3 and 11.4, `value-sink.ts`).** `render` commits the ops and then
builds the host value from them. Two things differ from D13 as it was written:

- *The sink reads the op log, not a replay.* A first version was an `NxSink` that `replay` called
  op by op. It built a plan and type definitions for every render and cost more than the mirror
  path on the small programs (`question-flow` 2.75x `evaluateFunction`). `sinkValue(schema, ops,
  tokens)` reads the first build's ops directly (`root`, `create`, `createOpen`, `instance`; any
  other op in a first build fails with `nx-ir-templates`) and keeps a plan for each stream
  template in a `WeakMap`.
- *A render's commit only checks.* With no bytes to write and no sink that needs definitions, the
  commit numbers nothing it does not need: strings get no ids, and the templates a schema has
  already found encodable are remembered for that schema, so a second render of the same program
  checks each template once. It fails where the encoder fails, with the same code:
  `test/session-api.test.mjs` builds an op log whose `instance` names a template holding a static
  record with a field its type lacks and expects `nx-ir-templates` from the byte path, from a
  defining sink's commit and from the checking commit.

The guarded build writes no batch (`$session.render` returns none there); the metered build
writes it, without the cells check, for its report. The stage 1 path is kept as
`mirror-value.ts` and reached only as the metered build's `$session.mirrorValue`: the render-once
runner compares the sink's value with it for every record and every script start, and the float
cases at `int` positions are in `test/session.test.mjs`. The runner also runs the guarded entry and
compares its value and fuel with the records converted to the host form (`sameGuarded`); perturbing
that comparison fails 620 checks, so it is live.

**D13's table (task 11.5).** `bench/core.mjs` has the `components` and `rows` programs, a `render`
step beside each `evaluate`, and for `rows` a first build on the byte path and to a sink, a flush
selecting a row and a flush with nothing marked. Node 22.23, 4 shared cores; the harness's warm
medians of 150 samples in the middle isolate of 3.

| Workload | Start of part C1 | Now | Gate / target |
| --- | --- | --- | --- |
| `renderOnce` / `evaluateFunction`, `large-catalog`, the two in turn in one isolate (`bench/run.mjs --interleave`) | 1.45 to 1.53x | 0.76 to 0.80x (606 µs / 754 µs) | 1.3x / 1.1x: met |
| the same, `question-flow` `definition` | 3.30x | 1.52 to 1.67x (269 / 161 µs) | 2.0x / 1.5x: gate met |
| the same, `components` `labels` and `root` | 5.4 to 7.5x | 3.5 to 4.6x and 4.0 to 5.4x over 14 runs (7.09 / 1.99 µs, 11.6 / 2.93 µs in one) | 4x / 3x: both straddle the gate; `root` above it in 11 of 14 runs |
| `large-catalog`, the harness's steps (each alone in its isolate) | 2.24x (2.13 ms / 952 µs) | 0.57x (771 µs / 1.35 ms) | |
| `question-flow`, the harness's steps | 10.4x (1.36 ms / 131 µs) | 2.41x (386 / 160 µs) | above the 2.0x gate |
| `components`, the harness's steps | 38x and 31x (124 / 3.25 µs, 148 / 4.82 µs) | 7.9x and 6.7x (15.9 / 2.01 µs, 15.9 / 2.36 µs) | above the 4x gate |
| First build, `rows` `Page`, 1,000 rows, byte path / sink (Node) | 52.1 / 52.0 ms | 28.5 / 29.3 ms | |
| `renderOnce`, `rows` `Page`, 1,000 rows (Node) | 65.6 ms | 27.3 ms | |
| First build and commit, `rows` `Page`, 1,000 rows, in the page (part H's probe) | not taken | 23.2 ms | half React's script, 8.0 ms: missed |
| A flush selecting a row of 1,000 (`rows`), byte path | 11.8 ms | 7.29 ms | under 0.15 ms: missed |
| A flush with no marked computation | 10.8 ns | 9.75 ns | under 5 µs: met |

Two readings need saying. The stage 1 ratios in D13's table (2.7x, 5.7 to 6.1x) agree with the
interleaved measurement at the start of this part and not with the harness's isolated steps,
where `evaluateFunction` alone in an isolate runs about twice as fast as it does beside the
session engine. The interleaved rows are now a mode of the harness (RF73): `node bench/run.mjs
--interleave` warms the two calls of a root in turn and samples them in turn in one isolate, in
each of 5 isolates, and reports the median of the isolates' ratios. The table has the range of
three such runs (150 samples) and the times of the last; single isolates gave 0.73 to 0.86x,
1.46 to 1.80x, 3.1 to 4.7x for `labels` and 3.3 to 6.2x for `root`. An earlier text of this table
had 0.70x, 1.51x, 3.5x and 3.4x from a script that was not committed; the mode reproduces the
first three and puts `components` `root` at 4.0x (3.97, 3.99 and 4.01 in the three runs), on the
gate and not under it. *The spread (RF74).* Three runs understate it. Over 14 runs on this shared
container (the three above, the review's five at `ace116f4` and six more at `d1fbf507`, 150
samples each but one), `components` `labels` was 3.5 to 4.55x (above 4x in 6 of the 14) and
`root` 3.97 to 5.37x (above 4x in 11 of the 14: 4.27, 4.52, 4.06, 4.56, 4.20 in the review's runs,
4.49, 4.49, 5.00, 4.03, 5.37, 4.26 in the last six); single isolates ranged from 2.8 to 11.4x for
`labels` and 3.6 to 13.4x for `root`, and `evaluateFunction` alone moved from 1.8 to 5.5 µs between
runs. For a root of a few microseconds the ratio on a shared machine moves by more than the gate's
margin, so `components` straddles the 4x gate and its root is more often above it than on it;
`large-catalog` (0.76 to 0.84x) and `question-flow` (1.52 to 1.67x) stay where the table puts them
in every run. On the interleaved reading the `large-catalog` and `question-flow` gates are met and
`components` straddles its gate, `root` mostly above it; on the harness's own steps the two small
programs are above their gates. Which reading the gate takes is the owner's (open question 15).

A select on `rows` re-runs every row, since each row's
class reads the selected id; 0.15 ms is the cost of two rows, and reaching it needs the row's
comparison to be keyed by the selection (a selector, or D10's later collection-granular
invalidation), not a faster engine. It is a tracked figure and not a gate.

*Unwrapped scalars in `SinkValue`.* Not adopted. The scalars a first build of `app.nx` places are
387 KB of its 14.4 MB (2.7%) in the allocation profile, which is the most unwrapping them could
save, against a change to the sink contract every sink would follow. This is the profile's
bound and not an experiment with the contract changed.

**The session's steps** (`app.nx`, Node, 40 rounds, a no-op sink; before the part and now):

| Step | Before | Now |
| --- | --- | --- |
| First build of 1,000 host rows | 28.0 ms | 13.7 ms |
| create 1k (`dispatchActions` and flush) | 30.3 ms | 15.6 ms |
| update every 10th row | 11.2 ms | 7.9 ms |
| select a row | 9.0 ms | 4.85 ms |
| swap two rows | 10.3 ms | 7.2 ms |
| remove a row | 7.3 ms | 3.65 ms |
| replace 1k | 37.8 ms | 21.1 ms |
| append 1k | 36.3 ms | 21.4 ms |
| clear | 8.95 ms | 8.1 ms |

A build allocates 14.4 MB where it allocated 40.9, and the RF65 copy (68 µs) is 0.5% of the
build in Node and 0.7% of the 9.5 ms the page's probe measures, so it stays under 3%. The memory
bench (`bench/memory.mjs`, which had been reading counts the engine no longer carries and is
fixed here) gives 178 bytes a live node and 127 a live item on the `rows` page, and the least heap
for a `renderOnce` of 4,990 rows is 55 MB where the mirror path needed 89. (The bench reached the
engine through hole bodies of its own, which turns exact reads off; RF69 made it wrap the IR's own
bodies instead. Measured both ways the `rows` page holds the same within 0.01%, 8,058,088 and
8,057,744 bytes for 9,000 rows more, so the figures are the shipped path's.)

**Part H's harness, and gate 3.** `bench-jfb.mjs`, 10 iterations, this container (shared cores:
React's own create 1k ranged 57.8 to 93.8 ms in one run, so a ratio here is good to about 20%):

| | React 19 | `DomSink` spike | Ratio | Script, React / spike |
| --- | --- | --- | --- | --- |
| Start of the part (`d8db7551`, a short run) | 66.7 ms | 122.4 ms | 1.84x | 15.3 / 68.0 ms |
| After rounds 1 and 2 (a short run) | 90.3 ms | 97 ms | 1.08x | 18.3 / 48.7 ms |
| After exact reads (a short run) | 62.4 ms | 117.0 ms | 1.87x | 14.8 / 55.6 ms |
| After exact-size lists (10 iterations) | 81.8 ms | 107.1 ms | 1.31x | 15.6 / 52.4 ms |
| End of the part (10 iterations) | 71.0 ms | 129.6 ms | 1.83x | 16.0 / 57.4 ms |

The ratio moves with React's time more than with ours; the script column is the steadier one, and
it went from 68 ms to between 49 and 57 in these runs. The rows above were all measured with the
first-build pages disposing each session as soon as it was built, which the next section shows
added about 20 ms to that script; with that corrected the spike's create 1k is about 1.23x
React's. **Gate 3 (no row above 1.10x) is not met.**

**Where the create-1k time goes (RF72).** An earlier text of this section said the timed click's
script was three to five times the probe's because five warm-up clicks leave the engine in
baseline and Maglev code, and concluded that less garbage would not help. The review measured a
sixth click without the benchmark's forced collection and found it near its steady state. Both
were partly right, and the cause is neither: it is the collection the benchmark forces before
the timed click (`window.gc` with `flavor: 'last-resort'`, as upstream), met by a page that had
no session alive.

*The evidence.* Chromium 1243, the `nx-sink` page and React's, a fresh page for each number, 8
pages each unless said; the click's handler timed in the page with `performance.now()` and no
tracing, and "engine" the part of it from `startSession` to the sink's `begin` (the build and its
commit), from marks.

| Before the timed click | React, handler | Spike (session disposed at once), handler | of it, engine |
| --- | --- | --- | --- |
| 5 warm-ups, the last-resort collection (the harness) | 19.7 ms | 51.5 ms | 41.3 ms |
| 5 warm-ups, a plain major collection | 11.8 | 44.3 | 33.7 |
| 5 warm-ups, a minor collection | 11.4 | 30.4 | 18.5 |
| 5 warm-ups, no collection | 9.0 | 29.6 | 19.8 |
| 30 warm-ups, no collection | 11.3 | 23.0 | 13.1 |
| 30 warm-ups, the last-resort collection | 15.8 | 54.0 | 41.6 |

- *It is the collection, not the number of warm-ups.* A major collection doubles the engine's
  part whether 5 or 30 clicks came before it; a minor one changes nothing.
- *It is not the trace.* The same click untraced, traced with the harness's categories and traced
  with `devtools.timeline` alone has a handler of 46.8, 49.6 and 48.4 ms, and the traced script
  (50.0 ms) is the handler.
- *What the collection does.* With `--trace-deopt`, the forced collection marks 74 of the engine's
  optimized functions for deoptimization with the reason "embedded weak objects cleared" (and 27
  for "allocation site tenuring changed", 8 for "field type changed"). Optimized code holds the
  hidden classes it was compiled for weakly; the page had disposed its session as soon as it was
  built, so at the collection no object of the engine's was alive, every such class was cleared,
  and the code went with it. In the timed click that follows, 93.5 Maglev and 17 TurboFan
  compilations finish (medians of 4 pages, V8's trace categories), where React's click has 5 and
  1.5: the engine runs from its first tier again. This is the "89 Maglev compilations" the
  earlier text saw; they were the collection's doing.
- *With a session alive* (the page keeps the session of the build it shows until the next build
  replaces it), the collection marks none for cleared weak objects (33 for allocation-site
  tenuring), the click has 24.5 Maglev and 9.5 TurboFan compilations, and the engine's part is
  28.7 ms after the last-resort collection (41.2 disposed, the same run), 21.1 after a plain major
  one (37.1) and 21.2 after none (19.3). A session of two rows that is never released gives the
  same within noise (26.9 ms; 25.3 with both), so nothing more is to be had by keeping shapes
  alive.
- *The review's reading holds in part too:* with no collection the sixth click's engine part is
  about 20 ms where the thirty-first's is 13, and 11 TurboFan compilations are still finishing in
  it. Five warm-ups do not bring the engine to its last tier; React's click is about the same at 5
  and at 30.

*Is keeping the session fair?* It is what the other columns do and what a page does. React's
column keeps its root, its fibers and its state between clicks, Solid's its signals, and the
sdk-wasm column its session; a page that shows a build has the session that made it for as long
as it shows it, and part C2's column will hold one session for the whole run. The two first-build
columns (`bench/jfb/nx/sink.js` and `ts.js`) now keep the shown session and dispose it when the
next build has replaced it; the sdk-wasm column already holds its session and runs no V8 code of
the engine, and the probe forces no collection, so neither changes. The cost of fairness is on the
memory row: the JS heap after creating 1,000 rows was 4.10 MB when the page had already disposed
the session, and is **6.05 MB with the session alive, against React's 4.68 (1.29x)**; the byte
path's page 7.05 MB. Gate 4 on the JS heap, which read as met for a first build, is not met by a
live session at this commit (open question 16).

*The harness, before and after.* `bench-jfb.mjs --iterations 5 --memory 1`, four passes of each
page version in alternation, this container; medians of the 20 iterations, script the median of
the passes' medians, and in brackets the passes' own ratios.

| Create 1k | React 19 | Spike | Ratio | Script, React / spike | Byte path + `DomApplier` | Ratio |
| --- | --- | --- | --- | --- | --- | --- |
| Session disposed at once (before) | 75.5 ms | 107.1 ms | 1.42x (1.27 to 1.72) | 16.0 / 54.1 ms | 122.3 ms | 1.62x |
| Session kept (now) | 72.4 ms | 89.2 ms | 1.23x (1.15 to 1.50) | 15.4 / 33.7 ms | 90.0 ms | 1.24x |

Create 10k went from 1.14x to 0.99x for the spike (script 369 to 344 ms against React's 224 to
233) and is 1.02x on the byte path. One pass's ratio moves between 1.15 and 1.50 on the same
code, so this container cannot resolve a 1.10x gate; the quiet machine of open question 5 has to.

*What is left, by part.* The timed click of the harness's protocol, traced with its categories, the
parts taken from user-timing marks in a copy of the page and the collector's events assigned to
the part they fall in; medians of 10 pages, ms.

| Part of the click | React 19 | Spike, session kept | Spike, session disposed (before) |
| --- | --- | --- | --- |
| Click to the end of the commit | 71.6 | 90.3 | 114.3 |
| Script | 15.7 | 34.3 | 55.2 |
| of it: the engine's build and commit, without its scavenges | | 19.1 | 36.3 |
| of it: the sink building the DOM, detached, without its scavenges | | 8.3 | 8.5 |
| of it: attaching it to the document | | 1.2 | 1.4 |
| of it: scavenges (count) | 2.8 (2) | 5.3 (6) | 8.6 (8) |
| of it: React's render and commit, without its scavenges | 12.9 | | |
| Style, layout, pre-paint, paint and commit after the script | 55.9 | 57.7 | 62.8 |

The work after the script is the same DOM and the same within noise. The whole gap is script:
18.6 ms, of which the sink's DOM work alone (9.5 ms) is three quarters of what React spends on
everything, the engine is 19.1 ms where the probe's steady build is 7 to 8, and the collector 2.5 ms
more than React's. A build allocates 14.4 MB, and after the forced collection has shrunk the new
space that is six scavenges where React's click has two, about 0.4 ms for each megabyte allocated:
so in the benchmark's protocol allocation does count, and the earlier "less garbage will not do
it" is withdrawn. Rounds 1 and 2 and exact reads did reach the click: its script went from 68 ms
to 54 with the session disposed.

*What would close it.* 1.10x of React's 71.6 ms is 78.8 ms, so the script has to come down by
about 11.5 ms, from 34 to about 23. No one part holds that much, and no cheap change that keeps the
batches was found (keeping more alive gains nothing, as above; the rest is the three items
below). In order of what each can give:

1. *The engine's CPU per row after a collection, 19 ms against 7 to 8 at its best.* What separates
   the two is code that is still tiering up (33 functions lose their code at every forced
   collection because an allocation site's tenuring changed, and five warm-ups do not finish
   TurboFan), so the amount of distinct generic code a row runs is what counts. The variant that
   fits this stage is running a row's exact holes as one computation over one frame; D10's later
   ones are per-template codegen and the typed-array tree. Perhaps 4 to 6 ms for the first, about
   a week with its proof that op order and fuel are unchanged; the later ones are stage 5.
2. *The sink, 9.5 ms.* The spike is a first cut; part C2's `DomSink` is to be written anyway.
   Solid's whole create-1k script was 7.3 ms in part H's run, so 3 to 4 ms is plausible from one
   clone of a row's template with direct child paths and no per-node bookkeeping the first build
   does not need.
   Part of C2, a few days of it.
3. *Allocation, 14.4 MB a build.* Halving it is worth about 2.5 ms of scavenges and brings the
   count to React's; the profile's next entries are the per-hole records and the op objects. A
   few days.

All three together reach about 23 ms on these estimates, with nothing to spare, and the gate's
ratio on a shared machine moves by more than the margin. That is the state the owner decides on
(open questions 15 and 16): the miss follows D12's rule.

**Findings for Rust (task 11.6).** Each with what it measured here; none changes Rust in this
change, and the Rust runtime may already do some.

- *A frame sized once from one walk of its scopes; shared empty lists and sets until first use.*
  12.4 MB of a 40.9 MB build, 17% of its time. Rust's equivalent is a `Vec::with_capacity` frame
  and no `HashSet` allocated for a cell with no reader.
- *Exact reads.* A hole whose expression is slots, members, literals and strict operators run
  without a frame, a context or a read track, its record taken from the image: 6.2 MB of 21.6 and
  about 18% of a fresh process's build (20.5 to 16.8 ms). The derivation is a pure function of the
  image and the fallback keeps every failure the ordinary path's, so it ports as it is.
- *A session drops a call's ops once they are delivered.* 0.64 MB of the 4.39 MB a live 1,000-row
  session retained, 15% (with exact-size lists, 5.45 to 3.75 MB).
- *`renderOnce` with no batch and no mirror.* The value read from the op log with a cached plan
  per template, and a commit that only checks, with the templates found encodable remembered per
  schema: `renderOnce` over `evaluateFunction` from 1.5x to 0.8x on `large-catalog`, 3.3x to 1.5
  to 1.7x on `question-flow`, about 6x to 3.5 to 5.4x on `components` (the spread of 14 runs); the least heap of a 4,990-row render from
  89 MB to 55.
- *Reference-first equality* was already there in both runtimes' shape and measures nothing more.
- *What does not carry:* about half of the in-page script gap was V8's, not the engine's design. A
  page that disposes its session at once lets a forced collection clear the hidden classes
  optimized code holds weakly, and the next build runs unoptimized (*Where the create-1k time
  goes*); Rust has no tiers to lose. What does carry is the smaller finding beside it: allocation
  is paid again as collector time (six scavenges for a 14.4 MB build against React's two), which
  for Rust is allocator time, so the frame, list and record savings above are worth measuring
  there.

### As built (part C2)

**What was built** (tasks 12.1 to 12.6, 13.1 and 13.3; 13.2, the gate run on the owner's quiet
machine, is not part of this part).

- `packages/web/src/shared.ts` holds what `DomApplier` and `DomSink` share: the external-component
  types (`ExternalContext` with `listen`, `ExternalView`, `ExternalFactory`, `HostField`,
  `DispatchArg`, `ListenArgs`), the namespaces, the setter table and `Delegation`. The setter table
  takes an `AttrValue` (`string | boolean | null`), which each side reads its own value form down
  to (`MValue` in the applier, the engine's `Sv` in the sink), so one function decides what every
  field does to its element in both. `class` on an HTML element is set through `className`, in
  both, which gives the same attribute.
- `listen(element, type, field, args?)` records the element and type in a `WeakMap` and adds one
  capture-phase listener per event type at the container. A bubbling event dispatches for the
  nearest listening element from the target up to the container; one that does not bubble only when
  its target listens. `DomApplier` sends through `encodeDispatch`, `DomSink` through
  `dispatchActions`; a freed or reset node's context and listened elements send nothing.
- `DomSink` (`src/session/dom-sink.ts`) implements `NxSink<void>`. A template is built on its first
  instance: the static DOM, a placeholder text node for each hole that is its element's only
  content, and for every tnode one step of a walk (`from`, `first`, `next` as typed arrays: from an
  earlier tnode's node, its first child or not, then so many next siblings). An instance clones the
  islands, walks them once, makes a record only for each addressable tnode (the others, and every
  node's fields, are made from the instance's plan when an op or a factory needs them), sets the
  attribute holes and the placeholders' `data`, and inserts the other content holes. Nodes are a
  dense array by id (the session reuses ids in runs, so it stays small). `LIST_SET` and `SET` of a
  string over a string set the text node's `data` (`stats.textsInPlace`); list ops on content reach
  a node item's DOM node directly and walk `childNodes` only for a text item. The fields of an
  external component, a data node or an open record are kept *owned*: a handler with its token and
  its action's stream type id, a case or record with its stream type id, since a frame's handles
  and schema keys mean nothing after its call. A reset (and a start) disposes every factory view
  and empties the tables.
- `mountSession` (`src/session/mount.ts`) starts the session on a `DomSink`, connects the sink's
  dispatches to `dispatchActions`, and flushes once per microtask or, with `flush: "sync"`, after
  each dispatch; `onDispatched` and `onError` as D11 says, `reportError` or else `console.error`.
- `package.json`: the `./session` export; `@nx-lang/ir-runtime` a peer (`workspace:^`) marked
  optional, and a dev dependency for the tests.
- Tests (`test/session.test.ts`, jsdom): all 68 session scripts of the 102 that have no
  `realizeItem`, `releaseItem`, `undoFlush` or `reload` step (544 steps) run on a `DomSink` and on
  the byte path with a `DomApplier`, with one generic factory for every external type, and the two
  containers are compared after the start and after every step (a failed step must fail the same
  way on both); the template clone count on the `rows` page with 1,000 rows (equal to
  `DomApplier`'s, under 10 built and 1,000 to 1,010 clones); text set in place with no mutation
  record and no text node created for an items hole of one text; one capture listener per event
  type and none on an element; a non-bubbling event on a descendant not delegated to a listening
  ancestor; `args` giving `null`; freed and reset contexts; a shared microtask flush; `"sync"`;
  a fuel failure of a flush reaching `onError` with the DOM kept; `console.error` under Node; a
  throwing factory breaking the session until `reset`; and a bundle of the root entry holding no
  `ir-runtime` module. `test/dom.test.ts` has the same delegation cases for `DomApplier`.
  `bench/jfb/app.test.mjs` runs the benchmark's app on the three NX paths (sdk-wasm, the byte
  path, `DomSink`) through every button and row click and requires the same DOM on all three after
  each, the rows keyed, and no factory `update` call.

**The gate app (13.1).** As the owner answered question 14: the `tbody` is intrinsic and NX's own
list ops place its rows. A create is one `LIST_SPLICE` of 1,000 nodes, update every 10th 100
`LIST_SET`s of a string (each a text node's `data` on `DomSink`), swap two `LIST_MOVE`s. `Rows` and
its `reconcile` are gone; `DataTable` (`external component <DataTable content body?:object+ emits
{ RowClicked ... } />`) makes the `table`, appends its content (the `tbody`) and takes every row's
click with one `listen`, whose `args` gives `null` for a click on no link; `Command` listens for
its button's click. Hyphenated attribute names have not landed, so the id is still read from the
first cell and the glyph has no `aria-hidden`. The byte-path and `DomSink` columns are now pages
holding one session for the whole page (`bench/jfb/nx/ts.js`, `sink.js`), flushing after each
dispatch, and run all nine rows; the first-build columns of part H are gone (the shown-session
rule of RF72 holds: every column keeps its session for the page's life). Part H's spike stays only
in the probe page, as the baseline the sink's own time is measured against.

**Sink time on create 1k (before and after).** The probe page builds `Main` with 1,000 host rows
into a detached container, 40 times after 5 warm-ups, with no sink, with part H's spike and with
`DomSink`, in one page (`createParts`; medians of each, the sink's own time its row less the
build's). Before part C2 (two harness passes at `3f90c149`): the spike 7.7 and 6.3 ms. After it
(three passes at `761620bb`): the spike 8.3, 8.1 and 7.1 ms, `DomSink` 6.3, 5.1 and 5.2 ms, so
about 2 ms (0.7 to 3.0 across the pairings, a fifth to a third of the spike's time) less on the
same page (RF83: paired by pass, 2.0, 3.0 and 1.9 ms; the review's two passes gave 1.2 and 2.1);
four more pages of an unminified build gave 6.6 / 5.9,
7.2 / 5.2, 6.6 / 4.7 and 9.0 / 6.8 ms. At 10,000 rows 75 to 97 ms for the spike and 54 to 78 for
`DomSink`. Against `DomApplier` with its batch (about 9 ms at 1k) `DomSink` saves about 4 ms. A
profile of the sink's build puts about 2.2 ms in `cloneNode` and 1.3 ms in `appendChild` (the
1,000 rows into one fragment), which the browser's DOM costs any app, and about 2.2 ms in the
sink's own JavaScript. C1 estimated 3 to 4 ms; this is the low end. (A first version made two
text nodes per row and removed the placeholders, because an items hole holds its text as a list
of one; the three passes before the fix are left out of the tables below.)

**The harness here (13.2's protocol, not its machine).** `bench-jfb.mjs --iterations 5 --memory
1`, three passes at `761620bb` (clean tree), headless Chromium 158.0.8127.88, this shared
container (4 cores of an Intel Xeon at 2.30 GHz); each cell the median of the passes' medians, ms,
with the passes' range. Indicative only: React's own create 1k moved from 61 to 96 ms across
iterations, and the D12 gate run waits for the quiet machine (open question 5).

| Row | React 19 | Solid | NX sdk-wasm + DomApplier | NX TS byte path + DomApplier | NX TS DomSink | DomSink / React | / Solid |
| --- | --- | --- | --- | --- | --- | --- | --- |
| create 1k | 83.5 (61.4-95.5) | 62.3 | 80.2 | 81.6 | 75.4 (71.1-79.6) | 0.90 | 1.21 |
| replace all 1k | 87.6 | 70.4 | 105.2 | 106.6 | 101.2 | 1.16 | 1.44 |
| update every 10th (4x) | 72.7 | 60.8 | 85.8 | 136.9 | 97.0 | 1.33 | 1.59 |
| select a row (4x) | 18.5 | 13.0 | 42.2 | 53.0 | 66.7 (43.3-66.7) | 3.60 | 5.11 |
| swap rows (4x) | 334.4 | 69.7 | 80.6 | 109.6 | 101.1 | 0.30 | 1.45 |
| remove a row (2x) | 42.4 | 40.9 | 46.0 | 62.1 | 75.3 (55.0-79.5) | 1.78 | 1.84 |
| create 10k | 840.6 | 643.1 | 919.5 | 888.9 | 890.1 | 1.06 | 1.38 |
| append 1k to 1k | 100.0 | 76.4 | 95.4 | 137.6 | 120.4 | 1.20 | 1.58 |
| clear 1k (4x) | 50.2 | 35.7 | 77.3 | 67.4 | 55.4 | 1.10 | 1.55 |
| geometric mean of the ratios | | | 1.03 / 1.52 | 1.22 / 1.81 | | 1.16 | 1.72 |
| memory after 1k, JS heap (MB) | 4.68 | 3.04 | 3.83 to 4.05 + 20.6 wasm | 7.05 | 6.62 | 1.41 | |
| `measureUserAgentSpecificMemory` (MB) | 4.92 to 5.03 | 3.15 to 3.19 | 4.08 to 4.13 | 7.56 to 7.64 | 7.05 to 7.17 | | |
| startup to first button (ms) | 46 to 57 | 30 to 35 | 211 to 242 | 59 to 65 | 70 to 77 | | |

Per pass, `DomSink`'s geometric mean was 1.07, 1.18 and 1.17 of React's and 1.57, 1.69 and 1.84 of
Solid's; the three passes before the text fix gave 1.21, 1.17, 1.21 and 1.52, 1.68, 1.67, and two
of their rows (select 55.1 against the byte path's 64.9, remove 68.9 against 76.0) came out the
other way round from these, which is the size of this container's noise on the small rows. Script
time, medians (ms): create 1k React 17.7, Solid 7.2, sdk-wasm 24.3, byte path 34.0, `DomSink`
24.1; update every 10th 13.5 / 3.9 / 31.3 / 71.7 / 53.1; select 7.7 / 2.2 / 29.9 / 40.7 / 49.7;
remove 3.9 / 1.1 / 8.5 / 21.5 / 22.3.

Against D12's gate, on this container: **gate 1** (geometric mean over Solid at most 1.35) is
missed at 1.72; **gate 2** (over React 19 at most 1.0) is missed at 1.16; **gate 3** (no row above
1.10x React) is met by swap (0.30); create 1k, create 10k (1.06 here, 0.91 to 0.99 in the review's
passes) and clear (1.10 here, 1.03 to 1.16) are within the noise of 1.10x on this container, not
decided; and it is missed by replace (1.16), update every 10th (1.33), select (3.6), remove (1.78) and append (1.20); **gate
4** (memory at most React's) is missed, 6.62 MB of JS heap against 4.68 (1.41x; it was 6.05 MB for
part H's first-build page, which held a session that had made one build and dispatched nothing).

*Create 1k (RF83).* The table's 0.90 rests on React's median of 83.5 ms in these passes (61.4 to
95.5); the review's two passes at `2938a4b3` gave React 74.1 and 63.9 ms against `DomSink`'s 75.8
and 83.5, ratios 1.02 and 1.31. Create 1k is about 1.0 to 1.3x React here, which is this
container's noise; the steadier reading is the script time, where `DomSink` spends 24 to 26 ms
against React's 13 to 18 for the same 1,000 rows laid out and painted the same way, so expect about
1.1 to 1.2x on a quiet machine. 13.2's run decides it.

*Where the remaining time is.* The rows that miss are the flushes, and their time is the engine's,
not the sink's: update every 10th is 100 `LIST_SET`s that set text in place, select two attribute
sets, swap two moves and remove one splice, yet their script is 53, 50 and 22 ms on `DomSink` (4x
and 2x slowdowns) against sdk-wasm's 31, 30 and 9 for the same ops through `DomApplier`, so the
sink's part of them is small and the time is the TypeScript engine's flush. C1's Node figures for
the same steps (7.9 ms for update every 10th, 4.85 for select, 3.65 for remove, no slowdown) times
the slowdowns are 32, 19 and 7 ms; the rest is the engine in the page after the benchmark's forced
collection, as C1's *Where the create-1k time goes* found for the build. A select re-runs every row's `row.id == selected` hole (D12
accepts it; a selector or D10's collection-granular invalidation is the fix), and every flush still
walks per-hole reader sets (D10's per-instance bitmask is moved to *Later*). The memory miss is the
live session's engine state (C1 measured 3.75 MB retained by the engine for 1,000 rows), with the
sink's records a small part of it (three records and two eight-slot arrays a row). Open question 16
stays as it stood: the owner decides gates 3 and 4 after 13.2's run on the quiet machine; this
container's numbers say the create rows are within the noise of the gate (create 1k likely about
1.1 to 1.2x React) and the flush rows are clearly above it.

**Sizes (13.3; minified with esbuild, gzip level 9, bytes).**

Every row is an entry bundled with what it imports (RF77: the first version of this table gave the
two `@nx-lang/ir-runtime` rows as the entry file minified alone, 157,986 / 50,967 and 174,396 /
56,561, which leaves out the root module, the reader and the evaluator, that the entry imports).

| Bundle | Before part C2 | After | After the review fixes (RF76 to RF81) |
| --- | --- | --- | --- |
| `@nx-lang/web` root entry | 32,543 / 10,726 | 33,253 / 10,957 (`listen` and its delegation) | 33,697 / 11,131 |
| `@nx-lang/web/session`, `@nx-lang/ir-runtime` left external | none | 17,390 / 6,045 | 18,021 / 6,307 |
| `@nx-lang/web/session` with `@nx-lang/ir-runtime` | none | 343,482 / 111,618 | 344,115 / 111,860 |
| `@nx-lang/ir-runtime/session` (guarded) | 326,750 / 106,266 | unchanged | unchanged |
| `@nx-lang/ir-runtime/session/metered` | 366,379 / 118,573 | unchanged | unchanged |
| The `DomSink` page of the harness (`nx-sink`, everything bundled) | 336,808 / 109,856 (spike) | 345,310 / 112,433 | 345,943 / 112,684 |
| The byte-path page (`nx-ts`) | 352,470 / 114,282 | 352,228 / 114,127 | 352,672 / 114,282 |

So a page that renders a session with `DomSink` carries about 344 KB minified, 112 KB gzipped, of
NX: the session runtime (327 / 106) and the sink with `mountSession` (18 / 6); the harness's page
adds its app's factories.

**Deviations.**

- `listen`'s `args` may give `null` to send nothing for an event (D11 and the `dom-applier` delta
  say so now): one `listen` on the table has to ignore clicks on no link, which a factory with its
  own listener did by returning early.
- `DomSink` hands `dispatchActions` an int argument as a number (a host value holds ints as
  numbers, and a `bigint` is refused with `nx-ir-dispatch`); one beyond the safe integers is left a
  `bigint`, so the session refuses it rather than receive it rounded. A factory still passes ints
  as `bigint`, as to `DomApplier`.
- `mountSession` does not flush after a dispatch that threw (it changed nothing), and an
  `onDispatched` that throws goes to `onError`.
- Additions beyond D11: `DomSink.connect` (how `mountSession` gives it the session), `dispose`,
  `domOf`, `listenedTypes` (also on `DomApplier`), `writing` and `stats.textsInPlace`.
- The equivalence test runs each script's dispatches through `dispatchActions` on both sessions,
  and through bytes for a step that names an epoch, with one generic factory; it compares after
  every step, a superset of "after every flush and reset".
- Part H's first-build pages and the spike's column are replaced by session pages; the spike is
  kept in the probe page only.

**Fixes of the part C2 review (RF76 to RF83).** The owner's answers to the review's questions are
in D11 (*Teardown*, *Dispatch from `update`*, *A `dispose` that throws*, *Delegation limits*).

- RF76: `mountSession` returns `NxMount` (`{ session, unmount(), [Symbol.dispose] }`);
  `DomSink.dispose()` now also removes the delegated listeners (`Delegation.dispose()`) and
  disconnects the dispatches; a failed start disposes its views. The `console.error` test, which
  relied on a click after `session.dispose()` failing, now uses a fuel failure; new tests cover
  `unmount` (each view disposed once, container empty, no dispatch or report after it, a queued
  flush cancelled, idempotent), one listener set after a remount, and a failed start.
- RF79: `DomSink.end()` and `DomApplier`'s batch take the dirty set before the `update` loop;
  `mountSession` flushes again after a flush instead of inside it. Tested under both modes on the
  `rows` page with a row command whose `update` dispatches an append: one `update`, no nested
  flush, six rows.
- RF81: `clear()` in both classes empties its tables first, disposes from a copy past a throwing
  `dispose`, empties the container, and reports the first error to the new `onError` option.
  Tested in both (`test/dom.test.ts`, `test/session.test.ts`).
- RF80: `Delegation` walks `event.composedPath()` (an open shadow root's element is found; tested
  in jsdom with an element outside the container sending nothing); the README and D11 give the
  limits and both orders of the default flush against the element's own listeners, which
  `test/browser/delegation-order.test.mjs` checks in Chromium through playwright-core (a click
  through the page's input: delegated, flush, own; `element.click()`: delegated, own, flush). It
  runs in `pnpm test` and in CI's `dom-performance` job, skipped without Chromium.
- RF78: the equivalence test compares `structure()` (`test/structure.ts`): one line a node, with
  each element's namespace, sorted attributes and form properties, and each text node and comment
  on its own. `test/equivalence.test.ts` adds programs compiled with the SDK (skipped without its
  build, failing under CI): SVG, `input` / `select` / `option` / `textarea` properties, a
  sole-content hole cycling through text, an element, an int and the empty string, a hole that
  shows nothing, and two list holes with static content between them in one parent, compared after
  every argument change and a reset; and a test that the dump tells apart what `innerHTML` does
  not (split text, namespace, a typed `value`). No difference was found.
- RF77: the size table above gives bundled entries.
- RF82: the harness's markdown report, under its main table when an NX column ran, and the README
  say that `DataTable`'s `args` reads the row id from the first cell and the kind of click from
  the link's class in app code, upstream's manual-event-delegation note.

### As built (gate run, task 13.2)

The gate ran on the owner's Mac (Apple M6, 12 cores, 24 GB; kernel release `darwin 27.0.0`, as
the JSON's `machine.platform` gives it; headless Chromium 156.0.8078.4; Node 22.24.0) on AC
power, five full runs, 2026-12-10 23:52 to 2026-12-11 01:26 ET, at 0b8de718:
`packages/web/bench/jfb/results/2026-12-11.json` (its `dirty` flag comes from untracked
`.fseventsd/` and `.pnpm-store/` folders at the clone's root; no tracked file differed). The
window and the cause of the flag were noted at the run and are not in the JSON.
Median ms from click to paint, the median of the five runs:

| Row | React 19 | Solid | `DomSink` | / React | / Solid |
| --- | --- | --- | --- | --- | --- |
| create 1k rows | 19.9 | 17.8 | 23.4 | 1.17 | 1.31 |
| replace all 1k rows | 22.2 | 17.9 | 25.8 | 1.16 | 1.44 |
| update every 10th (4x) | 12.4 | 23.3 | 24.6 | 1.98 | 1.06 |
| select a row (4x) | 9.1 | 9.0 | 12.8 | 1.40 | 1.42 |
| swap rows (4x) | 70.5 | 21.5 | 25.2 | 0.36 | 1.17 |
| remove a row (2x) | 14.9 | 14.4 | 14.0 | 0.94 | 0.97 |
| create 10k rows | 267.8 | 176.7 | 231.5 | 0.86 | 1.31 |
| append 1k to 1k | 22.1 | 20.1 | 26.5 | 1.20 | 1.32 |
| clear 1k rows (4x) | 12.8 | 9.0 | 14.6 | 1.14 | 1.62 |
| JS heap after 1k rows (MB) | 4.65 | 3.02 | 6.59 | | |

Gates, on `DomSink`: gate 1 (geometric mean at most 1.35x Solid) passes at 1.28x; gate 2 (at
most 1.0x React) misses at 1.05x; gate 3 (no row above 1.10x React) misses on create 1k,
replace, update every 10th, select, append and clear; gate 4 (memory at most React's) misses at
6.59 MB against 4.65. The other columns are in the JSON: `DomApplier` over `sdk-wasm` is the
fastest NX column on update every 10th (1.40x React) and select (0.99x), which places the
misses there in the TypeScript engine's flush rather than in the sink. The engine-only figure
of D13 (the `rows` page of 1,000 rows built in the page) is 7.9 ms against React's 4.8 ms of
script, so its half-of-React target (2.4 ms) is missed; it is a tracked figure, not a gate.
Question 16 holds the owner's decision on the misses.

### D16. Part C3: the speed work the gate run asked for

The owner chose (2026-12-11, open question 16) to close the gate's misses in this change rather
than accept them. The gate run (*As built (gate run, task 13.2)*) puts the script time inside
each row, `DomSink` against React 19, at: update every 10th 15.3 against 2.9 ms, select 10.5
against 1.6, create 1k 7.9 against 4.8, replace 11.0 against 7.6, append 9.8 against 5.0 and
clear 13.3 against 11.2; the JS heap after 1,000 rows is 6.59 MB against 4.65. Rust's engine on
`sdk-wasm` already runs update every 10th at 1.40x and select at 0.99x React, so the flush gap is
in the TypeScript engine, not in the design.

Part C3 has four items, profiled before any code is written (a CPU profile of each missing row
under the harness's slowdowns and a heap snapshot of the live session of 1,000 rows), in this
order:

1. **Flush cost per changed row** (update every 10th, clear): find and remove the work the
   TypeScript flush does that Rust's does not.
2. **Select touches only what changes:** a selection change should cost two rows, not 1,000, by
   a selector-like variant or D10's per-instance dirty bitmask.
3. **Per-row build and teardown** (create, replace, append, clear): engine work and allocation
   per row; needed for gate 3, which allows no row above 1.10x React.
4. **Retained memory per row**, aimed at the retainers the heap snapshot names (gate 4).

**Conformance.** D10's rule holds: batches, fuel, meter counts and failures stay what Rust
writes, and the conformance, script and stress-replay runs are the test. A variant that would
change them (a selector that skips holes changes fuel; a bitmask can change the order of a
batch's ops) either keeps the observable counts exactly (for example by charging the fuel of a
skipped hole) or changes Rust in the same part, with the goldens regenerated and the reason in
*As built (part C3)*; the two runtimes never disagree at a commit.

**Stop rule.** After part C3 the gate is run again on the owner's Mac. A gate that still misses is
put to the owner to accept in writing in *As built*; there is no part C4.

### As built (part C3)

Part C3 changed the TypeScript engine only. The Rust runtime, the op format, the fuel rules and
every committed golden are as they were; one session script was added (below). Commits 7c582e09
to 2b465658 on the part's branch. All figures here are from the development container (x86-64
Linux, Node 22, headless Chromium), which is slower and noisier than the gate machine: they rank
the changes and do not stand in for the gate run of task 14.8.

**Profile first (14.1).** Engine steps in Node over the benchmark app with a sink that does
nothing, and CPU profiles and heap snapshots of the page itself:

- *The page runs near baseline-tier speed.* A benchmark row runs each code path a few times, so
  little of the engine is optimized when it is measured. Node with `--no-opt --no-maglev` gives
  the page's proportions (create 1k about 44 ms there against 9 ms warm), and both are reported.
- *Update every 10th* spent about half in the dispatch and half in the flush. The dispatch
  normalized the 1,000 rows three times (the handler's result, the update's field, the state
  cell), each pass making new records, so every later comparison was structural. The flush's
  loop built three signature strings per row, cloned every row to write its key, and filled two
  maps, before the three reruns of each changed row.
- *Select* wrote one state cell with 1,000 readers: a sorted copy of the reader set, about six
  journal records per reader, then a visit of about five slots per row and 1,000 reruns of
  `row.id == selected`, of which two change.
- *Create, replace and append* have no single hot spot: per-row slot records, reader sets, the
  scope walk of every exact read and the sink's node construction. *Clear* in the page is 46%
  the sink's `listSplice` (the DOM removal itself), which the engine cannot reduce.
- *Heap.* With 1,000 rows the page holds about 6.6 MB against React's 4.7. About 1.3 MB of the
  gap is compiled code (2.09 MB against 0.81: 582 functions' code, none dominant) and is there
  with no rows at all (3.3 MB against 2.3 empty). The rows cost about 3.5 KB each against
  React's 2.3 to 2.5: five block slots (about 410 B), their arrays (about 780 B), three sink
  node records, three computation records, leaf contents, the fragment, the instance, the row,
  and reader sets.

**What changed.**

1. *Settled values are not normalized again* (`evaluate.ts`). A record or list that
   normalization produced for a declaration is noted in a weak map and returned as it is when it
   is normalized for the same declaration again. Unchanged rows keep their identity through a
   dispatch, so the flush compares them by reference. Applies only with no operation budget
   (`remaining === Infinity`), where normalization charges nothing.
2. *A loop that keeps its rows writes only the items that changed* (`flush.ts`, `rerunFor`).
   When the new list has the same keys in the same order, the loop writes each item cell and
   nothing else: no signature strings, no key maps, no row clone. Other shapes use maps keyed by
   the plain key value where the keys are scalars.
3. *A run that gives what it holds is charged, not made* (14.3; `flush.ts` `runsToSame`,
   `chargeDeferred`; `journal.ts` `defer`). When a write reaches a clean computation that is the
   exact read of an `if` or of a one-item inline leaf, the engine evaluates that read over the
   old and the new value. If both give what the block holds, the computation is not marked: it
   is noted as owed a run, and the flush charges one `holeRun` at its site after the visit. Fuel,
   meter counts and the batch are exactly those of the mark. This is the selector-like variant of
   D16: a selection change marks the two rows that change, and the other 998 cost one closure
   call each at the write and one fuel unit at the flush.
4. *Readers are short lists* (`live.ts`). A cell's readers and a slot's watchers are an
   exact-size array up to eight entries and a set beyond, which removes a `Set` and its boxed
   numbers from almost every cell.
5. *Smaller per-row work*: an exact read binds only the slots it names and stops walking scopes
   once they are bound; one-item leaves and scalar holds skip the general paths; a flat record's
   dispatch levels need no map; a loop key that only reads the loop's item (`row.id`) runs as an
   exact read rather than through the interpreter.

**Why Rust did not change (14.6).** Deferral is the one change that touches what D10 pins, and it
keeps the counts rather than changing them: the charge is made at the same site, and the run it
replaces would have written nothing. Two cases need care, and both fall back to making the runs:

- *Failure order.* Rust spends a deferred run's fuel where the tree reaches it; the TypeScript
  flush spends it at the end. A flush that succeeds cannot tell. One that fails may fail
  elsewhere, so a flush or reset that deferred any run (before it or while it ran) and failed
  with a program failure is run once more over a new fork with every owed run marked and no
  deferral, and that result is the call's (`session.ts`, `#updated`).
- *Realized items.* An item's content fails by itself with the fuel spent when it is reached, so
  a flush over a session that holds a realized item defers nothing.

The first version missed deferrals made by the flush's own writes (a loop writing a row it
keeps): it did not retry such a flush, and the retry still deferred. No test told the two apart;
2b465658 fixes it. Checks, all passing at the last commit: `cargo test -p nx-ir-runtime --test
session_scripts` in both builds; `cargo test -p nx-codegen --test cost_differential`;
`cargo test -p nx-value-stream`; the runtime's `pnpm test` (session scripts, render-once
records, limit probes, session API and audit); the stress replay of 408 Rust-emitted scripts
(58,806 steps; three stop at the expected `maxStackBytes` difference); and `packages/web`'s
tests. The committed scripts and the stress replay both take the retry path (17 and 18 retries
over the three runs each test makes of a script). The new
script `rows/main.nx--Page.deferred-fuel` (goldens written by the Rust runtime) updates rows
whose ids are deferred reads and fails two flushes under `maxFuel`. A flush whose first attempt
and retry give different results needs a deferred run that the flush visits before a failure of
any kind, and the order that matters is the order a flush visits an instance's holes, the
template's hole order, which is not source order. `session-audit/main.nx--Owed` is that case
(RF90): twenty `if sel == n` holes are visited before a branch that fails with
`nx-ir-duplicate-key`. Rust fails the flush with `maxFuel` up to 116 and with the repeated key
from 117; the first attempt of the TypeScript flush meets the repeated key from 97, with twenty
runs owed. The scripts `Owed.fuel-96`, `fuel-97`, `fuel-116` and `fuel-117` are one each side of
both edges, and with the retry removed `fuel-97` and `fuel-116` fail.

*After the review of part C3.* `levelsOf` gave a record of scalars one level without looking at
the depth of its fields, so a dispatch Rust refuses with `maxValueNesting` was taken (RF89). The
shortcut now answers what the walk answers, two levels and the check one level down, or one level
for a record with no field, and `session-audit/main.nx--Linked.nesting` pins the boundary: 255
taps are taken and the 256th is refused. Its script raises `maxStackBytes`, and
`tests/session_scripts.rs` runs the scripts on a thread with a 64 MiB stack, since the Rust
dispatch of a 255-level value needs more than the default budget and a test thread give. Undoing
a `charged` journal record now copies its set, so a copy of a session shares no set of owed runs
with the session (RF91).

**Numbers (14.7).** Engine steps in Node, ms, the least of 100 rounds warm and of 30 rounds with
`--no-opt --no-maglev`, 3501f5e3 (before) against 2b465658:

| Step | Warm before | Warm after | Cold-tier before | Cold-tier after |
| --- | --- | --- | --- | --- |
| create 1k | 8.7 | 5.8 | 43.7 | 40.6 |
| replace 1k | 11.1 | 8.8 | 57.1 | 64.5 |
| update every 10th | 3.3 | 1.6 | 16.6 | 6.7 |
| select | 2.95 | 0.55 | 14.0 | 1.75 |
| swap | 3.3 | 1.6 | 19.9 | 12.9 |
| remove | 2.3 | 1.25 | 12.4 | 5.7 |
| append 1k | 10.7 | 8.7 | 57.0 | 47.3 |
| clear | 1.9 | 1.9 | 9.9 | 10.4 |
| create 10k | 129 | 108 | 622 | 483 |

The cold-tier replace and clear figures are within the run-to-run spread of this machine (about
10%). An indicative harness pass (`bench-jfb.mjs`, React 19 and `DomSink`, median ms; before: 6
iterations at 3501f5e3; after: 10 iterations at 2b465658; the machine ran about a third slower
during the second pass, as React's own columns show, so the ratios are the comparison):

| Row | Total before (React / sink / ratio) | Total after | Script before | Script after |
| --- | --- | --- | --- | --- |
| create 1k | 72.0 / 78.6 / 1.09 | 98.4 / 111.2 / 1.13 | 15.9 / 26.8 | 22.0 / 34.4 |
| replace 1k | 86.8 / 100.9 / 1.16 | 110.6 / 118.5 / 1.07 | 27.6 / 40.8 | 36.8 / 46.9 |
| update every 10th | 61.3 / 106.8 / 1.74 | 71.8 / 92.6 / 1.29 | 12.4 / 62.5 | 15.2 / 33.0 |
| select | 19.0 / 56.5 / 2.97 | 18.6 / 23.0 / 1.24 | 8.1 / 43.7 | 7.8 / 12.3 |
| swap | 307.1 / 107.9 / 0.35 | 336.2 / 83.1 / 0.25 | 50.1 / 51.4 | 54.8 / 25.4 |
| remove | 45.1 / 62.3 / 1.38 | 45.5 / 50.4 / 1.11 | 3.9 / 22.5 | 3.9 / 10.6 |
| create 10k | 861.3 / 901.6 / 1.05 | 856.3 / 855.4 / 1.00 | 224.6 / 253.4 | 237.8 / 236.3 |
| append 1k | 95.0 / 105.2 / 1.11 | 89.4 / 103.8 / 1.16 | 22.9 / 37.0 | 18.7 / 32.3 |
| clear | 51.6 / 58.6 / 1.14 | 52.8 / 56.2 / 1.06 | 45.7 / 51.9 | 46.2 / 50.4 |

JS heap after 1,000 rows: 6.63 MB before, 6.57 after, React 4.68.

**What this leaves for the gate run (14.8).** On this machine the geometric mean of the nine
ratios falls from about 1.17 to about 0.95, so gate 2 is likely met. Gate 3 is likely still
missed on update every 10th and select, and create 1k, append and remove sit at or just above
1.10 here. Gate 4 is missed by about the same margin as before: the per-row saving from reader
lists is small against a gap that is two thirds compiled code and one third slot records.

Not done, with the reason:

- *Per-row build (14.4).* The warm figures improved by a fifth to a third, the cold-tier ones
  that the page runs at by under a tenth. What remains is spread over slot construction, the
  journal and the sink; no change tried moved it further without a different live-tree layout.
- *Memory (14.5).* Meeting React needs both fewer bytes of code (the engine's interpreter and
  validators are in the page) and a packed row representation (D10's typed-array tree), which is
  a redesign of `live.ts` and of the rollback that reads it, not a variant.
- *Update every 10th.* The remaining script time is mostly the stage-1 interpreter running the
  handler's 1,000-iteration loop and the loop's keys in a cold tier. Compiled handler bodies
  (stage 5) would address it and are outside this change.
- *D10's dirty bitmask* was not needed for select once deferral was in, and was not built.
- *The sink* was left as it is: resolving a template's node wrappers lazily was considered and
  rejected, because a wrapper made late would need the positions of siblings that list ops may
  have moved.

### As built (gate re-run after part C3, task 14.8)

Run on the owner's Mac at 765e9297, five full runs, 2026-12-11:
`packages/web/bench/jfb/results/2026-12-11-2.json`. The machine, browser and Node are those of task
13.2, on a newer OS build (the JSON's `machine.platform`, the kernel release, is `darwin 27.2.0`
against `darwin 27.0.0`). React's and Solid's own times moved by up to 6% between the two runs, so
the ratios of each run stand and absolute ms are not comparable across the runs. Median ms from
click to paint; script ms in brackets:

| Row | React 19 | Solid | `DomSink` | / React (13.2) | / React (now) |
| --- | --- | --- | --- | --- | --- |
| create 1k rows | 19.9 [4.8] | 17.8 | 21.9 [6.9] | 1.17 | 1.11 |
| replace all 1k rows | 21.1 [7.2] | 17.5 | 24.1 [9.5] | 1.16 | 1.14 |
| update every 10th (4x) | 12.3 [2.8] | 22.9 | 15.5 [7.0] | 1.98 | 1.26 |
| select a row (4x) | 8.9 [1.5] | 9.7 | 9.5 [2.6] | 1.40 | 1.06 |
| swap rows (4x) | 66.4 [13.4] | 21.3 | 17.0 [6.9] | 0.36 | 0.26 |
| remove a row (2x) | 14.2 [0.9] | 14.2 | 16.4 [3.0] | 0.94 | 1.15 |
| create 10k rows | 256.2 [106.3] | 167.5 | 207.8 [57.8] | 0.86 | 0.81 |
| append 1k to 1k | 21.2 [4.9] | 19.7 | 23.9 [7.8] | 1.20 | 1.13 |
| clear 1k rows (4x) | 12.3 [10.7] | 9.1 | 12.4 [11.3] | 1.14 | 1.00 |
| JS heap after 1k rows (MB) | 4.65 | 3.02 | 6.53 | | |

Gate 1 passes at 1.09x Solid (1.28 before part C3) and gate 2 at 0.92x React (1.05). Gate 3 misses
on five rows, from 1.11x (create 1k) to 1.26x (update every 10th). Gate 4 misses at 6.53 MB against
4.65 (6.59 before part C3). On four of the five rows the gap is script time in the engine; remove
is the exception (below). For memory, *As built (part C3)* names two things, and gate 4 needs
both: less engine code in the page and a packed live tree (D10's typed-array live tree). D13's
engine-only build of the `rows` page is 6.0 ms against the 2.4 ms target. By D16's stop rule these
misses went to the owner, who accepted them (open question 16).

**Remove a row got slower in total with less script (RF94).** This section first called remove's
move from 0.94 to 1.15x run-to-run noise and quoted 11.8 to 17.0 ms, which are the least and
greatest of the 75 iterations. It is not noise. The five run medians of `DomSink` are 15.60, 14.01,
13.91, 14.03 and 13.96 ms in the 13.2 run and 16.45, 16.34, 16.40, 16.37 and 16.23 in the re-run;
React's are 16.16, 14.59, 14.71, 15.00 and 14.94, then 14.17, 14.06, 14.24, 14.27 and 14.06. So
`DomSink`'s total rose by 2.4 ms while its script fell by 2.7 ms (5.7 to 3.0), and the TypeScript
byte path moved the same way (14.1 to 16.7 ms, script 5.6 to 2.8); `sdk-wasm` did not (16.7 to
16.1).

What was found, in the development container (headless Chromium 158.0.8127.88, 4 cores), 0b8de718
against the head of part C3, each in its own tree and build:

- *The engine and the sink do less and move nothing.* Three runs of 15 iterations of the row:
  `DomSink` 65.4 to 53.8 ms (script 21.1 to 10.4), the byte path 65.8 to 54.0 (21.4 to 9.9), React
  46.0 and 45.7; 1.42x React before and 1.18x after. The trace's parts are the same in both
  builds: style 4.7 and 4.7 ms, layout 11.0 and 10.9, pre-paint 17.0 and 16.6, paint and commit
  7.5 and 7.1, collections 2.4 and 1.2 (all inside the click), and no time without a task. In
  neither build does a timer, a microtask, a function call or a collection run between the end of
  the click and the commit: the click's task ends with a style, layout and pre-paint pass that
  Chromium forces (the row under the pointer is gone), and the next task is the frame. The batches
  are byte-identical by the conformance runs and `packages/web` did not change, so the DOM work
  is the same work.
- *Where the frame does not wait, less script is less total.* In the container the work after the
  click outlasts the frame interval, the frame is already owed when the click's task ends, and it
  starts at once: the total is script plus a constant. That is the 11.6 ms gained above.
- *Where the frame waits, the total is set by the frame's slot, not by the script.* With the rows
  past the 100th hidden and no slowdown, so that the click's work ends before the next frame tick
  (as the Mac's totals of 14 to 17 ms suggest it does there), the frame starts at the tick that
  follows Playwright's last `requestAnimationFrame` before the click (about 16.7 ms after it) or,
  in some iterations, about 6 ms later still. On React's page with a busy loop added to the click:
  with 0 ms added the row takes 11.9 ms (7 to 18, in two groups), with 2 ms added 10.0 ms (9 to
  12), and from 4 ms added it is script plus 5.6 ms. More script gave a shorter total. In that
  setting React (1.5 ms of script, 3.0 ms with no task) measures 14.7 to 15.0 ms, `DomSink` at
  0b8de718 14.6 ms (script 9.6, none idle) and at the head 11.6 ms (script 4.8, 1.6 idle): the
  ratio to React there says where each page's click ended against the tick.
- *The Mac's figures fit that shape.* In the 13.2 run the byte path and `sdk-wasm` columns fall in
  groups about 4 to 6 ms apart, and the other columns have a few iterations at that distance:
  `DomSink` at 14 ms with 4 of 75 iterations at 18 to 21, the byte path at 14 with 11 at 19 to 21,
  `sdk-wasm` at 16 to 17 with 9 at 12 to 13 and 7 at 19, React at 14 to 15 with 3 at 11 to 12 and 4
  at 18 to 20. In the re-run `DomSink` is at 16 to 17 with one iteration at 11.8 and the byte path
  with one at 12.6. Total less script is 13.3 to 14.2 ms in every column of both runs but two, the
  TypeScript columns of the 13.2 run, where it is 8.3 and 8.6 ms: at 5.7 ms of script they finished
  in an earlier slot than a page with 0.3 to 3 ms of script did, and at 3.0 ms they no longer do.

So the likely cause, not reproduced on the Mac, is in the measure as upstream takes it (click to the
end of the commit) rather than in the engine or the sink; it is to be confirmed on the Mac with
`parts`. Nothing in part C3 is to be undone for it. What is not shown is the Mac's own trace, so
which tick or deadline the 13.2 run's TypeScript columns met is inferred from its totals and from
the container, not seen. To settle it the harness now records each row's `parts` (style, layout,
pre-paint, paint, collections, and `idle`, the time from click to commit in which the main thread
ran no task) and keeps traces with `--traces <dir>`. The expected reading on the Mac: remove's
`parts` equal in both builds but for `idle`, or the frame starting later after the same work. If
that reading holds, the 1.15x is a figure of this harness on this machine at this script time, and
the row's script (3.0 ms against React's 0.9) is the part of it the engine owns.

## Risks / Trade-offs

- **Byte parity over many flushes is harder than for one build.** List-op choice, frees, string
  reuse and token retirement all show in bytes. → The scripts pin each; the stress run finds what
  they miss; the runner reports the first differing byte.
- **Copy-on-write in JavaScript.** Shallow slot copies and page copies cost more in V8 than a
  pointer copy does in Rust, and a missed write barrier corrupts `flushed` silently. → Every write
  goes through `writable`; comparing `$session.dump` after every failed step in the scripts and
  the stress replay with the state D5 expects catches a missed barrier; the update rows measure the cost.
- **The in-flight check changes where some calls fail.** A flush that replaces content close to the
  limit may now fail where it succeeded, because it builds before it drops. → The engine's order is
  pinned and shared; the peak pairs pin it; open question 2.
- **A sink that throws leaves its output part-applied.** → The session is broken until `reset`
  (D4), as `DomApplier` is.
- **The DOM sink diverges from `DomApplier`.** → DOM equivalence after every flush, every script.
- **The gate may not be met, the create rows first.** React 19 and Solid are mature; NX pays for
  per-hole tracking, and stage 1's first build of 1,000 rows already takes 35 ms. → Part H measures
  the create rows on a `DomSink` prototype before the port, and the owner decides then (D12).
- **Size.** The guarded `session` bundle roughly doubles. → Reported; open question 9.
- **Two sinks, two paths.** → One op log, one commit, one replay loop; each sink only interprets
  ops.

## Migration Plan

Nothing moves. `startSession` and `@nx-lang/web/session` are new. `renderOnce` returns the same
values; its only behavior change is that it no longer fails with `maxBatchCells`. The memory guard
changes the limit a runaway build names, in both runtimes; part A's PR states it as a breaking
change, and goldens are regenerated by the Rust runner. The repository's one changelog,
`src/vscode/CHANGELOG.md`, is written per release and records runtime changes, breaking ones
included, under the release's version (as 0.13.0's "Reactive sessions" does); the release that
ships this change adds its entry then, so no part writes one.

## Open Questions

Each answer is a recommendation for the owner. Those marked *thread decision* were settled in the
review thread and wait for the owner's confirmation.

1. **`maxLiveItems`: a new limit, or rows and items counted into `maxLiveNodes`?** Counting into
   `maxLiveNodes` would change the live-node counts every golden records and the meaning hosts know.
   **Recommended:** a new limit, `maxLiveItems`, default 4,000,000, counting rows and leaf items
   (a value hole's items among them) as D9 defines them (a million rows of three single-value
   leaves).
2. **The in-flight check counts the peak within a call.** Rust builds before it drops
   (`flush.rs:541-558`, `801-803`), so a flush that replaces all rows needs the old rows' and the
   new rows' nodes at once: the usable size of a page that is replaced whole is half the limit.
   **Recommended:** accept it; the limit is a memory bound and the peak is what memory sees. The
   peak pairs (D14) pin both sides.
3. **Where `DomSink` lives.** `@nx-lang/web/session` (with a peer on `ir-runtime` that entry
   requires, optional for the package) or `@nx-lang/ir-runtime/dom`. **Recommended:**
   `@nx-lang/web/session`, beside `DomApplier`, whose setters it shares.
4. **`undoFlush` now or in stage 4?** It is part of `NxSession` and, with D5's snapshots, is the
   undo slot Rust keeps plus the journal's last segment; three scripts use it, with 4 undo steps
   before any reload. **Recommended:** now, on the byte path only, in part B3.
5. **Which machine judges the gate?** **Recommended:** a quiet machine the owner names (a
   self-hosted runner or a workstation with frequency scaling off), with D12's protocol (five full
   runs, the median of medians); CI's job stays report-only.
6. **Intrinsic elements with event handlers** (`<button onClick=...>`), so that a page needs no
   external factory for a click. **Recommended:** not in this change; factories with delegation
   cover the benchmark, and it is a language change for its own proposal. The benchmark's
   `tbody` and top-bar buttons are then built by factories, with the rows' clicks delegated to the
   `tbody`, which the report states (D12).
7. **A list computed as a value (RF37).** **Recommended:** leave it bounded by `maxRangeLength` and
   the fuel; consider a `maxListLength` on the evaluator in a later change. The items a value hole
   places are leaf items and are counted by `maxLiveItems` (D9).
8. **Rust's `render_once` drops the `maxBatchCells` check too.** **Recommended:** yes, so the two
   runtimes' records agree; no record fails with it today.
9. **A size budget for the `session` bundle.** **Recommended:** report only in this stage; set a
   budget after stage 5, when generated hole bodies move code out of the engine.
10. **The gate thresholds** (D12). **Recommended:** as written, with D12's rule for a miss decided
    now: the change stays open until the owner accepts a miss in writing in *As built*. The
    per-row 1.10 and the memory rule are the likeliest to miss; part H's spike is the checkpoint
    for the create rows, before the port.
11. **Is a TypeScript session cloneable for tests?** *Thread decision.* **Recommended:** follow
    Rust's mechanism (copy-on-write snapshots of the live tree, journaled tables and marks, D5),
    and give the package's tests `$session.clone`, `dump` and `setLimits` in the metered entry,
    not in the public API.
12. **May the NX benchmark app take row data from the host?** *Thread decision.*
    **Recommended:** yes, as js-framework-benchmark's apps build their data in JavaScript; row
    rendering, keys and every update go through NX (D12).
13. **Is `DomSink` required if the byte path and `DomApplier` already meet the gate?** *Thread
    decision.* **Recommended:** `DomSink` is required in this stage regardless; the byte path with
    `DomApplier` stays a column of every report, so its gain is known (D12).
14. **May the gate run's NX app keep the hand-written `reconcile` in its `Rows` factory?** Part H's
    app places the tbody's rows with benchmark code written for these nine rows, with a clear and
    a whole-replace fast path (*As built (part H)*), so the NX columns time that code, not the
    package's list ops, on six of the nine rows. **Recommended:** no. For part C2's gate run the
    `tr`s are children of an intrinsic `tbody`, placed by NX's own list ops (`DomSink`, and
    `DomApplier` in its column), with the rows' clicks taken by a listener on a factory around the
    table; the factory's `reconcile` stays only in a comparison column, if at all. Part H's app is
    not rewritten before the owner answers. *Owner decision (2026-12-10): no, as recommended.*
15. **Which measurement do D13's `renderOnce` / `evaluateFunction` gates read (RF71, RF73)?** The
    harness's table times each call alone in an isolate of its own; `bench/run.mjs --interleave`
    times the two in turn in one isolate. `evaluateFunction` alone runs about twice as fast as it
    does in an isolate that has run the session engine, so the two readings differ by that much on
    small roots: `question-flow` 2.41x alone and 1.52 to 1.67x interleaved (gate 2.0x),
    `components` 6.7 to 7.9x alone and 3.5 to 5.4x interleaved over 14 runs (gate 4x). **Recommended:** the
    interleaved mode, the median of 5 isolates: a host that renders has loaded and run both, the
    stage 1 figures the gates were set from were taken that way, and it is now reproducible from
    the repository. On it `components` straddles the gate on a shared machine: `root` was 3.97 to
    5.37x and above 4x in 11 of 14 runs, `labels` 3.5 to 4.55x (RF74), which question 16 covers.
    Choosing this reading does not by itself meet the `components` gate.
16. **Are part C1's misses accepted (RF71, RF72)?** D12's rule keeps the change open until the
    owner accepts a miss in writing in *As built*. *Owner decisions (2026-12-11): first not accepted,
    and part C3 (D16) worked on gates 2, 3 and 4; after the re-run (As built (gate re-run after part
    C3, task 14.8)) the owner accepted the remaining misses in writing: gate 3 (five rows at 1.11 to
    1.26x React), gate 4 (6.53 MB against 4.65) and D13's tracked figures, read as question 15
    recommends. The follow-ups, each under D10's *Later*: a lean session in which stateless
    components keep no instance (a specification change in both runtimes, because fuel changes);
    for gate 4, D10's packed live tree together with less engine code in the page, since the tree
    alone does not meet it; and compiled handler bodies (stage 5). The acceptance read remove's
    1.15x as run-to-run noise, which it is not: As built (gate re-run after part C3, task 14.8)
    now gives a likely cause (RF94), not yet confirmed on the Mac, for the owner to read.* The
    misses, with their numbers in *As built (part C1)*:
    - *Gate 3 on create 1k:* the spike is about 1.23x React 19 (89.2 ms to 72.4; script 33.7 ms to
      15.4) once the bench pages keep their session alive, 1.42x before. *Where the create-1k time
      goes* has the parts and the three items (engine work per row, the sink, allocation) that
      together might reach 1.10x; none is cheap, and the remaining seven rows are not measurable
      before part C2.
    - *Gate 4 on the JS heap:* 6.05 MB with the session of 1,000 rows alive against React's 4.68.
      The 4.10 MB reported before was of a page that had disposed its session.
    - *D13:* on the harness's isolated steps `question-flow` (2.41x) and `components` (6.7 to
      7.9x) are above their gates; interleaved, `components` straddles its gate (`root` 3.97 to 5.37x,
      above 4x in 11 of 14 runs; `labels` 3.5 to 4.55x). The tracked `rows`
      figures (a first build in the page at half React's script, a select under 0.15 ms) are
      missed and are not gates.
    - *Task 11.1's per-instance bitmask* was not built and is moved to D10's *Later*.

    *Part C2's indicative passes on the shared container* (*As built (part C2)*): `DomSink` at
    1.16x React and 1.72x Solid by geometric mean, create 1k about 1.0 to 1.3x React (noise;
    expect about 1.1 to 1.2x on a quiet machine, RF83), the flush rows
    (update every 10th 1.33x, select 3.6x, remove 1.78x) above gate 3 on the engine's flush time,
    and 6.62 MB of JS heap against React's 4.68.

    **Recommended:** accept the D13 reading of question 15 and the move of the bitmask; decide
    gate 3 and gate 4 after part C2's gate run on the quiet machine, where all nine rows and a
    session's real memory exist, with the three items of *Where the create-1k time goes* as the
    work to schedule if they still miss.
