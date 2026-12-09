## ADDED Requirements

### Requirement: TypeScript runtime renders a root once through the template engine
The `session` entry SHALL export `renderOnce(program, root, arguments?, options?)`. It SHALL build a
root entrypoint of the entry module, a function or a component, with arguments by name as host
values, through the template engine as Rust's `Program::render_once` does, under the rules of
`reactive-runtime`: templates instantiated with their static entries and holes, fragments placed
where they are placed, the environment of each position, provide blocks as scopes, keys evaluated
for `for` blocks with a repeated key failing with `nx-ir-duplicate-key`, handlers built into the
output, and derived results kept by the rule on kept results for the length of the call. It SHALL
encode the first batch, apply it to a `HostMirror` and return the value the mirror reads, in the
runtime's canonical host form, a handler as an `ActionHandler` record whose `token` is the mirror's
token as a string. The mirror's tagged read of that batch SHALL equal the value Rust's `render_once`
returns for the same images and inputs, as the render-once records hold it. Nothing SHALL be kept
after the call. The options SHALL take an `environment` as the other evaluation APIs do. Every image
of the program SHALL carry a templates section, and an image without one SHALL be refused with
`nx-ir-templates`, naming the module. The root entry of the package SHALL NOT import the `session`
entry or its dependencies, and the value-evaluation APIs and the component lifecycle SHALL keep
their values and operation counts.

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

### Requirement: TypeScript renderOnce writes the first batch Rust's session writes
The first batch `renderOnce` encodes SHALL be byte-identical to Rust's `Session::start` batch.
For the same images, inputs and options, the bytes SHALL be equal: the same stream schema and
stream templates, node ids allocated in the same runs, the same string table in the same order,
the same handler tokens and the same op order. The engine SHALL address a stream node's field by
the index its stream type gives and SHALL NOT look a field up by name on the path from a hole to
the encoder. The batch MAY be internal to the package until the session API exists.

#### Scenario: The first batch is the Rust batch
- **WHEN** the start of the `components` session script is built by the TypeScript engine
- **THEN** its bytes SHALL equal the first batch of `main.nx--root.nxcs`

### Requirement: TypeScript renderOnce runs under fuel and guards and reports a meter
`renderOnce` SHALL charge fuel and apply the guards of `reactive-runtime` with Rust's defaults and names.
The options SHALL take `maxFuel` (10,000,000 by default), `maxInstanceDepth` (500),
`maxComponentDepth`, `maxLiveNodes` (1,000,000), `maxBatchCells` (16,777,216), `maxCallDepth`,
`maxRangeLength` and `maxInputSize`, each with Rust's default, and a value that is not a
non-negative safe integer SHALL be refused with `nx-ir-options`. Each event of `reactive-runtime`'s
meter SHALL cost one unit of fuel, and a `key` event the units its match costs, charged before the
work it stands for, so that the call stops at the event where the Rust runtime stops. The batch's
cells SHALL be checked against `maxBatchCells` and its live nodes against `maxLiveNodes`. Exceeding
a guard SHALL fail with `nx-ir-resource-limit` naming the limit. `renderOnce` SHALL ignore
`maxOperations` and `origins`. The package SHALL ship the engine in two builds of one source: the
`session` entry, which charges fuel and holds no meter attribution code and no per-site table, and
the `session/metered` entry, which also counts events by site; both SHALL write identical batches
and spend identical fuel. Only the metered entry SHALL take `meter`. When the options carry `meter`,
the runtime SHALL remove its members when the call begins and, when the call returns, set the meter
report in the form the render-once records hold; a call that throws SHALL leave it empty. The report
SHALL hold no wall-clock time. The runtime SHALL have no stack budget: where Rust fails with
`maxStackBytes`, a render MAY fail with another `nx-ir-resource-limit`, `engine` among them, and
SHALL return no value.

