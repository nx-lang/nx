## ADDED Requirements

### Requirement: Implicit cases are described
A union's declaration SHALL say which of its cases is implicit, if any. A literal read as an implicit
case SHALL remain one literal node with its text as written, and SHALL carry the case it became, as a
suffixed literal at a union does. An expression read as an implicit case SHALL keep the node it has
without the conversion, and SHALL NOT gain a node for the case. The suffixes listed for a site SHALL
include those read at its implicit case's field. A literal with such a suffix SHALL carry the implicit
case as well as what its suffix gives at the field: the factor, or the case it selects there.

#### Scenario: A number at a length
- **WHEN** a document writes `width=120` at a `Length` site whose `px` case is implicit
- **THEN** its node SHALL have the value `120` and SHALL carry the case `px`

#### Scenario: A suffix through the implicit case
- **WHEN** a document writes `padding=20px` at an `Insets` site whose implicit case `all` holds a `Length`
- **THEN** its node SHALL carry the case `all`, and the case `px` that the suffix selects
- **AND** the suffixes listed for `padding` SHALL include `px` and `%`

#### Scenario: A computed value
- **WHEN** a document writes `width={size * 2}` there
- **THEN** the node SHALL be the expression's, and the tree SHALL have no `Length.px` element
