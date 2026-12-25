## ADDED Requirements

### Requirement: A number may carry a suffix
A suffixed literal SHALL be a decimal integer or real literal followed, with no space, by `%` or by
one or more ASCII letters. It SHALL be one literal wherever a numeric literal is admitted as a value:
in unbraced values, defaults and braced expressions. A hexadecimal literal SHALL take no suffix. `%`
separated from the number, or after anything but a number, SHALL remain the remainder operator, and
element text SHALL be unaffected.

A suffixed literal SHALL NOT be accepted in a match pattern or a `where` bound; the diagnostic SHALL
say so.

#### Scenario: Unbraced and braced
- **WHEN** a file writes `<Box width=50% />` and `<Box width={50%} />` where `width` is a union with a `percent` case
- **THEN** both SHALL give the same value

#### Scenario: Remainder is unaffected
- **WHEN** a file evaluates `10 % 3` and, with `i` bound to 5, `i%2`
- **THEN** the results SHALL be 1 and 1

#### Scenario: A remainder glued to its operands is reported
- **WHEN** a file contains `{10%3}`
- **THEN** the error SHALL suggest `10 % 3`

#### Scenario: An exponent without a fraction is reported
- **WHEN** a file contains `1e3`
- **THEN** the error SHALL suggest `1.0e3`

#### Scenario: Text keeps its meaning
- **WHEN** an element's text content is `Save 50% today`
- **THEN** the text SHALL be unchanged

### Requirement: The site's type gives a suffix its meaning
A suffixed literal SHALL be resolved against the item type its site expects, and never against
lexical scope. Resolution SHALL reach the literal through list items, `if` and match results, and
`??`. A suffix SHALL resolve whether or not the type that defines it is imported. A site that expects
no type SHALL resolve `%` as a `float64` fraction and SHALL report any other suffix.

#### Scenario: No import is needed
- **WHEN** a property's type is a union from a library the file does not import by name
- **THEN** `width=12px` SHALL resolve to that union's `px` case

#### Scenario: A sequence
- **WHEN** `columns` has type `Track+` and `Track` has a case `fr { value: float64 }`
- **THEN** `columns={1fr 2fr}` SHALL be the two `Track.fr` values 1 and 2

#### Scenario: A branch
- **WHEN** a file writes `width={if wide { 50% } else { 12px }}` at a `Length` site
- **THEN** each branch SHALL resolve against `Length`

#### Scenario: No type
- **WHEN** a file contains `let half = 50%` and `let gap = 12px`
- **THEN** `half` SHALL be the `float64` 0.5
- **AND** `12px` SHALL be reported, asking for a type annotation

### Requirement: At a union a suffix names a case
At a union site the suffix SHALL name the case of the same name, and `%` SHALL name the case
`percent`. The case SHALL have exactly one field, inherited fields included, of a numeric type with
no occurrence. The literal SHALL be equal in every respect to constructing the case with the number
as written, including the field's own checks.

#### Scenario: Unit and percentage cases
- **WHEN** `type Length = | auto | px { value: float64 } | percent { value: float64 }` types a site
- **THEN** `12px` SHALL equal `<Length.px value=12 />` and `50%` SHALL equal `<Length.percent value=50 />`

#### Scenario: The field's constraint applies
- **WHEN** the case is `fr { value: float64 where > 0.0 }`
- **THEN** `0fr` SHALL be reported as a constraint violation

#### Scenario: An unknown suffix
- **WHEN** `12em` is written at a `Length` site
- **THEN** the error SHALL name `Length` and list `px` and `%`

#### Scenario: A case that cannot be written this way
- **WHEN** the suffix names a case with no field, or with several
- **THEN** the error SHALL show how that case is written

### Requirement: A numeric alias declares units
A type alias whose target is a numeric type without an occurrence SHALL accept
`units { name = factor … }` after its type and any `where` clause. A name SHALL be ASCII letters or `%`. A
factor SHALL be a positive numeric literal: how many of the type's own units one of that unit is. An
empty clause, a repeated name, another target type and a factor that is not positive SHALL be
errors. An alias of an alias with units SHALL have the same units unless it declares its own, which
replace them. `units` SHALL remain usable as a name.

