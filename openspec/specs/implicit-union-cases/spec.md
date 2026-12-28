# implicit-union-cases Specification

## Purpose
Define how a union marks one case `implicit`, so that a plain value such as `120` or `#f00` written
where the union is expected becomes that case.
## Requirements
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

This SHALL hold at every site that gives a value a type: properties, content, defaults, record and
`.Update` fields, component state, environment defaults and overrides, annotated `let`s, declared
results, arguments and list items; and for any expression but these:

- A suffixed literal SHALL be read as `unit-literals` says. In a sum it SHALL be an error unless the
  units come from the other operand: `{size + 50%}` at a union has no one number to be.
- An expression with a percentage read as hundredths, as `{part * 100%}` and `{rate + 10%}` have, SHALL be an
  error where a case of the union lists `%`, as `unit-literals` says, since there it could be meant as that
  case. The error SHALL say how to write the plain number and the case. This SHALL NOT apply where that case
  is the implicit one and lists `%=0.01`, since both readings are then the same.
- A bare name SHALL select only a case of the expected union.
- A run of element text SHALL NOT be read as an implicit case. A braced value in content SHALL.
- A function value SHALL NOT be converted because of its result, and which function types are compatible
  SHALL be unchanged. An implicit case whose field has a function type takes a function as any value.

One value SHALL go through at most one implicit case: a value that only the implicit case of the
field's own union would accept SHALL be an error.

#### Scenario: Literals
- **WHEN** `type Length = | auto | implicit px { value: float64 } units { px } | percent { value: float64 } units { % }` types `width`
- **THEN** `width=120` SHALL equal `<Length.px value=120 />`, as `width=120px` does
- **AND** `width=50%`, `width=auto` and `width=<Length.percent value=5 />` SHALL mean what they mean without the modifier

#### Scenario: A computed value
- **WHEN** a file writes `width={size * 2}` with `size: int`
- **THEN** it SHALL be `Length.px` with the `float64` that `size * 2` widens to

#### Scenario: A number scaled by a percentage
- **WHEN** a file writes `width={part * 100%}`, `width={part * 100% - 8}`, `width={size * (1 - 20%)}` or `width={if wide { size * 50% } else { 12 }}` at that `Length`
- **THEN** each percentage SHALL be an error that names `Length.percent`
- **AND** `{size * 50%}` SHALL be the implicit case at a union with no case that lists `%`, and at one whose implicit case lists `%=0.01`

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

#### Scenario: Content
- **WHEN** `Row` has `content sizes: Track+` with `implicit fixed { value: float64 }`, and a file writes `<Row>{80}{1fr}</Row>`
- **THEN** the items SHALL be `Track.fixed` with 80 and `Track.fr` with 1

#### Scenario: Element text
- **WHEN** `type Label = | implicit text { value: string } | none` types the content of `Button`
- **THEN** `<Button>{"Save"}</Button>` SHALL be `Label.text`
- **AND** `<Button>Save</Button>` SHALL be an error that suggests the braced string

#### Scenario: Updates, state and environment values
- **WHEN** a file writes `box with { width=12 }`, a component state field `w: Length = 12`, an environment value `gap: Length = 12` and `provide env.gap=20`
- **THEN** each SHALL be the implicit case

#### Scenario: A type argument
- **WHEN** a file writes `<Pair T=Length a={other} b=120 />`, where `a` and `b` have type `T`
- **THEN** `b` SHALL be `Length.px` with 120

#### Scenario: A union the file does not import
- **WHEN** a file imports a component whose `width` is a `Length`, and not `Length` itself
- **THEN** `width=120` SHALL be `Length.px` with 120

#### Scenario: A function result
- **WHEN** a function declared to return `float64` is given where a function returning `Length` is expected
- **THEN** it SHALL be an error, as it is without the modifier

#### Scenario: No implicit case
- **WHEN** no case of the union is marked
- **THEN** `width=120` SHALL be an error, as it is without this capability

### Requirement: Each branch and each item is read on its own
The site SHALL reach a plain value through the forms by which it reaches a suffixed literal:
parentheses, list items, the branches of `if` and match, the body of `for`, `let … in` or `provide`,
both sides of `??`, a block's result and a function's declared result. Each value reached SHALL be kept
or read as the implicit case on its own, whatever the others are, and the type of the whole SHALL be
what it would be had the cases been written out.

An expression that can hold no value or several SHALL be read item by item. `{xs}` SHALL have the value
of `{for x in xs { <Case field={x} /> }}`, the field's own check included, and SHALL match its items by
position, whatever `key` clause their type has. The number of items SHALL be unchanged, and the
expression SHALL be evaluated once.

#### Scenario: Branches of different kinds
- **WHEN** a file writes `width={if a { n } else { if b { other } else { 50% } }}` with `n: float64` and `other: Length`
- **THEN** the branches SHALL be `Length.px` with `n`, `other` itself, and `Length.percent` with 50

#### Scenario: A match and a loop
- **WHEN** a file writes `width={if size is { small => 80 else => 50% }}` and `columns={for n in sizes { n }}`
- **THEN** 80 SHALL be `Length.px`, 50 SHALL be `Length.percent`, and each `n` SHALL be `Track.fixed`

#### Scenario: A list
- **WHEN** `columns` has type `Track+` with `implicit fixed { value: float64 }` and `fr { value: float64 } units { fr }`
- **THEN** `columns={80 1fr size}` SHALL be `Track.fixed` with 80, `Track.fr` with 1 and `Track.fixed` with `size`

#### Scenario: A sequence of plain values
- **WHEN** a file writes `columns={sizes}` with `sizes: float64+` holding 80 and 120
- **THEN** the result SHALL be two `Track.fixed` values, 80 and 120

