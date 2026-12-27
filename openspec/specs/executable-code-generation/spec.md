# executable-code-generation Specification

## Purpose
Define executable TypeScript and JavaScript generation for supported non-reactive NX programs.
## Requirements
### Requirement: CodegenProgram is built from ProgramArtifact
The system SHALL provide an `nx-codegen` API that builds a `CodegenProgram` from a successful
`ProgramArtifact`. The `CodegenProgram` SHALL preserve the program fingerprint, runtime module
identities, module provenance, module-qualified item references, entrypoints, imported item
references, source-map inputs, source spans where available, and type information needed by
executable code generation. Code generation MUST fail with diagnostics instead of emitting
executable output when the input artifact contains error diagnostics or when a required lowered
module or type environment is unavailable.

#### Scenario: Successful artifact produces codegen program
- **WHEN** a caller builds a valid `ProgramArtifact` for an NX source file with `root()`
- **THEN** `nx-codegen` SHALL produce a `CodegenProgram`
- **AND** the `CodegenProgram` SHALL identify the selected entry module and `root()` entrypoint
- **AND** the `CodegenProgram` SHALL preserve the artifact fingerprint

#### Scenario: Invalid artifact is rejected
- **WHEN** a caller requests executable code generation for a `ProgramArtifact` with static error
  diagnostics
- **THEN** `nx-codegen` SHALL return diagnostics
- **AND** `nx-codegen` SHALL NOT emit TypeScript or JavaScript output

#### Scenario: Imported references remain module-qualified
- **WHEN** a root source file imports a function from a resolved library module
- **THEN** the generated `CodegenProgram` SHALL represent the imported function as a
  module-qualified reference
- **AND** executable emitters SHALL NOT rediscover the imported target by scanning visible string
  names at emission time

### Requirement: TypeScript emission produces readable executable modules
The system SHALL emit executable TypeScript modules from a `CodegenProgram` for supported
non-reactive NX programs that produce serializable `NxValue` output. Generated TypeScript SHALL use
stable, readable names derived from NX declarations where possible, SHALL emit module
imports/exports needed for cross-module execution, SHALL emit strongly typed structural record
types whose fields use TypeScript `readonly` modifiers directly, SHALL emit `as const` value
objects with derived types for constant unions, and SHALL use NX runtime helpers only for shared
behavior that is not plain array, record, or constant-case construction.

