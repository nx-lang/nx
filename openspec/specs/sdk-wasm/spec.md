# sdk-wasm Specification

## Purpose

The NX compiler, NX IR codegen and language service as a WebAssembly module, and the
`@nx-lang/sdk-wasm` package that loads it in a browser or in Node: build a program from source, emit
NX IR, and answer editor queries over in-memory documents, with no server and no native addon.
## Requirements
### Requirement: WASM SDK package is source-buildable and host-agnostic
The repository SHALL expose a package named `@nx-lang/sdk-wasm` under the bindings area, backed by a
Rust crate in the same directory that compiles the NX compiler, NX IR codegen, language service and
reactive session to one WebAssembly module targeting WASI preview 1. The package SHALL load in a modern browser and in
Node without a native addon, and its build SHALL be reproducible from a clean checkout with the
toolchain the repository documents and pins.

#### Scenario: Package layout is discoverable
- **WHEN** a contributor inspects the bindings area
- **THEN** the wasm package's Rust crate, TypeScript wrapper, declarations, package metadata, tests
  and documentation SHALL be discoverable from that package root

#### Scenario: Build is reproducible from a clean checkout
- **WHEN** the package is built on a machine with the documented toolchain and no cached artifacts
- **THEN** the build SHALL fetch the pinned WASI sysroot it needs into a gitignored location
- **AND** it SHALL produce the module and the wrapper without steps performed outside the build

#### Scenario: Module needs only standard WASI imports
- **WHEN** the built module's imports are listed
- **THEN** every import SHALL belong to the WASI preview 1 namespace
- **AND** the module SHALL instantiate under Node's built-in WASI implementation and under a
  browser WASI shim with no host-specific imports

#### Scenario: Package documents its scope
- **WHEN** a consumer reads the package's documentation
- **THEN** it SHALL identify the package as browser and Node access to compilation, NX IR generation,
  the language service and a reactive session over a built program
- **AND** it SHALL say that the session runs UI from a program built in the same module, and SHALL
  direct evaluation of functions and of persisted NX IR to the TypeScript IR runtime and
  filesystem-backed workflows to the Node SDK

### Requirement: The module's ABI is versioned and self-describing
The module SHALL export an ABI version the wrapper checks at load time, and SHALL exchange every
input and output as UTF-8 bytes in the module's memory through allocation and release functions the
module itself exports, so the wrapper never guesses at memory layout or reuses memory the module
owns.

#### Scenario: Version mismatch is refused
- **WHEN** the wrapper loads a module whose ABI version is not the one it was written against
- **THEN** loading SHALL fail with an error naming both versions
- **AND** no query SHALL be attempted against that module

#### Scenario: Results are released after reading
- **WHEN** the wrapper reads a result the module produced
- **THEN** it SHALL release that result through the module's release function before returning
- **AND** repeated calls SHALL NOT grow the module's memory by the size of the results produced

### Requirement: Program artifacts build from source and emit NX IR
The SDK SHALL build a program artifact from a workspace of in-memory modules, each with a logical
identity, its source text and an optional version string, together with an entry identity and an
optional list of identities every other module imports implicitly. Building from a single source
text and a file name SHALL remain available as the one-module case. From a built artifact the SDK
SHALL emit NX IR for the modules the caller names, or for the entry alone by default, returning one
artifact per module as bytes with its metadata, and SHALL include the debug section only when
asked. Build failures SHALL be reported as structured diagnostics with the same shape and property
names the Node SDK reports, each against the identity of the module it belongs to.

#### Scenario: Valid source builds and emits IR
- **WHEN** a caller builds an artifact from a single source that compiles
- **AND** asks it for NX IR
- **THEN** the result SHALL carry one artifact's bytes and the same metadata the Node SDK reports
- **AND** the bytes SHALL be identical to what the Node SDK emits for the same source, file name
  and options

#### Scenario: The bytes are the caller's
- **WHEN** a caller receives an artifact's bytes and the SDK's result has been released
- **THEN** the bytes SHALL remain readable
- **AND** the IR runtime SHALL prepare them

#### Scenario: A snippet is emitted without the catalog it uses
- **WHEN** a caller builds a workspace of `drawnui` at version `9` and `input.nx`, with `drawnui`
  implicitly imported and `input.nx` as the entry
