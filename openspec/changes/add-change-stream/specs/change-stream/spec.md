## ADDED Requirements

### Requirement: A change stream is a sequence of versioned batches of u32 cells
A change stream SHALL be a sequence of batches sent from a producer to one host in a session. Each
batch SHALL be little-endian u32 cells: a header (magic `NXCS`, version `1`, sequence number and
cell count), then the type, template, string, freed-string and op sections in that order, each
present and an empty one written as a count of `0`. Sequence numbers SHALL start at `0` and increase
by one. A host SHALL refuse a batch whose magic, version, sequence number, cell count or op code it
does not accept, and SHALL decode and validate the whole batch before applying any op, so a refused
batch leaves the host's state unchanged.

#### Scenario: An out-of-order batch is refused
- **WHEN** a host that has applied batches `0` and `1` receives batch `3`
- **THEN** it SHALL refuse the batch, naming the expected and received sequence numbers
- **AND** its tables and nodes SHALL be unchanged

#### Scenario: A malformed batch changes nothing
- **WHEN** a batch's third op names a node id the host has never created
- **THEN** the host SHALL refuse the batch
- **AND** SHALL NOT have applied its first two ops

### Requirement: Every reference in a stream is a transport-safe id
Nodes, types, templates and strings SHALL be referred to only by u32 ids the producer assigns. A
batch SHALL NOT contain a pointer, a memory offset or anything else that has meaning only in the
producer's process. Node ids SHALL be dense and SHALL be reused after `FREE`, taking the lowest free
ids in order. `INSTANCE` SHALL use ids `base` to `base + n − 1` for a template of `n` nodes.

#### Scenario: A batch applies the same over a socket
- **WHEN** a batch is copied byte for byte to another process and applied to a fresh host that has
  applied the session's earlier batches
- **THEN** that host SHALL reach the same state as a host in the producer's process

#### Scenario: A freed id is reused
- **WHEN** nodes `0` to `9` exist, node `4` is freed, and the producer then creates a node
- **THEN** the new node SHALL have id `4`

### Requirement: The schema is sent once per type, before its first use
A type entry SHALL be `[type id, kind, name, [field...], [case...]]`, where a field is
`[name, value kind]` and the kind is `0` record, `1` union, `2` external component or `3` element.
A type SHALL be sent in the batch before or containing its first use, and only once per session.
Record and union-case fields SHALL be in flattened declaration order, external component fields in
prop order followed by emits as handler-kind fields, and element fields SHALL be the property names
the program uses on that tag across all its modules, in first-use order. The producer SHALL map each
module's template field references onto these host field indices.

#### Scenario: One element type for a tag used in two modules
- **WHEN** module `a` writes `<td class="x" />` and module `b` writes `<td colspan={2} class="y" />`
- **THEN** the session SHALL have one `td` type whose fields are `class`, then `colspan`
- **AND** both modules' `class` SHALL be host field `0`

#### Scenario: A constant case's name comes from the schema
- **WHEN** a field holds `ThemeMode.dark`, case index `1` of `ThemeMode`
- **THEN** the value SHALL be encoded as `case (ThemeMode's type id, 1)`
- **AND** the host SHALL read the name `dark` from the type entry

### Requirement: Values are tagged cells
A value SHALL be a tag cell followed by its payload: `0` empty; `1` bool; `2` int as two cells of
an i64, low word first; `3` float as two cells of f64 bits; `4` string id; `5` constant case (type,
case index); `6` node id; `7` list (count, then values); `8` inline record (type, count, then
field and value pairs); `9` handler (token, side). A JavaScript host SHALL read an int as a number
when it is within the safe integer range and as a `BigInt` otherwise. A record SHALL be sent as a
node when the producer may later change its fields, and inline otherwise. A host reading values back
SHALL treat a node and an inline record of the same type and fields as the same value.

#### Scenario: A large integer survives in JavaScript
- **WHEN** a field holds the int `9007199254740993`
- **THEN** a JavaScript host SHALL read it as the `BigInt` `9007199254740993n`

#### Scenario: An action payload is inline
- **WHEN** a host dispatches an action whose value is a `Saved` record
- **THEN** the value SHALL be encoded as an inline record, not a node

### Requirement: Ops change a value by node and field
A batch's ops SHALL be drawn from this set, each a code followed by its operands:

| Code | Op | Operands |
| --- | --- | --- |
| 1 | `ROOT` | value |
| 2 | `CREATE` | node, type, count, (field, value) × count |
| 3 | `INSTANCE` | base, template, hole values in the template's hole order |
| 4 | `SET` | node, field, value |
| 5 | `SET_NAMED` | node, string, value |
| 6 | `LIST_INSERT` | node, field, position, value |
| 7 | `LIST_REMOVE` | node, field, position |
| 8 | `LIST_MOVE` | node, field, from, to |
| 9 | `FREE` | node |

