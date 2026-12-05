## MODIFIED Requirements

### Requirement: A value stream is a sequence of batches of u32 cells with a fixed header
A value stream SHALL be a sequence of batches within a session. A batch SHALL be little-endian u32
cells, and its length SHALL be a multiple of four bytes. Its header SHALL be seven cells in this order:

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
raise the host's epoch by exactly one, and the host SHALL refuse any other first batch or reset. A dispatch batch SHALL carry the epoch of the producer batches its tokens came from.
`0xFFFFFFFF`, written `none`,
SHALL be reserved for an absent optional cell and SHALL never be an id or a count. A list SHALL be
written as a count followed by its elements, everywhere in the format. In this spec, `[x...]` is such
a list, and a comma-separated run of cells is a fixed tuple with no count. A 64-bit payload SHALL be two
cells, low word first.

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
| 10 | `CELL` | field | element node, cell, index, value |
| 11 | `CELL_INDEX` | `0` | cell, index |
| 12 | `CELL_CLOSE` | `0` | cell |

`CREATE` with type `none` SHALL make an open-record node, and `SET_NAMED` SHALL be used only on such
a node. `CREATE`'s pairs SHALL be in ascending field order. `LIST_MOVE` SHALL remove the item at
`from` and then insert it at `to` in the resulting list. Placing a node in a field, a list item or
the root or a cell's content SHALL be its one placement. `SET`, `LIST_SPLICE`, `LIST_SET`, a new `ROOT`, a `CELL` on an open cell and `CELL_CLOSE` SHALL
detach the nodes they replace. `FREE` SHALL be legal only on a detached node and SHALL release it and every
node in its fields, at any depth. When a batch ends, every live node SHALL be placed, be the root or be a cell's content.
A detached node MAY be placed again in the same batch. A node id freed in a batch SHALL NOT be
created again in the same batch.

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


#### Scenario: Closing a cell detaches its content
- **WHEN** a batch writes `CELL_CLOSE` for an open cell and does not free or place its content
- **THEN** a host validating semantics SHALL refuse the batch

## ADDED Requirements

### Requirement: Cells are contents a producer places beside an element
A *cell* SHALL be a content slot that a producer opens for an element node: a value that a host
draws inside that element's control, which is not one of the element's fields. `CELL` SHALL name the
element node, the element's field the cell belongs to (its operand), the cell id, the item index and
the content value. A `CELL` with an id that is not open SHALL open the cell. A `CELL` with an open id
SHALL replace its content, and its element node and field SHALL be the ones it was opened with.
`CELL_INDEX` SHALL set an open cell's index. `CELL_CLOSE` SHALL close an open cell. A host SHALL refuse
a `CELL` whose element node is not live or is not of an element type, whose field is not a field of
that type, or that names an open cell under another element or field, and SHALL refuse `CELL_INDEX`
and `CELL_CLOSE` of a cell that is not open. A node freed while it has open cells SHALL make the
batch invalid. Cell ids SHALL be u32 ids of their own space: an open SHALL take the lowest id that is
free, and a closed id SHALL be free from the next batch. In a batch, the `CELL` ops SHALL follow the
ops that create their content, `CELL_INDEX` ops SHALL follow every `CELL`, in ascending cell id, and
`CELL_CLOSE` ops SHALL follow those, in ascending cell id, before the `FREE` of what they detached.
A reset SHALL close every cell.

The Rust and JavaScript mirrors SHALL keep open cells, each with its element node, field, index and
content, and SHALL read a cell's content back as they read the root. A cell's content SHALL NOT appear
in its element's value. `DomApplier` SHALL refuse a batch that holds a cell op, naming it, since a DOM
element has no cells.

#### Scenario: Both mirrors read a cell back
- **WHEN** the Rust and JavaScript mirrors apply a golden that opens a cell for a list node
- **THEN** both SHALL read back the cell's element node, field, index and content, and the list's
  value SHALL be what it was before the cell opened

#### Scenario: A closed id is reused in the next batch
- **WHEN** cells `0` to `2` are open, batch `5` closes cell `1`, and batch `6` opens one cell
- **THEN** the new cell SHALL have id `1`

#### Scenario: A list freed with an open cell is refused
- **WHEN** a batch frees a list node and does not close its open cell first
- **THEN** a host validating semantics SHALL refuse the batch

#### Scenario: A page refuses cells
- **WHEN** `DomApplier` applies a batch with a `CELL` op
- **THEN** it SHALL refuse the batch with an error naming `CELL`
