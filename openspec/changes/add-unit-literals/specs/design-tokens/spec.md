## ADDED Requirements

### Requirement: Token types declare their units
`Duration` SHALL declare `units { ms = 1 s = 1000 }`, and `Spacing`, `Radius`, `BorderWidth` and
`FontSize` SHALL declare `units { px = 1 }`, where a `px` is one layout unit. `Opacity` and
`LineHeight` SHALL declare none, so that a percentage is a fraction there.

#### Scenario: Written with units
- **WHEN** a file writes `<Durations fast=100ms normal=0.2s slow=300 />`
- **THEN** the values SHALL be 100, 200 and 300

#### Scenario: A percentage of nothing
- **WHEN** a file writes `50%` at a `Spacing` site
- **THEN** it SHALL be an error that lists `px`
