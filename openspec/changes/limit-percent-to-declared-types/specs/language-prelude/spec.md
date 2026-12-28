## ADDED Requirements

### Requirement: The prelude declares `Percentage`
The prelude SHALL export `type Percentage = float64 units { %=0.01 }`. It is an ordinary alias: a value of the
type is a `float64`, a type built on it takes `%` as it does, and a module's own `Percentage` hides it.

A number other than 0 that is written without `%` where `Percentage` is expected SHALL be a warning,
`percentage-without-unit`, that says what percentage the number is and how to write it. For a number of 1 or
more, either side of 0, it SHALL also offer the same digits with `%`. The value SHALL stay the number written.
The warning SHALL cover:

- every site that expects the type, through the forms by which a site's type reaches a literal, a negated number included;
- a type built on `Percentage`, in whatever module, unless it declares `units` of its own;
- the implicit case of a union whose field has such a type.

It SHALL NOT cover a number in arithmetic or in a comparison, a value read by name, or any other type that
lists `%`.

#### Scenario: A discount
- **WHEN** a file writes `let discount: Percentage = 20%` with no import
- **THEN** the value SHALL be 0.2, with nothing reported

#### Scenario: Without the sign
- **WHEN** a file writes `discount=20` and `discount=0.2` where `discount` is a `Percentage`
- **THEN** each SHALL be a `percentage-without-unit` warning, the first saying that 20 is 2000% and offering `2000%` and `20%`, the second offering `20%`
- **AND** the values SHALL be 20 and 0.2

#### Scenario: Zero
- **WHEN** a file writes `discount=0`
- **THEN** nothing SHALL be reported

#### Scenario: A list, a default and a range
- **WHEN** a file writes `{0.1 20%}` at a `Percentage+` site, `{given ?? 0.5}` at a `Percentage` site and `{0..0.5}` at a `<Range T=Percentage/>` site
- **THEN** `0.1`, `0.5` and `0.5` SHALL each be a warning

#### Scenario: A type built on it
- **WHEN** a file declares `type Progress = Percentage where in 0.0..=1.0`
- **THEN** `0.5` at a `Progress` site SHALL be a warning, `50%` SHALL be 0.5, and `150%` SHALL be a `constraint-violation`

#### Scenario: A calculated value
- **WHEN** a file writes `{used / 40}` or `{1 - rate}` at a `Percentage` site, or `{rate >= 1}` with `rate` a `Percentage`
- **THEN** nothing SHALL be reported

#### Scenario: A type of its own
- **WHEN** `0.5` is written at `type Opacity = float64 units { %=0.01 }`
- **THEN** nothing SHALL be reported
