## ADDED Requirements

### Requirement: A host opens a cell for one item of an element's function-valued property
A session SHALL let a host open a *cell* with `open_cell(node, template, items, index)`. `node` is
the stream id of a live node of an element type, `template` is the name of one of its fields whose
declared type is a function type, and `items` is the name of one of its fields that holds a list.
`index` is a position in that list. The session SHALL take the function value the template field
holds and the item at `index` of the items field as they stand after the last flush. It SHALL bind
the function type's parameters as follows: the parameter whose declared type is the items field's
item type gets the item, and a parameter of type `int`, when the type has one, gets the index. It
SHALL then call the function with the parameters the function declares. The call SHALL refuse with
`nx-session-cell`, and change nothing, when:

- the node is not live or is not an element;
- either field is missing or has the wrong kind;
- the template field holds no function, or the index is outside the list;
- the function type has a required parameter that is neither the item nor the index, or the item and
  the index cannot be told apart by type.

The call SHALL evaluate the function at once, within `max_fuel` units of its own. It SHALL return the
cell's id, and SHALL hold the result as the cell's content, which the next flush writes. A cell
SHALL be output of the session like any other: a tracked computation produces its content, a
component instance in it is placed and keeps state as at any other place, and a flush SHALL update
it when what it read changes. A cell SHALL have the environment of its element's position, with the
overrides where the function is written, as markup placed there has. Its component depth and its
template-instance depth SHALL continue from the element's. A handler made in the function's body
outside any component SHALL belong to no instance, as a handler of the root entrypoint does, and
what it returns SHALL be a host effect.

`close_cell(cell)` SHALL close an open cell: the next flush detaches and frees its content, and its
state is discarded. Closing a cell the session does not hold SHALL change nothing. `open_cell` and
`close_cell` SHALL be inputs: they write nothing until the next flush.

#### Scenario: A list's cell is built on request
- **WHEN** the root renders `<List TItem=Contact ItemsSource={contacts} ItemTemplate={ContactRow} />`
  with three contacts, and the host opens a cell for index `1` and flushes
- **THEN** the flush's batch SHALL hold a `CELL` op for that list node whose content is
  `ContactRow`'s output for the second contact and index `1`
- **AND** no cell SHALL be built for index `0` or `2`

#### Scenario: A cell reads the environment where the list is placed
- **WHEN** the list is inside `provide env.colorMode=dark { … }` and its template reads
  `env.colorMode`
- **THEN** the cell's content SHALL be what the template gives for `dark`

#### Scenario: A component in a cell keeps its state
- **WHEN** a cell holds a `Counter` whose count a dispatch raised to `3`, and a flush follows an
  unrelated change
- **THEN** the cell's `Counter` SHALL still show `3`, and the flush SHALL write no op for it

#### Scenario: A template that fails fails alone
- **WHEN** the template divides by a field that is `0` for the item at index `2`, and the host opens
  that cell
- **THEN** `open_cell` SHALL return the division diagnostic, the session SHALL hold no cell for it,
  and the next flush SHALL write only what other inputs changed

#### Scenario: A template that takes only the item
- **WHEN** the template property holds `CompactRow`, which declares only `Item`
- **THEN** the cell SHALL be `CompactRow`'s output for the item

#### Scenario: An ambiguous function type is refused
- **WHEN** an element's items field is `int+` and its template's type is
  `<function Item:int Index:int />`
- **THEN** `open_cell` SHALL refuse with `nx-session-cell`

### Requirement: A cell is keyed like a for row and follows its item
A cell's key SHALL be its item's key when the item type has a key clause, its own or inherited, as
`add-type-keys` defines it, and its index otherwise, with the key evaluated and charged as a for
block's row key is. Opening a cell whose element, template field, items field and key match an open
cell SHALL return the open cell and change nothing. When a flush finds the items field changed, it
SHALL match the element's open cells by key against the new items, in item order. A matched cell SHALL
be kept: its item and index SHALL be written to its cells, which notifies only the computations that
read a cell that changed, and a changed index SHALL be written as `CELL_INDEX`. A cell whose key is
gone SHALL be closed by that flush. An item whose key repeats an earlier item's key SHALL fail the
flush with `nx-ir-duplicate-key`, as in a for block. When the template field holds another function
value, each open cell of it SHALL be built again, with the same id and without the state it had. When
the element is freed, its open cells SHALL be closed in the same batch, before it.