`FREE` SHALL release the node and every node it owns. A node SHALL be owned by the field it was
last placed in. Replacing a subtree SHALL be a `SET` of the new node followed by a `FREE` of the old.
`SET_NAMED` SHALL be used only for `object`-typed values and records whose fields are not declared.
Keys SHALL NOT be sent: a keyed reorder SHALL be a sequence of `LIST_MOVE`s.

#### Scenario: Selecting a row is one op
- **WHEN** the rows page selects row 7, whose `tr` is node `n`, and the `tr`'s `class` field is
  host field `0`
- **THEN** the batch's ops SHALL be `SET n 0 "danger"` and, for the previously selected row,
  `SET m 0 ""`

#### Scenario: A swap of two keyed rows is two moves
- **WHEN** a producer that matches items by key sees rows `1` and `998` of the `tbody`'s content swap
- **THEN** it SHALL be able to express the change as two `LIST_MOVE` ops, with no node created or
  freed

### Requirement: Templates let a host build static structure once
A template entry SHALL list its nodes in pre-order, each with a host type id, its parent
`(node, field, position)` and its static fields as `(field, value)` pairs, then its holes as
`(node, field, position, kind)`, where kind `0` is a value hole and `1` an items hole and
`position` is `none` for a value hole. A template SHALL be sent before or with its first
`INSTANCE`. Default holes and spread holes of the IR template SHALL be resolved by the producer, so
a host sees only value holes and items holes. An items hole's value SHALL be a list whose items are
placed at the hole's position. A host MAY expand `INSTANCE` into the nodes it describes without
caching the template.

#### Scenario: A table row is one INSTANCE
- **WHEN** the rows page adds one row from the `RowView` template, whose holes are the `tr`'s
  `class`, `row.id` and `row.label`
- **THEN** the batch SHALL add the row with one `INSTANCE` op of three hole values, plus one
  `LIST_INSERT` placing its root

### Requirement: Strings are batched and freed by range
A batch's new strings SHALL be one UTF-8 blob with each string's UTF-16 end offset, so a JavaScript
host decodes the batch with one `TextDecoder` call and slices the result. String ids SHALL be
consecutive from the section's first id. The producer SHALL free strings by id ranges once no live
node, template or type references them, and SHALL reuse freed ids.

#### Scenario: One decode per batch
- **WHEN** a JavaScript host applies a batch that adds 2,000 strings
- **THEN** it SHALL call `TextDecoder.decode` once for the batch

#### Scenario: A long session does not grow the string table without bound
- **WHEN** a list of 1,000 labels is replaced by 1,000 new labels a hundred times
- **THEN** the host's string table SHALL hold at most the live labels plus the strings of one
  replacement

### Requirement: Hosts send actions back with handler tokens that know their side
A handler value SHALL carry a token and a side, `0` for the runtime that sent it and `1` for a
remote peer. A host SHALL dispatch an action as a batch with the same header whose op section holds
`DISPATCH token value`. No producer in this change SHALL write side `1`.

#### Scenario: A click dispatches the token
- **WHEN** a host applies a node whose `onClick` field holds `handler 12 0`, and the user clicks it
- **THEN** the host SHALL send `DISPATCH 12` with the action's value

### Requirement: Hosts see rendered output, not authored components
The stream SHALL show an authored component's rendered output where its descriptor is placed, and
SHALL NOT carry component state. An external component SHALL be a node of its external-component
type, with its props as fields.

#### Scenario: An authored component is transparent
- **WHEN** a page renders `<Card title="Hi" />`, where `Card` is authored and renders
  `<div class="card">{title}</div>`
- **THEN** the stream SHALL contain a `div` node, not a `Card` node

### Requirement: Streams are deterministic
Given the same program, inputs and sequence of changes, a producer SHALL write byte-identical
batches, including id assignment, type and template order and string ids.

#### Scenario: Two runs write the same bytes
- **WHEN** the reference producer builds the stream for one corpus entrypoint twice
- **THEN** both runs SHALL write identical bytes

### Requirement: A reference producer and mirror define the format's meaning
The `nx-change-stream` crate SHALL provide an encoder, a decoder, a host mirror that applies batches
and reads back an NX value, and a reference producer that diffs two values into batches. The mirror's
read-back value SHALL equal the value the batches describe, with the one-item content rule
evaluation uses. The corpus SHALL hold golden streams in `specs/change-stream/`: a build stream for
every function entrypoint result of the conformance corpus, and value-pair diffs covering every op,
value tag, string freeing and template instantiation. The Rust mirror and the JavaScript mirror
SHALL both read every golden stream back to its recorded values.

#### Scenario: Every corpus result round-trips
- **WHEN** the reference producer encodes a corpus entrypoint's result and the mirror applies it
- **THEN** the mirror's value SHALL equal the result

#### Scenario: Both mirrors agree on the goldens
- **WHEN** the Rust and JavaScript mirrors apply the same golden stream
- **THEN** both SHALL read back the recorded values
