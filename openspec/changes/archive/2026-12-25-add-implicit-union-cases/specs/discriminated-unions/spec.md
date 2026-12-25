## MODIFIED Requirements

### Requirement: Union declaration syntax
The parser SHALL support discriminated union declarations using the `type` keyword followed by a
case list. A case list SHALL be one or more cases separated by `|`. A leading `|` before the first
case SHALL be optional when the list holds two or more cases, and SHALL be required when the list
holds exactly one case, because `type A = B` without it is a type alias. Each case SHALL be scoped
to the owning union, SHALL use an identifier case name, and MAY declare record-like fields using the
existing `PropertyDefinition` shape. The modifier `implicit` MAY precede one case's name, as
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
