## MODIFIED Requirements

### Requirement: Token types declare their units
`Duration` SHALL declare `units { ms s=1000 }`, and `Spacing`, `Radius`, `BorderWidth` and
`FontSize` SHALL declare `units { px }`, where a `px` is one layout unit. `Opacity` and
`LineHeight` SHALL declare `units { %=0.01 }`.

#### Scenario: Written with units
- **WHEN** a file writes `<Durations fast=100ms normal=0.2s slow=300 />`
- **THEN** the values SHALL be 100, 200 and 300

#### Scenario: Fractions
- **WHEN** a file writes `50%` at an `Opacity` site and `150%` at a `LineHeight` site
- **THEN** the values SHALL be 0.5 and 1.5

#### Scenario: A percentage of nothing
- **WHEN** a file writes `50%` at a `Spacing` site
- **THEN** it SHALL be an error that lists `px`
