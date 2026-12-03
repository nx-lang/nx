## ADDED Requirements

### Requirement: The Rust runtime runs a program in two modes of one engine
The Rust IR runtime SHALL run a root entrypoint of a linked program through one template engine in two
modes. *Evaluate once* (`Program::render_once`) SHALL return the rendered value and keep nothing.
*Evaluate and subscribe* (`Session::start`) SHALL return a session and the first change-stream batch,
and SHALL then write a batch for each flush in which the output changed. The root SHALL be a function
or component entrypoint of the entry module with arguments by name. The rendered value SHALL be the
root's value with every authored component replaced by its rendered output, at any depth, and it SHALL
equal what a mirror reads back from the session's batches. Evaluate once SHALL run the same
instantiation code as a session's first batch, with read tracking off, and SHALL make the same meter
counts. Every image of the program SHALL carry a templates section: an image without one SHALL be
refused with `nx-ir-templates`, naming the module. The value-evaluation APIs (`evaluate_function`,
`call_function` and the component lifecycle) SHALL stay as they are.

#### Scenario: Evaluate once equals the first batch
- **WHEN** a host calls `render_once` for `page()` and separately starts a session for it and applies
  the first batch to a mirror
- **THEN** the mirror's value SHALL equal the value `render_once` returned
- **AND** `render_once` SHALL leave no session, cell or computation behind

#### Scenario: An authored component is replaced by its output
- **WHEN** `component <Card title:string /> = { <div class="card">{title}</div> }` and the root renders
  `<section><Card title="Hi" /></section>`
- **THEN** the rendered value SHALL be the `section` holding the `div`, with no `Card` record

#### Scenario: An image without templates is refused
- **WHEN** a host starts a session over a program one of whose images has no templates section
- **THEN** the call SHALL fail with `nx-ir-templates`, naming that module

### Requirement: A session changes only through inputs, and writes one batch per flush
A session SHALL take three kinds of input: new root arguments (`set_arguments`), new root environment
values (`set_environment`) and dispatch batches (`dispatch`). An input SHALL change only source cells:
argument cells, root environment values and component state. It SHALL run no hole and write no op.
`flush` SHALL run the computations whose inputs changed and SHALL return one producer batch, or none
when no op, type, template, string or free is to be sent. A session SHALL write nothing between
flushes, and the batches of a session SHALL be a function of the program, the root, the options and
the sequence of inputs and flushes. Root arguments and root environment values SHALL be checked at the
boundary as the value-evaluation APIs check them, and a refused input SHALL change nothing.
`Session::reset` SHALL write a reset batch that builds the current output again from the current
cells and state, with new node, type, template, string and token ids from `0` and the epoch raised by
one.

#### Scenario: Two dispatches and one flush give one batch
- **WHEN** a host sends two dispatch batches, each tapping a `Counter` whose handler is
  `<State.Update count={count + 1} />`, and then flushes once
- **THEN** `flush` SHALL return one batch that sets the counter's text to the value two taps give

#### Scenario: A flush with nothing to say writes no batch
- **WHEN** a dispatch patches only a state field that no computation read, and the host flushes
- **THEN** `flush` SHALL return no batch, and the next batch's sequence number SHALL be the one this
  flush would have used

#### Scenario: A reset rebuilds from the session's own state
- **WHEN** a session whose `Counter` holds `count` equal to `3` is reset
- **THEN** the reset batch SHALL have the reset flag, sequence `0` and the next epoch
- **AND** a fresh mirror that applies it SHALL read the output with `count` equal to `3`

### Requirement: The engine mutates only caches it can rebuild
The engine SHALL treat images, templates, values and handlers as immutable, and an action SHALL be a
pure transition from one state to the next. A session SHALL mutate only: its source cells (root
arguments, root environment values, component state), and caches derived from them and the program
(the live tree, its cells and records, kept derived results, the stream tables and the token table).
Dropping every cache and building again from the source cells SHALL give the same output value.

#### Scenario: A rebuilt session reads the same value
- **WHEN** a session is driven through a sequence of inputs, and a second session is started from the
  same program, given the first session's root arguments and root environment values, and its
  component state is set to the first session's by the test harness
- **THEN** both mirrors SHALL read the same value

### Requirement: The live tree is an arena of template instances, scopes and cells
A session SHALL hold its output as a live tree in an arena, addressed by index and never by pointer.
The tree SHALL be made of:

- *template instances*: one instantiation of an IR template (`ir-templates`), with a scope, an
  environment and one computation per hole;
- *scopes*: the slots a template's nodes read, each slot a *cell*. A component instance's scope SHALL
  hold its props and state fields. A row of a `for` block SHALL hold the item and the index. A
  fragment's scope SHALL hold the slots it captured. A slot a scope does not bind SHALL be read from
  the scope it was created in;
- *cells*: a value with the revision at which it last changed. A write of a value that is the same as
  the one held, as a host would see it written (the equality cutoff of `reactivity`), SHALL NOT change
  the cell;
- *blocks*, *component instances* and *provide scopes*, as the requirements below define.

Each scope SHALL have an *owner*: the component instance whose body, or a function it called, created
it, or the root. A scope whose creator was dropped SHALL keep its cells' last values and SHALL never
change again.

