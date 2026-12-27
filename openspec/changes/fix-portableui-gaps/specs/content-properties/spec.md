## ADDED Requirements

### Requirement: A closing tag repeats the whole name of its opening tag
Validation SHALL report `tag-mismatch` where a closing tag's name differs from the opening tag's in any part of
a dotted name. Spaces and comments between the parts SHALL NOT count.

#### Scenario: Another field's name
- **WHEN** a file contains `<theme.frame>x</theme.other>`
- **THEN** validation SHALL report the mismatch and expect `</theme.frame>`

#### Scenario: A part is missing
- **WHEN** a file contains `<ui.Card>x</ui>`
- **THEN** validation SHALL report the mismatch

#### Scenario: The same name
- **WHEN** a file contains `<theme.frame>x</theme.frame>`
- **THEN** validation SHALL accept the closing tag
