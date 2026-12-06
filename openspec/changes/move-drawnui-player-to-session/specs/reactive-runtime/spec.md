## ADDED Requirements

### Requirement: A host realizes one item of an element's function-valued property
A session SHALL let a host make a *realized item* with `realize_item(node, template, items, index, item,
index_param)`. `node` is the stream id of a live node of an element type. `template` is the name of
one of its fields whose declared type is a function type, and `items` is the name of one of its
fields that holds a list. `index` is a position in that list. `item` is the name of a parameter of
the template field's function type, and `index_param`, which is optional, is the name of another
parameter of it. The session SHALL call the function value the template field holds, with `item`
bound to the item at `index` of the items field and `index_param` bound to `index` as an `int`. The
fields SHALL be read as the last flush left them, and the function SHALL be called with the
parameters it declares, as a function binds to a function type. The call SHALL refuse with
`nx-session-item`, and change nothing, when:

- the node is not live, is not an element, or is not an element of a markup template's instance
  (an element created inside data holds no realized item);
- either field is not set by an expression of the element's markup. A field that is left out, or
  that is set by a literal or by one construction written out (`ItemsSource={<Contact ... />}`), is
  fixed in the element's template and is refused. A list of two or more items written out is an
  expression;
- either field is missing or has the wrong kind;
- the template field holds no function, or the index is outside the list;
- `item` or `index_param` does not name a parameter of the function type, or both name the same one;
- the function type has a required parameter that is neither of them;
- `item` names a `content` parameter, `index_param` names a parameter whose declared type does not
  admit an `int`, or the item does not satisfy the item parameter's declared type, checked as a call
  boundary checks an argument (an erased type parameter admits any value).

The call SHALL evaluate at once, as a handler between flushes reads the session: what a flush
computes as the last flush left it, and state and root values live. It SHALL have `max_fuel` units
of its own, and SHALL check the stack budget measured from the call, the component and instance
depths, and `max_live_nodes` counting what it adds, failing with `nx-ir-resource-limit` and changing
nothing. It SHALL return the realized item's id and hold the result as the realized item's content,
which the next flush writes. The node runs of the realized item's instances SHALL be taken when
`realize_item` evaluates, as instances take them anywhere, and tokens, strings, types and templates
SHALL be numbered when the flush writes the ops. A run taken for content whose ops are never
written, whether its realized item is released before a flush, fails part-way through a visit, fails
again after healing, or is a nested realized item released before its first `ITEM_REALIZE`, SHALL be
released at the next successful flush or reset, whether or not it writes a batch, as the runs of
freed nodes are, and SHALL be free from the call after it. A failed call SHALL restore the whole
allocator, the highest id the session has allocated included, with the rest of the session. The id
SHALL be the lowest that is not realized, not waiting for its realization to be written, and not
released since the last successful flush or reset, whether or not that flush wrote a batch.

A realized item SHALL be output of the session like any other: its content is produced by a tracked
computation, a component instance in it keeps state as at any other place, and a flush SHALL update
it when what it read changes. Its position SHALL have its element's environment, and markup in the
function SHALL see that environment with the overrides of the `provide` blocks of the function's own
body around it. Its component depth and template-instance depth SHALL continue from the element's.
A handler made in the function's body, outside any component, SHALL belong to no instance. What it
returns SHALL be a host effect with no component name. It SHALL run in the environment of the
element's position as the last flush left it. When it carries the environment flag, its computation
SHALL read the override cells of that position and of the `provide` blocks of the function around it.

`release_item(item)` SHALL release a realized item, and the next flush SHALL detach and free its
content and discard its state. Releasing a realized item the session does not hold SHALL change
nothing. An item realized and released between two flushes SHALL write nothing. Realizing a key
whose release is waiting SHALL realize a new item with fresh state.

#### Scenario: A list's realized item is built on request
- **WHEN** the root renders `<List TItem=Contact ItemsSource={contacts} ItemTemplate={ContactRow} />`
  with three contacts, and the host realizes an item for index `1` with `item` `Item` and `index_param`
  `Index`, and flushes
- **THEN** the flush's batch SHALL hold an `ITEM_REALIZE` op for that list node whose content is
  `ContactRow`'s output for the second contact and index `1`
- **AND** no realized item SHALL be built for index `0` or `2`

#### Scenario: A realized item reads the environment where the list is placed
- **WHEN** the list is inside `provide env.colorMode=dark { … }` and its template reads
  `env.colorMode`
- **THEN** the realized item's content SHALL be what the template gives for `dark`

#### Scenario: A template handler reads the list's environment
- **WHEN** that template binds `onTapped=<Log text={env.colorMode} />` outside any component, and the
  host dispatches its token
- **THEN** `dispatch` SHALL return the `Log` effect with `text` `"dark"` and no component name

