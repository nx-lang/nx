## 1. Undo the last flush

- [x] 1.1 `options.rs`: add `SessionOptions::keep_undo`, off by default. `tables.rs`: add `settled` to
      `Journaled`. With `keep_undo`, `settle` drains the records before `settled` and sets it to the
      journal's length; without it, `settle` clears as today. `undo_all` undoes to `settled`; add
      `undo_flush`, which undoes to `0` and sets `settled` to `0`; add `clear`, which drops every
      record and sets `settled` to `0`, and use it where `start`, `rebuilt` and the reload's build
      settle a new `Journaled` today (`mod.rs:388`, `mod.rs:761`). Expose `settled()` to the tests.
      Check that every guard and item guard start is at or above `settled` (debug assertion).
- [x] 1.2 `mod.rs`: add `undo: Option<Undo>` with `Undo::Flush { reset: bool, held, inputs,
      item_failures, epoch, inbound }` and `Undo::Reload(Box<...>)`. With `keep_undo`, on a
      successful `flush` and `reset`, move the old `flushed`, `inputs`, `item_failures`, `epoch` and
      `inbound` into the slot instead of dropping or clearing them, with `reset` saying which call
      it was. Without `keep_undo`, keep nothing. A `flush` with no input and every failed call leave
      the slot alone.
- [x] 1.3 `Session::undo_flush() -> Result<Vec<DiscardedInput>>`: `probe::panic_point()` first; fail
      with `nx-session-undo` when the slot is empty (always, without `keep_undo`); for `Undo::Flush`,
      undo the journal to `0`, set `now` and `flushed` to the slot's `held`, restore `item_failures`,
      and `epoch` and `inbound` when `reset` is set; for `Undo::Reload`, move the whole previous state
      back, its reload report included. Return the slot's inputs followed by the current ones. Clear
      the slot.
- [x] 1.4 Update the `Session` doc comment (`mod.rs:270-291`) and the `tables.rs` header for
      `keep_undo`, the second journal segment, the slot and what a clone copies.
- [x] 1.5 Tests, with `keep_undo`: undo after a dispatch and flush, after a flush with a realized item
      and a released item, after a reset, after a failed flush that followed a successful one, and
      twice; each then flushes and dispatches and matches the rebuild model, and the tables, marks and
      journal equal a clone's taken before the undone call. A panic at the undo's panic point leaves
      the session as it was. Without `keep_undo`, `undo_flush` fails and the journal is empty after
      each flush. #99's failed-flush and `panic_after_writes` tests run again with a successful flush
      before them, so `settled` is not `0`; their assertions that a settled journal is empty
      (`rollback.rs:320` `position() == 0`, `tables.rs:1021`) and that it has grown (`position() > 0`
      at `rollback.rs:91`, `152`, `264`) compare with `settled()` instead. `start` and `rebuilt`
      leave an empty journal.
- [x] 1.6 Extend the counted test: a dispatch, flush and `undo_flush` copy no table entry. Add a
      `session_bench` case for flush plus undo, and measure the memory the slot holds, counting the
      kept-results store, the free lists and the node runs, on a session with many kept results and
      on the large-tables case. Record it in `design.md`.

## 2. Reload

- [x] 2.1 `identity.rs`: reload paths (component module identity and name; the keys of every keyed row
      between the enclosing instance and this one, outermost first, by `identity::signature`; the
      ordinal among instances of the same component and key list under the enclosing instance),
      their written form, and `Live::reload_states()` giving each component instance's state fields
      by name and value, stopping at realized items.
- [x] 2.2 State declaration comparison across two programs, by structure over image type entries:
      primitives, `seq`, function and constrained types, and each record or union a type names or
      that extends an abstract record a type reaches, in any linked module (qualified name, fields with
      types and flags in order, bases, cases, key fields), compared once each so cycles end; field
      order of the state declaration ignored. Confirm aliases arrive resolved
      (`build_type_ref_resolving_aliases`, `nx-codegen/src/builder.rs:3757-3768`).
- [x] 2.3 The value check: normalize each kept value against the new declared type as a prop is at a
      component boundary, compare the declaration of every record and case the value holds across the
      two programs, and fail for a function, handler or component descriptor.
- [x] 2.4 Seeding by reload path in `place.rs` (beside `seed`, `place.rs:2374-2382`): a matched
      instance with an unchanged declaration whose values pass the value check keeps its whole state,
      placed by field name; otherwise it and every instance below it take their initial state (the
      build carries a "reset above" flag down the placement). Record each instance that held state in
      `changed`, `below` or `unmatched`, as `{ component, module, path }`.
