## Why

An edit to a running program today means a new session: every component's state starts over. The
DrawnUI fiddle restarts its Rust player's session on each run, and an editor host has no way to swap
code under a live session. React Fast Refresh shows the model people expect: the new code runs, and
each component keeps its state when it is still the same component with the same state.

The fiddle's player has a second, related gap. It refuses a batch that nests deeper than it can
draw, and then has to back the session out to before the event. It did that by cloning the session
before each event, but since #99 a clone copies the stream and handler tables whole, so the player
now restarts the session instead and loses all state. Hot reload needs the same back-out for a
program swap whose batch the host refuses, so the owner chose to add both in one change.

## What Changes

- **`Session::reload(program)`.** Swaps a new program into a live session. It builds the root again
  under the new program from the session's root arguments, root environment values and inputs not
  yet flushed. State is kept per component, as in React Fast Refresh: an instance keeps its whole
  state when it is the same component at the same place and its state declaration is unchanged
  (same field names and declared types). Otherwise it starts from its initial state, and so does
  every component instance below it, as a React remount does (decisions 3 and 4 in `design.md`).
  All other instances keep their state. A `resetAll` option starts every instance over, like
  React's `// @refresh reset` or Flutter's hot restart. It returns a reset batch in the next epoch,
  built with fresh stream and handler tables, which a host applies as it applies any reset batch,
  plus a report that names every instance that started over and why.
- **A failed reload changes nothing.** A new program that fails to build, a panic or a limit leaves
  the session exactly as it was, with its program, tree, tables, pending inputs and epoch, and
  reports the runtime's diagnostics.
- **`Session::undo_flush()`.** Backs out the last successful `flush`, `reset` or `reload`, as if it
  had failed: the session goes back to what it held before that call, the host discards the batch
  it was given, and the next batch follows the last one the host applied. One level only. It is
  built on #99's journal: the journal keeps the writes of the last flush interval and the session
  keeps the snapshot it held after the flush before, both moved, not copied. Keeping them costs
  memory in proportion to the session (a second kept-results store, and after a reload the old
  program), so it is opt-in: `SessionOptions::keep_undo`, off by default, `keepUndo` in the C, wasm
  and SDK start options. The fiddle's player turns it on.
- **Hosts.** Both calls are exposed on every host: the Rust API (`nx-ir-runtime` and `nx-api`), the
  C ABI (`nx_session_reload` with a reset-all flag, `nx_session_reload_report`,
  `nx_session_undo_flush`; ABI version 16 to 17), the wasm module (`nx_wasm_session_reload`,
  `nx_wasm_session_reload_report`, `nx_wasm_session_undo_flush`; ABI version 14 to 15) and the
  TypeScript SDK's `NxSession` (`reload(program, { resetAll })`, `undoFlush()`).
- **Session scripts** gain `reload` and `undoFlush` steps, checked against the rebuild model as any
  step, and the stress run draws both with two oracles, so the corpus pins the batches and the
  reports.
- **Docs.** A website reference page on sessions for hosts, with hot reload and undo: where it is the
  same as React Fast Refresh and where it differs.
- **The fiddle's Rust player** (done later on the owner's PC) uses `undo_flush` instead of
  restarting the session on a refused batch, and reloads the running session on a HotReload edit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: a session takes a new program by `reload` and, with `keep_undo`, backs out its
  last flush by `undo_flush`; both are in the C ABI, the session scripts, the stress run and the
  metered report.
- `sdk-wasm`: `NxSession` gains `reload` and `undoFlush`; the module's ABI version rises.
- `fiddle-nx-rust-language`: the player undoes a refused flush instead of restarting the session,
  and a HotReload edit reloads the running session.

## Impact

- `crates/nx-ir-runtime/src/session/`: `mod.rs` (`reload`, `undo_flush`, the undo slot,
  `fail_flush`), `tables.rs` (the journal keeps the last interval's records), `identity.rs` (reload
  paths), `place.rs` (seeding state by reload path, the state declaration check and subtree
  resets), `probe.rs` (panic points).
- `crates/nx-api/src/session.rs`, `crates/nx-ffi/src/lib.rs`, `bindings/c/nx.h` and its README,
  `bindings/dotnet` (`SupportedAbiVersion` to `17`, no new wrapper),
  `bindings/wasm/native/src/lib.rs`, `bindings/wasm/src/{abi,host,types}.ts` and its README.
- `specs/value-stream/runtime/` and its README: new steps, new corpus program pairs, goldens; the
  three suites that replay `.nxcs` files (`packages/value-stream`, `packages/web`,
  `crates/nx-value-stream`) learn undone batches; `crates/nx-ir-runtime/tests/session_stress.rs`
  draws `reload` and `undo_flush`.
- `sites/website/src/content/docs/reference/concepts/`: a new page on sessions for hosts.
- The DrawnUI fiddle's player, in its own repository.
- Depends on `speed-up-session-calls` (#99): the branch starts from it.