#### Scenario: A slot is read through the creating scope
- **WHEN** `Page` has a prop `title` and renders `for row in rows { <li>{row.name}: {title}</li> }`
- **THEN** each row's `li` instance SHALL read `row` from the row's scope and `title` from `Page`'s
- **AND** a new `title` SHALL run only the holes that read `title`

### Requirement: A construction that yields a node is a fragment until it is placed
In the engine, a construction node SHALL yield a *fragment*, and SHALL NOT evaluate any hole, when it is
the root of an IR template whose derivation (`change-stream`) is a stream template or an authored
component. A fragment SHALL hold the template, the scope it was made in,
the values of the slots the template's nodes read that a function call or a loop outside a block
position bound (its *captures*, in ascending slot index), and the overrides stamped on it. A fragment
SHALL be *placed* when it reaches the result of a computation at a block position, a field of a node
the session creates, or the root. Placing it SHALL instantiate its template there. A construction
whose derivation is inline SHALL be evaluated as ordinary evaluation evaluates it, and its value is
*data*.

Any operation that needs what a fragment holds SHALL *force* it first: a member read, a comparison by
`==` or a pattern, iteration, text conversion, writing it into a dispatch result or a host effect, and
passing it to an external function. Forcing SHALL evaluate the construction as ordinary evaluation
does, in the forcing computation, whose record SHALL take its reads. A check of a fragment against a
declared type SHALL use the type its root constructs and SHALL NOT force it. Two fragments SHALL be
*the same fragment* when they have the same template of the same module, the same creating scope,
equal captures compared in ascending slot index, and equal stamped overrides compared as two
sequences; the engine SHALL use that test, and never forcing, wherever it compares cells. A fragment
that is never placed or forced SHALL never be evaluated, so a failure only its holes would raise is
not raised.

#### Scenario: Building a fragment reads nothing its holes read
- **WHEN** a component's items hole is `if open { <Panel text={label} /> }`, and `label` changes while
  `open` stays `true`
- **THEN** the `if`'s computation SHALL NOT run again
- **AND** only the hole that reads `label` SHALL run

#### Scenario: A member read forces a fragment
- **WHEN** a hole evaluates `pick(<Item label={name} />).label`, where `pick` returns its argument
- **THEN** the fragment SHALL be forced, the hole's value SHALL be `name`'s value, and the hole's
  record SHALL hold the read of `name`

#### Scenario: A fragment that is dropped is not evaluated
- **WHEN** a hole evaluates `if false { <Item size={1 / zero} /> }`, or builds an `Item` whose `size`
  hole would fail and returns another value
- **THEN** the hole SHALL succeed

### Requirement: Every hole is a tracked computation with an equality cutoff
Each hole of a template instance SHALL be a tracked computation (`reactivity`) that evaluates the
hole's node in the instance's scope and environment with the existing evaluator. It SHALL record the
cells, environment values and kept derived results it read, at run time, and SHALL run again only when
one of them changed. A hole's value SHALL be normalized at its field's declared type as the
construction's normalization would, before it is compared or sent. A hole whose new value is the same
as its last, as a host would see it written, with fragments compared as the same fragment, SHALL
write no op and SHALL notify nothing. A hole whose run read no source SHALL never run again.

The IR holes of one instance SHALL map to computations as follows:

- a value hole or an items hole SHALL be one computation, at a block position when its tnode is a
  stream tnode, and a plain computation that writes a prop cell when its tnode is an authored
  component;
- a spread hole SHALL be one computation that evaluates its bags and gives each field in its field
  list a value or `absent`;
- a default hole SHALL be one computation in the declaration's frame, after the fields before it. A
  conditional default SHALL run only while no spread sets its field;
- a static entry SHALL be no computation. A static entry of an authored component's prop SHALL be read
  as `ir-templates` says and written to the prop cell once;
- a handler property hole SHALL be a computation that makes a handler, as the requirement on handlers
  defines.

#### Scenario: Selecting a row runs the holes that read the selection
- **WHEN** the rows page holds 1,000 `RowView` rows, each with the prop hole
  `selected={row.id == selected}`, and a dispatch changes `selected` from row `m`'s id to row `n`'s
- **THEN** the flush SHALL run the 1,000 `selected` prop holes and the `class` hole of rows `m` and
  `n`, and no other computation
- **AND** the batch SHALL hold exactly two `SET` ops

#### Scenario: An equal value stops the change
- **WHEN** a hole `class={if count > 0 { "on" } else { "off" }}` runs again because `count` went from
  `1` to `5`
- **THEN** it SHALL write no op and SHALL NOT mark anything that read its value

#### Scenario: A constant hole runs once
- **WHEN** a template holds the hole `width={2 * 8}`
- **THEN** the hole SHALL run when the instance is built and at no later flush

### Requirement: `if`, `for`, `provide` and sequences at a block position are blocks
A *block position* SHALL be: the node of a value or items hole on a stream tnode; the body of an
authored component or of the root entrypoint; a branch of an `if` or `ifIs` at a block position; the
body of a `for` or `forRange` at a block position; the body of an `envProvide` at a block position;
and each element of an `array` node at a block position. At a block position:

- an `if` or `ifIs` node SHALL be an *if block*: its condition or scrutinee is one computation, and
  the branch it selects is a block position. When the computation runs again and selects the same
  branch (the same truth value, or the same arm), the branch's content SHALL be kept untouched. When
  it selects another, the old branch's content SHALL be dropped and the new branch built;
- a `for` or `forRange` node SHALL be a *for block*, as the next requirement defines;
- an `envProvide` node SHALL be a *provide scope*, as the requirement on environments defines;
- an `array` node SHALL be a sequence whose elements' contents follow one another in order;
- any other node SHALL be a *leaf*: one computation whose value is a sequence of items, each a
  fragment or data.

When a leaf runs again, its new items SHALL be matched with its old ones by position. An old and a new
item at one position that are fragments of the same template of the same module in the same creating
scope SHALL keep the instance: each capture and each stamped override that differs SHALL be written to
its cell, and nothing else SHALL happen. Any other pair SHALL drop the old item's content and build
the new one. A `for`, `if` or `provide` that is not at a block position SHALL be evaluated inside its
leaf as ordinary evaluation evaluates it, with its fragments matched by position.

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

#### Scenario: A call that returns the same template keeps the instance
- **WHEN** a `for` body is the leaf `RowView(row, row.id == selected)`, where
  `let RowView(row: RowData, selected: boolean) = <tr class={if selected { "danger" } else { "" }}>…</tr>`,
  and `selected` changes
- **THEN** each row's leaf SHALL run again and give a fragment of the `tr` template
- **AND** every `tr` instance SHALL be kept, and only the two whose `selected` capture changed SHALL
  run their `class` hole

### Requirement: A for block keeps its rows by key and writes the fewest list ops its rule gives
A for block SHALL have one computation for its iterable and one row for each item. A row SHALL have a
scope that holds the item and the index as cells, and its body SHALL be a block position evaluated
once when the row is created. A row's *key* SHALL be the value of the `for` node's key, evaluated in
the row's scope, when the image gives the node one (`for … key …`, or the item type's `key` clause, as
the `add-type-keys` change defines them), and the row's position otherwise. Two rows of one run of the
iterable with equal keys SHALL fail the computation with `nx-ir-duplicate-key`, naming the key.

When the iterable's computation runs again, rows SHALL be matched by key. A matched row SHALL be kept:
its item and index SHALL be written to their cells, which notifies only the computations that read a
cell that changed, and its body SHALL NOT be evaluated again. The list ops for the block SHALL be
written in this order, with positions in the list as it stands when each op applies:

1. removes: scanning the old rows in ascending position, one `LIST_SPLICE` for each maximal run of
   adjacent rows whose keys are gone;
2. moves: let `a` be, for the kept rows in their new order, each row's position among the kept rows in
   their old order. The rows that stay SHALL be the longest strictly increasing subsequence of `a`
   found by scanning `a` from the left, keeping for each length the subsequence whose last value is
   smallest, and reading the result back from the longest one's last element through each element's
   predecessor. Every other kept row SHALL be moved, in ascending new position, by one `LIST_MOVE`
   for each of its items, to directly after the kept row before it in the new order, or to the
   block's first position when it is the first;
3. inserts: in ascending new position, one `LIST_SPLICE` for each maximal run of adjacent new rows,
   after the ops that create their nodes.

A row whose body yields several items SHALL move and be removed as that many adjacent items, and a row
that yields none SHALL write no list op. A for block in a value hole SHALL be written whole, as the
requirement on batches defines.

#### Scenario: Appending rows is one splice
- **WHEN** a keyed `for row in rows` over 1,000 rows is flushed after `rows` gained 1,000 more at its
  end
- **THEN** the batch SHALL hold 1,000 `INSTANCE` ops and one `LIST_SPLICE` that inserts 1,000 nodes
- **AND** no computation of an existing row SHALL run

#### Scenario: Swapping two rows is two moves
- **WHEN** `rows` is keyed by `id`, and rows `1` and `998` of 1,000 change places
- **THEN** the batch SHALL hold exactly two `LIST_MOVE` ops and no `INSTANCE`, `SET` or `FREE`
- **AND** a stateful component in either row SHALL keep its state

#### Scenario: Rotating the first row to the end is one move
- **WHEN** a keyed list `A B C D` becomes `B C D A`
- **THEN** the rows that stay SHALL be `B`, `C` and `D`, and the batch SHALL hold the one op
  `LIST_MOVE` from `0` to `3`

#### Scenario: A positional for updates rows in place
- **WHEN** a `for` with no key runs over `["a", "b", "c"]` and then over `["b", "c"]`
- **THEN** rows `0` and `1` SHALL be kept with their item cells set to `"b"` and `"c"`, and row `2`
  SHALL be removed by one `LIST_SPLICE`

#### Scenario: A duplicate key fails the flush
- **WHEN** a keyed `for` runs over two items whose key is `7`
- **THEN** the flush SHALL fail with `nx-ir-duplicate-key` naming `7`, and the session SHALL be as it
  was before the flush's inputs

