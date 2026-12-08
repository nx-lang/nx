## Context

What a session holds today (`crates/nx-ir-runtime/src/session/`):

- `Session` (`mod.rs:293-315`) keeps two snapshots of type `Held` (`mod.rs:263-268`: root
  arguments, environment, `Live`): `now`, with every input since the last flush, and `flushed`, what
  it held after its last successful flush. Beside them: `tables: Journaled`, `inputs` (the inputs
  since the last flush), `item_failures`, `epoch`, `inbound` (the next dispatch sequence), `caches`,
  the program, the root and the options.
- `Live` is in copy-on-write pages, and also holds the batch `sequence`, the node runs, the realized
  items and their free ids, and the kept-results store (`live.rs:1-14`). Cloning a `Held` costs a
  pointer per page and an `Arc` per shared part.
- `Journaled` (`tables.rs:290-296`) holds `StreamTables`, `HandlerTable`, `Marks` and the `Journal`.
  Every write pushes a `Record` (`tables.rs:241-282`). A call's `TablesGuard` undoes to the call
  start unless committed; `fail_flush` (`mod.rs:804-811`) puts `flushed` back into `now` and undoes
  the journal to `0`; a successful flush calls `settle` (`tables.rs:353-355`), which clears the
  journal, and then `flushed = now.clone()` (`mod.rs:858-860`).
- `reset` (`mod.rs:873-912`, `Engine::reset` at `flush.rs:1779-1810`) brings the tree up to date,
  releases every realized item, restarts node ids and the batch sequence, and `Journaled::reset`
  (`tables.rs:613-636`) moves the old tables into one `Record::Reset` without a copy. It writes a
  reset batch in `epoch + 1` and sets `inbound` to `0`.
- `rebuilt` (`mod.rs:734-790`) is the rebuild model: a new session built from `Live::default()` and
  a fresh `Journaled`, with each component's state seeded by its identity path
  (`identity.rs:264-279`, read at `place.rs:2374-2382`, kept only when the state has the same
  length) and each realized item seeded again (`items.rs:194-223`, `items.rs:1590`).
- Identity paths (`identity.rs:11-37`) are made of program indexes: `Node(module, node)`,
  `Component(module, index)`, `Instance(...)`, `Hole(index)`. They are stable between two builds of
  one program, not across an edit. Template keys (`engine.rs:46`) are also program indexes
  (module, template, template node, namespace).
- The value stream has no op that frees a type or a template: only a reset drops them
  (`value-stream`, header rules). A dispatch from an older epoch is reported stale, not refused
  (`mod.rs:615-620`).
- Hosts: `nx-api` wraps each call (`crates/nx-api/src/session.rs`); the C ABI exports
  `nx_session_*` (`crates/nx-ffi/src/lib.rs`, `NX_FFI_ABI_VERSION = 16` at line 21) through
  `with_session` (line 1014), which catches panics; the wasm module exports `nx_wasm_session_*`
  (`bindings/wasm/native/src/lib.rs`, `ABI_VERSION = 14` at line 53, mirrored in
  `bindings/wasm/src/abi.ts:4`); the SDK's `NxSession` is in `bindings/wasm/src/host.ts:345-406`.

The two users:

- The DrawnUI fiddle's Rust player checks each batch's nesting before drawing it
  (`fiddle-nx-rust-language`, "A snippet cannot take the page down"). It used to clone the session
  before each event and restore the clone on refusal. #99 made a clone copy the tables whole, so it
  now restarts the session, and the visitor loses all state.
