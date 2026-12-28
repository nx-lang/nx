# nx-ir-format Specification

## Purpose
TBD - created by archiving change add-nx-ir-format. Update Purpose after archive.
## Requirements
### Requirement: NX IR program artifacts are versioned and deterministic
The system SHALL define a versioned NX IR artifact emitted from a successful `ProgramArtifact`, one
per emitted module. The artifact SHALL be a little-endian binary image whose fixed header carries a
format magic, IR schema version `5` and the image's total length, and whose sections carry the
expected runtime ABI `nx-ir-runtime-v2`, the required feature list, the module table, the module's
public entrypoints, and the module's tables and declarations. Equivalent `ProgramArtifact` inputs
with equivalent IR options SHALL produce byte-identical images. A reader SHALL refuse an image whose
magic or schema version it does not implement with a diagnostic naming the version found and the
version supported, and SHALL NOT interpret the bytes that follow the header.

Schema `5` differs from schema `4` by the `seq` type kind, which carries an occurrence and replaces
the `array` and `nullable` type kinds, by the `exists`, `optionalMember` and `coalesce` node kinds
and the `{}` match pattern, and by the `null` node kind no longer being emitted. Every other kind,
table and layout is unchanged. Schema `4` differed from schema `3` by the `text` node kind, `20`, by
the `float32` binary operators `16` to `19`, and by `concat` taking string operands only.

#### Scenario: Valid program artifact emits IR metadata
- **WHEN** a caller emits NX IR from a valid `ProgramArtifact` containing a `root()` function
- **THEN** the image SHALL carry schema version `5` and runtime ABI `nx-ir-runtime-v2`
- **AND** the image SHALL list `root` as a function entrypoint
- **AND** the module table's first entry SHALL carry the module's identity and fingerprint

#### Scenario: Equivalent inputs produce byte-identical images
- **WHEN** two equivalent `ProgramArtifact` inputs are emitted as NX IR with the same options
- **THEN** the emitted images SHALL use stable ordering for the module table, tables,
  declarations, fields, properties, entrypoints and nodes
- **AND** the two emitted images SHALL be byte-identical

#### Scenario: Invalid artifact is rejected
- **WHEN** a caller requests NX IR emission for a `ProgramArtifact` containing static error
  diagnostics
- **THEN** IR emission SHALL fail with diagnostics
- **AND** the system SHALL NOT emit a partial artifact

#### Scenario: An older schema is refused
- **WHEN** a runtime is given an image whose schema version is `4`
- **THEN** preparation SHALL fail with a diagnostic naming version `4` and the supported version `5`
- **AND** the reader SHALL NOT interpret the bytes that follow the header

#### Scenario: A document that is not an image is refused
- **WHEN** a runtime is given bytes that do not begin with the NX IR magic
- **THEN** preparation SHALL fail with a diagnostic saying the input is not an NX IR image

### Requirement: NX IR program fingerprints are lossless for JavaScript consumers
An NX IR fingerprint SHALL survive JavaScript `number` precision.
Every fingerprint in an NX IR artifact, whether of the artifact's own module or of a module in its
table, SHALL be encoded in a form that represents the native fingerprint without JavaScript `number`
precision loss.

#### Scenario: Fingerprint exceeds JavaScript safe integer range
- **WHEN** an emitted module fingerprint is greater than JavaScript's maximum safe integer
- **THEN** the artifact SHALL store the full 64-bit value, as a low and a high 32-bit cell
- **AND** a JavaScript reader SHALL recombine the cells without converting the value to `number`
- **AND** structured metadata returned with the generated IR SHALL expose the same fingerprint as a
  string or another explicitly lossless representation
- **AND** JavaScript consumers SHALL NOT need to parse the value as `number` to compare cache
  identity

### Requirement: NX IR preserves resolved module-qualified references
NX IR SHALL represent every reference to a declaration as a module-table slot and the declaration's
name, with slot `0` meaning the artifact's own module. Function calls, value references, component
descriptors, record construction, union cases, default expressions, selected entrypoints and nominal
type references SHALL all use this form, and no reference SHALL depend on the position of a
declaration in its module or of a module in a program. Top-level declaration names SHALL be unique
within a module, and the compiler SHALL reject a module that declares one name twice. Primitive type
references SHALL be encoded separately from nominal type references so runtimes do not resolve
records, unions or type aliases through global bare-name lookup.

#### Scenario: Imported function reference is module-qualified
- **WHEN** a root module imports function `answer()` from a resolved library module
- **AND** NX IR is emitted for the program
- **THEN** the call to `answer()` SHALL reference the library module's table slot and the name
  `answer`
- **AND** the TypeScript runtime SHALL resolve it through the linked module's declarations by name

#### Scenario: Imported component descriptor reference is module-qualified
- **WHEN** a root module constructs a component exported by another resolved module
- **AND** NX IR is emitted for the program
- **THEN** the component descriptor expression SHALL reference the component by that module's table
  slot and the component's name

#### Scenario: Imported nominal type reference is module-qualified
- **WHEN** a root module declares a function parameter or component prop using record, union, or
  type-alias `User` imported from another module
- **AND** another module in the same program also declares an item named `User`
- **THEN** the emitted type reference SHALL be nominal and SHALL name the imported module's slot and
  `User`
- **AND** supported runtimes SHALL normalize boundary values through that declaration rather than a
  bare `User` lookup

#### Scenario: A regenerated module keeps old references valid
- **WHEN** a snippet artifact references `SkiaLabel` in `drawnui`
- **AND** `drawnui` is regenerated with a new control declared before `SkiaLabel`
- **THEN** the snippet artifact, unchanged, SHALL still reference `SkiaLabel`
- **AND** a runtime linking it against the regenerated `drawnui` SHALL resolve `SkiaLabel`

#### Scenario: Duplicate top-level names are rejected
- **WHEN** a module declares `let Card = 1` and `type Card = { }`
- **THEN** analysis SHALL report an error naming `Card` and both declarations

### Requirement: NX IR generation preserves directory-loaded library nominal references
NX IR generation SHALL preserve module-qualified nominal type references for declarations that
originate from libraries loaded through a library registry. Successfully validated and evaluated
program artifacts SHALL NOT fail IR generation with `codegen-missing-semantic-data` solely because a
referenced record, union, enum, or type alias came from a loaded library artifact.

#### Scenario: Library record field references dependency library type
- **WHEN** a program imports a directory-loaded `chat-link` library
- **AND** that library exposes a record or type alias containing `QuestionFlow`
- **AND** `QuestionFlow` is declared in a separate directory-loaded `question-flow` dependency
- **THEN** emitted NX IR SHALL encode the `QuestionFlow` reference as a nominal type reference
- **AND** that reference SHALL identify the owning `question-flow` module and declaration

#### Scenario: Transitive loaded library type reference is preserved
- **WHEN** a directory-loaded library declaration references `FlowStep` from another loaded library
  module
- **AND** validation and JSON evaluation for the resulting program artifact succeed
- **THEN** NX IR generation SHALL preserve the `FlowStep` type as a module-qualified nominal
  reference
- **AND** IR generation SHALL NOT require global bare-name lookup to rediscover `FlowStep`

### Requirement: Emitted IR is boundary-clean for valid optional and content-boundary programs
For a source program that passes analysis and native evaluation, emitted NX IR SHALL preserve the
schema, default, occurrence, nominal, and content-property metadata required for supported runtimes
to evaluate public entrypoints without rejecting the program's own generated values at a boundary
schema check. The IR runtime output SHALL match native canonical JSON-compatible output for
optional union fields and content-derived required fields. Absence is the empty value: an optional
field that holds it SHALL be encoded as an omitted field, and a `*` field that holds it as an empty
array, as `occurrence-types` defines the canonical encoding; no IR node and no runtime value SHALL
stand for `null`.

#### Scenario: Nullable union field does not emit synthetic invalid case
- **WHEN** a valid program constructs a record with an omitted or explicitly empty field declared `completion?:FlowCompletion` for a discriminated union `FlowCompletion`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL encode the field as omitted, or as an explicit empty value that normalizes to the empty value
- **AND** evaluating the IR SHALL produce canonical output with no `completion` key
- **AND** evaluating the IR SHALL NOT produce an undeclared union discriminator such as `FlowCompletion.undefined`

#### Scenario: Content property children satisfy required field through IR
- **WHEN** a valid program constructs a record or external component whose required content property is supplied by element body content
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL preserve the target content-field name and body expressions
- **AND** evaluating the IR SHALL populate the required content field before boundary validation reports missing fields

#### Scenario: Imported library record and union references remain boundary-clean
- **WHEN** a workspace program imports record, component, and union declarations from loaded libraries and returns a value using those imported declarations
- **AND** native evaluation succeeds and NX IR is emitted for the workspace program
- **THEN** evaluating the IR SHALL use module-qualified nominal references for boundary normalization
- **AND** the IR output SHALL match native canonical JSON-compatible output

### Requirement: NX IR encodes the supported eager expression set
NX IR SHALL encode the supported non-reactive expression forms needed for eager evaluation,
including literals, local slot references, top-level references, unary and binary operations,
function calls, intrinsic calls, `if`, match-style `if is` forms, `let`, blocks, braced sequences,
loops, index access, member access, the presence operators and the `{}` pattern, record literals,
union cases, intrinsic elements, component descriptors, and action handlers. There SHALL be one
union-case construct covering both constant and payload cases rather than separate constructs for
enum members and union cases, and that construct SHALL mark a constant case as constant in
expression position as well as in the declaration, so a runtime produces the bare case name without
consulting the declaration. A call to one of the update intrinsics (`apply`, `merge`, `diff`,
`changed`) SHALL be encoded as an intrinsic call construct that names the intrinsic and carries its
argument expressions, distinct from a call to a declared function, and a program that contains one
SHALL list a required feature naming update-intrinsic support. A `changed` call SHALL also carry
the declared field order of the target record, so a runtime orders the result without consulting
the declaration.

An action-handler binding (`onTapped=<State.Update count={count + 1} />`) SHALL be encoded as an
action-handler node kind that carries a reference to the component and the name of the emit the
handler answers, a reference to the action record it accepts, the slot the handler's `action`
binding occupies, a reference to the owner component whose state the handler may patch (absent for
a handler bound outside any component body), and the body node. The node SHALL NOT carry an
evaluated environment; captured locals are the slots the body references. The public name of the
action a runtime reports for the handler SHALL be the action reference's declaration name. A
module that contains the node SHALL list a required feature naming action-handler support, and a
module that contains none SHALL NOT list it. Unsupported executable constructs SHALL be reported
as IR build diagnostics.

#### Scenario: Match expressions are preserved
- **WHEN** NX source contains a match-style `if value is { ... }` expression accepted by static
  analysis
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL contain an operation that preserves the scrutinee, ordered arms, patterns,
  and optional else branch

#### Scenario: Loop expressions are preserved
- **WHEN** NX source contains `for item, index in items { item }`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL preserve the iterable expression, item slot, optional index slot, and loop
  body expression

#### Scenario: Index expressions preserve bounds-sensitive semantics
- **WHEN** NX IR contains an index expression over a sequence value
- **THEN** supported runtimes SHALL require an integer index
- **AND** an index outside the sequence bounds SHALL fail with a runtime diagnostic rather than
  evaluating to the empty value

#### Scenario: Constant and payload cases use one IR construct
- **WHEN** NX source contains `type Shape = circle | square { n:int }` and constructs both cases
- **AND** NX IR is emitted for the program
- **THEN** both constructions SHALL be encoded by the same union-case construct
- **AND** the construct SHALL carry enough information for a runtime to produce the bare string for
  `circle` and the `$type` map for `square`

#### Scenario: A constant case expression is marked constant
- **WHEN** NX source contains `type Mode = light | dark let m = {Mode.dark}`
- **AND** NX IR is emitted for the program
- **THEN** the union-case expression for `Mode.dark` SHALL be marked as a constant case
- **AND** a runtime evaluating it SHALL produce the bare string `"dark"` rather than a `$type` map

#### Scenario: An intrinsic call is encoded distinctly from a function call
- **WHEN** NX source contains `type User = { name:string } let v = {apply(<User name="Ada" />, <User.Update name="Bo" />)}`
- **AND** NX IR is emitted for the program
- **THEN** the call SHALL be encoded with the intrinsic call construct naming `apply` and carrying two argument expressions
- **AND** the required feature list SHALL name update-intrinsic support
- **AND** for `let c = {changed(<User.Update name="Bo" />)}` the construct SHALL name `changed` and carry the field order `name`

#### Scenario: A handler bound inside a component body is encoded with its owner
- **WHEN** NX source declares `external component <Button emits { Tapped { } } />` and
  `component <Counter /> = { state { count:int = 0 } <Button onTapped=<State.Update count={count + 1} /> /> }`
- **AND** NX IR is emitted for the program
- **THEN** the `onTapped` property of the `Button` descriptor SHALL be encoded with the
  action-handler node kind
- **AND** the node SHALL reference component `Button`, name emit `Tapped`, and reference the
  `Button.Tapped` action record
- **AND** the node SHALL reference `Counter` as the owner
- **AND** the body SHALL be the `Counter.State.Update` construction, referencing `count` through the
  slot of `Counter`'s `count` state field
- **AND** the required feature list SHALL name action-handler support

#### Scenario: A handler bound outside a component body has no owner
- **WHEN** NX source contains `let root() = { <SearchBox onSearchSubmitted=<DoSearch search={action.searchString} /> /> }`
- **AND** NX IR is emitted for the program
- **THEN** the node SHALL carry no owner
- **AND** the body SHALL reference `action` through the slot the node declares for it
- **AND** that slot SHALL be the next slot of the enclosing frame, as a `let` binding's would be

#### Scenario: A program without handlers lists no handler feature
- **WHEN** NX source binds no action handler
- **AND** NX IR is emitted for the program
- **THEN** the required feature list SHALL NOT name action-handler support

#### Scenario: Unsupported action handler is rejected in v1
- **WHEN** NX source binds an action handler
- **AND** NX IR is emitted for the program
- **THEN** emission SHALL succeed, carrying the handler as the action-handler node
- **AND** the same source SHALL still fail executable TypeScript or JavaScript generation as
  `executable-code-generation` requires

### Requirement: NX IR makes primitive-to-text conversion explicit
NX IR SHALL encode the conversion of a primitive value to its canonical text form as its own node
kind, `text`, with the layout `[20, node, str]`: the operand node and the name of the operand's
static primitive type (`int`, `int32`, `int64`, `float32`, `float64` or `boolean`). The emitter
SHALL wrap every non-string operand of a string `+` in a `text` node, so the `concat` binary
operator's operands are always strings and a runtime SHALL NOT need to coerce them. The named type
is what lets a runtime that carries every number as a `float64` print a `float32` operand in the
`float32` text form `implicit-primitive-conversions` requires.

Whether a `+` is emitted as `add` or `concat` SHALL follow the type analysis recorded for the
expression, never the syntactic form of its operands. A numeric operand that analysis widened (an
`int` at a `float64` site, or an `int` operand of a `float64` addition) SHALL be recorded at its own
type with no conversion node, because every supported runtime carries the integer and floating-point
types in one numeric representation and the widening is unobservable there; a `div` or `mod` whose
checked type is floating-point SHALL be emitted as the floating-point operator even when one operand
is an integer.

An `ir explain` rendering SHALL print a `text` node as a readable conversion naming the operand
type.

#### Scenario: A string plus an int is emitted as concat over a text node
- **WHEN** NX source contains `let f(count:int) = "Total: " + count` and NX IR is emitted
- **THEN** the body SHALL be a `binary` node with the `concat` operator
- **AND** its right operand SHALL be a `text` node naming `int` over the slot of `count`
- **AND** its left operand SHALL be the string constant with no conversion node

#### Scenario: A float32 operand names its type
- **WHEN** NX source contains `let f(w:float32) = w + " px"` and NX IR is emitted
- **THEN** the left operand of the `concat` SHALL be a `text` node naming `float32`

#### Scenario: A string field access is emitted as concat
- **WHEN** NX source contains `type Item = { title:string }` and
  `let f(item:Item) = "Reorder " + item.title`, and NX IR is emitted
- **THEN** the body SHALL be a `binary` node with the `concat` operator
- **AND** neither operand SHALL be wrapped in a `text` node

#### Scenario: A widened operand carries no conversion node
- **WHEN** NX source contains `let f(n:int, x:float64) = n + x` and NX IR is emitted
- **THEN** the body SHALL be a `binary` node with the `add` operator whose operands are the two
  slots directly
- **AND** for `let g(n:int, x:float64) = n / x` the operator SHALL be `div`, not `idiv`

### Requirement: NX IR makes float32 arithmetic explicit
NX IR SHALL encode an addition, subtraction, multiplication or division whose checked type is
`float32` with its own binary operator: `fadd32` (`16`), `fsub32` (`17`), `fmul32` (`18`) or
`fdiv32` (`19`). A runtime SHALL evaluate each by computing the operation on its operands and
rounding the result to the nearest `float32`, so that a runtime which carries every number as a
`float64` computes the exact `float32` result, and widening or comparing that value
observes no difference. A remainder whose checked type is `float32` SHALL stay `mod`, since a
`float32` remainder is exact. A runtime SHALL round a number the host supplies at a `float32` site
to the nearest `float32`, and SHALL refuse an integer there that a `float32` does not represent
exactly, so every `float32` value it holds is one.

#### Scenario: A float32 product is emitted as fmul32
- **WHEN** NX source contains `let f(v:float32) = v * 3` and NX IR is emitted
- **THEN** the body SHALL be a `binary` node with the `fmul32` operator
- **AND** for `let g(v:float32, d:float32) = v % d` the operator SHALL be `mod`
- **AND** for `let h(v:float32, x:float64) = v * x` the operator SHALL be `mul`

#### Scenario: A widened float32 product agrees with the Rust IR runtime
- **WHEN** `let scaled(v:float32): float64 = { v * 3 }` is evaluated by the TypeScript IR runtime
  with `v` holding the `float32` nearest `2.3`
- **THEN** the result SHALL be `6.899999618530273`, as the Rust IR runtime computes it
- **AND** `scaled(2.3) == 6.899999618530273` SHALL be `true`

