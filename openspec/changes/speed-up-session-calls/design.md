## Context

A `Session` holds two copies of its state between calls: `now`, what it holds after its last call,
and `flushed`, what it held after its last successful flush. Each call runs the engine over a clone
of `now.live` and takes the result only if the whole call succeeds, so a failed or panicking call
leaves `now` as it was. A failed `flush` goes further and restores `flushed`, discarding every input
since (the `A failed call changes nothing` requirement).

`Live` keeps the large parts in shared structures so that a clone is cheap: slots, generations,
owners and realized items in `Pages<T>` (copy-on-write pages of 256 entries), and the stream tables
in one `Arc<Tables>`. Two of those choices cost more than they save:

- `Tables` is cloned by `now.live.clone()` at the start of every call and again by
  `flushed = now.clone()`, so its `Arc` is never unique. The first write in a call
  (`Arc::make_mut`) deep-copies the string, type, template, handler and token maps.
- The flags that drive a flush (`Slot::marked`, `Slot::below`, `Comp::mark`) are fields of the slot.
  Setting one copies the slot's page (and the slot's `Arc`). A flush then clears them, copying the
  page again in the call's copy, often for a slot whose computations all verify unchanged.

The engine already has a small undo log, `Undo` in `engine.rs`, for string counts and held handlers
inside one flush.

Measured on the fiddle (2026-12-06, valgrind callgrind and wall clock, Rust player under DrawnUI):
about 14 µs per warm event on every preset, 45 to 55 µs right after a draw. The table copy and
freeing is about a third of the warm cost, the flag pages about 14%.

## Goals / Non-Goals

**Goals:**

- No call copies a table. A call pays for the table entries it writes.
- Setting and clearing marks copies no slot page.
- Dispatch builds no map from the tables.
- Rollback behaves exactly as today for a failed call, a panic and a failed flush.
- A counted test guards the first two, so a later change can't quietly bring the copies back.

**Non-Goals:**

- Re-evaluating whole lists for a one-item edit (8 to 10 ms on 10,000 items). That is the program's
  cost and is in `specs/future.md`.
- The cold-cache cost after a draw. Less work helps it somewhat, but caches are the host's.
- Time travel. The journal is shaped so a later tool could keep per-step records, but this change
  keeps one rollback point, as today.
- Changing `Pages` itself, the kept-results store or the node runs. If profiling after this change
  shows the same shared-copy pattern there, that is a follow-up.

## Decisions

### 1. Tables are owned by the session and journaled, not shared

`Tables` moves out of `Live` into the session, owned outright. Its fields become private, and every
write goes through a method that pushes an undo record onto a journal: the key inserted, the old
value removed or overwritten, the old counter. Lookups read plain maps, as today.

Two positions in the journal matter:

- **The call start.** A call that fails, or panics, undoes back to it. The engine borrows the tables
  mutably for the call, and a guard undoes back to the call start when it is dropped without a
  commit, so a panic unwinding through the call restores them too.
- **The last successful flush.** A failed flush undoes back to it, in the same step that restores
  `flushed` for the rest of the state. A successful flush clears the journal.

The existing `Undo` records (string counts, held handlers, the next handle) fold into this journal.

*Why not persistent maps (HAMTs)?* They make cheap snapshots, but every lookup is two to three times
slower and every insert allocates, so every event pays to make the rare failure cheap. The tables
are append-mostly interning maps: inserts are common, removes are only of handlers and strings, and
rollback is rare. A journal costs nothing on lookups and a push per write. Persistent maps win only
with many live snapshots, and the session keeps one rollback point.

*Why not copy the tables less often?* Any snapshot that holds the tables shares them, and a write
then copies them. Only taking the tables out of the snapshot removes the copy.

The risk of a journal is a write that skips it. Private fields close that at compile time: the only
way to change a table is a method that journals. A test drives a flush that fails after inserting
strings, types, templates and handlers, and checks the tables equal what they were.

### 2. Marks live in sparse sets beside the slots

`Slot::marked`, `Slot::below` and `Comp::mark` move out of the slots into a `Marks` value in `Live`:

- the slots marked for the next flush to visit,
- the slots holding a marked slot below them,
- the mark of each marked computation, by `CompRef`.

All three are small hash sets or maps: between flushes they hold only what is marked, typically a
handful of entries in a tree of thousands. Marking walks up the parents adding to `below` exactly as
it sets the flag today. A flush reads and removes entries as it visits. At the end of a successful
flush all three are empty. A clone of `Live` clones them, which costs the number of marks, so the
call and flush rollback stay as they are.

*Why sparse sets, not a bitset?* A bitset of one bit per slot is 1,600 words for 100,000 slots, and
`Live` is cloned at the start of every call. The sparse sets cost what is marked. Clearing costs one
step per mark either way.

A slot freed while marked has its entries removed with it, so a reused index does not inherit a mark.

### 3. Type keys by id

Type ids are handed out densely from `0`. `Tables` keeps `type_keys: Vec<TypeKey>` beside the type
map, appended (and journaled) when a type is added. Dispatch reads it by id. Nothing needs
invalidating.

### 4. Handlers and tokens in slabs

Handles and tokens are ids the session hands out itself, from `0`. The host only looks them up, so
hash flooding is not a concern, and the ids are dense, so a vector indexed by id beats any hasher.
`held` becomes a slab of `Option<Held>` with a free list of released handles; `tokens` becomes a
vector of handles indexed by token. Both journal their writes. The string, type and template maps
keep SipHash: their keys come from images and hosts.

If reusing released handles would change an id a host can observe, the slab hands out fresh ids and
leaves holes instead; the batches must stay byte-identical to today's.

## Risks / Trade-offs

- **A write that skips the journal leaves a failed call half-undone.** Private fields and the
  rollback test above guard this. The existing session-versus-ordinary validation and stress tests
  also run every failure path.
- **A panic in the middle of a call.** Today a panic leaves `now` untouched because the call works on
  a copy. With tables mutated in place, the drop guard must undo them. A test panics a call through
  the existing `probe::panic_point` and checks the tables.
- **Marks out of step with the slots.** A slot freed or reused must drop its marks. The flush's
  existing internal checks ("left a computation marked", "marked a computation it had passed")
  move to the sets and keep catching it.
- **Byte-identical output.** None of this may change a batch. The corpus goldens and value-stream
  tests are the check.

## Measurements

To fill in during implementation, with the same method as `move-drawnui-player-to-session`:
`session_bench` warm dispatch-and-flush, callgrind instruction counts, and the fiddle presets
(Controls, UI, Tokens, Cards) through Remote Control on BretPC. Expected: warm events from about
14 µs to 8 to 10 µs.