### Requirement: An authored component is an instance with prop and state cells
Placing a fragment whose root is an authored component SHALL create a *component instance*: a scope
whose prop cells are written by the prop computations of the template that holds it, in the creator's
scope, and by its own default holes; state cells initialized by the state defaults, evaluated once in
the instance's scope when it is created, with nothing they read recorded; and a body, which is a block
position in the instance's scope and environment. The body's content SHALL be placed where the
fragment was placed, and a body that yields several items or none in a single-valued field SHALL be
written as a list or as `empty`. The content prop SHALL hold the template's content entries in order:
static items, fragments of the content subtrees, and the items of its items holes. A handler property
SHALL NOT be a prop: the instance SHALL hold it in a table by emit. A session SHALL send no component
state and no authored component node.

A component instance SHALL live as long as its fragment stays matched at its place, by position or by
row key, and SHALL keep its state across any change that keeps it. A fragment of another component at
that place SHALL start from the initial state. A component instance nested more deeply than the
component depth of the options, counting itself and every component instance above it, SHALL fail with
`nx-ir-resource-limit` naming `maxComponentDepth`.

#### Scenario: A prop the body does not read runs nothing
- **WHEN** `Badge`'s body reads `label` and not `tooltip`, and its parent's `tooltip` hole gives a new
  value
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

### Requirement: Every position has an environment, and a provide block is a scope of override cells
Every computation SHALL run in the environment of its position, which SHALL be, nearest first: the
overrides of the `envProvide` nodes being evaluated around the read inside the computation itself; the
provide scopes around the position, inside its instance; the overrides stamped on the instance's
fragment, last first; then the environment of the position where the fragment was placed, and so on up
to the root, whose environment is the host's root values, the entry module's provides and the
declarations' defaults. A read SHALL find its value by the precedence `environment-values` defines,
with these layers in place of the descriptor chain. All holes of one instance SHALL run in the
instance's environment, since an `envProvide` is always a hole's node.

An `envProvide` at a block position SHALL be a *provide scope*. Each of its overrides SHALL be an
*override cell* written by a computation of its own that runs outside the scope, in the environment
and scope of the scope's position, in written order:

- a value override's computation SHALL evaluate the value, check it against the value's type, and
  write it;
- a formula override's computation SHALL capture the formula with the locals its node reads, and SHALL
  read exactly those locals;
- a bundle override's computation SHALL evaluate the bundle to its entries.

An override cell SHALL change only when the new value, capture or bundle is not the same as the one
held. A change SHALL mark only the computations under the scope whose last run found a value through
that cell. The scope's body SHALL NOT be evaluated again because an override changed. An element
written with `env.` attributes SHALL be a provide scope around the element, as `environment-values`
defines it.

An `envProvide` that is not at a block position SHALL be evaluated inside its computation as ordinary
evaluation evaluates it. Its overrides SHALL be stamped, in front of any already there, on every
fragment its result reaches: the walk SHALL go through sequences and data records and SHALL stop at
each fragment. A stamped override SHALL be a cell of the instance when the fragment is placed.

A component instance's body SHALL run in the environment of the place its fragment was placed, with
the fragment's stamped overrides nearer than the place's. Content a parent built and a child placed
SHALL therefore read the child's provide scopes around the place, while every slot it reads comes
from the parent's scope.

#### Scenario: An override that changes runs only its readers
- **WHEN** `Page` keeps state `mode` and renders
  `provide env.colorMode={mode} { <Header /> <Body /> }`, only `Header`'s `class` hole reads
  `env.colorMode`, and a dispatch changes `mode`
- **THEN** the override's computation SHALL run, and then `Header`'s `class` hole
- **AND** the provide scope's body, `Body`'s holes and `Header`'s other holes SHALL NOT run

#### Scenario: An override evaluated to the same value stops there
- **WHEN** a provide scope's override is `env.dense={count > 10}`, and `count` goes from `11` to `12`
- **THEN** the override's computation SHALL run and the cell SHALL NOT change
- **AND** no reader of `env.dense` SHALL run

#### Scenario: Content reads the environment where it is placed
- **WHEN** `Page` renders `<Card><Label text={title} /></Card>`, `Card` renders its content inside
  `<div env.colorMode=dark>`, and `Label`'s body reads `env.colorMode`, whose default is `light`
- **THEN** `Label` SHALL read `dark`
- **AND** a new `title` in `Page` SHALL run the `text` prop hole in `Page`'s scope and nothing of
  `Card`

#### Scenario: An override written on the use is nearer than the place
- **WHEN** `Page` renders `<Card><Label env.colorMode=light /></Card>` and `Card` renders its content
  inside `<div env.colorMode=dark>`
- **THEN** `Label` SHALL read `light`

#### Scenario: A provide inside an expression stamps the fragments it returns
- **WHEN** a prop hole is `extra={provide env.locale="fr-FR" { <DateLabel /> }}` and the component
  places `extra` in its body
- **THEN** the `DateLabel` instance SHALL read `"fr-FR"` for `env.locale`

### Requirement: An environment value is computed by the computation that reads it
A read of an environment value SHALL be computed inside the computation that makes the read, in that
computation's environment, from every source `environment-values` names. A formula a read reaches,
whether an override cell holds it or a bundle entry does, SHALL be evaluated there with its captured
locals, and everything it reads SHALL be a read of the reading computation and of no other. While a
source of a value is evaluated, a read of that value SHALL see only the sources after it. A formula's
result SHALL be reused only within one run of one computation. A default, an entry-module provide and
a top-level value SHALL be kept derived results, as the requirement on kept results defines.

