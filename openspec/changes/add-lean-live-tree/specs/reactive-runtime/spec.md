## ADDED Requirements

### Requirement: A stateless component is expanded where it is placed
Placing a fragment of a stateless component SHALL be an *expanded placement*, in both IR runtimes,
where "An authored component is an instance with prop and state cells" defines stateless. It SHALL create no component
instance, no scope, no prop cell and no reader list of its own. Its body SHALL be a block position
in the scope and environment of the template instance or block that placed it, under the nearest
holder, and its content SHALL be placed where the fragment was placed, as a component instance's
body content is.

Each prop SHALL be given to the body in one of three ways:

- an *alias*, when the compiler marked the prop hole an alias (`ir-templates`): a read of the prop
  SHALL read the cell the hole's node reads, and the prop SHALL be no computation;
- a *static entry*, read as `ir-templates` says, once;
- otherwise a *prop entry*: a tracked computation on the placing instance that evaluates the hole's
  node in the creator's scope, normalizes the value at the prop's declared type and keeps it with the
  equality cutoff of "Every hole is a tracked computation with an equality cutoff". The body's reads
  of the prop SHALL read the entry, so an entry whose new value is the same as its last SHALL mark
  nothing.

A default hole of the component SHALL be an entry of the same kind, in the declaration's frame, after
the fields before it, and the content prop SHALL be the template's content entries in order, as for
a component instance. A handler property SHALL be a *handler entry*, the placement's emit table. An
expanded placement SHALL be kept, with its entries, as long as its fragment stays matched at its
place, by the rule that keeps a component instance, and SHALL be dropped with its content
otherwise. An authored component that a descriptor in data names SHALL be expanded by the same rule
when its component is stateless. A fragment that carries `$env` entries SHALL be placed as a
component instance, stateless or not.

The values a host receives, the diagnostics, the handlers it is sent and what each dispatch does
SHALL be what a component instance of the same component would give.

#### Scenario: A stateless row keeps no instance
- **WHEN** a page renders `for row in rows key row.id { <RowView row={row} selected={row.id == selected} /> }`
  with `component <RowView row:RowData selected:boolean /> = <tr class={if selected { "danger" } else { "" }}>…</tr>`
  and 1,000 rows
- **THEN** the session SHALL hold no component instance for any row
- **AND** `row` SHALL be an alias of the row's item cell and `selected` one prop entry per row
- **AND** a selection change SHALL run the 1,000 `selected` entries and the `class` entries of the two
  rows whose `selected` changed, and write two `SET` ops

#### Scenario: A stateful component below a stateless one keeps its state
- **WHEN** a stateless `Card` places a `Counter` whose `count` is `4`, and the `Card`'s `title` prop
  changes
- **THEN** the `Counter` SHALL keep `count` equal to `4`

#### Scenario: An emit of a stateless component reaches the handler its placement bound
- **WHEN** a stateless `RowView` binds `onTapped=<RowView.Picked id={row.id} />` on a command, its
  placement binds `onPicked=<State.Update selected={action.id} />`, and the host dispatches the
  command's token
- **THEN** the page's `selected` SHALL be the row's id
- **AND** the metered report SHALL hold one handler run at the `RowView` component site and one at
  the page's

#### Scenario: An expanded placement is dropped with its place
- **WHEN** an expanded `Badge` is placed in `if shown { <Badge label={label} /> }` and `shown` becomes
  `false`
- **THEN** the `Badge`'s entries and its content SHALL be dropped and its handler tokens retired

### Requirement: A hole is an entry on its instance, and a block only where content changes shape
A template instance SHALL hold the computations of its holes as *entries* in arrays on the instance,
in the order of the IR template's hole list: value entries, prop entries, default and spread
computations, and handler entries. An entry SHALL hold its computation's record and its last value,
and SHALL NOT be a slot of the live tree. A *value entry* SHALL evaluate a hole the compiler marked
scalar as ordinary evaluation evaluates its node, an `if`, `ifIs` or `for` inside it included, and
SHALL write one op when its value changes. A block slot SHALL exist only for a block position as
"`if`, `for`, `provide` and sequences at a block position are blocks" defines: a branch with content
that is not scalar, a for block, a provide scope, a sequence and a leaf of items.

An entry whose reads are all static, an *exact entry*, SHALL be marked from the cells it names
through a dirty set kept per holder, and SHALL hold no list of the cells it read. The flush SHALL
visit marked entries in the order "A flush runs each stale computation once, in tree order" gives,
however they were marked, so the order of ops in a batch and the event at which fuel runs out SHALL
be the same in both runtimes. An entry that reads the environment, a kept result or a cell it does
not name statically SHALL keep its record as a computation does today.

#### Scenario: A row's holes are entries
- **WHEN** the jfb rows app builds 1,000 rows of `<tr class={…}>…{row.id}…{row.label}…</tr>`
- **THEN** each `tr` instance SHALL hold three value entries, and the live tree SHALL hold no block
  slot for the `class`, the id or the label
