# type-keys Specification

## Purpose
Type-level keys: a record's optional `key` clause names the fields that form its default key, a hint
that `for` uses to match items to rows unless the loop writes `key <expr>`. There is no key type.
## Requirements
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

### Requirement: A key names fields of the record that are single values of a key type
Each field a key clause names SHALL be an effective field of the record: one it declares, or one it
inherits from a base. A name that is neither SHALL be reported as `unknown-key-field`, naming the
record. A field named twice SHALL be reported as `duplicate-key-field` at the second name.

A key field SHALL be required, single-valued and of a *key type*. The key-type test SHALL be
applied to a type after its aliases and constraints are resolved, at every depth. A key type SHALL
be `string`, `int`, `int32`, `int64`, `boolean`, a constant union, or a concrete, non-generic record
that has at least one effective field, whose every effective field is required, single-valued and
of a key type, and which does not contain itself through its fields at any depth. A derived record,
such as a component's `T.State` or `T.Props`, SHALL be a key type when it meets these rules, like
any other record. A key field whose type is a record SHALL be compared by value, by all of the
record's fields, as `==` compares records. A key clause that the record itself declares SHALL play
no part in that comparison: a keyed record used as a key field is compared by all its fields, not by
its own key. A field that is optional (`name?:`), whose type is a sequence (`T*` or `T+`), or whose
type is anything else (a float, an abstract or generic record, a record with no fields, a record with
a field that is not of a key type, a recursive record, a union with fields, `object`, a function
type, a type parameter) SHALL be reported as `invalid-key-field-type`, naming the field, its type
and the reason. For a record, the reason SHALL name the path to the nested field that fails, such as
`ref.score: float64` or `ref.note?: string`, the field through which the record contains itself, or
that the record has no fields. A key field MAY have a default.

The key clause SHALL declare which fields form the type's default key, a hint that `for` uses as its
default and that tools MAY read. It SHALL NOT declare a type or any other declaration: a key is
its fields, and nothing names a key as a whole.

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
  `tags: string*`, `item: TItem` (a type parameter) and `owner: Entity` (an abstract record)
- **THEN** analysis SHALL report `invalid-key-field-type` for each, naming the field, its type and
  why it can't be a key

#### Scenario: A record of key types is a key field
- **WHEN** a file contains `type Role = admin | guest`,
  `type MemberRef = { workspace: string email: string role: Role }` and
  `type Member = { key ref ref: MemberRef name: string }`
- **THEN** analysis SHALL accept the clause
- **AND** a `for m in members { … }` with `members: Member*` SHALL have the key value `m.ref`, a
  `MemberRef` record, and two items' keys SHALL be equal exactly when their `workspace`, `email` and
  `role` are

#### Scenario: Records nest, through aliases
- **WHEN** a file contains `type TeamRef = { org: string team: string }`,
  `type MemberRef = { team: TeamRef email: string }`, `type Ref = MemberRef` and
  `type Member = { key ref ref: Ref }`
- **THEN** analysis SHALL accept the clause, testing `Ref` as the record `MemberRef`

#### Scenario: A keyed record as a key field is compared by all its fields
- **WHEN** a file contains `type Workspace = { key id id: string name: string }` and
  `type Member = { key { workspace email } workspace: Workspace email: string }`
- **THEN** analysis SHALL accept the clause, and two members' keys SHALL be equal only when their
  workspaces' `id` and `name` are both equal, not by `Workspace`'s own key `id` alone
- **AND** with `type Workspace = { key id id: string name: string members: Member* }`, analysis SHALL
  report `invalid-key-field-type` at `workspace`, naming the path `workspace.members`

#### Scenario: A derived record as a key field
- **WHEN** a file contains `component <Picker /> = { state { team: string page: int = 0 } <Panel /> }`
  and `type Saved = { key view view: Picker.State }`
- **THEN** analysis SHALL accept the clause, since `Picker.State` is a concrete record of key types

#### Scenario: A record with an unsuitable field
- **WHEN** a file contains `type MemberRef = { email: string score: float64 }` and
  `type Member = { key ref ref: MemberRef }`
- **THEN** analysis SHALL report `invalid-key-field-type` at `ref`, saying `MemberRef` has the field
  `score: float64` and naming the path `ref.score`
- **AND** the same SHALL hold, naming `ref.note`, for `type MemberRef = { email: string note?: string }`
- **AND** for `type Marker = { }` and `type Member = { key m m: Marker }`, analysis SHALL report
  `invalid-key-field-type` at `m`, saying `Marker` has no fields

#### Scenario: A recursive record
- **WHEN** a file contains `type Node = { id: string parent: Node }` and
  `type Item = { key node node: Node }`
- **THEN** analysis SHALL report `invalid-key-field-type` at `node`, saying `Node` contains itself
  through `parent`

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
  `key m.nickname` with `nickname?: string`, or `key m` with `m` a record that has a `float64` field
- **THEN** analysis SHALL report `invalid-for-key` naming the type found, and for the record the
  path to the field that fails

#### Scenario: A loop keyed by a record value
- **WHEN** a loop is written `for m in members key m.ref { … }` with `ref: MemberRef` and
  `type MemberRef = { workspace: string email: string }`
- **THEN** analysis SHALL accept the loop, and its key value SHALL be the `MemberRef` record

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

