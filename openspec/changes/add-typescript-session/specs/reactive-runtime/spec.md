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
  `maxLiveNodes`; and `max_live_items`, 4,000,000 by default, for the rows of every for block and
  the items of every leaf the session holds, realized items' content included, named
  `maxLiveItems`. Each count SHALL rise as the engine creates what it counts and fall as it drops
  it, and SHALL be checked every time it rises, during a build, a flush, a reset or a realization,
  so that a call fails at the first node or item that takes a count above its limit and never
  holds more than the limit allows plus that one. `max_batch_cells`, 16,777,216 by default, named
  `maxBatchCells`, SHALL bound the cells of one batch that a session hands to a host. Evaluate
  once, which hands no batch to a host, and a session whose sink writes no batch SHALL NOT be bound
  by it;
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

## ADDED Requirements

### Requirement: A session binds every runtime that implements it
Every IR runtime that implements a session SHALL reproduce the session scripts of
`specs/value-stream/runtime/`: every batch byte for byte, and every recorded value, realized item,
effect, stale token, failure code, discarded input, live-node count, fuel and meter report, step by
step. A runtime that does not yet implement a kind of step SHALL run each script up to its first
step of that kind, and SHALL name each script it cuts short and the step where, in a list its
runner keeps. The scripts SHALL be written by the Rust runner, and a change that alters them SHALL
pass in every runtime that implements a session before it is archived. A runtime's engine MAY hand
its ops to sinks other than the byte encoder, and every sink SHALL receive the same ops in the same
order for the same inputs; the scripts bind the byte encoder's output.

#### Scenario: A script with a reload is run up to the reload
- **WHEN** the TypeScript runner, which does not implement `reload`, runs a hot-reload script whose
  fourth step is a `reload`
- **THEN** it SHALL compare the first three steps and SHALL list the script as cut at step `3`

#### Scenario: A regenerated script fails the second runtime until it matches
- **WHEN** a change regenerates a script's `.nxcs` with a different op order in its second batch
- **THEN** the TypeScript runner SHALL fail on that script and batch until the TypeScript session
  writes the same bytes
