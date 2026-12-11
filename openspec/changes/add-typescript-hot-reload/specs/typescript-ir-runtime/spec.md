## ADDED Requirements

### Requirement: The TypeScript session reloads a new program as the Rust session does
The TypeScript session's `reload` SHALL meet `reactive-runtime`'s requirements "A session reloads a
new program and writes a reset batch", "A reload keeps a component's state when its state
declaration is unchanged", "A reload reports every instance that started over" and "A failed reload
changes nothing", and the reload half of "A session undoes its last flush", with the batch bytes,
fuel, meter counts, report and discarded inputs of the Rust session for the same program, inputs and
edit. A planted fault at the reload's entry, during its update of the old tree, or after any table
write of its update or its build SHALL leave the session as it was before the call, as a panic
leaves the Rust session, and a failed reload SHALL leave `fuelSpent` as it was. The reload's seeds
SHALL be gone when the call returns, whether it succeeded or not: an instance a later flush places
SHALL start from its initial state. A reload SHALL be refused on a disposed session with `nx-session-disposed`. In the metered
build, when a reload or an undone reload changes the session's program, the counts not yet taken
SHALL first be named under the program they were counted under, and the next `takeMeterReport`
SHALL give those sites first and the current program's after, as the Rust session does.

#### Scenario: A label edit keeps the count
- **WHEN** the `hot-reload` script for `Labeled` taps its counter, flushes, taps again and reloads
  `hot-reload.v2`, which changes only the label
- **THEN** the reload batch SHALL read the new label with the count both taps gave, the bytes SHALL
  be the Rust session's, and the report's lists SHALL be empty

#### Scenario: A changed parent resets its children
- **WHEN** the `hot-reload` script for `Wizards` reloads `hot-reload.v2`
- **THEN** the TypeScript session SHALL write the batch and the report the Rust session wrote, the
  `Wizard` in `changed` and the `Counter` it places in `below`

#### Scenario: A planted fault in a reload changes nothing
- **WHEN** a package test plants a fault after the tenth table write of a reload's build, with a
  dispatch pending and a flush to undo
- **THEN** the reload SHALL throw the fault, the session's dump SHALL equal the dump before the call,
  and the next `flush` SHALL write the batch the dispatch gives under the old program

#### Scenario: A flush after a reload seeds nothing
- **WHEN** a reload leaves an old instance unmatched, and a later dispatch places a new instance of
  that component at that instance's old reload path
- **THEN** the new instance SHALL start from its initial state

#### Scenario: Counts taken across a reload
- **WHEN** a metered session counts a dispatch, is reloaded with a program that removes the
  dispatching component, and the report is then taken
- **THEN** the report SHALL name the dispatch's site under the old program first, the reload's sites
  after, and SHALL hold one flush entry for the reload

## MODIFIED Requirements

### Requirement: TypeScript runtime runs a live session shaped like the wasm SDK's
The `session` and `session/metered` entries SHALL export `startSession(program, options)`, which
SHALL start a session of `reactive-runtime` over a prepared program for a root entrypoint of the
entry module, with `arguments` and `environment` as host values by name, `limits` by Rust's names,
and `keepUndo`, and SHALL return a session object with `firstBatch`, `dispatch`, `dispatchActions`,
`nextDispatchSequence`, `setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`,
`itemFailures`, `flush`, `reset`, `reload`, `undoFlush`, `liveNodes`, `fuelSpent` and `dispose`. Each member
that `@nx-lang/sdk-wasm`'s `NxSession` also has SHALL have that member's name, arguments, result
and call sequence, so that a session started on the byte path is assignable to that interface
without `reload` and `itemFailures`. Errors and diagnostics SHALL be the runtime's own: a failed
call SHALL throw `NxIrRuntimeError` with the diagnostic the Rust session reports, a failed `flush`
or `reset` SHALL carry its discarded inputs in its first diagnostic's `note`, written as `sdk-wasm`
writes them, and `itemFailures` SHALL give each realized item's id with `NxIrDiagnostic`s. A failed
call SHALL leave the session as `reactive-runtime`'s "A failed call changes nothing" requires.
`dispatchActions(actions)` SHALL take a list of a handler token and an action as a canonical host
value, SHALL count as one dispatch batch with the next inbound sequence number, and SHALL refuse
what `dispatch` refuses for the same content, an action that does not fit its action type with
`nx-ir-dispatch`. `nextDispatchSequence` SHALL be the sequence number the next dispatch batch must
carry. The metered entry's session SHALL also have `takeMeterReport()`. `reload(program, options?)`
SHALL take the program forms `startSession` takes and `sdk-wasm`'s `NxReloadOptions`, read as `sdk-wasm` reads them, and SHALL
return an object of `sdk-wasm`'s `NxSessionReloaded` shape whose `batch` is, with a sink, what the
sink's `end` returned; the entries SHALL export `NxReloadOptions`, `NxReloadEntry`, `NxReloadReport`
and `NxSessionReloaded` with `sdk-wasm`'s names and members. `dispose` SHALL release everything the session holds and
MAY be called again, and any other member called after it SHALL throw with `nx-session-disposed`.

