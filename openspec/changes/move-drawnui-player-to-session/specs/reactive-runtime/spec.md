## ADDED Requirements

### Requirement: A host opens a cell for one item of an element's function-valued property
A session SHALL let a host open a *cell* with `open_cell(node, template, items, index, item,
index_param)`. `node` is the stream id of a live node of an element type. `template` is the name of
one of its fields whose declared type is a function type, and `items` is the name of one of its
fields that holds a list. `index` is a position in that list. `item` is the name of a parameter of
the template field's function type, and `index_param`, which is optional, is the name of another
parameter of it. The session SHALL call the function value the template field holds, with `item`
bound to the item at `index` of the items field and `index_param` bound to `index` as an `int`. The
fields SHALL be read as the last flush left them, and the function SHALL be called with the
parameters it declares, as a function binds to a function type. The call SHALL refuse with
`nx-session-cell`, and change nothing, when:

- the node is not live or is not an element;
- either field is missing or has the wrong kind;
- the template field holds no function, or the index is outside the list;
- `item` or `index_param` does not name a parameter of the function type, or both name the same one;
- the function type has a required parameter that is neither of them.

The call SHALL evaluate at once, as a handler between flushes reads the session: what a flush computes
as the last flush left it, and state and root values live. It SHALL have `max_fuel` units of its own,
and SHALL check the stack budget measured from the call, the component and instance depths, and
`max_live_nodes` counting what it adds, failing with `nx-ir-resource-limit` and changing nothing. It
SHALL return the cell's id and hold the result as the cell's content, which the next flush writes. The
id SHALL be the lowest that is not open, not waiting for its open to be written, and not closed since
the last batch the session wrote.

A cell SHALL be output of the session like any other: its content is produced by a tracked
computation, a component instance in it keeps state as at any other place, and a flush SHALL update
it when what it read changes. Its position SHALL have its element's environment, and markup in the
function SHALL see that environment with the overrides of the `provide` blocks of the function's own
body around it. Its component depth and template-instance depth SHALL continue from the element's.
A handler made in the function's body, outside any component, SHALL belong to no instance. What it
returns SHALL be a host effect with no component name. It SHALL run in the environment of the
element's position as the last flush left it. When it carries the environment flag, its computation
SHALL read the override cells of that position and of the `provide` blocks of the function around it.

`close_cell(cell)` SHALL close an open cell, and the next flush SHALL detach and free its content and
discard its state. Closing a cell the session does not hold SHALL change nothing. A cell opened and
closed between two flushes SHALL write nothing. Opening a key whose close is waiting SHALL open a new
cell with fresh state.

#### Scenario: A list's cell is built on request
- **WHEN** the root renders `<List TItem=Contact ItemsSource={contacts} ItemTemplate={ContactRow} />`
  with three contacts, and the host opens a cell for index `1` with `item` `Item` and `index_param`
  `Index`, and flushes
- **THEN** the flush's batch SHALL hold a `CELL` op for that list node whose content is
  `ContactRow`'s output for the second contact and index `1`
- **AND** no cell SHALL be built for index `0` or `2`

#### Scenario: A cell reads the environment where the list is placed
- **WHEN** the list is inside `provide env.colorMode=dark { … }` and its template reads
  `env.colorMode`
- **THEN** the cell's content SHALL be what the template gives for `dark`

#### Scenario: A template handler reads the list's environment
- **WHEN** that template binds `onTapped=<Log text={env.colorMode} />` outside any component, and the
  host dispatches its token
- **THEN** `dispatch` SHALL return the `Log` effect with `text` `"dark"` and no component name

#### Scenario: A component in a cell keeps its state
- **WHEN** a cell holds a `Counter` whose count a dispatch raised to `3`, and a flush follows an
  unrelated change
- **THEN** the cell's `Counter` SHALL still show `3`, and the flush SHALL write no op for it

