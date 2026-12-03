## ADDED Requirements

### Requirement: A record body may begin with a key clause
A `type` record declaration, abstract or not, SHALL accept a *key clause* as the first entry of its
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

### Requirement: A key names fields of the record that are single values of a key type
Each field a key clause names SHALL be an effective field of the record: one it declares, or one it
inherits from a base. A name that is neither SHALL be reported as `unknown-key-field`, naming the
record. A field named twice SHALL be reported as `duplicate-key-field` at the second name.

A key field SHALL be required, single-valued and of a *key type*. A key type SHALL be `string`,
`int`, `int32`, `int64`, `boolean`, a constant union, or an alias or constrained type whose base is
one of these. A field that is optional (`name?:`), whose type is a sequence (`T*` or `T+`), or whose
type is anything else (a float, a record, a union with fields, `object`, a function type, a type
parameter) SHALL be reported as `invalid-key-field-type`, naming the field, its type and the reason.
A key field MAY have a default.

#### Scenario: An inherited field may be a key field
- **WHEN** a file contains `abstract type Entity = { id: string }` and
  `type Member extends Entity = { key id name: string }`
- **THEN** analysis SHALL accept the clause, and `Member`'s key SHALL be `id`

#### Scenario: An unknown key field
- **WHEN** a file contains `type Member = { key mail email: string }`
- **THEN** analysis SHALL report `unknown-key-field` naming `mail` and `Member`

#### Scenario: A field named twice
- **WHEN** a file contains `type Member = { key { email email } email: string }`
- **THEN** analysis SHALL report `duplicate-key-field` at the second `email`

#### Scenario: Key types
- **WHEN** a file declares `type Role = admin | guest`, `type Id = int64 where >= 0` and
  `type Grant = { key { user role tenant } user: Id role: Role tenant: string }`
- **THEN** analysis SHALL accept `Grant`'s key

#### Scenario: Unsuitable key fields
- **WHEN** a record names in its key clause, in turn, a field `score: float64`, `nickname?: string`,
  `tags: string*`, `owner: Person` (a record) and `item: TItem` (a type parameter)
- **THEN** analysis SHALL report `invalid-key-field-type` for each, naming the field, its type and
  why it can't be a key

### Requirement: A key is declared once in an inheritance chain and inherited below it
A record's *effective key* SHALL be the key its own clause declares, or else the effective key of
its base, or else none. A union that extends an abstract record SHALL have that record's effective
key, and so SHALL each of its cases. A record whose base has an effective key SHALL NOT declare a
key clause of its own; one that does SHALL be reported as `redeclared-key`, naming the base that
declares the key. A key SHALL be visible wherever its record is, across modules and libraries, so
that a record in another module that extends it, and a `for` over its items, see it.

#### Scenario: A subtype inherits its base's key
- **WHEN** a file contains `abstract type Entity = { key id id: string }` and
  `type Member extends Entity = { name: string }`
- **THEN** `Member`'s effective key SHALL be `id`

#### Scenario: A subtype can't declare a second key
- **WHEN** a file contains `abstract type Entity = { key id id: string }` and
  `type Member extends Entity = { key email email: string }`
- **THEN** analysis SHALL report `redeclared-key` naming `Entity`

#### Scenario: A base in another module
- **WHEN** library `model` exports `abstract type Entity = { key id id: string }` and a module
  imports it and declares `type Member extends Entity = { name: string }`
- **THEN** `Member`'s effective key SHALL be `id`