#### Scenario: Two dispatches and one flush give one batch
- **WHEN** a host starts the `session-updates` corpus program's `Counter` with `startSession`,
  dispatches two taps of its handler, and flushes once
- **THEN** `flush` SHALL return one `Uint8Array` that sets the count to the value two taps give

#### Scenario: A host swaps the wasm SDK for the TypeScript session
- **WHEN** a TypeScript host written against `sdk-wasm`'s `NxSession` type, which calls no `reload`,
  reads no item-failure diagnostic and tests no error class, is given a session from
  `startSession`
- **THEN** it SHALL type-check and drive the session with no other change, its `limits` object
  included

#### Scenario: An in-process dispatch is one batch
- **WHEN** a host calls `dispatchActions` with a tap, the next flush fails, and the host reads the
  discarded inputs from the diagnostic's `note`
- **THEN** they SHALL list `dispatch 0`, and a dispatch batch numbered `0` sent afterwards SHALL be
  refused

#### Scenario: A host mixes byte and in-process dispatches
- **WHEN** a host calls `dispatchActions` once and then sends a dispatch batch numbered with
  `nextDispatchSequence`
- **THEN** both SHALL be taken, as dispatches `0` and `1`

#### Scenario: A failed flush throws and the session goes on
- **WHEN** a flush fails for the fuel
- **THEN** `flush` SHALL throw `NxIrRuntimeError` carrying `nx-ir-resource-limit`, and a later
  `dispatch` and `flush` on the same session SHALL succeed

#### Scenario: A failed flush restores the last flushed state
- **WHEN** a package test dumps a session's state after a successful flush, the host then takes two
  dispatches, a flush fails part-way through building new rows for `maxLiveNodes`, and the test
  dumps the session again
- **THEN** the second dump SHALL equal the first except for the inbound dispatch sequence, which
  SHALL be two higher, and the failure SHALL list both dispatches as discarded

#### Scenario: A dispatch whose handler fails is still taken
- **WHEN** a package test dumps a session, and a dispatch batch numbered with the next sequence
  fails because its handler runs out of fuel
- **THEN** the dump after it SHALL equal the one before except for the inbound dispatch sequence,
  which SHALL be one higher, and the next dispatch batch SHALL carry that sequence

#### Scenario: A host reads the reload's result as the wasm SDK gives it
- **WHEN** a host written against `sdk-wasm`'s `NxSessionReloaded` and `NxReloadReport` types is
  given the result of the TypeScript session's `reload`
- **THEN** it SHALL type-check with no change, and `report.changed` SHALL hold `{ component, module,
  path }` entries

#### Scenario: Reload options are read as the wasm SDK reads them
- **WHEN** a host calls `reload(program, { keepState: true })`, and then `reload(program, 5)`
- **THEN** the first call SHALL ignore `keepState` and keep state as a reload with no options does,
  and the second SHALL fail with `nx-ir-options` and change nothing

#### Scenario: A disposed session refuses calls
- **WHEN** a host disposes a session twice and then calls `flush`
- **THEN** the second `dispose` SHALL do nothing, and `flush` SHALL throw with
  `nx-session-disposed`

### Requirement: The TypeScript engine numbers and checks its ops before a call succeeds
A call of the TypeScript session that writes ops (a start, a flush, a reset or a reload) SHALL commit them
before it succeeds: number stream types, templates and handler tokens in op order at first use,
refuse with `nx-ir-templates` an op log that breaks the encoder's invariants (a template's static
record that names a field its type lacks, a type that names itself through its union or an action
type) for every sink, and, on the byte path, write the batch with its string table and frees and
check it against `maxBatchCells`. Those refusals guard invariants that a linked image does not
break, as Rust's encoder's do; whether a
number is written as an int or a float is decided when the value is built, before the commit, so
every sink receives the same value. A failure in the commit SHALL fail the call, restored as any
failed call is. The string table and string counts SHALL be engine state, restored by a failed call
and by `undoFlush` as the other tables are, and a session started with a sink SHALL keep neither.
A reload SHALL commit its ops into new tables, which replace the session's only once the reload has
succeeded.
Commit SHALL charge no fuel. `realizeItem` SHALL write no op; the next flush SHALL write its
`ITEM_REALIZE`.

#### Scenario: A reload batch over the cells limit fails the reload
- **WHEN** a reload's batch on the byte path holds more cells than `maxBatchCells`
- **THEN** the reload SHALL fail naming `maxBatchCells`, and the session SHALL hold its old program,
  its tables, its pending inputs and its undo slot, as before the call

#### Scenario: A batch over the cells limit fails the flush
- **WHEN** a flush's batch on the byte path holds more cells than `maxBatchCells`
- **THEN** the flush SHALL fail naming `maxBatchCells`, and the session SHALL be as it was after the
  last successful flush, its string table and handler tokens included

