## ADDED Requirements

### Requirement: The TypeScript runtime generates JavaScript bodies from a program's IR
`@nx-lang/ir-runtime/compile` SHALL export a function that takes a prepared and linked program and
returns one ES module as text. The module SHALL be made from the program's IR nodes and templates
section, read with the runtime's own reader and derivation, and not from HIR. It SHALL hold a
compiled function for each hole body the session can ask for, for each NX function those bodies
and the program's handlers can reach, and for each action handler's body, except those it leaves
out. It SHALL import only the runtime's compiled helper module. It SHALL record the version of that
helper module, a hash of the image bytes it was made from, and a coverage record that names each
body, function or handler left out and why. The package SHALL ship a command that writes the
module for one or more images to a file.

#### Scenario: A module for a program
- **WHEN** the generator is given the prepared and linked jfb `app.nx`
- **THEN** it SHALL return a module whose coverage record leaves nothing out

#### Scenario: A construct the generator does not handle
- **WHEN** a program has a body the generator does not compile
- **THEN** the module SHALL leave that body out, and its coverage record SHALL name the body and the
  reason

#### Scenario: The command writes a module
- **WHEN** a build runs the command on an image and an output path
- **THEN** the output path SHALL hold the module the generator returns for that image

### Requirement: A session runs compiled bodies through the compiled option
`startSession`, `renderOnce` and `reload` SHALL take an optional `compiled` option, the export of a
generated module. With it, each body, function or handler the module holds SHALL run its compiled
function, and each one it leaves out SHALL run on the IR evaluator. A module whose image hash is
not the hash of the program's image, or whose helper version is not the runtime's, SHALL fail the
call with `nx-ir-compiled` and SHALL start, render or reload nothing. With `requireCompiled` set, a
module that leaves out any body the program can reach SHALL fail the call with `nx-ir-compiled`.
Without `compiled`, a call SHALL run as it does today.

#### Scenario: A module for another image
- **WHEN** a host starts a session on a program with the module made from an earlier version of it
- **THEN** `startSession` SHALL fail with `nx-ir-compiled` and no session SHALL start

#### Scenario: A body left out falls back
- **WHEN** a session runs with a module that leaves out one hole body
- **THEN** that hole SHALL run on the IR evaluator, and every batch SHALL be the one the session
  writes without the module

#### Scenario: Strict mode refuses a partial module
- **WHEN** a host starts a session with `requireCompiled` and a module that leaves out a body
- **THEN** `startSession` SHALL fail with `nx-ir-compiled`

### Requirement: Compiled bodies change no output
A session with compiled bodies SHALL write the batches, mirror values, failures, fuel, meter counts
by site, census, identity paths and reload reports that the same session writes without them, and
`renderOnce` SHALL give the same render-once records. Compiled code SHALL charge the fuel events
the IR evaluator charges, at the same points and sites, and SHALL note the reads of a body whose
reads are not exact at the points the evaluator notes them. A failure in compiled code SHALL be
the diagnostic the evaluator gives, with the same code, node and limit.

#### Scenario: Session scripts through compiled bodies
- **WHEN** the session runner runs every script in `specs/value-stream/runtime/` with compiled
  modules, in the guarded and the metered build
- **THEN** every step SHALL match its golden, fuel and meter report included

#### Scenario: Render-once records through compiled bodies
- **WHEN** the render-once runner renders every record in `specs/value-stream/render-once/` with
  compiled modules
- **THEN** every value, failure, fuel count and meter report SHALL match its record

#### Scenario: A runaway loop in a compiled handler
- **WHEN** a compiled handler runs a loop that exceeds `maxFuel`
- **THEN** the dispatch SHALL fail with `nx-ir-resource-limit` naming `maxFuel`, as it does without
  the module, and SHALL change nothing

#### Scenario: The stress replay agrees
- **WHEN** the runner replays the Rust stress scripts with compiled modules
- **THEN** every step SHALL match the Rust session

### Requirement: The metered build checks compiled bodies against the evaluator
The metered build SHALL have a switch under which each compiled body also runs on the IR evaluator
with the same context, and the call SHALL fail when the two give a different value, failure or set
of reads. The guarded build SHALL hold no part of this check.

#### Scenario: A compiled body that differs
- **WHEN** the check is on and a compiled body gives a value the evaluator does not give
- **THEN** the call SHALL fail, naming the module, the node and both values

### Requirement: Only trusted programs are compiled, and never at run time
The runtime SHALL NOT compile a program while a session runs, and SHALL NOT call `eval` or
`new Function`. The generator SHALL write every literal from the program as a JSON string literal
and SHALL use no name from the program's source as a JavaScript identifier. The documentation SHALL
state that a module runs with the host's authority, that only programs the host builds and ships
are to be compiled, and that a program received at run time runs on the IR evaluator or the wasm
engine.

#### Scenario: Hostile names and strings
- **WHEN** the generator compiles a program whose strings and declaration names hold JavaScript
  syntax
- **THEN** each SHALL appear in the module only inside a string literal, and the module SHALL run
  the program's corpus steps as the evaluator does

#### Scenario: A runtime with no code generation
- **WHEN** a session with a compiled module runs in a host that forbids `eval` and `new Function`
- **THEN** it SHALL start and run as it does elsewhere

### Requirement: A reload takes a module for the new image or none
`reload` SHALL take the module made for the new program's image, or no module. With no module, the
reloaded program SHALL run on the IR evaluator. Which state a reload keeps SHALL NOT depend on
whether either program ran compiled.

#### Scenario: Reload to a new module
- **WHEN** a session running with a module reloads a program whose only change is a label, with the
  module made for the new image
- **THEN** the reload SHALL write the reset and report the reload's golden gives, and the session
  SHALL then run the new module's bodies

#### Scenario: Reload with no module
- **WHEN** a session running with a module reloads a new program with no module
- **THEN** the reload SHALL succeed, and the new program SHALL run on the IR evaluator

### Requirement: The benchmark measures compiled apps against Solid and React
The jfb harness SHALL build compiled variants of its NX apps and SHALL report them beside React,
Solid and the interpreted apps, with the JS heap, the heap without compiled code, the compiled code
and the bundle size. `bench/steps.mjs` SHALL take a choice of interpreted or compiled bodies and
report both.

#### Scenario: A gate run with compiled apps
- **WHEN** the owner runs the gate with the compiled apps named
- **THEN** the report SHALL give each row's ratio of a compiled app to Solid, to React and to its
  interpreted app, and the heap and bundle of each