#### Scenario: Root function emits executable TypeScript
- **WHEN** NX source defines `let root() = { 1 + 2 }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated TypeScript SHALL include an exported callable entrypoint for `root`
- **AND** executing that entrypoint through the generated runtime helpers SHALL produce the same
  value as Rust IR runtime evaluation

#### Scenario: Element-like record emits executable TypeScript
- **WHEN** NX source defines an intrinsic element expression or record-like element construction
  that evaluates to a serializable `NxValue::Record`
- **AND** a caller requests TypeScript executable output
- **THEN** executing the generated entrypoint SHALL produce the same serialized `NxValue` shape as
  Rust IR runtime evaluation

#### Scenario: Record emits as strongly typed direct object
- **WHEN** NX source declares `type User = { name: string age: int }` and constructs a `User`
- **AND** a caller requests TypeScript executable output
- **THEN** generated TypeScript SHALL include an exported `User` structural type with typed
  `readonly` fields
- **AND** generated TypeScript SHALL NOT wrap that structural type in `Readonly<T>`
- **AND** the record construction SHALL use a direct object literal with `$type` and fields in
  emitter-controlled order instead of a record helper call

#### Scenario: Enum emits as const value object with derived type
- **WHEN** NX source declares `type Theme = light | dark`
- **AND** a caller requests TypeScript executable output
- **THEN** generated TypeScript SHALL include an exported `Theme` value object whose members are
  authored bare strings and whose object expression is asserted `as const`
- **AND** generated TypeScript SHALL include an exported `Theme` type derived from that value object
  using `typeof Theme[keyof typeof Theme]`
- **AND** generated constant-case values SHALL be plain authored case strings exposed through that
  value object

#### Scenario: Array emits as plain JavaScript array with readonly TypeScript surface
- **WHEN** NX source defines `let root(): int+ = { 1 2 3 }`, or the same body at `int*`
- **AND** a caller requests TypeScript executable output
- **THEN** generated TypeScript SHALL type the return value as `readonly number[]`
- **AND** the generated expression SHALL return a plain JavaScript array literal without an array
  runtime helper call

#### Scenario: Cross-module program emits coherent TypeScript
- **WHEN** a `ProgramArtifact` contains a root module that imports a supported function, record,
  union, or value declaration from a resolved library module
- **AND** a caller requests TypeScript executable output
- **THEN** generated TypeScript SHALL include coherent module linkage for the imported target
- **AND** executing the generated entrypoint SHALL resolve the imported target without manual edits

### Requirement: JavaScript emission produces executable ESM
The system SHALL emit executable JavaScript ESM from a `CodegenProgram` using the same emitter
pipeline as TypeScript emission with type-only syntax disabled. Generated JavaScript SHALL NOT
require a TypeScript runtime compiler to execute, and SHALL use the same plain record and
constant-case runtime semantics as the generated TypeScript target.

#### Scenario: Root function emits executable JavaScript
- **WHEN** NX source defines `let root() = { "hello" }`
- **AND** a caller requests JavaScript executable output
- **THEN** generated JavaScript SHALL include an exported callable entrypoint for `root`
- **AND** the generated JavaScript SHALL execute in a standard ESM host without TypeScript syntax

#### Scenario: JavaScript and TypeScript targets agree
- **WHEN** a supported NX program is emitted as both TypeScript and JavaScript
- **THEN** executing each emitted entrypoint SHALL produce equivalent serialized `NxValue` payloads

### Requirement: Initial executable generation is eager and non-reactive
Executable TypeScript and JavaScript generated by this change SHALL use eager evaluation semantics
for supported NX expressions. Generated component initialization and evaluation APIs MAY evaluate a
selected concrete component entry body eagerly, using normalized props and state. Component
descriptor construction MUST remain atomic: constructing `<Component ... />` SHALL NOT evaluate
that component's implementation body. The generated runtime helper surface MUST NOT expose
reactive dependency tracking, invalidation, subscription, signal, dispatch, state-update reducer,
or action-handler invocation APIs as part of this change. Unsupported reactive, dispatch,
state-update, or action-handler constructs, if encountered, MUST produce codegen diagnostics rather
than implicit behavior.

#### Scenario: Generated expressions evaluate eagerly
- **WHEN** generated output evaluates an NX expression containing conditionals, loops, arrays, or
  function calls
- **THEN** the expression SHALL be evaluated when the generated entrypoint is invoked
- **AND** the generated output SHALL NOT register reactive dependencies for later invalidation

#### Scenario: Reactive semantics are not advertised
- **WHEN** a caller inspects the generated runtime helper output for this change
- **THEN** the helper surface SHALL NOT include public signal, subscription, invalidation, or
  dependency-graph APIs

#### Scenario: Generated component APIs are non-reactive
- **WHEN** a caller inspects generated component descriptor functions, schema entries, and runtime
  helper output
- **THEN** the generated surface MAY include schema component initialization and evaluation APIs
- **AND** SHALL NOT include public dispatch, state-update reducer, subscription, or action-handler
  invocation APIs

#### Scenario: Component descriptor construction does not deep-render children
- **WHEN** a generated component body constructs `<Child />`
- **THEN** generated output SHALL construct a `Child` descriptor eagerly
- **AND** SHALL NOT evaluate `Child`'s implementation body unless `Child` is separately selected
  as the component entry being initialized or evaluated

### Requirement: CLI and public APIs expose executable generation separately from DTO generation
The system SHALL expose executable TypeScript and JavaScript generation through public Rust APIs
and a new `nxlang codegen` CLI entry point that consumes the existing source/workspace analysis
pipeline and produces generated files. The types-only DTO/declaration generation surface SHALL be
exposed through `nxlang typegen` and SHALL remain separate from executable generation.

#### Scenario: CLI codegens executable TypeScript
- **WHEN** a user runs `nxlang codegen` for a valid NX source or workspace entrypoint with a
  TypeScript target
- **THEN** the CLI SHALL build a `ProgramArtifact`
- **AND** the CLI SHALL emit generated TypeScript files from `nx-codegen`
- **AND** `nxlang typegen --language typescript` DTO/type output SHALL remain separate from the
  executable output

#### Scenario: CLI codegens executable JavaScript
- **WHEN** a user runs `nxlang codegen` for a valid NX source or workspace entrypoint with a
  JavaScript target
- **THEN** the CLI SHALL build a `ProgramArtifact`
- **AND** the CLI SHALL emit generated JavaScript files from `nx-codegen`
- **AND** the emitted JavaScript SHALL be executable without a TypeScript compiler

#### Scenario: CLI generates types-only contracts separately
- **WHEN** a user runs `nxlang typegen` for a valid NX source or library with a TypeScript or C#
  target
- **THEN** the CLI SHALL emit DTO/type declaration output for interacting with NX-authored
  contracts
- **AND** the CLI SHALL NOT emit executable NX program behavior from `nxlang typegen`

### Requirement: Runtime helper encoding matches canonical NxValue
Generated output SHALL encode values using the same canonical `NxValue` semantics as the existing
public runtime boundary. Array values SHALL encode as plain JavaScript arrays. Constant union case
values SHALL encode as bare authored case strings. Record values and payload union cases SHALL
encode as plain object payloads with a `$type` discriminator when a type name is present. An empty
optional field SHALL be omitted from the record's object, an empty `*` field SHALL be an empty
array, and a present empty field of an update record SHALL be `null`, the one place the canonical
encoding writes it, as `update-records` requires. The generated runtime helper surface SHALL NOT
include array, record, or constant-case construction helpers unless a later semantic requirement
makes those helpers necessary. Action handlers and component lifecycle state SHALL NOT be encoded
by this change.

#### Scenario: Enum object exposes bare member string
- **WHEN** generated output returns a constant union case value
- **THEN** the generated value object SHALL expose the value as the bare authored case string
- **AND** the payload SHALL NOT include a type wrapper

#### Scenario: Record and union object literals encode typed records
- **WHEN** generated output returns a record or payload union case value
- **THEN** generated code SHALL encode the value as a direct object payload with `$type`
- **AND** declared fields SHALL be emitted as normal properties in deterministic generated-source
  order

#### Scenario: An empty optional field is omitted
- **WHEN** NX source contains `type Book = { title:string author?:string tags?:string+ } let root() = <Book title="B" />`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the output SHALL be `{ $type: "Book", title: "B" }` with neither an `author` nor a `tags` key
- **AND** the output SHALL equal the Rust IR runtime's canonical output for the same program

### Requirement: Generated output ordering is deterministic
Executable TypeScript and JavaScript generation SHALL produce deterministic module ordering,
declaration ordering, generated identifier selection, import ordering, and emitted record/property
source ordering for equivalent `ProgramArtifact` inputs. Generated object property order SHALL be a
deterministic output property, not part of NX record value semantics.

#### Scenario: Equivalent inputs produce equivalent output
- **WHEN** two equivalent `ProgramArtifact` inputs are generated with the same codegen options
- **THEN** the emitted file list and file contents SHALL be stable across repeated runs

#### Scenario: Record properties emit in stable order
- **WHEN** generated output constructs a record from an unordered runtime or HIR source collection
- **THEN** emitted object literals SHALL use deterministic property ordering controlled by the
  emitter
- **AND** no runtime sorting helper SHALL be required for ordinary record construction

### Requirement: Program artifacts expose source text for codegen
The public `nx-program` surface SHALL expose read-only source text access for `ProgramArtifact`
inputs so `nx-codegen` can produce source maps and source-aware diagnostics without re-reading files
or depending on artifact-internal storage details.

#### Scenario: Source text lookup by identity
- **WHEN** a `ProgramArtifact` preserves source text for a source-provider module
- **THEN** public `nx-program` accessors SHALL allow `nx-codegen` to retrieve that source text by
  the module's normalized identity

#### Scenario: Source entries are iterable
- **WHEN** `nx-codegen` builds source maps for a generated program
- **THEN** public `nx-program` accessors SHALL allow it to iterate the preserved source entries
  needed for source-map construction

### Requirement: Generated code emits component descriptor functions and schema entry objects
Executable TypeScript and JavaScript code generation SHALL emit host-neutral component descriptor
functions and schema entry objects for concrete NX component declarations. Generated descriptor
functions SHALL construct atomic component descriptors. Generated schema entry objects SHALL expose
JSON initialization and evaluation APIs for selecting that component as an executable entry point.
Generated TypeScript MAY emit abstract/base contracts for abstract component declarations when
needed to preserve inherited props, but abstract components MUST NOT be directly instantiable or
evaluable.

#### Scenario: Concrete component emits a descriptor function and schema entry
- **WHEN** NX source declares `component <SearchBox placeholder:string /> = { <TextInput value={placeholder} /> }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL include an exported `SearchBox` descriptor function
- **AND** generated output SHALL include a `SearchBoxSchema` entry object that can initialize and
  evaluate `SearchBox` from JSON-compatible props

#### Scenario: Abstract component is contract-only
- **WHEN** NX source declares `abstract component <SearchBase placeholder:string />`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL NOT expose an API that directly initializes or evaluates
  `SearchBase`
- **AND** concrete descendants MAY use the generated base contract for inherited props

#### Scenario: Derived component preserves inherited props
- **WHEN** NX source declares `abstract component <SearchBase placeholder:string = "Docs" />`
- **AND** declares `component <SearchBox extends SearchBase /> = { <TextInput value={placeholder} /> }`
- **AND** a caller initializes `SearchBox` through generated output without an explicit
  `placeholder`
- **THEN** generated evaluation SHALL bind inherited prop `placeholder` to `"Docs"`
- **AND** SHALL return rendered output equivalent to Rust IR runtime component initialization