#### Scenario: A component in a realized item keeps its state
- **WHEN** a realized item holds a `Counter` whose count a dispatch raised to `3`, and a flush
  follows an unrelated change
- **THEN** the realized item's `Counter` SHALL still show `3`, and the flush SHALL write no op for it

#### Scenario: A template that fails to realize fails alone
- **WHEN** the template divides by a field that is `0` for the item at index `2`, and the host realizes
  that realized item
- **THEN** `realize_item` SHALL return the division diagnostic, the session SHALL hold no realized
  item for it, and the next flush SHALL write only what other inputs changed

#### Scenario: A template that takes only the item
- **WHEN** the template property holds `CompactRow`, which declares only `Item`
- **THEN** the realized item SHALL be `CompactRow`'s output for the item

#### Scenario: An index parameter that is not an integer is refused
- **WHEN** the template's type is `<function Item:Contact Label:string />` and the host names `Label`
  as `index_param`
- **THEN** `realize_item` SHALL refuse with `nx-session-item`

#### Scenario: A realized item's node ids precede the flush's
- **WHEN** a realized item whose instances take runs `10` to `12` is realized, a dispatch then adds
  a main-tree node, and the host flushes
- **THEN** the new main-tree node SHALL take the run after `12`

#### Scenario: A kept realized item's new item that its parameter does not admit fails the realized item
- **WHEN** a position-keyed realized item of a control whose items field is `object*` and whose
  template is `<function Item:Contact />` has its item replaced by a string
- **THEN** the flush SHALL fail that realized item, write its content as `empty` and report it, and
  commit the rest

#### Scenario: An unknown parameter name is refused
- **WHEN** the host realizes an item with `item` `Row` and the template's type has no parameter `Row`
- **THEN** `realize_item` SHALL refuse with `nx-session-item`