A computation's record SHALL hold, for each environment value it read, what supplied it: the override
cells it went through, each with its revision, and below them the root value's revision with an edge
to the kept result that gave it. The computation SHALL run again when one of those revisions changed.
A root value set by the host, a root value cleared and a kept result that changes when it is evaluated
again SHALL each take a new revision.

#### Scenario: A formula follows a value overridden nearer the reader
- **WHEN** `env.space` is `4`, and a body renders
  `<Section env.gap={env.space * 2}><Inner env.space=1 /></Section>`, where `Inner`'s `width` hole and
  a hole of `Section`'s own body both read `env.gap`
- **THEN** `Inner`'s hole SHALL read `2` and `Section`'s SHALL read `8`
- **AND** a host change of the root `space` to `6` SHALL run `Section`'s hole, which reads `12`, and
  SHALL NOT run `Inner`'s

#### Scenario: A formula's captured local changes its readers
- **WHEN** `Row` renders `<Cell env.gap={env.space * scale} />` with a state field `scale`, and a
  dispatch changes `scale`
- **THEN** the override's computation SHALL capture the formula again with the new `scale`
- **AND** the holes of `Cell` that read `env.gap` SHALL run, and no hole of `Row` SHALL

#### Scenario: A root change reaches only the holes that read it
- **WHEN** a session holds `Page`, `Header` and `Body`, only `Header`'s `class` hole reads
  `env.colorMode`, and the host calls `set_environment` with `colorMode` changed and flushes
- **THEN** the flush SHALL run that one hole

#### Scenario: A reader through a default that comes back equal does not run
- **WHEN** a hole reads only `env.direction`, whose default reads `env.locale`, and the host changes
  `locale` from `en-US` to `en-GB`
- **THEN** `direction`'s default SHALL be evaluated again and give `ltr` as before
- **AND** the hole SHALL NOT run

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

#### Scenario: A handler does not capture the place another body gave it
- **WHEN** `Page` renders `provide env.mode="page" { <Box><Button onTapped=<State.Update last={env.mode} /> /></Box> }`,
  `Box` renders its content inside `provide env.mode="box"`, and the button is tapped
- **THEN** `Page`'s `last` SHALL be `"page"`

### Requirement: A dispatch runs each handler against its owner and routes what it returns
`dispatch` SHALL take a dispatch batch (`change-stream`) whole or not at all, and SHALL run its
dispatches in order. A held token SHALL name one handler. The handler SHALL run against its owner, the
component instance whose scope made it, or against no instance for a handler made by the root
entrypoint: with its captured slots, its owner's state read live, in the environment its owner holds
at that moment, with its captured overrides inside it as `component-action-handlers` defines. A
handler's run SHALL NOT be a tracked computation, and what it reads SHALL be recorded nowhere. Each
value it returns SHALL be handled in order before the next:

- an update record of its owner's state SHALL patch the owner's state cells, field by field, and a
  field patched to the value it holds SHALL NOT change its cell;
- an action its owner emits, when the owner's emit table holds a handler for it, SHALL run that
  handler to its end, against that handler's own owner, with the action;
- any other value SHALL be a host effect, returned with the name of the component that produced it,
  or with none for the root.

A token the session no longer holds SHALL run nothing and SHALL be reported as stale. `dispatch` SHALL
return the effects in the order they were produced and the stale tokens. A dispatch that fails, in the
handler it named or in one an emit reached, SHALL leave every state cell as it was before the call
and SHALL report the runtime's diagnostic. Emits that nest more deeply than the call depth SHALL fail
with `nx-ir-resource-limit` naming `maxCallDepth`.

#### Scenario: Two increments in one batch move twice
- **WHEN** one dispatch batch names the token of `<State.Update count={count + 1} />` twice
- **THEN** `count` SHALL be `2` after the call, and one flush SHALL write the text once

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
computations whose records hold them, evaluating nothing. It SHALL then visit the marked computations
in the pre-order of the live tree: an instance's computations in the order of the IR template's hole
list, an authored component's body directly after the computations of its tnode, a block's own
computation before its content, a provide scope's override computations in written order before its
body, and rows in their new order. A marked computation SHALL first check its record by the rule on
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
Every batch a session writes SHALL be valid under `change-stream`, structurally and semantically, and
SHALL use stream templates derived from the IR templates by that capability's rule, with one stream
template id per IR template and namespace context, in order of first instantiation. A session SHALL
write the ops of a flush in this order:

- for each computation that ran, in the order the flush visited them: first the ops that create the
  nodes its new content needs, then the op or ops that place the content;
- creating a template instance SHALL write, after everything its hole values name has been created in
  stream-hole order, one `INSTANCE` whose base is the run the allocator gives when the op is written;
- data SHALL be created, placed and diffed by position as the reference producer does it, with
  `CREATE`, `SET`, `SET_NAMED`, `LIST_SPLICE` and `LIST_SET`, and a fragment inside data SHALL be
  placed at its position in the data;
- an items hole or a body in a list field SHALL change through `LIST_SPLICE`, `LIST_SET` and
  `LIST_MOVE` at positions that count the field's static items, child tnodes and other holes' items
  before it. A leaf SHALL write one `LIST_SET` for each position whose item is replaced, and one
  `LIST_SPLICE` at its end when its length changes;