- **AND** asks for NX IR
- **THEN** the result SHALL carry one artifact, for `input.nx`, whose module table names `drawnui`
  with version `9`
- **AND** the artifact SHALL be free of `drawnui`'s declarations and of any debug section

#### Scenario: A catalog is emitted on its own
- **WHEN** a caller builds a workspace of `drawnui` alone with `drawnui` as the entry
- **AND** asks for NX IR
- **THEN** the result SHALL carry one artifact for `drawnui` whose module table holds only itself

#### Scenario: The SDK emits debug data on request
- **WHEN** a caller asks the SDK for NX IR with the debug section
- **THEN** the artifact SHALL carry spans and source text, and SHALL otherwise equal the artifact
  emitted without them

#### Scenario: Invalid source reports diagnostics
- **WHEN** a caller builds a workspace in which `input.nx` does not compile
- **THEN** the build SHALL throw an SDK evaluation error carrying every diagnostic
- **AND** each diagnostic SHALL carry its severity, code, message and labels with byte and
  line-column spans against `input.nx`, never shifted by another module's text

#### Scenario: Artifact lifecycle is explicit
- **WHEN** a caller disposes an artifact
- **THEN** subsequent operations on it SHALL throw the SDK's disposed-resource error
- **AND** disposing twice SHALL be allowed

### Requirement: Language snapshots answer editor queries over in-memory documents
The SDK SHALL expose a language snapshot constructed from in-memory documents, each with a logical
URI, source text and optional identity and version, that answers hover, completions, diagnostics
and document symbols with the `language-protocol` answer shapes. The snapshot SHALL NOT require any
document to exist on a filesystem.

#### Scenario: Answers match the Node SDK
- **WHEN** the same documents and positions are queried through the wasm SDK and the Node SDK
- **THEN** the hover, completion, diagnostic and document symbol answers SHALL be equal

#### Scenario: Invalid input is reported as an SDK error
- **WHEN** a caller constructs a snapshot with an unparseable URI or two documents sharing an
  identity
- **THEN** construction SHALL throw an SDK evaluation error whose message names the offending URI
  or identity

#### Scenario: Snapshot lifecycle is explicit
- **WHEN** a caller disposes a snapshot
- **THEN** subsequent queries SHALL throw the SDK's disposed-resource error
- **AND** disposing twice SHALL be allowed

### Requirement: A trapped module is reported, not reused
The SDK SHALL surface a trap inside the module as a crashed-host error on the call that trapped.
Because the module cannot unwind, a panic or an out-of-bounds access inside it ends the instance,
so the SDK SHALL refuse every later call on the same host with the same error, and SHALL let the
caller load a fresh host from the already-compiled module without fetching it again.

#### Scenario: A trap is reported on the call that caused it
- **WHEN** a call into the module traps
- **THEN** that call SHALL throw a crashed-host error that names the operation
- **AND** it SHALL NOT return a partial result

#### Scenario: A crashed host stays crashed
- **WHEN** any call is made on a host that has trapped
- **THEN** it SHALL throw the crashed-host error without entering the module

#### Scenario: A replacement host is cheap
- **WHEN** a caller creates a new host from the compiled module after a trap
- **THEN** the new host SHALL answer queries normally
- **AND** creating it SHALL NOT require downloading or recompiling the module

### Requirement: The wasm SDK carries parity tests
The package SHALL carry tests that run the module under Node and compare its NX IR and language
answers with the Node SDK's over the same inputs, so a divergence between the two bindings fails the
build rather than reaching a site.

#### Scenario: Parity is checked in the workspace test run
- **WHEN** the workspace's tests run
- **THEN** the wasm SDK's parity tests SHALL run against the module built in that same run
- **AND** a difference in IR text, metadata, or any language answer SHALL fail them

### Requirement: The wasm SDK is published to npm with its module inside
The `@nx-lang/sdk-wasm` package SHALL be publishable and published to the npm registry, and the
published package SHALL contain the built WebAssembly module so that a consumer installs the
compiler with the package and needs no Rust toolchain, checkout or separate download.

#### Scenario: A consumer installs the compiler from the registry
- **WHEN** a JavaScript project installs the published `@nx-lang/sdk-wasm` package
- **THEN** it SHALL be able to import the browser entry, resolve the module's URL through the
  package's `nx.wasm` export, and build a program artifact without any file from an NX checkout

