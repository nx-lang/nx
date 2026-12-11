## MODIFIED Requirements

### Requirement: TypeScript runtime renders a root once through the template engine
The `session` entry SHALL export `renderOnce(program, root, arguments?, options?)`. It SHALL build a
root entrypoint of the entry module, a function or a component, with arguments by name as host
values, through the template engine as Rust's `Program::render_once` does, under the rules of
`reactive-runtime`: templates instantiated with their static entries and holes, fragments placed
where they are placed, the environment of each position, provide blocks as scopes, keys evaluated
for `for` blocks with a repeated key failing with `nx-ir-duplicate-key`, handlers built into the
output, and derived results kept by the rule on kept results for the length of the call. It SHALL
run the same build and commit as `startSession`'s first batch, numbering and checking the ops as the
byte path does so that it fails where the byte path fails and with the same code, and hand its ops
to a value sink that builds the value directly, in the runtime's canonical host form, a handler as
an `ActionHandler` record whose `token` is the token the first batch gives it, as a string. That
value SHALL equal what a `HostMirror` reads from the first batch of a session started with the same
inputs, converted to the same host form, and the mirror's tagged read of that batch SHALL equal the
value Rust's `render_once` returns for the same images and inputs, as the render-once records hold
it. Nothing SHALL be kept after the call. The options SHALL take an `environment` as the other
evaluation APIs do. Every image of the program SHALL carry a templates section, and an image without
one SHALL be refused with `nx-ir-templates`, naming the module. The root entry of the package SHALL
NOT import the `session` entry or its dependencies, and the value-evaluation APIs and the component
lifecycle SHALL keep their values and operation counts.

#### Scenario: A component is rendered in place
- **WHEN** `component <Card title:string /> = { <div class="card">{title}</div> }` and the root
  renders `<section><Card title="Hi" /></section>`
- **THEN** `renderOnce` SHALL return the `section` holding the `div`, with no `Card` record

#### Scenario: Markup reads the environment where it is placed
- **WHEN** `Page` passes `<b>{env.mode}</b>` as content to `Box`, which places its content under
  `provide env.mode="box"`
- **THEN** the rendered `b` SHALL hold `"box"`, as Rust's `render_once` gives