- a value hole SHALL be written whole with one `SET`: its item, a list of its items, `empty`, or
  `absent` for a spread field no bag set;
- the root SHALL be written with `ROOT` in the first batch, in a reset batch, and whenever the root
  position's own item is replaced;
- last, one `FREE` for each detached node that no op of the batch placed again and that no other
  freed node holds, in ascending node id.

The first batch SHALL be the batch `Session::start` returns, with sequence `0` in epoch `0` and no
reset flag. Types, templates, strings and tokens SHALL be numbered as `change-stream` defines for the
ops in this order.

#### Scenario: Selecting a row is nineteen cells
- **WHEN** the rows page's selection moves from the row whose `tr` is node `4` to the row whose `tr`
  is node `13`, `class` is the `tr`'s field `0`, the strings `""` and `"danger"` are ids `3` and `9`,
  and the batch is sequence `2` of epoch `0`
- **THEN** the batch SHALL be the cells `0x5343584E 1 0 0 0 2 19`, then `0xFFFFFFFF 0` (no new
  strings), `0` (no types), `0` (no templates), then the ops `2`, `0x00000004 4 0x00000035`,
  `0x00000004 13 0x00000095`, then `0` (no frees)

#### Scenario: A new row is created before it is placed
- **WHEN** the rows page appends one row whose id is `7` and whose label is string `12`, the `RowView`
  stream template is id `0` with three holes, the `tbody` is node `2` with 10 rows in `content`,
  field `0`, and ids `33` to `35` are the lowest fresh ids
- **THEN** the batch's ops SHALL be `0x00000003 33 3 0x00000035 0x0000007D 0x000000C5`, the
  `INSTANCE`, followed by `0x00000006 2 10 0 1 0x00000217`, the `LIST_SPLICE` that places node `33`

#### Scenario: Two runs write the same bytes
- **WHEN** one script of inputs and flushes is run twice against the same program
- **THEN** both runs SHALL write identical batches

#### Scenario: Every batch applies to both mirrors
- **WHEN** the Rust and JavaScript mirrors apply a session's batches for a corpus script
- **THEN** both SHALL accept every batch and read back the rendered value after each

### Requirement: A session frees a string when no live value holds it
A session SHALL count, for each string it has sent, the places that hold it: a field, a list item or
an inline value of a live node, counted once per place, and an open record's entry name. A string a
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

### Requirement: The session keeps derived results across flushes
A session SHALL keep the top-level values, environment defaults and entry-module provides its
computations evaluated, when no read they recorded was supplied or capped by a layer above the
session's root, and SHALL offer them to every computation. A kept result SHALL have one *variant* for
each way its reads are supplied: a result whose reads are classified differently at two positions, or
whose override-supplied values differ, SHALL keep one variant for each, and a use SHALL take the first
valid variant in the order they were kept. Each variant SHALL hold the revision at which its value
last changed, the revision at which it was last found valid, and its record of direct inputs
(`reactivity`). The session SHALL keep one revision counter, which each input that changes a source
advances once.

A variant SHALL be valid at a use when its inputs, checked in the order they were read, all hold
there: each read classified at the use as it was recorded, a root read whose root value has not
changed since the variant was last found valid, an edge whose variant, validated first by this rule
and evaluated again when it is not valid, has changed no later than the record was last found valid,
and an override-supplied read whose override cells have not changed since. The check SHALL stop at the
first input that does not hold, and the result SHALL then be evaluated again without checking the
rest. A lookup or evaluation that fails during a check, for any reason but a resource limit, SHALL
count as an input that does not hold. A result evaluated again SHALL be compared with the variant it
replaces, and when the two are the same as a host would see them written, the session SHALL keep the
old value and its revision. A variant SHALL be dropped when no record references it.

#### Scenario: Light and dark sections keep a variant each
- **WHEN** one `Card` is built inside `<div env.colorMode=light>` and another inside
  `<div env.colorMode=dark>`, both read `env.color`, and a later flush runs a hole of each
- **THEN** the later flush SHALL reuse a `color` variant for each without evaluating either default

#### Scenario: A root change makes the results that read it stale
- **WHEN** a host changes the root value of `colorMode` and flushes
- **THEN** `color`'s default SHALL be evaluated again in the new mode
- **AND** a kept result that read no changed value SHALL NOT be checked

#### Scenario: An input only a branch no longer taken read is not checked
- **WHEN** a kept result reads `env.flag` and, only when it is `true`, `env.detail`, whose default
  fails once a root value it reads changes, and a host changes `flag` to `false` and that root value
  before one flush
- **THEN** the result SHALL be evaluated again without evaluating `detail`'s default, and the flush
  SHALL succeed

### Requirement: A failed call changes nothing
A call of `start`, `dispatch`, `set_arguments`, `set_environment`, `flush` or `reset` that fails SHALL
report the runtime's diagnostics and SHALL leave the session able to continue. A failed `dispatch`,
`set_arguments` or `set_environment` SHALL leave every source cell as it was before the call. A failed
`flush` SHALL write no batch and SHALL restore the session to what it held after its last successful
flush: the live tree, the records, the kept results, the revision counter, the stream tables, the
string counts and tokens, and the source cells, so that every input since that flush is discarded and
the host's tree is still the session's output. The failure SHALL name the inputs it discarded by
count. A failed `start` SHALL return no session.