#### Scenario: Defaulted prop is optional in typed props
- **WHEN** NX source declares `component <SearchBox placeholder:string = "Find docs" /> = { placeholder }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL include an exported `SearchBoxProps` type where `placeholder` is
  optional
- **AND** calling `SearchBox({})` or `SearchBox()` SHALL construct a descriptor with `placeholder`
  equal to `"Find docs"`

### Requirement: Component expressions emit atomic component descriptors
Executable TypeScript and JavaScript generation SHALL treat element expressions that resolve to
concrete components as atomic component descriptor construction. A component descriptor SHALL use
the canonical record-like component value shape with `$type` equal to the concrete component name
and fields for normalized props, content, and defaults. Constructing a component descriptor MUST
NOT evaluate that component's implementation body.

#### Scenario: Component expression returns descriptor without evaluating body
- **WHEN** NX source declares `component <Child label:string /> = { <Text value={label} /> }`
- **AND** declares `let root() = { <Child label="Name" /> }`
- **AND** a caller executes generated JavaScript for `root`
- **THEN** generated output SHALL return a descriptor with `$type` equal to `"Child"` and
  `label` equal to `"Name"`
- **AND** SHALL NOT evaluate `Child`'s component body while constructing that descriptor

#### Scenario: Parent component returns child descriptors
- **WHEN** NX source declares `component <Flow /> = { <Question label="Name" /> }`
- **AND** declares `external component <Question label:string />`
- **AND** a caller evaluates generated output for `Flow`
- **THEN** generated output SHALL return a `Question` component descriptor in the rendered output
- **AND** the descriptor SHALL preserve normalized prop `label`

#### Scenario: Component descriptor applies inherited defaults
- **WHEN** NX source declares `abstract external component <Question label:string = "Untitled" />`
- **AND** declares `external component <ShortTextQuestion extends Question placeholder?:string />`
- **AND** generated code evaluates `<ShortTextQuestion />`
- **THEN** the descriptor SHALL have `$type` equal to `"ShortTextQuestion"`
- **AND** SHALL include inherited prop `label` with value `"Untitled"`
- **AND** SHALL carry no `placeholder` key

#### Scenario: Parent returns two external child descriptors of same type
- **WHEN** NX source declares `external component <TextInput id:string label:string value:string = "" />`
- **AND** declares `component <QuestionFlow /> = { { <TextInput id="firstName" label="First name" /> <TextInput id="lastName" label="Last name" /> } }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL type the rendered result as a readonly collection of
  `TextInputElement`
- **AND** evaluating `QuestionFlowSchema.evaluateJson({})` SHALL return two `TextInputElement`
  values with distinct `id` and `label` fields
- **AND** both values SHALL include normalized default `value` equal to `""`

### Requirement: Function element expressions still evaluate eagerly
Executable TypeScript and JavaScript generation SHALL preserve the existing function element-call
semantics. When an element expression resolves to a function, generated code SHALL call that
function and substitute its returned value into the surrounding expression rather than returning a
descriptor for the function itself.

#### Scenario: Function element call substitutes returned component descriptor
- **WHEN** NX source declares `external component <Question label:string />`
- **AND** declares `let MakeQuestion(label:string) = { <Question label={label} /> }`
- **AND** declares `let root() = { <MakeQuestion label="Name" /> }`
- **THEN** generated output for `root` SHALL return a `Question` component descriptor
- **AND** SHALL NOT return a descriptor whose `$type` is `"MakeQuestion"`

### Requirement: Generated component state uses generated types and helpers
Executable TypeScript and JavaScript generation SHALL emit state types and helper functions for
each concrete component that declares state. Generated schema entry objects SHALL normalize
JSON-compatible state input, and generated helpers SHALL materialize initial state from normalized
props and state defaults. Abstract components SHALL NOT emit state helpers.

#### Scenario: Stateful component emits state helper surface
- **WHEN** NX source declares `component <SearchBox placeholder:string = "Find docs" /> = { state { query:string = placeholder } <TextInput value={query} /> }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL include a `SearchBox` descriptor function and `SearchBoxSchema`
  entry object
- **AND** SHALL include a `SearchBoxState` type or equivalent exported state helper surface
  associated with `SearchBox`

#### Scenario: Initialization returns rendered output and initial state
- **WHEN** a caller initializes generated `SearchBox` without explicit props or state
- **THEN** generated output SHALL materialize prop `placeholder` as `"Find docs"`
- **AND** SHALL materialize initial state `query` as `"Find docs"`
- **AND** SHALL return both rendered output and the JSON-compatible initial state

#### Scenario: Evaluation with omitted state uses initial state
- **WHEN** a caller evaluates generated `SearchBox` without supplying state
- **THEN** generated output SHALL materialize the same initial state used by initialization
- **AND** SHALL evaluate the component body with that state

#### Scenario: Evaluation with explicit state uses supplied state
- **WHEN** a caller evaluates generated `SearchBox` with state `{ query: "docs" }`
- **THEN** generated output SHALL evaluate the component body with `query` equal to `"docs"`
- **AND** SHALL NOT reevaluate the `query` default in place of the supplied state

#### Scenario: Abstract component emits no state helper
- **WHEN** NX source declares `abstract component <SearchBase placeholder:string />`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL NOT include a `SearchBaseState` type or state helper

### Requirement: TypeScript schemas provide JSON boundary support
Executable TypeScript generation SHALL emit `Schema`-suffixed runtime values for generated
declarations that require JSON validation, JSON normalization, serialization, or diagnostic
conversion. Schema values SHALL contain or reference runtime metadata for the declaration shape and
SHALL use shared runtime helpers for primitive, array, record, enum, union, component props,
component state, and external element validation where those shapes can be represented as metadata.

#### Scenario: Component schema validates JSON props
- **WHEN** NX source declares `component <SearchBox placeholder:string /> = { placeholder }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated output SHALL include `SearchBoxSchema`
- **AND** `SearchBoxSchema` SHALL expose a JSON boundary operation that accepts untyped or
  JSON-compatible input for props
- **AND** supplying JSON props that omit `placeholder` through that boundary operation SHALL report
  a missing-field diagnostic
- **AND** calling the typed `SearchBox` function SHALL remain a strongly typed TypeScript call

#### Scenario: Schema metadata is shared for repeated field validation
- **WHEN** generated TypeScript output includes multiple declarations with `string` fields
- **THEN** generated schema values SHALL reference a shared string schema helper or metadata value
  for those fields
- **AND** generated output SHALL NOT emit independent custom string-validation control flow for
  each field unless it is emitted behind the same schema API as an implementation optimization

#### Scenario: Expression defaults remain generated typed code
- **WHEN** NX source declares a state field default that depends on a prop, such as
  `state { query:string = placeholder }`
- **AND** a caller requests TypeScript executable output
- **THEN** generated schema metadata SHALL describe the state field's structural type
- **AND** generated typed code SHALL compute the prop-dependent default when materializing initial
  state
- **AND** JSON state validation SHALL reuse the schema metadata for supplied state values

### Requirement: Generated component APIs provide throwing and result-returning variants
Generated component entry APIs SHALL provide primary initialization and evaluation operations that
throw typed `NxRuntimeError` failures for invalid host input or generated runtime errors. Generated
component entry APIs SHALL also provide result-returning variants that report the same failures as
diagnostics without throwing.

#### Scenario: Invalid props throw typed runtime error
- **WHEN** a generated component requires prop `label:string`
- **AND** a caller evaluates the component with a JSON value that omits `label`
- **THEN** the throwing generated `evaluateJson` API SHALL throw an `NxRuntimeError`
- **AND** the error SHALL include a diagnostic code or message identifying the missing prop

#### Scenario: Try evaluation returns diagnostics
- **WHEN** a generated component requires prop `label:string`
- **AND** a caller evaluates the component through `tryEvaluateJson` with a JSON value that omits
  `label`
