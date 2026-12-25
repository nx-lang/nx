## MODIFIED Requirements

### Requirement: A named value matches a key by its type
A named value SHALL match a suggestion key when its type has that key, or, for a key that is an
alias of a primitive, when its declared type is an alias whose chain of aliases passes through that
alias, or, for a key that is a record type, when its type is a record the type checker accepts
where that record is expected through inheritance. A named value without a declared type SHALL
match by its inferred type, where a union case's element, such as `<Paint.color … />`, has its
union's type. A value whose type is optional SHALL NOT match. A property typed by an alias of a
token type, such as `ButtonGap = Spacing`, SHALL get only the values declared with that alias or an
alias of it, not those of `Spacing`.

A named value SHALL also match the key of a union with an implicit case when it matches the key of the
type of that case's field, inherited or not. This SHALL go through one implicit case only: where that
field is itself typed by a union with an implicit case, the values of that second case's field SHALL NOT
match the first union. A value that matches a union both ways SHALL be suggested for it once.

#### Scenario: A user alias of a token type
- **WHEN** a document declares `type ButtonGap = Spacing` and `let gap: ButtonGap = 6`
- **THEN** `gap` SHALL be suggested for a property typed `Spacing`
- **AND** a `let tight: Spacing = 2` SHALL NOT be suggested for a property typed `ButtonGap`

#### Scenario: An untyped color
- **WHEN** a document declares `let brandRed = #e11d48`
- **THEN** `brandRed` SHALL be suggested for a property typed `Color`

#### Scenario: An untyped number
- **WHEN** a document declares `let gap = 12`
- **THEN** `gap` SHALL NOT be suggested for a property typed `Spacing`

#### Scenario: A color at a paint
- **WHEN** a document imports `@nx/graphics` and `@nx/design`, declares `let sunset: Paint = #f59e0b`, and
  asks for the suggestions of `Circle`'s `fill`, typed `Paint`, whose implicit case is `color { color: Color }`
- **THEN** they SHALL include `env.color.accent`, `standardPalette.blue600` and `sunset`
- **AND** they SHALL NOT include `env.space.md`

#### Scenario: A union over a token type
- **WHEN** a document declares `type Gap = | none | implicit step { value: Spacing }`
- **THEN** the suggestions for a property typed `Gap` SHALL include `env.space.md`

#### Scenario: A union over a bare number
- **WHEN** a document declares `type Length = | auto | implicit px { value: float64 }` and
  `let size: float64 = 12`
- **THEN** `size` SHALL NOT be suggested for a property typed `Length`

#### Scenario: Two implicit cases
- **WHEN** a document also declares `type Insets = | none | implicit all { size: Gap }`
- **THEN** the suggestions for a property typed `Insets` SHALL include the document's `Gap` values and
  SHALL NOT include `env.space.md`

## ADDED Requirements

### Requirement: A union with an implicit case is suggested values of known type
A union with an implicit case SHALL be suggested only values whose type the checker knows at the place,
since any other is an error there. So for the key of such a union:

- a value without a declared type that another module declares SHALL NOT be suggested, nor its fields;
- a value of the document without a declared type, and each of its fields, SHALL list in `self` every
  top-level value and environment value of the document declared above it, beside those that would read it
  in a cycle.

The key of a `let` without a declared type can be such a union's too, when its value is one of the
union's cases. A value that matches the union only through its implicit case SHALL list that `let` in
`self`, since writing it there would make the `let` a plain value.

For every other key, a value without a declared type SHALL be suggested as the requirements above say.

#### Scenario: Another file's value without a type
- **WHEN** `brand.nx` declares `export let theirs = #0f0` and `export let ours: Color = #0f0`, and a
  document imports it
- **THEN** both SHALL be suggested for a property typed `Color`
- **AND** `ours` SHALL be suggested for a property typed `Paint`, and `theirs` SHALL NOT

#### Scenario: A value declared further down
- **WHEN** a document declares `let above = <Circle … />`, then `let red = #f00`, then
  `let below = <Circle … />`, and a component `Dot`
- **THEN** the suggestion `red` for `Paint` SHALL list `above` in `self`, and neither `below` nor `Dot`
- **AND** the suggestion `red` for `Color` SHALL list none of the three

#### Scenario: A let without a type
- **WHEN** a document declares `let red: Color = #f00`, `let paint = <Paint.color color=#00f />` and
  `let typed: Paint = <Paint.color color=#00f />`
- **THEN** the suggestion `red` for `Paint` SHALL list `paint` in `self`, and not `typed`

#### Scenario: What is offered can be written
- **WHEN** a name suggested for `Circle`'s `fill` is written at one, in a declaration that is its `scope`
  if it has one and that its `self` does not list
- **THEN** it SHALL NOT be reported