#### Scenario: A hole that fails discards the action
- **WHEN** a dispatch sets `divisor` to `0`, and the flush fails with a division diagnostic in a hole
  that reads it
- **THEN** `flush` SHALL return the diagnostic and no batch, and `divisor` SHALL hold its earlier
  value
- **AND** a later dispatch of a token the host read before SHALL run

#### Scenario: A failed flush leaves the stream in step
- **WHEN** a flush fails and the next flush succeeds
- **THEN** the next batch's sequence number SHALL follow the last batch the host applied, and every
  id in it SHALL be valid for a host that applied no batch in between

### Requirement: The engine is specialized at build time over one Meter
The engine SHALL report every costed event to a `Meter`, a Rust trait with no dynamic dispatch, and
SHALL be compiled against exactly one implementation chosen at build time: the *guard meter* by
default, and the *site meter* under the crate feature `metered`. The trait SHALL have one hook for
each event below, each given the event's source site, and the engine SHALL have one call site for each
hook, so both builds run the same engine code. The events SHALL be:

| Event | When | Site |
| --- | --- | --- |
| instantiation | a template instance is built | the template |
| hole run | a hole's, block's, leaf's or override's computation runs | the hole |
| derived run | a top-level value, default or entry-module provide is evaluated | the declaration |
| component | a component instance is created | the component |
| call | a `call` or `namedCall` node calls a function | the function |
| iteration | a `for` or `forRange` body runs once, in a block or not | the hole or function it is in |
| handler run | a dispatch runs a handler | the component, or the root function |

A site SHALL be a module identity, a kind (`template`, `hole`, `component`, `function` or `value`) and
an index or name inside the module: the template's index in the templates section, the template's
index and the hole's index in its hole list, or the declaration's name. A check of a record that does
not run its computation SHALL be no event.

#### Scenario: The default build pays for no attribution
- **WHEN** the crate is built without `metered`
- **THEN** the engine SHALL hold no per-site table, and each hook SHALL compile to the fuel
  subtraction and its check, or to nothing

#### Scenario: Both builds run the same engine
- **WHEN** the session corpus is run under the guard meter and under the site meter
- **THEN** both SHALL write identical batches

### Requirement: Guards are always on
Every call of the engine that evaluates SHALL run under guards, in every build:

- *fuel*: `max_fuel` units for one call of `start`, `render_once`, `dispatch`, `flush` or `reset`,
  10,000,000 by default. Each event of the Meter SHALL cost one unit, charged before the work it
  stands for. A charge that would take the count above the fuel SHALL fail the call with
  `nx-ir-resource-limit` naming `maxFuel`;
- *depth*: the call depth, the stack budget and the expression-nesting limit of the options, as the
  value-evaluation APIs apply them to each computation's run; the component depth; and
  `max_instance_depth`, 500 by default, for the nesting of template instances in the live tree,
  named `maxInstanceDepth`;
- *output*: `max_live_nodes`, 1,000,000 by default, for the nodes live in the stream after a batch,
  named `maxLiveNodes`; and `max_batch_cells`, 16,777,216 by default, for the cells of one batch,
  named `maxBatchCells`;
- *input*: the input limit of the options, for root arguments, root environment values and dispatch
  values.

Fuel SHALL be a function of the images, the inputs and what the session holds, so two runtimes stop at
the same event. A session SHALL NOT take an operation budget, and the operation counts of
`nx-ir-format` SHALL keep applying to the value-evaluation APIs only. Exceeding a guard SHALL fail the
call as any other failure does: the action is discarded, and the host's tree stays at the last batch,
which is the fallback a host shows.

#### Scenario: A loop that does not end stops at the fuel
- **WHEN** a handler sets `n` to `100000000` and a body renders `for i in 0..n { <i /> }` under a
  range length the host raised
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxFuel` with the value
  `10000000`
- **AND** the host's tree SHALL be what it was, and `n` SHALL hold its earlier value

#### Scenario: A function that renders itself through fragments ends at the instance depth
- **WHEN** `let Tree(n: int) = <div>{ Tree(n + 1) }</div>` is the root
- **THEN** `start` SHALL fail with `nx-ir-resource-limit` naming `maxInstanceDepth` or `maxFuel`,
  whichever the options reach first, and SHALL NOT exhaust the native stack

#### Scenario: An output cap stops a batch
- **WHEN** a flush would leave more live nodes than `max_live_nodes`
- **THEN** it SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes` and write no batch

### Requirement: The metered build reports deterministic counts by source site
Under the feature `metered`, a session and `render_once` SHALL be able to return a *meter report*: for
each site that had an event since the report was last taken, the count of each event kind, sorted by
module in link order, then kind, then index or name. The report SHALL also hold, for each flush, the
number of ops and cells written. The counts SHALL be a function of the images, the inputs and what the
session holds, and SHALL be counted in the terms of the events above, so that a second runtime that
implements this capability reports the same numbers. The session corpus SHALL record the report of
every script, and of `render_once` for every corpus entrypoint. The report MAY also hold wall-clock
time for each flush, which SHALL NOT be recorded or compared. The crates released for hosts SHALL be
built without `metered`.

