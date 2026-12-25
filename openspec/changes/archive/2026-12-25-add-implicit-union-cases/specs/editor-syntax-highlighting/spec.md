## ADDED Requirements

### Requirement: The `implicit` modifier is highlighted
`implicit` SHALL be scoped as a modifier keyword where it precedes a union case's name, and as a name
everywhere else.

#### Scenario: Modifier and name
- **WHEN** a file contains `type Length = | implicit px { value: float64 }` and `type Kind = implicit | explicit`
- **THEN** the first `implicit` SHALL be scoped as a keyword and the second as a case name
