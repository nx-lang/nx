## ADDED Requirements

### Requirement: The picker reads and writes suffixed channels
A channel or alpha written as a percentage SHALL count as a literal numeric argument or field. The
picker SHALL read its converted value, and an edit SHALL write a changed channel as a percentage
again and leave an unchanged one as written.

#### Scenario: A percentage channel
- **WHEN** an author changes only green on `<Color.srgb r=100% g=50% b=0% />` to 0.25
- **THEN** it SHALL read `<Color.srgb r=100% g=25% b=0% />`