#### Scenario: The published package is what the workspace tests
- **WHEN** the package is packed for publication
- **THEN** the module inside it SHALL be the one the workspace's parity tests ran against for the
  same version

### Requirement: An in-process language service sees host documents through implicit imports
The SDK SHALL provide an implementation of the protocol's `NxLanguageService` interface that
answers queries in the same process from language snapshots. The service SHALL accept documents
the host always includes alongside the queried document set and a list of identities every queried
document imports implicitly, so a host's context declarations are visible to hover, completion and
diagnostics without appearing in the queried document's text. Its answers SHALL match those of a
snapshot built from the same documents, and identical document sets SHALL share one analysis.

#### Scenario: Hover through an implicit import
- **WHEN** the service is constructed with a `drawnui` document declaring a component and `drawnui`
  as an implicit import
- **AND** a hover query lands on a tag naming that component in the queried document
- **THEN** the answer SHALL carry that component's signature
- **AND** its range SHALL be expressed in the queried document's own lines and columns

#### Scenario: Completions through an implicit import
- **WHEN** a completion query lands inside an opening tag of an implicitly imported component
- **THEN** the answer SHALL offer that component's properties

#### Scenario: A fault in a host document is not the queried document's
- **WHEN** a diagnostics query is answered and a diagnostic belongs to a host-supplied document
- **THEN** it SHALL be reported against that document's URI, not the queried document's

#### Scenario: Repeated queries over unchanged text analyze once
- **WHEN** several queries arrive for the same document set
- **THEN** the documents SHALL be analyzed once
- **AND** each answer SHALL carry the version the request that asked for it supplied

#### Scenario: Cancellation is honored
- **WHEN** a caller cancels the signal it passed before the answer is produced
- **THEN** the returned promise SHALL reject with an abort error

### Requirement: The SDK explains an NX IR artifact
The SDK SHALL render an NX IR image it is given as the same readable text the CLI's `ir explain`
prints for that image, so an artifact can be read on the page that holds it. A malformed image
SHALL be reported as an SDK error carrying the diagnostic rather than as a trap.

#### Scenario: A page reads an artifact it holds
- **WHEN** a page holds the bytes of an artifact and asks the SDK to explain them
- **THEN** it SHALL receive the text the CLI would print for that artifact

#### Scenario: A damaged artifact is reported
- **WHEN** a page asks the SDK to explain bytes that are not a valid image
- **THEN** the SDK SHALL throw an error naming what is malformed
- **AND** the module SHALL remain usable

### Requirement: The wasm SDK loads shared libraries once and builds against them
The wasm SDK SHALL expose a library registry on a host that loads in-memory libraries, and build
contexts created from it that workspace builds and workspace validation accept. Libraries loaded
into a registry SHALL be analyzed once and reused by every build and validation that uses a build
context from that registry, until the registry is disposed. Registries and build contexts SHALL
follow the SDK's explicit lifecycle and crashed-host rules.

#### Scenario: Many tenant builds reuse one analyzed library
- **WHEN** a host loads `libraries/chat-link` and `libraries/question-flow` into a registry
- **AND** builds 100 different tenant workspaces against a build context from that registry
- **THEN** each build SHALL resolve the libraries through the snapshots loaded once
- **AND** the libraries SHALL NOT be re-analyzed per build

#### Scenario: Disposed registries are refused
- **WHEN** a caller disposes a registry and then creates a build context from it
- **THEN** the call SHALL throw the SDK's disposed-resource error

#### Scenario: A crashed host invalidates its registries
- **WHEN** a call on a host traps
- **THEN** every registry and build context on that host SHALL report the crashed-host error
- **AND** a fresh host from the same compiled module SHALL be able to load the libraries again

### Requirement: Library modules emit NX IR images
A program built against loaded libraries SHALL be able to emit an NX IR image for any library
module in its module table, named by an identity that combines the library root and the
library-relative module identity, and recording the library's version. Each library module image
SHALL be identical whichever tenant program it was emitted from, so a host can prepare it once and
link many entry modules against it.

#### Scenario: A library module image is independent of the tenant program
- **WHEN** two different tenant workspaces are built against the same loaded `libraries/question-flow`
- **AND** each emits the image for `libraries/question-flow/QuestionFlow.nx`
- **THEN** the two images SHALL be byte-identical