### Requirement: A record that declares a key has a derived key record
For every record `T` whose own clause declares a key, the system SHALL make a derived record named
`T.Key` available without any declaration by the author. `T.Key` SHALL have exactly the key fields,
in the order the clause writes them, each with its declared type and without its default.
`T.Key` SHALL be a record in every other respect, named and constructed like `T.State`, and SHALL be
visible and importable wherever `T` is. It SHALL NOT be abstract, extendable, or generic, and it
SHALL have no derived declarations of its own: no `T.Key.Update`, `T.Key.Property` or `T.Key.Key`.
A reference to `T.Key` for a record with no key clause of its own SHALL be reported as
`unknown-key-record`. When `T` inherits its key, the message SHALL name the record that declares it
and suggest that record's `Key`. A union has no `.Key`: `U.Key` for a union `U` SHALL name its case
`Key` when it has one, and otherwise SHALL be reported as `unknown-key-record`, suggesting the
`Key` of the abstract record whose key `U` has, when there is one.

#### Scenario: The key record has the key fields in clause order
- **WHEN** a file contains `type Member = { key { workspace email } email: string workspace: string name: string }`
  and `let k = <Member.Key workspace="w1" email="a@x.dev" />`
- **THEN** analysis SHALL accept `Member.Key` as a record with fields `workspace: string` then
  `email: string`
- **AND** SHALL reject `<Member.Key workspace="w1" email="a@x.dev" name="Ada" />` because `name` is
  not a key field

#### Scenario: A record with no key has no key record
- **WHEN** a file contains `type Note = { text: string }` and `let k: Note.Key = <Note.Key />`
- **THEN** analysis SHALL report `unknown-key-record` saying `Note` declares no key

#### Scenario: An inherited key points at its declaring record
- **WHEN** a file contains `abstract type Entity = { key id id: string }`,
  `type Member extends Entity = { name: string }` and `let k: Member.Key = <Member.Key id="1" />`
- **THEN** analysis SHALL report `unknown-key-record` saying `Member` inherits its key from `Entity`
  and suggesting `Entity.Key`

#### Scenario: A union has no key record
- **WHEN** a file contains `abstract type Entity = { key id id: string }`,
  `type Shape extends Entity = circle { r: int } | square { side: int }` and `let k: Shape.Key = …`
- **THEN** analysis SHALL report `unknown-key-record` suggesting `Entity.Key`
- **AND** for `type Lock = Key | Open`, `Lock.Key` SHALL name the case `Key`

#### Scenario: A key record has no update record
- **WHEN** a file contains `type Member = { key email email: string }` and
  `let p = <Member.Key.Update email="b@x.dev" />`
- **THEN** analysis SHALL reject `Member.Key.Update` as an unknown type

### Requirement: A for loop may name its key
A `for` expression, in value and in element position, SHALL accept `key <expr>` after its iterable
and before its body: `for m in members key m.email { … }`. The key expression SHALL be typed with the
loop's item, and its index when the loop names one, in scope, as the body is. It SHALL be either an
expression whose type is a single value of a key type, or a braced sequence of such expressions,
`key { m.workspace m.email }`. A one-item brace, `key { m.email }`, SHALL be that item, as `{ x }` is
`x` everywhere in NX. An empty brace, `key {}`, and anything else SHALL be reported as
`invalid-for-key`, naming the type found. The key SHALL NOT change the loop's type or value.

A loop's *key value* for an item SHALL be the value of its key expression: for a braced sequence of
two or more items, the list of their values in written order, and for a one-item brace, that item's
value, not a one-item list.

#### Scenario: A loop keyed by a field
- **WHEN** a component body contains `for m in members key m.email { <MemberRow member={m} /> }`,
  where `members: Member*` and `email: string`
- **THEN** analysis SHALL accept the loop, its type SHALL be the type of the same loop without
  `key m.email`, and its key value for each item SHALL be that item's `email`

#### Scenario: A composite loop key
- **WHEN** a loop is written `for m in members key { m.workspace m.email } { … }`
- **THEN** its key value for each item SHALL be the two-item list of `workspace` and `email`

#### Scenario: A one-item brace is a single key
- **WHEN** a loop is written `for m in members key { m.email } { … }`
- **THEN** its key value for each item SHALL be that item's `email`, not a one-item list