At a site of such a type, a listed suffix SHALL give the number multiplied by its factor, a plain
number SHALL be unscaled, and any other suffix SHALL be an error that lists the units. `%` SHALL be
listed like any other unit to be accepted there.

Units SHALL NOT affect type equality, satisfaction, encoding or operations.

#### Scenario: Scaling
- **WHEN** `type Duration = float64 where finite && >= 0.0 units { ms = 1 s = 1000 }` types a site
- **THEN** `1.5s`, `1500ms` and `1500` SHALL be the same value

#### Scenario: A percentage is not a unit
- **WHEN** `fontSize=50%` is written at a type with `units { px = 1 }`
- **THEN** the error SHALL list `px`

#### Scenario: A type stores percentages its own way
- **WHEN** `type RgbChannel = float64 units { % = 2.55 }` types a site
- **THEN** `100%` SHALL be exactly 255 and `50%` SHALL be 127.5

#### Scenario: Aliases stay transparent
- **WHEN** a value of an alias with units is given to a property of another numeric alias with the same base and constraint
- **THEN** type checking SHALL accept it

#### Scenario: An integer type
- **WHEN** `type FileSize = int units { B = 1 KB = 1024 }` types a site
- **THEN** `1.5KB` SHALL be 1536
- **AND** `0.3KB` SHALL be an error, since it is not a whole number

### Requirement: Elsewhere a percentage is a fraction
At a floating-point type that declares no units, `n%` SHALL be n divided by 100, and any other suffix
SHALL be an error. At an integer type without units every suffix SHALL be an error.

#### Scenario: An opacity
- **WHEN** `opacity=50%` is written at `float64 where in 0.0..=1.0`
- **THEN** the value SHALL be 0.5

#### Scenario: Out of range
- **WHEN** `opacity=150%` is written there
- **THEN** the `constraint-violation` SHALL say that 150% is 1.5

### Requirement: Conversion is correctly rounded
The converted number SHALL be the exact decimal result rounded once to the site's numeric type, and
SHALL equal the plain literal that spells that result.

#### Scenario: Percentages equal their decimals
- **WHEN** `7%` and `0.07`, or `33.3%` and `0.333`, are written at a `float64` or `float32` site
- **THEN** each pair SHALL be equal

### Requirement: Suffixes work beside arithmetic and comparison operators
As an operand of an arithmetic or ordering operator, `n%` SHALL be the fraction, whatever units the
other operand's type declares. Another suffix SHALL
take the units of the other operand's type for `+`, `-`, `%`, ordering and equality, and otherwise
SHALL be an error. For equality with a union operand, a suffixed literal SHALL resolve against that
union. Beside a string in `+`, a suffixed literal SHALL be an error suggesting text.

#### Scenario: Scaling by a percentage
- **WHEN** `space` is 16 at a type with `units { px = 1 }`
- **THEN** `{space * 50%}` SHALL be 8

#### Scenario: Adding a unit
- **WHEN** `d` is a `Duration` of 200
- **THEN** `{d + 1s}` SHALL be 1200 and `{d > 1s}` SHALL be `false`

#### Scenario: No units to read
- **WHEN** `n` is a `float64` and a file writes `{n + 1s}`
- **THEN** the error SHALL say that `float64` declares no units

### Requirement: A resolved suffix leaves no trace
A program written with suffixes SHALL have the same evaluated values, JSON, generated code and IR,
apart from source provenance, as the same program written with the numbers or cases they resolve to.

#### Scenario: Same IR
- **WHEN** two programs differ only in writing `1.5s` or `1500.0` at a `Duration` site
- **THEN** their IR SHALL be equal apart from spans, retained source and fingerprint

### Requirement: Hover shows what a suffix resolved to
Hovering a suffixed literal SHALL show its value and type, and hovering an alias SHALL show its units.

#### Scenario: A duration
- **WHEN** the author hovers `1.5s` at a `Duration` site
- **THEN** the hover SHALL show `1500` and `Duration`
