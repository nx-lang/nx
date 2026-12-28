## MODIFIED Requirements

### Requirement: The position of `lerp` takes a percentage
The parameter `t` of `lerp` SHALL have a type that declares `optional units { %=0.01 }`. No other parameter of the
library SHALL declare units.

#### Scenario: Halfway
- **WHEN** a file imports `@nx/math` as `m` and evaluates `m.lerp(10, 20, 50%)`
- **THEN** it SHALL equal `m.lerp(10, 20, 0.5)`
