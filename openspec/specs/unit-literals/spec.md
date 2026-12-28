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
type SHALL reach a literal through parentheses, a negation at a number, list items, the bounds of a range, the branches of
`if` and match, the body of `for`, both sides of `??`, a block's result and a function's declared
result. The type of the whole expression SHALL then be what it would be had each literal been
written as the value it resolves to.

A site that expects no type, `object`, or a type variable nothing has decided SHALL report every suffix,
`%` included, asking for a type. A site typed by one case of a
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
- **THEN** `50%` and `12px` SHALL each be reported, asking for a type annotation, with `Percentage` named for the first

### Requirement: A `units` clause lists suffixes and their factors
A `units { … }` clause SHALL list one or more units, each a name of ASCII letters or `%`, optionally
followed by `=` and a factor. A factor SHALL be a positive numeric literal: how many of the stored
number one of that unit is. A unit with no factor SHALL have the factor 1, except that `%` in the clause of a numeric alias SHALL have
an explicit factor; without one it SHALL be an error that offers `%=0.01`, for a type that stores a
fraction, and `%=1`, for one that stores the percentage. An empty clause, a
repeated name and a factor that is not positive SHALL be errors, as SHALL a unit that a case and the type
of its field both list with different factors. `units` SHALL remain usable as a
name.

#### Scenario: A factor may be left out
- **WHEN** two aliases of `float64` declare `units { ms s=1000 }` and `units { ms=1 s=1000 }`
- **THEN** the two clauses SHALL mean the same

#### Scenario: A percentage without a factor
- **WHEN** a file declares `type TaxRate = float64 units { % }`
- **THEN** the clause SHALL be an error that offers `%=0.01` and `%=1`
- **AND** `percent { value: float64 } units { % }` in a union SHALL be accepted

#### Scenario: A case and its field disagree
- **WHEN** a case is `relative { fraction: Rate } units { % }` and `Rate` has `units { %=0.01 }`
- **THEN** the clause SHALL be an error, since `50%` would be 50 at the union and 0.5 at the field

#### Scenario: A field named units
- **WHEN** a record or a union case declares a field `units: GradientUnits`
- **THEN** it SHALL parse as a field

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

### Requirement: Suffixes work beside operators
Beside `*` and `/`, `n%` SHALL be the fraction n divided by 100, whatever units the other operand's
type declares, and any other suffix SHALL be an error. In a chain of `+` and `-`
that is such an operand, `n%` SHALL be the same fraction when every other operand is a numeric literal or
a percentage. This SHALL reach through the forms that a site's type reaches through. An operand that is
such a form with a value whose type declares units, as `discount ?? 20%` can be, SHALL instead read its
suffixes by those units.

Where a site's type gives `%` another meaning, a percentage SHALL NOT be read as hundredths: in the
arithmetic written there, through those forms and nested operators, each such percentage, whether it scales
or is added to a fraction, SHALL be an error
that says how to write the number. Such a type is a union with a case that lists `%`, a numeric type that
lists `%` with a factor other than 0.01, or the type of the field of a case that lists `%`, whether the case
is written as an element or by position. A case that
lists `%=0.01` gives it no other meaning at its field, nor at its union when it is the implicit case. An
argument of a call and a value read by name SHALL be judged at their own sites only.

In `+`, `-` and the remainder, a suffixed literal SHALL take the units of the other operand. In a
chain of `+` and `-`, parentheses included, every suffixed operand SHALL take the units of the first
operand, from the left, whose type declares any, or, when none does, those of the type the whole
chain's site expects. An operand that is `if`, match, `??`, a negation or another of the forms counts by the values in it, whether or
not it holds a suffixed literal; a product, a remainder and a range don't count. In an ordering or equality comparison it SHALL take the type of the other side,
which for equality MAY be a union or a range; where that is a number without units, it SHALL take the units of
the first value in the other side's sum or form that has any. Between numbers, a side that is itself such a
form SHALL be read by its own value first. Where both sides of an equality hold suffixed literals and no
number among their values has units, a union, a range or a record declared with `( )` among those values SHALL
give both sides their type; two ranges that are both written there, as in
`{(0%..half) == (0%..half)}`, have none and SHALL be errors. An operand of unknown type, a call of an
undefined function included, SHALL be reported alone, with no error about a suffix beside it. A type's units SHALL apply there as at a site: a suffix that they do not
list is an error, `%` included, and where there are no units at all every suffix is an error.

Beside a string in `+`, a suffixed literal SHALL be an error that suggests writing it in the text.

#### Scenario: Scaling by a percentage
- **WHEN** `space` is 16 at a type with `units { px }`
- **THEN** `{space * 50%}` SHALL be 8