#### Scenario: An inserted item keeps the other cells
- **WHEN** `Contact` has `key email`, cells are open for Ada at index `0` and Kai at index `1`, and a
  flush inserts Mira at index `0`
- **THEN** the batch SHALL hold `CELL_INDEX` ops moving Ada to `1` and Kai to `2`, and no `CELL` op
- **AND** a component in Ada's cell SHALL keep its state

#### Scenario: A removed item closes its cell
- **WHEN** a cell is open for Kai and a flush removes Kai from the items
- **THEN** the batch SHALL close Kai's cell and free its content

#### Scenario: Without a key, cells follow position
- **WHEN** the item type has no key, a cell is open at index `1`, and an item is inserted at `0`
- **THEN** the cell SHALL stay at index `1`, and its content SHALL follow the item now at `1`

#### Scenario: A new template rebuilds the open cells
- **WHEN** a handler switches `ItemTemplate` from `ContactRow` to `CompactRow` while two cells are
  open
- **THEN** the flush SHALL write a `CELL` op for each open cell, with its id unchanged

#### Scenario: A list that leaves closes its cells
- **WHEN** an `if` removes the list while three of its cells are open
- **THEN** the batch SHALL hold `CELL_CLOSE` for each of the three before the list's `FREE`

## MODIFIED Requirements

### Requirement: A failed call changes nothing
A failed call SHALL report the runtime's diagnostics, whether it is `start`, `dispatch`,
`set_arguments`, `set_environment`, `open_cell`, `close_cell`, `flush` or `reset`, and SHALL leave the
session able to continue. A failed `dispatch`, `set_arguments`, `set_environment` or `open_cell` SHALL
leave every source cell and every open cell as it was before the call. A failed
`flush` SHALL write no batch and SHALL restore the session to what it held after its last successful
flush: the live tree, the records, the kept results, the revision counter, the outbound stream
tables, the string counts and tokens, the open cells, and the source cells, so that every input since
that flush is discarded and the host's tree is still the session's output. The inbound dispatch
sequence and the epoch SHALL NOT be restored: a dispatch batch the session took stays taken. An effect
a discarded dispatch returned SHALL NOT be undone, since the host already has it. The failure SHALL
list the inputs it discarded, in order: each dispatch batch by its sequence number, each
`set_arguments` and `set_environment`, each opened cell by its id, and each closed cell by its id. A
failed `start` SHALL return no session.

#### Scenario: A hole that fails discards the action
- **WHEN** a dispatch sets `divisor` to `0`, and the flush fails with a division diagnostic in a hole
  that reads it
- **THEN** `flush` SHALL return the diagnostic and no batch, and `divisor` SHALL hold its earlier
  value
- **AND** the failure SHALL list that dispatch batch's sequence number as discarded
- **AND** a later dispatch of a token the host read before SHALL run

#### Scenario: A failed flush leaves the stream in step
- **WHEN** a flush fails and the next flush succeeds
- **THEN** the next batch's sequence number SHALL follow the last batch the host applied, and every
  id in it SHALL be valid for a host that applied no batch in between

#### Scenario: The next dispatch after a failed flush is accepted
- **WHEN** a host sends dispatch batches `4` and `5`, the flush fails, and the host sends batch `6`
- **THEN** the session SHALL take batch `6`, and SHALL refuse a batch numbered `4`

#### Scenario: An effect of a discarded dispatch stays returned
- **WHEN** a dispatch returns a `DoSearch` effect and patches state, and the flush then fails
- **THEN** the state patch SHALL be discarded, and the session SHALL NOT report the effect again or
  withdraw it

#### Scenario: A failed flush discards a cell opened since the last flush
- **WHEN** a host opens cell `4` and the next flush fails in a hole elsewhere
- **THEN** the failure SHALL list cell `4` as discarded, and the session SHALL hold no cell `4`