### Requirement: The TypeScript engine writes its ops through a sink
`startSession` SHALL take an optional `sink`. After a call that writes ops has committed and
succeeded, the engine SHALL replay its ops to the sink, in the op order of `reactive-runtime`, one
sink call for each op of Rust's session (`root`, `create`, `createOpen`, `instance`, `set`,
`listSplice`, `listSet`, `listMove`, `itemRealize`, `itemIndex`, `itemRelease`, `free`), between a
`begin` with the epoch, the sequence and whether it is a reset and an `end` whose result the call
returns, with each stream type and template given once before its first use. Values SHALL be the
engine's placed values, one case for each case of Rust's, open records and function values
included. A call that fails SHALL write nothing to the sink. Node ids, type and template ids,
handler tokens, realized item ids, the epoch and the sequence SHALL be the same for every sink and
for the byte path. `keepUndo` with a sink SHALL be refused with `nx-ir-options`, and `realizeItem`
on a session whose sink does not take realized items SHALL fail with `nx-session-item` and change
nothing. When a sink throws during replay, the call SHALL throw with `nx-session-sink` and the
session SHALL be broken: every later call except `reset`, `reload` and `dispose` SHALL throw with
`nx-session-sink`, and a `reset` SHALL write the whole tree to the sink in a new epoch and mend it.
A reload SHALL be replayed to the sink as a reset is, a `begin` with the next epoch, sequence `0` and
the reset flag; a reload SHALL be taken by a broken session and SHALL mend it as a `reset` does; a
sink that throws while a reload is replayed SHALL leave the session reloaded and broken.

#### Scenario: A failed flush writes nothing to the sink
- **WHEN** a session on a sink that records every call has a flush that fails in a hole
- **THEN** the sink SHALL have received no call for that flush

#### Scenario: Every sink sees the same ops
- **WHEN** a corpus script runs once on the byte path and once on a sink that records its calls
- **THEN** decoding the byte path's batches SHALL give the recorded ops, in the same order, with the
  same node ids and tokens

#### Scenario: A sink that takes no items refuses a realization
- **WHEN** a host starts a session with a sink that does not take realized items and calls
  `realizeItem`
- **THEN** the call SHALL fail with `nx-session-item` and change nothing

#### Scenario: A sink without batches refuses undo
- **WHEN** a host starts a session on the DOM sink with `keepUndo: true`
- **THEN** `startSession` SHALL fail with `nx-ir-options`

#### Scenario: A reload mends a broken session
- **WHEN** a sink throws in the middle of a flush's replay, and the host then reloads a program whose
  only change is a label
- **THEN** the reload SHALL succeed, the sink SHALL receive a reset frame in the next epoch that
  builds the whole new output, and a later `dispatch` and `flush` SHALL succeed

#### Scenario: A throwing sink breaks the session until a reset
- **WHEN** a sink throws in the middle of a flush's replay
- **THEN** `flush` SHALL throw with `nx-session-sink`, a later `dispatch` SHALL throw with
  `nx-session-sink`, and after `reset` returns a `dispatch` and a `flush` SHALL succeed

### Requirement: TypeScript runtime passes the session conformance and the differential stress
The TypeScript tests SHALL run every session script in `specs/value-stream/runtime/` through
`startSession` on the metered entry, every step to the script's end, and compare every
batch's bytes with the `.nxcs` file, undone batches included, and, step by step, the mirror value,
the realized items and their values, item failures, effects, stale tokens, a failure's code and
discarded inputs, a reload's report, an undo's discarded inputs, live nodes, live items, fuel and the meter report
with the script's expected file. A difference SHALL fail the test naming the script, the step and the first
differing byte, path or site. Expected differences SHALL be a list in the runner, each naming a
divergence `docs/nx-ir-format.md` documents. After every step that fails, the runner SHALL check that
the session's state, as the package's tests can dump it, is what Rust's session holds after the
same failure: after a failed flush or reset, the state after the last successful start, flush,
reset, reload or undo, with the inbound dispatch sequence it had before the step; after a dispatch whose
batch was taken and whose handlers failed, the state before the step with that sequence one
higher; after any other failed step, a failed reload included, the state before the step. The runner SHALL also replay the
limit probes and compare every outcome. The repository SHALL also generate seeded random scripts
with the Rust stress test, written with their batches and expected files, and the TypeScript runner
SHALL replay them with the same comparisons, their reload and undone-reload steps included. Both
SHALL run in CI, and the nightly stress run SHALL
replay its seeds through TypeScript too.

#### Scenario: A byte difference in a later batch is located
- **WHEN** the TypeScript session writes a `LIST_MOVE` where the Rust session wrote a splice in a
  script's third flush
- **THEN** the runner SHALL fail naming the script, the step of that flush and the offset of the
  first differing byte

#### Scenario: The hot-reload scripts run whole
- **WHEN** the runner runs `hot-reload/main.nx--Labeled.undo-reload.json`
- **THEN** it SHALL run every step, reload and undo included, and SHALL find the reload batch's
  bytes, the report and the dispatch after the undo as the expected file records them

#### Scenario: A stress seed is replayed
- **WHEN** the Rust stress test writes the scripts of a seed with `NX_SESSION_STRESS_EMIT`, its
  same-program reloads and undone reloads included
- **THEN** the TypeScript runner SHALL replay every one and find the same bytes and counts
