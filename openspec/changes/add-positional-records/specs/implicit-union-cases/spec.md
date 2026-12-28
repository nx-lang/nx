## ADDED Requirements

### Requirement: Values in parentheses reach the implicit case's field
Where a union with an implicit case is expected, values in parentheses without a name SHALL be read at the implicit
case's field, and SHALL be that case with the record that they construct there. The construction SHALL NOT count as the one
step that a value may take. Values in parentheses SHALL NOT fill the fields of the implicit case itself, whose
name is needed for that.

#### Scenario: A record in the implicit case
- **WHEN** `type Place = | implicit at(point: Point) | center` types `place`, and a file writes `place=(10, 20)`
- **THEN** it SHALL equal `<Place.at point=<Point x=10 y=20 /> />`

#### Scenario: The case's other fields
- **WHEN** `type Fill = | implicit solid(color: Color, opacity: float64 = 1)` types `fill`
- **THEN** `fill=(#f00, 0.5)` SHALL be an error that shows `solid(…)`, and `fill=solid(#f00, 0.5)` SHALL be accepted

#### Scenario: Two steps
- **WHEN** the implicit case of a union holds another union, whose implicit case holds a `Point`
- **THEN** `(10, 20)` at the first union SHALL be an error, as a value of type `Point` is
