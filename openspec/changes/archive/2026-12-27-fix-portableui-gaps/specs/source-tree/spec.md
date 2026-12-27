## ADDED Requirements

### Requirement: A name that is read as a case is a case
A name inside braces that the checker read as a union case SHALL be a `case` node, with what the node of the
unbraced form holds: the case name and the union's declaration. A name that a visible value has SHALL stay a
`reference`, also where the union has a case of that name.

#### Scenario: In a list
- **WHEN** a client asks for the tree of `columns={auto 1fr}`, and then of the same source with `let auto = 80` above it
- **THEN** `auto` SHALL be a `case` of `Track` in the first and a `reference` in the second
