## ADDED Requirements

### Requirement: Language service describes and completes keys
Hover on a record SHALL show its key clause as the first line of the record's body, written as the
author would write it: `key email`, or `key { workspace email }`. Hover on a field name inside a key
clause SHALL report that field as hover on the field's declaration does, including a field the record
inherits. Hover on a `T.Key` type reference SHALL report the derived record with its fields. Inside a
key clause, completion SHALL offer the record's effective fields that the clause does not already
name, inherited fields included, and nothing else. After a `for` loop's iterable, completion SHALL
offer `key` among its keywords.

#### Scenario: Hover shows the key clause
- **WHEN** a client hovers `Member` in `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** the hover SHALL show `type Member = {` followed by the lines `key { workspace email }`,
  `email: string` and `workspace: string`

#### Scenario: Hover on a key field
- **WHEN** a client hovers `id` in the key clause of `type Member extends Entity = { key id name: string }`,
  where `Entity` declares `id: string`
- **THEN** the hover SHALL report the field `id: string` of `Entity`

#### Scenario: Hover on a key record
- **WHEN** a client hovers `Member.Key` in `let k: Member.Key = <Member.Key email="a@x.dev" />`
- **THEN** the hover SHALL show the derived record `Member.Key` with the field `email: string`

#### Scenario: Completion inside a key clause
- **WHEN** a client requests completions with the cursor after `workspace` inside the clause of
  `type Member extends Entity = { key { workspace } email: string workspace: string }`, where
  `Entity` declares `id: string`
- **THEN** the language service SHALL offer `id` and `email`
- **AND** SHALL NOT offer `workspace`, keywords or other declarations