#### Scenario: A realized item past the node cap is refused alone
- **WHEN** realizing an item would leave more live nodes than `max_live_nodes`
- **THEN** `realize_item` SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes`, and the next
  flush SHALL write only what other inputs changed

#### Scenario: An item realized and released before a flush writes nothing
- **WHEN** the host realizes an item and releases it, and then flushes
- **THEN** the batch SHALL hold no op for the realized item

### Requirement: A realized item is keyed by its item value's record type and follows its item
A realized item's key SHALL be computed from its item value. When the item is a record whose type
has a key clause, its own or inherited, as the image's record declaration carries it
(`nx-ir-format`), the key SHALL be the record type that declares the key clause and the values of
its key fields in written order, as a for block over that type keys its rows. A record value carries
its type's name and no module, so when more than one module of the program declares a record type of
that name with a key clause, the session SHALL take the one in the module that declares the template
field's function, and otherwise the first in the program's module order. Otherwise the key SHALL be
the item's position. A type key and a position SHALL never be equal. Computing a key SHALL be one
`key` event, charged as a for block's row key is. Realizing an item whose element, template field,
items field and key match a realized item SHALL return the realized item and change nothing when its
index is the same. When the index differs, it SHALL refuse with `nx-ir-duplicate-key`, printed as
for a for block.

When a flush finds the items field of an element with realized items changed, it SHALL compute every
item's key in item order, and an item whose key equals an earlier item's key SHALL fail the flush
with `nx-ir-duplicate-key`. It SHALL then match the element's realized items by key. A matched
realized item SHALL be kept: its item and index SHALL be written to its cells, which notifies only
the computations that read a cell that changed, and an item the item parameter's declared type does
not admit, checked as `realize_item` checks it, SHALL fail that realized item, and a changed index
SHALL be written as `ITEM_INDEX`. A realized item whose key is gone SHALL be released by that flush.
When the template field holds another function value, each realized item of it SHALL be
built again, with the same id and without the state it had. When the element is detached and freed,
its realized items SHALL be released in the same batch. A host MAY realize an item on an element in
another realized item's content. Releasing, failing or building again a realized item SHALL first
release the realized items of the elements in its content, innermost first.

#### Scenario: An inserted item keeps the other realized items
- **WHEN** `Contact` has `key email`, items are realized for Ada at index `0` and Kai at index `1`,
  and a flush inserts Mira at index `0`
- **THEN** the batch SHALL hold `ITEM_INDEX` ops moving Ada to `1` and Kai to `2`, and no
  `ITEM_REALIZE` op
- **AND** a component in Ada's realized item SHALL keep its state

#### Scenario: A removed item releases its realized item
- **WHEN** an item is realized for Kai and a flush removes Kai from the items
- **THEN** the batch SHALL release Kai's realized item and free its content

#### Scenario: Without a key, realized items follow position
- **WHEN** the item type has no key clause, an item is realized at index `1`, and an item is
  inserted at `0`
- **THEN** the realized item SHALL stay at index `1`, and its content SHALL follow the item now at `1`

#### Scenario: Records that inherit one key clause share it
- **WHEN** `Admin` and `Guest` both extend `Member`, which declares `key email`, and an item changes
  from an `Admin` to a `Guest` with the same `email`
- **THEN** its realized item SHALL be kept, with its state

#### Scenario: Realizing another item with the same key is refused
- **WHEN** items `5` and `9` are `Contact`s with the same `email`, an item is realized for index
  `5`, and the host realizes index `9`
- **THEN** `realize_item` SHALL refuse with `nx-ir-duplicate-key`

#### Scenario: A new template rebuilds the realized items
- **WHEN** a handler switches `ItemTemplate` from `ContactRow` to `CompactRow` while two items are
  realized
- **THEN** the flush SHALL write an `ITEM_REALIZE` op for each realized item, with its id unchanged

#### Scenario: A list that leaves releases its realized items
- **WHEN** an `if` removes the list while three of its items are realized
- **THEN** the batch SHALL hold `ITEM_RELEASE` for each of the three before the `FREE`s

### Requirement: A realized item that fails in a flush is emptied and the flush goes on
A realized item SHALL become *failed* when a computation inside it fails during a flush, with any
diagnostic except a guard that bounds the whole call (`maxFuel`, `maxLiveNodes`, `maxBatchCells`).
Then its content, the instances in it and the state of the components in it SHALL be dropped, as an
error boundary that remounts its content drops them, an `ITEM_REALIZE` SHALL write `empty` as its
content, it SHALL stay realized, and the rest of the flush SHALL commit. The session SHALL keep the
realized item failures of the last successful flush, each a realized item id and its diagnostics, in
the order the flush visited the realized items, for the host to read. A failed realized item SHALL
stay a tracked computation whose record holds exactly its item cell, its index cell and the
environment of its position. A flush SHALL build it again, with fresh state, when:

- its item cell or its index cell changes. The matching of kept items SHALL write a failed item's
  cells as it writes the others, and SHALL write an item its parameter does not admit before it
  fails the realized item, so the next change of that item builds it again;
- its template field holds another function value;
- any override value or root environment value of its position changes, whether or not the template
  read it.

A change of state cannot build it again, since the state went with the content. A host MAY also
release the item and realize it again, which builds it with fresh state. A failed item that is built
again and fails again SHALL write no op, since the host already holds it empty, and SHALL be listed
in that flush's failures again. Each such build spends fuel and is counted by the meter.

#### Scenario: An item edit that breaks one realized item leaves the rest
- **WHEN** items are realized for three items, and a dispatch changes the second item so its template
  divides by `0`
- **THEN** the flush SHALL succeed with a batch that writes the second realized item's content as
  `empty` and the other changes, and its realized item failures SHALL list that realized item with
  the division diagnostic
- **AND** the dispatch SHALL NOT be discarded

#### Scenario: A fixed environment value heals a failed realized item
- **WHEN** a realized item failed reading `env.divisor`, which was `0`, and the host sets it to `2`
- **THEN** the next flush SHALL build the realized item again and write its content

#### Scenario: A failure caused by state drops the state and waits
- **WHEN** a realized item holds a component that shows `10 / (1 - count)`, a dispatch raises its
  `count` to `1`, and the host flushes
- **THEN** the flush SHALL write the realized item's content as `empty`, list it in its failures,
  and discard the component's state
- **AND** a later flush with no other change SHALL NOT build the realized item
- **AND** a change of an environment value above it, a change of its item, or a release followed
  by a realization SHALL build it again with `count` `0`

#### Scenario: An unrelated override change builds a failed item again
- **WHEN** a realized item failed dividing by its item's `weight` of `0`, and the host sets a root
  environment value the template never reads
- **THEN** the next flush SHALL build the realized item again, which fails again
- **AND** the flush SHALL write no op for it and SHALL list it in its failures

#### Scenario: A fixed item rebuilds its failed realized item
- **WHEN** a later dispatch changes that item back to a value the template takes
- **THEN** the next flush SHALL write an `ITEM_REALIZE` with the template's output for it

## MODIFIED Requirements

### Requirement: A session changes only through inputs, and writes one batch per flush
A session SHALL take five kinds of input: new root arguments (`set_arguments`), new root environment
values (`set_environment`), dispatch batches (`dispatch`), realized items (`realize_item`) and
released realized items (`release_item`). An input other than `realize_item` SHALL change only
source cells and realized items: argument cells, root environment values, component state and which
items are realized. It SHALL run no hole. `realize_item` SHALL evaluate its realized item at once,
as its requirement states. No input SHALL write an op. `flush` SHALL run the computations whose
inputs changed and SHALL return one producer batch, or none when no op, type, template, string or
free is to be sent. A session SHALL write nothing between flushes, and the batches of a session
SHALL be a function of the program, the root, the options and the sequence of inputs and flushes.
Root arguments and root environment values SHALL be checked at the boundary as the value-evaluation
APIs check them, and a refused input SHALL change nothing. Every input SHALL have the equality
cutoff: an argument or a root environment value set to the value it holds, as a host would see it
written, and a root value cleared that was not set, SHALL change no cell and take no
revision.

`Session::reset` SHALL first bring the live tree up to date as `flush` does, writing no batch for
it, and SHALL then write a reset batch that builds that tree's output, with new node, type,
template, string and token ids from `0` and the epoch raised by one. Component instances and their
state SHALL be kept, except in realized items: a reset SHALL release every realized item and discard
its state, the reset batch SHALL hold no realized-item op, and realized item ids SHALL start again
from `0`. A reset that fails SHALL leave the session as a failed flush does, and SHALL write
nothing.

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

#### Scenario: A reset releases the realized items
- **WHEN** a session with two realized items is reset
- **THEN** the reset batch SHALL hold no realized-item op, and the next item realized SHALL
  get id `0`

### Requirement: A handler is made by a computation that reads exactly what the handler captures
An action handler SHALL be made by the computation that evaluates its node. The handler SHALL
capture the slots its node and the nodes beneath it read, as `component-action-handlers` defines,
and the computation's record SHALL hold a read of each of those slots that is a cell. A state field
of the handler's owner SHALL NOT be captured and SHALL NOT be a read: the handler reads it live when
it runs. A handler whose node carries the environment flag SHALL also capture the *written
overrides* of its position, outermost first: the override cells of every provide scope around the
position whose scope has the handler's owner, the overrides stamped on the fragments around it by
computations of that owner, and the overrides of the `envProvide` nodes being evaluated around the
node in its own computation. Its computation's record SHALL hold a read of each of those cells. It
SHALL capture neither the overrides around the place where another body put it, nor those around its
owner's own place, nor the host's root values. A handler whose node does not carry the flag SHALL
capture no override and read no override cell.

A handler made in a realized item's function body outside any component SHALL have no owner, and its
written overrides SHALL be the override cells of its realized item's position, outermost first, then
those of the function's own `provide` blocks around it, as "A host realizes one item of an
element's function-valued property" states.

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
- **WHEN** `Page` renders `provide env.mode="page" { <Box><Button onTapped=<State.Update
  last={env.mode} /> /></Box> }`, `Box` renders its content inside `provide env.mode="box"`, and the
  button is tapped
- **THEN** `Page`'s `last` SHALL be `"page"`

### Requirement: A dispatch runs each handler against its owner and routes what it returns
`dispatch` SHALL take a dispatch batch (`value-stream`) whole or not at all, and SHALL run its
dispatches in order. A held token SHALL name one handler. The handler SHALL run against its owner,
the component instance whose scope made it, or against no instance for a handler made by the root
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

### Requirement: A flush runs each stale computation once, in tree order
`flush` SHALL first mark, from the cells and root values that changed since the last flush, the
computations whose records hold them, evaluating nothing. Marking SHALL follow edges: a kept result
whose record holds a changed source SHALL be marked possibly stale, and so SHALL every kept result
and computation whose record holds an edge to a marked kept result. It SHALL then visit the marked
computations in the pre-order of the live tree: an instance's computations in the order of the IR
template's hole list, an authored component's body directly after the computations of its tnode, a
block's own computation before its content, a provide scope's override computations in written order
before its body, and rows in their new order. The realized items of a template instance's elements
SHALL be visited after all of that instance's computations and content, in ascending realized item
id among that instance's items whichever of its elements they belong to, each in that pre-order, so
a realized item nested in another realized item's content is visited inside it. An element's
realized item matching SHALL run when the computation that writes its items field has run. A marked
computation SHALL first check its record by the rule on kept derived results and SHALL run only when
an input does not hold. A computation created during the flush SHALL run when it is created. No
computation SHALL run more than once in a flush, and no computation SHALL run while a computation
above it in the tree is marked. Every cell a computation can write SHALL belong to content below it,
so one pass SHALL be enough.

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
- a value hole whose content held two or more items before the change and holds two or more after
  it is a list in the stream, and SHALL change through `LIST_SET`, `LIST_SPLICE` and `LIST_MOVE` on
  its field, by the rules of content in a list field, so a long list is not sent again. A leaf in a
  value hole SHALL first set aside the longest run of items at its end that hold no node and are the
  same as the new items at the end, and SHALL then compare the rest by position: one `LIST_SET` for
  each position whose item is replaced, in ascending position, and then one `LIST_SPLICE` before
  the run set aside when the length changes;
- any other change of a value hole SHALL write it whole with one `SET`, whenever an item of its
  content is added, removed, replaced or moved: its item, a list of its items, `empty`, or `absent`
  for a spread field no bag set. Nodes that stay SHALL be placed again by that op and SHALL NOT be
  created anew;
- the root SHALL be written whole with one `ROOT`, as a value hole is with `SET`: in the first
  batch, in a reset batch, and whenever an item of the root position's content is added, removed,
  replaced or moved;
- a realized item SHALL be written whole with one `ITEM_REALIZE`, as the root is with `ROOT`: when
  it is realized, when it is built again, when it fails, and whenever an item of its content is
  added, removed, replaced or moved. A realized item's `ITEM_REALIZE` SHALL follow the ops of its
  visit, in the visit order;
- then one `ITEM_INDEX` for each kept realized item whose index changed, in visit order, and then
  one `ITEM_RELEASE` for each released item, a realized item's nested realized items before it and
  siblings in ascending id, in the tree as it stood before the flush;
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
- **WHEN** an element property `aside={for n in notes { <Note text={n} /> }}` holds one rendered
  note and `notes` gains a second
- **THEN** the batch SHALL create the second note's nodes and write one `SET` of `aside` to a list
  of the two nodes, since one item is not a list in the stream, and SHALL free nothing

#### Scenario: A value hole of several items gains one by a splice
- **WHEN** that property holds three rendered notes and `notes` gains a fourth at the end
- **THEN** the batch SHALL create the fourth note's nodes and write one `LIST_SPLICE` on `aside` at
  position `3` that removes nothing and inserts the new node
- **AND** it SHALL write no `SET` of `aside` and SHALL free nothing

#### Scenario: An edit to one of many records in a value hole is one LIST_SET
- **WHEN** an element property `ItemsSource={book.contacts}` holds 10,000 records with no node, and
  a dispatch changes the `name` of the record at position `7`
- **THEN** the batch SHALL hold one `LIST_SET` on `ItemsSource` at position `7` with the whole
  record, and no other op on that field

#### Scenario: An insert at the start of a value hole's records is one splice
- **WHEN** a record is inserted at position `0` of that list
- **THEN** the batch SHALL hold one `LIST_SPLICE` on `ItemsSource` at position `0` that removes
  nothing and inserts the record, since the equal records after it are set aside first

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
A session SHALL count, for each string it has sent, every occurrence of its id in a value a live
node holds or that is the root's or a realized item's content, in a field or a list item and at any
depth of an inline record, an open record or a list: a string value, a function value's module and
its name, and an open record's entry name. Each occurrence SHALL count once. A string a sent type
entry or template entry names SHALL be held for the session. When a batch is written, every string
whose count is `0` after the batch's ops SHALL be listed in the batch's freed section, as ranges of
adjacent ids in ascending order, and SHALL be forgotten: a later use of the same text SHALL get a
new id. A string whose count returns above `0` within the batch SHALL NOT be freed. A reset SHALL
start the counts over.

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
- **THEN** `start` SHALL fail with `nx-ir-resource-limit` naming `maxInstanceDepth`, `maxFuel` or
  `maxStackBytes`, whichever the options reach first, and SHALL NOT exhaust the native stack
- **AND** on a WebAssembly target whose stack is smaller than the default budget, with the budget
  set to what is free, it SHALL fail naming `maxStackBytes`

#### Scenario: A host with less stack free lowers the budget for one call
- **WHEN** a host sets the stack budget to less than a realization needs and calls `realize_item`
- **THEN** the call SHALL fail with `nx-ir-resource-limit` naming `maxStackBytes` and change nothing
- **AND** after the host sets a budget that is enough, the same call SHALL realize the item

#### Scenario: An output cap stops a batch
- **WHEN** a flush would leave more live nodes than `max_live_nodes`
- **THEN** it SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes` and write no batch

