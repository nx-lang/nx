## 1. Measure first

- [x] 1.1 Add `session_bench` cases: dispatch and flush one hole change in a session holding
      thousands of strings, types and handlers; and a flush with many marks (a `set_environment`
      that marks many watchers) and many guarded realized items. Record wall time and callgrind
      instruction counts before any change, in `design.md`.
- [x] 1.2 Add test-build copy counters to `probe.rs` (table entries copied, slot pages copied, string entries visited by the free step, and report-only counts for the cache,
      kept-store, free-list and node-run copies) and the counted test with today's counts, so the
      changes below show up as drops. Keep them out of the metered report.

## 2. Tables with an undo journal

- [x] 2.0 Split `Tables` into `StreamTables` (strings, types, `type_keys`, templates) and
      `HandlerTable` (held handlers, tokens), and rename every use. In the specs, "token table"
      becomes "handler table".
- [x] 2.1 Move `StreamTables` and `HandlerTable` out of `Live` into `Session`, owned outright, with
      private fields and journaled write methods: insert, remove with the old entry, edit with the old value, counters,
      and one whole-table record for `reset` that moves the old maps out without a copy. Update the
      `live.rs` header (lines 9-11), which still says a call copies the slot vector and each table.
- [x] 2.2 Fold the engine's `Undo` records (string counts, held handlers, next handle) into the
      journal; the item guard records the journal length instead of `undo.len()`.
- [x] 2.3 Route `encode`'s writes through the journal: `string_id`'s insert and `pinned`/`id`
      edits, counts, type and template inserts, token replace and retire, the free step's removes.
- [x] 2.4 The `TablesGuard`: each public call opens it; the engine and `batch()` borrow the tables
      through it; it commits only on the line that takes the tree (`set_arguments` if changed,
      `realize_item` if new, `release_item` if held, `dispatch` and `set_environment` on success,
      `flush` and `reset` after `batch()`), and undoes to its start when dropped otherwise.
      `Session::call` becomes a function over the session's fields.
- [x] 2.5 Flush rollback: every guard, a flush's and a reset's too, opens at the call start; on an
      error from `flush` or `reset`, `fail_flush` undoes the journal to `0` (the last successful
      flush) in the same step that restores `now` from `flushed`; a successful flush clears the
      journal.
      `Session: Clone` copies the tables, the marks and the journal whole.
- [x] 2.6 Add `probe::panic_after_writes(n)`, panicking on the `n`-th journaled write of a call.
      Test `realize_item`, `flush` and `reset` panicking at several `n`, up to writes made by
      `encode` in `batch()`: the tables, journal length and marks are as before the call, and a
      later flush matches the rebuild model. The `flush` and `reset` cases run a `realize_item`
      first, so the call start differs from the last flush. Run it for `dispatch` too, which writes
      marks: after a panic its marks are as before the call.
- [x] 2.7 Tests that leave the tables equal to what they were: a flush that inserts strings, types,
      templates and handlers, then fails; a reset that fails after `Engine::reset` (low
      `max_batch_cells`); a flush whose batch is refused after `encode` wrote ids; a
      `realize_item` that finds an existing item and a `set_arguments` that changes nothing; a clone
      that fails a flush, with both sessions compared to the rebuild model.
- [x] 2.8 Free strings from a noted list instead of scanning the table: note a string when its
      count reaches zero or when `string_id` inserts it unheld and unpinned, re-check each in the
      free step, keep the freed ids sorted.

## 3. Marks in journaled maps

- [x] 3.1 Remove `Slot::marked`, `Slot::below` and `Comp::mark`. Add a session-owned `Marks` beside
      the tables, outside `Live`: `marked` and `below` sets of slot ids and a `comps` map from
      `CompRef` to `Mark`, all with `IdHasher`, private, written only through journaling methods
      (set and clear each, with the old value) under the call's guard. Make `mark`, `mark_slot`,
      `mark_watchers` and `holds_mark` engine functions over `&Live` and the marks; route
      `Engine::write`, `set_environment`'s marking, the flush visit and the realized-item paths
      through them. Nothing iterates the maps to choose an order. Keep `Comp::verified` in the
      record and its write in `take_mark`.
- [x] 3.2 Add `clear_mark` and call it from `record`, `take_mark`, the healed item's record
      replacement (`items.rs:1519`), `forget`, and slot freeing (an engine `free_slot` around
      `Live::remove` that clears the slot's computations' marks and its `marked`/`below` entries
      before the slot is taken). Debug-assert no mark where computations are rebuilt
      (`place.rs:260`, `1294`, `1861`), and after each successful flush that all three maps are
      empty. Move the flush's internal checks to the maps.
- [x] 3.3 The item guard undoes a failed item's mark changes from the journal instead of restoring
      them from its snapshot. `Session: Clone` copies the marks; the rebuild model starts with empty
      ones.
- [x] 3.4 Test: a failed call, a dispatch whose handler fails and a failed flush leave the marks as
      the guards say (call start, call start, empty), and the next flush visits only what it should;
      a `set_environment` that changes root value `locale`, where a computation holds an edge to a
      kept result that did not read `locale` and is marked to be checked, copies only that
      computation's page when the flush finds its record holds. Run the same check for a computation
      that reads `locale` only under a `provide` above it that sets it, which records an override
      read whose lookup still gives the same value.

## 4. Type keys, handlers and tokens

- [x] 4.1 `type_keys` vector in the tables, cleared by the reset record; dispatch reads it instead of
      building a map.
- [x] 4.2 `held` as a slab of `Option<Held>`; released handles wait until the flush that released
      them has encoded its batch, then join the free list (journaled). `tokens` stays a map with
      `IdHasher`. Debug-assert in `encode` that each handle it looks up is held.
- [x] 4.3 `Session::dispatch` passes the `Arc<Handler>` its check found into the call; remove
      `Engine::held`.
- [x] 4.4 Test: 10,000 taps that each write a handler again leave the token map and the handle slab
      no larger than after the first.

## 5. Check and record

- [x] 5.1 Corpus goldens, recorded meter reports, value-stream tests, session-versus-ordinary
      validation and the stress test pass unchanged.
- [x] 5.2 The counted test shows no table entries copied, no string entries visited beyond those
      counted out, and no page copied to set or clear a mark; tighten its bounds.
- [x] 5.3 Re-run the bench and callgrind; record before and after in `design.md`.
- [ ] 5.4 Re-measure the fiddle presets on BretPC through Remote Control and record them.
      *Not done from the cloud container the change was implemented in: the coordinator runs it
      through Remote Control on BretPC and records the numbers in `design.md`, Measurements.*
- [x] 5.5 Update `specs/future.md`: remove the hotspots this fixes, and add the copies left (the
      per-call cache clone, the kept store's whole copy by each keeping call, the slot and item free
      lists, the node runs) with the counts from the counted test.

## 6. Archive

- [ ] 6.1 Sync the spec delta and archive the change on the PR before merge.