- **AND** an exact entry of a row SHALL hold no list of cells it read

#### Scenario: A content `if` with elements stays a block
- **WHEN** a hole's node is `if open { <Panel /> } else { <Empty /> }`
- **THEN** the compiler SHALL NOT mark it scalar, and it SHALL be an if block whose kept branch keeps
  its `Panel` instance

#### Scenario: Marking order does not change the batch
- **WHEN** the session corpus is run with marking through per-holder dirty sets
- **THEN** every batch, failure and fuel count SHALL be the one the corpus golden holds, in both
  runtimes

### Requirement: Expansion and entries change no batch and are charged by one new rule
For a well-formed image, expanded placements and entries SHALL NOT change any batch a session or
`render_once` writes, its values, its diagnostics, its handler tokens or its stale reports, against
the same session in which every authored component is an instance and every hole a block. They
SHALL change only fuel and meter counts, and only as follows: a prop read as an alias and a template
instance a block position holds directly are no event; a value entry is one hole run where an if
block and its branch's leaf were one each; and a `component` event is charged for each placement,
expanded or not. The goldens of the session corpus and the render-once records SHALL be written again
in the change that brings this, from the Rust runtime, and the TypeScript runtime SHALL match them.
An image whose holes carry no scalar or alias mark SHALL run with blocks and prop entries, and SHALL
give the same batches.

#### Scenario: The corpus writes the same batches
- **WHEN** every session script of the corpus is run before and after this change
- **THEN** every batch SHALL be byte-identical, and the scripts whose fuel or meter counts changed
  SHALL be those whose programs hold a stateless component, a scalar hole or a template held directly

#### Scenario: A fuel limit still stops both runtimes at one event
- **WHEN** a corpus script that fails under `maxFuel` is run in both runtimes after the goldens are
  written again
- **THEN** both SHALL fail at the same event with the same diagnostic

## MODIFIED Requirements

### Requirement: The live tree is an arena of template instances, scopes and cells
A session SHALL hold its output as a live tree in an arena, addressed by index and never by pointer.
The tree SHALL be made of:

- *holders*: the root, each stateful component instance, each row of a `for` block and each realized
  item. Only a holder SHALL have cells that a host's input, a dispatch or a loop writes; every other
  slot SHALL be a template instance under a holder, or a block where content changes shape;
- *template instances*: one instantiation of an IR template (`ir-templates`), with a scope, an
  environment and the *entries* its holes stand for, held in arrays on the instance as "A hole is an
  entry on its instance, and a block only where content changes shape" defines;
- *scopes*: the slots a template's nodes read, each slot a *cell*. A stateful component instance's
  scope SHALL hold its props and state fields. An expanded placement of a stateless component
  (defined below) SHALL hold no scope of its own: its props SHALL be read through the entries and
  aliases its placement gives them. A row of a `for` block SHALL hold the item and the index. A
  fragment's scope SHALL hold the slots it captured. A slot a scope does not bind SHALL be read from
  the scope it was created in;
- *cells*: a value with the revision at which it last changed. A write of a value that is the same as
  the one held, as a host would see it written (the equality cutoff of `reactivity`), SHALL NOT change
  the cell;
- *blocks*, *component instances* and *provide scopes*, as the requirements below define. A block
  SHALL be a slot of the tree only where content changes shape.

Each scope SHALL have an *owner*: the stateful component instance or the expanded placement whose
body, or a function it called, created it, or the root. An expanded placement is an owner for
dispatch alone: it names the component that made a handler and the handlers its placement bound, and
it holds no slot. A fragment SHALL never outlive the scope it was made in: a fragment reaches
only content below its maker, since every value that leaves through a state patch, an emitted action
or a host effect is forced first.

#### Scenario: A slot is read through the creating scope
- **WHEN** `Page` has a prop `title` and renders `for row in rows { <li>{row.name}: {title}</li> }`
- **THEN** each row's `li` instance SHALL read `row` from the row's scope and `title` from `Page`'s
- **AND** a new `title` SHALL run only the holes that read `title`

#### Scenario: A keyed row is two slots
- **WHEN** the jfb rows app renders `for row in table.rows key row.id { <tr class={…}>…{row.id}…{row.label}…</tr> }`
  with 1,000 rows
- **THEN** each row SHALL be held as its row and one `tr` template instance with three entries, and
  no block slot
- **AND** the same app with the row written as `<RowView row={row} selected={row.id == selected} />`,
  a stateless component, SHALL hold the same two slots per row, with one more entry for `selected`

### Requirement: Every hole is a tracked computation with an equality cutoff
Each hole of a template instance, other than a prop hole its placement reads as an alias, SHALL be a
tracked computation (`reactivity`) that evaluates the
hole's node in the instance's scope and environment with the existing evaluator. It SHALL record the
cells, environment values and kept derived results it read, at run time, and SHALL run again only when
one of them changed. A hole's value SHALL be normalized at its field's declared type as the
construction's normalization would, before it is compared or sent. A hole whose new value is the same
as its last, as a host would see it written, with fragments compared as the same fragment, SHALL
write no op and SHALL notify nothing. A hole whose run read no source SHALL never run again.

