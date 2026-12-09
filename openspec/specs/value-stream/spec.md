# value-stream Specification

## Purpose
Defines the NX value stream: the byte-exact batch format of packed u32 cells that a producer sends to a host
(schema types, templates, interned strings and ops) and the dispatch batches a host sends back, with its id,
validation and determinism rules.
## Requirements
### Requirement: A value stream is a sequence of batches of u32 cells with a fixed header
A value stream SHALL be a sequence of batches within a session. A batch SHALL be little-endian u32
cells, and its length SHALL be a multiple of four bytes. Its header SHALL be seven cells in this
order:

1. the magic `0x5343584E` (the bytes `NXCS`);
2. the version, `2`;
3. flags: bit 0 is reset, and the other bits are reserved and SHALL be `0`;
4. the direction: `0` from producer to host, `1` a dispatch from host to producer;
5. the epoch: the number of resets in the session so far, counted by the producer;
6. the sequence number;
7. the cell count of the whole batch, header included.

Sequence numbers SHALL be counted separately per direction. They SHALL start at `0`, and each batch
SHALL increase the number by one. A batch with the reset flag SHALL have sequence `0`, and the host
SHALL drop every table and node of the session before applying it. A reset SHALL increase the epoch
by one. A host that has applied no batch SHALL accept as its first batch either a batch without the
reset flag in epoch `0` with sequence `0`, or a reset batch in any epoch; every later reset SHALL
raise the host's epoch by exactly one, and the host SHALL refuse any other first batch or reset. A
dispatch batch SHALL carry the epoch of the producer batches its tokens came from. `0xFFFFFFFF`,
written `none`, SHALL be reserved for an absent optional cell and SHALL never be an id or a
count. A list SHALL be written as a count followed by its elements, everywhere in the format. In
this spec, `[x...]` is such a list, and a comma-separated run of cells is a fixed tuple
with no count. A 64-bit payload SHALL be two cells, low word first.

#### Scenario: A reset starts the session over
- **WHEN** a host that has applied batches `0` to `40` receives a batch with the reset flag and
  sequence `0`
- **THEN** it SHALL drop all types, templates, strings and nodes, and apply the batch to an empty
  session

#### Scenario: A session starts without a reset
- **WHEN** a fresh host receives a batch with flags `0`, epoch `0` and sequence `0`
- **THEN** it SHALL apply the batch as the session's first

#### Scenario: A first batch with a later sequence is refused
- **WHEN** a fresh host receives a batch without the reset flag and with sequence `1`
- **THEN** it SHALL refuse the batch

#### Scenario: An out-of-order batch is refused
- **WHEN** a host that has applied batches `0` and `1` receives batch `3` without the reset flag
- **THEN** it SHALL refuse the batch, naming the expected and received sequence numbers

### Requirement: A producer batch has its sections in a fixed order
After the header, a producer batch SHALL hold these sections in order, each a list:

1. new strings;
2. type entries;
3. template entries;
4. ops;
5. freed string ranges.

New strings, types and templates SHALL take effect before the ops, and string frees after them. The
string section SHALL be the first id, the count, the byte length of the UTF-8 blob, the cumulative
UTF-16 end offset of each string, and the blob, zero-padded to a multiple of four bytes. When the
count is `0`, the first id SHALL be `none` and nothing else follows the count. The freed section
SHALL be a list of `(first id, count)` ranges.

#### Scenario: A batch defines and uses a string
- **WHEN** a batch adds the string `danger` as id `40` and sets a field to string `40`
- **THEN** the host SHALL resolve id `40` when it applies the op

