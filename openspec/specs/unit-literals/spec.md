# unit-literals Specification

## Purpose
Number literals with a suffix, such as `50%`, `12px` and `1.5s`: how they are written, the `units`
clauses by which a numeric type or a union case gives a suffix its meaning, and how the type at a
literal's site turns it into a plain number or a union case.
## Requirements
### Requirement: A number may carry a suffix
A suffixed literal SHALL be a decimal integer or real literal followed, with no space, by `%` or by
one or more ASCII letters. It SHALL be one literal wherever a numeric literal is admitted as a value:
in unbraced values, defaults and braced expressions. A hexadecimal literal SHALL take no suffix. `%`
separated from the number, or after anything but a number, SHALL remain the remainder operator, and
element text SHALL be unaffected.

A suffixed literal SHALL NOT be accepted in a match pattern or a `where` bound; the diagnostic SHALL
say so.

#### Scenario: Unbraced and braced
- **WHEN** a file writes `<Box width=50% />` and `<Box width={50%} />` where a case of `width`'s union lists `%`
- **THEN** both SHALL give the same value

#### Scenario: Remainder is unaffected
- **WHEN** a file evaluates `10 % 3` and, with `i` bound to 5, `i%2`
- **THEN** the results SHALL be 1 and 1

#### Scenario: A remainder glued to its operands is reported
- **WHEN** a file contains `{10%3}`, `{10%n}` or `{10%(n)}`
- **THEN** each SHALL be an error that suggests spaces around `%`, and none SHALL be read as a list
- **AND** `{10%-n}` SHALL be an error that suggests `10 % -n` and `10% - n`

#### Scenario: An exponent without a fraction is reported
- **WHEN** a file contains `1e3`
- **THEN** the error SHALL suggest `1.0e3`

#### Scenario: Text keeps its meaning
- **WHEN** an element's text content is `Save 50% today`
- **THEN** the text SHALL be unchanged

### Requirement: The site's type gives a suffix its meaning
A suffixed literal SHALL be resolved against the item type its site expects, and never against
lexical scope. A suffix SHALL resolve whether or not the type that defines it is imported. The site's
type SHALL reach a literal through parentheses, list items, the bounds of a range, the branches of
`if` and match, the body of `for`, both sides of `??`, a block's result and a function's declared
result. The type of the whole expression SHALL then be what it would be had each literal been
written as the value it resolves to.

A site that expects no type, `object`, or a type variable nothing has decided SHALL resolve `%` as a
`float64` fraction and SHALL report any other suffix, asking for a type. A site typed by one case of a
union SHALL accept that case's units. At any other site that is neither numeric nor a union, a string
or a record included, a suffixed literal SHALL be an error that names the site's type; at a `string`
site it SHALL suggest quotes.

#### Scenario: No import is needed
- **WHEN** a property's type is a union from a library the file does not import by name
- **THEN** `width=12px` SHALL resolve to that union's case that lists `px`

#### Scenario: A sequence
- **WHEN** `columns` has type `Track+` and `Track` has a case `fr { value: float64 } units { fr }`
- **THEN** `columns={1fr 2fr}` SHALL be the two `Track.fr` values 1 and 2

#### Scenario: A branch
- **WHEN** a file writes `width={if wide { 50% } else { 12px }}` at a `Length` site
- **THEN** each branch SHALL resolve against `Length`

#### Scenario: A loop and a range
- **WHEN** a file writes `columns={for c in cols { 1fr }}` at a `Track+` site and, with `type Seconds = float64 units { ms s=1000 }`, `{0s..1.5s}` at a `<Range T=Seconds/>` site
- **THEN** each item SHALL be `Track.fr` with 1, and the range SHALL run from 0 to 1500

#### Scenario: Text
- **WHEN** a string-typed property is written `label=50%`
- **THEN** the error SHALL suggest `label="50%"`

#### Scenario: No type
- **WHEN** a file contains `let half = 50%` and `let gap = 12px`
- **THEN** `half` SHALL be the `float64` 0.5
- **AND** `12px` SHALL be reported, asking for a type annotation

### Requirement: A `units` clause lists suffixes and their factors
A `units { … }` clause SHALL list one or more units, each a name of ASCII letters or `%`, optionally
followed by `=` and a factor. A factor SHALL be a positive numeric literal: how many of the stored
number one of that unit is. A unit with no factor SHALL have the factor 1. An empty clause, a
repeated name and a factor that is not positive SHALL be errors. `units` SHALL remain usable as a
name.

#### Scenario: A factor may be left out
- **WHEN** two aliases of `float64` declare `units { ms s=1000 }` and `units { ms=1 s=1000 }`
- **THEN** the two clauses SHALL mean the same

#### Scenario: A field named units
- **WHEN** a record or a union case declares a field `units: GradientUnits`
- **THEN** it SHALL parse as a field

### Requirement: A union case declares its units
A union case SHALL accept a `units` clause after its fields. The case SHALL have exactly one field,
inherited fields included, of a numeric type with no occurrence; anything else SHALL be an error at
the clause. A unit listed by two cases of one union SHALL be an error. A case without the clause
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

### Requirement: A numeric alias declares units
A type alias whose target is a numeric type without an occurrence SHALL accept a `units` clause after
its type and any `where` clause; on an alias of another type it SHALL be an error. An alias of an
alias with units SHALL have the same units unless it declares its own, which replace them.

At a site of such a type, a listed suffix SHALL give the number multiplied by its factor, a plain
number SHALL be unscaled, and any other suffix SHALL be an error that lists the units. `%` SHALL be
listed like any other unit to be accepted there.