The IR holes of one instance SHALL map to computations as follows:

- a value hole or an items hole SHALL be one computation: a *value entry* when the compiler marked
  it scalar (`ir-templates`), at a block position when its tnode is a stream tnode and it is not
  scalar, a plain computation that writes a prop cell when its tnode is a stateful authored
  component, and a *prop entry* or an alias when its tnode is a stateless authored component;
- a spread hole SHALL be one computation that evaluates its bags and gives each field in its field
  list a value or `absent`;
- a default hole SHALL be one computation in the declaration's frame, after the fields before it. A
  conditional default SHALL run only while no spread sets its field;
- the IR holes of an inline-record tnode inside a stream template, and of a record or union case the
  schema does not hold, SHALL NOT be computations of their own: one computation SHALL evaluate the
  record's construction node as ordinary evaluation does and give the stream hole the whole record;
- a field with several sources SHALL keep one computation for each IR hole, and the stream hole's
  value SHALL be the spread's when a bag set the field, and otherwise the conditional default's or
  the static entry;
- a static entry SHALL be no computation. A static entry of an authored component's prop SHALL be read
  as `ir-templates` says and written to the prop cell once;
- a handler property hole SHALL be a computation that makes a handler, as the requirement on handlers
  defines.

#### Scenario: Selecting a row runs the holes that read the selection
- **WHEN** the `rows` corpus program, whose page renders
  `for row in rows { <RowView row={row} selected={row.id == selected} /> }` with `RowView` an authored
  component, holds 1,000 rows, and a dispatch changes `selected` from row `m`'s id to row `n`'s
- **THEN** the flush SHALL run the 1,000 `selected` prop entries and the `class` value entry of rows
  `m` and `n`, and no other computation
- **AND** the batch SHALL hold exactly two `SET` ops

#### Scenario: An equal value stops the change
- **WHEN** a hole `class={if count > 0 { "on" } else { "off" }}` runs again because `count` went from
  `1` to `5`
- **THEN** it SHALL write no op and SHALL NOT mark anything that read its value
- **AND** it SHALL be one value entry, since its field is a string, with no if block below it

#### Scenario: An inline record with two holes is one computation
- **WHEN** an external component is written `<Chart range=<Range start={lo} end={hi} /> />`, and
  `lo` changes
- **THEN** one computation SHALL run, evaluate the whole `Range` and write one `SET` of `range`

#### Scenario: A constant hole runs once
- **WHEN** a template holds the hole `width={2 * 8}`
- **THEN** the hole SHALL run when the instance is built and at no later flush

### Requirement: `if`, `for`, `provide` and sequences at a block position are blocks
A *block position* SHALL be: the node of a value or items hole on a stream tnode that the compiler
did not mark scalar; the body of an authored component, stateful or expanded, or of the root
entrypoint; a branch of an `if` or `ifIs` at a block position; the
body of a `for` or `forRange` at a block position; the body of an `envProvide` at a block position;
and each element of an `array` node at a block position. At a block position:

- an `if` or `ifIs` node SHALL be an *if block*: its condition or scrutinee is one computation, and
  the branch it selects is a block position. When the computation runs again and selects the same
  branch (the same truth value, or the same arm), the branch's content SHALL be kept untouched. When
  it selects another, the old branch's content SHALL be dropped and the new branch built, and in a
  list the change SHALL be one `LIST_SPLICE` at the block's first position that removes every old
  item and inserts every new one, or no op when both are none;
- a `for` or `forRange` node SHALL be a *for block*, as the next requirement defines;
- an `envProvide` node SHALL be a *provide scope*, as the requirement on environments defines;
- an `array` node SHALL be a sequence whose elements' contents follow one another in order;
- a construction node that the templates section gives a template, alone at the position and not
  under a branch, SHALL hold its template instance directly as the position's content, with no leaf
  of its own: the instance SHALL be built when the position is built and dropped when it is dropped,
  and its own entries SHALL rerun as their inputs change. A row body that is one `tr` is such a node;
- any other node SHALL be a *leaf*: one computation whose value is a sequence of items, each a
  fragment or data.

When a leaf runs again, its new items SHALL be matched with its old ones by position. An old and a new
item at one position that are fragments of the same template of the same module in the same creating
scope SHALL keep the instance: each capture and each stamped override that differs SHALL be written to
its cell, and nothing else SHALL happen. Two data items that are *equal as data* SHALL be kept with
no op, together with every instance placed inside them. Any other pair SHALL drop the old item's
content and build the new one whole. A `for`, `if` or `provide` that is not at a block position SHALL
be evaluated inside its leaf as ordinary evaluation evaluates it, with its fragments matched by
position.

