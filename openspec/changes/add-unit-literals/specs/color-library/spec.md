## ADDED Requirements

### Requirement: Colors take percentages and hue units
Channels, lightness, saturation and alpha that range from 0 to 1 SHALL accept percentages as
fractions, in elements and in constructor calls. The channels of `rgb` and `rgba`, which range from 0
to 255, SHALL be typed by an alias with `units { % = 2.55 }`. Stored values SHALL stay 0 to 1. `Hue` SHALL declare `units { deg = 1 turn = 360 }`.

#### Scenario: Percentages
- **WHEN** a file evaluates `c.rgb(100%, 50%, 0%)`
- **THEN** it SHALL equal `c.rgb(255, 127.5, 0)` and `c.srgb(100%, 50%, 0%)`

#### Scenario: Hue
- **WHEN** a file writes `<c.Color.oklch l=70% c=0.1 h=0.5turn />`
- **THEN** its hue SHALL be 180
