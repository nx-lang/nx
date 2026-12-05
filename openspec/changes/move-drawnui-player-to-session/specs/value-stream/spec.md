## MODIFIED Requirements

### Requirement: A value stream is a sequence of batches of u32 cells with a fixed header
A value stream SHALL be a sequence of batches within a session. A batch SHALL be little-endian u32
realized items, and its length SHALL be a multiple of four bytes. Its header SHALL be seven realized
items in this order:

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
written `none`, SHALL be reserved for an absent optional realized item and SHALL never be an id or a
count. A list SHALL be written as a count followed by its elements, everywhere in the format. In
this spec, `[x...]` is such a list, and a comma-separated run of realized items is a fixed tuple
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

## ADDED Requirements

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
  list's value SHALL be what it was before the realized item realized

#### Scenario: A list freed inside a subtree with a realized item is refused
- **WHEN** a batch frees a `Stack` node whose content holds a list node with a realized item, and
  releases no realized item
- **THEN** a host validating semantics SHALL refuse the batch

#### Scenario: A reset releases the mirror's realized items
- **WHEN** a mirror with two realized items applies a reset batch
- **THEN** it SHALL hold no realized item
