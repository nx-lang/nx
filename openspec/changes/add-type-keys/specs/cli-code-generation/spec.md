## ADDED Requirements

### Requirement: Generated code is unchanged by a key clause
A record's key clause SHALL NOT change the code `typegen` generates: an exported record with a key
SHALL generate exactly what it generates without one, and so SHALL its companions. The key clause is
not a type, so there SHALL be no generated key type.

#### Scenario: A key changes no generated type
- **WHEN** the user runs `nxlang typegen` on a module that declares
  `export type Member = { key email email: string name: string }`, and again with the key clause
  removed
- **THEN** both runs SHALL generate identical TypeScript and C# files
