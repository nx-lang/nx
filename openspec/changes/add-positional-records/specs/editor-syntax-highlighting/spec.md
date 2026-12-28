## ADDED Requirements

### Requirement: Positional declarations and constructions are scoped
In a declaration with parentheses, each field SHALL be scoped as a parenthesized function parameter is, and
the names of the record and of its cases as they are with braces. The values of an unbraced construction SHALL
be scoped as `RhsExpression`s are, and those of a braced one as expressions. The name before an unbraced
construction SHALL be scoped as a case name, and inside braces as a call's name is. The parentheses and commas
SHALL be scoped as those of a call.

#### Scenario: A declaration
- **WHEN** a file contains `export type Step = (seconds: float64, state: State = idle)`
- **THEN** `state` and `seconds` SHALL be scoped as property names, `State` and `float64` as types, and `idle` as a case

#### Scenario: Values over several lines
- **WHEN** a file contains an attribute `points={` followed by a line `(0, #f00)` and a line `(1, idle)`
- **THEN** the numbers and the color SHALL have the scopes that they have as attribute values, and what follows the closing brace SHALL be scoped as it is today