#### Scenario: A repeated item with a key
- **WHEN** the implicit case's field has a record type with `key id`, and a sequence at the site holds one record twice
- **THEN** it SHALL be accepted, as it is at a site typed with the record

#### Scenario: An optional value
- **WHEN** a file writes `width={n}` with `n: float64?`, at a site typed `Length?`
- **THEN** an empty `n` SHALL leave `width` empty, and 5 SHALL be `Length.px` with 5
- **AND** `width={n ?? auto_width}` with `auto_width: Length` SHALL be `Length.px` or `auto_width`

### Requirement: A value of unknown type is not passed through
A site whose union has an implicit case SHALL keep a value, or read it as that case, by the value's
inferred type where it is declared without an annotation or is a call of a function without a result
type, wherever that declaration is, as `type-inference` says. A value whose type is not known SHALL NOT reach the site as it is: it
SHALL be reported there, unless an error has been reported for it already, in this module or another. A
default that reads a field before it in its own record or union case SHALL know that field's declared type.

#### Scenario: An imported value without an annotation
- **WHEN** another module has `export let size = 12` and a file writes `width={size}` or `width={size * 2}` at a `Length` whose `px` case is implicit
- **THEN** each SHALL be `Length.px`, as it is with `export let size: int = 12`

#### Scenario: An imported value of the union
- **WHEN** another module has `export let half = <Length.percent value=50 />` and a file writes `width={half}`
- **THEN** it SHALL be that value, unchanged

#### Scenario: A default that reads a sibling
- **WHEN** a record declares `size: float64 = 3  width: Length = {size}`
- **THEN** `width` SHALL default to `Length.px` with `size`
- **AND** with `width` declared first and a top-level `let size: float64 = 5`, `width` SHALL default to `Length.px` with 5, whatever the type of the field `size`

#### Scenario: A value declared later in the file
- **WHEN** a file has `let card = <Card width={size} />` and, below it, `let size = 12`
- **THEN** `width={size}` SHALL be `Length.px` with 12
- **AND** the same SHALL hold for `width={size()}` and `let size() = { 12 }`

#### Scenario: A value with an error
- **WHEN** another module has `export let size = {nope}`, with no `nope`, and a file writes `width={size}`
- **THEN** only the undefined name SHALL be reported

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
union, the implicit case and the type of its field. It SHALL suggest only what would be accepted: the
bare names of cases for a string, unless the implicit case takes a string. When the value fits the
field's type but fails the field's own check, that check's diagnostic SHALL be the only one.

#### Scenario: A string at a length
- **WHEN** a file writes `width="wide"`
- **THEN** the diagnostic SHALL say that a `Length` is expected, or a `float64` for `Length.px`

#### Scenario: A value that may be empty
- **WHEN** a file writes `width={n}` with `n: float64?`, at a site typed `Length`
- **THEN** the diagnostic SHALL say that the value may be empty, and name `??`

### Requirement: An implicit case leaves no trace
A program SHALL have the same IR, runtime values, canonical output and generated code whether a value
is written plainly or as the case, except that a loop written out by hand over items whose type has a
`key` clause has that key. Neither the IR format nor a runtime SHALL have a notion of an
implicit case.

#### Scenario: The same IR
- **WHEN** one program writes `width={n}` and another `width=<Length.px value={n} />`
- **THEN** their IR SHALL differ at most in source positions

#### Scenario: The same IR for a sequence
- **WHEN** one program writes `columns={sizes}` and another `columns={for s in sizes { <Track.fixed value={s} /> }}`, with and without a constraint on the field
- **THEN** their IR SHALL differ at most in source positions and in the loop's name

### Requirement: Hover shows the case
Hover on a value that is read as an implicit case SHALL show the case as well as the value's own type,
and hover on the union SHALL show which case is implicit.

#### Scenario: Hover on a number
- **WHEN** the author hovers `120` in `width=120`
- **THEN** the text SHALL include `Length.px`

### Requirement: Values in parentheses reach the implicit case's field
Where a union with an implicit case is expected, values in parentheses without a name SHALL be read at the
implicit case's field, and SHALL be that case with the record that they construct there. The construction
SHALL NOT count as the one step that a value may take. Beside `==` or `!=` the implicit case SHALL NOT be
used, as for any plain value, and the error SHALL name it. Values in parentheses SHALL NOT fill the fields of
the implicit case itself, whose name is needed for that. A name with parentheses SHALL construct only a case
of the expected union, never one of the implicit case's field.

#### Scenario: A record in the implicit case
- **WHEN** `type Place = | implicit at(point: Point) | center` types `place`, and a file writes `place=(10, 20)`
- **THEN** it SHALL equal `<Place.at point=<Point x=10 y=20 /> />`

#### Scenario: A comparison
- **WHEN** a file writes `{place == (10, 20)}` with `place: Place`
- **THEN** it SHALL be an error that names `Place.at`, and `{place == at((10, 20))}` SHALL be accepted

#### Scenario: A case of the field's union
- **WHEN** `type Insets = | implicit all(value: Length)` types `padding`, `Length` has the case `px(value: float64)`, and a file writes `padding=px(20)`
- **THEN** it SHALL be an error that shows `all(px(20))`

#### Scenario: The case's other fields
- **WHEN** `type Fill = | implicit solid(color: Color, opacity: float64 = 1)` types `fill`
- **THEN** `fill=(#f00, 0.5)` SHALL be an error that shows `solid(…)`, and `fill=solid(#f00, 0.5)` SHALL be accepted

#### Scenario: Two steps
- **WHEN** the implicit case of a union holds another union, whose implicit case holds a `Point`
- **THEN** `(10, 20)` at the first union SHALL be an error, as a value of type `Point` is

