## MODIFIED Requirements

### Requirement: The Rust IR runtime does not depend on the NX compiler
The Rust IR runtime SHALL be a crate whose dependency closure contains the NX IR format crate and
the NX value crate and the value-stream crate, and no crate that parses, lowers, type-checks or emits NX. The NX IR format —
its constants, kind tables, image writer, validating reader and explainer — SHALL be available from
a crate that the emitter and the runtime both depend on and that depends on neither.

#### Scenario: A host builds the runtime without the compiler
- **WHEN** a Rust project depends on the IR runtime crate alone
- **THEN** the build SHALL NOT compile the NX syntax, HIR, type-checking or codegen
  crates

#### Scenario: The emitter and the runtime share one format implementation
- **WHEN** the emitter writes an image and the runtime reads it
- **THEN** both SHALL use the same schema version, runtime ABI, feature names and kind numbers from
  the format crate

#### Scenario: The value-stream crate is the only new dependency
- **WHEN** the runtime crate's dependency closure is listed
- **THEN** its NX crates SHALL be the format crate, the value crate and the value-stream crate

### Requirement: Rust runtime resource-limit diagnostics name the limit
Every diagnostic the Rust runtime reports with the code `nx-ir-resource-limit` SHALL carry the name
of the limit that was reached and, where the limit is a number, its value, as data beside the
message. A limit the TypeScript runtime also has SHALL carry the name the TypeScript runtime gives
it: `maxOperations`, `maxInputSize`, `maxCallDepth`, `maxRangeLength` and `maxExpressionNesting`. The limits only
the Rust runtime has SHALL be named `maxStackBytes` for the native stack an evaluation may use,
`maxValueNesting` for the nesting of a value at the host boundary or in component state,
`maxComponentDepth` for the nesting of component instances in a session, `maxInstanceDepth` for the
nesting of template instances in a session, `maxFuel` for the fuel of one call of a session,
`maxLiveNodes` for the nodes live in a session's stream and `maxBatchCells` for the cells of one
batch. A diagnostic with
any other code SHALL carry no limit.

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
  the default options
- **THEN** the diagnostic's limit SHALL have the name `maxComponentDepth` and the value `100`

#### Scenario: The fuel is named
- **WHEN** a session's flush fails for exhausted fuel under the default options
- **THEN** the diagnostic's limit SHALL have the name `maxFuel` and the value `10000000`

### Requirement: A stored instance keeps the overrides its handlers captured
The serialized form of a component instance SHALL hold, for each handler, the overrides it captured
as well as its node and captured slots. A list of overrides that several handlers share SHALL be
written once. A restored handler SHALL run, and compare, as the original did. Restoring SHALL check
every captured override against the program, as part of checking that the instance's contents are
handlers of that program. An entry that is not of the `$env` entry shape, that names an
environment value the program does not declare, or that holds a formula the program would refuse
SHALL make restoring fail with a diagnostic, not a panic.

#### Scenario: A restored handler keeps its provide
- **WHEN** a host initializes a component that binds a handler reading `env.mode` inside
  `provide env.mode="block"`, serializes the instance, restores it in a process that has prepared the
  same images, and dispatches the handler's token
- **THEN** the handler SHALL read `"block"`, as against the original instance

#### Scenario: Handlers under one provide share their stored overrides
- **WHEN** a component renders a thousand rows inside one `provide`, each binding a handler that
  reads the environment
- **THEN** the serialized instance SHALL hold the captured list of overrides once

#### Scenario: An altered captured override is refused
- **WHEN** a serialized instance's handler holds a captured override that names an environment value
  the program does not declare
- **THEN** restoring SHALL fail with a diagnostic and SHALL NOT panic

### Requirement: Rust runtime builds for the WebAssembly targets hosts use
The Rust IR runtime crate and the crates it depends on SHALL build for `wasm32-unknown-emscripten`
and `wasm32-wasip1` without features, patches or a C toolchain, and the repository's continuous
integration SHALL check both on every pull request. The runtime's documentation SHALL state how
much stack a release build's deepest permitted evaluation was measured to use on a WebAssembly
target, and what a host whose stack is smaller than the default budget sets: a stack budget no
larger than what is free where it calls the runtime, or a larger stack at link time.

#### Scenario: A pull request that breaks a WebAssembly build fails
- **WHEN** a change makes the runtime crate, the format crate, the value crate or the value-stream
  crate fail to compile
  for `wasm32-unknown-emscripten` or `wasm32-wasip1`
- **THEN** the pull request's build SHALL fail naming the target

#### Scenario: A host on a small stack finds what to set
- **WHEN** a host author reads the runtime crate's README
- **THEN** it SHALL say that the thread calling the runtime needs the stack budget free
- **AND** it SHALL give the measured stack use on a WebAssembly target and the option that lowers
  the budget

### Requirement: Rust runtime places markup formulas
The Rust IR runtime SHALL accept modules that require `environment-v4`, SHALL evaluate `envContent`
nodes, stamp, place, run, settle and compare markup formulas, write and read their host form, and run
the handlers they make, as `nx-ir-format`, `environment-values` and `component-action-handlers`
define, with the same results and operation counts as the TypeScript runtime. Every API that returns
a component's rendered output or an entrypoint's result SHALL place it. A stored instance SHALL write
a formula held in its props, in an `$env` entry's value or in a handler's captured slots or captured
overrides in host form, and restoring SHALL check it as captured overrides
are checked, failing with a diagnostic, not a panic. A session SHALL place markup as `reactive-runtime`
defines: an `envContent` node yields the fragment of its body, a fragment's instance reads the
environment of its place, and a markup formula that a host's value or forced data holds is placed as
the fragment of its markup. A session sends no formula, since it renders every authored component.

#### Scenario: Operation counts match the TypeScript runtime
- **WHEN** both runtimes evaluate and dispatch the `environment-placed-content` corpus program
- **THEN** their results, rendered outputs, effects and operation counts SHALL be the same

#### Scenario: A restored instance keeps its markup
- **WHEN** a host serializes a `Box` instance whose `body` prop holds a markup formula and restores
  it in a process that has prepared the same images
- **THEN** rendering the restored instance SHALL give the output the original gave

#### Scenario: A session places what ordinary evaluation places
- **WHEN** the `environment-placed-content` corpus program's roots are built by a session and by
  ordinary evaluation followed by the bare lifecycle
- **THEN** a mirror of each first batch SHALL read the value the lifecycle gives

## ADDED Requirements

### Requirement: Rust runtime exports the session and no instance tree
The Rust IR runtime SHALL export `Session`, `SessionOptions`, the dispatch report and
`Program::render_once`, as `reactive-runtime` defines them, and SHALL NOT export `InstanceTree`,
`TreeChanges` or `take_changes`. A `Session` SHALL be `Send`. The session options SHALL hold the
guards of `reactive-runtime` and the call depth, range length, stack budget, input limit and
component depth of the runtime options, and SHALL hold no operation budget. The crate's README SHALL
document the session with a compiled example that starts one, applies its batches to a mirror,
dispatches and flushes. The value-evaluation APIs and the bare component lifecycle SHALL keep their
signatures, results, diagnostics and operation counts.

#### Scenario: The instance tree is gone
- **WHEN** a Rust project names `nx_ir_runtime::InstanceTree`
- **THEN** it SHALL fail to compile

#### Scenario: The corpus counts are unchanged
- **WHEN** the conformance corpus is run through the value-evaluation APIs after this change
- **THEN** every recorded value and operation count SHALL be unchanged
