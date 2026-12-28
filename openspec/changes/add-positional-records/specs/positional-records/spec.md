## ADDED Requirements

### Requirement: A type opts in to construction by position
A record SHALL be declared with its fields in parentheses, `type Point = (x: float64, y: float64)`, or in
braces, as today, and a union case likewise, `| translate(x: float64, y: float64)`. A type declared with
parentheses is *positional*. Its list SHALL take what a paren-style function's parameter list takes, under the
same rules: fields separated by commas, `?`, defaults, constraints, one `content` field, doc comments, and
every field that may be omitted after every field that is required. It SHALL hold at least one field, and SHALL
NOT hold a type parameter or a key clause; the diagnostics for these two SHALL say to declare the type with braces.
`implicit` and `units` SHALL work on a positional case as on another.

`abstract` SHALL be rejected on a positional record. A positional record, and a union that has a positional
case, MAY extend a base whose fields can all be omitted; a base with a required field SHALL be an error at the
declaration that names the field. The base's fields SHALL NOT be among the positions.

`type A = (B)` SHALL stay the alias that it is. `type P = (int, int)` SHALL be an error that says each field needs
a name.

#### Scenario: A record and a union
- **WHEN** a file contains `type Point = (x: float64, y: float64)` and `type Transform = translate(x: float64 = 0, y: float64 = 0) | rotate(degrees: float64)`
- **THEN** `Point` SHALL be a record with the fields `x` and `y`, and `Transform` a union with two cases, each with the fields and defaults that the same declaration in braces has

#### Scenario: A required field after an omissible one
- **WHEN** a file contains `type P = (x: float64 = 0, y: float64)`
- **THEN** `y` SHALL be rejected, naming `x` as the field that a caller may omit

#### Scenario: A type in parentheses
- **WHEN** a file contains `type Name = (string)` and `type Pick = (<function a: int />: string)?`
- **THEN** both SHALL be aliases

#### Scenario: An implicit case with units
- **WHEN** a file contains `type Length = auto | implicit px(value: float64) units { px in=96 }`
- **THEN** `width=120` and `width={px(120)}` SHALL each equal `<Length.px value=120 />`

#### Scenario: What needs braces
- **WHEN** a file contains `type Pair = (T: type, first: T)` or `type Member = (key email, email: string)`
- **THEN** each SHALL be an error that says to declare the type with `{ }`

#### Scenario: A base
- **WHEN** `abstract type Base = { note?: string }` and `type Tag extends Base = (label: string)`
- **THEN** `Tag("New")` SHALL have the label `New` and an empty `note`, and `<Tag label="New" note="x" />` SHALL be accepted
- **AND** with `note: string` in `Base`, the declaration of `Tag` SHALL be an error that names `note`

### Requirement: A positional type is constructed by name
Inside braces, a positional record's name followed directly by parentheses SHALL construct it, wherever a
function call may be written, whatever the place expects, and through every way of naming the type: an import, a
qualified name and an alias. A positional case SHALL be constructed so by its qualified name,
`Transform.rotate(45)`. A visible value or function with the name SHALL win, as `source-analysis-pipeline`
says.

The values SHALL fill the fields in the order they are declared. Every required field SHALL have a value; the
values MAY stop before any of the omissible ones, and a field left out SHALL have its default or be empty. Each value
SHALL be checked as if it were written in braces at the field of the same construction as an element: the
field's type, its constraint, numeric widening, suffixes, bare case names and implicit cases included.

#### Scenario: Anywhere
- **WHEN** a file contains `let p = {Point(10, 20)}` and `import "@nx/geometry" as geo` with `{geo.Point(10, 20)}`
- **THEN** each SHALL equal `<Point x=10 y=20 />` of its `Point`, and `p` SHALL have the type `Point`

#### Scenario: Omitted fields
- **WHEN** `type Option = (value: string, label: string, enabled: boolean = true, hint?: string)`
- **THEN** `Option("s", "Small")` SHALL have `enabled` true and an empty `hint`
- **AND** `Option("s")` SHALL be an error that names the missing `label`, and one with five values an error that says it takes 2 to 4

#### Scenario: A value that doesn't fit
- **WHEN** a file writes `Point(10, "b")`
- **THEN** the error SHALL be at `"b"` and SHALL name the field `y` and its type

#### Scenario: A field's constraint
- **WHEN** `GradientStop` has `offset: float64 where in 0.0..=1.0` and a file writes `GradientStop(2, #f00)`
- **THEN** the error SHALL be the one that `<GradientStop offset=2 color=#f00 />` has, at the `2`