### Requirement: NX IR encodes component contracts, descriptors, and state metadata
NX IR SHALL preserve effective component prop contracts, declared state fields, defaults, content
field metadata, abstract/external/concrete component flags, the effective emits of the component
(each emit's name and a reference to the action record it carries, inherited emits included, in
declaration order), component body expressions where available, schemas needed to normalize
props and state at runtime, and, for a component whose program references its derived state
record or that record's update record or property union, a reference to the `<Component>.State`
record declaration. Component descriptor expressions SHALL remain atomic and SHALL encode
normalized descriptor construction rather than deep-rendering the referenced component body. A
descriptor's handler properties SHALL be encoded as properties of the descriptor, alongside its
declared props, so a runtime can carry the parent's bindings with the instance.

#### Scenario: Stateful component emits state metadata
- **WHEN** NX source declares `component <SearchBox placeholder:string = "Find docs" /> = { state { query:string = placeholder } <TextInput value={query} /> }`
- **AND** NX IR is emitted for the program
- **THEN** the component declaration in IR SHALL include a prop schema for `placeholder`
- **AND** it SHALL include a state schema for `query`
- **AND** it SHALL preserve the default expression used to materialize the initial `query` value

#### Scenario: A component names its state record when the program uses it
- **WHEN** NX source declares `component <Counter /> = { state { count:int = 0 } <Button onTapped=<State.Update count={count + 1} /> /> }`
- **AND** NX IR is emitted for the program
- **THEN** the `Counter` declaration SHALL reference the `Counter.State` record declaration
- **AND** the IR SHALL declare `Counter.State` with the field `count:int` and no default
- **AND** a component whose program never names its state record, its update or its property union SHALL carry no such reference

#### Scenario: Component descriptor remains atomic
- **WHEN** NX source declares `component <Parent /> = { <Child /> }`
- **AND** NX IR is emitted for `Parent`
- **THEN** the expression for `<Child />` SHALL be represented as descriptor construction
- **AND** it SHALL NOT inline or pre-render `Child`'s body into `Parent`

#### Scenario: Component declarations carry their emits
- **WHEN** NX source declares `action Reset = { }` and
  `component <Counter emits { Reset ValueChanged { value:int } } /> = { <Label /> }`
- **AND** NX IR is emitted for the program
- **THEN** the `Counter` declaration SHALL list emits `Reset` and `ValueChanged` in declaration
  order
- **AND** `Reset` SHALL reference the `Reset` action record and `ValueChanged` SHALL reference the
  inline `Counter.ValueChanged` record
- **AND** a component that declares no emits SHALL list none

#### Scenario: An inherited emit references its declaring module
- **WHEN** a component extends a base declared in another module whose inline emit is `Tapped`
- **AND** NX IR is emitted for the extending component's module
- **THEN** the extending component's `emits` SHALL list `Tapped` referencing the base module's
  `<Base>.Tapped` record

#### Scenario: A descriptor keeps its handler property beside its props
- **WHEN** NX source constructs `<Counter step=2 onReset=<Log /> />` for a component that declares
  prop `step` and emits `Reset`
- **AND** NX IR is emitted for the program
- **THEN** the descriptor SHALL carry both `step` and `onReset` as properties
- **AND** `onReset`'s value SHALL be the action-handler node

### Requirement: NX IR preserves canonical NX value encoding rules
NX IR SHALL preserve enough type and value metadata for runtimes to produce canonical raw NX values.
A `+` or `*` value SHALL evaluate as an array, including the empty array for an empty `*` value; a
`?` value that holds an item SHALL evaluate as that item, and an empty `?` value SHALL be an
omitted key where it is a record field, as `occurrence-types` defines the canonical encoding.
Constant union cases SHALL evaluate as authored case strings, records and payload union cases SHALL
evaluate as object/map payloads with `$type` discriminators when their type requires one, and
numeric values that cannot safely round-trip through JavaScript numbers SHALL use a lossless tagged
representation. A runtime that cannot hold such a number SHALL refuse it explicitly where it reads
it, and SHALL NOT take a value a host passes for one because of its shape.

#### Scenario: Enum output remains a bare string
- **WHEN** NX source evaluates `Theme.dark` where `Theme` is a constant union
- **AND** the value is produced through an NX IR runtime
- **THEN** the canonical output value SHALL be the bare string `"dark"`
- **AND** the output SHALL NOT wrap the value in an object

#### Scenario: Union case output includes discriminator
- **WHEN** NX source evaluates `LoadState.failed { message: "offline" }`
- **AND** the value is produced through an NX IR runtime
- **THEN** the canonical output value SHALL include `$type` with value `LoadState.failed`
- **AND** it SHALL include the declared `message` field

#### Scenario: An empty optional field is an omitted key and an empty sequence is an empty array
- **WHEN** NX source contains `type Book = { title:string author?:string tags?:string+ } let b() = <Book title="B" />` and `let t(b:Book): string* = { b.tags }`
- **AND** the values of `b()` and `t(b())` are produced through an NX IR runtime
- **THEN** the canonical output of `b()` SHALL contain `title` and neither an `author` nor a `tags` key, since an empty optional field is not stored whatever its occurrence
- **AND** the canonical output of `t(b())` SHALL be the empty array

#### Scenario: Large integer literal is lossless
- **WHEN** NX source contains an integer literal that cannot be represented exactly as a JavaScript
  number
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL encode that literal with enough information for a runtime to preserve the
  exact integer value, or to refuse the integer explicitly when it cannot hold it

### Requirement: NX IR preserves source provenance for diagnostics and source maps
An NX IR artifact SHALL be able to carry a debug section holding source spans for declarations and
nodes and the module's source text, and the section SHALL be optional: an artifact without it SHALL
prepare and evaluate exactly as one with it. The module's source fingerprint SHALL be present
whether or not the section is. A runtime diagnostic SHALL cite the span when the section is present
and the declaration name when it is not, and SHALL never need to read a source file from disk.

#### Scenario: Runtime diagnostic can identify source expression
- **WHEN** the TypeScript IR runtime reports a runtime diagnostic for an expression of an artifact
  that carries a debug section
- **THEN** the diagnostic SHALL identify the originating source identity and span

#### Scenario: A stripped artifact still diagnoses
- **WHEN** the same diagnostic arises in the same artifact emitted without a debug section
- **THEN** the diagnostic SHALL name the declaration the expression belongs to
- **AND** evaluation up to that point SHALL be identical to the artifact with the section

#### Scenario: Stripping is the emitter's choice
- **WHEN** a caller emits an artifact and asks for no debug section
- **THEN** the artifact SHALL contain no spans and no source text
- **AND** the artifact with and without the section SHALL differ only in that section

### Requirement: NX IR declares the update records a program references
Emitted NX IR SHALL contain a declaration for every derived update record `T.Update` the program
references, whether by constructing one, by naming it in a type annotation, or by declaring a
state or prop field of that type. The declaration SHALL identify itself as an update record, SHALL name its
target `T`, and SHALL carry its own field schemas so that a runtime can normalize a value of the
type without consulting the target: every field optional in the sense that it may be absent, no
default expressions, and the clearable mark copied from the target field's optional mark, so the
runtime accepts a present empty value only where `T` declares the field `?:`. When `T` is a
component's derived state record, the IR SHALL declare `T` as well, and the component's
declaration SHALL reference it, so a runtime recognizes a state patch by its target alone. Update
record declarations that the program does not reference SHALL NOT be emitted, so that programs which never
use a patch produce the same IR as before. A program that references an update record SHALL list a
required feature naming update-record support, so a runtime that predates this change rejects the
program rather than misreading the declaration.

#### Scenario: A referenced update record is declared with its own schema
- **WHEN** NX source contains `type User = { name:string = "anon" email?:string } let patch = <User.Update email={} />`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL contain a declaration for `User.Update` marked as an update record targeting `User`
- **AND** that declaration SHALL list fields `name` and `email`, both able to be absent, with `email` clearable, `name` not clearable, and neither carrying a default

#### Scenario: Unreferenced update records are not emitted
- **WHEN** NX source contains `type User = { name:string } let user = <User name="Ada" />`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL NOT contain a declaration for `User.Update`
- **AND** the required feature list SHALL be unchanged from a program without update records

#### Scenario: Construction of an update record is encoded as record construction
- **WHEN** NX source constructs `<Counter.State.Update count=1 />` for a component `Counter` with state `count:int`
- **AND** NX IR is emitted for the program
- **THEN** the expression SHALL be encoded with the existing record construction operation targeting the `Counter.State.Update` declaration
- **AND** the emitted canonical value SHALL carry `$type` `Counter.State.Update` and only the `count` key

### Requirement: NX IR declares the property unions a program references
Emitted NX IR SHALL declare each property union the program references.
When a program references a derived property union `T.Property` — by naming one of its cases, by
naming it in a type annotation, or by declaring a state or prop field of that type — emitted NX IR
SHALL contain a union declaration for it. The declaration SHALL identify itself as a property
union, SHALL name its target `T`, and SHALL list its cases as constant cases in `T.Property`'s
case order, so that a runtime can validate a bare-string value of the type without consulting the
target. Property union declarations that the program does not reference SHALL NOT be emitted. A
program that references a property union SHALL list a required feature naming property-union
support, so a runtime that predates this change rejects the program rather than misreading the
declaration. A case of a property union SHALL be encoded with the existing union-case construct
as a constant case.

#### Scenario: A referenced property union is declared with its cases
- **WHEN** NX source contains `abstract type Named = { name:string } type User extends Named = { email?:string } let key = {User.Property.email}`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL contain a union declaration for `User.Property` marked as a property union targeting `User`
- **AND** that declaration SHALL list constant cases `name` then `email` and no base

#### Scenario: Unreferenced property unions are not emitted
- **WHEN** NX source contains `type User = { name:string } let user = <User name="Ada" />`
- **AND** NX IR is emitted for the program
- **THEN** the IR SHALL NOT contain a declaration for `User.Property`
- **AND** the required feature list SHALL be unchanged from a program without property unions

#### Scenario: A property union case is encoded as a constant union case
- **WHEN** NX source contains `type User = { name:string } let key = {User.Property.name}`
- **AND** NX IR is emitted for the program
- **THEN** the expression SHALL be encoded with the existing union-case construct referencing the `User.Property` declaration and case `name`
- **AND** the emitted canonical value SHALL be the bare string `"name"`

### Requirement: NX IR erases component type parameters
NX IR SHALL NOT carry component type parameters. A component's prop schema and state schema in IR
SHALL describe each field with the type parameter replaced by the top type `object`, keeping the
field's occurrence around the erased type, the component's derived state record and that record's
update record SHALL describe each field the same way, and a component descriptor in IR SHALL NOT include a property for a type
argument the source bound. IR emitted for a program with generic components SHALL remain
deterministic and boundary-clean.

#### Scenario: Prop schema carries the erased type
- **WHEN** NX source declares `external component <SkiaLayout TItem:type itemsSource?:TItem+ />`
- **AND** NX IR is emitted for the program
- **THEN** the component declaration in IR SHALL include a prop schema for `itemsSource` typed `object*`: the `seq` type kind over `object` with the `*` occurrence
- **AND** it SHALL NOT include a prop schema or any other entry for `TItem`

#### Scenario: Descriptor omits the type argument
- **WHEN** NX source declares `type Contact = { name:string } external component <SkiaLayout TItem:type itemsSource?:TItem+ /> let v = <SkiaLayout TItem=Contact itemsSource={} />`
- **AND** NX IR is emitted for the program
- **THEN** the descriptor expression for `v` SHALL carry a property for `itemsSource` and no property for `TItem`

#### Scenario: Update record carries the erased type
- **WHEN** NX source declares `component <List TItem:type items?:TItem+ /> = { state { sel?:TItem } <Label /> } let u = <List.State.Update sel={} />`
- **AND** NX IR is emitted for the program
- **THEN** the `List.State.Update` declaration in IR SHALL type `sel` as `object?`, mark it clearable, and SHALL NOT mention `TItem`
- **AND** the `List.State` declaration it targets SHALL type `sel` the same way

### Requirement: NX IR erases record type parameters and type arguments
NX IR SHALL NOT carry record type parameters or type arguments. A generic record's field schema in
IR, and the field schema of its derived update record, SHALL describe each field with the type
parameter replaced by the top type `object`. An applied type SHALL be encoded as the nominal
reference to its record, with no encoding of its arguments, wherever a type reference appears —
including under an occurrence and inside a function type. A record construction in IR SHALL NOT
include a property for a type argument the source bound. Adding generic records SHALL NOT change
the IR schema version, and IR emitted for a program with generic records SHALL remain deterministic
and boundary-clean.

#### Scenario: Field schema carries the erased type
- **WHEN** NX source declares `type Range = { T:type start:T end:T endInclusive:boolean }`
- **AND** NX IR is emitted for the program
- **THEN** the record declaration in IR SHALL type `start` and `end` as `object` and `endInclusive` as `boolean`
- **AND** it SHALL NOT include a field or any other entry for `T`

#### Scenario: An applied type is a nominal reference
- **WHEN** NX source declares `type Range = { T:type start:T end:T }` and `type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }`
- **AND** NX IR is emitted for the program
- **THEN** `range` SHALL be typed as the nominal reference to `Range` and `marks` as a `seq` type with the `*` occurrence over that same reference

#### Scenario: Construction omits the type argument
- **WHEN** NX source declares `type Range = { T:type start:T end:T }` and `let r = <Range T=int start={1} end={5} />`
- **AND** NX IR is emitted for the program
- **THEN** the construction of `r` SHALL carry properties for `start` and `end` and no property for `T`

#### Scenario: The schema version is unchanged
- **WHEN** NX IR is emitted for a program that declares and constructs a generic record
- **THEN** the image SHALL carry the same schema version as an image for a program without one
- **AND** an IR consumer built before generic records existed SHALL load and run it

### Requirement: An artifact carries one module and names the modules it links against
An NX IR artifact SHALL carry exactly one module. It SHALL carry a module table whose first entry
describes the artifact's own module and whose remaining entries describe every module the artifact
references, each entry giving the module's logical identity, the version string the build was given
for it (empty when none was given) and a fingerprint of its source. A program that spans several
modules SHALL be emitted as one artifact per module, and a build SHALL let the caller choose which
modules to emit.

The entry module's artifact SHALL also list, after the modules it references and in the program's
module order, every module of the program that declares a concrete record, or a union, extending an
abstract record that the parameter or result type of a function reaches, through fields, union
cases, type aliases, type arguments and the shapes extending an abstract record. Only the functions
of the modules the entry reaches through its imports, directly or transitively, count, since no
other function is linked from the entry; the declaring modules may be any of the program's. A
host may name any such shape by `$type` in a value it supplies at that site, and a runtime resolves
a shape only from a module it linked; listing the declaring modules in the entry makes a program
linked from its entry resolve every one, including a shape declared in a module nothing references.
No other artifact SHALL list a module it does not reference, so a library module's artifact stays
the same whichever program emitted it.

#### Scenario: A snippet compiled against a catalog names the catalog
- **WHEN** a workspace holds `drawnui` with version `9` and `input.nx`, and `input.nx` uses a control
  `drawnui` declares
- **AND** the caller emits an artifact for `input.nx` only
- **THEN** the build SHALL return one artifact
- **AND** its module table SHALL list `input.nx` first and `drawnui` with version `9` second
- **AND** the artifact SHALL contain no declaration from `drawnui`

#### Scenario: A module nothing references is not in the table
- **WHEN** a workspace holds a module the entry never imports, directly or transitively, and that
  declares no shape extending an abstract record a function of the program takes or returns
- **THEN** the entry's artifact SHALL NOT list that module

#### Scenario: A catalog emits as its own artifact
- **WHEN** the caller emits an artifact for `drawnui` alone
- **THEN** the artifact's module table SHALL hold only `drawnui`
- **AND** it SHALL carry every external component, union and record `drawnui` declares

#### Scenario: A function nothing imports adds nothing to the entry
- **WHEN** the entry `main.nx` imports nothing, and `tools.nx`, which nothing imports, declares
  `let use(s:Base): int` over an abstract `Base` that `base.nx` extends
- **THEN** the entry's module table SHALL hold only `main.nx`

#### Scenario: The entry lists the modules that declare a function's subtypes
- **WHEN** the entry `main.nx` declares `let f(s:Base): string`, `base.nx` declares the abstract
  `Base` and `type A extends Base`, `x.nx` declares `type X extends Base` and is imported by
  `main.nx` but never referenced, and `y.nx` declares `type Y extends Base` and is imported by
  nothing
- **THEN** the entry's module table SHALL be `main.nx`, `base.nx`, `x.nx`, `y.nx`
- **AND** the artifact of `x.nx` SHALL list only `x.nx` and `base.nx`
- **AND** a runtime that links the program from `main.nx` SHALL accept `{ "$type": "X", ... }` and
  `{ "$type": "Y", ... }` as the argument `s`

### Requirement: NX IR modules are encoded as flat tables
A module SHALL be encoded as a string table, a type table, a constant table, a node table and a
declaration list. Node kinds, type kinds and declaration kinds SHALL be small integers; every name,
literal and type SHALL appear once in its table and be referenced by index; children SHALL be node
indices or index ranges. Slots SHALL be integers local to the declaration that owns them, and
element identities SHALL be integers local to the module.

The string table SHALL be stored as an offset array over one UTF-8 blob, so a reader borrows a
name as a slice of the image and MAY decode only the names it resolves. Every other table SHALL be
stored as an offset array over a flat pool of 32-bit cells, so entry `k` is addressable by index
without reading the entries before it. Sections of the image SHALL be listed in a directory in its
header, and a reader SHALL skip a directory entry whose kind it does not know, so a section can be
added without a schema change. The compiler SHALL also write a `templates` section, kind `7`,
which describes the constructions of the node table (`ir-templates`). A module whose templates
section sets a scalar or alias mark on any hole SHALL list the required feature
`template-marks-v1`, so that a runtime that predates the marks refuses the module by name; a module
with no mark SHALL list no feature for the section;
a reader that does not use templates SHALL skip it like any unknown section. A reader that
validates the section SHALL compare the names it checks as bytes, decoding no string to do so.

#### Scenario: A name is written once
- **WHEN** a module uses the property name `Text` on forty elements
- **THEN** the emitted artifact SHALL contain the string `Text` once in its string table
- **AND** every use SHALL refer to it by index

#### Scenario: A type is written once
- **WHEN** twenty component props are declared `?:string`, so each is typed `string?`
- **THEN** the type table SHALL contain the `seq` type `string?` once
- **AND** each prop SHALL refer to it by index