#### Scenario: Component nesting is bounded
- **WHEN** a component renders itself 101 levels deep under the default `maxComponentDepth`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` naming `maxComponentDepth` with the
  value `100`
- **AND** Rust's `render_once` SHALL fail the same way under a `maxStackBytes` the nesting stays
  within, which its default is not in every build

#### Scenario: An image without templates is refused
- **WHEN** a host calls `renderOnce` on a program one of whose images has no templates section
- **THEN** the call SHALL fail with `nx-ir-templates`, naming that module
- **AND** `evaluateFunction` on the same program SHALL evaluate as before

#### Scenario: The value sink gives the mirror's value
- **WHEN** the runner renders every render-once record's entrypoint with `renderOnce`, and also
  starts a session for it and reads the first batch with a `HostMirror`
- **THEN** the two values SHALL be equal in the host form for every entrypoint that renders

#### Scenario: A number an int field cannot hold as an int is a float on every path
- **WHEN** a root places `1.5` and `1e20` in an `int` field
- **THEN** the guarded `renderOnce`, the metered `renderOnce` and a `HostMirror`'s read of
  `startSession`'s first batch SHALL each give both as floats, as Rust's `render_once` does, and
  none SHALL fail

#### Scenario: The commit's checks run for every sink
- **WHEN** a package test hands the commit an op log whose `instance` op defines a stream template
  holding a static record that names a field its type lacks, once on the byte path and once with a
  sink
- **THEN** both SHALL fail with `nx-ir-templates` and write nothing

### Requirement: TypeScript renderOnce writes the first batch Rust's session writes
The TypeScript session's first batch on the byte path SHALL be byte-identical to Rust's
`Session::start` batch, and so SHALL the batch the metered `renderOnce` encodes for its report.
For the same images, inputs and options, the bytes SHALL be equal: the same stream schema and
stream templates, node ids allocated in the same runs, the same string table in the same order,
the same handler tokens and the same op order. The engine SHALL address a stream node's field by
the index its stream type gives and SHALL NOT look a field up by name on the path from a hole to
a sink.

#### Scenario: The first batch is the Rust batch
- **WHEN** the start of the `components` session script is built by the TypeScript engine
- **THEN** its bytes SHALL equal the first batch of `main.nx--root.nxcs`

### Requirement: TypeScript renderOnce runs under fuel and guards and reports a meter
`renderOnce` and every call of a TypeScript session SHALL charge fuel and apply the guards of
`reactive-runtime` with Rust's defaults and names. The options SHALL take `maxFuel` (10,000,000 by
default), `maxInstanceDepth` (500), `maxComponentDepth`, `maxLiveNodes` (1,000,000), `maxLiveItems`
(4,000,000), `maxBatchCells` (16,777,216), `maxCallDepth`, `maxRangeLength` and `maxInputSize`, each
with Rust's default, and a value that is not a non-negative safe integer SHALL be refused with
`nx-ir-options`. Each event of `reactive-runtime`'s meter SHALL cost one unit of fuel, and a `key`
event the units its match costs, charged before the work it stands for, so that the call stops at
the event where the Rust runtime stops. Live nodes and live items SHALL be checked against
`maxLiveNodes` and `maxLiveItems` each time their count rises, counted as `reactive-runtime`'s
output guards count them, so that a call stops at the node or item where the Rust runtime stops. A
batch the byte path hands to the host SHALL be checked against `maxBatchCells`; `renderOnce` and a
session started with a sink SHALL NOT be. Exceeding a guard SHALL fail with `nx-ir-resource-limit`
naming the limit. `renderOnce` SHALL ignore `maxOperations` and `origins`. The package SHALL ship
the engine in two builds of one source: the `session` entry, which charges fuel and holds no meter
attribution code and no per-site table, and the `session/metered` entry, which also counts events by
site; both SHALL write identical batches and spend identical fuel. Only the metered entry SHALL take
`meter`. When the options carry `meter`, the runtime SHALL remove its members when the call begins
and, when the call returns, set the meter report in the form the render-once records hold; a call
that throws SHALL leave it empty. The report SHALL hold no wall-clock time. The runtime SHALL have
no stack budget: where Rust fails with `maxStackBytes`, a call MAY fail with another
`nx-ir-resource-limit`, `engine` among them, and SHALL return no value. A realized item whose
content reaches the `engine` limit in a session's flush SHALL fail alone, like any item failure, as
the item that meets `maxStackBytes` does in Rust. A session's limits SHALL
take `maxStackBytes`, refuse it as the other limits are refused when it is not a non-negative safe
integer, and otherwise ignore it.

#### Scenario: A loop that does not end stops at the output limit
- **WHEN** the root renders `for i in 0..n { <i /> }` with `n` = 100,000,000 under
  `maxRangeLength: 200000000`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveNodes` with
  the value `1000000`
- **AND** it SHALL fail while creating the 1,000,001st `<i />`, having held no more than
  1,000,000 nodes before it

#### Scenario: A loop that makes no node stops at the item limit
- **WHEN** the root renders `for i in 0..n { i }` with `n` = 100,000,000 under
  `maxRangeLength: 200000000`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveItems` with
  the value `4000000`
- **AND** it SHALL fail creating the row of iteration 2,000,001, as Rust does

#### Scenario: The client build carries no meter
- **WHEN** a host bundles the `session` entry
- **THEN** the bundle SHALL contain no per-site table or meter report code
- **AND** the corpus SHALL produce the same batches and fuel through the `session` and
  `session/metered` entries

#### Scenario: The meter equals the record
- **WHEN** the metered entry's `renderOnce` runs `main.nx::labels` of the `components` corpus program
  with a `meter`
- **THEN** the report SHALL equal that entry of `specs/value-stream/render-once/components.json`

#### Scenario: A failed render leaves no report
- **WHEN** a render fails for its fuel with a `meter` in the options
- **THEN** the `meter` object SHALL hold no report

#### Scenario: A render is not bound by the batch size
- **WHEN** `renderOnce` runs with `maxBatchCells: 10` on a root whose first batch holds more cells
- **THEN** it SHALL return the rendered value

### Requirement: TypeScript runtime resource-limit diagnostics name the limit
Every diagnostic the runtime reports with the code `nx-ir-resource-limit` SHALL carry a `limit`
with the `name` of the limit that was reached and, where the limit is a number, its `value`. The
names SHALL be `maxOperations`, `maxInputSize`, `maxCallDepth` and `maxRangeLength` for the limits
a host sets on any evaluation, `maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`,
`maxLiveItems` and `maxBatchCells` for the limits a host sets on `renderOnce` and on a session,
`maxExpressionNesting` for the fixed nesting bound, `maxValueNesting` for the fixed bound on the
nesting of a session's component state, and `engine` for a limit of the JavaScript engine, which
has no value. A session SHALL refuse a state patch that leaves a field it supplies nested more than
256 levels deep, a list, a record and a handler's capture each counting as a level: the dispatch
SHALL fail naming `maxValueNesting` with the value 256, as the Rust session's does, and SHALL patch
nothing. A diagnostic with any other code SHALL carry no `limit`. The message SHALL continue to
state the limit in words.

#### Scenario: Runaway recursion names the call-depth limit
- **WHEN** a program evaluates a function that calls itself without end under the default options
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxCallDepth", value: 100 }`

