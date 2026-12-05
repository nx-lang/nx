## Why

The session of `add-reactive-template-runtime` is on `feature/template-runtime`, and no host uses it
yet. The DrawnUI fiddle's `nx-rust` player still pins NX 0.12.0 and drives the instance tree that
the session replaced. It walks the whole render after every event and diffs it against its own
mirror by position. Measured on 2026-10-09, an event cost about 10 µs for each control of the
component that changed, or 709 µs for a template of 65 controls. Moving the player is phase 5 of the
template-runtime plan. It is also the first real host to test the session's API before phase 4 copies
it into TypeScript.

One thing the player needs has no session API: *cells*. DrawnUI makes a list's cells only while they
are in view, and it calls the list's `ItemTemplate` once for each cell it binds. In a session, a
function-valued property reaches the host as a function value: a module and a name, which the host
can't call. Today the player gets around this by calling `call_function` beside a second instance
tree. That means cells get no environment from where the list is placed (a list in a dark `provide`
block draws light tokens), and a cell's state lives outside anything the session tracks.

## What Changes

- **Session cells.** A host can ask a session to *open a cell*: the output of an element's
  function-valued property (`ItemTemplate`), called for one item of one of the element's list
  properties (`ItemsSource`). The cell is part of the live tree. It is placed under the element, in
  the environment of the element's position, and is kept up to date like any other output. Its ops
  go in the same batches. A cell is keyed by its item's key when the item type has one, and by
  position otherwise. A change to the items keeps cells whose key remains, moves their index, and
  closes cells whose item is gone. A host closes a cell when it no longer wants it.
- **Stream ops for cells.** The value stream gets `CELL`, `CELL_INDEX` and `CELL_CLOSE`, and its
  version goes to `2`. The Rust and JavaScript mirrors hold cells beside the root. `DomApplier`
  refuses them.
- **Every transport.** `Session::open_cell` and `close_cell` in Rust, `nx_session_open_cell` and
  `nx_session_close_cell` in the C ABI (ABI 16), and `openCell` and `closeCell` on the wasm SDK's
  session (ABI 14).
- **The fiddle's `nx-rust` player runs a session.** It applies batches straight to DrawnUI for Rust
  controls by node id, sends events as dispatch batches, and opens a cell for each cell DrawnUI
  binds. It keeps what the player promises today: the player stays loaded, scroll positions survive
  edits, a control whose bound events change is replaced, stale events do nothing, the draw after an
  event is deferred, unsupported members are named once, and nesting is limited. It loses the second
  tree, the `rebind` walk and the 100,000-item comparison of `ItemsSource` on every patch.
- **BREAKING (fiddle):** the player's tree keys (`root/…`, `cell/{list}/{index}`) are replaced by
  stream node ids and cell ids. A handler written in a template outside any component's body runs
  as a root handler does, where today it is reported inert.

Not in this change: a lazy range of a `for` block's rows (kept in `specs/future.md`), sending a large
items list by range instead of whole, the fiddle's TypeScript `nx` language (it keeps
`@nx-lang/ir-runtime`), the TypeScript session (phase 4), and merging `feature/template-runtime` into
`main`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: cells; a failed call and the C ABI cover them.
- `value-stream`: version `2`, the cell ops, and cells in the mirrors.
- `sdk-wasm`: the session's `openCell` and `closeCell`.
- `fiddle-nx-rust-language`: the player runs a session, and cells get the list's environment.

## Impact

- `crates/nx-ir-runtime/src/session/`: cell slots in the live tree, `open_cell` and `close_cell`,
  cell keys, closing cells when an element or its item leaves, and encoding the new ops.
- `crates/nx-value-stream` and `packages/value-stream`: the version, the ops, mirror cells, and new
  goldens. `packages/web`'s `DomApplier` refuses cell ops.
- `crates/nx-ffi` and `bindings/wasm`: the exports, and the ABI versions (the .NET
  `SupportedAbiVersion` follows the FFI).
- `specs/value-stream/runtime/`: session scripts with cell steps.
- Docs: the session section of `docs/nx-value-stream.md` and the runtime guide.
- The fiddle repository (`DrawnUi.FiddleEngine`, `nx/rust/`): built against a sibling NX checkout
  by path until the feature branch ships in a release, and done through Remote Control on the owner's
  machine.