- [x] 2.5 `Session::reload(&Program, ReloadOptions { reset_all }) -> Result<Reloaded>`: check
      arguments and environment against the new program; unless `reset_all`, run `engine.update` on a
      copy of `now` under the old program with an uncommitted guard and take the seeds from it,
      falling back to `now` when that update fails; build aside like `rebuilt` (fresh `Live`, cleared
      `Journaled`, caches); encode a reset batch in `epoch + 1`; then, with `keep_undo`, move the old
      state into `Undo::Reload` (without it, drop it) and put the new one in. Add
      `Reloaded { batch, report }`, `ReloadReport { all, changed, below, unmatched }` and
      `Session::reload_report()`, kept with the session state.
- [x] 2.6 Metered build: on a reload or an undone reload, name the counts not yet taken from the
      program they were counted under and keep them for the next report; a reload adds one flush
      entry. Test the scenario of the metered delta.
- [x] 2.7 Tests: each scenario of the reactive-runtime delta: label edit, pending inputs, a pending
      input that removes an instance, stale token from the old epoch, realized items released, old
      tables gone; an unchanged component keeps its state beside a changed one; a changed parent
      resets its unchanged children (`changed` and `below` in the report, written paths checked); a
      field added, removed, renamed and retyped resets; fields reordered keep; a record type a field
      names gaining a field resets; an alias whose target changes resets; a derived record of an
      abstract record gaining a field resets; an `object` field whose record changed resets; a
      stateless component gaining state resets its subtree; component renamed (`unmatched`);
      wrapped; keyed rows moved; nested keyed rows with the outer rows reordered; unkeyed instance
      inserted before; stateful realized rows (empty report); `reset_all` on an unchanged program;
      the report after an undone reload; a stateless component gaining state, reported in `changed`
      with its stateful children in `below`.
- [x] 2.8 Rollback tests: a reload whose program fails to render, whose root arguments the new program
      refuses, that reaches fuel, node and batch-cell limits, and that panics at the panic point and at
      several `panic_after_writes(n)` of the new build and of the step-2 update; each leaves the
      session equal to a clone taken before (program, tables, marks, journal, slot, report, epoch,
      `inbound`, pending inputs), and a later flush matches the rebuild model. A reload whose
      pre-update fails under the old program still reloads.
- [x] 2.9 Undo of a reload, with `keep_undo`: refuse the reload batch, undo, dispatch an old token,
      flush; matches the rebuild model of the old program.

## 3. Scripts, corpus, stress and golden suites

- [x] 3.1 Session scripts: `reload` (names a corpus program, optional `resetAll`) and `undoFlush`
      steps in the runner, `keep_undo` for scripts with `undoFlush`, the expected file (reload
      report, discarded inputs, `"undone": true` on the step whose batch was undone) and
      `specs/value-stream/README.md`. The session is checked against `rebuilt()` after each new step,
      as after any step; the runner applies a reload batch to its own mirror.
- [x] 3.2 Corpus twins (`<program>.v2`) and scripts for the cases of task 2.7 and an undo after each of
      flush, reset and reload. Generate the `.nxcs` and expected goldens; the undone batch stays in
      `.nxcs`.
- [x] 3.3 The suites that replay `.nxcs` into one mirror or applier don't apply a batch marked undone
      to the one they go on with: `packages/value-stream/test/goldens.test.ts` applies it to a copy of
      its mirror and drops the copy; `packages/web/test/goldens.test.ts` reads the expected file and
      skips it, since a `DomApplier` cannot be copied. `crates/nx-value-stream/tests/goldens.rs`
      applies no session batch and needs nothing.
