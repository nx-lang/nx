## ADDED Requirements

### Requirement: A union marks one case implicit
A union case SHALL accept the modifier `implicit` before its name. A union SHALL have at most one
implicit case. The case SHALL have exactly one field, inherited fields included, that has neither a
default nor `?`; that field is the one a plain value fills. The field's type SHALL have no
occurrence. The declaration SHALL be an error when a value of the union would itself satisfy the
field's type, as it would `object`, the union, or a record the union extends. `implicit` SHALL remain
usable as a name, a case's included.

#### Scenario: A second implicit case
- **WHEN** two cases of one union are marked `implicit`
- **THEN** the second SHALL be an error naming the first

#### Scenario: A case that can't hold one value
- **WHEN** an implicit case has no field, has two fields without defaults, or has a field typed `float64+`
- **THEN** the declaration SHALL be an error that says an implicit case needs one required field

#### Scenario: Other fields have defaults
- **WHEN** a case is `implicit solid { color: Color  opacity: float64 = 1 }`
- **THEN** it SHALL be accepted, and `fill=#f00` SHALL be that case with `opacity` 1

#### Scenario: A field that takes the union
- **WHEN** an implicit case of `Fill` has its one field typed `object` or `Fill`
- **THEN** the declaration SHALL be an error

#### Scenario: A case named implicit
- **WHEN** a file contains `type Kind = implicit | explicit`
- **THEN** it SHALL declare two cases with those names, and neither SHALL be marked

### Requirement: A plain value at a union is its implicit case
Where a site's item type is a union with an implicit case, a value that satisfies the union SHALL be
kept as it is. Any other value SHALL be checked as if it were written at the implicit case's field, and
when it is accepted there, the result SHALL be equal in every respect to constructing the case with
that value: the literal's width, numeric widening, the field's constraint and the other fields'
defaults included. The union's implicit case SHALL apply whether or not the file imports the union.

This SHALL hold at every site where numeric widening does, and for any expression. One value SHALL go
through at most one implicit case: a value that only the implicit case of the field's own union would
accept SHALL be an error. A bare name SHALL select only a case of the expected union.

#### Scenario: Literals
- **WHEN** `type Length = | auto | implicit px { value: float64 } units { px } | percent { value: float64 } units { % }` types `width`
- **THEN** `width=120` SHALL equal `<Length.px value=120 />`, as `width=120px` does
- **AND** `width=50%`, `width=auto` and `width=<Length.percent value=5 />` SHALL mean what they mean without the modifier

#### Scenario: A computed value
- **WHEN** a file writes `width={size * 2}` with `size: int`
- **THEN** it SHALL be `Length.px` with the `float64` that `size * 2` widens to

#### Scenario: A value that is not a number
- **WHEN** `type Paint = | none | implicit color { color: Color }` types `fill`
- **THEN** `fill=#f00` and `fill={accent}`, with `accent: Color`, SHALL be `Paint.color` with that color

#### Scenario: Defaults, results and arguments
- **WHEN** a file writes `width: Length = 120` in a record, `let w: Length = 120`, `let f(n: int): Length = { n }`, and `g(120)` where `g` takes a `Length`
- **THEN** each SHALL be the implicit case

#### Scenario: The field's constraint
- **WHEN** the field is `value: float64 where >= 0.0`
- **THEN** `width=-5` SHALL be reported as a constraint violation
- **AND** `width={n}` with `n: float64` SHALL be checked when it runs, as it is at the field

#### Scenario: Two steps
- **WHEN** `type Insets = | implicit all { value: Length } | none` types `padding`
- **THEN** `padding={w}` with `w: Length` SHALL be `Insets.all`
- **AND** `padding=20` SHALL be an error

#### Scenario: No implicit case
- **WHEN** no case of the union is marked
- **THEN** `width=120` SHALL be an error, as it is without this capability

### Requirement: Each branch and each item is read on its own
The site SHALL reach a plain value through the forms by which it reaches a suffixed literal:
parentheses, list items, the branches of `if` and match, the body of `for`, both sides of `??`, a
block's result and a function's declared result. Each value reached SHALL be kept or read as the
implicit case on its own, whatever the others are, and the type of the whole SHALL be what it would be
had the cases been written out.

An expression that can hold no value or several SHALL be read item by item, with its number of items
unchanged, and SHALL be evaluated once.

#### Scenario: Branches of different kinds
- **WHEN** a file writes `width={if a { n } else { if b { other } else { 50% } }}` with `n: float64` and `other: Length`
- **THEN** the branches SHALL be `Length.px` with `n`, `other` itself, and `Length.percent` with 50

#### Scenario: A list
- **WHEN** `columns` has type `Track+` with `implicit fixed { value: float64 }` and `fr { value: float64 } units { fr }`
- **THEN** `columns={80 1fr size}` SHALL be `Track.fixed` with 80, `Track.fr` with 1 and `Track.fixed` with `size`

#### Scenario: A sequence of plain values
- **WHEN** a file writes `columns={sizes}` with `sizes: float64+` holding 80 and 120
- **THEN** the result SHALL be two `Track.fixed` values, 80 and 120

#### Scenario: An optional value
- **WHEN** a file writes `width={n}` with `n: float64?`, at a site typed `Length?`
- **THEN** an empty `n` SHALL leave `width` empty, and 5 SHALL be `Length.px` with 5
- **AND** `width={n ?? auto_width}` with `auto_width: Length` SHALL be `Length.px` or `auto_width`

### Requirement: Operators and patterns don't read a plain value as a case
An operand SHALL NOT be read as an implicit case because of the operand beside it, and neither SHALL a
match pattern. Where a comparison of a union with a plain value is rejected and the implicit case
would take the value, the diagnostic SHALL name the case.

#### Scenario: A comparison
- **WHEN** a file writes `{width == 120}` with `width: Length`
- **THEN** it SHALL be an error that names `Length.px`
- **AND** `{width == 120px}` SHALL be accepted

### Requirement: A mismatch names the implicit case
When a value satisfies neither a union nor its implicit case's field, the diagnostic SHALL name the
union, the implicit case and the type of its field. When the value fits the field's type but fails the
field's own check, that check's diagnostic SHALL be the only one.

#### Scenario: A string at a length
- **WHEN** a file writes `width="wide"`
- **THEN** the diagnostic SHALL say that a `Length` is expected, or a `float64` for `Length.px`

### Requirement: An implicit case leaves no trace
A program SHALL have the same IR, runtime values, canonical output and generated code whether a value
is written plainly or as the case. Neither the IR format nor a runtime SHALL have a notion of an
implicit case.

#### Scenario: The same IR
- **WHEN** one program writes `width={n}` and another `width=<Length.px value={n} />`
- **THEN** their IR SHALL differ at most in source positions

### Requirement: Hover shows the case
Hover on a value that is read as an implicit case SHALL show the case as well as the value's own type,
and hover on the union SHALL show which case is implicit.

#### Scenario: Hover on a number
- **WHEN** the author hovers `120` in `width=120`
- **THEN** the text SHALL include `Length.px`