#### Scenario: An oversized range names the range limit
- **WHEN** an image evaluates `for i in 0..2000000 { i }` under the default options
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxRangeLength", value: 1000000 }`

#### Scenario: A host tells the limits apart without the message
- **WHEN** one evaluation fails for an exhausted budget and another for runaway recursion
- **THEN** the two diagnostics SHALL have the same code and different `limit.name` values

#### Scenario: State nested too deeply names the nesting limit
- **WHEN** a handler of a session wraps its component's state four levels deeper on each dispatch
- **THEN** the 64th dispatch SHALL fail with `limit` `{ name: "maxValueNesting", value: 256 }`
- **AND** the Rust session SHALL fail the same dispatch the same way

#### Scenario: A render that runs out of fuel names the fuel limit
- **WHEN** `renderOnce` runs out of fuel under `{ maxFuel: 50 }`
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxFuel", value: 50 }`

#### Scenario: A session flush that holds too many rows names the item limit
- **WHEN** a session's flush adds rows past `{ maxLiveItems: 100 }`
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxLiveItems", value: 100 }`

### Requirement: TypeScript runtime passes the render-once conformance
The TypeScript tests SHALL run `renderOnce` against every render-once record and session script start.
For every entry of every `specs/value-stream/render-once/<program>.json`, the runner SHALL take the
entry module, entrypoint, arguments and root environment from the program's `program.json`, and
compare, for the `session/metered` entry, the mirror's tagged read of the batch that entry encodes
for its report with the recorded value, then the fuel and the meter report, or the failure as the
records hold it: the code, with `:` and the limit's name when the diagnostic names a limit. For the
`session` entry, which encodes no batch, it SHALL compare the value with the recorded value
converted to the host form as `renderOnce` converts a mirror's read, then the fuel, or the failure
in the same form. For every session script in
`specs/value-stream/runtime/`, it SHALL apply the script's options, arguments and environment and
compare the first batch's bytes, the mirror value, the fuel, the live nodes, the live items and the
meter report with the script's `start`. A difference SHALL fail the test, naming the program, the entrypoint or
script, and the first differing byte, site or path. Expected differences SHALL be a list in the
runner, each naming a divergence `docs/nx-ir-format.md` documents. The runner SHALL run in the
package's `test` script.

#### Scenario: A byte difference is located
- **WHEN** the TypeScript encoder writes one op in a different order from the Rust session
- **THEN** the runner SHALL fail naming the script and the offset of the first differing byte

#### Scenario: The client build is held to the records too
- **WHEN** the runner renders the `components` program's entries through the `session` entry
- **THEN** each value SHALL equal the recorded value in the host form, and each fuel the recorded
  fuel

## ADDED Requirements

### Requirement: TypeScript runtime runs a live session shaped like the wasm SDK's
The `session` and `session/metered` entries SHALL export `startSession(program, options)`, which
SHALL start a session of `reactive-runtime` over a prepared program for a root entrypoint of the
entry module, with `arguments` and `environment` as host values by name, `limits` by Rust's names,
and `keepUndo`, and SHALL return a session object with `firstBatch`, `dispatch`, `dispatchActions`,
`nextDispatchSequence`, `setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`,
`itemFailures`, `flush`, `reset`, `undoFlush`, `liveNodes`, `fuelSpent` and `dispose`. Each member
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
carry. The metered entry's session SHALL also have `takeMeterReport()`. `reload` SHALL NOT be
offered until the session implements it. `dispose` SHALL release everything the session holds and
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

#### Scenario: A disposed session refuses calls
- **WHEN** a host disposes a session twice and then calls `flush`
- **THEN** the second `dispose` SHALL do nothing, and `flush` SHALL throw with
  `nx-session-disposed`