Two data values SHALL be equal as data when they are the same as a host would see them written, where
a fragment inside one is compared with what the other holds at the same place as *the same fragment*,
a fragment is never equal to data, and an authored component's descriptor is compared by value like
any other data. Data is replaced, never changed field by field, and what is placed inside it goes
with it: replacing a data item SHALL drop every instance and component instance placed inside it,
with their state and handler tokens, and SHALL build the ones the new item holds from their initial
state. So a component inside a record keeps its state only while the whole record stays equal as
data.

Dropping content SHALL drop its instances, component instances and their state, computations and
records, SHALL retire the tokens of its handlers, and SHALL free its nodes.

#### Scenario: A branch that stays selected is kept
- **WHEN** an items hole is `if items? { <List items={items} /> } else { <Empty /> }`, and `items`
  goes from two items to three
- **THEN** the if block's computation SHALL run and select the same branch
- **AND** the `List` instance SHALL be kept, with its state, and only the holes that read `items`
  SHALL run

#### Scenario: A branch that changes drops its state
- **WHEN** a `Page` renders `if shown { <Counter /> }`, the counter's `count` is `5`, `shown` becomes
  `false` and is flushed, and then becomes `true` and is flushed
- **THEN** the first flush SHALL splice the counter's output out and free its nodes
- **AND** the second SHALL build a `Counter` whose `count` is its initial value

#### Scenario: A record that changes drops the component it holds
- **WHEN** `let tab(title: string, body: Element) = <Tab title={title} body={body} />`, where `Tab` is
  a record type, so that the `Tab` template has no node child, its derivation is inline and its value
  is data; an external component's property is the hole `tab={tab(title, <Counter />)}`; the
  counter's `count` is `5`; and `title` changes
- **THEN** the two records SHALL NOT be equal as data, and the batch SHALL create a new counter's
  output and a new record, write one `SET` of `tab`, and free the old record and the old counter's
  nodes
- **AND** the new counter's `count` SHALL be its initial value

#### Scenario: A record that is equal as data keeps the component it holds
- **WHEN** with the same `tab` function the hole is `tab={tab(size(n), <Counter />)}`, where
  `let size(n: int) = if n < 10 { "few" } else { "many" }`, the counter's `count` is `5`, and `n`
  goes from `1` to `2`
- **THEN** the hole SHALL run, the two records SHALL be equal as data, with their `body` fragments
  the same fragment, and the flush SHALL write no op
- **AND** the counter's `count` SHALL stay `5`

#### Scenario: A record written with its element inline is a template node, not data
- **WHEN** an external component's property is written `tab=<Tab title={title} body=<Counter /> />`,
  so that `Tab` is a child tnode of that template, with `title` a value hole and the `Counter` an
  authored hole, the counter's `count` is `5`, and `title` changes
- **THEN** the `title` hole SHALL run and write one `SET` of the `Tab` node's `title`
- **AND** the counter's `count` SHALL stay `5`

#### Scenario: A call that returns the same template keeps the instance
- **WHEN** in another program, `rows-function`, a `for` body is the leaf
  `RowView(row, row.id == selected)`, where
  `let RowView(row: RowData, selected: boolean) = <tr class={if selected { "danger" } else { "" }}>…</tr>`,
  and `selected` changes
- **THEN** each row's leaf SHALL run again and give a fragment of the `tr` template, since a call is
  not a construction node and the leaf is kept
- **AND** every `tr` instance SHALL be kept, and only the two whose `selected` capture changed SHALL
  run their `class` hole, so a selection is 1,000 leaf runs and 2 hole runs

### Requirement: An authored component is an instance with prop and state cells
An authored component SHALL be *stateless* when its declaration declares no state, and *stateful*
otherwise. Placing a fragment of a
stateless component SHALL be an *expanded placement*, as "A stateless component is expanded where it
is placed" defines, and SHALL create no component instance. Placing a fragment whose root is a
stateful authored component SHALL create a *component instance*: a scope
whose prop cells are written by the prop computations of the template that holds it, in the creator's
scope, and by its own default holes; state cells initialized by the state defaults, evaluated once in
the instance's scope and environment when it is created and forced at every depth, with nothing they
read recorded; and a body, which is a block
position in the instance's scope and environment. The body's content SHALL be placed where the
fragment was placed, and a body that yields several items or none in a single-valued field SHALL be
written as a list or as `empty`. The content prop SHALL hold the template's content entries in order:
static items, fragments of the content subtrees, and the items of its items holes. A handler property
SHALL NOT be a prop: the instance SHALL hold it in a table by emit. A session SHALL send no component
state and no authored component node.

A component instance SHALL live as long as its fragment stays matched at its place, by position or by
row key, and SHALL keep its state across any change that keeps it. A fragment of another component at
that place SHALL start from the initial state. A component instance or expanded placement nested more deeply than the
component depth of the options, counting itself and every component instance and expanded placement
above it, SHALL fail with `nx-ir-resource-limit` naming `maxComponentDepth`.

#### Scenario: A prop the body does not read runs nothing
- **WHEN** `Badge`, which keeps a state field `open`, has a body that reads `label` and not
  `tooltip`, and its parent's `tooltip` hole gives a new value
