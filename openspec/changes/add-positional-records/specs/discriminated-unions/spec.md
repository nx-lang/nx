## MODIFIED Requirements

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
The parser SHALL support discriminated union declarations using the `type` keyword followed by a
case list. A case list SHALL be one or more cases separated by `|`. A leading `|` before the first
case SHALL be optional when the list holds two or more cases, and SHALL be required when the list
holds exactly one case, because `type A = B` without it is a type alias. Each case SHALL be scoped
to the owning union, SHALL use an identifier case name, and MAY declare record-like fields using the
existing `PropertyDefinition` shape, in braces or, as `positional-records` defines, in parentheses. The modifier `implicit` MAY precede one case's name, as
`implicit-union-cases` defines.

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

Inside braces, a visible value of the name SHALL win, whatever its type is, by the rule for a bare case name. A type,
a component or an action of the name SHALL NOT win over a case of the expected union. Where the value that wins
gives a result that doesn't fit the place, the type error SHALL say that the union has a case of that name and
show its qualified form where the file can name the union, or the unbraced form where the call is the whole
value of a property. A name that is neither SHALL be reported once as undefined, naming the union and suggesting
a case with a similar name.

At a site with no union, a case's own name SHALL NOT construct it.

#### Scenario: A list of cases
- **WHEN** `transform` has type `Transform+` and a file writes `transform={translate(10, 5) rotate(45)}`
- **THEN** it SHALL equal `transform={<Transform.translate x=10 y=5 /> <Transform.rotate degrees=45 />}`

#### Scenario: Unbraced
- **WHEN** a file writes `transform=rotate(45)` where a function `rotate` is visible
- **THEN** it SHALL be the case

#### Scenario: A function of the name
- **WHEN** a file contains `let rotate(n: float64): float64 = { n }` and writes `transform={rotate(45)}`
- **THEN** the error SHALL say that `transform` expects `Transform+` and that `rotate` here is a function, and SHALL show `transform=rotate(45)`

#### Scenario: A comparison and a branch
- **WHEN** a file writes `{t == rotate(45)}` with `t: Transform`, and `transform={if on { rotate(45) } else { none }}`
- **THEN** each SHALL be the case

#### Scenario: Omitted fields
- **WHEN** `translate(x: float64 = 0, y: float64 = 0)` is a case of `Transform`
- **THEN** `translate(10)` SHALL have `y` 0, and `translate()` SHALL have both defaults
