## ADDED Requirements

### Requirement: Suffixed literals and units are scoped
A suffixed literal's number SHALL be scoped `constant.numeric` and its suffix `keyword.other.unit`,
and a `%` that is a remainder SHALL stay an operator. `units` SHALL be scoped as a keyword only where
it begins a clause.

#### Scenario: Percentage and remainder
- **WHEN** a line contains `{50%}` and another contains `{n % 2}`
- **THEN** the first `%` SHALL be scoped as a unit and the second as an operator