- **THEN** the `tooltip` prop cell SHALL change and no computation of `Badge` SHALL run
- **AND** a handler of `Badge` that captures `tooltip` SHALL be made again, because its computation
  read the cell

#### Scenario: State stays with a kept instance
- **WHEN** a `Card` whose `count` is `2` is under a parent whose hole gives it a new `title`
- **THEN** the `Card`'s holes that read `title` SHALL run with `count` still `2`

#### Scenario: A state default is read once
- **WHEN** `component <Counter initial:int = 0 /> = { state { count:int = initial } … }` is built with
  `initial` equal to `3`, and the parent later gives `initial` equal to `9`
- **THEN** `count` SHALL stay `3`

#### Scenario: A component that renders itself ends at the component depth
- **WHEN** a component renders itself without end under the default options
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxComponentDepth` with
  the value `100`

#### Scenario: A stateless component that renders itself ends at the component depth too
- **WHEN** `component <Tree n:int /> = <div><Tree n={n + 1} /></div>`, which keeps no state, is the
  root's body under the default options
- **THEN** the build SHALL fail with `nx-ir-resource-limit` naming `maxComponentDepth`,
  `maxInstanceDepth`, `maxFuel` or `maxStackBytes`, whichever the options reach first, as it does
  when `Tree` keeps state

### Requirement: A dispatch runs each handler against its owner and routes what it returns
`dispatch` SHALL take a dispatch batch (`value-stream`) whole or not at all, and SHALL run its
dispatches in order. A held token SHALL name one handler. The handler SHALL run against its owner,
the component instance or expanded placement whose scope made it, or against no instance for a handler made by the root
entrypoint or in a realized item's function body outside any component: with its captured slots, its
owner's state read live, in the environment of its owner's place, or of its realized item's position
for an ownerless handler of a realized item, with its captured overrides inside it as
`component-action-handlers` defines. In that environment, what a flush computes SHALL be as the last
flush left it: every override cell, stamp, prop cell and capture. What is a source SHALL be live:
state and the host's root values. A formula, a default and an entry-module provide a read reaches
SHALL be computed at the read from those, using a kept result only when it is valid, and keeping
nothing. A handler's run SHALL NOT be a tracked computation, and what it reads SHALL be recorded
nowhere. Each value it returns SHALL be handled in order before the next:

- an update record of its owner's state SHALL patch the owner's state cells, field by field, and a
  field patched to the value it holds SHALL NOT change its cell. An expanded placement has no state:
  its component declares no state for an update record to name;
- an action its owner emits, when the owner's emit table holds a handler for it, SHALL run that
  handler to its end, against that handler's own owner, with the action. An expanded placement's emit
  table SHALL be the handlers its placement bound, read as the placement's handler entries last gave
  them;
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
- **WHEN** `Card` emits `Logged`, `Page` renders `<Card onLogged=<State.Update last={action.text} />
  />`, and a handler in `Card` returns `<Card.Logged text="hi" />`
- **THEN** `Page`'s `last` SHALL be `"hi"` and the call SHALL return no effect

#### Scenario: An emit nobody bound is a host effect
- **WHEN** a handler returns an action its component emits and no parent bound a handler for it
- **THEN** `dispatch` SHALL return that action as an effect naming the component

#### Scenario: A chain that fails restores every state
- **WHEN** a child's handler patches the child and emits an action whose parent handler fails
- **THEN** `dispatch` SHALL fail with the parent handler's diagnostic
- **AND** the child's state SHALL be what it was before the call

#### Scenario: A root handler's results are effects
- **WHEN** the root function renders `<SearchBox onSearchSubmitted=<DoSearch
  search={action.searchString} /> />` and the host dispatches its token
- **THEN** `dispatch` SHALL return the `DoSearch` action as an effect with no component name

### Requirement: Guards are always on
Every call of the engine that evaluates SHALL run under guards, in every build:

- *fuel*: `max_fuel` units for one call of `start`, `render_once`, `dispatch`, `realize_item`,
  `flush` or `reset`, 10,000,000 by default. Each event of the Meter SHALL cost one unit, and a
  `key` event the units its match costs, charged before the work it stands for. A charge that would
  take the count above the fuel SHALL fail the call with `nx-ir-resource-limit` naming `maxFuel`;
- *depth*: the call depth and the expression-nesting limit of the options, as the value-evaluation
  APIs apply them, to each computation's run; the stack budget, measured from where the call of the
  session began and not from each computation's run, so that building instances inside instances is
  bounded by one budget; the component depth; and `max_instance_depth`, 500 by default, for the
  nesting of template instances in the live tree, named `maxInstanceDepth`. A host SHALL be able
  to set the stack budget between calls (`Session::set_stack_budget(bytes)`), since it may call
  from different depths of its own stack, and the new budget SHALL apply to every call after it.
  Setting it is not an input: it SHALL change no output and no revision, and a failed call SHALL
  NOT put the earlier budget back. A realized item whose content meets `maxStackBytes` in a flush
  SHALL fail alone, like any item failure, and raising the budget later SHALL NOT build it again:
  a host that wants it back releases it and realizes it again;
- *output*: `max_live_nodes`, 1,000,000 by default, for the nodes live in the stream, named
  `maxLiveNodes`; and `max_live_items`, 4,000,000 by default, named `maxLiveItems`, which counts one
  for each row a for block holds, one for each item a leaf holds (a leaf of one value holds one, a
  leaf of a list holds its items, an empty leaf none), realized items' content included; a value
  hole that places several items holds them in its leaf and SHALL count them once, as that leaf's
  items. A block's own slot, a template instance and a component instance are not counted by it. A
  value entry SHALL count as the leaf it stands for would: one for each item its value holds, so the
  counts and where a call meets the limit are as they were before entries.
  Each count SHALL rise as the engine creates what it counts and fall as it drops it, and SHALL be
  checked every time it rises, during a build, a flush, a reset or a realization, so that a call
  fails while creating the node, instance or value that takes a count above its limit, and never
  holds more than the limit allows plus the nodes of that instance or the items of that value. The
  defaults bound a runaway program, not a host's memory; a host with a small heap SHALL be able to
  lower both. `max_batch_cells`, 16,777,216 by default, named `maxBatchCells`, SHALL bound the cells
  of one batch that a session hands to a host. Evaluate once, which hands no batch to a host, and a
  session whose sink writes no batch SHALL NOT be bound by it;
- *input*: the input limit of the options, for root arguments, root environment values and dispatch
  values.

Fuel SHALL be a function of the images, the inputs and what the session holds, so two runtimes stop at
the same event. The order in which the engine drops and builds content SHALL be the same in every
runtime, so the output counts also stop two runtimes at the same event. A session SHALL NOT take an
operation budget, and the operation counts of `nx-ir-format` SHALL keep applying to the
value-evaluation APIs only. Exceeding a guard SHALL fail the call as any other failure does: the
action is discarded, and the host's tree stays at the last batch, which is the fallback a host
shows.

#### Scenario: A loop that does not end stops at the output limit
- **WHEN** a handler sets `n` to `100000000` and a body renders `for i in 0..n { <i /> }` under a
  range length the host raised
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveNodes` with the
  value `1000000`, before the fuel runs out
