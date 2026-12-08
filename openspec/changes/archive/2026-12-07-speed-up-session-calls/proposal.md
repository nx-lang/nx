## Why

Profiling the DrawnUI fiddle's `nx-rust` player on the session (`move-drawnui-player-to-session`)
put the cost of one event at about 14 µs warm and 45 to 55 µs right after a draw, on every preset.
The handler itself is 10 to 15% of that. Most of the rest is session bookkeeping that grows with the
size of the session, not with what the event changed:

1. **Tables copied whole.** The string, type, template, handler and token maps sit behind one
   `Arc<Tables>`. Each call works on a copy of the live tree, and the session also keeps the state
   after its last flush to restore on a failed flush, so the `Arc` is always shared. The first write
   in a call deep-copies every map. That is about 16% of an event, and much of the 21% spent freeing
   the old copies.
2. **Slot pages copied to set or clear flags.** A slot's `marked` and `below` flags, and each
   computation's `mark`, live inside the slot. The slots sit in copy-on-write pages of 256, so
   setting or clearing a flag copies a page, often only to clear the flag again before the call
   ends. That is about 14%.
3. **A reverse type map built on every dispatch.** `Session::dispatch` builds a
   `HashMap<u32, TypeKey>` from the type table each time: 0.5 to 2 µs.
4. **SipHash on maps keyed by ids the session hands out.** The handler and token maps hash `u32`
   ids with the default hasher: 2 to 3%.
5. **Every batch walks every string.** `encode` finds the strings to free by scanning the whole
   string table twice (`encode.rs:568-576`), so each flush also costs the size of the table.

An event at 40 µs is 0.25% of a 60 fps frame, so this is not urgent. But these costs grow with the
session, they come before phase 4 copies the session into TypeScript, and the fix for the first one
is also the base a later time-travel tool would build on: per-step undo records over the same
tables.

## What Changes

- **Tables with an undo journal.** `Tables` splits into `StreamTables` (what the stream has taught
  the host: strings, types, templates) and `HandlerTable` (handlers by token). The session owns them
  outright, not behind a shared pointer and not inside `Live`. Every write goes through methods that record how to undo it (an
  insert, a remove or an edit with the old value, a counter, and one record that swaps out the whole
  tables for `reset`). Each public call opens a guard on the tables that lives until the call takes
  or drops the tree it computed, so it covers `encode` in `batch()` too. A failed, discarded or
  panicking call undoes back to where it started; a failed flush undoes back to the last successful
  flush. A successful flush drops the journal. No call copies a table.
- **Freed strings found without a scan.** Counting a string out to zero notes it, and the free step
  visits only the noted strings.
- **Marks in journaled maps beside the tables.** The marks leave the slots and `Live`: the session
  keeps three maps that hold only what is marked (the slots to visit, the slots with a marked slot
  below, each marked computation's mark), with a cheap integer hasher, written through the same
  journal and guards as the tables. Setting and clearing marks copies no page, and neither a call's
  copy of `Live` nor an item guard's snapshot copies them. The flush walk alone decides order.
  Every place that clears a mark today by replacing a record clears it through one method.
- **Type keys by id.** The tables keep a vector of type keys indexed by type id, appended with the
  type map. Dispatch reads it and builds nothing.
- **Handlers and tokens without SipHash.** Held handlers become a slab indexed by handle, whose
  released handles are reused only after the flush that released them has written its batch.
  Tokens stay a map, one entry per live handler, with a cheap integer hasher.
- **A counted guard.** A test-build counter in `probe.rs` checks that a dispatch and flush that change
  one hole in a session holding many strings, types and handlers copy no table entry, walk no string
  they did not touch, and copy no slot page beyond the pages they really write. It also reports the
  whole copies this change leaves (caches, kept store, free lists, node runs), so the bench shows
  what remains.

Nothing a host sees changes: the batches, the C ABI, the wasm ABI, the SDK and the metered report
stay as they are. The string, type and template maps keep SipHash, since their keys come from images
and hosts.

Left for follow-ups, listed in `design.md` and `specs/future.md`: the per-call clone of the engine's
caches, the whole copy of the kept-results store by each keeping call, the slot and item free lists
and the node runs.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: a call no longer copies the session's stream, handler and token tables, or a
  slot page only to set or clear a mark; dispatch builds no type map; a batch does not walk the whole
  string table.

## Impact

- `crates/nx-ir-runtime/src/session/`: `live.rs` (`Tables` splits into `StreamTables` and `HandlerTable` and moves out, the
  marks move out of `Live`), `mod.rs` (the table guard, call and flush rollback, dispatch), `flush.rs`, `items.rs`, `place.rs`, `encode.rs`
  (journaled writes, the free step), `engine.rs` (the existing `Undo` records fold into the journal),
  `probe.rs` (copy counters, a panic after a table write).
- `crates/nx-api/examples/session_bench.rs`: a dispatch-and-flush case with large tables, and one
  with many marks and many guarded items.
- Before and after numbers for the fiddle presets, taken through Remote Control on BretPC.
- Depends on `move-drawnui-player-to-session` (PR #98): the branch starts from it.