### Requirement: The metered build reports deterministic counts by source site
Under the feature `metered`, a session and `render_once` SHALL be able to return a *meter report*:
for each site that had an event since the report was last taken, the count of each event kind,
sorted by module in link order, then kind, then index or name. The report SHALL also hold, for each
flush, the number of ops and cells written. A `realize_item` call SHALL be counted as a call of its
own, its events at their sites, and its ops counted in the flush that writes them. The counts SHALL
be a function of the images, the inputs and what the session holds, and SHALL be counted in the
terms of the events above, so that a second runtime that implements this capability reports the same
numbers. The session corpus SHALL record the report of every script, and of `render_once` for every
corpus entrypoint. The report MAY also hold wall-clock time for each flush, which SHALL NOT be
recorded or compared. The crates released for hosts SHALL be built without `metered`.

#### Scenario: Selecting a row is counted in template terms
- **WHEN** the rows page with 1,000 rows is metered over one selection
- **THEN** the report SHALL hold 1,000 hole runs at the `selected` prop hole's site, 2 at the `class`
  hole's site, 1 at the `node` site of each branch a `class` block entered, 1 handler run at the
  site of each component whose body bound a handler the selection ran (`RowView`, whose command
  emits the pick, and `Page`, which binds it), and no instantiation

#### Scenario: Evaluate once is measurable
- **WHEN** `render_once` runs a corpus entrypoint in the metered build
- **THEN** its report SHALL equal the report of a session's `start` for the same entrypoint

