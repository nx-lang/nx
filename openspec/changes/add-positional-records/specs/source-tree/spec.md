## ADDED Requirements

### Requirement: A construction by position is an element
A record or case constructed by position SHALL be an `element` node that refers to its record or union, as the
element that names the same fields does, and SHALL be marked as written by position, with its name when it has one.
It SHALL have one `attribute` child for each value, in order, with the name of its field, marked as positional,
whose range is the value's and whose child is the value's node. A signed number among them, `-5`, SHALL be one
literal, braced or not. The parentheses, the commas and the name SHALL belong to
the `element` node. The keys SHALL be those of the element with names, so that they are equal in both spellings.

A record's entry and a union case's entry in the declaration table SHALL say whether it is positional, and each of its
properties which position it has. A property that a base declares SHALL have none.

Where the checker gave the values no record, the node SHALL refer to nothing, and its attributes SHALL be keyed
by position and have no name.

#### Scenario: A gradient stop
- **WHEN** a document holds `stops={(0, #dc2626) (1, #059669)}`
- **THEN** the tree SHALL hold two `element` nodes that refer to `GradientStop`, each with the attributes `offset` and `color`, whose children are the literals
- **AND** the key of the first color SHALL be the one it has in `stops={<GradientStop offset=0 color=#dc2626 /> …}`

#### Scenario: A case
- **WHEN** a document holds `transform=rotate(45)`
- **THEN** the tree SHALL hold an `element` node named `rotate` that refers to `Transform`, with the attribute `degrees`

#### Scenario: A function call
- **WHEN** a document holds `at={origin(1)}`, where `origin` is a function
- **THEN** it SHALL hold a `call` node, as today
