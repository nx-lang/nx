## ADDED Requirements

### Requirement: Suffixed literals and units are described
A suffixed literal's node SHALL carry its text as written, with its suffix and the factor or
fraction it scales by where its site is numeric. A union site's suffixed literal SHALL remain one
literal node and SHALL carry the case it selects. An alias, a union case or a property whose type has units SHALL list
them in the declaration table.

#### Scenario: A duration
- **WHEN** a document writes `duration=1.5s` at a `Duration` site
- **THEN** its node SHALL carry the value `1.5s`, the suffix `s` and the factor 1000
