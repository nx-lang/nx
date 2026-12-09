## MODIFIED Requirements

### Requirement: TypeScript runtime renders a root once through the template engine
The `session` entry SHALL export `renderOnce(program, root, arguments?, options?)`. It SHALL build a
root entrypoint of the entry module, a function or a component, with arguments by name as host
values, through the template engine as Rust's `Program::render_once` does, under the rules of
`reactive-runtime`: templates instantiated with their static entries and holes, fragments placed
where they are placed, the environment of each position, provide blocks as scopes, keys evaluated
for `for` blocks with a repeated key failing with `nx-ir-duplicate-key`, handlers built into the
output, and derived results kept by the rule on kept results for the length of the call. It SHALL
run the same build as `startSession`'s first batch and hand its ops to a value sink that builds the
value directly, in the runtime's canonical host form, a handler as an `ActionHandler` record whose
`token` is the token the first batch gives it, as a string. That value SHALL equal what a
`HostMirror` reads from the first batch of a session started with the same inputs, converted to the
same host form, and the mirror's tagged read of that batch SHALL equal the value Rust's
`render_once` returns for the same images and inputs, as the render-once records hold it. Nothing
SHALL be kept after the call. The options SHALL take an `environment` as the other evaluation APIs
do. Every image of the program SHALL carry a templates section, and an image without one SHALL be
refused with `nx-ir-templates`, naming the module. The root entry of the package SHALL NOT import
the `session` entry or its dependencies, and the value-evaluation APIs and the component lifecycle
SHALL keep their values and operation counts.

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

### Requirement: TypeScript renderOnce writes the first batch Rust's session writes
The TypeScript session's first batch on the byte sink SHALL be byte-identical to Rust's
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
default), `maxInstanceDepth` (500), `maxComponentDepth`, `maxLiveNodes` (1,000,000),
`maxLiveItems` (4,000,000), `maxBatchCells` (16,777,216), `maxCallDepth`, `maxRangeLength` and
`maxInputSize`, each with Rust's default, and a value that is not a non-negative safe integer
SHALL be refused with `nx-ir-options`. Each event of `reactive-runtime`'s meter SHALL cost one unit
of fuel, and a `key` event the units its match costs, charged before the work it stands for, so
that the call stops at the event where the Rust runtime stops. Live nodes and live items SHALL be
checked against `maxLiveNodes` and `maxLiveItems` each time their count rises, so that a call stops
at the node or item where the Rust runtime stops. A batch that a sink writing batches hands to the
host SHALL be checked against `maxBatchCells`; `renderOnce` and a session on a sink that writes no
batch SHALL NOT be. Exceeding a guard SHALL fail with `nx-ir-resource-limit` naming the limit.
`renderOnce` SHALL ignore `maxOperations` and `origins`. The package SHALL ship the engine in two
builds of one source: the `session` entry, which charges fuel and holds no meter attribution code
and no per-site table, and the `session/metered` entry, which also counts events by site; both
SHALL write identical batches and spend identical fuel. Only the metered entry SHALL take `meter`.
When the options carry `meter`, the runtime SHALL remove its members when the call begins and, when
the call returns, set the meter report in the form the render-once records hold; a call that throws
SHALL leave it empty. The report SHALL hold no wall-clock time. The runtime SHALL have no stack
budget: where Rust fails with `maxStackBytes`, a call MAY fail with another
`nx-ir-resource-limit`, `engine` among them, and SHALL return no value.

#### Scenario: A loop that does not end stops at the output limit
- **WHEN** the root renders `for i in 0..n { <i /> }` with `n` = 100,000,000 under
  `maxRangeLength: 200000000`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveNodes` with
  the value `1000000`
- **AND** the call SHALL have held no more than a million and one nodes

#### Scenario: A loop that makes no node stops at the item limit
- **WHEN** the root renders `for i in 0..n { i }` with `n` = 100,000,000 under
  `maxRangeLength: 200000000`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveItems` with
  the value `4000000`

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
`maxExpressionNesting` for the fixed nesting bound, and `engine` for a limit of the JavaScript
engine, which has no value. A diagnostic with any other code SHALL carry no `limit`. The message
SHALL continue to state the limit in words.

#### Scenario: Runaway recursion names the call-depth limit
- **WHEN** a program evaluates a function that calls itself without end under the default options
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxCallDepth", value: 100 }`

#### Scenario: An oversized range names the range limit
- **WHEN** an image evaluates `for i in 0..2000000 { i }` under the default options
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxRangeLength", value: 1000000 }`

#### Scenario: A host tells the limits apart without the message
- **WHEN** one evaluation fails for an exhausted budget and another for runaway recursion
- **THEN** the two diagnostics SHALL have the same code and different `limit.name` values

#### Scenario: A render that runs out of fuel names the fuel limit
- **WHEN** `renderOnce` runs out of fuel under `{ maxFuel: 50 }`
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxFuel", value: 50 }`

#### Scenario: A session flush that holds too many rows names the item limit
- **WHEN** a session's flush adds rows past `{ maxLiveItems: 100 }`
- **THEN** the diagnostic's `limit` SHALL be `{ name: "maxLiveItems", value: 100 }`

## ADDED Requirements