- **THEN** the result SHALL indicate failure without throwing
- **AND** SHALL include diagnostics equivalent to the throwing API failure

### Requirement: Generated component code rejects action-handler bindings
Executable TypeScript and JavaScript generation SHALL reject component action-handler bindings in
this change. When generated code would need to preserve, serialize, or invoke an action handler,
codegen MUST return diagnostics and MUST NOT emit silently incomplete executable output.

#### Scenario: Component action handler binding is rejected
- **WHEN** NX source declares `component <SearchBox emits { SearchSubmitted } /> = { <TextInput /> }`
- **AND** an expression constructs `<SearchBox onSearchSubmitted=<DoSearch query={action.query} /> />`
- **AND** a caller requests executable TypeScript or JavaScript output
- **THEN** codegen SHALL fail with a diagnostic that action-handler codegen is unsupported
- **AND** SHALL NOT emit executable output that drops the handler binding

### Requirement: Generated component behavior is validated against runtime semantics
The executable code generation implementation SHALL include tests that compare generated component
descriptor construction and generated component entry evaluation with existing NX runtime
semantics for supported non-reactive component scenarios.

#### Scenario: Component descriptor parity
- **WHEN** a supported NX program constructs a component descriptor through ordinary expression
  evaluation
- **AND** the same program is emitted and executed as generated JavaScript or TypeScript
- **THEN** both executions SHALL produce equivalent JSON-compatible component descriptor payloads

#### Scenario: Component entry evaluation parity
- **WHEN** a supported NX component is evaluated by the Rust IR runtime with explicit props and state
- **AND** the same component is emitted and evaluated through generated JavaScript or TypeScript
- **THEN** both executions SHALL produce equivalent rendered payloads

### Requirement: JavaScript program module output is emitted from ProgramArtifact
The system SHALL provide an `nx-codegen` API that emits a cacheable, host-neutral JavaScript
program module from a successful `ProgramArtifact`. The output SHALL contain one JavaScript ESM
source module plus structured metadata identifying the program fingerprint, expected NX JavaScript
runtime ABI, runtime import specifier, logical module name, exported function entrypoints, and
exported component/schema entrypoints. Code generation MUST fail with diagnostics instead of
emitting a program module when the input artifact contains error diagnostics or when required
semantic data is unavailable.

#### Scenario: Valid artifact emits one program module
- **WHEN** a caller builds a valid `ProgramArtifact` for an NX source file with `root()`
- **AND** the caller requests JavaScript program module output
- **THEN** `nx-codegen` SHALL return exactly one JavaScript ESM source module for the NX program
- **AND** the output metadata SHALL identify the artifact fingerprint
- **AND** the output metadata SHALL list `root` as an exported function entrypoint

#### Scenario: Invalid artifact is rejected
- **WHEN** a caller requests JavaScript program module output for a `ProgramArtifact` with static
  error diagnostics
- **THEN** `nx-codegen` SHALL return diagnostics
- **AND** `nx-codegen` SHALL NOT emit JavaScript program module source

### Requirement: Program modules depend on a separately supplied NX runtime
Generated JavaScript program modules SHALL import shared NX runtime helpers from a runtime module
specifier instead of embedding the runtime helper source. The default runtime module specifier
SHALL be stable and host-neutral. Callers MAY override the runtime module specifier in codegen
options so local tests or specific isolate hosts can use a concrete module name.

#### Scenario: Runtime helper source is not embedded
- **WHEN** a supported component program requires generated schema helper functions
- **AND** the caller requests JavaScript program module output
- **THEN** the generated program module SHALL import the required runtime helpers from the
  configured runtime module specifier
- **AND** the generated program module SHALL NOT include the full NX runtime helper implementation

#### Scenario: Runtime specifier can be configured
- **WHEN** a caller requests JavaScript program module output with runtime module specifier
  `./nx-runtime.js`
- **THEN** the generated program module SHALL use `./nx-runtime.js` for its runtime import
- **AND** the output metadata SHALL report `./nx-runtime.js` as the runtime import specifier

### Requirement: Program modules are host-neutral
Generated JavaScript program modules SHALL represent only NX program behavior and MUST NOT emit
isolate host wrappers, HTTP handlers, Cloudflare Worker exports, Cloudflare Dynamic Worker
manifests, Rivet actor or registry setup, database access, auth policy, logging policy, resource
limits, CommonJS `require`, or Node built-in imports. Host-specific wrappers and isolate manifests
MUST be supplied outside the cached NX program module.

#### Scenario: Program module omits host entrypoints
- **WHEN** a caller requests JavaScript program module output for a valid NX program
- **THEN** the generated module SHALL export NX entrypoints and component/schema values as ESM
  exports
- **AND** the generated module SHALL NOT contain a default Worker export, `fetch` handler, Rivet
  `actor` definition, Rivet `setup` call, or Cloudflare Dynamic Worker `WorkerCode` object

#### Scenario: Program module omits host platform imports
- **WHEN** a caller requests JavaScript program module output for a valid NX program
- **THEN** the generated module SHALL NOT import from Node built-in modules
- **AND** the generated module SHALL NOT use CommonJS `require`
- **AND** every static import in the generated module SHALL target the configured NX runtime module
  specifier

### Requirement: Program module output preserves resolved cross-module behavior
JavaScript program module output SHALL preserve the behavior of resolved cross-module NX programs
without emitting relative imports between generated NX source modules. References to declarations
from different runtime modules SHALL be emitted as deterministic, collision-free local generated
names inside the single program module.

#### Scenario: Cross-module function import is flattened
- **WHEN** a `ProgramArtifact` contains a root module that imports a supported function or value
  from another resolved module
- **AND** the caller requests JavaScript program module output
- **THEN** the generated program module SHALL contain executable code for the imported declaration
  and the root entrypoint in the same ESM source module
- **AND** executing the generated root entrypoint with the supplied NX runtime SHALL produce the
  same JSON-compatible value as Rust IR runtime evaluation
- **AND** the generated program module SHALL NOT import another generated NX module by relative
  path

#### Scenario: Cross-module component schema import is flattened
- **WHEN** a `ProgramArtifact` contains a component that constructs or references a concrete
  component declared in another resolved module
- **AND** the caller requests JavaScript program module output
- **THEN** generated component descriptor functions and schema values SHALL remain coherent inside
  the single generated program module
- **AND** executing the generated component entry API with the supplied NX runtime SHALL preserve
  descriptor and evaluation behavior equivalent to existing JavaScript file output

### Requirement: Program module output is deterministic and cache-addressable
JavaScript program module output SHALL be deterministic for equivalent `ProgramArtifact` inputs
and equivalent program-module codegen options. The generated metadata SHALL include enough
information for callers to compute a database cache key and validate runtime compatibility without
parsing generated source.

#### Scenario: Equivalent inputs produce equivalent program modules
- **WHEN** two equivalent `ProgramArtifact` inputs are generated with the same JavaScript program
  module options
- **THEN** the emitted source, logical module name, runtime import specifier, runtime ABI,
  exported entrypoint metadata, and exported component/schema metadata SHALL be stable across
  repeated runs

#### Scenario: Runtime ABI is exposed for cache validation
- **WHEN** a caller receives JavaScript program module output
- **THEN** the output metadata SHALL include the NX JavaScript runtime ABI expected by the
  generated source
