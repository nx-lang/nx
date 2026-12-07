## 1. Undo the last flush

- [ ] 1.1 `tables.rs`: add `settled` to `Journaled`. `settle` drains the records before `settled` and
      sets it to the journal's length; `undo_all` undoes to `settled`; add `undo_flush`, which undoes
      to `0` and sets `settled` to `0`. Check that every guard and item guard start is at or above
      `settled` (debug assertion).
- [ ] 1.2 `mod.rs`: add `undo: Option<Undo>` with `Undo::Flush { held, inputs, item_failures, epoch,
      inbound }` and `Undo::Reload(Box<...>)`. On a successful `flush` and `reset`, move the old
      `flushed`, `inputs`, `item_failures`, `epoch` and `inbound` into the slot instead of dropping or
      clearing them. A `flush` with no input and every failed call leave the slot alone.
- [ ] 1.3 `Session::undo_flush() -> Result<Vec<DiscardedInput>>`: `probe::panic_point()` first; fail
      with `nx-session-undo` when the slot is empty; for `Undo::Flush`, undo the journal to `0`, set
      `now` and `flushed` to the slot's `held`, restore `item_failures`, and `epoch` and `inbound` when
      the undone call was a `reset`; for `Undo::Reload`, move the whole previous state back. Return
      the slot's inputs followed by the current ones. Clear the slot.
- [ ] 1.4 Update the `Session` doc comment (`mod.rs:270-291`) and the `tables.rs` header for the second
      journal segment, the slot and what a clone copies.
- [ ] 1.5 Tests: undo after a dispatch and flush, after a flush with a realized item and a released
      item, after a reset, after a failed flush that followed a successful one, and twice; each then
      flushes and dispatches and matches the rebuild model, and the tables, marks and journal equal a
      clone's taken before the undone call. A panic at the undo's panic point leaves the session as
      it was. #99's failed-flush and `panic_after_writes` tests run again with a successful flush
      before them, so `settled` is not `0`.
- [ ] 1.6 Extend the counted test: a dispatch, flush and `undo_flush` copy no table entry. Add a
      `session_bench` case for flush plus undo, and record memory held by the slot on the large-tables
      case in `design.md`.

## 2. Reload

- [ ] 2.1 `identity.rs`: reload paths (component module identity and name, nearest keyed row's key,
      ordinal among same-component same-key instances under the enclosing instance), and
      `Live::reload_states()` giving each component instance's state fields by name and value.
- [ ] 2.2 State declaration comparison across two programs: same field names, each declared type
      resolved to qualified names and every declaration it names compared by structure, in turn
      (cycles allowed); field order ignored.
- [ ] 2.3 Seeding by reload path in `place.rs` (beside `seed`, `place.rs:2374-2382`): a matched
      instance with an unchanged declaration and no function, handler or descriptor in its state
      keeps its whole state, placed by field name; otherwise it and every instance below it take
      their initial state (the build carries a "reset above" flag down the placement). Record each
      instance in `changed`, `below` or `unmatched` for the report.
- [ ] 2.4 `Session::reload(&Program, ReloadOptions { reset_all }) -> Result<Reloaded>`: check
      arguments and environment against the new program; build aside like `rebuilt` (fresh `Live`,
      `Journaled`, caches) with the seeds from `now`, or none with `reset_all`; encode a reset batch
      in `epoch + 1`; then move the old state into `Undo::Reload` and the new one in. Add
      `Reloaded { batch, report }`, `ReloadReport { all, changed, below, unmatched }` and
      `Session::reload_report()`.
- [ ] 2.5 Tests: each scenario of the reactive-runtime delta: label edit, pending inputs, stale token
      from the old epoch, realized items released, old tables gone; an unchanged component keeps its
      state beside a changed one; a changed parent resets its unchanged children (`changed` and
      `below` in the report); a field added, removed, renamed and retyped resets; fields reordered
      keep; a record type a field names gaining a field resets; a stateless component gaining state
      resets its subtree; component renamed (`unmatched`); wrapped; keyed rows moved; unkeyed
      instance inserted before; `reset_all` on an unchanged program.
- [ ] 2.6 Rollback tests: a reload whose program fails to render, whose root arguments the new program
      refuses, that reaches fuel, node and batch-cell limits, and that panics at the panic point and at
      several `panic_after_writes(n)` of the new build; each leaves the session equal to a clone taken
      before (program, tables, marks, journal, slot, epoch, `inbound`, pending inputs), and a later
      flush matches the rebuild model.
