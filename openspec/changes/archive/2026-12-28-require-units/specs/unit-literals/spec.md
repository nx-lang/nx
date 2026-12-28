## ADDED Requirements

### Requirement: A written number has one of its type's units
Where a type's units are not `optional`, a plain number written as a value of the type SHALL be an error,
`missing-unit`, that says how to write it. 0 SHALL be accepted, however it is spelled. The value SHALL stay the
number written, so that no other error follows from the missing unit.

The error SHALL cover:

- every site that expects the type, through the forms by which a site's type reaches a literal, a negated number included;
- the field of a union's implicit case, where a plain number is written at the union;
- a number that stands in for a value of such a type in an operand of arithmetic or of a comparison, as the right side of
  `??` or a branch of `if` or match beside one can, where a suffix would be read by the units of that type and accepted.

It SHALL NOT cover any other number in arithmetic or in a comparison, a value read by name, a match pattern, a
`where` bound, a unit's factor, a number that is an error because the type can't hold it, or a number that
comes from the host.

The error SHALL offer only what is accepted there, and SHALL say which choice keeps the value. Where the type has a
unit with the factor 1, it SHALL offer the same digits in each unit, that one first. Where it has none, it SHALL offer
the same value in the first unit, if that can be written exactly, and for a number of 1 or more, either side of 0, also
the same digits in each unit. A choice outside the type's constraint SHALL be left out. At a union where another case
lists the unit, a choice SHALL be the implicit case written out as an element, by a name that the module has for the union,
an alias included. Where it has no name for it, the error SHALL say so and name the units instead. Where no choice is left, the error SHALL
name the type's units, but where the number itself is outside the constraint, that error SHALL stand alone.

#### Scenario: A duration
- **WHEN** `type Duration = float64 units { ms s=1000 }` types a site and a file writes `250` there
- **THEN** it SHALL be a `missing-unit` error that offers `250ms`, as the same value, and `250s`
- **AND** `0`, `0.0`, `250ms` and `0.25s` SHALL be accepted

#### Scenario: Every kind of site
- **WHEN** a file writes `let d: Duration = 250`, `delay: Duration = 250` as a default, `<Fade delay=250 />`, `wait(250)` and `(250, 1s)` at a positional record, where each expects a `Duration`
- **THEN** each `250` SHALL be an error

#### Scenario: Branches, lists and ranges
- **WHEN** a file writes `{if slow { 250 } else { 1s }}` and `{given ?? 250}` at a `Duration` site, `{100 1s}` at a `Duration+` site and `{0..250}` at a `<Range T=Duration/>` site
- **THEN** `250`, `250`, `100` and `250` SHALL each be an error, and the `0` SHALL not

#### Scenario: A calculated value
- **WHEN** `d` is a `Duration` and `n` a `float64`, and a file writes `{n * 2}`, `{d + 100}` or `{n}` at a `Duration` site, or `{d > 250}`
- **THEN** nothing SHALL be reported

#### Scenario: A stand-in in a calculation
- **WHEN** `delay` is an optional `Duration`, `d` a `Duration`, and a file writes `{(delay ?? 250) + 1s}`, `{2 * (delay ?? 250)}` or `{2 * if slow { 250 } else { d }}`
- **THEN** each `250` SHALL be an error
- **AND** `{delay ?? 250}` at a `float64` site SHALL be none, as `250ms` would be an error there

#### Scenario: A stand-in that can't take its suffix
- **WHEN** `discount` is an optional `Percentage` and a file writes `{(discount ?? 0.2) * 2}` at a type with `units { %=2.55 }`, or `{-(discount ?? 0.2)}` at a union where another case lists `%`
- **THEN** `0.2` SHALL be accepted, since `20%` is an error in both places, as "Suffixes work beside operators" says

#### Scenario: Optional units
- **WHEN** `type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }` types a site
- **THEN** `0.5` and `50%` SHALL be the same value, with nothing reported

#### Scenario: An alias of an alias
- **WHEN** a file declares `type Delay = Duration where <= 5000.0` and `type Loose = Duration optional units { ms s=1000 }`
- **THEN** `250` SHALL be an error at a `Delay` site and accepted at a `Loose` site

#### Scenario: A choice the constraint rejects
- **WHEN** a file writes `250` at that `Delay`
- **THEN** the error SHALL offer `250ms` and not `250s`

#### Scenario: Nothing to suggest
- **WHEN** a file writes `100` at `type Turn = float64 where >= 0.0 && < 360.0 units { turn=360 }`, or `0.5` at `type Wait = float64 units { min=60 h=3600 }`
- **THEN** each SHALL be an error that names the units, since neither value can be written exactly in one
- **AND** `400` at `Turn` SHALL be a `constraint-violation` alone

