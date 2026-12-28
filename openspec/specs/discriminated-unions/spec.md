# discriminated-unions Specification

## Purpose
TBD - created by archiving change add-discriminated-unions. Update Purpose after archive.
## Requirements
### Requirement: Union cases support scoped construction
The system SHALL construct discriminated union cases through the owning union's scoped case name.
Payload cases SHALL support element-style construction using `<Union.case ... />`, and those declared with
parentheses also construction by position, `Union.case(...)`, as `positional-records` defines. Fieldless cases
SHALL support scoped member construction such as `Union.case`, and MAY also be constructed with an
empty element-style case constructor. Payload case construction MUST validate required fields,
defaulted fields, optional fields, content fields, unknown fields, and field types using the same
binding rules as record construction, so an optional field that is not written binds the empty
value and writing `{}` to a required or defaulted field is rejected, as `optional-properties`
requires.

#### Scenario: Payload case construction validates fields
- **WHEN** a file contains `type LoadState = | failed { message:string retryable:boolean = true } let state:LoadState = <LoadState.failed message={"Offline"} />`
- **THEN** type checking SHALL accept the construction
- **AND** interpretation SHALL produce a case value with discriminator `LoadState.failed`
- **AND** the case value SHALL include `retryable = true` from the case default

#### Scenario: Payload case construction leaves an omitted optional field empty
- **WHEN** a file contains `type LoadState = | failed { message:string code?:int } let state:LoadState = <LoadState.failed message={"Offline"} />`
- **THEN** type checking SHALL accept the construction
- **AND** the case value's `code` SHALL be the empty value, and its canonical JSON SHALL NOT contain a `code` key
- **AND** `<LoadState.failed message={} />` SHALL be rejected because `message` is required

#### Scenario: Fieldless case supports member shorthand
- **WHEN** a file contains `type LoadState = idle | loading let state:LoadState = LoadState.idle`
- **THEN** type checking SHALL accept `LoadState.idle` as a value of type `LoadState`
- **AND** interpretation SHALL produce the constant case value of `LoadState.idle`

#### Scenario: Payload case cannot be used as a bare value
- **WHEN** a file contains `type LoadState = | failed { message:string } let state:LoadState = LoadState.failed`
- **THEN** type checking SHALL reject `LoadState.failed` because the `failed` case requires
  payload construction

#### Scenario: Unknown case field is rejected
- **WHEN** a file contains `type LoadState = | failed { message:string } let state = <LoadState.failed message={"Offline"} code={500} />`
- **THEN** type checking SHALL reject `code` because it is not a field of `LoadState.failed`

#### Scenario: A case declared with braces is called
- **WHEN** a file contains `type LoadState = | failed { message:string }` and `{LoadState.failed("Offline")}`
- **THEN** type checking SHALL reject it and direct the author to `<LoadState.failed ... />`

#### Scenario: A case without fields is called
- **WHEN** a file contains `type LoadState = idle | loading` and `{LoadState.idle()}`
- **THEN** type checking SHALL reject it and direct the author to `LoadState.idle`

### Requirement: Union case values are compatible with their owning union
The type system SHALL treat each union case value as compatible with its owning union. When a union
extends an abstract record, every case SHALL inherit the effective field set and defaults of that
abstract base, and case values SHALL also be compatible with the abstract base type. Discriminated
unions SHALL remain closed; declarations outside the union case list MUST NOT add cases.

#### Scenario: Case value is accepted where union is expected
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let render(state:LoadState) = state let value = render(<LoadState.failed message={"Offline"} />)`
- **THEN** type checking SHALL accept the call because `LoadState.failed` is compatible with
  `LoadState`

#### Scenario: Sibling cases infer the owning union as common type
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let states:LoadState+ = { LoadState.idle <LoadState.failed message={"Offline"} /> }`
- **THEN** type checking SHALL accept the sequence because both items are cases of `LoadState`

