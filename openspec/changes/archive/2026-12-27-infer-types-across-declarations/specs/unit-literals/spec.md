## MODIFIED Requirements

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