- **AND** an isolate host SHALL be able to compare that ABI with the separately supplied runtime
  before loading the generated program module

### Requirement: Existing executable file output remains supported
JavaScript program module output SHALL be an additional output style and MUST NOT replace the
existing executable TypeScript/JavaScript file output behavior. Existing file output SHALL continue
to emit the local runtime helper file, generated module files, and index file unless the caller
explicitly requests the program-module output style.

#### Scenario: Default JavaScript file output is unchanged
- **WHEN** a caller requests existing JavaScript executable file output for a valid NX program
- **THEN** `nx-codegen` SHALL emit the existing generated file set including `nx-runtime.js`,
  generated module files, and `index.js`
- **AND** the generated file set SHALL remain executable in a standard ESM host without requiring
  the program-module host composition workflow

### Requirement: CLI executable codegen exposes an explicit output format
The `nxlang codegen` command SHALL provide an explicit executable output format selector that
defaults to the existing file layout and can opt into JavaScript program-module output. CLI
program-module output SHALL be JavaScript-only in this change and SHALL NOT write a local runtime
helper file or generated index barrel.

#### Scenario: CLI default format remains file output
- **WHEN** a caller runs `nxlang codegen` for JavaScript without specifying an output format
- **THEN** the CLI SHALL write the existing file-output layout
- **AND** the output directory SHALL include `nx-runtime.js`, generated module files, and
  `index.js`

#### Scenario: CLI writes one program module when requested
- **WHEN** a caller runs `nxlang codegen --target javascript --format program-module`
- **THEN** the CLI SHALL write one JavaScript program module source file to the output directory
- **AND** that source SHALL import runtime helpers from the default host-neutral runtime specifier
- **AND** the output directory SHALL NOT include `nx-runtime.js`, generated module files, or
  `index.js`

#### Scenario: CLI rejects TypeScript program-module output
- **WHEN** a caller runs `nxlang codegen --target typescript --format program-module`
- **THEN** the CLI SHALL fail with a clear error
- **AND** the CLI SHALL NOT emit TypeScript program-module output

### Requirement: .NET hosts can invoke program-module codegen from ProgramArtifact
The .NET runtime package SHALL expose an artifact-first API that invokes host-neutral JavaScript
program-module generation for an `NxProgramArtifact`. The API SHALL return source text plus
structured metadata for logical module name, runtime import specifier, runtime ABI, program
fingerprint, function entrypoint exports, and component/schema exports. Invalid or unsupported
artifacts SHALL surface diagnostics through the managed diagnostic exception path.

#### Scenario: Managed artifact emits program module metadata
- **WHEN** a .NET caller builds a valid `NxProgramArtifact`
- **AND** the caller requests program-module output with default options
- **THEN** the managed API SHALL return JavaScript source text for one program module
- **AND** the returned metadata SHALL include the default logical module name, default runtime
  import specifier, runtime ABI, program fingerprint, and exported `root` entrypoint

#### Scenario: Managed artifact honors configured runtime specifier
- **WHEN** a .NET caller requests program-module output with runtime module specifier
  `./nx-runtime.js`
- **THEN** the generated source SHALL import runtime helpers from `./nx-runtime.js`
- **AND** the returned metadata SHALL report `./nx-runtime.js` as the runtime import specifier

#### Scenario: Managed artifact surfaces codegen diagnostics
- **WHEN** a .NET caller requests program-module output for an artifact that cannot be emitted
- **THEN** the managed API SHALL throw an `NxEvaluationException`
- **AND** the exception SHALL contain the native codegen diagnostics

### Requirement: Program artifacts emit NX IR as a public executable artifact
The executable generation API SHALL expose an artifact-first operation that emits a versioned NX IR
program artifact from a successful `ProgramArtifact`. This operation SHALL be separate from
existing JavaScript and TypeScript source emission and SHALL preserve existing source generation
behavior unless a caller explicitly requests IR output.

#### Scenario: Valid artifact emits NX IR
- **WHEN** a caller builds a valid `ProgramArtifact` for an NX source file with `root()`
- **AND** the caller requests NX IR output
- **THEN** executable generation SHALL return the NX IR image bytes and structured metadata
  identifying the module fingerprint, IR schema version, runtime ABI, and exported entrypoints

#### Scenario: Existing JavaScript output is unchanged
- **WHEN** a caller requests existing JavaScript executable file output for a valid NX program
- **THEN** the system SHALL emit the existing JavaScript file layout
- **AND** it SHALL NOT emit NX IR unless the caller explicitly requests IR output

#### Scenario: Unsupported IR construct reports diagnostics
- **WHEN** a valid `ProgramArtifact` contains a construct outside the supported NX IR feature set
- **AND** a caller requests NX IR output
- **THEN** executable generation SHALL fail with diagnostics that identify the unsupported
  construct
- **AND** it SHALL NOT emit silently incomplete IR

### Requirement: Generated executable code evaluates property references and update intrinsics
Generated executable TypeScript and JavaScript SHALL evaluate a property union case to the bare
string of the field name, so that its serialized form matches the canonical encoding, and SHALL
emit a referenced property union as a constant union of that program's generated declarations
under the same naming and value-object rules as an authored constant union. A call to `apply`,
`merge`, `diff`, or `changed` SHALL be emitted as a call into the separately supplied NX runtime
helpers rather than inlined, SHALL preserve the absent-versus-empty rule — an absent field is
unchanged, a present empty field clears an optional field and is carried through `merge` and `diff`
as present and empty — and SHALL NOT collide with an author's declarations, which the checker
already prevents from using the intrinsic names. Generated behavior for both SHALL be validated
against the Rust IR runtime on the same source.

#### Scenario: Generated JavaScript serializes a property union case as its field name
- **WHEN** NX source contains `type User = { name:string email?:string } let root() = <Box key={User.Property.email} />`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the serialized output SHALL carry `key` as the string `"email"`
- **AND** the output SHALL equal the Rust IR runtime's canonical output for the same program

#### Scenario: Generated JavaScript applies an update through the runtime
- **WHEN** NX source contains `type User = { name:string email?:string } let root() = {apply(<User name="Ada" email="x@y" />, <User.Update email={} />)}`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the output SHALL be `{ $type: "User", name: "Ada" }` with no `email` key
- **AND** the generated module SHALL reach the operation through the supplied runtime rather than an inlined implementation

#### Scenario: Generated JavaScript lists changed fields in declaration order
- **WHEN** NX source contains `type User = { name:string email?:string age?:int } let root() = {changed(<User.Update age={} name="Ada" />)}`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the output SHALL be `["name", "age"]`

#### Scenario: Generated JavaScript encodes a present empty update field as null
- **WHEN** NX source contains `type User = { name:string email?:string } let root() = <User.Update email={} />`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the output SHALL be `{ $type: "User.Update", email: null }` with no `name` key

