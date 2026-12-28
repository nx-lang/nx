## MODIFIED Requirements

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

## ADDED Requirements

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