#### Scenario: Union cases inherit abstract base fields
- **WHEN** a file contains `abstract type EventBase = { source:string = "ui" } type UiEvent extends EventBase = | clicked { x:int y:int } let event:EventBase = <UiEvent.clicked x={1} y={2} />`
- **THEN** type checking SHALL accept the case value where `EventBase` is expected
- **AND** interpretation SHALL include inherited field `source = "ui"` on the constructed case

#### Scenario: Union cannot be extended after declaration
- **WHEN** a file contains `type LoadState = | idle type MoreLoadState extends LoadState = | failed { message:string }`
- **THEN** semantic validation SHALL reject `MoreLoadState extends LoadState` because a union is
  not an abstract record base

### Requirement: Union field access respects narrowing
The type checker SHALL allow access to fields that are known on the static type of an expression.
On an unnarrowed union value, only fields inherited from an abstract base extended by the union
SHALL be accessible. Fields declared on individual cases SHALL be accessible only after control
flow has narrowed the value to that case.

#### Scenario: Case field is inaccessible before narrowing
- **WHEN** a file contains `type LoadState = | failed { message:string } | loaded { items:string+ } let read(state:LoadState) = state.message`
- **THEN** type checking SHALL reject `state.message` because `message` is not available on every
  `LoadState` value

#### Scenario: Shared inherited field is accessible before narrowing
- **WHEN** a file contains `abstract type EventBase = { source:string } type UiEvent extends EventBase = | clicked { x:int } | closed let read(event:UiEvent) = event.source`
- **THEN** type checking SHALL accept `event.source` because it is inherited by every `UiEvent`
  case

#### Scenario: Case field is accessible after narrowing
- **WHEN** a file contains `type LoadState = | failed { message:string } | loaded { items:string+ } let read(state:LoadState) = if state is { LoadState.failed => state.message else => "" }`
- **THEN** type checking SHALL accept `state.message` in the `LoadState.failed` arm

### Requirement: Union matches are checked for case validity and exhaustiveness
Match-style `if value is { ... }` expressions SHALL support discriminated union case patterns using
qualified case names, and SHALL support bare case names resolved against the scrutinee's union
type. When the scrutinee type is a discriminated union and no `else` arm is
present, type checking SHALL require the case patterns to cover every case of that union. Within an
arm whose scrutinee is a local identifier, the type checker SHALL narrow that identifier to the
matched case for the arm body. This version SHALL NOT require or introduce an `as` binding.

#### Scenario: Exhaustive union match narrows each case
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let view(state:LoadState) = if state is { LoadState.idle => "" LoadState.failed => state.message }`
- **THEN** type checking SHALL accept the match as exhaustive
- **AND** the `LoadState.failed` arm SHALL treat `state` as the `LoadState.failed` case

#### Scenario: Bare case patterns narrow and check identically to qualified ones
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let view(state:LoadState) = if state is { idle => "" failed => state.message }`
- **THEN** type checking SHALL accept the match as exhaustive
- **AND** the `failed` arm SHALL treat `state` as the `LoadState.failed` case