### Requirement: Generated executable code evaluates the presence operators
Generated executable TypeScript and JavaScript SHALL evaluate the presence test `x?`, the step
`x?.m` and the fallback `x ?? y` to the values `presence-operators` defines,
so that the serialized result of a generated entrypoint equals the Rust IR runtime's canonical output
for the same source. The generated expression for each operator is the emitter's choice; what is
observable SHALL hold: `x?` is `true` exactly when `x` holds an item; `x?.m` is the empty value when
`x` is empty and `x.m` otherwise, with `x` evaluated once; `x ?? y` is `x` when `x` holds an item
and otherwise `y`, with `y` evaluated only then. Executable source codegen does not support match
expressions, so a program that matches the `{}` pattern SHALL be refused with a diagnostic rather
than emitted; the NX IR runtime evaluates that pattern. Generated code SHALL NOT introduce a `null` NX value to stand for absence: an empty optional
field of a record or element the generated code constructs SHALL be omitted from the object, and an
empty `*` value SHALL be an empty array, as `occurrence-types` defines the canonical encoding.

#### Scenario: Generated JavaScript tests presence
- **WHEN** NX source contains `type Book = { title:string author?:Person } let root() = { <Box has={<Book title="A" />.author?} /> }`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the serialized output SHALL carry `has` as `false`
- **AND** the output SHALL equal the Rust IR runtime's canonical output for the same program

#### Scenario: Generated JavaScript steps and falls back
- **WHEN** NX source contains `type Book = { author?:Person } let root() = { <Box name={<Book />.author?.name ?? "anonymous"} /> }`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the serialized output SHALL carry `name` as `"anonymous"`

#### Scenario: Generated JavaScript evaluates the fallback lazily
- **WHEN** NX source contains `let f(o?:int): int = { o ?? fail() }` where `fail` raises a runtime error, and `root` calls `f(1)`
- **AND** JavaScript is generated and executed for `root`
- **THEN** the output SHALL be `1` and `fail` SHALL NOT run

#### Scenario: Generated JavaScript refuses a match on the empty pattern
- **WHEN** NX source contains `type Book = { author?:Person } let root() = { if <Book />.author is { {} => "anonymous" else => "named" } }`
- **AND** JavaScript generation is requested for it
- **THEN** generation SHALL fail with a diagnostic saying match expressions are not supported by
  executable source codegen

#### Scenario: Operator parity is validated against the Rust IR runtime
- **WHEN** a supported NX program uses `x?`, `x?.m` and `x ?? y`
- **AND** the same program is emitted and executed as generated JavaScript or TypeScript
- **THEN** automated tests SHALL verify that both executions produce equivalent `NxValue` payloads

### Requirement: A generated function's result takes its declared occurrence
Generated TypeScript and JavaScript SHALL give a function's result, and a value's initializer, the
occurrence of its declared type, as the IR runtimes' coercion does: an item returned where a `+`
or `*` type is declared SHALL be a one-item array. A generated function SHALL type its result by
its declared or inferred type. A generated function is typed NX code rather than a host boundary:
an empty `T?` result SHALL be the generated `nxEmpty`, as the function's TypeScript signature
`T | NxEmpty` says, where an entry call through an NX IR runtime returns the
host's `null`. Every other result SHALL equal the Rust IR runtime's canonical output.

#### Scenario: A declared many result is lifted
- **WHEN** NX source contains `let g(): int+ = { 5 }` and `type Ints = int+ let fives: Ints = { 5 }`
- **AND** JavaScript is generated and executed
- **THEN** `g()` and `fives` SHALL each be `[5]`, as the Rust IR runtime gives

#### Scenario: An empty optional result is nxEmpty
- **WHEN** NX source contains `let maybe(): string? = { if false { "a" } }`
- **AND** TypeScript is generated
- **THEN** `maybe` SHALL be typed as returning `string | NxEmpty` and SHALL return `nxEmpty` when called

### Requirement: Generated TypeScript declares every type its signatures name
Generated TypeScript SHALL name only types it declares or imports. It SHALL declare each type
alias a signature or field names, as a TypeScript type alias of the aliased type.
It SHALL emit a derived update record or property union whenever an emitted type names one, whether
that type was written or inferred.

#### Scenario: An alias named by a signature is declared
- **WHEN** NX source contains `type Ints = int+` and `let total(xs:Ints): int = 1`
- **AND** TypeScript is generated
- **THEN** the module SHALL declare `type Ints = readonly number[]`
- **AND** an alias imported from another module SHALL be imported as a type

#### Scenario: An inferred result names a derived declaration
- **WHEN** NX source contains `type Person = { name:string age?:int }` and
  `let edited(a:Person, b:Person) = { changed(diff(a, b)) }`
- **AND** TypeScript is generated
- **THEN** the module SHALL declare `Person_Property`, which the inferred result type names

### Requirement: Generated TypeScript models record inheritance with interfaces
Generated TypeScript SHALL declare an abstract record, and a record or union case that extends an
abstract base, as an interface. An abstract record's `$type` SHALL be typed `string`. A record or
case extending a base SHALL extend the base's interface and type `$type` as its own name. A value
of a record extending a base SHALL be accepted wherever the base is expected, including an object
literal passed directly: generated TypeScript SHALL pin such a literal to its own type with
`satisfies T as T`. JavaScript output SHALL be unchanged.

#### Scenario: A derived literal is passed where its base is expected
- **WHEN** NX source contains `abstract type Shape = { id:int } type Circle extends Shape = { r:int }`,
  `let idOf(s:Shape): int = { s.id }` and `let root() = { idOf(<Circle id={1} r={2} />) }`
- **AND** TypeScript is generated
- **THEN** it SHALL declare `interface Shape` with `readonly $type: string` and
  `interface Circle extends Shape` with `readonly $type: "Circle"`
- **AND** it SHALL pass `tsc --strict`

#### Scenario: A base in another module is extended
- **WHEN** a module declares `export abstract type Shape = { id:int }` and another module declares
  `type Circle extends Shape = { r:int }` and passes a `Circle` literal where a `Shape` is expected
- **AND** TypeScript is generated
- **THEN** the second module SHALL import `Shape` as a type and declare `Circle` extending it
- **AND** it SHALL pass `tsc --strict`

### Requirement: Executable generators preserve math-library behavior
Executable TypeScript and JavaScript generation SHALL support direct calls and constants from @nx/math with the same finite/domain/overflow/rounding behavior as IR execution. Implementations SHALL be selected by trusted declaration identity, not source spelling, and generated output SHALL require no runtime host callback. Calls using an otherwise unsupported existing code-generation construct SHALL retain explicit unsupported-feature diagnostics rather than silently approximate behavior or expand the claimed support surface.

#### Scenario: Generated rounding matches runtime semantics
- **WHEN** a program computes round(-3.5) and roundTiesToEven(-3.5) and is emitted as executable TypeScript and JavaScript
- **THEN** both outputs SHALL return -3.0 and -4.0 respectively rather than inherit different target defaults

#### Scenario: Generated domain failure matches evaluation
- **WHEN** executable output evaluates sqrt(-1.0)
- **THEN** it SHALL fail with the nx-math-domain category naming sqrt

#### Scenario: User function is not rebound to host math
- **WHEN** a program calls an authored function named cos
- **THEN** generated source SHALL execute that authored function

#### Scenario: Generated signed-zero behavior
- **WHEN** executable output evaluates atan2(-0.0,+0.0), sign(-0.0), round(-0.5) and max(-0.0,+0.0)
- **THEN** the first three runtime values SHALL be negative zero and the last positive zero, checked by the target's sign-aware numeric observation rather than serialized text