#### Scenario: A percentage that isn't a hundredth
- **WHEN** `type RgbChannel = float64 units { %=2.55 }` types a site, `channel` is an optional `RgbChannel`, and a file writes `128` there and `{(channel ?? 128) * 2}`
- **THEN** each `128` SHALL be an error

#### Scenario: A union's implicit case
- **WHEN** `type Hide = | implicit after { delay: Duration } | never` types a site
- **THEN** `250` SHALL be an error that offers `250ms` and `250s`, and `<Hide.after delay=250 />` SHALL be the same error
- **AND** at `type Length = | implicit px { value: float64 } units { px }`, `120` SHALL be accepted, since `float64` lists no units

#### Scenario: A case that takes the unit
- **WHEN** `20` is written at `type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }`
- **THEN** the error SHALL offer `<Len.part value=2000% />`, as the same value, and `<Len.part value=20% />`, and not `20%`

## MODIFIED Requirements

### Requirement: A numeric alias declares units
A type alias whose target is a numeric type without an occurrence SHALL accept a `units` clause after
its type and any `where` clause; on an alias of another type it SHALL be an error. `optional` before the
clause SHALL make the units optional: a plain number may be written there. `optional` SHALL remain usable as a
name, a case's included. An alias of an alias with units SHALL have the same units, optional or not, unless it declares its
own clause, which replaces both.

At a site of such a type, a listed suffix SHALL give the number multiplied by its factor, a plain
number SHALL be unscaled and, unless the units are optional, reported as "A written number has one of its type's
units" says, and any other suffix SHALL be an error that lists the units. `%` SHALL be
listed like any other unit to be accepted there.

Units SHALL NOT affect type equality, satisfaction, encoding or operations. Reading a declared name,
field, environment value or call result SHALL keep its type's units, as SHALL an occurrence, a type
argument, a `let` without an annotation and a widened width. Where `if`, `??` or a list joins types,
the result SHALL keep units only when every side has the same ones, which SHALL be optional when they are on any side. An operator's result has no
units.

A value declared without an annotation, and a call of a function with no declared result, SHALL have the
units of its inferred type wherever it is read, as `type-inference` says, so a suffixed literal beside
one SHALL be read as beside an annotated one.

#### Scenario: A value without an annotation, read from another module
- **WHEN** one module declares `export let u = {d}`, with `d` a `Duration`, and another reads
  `{u > 1s}` and `{u + 1s}`
- **THEN** each literal SHALL be 1000
- **AND** `{u + 50%}` SHALL be the error it is when `u` is declared as `export let u: Duration = {d}`,
  unless `Duration` lists `%`

#### Scenario: A value declared further down
- **WHEN** a file has `let long = {u > 1s}` and, below it, `let u = {d}`, with `d` a `Duration`
- **THEN** the literal SHALL be 1000

#### Scenario: Scaling
- **WHEN** `type Duration = float64 where finite && >= 0.0 units { ms s=1000 }` types a site
- **THEN** `1.5s` and `1500ms` SHALL be the same value

#### Scenario: A percentage is not a unit
- **WHEN** `fontSize=50%` is written at a type with `units { px }`
- **THEN** the error SHALL list `px`

#### Scenario: A type stores percentages its own way
- **WHEN** `type RgbChannel = float64 units { %=2.55 }` types a site
- **THEN** `100%` SHALL be exactly 255 and `50%` SHALL be 127.5

#### Scenario: Aliases stay transparent
- **WHEN** a value of an alias with units is given to a property of another numeric alias with the same base and constraint
- **THEN** type checking SHALL accept it

#### Scenario: An integer type
- **WHEN** `type FileSize = int units { B KB=1024 }` types a site
- **THEN** `1.5KB` SHALL be 1536
- **AND** `0.3KB` SHALL be reported as `unit-literal-not-whole`

#### Scenario: A value named optional
- **WHEN** a file declares `type optional = float64`, `type Field = { optional: boolean }` and `type Rate = optional optional units { %=0.01 }`
- **THEN** each SHALL parse, and `Rate` SHALL be a `float64` with optional units
- **AND** `type A = | implicit optional { value: float64 } | none` SHALL declare an implicit case named `optional`, and `units` SHALL be usable there in the same way

### Requirement: A union case declares its units
A union case SHALL accept a `units` clause after its fields. The case SHALL have exactly one field,
inherited fields included, of a numeric type with no occurrence; anything else SHALL be an error at
the clause. `optional` before the clause SHALL be an error that suggests `implicit`, which says whether a plain number
is accepted at the union, or on an implicit case that suggests leaving `optional` out. A unit listed by two cases of one union SHALL be an error. A case without the clause
SHALL take no suffix, whatever its name.

