## Context

A session (`reactive-runtime`) renders a root once and writes a batch per flush. A host applies
batches to a mirror, or straight to its own controls, and sends handler tokens back as dispatch
batches. A function value crosses the stream as tag `12`: a module and a name, which the host can't
call.

The fiddle's `nx-rust` player (`DrawnUi.FiddleEngine/nx/rust`, about 1,060 lines of NX-facing code
in `src/lib.rs`) does this today:

- It evaluates `root` with `evaluate_function`, walks the result through an `InstanceTree` pass
  (`begin`, `visit`, `finish`), and rewrites it into one `NxValue` of catalog records. Each handler
  gets the key of the component it was drawn in.
- It diffs that value against `Vec<Drawn>`, its mirror of DrawnUI controls, by position. A control is
  kept when it has the same name, the same bound events and the same templated-ness (`takes`).
  Otherwise it is rebuilt in place. Props go through generated setters, and an unset prop returns to
  its default.
- On an event it dispatches against the tree inside `atomically`, passes again, and defers the draw
  (`cx.after`), because DrawnUI holds the firing control out of the tree. A `rebind` walk moves fresh
  tokens onto surviving controls so a second event in the same frame works.
- For a templated control it stores the items and template per list, compares them by value on every
  patch, and calls `call_function(template, {Item, Index})` for each cell DrawnUI binds.
  The result is rendered into a second tree that is never finished, so realized item state survives
  recycling. Realized items get no environment from the list's place.
- It counts controls plus components against `MAX_NESTING = 128`, and keeps the `patches`, `mounts`
  and `last_event_costs` counters its 27 headless tests read.

## Goals / Non-Goals

**Goals:**

- A host can have the session build exactly the realized items it shows, in the right environment,
  with state that lasts as long as the host keeps the item realized.
- The fiddle's player runs on the session, keeps every behavior its spec promises, and shows what an
  event costs now against the 709 µs baseline.
- Realized items work the same over every transport: Rust, C ABI and wasm.

**Non-Goals:**

- A lazy range of a `for` block's rows. A `for` is a block the session places itself. A host that
  wants lazy rows writes a function-valued property instead, which is what DrawnUI's catalog already
  does. The item stays in `specs/future.md`.
- Sending a large items list by range. The items property crosses whole once. After that, a change
  to a list of two or more items is written with `LIST_SET`, `LIST_SPLICE` and `LIST_MOVE`, so an
  edit sends one record and an insert sends one splice. The session still evaluates the list
  expression again, compares the items and computes every key on each change, which is work in
  proportion to the list. See "Cost" below.
- Templates without items (`HeaderTemplate`) or with other parameters (`FooterTemplate Count`).
  DrawnUI for Rust draws neither today. They can be added later as a realized item with host-given
  arguments.
- The fiddle's `nx` language on the TypeScript runtime.

## Decisions

### Decision 1: A realized item is an output of the session, realized by the host