#### Scenario: A template that fails to open fails alone
- **WHEN** the template divides by a field that is `0` for the item at index `2`, and the host opens
  that cell
- **THEN** `open_cell` SHALL return the division diagnostic, the session SHALL hold no cell for it,
  and the next flush SHALL write only what other inputs changed

#### Scenario: A template that takes only the item
- **WHEN** the template property holds `CompactRow`, which declares only `Item`
- **THEN** the cell SHALL be `CompactRow`'s output for the item

#### Scenario: An unknown parameter name is refused
- **WHEN** the host opens a cell with `item` `Row` and the template's type has no parameter `Row`
- **THEN** `open_cell` SHALL refuse with `nx-session-cell`

#### Scenario: A cell past the node cap is refused alone
- **WHEN** opening a cell would leave more live nodes than `max_live_nodes`
- **THEN** `open_cell` SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes`, and the next
  flush SHALL write only what other inputs changed

#### Scenario: A cell opened and closed before a flush writes nothing
- **WHEN** the host opens a cell and closes it, and then flushes
- **THEN** the batch SHALL hold no op for the cell

### Requirement: A cell is keyed by its item value's record type and follows its item
A cell's key SHALL be computed from its item value. When the item is a record whose type has a key
clause, its own or inherited, as the image's record declaration carries it (`nx-ir-format`), the key
SHALL be the type and the values of its key fields in written order. Otherwise the key SHALL be the
item's position. A type key and a position SHALL never be equal. Computing a key SHALL be one `key`
event, charged as a for block's row key is. Opening a cell whose element, template field, items field
and key match an open cell SHALL return the open cell and change nothing when its index is the same.
When the index differs, it SHALL refuse with `nx-ir-duplicate-key`, printed as for a for block.

When a flush finds the items field of an element with open cells changed, it SHALL compute every
item's key in item order, and an item whose key equals an earlier item's key SHALL fail the flush
with `nx-ir-duplicate-key`. It SHALL then match the element's open cells by key. A matched cell SHALL
be kept: its item and index SHALL be written to its cells, which notifies only the computations that
read a cell that changed, and a changed index SHALL be written as `CELL_INDEX`. A cell whose key is
gone SHALL be closed by that flush. When the template field holds another function value, each open
cell of it SHALL be built again, with the same id and without the state it had. When the element is
detached and freed, its open cells SHALL be closed in the same batch.

#### Scenario: An inserted item keeps the other cells
- **WHEN** `Contact` has `key email`, cells are open for Ada at index `0` and Kai at index `1`, and a
  flush inserts Mira at index `0`
- **THEN** the batch SHALL hold `CELL_INDEX` ops moving Ada to `1` and Kai to `2`, and no `CELL` op
- **AND** a component in Ada's cell SHALL keep its state

#### Scenario: A removed item closes its cell
- **WHEN** a cell is open for Kai and a flush removes Kai from the items
- **THEN** the batch SHALL close Kai's cell and free its content

#### Scenario: Without a key, cells follow position
- **WHEN** the item type has no key clause, a cell is open at index `1`, and an item is inserted at `0`
- **THEN** the cell SHALL stay at index `1`, and its content SHALL follow the item now at `1`

#### Scenario: Opening another item with the same key is refused
- **WHEN** items `5` and `9` are `Contact`s with the same `email`, a cell is open for index `5`, and
  the host opens index `9`
- **THEN** `open_cell` SHALL refuse with `nx-ir-duplicate-key`

#### Scenario: A new template rebuilds the open cells
- **WHEN** a handler switches `ItemTemplate` from `ContactRow` to `CompactRow` while two cells are
  open
- **THEN** the flush SHALL write a `CELL` op for each open cell, with its id unchanged

#### Scenario: A list that leaves closes its cells
- **WHEN** an `if` removes the list while three of its cells are open
- **THEN** the batch SHALL hold `CELL_CLOSE` for each of the three before the `FREE`s

### Requirement: A cell that fails in a flush is emptied and the flush goes on
A cell SHALL become *failed* when a computation inside it fails during a flush, with any diagnostic
except a guard that bounds the whole call (`maxFuel`, `maxLiveNodes`, `maxBatchCells`). Then
its content and the instances in it SHALL be dropped, a `CELL` SHALL write `empty` as its content, it
SHALL stay open, and the rest of the flush SHALL commit. The session SHALL keep the cell failures of
the last successful flush, each a cell id and its diagnostics, in the order the flush visited the
cells, for the host to read. A failed cell SHALL NOT be evaluated again until its item or its
template field changes, which builds it again, or the host closes it.

#### Scenario: An item edit that breaks one cell leaves the rest
- **WHEN** cells are open for three items, and a dispatch changes the second item so its template
  divides by `0`
- **THEN** the flush SHALL succeed with a batch that writes the second cell's content as `empty` and
  the other changes, and its cell failures SHALL list that cell with the division diagnostic
- **AND** the dispatch SHALL NOT be discarded

#### Scenario: A fixed item rebuilds its failed cell
- **WHEN** a later dispatch changes that item back to a value the template takes
- **THEN** the next flush SHALL write a `CELL` with the template's output for it

## MODIFIED Requirements

### Requirement: A session changes only through inputs, and writes one batch per flush
A session SHALL take five kinds of input: new root arguments (`set_arguments`), new root environment
values (`set_environment`), dispatch batches (`dispatch`), opened cells (`open_cell`) and closed
cells (`close_cell`). An input other than `open_cell` SHALL change only source cells and open cells:
argument cells, root environment values, component state and which cells are open. It SHALL run no
hole. `open_cell` SHALL evaluate its cell at once, as its requirement states. No input SHALL write an
op.
`flush` SHALL run the computations whose inputs changed and SHALL return one producer batch, or none
when no op, type, template, string or free is to be sent. A session SHALL write nothing between
flushes, and the batches of a session SHALL be a function of the program, the root, the options and
the sequence of inputs and flushes. Root arguments and root environment values SHALL be checked at the
boundary as the value-evaluation APIs check them, and a refused input SHALL change nothing. Every
input SHALL have the equality cutoff: an argument or a root environment value set to the value it
holds, as a host would see it written, and a root value cleared that was not set, SHALL change no
cell and take no revision.

`Session::reset` SHALL first bring the live tree up to date as `flush` does, writing no batch for
it, and SHALL then write a reset batch that builds that tree's output, with new node, type, template,
string and token ids from `0` and the epoch raised by one. Component instances and their state SHALL
be kept, except in cells: a reset SHALL close every open cell and discard its state, the reset batch
SHALL hold no cell op, and cell ids SHALL start again from `0`. A reset that fails SHALL leave the session as a failed flush does, and SHALL write nothing.

#### Scenario: Two dispatches and one flush give one batch
- **WHEN** a host sends two dispatch batches, each tapping a `Counter` whose handler is
  `<State.Update count={count + 1} />`, and then flushes once
- **THEN** `flush` SHALL return one batch that sets the counter's text to the value two taps give

#### Scenario: A flush with nothing to say writes no batch
- **WHEN** a dispatch patches only a state field that no computation read, and the host flushes
- **THEN** `flush` SHALL return no batch, and the next batch's sequence number SHALL be the one this
  flush would have used

#### Scenario: An input equal to what is held changes nothing
- **WHEN** a host calls `set_environment` with the root values the session holds, and
  `set_arguments` with the arguments it holds, and flushes
- **THEN** no computation SHALL be marked or checked, and `flush` SHALL return no batch

#### Scenario: A reset takes the inputs that were not flushed
- **WHEN** a host dispatches a tap that takes a `Counter` from `3` to `4` and calls `reset` with no
  flush between
- **THEN** a fresh mirror that applies the reset batch SHALL read the output with `count` equal to
  `4`, and the next `flush` SHALL return no batch

#### Scenario: A reset rebuilds from the session's own state
- **WHEN** a session whose `Counter` holds `count` equal to `3` is reset
- **THEN** the reset batch SHALL have the reset flag, sequence `0` and the next epoch
- **AND** a fresh mirror that applies it SHALL read the output with `count` equal to `3`

#### Scenario: A reset closes the cells
- **WHEN** a session with two open cells is reset
- **THEN** the reset batch SHALL hold no cell op, and the next cell opened SHALL get id `0`

### Requirement: A handler is made by a computation that reads exactly what the handler captures
An action handler SHALL be made by the computation that evaluates its node. The handler SHALL capture
the slots its node and the nodes beneath it read, as `component-action-handlers` defines, and the
computation's record SHALL hold a read of each of those slots that is a cell. A state field of the
handler's owner SHALL NOT be captured and SHALL NOT be a read: the handler reads it live when it runs.
A handler whose node carries the environment flag SHALL also capture the *written overrides* of its
position, outermost first: the override cells of every provide scope around the position whose scope
has the handler's owner, the overrides stamped on the fragments around it by computations of that
owner, and the overrides of the `envProvide` nodes being evaluated around the node in its own
computation. Its computation's record SHALL hold a read of each of those cells. It SHALL capture
neither the overrides around the place where another body put it, nor those around its owner's own
place, nor the host's root values. A handler whose node does not carry the flag SHALL capture no
override and read no override cell.

A handler made in a cell's function body outside any component SHALL have no owner, and its written
overrides SHALL be the override cells of its cell's position, outermost first, then those of the
function's own `provide` blocks around it, as "A host opens a cell for one item of an element's
function-valued property" states.

A handler made by a hole of a fragment that another instance placed SHALL belong to the scope that
made the fragment. Its written overrides SHALL be the fragment's around, then the `envProvide` nodes
inside the fragment that are around the handler, and SHALL hold neither the fragment's stamps nor
anything of the placing instance (`component-action-handlers`, "A handler made by deferred markup
captures the overrides where the markup was written"). Its owner SHALL be the owner of the scope
that made the fragment: a dispatch SHALL run it against that owner, and it SHALL read that owner's
state live. An instance holds its fragment's creating scope, so a session needs neither the recorded
builder node nor the formula tokens the instance tree used for this, and writes no token on a
formula.

When the computation runs again, the new handler SHALL be compared with the one it made before by the
equality `component-action-handlers` defines. An equal handler SHALL keep its identity and its token,
and no op SHALL be written. Any other SHALL replace it: in a field of an external component by a `SET`
of the handler with a new token, and in a component instance's emit table by the new handler with no
op. The old token SHALL be retired when the batch is written.

#### Scenario: A handler survives a change it does not capture
- **WHEN** a body binds `<Button onTapped=<State.Update taps={taps + 1} /> />`, `taps` is a state
  field, and a tap changes `taps`
- **THEN** the handler's computation SHALL NOT run, and the button SHALL keep its token

#### Scenario: A captured prop that changes makes a new handler
- **WHEN** a row binds `<Button onTapped=<State.Update selected={row.id} /> />` and the row's item
  cell gets a row with another `id`
- **THEN** the handler's computation SHALL run and the batch SHALL `SET` the button's `onTapped` to a
  handler with a new token
- **AND** a dispatch of the old token SHALL be reported as stale

#### Scenario: A flagged handler follows the provide scope around it
- **WHEN** `Page` keeps state `label` and renders
  `provide env.mode={label} { <Button onTapped=<State.Update last={env.mode} /> /> }`, and a dispatch
  changes `label`
- **THEN** the override's computation and the handler's computation SHALL run, and the handler SHALL
  get a new token
- **AND** a tap SHALL set `last` to the new `label`

#### Scenario: An unflagged handler ignores the provide scope around it
- **WHEN** the same body binds `<State.Update count={count + 1} />` inside that provide scope, and
  `label` changes
- **THEN** the handler's computation SHALL NOT run

#### Scenario: A tap in placed markup patches the builder
- **WHEN** `Page` renders
  `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>`,
  `Box` places its content under `provide env.mode="box"`, and the button is tapped twice with a
  flush between
- **THEN** `Page`'s `taps` SHALL be `2`, the `div` SHALL hold `class` `"box"`, and `Box`'s own state
  SHALL be unchanged

#### Scenario: A handler does not capture the place another body gave it
- **WHEN** `Page` renders `provide env.mode="page" { <Box><Button onTapped=<State.Update last={env.mode} /> /></Box> }`,
  `Box` renders its content inside `provide env.mode="box"`, and the button is tapped
- **THEN** `Page`'s `last` SHALL be `"page"`

### Requirement: A dispatch runs each handler against its owner and routes what it returns
`dispatch` SHALL take a dispatch batch (`value-stream`) whole or not at all, and SHALL run its
dispatches in order. A held token SHALL name one handler. The handler SHALL run against its owner, the
component instance whose scope made it, or against no instance for a handler made by the root
entrypoint or in a cell's function body outside any component: with its captured slots, its owner's state read live, in the environment of its owner's
place, or of its cell's position for an ownerless handler of a cell, with its captured overrides inside it as `component-action-handlers` defines. In that
environment, what a flush computes SHALL be as the last flush left it: every override cell, stamp,
prop cell and capture. What is a source SHALL be live: state and the host's root values. A formula, a
default and an entry-module provide a read reaches SHALL be computed at the read from those, using a
kept result only when it is valid, and keeping nothing. A
handler's run SHALL NOT be a tracked computation, and what it reads SHALL be recorded nowhere. Each
value it returns SHALL be handled in order before the next:

- an update record of its owner's state SHALL patch the owner's state cells, field by field, and a
  field patched to the value it holds SHALL NOT change its cell;
- an action its owner emits, when the owner's emit table holds a handler for it, SHALL run that
  handler to its end, against that handler's own owner, with the action;
- any other value SHALL be a host effect, returned with the name of the component that produced it,
  or with none for the root.

A token the session does not hold, whether it was retired or never sent, SHALL run nothing and SHALL
be reported as stale, and the rest of the batch SHALL still run. `dispatch` SHALL
return the effects in the order they were produced and the stale tokens. A dispatch that fails, in the
handler it named or in one an emit reached, SHALL leave every state cell as it was before the call
and SHALL report the runtime's diagnostic. Emits that nest more deeply than the call depth SHALL fail
with `nx-ir-resource-limit` naming `maxCallDepth`.

#### Scenario: Two increments in one batch move twice
- **WHEN** one dispatch batch names the token of `<State.Update count={count + 1} />` twice
- **THEN** `count` SHALL be `2` after the call, and one flush SHALL write the text once

#### Scenario: A handler between flushes reads the override the last flush computed
- **WHEN** `Page` keeps state `label`, equal to `"a"`, and renders
  `provide env.mode={label} { <Child /> }`, a first dispatch sets `label` to `"b"`, and a second
  dispatch, with no flush between, runs a handler of `Child` that returns
  `<State.Update seen={env.mode} />`
- **THEN** `seen` SHALL be `"a"`
- **AND** the same tap after a flush SHALL give `"b"`

#### Scenario: A handler between flushes reads a root value live
- **WHEN** a host calls `set_environment` with `locale` changed to `"fr-FR"` and, with no flush,
  dispatches a handler that returns `<State.Update seen={env.locale} />`
- **THEN** `seen` SHALL be `"fr-FR"`

#### Scenario: An unknown token is stale and the batch goes on
- **WHEN** a dispatch batch names a token the session never sent and then a held token
- **THEN** the first SHALL be reported as stale and the second SHALL run

#### Scenario: A child's emit patches the parent
- **WHEN** `Card` emits `Logged`, `Page` renders `<Card onLogged=<State.Update last={action.text} /> />`,
  and a handler in `Card` returns `<Card.Logged text="hi" />`
- **THEN** `Page`'s `last` SHALL be `"hi"` and the call SHALL return no effect

#### Scenario: An emit nobody bound is a host effect
- **WHEN** a handler returns an action its component emits and no parent bound a handler for it
- **THEN** `dispatch` SHALL return that action as an effect naming the component

#### Scenario: A chain that fails restores every state
- **WHEN** a child's handler patches the child and emits an action whose parent handler fails
- **THEN** `dispatch` SHALL fail with the parent handler's diagnostic
- **AND** the child's state SHALL be what it was before the call

#### Scenario: A root handler's results are effects
- **WHEN** the root function renders `<SearchBox onSearchSubmitted=<DoSearch search={action.searchString} /> />`
  and the host dispatches its token
- **THEN** `dispatch` SHALL return the `DoSearch` action as an effect with no component name

### Requirement: A flush runs each stale computation once, in tree order
`flush` SHALL first mark, from the cells and root values that changed since the last flush, the
computations whose records hold them, evaluating nothing. Marking SHALL follow edges: a kept result
whose record holds a changed source SHALL be marked possibly stale, and so SHALL every kept result
and computation whose record holds an edge to a marked kept result. It SHALL then visit the marked computations
in the pre-order of the live tree: an instance's computations in the order of the IR template's hole
list, an authored component's body directly after the computations of its tnode, a block's own
computation before its content, a provide scope's override computations in written order before its
body, and rows in their new order. The main tree SHALL be visited first, and then each open cell in
ascending cell id, each in that pre-order, with an element's cell matching run when the computation
that writes its items field has run. A marked computation SHALL first check its record by the rule on
kept derived results and SHALL run only when an input does not hold. A computation created during the
flush SHALL run when it is created. No computation SHALL run more than once in a flush, and no
computation SHALL run while a computation above it in the tree is marked. Every cell a computation can
write SHALL belong to content below it, so one pass SHALL be enough.

#### Scenario: A parent that drops a child runs first
- **WHEN** a body renders `if item? { <Detail name={item.name} /> }`, and a dispatch sets `item` to
  the empty value
- **THEN** the if block's computation SHALL run first and drop the `Detail` instance
- **AND** the `name` hole SHALL NOT run, so no member read of the empty value fails

#### Scenario: Unmarked subtrees are not visited
- **WHEN** one row of 1,000 changes its label
- **THEN** the flush SHALL run that row's hole and SHALL visit no computation of another row

### Requirement: A session's batches are valid, deterministic and in a fixed op order
Every batch a session writes SHALL be valid under `value-stream`, structurally and semantically, and
SHALL use stream templates derived from the IR templates by that capability's rule, with one stream
template id per IR template and namespace context, in order of first instantiation. The content of a
block position SHALL be a run of adjacent items in a list field, or the whole value of a value hole
or of the root. A session SHALL write the ops of a flush in this order:

- for each computation that ran, in the order the flush visited them: first the ops that create the
  nodes its new content needs, then the op or ops that place the content;
- creating a template instance SHALL write, after everything its hole values name has been created in
  stream-hole order, one `INSTANCE` whose base is the run the allocator gives when the op is written;
- data SHALL be encoded from the runtime's own value form by the value rules of `value-stream`: a
  record that holds a node is created with `CREATE`, after the nodes it holds, any other record is
  inline, and a fragment inside data is placed at its position in the data. Data SHALL be replaced
  whole and never changed in place, with every node of what was placed inside it created again, so a
  session SHALL write no `SET_NAMED` and no op on a field of a data node it created, and SHALL
  place no kept node inside new data;
- content in a list field SHALL change through `LIST_SPLICE`, `LIST_SET` and `LIST_MOVE` at positions
  that count the field's static items, child tnodes and other content before it: a leaf by one
  `LIST_SET` for each position whose item is replaced, in ascending position, and then one
  `LIST_SPLICE` at its end when its length changes; an if block by its one splice; a for block by
  its rule;
- a value hole SHALL be written whole with one `SET`, whenever an item of its content is added,
  removed, replaced or moved: its item, a list of its items, `empty`, or `absent` for a spread field
  no bag set. Nodes that stay SHALL be placed again by that op and SHALL NOT be created anew;
- the root SHALL be written whole with one `ROOT`, as a value hole is with `SET`: in the first
  batch, in a reset batch, and whenever an item of the root position's content is added, removed,
  replaced or moved;
- a cell SHALL be written whole with one `CELL`, as the root is with `ROOT`: when it opens, when it
  is built again, when it fails, and whenever an item of its content is added, removed, replaced or
  moved. The cells' ops SHALL follow the main tree's, cell by cell in ascending cell id;
- then one `CELL_INDEX` for each kept cell whose index changed, and then one `CELL_CLOSE` for each
  closed cell, each in ascending cell id;
- last, one `FREE` for each detached node that no op of the batch placed again and that no other
  freed node holds, in ascending node id.

The first batch SHALL be the batch `Session::start` returns, with sequence `0` in epoch `0` and no
reset flag. Types, templates, strings and tokens SHALL be numbered as `value-stream` defines for the
ops in this order.

#### Scenario: Selecting a row is nineteen cells
- **WHEN** the rows page's selection moves from the row whose `tr` is node `4` to the row whose `tr`
  is node `13`, `class` is the `tr`'s field `0`, the strings `""` and `"danger"` are ids `3` and `9`,
  and the batch is sequence `2` of epoch `0`
- **THEN** the batch SHALL be the cells `0x5343584E 2 0 0 0 2 19`, then `0xFFFFFFFF 0` (no new
  strings), `0` (no types), `0` (no templates), then the ops `2`, `0x00000004 4 0x00000035`,
  `0x00000004 13 0x00000095`, then `0` (no frees)

#### Scenario: A new row is created before it is placed
- **WHEN** the rows page appends one row whose id is `7` and whose label is string `12`, the `tr`
  stream template is id `0` with three holes, the `tbody` is node `2` with 10 rows in `content`,
  field `0`, and ids `33` to `35` are the lowest fresh ids
- **THEN** the batch's ops SHALL be `0x00000003 33 3 0x00000035 0x0000007D 0x000000C5`, the
  `INSTANCE`, followed by `0x00000006 2 10 0 1 0x00000217`, the `LIST_SPLICE` that places node `33`

#### Scenario: A branch switch is one splice
- **WHEN** an items hole is `if wide { <a /> <b /> } else { <c /> }` after one static item, and
  `wide` goes from `true` to `false`
- **THEN** the batch SHALL hold the op that creates the `c`, then one `LIST_SPLICE` at position `1`
  that removes two items and inserts one, then the `FREE`s of the `a` and the `b`

#### Scenario: A data item is replaced whole
- **WHEN** a leaf in an external component's `points` field yields inline `Point` records, and the
  second of three changes its `x`
- **THEN** the batch SHALL hold one `LIST_SET` of position `1` with the whole record

#### Scenario: A value hole that gains an item places its kept nodes again
- **WHEN** an element property `aside={for n in notes { <Note text={n} /> }}` holds two rendered
  notes and `notes` gains a third
- **THEN** the batch SHALL create the third note's nodes and write one `SET` of `aside` to a list of
  the three nodes, and SHALL free nothing

#### Scenario: A root of several items is written whole
- **WHEN** the root entrypoint yields two elements and then three
- **THEN** the batch SHALL hold one `ROOT` whose value is a list of the two kept nodes and the new
  one

#### Scenario: Two runs write the same bytes
- **WHEN** one script of inputs and flushes is run twice against the same program
- **THEN** both runs SHALL write identical batches

#### Scenario: Every batch applies to both mirrors
- **WHEN** the Rust and JavaScript mirrors apply a session's batches for a corpus script
- **THEN** both SHALL accept every batch and read back the rendered value after each

### Requirement: A session frees a string when no live value holds it
A session SHALL count, for each string it has sent, every occurrence of its id in a value a live node
holds or that is the root's or an open cell's content, in a field or a list item and at any depth of an inline record, an open record or a list: a
string value, a function value's module and its name, and an open record's entry name. Each
occurrence SHALL count once. A string a
sent type entry or template entry names SHALL be held for the session. When a batch is written, every
string whose count is `0` after the batch's ops SHALL be listed in the batch's freed section, as
ranges of adjacent ids in ascending order, and SHALL be forgotten: a later use of the same text SHALL
get a new id. A string whose count returns above `0` within the batch SHALL NOT be freed. A reset
SHALL start the counts over.

#### Scenario: A counter's old text is freed
- **WHEN** a label's text goes from `"Count: 1"`, string `20`, to `"Count: 2"`
- **THEN** the batch SHALL add `"Count: 2"` as a new string and SHALL list `(20, 1)` in its freed
  section

#### Scenario: A string that returns within the batch is kept
- **WHEN** a batch sets row `m`'s `class` from `"danger"` to `""` and row `n`'s from `""` to
  `"danger"`
- **THEN** neither string SHALL be freed

#### Scenario: A long session's string table stays bounded
- **WHEN** a counter is tapped 10,000 times, flushing after each tap
- **THEN** the mirror SHALL hold no more live strings after the last batch than after the first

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
cell that fails inside a successful flush SHALL NOT fail the flush, as "A cell that fails in a flush
is emptied and the flush goes on" states. A failed `start` SHALL return no session.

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
set environment, dispatch, open a cell, close a cell, flush, read the last flush's cell failures,
reset and free. Batches SHALL cross as
byte buffers the library owns until the caller releases them, with a null buffer for a flush that
writes no batch. Root arguments, root environment values and effects SHALL cross in the value formats
the library already uses. A cell's element SHALL be named by its node id and its fields and parameters
by name, an opened cell's id SHALL be returned, and cell failures SHALL cross as the library's
diagnostics, each with its cell id. A failure SHALL return the diagnostics the library already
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
has the named template field, together with the template field, the items field, the index and the
parameter names. A `closeCell` step SHALL name a cell by `k`, the `k`-th `openCell` step of the
script, from `0`, that opened a new cell; an `openCell` that returned an open cell or failed SHALL
not be counted, and closing a cell the session already closed SHALL change nothing. A `dispatch` step SHALL hold the
dispatches of one batch, each naming its handler by a number `k`, the `k`-th handler value from `0`
in the value a mirror holds when the step runs, the root first and then each open cell in ascending
id, in document order (pre-order, each node's fields
ascending, list items in order), and its action in the tagged value form of the value stream's
goldens. A script SHALL never hold a token, a node id, a cell id or a string id. Beside each script the corpus
SHALL record: the batches the session writes, end to end, in `<script>.nxcs`; and in
`<script>.expected.json`, for each step, the mirror's value after it, the open cells and their
values, the cell failures of a flush, the effects and stale reports of a dispatch, an opened cell's
failure, a failure's diagnostic code and discarded inputs, and the meter report. Each component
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
- **WHEN** a script's step is `{ "openCell": { "element": 0, "template": "ItemTemplate", "items": "ItemsSource", "index": 2, "item": "Item", "indexParam": "Index" } }`
- **THEN** the runner SHALL open a cell for the first `List` node in the mirror's value, and the
  expected file SHALL record the cell's value after the next `flush`