#### Scenario: Slots are declaration-local integers
- **WHEN** a function declares two parameters and a `let` inside its body
- **THEN** their slots SHALL be the integers `0`, `1` and `2` within that function
- **AND** another declaration SHALL be free to use the same integers

#### Scenario: An entry is addressable without reading its predecessors
- **WHEN** a runtime resolves a declaration referenced by a linked module
- **THEN** it SHALL read that declaration's entry without decoding the entries before it

#### Scenario: A name is decoded only when it is named
- **WHEN** a module of five hundred strings is prepared and three of its declarations are resolved
- **THEN** the reader SHALL decode only the strings those resolutions name

#### Scenario: An unknown section is skipped
- **WHEN** an image's directory lists a section of a kind the reader does not know, beside every
  section it requires
- **THEN** the reader SHALL prepare the module from the sections it knows
- **AND** SHALL NOT refuse the artifact for the unknown section

#### Scenario: A reader that does not use templates skips the templates section
- **WHEN** a runtime that does not read templates prepares an image with a `templates` section
- **THEN** it SHALL prepare and evaluate the module exactly as it would without the section

### Requirement: A conformance corpus defines NX IR behavior
The repository SHALL hold a corpus of NX programs, each with its expected artifact for every emitted
module, the explained text of each expected artifact, and its expected evaluation results for every
entrypoint the corpus names. A corpus program MAY also name component lifecycles: a component to
initialize, optional props, and ordered batches to dispatch against it, whose entries are written
as a host would send them, handler tokens included. The expected results SHALL then record the
rendered output of initialization and, for each batch in turn, the rendered output and the ordered
effects, all as canonical values with their handler tokens, as the Rust IR runtime produces them.
The expected results are committed data: a regeneration that changes one SHALL be a reviewed change
of behavior, and the emitter's tests SHALL fail when a committed result differs from what the Rust
IR runtime produces. The emitter's tests SHALL check that each program emits its expected artifact
byte for byte, SHALL report a difference as explained text, and SHALL check that each committed
explained text is the explanation of its committed artifact. Every supported runtime SHALL check that it evaluates each
expected artifact to the expected results, lifecycles included. One regeneration command SHALL
write the artifacts, their explained text and the expected results together. The corpus SHALL cover
every node kind, type kind and declaration kind, cross-artifact references, and a program emitted
without its debug section. For every corpus program, the artifact emitted without a debug section,
written without its templates section (`ir-templates`), SHALL be at most six times the UTF-8 length
of the program's own module source. The budget is that of the tables and the module section; the
templates section describes the node table and SHALL NOT be counted against it. Its size is not
bounded: what it adds to each corpus image is measured and recorded with the change that adds it,
and a later change that removes a duplication (phase 6, `fold-constructions-into-templates`)
measures it again.

#### Scenario: Emitter output is pinned by the corpus
- **WHEN** the emitter is changed so that a corpus program's artifact differs
- **THEN** the emitter's corpus test SHALL fail naming the program and the difference as explained
  text

#### Scenario: A change to the emitter is readable in review
- **WHEN** the emitter is changed so that a corpus program's artifact differs
- **AND** the corpus is regenerated
- **THEN** both the image and its explained text SHALL be updated
- **AND** the explained text's diff SHALL name what changed about the program

#### Scenario: Stale explained text is caught
- **WHEN** a corpus image is committed without regenerating its explained text
- **THEN** the emitter's corpus test SHALL fail naming the program

#### Scenario: A runtime is checked against the corpus
- **WHEN** a runtime evaluates a corpus artifact's named entrypoint
- **THEN** its canonical value SHALL equal the expected result recorded for it

#### Scenario: A runtime's dispatch is checked against the corpus
- **WHEN** a runtime initializes a corpus lifecycle's component and dispatches its batches in order
- **THEN** each rendered output, its tokens included, and each effect list SHALL equal the values
  recorded for it

#### Scenario: The size budget is enforced
- **WHEN** a corpus program of 8,000 bytes of source is emitted without a debug section
- **THEN** the artifact written without its templates section SHALL be at most 48,000 bytes

#### Scenario: The templates section is outside the budget
- **WHEN** a library module's templates section takes its image past six times its source, as
  `@nx/color`'s `color.nx` (26,740 bytes without the section, 51,800 with it) does
- **THEN** the size budget SHALL still hold, since it is measured without the section

### Requirement: An NX IR reader validates an artifact before it evaluates it
A reader SHALL establish, before answering any question about an artifact, that the image's header
is one it implements, that its recorded length equals the bytes it was given, that every section,
offset, string range, table index, module slot and optional operand the artifact contains lies
within the artifact's own bounds, and that every string is valid UTF-8. A malformed or truncated
artifact SHALL be refused with a diagnostic rather than an exception or a crash, SHALL NOT produce
a value, and SHALL NOT cause a read outside the artifact in any runtime.

#### Scenario: A truncated artifact is refused
- **WHEN** a runtime is given an image cut short at any four-byte boundary
- **THEN** preparation SHALL fail with a diagnostic
- **AND** no evaluation SHALL take place

#### Scenario: An out-of-range index is refused rather than followed
- **WHEN** an artifact's node names a string index beyond the string table
- **THEN** the reader SHALL report the artifact as malformed
- **AND** SHALL NOT read memory outside the artifact

#### Scenario: A hostile artifact cannot escape its bounds
- **WHEN** a host plays a share authored by someone else whose offsets have been altered
- **THEN** the runtime SHALL refuse it with a diagnostic rather than reading outside the artifact

#### Scenario: Every cell of an artifact can be damaged without a crash
- **WHEN** any single cell of a valid artifact is overwritten with an arbitrary value
- **THEN** every reader SHALL either refuse the artifact with a diagnostic or read it as a valid
  artifact
- **AND** no reader SHALL throw an exception or panic

### Requirement: NX IR encodes function types
The type table SHALL have a function type kind. A function type entry SHALL record its result type
and, in declared order, each parameter's name, type and whether it is the content parameter, every
name and type by table index. A function type SHALL be written once in the type table and referred
to by index, like every other type. A prop, field, parameter, return or local typed by a function
type in source SHALL be typed by that entry in IR; the top type SHALL NOT stand in for it. An
optional property whose type is a function type SHALL be typed by the `seq` type with the `?`
occurrence over that entry. The explained form of an artifact SHALL render a function type in NX
spelling, parenthesized when it sits under an occurrence.

#### Scenario: A function-typed prop is typed as a function
- **WHEN** NX source declares `external component <List ItemTemplate?:<function Item:object Index:int />: string />`
- **AND** NX IR is emitted for the program
- **THEN** the component declaration's prop schema for `ItemTemplate` SHALL be the `?` occurrence
  over a function type with the parameters `Item` of `object` and `Index` of `int` and the result
  `string`
- **AND** the explained text SHALL show it as `(<function Item:object Index:int />: string)?`

#### Scenario: Two identical function types share one entry
- **WHEN** two props are declared at the same function type
- **THEN** the type table SHALL contain that function type once

### Requirement: NX IR erases type parameters inside function types
Type-parameter erasure SHALL reach inside function types.
Where a component's type parameter occurs inside a function type — as a parameter type or the
result type — the erasure that replaces the parameter with `object` SHALL reach it, so no emitted
type mentions the parameter.

#### Scenario: A template prop is erased through the function type
- **WHEN** NX source declares `external component <SkiaLayout TItem:type ItemTemplate?:<function Item:TItem Index:int />: object />`
- **AND** NX IR is emitted for the program
- **THEN** the prop schema for `ItemTemplate` SHALL be the `?` occurrence over a function type
  whose `Item` parameter is typed `object`
- **AND** the artifact SHALL NOT mention `TItem`

### Requirement: NX IR carries a function as a value
A `reference` node that names a function declaration SHALL be a value in any expression position,
not only as a call's callee: a property value, a sequence item, a function result, a field, a
call argument. A module whose node table contains such a reference in a position other than a
callee, or whose type table contains a function type, SHALL list a required feature naming
function-value support, `function-values-v1`, so a runtime that predates function values refuses
the module by name rather than by an unknown kind. A module with neither SHALL NOT list it. The
explained form SHALL render the reference by the function's module-qualified name.

#### Scenario: A function bound to a prop is a reference node
- **WHEN** NX source declares `let <Row Item:object />: string = "r" external component <List ItemTemplate?:<function Item:object />: string /> let root() = <List ItemTemplate={Row} />`
- **AND** NX IR is emitted for the program
- **THEN** the `ItemTemplate` property of the descriptor in `root` SHALL be a `reference` node
  naming `Row`
- **AND** the required feature list SHALL name function-value support

#### Scenario: A program without function values lists no feature
- **WHEN** NX IR is emitted for a program that declares functions and calls them but never binds
  one as a value and declares no function type
- **THEN** the required feature list SHALL be unchanged from before this feature existed

### Requirement: NX IR encodes a call of a function-typed value by name
An element invocation whose tag is a function-typed binding SHALL be encoded as a named-call node:
the callee expression, then each argument as a name and a node, in authored property-list order.
Arguments SHALL be evaluated in that order and bound by name. A runtime SHALL
evaluate the callee to a function value and bind the arguments to that function's parameters by
name, dropping a name the function does not declare and failing with a diagnostic when a declared
parameter has no argument. A module containing a named-call node SHALL list the
`function-values-v1` feature. The existing positional call node SHALL be unchanged.

#### Scenario: Invoking a function-typed prop emits a named call
- **WHEN** NX source declares `component <Section Row:<function Item:object Index:int />: string /> = { <Row Item="a" Index=1 /> }`
- **AND** NX IR is emitted for the program
- **THEN** the body of `Section` SHALL contain a named-call node whose callee is the `Row` slot and
  whose arguments are `Item` and `Index`
- **AND** the explained text SHALL show the call with its argument names

#### Scenario: The conformance corpus covers function values
- **WHEN** the conformance corpus is inspected
- **THEN** it SHALL contain a program that declares a function type, binds a function to a
  function-typed prop and to a function-typed parameter, invokes the parameter by element and by
  call, and renders a function value in a function result
- **AND** the recorded results SHALL show the `Function` record for the rendered value and the
  results of both invocations

### Requirement: The prelude is an ordinary NX IR module
The prelude SHALL be an NX IR module like any library module: it SHALL have one image, under its
reserved identity, holding its own declarations, and a module that references a prelude declaration
— by constructing it, by a nominal type reference, or as a derived declaration's target — SHALL list
the prelude in its module table and reference the declaration through that slot. No prelude
declaration SHALL be copied into another module's image. The prelude's module-table entry SHALL
carry the compiler's prelude version, which names the prelude's contract rather than its text: it
SHALL be bumped when a declaration's shape changes and SHALL be left unchanged by an edit that
changes none, one that adds a declaration included. A runtime's prelude SHALL therefore be accepted by that version and by the
declarations it holds. An emit request SHALL produce the prelude's image when it names the
prelude's identity, and an emit request for every module SHALL include it exactly when some module
of the program references it; the file name an image is written under SHALL be derived from the
identity as for any module and SHALL be valid on every supported platform. A module that references
no prelude declaration SHALL be byte-for-byte what it was before the prelude existed.

#### Scenario: A range expression links against the prelude
- **WHEN** NX source contains `let r() = { 1..5 }`
- **AND** NX IR is emitted for the program
- **THEN** the module table SHALL list the prelude's identity with the compiler's prelude version
- **AND** the body of `r` SHALL be a record construction of `Range` through the prelude's slot with `start`, `end` and `endInclusive`
- **AND** the module's own declaration list SHALL NOT include `Range`

#### Scenario: The prelude image holds the declaration once
- **WHEN** an emit request names the prelude's identity
- **THEN** the emitted image SHALL declare the record `Range` with `start` and `end` typed `object` and `endInclusive` typed `boolean`, and its derived update record and property union

#### Scenario: Every-module emission includes the prelude only when used
- **WHEN** an emit request lists every module of a program in which one module uses a range expression
- **THEN** the emitted images SHALL include the prelude's
- **AND** the same request for a program that uses no prelude declaration SHALL NOT include it

#### Scenario: An unused prelude leaves no trace
- **WHEN** NX IR is emitted for a program that uses no prelude declaration
- **THEN** each image SHALL be identical to the image the same compiler emitted before the prelude existed

#### Scenario: A field typed by `Percentage`
- **WHEN** NX source declares `type Bill = { tax:Percentage }`
- **THEN** the image SHALL type `tax` as `float64` and SHALL NOT list the prelude for it

### Requirement: NX IR encodes iteration over a range as its own node behind a required feature
A `for` whose iterable is a `Range` SHALL be encoded as a `forRange` node, kind `22`, with the
layout of a `for` node — item slot and name, optional index slot and name, iterable, body, and the
optional trailing key that "NX IR encodes a loop's key as a trailing operand behind `keys-v1`"
defines — whose iterable evaluates to a `Range` record. A `for` whose iterable is a sequence SHALL be
encoded as before. A module that contains a `forRange` node SHALL list the required feature
`ranges-v1`, and a module that contains none SHALL NOT, whether or not it constructs a range. The
`explain` text of a `forRange` node SHALL read as a `for` over a range. Adding the node kind and the
feature SHALL NOT change the IR schema version.

#### Scenario: A range loop is a `forRange` node
- **WHEN** NX source contains `let squares() = { for i, n in 0..4 { i * i + n } }`
- **AND** NX IR is emitted for the program
- **THEN** the body of `squares` SHALL be a `forRange` node carrying the item `i`, the index `n`, a `Range` construction and the body
- **AND** the module SHALL list `ranges-v1` among its required features

#### Scenario: Building a range without iterating needs no feature
- **WHEN** NX source contains `let r() = { 1..=5 }` and no `for` over a range
- **THEN** the emitted module SHALL NOT list `ranges-v1`

#### Scenario: A list loop is unchanged
- **WHEN** NX source contains `let doubled(items:int+) = { for item in items { item * 2 } }`
- **THEN** the body SHALL be a `for` node and the module SHALL NOT list `ranges-v1`

### Requirement: A range is recognized by shape, and its element type is erased
A consumer of a `forRange` node SHALL recognize its iterable as a range by the value's shape — the
`$type` `Range` and the fields `start`, `end` and `endInclusive` — because a canonical value carries
`$type` as a bare declaration name with no module, and a nominal type carries no type arguments. The
prelude's `Range` SHALL therefore appear in an image with `start` and `end` typed `object`, and
`<Range T=int/>` and `<Range T=float64/>` SHALL be one declaration of one shape.

A `forRange` node SHALL be emitted only for an iterable whose declaration is the prelude's `Range`,
so a `Range` a module declares for itself SHALL NOT be iterated, and a host value SHALL be
normalized against the site's nominal type, which names its declaring module by slot. A host value
of another declaration that carries the same name and shape SHALL be accepted, as one is at any
site whose record name another module also declares.

An item's carrier SHALL be whatever numeric type the evaluating backend binds for the range's
bounds; NX's `int`, `int32` and `int64` SHALL be a distinction the checker draws rather than one an
image records. A backend whose numeric types do not separate them SHALL NOT be required to
reproduce them.

#### Scenario: The prelude's range is one declaration for every element type
- **WHEN** an image constructs `<Range T=int/>` and another constructs `<Range T=float64/>`
- **THEN** both SHALL reference the same prelude declaration, whose `start` and `end` are typed `object`

#### Scenario: A module's own `Range` is not iterated
- **WHEN** a module declares its own record named `Range` with integer `start` and `end` and a boolean `endInclusive`, and a `for` iterates a value of it
- **THEN** the compiler SHALL reject the loop rather than emit a `forRange` node

#### Scenario: The schema version is unchanged
- **WHEN** NX IR is emitted for a program that iterates a range
- **THEN** the image SHALL carry the same schema version as an image for a program without one

### Requirement: NX IR encodes occurrences with one sequence type kind and the presence operators as node kinds
The type table SHALL have one `seq` type kind that carries an occurrence — `?`, `+` or `*` — over an
exactly-one item type, and every type that carries an occurrence in source SHALL be encoded by it.
A property, field, state field or parameter declared `p?:T` SHALL be typed in IR by its read type,
`T?`, and one declared `p?:T+` by `T*`, as `optional-properties` defines the read type, so a runtime
normalizes an omitted field to the empty value without a second flag. The `array` and `nullable`
type kinds and the `null` node kind SHALL stay assigned, so no later kind reuses their numbers, and
a schema-`5` emitter SHALL NOT emit them; a schema-`5` reader that finds one SHALL report the
artifact as malformed. A `seq` type SHALL never have a `seq` item type, since no suffixed type is an
item type.

NX IR SHALL encode the presence operators of `presence-operators` as three node kinds, `exists`
(`x?`), `optionalMember` (`x?.m`) and `coalesce` (`x ?? y`), each newly assigned a number, and
SHALL encode the `{}` match pattern as a pattern form of the match construct. A module whose node
table contains any of the three nodes, or whose match arms contain a `{}` pattern, SHALL list the
required feature `occurrence-v1`, so a runtime that predates the operators refuses the module by
name; a module that contains none SHALL NOT list it, whether or not its type table contains a `seq`
type. There SHALL be no node kind for a `null` value and no node kind for a conditional operator.

An `ir explain` rendering SHALL print a `seq` type by its NX spelling (`string?`, `Person+`,
`object*`), a function type under an occurrence parenthesized, an `exists` node as `x?`, an
`optionalMember` node as `x?.m`, a `coalesce` node as `x ?? y` and the pattern as `{}`, and SHALL
NOT print the words "nullable" or "null" or the `[]` suffix.

#### Scenario: Each occurrence is one seq type
- **WHEN** NX source declares `type Book = { title:string subtitle?:string authors:Person+ tags?:string+ }`
- **AND** NX IR is emitted for the program
- **THEN** the field schema SHALL type `title` as `string`, `subtitle` as `string?`, `authors` as `Person+` and `tags` as `string*`
- **AND** each of `string?`, `Person+` and `string*` SHALL be a `seq` type entry written once in the type table
- **AND** the explained text SHALL show those spellings

#### Scenario: The retired kinds are not emitted
- **WHEN** NX IR is emitted for any program of the conformance corpus
- **THEN** no type entry SHALL use the `array` or `nullable` type kind and no node SHALL use the `null` node kind
- **AND** a hand-built schema-`5` image containing one of them SHALL be refused as malformed