#### Scenario: A space
- **WHEN** a file writes `points={Point (10, 20)}`
- **THEN** it SHALL be read as a list of a name and a value in parentheses, and the error SHALL suggest `Point(10, 20)`

### Requirement: Where one record is expected its name can be left out
Two or more values in parentheses, `(10, 20)`, SHALL construct the positional record that is the item type of the place
where they are written, with or without an import of that type. The place SHALL give them their type through
every form by which it gives one to a suffixed literal, as `unit-literals` defines, and in every place that
does so, the other side of `==` and `!=` and another such value's field included. The type of the
whole expression SHALL be what it would be had the name been written.

One value in parentheses SHALL stay that value. Where the item type is a union with an implicit case, the
values SHALL be read at that case's field, as `implicit-union-cases` defines.

#### Scenario: A list and its branches
- **WHEN** `points` has type `Point+` and a file writes `points={(0, 80) if peak { (25, 45) } else { (25, 70) } origin}` with `origin: Point`
- **THEN** the items SHALL be `Point(0, 80)`, one of the two in the branches, and `origin`

#### Scenario: A loop
- **WHEN** a file writes `points={for v, i in values { (i * 25, v) }}` with `values: float64+`
- **THEN** each item SHALL be a `Point`

#### Scenario: A result, an argument, a default and a fallback
- **WHEN** a file contains `let shift(p: Point, by: Point = (0, 0)): Point = {(p.x + by.x, p.y + by.y)}`, `{shift((1, 2), (3, 4))}` and `{at ?? (0, 0)}` with `at: Point?`
- **THEN** each SHALL be accepted, and the call SHALL be `Point(4, 6)`

#### Scenario: Values in values
- **WHEN** `type Segment = (from: Point, to: Point)` types `line` and a file writes `line=((0, 0), (10, 20))`
- **THEN** it SHALL equal `<Segment from=<Point x=0 y=0 /> to=<Point x=10 y=20 /> />`

#### Scenario: A comparison
- **WHEN** a file writes `{p == (0, 0)}` with `p: Point`
- **THEN** it SHALL compare `p` with `Point(0, 0)`

#### Scenario: Two types of the same shape
- **WHEN** `Offset` and `Point` are both declared `(x: float64, y: float64)`, and `(1, 2)` is written at a site of each
- **THEN** each SHALL be a value of its own site's type
- **AND** a value of type `Offset` at a `Point` site SHALL stay an error

### Requirement: Values without a type are reported
Values in parentheses, without a name, SHALL be reported once, at the whole expression, where their place
doesn't give them a positional record, and the message SHALL depend on what the place expects:

- nothing, `object` or an undecided type variable: that nothing says what the values are, with both remedies, a type
  annotation and a name;
- a union without an implicit case that takes them: that a case needs its name, with the union's positional cases;
- a record declared with braces: the element form of that record;
- an abstract record: that a name is needed;
- any other type: that type.

Errors in the values themselves SHALL be reported as well only where their fields are known.

#### Scenario: No type
- **WHEN** a file contains `let p = (10, 20)`
- **THEN** the error SHALL show `let p: Point = (10, 20)` or a like annotation, and a name as in `Point(10, 20)`

#### Scenario: A union
- **WHEN** a file writes `transform=(10, 5)` at a `Transform` site
- **THEN** the error SHALL say that a case needs its name and SHALL show `translate(…)` and `rotate(…)`

#### Scenario: A record in braces
- **WHEN** `type User = { name: string  age: int }` and a file writes `user=("Bob", 42)`
- **THEN** the error SHALL direct the author to `<User ... />`

#### Scenario: A scalar
- **WHEN** a file writes `width=(1, 2)` at a `float64` site
- **THEN** the error SHALL say that `width` expects `float64`

### Requirement: The form of a construction leaves no trace
A record or case constructed by position, with or without its name, SHALL give the IR, the value, the JSON and the
generated code of the element that names the same fields. Element syntax, `with`, the `.Update`, `.Props` and
`.Property` companions, spreads, matching, exported schemas and generated types SHALL be for a positional type
what they are for one declared with braces. A value of a positional type SHALL be printed as an element.

#### Scenario: Three spellings
- **WHEN** three files differ only in writing `at=(10, 20)`, `at={Point(10, 20)}` and `at=<Point x=10 y=20 />`
- **THEN** their IR and generated code SHALL be equal

#### Scenario: Updates
- **WHEN** a file writes `{p with { x=5 }}` with `p: Point`
- **THEN** it SHALL be a `Point` with `x` 5 and `y` unchanged