- An editor host (the fiddle's HotReload, later the playground) wants to swap a new program into the
  running session and keep state.

## Goals / Non-Goals

**Goals:**

- `reload(program)`: the new program runs, each component instance keeps its whole state where it is
  the same component at the same place with an unchanged state declaration, and the host gets one
  batch that takes it to the new output. A `resetAll` option starts every instance over.
- A failed reload leaves the session exactly as it was.
- `undo_flush()`: back out the last successful flush, reset or reload, with no copy of the tables and
  no work in proportion to the session, so the player can undo one event. Opt-in per session, so a
  host that never undoes pays nothing.
- Every host gets both calls.
- The rebuild model, the stress run and the corpus pin both.

**Non-Goals:**

- A same-epoch, incremental reload batch that keeps node ids. It needs a way to free types and
  templates in the stream (open question 1).
- Keeping realized items or their state across a reload (open question 3).
- More than one level of undo, or redo. Time travel stays a later tool.
- The TypeScript previewer (`preview-session`) and the playground's hot reload. They run on
  `@nx-lang/ir-runtime` (`runtime/typescript`), keep ticks, and replay a path when the state does not
  fit; they do not use the reactive session, so their requirements are unchanged. Decision 4's
  state rule is written so that they can adopt it later (open question 6).

## Decisions

### 1. `undo_flush` restores what a failure of the last flush would have left

**Rule.** `undo_flush` leaves the session as it would be had the last successful `flush`, `reset` or
`reload` failed instead:

- after a `flush` or a `reset`: what the session held after the flush before it, with every input
  since then discarded, those of the undone interval and those after it, listed in order as a
  failed flush lists them;
- after a `reload`: exactly what the session held just before the reload, with its old program, its
  pending inputs and its epoch, and the inputs taken since the reload listed as discarded.

**Only with `keep_undo`.** The slot is kept only when the session was started with
`SessionOptions::keep_undo` (decision 1a). Without it, `undo_flush` fails with `nx-session-undo`.

A `flush` that returned early with no input (`mod.rs:825-831`) changed nothing an undo restores (it
clears `item_failures` and the fuel only) and is not a flush to undo. A failed `flush` or `reload`
leaves the undo slot as it was: the last successful call can still be undone. A `start` cannot be
undone. After an undo there is nothing to undo until the next successful flush, reset or reload; a
second `undo_flush` fails with `nx-session-undo` and changes nothing.

**What is restored**, for a flush or reset:

| Part | After `undo_flush` |
| --- | --- |
| `now` and `flushed` (arguments, environment, `Live`) | the `Held` the session had as `flushed` before the undone call: the tree, cells, records, kept results, revision counter, realized items and their free ids, node runs, live node count |
| batch `sequence` (in `Live`) | the value before the undone call, so the next batch carries the number of the batch the host discarded |
| stream and handler tables | the journal undone to the start of the undone interval: strings and counts, types, templates, `next_string`, tokens and `next_token`, held handlers, the handle free and released lists |
| marks | empty, as after any successful flush |
| journal | empty |
| `inputs` | empty; they are returned as discarded |
| `item_failures` | the list the flush before the undone one left |
| `epoch`, `inbound` | unchanged for an undone `flush`: a dispatch batch the session took stays taken, as after a failed flush. For an undone `reset` or `reload`, both go back to what they were just before it, since the host never applied the new epoch |
| `caches` | unchanged: they hold only what the program gives |
| fuel, metered counts | unchanged: the undone call ran, and its counts stay reported (decision 8a) |

For a reload, every part above comes back whole from the slot (decision 2).

**How the host stays in step.** The host must not have applied the batch it undoes. It drops the
batch, keeps its mirror as it was, drops the realized item ids listed as discarded (as after a failed
flush), and goes on: the next batch carries the sequence the dropped one had, and every id in it is
valid for a mirror that applied the batch before it. The effects of a discarded dispatch stay
returned, as after a failed flush; the player holds an event's effects until the event's batch is
taken, so it never prints them. A host that did apply the batch can still recover with `reset`
after the undo, as a host that lost its tree does.

**What it keeps to do this.** Today the session keeps one rollback point: `flushed` plus the journal
since it. To undo one flush it keeps one more, and moves rather than copies:

- The undo slot. On a successful `flush` or `reset`, the old `flushed` is moved into
  `Undo::Flush { reset, held, inputs, item_failures, epoch, inbound }` instead of being dropped by
  `flushed = now.clone()`. `reset: bool` says which call filled it, so the undo knows whether to
  restore `epoch` and `inbound` (comparing epochs would fail at the top, since `reset` saturates,
  `mod.rs:876`). `inputs` is moved too, instead of cleared. On a successful reload, the
  whole previous session state is moved in (decision 2). The slot is one `Option<Undo>`.
- The journal keeps two segments: the records of the last flush interval (the inputs before the last
  flush and the flush itself) and the records since. `Journaled` gains a `settled: usize`, the
  length of the first segment. `settle` drops the first segment and sets `settled` to the journal's
  length, where today it clears everything. `undo_all`, used by `fail_flush`, undoes to `settled`
  instead of `0`. `undo_flush` undoes to `0` and sets `settled` to `0`. Records keep their indexes;
  guards and the item guard record lengths as today, and all of them are above `settled`.
- A first build has nothing to undo, so `start`, `rebuilt` and the reload's new tables *clear* the
  journal (no records, `settled` `0`) where they call `settle` today (`mod.rs:388`, `mod.rs:761`);
  settling would keep the whole first build's journal, one record per table entry, as a segment no
  call can undo. A session without `keep_undo` clears on every flush, as today.

**Cost.** No call copies more than today: a flush moves the old `flushed` into the slot rather
than dropping it, and drains the older journal segment rather than the whole journal. What changes
is memory held until the next successful flush, reset or reload, and it is not small:

- `Live` is not all pages. Every flush keeps results and so copies the kept-results store whole
  (`mod.rs:86-93`, `live.rs:656-661`; the store is plain maps over every kept variant,
  `kept.rs:91-111`), and a call copies the slot free list, the free item ids and the node runs on
  their first write (`live.rs:11-14`). Today the old copies die at `flushed = now.clone()`
  (`mod.rs:860`). In the slot they live on, so a session holds a second kept-results store, free
  lists and node runs, in proportion to the session, not to the event;
- the pages of `Live` the last interval wrote, now held by two snapshots;
- the journal records of one more interval: one per table entry written and per mark set or
  cleared. After a reset, the `Record::Reset` holds the old tables whole for one interval;
- the `Release` and `Remove` records keep handlers and strings alive one interval longer;
- after a reload, the whole old session (program, caches, tree, tables) until the next successful
  flush, reset or reload. A flush with no input does not replace the slot, so a page that reloads
  and then sits idle holds two programs.

### 1a. The slot is opt-in: `SessionOptions::keep_undo`, off by default

Because that cost is per session on every host, and most hosts never call `undo_flush`, the slot is
kept only when the session is started with `keep_undo: true`. With it off (the default), `settle`
clears the journal as today, the old `flushed` is dropped as today, a reload keeps nothing of the
old session, and `undo_flush` fails with `nx-session-undo`. Production sessions pay nothing. The
option is one flag read where the slot is filled, in `flush`, `reset` and `reload`, and by `settle`.
Hosts set it at start: `keepUndo` in the C and wasm start request's `options`, `keepUndo` in the
SDK's `startSession` options. The fiddle's player turns it on. Task 1.6 measures the slot's memory
with the kept store, free lists and runs counted, on a session with many kept results as well as the
large-tables case, and records it here. **`Session: Clone`** copies the slot with everything else.
The rebuild model starts with no slot. *Why not snapshot the tables?* That is the copy #99 removed.
The journal already holds how to undo each write; keeping one more segment of it is the cheapest
rollback the tables have.

**Measured (task 1.6).** `cargo run --release -p nx-api --example session_bench -- --undo <rows>
301`, with a counting allocator around the session and a host mirror, after 301 taps and flushes:

| Case | Without `keep_undo` | With `keep_undo` | Slot | `undo_flush` |
| --- | --- | --- | --- | --- |
| Large tables, 1,000 rows | 4,428,432 B | 4,435,349 B | +6,917 B (+0.2%) | 5.8 µs |
| Large tables, 5,000 rows | | | +8,293 B (+0.0%) | 9.6 µs |
| 1,000 kept results | 2,379,785 B | 2,990,521 B | +610,736 B (+25.7%) | 55 µs |
| 5,000 kept results | 11,145,241 B | 13,801,289 B | +2,656,048 B (+23.8%) | 0.52 ms |

So the slot is small where the tables are large and the tree is pages, and about a quarter of the
session where it holds many kept results, since the kept-results store is copied whole by each
flush and the slot keeps the copy before. A flush costs the same with and without the slot (the
flush moves what it would have dropped). The time of `undo_flush` on the kept-results cases is the
drop of the store the undone flush wrote, so it grows with the store, not with the event. The
counted test pins that a dispatch, flush and `undo_flush` copy no table entry, and that the undo
itself copies nothing at all.

### 2. `reload` builds the new session aside, as `rebuilt` does, and swaps it in

`reload(program)` runs a build like `rebuilt` (`mod.rs:734-790`), over the new program:

1. Check the root arguments and root environment values against the new program as `start` does.
   The root keeps its name; a program whose entry module lacks it fails.
2. Bring the tree up to date first, as `reset` does: run `engine.update` under the *old* program on
   a copy of `now`, with a guard that is never committed, and write no batch. An input writes cells
   and marks and runs no hole (`flush.rs:74-94`), so without this the reload paths would count the
   instances of the last flush, and a pending input that removes an instance (`if a { <C/> } <C/>`
   with `a` set to false) would shift the ordinals and hand the wrong state on. The copy and its
   table writes are dropped after the seeds are taken, so the session and what `undo_flush`
   restores stay as they are. If that update fails (the old program may hold the bug the edit
   fixes), the reload does not fail: it takes the seeds from `now` as it stands, which is right
   except for instances a pending input would have added or removed. Then take the seeds: each
   component instance's state, with its component's state declaration, by its *reload path*
   (decision 3), leaving out everything under a realized item (decision 7). With `reset_all`, take
   none and skip the update.
3. Build into `Live::default()`, a fresh `Journaled` and `Engine::caches(new program)`, with tracking
   on and keeping on as `start` does, each component instance seeded by decision 4.
4. Encode the first batch as a reset batch in `epoch + 1`, sequence `0`.
5. Only now, with nothing left that can fail, swap: with `keep_undo`, move the old program, caches,
   `now`, `flushed`, `tables`, `inputs`, `item_failures`, `epoch`, `inbound` and reload report into
   `Undo::Reload(Box<...>)`; without it, drop them. Put the new ones in. `flushed` is the new `now`,
   `inputs` empty, `epoch + 1`, `inbound` `0`, and the new journal is cleared, not settled.

Steps 1 to 4 touch no field of the session (the step-2 update works on a copy under an uncommitted
guard), so a failure leaves it exactly as it was, and so does a panic in the Rust API and the C ABI,
which catches it (`crates/nx-ffi/src/lib.rs:1030-1033`). The wasm module does not catch panics: on
`wasm32-wasip1` a panic traps and ends the instance (`bindings/wasm/native/src/lib.rs:9-10`), as for
every other call. Step 5 is moves only.

**Why a reset batch.** It is the batch every host already applies, it needs no wire change, and it
answers the table question with what exists:

- The new program's types and templates are other entries: template keys are program indexes
  (`engine.rs:46`), so an old id can't stand for a new template. A reset restarts the type, template,
  string and token ids from `0`, so the new tables carry only what the new tree uses.
- Stale entries are freed by construction: the host drops every table at a reset batch (`value-stream`
  header rules), and the session drops the old `Journaled` when the slot is next replaced.
- Old handler tokens all go stale with the old epoch (decision 6).

The cost is a full build and a full batch, as `start` costs, on each reload. For an edit that is the
expected price. What a host loses is node identity: the mirror is rebuilt. The fiddle's player
already matches a new first batch against its drawn controls by position and keeps scroll positions
(`fiddle-nx-rust-language`, "The player stays loaded across runs"), so it applies a reload batch the
same way. A same-epoch reload that keeps node ids is open question 1.

**The report.** `reload` returns `Reloaded { batch, report }`, with
`ReloadReport { all: bool, changed, below, unmatched }`. Each list entry is an object, so hosts need
no parsing:

```json
{ "component": "TodoList", "module": "app/todo", "path": "Page#0/TodoList[\"a\"]#0" }
```

`component` is the declared name, `module` the identity of the declaring module, and `path` the
reload path written out: each step is the component's name, then the keys of its step, if any, in
brackets, comma-separated and outermost first, each written by `identity::signature`, then `#` and
the ordinal; steps are joined by `/`, from the root's component down. A name declared in two modules
is written `module::Name` in the path; otherwise the module is left out of the path.

- `changed`: matched instances that held state (a state field in the old or the new declaration,
  so a stateless component that gains state is listed) and whose state
  declaration changed or whose kept value failed the value check (decision 4). These are the roots
  of the resets.
- `below`: matched instances that held state, below an instance in `changed` or `below`, reset only
  for that reason.
- `unmatched`: old instances that held state that no new instance took (renamed, moved to another
  parent, removed).

Instances with no state, instances new in this program, and instances under realized items
(decision 7) are never listed. `changed` and `below` are in the new build's tree order, `unmatched`
in the old tree's. With `reset_all`, `all` is `true` and the lists are empty. Separating `changed`
from `below` is free: the build carries a "reset above" flag down the placement. A host can show a
quiet note such as "Reset: TodoList" from the `component` of each `changed` entry.

The report is part of the session's state: `nx_session_reload_report` answers for the last successful
reload, and an undone reload restores the report the session held before it (none, before any
reload), with the rest of the old state. The C and wasm ABIs return the batch as the payload, as
`flush` does, and give the report through `nx_session_reload_report` /
`nx_wasm_session_reload_report` as JSON, like `nx_session_item_failures`.

### 3. A component instance is matched by its component and its place among instances

The identity path of `identity.rs` uses program indexes, so it can't match across programs. Reload
uses a *reload path*: from the root, one step per component instance that encloses the instance,
ending with the instance itself. A step is:

- the component's qualified name: its module's identity and its declared name (`live.rs:162-179`
  holds `module`, `name`);
- the keys of every keyed `for` row between the enclosing instance and this one, outermost first
  (the live tree has each row's key, `Row::key` at `live.rs:281-287`, and the identity path already
  walks them, `identity.rs:170-186`). Keys are compared and written by `identity::signature`, not by
  `written`, which prints an int `1` and a float `1.0` alike and a union case without its union
  (`identity.rs:51-83`);
- an ordinal: how many instances of the same component, with the same key list, come before it
  under the same enclosing instance, in tree order.

With nested keyed loops (outer keyed `a1`, `a2`, inner keyed `b1`, `b2`), the four instances have key
lists `[a1, b1]`, `[a1, b2]`, `[a2, b1]`, `[a2, b2]`, so reordering the outer rows moves each state
with its row.

So an instance is matched when its component's name is the same, its parent instance kept its path,
and it is still the n-th of its kind (or the one with its keys) inside that parent. Elements, `if`
branches and unkeyed rows between two instances do not count, only the order of instances of that
component. Whether a matched instance keeps its state is decision 4. A component renamed or moved
to another module is another component, and starts over. Two old instances can't claim one new
one: the ordinal makes paths unique.

This is the same idea as React's: type and position, or key. It differs in what "position" is.
React matches by the element's position in its parent's rendered children, so wrapping a component
in a new `<div>` remounts it. That is a side effect of React's reconciliation, not something Fast
Refresh intends. Here, only instances of the same component under the same parent count, so
wrapping, adding an element beside it, or moving it into an `if` keeps its state, on purpose; the
docs say so. Inserting a second instance of the same component before it shifts the ordinal, as
inserting before an unkeyed child does in React.

### 4. State is kept per component, and a reset takes the subtree with it

**Rule.** A matched instance keeps its whole state when its component's state declaration is
unchanged: the same field names, each with the same declared type. Otherwise the instance starts
from its initial state, and so does every component instance below it in the tree, whatever their
own declarations. Every other instance keeps its state. With `reset_all`, every instance starts
over.

- **Same declared type** is checked in two parts, because a declaration does not name every type a
  value may have:
  1. *Statically, by structure.* The two field types are compared entry by entry in image form
     (`docs/nx-ir-format.md`, type table): primitives by name, `seq` by occurrence, function types by
     their parameters and result, constrained types by base and bounds, and a nominal entry by the
     qualified name of the record or union it names and that declaration's structure in turn: its
     fields (names, types, required and content flags, in order, since records are addressed by
     index), its abstract bases, its cases, its key fields. Every reachable named declaration is
     compared, including every record or case that extends an abstract record the type reaches, in
     any linked module (`normalize.rs:358-370`, `resolve_subtype` at `normalize.rs:507`): a field
     typed `Entity` can hold a `User`, and the declaration of `Entity` does not name `User`. Cycles
     are compared once. Aliases need no rule: the compiler resolves an alias in a field type before
     it emits the type (`build_type_ref_resolving_aliases`, `crates/nx-codegen/src/builder.rs:3757-3768`),
     so `type Count = int` changed to `string` shows as a changed primitive. A corpus twin pins this.
  2. *At reload, by value.* What a declaration can't bound, `object` fields and any record or case
     reached through one, is checked on the kept value: each value is normalized against the new
     declared type as a prop is at a component's boundary, and the declaration of every record and
     case the value holds, by its `$type`, is compared across the two programs as in part 1. If any
     value fails, the component resets, as for a changed declaration.

  A record type that gains a field is a change: an old value would not fit it.
- **Order does not matter.** The runtime holds state as a vector in declaration order
  (`Component::state`, `live.rs:171`), but the seed is mapped to the new order by name, so
  reordering fields is not a change. Nothing in the engine reads state by old position.
- **No program values.** A state value holding a function, handler or component descriptor names the
  old program, so an instance whose state holds one resets, as a changed declaration does.
- **Subtree.** A child may have initialized its state from the parent's state or props. Keeping the
  child's state under a reset parent could leave it out of step with what the parent now passes
  down, so the child resets too, as a React remount resets the whole subtree. A subtree reset is a
  property of the build: once an instance resets, the seeds of every instance below it are ignored.
- Initializers run for every field, as today's seeding does (`place.rs:2360-2382`), and a kept
  state replaces the initialized one whole.

**Why per component.** The fields of one component usually hold invariants together: `items` and
`selectedIndex`, `step` and `answers`. Keeping some fields and initializing others can make a
combination the code could never reach. Flutter's hot reload shows the confusion: a field added to a
`State` is not initialized, because the old state object is kept. Resetting the whole app on every
edit, as Elm's reload does when the model changes, throws away navigation and half-filled forms,
which defeats hot reload. React Fast Refresh and Compose Live Edit both keep or reset state per
component, and so does this.

**`reset_all`.** For when kept state gets in the way, a reload can start every instance over: React's
`// @refresh reset` for a file, or Flutter's hot restart. It is an option on the call in every host
(decision 9), not a directive in the source.

### 5. Arguments, environment and keyed lists

- **Root arguments and root environment values** stay as the host last set them, including ones not
  yet flushed, and are checked against the new program as `start` checks them. A value the new
  program refuses fails the reload (open question 5 asks about passing new ones with the reload).
- **Environment values computed by the program** (defaults, `provide` blocks) are computed again by
  the new build. Nothing of them carries over but the host's values.
- **Keyed lists**: a component in a keyed row is matched through the keys of every keyed row above
  it up to its enclosing instance (decision 3), so rows that moved keep their state, nested loops
  included. Rows of a `for` with no key match by the ordinal, as in React.

### 6. Handler tokens go stale with the epoch

A reload batch is a reset batch, so the new tree's handlers get new tokens from `0` in `epoch + 1`.
A dispatch batch from the old epoch is reported stale, all its tokens in `Dispatched::stale`, and runs
nothing, as the existing epoch check does (`mod.rs:615-620`); it is not refused. Remapping tokens to
"the same handler" in the new program is not done: the handler's code and captures may have changed,
and a host that applied the reload batch has the new tokens. After an undone reload, the old epoch
and tokens are the session's again, so a dispatch the host made against them runs.

### 7. Realized items are released, as by a reset

A reload releases every realized item and discards its state, and the reload batch holds no
realized-item op, exactly as `reset` does. Everything under a realized item is left out of the
reload: of the seeds, of the ordinals (an instance in an item would otherwise count among the
instances of its component under its enclosing instance outside the item, and shift or take the
place of one outside it), and of the report (otherwise every stateful row of a virtualized list
would land in `unmatched` on every reload). `Live::states` walks those slots today
(`identity.rs:264-279`, `Step::Realized` at `identity.rs:187`); the reload's walk stops at a realized
item. This follows the reset rule (`reactive-runtime`, and decision 7 of
`move-drawnui-player-to-session`). Realized item ids start again from `0`. The host realizes again
the items it shows, as after any reset; the fiddle's player already does this across runs. Item
seeds name elements by program indexes and stream node ids, which both change, so carrying item
state needs its own matching (open question 3). After an undone reload, the old realized items are
the session's again, with their ids.

### 8. Failure, panics and limits

- **Reload.** Everything that can fail runs before the swap (decision 2): checking arguments and
  environment, the build with its fuel, depth, node and stack limits, the item seeding, and encoding
  with `max_batch_cells`. A failure returns the runtime's diagnostics and leaves every field as it
  was, including the undo slot and pending inputs: unlike a failed flush, a failed reload discards
  nothing. `probe::panic_point()` and `probe::panic_after_writes(n)` (from #99) cover a panic at the
  start and after each journaled write of the new build.
- **Undo.** `undo_flush` runs no evaluation and checks nothing the host gave, so it fails only with
  nothing to undo. Its work is the journal undo (which #99's tests already cover for a failed flush)
  and moves. A `probe::panic_point()` at its start, before any change, is tested to leave the
  session as it was.

### 8a. Metered counts across a program swap

The metered report names each counted site from `self.program` when the report is taken
(`mod.rs:987-989`, `meter.rs:358-380`), and a site is a module and declaration or node index. So
whenever the session's program changes, by a reload or by an undone reload, the counts not yet taken
are first named with the program they were counted under, and kept as named lines that the next
`take_meter_report` merges in. A reload adds one `flushes` entry, as `reset` does, counted under the
new program. An undone call's counts stay. The script runner takes the report at each step, so the
goldens see none of this; the metered requirement gets the sentence as a MODIFIED delta.

### 9. Hosts

| Host | Reload | Undo |
| --- | --- | --- |
| Rust | `Session::reload(&Program, ReloadOptions { reset_all }) -> Result<Reloaded>` | `Session::undo_flush() -> Result<Vec<DiscardedInput>>` |
| `nx-api` | `session_reload(session, &ProgramArtifact, ReloadOptions)` | `session_undo_flush(session)` |
| C ABI | `nx_session_reload(handle, program_artifact_ptr, flags, out_buffer)`, `flags` bit 0 `NX_RELOAD_RESET_ALL`, other bits `0`: the reset batch, or diagnostics; `nx_session_reload_report(handle, out_buffer)`: `{ "all", "changed", "below", "unmatched" }` | `nx_session_undo_flush(handle, out_buffer)`: a JSON array of the discarded inputs, written as a failed flush's note writes them (`"dispatch 3"`, `"realizeItem 2"`, ...), or diagnostics |
| wasm | `nx_wasm_session_reload(handle, program, flags)`, `nx_wasm_session_reload_report(handle)` | `nx_wasm_session_undo_flush(handle)` |
| SDK | `NxSession.reload(program: NxProgramArtifact, options?: { resetAll?: boolean }): { batch: Uint8Array; report: NxReloadReport }` | `NxSession.undoFlush(): string[]` |

Keeping the undo slot is a start option on every host (decision 1a): `SessionOptions::keep_undo` in
Rust and `nx-api`, `"keepUndo": true` in the `options` of the C and wasm start request, and
`keepUndo` in the SDK's `startSession` options. All default to off.

The C ABI version goes from `16` to `17`, the wasm ABI from `14` to `15` (`native/src/lib.rs` and
`abi.ts` together). The session copies what it needs of the new artifact, as `start` does, so the
artifact may be freed after the call. `bindings/c/nx.h` is generated again. The .NET binding refuses
any other C ABI version at load (`bindings/dotnet/src/NxLang.Sdk/Interop/NxNativeLibrary.cs:16`,
`:53-56`), so its `SupportedAbiVersion` goes to `17` with it; it wraps none of the new exports.

### 10. Tests

- **Rebuild model.** The model is `Session::rebuilt` (`mod.rs:734-790`), called on the session under
  test at each check (`tests/common/model.rs:65-74`, `tests/session_scripts.rs`,
  `tests/session_stress.rs:116`). It holds nothing between steps and takes its seeds from the
  session's own state and program. So after a `reload` or an `undoFlush` step the session is checked
  against `rebuilt()` as after any step: that checks the reload batch and the undone session agree
  with the state they hold, not which state a reload kept. The per-component rule itself is pinned
  by the hand-written tests (task 2.5) and the goldens' reports, plus two oracles in the stress run.
- **Stress oracles** (`tests/session_stress.rs`, which draws `flush` and `reset` at `:232-257`):
  (a) draw `reload` with the same program and no option, compared against a reference with the
  same inputs: take a clone and `flush` it. If that flush fails, skip the comparison and require
  only that the reload does not panic and the session passes `check` (a failed update makes the
  reload fall back to stale seeds, where `reset` would fail). Otherwise let *holders* be the
  instances outside realized items whose state holds a handler or function; they fail the value
  check. The report's `changed` must be exactly the holders, `below` exactly the stateful instances
  under them, and `unmatched` empty; every other instance outside realized items must hold the
  flushed clone's state; and when there are no holders, the reload batch must read what the clone's
  `reset` batch reads. (b) with `keep_undo`, draw
  `undo_flush` after a random flush or reset: `states()`, the tables and the marks must equal a clone
  taken at the earlier flush, and the old mirror, which never applied the undone batch, must pass
  `check` against `rebuilt()`.
- **Corpus.** A few corpus programs gain an edited twin (`<program>.v2`), and scripts reload between
  them: a label changed (all state kept); a state field added, removed, renamed, retyped and
  reordered (reordered keeps, the others reset); a record type a state field names gaining a field;
  a parent whose declaration changed, so its children reset though theirs did not, beside an
  unchanged sibling component that keeps its state; a component renamed; an instance wrapped in an
  element; a second instance inserted before; keyed rows reordered then reloaded; `resetAll` on an
  unchanged program; a root argument the new program refuses; a reload with pending inputs; a
  dispatch from the old epoch after a reload; a pending input that removes an instance before a
  reload; nested keyed loops reordered; a derived record of an abstract record that gains a field;
  an `object` field holding a record that changes; an alias whose target changes; a templated list
  with stateful realized rows (empty report); and an undone reload followed by a dispatch. The
  goldens pin the batches and the reports.
- **Undone batches in `.nxcs`.** The undone batch stays in `<script>.nxcs`, since it is bytes a
  second runtime must reproduce, and its step is recorded with `"undone": true` in the expected
  file. Two suites replay each `.nxcs` into one mirror or applier
  (`packages/value-stream/test/goldens.test.ts:93-112`, `packages/web/test/goldens.test.ts:76-92`).
  Neither applies an undone batch to the mirror or applier it goes on with, since the next batch
  reuses its sequence number: the value-stream suite may apply it to a copy of its mirror; the web
  suite, whose `DomApplier` cannot be copied, reads the expected file and skips it.
  `crates/nx-value-stream/tests/goldens.rs:547-565` applies no session batch and needs nothing. A
  reload batch needs nothing: it is a reset batch, and the same mirror takes it
  (`packages/value-stream/src/mirror.ts:836-864`).
- **Rollback.** A failed reload (build error, limit, refused batch size) and a panicking reload at
  several `n` leave the session equal to a clone taken before (tables, journal, marks, slot, epoch,
  `inbound`, pending inputs), and a later flush matches the rebuild model. `undo_flush` after a
  flush with realized items, a reset, a reload and a failed flush, then a flush and a dispatch, match
  the model; a second undo fails; `undo_flush` leaves the tables equal to a clone taken before the
  undone call.
- **Counted.** #99's counted test gains a dispatch, flush and `undo_flush` round that copies no table
  entry.

### 11. Same as React Fast Refresh, and different

Same: an edit swaps code in a running app; state is kept or reset per component; a component keeps
its state when it is the same component at the same place, by key where there is one; a renamed
component, or one whose state changed shape, starts over with its whole subtree, as a remount does;
a reset-all escape hatch exists; an edit that fails to build changes nothing.

Different, for the docs to call out:

- "Same shape" is the state declaration's names and types, not the order and kinds of hooks.
  Reordering fields keeps state; React resets on reordered hooks.
- "Position" counts instances of the same component under the same parent, not element positions, so
  wrapping a component in a new element keeps its state (decision 3). In React that remount is a
  side effect of reconciliation, not intent.
- Reset-all is an option on the reload call, not a `// @refresh reset` comment in a file.
- The report says which components reset and why; React resets silently.
- The host gets a reset batch: its mirror is rebuilt, and host-side state that the NX state does not
  hold (focus, scroll) survives only where the host matches its views itself, as the fiddle does.
- Realized items, the virtualized rows, start over.
- The whole program reloads, not one module.
- A host can undo the last flush or reload with `undo_flush`; React has no such call.

## Deviations

What the implementation does differently from the plan above, each the simplest fix found.

1. **Which values reset an instance.** Decision 4 names a function, a handler and a component
   descriptor. The value check also fails for markup a state field holds (a `$content` record or a
   fragment), which is the old program's code as much as a function is, and for a record or union
   case whose type neither program declares (an undeclared element such as `<b />` kept in an
   `object` field), of which nothing says what it holds. The stress oracle of task 3.4 counts the
   same set as holders.
2. **The value check under a reset ancestor.** An instance below a reset one is listed in `below`,
   unless its own declaration changed or its own values fail the check: then it is in `changed`.
   The check is evaluated there too, so the report does not depend on what stands above.
3. **The merged meter report (decision 8a).** `take_meter_report` after a program swap gives the
   earlier program's site lines first and the current program's after, each in its own sorted
   order. They are not merged into one sorted list, since the two programs' indexes do not name
   the same things. The counts of the update a reload runs first under the old program are
   dropped with that copy.
4. **One corpus pair.** Task 3.2 asked for `<program>.v2` twins. There is one pair, `hot-reload`
   and `hot-reload.v2`, with one root for each kind of edit, so the cases share their external
   components and one manifest entry. Scripts beyond a root's own are named
   `main.nx--Labeled.<variant>.json`.
5. **Script steps.** A `reload` step's body is the program's name or `{ "program", "resetAll" }`.
   A `dispatch` step takes `"epoch": "before"` to send a batch from the epoch before a reload,
   which the stale-token scenario needs.
6. **Test accessors.** `Session::pending_inputs`, `holds_the_tables_of` and `reload_instances` are
   public and hidden from the docs, for the stress test and the script runner, which are
   integration tests. `PartialEq for Journaled` is compiled outside tests for the second.
7. **An undone reload's journal.** The session put back keeps the journal it had, with its first
   segment, but no slot: `undo_flush` undoes one call, so the flush before the reload cannot be
   undone after it.
8. **A debug assertion removed (found by the stress test, present since #99).** The encoder
   asserted that no op of a batch names a handler the session let go of. An item realized and then
   updated before one flush writes exactly that: the op that builds the item names the handler the
   update released, and a later op of the same batch writes the handler that took its place. The
   stream was right (the host ends with live tokens) and a release build wrote it; only the debug
   assertion refused it. It is gone, and `an_item_realized_and_updated_in_one_flush_holds_live_handlers`
   pins the outcome.
9. **A panic in reload at the C ABI.** Task 4.2 asked for an FFI test of a panicking reload. The
   runtime's panic probes are private to its crate, so the FFI tests cannot raise one; the
   runtime's own tests cover a reload that panics at the panic point and after `n` table writes,
   and `nx_session_reload` goes through the same `catch_unwind` as every session call.
10. **A flag the wasm call does not have** is answered with the diagnostic `nx-session-request`,
    as a start option the session does not have is; the C call returns
    `NxEvalStatus_InvalidArgument` as planned.
11. **Reload paths in the stress oracle.** "Stateful instances under a holder" are found by the
    written reload path, a prefix test, which is what the report gives a host.
12. **`liveTypingDelay` on `<nx-viewer>`.** Not planned: the fiddle's Visual editor showed typed
    text 300 ms late, since the viewer waited for a pause before firing a live edit. The pause is
    now a property (300 ms by default); a host that applies a live edit quickly, as the fiddle does
    with a session, sets it to 0 so text updates with every keystroke.

## Risks / Trade-offs

- **Reload paths keep the wrong state.** Two different instances of one component may swap state
  when an edit reorders them without keys, as in React. The report shows what reset, and keys fix it.
- **A declaration check misses changes of meaning.** A field that keeps its name and type but
  changes meaning, or an initializer that changes, keeps the old value. React has the same gap; a
  renamed field or `resetAll` is the fix.
- **Subtree resets lose more than needed.** A parent that adds an unrelated field resets every
  component below it. That is the price of never mixing old and new state, and the report shows it.
- **Memory for undo.** With `keep_undo`, a second kept-results store, free lists and node runs at all
  times, one more interval of journal and pages, and after a reload the whole old session until the
  next successful flush (decision 1). It is off by default, so only hosts that ask pay it; the bench
  measures it.
- **The settled journal boundary.** A write that undoes past `settled` on a failed flush would undo
  the previous flush too. `fail_flush`'s tests (#99) run again with a successful flush before them,
  so the boundary is not `0`.

## Open questions

*Outcome (owner, 2026-12-07):* the change ships as it is. Questions 1–4 and 6 go as recommended;
question 5 is left for a later change.

1. **Same-epoch reload batches?** A reload could write an ordinary batch that keeps node ids for
   unchanged output and changes only what differs, so hosts keep their views. That needs a stream
   section that frees type and template ids (a wire version bump in every mirror), and a diff of the
   new build against the old tree, or of their values. *Recommendation:* not in this change; reload
   writes a reset batch. Revisit when a host that cannot match views itself needs it.
2. **Keep state when only fields were appended?** A component whose new declaration only adds fields
   at the end could keep the old fields and initialize the new ones. *Recommendation:* start strict:
   any change resets. Add this later only if it is missed, since it brings back a small risk of
   mixed state (the new field's initializer cannot see the kept values it may be meant to agree
   with).
3. **Keep realized items across a reload?** The session could keep each realized item's state by its
   element's reload path, items field and key, and use it when the host realizes the same key again
   before the next flush. *Recommendation:* not now; reload releases them as reset does. Add it if
   the fiddle's lists make it worth it.
4. **A call to drop the slot early?** With `keep_undo`, a page that reloads and then sits idle holds
   two programs until its next flush. A host could call `drop_undo()` once it has applied the reload
   batch. *Recommendation:* not now; `keep_undo` is off by default and the fiddle's player flushes
   on its next event. Add it if a host's memory shows the need.
5. **New root arguments with a reload?** An edit may change the root's parameters, so the held
   arguments no longer check. *Recommendation:* `reload` takes an optional new argument map (`None`
   keeps the held ones), checked as `start` checks it; the C and wasm calls take an optional JSON
   object. It costs one parameter and saves a failed reload plus a restart.
6. **Align preview-session's rule?** The TypeScript previewer keeps the top component's state when
   the new program accepts it, else replays the path. *Recommendation:* leave it until the previewer
   moves onto the reactive session; then it uses `reload` and decision 4.
