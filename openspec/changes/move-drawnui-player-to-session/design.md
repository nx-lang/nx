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
- For a templated control it stores the items and template per list, compares them by value on
  every patch, and calls `call_function(template, {Item, Index})` for each cell DrawnUI binds. The
  result is rendered into a second tree that is never finished, so cell state survives recycling.
  Cells get no environment from the list's place.
- It counts controls plus components against `MAX_NESTING = 128`, and keeps the `patches`, `mounts`
  and `last_event_costs` counters its 27 headless tests read.

## Goals / Non-Goals

**Goals:**

- A host can have the session build exactly the cells it shows, in the right environment, with state
  that lasts as long as the host keeps the cell open.
- The fiddle's player runs on the session, keeps every behavior its spec promises, and shows what an
  event costs now against the 709 µs baseline.
- Cells work the same over every transport: Rust, C ABI and wasm.

**Non-Goals:**

- A lazy range of a `for` block's rows. A `for` is a block the session places itself. A host that
  wants lazy rows writes a function-valued property instead, which is what DrawnUI's catalog already
  does. The item stays in `specs/future.md`.
- Sending a large items list by range. The items property still crosses whole, once, and is diffed
  by the usual list ops afterwards.
- Templates without items (`HeaderTemplate`) or with other parameters (`FooterTemplate Count`).
  DrawnUI for Rust draws neither today. They can be added later as a cell with host-given arguments.
- The fiddle's `nx` language on the TypeScript runtime.

## Decisions

### Decision 1: A cell is an output of the session, opened by the host

`Session::open_cell(node, template, items, index)` names a placed element by its stream node id, a
function-valued property and a list-valued property by name, and an item's position. The session
evaluates the template now, holds the result as a cell under the element, and returns the cell's id.
Its ops are written by the next flush, like any other input's. From then on, the cell is ordinary
output: its holes are tracked computations, its components are instances with state, and a change
to what it reads updates it on a flush.

This is the same model as React's portals or SwiftUI's `List` with a lazy container: the framework
owns what is built, and the container decides what is visible. The difference is that the host,
not the runtime, decides visibility, because DrawnUI recycles cells by its own rules.

Alternatives:

- *A session per cell*, started on the template function. This needs no new API, but each cell
  would have its own stream, strings, epoch and limits. Its environment would have to be copied in
  by hand and kept in sync, and a change to the list's items couldn't reach it.
- *Calling the function outside the session*, as the player does today. This keeps the bug where
  cells don't get the list's environment, and leaves cell state untracked.

### Decision 2: The host names both properties; the function type binds the arguments

The host passes the template property and the items property by name, because a control can have
several of each (`DataTable` has `Rows` with `RowTemplate`, and a catalog may add more). The session
reads the template property's declared function type from the image. It binds the parameter whose
declared type is the items property's item type to the item, and an `int` parameter, when there is
one, to the index. `<function Item:TItem Index:int />` over `ItemsSource?:TItem+` binds `Item` and
`Index`. A function that declares fewer parameters (`CompactRow` with only `Item`) is called with
the ones it declares, as `call_function` does today. A function type with any other required
parameter, or where neither the item nor the index can be told apart (an `int` item with an `int`
index), refuses the call with `nx-session-cell`.

Alternatives:

- *The session finds the items property itself*, as the element's only list property whose item type
  matches. This works until a control has two, and then fails for a reason the author can't see.
- *Fixed parameter names `Item` and `Index`*. The catalog uses those names, but the language binds
  function parameters by name *and* lets a type use any name, so types are the rule that holds.
- *The host passes the arguments.* This is general, but the host would have to send the item back
  across the boundary. The session already holds it.

### Decision 3: A cell is keyed like a `for` row

A cell's key is its item's key when the item type has a key clause (`add-type-keys`), and its index
otherwise, the same as a `for` block's rows. Opening a cell whose key is already open returns the
open cell. When the items property changes, the session matches open cells by key. A matched cell is
kept, its item and index cells are written (so only what reads them runs again), and a changed index
is written as `CELL_INDEX`. A cell whose key is gone is closed in the same flush. A duplicate key
fails the flush with `nx-ir-duplicate-key`, as a `for` does. When the template property changes to
another function, every open cell of it is built again in place, with the same id and no state, as a
different component at a place starts over. When the element leaves the tree, its cells close before
it is freed.

Keyed cells mean a component in a cell keeps its state when the item moves. Today the player loses
every cell's state whenever the items change at all.

Alternative: *by index only*, as the player keys cells today. It is simpler, but state jumps to
another item after an insert.

### Decision 4: Three ops and stream version `2`

| Code | Op | Operand | Then |
| --- | --- | --- | --- |
| 10 | `CELL` | template field | element node, cell, index, value |
| 11 | `CELL_INDEX` | `0` | cell, index |
| 12 | `CELL_CLOSE` | `0` | cell |

