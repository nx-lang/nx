## MODIFIED Requirements

### Requirement: Ids are transport-safe and assigned deterministically
Nodes, types, templates, strings and handler tokens SHALL be referred to only by u32 ids. A batch
SHALL NOT contain a pointer, a memory offset or anything else that has meaning only in the
producer's process. Node `0` SHALL be a valid id. Node ids SHALL be allocated and freed in *runs*: a
`CREATE` allocates a run of one, and an `INSTANCE` a run of its addressable tnodes. A run of `n` SHALL
take the lowest-starting free run that was allocated as a run of exactly `n`, and, when there is
none, the `n` ids that follow the highest id the session has ever allocated. A freed run SHALL become
free whole, from the next batch, and SHALL never be split or joined with another. Type, template and string ids SHALL be assigned from
`0` and SHALL NOT be reused within a session. Their order of first use SHALL be the order in which
the encoder meets them while it writes the batch's ops in order, walking each value depth-first and
left to right, including the values of `INSTANCE` holes. A type SHALL get its id after the types its
entry names (a union case's union, a handler field's action type). A type's or template's strings
SHALL be met when its entry is first needed, in entry order: module, name, field names, then case
names for a type, and static strings in entry order for a template. A handler token SHALL be unique
within a session and SHALL NOT be reused. A handler SHALL keep its token only while it stays in the
value: a handler that leaves the value and later returns SHALL get a new token, so a dispatch that
names its old token is stale.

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
- hand-built streams covering `INSTANCE`, `LIST_MOVE`, open records, string frees, type extension
  and reset;
- dispatch batches;
- runtime goldens, under `runtime/`: for each session script, in the form `reactive-runtime`
  defines, the batches a session writes, the value after each step and the meter report;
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