### Requirement: Generated behavior is validated against the native runtime
The executable code generation implementation SHALL include tests that compare generated
TypeScript/JavaScript behavior with native evaluation of the same program for supported
non-reactive programs. The parity tests SHALL cover primitives, arithmetic, conditionals, arrays,
loops, function calls, records, discriminated unions, enum values, element expressions that
serialize to `NxValue::Record`, and cross-module imports.

#### Scenario: Native parity for supported program
- **WHEN** a supported NX program is evaluated natively
- **AND** the same program is emitted and executed as generated JavaScript or TypeScript
- **THEN** both executions SHALL produce equivalent `NxValue` payloads
- **AND** object property order SHALL NOT be treated as semantic during the comparison

#### Scenario: Unsupported executable construct reports diagnostic
- **WHEN** codegen encounters an NX construct outside the supported initial executable generation
  subset
- **THEN** codegen SHALL return a diagnostic that identifies the unsupported construct
- **AND** codegen SHALL NOT emit silently incomplete executable output

### Requirement: NX IR emission is validated against source-level expectations
Executable generation tests SHALL verify that NX IR emitted from source evaluates, on the Rust IR
runtime and on the TypeScript IR runtime, to a value the test states. These tests SHALL cover
functions, component descriptor construction, component initialization, explicit state component
evaluation, and host-owned state update validation. Because both runtimes evaluate the same emitted
IR, agreement between them SHALL NOT be the only check of what the emitter produced.

#### Scenario: IR emission is checked for functions
- **WHEN** executable generation emits NX IR for a supported function program
- **THEN** tests SHALL execute the emitted IR through both IR runtimes
- **AND** SHALL compare each result with the expected value the test states

#### Scenario: IR emission is checked for components
- **WHEN** executable generation emits NX IR for a supported component program
- **THEN** tests SHALL execute descriptor construction, initialization, explicit state evaluation,
  and state patch validation through both IR runtimes
- **AND** SHALL compare rendered values with the expected values the test states

### Requirement: Executable code supports conditional property fragments
Executable code generation SHALL support simple conditional, condition-list and match-style
property fragments. Only the selected branch SHALL contribute properties or evaluate its property
expressions. Match-arm narrowing, defaults, authored evaluation order and duplicate-property
validation SHALL be preserved in Rust IR, TypeScript IR and generated JavaScript execution. A spread SHALL
execute as `property-spread` defines, with the later of two bindings for one property winning where a
spread takes part.

#### Scenario: A conditional supplies its active label
- **WHEN** `enabled` is true in `<button if enabled { label="Save" } else { label="Disabled" } />`
- **THEN** execution SHALL produce a button whose label is `Save`
- **AND** false SHALL select `Disabled`

#### Scenario: A condition list chooses its first matching branch
- **WHEN** two condition-list arms are true
- **THEN** only the first arm SHALL contribute properties
- **AND** an inactive branch that would fail SHALL not be evaluated

#### Scenario: A match fragment reads the narrowed payload
- **WHEN** a fragment matches a payload case and binds a property from its payload
- **THEN** execution SHALL produce the property's payload value

#### Scenario: An omitted property retains its default
- **WHEN** the selected path contributes no binding for a defaulted property
- **THEN** construction SHALL apply the declared default
- **AND** an explicitly empty binding SHALL keep its distinct source semantics

#### Scenario: Mutually exclusive bindings are accepted
- **WHEN** both branches of a conditional bind `label` exactly once
- **THEN** compilation SHALL accept those bindings and execution SHALL supply the selected one

#### Scenario: Duplicate active properties are rejected
- **WHEN** two written properties can bind the same name on an active path
- **THEN** compilation SHALL reject the duplicate rather than apply last-wins behavior

#### Scenario: Properties preserve authored evaluation order
- **WHEN** direct properties and multiple conditional fragments are mixed in one invocation
- **THEN** guards and selected value expressions SHALL be evaluated once in their source-defined order, except that a spread's braced or `env` operand SHALL be evaluated before the element's properties, with the guards around it, which are then evaluated again in their place
- **AND** inactive expressions that would fail SHALL not be evaluated

#### Scenario: Multiple independent fragments compile compactly
- **WHEN** an invocation contains an increasing number of independent conditional fragments
- **THEN** emitted IR and generated code SHALL grow linearly with the fragments and bindings
- **AND** lowering SHALL NOT enumerate every combination of branch outcomes

#### Scenario: Content properties retain their binding rules
- **WHEN** an invocation combines conditional properties with body content
- **THEN** content binding and duplicate validation SHALL follow the existing content-property rules
- **AND** conditional compile-time type arguments SHALL remain rejected under existing rules

#### Scenario: Conditional properties work for each existing invocation target
- **WHEN** a supported fragment supplies properties to an intrinsic element, record, payload union case, component or named-argument function invocation
- **THEN** each target SHALL receive only the selected bindings through its existing construction or invocation semantics
- **AND** target-specific validation and defaults SHALL remain in force

#### Scenario: Required property missing on a possible path is rejected
- **WHEN** a required property has no default and a possible branch omits it
- **THEN** shared source analysis SHALL reject the invocation under the existing property-path rules
- **AND** lowering SHALL NOT insert an empty value to make the branch appear complete

#### Scenario: Inactive branches remain statically checked
- **WHEN** a fragment branch contains an invalid name or type under existing analysis rules
- **THEN** shared source analysis SHALL still report that error
- **AND** runtime branch laziness SHALL NOT bypass static validation

#### Scenario: A spread over a written property
- **WHEN** an invocation holds `padding=8 ...changes`, where `changes` is an update record that holds `padding=12`
- **THEN** execution SHALL supply 12 in Rust IR, TypeScript IR and generated JavaScript, and 8 when `changes` holds no `padding`

### Requirement: Generated code evaluates environment values
Generated TypeScript and JavaScript SHALL evaluate `env.` reads, `provide` blocks, elements with `env.` attributes, bundles, `with`
steps and the entry module's provides with the results the native runtime gives, including the
`$env` field of component descriptors. A caller SHALL run a generated entry function in an
environment with the `nxWithEnvironment` helper, and component evaluation SHALL take an environment
through its options, made from root values with the `nxEnvironment` helper the generated program
exports; an evaluation given none SHALL run with no root values. A component descriptor's `$env`
SHALL be what the generated program's `enter` reads, so a host of generated code composes a child's
environment as a host of the TypeScript runtime does. Its entries SHALL have the runtime's shape,
except that a formula SHALL be a function of no arguments that closes over its captured locals and
reads the environment through the generated helpers, and SHALL hold the runtime's `module` and
`locals`, in place of its `declaration`, `node` and `fingerprint`; such an entry is meaningful only
to the generated program that made it. Serializing a generated formula with `JSON.stringify` SHALL
throw an error naming the environment value rather than drop the entry. The conformance comparison
with the IR runtimes SHALL compare a formula entry by its `value`, `path`, `module` and `locals`,
and by the values reads through it give, not by `declaration`, `node` or `fingerprint`. Because a
bundle's formulas are evaluated where a value is read, a top-level bundle evaluated when the
generated module loads SHALL still follow the environment of each read. A top-level value whose
evaluation can read the environment, directly or through the functions and values it names, SHALL be
generated as a function of no arguments, and each reference to it SHALL call it, so it is computed
in the environment of each read, as the IR runtimes compute it; any other top-level value SHALL
remain a constant evaluated when the module loads, unless what it reads rules that out
(see "Generated values are ready when they are read").