`CELL` places a value as the content of a cell. A new id opens the cell, and an open id replaces its
content, detaching the nodes it held, as `ROOT` does. `CELL_CLOSE` detaches the cell's content and
forgets the id. Both must be followed in the same batch by `FREE` of what they detached, unless it is
placed again. A cell's content is one placement, like the root, so a node there is live. Cell ids are
their own id space: the lowest free id, freed for reuse from the next batch, like node ids of a run of
one. A cell names its element node and field, so a host can find the control it belongs to, but the
cell is not in the element's fields, so reading the element's value does not change. The ops come
after the ops that build the content's nodes, in the order the cells were opened, followed by
`CELL_INDEX` ops and then `CELL_CLOSE` ops in ascending cell id.

The header's version becomes `2`. A version-1 stream has no meaning for these codes, and with no
compatibility to keep, one version is simpler than a feature flag.

Alternatives:

- *A reserved field on the element* holding a list of cells. The element's value would then change
  whenever a cell opened, and every host reading values would see cells that aren't part of the
  program's output.
- *A separate stream per cell.* See Decision 1.

### Decision 5: Opening evaluates now, so one failing template fails alone

`open_cell` evaluates the template in its own call, under its own fuel. A template that fails returns
the diagnostic and leaves the session as it was, so the host can leave that one cell empty and
continue, which is what the fiddle promises. The opened cell is an input until the next flush: a
flush that fails later discards it with the other inputs, and lists it as `DiscardedInput::Cell`.
`close_cell` is an input and evaluates nothing.

Alternative: *build at the next flush.* This is simpler, but one bad item would then fail every flush
until the host closed the cell, and the host couldn't tell which input was at fault.

### Decision 6: Limits continue from the element

A cell's component depth and instance depth start at the element's depth, the same as the player's
cells continue the list's nesting today. Its nodes count toward `max_live_nodes`. `open_cell` charges
its own call's fuel, and a flush charges the cell's computations like any others. A handler written
in a template body, outside any component, belongs to no instance, like a handler made by the root
entrypoint: what it returns is a host effect. Its environment is the element's position, with the
overrides where the template is written.

### Decision 7: The player applies ops directly, keyed by node id

The player replaces its tree walk and positional diff with an op applier. It keeps a map from node id
to its `Drawn` entry:

- `CREATE` and `INSTANCE` build controls.
- `SET` calls the generated setter, with an absent value meaning "back to the default".
- `LIST_SPLICE`, `LIST_SET` and `LIST_MOVE` on a container's content become `add_child`,
  `replace_child`, `remove` and moves.
- `FREE` drops the entry.
- `CELL` builds or replaces a cell host's child, `CELL_INDEX` updates the player's index map, and
  `CELL_CLOSE` empties it.

A `SET` that changes which events a control binds (a handler field going between absent and present)
rebuilds the control in place, because DrawnUI fixes hooks at build time. Changing a token on a bound
event only rewrites the token. Handler tokens are values in the stream, so `rebind` goes away: a
dispatch retires a token only through the batch that replaces it. The deferred draw stays, because
no setter may touch the firing control during its own event.

The player decodes batches with `nx-value-stream` and keeps a `HostMirror` beside its controls in its
tests only, to check after every batch that what it drew reads back as the session's value.

Alternative: *apply each batch to `HostMirror`, read the whole value back, and keep the positional
diff.* This is the smallest change to the player, but it walks the whole drawing after every event,
which is the cost this phase exists to remove.

### Decision 8: The fiddle side is staged, and built against a checkout

The NX part comes first and is reviewed and merged into `feature/template-runtime`. The fiddle part is
done through Remote Control on the owner's machine, on a fiddle branch whose `Cargo.toml` names the NX
crates by path to a sibling checkout of the feature branch, as the fiddle's spec already allows. That
branch merges into the fiddle's main only once an NX release carries the session.
`the_walk_an_event_costs` is run before and after, and both numbers go in the PR, set against the 709
µs baseline for 65 controls.

## Risks / Trade-offs

- [The player keeps cells open while scrolled away, so a long scroll grows the live tree] → This is
  what the player does today with its second tree. `max_live_nodes` bounds it. A host that wants
  less memory closes cells, and loses their state, which is the same trade-off a recycling list
  makes anywhere.
- [The items list still crosses whole] → The cost was there before. Range transfer is left for later
  and noted in `specs/future.md`.
- [Type-based argument binding refuses a template whose item type is `int`] → The refusal names the
  problem. DrawnUI's catalog has no such template.
- [Stream version `2` breaks any host pinned to version 1] → No released host reads the stream yet.

## Migration Plan

NX first: session cells, stream version `2`, mirrors, transports, goldens and docs, on one PR into
`feature/template-runtime`. Then the fiddle, on a branch built by path. There is nothing to roll back
in NX beyond reverting the PR. The fiddle branch is not merged until the release.

## Open Questions

- Should a cell's ops be written by `open_cell` itself, as its own batch, so a recycling host can draw
  a cell without a flush? The proposed answer is no: one producer of batches (`flush`) keeps sequence
  numbers simple, and the player flushes right after opening anyway.
