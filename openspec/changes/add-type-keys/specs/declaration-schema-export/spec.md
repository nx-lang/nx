## ADDED Requirements

### Requirement: A key record maps as the record it is
A built program SHALL map a derived key record, `<Target>.Key`, as the plain concrete record it is:
a closed object schema with one required property per key field in clause order, no `default` on
any property, and the `$type` property, equal to `<Target>.Key`, written as the direction requires.
A host MAY ask for the schema of `<Target>.Key` by name; this extends the list of kinds in "A built
program exports the schema of a declared type". A record's key clause SHALL NOT change the schema of
the record itself or of anything else.

#### Scenario: A result typed by a key record carries its discriminator
- **WHEN** a host asks for the schema of `let keyOf(m: Member): Member.Key = { … }`, where
  `type Member = { key { workspace email } email: string workspace: string name: string }`
- **THEN** the `Member.Key` entry of the output schema's `$defs` SHALL have the properties `$type`,
  `workspace` and `email`, all required, with `"$type": { "const": "Member.Key" }`

#### Scenario: An argument typed by a key record needs no discriminator
- **WHEN** a host asks for the schema of `let find(key: Member.Key): string = { … }`
- **THEN** the `Member.Key` entry of the input schema's `$defs` SHALL have the required properties
  `workspace` and `email` and no `$type` property

#### Scenario: A key record by name
- **WHEN** a host asks for the schema of the declared type `Member.Key`
- **THEN** the document SHALL describe the same object as the result case, with `$type` required

#### Scenario: A key clause changes no schema
- **WHEN** a host asks for the schema of `Member` with and without its key clause
- **THEN** both documents SHALL be identical