### Requirement: Ids are transport-safe and assigned deterministically
Nodes, realized items, types, templates, strings and handler tokens SHALL be referred to only by u32
ids. A batch SHALL NOT contain a pointer, a memory offset or anything else that has meaning only in
the producer's process. Node `0` SHALL be a valid id. Node ids SHALL be allocated and freed in
*runs*: a `CREATE` allocates a run of one, and an `INSTANCE` a run of its addressable tnodes. A run
of `n` SHALL take the lowest-starting free run that was allocated as a run of exactly `n`, and, when
there is none, the `n` ids that follow the highest id the session has ever allocated. A freed run
SHALL become free whole, from the next batch, and SHALL never be split or joined with another. Type,
template and string ids SHALL be assigned from `0` and SHALL NOT be reused within a session. Their
order of first use SHALL be the order in which the encoder meets them while it writes the batch's
ops in order, walking each value depth-first and left to right, including the values of `INSTANCE`
holes. A type SHALL get its id after the types its entry names (a union case's union, a handler
field's action type). A type's or template's strings SHALL be met when its entry is first needed, in
entry order: module, name, field names, then case names for a type, and static strings in entry
order for a template. A handler token SHALL be unique within a session and SHALL NOT be reused. A
handler SHALL keep its token only while it stays in the value, the root's or a realized item's
content: a handler that leaves it and later returns SHALL get a new token, so a dispatch that names
its old token is stale. Realized item ids SHALL be a space of their own, which the producer assigns
by its own rule (`reactive-runtime`), and a host SHALL NOT check how they are assigned. A run a
producer took and returned without writing an op for it SHALL NOT count as allocated or freed in the
stream.

#### Scenario: A batch applies the same over a socket
- **WHEN** a batch is copied byte for byte to another process and applied to a host that has
  applied the session's earlier batches
- **THEN** that host SHALL reach the same state as a host in the producer's process

#### Scenario: A freed id is reused in the next batch
- **WHEN** nodes `0` to `9` exist, batch `5` frees node `4`, and batch `6` creates one node
- **THEN** the new node SHALL have id `4`

#### Scenario: An instance reuses a freed run of its own length
- **WHEN** ids `0` to `40` have been allocated, batch `5` frees a row instance whose run is `12` to
  `14` and a single node `20`, and batch `6` writes an `INSTANCE` of three addressable tnodes and
  then one of four
- **THEN** the first SHALL take base `12` and the second base `41`
- **AND** a `CREATE` in batch `6` SHALL take id `20`

#### Scenario: Allocation does not scan the free ids
- **WHEN** every other row of 10,000 rows has been freed, each a run of three, and a batch then
  creates 5,000 instances of four addressable tnodes
- **THEN** no allocation SHALL examine each free run: counted in a test build, the free runs an
  allocation compares SHALL be at most logarithmic in the free runs of its own length, and none of
  another length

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

### Requirement: Ops and values start with a packed cell
An op's first cell, its op word, and a value's first cell, its tag cell, SHALL be packed cells. A
packed cell SHALL hold a code in bits 0 to 3, `cell & 0xF`, and an operand in bits 4 to 31,
`cell >>> 4`. The code of an op word SHALL be the op code, and the code of a tag cell the value tag.
Codes `0` and `11` to `15` SHALL NOT be op codes, and codes `14` and `15` SHALL NOT be value tags,
so a packed cell is never `none`.

Where the operand is a u32 (a field index, an id or a count), an operand below `0x0FFFFFFF` SHALL be
the u32 itself. The operand `0x0FFFFFFF` SHALL be an escape: the u32 SHALL be the next cell. An
encoder SHALL use the escape exactly when the u32 is `0x0FFFFFFF` or more, and a decoder SHALL refuse
an escaped cell below `0x0FFFFFFF` or equal to `none`, so every op and value has one encoding. Where
an op or value has no operand, the operand SHALL be `0`, and a decoder SHALL refuse a packed cell
with other operand bits set, or with a code that is not an op code or value tag. A bool's operand
SHALL be `0` or `1`, and a decoder SHALL refuse any other. A bool's and a small int's operands are
values, not u32s, so they never escape.

#### Scenario: An op word holds the op code and the field
- **WHEN** a batch sets field `2` of node `7` to string `40`
- **THEN** the op SHALL be the three cells `0x00000024`, `0x00000007` and `0x00000285`: the op word
  (code `4`, operand `2`), the node, and the tag cell (tag `5`, operand `40`)

#### Scenario: A field index that does not fit escapes
- **WHEN** a batch sets field `0x10000000` of node `7` to `empty`
- **THEN** the op SHALL be the cells `0xFFFFFFF4`, `0x10000000`, `0x00000007` and `0x00000001`

#### Scenario: An escape that was not needed is refused
- **WHEN** a `SET`'s op word is `0xFFFFFFF4` and the next cell is `3`
- **THEN** a decoder SHALL refuse the batch

#### Scenario: Reserved bits are refused
- **WHEN** a `ROOT` op word is `0x00000011`, or an `empty` tag cell is `0x00000011`
- **THEN** a decoder SHALL refuse the batch

#### Scenario: A bool operand above 1 is refused
- **WHEN** a value's tag cell is `0x00000022`, tag `2` with operand `2`
- **THEN** a decoder SHALL refuse the batch

#### Scenario: An unknown op code is refused
- **WHEN** an op word's low four bits are `11`
- **THEN** a decoder SHALL refuse the batch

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

### Requirement: Ops change a value by node and field, and ownership is single
An op SHALL be an op word, whose operand is given below, and its other operands:

| Code | Op | Operand | Then |
| --- | --- | --- | --- |
| 1 | `ROOT` | `0` | value |
| 2 | `CREATE` | count | node, type?, (field, value) × count |
| 3 | `INSTANCE` | template | base, count, hole values |
| 4 | `SET` | field | node, value |
| 5 | `SET_NAMED` | string | node, value |
| 6 | `LIST_SPLICE` | field | node, position, remove count, insert count, values |
| 7 | `LIST_SET` | field | node, position, value |
| 8 | `LIST_MOVE` | field | node, from, to |
| 9 | `FREE` | node | nothing |
| 11 | `ITEM_REALIZE` | field | element node, realized item, index, value |
| 12 | `ITEM_INDEX` | `0` | realized item, index |
| 13 | `ITEM_RELEASE` | `0` | realized item |

Code `10` SHALL be reserved for `DISPATCH` in dispatch batches, so no code has two meanings.

`CREATE` with type `none` SHALL make an open-record node, and `SET_NAMED` SHALL be used only on such
a node. `CREATE`'s pairs SHALL be in ascending field order. `LIST_MOVE` SHALL remove the item at
`from` and then insert it at `to` in the resulting list. Placing a node in a field, a list item or
the root or a realized item's content SHALL be its one placement. `SET`, `LIST_SPLICE`, `LIST_SET`,
a new `ROOT`, an `ITEM_REALIZE` on a realized item and `ITEM_RELEASE` SHALL detach the nodes they
replace. `FREE` SHALL be legal only on a detached node and SHALL release it and every node in its
fields, at any depth. When a batch ends, every live node SHALL be placed, be the root or be a
realized item's content. A detached node MAY be placed again in the same batch. A node id freed in a
batch SHALL NOT be created again in the same batch.

`LIST_SPLICE`, `LIST_SET` and `LIST_MOVE` SHALL apply to a field that holds a list, `empty` or
nothing, where `empty` and nothing are a list of no items. A list op that leaves a field with no items
SHALL leave it `empty`. A producer SHALL diff an element's absent `content` as `empty`.

A template node without an id (a tnode that is not addressable) SHALL never be detached: no op can
free it or place it again. A producer SHALL only splice, set or move the items that holes produced,
and a template's static items and child tnodes SHALL stay in place for the instance's lifetime. A
host SHALL refuse an op that would detach such a node.

#### Scenario: Selecting a row is two ops in a fixed order
- **WHEN** the rows page moves the selection from row `m` to row `n`, and `class` is the `tr`'s
  field `0`
- **THEN** the batch's ops SHALL be `SET` of field `0` on `m` to `""` followed by `SET` of field `0`
  on `n` to `"danger"`, in document order

#### Scenario: Clearing a table is one splice and frees
- **WHEN** the rows page clears 1,000 rows
- **THEN** the batch SHALL remove them with one `LIST_SPLICE` and free each row's root

#### Scenario: Clearing a list leaves empty
- **WHEN** a batch's `LIST_SPLICE` removes every item of a `tbody`'s `content`
- **THEN** the field SHALL hold `empty`, and a later `LIST_SPLICE` at position `0` SHALL insert into
  it

#### Scenario: A template node without an id cannot be detached
- **WHEN** a `RowView` row is instantiated and a batch's `LIST_SPLICE` removes the `tr`'s second
  `td`, a tnode without an id
- **THEN** a host SHALL refuse the batch

#### Scenario: A batch that leaks a node is refused
- **WHEN** a batch's `SET` replaces a node-valued field and the batch neither frees nor places the
  old node
- **THEN** a host validating semantics SHALL refuse the batch

#### Scenario: Releasing a realized item detaches its content
- **WHEN** a batch writes `ITEM_RELEASE` for a realized item and does not free or place its content
- **THEN** a host validating semantics SHALL refuse the batch

### Requirement: Templates let a host build static structure once
A template entry SHALL be the template id, a list of tnodes and a list of holes. A tnode SHALL be
the cells `type, addressable, parent?, field?, position?`, then a list of statics, each the cells
`field, position?, value`. Statics SHALL be sorted by field, then position, with `none` first.
Tnodes SHALL be in pre-order with the root first. `parent` and `field` SHALL be `none` only for the
root, and `position` SHALL be `none` for the root and for a child in a single-valued field. A hole
SHALL be the cells `tnode, field, position?, kind`, where kind `0` is a value hole and `1` an items
hole, and `position` is `none` for a value hole. Holes SHALL be sorted by tnode, field and position.
A tnode SHALL be addressable exactly when it is the root or holds a hole.
`INSTANCE` SHALL give ids only to addressable tnodes, in pre-order from `base` as one run. Its
values SHALL be the hole values in hole order, and its count SHALL equal the template's hole count.
A list field's items SHALL be its static items, child tnodes and items holes' values, in position
order, with each items hole's list spliced in.

#### Scenario: A table row is one INSTANCE
- **WHEN** the rows page adds one row from the `RowView` template, whose holes are the `tr`'s
  `class`, `row.id` and `row.label`
- **THEN** the batch SHALL add the row with one `INSTANCE` of three hole values and one
  `LIST_SPLICE` placing its root
- **AND** the instance SHALL use ids only for the `tr` and the two nodes holding `row.id` and
  `row.label`

### Requirement: Stream templates are derived from IR templates by a fixed rule
A producer that instantiates IR templates (`ir-templates`) SHALL derive stream templates this way:

- an authored-component tnode SHALL become a hole in its parent: a value hole in a single-valued
  field, and an items hole in a list field. Its content subtrees SHALL become separate stream
  templates;
- a spread hole SHALL become one value hole per field in its field list, whose value is `absent`
  when no bag set the field;
- a default hole SHALL become a value hole;
- each distinct element namespace context of an IR template SHALL be its own stream template;
- a field with several sources (a spread and the conditional default that applies when no bag sets
  the field, say) SHALL get one value hole, whose value the producer computes in evaluation order;
- a static entry SHALL be a static value read as `ir-templates` says: a number at a field whose type
  or item type is `float32`, constrained or not, rounded to the nearest `float32` and sent widened,
  an integer at another float field as a float, and any other literal as itself;
- a record whose type the schema does not hold (a prelude `Range`, say), or a union case with fields
  of a union the schema does not hold, SHALL be one hole in its parent's field whose value is the
  whole record, sent as an open record;
- a `unionCase` tnode of a constant case of a union the schema holds, as the section may hold a
  linked union's constant case, SHALL be a static value of its parent's field, as a static entry of
  the same case is;
- constructions inside an authored component's props SHALL NOT be part of any stream template.
  Their values reach the stream through that component's rendered output;
- an IR template whose root is an authored component SHALL have no stream template of its own, and
  the producer SHALL instantiate the component's body templates in its place;
- an IR template whose tnodes are all inline records SHALL have no stream template, and its value
  SHALL be sent inline;
- an inline-record tnode inside an element or component template SHALL NOT be a stream tnode. A
  record with no holes at any depth SHALL become a static value of its parent's field, and any other
  SHALL become one hole in its parent's field, whose value is the whole record: a value hole in a
  single-valued field, and an items hole at the record's position in a list field;
- template ids SHALL be assigned in order of first instantiation.

Such a producer SHALL place an authored component's rendered output where its descriptor is, and
SHALL NOT send component state. A render of several items, or none, in a single-valued field SHALL
be sent as a list or as `empty`.

#### Scenario: A float32 static is sent rounded
- **WHEN** an IR template holds `<Swatch l=0.623 />`, where `l` is `float32 where in 0.0..=1.0`, as
  an inline record with no holes in an external component's field
- **THEN** the stream template's static value SHALL hold `l` as the float `0.6230000257492065`

#### Scenario: A component in a template becomes a hole
- **WHEN** an IR template holds `<div><Card title="Hi" /></div>`, where `Card` is authored
- **THEN** the stream template SHALL hold the `div` with an items hole where `Card` was

### Requirement: Strings are decoded once per batch
A JavaScript host SHALL decode a batch's new strings with one call of
`new TextDecoder("utf-8", { ignoreBOM: true, fatal: true })` and slice by the UTF-16 end offsets.
It SHALL refuse a batch whose last end offset differs from the decoded length. Input that is not
four-byte aligned SHALL be copied before it is read as cells. String ids SHALL be resolved when an
op is applied, and a host SHALL NOT need a string id after the batch that frees it.

#### Scenario: A leading byte-order mark survives
- **WHEN** a batch's first new string starts with U+FEFF
- **THEN** the host SHALL keep the U+FEFF in that string and every later offset SHALL be correct

### Requirement: Hosts send actions back in dispatch batches
A dispatch batch SHALL be the header with direction `1` and its own sequence numbers, then two
sections: a string section in the producer layout, then a list of `DISPATCH` ops (op code `10`, whose
operand is the token, then the value). Its string ids SHALL be local to the batch, starting at `0`, and never enter the session's
table; with no strings, the section is the count `0` preceded by first id `none`, as in a producer
batch. A dispatch value SHALL hold no nodes, handlers or functions. Its epoch SHALL be the host's
current epoch. Dispatch sequence numbers SHALL restart at `0` after the host applies a reset. A
dispatch whose epoch is older than the producer's SHALL be ignored and reported as stale. The producer SHALL send a handler's action type in or before the batch that
sends the handler. The producer SHALL keep a handler's token while the handler stays equal, so a
re-render that makes an equal handler writes no op. A dispatch naming a token the producer no longer
holds SHALL be ignored and reported to the producer's host API as stale. A held token's value SHALL be
a record of the handler's action type. The producer SHALL take a dispatch batch whole or not at all:
when any held dispatch's value is not such a record or cannot be read, it SHALL refuse the batch,
report no event and leave its dispatch sequence where it was.

#### Scenario: A handler that returns gets a new token
- **WHEN** a value's handler goes from `h1` (token `0`) to `h2` (token `1`) and back to `h1`
- **THEN** the producer SHALL send `h1` with token `2`
- **AND** a dispatch naming token `0` SHALL be reported as stale

#### Scenario: A dispatch with a wrong action value is refused whole
- **WHEN** a dispatch batch's first dispatch is valid and its second names a held token with a value
  of another type
- **THEN** the producer SHALL refuse the batch, report neither dispatch, and expect the same dispatch
  sequence number next

#### Scenario: A stale token does nothing
- **WHEN** a host dispatches token `12` after the producer replaced that handler with token `13`
- **THEN** the producer SHALL run no handler and SHALL report the dispatch as stale

### Requirement: Batches are validated in two levels
Every host SHALL validate a batch structurally before applying it: the header, the section layout,
op codes, operand shapes and id bounds. A host that validates semantics, as the mirror always does,
SHALL also check node, type, field and template liveness, ownership and the end-of-batch rule
before applying any op, so a refused batch leaves it unchanged. Its semantic checks SHALL include a
node id created in the batch that freed it, a node inside an inline record, and an op that detaches a
template node without an id. A host that finds a semantic error
while applying SHALL treat the session as broken and request a reset.

#### Scenario: A malformed batch leaves the mirror unchanged
- **WHEN** a batch's third op names a node id that is not live
- **THEN** the mirror SHALL refuse the batch and SHALL NOT have applied its first two ops

### Requirement: Streams are deterministic
Given the same program, schema, inputs and changes, a producer SHALL write byte-identical batches,
including ids, type and template order, string ids, tokens, string frees and op order. A session of
`reactive-runtime` SHALL group changes into one batch per flush and SHALL order its ops as that
capability defines. The reference producer
SHALL create each new node after its children, so `CREATE` values name only nodes that exist. It
SHALL then write a `ROOT` when the root value changed, then `SET`, `SET_NAMED`, `LIST_SPLICE` and `LIST_SET` in document order of the new value
(pre-order, each node's fields ascending), and last the `FREE`s in ascending node id order.

#### Scenario: Two runs write the same bytes
- **WHEN** the reference producer builds the stream for one corpus entrypoint twice
- **THEN** both runs SHALL write identical bytes

#### Scenario: The two producers agree on what a host reads
- **WHEN** the reference producer encodes a corpus entrypoint's result whose value holds no authored
  component, and a session is started for the same entrypoint
- **THEN** the two streams MAY differ in bytes, and both mirrors SHALL read the same value from each

### Requirement: A reference producer, mirror and goldens define the format's meaning
The `nx-value-stream` crate SHALL provide an encoder, a decoder, a host mirror and a reference
producer. The reference producer SHALL take the linked program's schema and two values, and write
`CREATE`, `SET`, `SET_NAMED`, `LIST_SPLICE`, `LIST_SET` and `FREE` by a positional diff. It encodes
authored-component descriptors as nodes of their component type, unrendered. The mirror SHALL read
values back in a tagged form that keeps int and float distinct. `empty` SHALL read back as the empty
sequence. A list field SHALL read back by its occurrence: one item binds as itself on a field of one
or `?`, and as a list on `+` or `*`. An element's `content` SHALL read back as evaluation binds it:
one item as itself, several as a list, and none as an absent field. A component's content field that
holds `empty` SHALL read back as an absent field too, in the value and in the tagged form: a producer
MAY send a content field that has no items as `empty` or leave it out, and a mirror SHALL read the two
alike. A session sends an items hole that has no items as `empty` on every kind of node, and a list op
that removes the last item leaves `empty`, so a content field reads the same after an update as after a
build. A field of an update-record type that holds `empty` SHALL still read back present and empty.
Handler tokens SHALL be compared by order of first appearance.

`specs/value-stream/` SHALL hold five kinds of golden:

- producer goldens: a build stream for every corpus function entrypoint result, and positional
  diffs of value pairs;
- hand-built streams covering `INSTANCE`, `LIST_MOVE`, open records, string frees, type extension,
  reset, and realized items: realized, replaced, re-indexed, released, and released by a reset;
- dispatch batches;
- runtime goldens, under `runtime/`: for each session script, in the form `reactive-runtime`
  defines, the batches a session writes, the value and the realized items after each step and the meter
  report;
- refused batches: a prefix of batches that apply, then one batch that every host refuses, with its
  kind: structural, which the decoder refuses, or semantic, which decodes and the mirror refuses;
  and dispatch batches, with kind dispatch, that a producer's dispatch decoder refuses.

Each golden SHALL store the batch bytes and the expected values in a tagged JSON form, with ints as
decimal strings and floats as 16-hex-digit bits. The Rust and JavaScript mirrors SHALL both read
every golden back to its expected values.

#### Scenario: Every corpus result round-trips
- **WHEN** the reference producer encodes a corpus entrypoint's result and the mirror applies it
- **THEN** the mirror's value SHALL equal the result, including unrendered component descriptors

#### Scenario: Both mirrors agree on the goldens
- **WHEN** the Rust and JavaScript mirrors apply the same golden stream
- **THEN** both SHALL read back the recorded values, with ints and floats kept distinct

#### Scenario: Both mirrors refuse the same batches
- **WHEN** the Rust and JavaScript mirrors apply a refused golden
- **THEN** both SHALL apply its prefix, refuse its last batch with the recorded kind, and stay
  unchanged

#### Scenario: A runtime golden reads back the rendered value
- **WHEN** either mirror applies a runtime golden's batches
- **THEN** after each batch it SHALL read back the recorded value, in which every authored component
  is replaced by its rendered output

### Requirement: A formula is sent as a node of the reserved content type
A program that can hold a markup formula in a value the stream sends SHALL send one type of
kind `6`, named `$content`, before or in the batch of its first use, whose fields are, in order:
`module` (string), `declaration` (string), `node` (int), `fingerprint` (string), `locals` (any, an
open record by local name), `$env` (record, `*`), `around` (record, `*`) and `token` (string, `?`,
the token a host form carries, which no runtime writes once the instance tree is retired). A formula SHALL be a
node of that type, sent with `CREATE` like any node, wherever a field's value kind is node, record or
any, an authored component's typed content and prop fields included. A mirror SHALL read such a node
back as the host form `{ "$type": "$content", … }`. A host SHALL NOT run it, and SHALL hand it back
unchanged, in a dispatch value or when it initializes the child. Its fields SHALL NOT change once
created; a new formula SHALL be a new node. The reference producer SHALL write it, and the goldens
SHALL hold a producer golden whose result holds an authored descriptor with a formula in a prop. A session of
`reactive-runtime` SHALL send no node of this type and SHALL NOT send the type: it renders every
authored component, places the markup in its props, and forces what a handler returns. Both mirrors
and `DomApplier` SHALL still accept the type kind `6` and `$content` nodes, in prop fields and as
values in the open records of `$env` entries and `locals`, so one mirror reads the reference
producer's streams and a session's.

#### Scenario: An unrendered descriptor carries its markup
- **WHEN** the reference producer encodes `let root() = { <Box><b>{env.mode}</b></Box> }`, where `Box`
  is an authored component with `content body: Element+`
- **THEN** the `Box` node's `body` field SHALL hold one node of the `$content` type
- **AND** the mirror SHALL read the result back equal to the result, with `body` holding the host
  form

#### Scenario: Both mirrors read the content type
- **WHEN** the Rust and JavaScript mirrors apply that golden
- **THEN** both SHALL read back the recorded values

#### Scenario: A session's stream holds no formula
- **WHEN** a session builds `let root() = { <Box><b>{env.mode}</b></Box> }`, where `Box` is an
  authored component that places its content
- **THEN** the first batch SHALL hold the `b` as an element node under `Box`'s output, no type of
  kind `6` and no `$content` node

### Requirement: Realized items are contents a producer places beside an element
A *realized item* SHALL be a content slot that a producer realizes for an element node: a value a
host draws inside that element's control, which is not one of the element's fields. `ITEM_REALIZE`
SHALL name the element node, the element's field the realized item belongs to (its operand), the
realized item id, the item index and the content value. An `ITEM_REALIZE` with an id that is not
realized SHALL realize the realized item. An `ITEM_REALIZE` with a realized id SHALL replace its
content, and SHALL name the element node and field it was realized with. `ITEM_INDEX` SHALL set a
realized item's index, and `ITEM_RELEASE` SHALL release a realized item. A host SHALL refuse an
`ITEM_REALIZE` whose element node is not live or is not of an element type, whose field is not a
field of that type, or that names a realized item under another element or field, and SHALL refuse
`ITEM_INDEX` and `ITEM_RELEASE` of an item that is not realized. A batch that frees a node with
realized items, by its own `FREE` or as part of a freed node's subtree, SHALL be refused. A reset
SHALL release every realized item, and a reset batch SHALL hold no realized-item op.

The Rust and JavaScript mirrors SHALL keep realized items, each with its element node, field, index
and content, and SHALL read a realized item's content back as they read the root. A realized item's
content SHALL NOT appear in its element's value.

#### Scenario: Both mirrors read a realized item back
- **WHEN** the Rust and JavaScript mirrors apply a golden that realizes an item for a list node
- **THEN** both SHALL read back the realized item's element node, field, index and content, and the
  list's value SHALL be what it was before the item was realized

#### Scenario: A list freed inside a subtree with a realized item is refused
- **WHEN** a batch frees a `Stack` node whose content holds a list node with a realized item, and
  releases no realized item
- **THEN** a host validating semantics SHALL refuse the batch

#### Scenario: A reset releases the mirror's realized items
- **WHEN** a mirror with two realized items applies a reset batch
- **THEN** it SHALL hold no realized item

### Requirement: A number at an untyped position is written by its value
A producer SHALL choose the tag of a number at an untyped position from the number alone.
A position is typed when the declared item type of its field is `int`, `float` or `float32`. At a
`float` or `float32` position every number SHALL be written as a float. At an `int` position an int
SHALL be written as an int, and a float SHALL be written as the int of its value when it is integral
and from `-2^53` to `2^53` (`-0.0` as `0`) and as a float otherwise. Every other position is
untyped: an element's property or content, an open record's entry, the root, and a field whose
declared item type is `object`, a type alias or any other type that does not say int or float. At an
untyped position a float whose value is integral and from `-2^53` to `2^53` SHALL be written as the
int of that value, by the int rule of this capability, and every other float SHALL be written as a
float: `-0.0`, NaN, the infinities, a float with a fraction and an integral float beyond `2^53`. An
int SHALL be written as an int at every position, beyond `2^53` too, except in a runtime whose
numbers carry no int variant, where a computed int beyond `2^53` is a float and SHALL be written
as one. The rule SHALL hold for values
in ops, for template statics and for the reference producer, so that a runtime whose numbers carry
no int or float variant writes the same cells.

#### Scenario: An integral float at an element property is an int
- **WHEN** a producer writes `<meter value={1.0} />`, whose `value` property holds the float `1.0`
- **THEN** the property's value SHALL be the small int `1`
- **AND** a mirror's tagged read SHALL be `{"int": "1"}`

#### Scenario: A typed float field stays a float
- **WHEN** a producer writes a record whose field `size: float` holds `14.0`
- **THEN** the field's value SHALL be a float with the bits of `14.0`

#### Scenario: Negative zero and NaN stay floats
- **WHEN** a producer writes `-0.0` and NaN at fields of type `object`
- **THEN** both values SHALL be floats, with the bits `8000000000000000` and `7ff8000000000000`

#### Scenario: An integral float beyond 2^53 stays a float
- **WHEN** a producer writes the float `9007199254740994.0` at an element property
- **THEN** the value SHALL be a float
- **AND** the int `9007199254740993` at the same position SHALL be an int