#### Scenario: A loop that does not end stops at the fuel
- **WHEN** the root renders `for i in 0..n { <i /> }` with `n` = 100,000,000 under
  `maxRangeLength: 200000000`
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxFuel` with the
  value `10000000`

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

### Requirement: TypeScript runtime passes the render-once conformance
The TypeScript tests SHALL run `renderOnce` against every render-once record and session script start.
For every entry of every `specs/value-stream/render-once/<program>.json`, the runner SHALL take the
entry module, entrypoint, arguments and root environment from the program's `program.json`, and
compare the mirror's tagged read of the batch with the recorded value, then the fuel and the meter
report, or the failure as the records hold it: the code, with `:` and the limit's name when the
diagnostic names a limit. For every session script in
`specs/value-stream/runtime/`, it SHALL apply the script's options, arguments and environment and
compare the first batch's bytes, the mirror value, the fuel, the live nodes and the meter report with
the script's `start`. A difference SHALL fail the test, naming the program, the entrypoint or
script, and the first differing byte, site or path. Expected differences SHALL be a list in the
runner, each naming a divergence `docs/nx-ir-format.md` documents. The runner SHALL run in the
package's `test` script.

#### Scenario: A byte difference is located
- **WHEN** the TypeScript encoder writes one op in a different order from the Rust session
- **THEN** the runner SHALL fail naming the script and the offset of the first differing byte

## MODIFIED Requirements

### Requirement: TypeScript runtime resource-limit diagnostics name the limit
Every diagnostic the runtime reports with the code `nx-ir-resource-limit` SHALL carry a `limit`
with the `name` of the limit that was reached and, where the limit is a number, its `value`. The
names SHALL be `maxOperations`, `maxInputSize`, `maxCallDepth` and `maxRangeLength` for the limits
a host sets on any evaluation, `maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`
and `maxBatchCells` for the limits a host sets on `renderOnce`, `maxExpressionNesting` for the
fixed nesting bound, and `engine` for a limit of the JavaScript engine, which has no value. A
diagnostic with any other code SHALL carry no `limit`. The message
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

### Requirement: TypeScript runtime reports what a call used
The runtime options every evaluation API accepts SHALL include `usage`, an object of the host's
that the runtime writes to. On every call given one, the runtime SHALL first remove `operations`,
`inputSize` and `fuel` from it, and when the call ends, whether it returns or throws, SHALL set
`operations` to the operations the call used if `maxOperations` was set, and `inputSize` to the
input size of the call if `maxInputSize` was set and the input was within it. For `renderOnce`,
which takes fuel and no operation budget, it SHALL set no `operations`, and SHALL set `fuel` to
the fuel the call spent when the call returns. The numbers SHALL be
those `nx-ir-format` defines; for a call that fails for its budget, the charge that was refused
SHALL NOT be counted. With `usage` absent the runtime SHALL do nothing for it, and with
`maxOperations` absent it SHALL count nothing for it. The object SHALL NOT be measured as input.

A `usage` that is not an object the runtime can write to SHALL be refused with `nx-ir-options`
before anything is measured or evaluated: a value that is no object, or an object to which the
runtime cannot write its members and remove them again at the start of the call, as a frozen
object or one that cannot be extended. The write at the end of a call SHALL
NOT change the call's outcome: if it fails, the call SHALL still return what it returned or throw
what it threw. One object given to calls that overlap holds the numbers of whichever ended last;
a host that wants each call's numbers gives each call its own.

#### Scenario: A successful call reports its count
- **WHEN** a host evaluates a function that costs 29 operations under `{ maxOperations: 100000, usage }`
- **THEN** `usage.operations` SHALL be 29 when the call returns

#### Scenario: A call that fails reports what it used
- **WHEN** a host evaluates a function under `{ maxOperations: 10, usage }` and it fails for the budget
- **THEN** the call SHALL throw as it does without `usage`
- **AND** `usage.operations` SHALL be at most 10

#### Scenario: A refused charge is not reported
- **WHEN** a call under `{ maxOperations: 10, usage }` has been charged 5 operations and its next charge, 31 for a concatenation, is refused
- **THEN** `usage.operations` SHALL be 5, as the Rust runtime reports

#### Scenario: A sink that cannot be written is refused
- **WHEN** a host passes `usage: Object.freeze({})`, `usage: Object.preventExtensions({})`, or `usage: 5`
- **THEN** the call SHALL fail with `nx-ir-options` naming `usage`
- **AND** nothing SHALL have been measured or evaluated

#### Scenario: Writing the report never replaces the outcome
- **WHEN** a call fails with a diagnostic and the write to `usage` at its end throws
- **THEN** the call SHALL throw the diagnostic it failed with

#### Scenario: A dispatch reports one number for the batch
- **WHEN** a host dispatches a batch of three entries under a budget with `usage`
- **THEN** `usage.operations` SHALL be what the three handlers and the render after them used together

#### Scenario: The input size is reported when it is measured
- **WHEN** a host evaluates a function with a list of 1,000 integers under `{ maxInputSize: 5000, usage }`
- **THEN** `usage.inputSize` SHALL be 1,001
- **AND** under options that do not set `maxInputSize` it SHALL be absent

#### Scenario: A report does not carry over
- **WHEN** a host passes one `usage` object to a call under a budget and then to a call with none
- **THEN** after the second call `usage.operations` SHALL be absent

#### Scenario: A render reports its fuel
- **WHEN** a host calls `renderOnce` for `main.nx::labels` of the `components` corpus program with
  `usage`
- **THEN** `usage.fuel` SHALL be `8` and `usage.operations` SHALL be absent