#### Scenario: Counts are the same on every run
- **WHEN** a corpus script is metered twice
- **THEN** the two reports SHALL be equal in every count

### Requirement: The session is validated against ordinary evaluation
The repository's tests SHALL check the engine against two models that keep no cache. The *build
model* SHALL evaluate a root through the value-evaluation APIs and replace every authored component
by what the bare component lifecycle renders for its props, its initial state and the environment of
its place. Ordinary evaluation and the lifecycle place markup formulas (`nx-ir-format`, "A markup
formula is captured, stamped and placed"), so the model's values read the environment of each place
with no rule of its own. The lifecycle hands a child the markup in its props as `$content` records,
which the model SHALL pass to the child's initialization unchanged. Where an instance's content
gives no items, the model's record has no content field and the session's instance holds the field
`empty`; a mirror reads the two back alike (`value-stream`, "A reference producer, mirror and
goldens define the format's meaning"), so the comparison SHALL make no allowance of its own. It
needs no identity and evaluates no key, and it SHALL be compared with every first batch and every
`render_once` that does not fail with `nx-ir-duplicate-key`. A build model that fails naming
`maxCallDepth` SHALL NOT be compared: it evaluates a root as one evaluation, so its calls nest
through every level of output, where the engine runs each hole as a computation of its own and
bounds the nesting by the instance depth. The *rebuild model* SHALL hold only the source cells and a
state for each component *identity path*. It SHALL build the whole output again at the start, at
each `flush` step and at each `reset` step, and at no other step, with tracking off and no kept
result, reconciliation or cell carried over, taking each component's state from its path
and forgetting the paths the build did not reach. A `setArguments` or `setEnvironment` step SHALL
only write its source cells. The rebuild model SHALL also hold the realized items, each by its
element's path, its fields, parameters, key and index. It holds the index because two items of a
list no flush has matched yet may have equal keys, and then only the index tells which one the host
realized. A `realizeItem` step SHALL evaluate the realized
item against the model's last build as the session does, and a `releaseItem` step SHALL drop it.
Each build SHALL build every realized item after its element, from the element's path, and SHALL
release a realized item whose element or key the build did not reach. A realized item that fails in
a build SHALL have empty content and be reported, as in the session. The model SHALL
build each realized item with fresh state. For an item whose failure dropped a component's state,
the session SHALL keep what the item had from outside its content when it failed: the value of its
item cell, its index when a parameter takes it, the function its template field held, and the
environment of its position, which is the override entries around it and the host's root values. The
model SHALL hold such an item empty, without building it, only while its own build finds each of
those the same, and SHALL build it fresh otherwise. So the model decides by itself whether a failed
item waits, and a trigger the session missed shows as a difference between the two. A `dispatch` step SHALL run
each tap against the handler at the same place of the model's last build, with the override values,
stamps, props and captures that build computed, and with state and the host's root values live, as
the dispatch requirement states for a session between flushes.

An identity path SHALL be the steps from the root to the component, and SHALL end with the component's
declaration: its module's identity and its name. The steps SHALL be:

- the hole index, for content of a hole;
- the tnode index, for a child of a template;
- the branch or arm index, for the content of an if block;
- the row's key or, with no key, its position, for a row of a for block;
- the element index, for an element of a sequence;
- the template field and the realized item's key, for the content of a realized item;
- for a fragment item of a leaf, the item's position together with the fragment's template (its
  module's identity and its template index) and the path of its creating scope, which is the path of
  the component, row, block or root whose scope it is;
- for a data item of a leaf, the item's position together with the item itself, compared as data, so
  a data item that changed matches no earlier path;
- inside a data item, the field index of a record and the element position of a list, down to the
  fragment or descriptor placed there.

A fragment made in one scope and placed by another instance SHALL take its steps from its place: its
path is the placing instance's path followed by the steps to the position, and the path of its
creating scope is part of the item's own step only. A component instance inside such a fragment
therefore hangs from the placing instance, where it lives in the output: it is dropped with the
placing instance, and it keeps its state while the placing instance keeps the item, whatever
happens to other output of the scope that made it.

The model SHALL reuse a state only when every step of its path equals, step for step, a path of its
previous build, and SHALL otherwise start the component from its initial state. That is the session's
own rule for which instance is kept, stated once. The tests SHALL include:

- for every conformance corpus entrypoint and component lifecycle, the session's mirror value equal
  to the value of the model's last build after every step, handler tokens compared by order of first
  appearance, effects equal, and a step that fails in the model failing in the session and changing
  nothing;
- model tests of identity itself: a branch switch between two uses of one component drops its state;
  a keyed reorder keeps it; a positional list that loses its first item keeps state by position; a
  leaf position that goes from one component to another, or from a component to an element that holds
  that component, starts from the initial state; a record that holds a stateful component drops its
  state when a sibling scalar field changes and keeps it while the record stays equal as data; a
  record written with its element inline keeps the component's state when a sibling field changes; a
  component body that places a record's element field (`{tab.body}`) keeps the state inside it when
  a sibling field changes, and one that places the whole record (`{tab}`) drops it; a
  handler run between two flushes reads the override the last build computed; and a stateful
  component in content that another component places keeps its state while that component keeps
  the item and loses it when that component is replaced;
- tests of markup placed under another body's provide: a plain element between a use's tags, a
  piece held by a top-level value, a helper function's result and an element in a record's field
  each read the placing body's override; a record's own fields, and text and a choice written in a
  use's content, read where they are written; and a handler in that markup reads the overrides
  where it was written and runs against the component that wrote it;
- a seeded differential stress test, `ir_session_stress`, in place of the instance tree's: random
  sequences of root arguments, root environment changes, taps and flushes, with runs of two or more
  taps and environment changes that have no flush between them, over a program that mixes provide
  scopes, formulas, bundles, handlers that read the environment, content placed under another body's
  provide, keyed and positional `for`, branches that come and go, leaves whose item changes
  component, records that hold components, items realized, released and nested, and
  renders, handlers and realized items that fail. After each step the mirror SHALL hold the value of
  the rebuild model's last build, and no op of a batch SHALL leave the mirror as it was. The nightly
  thorough workflow SHALL run it over new seeds each night;
- runtime goldens under `specs/value-stream/runtime/`, as the next requirement defines;
- the `rows` corpus program (create, select, update every tenth, swap, append, clear) as a script,
  and as a workload of the runtime's performance harness.

#### Scenario: The corpus agrees with the model
- **WHEN** a contributor runs the workspace's Rust tests
- **THEN** every corpus script's mirror values and effects SHALL equal the model's

#### Scenario: The model tells a branch from a position
- **WHEN** a body renders `if a { <Counter /> } else { <Counter /> }`, the counter's `count` is `5`,
  and `a` changes
- **THEN** the rebuild model and the session SHALL both show `count` at its initial value

#### Scenario: The model does not hand one component's state to another
- **WHEN** a leaf `pick(a)` returns `<Counter />` while `a` is `true` and `<Timer />` otherwise, both
  components declare a state field `count`, the counter's `count` is `5`, and `a` becomes `false`
- **THEN** the leaf item's step SHALL differ in its template, and the rebuild model and the session
  SHALL both show the `Timer` with `count` at its initial value

#### Scenario: The model rebuilds only at a flush
- **WHEN** a script dispatches a tap that sets `label` from `"a"` to `"b"`, and then, with no flush
  between, a tap on a handler under `provide env.mode={label}` that stores `env.mode` in state
- **THEN** the rebuild model and the session SHALL both store `"a"`

#### Scenario: A stale hole is caught
- **WHEN** the engine is changed so that a hole's record misses a read of a state field
- **THEN** the stress test SHALL fail, naming its seed and step and the command that runs them again

### Requirement: A failed call changes nothing
A failed call SHALL report the runtime's diagnostics, whether it is `start`, `dispatch`,
`set_arguments`, `set_environment`, `realize_item`, `release_item`, `flush` or `reset`, and SHALL
leave the session able to continue. A failed `dispatch`, `set_arguments`, `set_environment` or
`realize_item` SHALL leave every source cell and every realized item as it was before the call. A
failed `flush` SHALL write no batch and SHALL restore the session to what it held after its last
successful flush: the live tree, the records, the kept results, the revision counter, the outbound
stream tables, the string counts and tokens, the realized items, and the source cells, so that every
input since that flush is discarded and the host's tree is still the session's output. The inbound
dispatch sequence and the epoch SHALL NOT be restored: a dispatch batch the session took stays
taken. An effect a discarded dispatch returned SHALL NOT be undone, since the host already has it.
The failure SHALL list the inputs it discarded, in order: each dispatch batch by its sequence
number, each `set_arguments` and `set_environment`, each realized item by its id, and each released
item by its id. A realized item that fails inside a successful flush SHALL NOT fail the flush, as "A
realized item that fails in a flush is emptied and the flush goes on" states. A failed `start` SHALL
return no session.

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

#### Scenario: A failed flush discards an item realized since the last flush
- **WHEN** a host realizes item `4` and the next flush fails in a hole elsewhere
- **THEN** the failure SHALL list realized item `4` as discarded, and the session SHALL hold no
  realized item `4`

### Requirement: The session is exported through the C ABI
The `nx-ffi` library SHALL export the session over a program artifact handle: start, set arguments,
set environment, dispatch, realize an item, release a realized item, flush, read the last flush's
realized item failures, set the stack budget of later calls (`nx_session_set_stack_budget(handle,
bytes, out_buffer)`), reset and free. Batches SHALL cross as byte buffers the library owns until the
caller releases them, with a null buffer for a flush that writes no batch. Root arguments, root
environment values and effects SHALL cross in the value formats the library already uses. A realized
item's element SHALL be named by its node id and its fields and parameters by name, a realized
item's id SHALL be returned, and realized item failures SHALL cross as the library's diagnostics,
each with its realized item id. Every session export SHALL answer through an `NxBuffer` the caller
passes (`out_buffer`), which holds the batch, the failures or a failed call's diagnostics:
`nx_session_realize_item(handle, node, template, items, index, item, index_param, out_item,
out_buffer)`, `nx_session_release_item(handle, item, out_buffer)` and
`nx_session_item_failures(handle, out_buffer)`. A failure SHALL return the diagnostics the library
already returns for a failed call, and a session handle SHALL stay usable after one. The ABI version
SHALL be `16`. The exports SHALL be built with the guard meter, and no managed wrapper is required
by this change.

#### Scenario: A C host drives a counter
- **WHEN** a C caller starts a session for a `Counter`, applies the first batch to a mirror, encodes
  a dispatch of the button's token, calls dispatch and then flush
- **THEN** the flush's buffer SHALL be a batch that sets the counter's text

#### Scenario: A failed flush leaves the handle usable
- **WHEN** a flush through the C ABI fails for the fuel
- **THEN** the call SHALL return the `nx-ir-resource-limit` diagnostic, and a later dispatch and flush
  on the same handle SHALL succeed

#### Scenario: A C host realizes an item
- **WHEN** a C caller realizes an item for index `0` of a list node and flushes
- **THEN** the call SHALL return the realized item's id, and the flush's buffer SHALL hold an
  `ITEM_REALIZE` op with it

### Requirement: Session scripts and runtime goldens have one runtime-neutral form
A session script SHALL be a JSON file `specs/value-stream/runtime/<program>/<script>.json` that
names a conformance corpus program, the root entrypoint, its arguments, the root environment values,
the session options that differ from the defaults, and a list of steps. A step SHALL be one of
`setArguments`, `setEnvironment`, `dispatch`, `realizeItem`, `releaseItem`, `flush` and `reset`. A
`realizeItem` step SHALL name its element by a number `k`, the `k`-th node in document order whose
type has the named template field, together with the template field, the items field, the index and
the parameter names. A `releaseItem` step SHALL name a realized item by `k`, the `k`-th
`realizeItem` step of the script, from `0`, that realized a new item; a `realizeItem` that returned
a realized item or failed SHALL not be counted, and releasing a realized item the session already
released SHALL change nothing. A `dispatch` step SHALL hold the dispatches of one batch, each naming
its handler by a number `k`, the `k`-th handler value from `0` in the value a mirror holds when the
step runs, the root first and then each realized item in ascending id, in document order (pre-order,
each node's fields ascending, list items in order), and its action in the tagged value form of the
value stream's goldens. A script SHALL never hold a token, a node id, a realized item id or a string
id. Beside each script the corpus SHALL record: the batches the session writes, end to end, in
`<script>.nxcs`; and in `<script>.expected.json`, for each step, the mirror's value after it, the
realized items and their values, the realized item failures of a flush, the effects and stale
reports of a dispatch, a realized item's failure, a failure's diagnostic code and discarded inputs,
and the meter report. Each component lifecycle of the conformance corpus SHALL be converted once to
a script: its initialization to the root, and each batch to one `dispatch` step followed by `flush`,
each `h<generation>-<n>` token replaced by the number of the handler at that place. The format SHALL
be documented in `specs/value-stream/README.md`. A second runtime SHALL reproduce every `.nxcs` file
byte for byte and every recorded report count for count.

#### Scenario: A script names a handler without a token
- **WHEN** a script's step is `{ "dispatch": [{ "handler": 1, "action": { "record": "Button.Tapped",
  "fields": {} } }] }`
- **THEN** the runner SHALL dispatch the token of the second handler in the mirror's current value

#### Scenario: A golden pins the bytes
- **WHEN** the runtime goldens are rebuilt without a change to the engine
- **THEN** every file SHALL be byte-identical

#### Scenario: A corpus lifecycle becomes a script
- **WHEN** the `handlers` corpus program's lifecycle dispatches `h1-1` and then `h2-1`
- **THEN** its script SHALL hold two `dispatch` steps, each naming the handler by its number, each
  followed by `flush`


#### Scenario: A script realizes an item without a node id
- **WHEN** a script's step is `{ "realizeItem": { "element": 0, "template": "ItemTemplate", "items":
  "ItemsSource", "index": 2, "item": "Item", "indexParam": "Index" } }`
- **THEN** the runner SHALL realize an item for the first `List` node in the mirror's value, and the
  expected file SHALL record the realized item's value after the next `flush`