#### Scenario: Scaling by a sum
- **WHEN** `price` is 50 at `float64`
- **THEN** `{price * (1 - 20%)}` and `{price * if member { 1 - 20% } else { 1 }}`, with `member` true, SHALL be 40
- **AND** `{(price + 10%) * 2}` SHALL be an error that says `float64` lists no `%`

#### Scenario: Scaling where a percentage means something else
- **WHEN** `part` is a `float64` and a file writes `{part * 100%}` at a type with `units { %=2.55 }`, or `<Length.percent value={part * 100%} />` where that case lists `%`
- **THEN** each SHALL be an error
- **AND** `{part * 50%}` SHALL be accepted at `float64`, at a type with `units { px }` and at one with `units { %=0.01 }`

#### Scenario: Adding to a fraction where a percentage means something else
- **WHEN** `half` is 0.5 at a type with `units { %=0.01 }` and a file writes `width={half + 10%}` at a union with a case that lists `%`, or `{half + 10%}` at a type with `units { %=2.55 }`
- **THEN** each SHALL be an error

#### Scenario: A default beside an operator
- **WHEN** `discount?` has a type with `units { %=0.01 }` and `channel?` one with `units { %=2.55 }`
- **THEN** in `{price * (1 - (discount ?? 20%))}` and `{(discount ?? 0) + 20%}` the literal SHALL be 0.2, and in `{2 * (channel ?? 20%)}` it SHALL be 51
- **AND** `{(channel ?? 20%) >= 50%}` SHALL compare with 127.5, and `{(discount + 10%) > 50%}`, with `discount` present, with 0.5

#### Scenario: Comparing ranges
- **WHEN** `r` is a `<Range T=Duration/>` and `d` a `Duration`
- **THEN** `{r == (0s..d)}`, `{(0s..d) == r}` and, with `r` optional, `{(r ?? (0s..d)) == (0s..1.5s)}` SHALL read the bounds as `Duration`s

#### Scenario: A negated sum
- **WHEN** `price` is 50 at `float64`
- **THEN** `{price * -(1 - 20%)}` SHALL be -40

#### Scenario: A sum of written numbers with no type
- **WHEN** a file writes `let keep = {1 - 20%}`
- **THEN** the error SHALL ask for a type and offer `0.2`

#### Scenario: A sum with units inside a product
- **WHEN** `channel` is 200 at a type with `units { %=2.55 }`
- **THEN** `{(channel - 20%) * 2}` SHALL be 298

#### Scenario: Adding a percentage to a number without units
- **WHEN** `n` is a `float64` and a file writes `{n + 10%}` or `{n > 50%}`
- **THEN** each SHALL be an error that says `float64` lists no `%`

#### Scenario: Adding a percentage to a length
- **WHEN** `fontSize` has a type with `units { px }`
- **THEN** `{fontSize + 50%}` SHALL be an error that lists `px`

#### Scenario: Adding a percentage to a fraction
- **WHEN** `opacity` is 0.5 at `float64 where in 0.0..=1.0 units { %=0.01 }`, declared as an alias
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

### Requirement: A type without units takes no suffix
At a numeric type that declares no units, every suffix SHALL be an error, `%` included. For `%` at a
floating-point type the error SHALL offer the fraction as a number and a type that takes it: the prelude's
`Percentage` at `float64`, where the module sees it, and otherwise an alias with
`units { %=0.01 }` at the site's own width. At the field of a union case that lists `%` it SHALL instead offer the number that
the case would store, in a sum too. A type whose values are fractions SHALL take percentages by declaring
`units { %=0.01 }` or being built on `Percentage`.

#### Scenario: A coordinate
- **WHEN** `x=50%` is written at `float64` or at `float64 where finite`
- **THEN** it SHALL be an error that offers `0.5` and the type `Percentage`
- **AND** at `float32` it SHALL offer `0.5` and an alias of `float32` with `units { %=0.01 }`

#### Scenario: The number inside a percentage case
- **WHEN** a file writes `<Length.percent value=50% />` and the case is `percent { value: float64 } units { % }`
- **THEN** it SHALL be an error that offers `50`, and `width=50%` at `Length` SHALL be `<Length.percent value=50 />`
- **AND** at `relative { fraction: float64 } units { %=0.01 }` the error SHALL offer `0.5`

#### Scenario: An opacity
- **WHEN** `opacity=50%` is written at `type Opacity = float64 where in 0.0..=1.0 units { %=0.01 }`
- **THEN** the value SHALL be 0.5

#### Scenario: A range alone is not enough
- **WHEN** `opacity=50%` is written at `float64 where in 0.0..=1.0`
- **THEN** it SHALL be an error

#### Scenario: A rate above one
- **WHEN** `growth=150%` is written at `type Rate = float64 units { %=0.01 }`
- **THEN** the value SHALL be 1.5

#### Scenario: Out of range
- **WHEN** `opacity=150%` is written at that `Opacity`
- **THEN** the `constraint-violation` SHALL say that 150% is 1.5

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

