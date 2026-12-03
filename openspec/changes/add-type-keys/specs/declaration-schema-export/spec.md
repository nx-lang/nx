## ADDED Requirements

### Requirement: A key record maps as the record it is
A built program SHALL map a derived key record, `<Target>.Key`, as the plain record it is: a closed
object schema whose `$type` is `<Target>.Key`, with one required property per key field in clause
order, and no `default` on any property. The type of a declared type's schema MAY be a key record. A
record's key clause SHALL NOT change the schema of the record itself or of anything else.

#### Scenario: A parameter typed by a key record
- **WHEN** a host asks for the schema of `let find(key: Member.Key): string = …`, where
  `type Member = { key { workspace email } email: string workspace: string name: string }`
- **THEN** the `key` parameter SHALL be described as an object with the properties `$type`,
  `workspace` and `email`, all required, and `$type` equal to `Member.Key`

#### Scenario: A key clause changes no schema
- **WHEN** a host asks for the schema of `Member` with and without its key clause
- **THEN** both documents SHALL be identical