At a union site, a suffix SHALL select the case that lists it, and the literal SHALL be equal in every
respect to constructing that case with the number multiplied by the factor, including the field's own
checks. A suffix that no case lists SHALL be read at the field of the union's implicit case, when it
has one and the field's type is a numeric type that has that unit or a union with a case that lists it.
Otherwise it SHALL be an error that lists the suffixes accepted there, those of the implicit case's
field included, or says that it accepts none. The units of any other field's type SHALL apply only
where that field itself is written, not at the union.

#### Scenario: Unit and percentage cases
- **WHEN** `type Length = | auto | px { value: float64 } units { px in=96 } | percent { value: float64 } units { % }` types a site
- **THEN** `12px` SHALL equal `<Length.px value=12 />`, `1in` SHALL equal `<Length.px value=96 />` and `50%` SHALL equal `<Length.percent value=50 />`

#### Scenario: A unit named differently from its case
- **WHEN** a case is `fraction { value: float64 } units { fr }`
- **THEN** `2fr` SHALL be that case with 2
- **AND** `2fraction` SHALL be an error that lists `fr`

#### Scenario: A case with no clause
- **WHEN** `type Shape = | circle { radius: float64 } | square { side: float64 }` types a site
- **THEN** `10circle` SHALL be an error

#### Scenario: Two cases claim a unit
- **WHEN** two cases of one union list `px`
- **THEN** the second SHALL be an error naming the first

#### Scenario: The field's constraint applies
- **WHEN** the case is `fr { value: float64 where > 0.0 } units { fr }`
- **THEN** `0fr` SHALL be reported as a constraint violation

#### Scenario: A clause on a case that cannot hold one number
- **WHEN** a case with no field, with two fields, or with a string field has a `units` clause
- **THEN** the clause SHALL be an error

#### Scenario: A unit of the implicit case's field
- **WHEN** `type Hide = | implicit after { delay: Duration } | never` types a site and `Duration` declares `units { ms s=1000 }`
- **THEN** `1.5s` SHALL equal `<Hide.after delay=1.5s />`

#### Scenario: The implicit case's field is a union
- **WHEN** `type Insets = | implicit all { value: Length } | none` types `padding`, and `Length` has cases that list `px` and `%`
- **THEN** `padding=20px` SHALL equal `<Insets.all value=20px />` and `padding=5%` SHALL equal `<Insets.all value=5% />`
- **AND** `padding=20kg` SHALL be an error that lists `px` and `%`

#### Scenario: A percentage is not a fraction at a union
- **WHEN** a union has `implicit px { value: float64 }` and no case that lists `%`
- **THEN** `50%` SHALL be an error

#### Scenario: Optional units on a case
- **WHEN** a case is `px { value: float64 } optional units { px }`
- **THEN** the clause SHALL be an error that suggests `implicit px`

### Requirement: Conversion is exact and rounded at most once
The converted number SHALL be computed exactly in decimal. A result that is a whole number SHALL
follow the rules of a plain integer literal at the site: exactness at a floating-point type and range
at an integer type, with their existing diagnostics. Any other result SHALL be rounded once to the
site's floating-point type. A suffixed literal SHALL so equal the plain literal that spells its
result.

#### Scenario: Percentages equal their decimals
- **WHEN** `7%` and `0.07`, or `33.3%` and `0.333`, are written at a `float64` or `float32` alias with `optional units { %=0.01 }`
- **THEN** each pair SHALL be equal

#### Scenario: A whole number out of range
- **WHEN** `9999999999KB` is written at an `int32` alias with `units { B KB=1024 }`
- **THEN** it SHALL be reported as `integer-literal-out-of-range`

### Requirement: A resolved suffix leaves no trace
A program written with suffixes SHALL have the same evaluated values, JSON, generated code and IR,
apart from source provenance, as the same program written with the numbers or cases they resolve to. Whether a type's
units are optional SHALL change none of them either.

#### Scenario: Same IR for a case
- **WHEN** two programs differ only in writing `12px` or the equal case of a union the module does not import, through an exported alias or component that names it
- **THEN** the two SHALL evaluate to equal values

#### Scenario: Same IR
- **WHEN** two programs differ only in writing `1.5s` or `1500.0` at a site whose type declares `optional units { ms s=1000 }`
- **THEN** their IR SHALL be equal apart from spans, retained source and fingerprint

### Requirement: Hover shows what a suffix resolved to
Hovering a suffixed literal SHALL show the value it resolved to and its type as hover spells types, and hovering an alias SHALL show its units, with
`optional` where they are.

#### Scenario: A duration
- **WHEN** the author hovers `1.5s` at a `Duration` site
- **THEN** the hover SHALL show `1500` and `float64 where finite && >= 0.0`