#### Scenario: A generated top-level value that reads the environment follows the read
- **WHEN** NX source declares `environment space: int = 4`, `environment gap: int = 0`,
  `let tv: int = { env.space * 3 }` and
  `let b() = { provide env.gap={tv} { provide env.space=1 { env.gap } } }`, and a caller runs the
  generated JavaScript for `b`
- **THEN** the result SHALL be `3`, as the IR runtimes give

#### Scenario: A generated function reads a provided value
- **WHEN** NX source declares `environment locale: string = "en-US"` and
  `let label() = { provide env.locale="fr-FR" { env.locale } }`, and a caller runs the generated
  JavaScript for `label`
- **THEN** the result SHALL be `"fr-FR"`

#### Scenario: A generated component reads a root value
- **WHEN** a caller evaluates a generated component whose body reads `env.colorMode` with an
  environment whose `colorMode` is `dark`
- **THEN** the generated output SHALL equal the native runtime's for the same environment

#### Scenario: A generated main-module theme follows a local mode
- **WHEN** the main module contains `provide env with brand`, `brand`'s `color` matches on
  `env.colorMode`, and generated JavaScript evaluates
  `let darkAccent() = { provide env.colorMode=dark { env.color.accent } }`
- **THEN** the result SHALL be `brand`'s dark accent, as in the IR runtimes

#### Scenario: A generated formula in `$env`
- **WHEN** generated JavaScript renders `<Card env.gap={env.space * 2} />`
- **THEN** the `Card` descriptor's `$env` entry for `gap` SHALL hold a function in `formula`
- **AND** entering the descriptor and reading `env.gap` under `env.space=1` SHALL give `2`
- **AND** `JSON.stringify` of the descriptor SHALL throw an error naming `gap`

### Requirement: Generated code reuses derived results within one call
Generated TypeScript and JavaScript SHALL reuse derived results within one call of a generated entry
function or one component evaluation under the rule the IR runtimes follow: a top-level value that
reads the environment, an environment value's default, an entry-module provide and a captured
formula SHALL be evaluated again only when an environment value the last evaluation read would now
be found from a different override, an entry-module bundle being kept for each value read. The
generated helpers SHALL carry an evaluation counter, off unless a test turns it on, that counts each
evaluation of a default, provide, formula or top-level value. The generated environment state SHALL
give each layer it pushes an identity of its own, and the kept results SHALL belong to that state.
`nxWithEnvironment` SHALL make a new state for each call, so no result is kept from one such call
to the next. A call made outside `nxWithEnvironment` runs in the module's own state, whose roots
never change and whose layers are numbered for its whole life, so a result kept there SHALL stay
valid for later calls in it, and a result kept for a layer SHALL be dropped with the layer. Reuse SHALL change no result.

#### Scenario: A generated default is evaluated once in one environment
- **WHEN** generated JavaScript evaluates
  `let both() = { [env.color.accent, env.color.surface] }`, where `color`'s default reads
  `env.colorMode`
- **THEN** `color`'s default SHALL be evaluated once, as the generated helpers' test-only
  evaluation counter shows
- **AND** the result SHALL equal the IR runtimes'

#### Scenario: A generated value follows a new override of what it reads
- **WHEN** NX source declares `environment space: int = 4`, `let tv: int = { env.space * 3 }` and
  `let pair() = { [tv, provide env.space=1 { tv }] }`, and a caller runs the generated JavaScript
  for `pair`
- **THEN** the result SHALL be `[12, 3]`, as the IR runtimes give

### Requirement: Generated code places markup formulas
Generated TypeScript and JavaScript SHALL compute deferred markup as the IR runtimes do, with the
results they give; generated code counts no operations. A markup node the compiler wraps in
`envContent` SHALL be generated as an object holding a function of no arguments that closes over the
locals it reads and reads the environment through the generated helpers, with the runtime's `module`
and `locals` in place of its `declaration`, `node` and `fingerprint`. Generated code SHALL stamp,
place, run, settle and compare it as `environment-values`, `value-equality` and `nx-ir-format`
define. Serializing one with `JSON.stringify` SHALL throw an error naming the component and the prop
that hold it. The conformance comparison with the IR runtimes SHALL compare a markup formula by its
`module` and `locals` and by the value placing it gives.

#### Scenario: Generated JavaScript places markup under the child's provide
- **WHEN** generated JavaScript renders `Box` from a `Page` whose `Box` content is `<b>{env.mode}</b>`
  and `Box` places its content under `provide env.mode="box"`
- **THEN** the `b` SHALL hold `"box"`, as in the IR runtimes

#### Scenario: Generated equality runs markup
- **WHEN** generated JavaScript evaluates `body == <b>x</b>` for a body whose markup gives `<b>x</b>`
  at the comparison
- **THEN** the result SHALL be `true`, as in the IR runtimes

### Requirement: Generated TypeScript names an inferred type by its declaration
Generated TypeScript that spells an inferred type naming a record, union or component SHALL refer to the
declaration that the type comes from, whatever that name means in the module being generated, and SHALL
import it when another module declares it.

#### Scenario: A type the module does not import
- **WHEN** `a.nx` exports `type Palette = { red: int }` and a `palette` of that type, and `main.nx` imports only `palette` and has `export let get() = { palette }`
- **THEN** the TypeScript of `main.nx` SHALL import `Palette` from the module generated for `a.nx`, and SHALL type-check

#### Scenario: A type whose name is taken
- **WHEN** `main.nx` also declares `type Palette = { other: string }`
- **THEN** the result of `get` SHALL still be the `Palette` of `a.nx`

### Requirement: Generated values are ready when they are read
A generated module SHALL give a top-level value the result the IR runtimes give, wherever the values,
unions and environment values it reads are declared: a module SHALL emit what a value reads, directly or
through the functions it names, before the value, and SHALL otherwise keep declarations in source order.
Files that import each other have no loading order that suits both. There, a top-level value that reads
the other file, directly or through what it names in its own, SHALL be generated as a function of no
arguments that each reference calls, as a value that reads the environment is. So SHALL a value that names a
function which reads the value back, directly or through others.

#### Scenario: A value above what it reads
- **WHEN** a file has, in this order, `let card = <Card width={size} title={heading()} />`, `let size = 12`
  and `let heading() = { "Size " + size }`, and a caller loads its generated JavaScript
- **THEN** `card` SHALL have the width `12` and the title `Size 12`
- **AND** the generated TypeScript SHALL type-check

#### Scenario: Files that import each other
- **WHEN** `main.nx` has `export let a = { b + 1 }` and `export let c = 1`, `b.nx` has
  `export let b = { c + 1 }`, each imports the other, and a caller runs generated JavaScript that reads `a`
- **THEN** the result SHALL be `3`, as the IR runtimes give, whichever file loads first

#### Scenario: A value that holds a function reading it back
- **WHEN** a file has `let menu = <Menu count=2 pick={select} />`, `let select(i: int): int = { total + i }`
  and `let total: int = { menu.count + 1 }`, and a caller runs generated JavaScript that reads `total`
- **THEN** the result SHALL be `3`, as the IR runtimes give

