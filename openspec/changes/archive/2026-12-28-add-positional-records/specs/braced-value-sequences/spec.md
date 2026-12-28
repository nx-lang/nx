## MODIFIED Requirements

### Requirement: Non-list-safe expressions must be parenthesized inside braced lists
A braced value sequence SHALL accept bare list items only from the `ValueListItemExpression`
subset. Expressions outside that subset, including binary and prefix-unary expressions, MUST be
parenthesized before they can appear as list items. Two or more values in parentheses, `(1, 2)`, SHALL be one
list item, and each of them MAY be any `ValueExpression` or a braced value, as a call's arguments may.

#### Scenario: Parenthesized binary expression is accepted as a list item
- **WHEN** a file contains `let value = {(a + b) c}`
- **THEN** the parser SHALL accept the braced list and treat `(a + b)` and `c` as separate ordered items

#### Scenario: Bare binary expression in a list is rejected
- **WHEN** a file contains `let value = {a + b c}`
- **THEN** the parser SHALL report a parse error because `a + b` is not parenthesized as a list item

#### Scenario: Singleton binary expression remains legal
- **WHEN** a file contains `let value = {a - b}`
- **THEN** the parser SHALL accept the braced expression as a single `ValueExpression`

#### Scenario: Values in parentheses are one item
- **WHEN** a file contains `points={(0, a + b) origin (1, 2) f(3)}`
- **THEN** the parser SHALL read four items: two pairs of values, the name `origin` and a call of `f`
