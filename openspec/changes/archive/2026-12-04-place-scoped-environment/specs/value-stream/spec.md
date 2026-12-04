## ADDED Requirements

### Requirement: A formula is sent as a node of the reserved content type
A program that can hold a markup formula in a value the stream sends SHALL send one type of
kind `6`, named `$content`, before or in the batch of its first use, whose fields are, in order:
`module` (string), `declaration` (string), `node` (int), `fingerprint` (string), `locals` (any, an
open record by local name), `$env` (record, `*`), `around` (record, `*`) and `token` (string, `?`,
the token an instance tree's render wrote). A formula SHALL be a
node of that type, sent with `CREATE` like any node, wherever a field's value kind is node, record or
any, an authored component's typed content and prop fields included. A mirror SHALL read such a node
back as the host form `{ "$type": "$content", … }`. A host SHALL NOT run it, and SHALL hand it back
unchanged, in a dispatch value or when it initializes the child. Its fields SHALL NOT change once
created; a new formula SHALL be a new node. The reference producer SHALL write it, and the goldens
SHALL hold a producer golden whose result holds an authored descriptor with a formula in a prop.

#### Scenario: An unrendered descriptor carries its markup
- **WHEN** the reference producer encodes `let root() = { <Box><b>{env.mode}</b></Box> }`, where `Box`
  is an authored component with `content body: Element+`
- **THEN** the `Box` node's `body` field SHALL hold one node of the `$content` type
- **AND** the mirror SHALL read the result back equal to the result, with `body` holding the host
  form

#### Scenario: Both mirrors read the content type
- **WHEN** the Rust and JavaScript mirrors apply that golden
- **THEN** both SHALL read back the recorded values

## MODIFIED Requirements

### Requirement: The schema is sent before use and may be extended
A type entry SHALL be the cells `type id, kind, flags, module?, name, ns, union?, case?`, then a list
of fields and a list of case-name string ids. A union's case list SHALL hold every case in
declaration order, and every other kind's list SHALL be empty. Flags bit 0 SHALL mark an update record. `module` and
`name` SHALL be string ids. Its kind SHALL be one of:

- `0` record;
- `1` union;
- `2` union case with fields, naming its union's type id and case index;
- `3` external component;
- `4` authored component;
- `5` element;
- `6` content: the reserved `$content` type of a deferred markup formula, with module `none`
  and `ns` `0`.

`module` SHALL be the declaring module's identity as the IR module table spells it, and `none` for
an element. A union case's name SHALL be `Union.case`. `union` and `case` SHALL be present only on
a union-case type, and `none` otherwise. `ns` SHALL be the
element namespace, `0` HTML, `1` SVG or `2` MathML, and `0` for anything that is not an element. A
field SHALL be the cells `name, value kind, occurrence, flags, action type?`, with `name` a string
id:

- the value kind is one of `0` any, `1` bool, `2` int, `3` float, `4` string, `5` case, `6` node,
  `7` record, `8` handler or `9` function;
- the occurrence is `0` one, `1` `?`, `2` `+` or `3` `*`;
- flags bit 0 marks the content field;
- a handler field names its action's type id, and its occurrence SHALL be `?`.

A field declared with a union type SHALL have value kind case when every case of the union is a
constant case, record when none is, and any when the cases are mixed. A field with no declared type
(`object`, say) SHALL have value kind any.

Record, union-case and component fields SHALL be in flattened declaration order. An external or
authored component's fields SHALL be its props in order, then its emits as handler fields. When the
program uses environment values, an authored component's type SHALL have a last field `$env`, of
kind record and occurrence `*`, holding its stamped override entries as open records in stamp
order, so one entry reads back as a one-item list. Element fields
SHALL have kind any and occurrence one, except `content`, which has occurrence `*`. On an
update-record type, a field set to `empty` SHALL read back as present and empty, not as absent.
An element type SHALL be one per `(namespace, tag)`. Its fields SHALL be the property names the program uses on the
tag: modules in link order, each module's element shape as its templates section lists it (`ir-templates`), with
`content` as the content field. Link order SHALL be a depth-first pre-order walk from the entry
module: a module, then each module its module table names, in table order, each module once. Modules
of the program that the walk does not reach SHALL follow, in the order the program lists them. A
type SHALL be sent before or in the batch of its first use. A type MAY be sent again with the same id
and with fields appended to its list, which extends it. Any other change to a sent type SHALL be
refused. A batch SHALL send its extended types first in its types section, in ascending id order,
before the types it sends for the first time; an extended type's new field names are strings met in
that order.

#### Scenario: One element type for a tag used in two modules
- **WHEN** module `a`, linked first, writes `<td class="x" />`, and module `b` writes
  `<td colspan={2} class="y" />`
- **THEN** the session SHALL have one HTML `td` type whose fields are `class`, then `colspan`

#### Scenario: An extended type is sent before new types
- **WHEN** a batch adds `colspan` to the sent `td` type (id `0`) and also uses `tr` for the first time
- **THEN** its types section SHALL hold `td`'s entry with id `0` and both fields, then `tr`'s entry
  with id `1`
- **AND** the string `colspan` SHALL get its id before `tr`'s strings

#### Scenario: A handler field is optional
- **WHEN** `external component <Button emits { Tapped } />` is sent
- **THEN** its `onTapped` field SHALL have value kind handler, occurrence `?` and `Tapped`'s type id

#### Scenario: A union field's value kind follows its cases
- **WHEN** a record has fields typed `type ThemeMode = light | dark` and
  `type LoadState = | idle | failed { message: string }`
- **THEN** the `ThemeMode` field SHALL have value kind case and the `LoadState` field value kind any

#### Scenario: A constant case's name comes from the schema
- **WHEN** a field typed `ThemeMode` holds `dark`, case index `1`
- **THEN** the value SHALL be encoded as a case value of `ThemeMode`'s type id and `1`

#### Scenario: An SVG element has its own type
- **WHEN** an output holds `<a>` inside `<svg>` and `<a>` inside `<div>`
- **THEN** the session SHALL have an SVG `a` type and an HTML `a` type

#### Scenario: The content type is a kind of its own
- **WHEN** a batch first sends a value that holds a formula
- **THEN** its types section SHALL hold the `$content` type with kind `6`, module `none` and `ns` `0`


### Requirement: Values are tagged cells, and nodes and inline records follow a fixed rule
A value SHALL be a tag cell, whose operand is given below, and the rest of its payload:

| Tag | Value | Operand | Then |
| --- | --- | --- | --- |
| 0 | absent | `0` | nothing; only as a field's value, where it removes the field |
| 1 | empty | `0` | nothing |
| 2 | bool | `0` or `1` | nothing |
| 3 | int | `0` | i64 |
| 4 | float | `0` | f64 bits, with NaN written as `0x7FF8000000000000` |
| 5 | string | string id | nothing |
| 6 | case | case index | type id |
| 7 | node | node id | nothing |
| 8 | list | count | values |
| 9 | record | count | type id, (field, value) × count in ascending field order |
| 10 | open record | count | (string id, value) × count in ascending name order |
| 11 | handler | token | side, action type id |
| 12 | function | module string id | name string id |
| 13 | small int | signed 28-bit int | nothing |

An int from `-2^27` to `2^27 - 1` SHALL be a small int, whose tag cell is `(int << 4) | 13` in 32-bit
two's complement and whose int is the cell shifted right by four with the sign extended. Every other
int SHALL be tag `3` with its i64, and a decoder SHALL refuse a tag-`3` int in the small-int range.
Ops, template statics and dispatch values SHALL all use this value encoding.

The empty sequence SHALL always be tag `1`, and a list value SHALL hold at least one item. A list
item SHALL NOT be `empty` or a list, anywhere a list appears: in ops, template statics and dispatch
values. A decoder SHALL refuse such an item, and a producer given a value with a list that holds an
empty value or a list SHALL fail without writing a batch. A field
that is absent SHALL be left out of `CREATE` and of record values. `absent` SHALL appear only as the
value of `SET`, `SET_NAMED` or a value hole. Open-record names SHALL be ordered by their
UTF-8 bytes. `int32` and `float32` values SHALL be sent widened, a `float32` already rounded. `-0.0` SHALL be
preserved. A value of an element, external-component or authored-component type, a markup formula,
or a record that holds such a value at any depth, SHALL be a node. Every other record SHALL be
inline. An inline record SHALL NOT contain a node, except the open records that are an authored
component's `$env` entries and a `$content` node's `locals`, whose values MAY be nodes; such a node
SHALL be owned by the node that holds the open record. A handler's side SHALL be `0` for the producer that sent it and `1`
for a remote peer, and no producer in this change SHALL write `1`.

A host-supplied value whose type name names no schema type and no element tag (a prelude `Range`, a
host-only type) SHALL be an open record that holds the name as a string entry named `$type`, and a
mirror SHALL read that entry back as the value's type name. A value in a field with no declared type
carries no type hint, so a string there SHALL be a string even when it spells a constant case.

#### Scenario: A small int is one cell
- **WHEN** a value is the int `5`
- **THEN** it SHALL be the one cell `0x0000005D`

#### Scenario: A negative small int keeps its sign
- **WHEN** a value is the int `-1`, or the int `-134217728` (`-2^27`)
- **THEN** it SHALL be the one cell `0xFFFFFFFD`, or `0x8000000D`, and read back as that int

#### Scenario: A large int is three cells
- **WHEN** a value is the int `134217728` (`2^27`)
- **THEN** it SHALL be the cells `0x00000003`, `0x08000000` and `0x00000000`

#### Scenario: A data record is inline
- **WHEN** a field holds a `RowData` record with an `id` and a `label`
- **THEN** the value SHALL be an inline record

#### Scenario: A host type the schema does not know keeps its name
- **WHEN** a host-supplied value is `{ "$type": "Range", "start": 1 }` and the schema has no `Range`
- **THEN** the value SHALL be an open record with the entries `$type` = `"Range"` and `start` = `1`
- **AND** the mirror SHALL read it back as a `Range` record

#### Scenario: A list in a list is refused
- **WHEN** a host-supplied value is `[[1], 2]` or `[null, 2]`
- **THEN** the reference producer SHALL fail and write no batch

#### Scenario: An untyped record is an open record
- **WHEN** a host-supplied value has fields but no type
- **THEN** the value SHALL be an open record with its fields in name order

#### Scenario: A formula in an override's value is a node in an open record
- **WHEN** a value holds a `Box` descriptor whose `$env` entry sets `icon` to a markup formula
- **THEN** the entry SHALL be an open record whose `to` value is a node of the `$content` type, owned
  by the `Box` node