### Requirement: The session is exported through the C ABI
The `nx-ffi` library SHALL export the session over a program artifact handle: start, set arguments,
set environment, dispatch, open a cell, close a cell, flush, reset and free. Batches SHALL cross as
byte buffers the library owns until the caller releases them, with a null buffer for a flush that
writes no batch. Root arguments, root environment values and effects SHALL cross in the value formats
the library already uses. A cell's element SHALL be named by its node id and its fields by name, and
an opened cell's id SHALL be returned. A failure SHALL return the diagnostics the library already
returns for a failed call, and a session handle SHALL stay usable after one. The ABI version SHALL
be `16`. The exports SHALL be built with the guard meter, and no managed wrapper is required by this
change.

#### Scenario: A C host drives a counter
- **WHEN** a C caller starts a session for a `Counter`, applies the first batch to a mirror, encodes
  a dispatch of the button's token, calls dispatch and then flush
- **THEN** the flush's buffer SHALL be a batch that sets the counter's text

#### Scenario: A failed flush leaves the handle usable
- **WHEN** a flush through the C ABI fails for the fuel
- **THEN** the call SHALL return the `nx-ir-resource-limit` diagnostic, and a later dispatch and flush
  on the same handle SHALL succeed

#### Scenario: A C host opens a cell
- **WHEN** a C caller opens a cell for index `0` of a list node and flushes
- **THEN** the call SHALL return the cell's id, and the flush's buffer SHALL hold a `CELL` op with it

### Requirement: Session scripts and runtime goldens have one runtime-neutral form
A session script SHALL be a JSON file `specs/value-stream/runtime/<program>/<script>.json` that
names a conformance corpus program, the root entrypoint, its arguments, the root environment values,
the session options that differ from the defaults, and a list of steps. A step SHALL be one of
`setArguments`, `setEnvironment`, `dispatch`, `openCell`, `closeCell`, `flush` and `reset`. An
`openCell` step SHALL name its element by a number `k`, the `k`-th node in document order whose type
has the named template field, together with the template field, the items field and the index. A
`closeCell` step SHALL name a cell by the order in which the script opened it, from `0`. A `dispatch` step SHALL hold the
dispatches of one batch, each naming its handler by a number `k`, the `k`-th handler value from `0`
in the value a mirror holds when the step runs, the root first and then each open cell in ascending
id, in document order (pre-order, each node's fields
ascending, list items in order), and its action in the tagged value form of the value stream's
goldens. A script SHALL never hold a token, a node id, a cell id or a string id. Beside each script the corpus
SHALL record: the batches the session writes, end to end, in `<script>.nxcs`; and in
`<script>.expected.json`, for each step, the mirror's value after it, the open cells and their
values, the effects and stale reports of a dispatch, an opened cell's failure, a failure's diagnostic code and discarded inputs, and the meter report. Each component
lifecycle of the conformance corpus SHALL be converted once to a script: its initialization to the
root, and each batch to one `dispatch` step followed by `flush`, each `h<generation>-<n>` token
replaced by the number of the handler at that place. The format SHALL be documented in
`specs/value-stream/README.md`. A second runtime SHALL reproduce every `.nxcs` file byte for byte
and every recorded report count for count.

#### Scenario: A script names a handler without a token
- **WHEN** a script's step is `{ "dispatch": [{ "handler": 1, "action": { "record": "Button.Tapped", "fields": {} } }] }`
- **THEN** the runner SHALL dispatch the token of the second handler in the mirror's current value

#### Scenario: A golden pins the bytes
- **WHEN** the runtime goldens are rebuilt without a change to the engine
- **THEN** every file SHALL be byte-identical

#### Scenario: A corpus lifecycle becomes a script
- **WHEN** the `handlers` corpus program's lifecycle dispatches `h1-1` and then `h2-1`
- **THEN** its script SHALL hold two `dispatch` steps, each naming the handler by its number, each
  followed by `flush`


#### Scenario: A script opens a cell without a node id
- **WHEN** a script's step is `{ "openCell": { "element": 0, "template": "ItemTemplate", "items": "ItemsSource", "index": 2 } }`
- **THEN** the runner SHALL open a cell for the first `List` node in the mirror's value, and the
  expected file SHALL record the cell's value after the next `flush`