#### Scenario: An empty loop key
- **WHEN** a loop is written `for m in members key {} { … }`
- **THEN** analysis SHALL report `invalid-for-key`

#### Scenario: A key over a range
- **WHEN** a body contains `for i in 0..count key i { <Star /> }`
- **THEN** analysis SHALL accept the loop

#### Scenario: An unsuitable loop key
- **WHEN** a loop is written `for m in members key m.score { … }` with `score: float64`, or
  `key m.nickname` with `nickname?: string`, or `key m` with `m` a record
- **THEN** analysis SHALL report `invalid-for-key` naming the type found

### Requirement: A for loop without a key takes the key of its item type
A `for` that writes no `key` SHALL take the effective key of its item type, when the item type is a
record or union that has one. The item type SHALL be taken after aliases are resolved, with any type
arguments ignored, so an alias of a keyed record, an applied generic record and a record imported
through a namespace all supply their key. Its key value for an item SHALL be the value of the key
field for a key of one field (a clause written `key { email }` included), and the list of the key
fields' values in clause order for a key of several. A
`for` that writes `key` SHALL use what it writes, whatever its item type. A `for` whose item type
has no effective key, including one whose item type is a type parameter, a primitive or a range's
integer, and which writes no `key`, SHALL have no key, and its rows SHALL match by position.

#### Scenario: The item type's key is the default
- **WHEN** `type Member = { key email email: string name: string }` and a body contains
  `for m in members { <MemberRow member={m} /> }` with `members: Member*`
- **THEN** the loop SHALL have the key value `m.email` for each item, exactly as if it were written
  `for m in members key m.email { … }`

#### Scenario: A composite type key is the default
- **WHEN** `type Member = { key { workspace email } email: string workspace: string }` and a body
  contains `for m in members { … }`
- **THEN** the loop SHALL have the key value `{ m.workspace m.email }` for each item

#### Scenario: A written key overrides the type's
- **WHEN** `Member`'s key is `email` and a body contains `for m in members key m.name { … }`
- **THEN** the loop's key value SHALL be `m.name`

#### Scenario: Iterating a union of a keyed base
- **WHEN** `abstract type Entity = { key id id: string }`,
  `type Shape extends Entity = circle { r: int } | square { side: int }` and a body contains
  `for s in shapes { … }` with `shapes: Shape*`
- **THEN** the loop's key value SHALL be `s.id`

#### Scenario: An alias and an applied generic supply their key
- **WHEN** `type Staff = Member`, where `Member`'s key is `email`, and
  `type Entry = { key id TItem: type id: string item: TItem }`, and a body contains
  `for s in staff { … }` with `staff: Staff*` and `for e in entries { … }` with
  `entries: <Entry TItem=int/>*`
- **THEN** the first loop's key value SHALL be `s.email` and the second's `e.id`

#### Scenario: A one-field brace clause gives a single key value
- **WHEN** `type Member = { key { email } email: string }` and a body contains `for m in members { … }`
- **THEN** the loop's key value SHALL be `m.email`, not a one-item list

#### Scenario: No key means position
- **WHEN** a body contains `for label in labels { <Tag text={label} /> }` with `labels: string*`
- **THEN** the loop SHALL have no key

### Requirement: `key` is a keyword only where a key may be written
`key` SHALL be a keyword only at the start of a key clause in a record body and after a `for`
loop's iterable. Everywhere else it SHALL be an ordinary name, so a field, parameter, attribute,
member or binding named `key` SHALL keep working, including a field named `key` that is the first
field of a record body.

#### Scenario: Names spelled key
- **WHEN** a file contains `type Pair = { key: string value: int }`,
  `type Entry = { TKey: type key: TKey }`, `let k(p: Pair) = { p.key }` and
  `<Row key={item.id} />`
- **THEN** analysis SHALL accept each `key` as a field, member or attribute name
- **AND** `Pair` SHALL have no key clause
