## MODIFIED Requirements

### Requirement: Rust runtime resource-limit diagnostics name the limit
Every diagnostic the Rust runtime reports with the code `nx-ir-resource-limit` SHALL carry the name
of the limit that was reached and, where the limit is a number, its value, as data beside the
message. A limit the TypeScript runtime also has SHALL carry the name the TypeScript runtime gives
it: `maxOperations`, `maxInputSize`, `maxCallDepth`, `maxRangeLength`, `maxExpressionNesting`,
and for evaluating once `maxComponentDepth` for the nesting of component instances,
`maxInstanceDepth` for the nesting of template instances, `maxFuel` for the fuel of one call,
`maxLiveNodes` for the nodes live in the stream and `maxLiveItems` for the rows and leaf items a
session holds; those last five apply to every call of a session as well. `maxBatchCells`, for the
cells of one batch, SHALL apply to a session's batches only, since evaluating once hands no batch to
a host. The limit only the Rust runtime has SHALL be named `maxStackBytes`, for the native stack an
evaluation may use. The nesting of a value at the host boundary or in component state SHALL be
named `maxValueNesting`, which the TypeScript runtime's session names too for component state. A
diagnostic with any other code SHALL carry no limit.

#### Scenario: The operation budget is named
- **WHEN** an evaluation fails for an exhausted operation budget of five thousand
- **THEN** the diagnostic's limit SHALL have the name `maxOperations` and the value `5000`

#### Scenario: The two runtimes name a shared limit alike
- **WHEN** the same image fails in both runtimes for runaway recursion under the default options
- **THEN** both diagnostics SHALL name the limit `maxCallDepth` with the value `100`

#### Scenario: A value nested too deeply names its own limit
- **WHEN** a host passes a value nested 300 levels deep
- **THEN** the diagnostic's limit SHALL have the name `maxValueNesting` and the value `256`

#### Scenario: A tree nested too deeply names its own limit
- **WHEN** a session's flush would create a component instance 101 component instances deep under
  the default `maxComponentDepth` and a `maxStackBytes` the nesting stays within
- **THEN** the diagnostic's limit SHALL have the name `maxComponentDepth` and the value `100`
- **AND** under the default `maxStackBytes`, in a build whose levels use more stack than that
  budget has for a hundred, the diagnostic's limit SHALL be `maxComponentDepth` or `maxStackBytes`

#### Scenario: The fuel is named
- **WHEN** a session's flush fails for exhausted fuel under the default options
- **THEN** the diagnostic's limit SHALL have the name `maxFuel` and the value `10000000`

#### Scenario: The item limit is named alike in both runtimes
- **WHEN** the same root fails in both runtimes for holding more rows than `maxLiveItems` allows
- **THEN** both diagnostics SHALL name the limit `maxLiveItems` with the same value

## ADDED Requirements

### Requirement: The Rust session iterates an unkeyed range without building it
The Rust template engine SHALL iterate a `forRange` node's range, in a block or not, by position:
it SHALL check the range's length against `maxRangeLength` and then run the body for each integer
in turn. A range loop with no key SHALL NOT allocate a list of the range's integers or of values
standing for them, on its first build or when a rerun matches its rows, and what it holds while it
runs SHALL grow with the iterations it has run, not with the range's length. A keyed range loop
SHALL evaluate the key of every item before any row is matched, as `reactive-runtime` requires, and
the list of those keys SHALL be the only list it holds that grows with the range's length.

#### Scenario: A huge range costs nothing before its first row
- **WHEN** a session's root renders `for i in 0..n { <i /> }` with `n` = 100,000,000 under a raised
  `maxRangeLength` and `maxLiveNodes` = 1,000
- **THEN** `start` SHALL fail naming `maxLiveNodes`
- **AND** the call SHALL allocate less than 16 MiB in all, as a counting allocator measures it

#### Scenario: A range iterates in order
- **WHEN** a block renders `for i in 2..=4 { <b>{i}</b> }`
- **THEN** the rows SHALL hold `2`, `3` and `4`, with the same batch as before the change

#### Scenario: A keyed range still checks its keys first
- **WHEN** a block renders `for i in 0..3 key 0 { <b>{i}</b> }`
- **THEN** the build SHALL fail with `nx-ir-duplicate-key` before any row is built