- **AND** the host's tree SHALL be what it was, and `n` SHALL hold its earlier value

#### Scenario: A loop that makes no node stops at the item limit
- **WHEN** a handler sets `n` to `100000000` and a body renders `for i in 0..n { i }` under a range
  length the host raised
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveItems` with the
  value `4000000`, before the fuel runs out
- **AND** it SHALL fail creating the row of iteration 2,000,001, since each iteration holds a row
  and a leaf of one item

#### Scenario: A function that renders itself through fragments ends at the instance depth
- **WHEN** `let Tree(n: int) = <div>{ Tree(n + 1) }</div>` is the root
- **THEN** `start` SHALL fail with `nx-ir-resource-limit` naming `maxInstanceDepth`, `maxFuel` or
  `maxStackBytes`, whichever the options reach first, and SHALL NOT exhaust the native stack
- **AND** on a WebAssembly target whose stack is smaller than the default budget, with the budget
  set to what is free, it SHALL fail naming `maxStackBytes`

#### Scenario: A host with less stack free lowers the budget for one call
- **WHEN** a host sets the stack budget to less than a realization needs and calls `realize_item`
- **THEN** the call SHALL fail with `nx-ir-resource-limit` naming `maxStackBytes` and change nothing
- **AND** after the host sets a budget that is enough, the same call SHALL realize the item

#### Scenario: An output cap stops a flush as it grows
- **WHEN** a flush would create more live nodes than `max_live_nodes` allows
- **THEN** it SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes` at the node that passes
  the limit, build nothing after it, and write no batch

#### Scenario: A flush that replaces content counts its peak
- **WHEN** a flush replaces every row of a for block, building the new rows before it drops the
  old, under a `max_live_nodes` one below the call's peak
- **THEN** it SHALL fail naming `maxLiveNodes`
- **AND** under a `max_live_nodes` equal to the peak, the same flush SHALL succeed

#### Scenario: Evaluate once is not bound by the batch size
- **WHEN** `render_once` renders a root whose first batch would hold more cells than
  `max_batch_cells`, within every other limit
- **THEN** it SHALL return the rendered value
- **AND** `start` for the same root SHALL fail naming `maxBatchCells`

### Requirement: The engine is specialized at build time over one Meter
The engine SHALL report every costed event to a `Meter`, a Rust trait with no dynamic dispatch, and
SHALL be compiled against exactly one implementation chosen at build time: the *guard meter* by
default, and the *site meter* under the crate feature `metered`. The trait SHALL have one hook for
each event below, each given the event's source site, and the engine SHALL have one call site for each
hook, so both builds run the same engine code. The events SHALL be:

| Event | When | Site |
| --- | --- | --- |
| instantiation | a template instance is built | the template |
| hole run | an entry's, block's, leaf's or override's computation runs, or an `envContent` node is evaluated | the hole, or the node |
| derived run | a top-level value, default or entry-module provide is evaluated | the declaration |
| component | a component instance is created, or a stateless component is placed | the component |
| call | a `call` or `namedCall` node calls a function | the function |
| iteration | a `for` or `forRange` body runs once, in a block or not | the for block's own site; else the function whose body holds the loop; else the site of the computation that runs it |
| key | a for block matches one item's key to a row | the for block's own site |
| handler run | a dispatch runs a handler | the component, or the root function |

A site SHALL be a module identity, a kind (`template`, `hole`, `node`, `component`, `function` or
`value`) and an index or name inside the module: the template's index in the templates section, the
template's index and the hole's index in its hole list, the node's index in the module's node table,
or the declaration's name. A computation that an IR hole stands for SHALL use the `hole` site: a prop,
spread, default or handler hole, a value entry or prop entry, and the block or leaf that is the node
of a value or items hole. A prop that its placement reads as an alias, and a template instance a
block position holds directly, SHALL be no event beyond the instantiation.
Every other computation SHALL use the `node` site of its node: a block or leaf nested in a branch, a
row body or a sequence, the body of a component or of the root entrypoint, an inline record built
whole, and an override, by its value's node. A check of a record that does
not run its computation SHALL be no event.