Units SHALL NOT affect type equality, satisfaction, encoding or operations. Reading a declared name,
field, environment value or call result SHALL keep its type's units, as SHALL an occurrence, a type
argument, a `let` without an annotation and a widened width. Where `if`, `??` or a list joins types,
the result SHALL keep units only when every side has the same ones. An operator's result has no
units.

Some values have no known type where they are read: a value declared without an annotation, read in
another module or in the initializer of a value declared before it, and a call of a function with no
declared result, read in a value's initializer or in a function declared before it. A suffixed
literal that would take its units from one, `%` included, SHALL be an error that asks for an
annotation. A literal whose site has units, or that stands beside `*` or `/`, takes none from it and
SHALL be read as beside any other value.

#### Scenario: A value without an annotation, read from another module
- **WHEN** one module declares `export let u = {d}`, with `d` a `Duration`, and another reads
  `{u > 1s}`, or `{u + 50%}` at a `float64` site
- **THEN** each literal SHALL be an error that asks for an annotation where `u` is declared
- **AND** neither SHALL be an error once `u` is declared as `export let u: Duration = {d}` and
  `Duration` lists both units
- **AND** `{u + 1s}` at a `Duration` site SHALL be accepted either way

#### Scenario: Scaling
- **WHEN** `type Duration = float64 where finite && >= 0.0 units { ms s=1000 }` types a site
- **THEN** `1.5s`, `1500ms` and `1500` SHALL be the same value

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

### Requirement: Elsewhere a percentage is a fraction
At a floating-point type that declares no units, `n%` SHALL be n divided by 100, and any other suffix
SHALL be an error. At an integer type without units every suffix SHALL be an error.

#### Scenario: An opacity
- **WHEN** `opacity=50%` is written at `float64 where in 0.0..=1.0`
- **THEN** the value SHALL be 0.5

#### Scenario: Out of range
- **WHEN** `opacity=150%` is written there
- **THEN** the `constraint-violation` SHALL say that 150% is 1.5

### Requirement: Conversion is exact and rounded at most once
The converted number SHALL be computed exactly in decimal. A result that is a whole number SHALL
follow the rules of a plain integer literal at the site: exactness at a floating-point type and range
at an integer type, with their existing diagnostics. Any other result SHALL be rounded once to the
site's floating-point type. A suffixed literal SHALL so equal the plain literal that spells its
result.

#### Scenario: Percentages equal their decimals
- **WHEN** `7%` and `0.07`, or `33.3%` and `0.333`, are written at a `float64` or `float32` site
- **THEN** each pair SHALL be equal

#### Scenario: A whole number out of range
- **WHEN** `9999999999KB` is written at an `int32` alias with `units { B KB=1024 }`
- **THEN** it SHALL be reported as `integer-literal-out-of-range`

### Requirement: Suffixes work beside operators
Beside `*` and `/`, `n%` SHALL be the fraction n divided by 100, whatever units the other operand's
type declares, and any other suffix SHALL be an error.

In `+`, `-` and the remainder, a suffixed literal SHALL take the units of the other operand. In a
chain of `+` and `-`, parentheses included, every suffixed operand SHALL take the units of the first
operand, from the left, whose type declares any, or, when none does, those of the type the whole
chain's site expects. In an ordering or equality comparison it SHALL take the type of the other side,
which for equality MAY be a union. A type's units SHALL apply there as at a site: `%` that they do not
list is an error, and where there are no units at all `%` is the fraction and any other suffix is an
error.

Beside a string in `+`, a suffixed literal SHALL be an error that suggests writing it in the text.

#### Scenario: Scaling by a percentage
- **WHEN** `space` is 16 at a type with `units { px }`
- **THEN** `{space * 50%}` SHALL be 8

#### Scenario: Adding a percentage to a length
- **WHEN** `fontSize` has a type with `units { px }`
- **THEN** `{fontSize + 50%}` SHALL be an error that lists `px`

#### Scenario: Adding a percentage to a fraction
- **WHEN** `opacity` is 0.5 at `float64 where in 0.0..=1.0`
- **THEN** `{opacity + 10%}` SHALL be 0.6 and `{opacity == 50%}` SHALL be `true`

#### Scenario: Comparing at a type with its own percentages
- **WHEN** `channel` is 200 at a type with `units { %=2.55 }`
- **THEN** `{channel > 50%}` SHALL compare it with 127.5

#### Scenario: A chain
- **WHEN** `d` is a `Duration` of 200
- **THEN** `{d + 1s + 50ms}` and `{d + (1s + 50ms)}` SHALL be 1250, and `{d > 1s}` SHALL be `false`

#### Scenario: A chain of literals takes the site's units
- **WHEN** `{1s + 50ms}` is written at a `Duration` site
- **THEN** it SHALL be 1050

#### Scenario: No units to read
- **WHEN** `n` is a `float64` and a file writes `{n + 1s}` where no type is expected
- **THEN** the error SHALL say that `float64` declares no units

### Requirement: A resolved suffix leaves no trace
A program written with suffixes SHALL have the same evaluated values, JSON, generated code and IR,
apart from source provenance, as the same program written with the numbers or cases they resolve to.

#### Scenario: Same IR for a case
- **WHEN** two programs differ only in writing `12px` or the equal case of a union the module does not import, through an exported alias or component that names it
- **THEN** the two SHALL evaluate to equal values

#### Scenario: Same IR
- **WHEN** two programs differ only in writing `1.5s` or `1500.0` at a `Duration` site
- **THEN** their IR SHALL be equal apart from spans, retained source and fingerprint

### Requirement: Hover shows what a suffix resolved to
Hovering a suffixed literal SHALL show the value it resolved to and its type as hover spells types, and hovering an alias SHALL show its units.

#### Scenario: A duration
- **WHEN** the author hovers `1.5s` at a `Duration` site
- **THEN** the hover SHALL show `1500` and `float64 where finite && >= 0.0`

