## ADDED Requirements

### Requirement: A construction by position is edited in place
In a construction by position, the value of an attribute SHALL be a whole value for `setValue`. It SHALL be
spelled as an attribute's value is where the construction is unbraced, and as a value inside braces is
otherwise, except that a signed number SHALL be written in both.

`addProperty` SHALL write a value at the end of the parentheses, after a comma, when the property is the first
one that the construction leaves out, and SHALL otherwise refuse as `invalidValue`. `remove` of an attribute SHALL remove
the last value with the comma before it, and SHALL refuse any other value as `notEditable`; it SHALL also refuse where
the construction has no name and one value would be left. `move`, and `remove` of an item, SHALL take a construction by
position as they take an element.

#### Scenario: A value
- **WHEN** a client sets `x` to `-5` in `at=(10, 20)` and in `at={(10, 20)}`
- **THEN** the document SHALL read `at=(-5, 20)` and `at={(-5, 20)}`

#### Scenario: The next field
- **WHEN** a client adds `enabled` with `false` to `("s", "Small")` at an `Option` whose fields are `value`, `label`, `enabled` and `hint`
- **THEN** the document SHALL read `("s", "Small", false)`
- **AND** adding `hint` instead SHALL be refused as `invalidValue`

#### Scenario: The last field
- **WHEN** a client removes `enabled` from `("s", "Small", false)`
- **THEN** the document SHALL read `("s", "Small")`
- **AND** removing `label` from it SHALL be refused as `notEditable`

#### Scenario: An item moves
- **WHEN** a client moves the first item of `stops={(0, #f00) (1, #00f)}` to `1`
- **THEN** the document SHALL read `stops={(1, #00f) (0, #f00)}`