#### Scenario: Entry images link to library images
- **WHEN** a caller emits the entry module and every library module it links against
- **THEN** the IR runtime SHALL prepare each image and link the entry against the library images
  by the identities and versions recorded in the entry's module table

### Requirement: A built program artifact reports its warnings
A program artifact that builds SHALL report the diagnostics its build produced without failing —
warnings, info and hints — in the same shape a build failure's diagnostics take, each against the
identity of the module it belongs to. A program with none SHALL report an empty list.

#### Scenario: A warning from a build that succeeds is reported
- **WHEN** a caller builds an artifact from the source `/// See [Missing].` followed by
  `let root() = { 42 }`
- **THEN** the build SHALL succeed and the artifact SHALL evaluate to `42`
- **AND** the artifact's diagnostics SHALL be one `unresolved-doc-link` warning labeled at line 1

#### Scenario: A clean build reports no diagnostics
- **WHEN** a caller builds an artifact from `let root() = { 42 }`
- **THEN** the artifact's diagnostics SHALL be empty

### Requirement: The wasm SDK reaches standard libraries with no registry
Every wasm SDK entry point that analyzes or builds NX source SHALL resolve standard libraries from
the source the module carries: a single-source build, a workspace build, workspace validation, a
library load, a language snapshot and the in-process language service. No registry, build context,
document or option SHALL be needed for an `import "@nx/<name>"` to resolve, and the root of a
standard library SHALL be accepted wherever the SDK accepts implicit imports. A program that links a
standard library SHALL emit that library's module image by its identity through the same emit call
that emits any library module, with metadata carrying the identity and an image that records the
library's version, which an IR runtime answers when it prepares the image. The
answers SHALL equal the Node SDK's for the same inputs.

#### Scenario: A single source imports the agent library
- **WHEN** a caller builds an artifact from the source `import "@nx/agent"` followed by `let root() = { <Agent name="support">Be brief.</Agent> }`, with no build context
- **THEN** the build SHALL succeed
- **AND** the emitted IR, executed through an IR runtime, SHALL produce an Agent with instructions `Be brief.` and name `support`

#### Scenario: Tenant source uses the agent library through a host's libraries
- **WHEN** a host loads `libraries/chat-link`, whose module contains `import "@nx/agent"`, into a registry
- **AND** builds a tenant workspace against a build context from it with implicit imports `["libraries/chat-link", "@nx/agent"]`
- **THEN** the tenant source SHALL use both libraries' declarations with no import line

#### Scenario: The library image is emitted beside the entry
- **WHEN** a caller asks that artifact for NX IR for the entry and `@nx/agent/agent.nx`
- **THEN** the result SHALL carry two artifacts, and the second's metadata SHALL name `@nx/agent/agent.nx`
- **AND** the second image, prepared by `@nx-lang/ir-runtime`, SHALL answer the library's version, equal to the version the entry image records for it
- **AND** `@nx-lang/ir-runtime` SHALL prepare both, link the entry against the library image and evaluate `root`

#### Scenario: Parity with the Node SDK
- **WHEN** the same workspace importing `@nx/agent` is built through the wasm SDK and the Node SDK
- **THEN** the emitted entry and library images SHALL be byte-identical and the diagnostics equal

### Requirement: A program artifact exports function and type schemas
A program artifact built by the wasm SDK SHALL answer the two queries `declaration-schema-export`
defines: the schema of a function and the schema of a declared type, each named by a module
identity, which defaults to the entry module, and a name. The function query SHALL accept the list
of host-supplied types, and the type query SHALL accept the direction. Both SHALL return plain JSON
data: the schema documents as JSON Schema objects a caller can store or serialize as they are, the
documentation as strings, and diagnostics in the shape the SDK's build diagnostics take.

A type with no JSON form SHALL be answered as data, with the diagnostic in the answer and the
affected schema absent, never thrown. A reference that names nothing SHALL throw the SDK's
evaluation error carrying the `schema-unknown-declaration` diagnostic. Neither query SHALL evaluate
the program, and the artifact SHALL remain usable after either. The queries SHALL follow the SDK's
disposed-resource and crashed-host rules, and SHALL be answered for functions and types in the
modules of in-memory libraries the artifact was built against.