- [x] 3.4 `tests/session_stress.rs`: draw `reload` with the same program (oracle: flush a clone; if
      that fails, only no panic and `check`; otherwise `changed` is exactly the instances whose state
      holds a handler or function, `below` exactly the stateful instances under them, `unmatched`
      empty, every other instance outside realized items holds the flushed clone's state, and with no
      such holder the reload batch reads as the clone's `reset` batch) and, in sessions started with `keep_undo`, `undo_flush` after a random flush or reset
      (oracle: `states()`, tables and marks equal a clone at the earlier flush; the old mirror passes
      `check`).

## 4. Hosts

- [x] 4.1 `nx-api`: `keep_undo` in the start options, `session_reload(session, &ProgramArtifact,
      ReloadOptions)`, `session_reload_report`, `session_undo_flush` returning the discarded inputs in
      the flush failure note's form.
- [x] 4.2 C ABI: `"keepUndo"` in the start request's `options`; `nx_session_reload` with `flags`
      (`NX_RELOAD_RESET_ALL`, other bits refused), `nx_session_reload_report`,
      `nx_session_undo_flush`; ABI version `16` to `17`; regenerate `bindings/c/nx.h`; rows in
      `bindings/c/README.md`; update the `with_session` comment, which still names `Session::call`.
      Set the .NET binding's `SupportedAbiVersion` to `17`
      (`bindings/dotnet/src/NxLang.Sdk/Interop/NxNativeLibrary.cs:16`) and run its tests. FFI tests for
      the C scenario, a freed artifact after reload, reset all, an unknown flag bit refused, undo
      without `keepUndo` refused, and a panic in reload leaving the handle usable.
- [x] 4.3 wasm: `"keepUndo"` in the start request; `nx_wasm_session_reload(handle, program, flags)`,
      `nx_wasm_session_reload_report`, `nx_wasm_session_undo_flush`; `ABI_VERSION` and `abi.ts` `14`
      to `15`.
- [x] 4.4 SDK: `keepUndo` in `startSession`'s options; `NxSession.reload(program, { resetAll })`
      returning `{ batch, report }` with `NxReloadReport` and `NxReloadEntry` types, `undoFlush()`
      returning the discarded inputs, with doc comments in the style of the others (a panic traps, as
      for every call); `bindings/wasm/README.md`; tests in `bindings/wasm/test/session.test.ts` for
      the SDK scenarios (reload, reset all, undo, undo without `keepUndo`) and a failed reload.

## 5. Docs

- [x] 5.1 Website: a reference page on sessions for hosts
      (`sites/website/src/content/docs/reference/concepts/sessions.md`): start and its options,
      inputs, flush, reset, failed calls, `undo_flush` (`keepUndo`, what it costs, when to call it,
      what the host does with the batch and the discarded inputs) and hot reload (the per-component
      rule, the type and value checks, subtree resets, the report and its form, reset all, realized
      items), with Rust, C and TypeScript examples. A "Compared with React Fast Refresh" section: say
      where it is the same (per-component state, remount of a changed component's subtree, a
      reset-all escape hatch), and highlight each difference from design decision 11, including that
      wrapping a component in an element keeps its state on purpose, where React's remount is a
      side effect of reconciliation.
- [x] 5.2 `docs/nx-value-stream.md` and the runtime README: a reload writes a reset batch; tokens of
      the old epoch are stale.

## 6. Check

- [x] 6.1 `cargo test` for the workspace, the wasm SDK tests, the .NET binding tests, the golden
      suites, the corpus goldens unchanged except the new scripts, and
      `OPENSPEC_TELEMETRY=0 openspec validate add-hot-reload --strict`.
- [x] 6.2 Answer the open questions in `design.md` with the owner, and adjust the deltas. (The owner accepted
      the change as it is: questions 1–4 and 6 as recommended, not in this change; question 5, new root
      arguments with a reload, is left for a later change. No delta changes.)

## 7. The fiddle's Rust player (on the owner's PC)

- [x] 7.1 Start sessions with `keep_undo`. Replace the restart on a too-deep batch with `undo_flush`:
      drop the batch, drop the held effects, and drop the realized item ids listed as discarded; add
      a headless test where a refused toggle keeps a counter's state.
- [x] 7.2 Add a reload entry point to the player for HotReload edits: reload the held session, match
      the reload batch against the drawn controls as a Run's first batch is matched, rebind cells, and
      on a refused reload batch call `undo_flush` and keep the drawing. Show a quiet note naming the
      `component` of each `changed` entry of the report ("Reset: TodoList"). A Run still starts a new
      session. Headless test for the counter scenario; run `npm run test:nx:rust` and
      `browser-check.mjs`.
- [x] 7.3 Open the fiddle PR as a draft, pinned to the NX branch until a release carries this change.
      (Deferred by the owner: the fiddle commits stay local on the owner's PC until an NX release.)

## 8. Archive

- [x] 8.1 After the owner accepts both parts, sync the deltas and archive the change on the NX PR, in
      the same commit as any hand edits the deltas can't make.
