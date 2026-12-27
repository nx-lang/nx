## ADDED Requirements

### Requirement: Spreads are highlighted
In a property list, on one line or several and inside a fragment, `...` SHALL be scoped as a spread
operator. A bare operand SHALL be scoped as the same name is in a braced expression, and a braced one as an
expression. The `...` of a function type SHALL keep its scope.

#### Scenario: A spread and a function type
- **WHEN** a file contains `<Box ...theme.card padding=24 />` and `type View = <function ... />: object`
- **THEN** the first `...` SHALL be scoped as a spread operator, `theme.card` as a member access and `padding` as a property name
- **AND** the second `...` SHALL be scoped as it is today