### Requirement: TypeScript runtime runs a live session shaped like the wasm SDK's
The `session` and `session/metered` entries SHALL export `startSession(program, options)`, which
SHALL start a session of `reactive-runtime` over a prepared program for a root entrypoint of the
entry module, with `arguments` and `environment` as host values by name, `limits` by Rust's names,
and `keepUndo`, and SHALL return a session object with `firstBatch`, `dispatch`, `dispatchActions`,
`setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`, `itemFailures`, `flush`, `reset`,
`undoFlush`, `liveNodes`, `fuelSpent` and `dispose`. Each member SHALL have the name, the arguments,
the result and the failure rule of the member of `@nx-lang/sdk-wasm`'s `NxSession` with that name,
so that a session started on the byte sink is assignable to that interface without `reload`. A
failed call SHALL throw `NxIrRuntimeError` with the diagnostic the Rust session reports, its
discarded inputs written as `sdk-wasm` writes them, and SHALL leave the session as
`reactive-runtime`'s "A failed call changes nothing" requires. `dispatchActions(actions)` SHALL
take a list of a handler token and an action as a host value, SHALL count as one dispatch batch
with the next inbound sequence number, and SHALL refuse what `dispatch` refuses for the same
content. The metered entry's session SHALL also have `takeMeterReport()`. `reload` SHALL NOT be
offered until the session implements it. `dispose` SHALL release everything the session holds, and
a call after it SHALL throw.

#### Scenario: Two dispatches and one flush give one batch
- **WHEN** a host starts the `session-updates` corpus program's `Counter` with `startSession`,
  dispatches two taps of its handler, and flushes once
- **THEN** `flush` SHALL return one `Uint8Array` that sets the count to the value two taps give

#### Scenario: A host swaps the wasm SDK for the TypeScript session
- **WHEN** a TypeScript host written against `sdk-wasm`'s `NxSession` type, which calls no
  `reload`, is given a session from `startSession`
- **THEN** it SHALL type-check and drive the session with no other change

#### Scenario: An in-process dispatch is one batch
- **WHEN** a host calls `dispatchActions` with a tap, the next flush fails, and the host reads the
  discarded inputs
- **THEN** they SHALL list `dispatch 0`, and a dispatch batch numbered `0` sent afterwards SHALL be
  refused

#### Scenario: A failed flush throws and the session goes on
- **WHEN** a flush fails for the fuel
- **THEN** `flush` SHALL throw `NxIrRuntimeError` carrying `nx-ir-resource-limit`, and a later
  `dispatch` and `flush` on the same session SHALL succeed

### Requirement: The TypeScript engine writes its ops through a sink
The engine SHALL write the ops of each start, flush, reset and realization to a sink given at
`startSession`, after the call has succeeded, in the op order of `reactive-runtime`, and SHALL write
nothing to the sink for a call that fails. The default sink SHALL be the byte sink, which encodes
each call's ops as a value-stream batch and returns it from `firstBatch`, `flush` and `reset`. Node
ids, type and template ids, handler tokens, realized item ids, the epoch and the sequence SHALL be
the engine's, the same for every sink. The string table, string counts and frees, the
`maxBatchCells` check and what `undoFlush` keeps SHALL belong to a sink that writes batches, and a
sink that writes none SHALL pay for none of them. `keepUndo` with a sink that writes no batch SHALL
be refused with `nx-ir-options`, and `realizeItem` on a session whose sink does not take realized
items SHALL fail with `nx-session-item` and change nothing. A sink SHALL receive scalars as
JavaScript values with no wrapper.

#### Scenario: A failed flush writes nothing to the sink
- **WHEN** a session on a sink that records every call has a flush that fails in a hole
- **THEN** the sink SHALL have received no call for that flush

#### Scenario: Every sink sees the same ops
- **WHEN** a corpus script runs once on the byte sink and once on a sink that records its calls
- **THEN** decoding the byte sink's batches SHALL give the recorded ops, in the same order, with the
  same node ids and tokens

#### Scenario: A sink without batches refuses undo
- **WHEN** a host starts a session on the DOM sink with `keepUndo: true`
- **THEN** `startSession` SHALL fail with `nx-ir-options`

### Requirement: TypeScript runtime passes the session conformance and the differential stress
The TypeScript tests SHALL run every session script in `specs/value-stream/runtime/` through
`startSession` on the metered entry, every step up to its first `reload` step, and compare every
batch's bytes with the `.nxcs` file, undone batches included, and, step by step, the mirror value,
the realized items and their values, item failures, effects, stale tokens, a failure's code and
discarded inputs, an undo's discarded inputs, live nodes, fuel and the meter report with the
script's expected file. A difference SHALL fail the test naming the script, the step and the first
differing byte, path or site. Expected differences SHALL be a list in the runner, each naming a
divergence `docs/nx-ir-format.md` documents. The repository SHALL also generate seeded random
scripts with the Rust stress test, written with their batches and expected files, and the
TypeScript runner SHALL replay them with the same comparisons. Both SHALL run in CI.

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
`evaluateFunction` on the harness programs and a session's flushes on the `rows` program, and the
change that adds a session SHALL report them against stated targets.

#### Scenario: A conditional read keeps its record
- **WHEN** a hole reads `a` only when `flag` is true, `flag` is false, and `a` changes
- **THEN** the hole SHALL NOT run, and the meter SHALL count no hole run for it

#### Scenario: Equal rows are found by reference
- **WHEN** a dispatch updates every 10th row of 1,000 and the iterable's other items are the same
  record values as before
- **THEN** the flush SHALL run only the holes of the 100 changed rows, as the Rust session does
