## MODIFIED Requirements

### Requirement: A record body may begin with a key clause
A `type` record declared with braces, abstract or not, SHALL accept a *key clause* as the first entry of its
body, before any type parameter or field. The clause SHALL be written `key <field>` for a key of one
field, or `key { <field> <field>… }` for a key of one or more fields, in the sequence syntax an
`emits` group uses, with the fields separated by whitespace and no commas. Each entry SHALL be a bare
field name, not a path, a type or an expression. A one-field brace, `key { email }`, SHALL mean
exactly `key email`, and `key { }` SHALL be a syntax error. A key clause anywhere else in a record
body, or a second key clause, SHALL be reported as `misplaced-key-clause`. An `action` body and a
union case body SHALL parse a key clause and report it as `misplaced-key-clause`, saying only a
`type` record may declare a key. An emitted action, a `state` group and a component signature SHALL
NOT accept a key clause, and one written there SHALL be a syntax error.

#### Scenario: A single-field key
- **WHEN** a file contains `type Member = { key email name: string email: string }`
- **THEN** analysis SHALL accept it, and `Member`'s key SHALL be the field `email`

#### Scenario: A composite key keeps written order
- **WHEN** a file contains `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** `Member`'s key SHALL be `workspace` then `email`, the order the clause writes them in,
  not the order the fields are declared in

#### Scenario: The key clause comes before type parameters
- **WHEN** a file contains `type Entry = { key id TItem: type id: string item: TItem }`
- **THEN** analysis SHALL accept it, and `Entry`'s key SHALL be `id`

#### Scenario: A key clause after a field is misplaced
- **WHEN** a file contains `type Member = { name: string key email email: string }`
- **THEN** analysis SHALL report `misplaced-key-clause` at the clause, saying the key clause must be
  the first line of the record body

#### Scenario: A one-field brace is a single key
- **WHEN** a file contains `type Member = { key { email } email: string }`
- **THEN** `Member`'s key SHALL be the field `email`, exactly as for `key email`

#### Scenario: A key clause on an action or a union case
- **WHEN** a file contains `action Joined = { key id id: string }` or
  `type Event = a { n: int } | b { key id id: string }`
- **THEN** analysis SHALL report `misplaced-key-clause` at the clause, saying only a `type` record may
  declare a key, and SHALL read `id: string` as an ordinary field

#### Scenario: A path is not a key field
- **WHEN** a file contains `type Member = { key { team.id } team: Team }`
- **THEN** analysis SHALL report a syntax error at `.id`
