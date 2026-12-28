## MODIFIED Requirements

### Requirement: Suffixed literals and units are scoped
A suffixed literal's number SHALL be scoped `constant.numeric` and its suffix `keyword.other.unit`,
and a `%` that is a remainder SHALL stay an operator. `units` SHALL be scoped as a keyword only where
it begins a clause, and `optional` only where it precedes one.

#### Scenario: Percentage and remainder
- **WHEN** a line contains `{50%}` and another contains `{n % 2}`
- **THEN** the first `%` SHALL be scoped as a unit and the second as an operator

#### Scenario: Optional units
- **WHEN** a file contains `type Opacity = float64 optional units { %=0.01 }` and `type Field = { optional: boolean }`
- **THEN** the first `optional` SHALL be scoped as a keyword and the second as a name
