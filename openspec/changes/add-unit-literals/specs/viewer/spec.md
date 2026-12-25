## ADDED Requirements

### Requirement: The number editor keeps a suffix
A suffixed literal SHALL open the number editor on its number with the suffix shown beside it, and an
edit SHALL write the same suffix back. The author MAY type another suffix the type accepts. Steps
SHALL be in the written unit, and bounds SHALL be converted to it.

#### Scenario: Step a percentage
- **WHEN** the author steps up `opacity=99%` at a type bounded by 0 and 1, twice
- **THEN** the source SHALL read `opacity=100%`
