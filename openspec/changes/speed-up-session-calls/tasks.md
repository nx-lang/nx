## 1. Measure first

- [ ] 1.1 Add a `session_bench` case: dispatch and flush one hole change in a session holding
      thousands of strings, types and handlers. Record wall time and callgrind instruction counts
      before any change, in `design.md`.
- [ ] 1.2 Add the counted test (table entries and slot pages copied by a call) with today's counts,
      so the changes below show up as drops.

## 2. Tables with an undo journal

- [ ] 2.1 Move `Tables` out of `Live` into the session, owned outright, with private fields and
      writing methods that push undo records.
- [ ] 2.2 Fold the engine's `Undo` records (string counts, held handlers, next handle) into the
      journal.
- [ ] 2.3 Call rollback: the engine borrows the tables for the call; a drop guard undoes to the call
      start unless the call commits. Cover a failed call and a panic through `probe::panic_point`.
- [ ] 2.4 Flush rollback: a failed flush undoes to the last successful flush with the rest of
      `flushed`; a successful flush clears the journal.
- [ ] 2.5 Test: a flush that inserts strings, types, templates and handlers, then fails, leaves the
      tables equal to what they were.

## 3. Marks beside the slots

- [ ] 3.1 Move `Slot::marked`, `Slot::below` and `Comp::mark` into a `Marks` value of sparse sets in
      `Live`. Update `mark`, `mark_slot`, `holds_mark`, the flush visit and the realized-item paths.
- [ ] 3.2 Drop a freed slot's marks. Keep the flush's internal checks, now against the sets.
- [ ] 3.3 Test: a failed call leaves no stale marks, and the next flush visits only what it should.

## 4. Type keys and slabs

- [ ] 4.1 `type_keys` vector in the tables; dispatch reads it instead of building a map.
- [ ] 4.2 `held` and `tokens` as slabs indexed by id, journaled. Keep every id a host sees
      identical to today's.

## 5. Check and record

- [ ] 5.1 Corpus goldens, value-stream tests, session-versus-ordinary validation and the stress test
      pass unchanged.
- [ ] 5.2 The counted test shows no table copies and no flag-only page copies; tighten its bounds.
- [ ] 5.3 Re-run the bench and callgrind; record before and after in `design.md`.
- [ ] 5.4 Re-measure the fiddle presets on BretPC through Remote Control and record them.
- [ ] 5.5 Update `specs/future.md`: remove the hotspots this fixes, keep any left.

## 6. Archive

- [ ] 6.1 Sync the spec delta and archive the change on the PR before merge.
