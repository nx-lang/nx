## MODIFIED Requirements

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
  items. A block's own slot, a template instance and a component instance are not counted by it.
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

### Requirement: A realized item that fails in a flush is emptied and the flush goes on
A realized item SHALL become *failed* when a computation inside it fails during a flush, with any
diagnostic except a guard that bounds the whole call (`maxFuel`, `maxLiveNodes`, `maxLiveItems`,
`maxBatchCells`).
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

#### Scenario: The item limit fails the whole flush
- **WHEN** a realized item's content would take the session above `maxLiveItems` in a flush
- **THEN** the flush SHALL fail naming `maxLiveItems`, and the realized item SHALL NOT be listed as
  a realized item failure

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
depths, and `max_live_nodes` and `max_live_items` each time what it adds raises their counts, as
the output guards are checked, failing with `nx-ir-resource-limit` and changing nothing. It SHALL
return the realized item's id and hold the result as the realized item's content,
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
- **WHEN** realizing an item would take the live nodes above `max_live_nodes` as it builds
- **THEN** `realize_item` SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes` at the node
  that passes the limit, build nothing after it, and the next flush SHALL write only what other
  inputs changed

#### Scenario: A realized item past the item cap is refused alone
- **WHEN** realizing an item would take the live items above `max_live_items` as it builds
- **THEN** `realize_item` SHALL fail with `nx-ir-resource-limit` naming `maxLiveItems` and change
  nothing

#### Scenario: An item realized and released before a flush writes nothing
- **WHEN** the host realizes an item and releases it, and then flushes
- **THEN** the batch SHALL hold no op for the realized item

## ADDED Requirements

### Requirement: A session binds every runtime that implements it
Every IR runtime that implements a session SHALL reproduce the session scripts of
`specs/value-stream/runtime/`: every batch byte for byte, and every recorded value, realized item,
effect, stale token, failure code, discarded input, live-node count, fuel and meter report, step by
step, and the outcome the limit probes of `specs/value-stream/runtime/probes/` record for each
limit value they sweep. A runtime that does not yet implement a kind of step SHALL run each
script up to its first step of that kind, and SHALL name each script it cuts short and the step
where, in a list its runner keeps. The scripts SHALL be written by the Rust runner, and a change that alters them SHALL
pass in every runtime that implements a session before it is archived. A runtime's engine MAY hand
its ops to sinks other than the byte encoder, and every sink SHALL receive the same ops in the same
order for the same inputs, and the same calls SHALL fail; the scripts bind the byte encoder's
output.

#### Scenario: A script with a reload is run up to the reload
- **WHEN** the TypeScript runner, which does not implement `reload`, runs a hot-reload script whose
  fourth step is a `reload`
- **THEN** it SHALL compare the first three steps and SHALL list the script as cut at step `3`

#### Scenario: A regenerated script fails the second runtime until it matches
- **WHEN** a change regenerates a script's `.nxcs` with a different op order in its second batch
- **THEN** the TypeScript runner SHALL fail on that script and batch until the TypeScript session
  writes the same bytes

#### Scenario: A probe pins where a limit fires
- **WHEN** a probe records that a flush of the `rows` program succeeds under `maxLiveNodes` at some
  value and fails naming `maxLiveNodes` one below it
- **THEN** every runtime that implements a session SHALL give the same two outcomes