#### Scenario: The presence operators are nodes behind a feature
- **WHEN** NX source contains `type Book = { author?:Person } let byline(b:Book): string = { if b.author? { b.author.name } else { b.author?.name ?? "anonymous" } }`
- **AND** NX IR is emitted for the program
- **THEN** the condition SHALL be an `exists` node over the `author` member access
- **AND** the `else` branch SHALL be a `coalesce` node whose left operand is an `optionalMember` node naming `name`
- **AND** the module SHALL list `occurrence-v1` among its required features
- **AND** the explained text SHALL show `b.author?`, `b.author?.name` and `?? "anonymous"`

#### Scenario: The empty pattern is a pattern form
- **WHEN** NX source contains `let f(o?:int): int = { if o is { {} => 0 else => o } }`
- **AND** NX IR is emitted for the program
- **THEN** the match construct SHALL carry an arm whose pattern is the `{}` pattern
- **AND** the module SHALL list `occurrence-v1`

#### Scenario: A program without the operators lists no feature
- **WHEN** NX source declares `type Book = { subtitle?:string tags:string+ }` and neither tests presence, steps through an optional nor writes a fallback or a `{}` pattern
- **AND** NX IR is emitted for the program
- **THEN** the required feature list SHALL NOT name `occurrence-v1`
- **AND** the type table SHALL still contain the `seq` types `string?` and `string+`

### Requirement: NX IR carries the result type of a function and a value
A function declaration SHALL carry its declared result type, and a value declaration its declared
type, each absent when the source declares none. A runtime SHALL normalize a function's result and
a value's initializer to that type as it normalizes an argument at a parameter, so every engine agrees: `let g(): int+ = { 5 }` returns `[5]`, and a one-item sequence returned where `int?`
is declared is its item. Without a declared type the result SHALL be the body's value as it is.

A function declaration SHALL also carry result flags whose bit 0 is set when its result type,
declared or inferred, is a standalone `T?`. An entry call — a host evaluating the function, by
name or through a function value — SHALL then return an empty result to the host as `null`, as
`occurrence-types` requires; inside the program the empty value SHALL stay the empty array. An
`ir explain` rendering SHALL print a declared type as `: T` after the parameters and the flag as
`(optional result)`.

#### Scenario: A declared result is normalized in every engine
- **WHEN** NX source contains `let g(): int+ = { 5 }`, `let h(o?:int): int? = { for x in o { x } }`, `let k(xs?:int+): int+ = { xs ?? 5 }` and `type Ints = int+ let fives: Ints = { 5 }`
- **AND** the Rust IR runtime, the TypeScript IR runtime and generated JavaScript each evaluate `g()`, `h(1)`, `k({})` and `fives`
- **THEN** every engine SHALL give `[5]`, `1`, `[5]` and `[5]`

#### Scenario: An empty optional result is null at the host
- **WHEN** NX source contains `let maybe(): string? = { if false { "a" } }` and `let inferred() = { if false { 1 } }`
- **AND** NX IR is emitted for the program
- **THEN** both function declarations SHALL set the optional-result flag and only `maybe` SHALL carry a declared result type
- **AND** `evaluateFunction` in the NX IR runtime SHALL return `null` for each
- **AND** the explained text SHALL show `function maybe(): string? (optional result) =` and `function inferred() (optional result) =`

### Requirement: NX IR leaves a parameter a call omits to the function
A function declaration SHALL carry each parameter's default as a node of the function's own frame,
absent when the parameter has none, emitted with the parameters before it bound so that it reads
them through their slots. A call node SHALL carry its arguments by position, where an absent
argument is a parameter the call left out, and the argument list MAY stop before the trailing
parameters it leaves out. A runtime SHALL fill each parameter a call leaves out in the callee: the
default, evaluated in the callee's frame after the parameters before it and normalized to the
parameter's type, or the empty value when the parameter is optional; a required parameter left
out SHALL be refused, naming it. The caller's image SHALL NOT contain the default, so a program
linked against a newer library receives that library's defaults. An `ir explain` rendering SHALL
print a default as `name: T = <node>` and an absent argument as `_`.

#### Scenario: A default travels with the function and a call leaves the parameter out
- **WHEN** NX source contains `let f(a:int, b:int = { a + 1 }, c?:int) = { a }` and `let r() = { <f a=1 c=2 /> }`
- **AND** NX IR is emitted for the program
- **THEN** `f`'s second parameter SHALL carry a default node and its first and third none
- **AND** the call in `r` SHALL carry three arguments, the second absent
- **AND** the explained text SHALL show `function f(a: int, b: int = (a add 1), c?: int)` and `f(1, _, 2)`

#### Scenario: Every engine fills a parameter from the callee's module
- **WHEN** the `parameter-defaults` corpus program is evaluated by the Rust IR runtime, the TypeScript IR runtime and generated JavaScript
- **THEN** every engine SHALL give the recorded result for each entrypoint, including a default that reads a value private to the called function's module

### Requirement: NX IR encodes the function reference type
The type table SHALL have a function reference type kind, `anyFunction`, numbered `6`, whose entry
carries one operand, the result type. A prop, field, state field, parameter, result or value typed
`<function ... />: R` in source, written out or reached through an alias, SHALL be typed by that entry in IR: the top type SHALL NOT stand in for it, and a
function type with no parameters SHALL NOT stand in for it. An entry SHALL be written at most once
per result type in a module's type table and referred to by index, like every other type, and an
occurrence over it SHALL be a `seq` entry over it. A module whose type table holds an entry of the
kind SHALL list the required feature `function-reference-type-v1`, so that a runtime that predates
the type refuses the module by name rather than by an unknown kind, and a module without one SHALL
NOT list it. The schema version SHALL remain 5. A reader SHALL validate the entry's layout like any
other kind's: an entry of the kind with no operand, with more than one, or with an operand that is
not a type of the module's table SHALL be malformed. No node kind SHALL change: a function value
bound at such a site SHALL be the `reference` node `function-values` already uses, and a module
that binds one SHALL list `function-values-v1` on the terms that feature already has. The explained form of an artifact
SHALL render the type as `<function ... />: R`, parenthesized under an occurrence.

#### Scenario: A function reference field is typed by the function reference kind
- **WHEN** NX source declares `type AnyFn = <function ... />: object* type Tool = { fn:AnyFn extra?:AnyFn+ }`
- **AND** NX IR is emitted for the program
- **THEN** the field schema for `fn` SHALL be an `anyFunction` type entry whose operand is the `*` occurrence over the `object` primitive
- **AND** the field schema for `extra` SHALL be the `*` occurrence over that same entry
- **AND** the type table SHALL contain that `anyFunction` entry once
- **AND** the explained text SHALL show the types as `<function ... />: object*` and `(<function ... />: object*)*`

#### Scenario: A stated result is the entry's operand
- **WHEN** NX IR is emitted for `type Args = { q:string } type Tool = { build: <function ... />: Args any: <function ... />: object* }`
- **THEN** the type table SHALL hold two `anyFunction` entries, one whose operand is the nominal type `Args` and one whose operand is `object*`
- **AND** the explained text SHALL show `build` as `<function ... />: Args`

#### Scenario: A module that uses the type lists its feature
- **WHEN** NX IR is emitted for `type Tool = { fn: <function ... />: object* } let double(n:int): int = {n * 2} let root() = <Tool fn={double} />`
- **THEN** the required feature list SHALL name `function-reference-type-v1`
- **AND** SHALL name `function-values-v1`, because `double` is referenced as a value
- **AND** the `fn` property in `root` SHALL be a `reference` node naming `double`

#### Scenario: A module that does not use the type lists nothing new
- **WHEN** NX IR is emitted for a program that declares function types with stated parameters and binds functions to them but never writes `...`
- **THEN** the artifact SHALL be byte-for-byte what it was before the type existed

#### Scenario: A reader refuses a malformed entry
- **WHEN** an image's type table holds an entry of kind `6` with no operand, with two operands, or with an operand that indexes past the type table
- **THEN** every reader SHALL refuse the image with a diagnostic rather than reading it

#### Scenario: The conformance corpus covers the function reference type
- **WHEN** the conformance corpus is inspected
- **THEN** it SHALL contain a program that declares a record with a field typed `<function ... />: object*`, an optional one, one under `+`, and a field typed `<function ... />: R` for a record type `R`, binds functions of unlike signatures to them, passes a function reference value through a parameter and a result, compares two such values, and reads such a field's default
- **AND** the recorded results SHALL show the `Function` record for each rendered value

### Requirement: NX IR evaluation cost is counted in operations
The cost of evaluating NX IR SHALL be counted in operations, and the count SHALL be a function of
the linked images and the values the host supplies: two runtimes that evaluate the same images with the same input and produce the same
result SHALL count the same number of operations, in the same order. Operations SHALL be counted for the value-evaluation APIs only: a session of
`reactive-runtime` counts fuel and meter events instead. The format's documentation SHALL state the
rules, which are:

- Evaluating a node costs one operation, charged before any of the node's children is evaluated.
  A node is charged every time it is evaluated: a loop body once per iteration, a parameter's
  default each time a call leaves the parameter out, a field's default each time a construction
  leaves the field out, a state field's default each time it is evaluated, a value's initializer
  each time a `reference` node evaluates it rather than reusing its result, and an action handler's
  body each time a dispatch runs it.
- Testing one pattern of an `ifIs` arm costs one operation for the pattern's node, whether the
  runtime evaluates that node or, for a pattern that names a union case with fields, reads the
  case it names. A pattern that is not tested because an earlier pattern of its arm matched costs
  nothing.
- The callee of a `call` or `namedCall` costs one operation for its node, whether the runtime
  evaluates that node or, for a `reference` to a function, resolves the function in place.
- Placing one item in a sequence a node builds costs one operation, charged as the item is placed,
  after the child that produced it has been evaluated. The sequences a node builds are the value of
  an `array` node, the value of a `for` or `forRange` node, and the content list of a `record`,
  `unionCase`, `element` or `component` node. A child whose value is itself a sequence places each
  of its items; a child whose value is empty places none. A `for` whose iterable is one item
  rather than a sequence yields its body's value as it stands, builds no sequence and so places
  nothing. A call that binds a sequence to a content parameter builds the list anew, an item that
  is itself a sequence contributing its items, before the list is checked against the parameter's
  type: each item of the argument costs one, or, when it is itself a sequence of several items,
  one for each item it contributes. An item that is empty contributes nothing and costs one.
- Producing the string of a `binary` node with the `concat` operator costs one operation for every
  64 UTF-16 code units of that string, rounded down, charged after both operands have been
  evaluated and before the string is produced.
- Checking a value against a declared type costs one operation for each value checked against a
  type that is not a sequence type, charged before that value is checked. A sequence type costs
  nothing itself: each item is checked against the item type, and no items cost nothing. A
  sequence of one item that reaches a type that is not a sequence type is read as its item, and
  costs the one check of that item. A record, or a union case with fields, costs one and then the
  check of each field value against the field's type, a default the check fills in included,
  after the nodes of the default have been charged as any nodes are; a field that is left out and
  has no default is not checked. A value at the type `object` is one value whatever it holds. The
  checks are the ones evaluation makes: an argument or a default against its parameter, a
  function's result against its declared result type, a value declaration's value against its
  declared type, each field of a `record`, `unionCase` or `component` construction against the
  field's type, and every value the host supplies to a typed site.
- Comparing two values costs one operation for the pair, charged before they are compared, for
  the `eq` and `ne` operators, for a pattern matched by equality, and for each field the `diff`
  intrinsic compares, a field one record does not hold comparing as the empty value. A pattern is
  matched by equality unless the pattern or the scrutinee is the empty value, or both are records
  and the pattern names a type; those are decided by emptiness or by the type name and compare
  nothing. An integer outside JavaScript's safe range, in a runtime that holds one, is an integer
  for this rule as any other is: a pattern that is one is matched by equality, and the comparison
  is paid for. Beyond the pair:
  - two sequences of one length compare their items pair by pair, in order, up to and including
    the first pair that differs; the pairs after it are not compared and cost nothing;
  - a sequence of one item and a value that is not a sequence compare the item with the value;
  - two records cost one more for every 64 UTF-16 code units of the shorter of their type names
    when both have one, and two records of different types compare nothing further. Two records
    of one type are lined up by field name: every field name either of them holds costs one more
    for every 64 code units, for each record that holds it; a name both hold compares the pair of
    its values; and a name only one holds costs one operation. A record holds a field when it
    stores a value for it: an optional field that was left out or is empty is not held, and a
    field an update record clears is;
  - two action handlers made by one node that captured as many slots compare their captured
    values slot by slot, in order, up to and including the first slot that differs. A handler
    captures the slots its node reads, as they stood when it was made, held in ascending slot
    index, which is the order they are compared in, and a slot that was not bound then compares only
    with another that was not;
  - two strings cost one more for every 64 UTF-16 code units of the shorter, rounded down.

  The items of a sequence and the slots of a frame are in one order in every runtime, so a
  comparison that stops at the first difference among them costs the same everywhere. The fields
  of a record are not: every pair of field values two records line up is compared, and every name
  counted, whether or not an earlier one already differed, so that the cost of a comparison
  depends on the two values and not on the order a runtime holds a record's fields in. The result of a comparison SHALL NOT depend on whether a
  budget is set, nor on whether the two values are held as one.
- Writing a value for the host costs one operation for each value written, charged before it is
  written, because every value takes a place in what is written: a sequence is one, the empty
  value included, and then its items; a record is one, and one more for every 64 UTF-16 code
  units of its type name and of each field name, and then its field values; a function value and
  an action handler are one each; and a string is one and one more for every 64 UTF-16 code
  units, rounded down. Only a value the runtime itself made is a function value or an action
  handler: a record a host passes that has the type name or the internal marking of one is a
  record, entered and paid for like any other. So is the record canonical JSON spells an integer
  outside JavaScript's safe range with: at `object`, where no type says what it is, no runtime
  takes it for a number. A `null` inside a value the host passed at the type `object` is the empty
  value: one value where it is written, and one item where a list that holds it is bound to a
  content parameter. Every value an evaluation returns is written: a function's
  result, a descriptor, rendered output, each effect, and component state. A value held once and
  reached from several places is written once for each place.

A node that is not evaluated SHALL cost nothing: the branch a conditional does not take, the right
operand of an `and`, `or` or `coalesce` that the left operand decides, the body of an action
handler when the handler is created, and the key of a `for` or `forRange` node, which the
value-evaluation APIs never evaluate, since they evaluate the node only for its value, as
`add-type-keys` states. A
keyed program's operation counts, and the corpus `operations.json` that records them, SHALL be those
of the same program without keys. A session evaluates and charges keys as `reactive-runtime` states,
in fuel and `key` events. Work a runtime does that is none of the above — preparing and
linking images, reading the host's input before it is checked, an update intrinsic's own work
apart from the comparisons of `diff`, collecting a dispatch's effects, and assigning handler
tokens — SHALL cost nothing, and SHALL NOT
grow with the size of a value, as it is held or as it unfolds when walked as a tree: a runtime
that walks a value for a purpose of its own SHALL visit a value reached from several places once,
and SHALL NOT walk again what an evaluation did not change.

A runtime MAY offer the host a budget of operations. A runtime that does SHALL charge by these
rules and SHALL fail an evaluation at the first charge that would take the count above the budget,
without performing the operation charged. The failure SHALL name the declaration the charge
belongs to: for a node, an item placed, a `concat` or a comparison, the declaration the node
belongs to, with the node's span when the image carries its debug section; for a check against a
type, the declaration whose parameter, result, field or value the check is for, which for a field
of an update record is the update record; for an item bound to a content parameter, the function
called; and for a value written for the host, the function or component the call evaluated. The
last three carry no span.

#### Scenario: A straight-line function pays for its arguments, its nodes and its result
- **WHEN** an image of `let add(a:int, b:int) = { a + b }` is evaluated at entrypoint `add` with `1` and `2`
- **THEN** the evaluation SHALL cost six operations: two for the arguments checked against `int`,
  three for the `binary` node and its two `slot` operands, and one for the number written

#### Scenario: A loop pays for its body and for its items
- **WHEN** an image of `let root() = { for i in 0..4 { i * i } }` is evaluated at entrypoint `root`
- **THEN** the evaluation SHALL cost one operation for the `forRange` node, seven for evaluating
  its iterable once (the `record` node of the `Range`, its three literals and the three fields
  checked), three for each of the four evaluations of the body, four for the four items placed in
  the result, and five for the list and its four numbers written: 29 in all

#### Scenario: A loop's key costs no operations
- **WHEN** an image of `let root() = { for i in 0..4 key i { i * i } }` is evaluated at entrypoint
  `root`
- **THEN** the evaluation SHALL cost 29 operations, as the same loop without `key i` does

#### Scenario: An untaken branch costs nothing
- **WHEN** an image of `let pick(flag:boolean) = { if flag { 1 } else { for i in 0..1000 { i } } }` is evaluated with `true`
- **THEN** the evaluation SHALL cost eight operations: the argument checked, the `if` node, the
  `slot` node, the `array` node the then-branch `{ 1 }` is emitted as, its literal, the one item
  placed, and the one-item list and its number written

#### Scenario: A call pays for its callee however it is resolved
- **WHEN** an image of `let one() = { 1 }` and `let root() = { one() }` is evaluated at entrypoint `root`
- **THEN** the evaluation SHALL cost four operations: the `call` node, its `reference` callee, the
  literal that is the body of `one`, and the number written

#### Scenario: A spliced list pays for every item it places
- **WHEN** a function takes `xs:int+` and its body is the list `{ xs xs }`
- **AND** it is evaluated with a list of 500 integers
- **THEN** the evaluation SHALL cost 500 operations for the items of the argument checked, one for
  the `array` node, two for the two `slot` nodes, one thousand for the items placed, and 1,001
  for the list and its items written: 2,504 in all

#### Scenario: A long concatenation pays for its length
- **WHEN** a function concatenates two strings of 1,000 UTF-16 code units each
- **THEN** the `concat` SHALL cost one operation for its node and 31 for the 2,000 code units of
  its result, besides the cost of its operands
- **AND** writing the result for the host SHALL cost 32: one for the string and 31 for its length

#### Scenario: A host value is checked and written value by value
- **WHEN** a host passes a list of 10,000 integers to a function `let same(xs:int+) = { xs }`
- **THEN** the evaluation SHALL cost 20,002 operations: 10,000 for the items checked against
  `int`, one for the `slot` node, and 10,001 for the list and its items written

