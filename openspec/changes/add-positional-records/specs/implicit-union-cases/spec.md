## ADDED Requirements

### Requirement: Values in parentheses reach the implicit case's field
Where a union with an implicit case is expected, values in parentheses without a name SHALL be read at the
implicit case's field, and SHALL be that case with the record that they construct there. The construction
SHALL NOT count as the one step that a value may take. Beside `==` or `!=` the implicit case SHALL NOT be
used, as for any plain value, and the error SHALL name it. Values in parentheses SHALL NOT fill the fields of
the implicit case itself, whose name is needed for that. A name with parentheses SHALL construct only a case
of the expected union, never one of the implicit case's field.

#### Scenario: A record in the implicit case
- **WHEN** `type Place = | implicit at(point: Point) | center` types `place`, and a file writes `place=(10, 20)`
- **THEN** it SHALL equal `<Place.at point=<Point x=10 y=20 /> />`

#### Scenario: A comparison
- **WHEN** a file writes `{place == (10, 20)}` with `place: Place`
- **THEN** it SHALL be an error that names `Place.at`, and `{place == at((10, 20))}` SHALL be accepted

#### Scenario: A case of the field's union
- **WHEN** `type Insets = | implicit all(value: Length)` types `padding`, `Length` has the case `px(value: float64)`, and a file writes `padding=px(20)`
- **THEN** it SHALL be an error that shows `all(px(20))`

#### Scenario: The case's other fields
- **WHEN** `type Fill = | implicit solid(color: Color, opacity: float64 = 1)` types `fill`
- **THEN** `fill=(#f00, 0.5)` SHALL be an error that shows `solid(…)`, and `fill=solid(#f00, 0.5)` SHALL be accepted

#### Scenario: Two steps
- **WHEN** the implicit case of a union holds another union, whose implicit case holds a `Point`
- **THEN** `(10, 20)` at the first union SHALL be an error, as a value of type `Point` is
