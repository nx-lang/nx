## MODIFIED Requirements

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