#### Scenario: A check against a type visits every value of a record
- **WHEN** an image of `type Point = { x:int y:int }` and `let sum(p:Point): int = { p.x + p.y }` evaluates `sum(<Point x={1} y={2} />)`
- **THEN** building the record SHALL cost two operations for its two fields checked, besides its nodes
- **AND** passing it to `sum` SHALL cost three: one for the record and one for each field
- **AND** the result of `sum` SHALL cost one, checked against `int`

#### Scenario: A comparison costs every pair it lines up
- **WHEN** an image evaluates `<Point x={1} y={2} /> == <Point x={3} y={2} />`
- **THEN** the comparison SHALL cost three operations: one for the two records and one for each
  pair of fields, the second although the first already differs

#### Scenario: Two lists are compared up to the first pair that differs
- **WHEN** two lists of 100,000 integers that differ in their first item are compared
- **THEN** the comparison SHALL cost two operations: the pair of lists and the first pair of items
- **AND** two equal lists of three integers SHALL cost four, and two lists of different lengths one

#### Scenario: Records inside a list are compared to the end
- **WHEN** a list whose first item is `{ "a": 1, "b": 2 }` is compared with one whose first item is `{ "a": 9, "b": 9 }`
- **THEN** the comparison SHALL cost four operations: the pair of lists, the pair of records, and both pairs of fields, and no later item SHALL be compared

#### Scenario: A comparison of strings costs their length
- **WHEN** an image compares two strings of 1,000 UTF-16 code units each
- **THEN** the comparison SHALL cost 16 operations: one for the pair and 15 for the code units
- **AND** comparing one of them with a string of 63 code units SHALL cost one

#### Scenario: A value held twice is written twice
- **WHEN** a function takes `p:Point` and returns the list `{ p p }`
- **THEN** writing its result for the host SHALL cost seven operations: one for the list and three for each of the two records

#### Scenario: A list bound to a content parameter is placed again at every call
- **WHEN** a function `let ignore(content c:object): int = { 1 }` is called with a list of 100 integers the host passed at `object`
- **THEN** the call SHALL cost 100 operations for the items bound, besides its nodes and the two checks of the list and the result
- **AND** 16,000 such calls with a list of 20,000 SHALL be refused by a budget of one hundred thousand, naming `ignore` and carrying no span

#### Scenario: A one-item sequence at a single-value type is one check
- **WHEN** a function `let f(x:int) = { x }` is called with the one-item list `{ 5 }`
- **THEN** checking the argument SHALL cost one operation, not two

#### Scenario: A field left out with no default is not checked
- **WHEN** an image of `type Opt = { a:int = 1 b?:int c?:string }` evaluates `<Opt c="q" />`
- **THEN** building the record SHALL cost two operations for fields checked, the default of `a` and `c`, and none for `b`

#### Scenario: A pattern decided by emptiness or by type compares nothing
- **WHEN** an `ifIs` tests the empty pattern against the number 4, or a pattern that names a union case with fields against a record
- **THEN** testing the pattern SHALL cost one operation for its node and none for a comparison

#### Scenario: Two records compare the fields they hold
- **WHEN** an image evaluates `<Opt c="q" /> == <Opt c="q" />`
- **THEN** the comparison SHALL cost three operations: the pair of records and the pairs of `a` and of `c`, and none for `b`, which neither holds

#### Scenario: A name only one record holds costs one
- **WHEN** a host passes `{ "a": 1, "b": 2 }` and `{ "a": 1, "c": 2 }` at `object` and they are compared
- **THEN** the comparison SHALL cost four operations: the pair of records, the pair of values under `a`, and one for each of `b` and `c`
- **AND** comparing `{ "a": 1 }` with `{ "a": 1, "b": 2 }`, in either order, SHALL cost three

#### Scenario: A wide record is not compared for the price of one operation
- **WHEN** a host passes an object of 8,000 fields at `object` and it is compared with `{ "x": 1 }`, in either order
- **THEN** the comparison SHALL cost more than 8,000 operations
- **AND** 16,000 such comparisons SHALL be refused by a budget of one hundred thousand

#### Scenario: Records of different types compare nothing further
- **WHEN** a record of type `A` with two fields is compared with a record of type `B`
- **THEN** the comparison SHALL cost one operation

#### Scenario: Every item bound to a content parameter costs one
- **WHEN** a host passes the list `[null]` at `object` and it is bound to a content parameter
- **THEN** binding it SHALL cost one operation, `[1, null]` two, `[[null, null], 1]` three, and `[[], [], [1, 2, 3]]` five

#### Scenario: Two handlers compare what they captured
- **WHEN** two action handlers made by one node that reads two slots, both bound, are compared
- **THEN** the comparison SHALL cost three operations when they captured equal values: the pair of handlers and each pair of captured values
- **AND** SHALL cost two when the values in their first slot differ, whether or not those in the second differ too

#### Scenario: A comparison gives one result with or without a budget
- **WHEN** a record that holds a NaN is compared with itself
- **THEN** the result SHALL be `false` under any budget and under none, in every runtime

#### Scenario: A name the host supplied costs its length
- **WHEN** a host passes, at `object`, an object whose one key is 1,048,576 UTF-16 code units long, and a function returns it 20 times in a list
- **THEN** writing the result SHALL cost one operation for the list and 20 times 16,386: one for each object, 16,384 for its key, and one for its value

#### Scenario: Text a host puts in a form the runtime gives a meaning to costs its length
- **WHEN** a host passes, at `object`, `{ "$type": "nx.int", "value": <a string of 1,048,576 UTF-16 code units> }`, or an object with the type name or the internal marking of an action handler or a function value that holds such a string, and a function returns it 20 times in a list
- **THEN** writing the result SHALL cost more than 20 times 16,384 operations in every runtime
- **AND** comparing the value with itself SHALL cost at least 16,384

#### Scenario: The JSON form of a wide integer is a record at object
- **WHEN** a host passes `{ "$type": "nx.int", "value": "1152921504606846976" }` at `object`
- **THEN** in every runtime it SHALL be written back as that record, for two operations: the record and its string
- **AND** a record of that type name that holds 8,000 further fields SHALL be paid for by its fields where it is written, and compared with a value of another type for one pair
- **AND** in a runtime that holds 64-bit integers, it SHALL NOT be equal to the program's integer 1152921504606846976 and SHALL NOT match it as a pattern, the comparison costing one pair, while that integer passed in the runtime's own form SHALL be equal to it

#### Scenario: A wide integer pattern is matched by equality
- **WHEN** a runtime that holds 64-bit integers matches a value of 1152921504606846977 against the pattern 1152921504606846976
- **THEN** the pattern SHALL NOT match
- **AND** testing it SHALL cost the pattern and one pair compared, as a pattern of 1 against a value of 2 does

#### Scenario: An empty value written is one value
- **WHEN** a host passes `{ "a": null, "b": [null, null], "c": [] }` to `let passObject(o:object): object = { o }`
- **THEN** the evaluation SHALL cost nine operations: the argument and the result checked, the `slot` node, and six values written, which are the record, the empty value under `a`, the list under `b` and its two empty items, and the empty list under `c`

#### Scenario: A value made of empty values costs its length each time it is written
- **WHEN** a host passes, at `object`, an object holding a list of 20,000 `null`s, and a function returns it 500 times in a list
- **THEN** each copy written SHALL cost 20,002 operations, and the evaluation SHALL be refused by a budget of one hundred thousand

#### Scenario: A value held and never walked costs nothing more
- **WHEN** a function builds an element that holds one value in two properties, forty levels deep, and returns a number
- **THEN** the evaluation SHALL cost what building it costs, a few hundred operations
- **AND** the same value compared with another like it, or returned to the host, SHALL be refused
  by a budget of one hundred thousand, since walked as a tree it is 2^40 values

#### Scenario: A value read twice is evaluated once
- **WHEN** both runtimes evaluate `let pair() = { [palette.size, palette.size] }`, where
  `palette` is a top-level value that reads no environment value
- **THEN** both SHALL charge `palette`'s initializer and its type check once, and one operation for
  each `reference` node

### Requirement: The conformance corpus records operation counts
Every program of the conformance corpus SHALL record, beside its expected results, the operation
count of each entrypoint it names and, for each lifecycle it names, the operation count of
initialization and of each dispatched batch, where a batch's count covers every handler the batch
runs and the render that follows. The regeneration command that writes the expected results SHALL
write the counts in the same run. Every runtime that offers an operation budget SHALL check, for
each recorded count, that the evaluation succeeds with its recorded result under a budget equal to
the count and fails with the resource-limit diagnostic under a budget one less. The corpus SHALL
hold at least one entrypoint for each charging rule: an `ifIs` whose arm tests more than one
pattern, a call whose callee is a function `reference` and one through a function value, a
sequence built by splicing a list, a `for`, a `forRange`, a content list, a `concat` whose
result is at least 64 UTF-16 code units long, a record checked against its type as an argument, a
comparison of two records that differ in their first field, a comparison of two lists that differ
in their first item, a comparison of two handlers of one node whose captured values differ in the
first slot and in a later one, a comparison of two strings of at least 64 UTF-16 code units, a
result that holds one record in two places, a list bound to a content parameter, and a comparison
of a constructed record with one `apply` returned from a constructed update record. For each of those entrypoints the corpus SHALL
also record a budget below its count together with the declaration and the span of the diagnostic
that budget produces, and every runtime that offers an operation budget SHALL check that it fails
there.

#### Scenario: A recorded count is exact
- **WHEN** a runtime evaluates a corpus entrypoint under a budget equal to its recorded count
- **THEN** the evaluation SHALL yield the recorded result
- **AND** the same evaluation under a budget one less SHALL fail with `nx-ir-resource-limit`

#### Scenario: A lifecycle step has a count of its own
- **WHEN** a runtime dispatches a batch of a corpus lifecycle under a budget equal to the count
  recorded for that batch
- **THEN** the dispatch SHALL yield the recorded rendered output and effects
- **AND** the same dispatch under a budget one less SHALL fail with `nx-ir-resource-limit`

#### Scenario: A smaller budget stops at the recorded node
- **WHEN** a runtime evaluates a corpus entrypoint, from the image that carries its debug section,
  under a budget the corpus records a failure for
- **THEN** the diagnostic SHALL name the recorded declaration and carry the recorded span

#### Scenario: A change in a runtime's counting is caught
- **WHEN** a runtime is changed so that it charges a node twice, or does not charge an item it
  places in a sequence
- **THEN** that runtime's corpus test SHALL fail naming the program and the entrypoint

#### Scenario: Counts are regenerated with the results
- **WHEN** the corpus is regenerated after an intended change to the emitter
- **THEN** the operation counts SHALL be rewritten by the same command
- **AND** a count that changed SHALL appear in the diff as a changed number beside its entrypoint

### Requirement: A call's host input has a size
The input of one call of an evaluation API SHALL have a size that depends on the values the host
supplies alone, so that every runtime measures the same input alike. The size SHALL be the sum of
the sizes of those values, each measured as the cost model measures a value written for the host:
one for each value, a sequence, the empty value and a `null` included, and one more for every 64
UTF-16 code units, rounded down, of a string, of a record's type name and of each field name. The
values a host supplies are: each positional argument of a function; the arguments of a call by
name, measured together as one record; the function record such a call names; the props of a
component, measured as one record; each content item; a state the host passes in, measured as one
record; each entry of a dispatched batch; and a state patch, measured as one record. A component
instance, and the parent instance a host names when it initializes a child, SHALL NOT be input:
the runtime produced them. A helper that takes no runtime options and evaluates no program code,
as the update helpers do, has no input in this sense. The size SHALL be measured before any value
is checked against a type, and SHALL NOT depend on the types the values reach.

Where a host can spell one input in more than one way, or the forms two runtimes are given differ,
the size SHALL be the same:

- An integer is one value, a 64-bit integer the Rust runtime is given included. The record
  canonical JSON spells an integer outside the safe range with,
  `{ "$type": "nx.int", "value": "<digits>" }`, is a record to every runtime where a host passes
  it, and is measured as one: the record, its string, and the string's length.
- The arguments of a call by name and the props of a component, when the host leaves them out,
  are measured as an empty record: their size is one. A state the host does not pass is not input.
- A member named `$type` that holds a string is the type name of the record or the map it is in,
  and counts its length alone. A `$type` member that holds anything else is a field like any other.
- An element of the list of positional arguments that is undefined, or a hole in that list, is
  the empty value: its size is one. A parameter the list does not reach is not input.
- A member of a plain object that is undefined, as a JavaScript host can write one, is not a
  member: neither its name nor a value is counted, so an object measures the same with the member
  set to undefined as with the member left out.
- A value that is not a canonical value is one value and is not read further: in JavaScript,
  anything but `null`, a boolean, a number, a string, an array or a plain object, and an object
  the runtime can tell it made for its own use. An object that only carries the marking of one,
  as a value read from JSON can, is a plain object and is measured as one. A runtime that can be
  given a value that is not canonical refuses it when it reads the input, as *A host value is a
  canonical value in the host's own form* requires, but for an object it made for its own use;
  the measure counts one for it first, since the size is taken before any value is read.

A runtime MAY offer the host a limit on the input size. A runtime that does SHALL refuse a call
whose input is larger than the limit before it evaluates anything, and SHALL stop measuring as
soon as the size passes the limit. For input that is plain data, the work of measuring SHALL then
be bounded by the limit and, at most once in a call, by the number of members of the one record at
which the limit is passed, whose names a runtime may have to list before it reads any of them. A
member that is undefined is listed and not counted, so the work is bounded by the number of those
as well; a value read from JSON has none. The
text a runtime reads in order to refuse a call SHALL be bounded by a fixed multiple of the limit:
a string, a type name or a field name far longer than the limit allows SHALL be refused from its
length, without its contents being read. The limit SHALL be separate from the operation budget: measuring
the input SHALL charge no operation, and a limit SHALL NOT change what an evaluation costs.

#### Scenario: A list is its items and itself
- **WHEN** a host passes a list of 1,000 integers as the one argument of a function
- **THEN** the input size of the call SHALL be 1,001

#### Scenario: Props are measured as one record
- **WHEN** a host initializes a component with the props `{ "title": "Home", "count": 3 }`
- **THEN** the input size of the call SHALL be three: the record and its two values

#### Scenario: Props left out are an empty record
- **WHEN** one host initializes a component with no props and another with the props `{}`
- **THEN** the input size of each call SHALL be one

#### Scenario: Text costs its length
- **WHEN** a host passes a string of 6,400 UTF-16 code units
- **THEN** its size SHALL be 101: one for the value and 100 for its length

#### Scenario: A name costs its length
- **WHEN** a host passes an object whose one field name is 1,048,576 UTF-16 code units long and whose value is a number
- **THEN** its size SHALL be 16,386: the object, 16,384 for the name, and the number

#### Scenario: The JSON form of a wide integer is measured as the record it is
- **WHEN** a host passes `{ "$type": "nx.int", "value": "9007199254740993" }`
- **THEN** its size SHALL be two in every runtime: the record and its string
- **AND** a list of two of them SHALL have the size five
- **AND** the same integer passed to the Rust runtime as a 64-bit integer SHALL have the size one

#### Scenario: Text in the form of a wide integer is counted
- **WHEN** a host passes `{ "$type": "nx.int", "value": <a string of 1,048,576 UTF-16 code units> }`
- **THEN** its size SHALL be 16,386 in every runtime

#### Scenario: An object that only looks like the runtime's own is measured
- **WHEN** a JavaScript host passes an object read from JSON that carries the marking the runtime gives an action handler and holds a string of 1,048,576 code units
- **THEN** its size SHALL be more than 16,384: it is a plain object, and what it holds is measured

#### Scenario: A type name among props is a type name
- **WHEN** a host passes the props `{ "$type": "Card", "title": "Home" }`
- **THEN** the input size SHALL be two: the record and the title

#### Scenario: An instance is not input
- **WHEN** a host dispatches a batch of one entry against an instance whose state holds 50,000 values
- **THEN** the input size of the call SHALL be the size of the one entry

#### Scenario: A limit costs no operations
- **WHEN** an evaluation costs `n` operations with no input limit
- **THEN** it SHALL cost `n` operations under any input limit its input fits

#### Scenario: A long string is refused without being read
- **WHEN** a host passes a string of 64 million code units under an input limit of 1,000
- **THEN** the call SHALL be refused for its input
- **AND** the runtime SHALL NOT have read the string's contents to refuse it

#### Scenario: An undefined member is not counted
- **WHEN** a JavaScript host measures `{ a: 1, b: undefined }` and `{ a: 1 }`
- **THEN** the two sizes SHALL be equal
- **AND** an object of one member and a thousand members that are undefined SHALL be within a
  limit that the object of the one member is within

### Requirement: A runtime that reports what a call used reports the cost model's numbers
A runtime MAY report to the host what one call of an evaluation API used. A runtime that does SHALL
report the cost model's numbers and no others. The operations it reports for a call that succeeds
SHALL be the call's operation count: the least budget under which the call succeeds. For a call
that fails, they SHALL be the operations charged before the failure; a charge the budget refused
is not among them, so the number is no more than the budget and is the same in every runtime. The input size it reports SHALL be the input size of the call as this format defines it.
A runtime SHALL report operations only for a call that ran under an operation budget and an input
size only for a call that ran under an input limit, so that a host that sets neither pays for no
counting, and reporting SHALL NOT change what a call costs or returns. A runtime that offers an
input limit SHALL also let a host measure one value as the limit measures it, without a call, so
that a host can hold a part of what it passes to a number of its own. A value measured alone has
the size it adds to a call that is given it as one of the values a host supplies; a list of
positional arguments, of content or of batch entries, measured as one value, is one more than its
entries add to a call, since a call counts the entries and not the list.

#### Scenario: The operations reported are the count
- **WHEN** a call costs `n` operations and is run under a budget of `n` or more with a report asked for
- **THEN** the report SHALL say `n` operations in every runtime

#### Scenario: A failed call reports what it used
- **WHEN** a call fails for its operation budget
- **THEN** the report SHALL say no more operations than the budget

#### Scenario: A refused charge is not reported
- **WHEN** a call under a budget of 10 has been charged 5 operations and its next charge, 31 for a concatenation, is refused
- **THEN** the report SHALL say 5 operations in every runtime

#### Scenario: Nothing is counted for the report alone
- **WHEN** a call runs with a report asked for and no operation budget
- **THEN** the report SHALL carry no operations
- **AND** the call SHALL do no counting it would not have done without the report