### Requirement: The TypeScript engine numbers and checks its ops before a call succeeds
A call of the TypeScript session that writes ops (a start, a flush or a reset) SHALL commit them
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
Commit SHALL charge no fuel. `realizeItem` SHALL write no op; the next flush SHALL write its
`ITEM_REALIZE`.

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
session SHALL be broken: every later call except `reset` and `dispose` SHALL throw with
`nx-session-sink`, and a `reset` SHALL write the whole tree to the sink in a new epoch and mend it.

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

#### Scenario: A throwing sink breaks the session until a reset
- **WHEN** a sink throws in the middle of a flush's replay
- **THEN** `flush` SHALL throw with `nx-session-sink`, a later `dispatch` SHALL throw with
  `nx-session-sink`, and after `reset` returns a `dispatch` and a `flush` SHALL succeed

### Requirement: TypeScript runtime passes the session conformance and the differential stress
The TypeScript tests SHALL run every session script in `specs/value-stream/runtime/` through
`startSession` on the metered entry, every step up to its first `reload` step, and compare every
batch's bytes with the `.nxcs` file, undone batches included, and, step by step, the mirror value,
the realized items and their values, item failures, effects, stale tokens, a failure's code and
discarded inputs, an undo's discarded inputs, live nodes, live items, fuel and the meter report
with the script's expected file. A difference SHALL fail the test naming the script, the step and the first
differing byte, path or site. Expected differences SHALL be a list in the runner, each naming a
divergence `docs/nx-ir-format.md` documents. After every step that fails, the runner SHALL check that
the session's state, as the package's tests can dump it, is what Rust's session holds after the
same failure: after a failed flush or reset, the state after the last successful start, flush,
reset or undo, with the inbound dispatch sequence it had before the step; after a dispatch whose
batch was taken and whose handlers failed, the state before the step with that sequence one
higher; after any other failed step, the state before the step. The runner SHALL also replay the
limit probes and compare every outcome. The repository SHALL also generate seeded random scripts
with the Rust stress test, written with their batches and expected files, and the TypeScript runner
SHALL replay them with the same comparisons. Both SHALL run in CI, and the nightly stress run SHALL
replay its seeds through TypeScript too.

#### Scenario: A byte difference in a later batch is located
- **WHEN** the TypeScript session writes a `LIST_MOVE` where the Rust session wrote a splice in a
  script's third flush
- **THEN** the runner SHALL fail naming the script, the step of that flush and the offset of the
  first differing byte

#### Scenario: A stress seed is replayed
- **WHEN** the Rust stress test writes the scripts of a seed with `NX_SESSION_STRESS_EMIT`
- **THEN** the TypeScript runner SHALL replay every one and find the same bytes and counts

### Requirement: TypeScript session optimizations change no output
An optimization of the TypeScript engine SHALL leave every batch, fuel count, meter count and
failure unchanged. A hole whose static read set is exact MAY be marked through its instance's
dirty bitmask without recording its slot reads, and an equality check MAY compare references
before structure; a hole whose reads depend on a condition, a call or the environment SHALL keep
its run-time record. The runtime's performance harness SHALL measure `renderOnce` against
`evaluateFunction` on the harness programs, the first build of the `rows` program and a session's
flushes on it, and SHALL report each measurement.

#### Scenario: A conditional read keeps its record
- **WHEN** a hole reads `a` only when `flag` is true, `flag` is false, and `a` changes
- **THEN** the hole SHALL NOT run, and the meter SHALL count no hole run for it

#### Scenario: Equal rows are found by reference
- **WHEN** a dispatch updates every 10th row of 1,000 and the iterable's other items are the same
  record values as before
- **THEN** the flush SHALL run only the holes of the 100 changed rows, as the Rust session does

### Requirement: TypeScript runtime diagnostics carry a note
`NxIrDiagnostic` SHALL have an optional `note`, a string with more context for the failure. A
session's failed `flush` or `reset` that discarded inputs SHALL name them in the note of its first
diagnostic as `sdk-wasm` writes it, the sentence `Discarded inputs: dispatch 3, realizeItem 2.`,
placed after the diagnostic's own note and a space when it has one, and a sink's failure SHALL set
the note to the sink's message. No other diagnostic SHALL be required to carry one.

#### Scenario: A failed flush names what it discarded
- **WHEN** a host sets an argument and dispatches once, and the flush fails
- **THEN** the thrown error's first diagnostic SHALL have a note that ends with
  `Discarded inputs: setArguments, dispatch 0.`

