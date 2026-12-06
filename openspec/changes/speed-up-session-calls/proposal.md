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
4. **SipHash on maps keyed by ids the session hands out.** The handler and token maps hash dense
   `u32` ids with the default hasher: 2 to 3%.

An event at 40 µs is 0.25% of a 60 fps frame, so this is not urgent. But these costs grow with the
session, they come before phase 4 copies the session into TypeScript, and the fix for the first one
is also the base a later time-travel tool would build on: per-step undo records over the same
tables.

## What Changes

- **Tables with an undo journal.** The session owns its tables outright, not behind a shared
  pointer. Every write goes through methods that record how to undo it (an insert, a remove with
  the old value, an overwritten value, a counter). A failed call undoes back to where the call
  started. A failed flush undoes back to the last successful flush. A successful flush drops the
  journal. No call copies a table.
- **Marks outside the slot pages.** The slots a flush must visit, the slots with a marked slot below
  them, and each marked computation's mark are kept in small sparse sets beside the slots, cleared at
  the end of each flush. Marking and clearing copy no slot page. A failed call restores the sets
  with the rest of the session.
- **Type keys by id.** The tables keep a vector of type keys indexed by type id, appended with the
  type map. Dispatch reads it and builds nothing.
- **Handlers and tokens by id.** The held handlers and the token map become slabs: vectors indexed by
  the id the session handed out, with a free list for released handles. No hashing.
- **A counted guard.** A new counted test checks that a dispatch and flush that change one hole in a
  session holding many strings, types and handlers copy no table entry and no slot page beyond the
  pages they really write.

Nothing a host sees changes: the batches, the C ABI, the wasm ABI and the SDK stay as they are. The
string and name maps keep SipHash, since their keys come from images and hosts.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: a call's cost follows what it writes, not the size of the session's tables or
  of its tree.

## Impact

- `crates/nx-ir-runtime/src/session/`: `live.rs` (`Tables`, `Live`, marks), `mod.rs` (call and flush
  rollback, dispatch), `flush.rs`, `items.rs`, `place.rs`, `engine.rs` (the existing `Undo` records
  fold into the journal).
- `crates/nx-api/examples/session_bench.rs`: a dispatch-and-flush case with large tables.
- Before and after numbers for the fiddle presets, taken through Remote Control on BretPC.
- Depends on `move-drawnui-player-to-session` (PR #98): the branch starts from it.
