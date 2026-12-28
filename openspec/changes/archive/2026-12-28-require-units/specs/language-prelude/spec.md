## MODIFIED Requirements

### Requirement: The prelude declares `Percentage`
The prelude SHALL export `type Percentage = float64 units { %=0.01 }`. It is an ordinary alias: a value of the
type is a `float64`, a type built on it takes `%` as it does, and a module's own `Percentage` hides it. A number
other than 0 written there without `%` SHALL be the `missing-unit` error of any type with units, as
`unit-literals` says, and nothing SHALL depend on the type being the prelude's.

#### Scenario: A discount
- **WHEN** a file writes `let discount: Percentage = 20%` with no import
- **THEN** the value SHALL be 0.2, with nothing reported

#### Scenario: Without the sign
- **WHEN** a file writes `discount=20` and `discount=0.2` where `discount` is a `Percentage`
- **THEN** each SHALL be a `missing-unit` error, the first offering `2000%`, as the same value, and `20%`, and the second offering `20%`

#### Scenario: Zero
- **WHEN** a file writes `discount=0`
- **THEN** nothing SHALL be reported

#### Scenario: A type built on it
- **WHEN** a file declares `type Progress = Percentage where in 0.0..=1.0`
- **THEN** `0.5` at a `Progress` site SHALL be an error that offers `50%`, `50%` SHALL be 0.5, and `150%` SHALL be a `constraint-violation`

#### Scenario: A number the constraint rejects
- **WHEN** `20` and `-0.5` are written at that `Progress`
- **THEN** both SHALL be a `constraint-violation`
- **AND** `20` SHALL also be a `missing-unit` error that offers `20%` and not `2000%`, while `-0.5` SHALL be none

#### Scenario: A fallback in a calculation
- **WHEN** a file writes `{price * (1 - (discount ?? 20))}` with `discount` an optional `Percentage`
- **THEN** `20` SHALL be an error that offers `2000%`, as the same value, and `20%`

#### Scenario: A calculated value
- **WHEN** a file writes `{used / 40}` or `{1 - rate}` at a `Percentage` site, or `{rate >= 1}` with `rate` a `Percentage`
- **THEN** nothing SHALL be reported
