## ADDED Requirements

### Requirement: Generated code leaves out key clauses and key records
A record's key clause SHALL NOT change the code `typegen` generates for it or for its companions:
an exported record with a key SHALL generate exactly what it generates without one. `typegen` SHALL
emit no type for a record's derived `T.Key` in this release, and an exported declaration whose
generated type would refer to one SHALL be a `typegen` error naming the declaration and the key
record, as it is for a props record.

#### Scenario: A key changes no generated type
- **WHEN** the user runs `nxlang typegen` on a module that declares
  `export type Member = { key email email: string name: string }`, and again with the key clause
  removed
- **THEN** both runs SHALL generate identical TypeScript and C# files

#### Scenario: A key record in an exported signature
- **WHEN** a library exports `type Member = { key email email: string }` and
  `export type Invite = { member: Member.Key }`, and the user runs `nxlang typegen` on it
- **THEN** the command SHALL fail with an error naming `Invite` and `Member.Key`