The term pairs with "virtualized": a virtualized list realizes items on demand, as XAML's
virtualizing panels realize items, and it matches lazy evaluation, where a value is realized when
first needed (Clojure's `realized?`). It also avoids "cell", which already means a stream's u32 cells
and the session's state and prop cells.

`Session::realize_item` names a placed element by its stream node id, a function-valued property and
a list-valued property by name, an item's position, and the function's parameters (Decision 2). The
session evaluates the template now, holds the result as a realized item under the element, and
returns the realized item's id. Its ops are written by the next flush, like any other input's. From
then on, the realized item is ordinary output: its holes are tracked computations, its components
are instances with state, and a change to what it reads updates it on a flush.

This is the same model as React's portals or SwiftUI's `List` with a lazy container: the framework
owns what is built, and the container decides what is visible. The difference is that the host,
not the runtime, decides visibility, because DrawnUI recycles realized items by its own rules.

Alternatives:

- *A session per realized item*, started on the template function. This needs no new API, but each
  realized item would have its own stream, strings, epoch and limits. Its environment would have to
  be copied in by hand and kept in sync, and a change to the list's items couldn't reach it.
- *Calling the function outside the session*, as the player does today. This keeps the bug where
  realized items don't get the list's environment, and leaves realized item state untracked.

### Decision 2: The host names the properties and the parameters

The host passes the template property, the items property, the index, and the names of the
function type's item parameter and, optionally, its index parameter: `realize_item(node, template,
items, index, item, index_param)`. The session checks the names against the template property's
declared function type. The item parameter must be one of its parameters, and the index parameter,
when given, another. Any other parameter of the type that is required refuses the call with
`nx-session-item`. The function value is then called with the parameters it declares, as
`call_function` binds a function to a function type today, so `CompactRow`, which takes only `Item`,
works.

Names are what function types match by (`function-types`), and the catalog generator already knows
them. Binding by declared type looked simpler, but type parameters are erased in the image
(`TItem` reads as `object`), so the session would compare erased entries, and an `int` item beside an
`int` index couldn't be told apart.

Alternatives:

- *Binding by declared type.* Explained above.
- *The session finds the items property itself* as the element's only list property. This fails
  when a control has two.

### Decision 3: A realized item is keyed by its item value's record type

The session keys a realized item by the item *value's* runtime type. When the item is a record whose
type has a key clause, its own or inherited, the key is the type and the values of its key fields in
written order. Otherwise the key is the item's position, as a `for` without a key uses position. The
two kinds never compare equal, so a list that mixes keyed and unkeyed records keys each item by the
rule for its own type. A repeated type key fails with `nx-ir-duplicate-key`, as it does in a `for`.
A position can't repeat.

The key can't come from the element's static item type, because `ItemsSource?:TItem+` is a type
parameter that leaves no trace below type checking. So the image has to carry key clauses per record
type. An `nx-ir-format` delta adds each record declaration's key fields, as field indexes in written
order, behind a new required feature, `record-keys-v1`. The compiler writes them, and readers
validate them.

Realizing an item whose key matches a realized item returns that realized item when its index is
also the same. When the index differs, two items share a key, and the call refuses with
`nx-ir-duplicate-key`.

When the items property changes and the element has realized items, the session evaluates every
item's key (one `key` event each, charged as a row key is), matches realized items by key, writes
the item and index cells of each kept realized item, writes `ITEM_INDEX` for each changed index, and
releases realized items whose key is gone. When the template property changes to another function,
every realized item of it is built again in place, with the same id and no state, as a different
component at a place starts over. When the element leaves the tree, its realized items are released
before the `FREE` that releases it.

Keyed realized items keep a component's state when its item moves. Today the player loses every
realized item's state whenever the items change at all.

Alternatives:

- *A key node that the compiler writes at the element for the items property.* This needs a new IR
  operand per property and still has no type to read a key clause from, since `TItem` is erased.
- *Index keys only.* Simpler, but state jumps to another item after an insert.

### Decision 4: Three ops, stream version `2`, and where realized items go in a batch

| Code | Op | Operand | Then |
| --- | --- | --- | --- |
| 11 | `ITEM_REALIZE` | template field | element node, realized item, index, value |
| 12 | `ITEM_INDEX` | `0` | realized item, index |
| 13 | `ITEM_RELEASE` | `0` | realized item |

`10` is `DISPATCH` in dispatch batches, so the realized-item ops start at `11` so that one code
never has two meanings.

`ITEM_REALIZE` places a value as a realized item's content. A new id realizes the realized item, and
a realized id replaces its content, as `ROOT` does. `ITEM_RELEASE` detaches the content and forgets
the id. A realized item's content is one placement, like the root. It is not one of the element's
fields, so the element's value doesn't change when a realized item is realized.

A flush visits the realized items of a template instance's elements after all of that instance's
computations and content, in ascending realized item id among that instance's items, whichever
element each belongs to. A realized item nested in another realized item's content is visited inside
it. One position for each instance is simpler than one for each element, and matching still runs
after the hole that writes the items field. A realized item's ops follow the same rules as the
root's: creation ops first, then one `ITEM_REALIZE` that writes its content whole whenever the item
is realized, was rebuilt, failed, or an item of its content was added, removed, replaced or moved.
After the last visit come every `ITEM_INDEX`, in visit order, then every `ITEM_RELEASE`, with a
realized item's nested realized items before it and siblings in ascending id, and then the `FREE`s.
Releasing, failing or rebuilding a realized item first releases the realized items nested in its
content, innermost first.

A realized item's node runs are taken when `realize_item` builds its instances, as the engine takes
runs at instance creation anywhere. Tokens, strings, types and templates are numbered when the flush
writes the ops. One rule covers every run taken for content that is never written (a realized item
released before a flush, a realized item that fails mid-visit or fails again after healing, a nested
realized item released before its first `ITEM_REALIZE`): the run is released at the next successful
flush or reset, whether or not it writes a batch, as the engine releases freed runs today. A failed
call restores the whole allocator, high-water mark included, with the rest of the session.

Realized item ids are given out by the session when `realize_item` is called: the lowest id that is
not realized, not waiting for its realization to be written, and not released since the last
successful flush or reset. A flush that has nothing to write is such a flush, so an id realized and
released before it is free again after it. The host never saw that id. An id that a failed flush
discards becomes free again. A host doesn't check the allocation rule. It only refuses a realization
of an id that is already realized.

The header's version becomes `2`. There is no compatibility to keep.

Alternatives:

- *A reserved field on the element holding its realized items.* The element's value would change
  whenever an item is realized, and every host reading values would see realized items that
  aren't part of the program's output.
- *Codes 10–12, with codes counted per direction.* This works, but it invites a wrong error message
  in a tool that dumps batches.

### Decision 5: Realizing evaluates now, and a realized item that fails later is emptied

`realize_item` evaluates the template in its own call. It evaluates against the session as the last
flush left it, the same as a handler between flushes: override cells, stamps, prop cells and
captures as computed then, and state and root values live. It has its own fuel, and checks the stack
budget, the component and instance depths and `max_live_nodes` itself. A failure returns the
diagnostic and changes nothing, so the host leaves that one realized item empty. The realized item
is an input until the next flush. A flush that fails for another reason discards it, along with the
other inputs, as `DiscardedInput::Item`. The player realizes such a realized item again the next
time DrawnUI binds it.

A realized item that fails *after* it was realized is isolated too. When a computation inside a
realized item fails during a flush, the realized item is *failed*: its content and instances are
dropped, an `ITEM_REALIZE` writes `empty` as its content, it stays realized, and the rest of the
flush commits. The flush's realized item failures, each a realized item id and its diagnostic, can
be read after the flush: `item_failures()` in Rust, `nx_session_item_failures` in C, and
`itemFailures()` on the wasm session. The guards that bound the whole call (`maxFuel`, `maxLiveNodes`,
`maxBatchCells`) still fail the flush, because the realized item isn't the only thing that used them
up.

Failing a realized item discards the state of the components in its content, as an error boundary
that remounts its content does. A failed realized item is still a tracked computation. Its record
holds exactly its item cell, its index cell and the environment of its position, and a flush builds
it again, with fresh state, when:

- its item or index cell changes (matching writes a failed item's cells like any other's, and writes
  an item the parameter does not admit before failing the item);
- its template field holds another function;
- any override or root environment value of its position changes, whether or not the template read
  it.

A host can also release the item and realize it again. A change of state can't be the trigger, since
the state is gone: a row that fails after a tap stays empty until one of the above happens. A rebuild
that fails again writes no op (the host already holds the item empty) and is reported again. The
rule is wider than "what the template read", which costs fuel on a rebuild that fails again, and it
is exact so that a second runtime gives the same counts.

The rebuild model builds every realized item fresh at every build. A fresh build of an item whose
failure dropped a component's state would succeed where the session waits, so the model has to know
that the item waits, and it must not take the session's word for it. When such an item fails, the
session stores what it had from outside its content (the item cell's value, the index when a
parameter takes it, the template function, the override entries of its position and the root
values). The model holds the item empty only while its own build finds the same values, and builds
it otherwise, so a trigger the session misses is a mismatch. The `Shaded` script changes an override
above a failed item that held a component. `ir_session_stress` counts the item
failures it meets, and the `Fragile` script covers a failure caused by state.

`release_item` is an input and evaluates nothing. Realizing a key whose release is waiting realizes
a new realized item with fresh state.

Alternative: *a later failure fails the flush.* This breaks the fiddle's promise that a template that
fails for one item leaves the rest of the drawing standing. One bad item would block every update.

### Decision 6: Limits, environment and handlers in realized items

A realized item's component and instance depths continue from its element's, the same as the
player's realized items continue the list's nesting today. Its nodes count toward `max_live_nodes`.

A realized item's position has its element's environment. Markup in the template sees that
environment, plus any `provide` blocks in the template's own body around it. A handler written in
the template body, outside any component, belongs to no instance, like a root handler: what it
returns is a host effect with no component name. It runs in the environment of the element's
position, as the last flush left it. When it carries the environment flag, its computation reads
that position's override cells, so it gets a new token when they change. A handler inside a
component in the realized item belongs to that component, as anywhere.

### Decision 7: Reset releases every realized item

`reset` brings the tree up to date, releases every realized item, discarding its state, and writes a
reset batch with no realized item ops. Realized item ids start again from `0` in the new epoch. A
host that resets has lost its tree anyway, so it realizes again the items it shows. Keeping realized
items across a reset would mean keeping realized item ids while every other id restarts from `0`.

### Decision 8: The player keeps controls across runs by position, and applies ops within a run

Each run is a new program, so a new session from its initial state. No component or realized item
state survives an edited run. To keep controls (and scroll positions) across runs, the player
applies the new session's first batch to a `HostMirror`, reads the rendered value, and matches it by
position against its drawn controls with today's `takes` rule. This is the only place the positional
diff stays. Kept controls take the new node ids and tokens. The old session's realized items are
dropped, and the player resets DrawnUI's items, so the cells DrawnUI binds again realize
items in the new session.

Within a session the player applies ops directly. It keeps a map from node id to its `Drawn` entry,
and each entry keeps what a rebuild needs: the node's set properties, its children, and its cell hosts.

- `CREATE` and `INSTANCE` build controls.
- `SET` calls the generated setter, with an absent value meaning "back to the default".
- List ops on a container's content become child operations.
- `FREE` drops the entry.
- `ITEM_REALIZE`, `ITEM_INDEX` and `ITEM_RELEASE` drive cell hosts. After `ITEM_INDEX`, the player tells
  DrawnUI which indexes changed so it binds them again.

A control is rebuilt in place when a `SET` changes which events it binds, or whether it is templated,
because DrawnUI fixes those when it builds a control. Changing only a token rewrites the token.

Applying a batch has two halves:

1. *At flush time*, the player decodes the batch and updates its tables: node ids, tokens and
   realized items. It touches no control, so a second event in the same frame finds the fresh token.
2. *At the deferred draw*, it changes the controls.

The player resolves ids through its tables as of the last flushed batch. It tags every hook with the
session's generation, so an event from a control of an earlier program is dropped before it reaches
the session, where tokens restart from `0`. It never releases a realized item that a batch already
released.

Before each event and each realized item bind, the player clones its `Session` (cheap: the tree is
copied on write). It checks the decoded batch's nesting (`MAX_NESTING`, 128 controls, with realized
items continuing their list's depth). When the batch is too deep, it restores the clone, draws
nothing, and reports the diagnostic (a bind leaves that realized item empty), so the session never
runs ahead of the drawing. It holds an event's effects until the event's batch is taken, so a
refused event prints nothing. Components are bounded by the session's defaults (`maxComponentDepth`
100, `maxInstanceDepth` 500), which the player doesn't change.

The player keeps at most 1,000 items realized (`MAX_REALIZED_ITEMS`). Past that, it releases the
realized items bound least
recently, and their state is lost, as in any recycling list.

The player keeps a `HostMirror` beside its controls in its tests, to check after every batch that what
it drew reads back as the session's value.

Alternative: *apply each batch to `HostMirror`, read the value back, and diff by position on every
event.* This is the smallest change, but it walks the whole drawing per event, which is the cost this
phase exists to remove.

### Decision 9: The fiddle side is staged, and built against a checkout

The NX part comes first and is reviewed and merged into `feature/template-runtime`. The fiddle part is
done through Remote Control on the owner's machine, on a fiddle branch whose `Cargo.toml` names the NX
crates by path to a sibling checkout, as the fiddle's spec allows. That branch merges into the
fiddle's main only once an NX release carries the session. The fiddle's `nx` language moves its
`@nx-lang/*` pins with the same build, because the compiler now writes `record-keys-v1`, which an older
`@nx-lang/ir-runtime` refuses. `the_walk_an_event_costs` is run before
and after, against the 709 µs baseline for 65 controls.

## Cost

Measured with `cargo run --release -p nx-api --example session_bench` on one machine, so the
ratios matter more than the numbers. "Before" is the first implementation (`38adda33`). The rows
with no realized item and the "before" rows of the 2,000-item list were measured by the reviewer on
another machine.

A list of 10,000 keyed items:

| Realized | Step | Before | After |
| --- | --- | --- | --- |
| 20 | edit one item | 12.95 ms, 60,034 cells | 9.88 ms, 49 cells |
| 20 | insert at `0` | 17.26 ms, 60,268 cells | 11.2 ms, 150 cells |
| 20 | realize 20 items | 2.6 ms | 0.2 ms |
| 0 | edit one item | 9.9 ms, 60,016 cells | 11.3 ms, 31 cells |
| 0 | insert at `0` | 14.4 ms, 60,058 cells | 8.2 ms, 24 cells |

A list of 2,000 keyed items:

| Realized | Realize all | First flush | Edit one item | Insert at `0` |
| --- | --- | --- | --- | --- |
| 20, before | 0.6 ms | 0.05 ms | 2.6 ms | 3.3 ms |
| 20, after | 0.17 ms | 0.03 ms | 2.0 ms | 2.06 ms |
| 1,000, before | 84 ms | 42 ms | 44.5 ms | 103.5 ms |
| 1,000, after | 16.6 ms | 2.0 ms | 2.44 ms | 10.7 ms |
| 2,000, before | 355 ms | 167 ms | 166.5 ms | 382 ms |
| 2,000, after | 47.4 ms | 5.1 ms | 2.78 ms | 18.4 ms |

What changed:

- The live tree's tables are paged and copy-on-write, so a guard copies the pages it writes and not
  the whole tree. A visit takes a guard only when it has work, and the stream tables are undone
  from a journal.
- The session keeps an index from stream node to instance and from realized item id to slot, and
  each instance's realized items sorted by id and by key hash. `realize_item` reads the one item.
- A record type's key descriptor is looked up once for each call. Keys are compared by hash and
  then by value. Fuel is still one `key` event for each item.
- A value hole that held and holds two or more items is written with list ops.

What is left grows with the list and not with what is realized: the list expression runs again
(about one fuel unit for each item), the leaf compares the items, and matching computes every key.
That is the 2 ms of an edit on 2,000 items and the 10 ms on 10,000. An insert at `0` with every item
realized writes one `ITEM_INDEX` for each, which is the host's work too. `realize_item` also has a
fixed cost for its guard, about 20 µs at 1,000 to 2,000 realized items.

### The fiddle player, measured

`the_walk_an_event_costs`, release build, one event. The old player ran a dispatch and a pass over
its tree, then drew. The new one runs a dispatch and a flush, then draws, and its number includes
the clone of the session it takes for each event.

| Program | Controls | Old: dispatch and pass / draw | New: dispatch and flush / draw |
| --- | --- | --- | --- |
| NxControls | 65 | 153 µs / 20 µs | about 41 µs / 3 µs |
| NxSettings | 27 | 576 µs / 15 µs | about 46 µs / 3.5 µs |
| NxWelcome | 6 | 86 µs / 5 µs | about 44 µs / 4.5 µs |

Two things differ from the plan:

- Nesting counts controls only, up to 128. Components are left to the session's
  `maxComponentDepth`.
- DrawnUI's `MeasureAll` binds every row, so every item is realized. A list of 100,000 items should
  set `MeasureItemsStrategy=MeasureFirst`, as the 100,000-item test does.

The player calls `realize_item` from inside DrawnUI's layout, where less native stack is free than
at an event. A session's stack budget was fixed at `Session::start`, so the session takes a new
one between calls: `Session::set_stack_budget` and `nx_session_set_stack_budget`.

## Risks / Trade-offs

- [Items kept realized while scrolled away grow the live tree] → The player caps realized items at
  1,000 and releases the least recently bound. `realize_item` checks `max_live_nodes` itself.
- [Every item's key is evaluated on each items change while items are realized] → One `key` event per
  item, the same as a keyed `for`. Task 4.7 measures it on 10,000 items.
- [The items list is evaluated, compared and keyed whole on each change] → The cost was there
  before, and it no longer includes sending the list: a change is written with list ops. Range
  transfer is left for later and noted in `specs/future.md`.
- [A literal list of one record can't be realized on] → A field no expression sets is fixed in the
  element's template, and `realize_item` refuses it. A fiddle example needs two or more records,
  or a function that returns the list.
- [Stream version `2` breaks any host pinned to version 1] → No released host reads the stream yet.

## Migration Plan

NX first: session realized items, stream version `2`, mirrors, transports, goldens and docs, on one
PR into `feature/template-runtime`. Then the fiddle, on a branch built by path. There is nothing to
roll back in NX beyond reverting the PR. The fiddle branch is not merged until the release.

## Open Questions

- Should a realized item's ops be written by `realize_item` itself, as its own batch, so a recycling
  host can draw a realized item without a flush? The proposed answer is no: one producer of batches
  (`flush`) keeps sequence numbers simple, and the player flushes right after realizing anyway.