#### Scenario: Non-exhaustive union match without else is rejected
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let view(state:LoadState) = if state is { LoadState.idle => "" }`
- **THEN** type checking SHALL reject the match because `LoadState.failed` is not covered and there
  is no `else` arm

#### Scenario: Else arm permits partial union match
- **WHEN** a file contains `type LoadState = | idle | failed { message:string } let view(state:LoadState) = if state is { LoadState.idle => "" else => "fallback" }`
- **THEN** type checking SHALL accept the match because the `else` arm covers unmatched cases

#### Scenario: Pattern from another union is rejected
- **WHEN** a file contains `type LoadState = | idle type SaveState = | idle let view(state:LoadState) = if state is { SaveState.idle => "" else => "fallback" }`
- **THEN** type checking SHALL reject `SaveState.idle` because it is not a case of `LoadState`

#### Scenario: Bare pattern that is not a case of the scrutinee union is rejected
- **WHEN** a file contains `type LoadState = | idle | loading let view(state:LoadState) = if state is { pending => "" else => "fallback" }`
- **THEN** type checking SHALL reject `pending` because it is not a case of `LoadState`
- **AND** the diagnostic SHALL list the cases of `LoadState`

### Requirement: Property-list match fragments support union narrowing
Match-style property-list fragments SHALL use the same discriminated union pattern validation,
identifier narrowing, and exhaustiveness behavior as value match expressions. When a property-list
match arm matches a union case and the scrutinee is a local identifier, property values in that arm
SHALL type check with the scrutinee narrowed to the matched case.

#### Scenario: Property-list match arm narrows union case fields
- **WHEN** a file contains `type LoadState = | failed { message:string } | idle component <Notice message:string /> = { <div>{message}</div> } let view(state:LoadState) = <Notice if state is { LoadState.failed => message=state.message else => message="" } />`
- **THEN** type checking SHALL accept `state.message` in the `LoadState.failed` property fragment
  arm
- **AND** the `else` branch SHALL cover the remaining `LoadState` cases

#### Scenario: Non-exhaustive property-list union match is rejected
- **WHEN** a file contains `type LoadState = | failed { message:string } | idle component <Notice message:string /> = { <div>{message}</div> } let view(state:LoadState) = <Notice if state is { LoadState.failed => message=state.message } />`
- **THEN** type checking SHALL reject the property-list match because `LoadState.idle` is not
  covered and there is no `else` branch

#### Scenario: Wrong-union property-list pattern is rejected
- **WHEN** a file contains `type LoadState = | failed { message:string } type SaveState = | failed component <Notice message:string /> = { <div>{message}</div> } let view(state:LoadState) = <Notice if state is { SaveState.failed => message="" else => message="" } />`
- **THEN** type checking SHALL reject `SaveState.failed` because it is not a case of `LoadState`

### Requirement: Union declarations participate in module visibility and imports
Discriminated union declarations SHALL use existing declaration visibility rules. Exported unions
SHALL be visible to importing modules through the union name, and cases SHALL be referenced through
the imported union name. Union cases SHALL NOT be imported or exported as independent top-level
declarations.

#### Scenario: Imported exported union case can be constructed
- **WHEN** library `../ui` exports `type LoadState = | idle | failed { message:string }`
- **AND** `app/main.nx` imports `../ui` and contains `let state:LoadState = <LoadState.failed message={"Offline"} />`
- **THEN** analysis SHALL resolve `LoadState.failed` through the imported `LoadState` union
- **AND** type checking SHALL accept the construction

#### Scenario: Private union is not visible to importers
- **WHEN** library `../ui` declares `private type LoadState = | idle`
- **AND** `app/main.nx` imports `../ui` and references `LoadState.idle`
- **THEN** analysis SHALL report that `LoadState` is not visible to the importing module

### Requirement: A union case field default applies across a library boundary
A union case field declared with a default SHALL be omissible at every construction of the case,
including a construction in a module that imports the union from a library, and the constructed value
SHALL carry the default. A field with neither a default nor the `?` mark SHALL remain required there.

#### Scenario: A consumer omits a defaulted field of a library union case
- **WHEN** a library declares `export type ScaleConfig = | numeric { min:int = 0 max:int = 10 step:int = 1 } | labeled { options:string+ }`
- **AND** a consumer that imports it evaluates `<ScaleConfig.numeric max=5 />`
- **THEN** analysis SHALL report no diagnostic
- **AND** the value SHALL have `min` 0, `max` 5 and `step` 1

#### Scenario: A required library union case field stays required
- **WHEN** the same consumer writes `<ScaleConfig.labeled />`
- **THEN** analysis SHALL report `missing-union-case-field` for `options`

### Requirement: Payloadless union cases support contextual construction
At a binding site whose declared type is a discriminated union, the system SHALL accept a bare case name and
SHALL resolve it against that union's payloadless cases. A bare name that matches a case requiring payload
construction SHALL be rejected, and the diagnostic SHALL direct the author to the element-style constructor,
or for a positional case to its name with parentheses. Resolution SHALL NOT require the union type to be in
lexical scope at the use site.

A resolved case SHALL lower and evaluate whether or not the using module can name its union,
including a case that inherits fields from an abstract base.

#### Scenario: Payloadless case is constructed by bare name
- **WHEN** a file contains `type LoadState = idle | loading component <View state:LoadState /> = { <div /> } let v = <View state=loading />`
- **THEN** type checking SHALL accept `loading` as a value of type `LoadState`
- **AND** interpretation SHALL produce a case value with discriminator `LoadState.loading`

#### Scenario: Bare name for a payload case is rejected
- **WHEN** a file contains `type LoadState = idle | failed { message:string } component <View state:LoadState /> = { <div /> } let v = <View state=failed />`
- **THEN** type checking SHALL reject `failed` because that case requires payload construction
- **AND** the diagnostic SHALL direct the author to `<LoadState.failed ... />`

#### Scenario: Union-typed property default accepts a bare case name
- **WHEN** a file contains `type LoadState = idle | loading external component <View state:LoadState = idle />`
- **THEN** type checking SHALL accept `idle` as the default for `state`

#### Scenario: Case of a union declared in another module is constructed by bare name
- **WHEN** a module imports a component whose property is typed by a union declared in another
  module, and does not import that union
- **THEN** a bare payloadless case name SHALL be accepted at that property
- **AND** it SHALL evaluate to the same value as the qualified form of that case

#### Scenario: Foreign case inheriting an abstract base is constructed with its base fields
- **WHEN** the union in the declaring module extends an abstract record base, and a bare payloadless
  case of it is written at a property of an imported component
- **THEN** the constructed value SHALL carry the base's fields and their defaults

#### Scenario: Bare name for a positional case is rejected
- **WHEN** `type Transform = translate(x:float64 = 0, y:float64 = 0) | rotate(degrees:float64)` types `transform`, and a file writes `transform=rotate` and `transform=translate`
- **THEN** each SHALL be rejected, and the diagnostics SHALL direct the author to `rotate(...)` and to `translate()`

### Requirement: Union declaration syntax
The parser SHALL support discriminated union declarations using the `type` keyword followed by a case list. A
case list SHALL be one or more cases separated by `|`. A leading `|` before the first case SHALL be optional
when the list holds two or more cases, and SHALL be required when the list holds exactly one case, because
`type A = B` without it is a type alias. Each case SHALL be scoped to the owning union, SHALL use an
identifier case name, and MAY declare record-like fields using the existing `PropertyDefinition` shape, in
braces or, as `positional-records` defines, in parentheses. The modifier `implicit` MAY precede one case's
name, as `implicit-union-cases` defines.

There SHALL be no separate declaration form for a closed set of constants. A union whose cases all
declare no fields, and which declares no base, is the form that scalar choices use.

#### Scenario: Union declaration with fieldless and payload cases parses
- **WHEN** a file contains `type LoadState = idle | loading | failed { message:string retryable:boolean = true } | loaded { items:Item+ }`
- **THEN** the parser and lowering SHALL preserve a union definition named `LoadState`
- **AND** the union SHALL contain cases `idle`, `loading`, `failed`, and `loaded` in source order
- **AND** the `failed` and `loaded` cases SHALL preserve their declared fields and defaults

#### Scenario: Multi-case union parses without a leading pipe
- **WHEN** a file contains `type CardSortMode = closed | open`
- **THEN** the parser and lowering SHALL preserve a union definition named `CardSortMode` with cases
  `closed` and `open`
- **AND** it SHALL be the same declaration as `type CardSortMode = | closed | open`

#### Scenario: Single-case union requires the leading pipe
- **WHEN** a file contains `type Wrapper = | only`
- **THEN** the parser and lowering SHALL preserve a union definition named `Wrapper` with the single
  case `only`

#### Scenario: A single name without a leading pipe remains a type alias
- **WHEN** a file contains `type Handle = string`
- **THEN** the declaration SHALL be a type alias
- **AND** it SHALL NOT be interpreted as a single-case discriminated union

#### Scenario: Duplicate union cases are rejected
- **WHEN** a file contains `type LoadState = idle | idle`
- **THEN** parsing, lowering, or semantic validation SHALL reject `LoadState` because case `idle`
  is declared more than once

#### Scenario: An implicit case parses
- **WHEN** a file contains `type Length = auto | implicit px { value:float64 }`
- **THEN** the union SHALL contain cases `auto` and `px`, and `px` SHALL be marked implicit

#### Scenario: Cases with parentheses parse
- **WHEN** a file contains `type Transform = translate(x:float64, y:float64) | rotate { degrees:float64 } | none`
- **THEN** the union SHALL contain the three cases, and only `translate` SHALL be positional

### Requirement: A constant case is a union case with no fields in a union with no base
A union case SHALL be a **constant case** when it declares no fields and its owning union declares
no base. Every other case SHALL be a **payload case**, including a case that declares no fields in a
union that extends an abstract base, because such a case carries the base's fields. A **constant
union** SHALL be a union all of whose cases are constant.

Constant-ness SHALL be a property of the declaration, derivable without evaluating any value, and
SHALL be the sole basis on which the system decides a case's runtime and wire representation.

#### Scenario: Fieldless case in a base-less union is constant
- **WHEN** a file contains `type Shape = circle | square { n:int }`
- **THEN** `circle` SHALL be a constant case
- **AND** `square` SHALL be a payload case
- **AND** `Shape` SHALL NOT be a constant union

#### Scenario: Every case of a base-less fieldless union is constant
- **WHEN** a file contains `type CardSortMode = closed | open`
- **THEN** both cases SHALL be constant cases
- **AND** `CardSortMode` SHALL be a constant union

#### Scenario: An abstract base makes every case a payload case
- **WHEN** a file contains `abstract type EventBase = { source:string = "ui" } type UiEvent extends EventBase = clicked { x:int } | closed`
- **THEN** `closed` SHALL be a payload case even though it declares no fields
- **AND** `UiEvent` SHALL NOT be a constant union

### Requirement: A constant case is a scalar runtime value
A constant case SHALL evaluate to a scalar runtime value that carries its owning union and its case
name, and SHALL NOT be represented as a record. A payload case SHALL evaluate to a record value
carrying its case discriminator and fields. Consumers of runtime values SHALL NOT infer a value's
kind from an empty field map or from a dotted type name.

#### Scenario: A constant case is not a record
- **WHEN** a file contains `type LoadState = idle | loading let state:LoadState = LoadState.idle`
- **THEN** the runtime value of `state` SHALL be a scalar constant-case value of `LoadState.idle`
- **AND** it SHALL NOT be a record with zero fields

#### Scenario: An empty qualified record stays a record
- **WHEN** a runtime value is a record with no fields whose type name contains a dot, and it is not
  a union case
- **THEN** first-party formatting SHALL render it in element form
- **AND** the rendered source SHALL read back as the same value

#### Scenario: A constant case of a union with payload cases is still scalar
- **WHEN** a file contains `type Shape = circle | square { n:int } let s:Shape = Shape.circle let t:Shape = <Shape.square n={2} />`
- **THEN** the value of `s` SHALL be a scalar constant-case value
- **AND** the value of `t` SHALL be a record value carrying the `Shape.square` discriminator

### Requirement: The removed enum keyword is reported with the replacement form
The system SHALL recognize `enum` in declaration position and SHALL report a diagnostic naming the
`type` declaration to write instead, rather than reporting a generic parse error. `enum` SHALL NOT
be usable as a declaration form. Recognition SHALL be limited to declaration position: text that
merely reads like the removed declaration, but sits where the language holds prose or data, SHALL
NOT be reported.

#### Scenario: An enum declaration reports the type form
- **WHEN** a file contains `enum Fit = fill | contain | cover`
- **THEN** the system SHALL reject the declaration
- **AND** the diagnostic SHALL name the replacement `type Fit = fill | contain | cover`

#### Scenario: A declaration-shaped line in prose is not reported
- **WHEN** the line `enum Fit = fill | contain | cover` appears inside element text content — raw,
  typed, or plain — or inside a comment, or inside a string literal
- **THEN** the system SHALL NOT report the removed-keyword diagnostic for it
- **AND** a real `enum` declaration elsewhere in the same file SHALL still be reported

### Requirement: Tooling and docs describe unions as one declaration form
The system SHALL update first-party syntax references, language-tour documentation, examples,
fixtures, VS Code grammars, and snippets so they recognize and document discriminated union
declarations, case constructors, and match narrowing. Documentation SHALL present the constant union
as the form scalar choices use, and SHALL NOT document a separate enum declaration form.

#### Scenario: VS Code highlights union syntax
- **WHEN** the VS Code grammar tokenizes `type LoadState = idle | failed { message:string }`
- **THEN** it SHALL highlight `type`, case separators, case names, and case fields consistently
  with surrounding NX type syntax

#### Scenario: Documentation explains scalar choices and payload cases with one form
- **WHEN** a reader opens the NX type reference documentation
- **THEN** the documentation SHALL show `type CardSortMode = closed | open` for scalar choices
- **AND** it SHALL show `type LoadState = idle | failed { message:string }` for unions with
  payload cases
- **AND** it SHALL NOT present these as two different kinds of declaration

### Requirement: Union absence is the empty value
The system SHALL represent absence as the empty value `{}` when a discriminated-union value is
expected through a type whose occurrence admits zero — an optional property `p?:Union` or an
optional type `Union?`. The system MUST NOT synthesize an undeclared fieldless case such as
`<Union>.undefined` or `Union.undefined` to represent absence, in the Rust IR runtime, the TypeScript IR
runtime or any code generation target. A declared fieldless case SHALL continue to normalize as a
scoped union case value and SHALL remain distinct from `{}`: a `State?` that holds `State.idle`
is present. Absence of a `?`-typed union SHALL be matched with the `{}` pattern, and a match over
`Union?` whose arms cover `{}` and every case SHALL be exhaustive, as `presence-operators` defines.

#### Scenario: Omitted optional union field is empty
- **WHEN** source contains `type FlowCompletion = | continue | end { message:string } type QuestionFlow = { completion?:FlowCompletion } let root(): QuestionFlow = <QuestionFlow />`
- **THEN** type checking SHALL accept the omitted optional `completion` field
- **AND** interpretation SHALL bind `completion` to the empty value
- **AND** the canonical output SHALL NOT contain a `completion` key and SHALL NOT include `$type: "FlowCompletion.undefined"`

#### Scenario: Explicit empty optional union field is empty
- **WHEN** source contains `type FlowCompletion = | continue | end { message:string } type QuestionFlow = { completion?:FlowCompletion } let root(): QuestionFlow = <QuestionFlow completion={} />`
- **THEN** type checking SHALL accept the explicit empty `completion` field
- **AND** the value SHALL equal `<QuestionFlow />`
- **AND** the normalized output SHALL NOT include a union discriminator for `completion`

#### Scenario: Declared fieldless union case remains a case value
- **WHEN** source contains `type FlowCompletion = | continue | end { message:string } let root(): FlowCompletion? = FlowCompletion.continue`
- **THEN** interpretation SHALL normalize the result as a `FlowCompletion.continue` union case
- **AND** the result SHALL remain distinct from the empty value, so `root()?` SHALL evaluate to `true`

#### Scenario: Absence of an optional union is matched with the empty pattern
- **WHEN** source contains `type FlowCompletion = | continue | end { message:string } let label(c?:FlowCompletion): string = { if c is { {} => "pending" continue => "continue" end => c.message } }`
- **THEN** type checking SHALL accept the match as exhaustive
- **AND** `label({})` SHALL evaluate to `"pending"`

### Requirement: A bare name inside braces is a case where no value has that name
Inside braces, a name that no visible value has SHALL be read as the unbraced form reads it: as the
payloadless case of that name of the union expected there, with or without an import of the union. The
expected type SHALL reach a name through the forms by which it reaches a suffixed literal, as
`unit-literals` defines: parentheses, list items, the branches of `if` and match, the body of `for`,
`let … in` and `provide`, both sides of `??`, a block's result, and a function's declared result. Each
place that gives a suffixed literal its type from a union SHALL give a name its type: a property, a
function argument, a default, an override, and the other side of `==` or `!=`.

A visible value of that name SHALL win, whatever its type is: a parameter, a prop, a state field, a local
binding, a loop variable, or a value or function of the module or of an import. In a field's default, the
field itself and the later fields of its declaration SHALL count as values, although the default can't
read them, so such a name stays an error. A type, a component or an action is not a value and SHALL NOT
win. Where the value that wins doesn't fit the place and the expected union has a case of that name, the
type error SHALL say so. It SHALL show the unbraced form, `align=end`, where the name is the whole value
of a property, and otherwise the qualified form where the file can name the union.

A name that is neither SHALL be reported once, as `undefined-identifier`, at the name. Where a union is
expected, the message SHALL name the union and suggest a case with a similar name, and for a case with a
payload it SHALL show the constructor, which for a positional case is its name with parentheses. Where no
union is expected, the name SHALL stay undefined: in a `let` without a type, as an operand of any other
operator, or as a condition or the subject of a match. There a name that is only a type, a component or an
action SHALL stay the error it is. A name before a `.`, as in `Align.end`, SHALL keep its meaning.

#### Scenario: A list
- **WHEN** `columns` has type `Track+`, `Track` has the cases `auto` and `fr { value: float64 } units { fr }`, and a file writes `columns={auto 1fr}`
- **THEN** the value SHALL be that of `columns={Track.auto <Track.fr value=1 />}`

#### Scenario: A branch
- **WHEN** a file contains `type Align = start | end`, `external component <Box align: Align />` and `component <Switch checked: boolean /> = { <Box align={if checked { end } else { start }} /> }`
- **THEN** each branch SHALL be the case of `Align`

#### Scenario: A result, an argument and a fallback
- **WHEN** a file contains `let side(a?: Align): Align = { a ?? start }` and `let s = { side(end) }`
- **THEN** both names SHALL be cases of `Align`

#### Scenario: Beside a plain value
- **WHEN** `width` has type `Length` with the cases `auto` and `implicit px { value: float64 }`, and a file writes `width={if wide { 120 } else { auto }}`
- **THEN** the branches SHALL be `Length.px` with 120 and `Length.auto`

#### Scenario: A variable wins
- **WHEN** a function has a parameter `end: Align` and its body writes `<Box align={end} />`
- **THEN** `align` SHALL be the parameter, and `<Box align=end />` in the same body SHALL be the case

#### Scenario: A variable that doesn't fit
- **WHEN** `component <Bar end: string /> = { <Box align={end} /> }` is checked
- **THEN** the error SHALL say that `align` expects `Align` and that `end` here is a `string`, and SHALL show `align=end` for the case
- **AND** for `align={if on { end } else { start }}` it SHALL show `Align.end`, or say that `Align` has the case where the file can't name it

#### Scenario: A type of the same name
- **WHEN** a file declares `type Shape = Circle | Square` and a component `Circle`, and writes `shape={Circle}` at a `Shape` property
- **THEN** the value SHALL be `Shape.Circle`

#### Scenario: A misspelled case
- **WHEN** a file writes `columns={atuo 1fr}`
- **THEN** the only error SHALL be `undefined-identifier` at `atuo`, naming `Track` and suggesting `auto`

#### Scenario: No expected union
- **WHEN** a file contains `let a = { end }` and `let b = { end == start }`, with no value of these names
- **THEN** each name SHALL be reported as undefined

#### Scenario: A comparison
- **WHEN** a file contains `let isEnd(x: Align): boolean = { x == end }`
- **THEN** `end` SHALL be the case of `Align`

#### Scenario: A default that names a later field
- **WHEN** a file contains `component <Bar align: Align = {end} end: Align = start />` or `state { end: Align = {end} }`
- **THEN** `end` in braces SHALL be reported as undefined, as `component-syntax` requires

### Requirement: A positional case is constructed by its own name where its union is expected
Where a union is expected, the name of one of its positional cases followed directly by parentheses SHALL
construct that case, with or without an import of the union. The place SHALL reach it as it reaches a bare case name.

Inside braces, a visible function of the name SHALL win, a standard function such as `merge` and a value of a
function type included. A type, a component, an action, and a value of any other type SHALL NOT win over a
case of the expected union. Where the function that wins makes the call an error, or its result doesn't fit
the place, the error SHALL also say that the union has a case of that name and show its qualified form where
the file can name the union, or the unbraced form where the call is the whole value of a property. A name that
is neither SHALL be reported once as undefined, naming the union and suggesting a case with a similar name.

At a site with no union, a case's own name SHALL NOT construct it. A site typed by one case of a union SHALL accept that
case by its name, and SHALL NOT accept its values without the name.

#### Scenario: A list of cases
- **WHEN** `transform` has type `Transform+` and a file writes `transform={translate(10, 5) rotate(45)}`
- **THEN** it SHALL equal `transform={<Transform.translate x=10 y=5 /> <Transform.rotate degrees=45 />}`

#### Scenario: Unbraced
- **WHEN** a file writes `transform=rotate(45)` where a function `rotate` is visible
- **THEN** it SHALL be the case

#### Scenario: A function of the name
- **WHEN** a file contains `let rotate(n: float64): float64 = { n }` and writes `transform={rotate(45)}`
- **THEN** the error SHALL say that `transform` expects `Transform+` and that `rotate` here is a function, and SHALL show `transform=rotate(45)`

#### Scenario: A prop of the name
- **WHEN** `component <Card scale: float64 />` writes `transform={scale(2)}` in its body
- **THEN** it SHALL be `Transform.scale` with 2
- **AND** `{scale}` SHALL be the prop

#### Scenario: A prop that is a function
- **WHEN** `component <Card rotate: <function degrees: float64 />: Transform />` writes `transform={rotate(45)}` in its body
- **THEN** the error SHALL be the one that `function-values` defines, with the element form, and SHALL also show `transform=rotate(45)` for the case

#### Scenario: A site typed by one case
- **WHEN** a match on `t: Transform` narrows `t` to its case `translate`, and that branch compares `t` with a value
- **THEN** `{t == translate(10, 5)}` SHALL be accepted there, and `{t == (10, 5)}` SHALL be an error that shows it

#### Scenario: A comparison and a branch
- **WHEN** a file writes `{t == rotate(45)}` with `t: Transform`, and `transform={if on { rotate(45) } else { none }}`
- **THEN** each SHALL be the case

#### Scenario: Omitted fields
- **WHEN** `translate(x: float64 = 0, y: float64 = 0)` is a case of `Transform`
- **THEN** `translate(10)` SHALL have `y` 0, and `translate()` SHALL have both defaults

