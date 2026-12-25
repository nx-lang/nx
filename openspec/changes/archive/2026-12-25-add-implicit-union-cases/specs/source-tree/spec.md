## ADDED Requirements

### Requirement: Implicit cases are described
A union's declaration SHALL say which of its cases is implicit, if any, and describe the field a plain
value fills: its type, its bounds and its units, with the declaration of a named type listed. A literal read as an implicit
case SHALL remain one literal node with its text as written, and SHALL carry the case it became, as a
suffixed literal at a union does. An expression read as an implicit case SHALL keep the node it has
without the conversion, and SHALL NOT gain a node for the case. The suffixes a site takes SHALL be
found from its union: those its cases list, and those of the implicit case's field. A literal with such a suffix SHALL carry the implicit
case as well as what its suffix gives at the field: the factor, or the case it selects there.

#### Scenario: A number at a length
- **WHEN** a document writes `width=120` at a `Length` site whose `px` case is implicit
- **THEN** its node SHALL have the value `120` and SHALL carry the case `px`

#### Scenario: A suffix through the implicit case
- **WHEN** a document writes `padding=20px` at an `Insets` site whose implicit case `all` holds a `Length`
- **THEN** its node SHALL carry the case `all`, and the case `px` that the suffix selects
- **AND** the field described for `all` SHALL lead to `Length`, whose cases list `px` and `%`

#### Scenario: A computed value
- **WHEN** a document writes `width={size * 2}` there
- **THEN** the node SHALL be the expression's, and the tree SHALL have no `Length.px` element