- [ ] 2.7 Undo of a reload: refuse the reload batch, undo, dispatch an old token, flush; matches the
      rebuild model of the old program.

## 3. Rebuild model and corpus

- [ ] 3.1 Session scripts: `reload` (names a corpus program, optional `resetAll`) and `undoFlush`
      steps in the runner, the expected file (reload report, discarded inputs) and
      `specs/value-stream/README.md`.
- [ ] 3.2 Rebuild model: a `reload` step carries state through reload paths and the per-component rule
      with subtree resets (or none with `resetAll`), swaps the program and drops realized items; an
      `undoFlush` step goes back to the source cells, state and realized items of the build before
      the last.
- [ ] 3.3 Corpus twins (`<program>.v2`) and scripts for the cases of task 2.5 and an undo after each of
      flush, reset and reload. Generate the `.nxcs` and expected goldens.

## 4. Hosts

- [ ] 4.1 `nx-api`: `session_reload(session, &ProgramArtifact, ReloadOptions)`, `session_reload_report`,
      `session_undo_flush` returning the discarded inputs in the flush failure note's form.
- [ ] 4.2 C ABI: `nx_session_reload` with `flags` (`NX_RELOAD_RESET_ALL`, other bits refused),
      `nx_session_reload_report`, `nx_session_undo_flush`; ABI version
      `16` to `17`; regenerate `bindings/c/nx.h`; rows in `bindings/c/README.md`; update the
      `with_session` comment, which still names `Session::call`. FFI tests for the C scenario, a
      freed artifact after reload, reset all, an unknown flag bit refused, and a panic in reload
      leaving the handle usable.
- [ ] 4.3 wasm: `nx_wasm_session_reload(handle, program, flags)`, `nx_wasm_session_reload_report`,
      `nx_wasm_session_undo_flush`; `ABI_VERSION` and `abi.ts` `14` to `15`.
- [ ] 4.4 SDK: `NxSession.reload(program, { resetAll })` returning `{ batch, report }` with an
      `NxReloadReport` type, `undoFlush()` returning the discarded inputs, with doc comments in the
      style of the others; `bindings/wasm/README.md`; tests in `bindings/wasm/test/session.test.ts`
      for the SDK scenarios (reload, reset all, undo) and a failed reload.

## 5. Docs

- [ ] 5.1 Website: a reference page on sessions for hosts
      (`sites/website/src/content/docs/reference/concepts/sessions.md`): start, inputs, flush, reset,
      failed calls, `undo_flush` (when to call it, what the host does with the batch and the
      discarded inputs) and hot reload (the per-component rule, subtree resets, the report, reset
      all), with Rust, C and TypeScript examples. A "Compared with React Fast Refresh" section: say
      where it is the same (per-component state, remount of a changed component's subtree, a
      reset-all escape hatch), and highlight each difference from design decision 11, including that
      wrapping a component in an element keeps its state on purpose, where React's remount is a
      side effect of reconciliation.
- [ ] 5.2 `docs/nx-value-stream.md` and the runtime README: a reload writes a reset batch; tokens of
      the old epoch are stale.

## 6. Check

- [ ] 6.1 `cargo test` for the workspace, the wasm SDK tests, the corpus goldens unchanged except the
      new scripts, and `OPENSPEC_TELEMETRY=0 openspec validate add-hot-reload --strict`.
- [ ] 6.2 Answer the open questions in `design.md` with the owner, and adjust the deltas.

## 7. The fiddle's Rust player (on the owner's PC)

- [ ] 7.1 Replace the restart on a too-deep batch with `undo_flush`: drop the batch, drop the held
      effects, and drop the realized item ids listed as discarded; add a headless test where a refused
      toggle keeps a counter's state.
- [ ] 7.2 Add a reload entry point to the player for HotReload edits: reload the held session, match
      the reload batch against the drawn controls as a Run's first batch is matched, rebind cells, and
      on a refused reload batch call `undo_flush` and keep the drawing. Show a quiet note naming the
      report's `changed` components ("Reset: TodoList"). A Run still starts a new session. Headless
      test for the counter scenario; run `npm run test:nx:rust` and `browser-check.mjs`.
- [ ] 7.3 Open the fiddle PR as a draft, pinned to the NX branch until a release carries this change.

## 8. Archive

- [ ] 8.1 After the owner accepts both parts, sync the deltas and archive the change on the NX PR, in
      the same commit as any hand edits the deltas can't make.