#### Scenario: A host derives a tool definition while compiling
- **WHEN** a host builds a workspace artifact whose entry module declares a documented function
  `findPlans`, and calls the function query for it
- **THEN** it SHALL receive the function's description, its parameter entries, an input schema and
  an output schema as JSON objects
- **AND** the same artifact SHALL then emit the NX IR image that `@nx-lang/ir-runtime` runs the
  function from

#### Scenario: The schemas outlive the artifact
- **WHEN** a caller has received a function's schemas and disposes the artifact
- **THEN** the schema objects SHALL remain readable and serializable

#### Scenario: A library function is described
- **WHEN** an artifact is built against a build context whose registry loaded `libraries/catalog`
- **AND** the caller asks for the schema of a function in `libraries/catalog/Plans.nx`
- **THEN** the query SHALL answer as it does for a function of the entry module

#### Scenario: A type with no JSON form is data, not an exception
- **WHEN** a caller asks for the schema of a function with a function-typed parameter
- **THEN** the call SHALL return an answer with no input schema and a `schema-inexpressible-type`
  diagnostic
- **AND** it SHALL NOT throw

#### Scenario: An unknown function throws
- **WHEN** a caller asks for the schema of a function the program does not declare
- **THEN** the call SHALL throw an `NxEvaluationError` whose diagnostic has the code
  `schema-unknown-declaration`

#### Scenario: A disposed artifact is refused
- **WHEN** a caller asks a disposed artifact for a schema
- **THEN** the call SHALL throw the SDK's disposed-resource error

#### Scenario: The ABI version moves with the new exports
- **WHEN** the wrapper for this version loads a module built before these exports existed
- **THEN** loading SHALL fail with the version mismatch error, naming both versions

### Requirement: The schema export is released with doc comments
The published `@nx-lang/sdk-wasm` package that first carries the schema export SHALL also carry the
`///` doc comment support the descriptions come from, so that a host installing that version gets
descriptions from documented source with no other package or setting. The package's documentation
SHALL describe the two queries, state that they are the supported way to read a program's types and
documentation, and direct a host that only executes IR to derive schemas when it compiles and to
store them with the image.

#### Scenario: A consumer gets descriptions from the registry package
- **WHEN** a JavaScript project installs the published package at that version and builds source
  whose function and parameters carry `///` comments
- **THEN** the function query SHALL return those comments as descriptions

#### Scenario: The documentation names the supported path
- **WHEN** a consumer reads the package's documentation
- **THEN** it SHALL find the schema queries, their options, and the diagnostics they report

### Requirement: Program artifacts spell runtime values as annotated NX text
A program artifact built by the wasm SDK SHALL offer `formatValue(value, options)`, which SHALL take
a value in the canonical JSON output format, as the IR runtimes return it, and return an
`NxValueText` annotated against the artifact's declarations and type information. Formatting
SHALL NOT execute the program. An
`ActionHandler` record, which the runtimes return for a handler, SHALL be spelled as that record,
with its `action` and `token` properties, rather than refused. Canonical JSON does not tell a whole
`float64` from an `int`, nor a constant union case from a string, so a number or a string SHALL be
read by the type its position declares, a record's property, in the entry module or a library the
program links, or the type `options.type` names for the whole value. A whole number SHALL be an
`int` when no position declares its type or the position's type is a type parameter, which the
value does not carry. `options.state` SHALL name a component of the entry module whose
state the value is, and the value SHALL then be spelled one `name=value` per line, in the order the
component declares its state fields, each read by its field's type and declared at that field. A
value that is not in the canonical format, or that has no NX spelling for another reason, SHALL fail
with an `NxEvaluationError` whose diagnostic says where in the value the problem is, and the
artifact SHALL remain usable afterwards. The program is not evaluated.

#### Scenario: A rendered component
- **WHEN** a host builds a program declaring `external component <Button label:string emits {
  Tapped { } } />` and calls `formatValue` with `{ "$type": "Row", "content": [{ "$type":
  "Button", "label": "Add", "onTapped": { "$type": "ActionHandler", "action": "Button.Tapped",
  "token": "h1-1" } }] }`
- **THEN** the text SHALL spell the `Row` element holding a `Button` element whose `onTapped`
  property is `<ActionHandler action="Button.Tapped" token="h1-1" />`
- **AND** the `Button` node's declaration SHALL be the span of its declaration