Evaluating an `envContent` node outside a forced fragment SHALL be one hole run at the `node` site of
that node. It is the capture that `nx-ir-format` charges one operation for ("Deferred markup has a
defined cost"); it is not a computation, and it is charged beside the hole run of a hole whose
expression the node is. A fragment's instantiation and its holes SHALL be charged when it is placed,
at their own sites, once for each place, and never where the fragment is made. Placing a markup
formula that data holds SHALL be no event beyond those. Every node of a forced fragment SHALL be no
event, an `envContent` node among them.

#### Scenario: A component body that is an `if` has a node site
- **WHEN** `component <Gate open:boolean /> = { if open { <Panel /> } }` is metered while `open`
  changes
- **THEN** the report SHALL hold one hole run at the `node` site of the `if` node in `Gate`'s module

#### Scenario: Deferred markup is charged where it is made and where it is placed
- **WHEN** `let provided() = { provide env.mode="dark" { <p>{env.mode}</p> } }` is the root, so the
  `p` is an `envContent` node's body
- **THEN** the build SHALL spend 5 fuel: the root's body, the override's value, the `envContent`
  node, the `p`'s instantiation and its hole

#### Scenario: The default build pays for no attribution
- **WHEN** the crate is built without `metered`
- **THEN** the engine SHALL hold no per-site table, and each hook SHALL compile to the fuel
  subtraction and its check, or to nothing

#### Scenario: Both builds run the same engine
- **WHEN** the session corpus is run under the guard meter and under the site meter
- **THEN** both SHALL write identical batches

#### Scenario: A value-position `if` is one hole run
- **WHEN** a template holds `class={if row.id == selected { "danger" } else { "" }}` and the
  selection moves to its row
- **THEN** the report SHALL hold one hole run at that hole's site and none at a `node` site of either
  branch

### Requirement: The metered build reports deterministic counts by source site
Under the feature `metered`, a session and `render_once` SHALL be able to return a *meter report*:
for each site that had an event since the report was last taken, the count of each event kind,
sorted by module in link order, then kind, then index or name. The report SHALL also hold, for each
flush, the number of ops and cells written. A `realize_item` call SHALL be counted as a call of its
own, its events at their sites, and its ops counted in the flush that writes them. A `reload` SHALL
add one flush entry, as `reset` does, its events counted at the new program's sites. When a reload or
an undone reload changes the session's program, the counts not yet taken SHALL first be named from
the program they were counted under, and kept for the next report. An undone call's counts SHALL
stay reported. The counts SHALL be a function of the images, the inputs and what the session holds,
and SHALL be counted in the terms of the events above, so that a second runtime that implements
this capability reports the same numbers. The session corpus SHALL record the report of every
script, and of `render_once` for every corpus entrypoint. The report MAY also hold wall-clock time
for each flush, which SHALL NOT be recorded or compared. The crates released for hosts SHALL be
built without `metered`.

#### Scenario: Selecting a row is counted in template terms
- **WHEN** the rows page with 1,000 rows is metered over one selection
- **THEN** the report SHALL hold 1,000 hole runs at the `selected` prop hole's site, 2 at the `class`
  hole's site, none at a `node` site of a `class` branch, 1 handler run at the
  site of each component whose body bound a handler the selection ran (`RowView`, whose command
  emits the pick, and `Page`, which binds it), and no instantiation

#### Scenario: Evaluate once is measurable
- **WHEN** `render_once` runs a corpus entrypoint in the metered build
- **THEN** its report SHALL equal the report of a session's `start` for the same entrypoint

#### Scenario: Counts are the same on every run
- **WHEN** a corpus script is metered twice
- **THEN** the two reports SHALL be equal in every count

#### Scenario: Counts taken after a reload keep their names
- **WHEN** a session counts a dispatch under its program, is reloaded with a program that removes the
  handler's component, and the report is then taken
- **THEN** the dispatch's handler run SHALL be named with the removed component's name, and the
  report SHALL hold one flush entry for the reload

### Requirement: A reload keeps a component's state when its state declaration is unchanged
A reload SHALL match each component instance of the new build to at most one instance of the old
tree by its *reload path*: from the root, one step for each component instance or expanded placement
that encloses it and one for itself, each step holding the component's module identity and declared
name, the keys of every keyed `for` row between the enclosing step and this one, outermost first, and
the number of instances and expanded placements of the same component with the same keys that come
before it under the same enclosing step, in tree order. An expanded placement SHALL be a step as a
stateless component's instance was, so a stateful component keeps the path it had when the
components above it kept instances, and a component that gains or loses its state block across a
reload is matched by the same path. Elements, blocks and unkeyed rows between two instances SHALL NOT be part
of the path. Instances under a realized item SHALL take no part: they have no reload path, carry no
state and count in no ordinal. A matched instance SHALL keep its whole state when its component's
state declaration is unchanged and every kept value passes the value check; otherwise the instance
SHALL start from its initial state, and so SHALL every component instance below it, whatever their
own declarations. A state declaration is unchanged when it has the same field names, each with a
type that is the same by structure across the two programs: primitives, sequences, function types
and constraints alike, and each record or union a type names, or that extends an abstract record a
type names in any linked module, with the same qualified name and the same fields, bases, cases and
key fields, in turn. The order of the fields SHALL NOT matter: kept values SHALL be placed by name.
The value check SHALL normalize each kept value against the new field's declared type as a prop is
normalized at a component's boundary, SHALL compare across the two programs the declaration of
every record and union case the value holds, and SHALL fail for a value holding a function, handler
or component descriptor. An instance with no match SHALL start from its initial state. Every other
instance SHALL keep its state. With the reset-all option, every instance SHALL start from its
initial state.

#### Scenario: An unchanged component keeps its state beside a changed one
- **WHEN** a page holds a `Counter` at `3` and a `Form` with typed text, and the program is reloaded
  with a `Form` that adds a `touched` state field
- **THEN** the `Counter` SHALL hold `3`, the `Form` SHALL hold its initial state, and the report
  SHALL name the `Form` in `changed`

#### Scenario: A reset parent resets its children
- **WHEN** a `Wizard` with a state field `step` places a `Question` component holding an answer, and
  the program is reloaded with a `Wizard` that adds a state field and an unchanged `Question`
- **THEN** both SHALL hold their initial state, and the report SHALL name the `Wizard` in `changed`
  and the `Question` in `below`

#### Scenario: A state field retyped
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program whose `count` field is
  a `string` initialized to `""`
- **THEN** the instance SHALL hold `count` equal to `""`

#### Scenario: An alias that changes its target
- **WHEN** a `Counter`'s `count` field is typed `Count`, with `type Count = int`, and the program is
  reloaded with `type Count = string`
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: A derived record gains a field
- **WHEN** a component's state field `current: Entity`, an abstract record, holds a `User` that
  extends it, and the program is reloaded with a `User` that adds a field
- **THEN** the instance SHALL hold its initial state

#### Scenario: An object field whose value's record changed
- **WHEN** a component's state field typed `object` holds a `Point`, and the program is reloaded with
  a `Point` that renames a field
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: Reordered fields keep their values
- **WHEN** a component with state fields `a` and `b` is reloaded with a program that declares them as
  `b` and `a`, with the same types
- **THEN** the instance SHALL keep both values, each under its name

#### Scenario: A component renamed
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that renames the
  component to `Tally`
- **THEN** the `Tally` instance SHALL hold its initial state, and the report SHALL name the old
  `Counter` instance in `unmatched`

#### Scenario: A wrapped component keeps its state
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that wraps it in a new
  element inside the same parent component
- **THEN** the instance SHALL hold `count` equal to `3`

#### Scenario: Keyed rows keep their state after a move
- **WHEN** a list of `Row` components keyed by id holds state in each row, the rows are reordered,
  and the program is reloaded with a label change
- **THEN** each row SHALL hold the state of the row with its key

#### Scenario: Nested keyed rows keep their state after the outer rows move
- **WHEN** an outer loop keyed `a1`, `a2` holds an inner loop keyed `b1`, `b2` of stateful `Cell`
  components in one component, the outer rows are reordered, and the program is reloaded with a
  label change
- **THEN** each `Cell` SHALL hold the state of the `Cell` with its outer and inner keys

#### Scenario: Stateful realized rows are not reported
- **WHEN** a templated list has realized rows whose components hold state, and the program is
  reloaded with a label change
- **THEN** the realized items SHALL be released, and the report's lists SHALL be empty

#### Scenario: Reset all
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with the same program and the reset-all
  option
- **THEN** the instance SHALL hold its initial state, and the report's `all` SHALL be `true`