#### Scenario: One value is measured as the limit measures it
- **WHEN** a host measures `{ "title": "Home", "count": 3 }` by itself
- **THEN** the size SHALL be three, the size that value has as the props of a call

### Requirement: The conformance corpus evaluates entrypoints with arguments
The conformance corpus SHALL be able to evaluate a function entrypoint with arguments.
A corpus program MAY name, for a function entrypoint, the arguments to evaluate it with, written as
canonical values, together with a case name, and MAY name several cases of one function. An
entrypoint with arguments SHALL have a case name; one without SHALL have none and keeps the key it
has today. The expected results, the operation counts and the recorded failures SHALL be kept for
each case, keyed by the entrypoint and the case name. A corpus program MAY ask for input sizes to
be recorded; the input size of each of its cases, and of each of its lifecycles' initialization
and batches, SHALL then be recorded beside the operation counts. Every supported runtime SHALL
evaluate each case with its arguments and check its result, its operation count and its recorded
failures as it does for an entrypoint without arguments, and every runtime that offers an input
limit SHALL check each recorded input size: the call SHALL proceed under a limit equal to the size
and SHALL be refused under a limit one less. The regeneration command that writes the expected
results SHALL write these in the same run.

The corpus SHALL hold cases for the host values an entrypoint without arguments cannot supply: a
list at a parameter with a sequence type, a value at `object`, a string of at least 64 UTF-16 code
units, an object with a field name of at least 64 code units, two objects of one type that each
hold a name the other does not, a list bound to a content parameter, two lists that differ in
their first item, and the record canonical JSON spells an integer outside the safe range with, at
`object`; and a lifecycle with props and batches whose input sizes are recorded. A corpus
case SHALL use only arguments that every supported runtime treats alike, spelled alike in each:
each accepts them and gives the same result, or, for a case the program marks as one that fails,
each fails the call with the same diagnostic. The kinds of input the corpus cannot express
(arguments by name, content, a state the host passes in and a state patch) SHALL be checked in
each runtime's own tests against the sizes the format's documentation works out, the same numbers
in every runtime.

A corpus program MAY mark a case as one that fails. The expected files SHALL then hold, in place
of the case's result, the code of the diagnostic the call fails with and the argument the
diagnostic names, or that it names none, as the Rust IR runtime reports them, and SHALL hold no
operation count, no failure under a smaller budget and no input size for the case: those say what
a call that succeeds costs. Every supported runtime SHALL evaluate each such case from the image
with its debug section and from the one without, and SHALL check that the call fails with the
recorded code and names the recorded argument, or none where none is recorded. A case marked as
one that fails and that succeeds, and a case not so marked that fails, SHALL fail the corpus
tests, the regeneration command included, so that a case never turns from a result into a recorded
failure without its program saying so. The corpus SHALL hold a failing case for each of: a value
of the wrong type; a record with a wrong field three levels down; a required parameter given no
argument; a `Function` record that names no function; a record that fits and whose field default
divides by zero; arguments that fit followed by a division by zero in the body; a record that
fits and whose field default fails with a code a failure in an argument can have; and a parameter
the call gives nothing for whose default fails with such a code. The first four SHALL be recorded
with the argument they name and the rest with none. The last two are what hold a runtime to
telling a default's failure from an argument's by where it was raised: a runtime that went by the
diagnostic's code alone would name an argument for them.

Wherever a runtime checks that a case fails under an operation budget below its count, or under an
input limit below its input size, it SHALL also check that the diagnostic names no argument. The
corpus SHALL hold a case whose recorded failure under a smaller budget is reached while its
argument is checked.

#### Scenario: A case is evaluated with its arguments
- **WHEN** a corpus program names an entrypoint with the arguments `[[1, 2, 3]]` and the case name `three`
- **THEN** every runtime SHALL evaluate the function with that list as its one argument
- **AND** SHALL compare the result, the operation count and the recorded failures kept under the entrypoint and `three`

#### Scenario: Two cases of one function are kept apart
- **WHEN** a corpus program names one function twice with different arguments and case names
- **THEN** the expected results SHALL hold one entry for each case
- **AND** a difference in either SHALL fail naming the program, the entrypoint and the case

#### Scenario: Arguments without a case name are refused
- **WHEN** a corpus program names an entrypoint with arguments and no case name
- **THEN** the corpus tests SHALL fail naming the program and the entrypoint

#### Scenario: A recorded input size is exact
- **WHEN** a runtime evaluates a corpus case, or runs a step of a corpus lifecycle, under an input limit equal to its recorded input size
- **THEN** the call SHALL yield the recorded result
- **AND** the same call under a limit one less SHALL fail with `nx-ir-resource-limit` naming the input limit

#### Scenario: What existing programs expect is unchanged
- **WHEN** the corpus is regenerated after this requirement is implemented
- **THEN** no expected artifact, result, operation count or recorded failure of an existing corpus program SHALL change

#### Scenario: A case that fails is recorded with its code and its argument
- **WHEN** a corpus program marks as failing a case that passes the string `five` to
  `let findPlans(teamSize:int): string`
- **THEN** the expected files SHALL record `nx-ir-boundary-type` and the argument `teamSize` for the
  case, and no result, operation count or input size
- **AND** every runtime SHALL fail the case when its diagnostic has another code, names another
  argument or names none

#### Scenario: A failure that is not in an argument is recorded with none
- **WHEN** a corpus program marks as failing a case whose arguments fit and whose function then
  divides by zero
- **THEN** the expected files SHALL record the diagnostic's code and that it names no argument
- **AND** every runtime SHALL fail the case when its diagnostic names one

#### Scenario: A default that fails with an argument's code is recorded with none
- **WHEN** a corpus program marks as failing a case that passes a record whose field default calls
  a function value the record holds without an argument that function requires, or a case that
  leaves out a parameter whose default makes such a call
- **THEN** the expected files SHALL record `nx-ir-arguments` and that the diagnostic names no
  argument
- **AND** every runtime SHALL fail the case when its diagnostic names the parameter the record was
  passed for, or the parameter that was left out

#### Scenario: A case fails only where its program says so
- **WHEN** a case that is not marked as one that fails is refused by the Rust runtime, or a case
  that is marked succeeds
- **THEN** the corpus tests SHALL fail naming the program and the case, and the regeneration
  command SHALL NOT write expected files for it

#### Scenario: A limit reached while an argument is checked names no argument
- **WHEN** a runtime evaluates a corpus case under a recorded budget that runs out while the case's
  argument is checked, or under an input limit one less than its recorded input size
- **THEN** the call SHALL fail with `nx-ir-resource-limit` and the diagnostic SHALL name no argument