#### Scenario: The same text as root's
- **WHEN** a host evaluates a program's `root` through an IR runtime and passes the result to
  `formatValue`, and that value holds no action handler and no number outside a declared property
  or in a property typed by a type parameter
- **THEN** the text SHALL spell that canonical value using the declared types
- **AND** formatting SHALL NOT execute root or any component

#### Scenario: A whole float
- **WHEN** a program declares `type Size = { width:float64 }` and a host formats
  `{ "$type": "Size", "width": 3 }`
- **THEN** the text SHALL be `<Size width=3.0 />`

#### Scenario: A number with its type given
- **WHEN** a host formats `3` with `{ type: "float64" }`, and `3` with no options
- **THEN** the texts SHALL be `3.0` and `3`

#### Scenario: A component's state
- **WHEN** a program declares `component <Counter />` with `state { count:int = 0 ratio:float64 =
  1 }` and a host formats `{ "ratio": 1, "count": 4 }` with `{ state: "Counter" }`
- **THEN** the text SHALL be `count=4` and `ratio=1.0` on two lines, each a property node declared
  at its state field

#### Scenario: A value outside the canonical format
- **WHEN** a host calls `formatValue` with a record whose `$type` is not a string
- **THEN** it SHALL throw an `NxEvaluationError` naming the value's pointer
- **AND** the artifact SHALL answer later calls

### Requirement: Annotated text nodes carry their value's pointer
Every node of an `NxValueText` the wasm SDK returns, from `formatValue()`, SHALL
carry `pointer`: the RFC 6901 JSON pointer of its value within the value's canonical JSON form. A
property node SHALL carry the pointer of the property's value, the whole value's pointer SHALL be
the empty string, and an item of a sequence SHALL be addressed by its index.

#### Scenario: Pointers into a rendered output
- **WHEN** a host formats the `Row` of the previous requirement
- **THEN** the `Button` record's node SHALL carry `/content/0`, the `onTapped` property's node and
  the `ActionHandler` record's node SHALL both carry `/content/0/onTapped`, and the `Row` node SHALL
  carry the empty string

### Requirement: WASM compiler SDK leaves execution to an IR runtime
The WASM compiler SDK SHALL NOT expose `evaluateNx()` or its native evaluation export. The only
execution it offers SHALL be a reactive session, run by the Rust IR runtime inside the module over a
program the SDK built; it SHALL offer no function evaluation and SHALL NOT execute persisted NX IR.
It SHALL retain IR generation and `formatValue()` without linking the retired interpreter. Removal
of a native export SHALL be reflected in a new ABI version and corresponding wrapper compatibility
checks.

#### Scenario: Compile execute and format are separate operations
- **WHEN** a host builds source, executes the emitted IR in a runtime and formats the canonical result
- **THEN** the formatter SHALL return annotated NX text without executing source

#### Scenario: An older wrapper is rejected
- **WHEN** the wrapper built by this change loads a module of the ABI version before it, which has no
  realized item exports, or an older one that still exports `nx_wasm_program_evaluate_nx`
- **THEN** loading SHALL fail with the version mismatch error, naming the wrapper's version, 14, and
  the module's
- **AND** it SHALL fail before calling any export whose shape changed

#### Scenario: The SDK offers a session and no evaluation
- **WHEN** a consumer lists the SDK's exports
- **THEN** they SHALL include starting a session and SHALL include no function that evaluates a
  function entrypoint or an NX IR artifact

