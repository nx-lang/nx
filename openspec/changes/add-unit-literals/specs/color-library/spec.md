## ADDED Requirements

### Requirement: Colors take percentages and hue units
Channels, lightness and alpha SHALL accept percentages as fractions, in elements and in constructor
calls, and their stored values SHALL stay 0 to 1. `Hue` SHALL declare `units { deg = 1 turn = 360 }`.

#### Scenario: Percentages
- **WHEN** a file evaluates `c.rgb(100%, 50%, 0%)`
- **THEN** it SHALL equal `c.rgb(1, 0.5, 0)`

#### Scenario: Hue
- **WHEN** a file writes `<c.Color.oklch l=70% c=0.1 h=0.5turn />`
- **THEN** its hue SHALL be 180
