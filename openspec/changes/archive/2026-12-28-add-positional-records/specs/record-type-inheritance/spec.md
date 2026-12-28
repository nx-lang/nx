## ADDED Requirements

### Requirement: A positional declaration restricts its base
A record declared with parentheses SHALL NOT be abstract. Its base, and the base of a union with a positional
case, SHALL have no required field, as `positional-records` defines.

#### Scenario: A base with a required field
- **WHEN** a file contains `abstract type Entity = { id: int }` and `type Tag extends Entity = (label: string)`
- **THEN** analysis SHALL reject `Tag`, naming `id`
- **AND** `abstract type Named = (name: string)` SHALL be rejected with a message that says to use `{ }`