#### Scenario: Selecting a row is counted in template terms
- **WHEN** the rows page with 1,000 rows is metered over one selection
- **THEN** the report SHALL hold 1,000 hole runs at the `selected` prop hole's site, 2 at the `class`
  hole's site, 1 handler run at the site of the component whose body bound the handler, and no
  instantiation

#### Scenario: Evaluate once is measurable
- **WHEN** `render_once` runs a corpus entrypoint in the metered build
- **THEN** its report SHALL equal the report of a session's `start` for the same entrypoint

#### Scenario: Counts are the same on every run
- **WHEN** a corpus script is metered twice
- **THEN** the two reports SHALL be equal in every count

### Requirement: The reactive path addresses fields by index
On the path from a hole to an op, the engine SHALL address a field of a stream node by the field
index its stream type gives, resolved once when a module's templates are first used, and SHALL NOT
look a field up by name, hash a name or build a name-keyed map. A stream node SHALL NOT be built as a
record value. Values SHALL be encoded to cells from the runtime's own value form, without converting
them to `NxValue`. A data record's fields SHALL be mapped to its type's field indexes through a table
built once for the type. `NxValue` SHALL be built only at the API: for root arguments, root
environment values, effects, diagnostics and `render_once`'s result.

#### Scenario: A flush builds no name-keyed map
- **WHEN** the test build counts name lookups and `NxValue` conversions during a flush that selects a
  row
- **THEN** both counts SHALL be `0`

### Requirement: The session is validated against ordinary evaluation
The repository's tests SHALL check the engine against a model that keeps no cache: the model SHALL
evaluate the root through the value-evaluation APIs, replace every authored component by what the
bare component lifecycle renders for its props, the state the model holds for it and the environment
of its place, and run each tap through the bare lifecycle against the handler's owner. The tests
SHALL include:

- for every conformance corpus entrypoint and component lifecycle, the session's mirror value equal
  to the model's after every step, handler tokens compared by order of first appearance, effects
  equal, and a step that fails in the model failing in the session and changing nothing;
- a seeded differential stress test, `ir_session_stress`, in place of the instance tree's: random
  sequences of root arguments, root environment changes and taps over a program that mixes provide
  scopes, formulas, bundles, handlers that read the environment, content placed under another body's
  provide, keyed and positional `for`, branches that come and go, and renders and handlers that
  fail. After each step the mirror SHALL hold the model's value, and no op of the batch SHALL leave
  the mirror as it was. The nightly thorough workflow SHALL run it over new seeds each night;
- runtime goldens under `specs/change-stream/runtime/`: for each corpus script, the batches, the
  mirror's value after each, and the meter report, which a second runtime SHALL reproduce byte for
  byte;
- the rows page of the change stream's benchmark (create, select, update every tenth, swap, append,
  clear) as a script, and as a workload of the runtime's performance harness.

#### Scenario: The corpus agrees with the model
- **WHEN** a contributor runs the workspace's Rust tests
- **THEN** every corpus script's mirror values and effects SHALL equal the model's

#### Scenario: A stale hole is caught
- **WHEN** the engine is changed so that a hole's record misses a read of a state field
- **THEN** the stress test SHALL fail, naming its seed and step and the command that runs them again

#### Scenario: A golden pins the bytes
- **WHEN** the runtime goldens are rebuilt without a change to the engine
- **THEN** every file SHALL be byte-identical

### Requirement: The session is exported through the C ABI
The `nx-ffi` library SHALL export the session over a program artifact handle: start, set arguments,
set environment, dispatch, flush, reset and free. Batches SHALL cross as byte buffers the library
owns until the caller releases them, with a null buffer for a flush that writes no batch. Root
arguments, root environment values and effects SHALL cross in the value formats the library already
uses. A failure SHALL return the diagnostics the library already returns for a failed call, and a
session handle SHALL stay usable after one. The ABI version SHALL be raised. The exports SHALL be
built with the guard meter, and no managed wrapper is required by this change.

#### Scenario: A C host drives a counter
- **WHEN** a C caller starts a session for a `Counter`, applies the first batch to a mirror, encodes
  a dispatch of the button's token, calls dispatch and then flush
- **THEN** the flush's buffer SHALL be a batch that sets the counter's text

#### Scenario: A failed flush leaves the handle usable
- **WHEN** a flush through the C ABI fails for the fuel
- **THEN** the call SHALL return the `nx-ir-resource-limit` diagnostic, and a later dispatch and flush
  on the same handle SHALL succeed

### Requirement: A component's boundary carries only values, placed output and actions
Everything that crosses between a component instance and the rest of the session SHALL be one of:
prop values written to its prop cells, its body's content placed at one position, emitted actions
handed to its emit table, and the environment of its place. A component instance SHALL own its state
cells and its body's computations, and no computation outside it SHALL read its state. The session
SHALL hold a handler token's side, SHALL write side `0` for every handler, and SHALL refuse a dispatch
whose token it did not send. This change SHALL define no transport for a component that lives in
another process.

#### Scenario: A parent cannot read a child's state
- **WHEN** a parent's hole runs
- **THEN** its record SHALL hold no cell of a state field of any component instance other than its
  own owner

#### Scenario: Handlers are sent with the producer's side
- **WHEN** a session sends a handler in a field of an external component
- **THEN** its value SHALL carry side `0`
