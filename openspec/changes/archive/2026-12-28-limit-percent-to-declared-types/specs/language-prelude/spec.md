## ADDED Requirements

### Requirement: The prelude declares `Percentage`
The prelude SHALL export `type Percentage = float64 units { %=0.01 }`. It is an ordinary alias: a value of the
type is a `float64`, a type built on it takes `%` as it does, and a module's own `Percentage` hides it.

A number other than 0 that is written without `%` where `Percentage` is expected SHALL be a warning,
`percentage-without-unit`, that says what percentage the number is and how to write it. For a number of 1 or
more, either side of 0, it SHALL also offer the same digits with `%`. It SHALL offer only what is accepted
there: a percentage outside the type's constraint is left out, and where none is left the constraint's error
stands alone. At a union where another case lists `%`, it SHALL offer the implicit case written out as an
element. The value SHALL stay the number written.
The warning SHALL cover:

- every site that expects the type, through the forms by which a site's type reaches a literal, a negated number included;
- a type built on `Percentage`, in whatever module, unless it declares `units` of its own;
- the implicit case of a union whose field has such a type;
- the right side of a `??` whose left side has such a type, as an operand of arithmetic or of a comparison where a number with `%` would be read as hundredths.

It SHALL NOT cover any other number in arithmetic or in a comparison, a value read by name, a number that is
an error because a `float64` can't hold it, or any other type that lists `%`.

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

#### Scenario: A number the constraint rejects
- **WHEN** `20` and `-0.5` are written at that `Progress`
- **THEN** both SHALL be a `constraint-violation`
- **AND** `20` SHALL also be a warning that offers `20%` and not `2000%`, while `-0.5` SHALL be no warning

#### Scenario: A union where `%` is another case
- **WHEN** `0.2` is written at `type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }`
- **THEN** the warning SHALL offer `<Len.part value=20% />`

#### Scenario: A fallback in a calculation
- **WHEN** a file writes `{price * (1 - (discount ?? 20))}` with `discount` an optional `Percentage`
- **THEN** `20` SHALL be a warning
- **AND** `{discount ?? 20}` at a `float64` site, or at a type with `units { %=2.55 }`, SHALL be none, as `20%` would be an error or 51 there

#### Scenario: A calculated value
- **WHEN** a file writes `{used / 40}` or `{1 - rate}` at a `Percentage` site, or `{rate >= 1}` with `rate` a `Percentage`
- **THEN** nothing SHALL be reported

#### Scenario: A type of its own
- **WHEN** `0.5` is written at `type Opacity = float64 units { %=0.01 }`
- **THEN** nothing SHALL be reported