### Requirement: Evaluation cost is validated against generated host values
The repository SHALL hold a deterministic generator of host values and a fixed library of NX
functions and components, the probes, that between them perform on a host value at least these
operations: holding it, passing it through a typed and an untyped parameter, binding it to a
content parameter, comparing it by `eq`, by a pattern and by `diff`, placing it in a sequence,
concatenating it and converting it to text, constructing a record that holds it as a property and
as content, capturing it in an action handler and comparing two such handlers, applying and
merging an update record that holds it, testing its presence, reading a member of it and iterating
over it where it has a type that allows that, receiving it as a prop, as an action's payload and
as an argument by name, storing it in component state and patching that state, and returning it.
An operation a runtime performs on a value that has no probe SHALL be listed with the reason. The
generator SHALL produce, from a seed, values that vary in the dimensions a host controls: the
number of items of a list, the number of fields of an object, the length of a string and of a
name, nesting, empty values and `null`s, integers outside the safe range, lengths just under
and just over 64 UTF-16 code units, and the names a runtime gives a meaning to (the type names of
a wide integer, a function value, an action handler, an action handler invocation and an update
record, and a runtime's internal markings), each with small and with large contents, both in
the members the form defines and in members it does not, and spelled the same for every runtime. The same seed SHALL produce the same cases on every run.

The generator SHALL NOT give a probe a value that the format documents one runtime as refusing
where another accepts it, as a `null` that is a whole argument at `object` and the `nx.int`
record at a typed integer, whatever its digits, are. For every other generated case, every runtime that offers
an operation budget SHALL be run on the same case, and the runtimes SHALL agree on the operation
count and the input size at both of its scales, inputs for which the format documents different
values included, and, at its base scale:

- on the result, except where the format documents that they compute different values for an
  input both accept;
- on the declaration and the span of the failure under a budget below the count, and on the
  operations reported for the failed call: under every such budget when the count is at most
  200, and otherwise under at least three, one of them the count less one.

In each runtime, the result under a budget equal to the count SHALL be the result under none. A
case every runtime refuses with no budget set has no count, and the runtimes SHALL then agree on
the code of the diagnostic. A disagreement SHALL fail the test naming the seed and the case.

Each case SHALL also be run at two scales, to compare the work a runtime does with what it
charges: the second with a host value eight times the size of the first and, where the probe
repeats a step, eight times the repeats. A case SHALL be reported when, between the two scales, a
runtime's time grows by more than twice the factor by which the sum of its operation count and
its input size grows, and its time at the larger scale is past a floor set for that runtime from
the noise measured in it. A time SHALL be the least of several runs. The scales of the report
SHALL be large enough that a step of each kind the report is for, re-introduced in a runtime, is
past that runtime's floor. The report SHALL be made in a run that does not block a merge.

A step these tests show to be uncharged SHALL be recorded as a known finding: one concrete case
that shows it, a description of the generated cases it covers, and where it is tracked. The
blocking tests SHALL skip the generated cases a finding covers, SHALL run the finding's own case,
and SHALL fail when that case no longer shows the step, so that the list holds only what is still
true. A finding that only the time report shows is listed for that report and is exempt from
that check, since time cannot be required to reproduce.

#### Scenario: Two runtimes agree on a generated case
- **WHEN** a generated case is evaluated in the TypeScript runtime and in the Rust runtime
- **THEN** both SHALL give the same result and cost the same number of operations
- **AND** under a budget below that number both SHALL fail naming the same declaration and, with a debug section, the same span

#### Scenario: A case both runtimes refuse is compared by its diagnostic
- **WHEN** a generated case passes a record named `ActionHandlerInvocation` whose token names no handler, and both runtimes refuse it with no budget set
- **THEN** the two diagnostics SHALL have the same code
- **AND** no operation count SHALL be sought for the case

#### Scenario: A result does not depend on the budget
- **WHEN** a generated case is evaluated in one runtime with no budget and with a budget equal to its count
- **THEN** both evaluations SHALL give the same result

#### Scenario: A missing charge is caught
- **WHEN** one runtime is changed so that it no longer charges an item bound to a content parameter
- **THEN** the differential test SHALL fail naming the seed and a case that binds a list to one

#### Scenario: A failure can be reproduced
- **WHEN** the differential test fails and is run again with the seed it named
- **THEN** it SHALL fail on the same case

#### Scenario: A step that copies without charging is reported
- **WHEN** a runtime copies a list of `n` items at every call of a function for a fixed number of operations, and the case calls it `r` times
- **THEN** the case SHALL be reported: between the two scales its count and input size grow about eightfold and its time about sixty-four-fold

#### Scenario: A walk repeated within one call is reported
- **WHEN** a runtime walks a component's whole state once for every entry of a batch and charges for one walk
- **THEN** the case that dispatches the batch SHALL be reported

#### Scenario: Honest work is not reported
- **WHEN** a runtime converts a host value once on the way in and charges nothing for it
- **THEN** the case SHALL NOT be reported: its time grows no faster than its input size

#### Scenario: A finding that is fixed leaves the list
- **WHEN** a step recorded as a known finding is charged
- **THEN** the blocking tests SHALL fail on the finding's own case until the finding is removed from the list

### Requirement: A host value is a canonical value in the host's own form
What a host passes to an evaluation API, and what an evaluation API returns, SHALL be canonical
values. A canonical value is one of: the empty value; a boolean; a number, which is an integer or
a float of the width the site it reaches declares; a string; a sequence of canonical values; a
record, which holds canonical values under field names and may carry a type name; and a function
value or an action handler, which only a runtime makes and a host passes back. Nothing else is a
canonical value.

Every runtime SHALL define one form for each of these in its host's language, built from that
language's own data, and SHALL take and return values in that form with no encoding step, so that
a host which computed a value passes it as it holds it. Canonical JSON is an encoding of the same
values, for a wire or a store, and SHALL NOT be what a host has to produce. What a host reads
from canonical JSON into a runtime's form SHALL be a value that runtime takes, so a host MAY pass
what it read as it read it, and a value a host built SHALL be taken exactly as the same value
read from JSON is.

A form MAY spell a value in a way canonical JSON does not, where the host's language makes it the
natural spelling, as a JavaScript member set to `undefined` spells a field that is left out and a
Rust 64-bit integer spells an integer JSON needs a record for. Each such spelling SHALL have one
meaning, stated by the runtime that takes it, and one size, stated by *A call's host input has a
size*.

A runtime whose host can hold something that is not a canonical value SHALL refuse it where the
host passes it, with a diagnostic that says where it is, and SHALL NOT convert it: it SHALL NOT
read a date as text or a map as a record. A host's type SHALL join a form only as the spelling of
a kind of value NX has, by a change to that runtime's own requirements. The objects a runtime
made for its own use, which a host passes back as it received them, are the function values and
action handlers above and SHALL be accepted where that runtime accepts them.

#### Scenario: A computed value needs no encoding
- **WHEN** a JavaScript host builds `{ title: "Home", tags: ["a", "b"] }` as an object literal and
  passes it as props, and another passes the result of `JSON.parse` on the text of the same value
- **THEN** the two calls SHALL have the same result, the same input size and the same operation
  count
- **AND** neither host SHALL have had to write the value as JSON

#### Scenario: One value in two hosts' forms is one input
- **WHEN** the record `{ "$type": "Person", "name": "Ada", "tags": ["a"] }` is passed to the
  TypeScript runtime as a plain object and to the Rust runtime as an `NxValue::Record`
- **THEN** the two calls SHALL have the same result, the same input size and the same operation
  count

#### Scenario: What is not a canonical value is refused, not converted
- **WHEN** a JavaScript host passes a `Date` or a `Map` where a value is expected, at a site
  typed `string`, a record or `object`
- **THEN** the call SHALL fail with a diagnostic that says where the value is
- **AND** the runtime SHALL NOT have read the date as a string or the map as a record

### Requirement: The conformance corpus holds programs of the size hosts run
The conformance corpus SHALL hold, beside its small programs, at least two programs of the size a
host runs, each with everything a corpus program has: committed images, results, operation counts
and, where it has a lifecycle, the rendered output and effects of each batch.

- A catalog program SHALL declare at least 40 external components, some of them abstract bases
  that others extend, and at least 300 properties among them, with a snippet that is compiled
  against the catalog as an implicit import.
- A stateful program SHALL declare a library of at least 25 components, a component with state
  that renders some of its content only when its state holds a given value, and a lifecycle of at
  least 30 batches.

Every runtime that passes the corpus SHALL give the recorded results and operation counts for
these programs as it does for the others. The sweep that overwrites every cell of an image MAY
leave out a program that has an image above a size the corpus states; every image of such a
program SHALL still be cut at every four-byte boundary and refused.

#### Scenario: A large program is held to its recorded results
- **WHEN** a runtime evaluates the catalog program's entrypoint or drives the stateful program's
  lifecycle
- **THEN** it SHALL give the recorded result, rendered output and effects
- **AND** a runtime that offers a budget SHALL use the recorded number of operations for each

#### Scenario: The two runtimes agree on a large program
- **WHEN** the Rust runtime and the TypeScript runtime each run the stateful program's lifecycle
- **THEN** each of the 30 batches SHALL render the same output, with the same handler tokens, for
  the same number of operations

#### Scenario: A large program is cut but not swept cell by cell
- **WHEN** a program has an image larger than the size the corpus states
- **THEN** every truncation of each of its images at a four-byte boundary SHALL be refused with a
  diagnostic
- **AND** the test that overwrites every cell SHALL leave the program out and say that it did

### Requirement: Standard math bodies use a closed capability-gated expression
The IR SHALL encode runtime-provided standard math bodies with a dedicated expression kind containing a recognized operation identifier and argument references, distinct from update intrinsics. A module containing that expression SHALL declare `standard-math-v1`. Ordinary calls/references/function values SHALL retain existing encodings. Preparing SHALL validate operation, arity, argument references and feature declaration; linking SHALL validate all supplied dependency images. Unsupported runtimes SHALL reject the required feature or unknown expression before evaluation. Unrelated image layouts and math-free output SHALL remain unchanged unless an actual incompatible layout change requires the ordinary schema-version migration.

#### Scenario: Imported math body links with caller
- **WHEN** an ordinary caller links the math library image containing runtime-provided function bodies
- **THEN** the math image SHALL declare standard-math-v1 and the ordinary caller SHALL keep normal call/reference encoding
- **AND** a runtime lacking standard-math-v1 SHALL reject the dependency before executing it

#### Scenario: Malformed math body is refused
- **WHEN** an image has an unknown math operation, wrong argument count, invalid reference or absent required feature
- **THEN** preparation SHALL fail with a diagnostic identifying the malformed construct

#### Scenario: Existing program does not change
- **WHEN** the same non-math program and libraries are emitted before and after this feature
- **THEN** their images SHALL remain byte-identical

### Requirement: NX IR encodes a constrained type as its own type kind behind a required feature
NX IR SHALL encode a constrained type as a type entry `[7, base, low, high, flags]`, where `base` is
the type-table index of the unconstrained base type, `low` and `high` are constant-table indexes of
the bounds or `-1` for an open end, and `flags` bit 0 marks the low end
exclusive and bit 1 the high end. An entry SHALL describe the intersection of every term and alias
that contributed to the type, so no entry's base is itself a constrained entry. A module whose type
table holds such an entry or whose nodes hold a check node or an interval pattern SHALL list the required feature
`constraints-v1`, and a reader that does not support it SHALL refuse the module by naming the
feature. A bound SHALL be an integer constant for an integer base and a float constant for a floating-point
base; for `float32` it SHALL hold the bound already rounded to `float32`, so comparing a rounded value
against it is exact. An integer base's exclusive ends SHALL be written as the inclusive ends next to
them, in every kind-7 entry, including those an interval pattern refers to. Everywhere a rule reads a type, a constrained entry SHALL behave as its base, except where a
requirement on checks says otherwise. A constrained type reached through an alias declared in another
module, including one the build reads only as an interface, SHALL be written as a kind-7 entry, never
as a reference to the alias, so the constraint reaches the runtime.

#### Scenario: A constrained parameter's type
- **WHEN** a module declares `let fade(amount: float32 where in 0.0..=1.0) = { amount }`
- **THEN** the emitted artifact SHALL list `constraints-v1`, and `amount`'s type SHALL be a kind-7
  entry whose base is `float32`, whose bounds are the `float32` constants `0.0` and `1.0`, and whose
  flags are `0`

#### Scenario: An open end and an exclusive end
- **WHEN** a module declares `type Unit = float64 where > 0.0` and uses it as a parameter type
- **THEN** the entry SHALL have `high` equal to `-1` and `flags` equal to `1`

#### Scenario: A runtime without the feature
- **WHEN** a reader that does not support `constraints-v1` reads that artifact
- **THEN** it SHALL refuse the module with a diagnostic naming `constraints-v1`

### Requirement: NX IR encodes a constraint check as a node
NX IR SHALL encode a runtime constraint check as a node `[28, operand, type, site]`, where `type` is a
kind-7 type entry and `site` is a string-table index naming what is being bound, such as a parameter
or field name. Evaluating it SHALL evaluate `operand` and SHALL yield its value when the type's
interval admits it, and otherwise SHALL fail with the code `nx-ir-constraint` and a message naming
the site, the value and the interval. When the operand is a sequence the interval SHALL be checked
for each item, and the empty value SHALL pass, so one node serves an optional site and a `+` or `*`
site whose item type is constrained. A `NaN` operand SHALL fail. The comparison SHALL be made at the
base type. In the cost model the node SHALL count as one operation, as every node does, and each
value checked, one for a single value and one per item for a sequence, SHALL count as one more. The emitter SHALL write the node
exactly where `value-constraints` requires a runtime check and nowhere else.

#### Scenario: A check node at a call
- **WHEN** a module declares `let fade(amount: float64 where in 0.0..=1.0) = { amount }` and `let twice(x: float64) = { fade(x * 2.0) }`
- **THEN** the argument of the call in `twice` SHALL be a kind-28 node whose operand is the
  multiplication and whose site names `amount`

#### Scenario: A check node on a sequence
- **WHEN** a module declares `type Score = int where >= 0` and `let scores(xs: int+): Score+ = { for x in xs { x - 1 } }`
- **THEN** the body SHALL be a kind-28 node over the `for`, and evaluating it on `{ 1 0 }` SHALL fail
  at the second item

#### Scenario: The corpus covers checks
- **WHEN** the conformance corpus runs
- **THEN** it SHALL include programs whose checks pass, fail at an inclusive and an exclusive end,
  fail on `NaN`, and record one operation per value checked, item by item for a sequence

### Requirement: NX IR encodes a numeric match pattern as an interval node
NX IR SHALL encode a numeric value pattern in an `ifIs` arm's pattern list as a node `[29, type]`,
where `type` is a kind-7 type entry whose base is the scrutinee's base type and whose interval is the
pattern's. An arm SHALL match when one of its patterns matches; an interval node SHALL match when the
scrutinee lies in the interval, compared at the base type, and SHALL NOT match `NaN`. An interval node
SHALL appear only in a pattern list, and a reader SHALL refuse one anywhere else as malformed. It
SHALL cost what a literal pattern costs.

#### Scenario: Two alternatives in one arm
- **WHEN** a module declares `let flag(n: int) = { if n is { < 0, > 100 => "out" else => "in" } }`
- **THEN** the arm's pattern list SHALL hold two kind-29 nodes, one whose type has only a high end
  `-1`, inclusive, and one whose type has only a low end `101`, inclusive

### Requirement: Conditional property spreads are feature gated
Schema 6 modules with a `[string-index("$spread"), node]` property entry SHALL list `conditional-properties-v1`.
The reserved spread entry SHALL spread a lazy intrinsic binding bag at its authored position. Ordinary entries
SHALL remain `[string-index, node]`; all property lists, including those in modules without spreads,
SHALL preserve authored order and SHALL be evaluated in that order. Empty bags
SHALL contribute no keys; empty field values SHALL retain key presence until target normalization.

#### Scenario: Nested fragments do not multiply constructions
- **WHEN** a module contains independent or nested conditional property fragments
- **THEN** each fragment SHALL produce one lazy branch selection and one spread
- **AND** emitted image size SHALL grow linearly with fragments and bindings

#### Scenario: An older runtime refuses the feature by name
- **WHEN** a module lists `conditional-properties-v1` and a runtime does not support it
- **THEN** preparation SHALL reject the module with an unsupported-feature diagnostic naming it

#### Scenario: A spread does not declare its feature
- **WHEN** a property list contains a spread without `conditional-properties-v1`
- **THEN** preparation SHALL reject the malformed module

### Requirement: NX IR encodes environment values behind a required feature
NX IR SHALL encode an environment value as a declaration of kind `environment` holding its type and
its default node, and exported as other declarations are. A read SHALL be an `envRead` node, kind
`30`, holding a reference to the declaration, with any field read after it encoded as ordinary
`member` nodes. A `provide` block, and an element with `env.` attributes, SHALL be an `envProvide`
node, kind `31`, holding a list of overrides and a body; the list SHALL hold either attribute
overrides or a single bundle override, never both. Each override SHALL hold a reference to the
declaration, a list of field names that may be empty, a value node, and, only when the value is a
formula, the formula flag. When no override in the list is a formula, the list SHALL be encoded as
before; when one is, its count cell SHALL have bit 31 set and every override SHALL be followed by
one flag cell, `1` for a formula and `0` otherwise, so a module without formulas emits unchanged
IR. An `envUpdate`'s `base` SHALL be its last operand, written only when present. A value is a formula when its static read set, following
`env.` reads, the functions and values they call and the defaults of the values they read, is not
empty. A bundle override SHALL hold no reference and an empty list, and its node SHALL be of type
`env.Update`. An `env.Update` bundle SHALL be an `envUpdate` node, kind `32`, holding an optional
`base` node of type `env.Update` and a list of overrides of the same shape as `envProvide`'s; its
overrides SHALL be the base's followed by its own. A module with top-level provides SHALL hold one
declaration of kind `provides`, named `$provides`, listing them in source order, each holding an
optional reference to the declaration, a list of field names and a value node: an override names its
declaration, and a bundle names none and its node is of `env.Update` type. A module that declares an
environment value, contains an `envRead`, `envProvide` or `envUpdate` node or has top-level provides
SHALL list the required feature `environment-v1`, and a module that does none of these SHALL NOT. A
module that contains a formula override, a bundle override in an `envProvide`, or an `envUpdate`
with a `base` SHALL list `environment-v2` as well, and a module that does none of these SHALL NOT.
The `explain` text SHALL read the nodes as `env.` reads, `provide` blocks and `with` steps. Adding
the declaration kind, the node kinds and the features SHALL NOT change the IR schema version.

#### Scenario: A read and a provide are their own nodes
- **WHEN** NX source contains `environment locale: string = "en-US"` and
  `let label() = { provide env.locale="fr-FR" { env.locale } }`, and NX IR is emitted
- **THEN** the module SHALL declare `locale` as an `environment` declaration with the default
  `"en-US"`
- **AND** the body of `label` SHALL be an `envProvide` node with one override of `locale` with an
  empty path, whose body is an `envRead` of `locale`
- **AND** the module SHALL list `environment-v1`

#### Scenario: An element's `env.` attributes are a provide around it
- **WHEN** NX source renders `<Section env.colorMode=dark title="x" />`
- **THEN** the IR SHALL be an `envProvide` node overriding `colorMode` whose body builds `Section`
  with `title` alone

#### Scenario: A program without environment values needs no feature
- **WHEN** NX source declares no environment value and contains no `env.` read or `provide`
- **THEN** the emitted module SHALL NOT list `environment-v1` and SHALL be the IR emitted before
  this change

#### Scenario: A formula override is flagged
- **WHEN** NX source renders `<Stack env.gap={env.space * 2} env.colorMode=dark />`
- **THEN** the `envProvide` override of `gap` SHALL have the formula flag set and the override of
  `colorMode` SHALL NOT
- **AND** the module SHALL list `environment-v1` and `environment-v2`

#### Scenario: A bundle in a block and a `with` step
- **WHEN** NX source contains `let dense: env.Update = { brand with { space=2 } }` and renders
  `{ provide env with dense { <List /> } }`
- **THEN** `dense` SHALL be an `envUpdate` node whose `base` reads `brand`
- **AND** the `envProvide` SHALL hold one bundle override whose node reads `dense`

#### Scenario: A module that uses only plain overrides stays at v1
- **WHEN** NX source uses only `env.` attributes and `provide` overrides whose values read no
  environment value, and no bundle in a block
- **THEN** the module SHALL list `environment-v1` and not `environment-v2`, and its IR SHALL be
  what was emitted before this change

### Requirement: A component descriptor carries the overrides around it in `$env`
A runtime that evaluates an `envProvide` node SHALL evaluate the override values without the formula
flag once, in order, in the environment outside the node, and SHALL capture each formula override;
it SHALL then evaluate the body with the overrides in effect, and add the overrides to every
component descriptor its result reaches. Capturing a formula SHALL record the module, the declaration it is written in, the override's
value node, the module's fingerprint, and the values of the locals the node reads, in canonical
form. A bundle override's node SHALL be evaluated where it is written, to an `env.Update` value
whose entries are held as `$env` entries are. The walk SHALL go through sequences, records, and the
fields and content of elements that are not component descriptors, and SHALL stop at each component
descriptor, which SHALL receive the overrides in front of any it already holds. A component
descriptor here SHALL be a record whose `$type` names a component declared with a body; the record
of an external component is the host's to interpret, so the walk SHALL go through its fields and
content as through any other element, and it SHALL never get `$env`. A component descriptor SHALL
carry its overrides in the reserved field `$env`, as a list of entries outermost first, each
holding `value` (the qualified name of the environment value: its module identity and name) and
`path` (a list of field names), and either `to` (the value in canonical form) or `formula`
(`module`, `declaration`, `node`, `fingerprint` and `locals`), with `fingerprint` written in the lossless form the
program fingerprints use. A bundle override SHALL be an entry holding only
`bundle`: the bundle's own entries, in order. An `env.Update` value SHALL be
`{ "$type": "env.Update", "$entries": [ … ] }` with entries of the same shape. A descriptor without
overrides SHALL have no `$env` field, and an element that is not a component descriptor SHALL never
get one. A formula whose module is not in the program, whose fingerprint differs from the module's,
or whose node is not a formula-flagged override value SHALL be refused with `nx-ir-boundary-type`
when it is evaluated, at a read that uses it; entering a descriptor SHALL check only the shape of
its `$env`, so a stale formula for a value the body never reads is not refused.

#### Scenario: An override reaches a descriptor through a host element
- **WHEN** a body evaluates to `<div env.colorMode=dark><Card /></div>`, where `Card` is an authored
  component
- **THEN** the `Card` descriptor in the result SHALL hold `$env` with one entry naming `colorMode`,
  an empty `path` and `to` equal to `dark`
- **AND** the `div` SHALL hold no `$env`

#### Scenario: An override on an external component reaches the components inside it
- **WHEN** a body evaluates to `<Stack env.colorMode=dark><Card /></Stack>`, where `Stack` is an
  external component and `Card` an authored one
- **THEN** the `Card` descriptor SHALL hold `$env` with the `dark` entry
- **AND** the `Stack` SHALL hold no `$env`

#### Scenario: The overrides where a use is built are innermost
- **WHEN** `<Label env.colorMode=light />` is built in one body and placed by another inside
  `<div env.colorMode=dark>`
- **THEN** the `Label` descriptor SHALL hold `$env` with the `dark` entry first and the `light`
  entry last

#### Scenario: An override that reads the environment is carried as a formula
- **WHEN** a body inside a `for item in items` evaluates to
  `<Card env.gap={env.space * item.scale} />`
- **THEN** the `Card` descriptor's `$env` entry for `gap` SHALL hold a `formula` naming the value's
  node and capturing `item`, and no `to`

#### Scenario: A formula from another build is refused
- **WHEN** a host stores a descriptor whose `$env` holds a formula, the module is rebuilt with a new
  fingerprint, and the host enters the stored descriptor
- **THEN** entering SHALL succeed
- **AND** a read in the body that uses the formula SHALL fail with `nx-ir-boundary-type`

### Requirement: Environment lookups follow precedence and evaluate defaults at the read
A runtime SHALL find the value of an environment value at a read from, in order: the overrides of
the `envProvide` nodes being evaluated around the read, nearest first; the overrides in `$env` of
the current component's descriptor, last entry first, and then those of each component above it;
the host's root value; the entry module's provides, last first; and the declaration's default.
An override with a non-empty path SHALL apply its value at that path to the value the later sources
give. A bundle SHALL contribute its entries for the value being read, last first, and no other entry
of it SHALL be evaluated for that read. A default, an entry-module provide and a formula SHALL be
evaluated in the environment of the read, with a formula's captured locals bound, at each read that
uses it and cannot reuse an earlier result under the requirement on reusing derived results, and while any of them is evaluated for a value, a read of that value at any depth
SHALL see only the sources after it. A read that reaches a value while its default is being
evaluated, with no source left after the default, SHALL fail with `nx-ir-environment-cycle` naming
the values on the path. The provides of a module that is not the entry module SHALL be ignored.

#### Scenario: A default is evaluated in the reader's environment
- **WHEN** `color`'s default reads `env.colorMode`, and `env.color` is read under an `envProvide`
  overriding `colorMode` to `dark`
- **THEN** the default SHALL be evaluated with `colorMode` equal to `dark`

#### Scenario: A formula is evaluated in the reader's environment
- **WHEN** a descriptor carries a `gap` formula `env.space * 2`, and `env.gap` is read under an
  `envProvide` overriding `space` to `1` inside that component
- **THEN** the read SHALL be `2`

### Requirement: Environment values have a defined cost
The format's documentation SHALL state the cost of the environment feature, and the runtimes SHALL
count it alike:

- an `envRead` node costs one operation, and a default, entry-module provide or formula evaluated
  for it is charged node by node each time it is evaluated; one whose earlier result is reused
  costs nothing more;
- an `envProvide` node costs one operation, and its override values evaluated where written, its
  bundle nodes and its body are charged as any other children; capturing a formula costs one
  operation;
- an `envUpdate` node costs one operation, and its `base`, its values evaluated where written and
  each formula it captures are charged as in an `envProvide`;
- adding the overrides of an `envProvide` to one component descriptor costs one operation;
- finding a value through the environment, bundle entries included, costs nothing beyond the nodes
  it evaluates; a bundle's entries for other values are not evaluated for that read.

The conformance corpus SHALL hold cases for reads, defaults, field paths, `provide` around
expressions and markup, entry-module provides and bundles, bundles in `provide` blocks, `with`
steps, formulas, a bundle entry that reads another value the bundle sets, root values, and
reused results, an entry-module bundle that reads a value it sets read for two values among them,
with their results and operation counts.

#### Scenario: Both runtimes count a read of a default alike
- **WHEN** both runtimes evaluate a corpus case that reads an environment value whose default is
  `1 + 2`
- **THEN** both SHALL count one operation for the `envRead` node and three for the default

#### Scenario: A formula is charged once while what it reads is unchanged
- **WHEN** both runtimes evaluate a corpus case in which a component reads `env.gap` twice and its
  descriptor carries the formula `env.space * 2`
- **THEN** both SHALL charge the formula's nodes once

#### Scenario: A formula is charged again under a new override of what it reads
- **WHEN** the same component reads `env.gap` once, and once more inside `provide env.space=1`
- **THEN** both SHALL charge the formula's nodes twice

### Requirement: An action handler whose body can read the environment is flagged behind `environment-v3`
NX IR SHALL encode an `actionHandler` node whose body's static read set is not empty with one
trailing cell, `1`, after its body: `[19, ref, str, ref, slot, ref?, node, 1]`. The read set SHALL
follow `env.` reads, the functions and values the body calls, the defaults of the values they read,
component elements whose prop defaults can read, and calls whose callee is known only at run time.
This is the rule that makes an override a formula. Any other `actionHandler` node SHALL be encoded
as before, with no trailing cell. A module that contains a flagged node SHALL list the required
feature `environment-v3`, and a module that contains none SHALL NOT. A runtime SHALL refuse, as
malformed, a module that holds a flagged node without listing `environment-v3`, and a module whose
trailing cell is anything but `1`. The `explain` text SHALL mark a flagged handler. Adding the flag
and the feature SHALL NOT change the IR schema version.

#### Scenario: A handler that reads the environment is flagged
- **WHEN** NX source renders `<Button onTapped=<State.Update last={env.mode} /> />`
- **THEN** the `actionHandler` node SHALL end with the flag cell `1`
- **AND** the module SHALL list `environment-v3`

#### Scenario: A handler that reads no environment is emitted as before
- **WHEN** NX source renders `{ provide env.mode="block" { <Button onTapped=<State.Update count={count + 1} /> /> } }`
- **THEN** the `actionHandler` node SHALL have no trailing cell
- **AND** the module SHALL NOT list `environment-v3`, and its image SHALL be the one emitted before
  this change

#### Scenario: A flagged handler without the feature is refused
- **WHEN** a runtime prepares an image whose `actionHandler` node ends with the flag cell and whose
  module does not list `environment-v3`
- **THEN** preparing SHALL fail with the malformed-image diagnostic naming `environment-v3`

### Requirement: Captured overrides have a defined cost
The format's documentation SHALL state how a handler captures, runs with and compares overrides, and
the runtimes SHALL count it alike. Making a flagged handler SHALL cost what evaluating its node
costs, with nothing for capturing the overrides around it. Running a handler SHALL cost its body's
nodes, and the defaults, entry-module provides and formulas evaluated for its reads under the rules
for reusing derived results, with nothing for applying its captured overrides. Comparing two handlers
of a flagged node SHALL cost, after their captured slots, what comparing their two lists of captured
overrides as two sequences costs, stopping at the first pair that differs. A comparison that stops
at a slot SHALL compare no overrides. The conformance corpus SHALL hold a program,
`environment-handlers`, whose lifecycles dispatch handlers bound in five places, with their results
and operation counts:
- inside a `provide` block;
- on an element with `env.` attributes;
- under a formula;
- in content another component places;
- for a child's emit, dispatched by the parent's token.

#### Scenario: Two flagged handlers compare their overrides after their slots
- **WHEN** both runtimes compare two handlers of one flagged node that read one bound slot, hold
  equal values in it, and captured one override each, with values that differ
- **THEN** both SHALL count one operation for the pair of handlers, one for the pair of slots, one
  for the two lists and one for the first pair of entries, and the operations that comparing those
  two entries' fields costs

#### Scenario: A dispatch under a captured formula is charged at the read
- **WHEN** both runtimes dispatch a handler that reads `env.gap` twice and captured the formula
  `env.space * 2`
- **THEN** both SHALL charge the formula's nodes once, and nothing for applying the captured override

### Requirement: NX IR encodes a loop's key as a trailing operand behind `keys-v1`
NX IR SHALL encode a `for` or `forRange` node of a loop that has a key, written or taken from its
item type, with one trailing node operand after its body, the *key*:
`[13, slot, str, slot?, str?, node, node, node]`, and the same for kind `22`. Any other `for` or
`forRange` node SHALL be encoded as before, with no trailing cell, and so SHALL every `for` node the
compiler writes for a binding that is not a loop, such as the one the `with` rewrite makes. A loop
over an optional, which yields its body's value rather than a list, SHALL carry its key like any
other loop. The key node SHALL be evaluated in the loop's frame with the item slot, and the index
slot when there is one, bound to an item and its position. It SHALL read those slots only through
ordinary `slot` nodes, and SHALL yield the loop's key value:

- for a type's key of one field, the node `[14, s, f]`: a `member` node (never `optionalMember`)
  reading the field's name `f` from `s`, a `slot` node `[4, item slot, item name]`;
- for a type's key of several fields, an `array` node of those `member` nodes in clause order, each
  over its own `slot` node;
- for a written key, the written expression, and for a written one-item brace, that item.

The nodes of the key SHALL follow the nodes of the body in the node table, and precede the `for`
node, as every child does. The debug span of every node of a key taken from the item type SHALL be
the span of the whole loop, and the nodes of a written key SHALL carry their own spans.

The key SHALL be a child of its node for every analysis but evaluation: the required features a
module lists, the module table and the declarations a module references, the slots and overrides a
formula or an action handler captures, the templates section, the debug section and every walk a
runtime makes over a node's children. A construction inside a key SHALL be the root of a template
like any other.

A module that contains a `for` or `forRange` node with a key SHALL list the required feature
`keys-v1`, and a module that contains none SHALL NOT. The reader SHALL validate the key operand like
any node operand, and SHALL refuse, as malformed, a module that holds a key without listing
`keys-v1`, as it refuses a `standardMath` node without `standard-math-v1`, so every runtime and
`ir explain` refuse it alike. The `explain` text SHALL print a key after the iterable, as
`for <item>[, <index>] in <iterable> key <key> yield`. Adding the operand and the feature SHALL NOT
change the IR schema version or the runtime ABI.

#### Scenario: A loop over keyed items carries the key
- **WHEN** NX source declares `type Member = { key email email: string name: string }` and
  `let names(members: Member*) = { for m in members { m.name } }`
- **THEN** the body of `names` SHALL be a `for` node whose trailing operand is a `member` node
  reading `email` from a `slot` node of the item slot
- **AND** the module SHALL list `keys-v1`
- **AND** `ir explain` SHALL print the loop as `for m in members key m.email yield`

#### Scenario: A composite key is an array of field reads
- **WHEN** a loop iterates items whose type declares `key { workspace email }`
- **THEN** its key operand SHALL be an `array` node of two `member` nodes, reading `workspace` and
  then `email` from the item slot

#### Scenario: A written key on a range
- **WHEN** NX source contains `let stars(count: int) = { for i in 0..count key i { i } }`
- **THEN** the body SHALL be a `forRange` node whose trailing operand is a `slot` node of the item
  slot, and the module SHALL list both `ranges-v1` and `keys-v1`

#### Scenario: A loop with no key is emitted as before
- **WHEN** NX source contains `let squares = { for i in 0..4 { i * i } }` and no loop with a key
- **THEN** the `forRange` node SHALL have no trailing cell, the module SHALL NOT list `keys-v1`, and
  the image SHALL be the one emitted before this change

#### Scenario: A key without the feature is refused
- **WHEN** an image holds a `for` node that has a key operand and its module does not list `keys-v1`
- **THEN** opening it SHALL fail with the malformed-image diagnostic naming `keys-v1`, in both
  runtimes and in `ir explain`

#### Scenario: A loop over an optional keyed item carries the key
- **WHEN** NX source contains `let name(m: Member?) = { for x in m { x.name } }` and `Member`'s key is
  `email`
- **THEN** the `for` node SHALL carry the key `x.email`, and its value SHALL be what it is without one

#### Scenario: The key is a child for static analysis
- **WHEN** a loop's written key is `key lib.slug(m.title ?? "")`, where `lib` is another module, and
  the loop sits inside a formula override that captures locals
- **THEN** the module SHALL list `occurrence-v1` and `keys-v1`, its module table SHALL name `lib`'s
  module, and the formula SHALL capture the slots the key reads

### Requirement: A runtime that does not match rows by key does not evaluate the key
A runtime SHALL accept `keys-v1` and, when it prepares an image, validate the key operand. A
runtime that evaluates a `for` or `forRange` node only for its value, as both IR runtimes do until
one keeps rows by key, SHALL NOT evaluate the key. The value of the node, and the operations its
evaluation counts, SHALL be what they are for the same node without a key. A runtime that keeps rows
by key SHALL define when it evaluates the key and what that costs.

#### Scenario: A key changes no value and no count
- **WHEN** both IR runtimes evaluate a corpus entrypoint whose loop has a key, and the same loop
  compiled without one
- **THEN** both SHALL give the same value and count the same operations for each

#### Scenario: A key that would fail is not evaluated
- **WHEN** a loop's written key calls a function that fails for one of the items
- **THEN** evaluating the loop's value SHALL NOT fail on the key

### Requirement: The conformance corpus holds keyed loops
The conformance corpus SHALL hold a program, `keys`, with entrypoints that iterate: items of a
record with a key of one field; items of a record with a composite key; items of a record that
inherits its key, from a base in the same module and from a base in another module of the program,
and of a union that extends a keyed abstract record; items with a written key that overrides the
type's, of one field and composite; a written key that reads the index; a range with a written key;
a keyed loop in element position inside a component, so the templates section holds a keyed items
hole; items of a record whose key field is a record of key types, so a key value is a record; and
items of a record with no key. Its images, explained text, values and operation
counts SHALL be recorded like any corpus program's, and the images of every other corpus program
SHALL be unchanged.

#### Scenario: The keys program is in the corpus
- **WHEN** the corpus tests run
- **THEN** both IR runtimes SHALL prepare and evaluate the `keys` program's images, refuse every
  truncation of them and survive every cell overwrite, and match its recorded values and counts

### Requirement: Deferred markup is an `envContent` node behind `environment-v4`
NX IR SHALL encode a deferred markup node, as `environment-values` defines it, as an `envContent`
node, kind `33`, `[33, body]`, whose `body` is the `element` or `component` node, in the place the
markup node would take. Every other node SHALL be encoded as before. A module that holds an
`envContent` node SHALL list the required feature `environment-v4`, and a module that holds none
SHALL NOT, and SHALL be the IR emitted before this change. A runtime SHALL refuse, as malformed, a
module that holds an `envContent` node without listing `environment-v4`, and an `envContent` node
whose body is not an `element` or `component` node. The `explain` text SHALL print the node as
`content { … }`. Adding the node kind and the feature SHALL NOT change the IR schema version.

#### Scenario: Markup in content that reads the environment is wrapped
- **WHEN** a component's body renders `<Box><b>{env.mode}</b><Leaf /></Box>`, where `Box` is an
  authored component
- **THEN** the `component` node of `Box` SHALL NOT be wrapped, since it is in output position
- **AND** its first content item SHALL be an `envContent` node whose body builds the `b`, and its
  second the `Leaf` component node, not wrapped
- **AND** the module SHALL list `environment-v4`

#### Scenario: Markup a function returns is wrapped
- **WHEN** a module declares `let badge() = <b>{env.mode}</b>`
- **THEN** the function's body SHALL be an `envContent` node whose body builds the `b`

#### Scenario: Markup in a component's own output is emitted as before
- **WHEN** a component's body renders `<div class={env.mode}><span>{env.mode}</span></div>`
- **THEN** the module SHALL hold no `envContent` node for it

#### Scenario: A choice in content is not wrapped
- **WHEN** a component's body renders `<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>`
- **THEN** the module SHALL hold no `envContent` node for it, since neither logo reads the environment

#### Scenario: A body that is not markup is refused
- **WHEN** a runtime prepares an image whose `envContent` node's body is a `record` node
- **THEN** preparing SHALL fail with the malformed-image diagnostic

#### Scenario: A node without its feature is refused
- **WHEN** a runtime prepares an image that holds an `envContent` node and whose module does not
  list `environment-v4`
- **THEN** preparing SHALL fail with the malformed-image diagnostic naming `environment-v4`

### Requirement: A markup formula is captured, stamped and placed
A runtime that evaluates an `envContent` node SHALL NOT evaluate its body. It SHALL capture a formula
holding the module, the declaration, the node, the module's fingerprint, the values of the
locals the node and the nodes beneath it read, found from the image as a handler's slots are, and,
as `around`, the `$env` entries of the `envProvide` nodes being evaluated around it, outermost first.
The `envProvide` walk that adds overrides to component descriptors SHALL also stop at each formula
and add the overrides in front of any it holds. A runtime SHALL place the output of each
component render and the result of each entrypoint call: a walk through sequences, records, and the
fields and content of elements that are not authored component descriptors, which SHALL stop at
each authored component descriptor, and SHALL run each formula it reaches in the environment of the
output's place, replacing the formula with its result and placing that
in turn. Every run of a formula, to place it, for an operation or to settle it, SHALL evaluate its
body as an `envProvide` of its stamps would: the stamps SHALL be layers of the run's environment,
the last nearest, and SHALL then be added, in front of any already there, to every authored component
descriptor and formula the result reaches, by the walk an `envProvide` uses. While a formula runs,
the `$env` entries a handler or a nested `envContent` node captures SHALL start from the formula's
`around`, followed by the `envProvide` nodes evaluated inside the run, and SHALL NOT include the
stamps or the place. A markup formula's result SHALL NOT be checked against a type again, since the
formula was checked by the type its node names where it was bound.

#### Scenario: A stamp reaches a markup formula through a plain element
- **WHEN** `Box`'s body evaluates to `<div env.mode="box">{body}</div>`, where `body` holds a markup
  formula
- **THEN** the formula in the result SHALL hold one stamp, of `mode`, with the value `"box"`
- **AND** placing `Box`'s output SHALL run it with `mode` equal to `"box"`

#### Scenario: A formula in a child's props is not placed by the parent
- **WHEN** `Page`'s output holds a `Box` descriptor whose `body` prop holds a markup formula
- **THEN** placing `Page`'s output SHALL NOT run it
- **AND** placing `Box`'s output, which holds it, SHALL run it

#### Scenario: A run stamps the components it builds
- **WHEN** a markup formula `<p class={env.surface}><Icon /></p>` holds the stamp `surface` `dark`
  and is placed
- **THEN** the `Icon` descriptor in the run's result SHALL hold `$env` with the `dark` entry
- **AND** settling the same formula into state SHALL give an `Icon` descriptor with that entry too

#### Scenario: A nested formula built during a run keeps the builder's overrides
- **WHEN** a formula captured inside `provide env.mode="page"` runs at a place inside
  `provide env.mode="box"`, and its run builds a nested markup formula that holds a handler
- **THEN** the nested formula's `around` SHALL hold the `"page"` entry and not the `"box"` one

### Requirement: A markup formula in a descriptor has a host form
A runtime SHALL write a formula that a host value holds inside an authored component descriptor's
props, in the value of an `$env` entry, or in a handler's captured slots or captured overrides, as
`{ "$type": "$content", "module", "declaration", "node", "fingerprint", "locals", "$env"?,
"around"? }`, with `fingerprint` in the lossless form the program fingerprints use, `locals` in
canonical form, handlers among them as tokens, and `$env` and `around` as lists of `$env` entries,
each left out when empty. A host form MAY also carry `token`, a string that names the formula in the
output it was written in; it is not one of the formula's fields, and SHALL take no part in equality.
The instance tree wrote one on each formula its renders built and resolved it for the node below.
With the tree retired (`component-instance-tree`) no Rust or TypeScript runtime writes a token: the
bare lifecycle writes none, and a session sends no formula and finds a fragment's builder from its
creating scope (`reactive-runtime`). A runtime SHALL accept a host form that carries a token and
SHALL ignore it. Entering such a value SHALL check only its shape. A formula whose module is not in
the program, whose fingerprint differs from the module's, or whose node is not an `envContent` node
SHALL be refused with `nx-ir-boundary-type` when it is run. When a formula a host supplied first
runs, the type its node names SHALL be checked against the declared type of the prop or position it
was entered in, and a mismatch SHALL be refused with `nx-ir-boundary-type`. A host value SHALL hold a formula nowhere else, since an
output or a result is placed before it is converted and state, actions and effects are settled.

#### Scenario: A bare lifecycle hands markup to the child
- **WHEN** a host initializes `Page`, whose output holds a `Box` descriptor with a markup formula in
  `body`, and initializes `Box` from that descriptor, passing `Page`'s instance
- **THEN** `Page`'s rendered output SHALL hold `body` as a `$content` record
- **AND** `Box`'s rendered output SHALL hold the formula's run, placed under `Box`'s overrides

#### Scenario: A host-supplied formula of the wrong type is refused
- **WHEN** a host enters a `Card` descriptor whose `body` prop, typed `Heading`, holds a `$content`
  record whose node builds a `Logo`
- **THEN** entering SHALL succeed, and placing it SHALL fail with `nx-ir-boundary-type`

#### Scenario: A formula in an override's value is written in host form
- **WHEN** a body declares `let g = <Glyph>{env.size}</Glyph>` and renders
  `provide env.icon={g} { <Box /> }`, and the result is converted for a host
- **THEN** the `Box` descriptor's `$env` entry for `icon` SHALL hold `to` as a `$content` record

#### Scenario: A stale markup formula is refused when it runs
- **WHEN** a host stores a descriptor holding a `$content` record, the module is rebuilt with a new
  fingerprint, and the host initializes the child from the stored descriptor
- **THEN** entering the descriptor SHALL succeed
- **AND** placing the markup in the child's output SHALL fail with `nx-ir-boundary-type`

### Requirement: Deferred markup has a defined cost
The format's documentation SHALL state the cost of deferred markup, and the Rust and TypeScript IR
runtimes SHALL count it alike. Evaluating an `envContent` node SHALL cost one operation, with nothing
for finding its locals or capturing `around`. Adding an `envProvide`'s overrides to one markup
formula SHALL cost one operation, as for one descriptor, and so SHALL adding a run's stamps to one
descriptor or formula its result reaches. The placement walk SHALL cost nothing.
Running a markup formula, to place it, for an operation that reads it, or to settle it, SHALL cost its
body's nodes each time, and a run that fails SHALL be charged up to the node that fails, as any
evaluation is. Comparing two markup formulas by computation SHALL cost one operation for the pair,
then their captured locals in ascending slot index, then their stamps and their `around` as two lists
of values each, stopping at the first difference. Writing a markup formula's host form SHALL cost one
operation and then its locals and entries as values are written. The conformance corpus SHALL hold a
program, `environment-placed-content`, with its results and operation counts, covering: markup in a
component's content placed under the placing component's provide; a component inside themed markup
(`<Card><p class={env.surface}><Icon /></p></Card>`); markup that reads forwarded markup; a choice
written in content and the same choice inside `<Logo />`; a `let`-bound piece, a helper
function's result and an element in a record field, each placed under a provide; a wrapper that maps
its children before handing them on; markup placed twice; markup never placed; a member read of
deferred markup; a formula override on the use read in the markup; a handler made by a run, tapped
twice and placed twice; a value settled into state; data in content computed where written; and a
bare lifecycle that hands a `$content` record to the child.

#### Scenario: A capture costs one operation
- **WHEN** both runtimes evaluate a function that builds `<Box><b>{env.mode}</b></Box>`, where `Box`
  never places its content
- **THEN** both SHALL count one operation for the `envContent` node and none for the `b`

#### Scenario: Markup placed twice is charged twice
- **WHEN** both runtimes render a component that places one markup formula in two places
- **THEN** both SHALL charge the formula's body nodes twice

### Requirement: A record declaration carries its key fields behind `record-keys-v1`
A record declaration whose type has a key clause, its own or inherited (`type-keys`), SHALL carry
its key fields as a trailing list of the declaration's field indexes, in the key clause's written
order. A module that holds such a declaration SHALL list the required feature `record-keys-v1`, and
a module that holds none SHALL NOT. The compiler SHALL write the list for every record declaration
it emits whose type has a key clause, whether or not a loop of the program uses the key. A reader
SHALL validate the list as it validates the declaration's other indexes: each index names a field of
the declaration, none repeats, and the list is not empty. It SHALL refuse a declaration with a key
list in a module that does not list `record-keys-v1`, with the malformed-image diagnostic naming the
feature. A runtime that does not key session realized items SHALL accept the feature and ignore the
list after validating it.

#### Scenario: A keyed record declares its key fields
- **WHEN** a module declares `type Contact = { key email name: string email: string }` and emits its
  record declaration
- **THEN** the declaration SHALL carry the key list `[1]`, and the module SHALL list `record-keys-v1`

#### Scenario: An inherited composite key
- **WHEN** `abstract type Member = { key { workspace email } email: string workspace: string }` and
  `type Admin extends Member = { level: int }` are emitted, with `Admin`'s fields in that order
- **THEN** `Admin`'s declaration SHALL carry the indexes of `workspace` and then `email`

#### Scenario: A record without a key clause carries none
- **WHEN** a module's only record type has no key clause
- **THEN** its declaration SHALL carry no key list, and the module SHALL NOT list `record-keys-v1`

#### Scenario: An undeclared feature is refused
- **WHEN** an image holds a record declaration with a key list and its module does not list
  `record-keys-v1`
- **THEN** opening it SHALL fail with the malformed-image diagnostic naming `record-keys-v1`, in both
  IR runtimes