### Requirement: The wasm SDK runs a reactive session over a built program
The SDK SHALL start a session of `reactive-runtime` over a program artifact it built, for a root
entrypoint with arguments and root environment values in the SDK's value form, and SHALL return a
session object with `dispatch`, `setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`,
`flush`, `reset`, `reload`, `undoFlush` and `dispose`, and an `itemFailures()` method.
`realizeItem({ node, template, items, index, item, indexParam })` SHALL name the element by its
stream node id and its fields and parameters by name, and SHALL return the realized item's id.
`releaseItem(realized item)` SHALL return nothing. `itemFailures()` SHALL return the realized item
failures of the last successful flush, each a realized item id and the SDK's diagnostics.
`reload(program, { resetAll })` SHALL take another program artifact the SDK built, which the caller
may dispose after the call, and an optional `resetAll` that starts every component instance over,
and SHALL return `{ batch, report }`: the reload's reset batch and the report of the instances that
started over, `{ all, changed, below, unmatched }`, where `all` is a boolean and each list holds `{
component, module, path }` entries as `reactive-runtime` gives them. `startSession` SHALL take a
`keepUndo` option, off by default, which starts the session with `keep_undo`; without it
`undoFlush()` SHALL throw `nx-session-undo`. `undoFlush()` SHALL return the discarded inputs,
written as a failed flush's note writes them. The first batch and each flush's and reload's batch
SHALL be returned as a `Uint8Array` the caller owns, copied out of the module's memory before the
result is released, and a flush that writes no batch SHALL return `undefined`. `dispatch` SHALL take
the bytes `@nx-lang/value-stream` encodes and SHALL return the effects and the stale tokens. A
failed call SHALL throw the SDK's diagnostics error and SHALL leave the session usable; a failed
`reload` or `undoFlush` that returns diagnostics SHALL leave it as it was. A panic in the module
traps and ends the instance, as for every call. A root argument or a dispatch value in the SDK's
value form MAY hold a markup formula in host form (`{ "$type": "$content", … }`, `nx-ir-format`),
which the session SHALL enter as the Rust runtime enters one and place where the program puts it.
The batches hold none, and the mirror and `DomApplier` of `@nx-lang/value-stream` and `@nx-lang/web`
that a page applies them with SHALL accept the content type kind `6` all the same, as `value-stream`
requires. The module SHALL be built with the guard meter. Adding the exports SHALL raise the ABI
version, to `15` for `reload` and `undoFlush`, and the SDK SHALL still expose no `evaluateNx()`.

#### Scenario: A browser host drives a counter end to end
- **WHEN** a page builds a `Counter` program with the SDK, starts a session, applies the first batch
  with `DomApplier` from `@nx-lang/web`, and its button factory dispatches the handler's token
- **THEN** `dispatch` followed by `flush` SHALL return a batch that `DomApplier` applies, and the
  page SHALL show the incremented count

#### Scenario: A flush with no change returns nothing
- **WHEN** `flush` is called with no input since the last flush
- **THEN** it SHALL return `undefined`

#### Scenario: A failed flush throws and the session goes on
- **WHEN** a flush fails for the fuel
- **THEN** the SDK SHALL throw an error carrying `nx-ir-resource-limit`, and a later `dispatch` and
  `flush` on the same session SHALL succeed

#### Scenario: A page realizes an item
- **WHEN** a page starts a session whose root renders a templated list, applies the first batch with
  `HostMirror` from `@nx-lang/value-stream`, calls `realizeItem` for index `0` with `item` `Item`,
  and then `flush`
- **THEN** `realizeItem` SHALL return a realized item id, and the mirror SHALL read that realized
  item's content back after applying the flush's batch

#### Scenario: A page hot reloads a counter
- **WHEN** a page's counter shows `3`, the page builds an edited program that changes the label,
  calls `reload` with it and applies the batch to a new `HostMirror`
- **THEN** the mirror SHALL read the new label with `3`, and the report's lists SHALL be empty

#### Scenario: A page reloads with reset all
- **WHEN** a page's counter shows `3` and the page calls `reload` with the same program and
  `{ resetAll: true }`
- **THEN** a new mirror that applies the batch SHALL read the initial count, and the report SHALL
  have `all` set

#### Scenario: A page undoes a flush it refuses
- **WHEN** a page starts a session with `keepUndo: true`, dispatches a tap, flushes, does not apply
  the batch, and calls `undoFlush`
- **THEN** `undoFlush` SHALL return `["dispatch 0"]`, and the next `flush` SHALL return `undefined`

### Requirement: The wasm SDK's session limits include the item limit
`NxSessionLimits` SHALL take `maxLiveItems` beside the other session limits, by that name, with
the Rust session's default when it is left out, and the SDK SHALL pass it to the session as it
passes `maxLiveNodes`. A value that is not a non-negative safe integer SHALL be refused as the
other limits' are.

#### Scenario: A page lowers the item limit
- **WHEN** a page starts a session with `limits: { maxLiveItems: 100 }` and a flush adds rows past
  it
- **THEN** `flush` SHALL throw an error carrying `nx-ir-resource-limit` naming `maxLiveItems`, and
  a later `dispatch` and `flush` that stay within it SHALL succeed

