## ADDED Requirements

### Requirement: TypeScript runtime renders a root once through the template engine
The TypeScript runtime SHALL export `renderOnce(program, root, arguments?, options?)`, which SHALL build a root entrypoint through the template engine and return the rendered value.
The root SHALL be a function or component entrypoint of the entry module, with arguments by name
as host values. The rendered value SHALL be the root's value with every authored component
replaced by its rendered output, at any depth, and SHALL equal what the Rust runtime's
`render_once` returns for the same images and inputs, under the rules of `reactive-runtime`:
templates instantiated with their static entries and holes, fragments placed where they are
placed, the environment of each position, provide blocks as scopes, keys evaluated for `for`
blocks with a repeated key failing with `nx-ir-duplicate-key`, and derived results kept by the
rule on kept results for the length of the call and dropped when it returns. The options SHALL
take an `environment` as the other evaluation APIs do. Nothing SHALL be kept after the call. Every
image of the program SHALL carry a templates section, and an image without one SHALL be refused
with `nx-ir-templates`, naming the module. The value-evaluation APIs and the component lifecycle
SHALL keep their values and operation counts.

#### Scenario: A component is rendered in place
- **WHEN** `component <Card title:string /> = { <div class="card">{title}</div> }` and the root
  renders `<section><Card title="Hi" /></section>`
- **THEN** `renderOnce` SHALL return the `section` holding the `div`, with no `Card` record

#### Scenario: Markup reads the environment where it is placed
- **WHEN** `Page` passes `<b>{env.mode}</b>` as content to `Box`, which places its content under
  `provide env.mode="box"`
- **THEN** the rendered `b` SHALL hold `"box"`, as Rust's `render_once` gives

#### Scenario: An image without templates is refused
- **WHEN** a host calls `renderOnce` on a program one of whose images has no templates section
- **THEN** the call SHALL fail with `nx-ir-templates`, naming that module
- **AND** `evaluateFunction` on the same program SHALL evaluate as before

### Requirement: The TypeScript engine writes its output to a sink
The TypeScript template engine SHALL write what it builds to a sink, and its value-stream encoder sink SHALL write a first batch byte-identical to the Rust session's.
The engine SHALL address a stream node's fields by the index its stream type gives and SHALL NOT
look a field up by name on the path from a hole to the sink. `renderOnce` SHALL use a sink that
builds the rendered value. The encoder sink SHALL write, for the same images and inputs, the bytes
Rust's `Session::start` returns as the first batch, with the same node ids, string table and op
order. The encoder sink MAY be internal to the package until the session API exists.

#### Scenario: The first batch is the Rust batch
- **WHEN** the start of the `components` session script is built through the encoder sink
- **THEN** its bytes SHALL equal the first batch of `main.nx--root.nxcs`
- **AND** a `HostMirror` that applies them SHALL read the value `renderOnce` returns

### Requirement: The TypeScript engine runs every computation through one hole-body interface
The TypeScript template engine SHALL run every hole, block condition, block items, leaf, override value and derived value through one hole-body interface, and SHALL NOT evaluate IR nodes on any other path.
A hole body SHALL read props, state, environment values, arguments and locals only through the
context the engine gives it, and SHALL report calls and iterations to the engine through that
context. The runtime SHALL supply an implementation that evaluates the site's IR node with the
TypeScript IR evaluator. Another implementation that returns the same values for the same reads
SHALL produce the same output, fuel and meter report.

#### Scenario: A substitute implementation gives the same batch
- **WHEN** a test supplies a hole-body implementation that delegates every site to the evaluator's
  and records the sites it was asked for
- **THEN** the first batch, fuel and meter report SHALL equal the default implementation's
- **AND** every site in the meter report SHALL be among the sites recorded

### Requirement: TypeScript renderOnce runs under fuel and guards and reports a meter
`renderOnce` SHALL charge fuel and apply the guards of `reactive-runtime` with the same defaults and limit names, and SHALL report a meter report when the options carry a `meter` object.
The options SHALL take `maxFuel` (10,000,000 by default), `maxInstanceDepth` (500),
`maxLiveNodes` (1,000,000), `maxBatchCells` (16,777,216), `maxCallDepth` and `maxInputSize`, and a
value that is not a non-negative safe integer SHALL be refused with `nx-ir-options`. Each event of
`reactive-runtime`'s meter SHALL cost one unit of fuel, and a `key` event the units its match
costs, charged before the work it stands for, so that the call stops at the event where the Rust
runtime stops. Exceeding a guard SHALL fail with `nx-ir-resource-limit` naming the limit.
`maxOperations` SHALL NOT apply to `renderOnce`. When the options carry `meter`, the runtime SHALL
remove its members when the call begins and set, when the call ends, whether it returns or throws,
the meter report in the form the render-once records hold. The report SHALL hold no wall-clock
time. When the options carry `usage`, the runtime SHALL set its `fuel` to the fuel spent.

#### Scenario: A loop that does not end stops at the fuel
- **WHEN** the root renders `for i in 0..n { <i /> }` with `n` = 100,000,000 under a raised range
  length
- **THEN** `renderOnce` SHALL fail with `nx-ir-resource-limit` whose limit is `maxFuel` with the
  value `10000000`

#### Scenario: The meter equals the record
- **WHEN** `renderOnce` runs `main.nx::labels` of the `components` corpus program with a `meter`
- **THEN** the report SHALL equal that entry of `specs/value-stream/render-once/components.json`,
  fuel 8 included

### Requirement: TypeScript runtime passes the render-once conformance
The TypeScript runtime's tests SHALL run `renderOnce` against every render-once record and every session script's start, and SHALL fail on any difference.
For every entry of every `specs/value-stream/render-once/<program>.json`, the runner SHALL compare
the fuel and the meter report, or the failure's code and limit. For every session script in
`specs/value-stream/runtime/`, it SHALL compare the first batch's bytes, the mirror value, the
fuel, the live nodes and the meter report with the script's `start`. For every corpus entrypoint
that the build model covers, it SHALL compare `renderOnce`'s value with ordinary evaluation as
`reactive-runtime` defines the comparison. A difference SHALL name the program, the entrypoint and
the first differing byte, site or path. The runner SHALL run in the package's `test` script.

#### Scenario: A byte difference is located
- **WHEN** the TypeScript encoder writes one op in a different order from the Rust session
- **THEN** the runner SHALL fail naming the script and the offset of the first differing byte
