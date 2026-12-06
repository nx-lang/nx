## Why

The session of `add-reactive-template-runtime` is on `feature/template-runtime`, and no host uses it
yet. The DrawnUI fiddle's `nx-rust` player still pins NX 0.12.0 and drives the instance tree that
the session replaced. It walks the whole render after every event and diffs it against its own
mirror by position. Measured on 2026-10-09, an event cost about 10 µs for each control of the
component that changed, or 709 µs for a template of 65 controls. Moving the player is phase 5 of the
template-runtime plan. It is also the first real host to test the session's API before phase 4 copies
it into TypeScript.

One thing the player needs has no session API: *realized items*. DrawnUI makes a list's realized
items only while they are in view, and it calls the list's `ItemTemplate` once for each realized
item it binds. In a session, a function-valued property reaches the host as a function value: a
module and a name, which the host can't call. Today the player gets around this by calling
`call_function` beside a second instance tree. That means realized items get no environment from
where the list is placed (a list in a dark `provide` block draws light tokens), and a realized
item's state lives outside anything the session tracks.

## What Changes

- **Session realized items.** A host can ask a session to *realize an item*: the output of an
  element's function-valued property (`ItemTemplate`), called for one item of one of the element's
  list properties (`ItemsSource`). The realized item is part of the live tree. It is placed under
  the element, in the environment of the element's position, and is kept up to date like any other
  output. Its ops go in the same batches. The host names the function's item and index parameters. A
  realized item is keyed by its item value's record type key clause, and by position otherwise. A
  change to the items keeps realized items whose key remains, moves their index, and releases
  realized items whose item is gone. A realized item that fails in a later flush is emptied and
  reported, and the rest of the flush commits. A reset releases every realized item. A host releases
  a realized item when it no longer wants it.
- **Record keys in the image.** Record declarations carry their key fields behind `record-keys-v1`,
  so the session can key items whose static type is a type parameter.
- **Stream ops for realized items.** The value stream gets `ITEM_REALIZE`, `ITEM_INDEX` and
  `ITEM_RELEASE` (codes 11–13), and its version goes to `2`. The Rust and JavaScript mirrors hold
  realized items beside the root. `DomApplier` refuses them.
- **Every transport.** `Session::realize_item` and `release_item` in Rust, `nx_session_realize_item` and
  `nx_session_release_item` in the C ABI (ABI 16), and `realizeItem` and `releaseItem` on the wasm SDK's
  session (ABI 14). Each transport can read the last flush's realized item failures.
- **The fiddle's `nx-rust` player runs a session.** It applies batches straight to DrawnUI for Rust
  controls by node id, sends events as dispatch batches, and realizes an item for each cell
  DrawnUI binds. Each run is still a new session; controls are kept across runs by one positional
  match of the new session's first value. It keeps what the player promises today: the player stays
  loaded, scroll positions survive edits, a control whose bound events change is replaced, stale
  events do nothing, the draw after an event is deferred, unsupported members are named once, and
  nesting is limited. It loses the second tree, the `rebind` walk and the player's own 100,000-item
  comparison of `ItemsSource` on every patch. The session still compares and keys the list on each
  change, and it writes the change with list ops, so the host no longer reads the whole list again.
- **BREAKING (fiddle):** the player's tree keys (`root/…`, `cell/{list}/{index}`) are
  replaced by stream node ids and realized item ids. A handler written in a template outside any
  component's body runs as a root handler does, where today it is reported inert.

Not in this change: a lazy range of a `for` block's rows (kept in `specs/future.md`), sending a large
items list by range instead of whole, the fiddle's TypeScript `nx` language (it keeps
`@nx-lang/ir-runtime`), the TypeScript session (phase 4), and merging `feature/template-runtime` into
`main`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: realized items, realized item keys, realized item failures, reset, and the
  input, handler, dispatch, flush-order, op-order, string, failure, C ABI and script requirements
  that name them.
- `nx-ir-format`: record key fields behind `record-keys-v1`.
- `dom-applier`: refuses realized item ops.
- `value-stream`: version `2`, the realized-item ops, and realized items in the mirrors.
- `sdk-wasm`: the session's `realizeItem` and `releaseItem`.
- `fiddle-nx-rust-language`: the player runs a session, and realized items get the list's environment.

## Impact

- `crates/nx-ir-runtime/src/session/`: realized item slots in the live tree, `realize_item` and
  `release_item`, realized item keys, releasing realized items when an element or its item leaves,
  and encoding the new ops.
- `crates/nx-value-stream` and `packages/value-stream`: the version, the ops, mirror realized items,
  and new goldens. `packages/web`'s `DomApplier` refuses realized item ops.
- `crates/nx-ir`, the compiler and the TypeScript reader: record key fields.
- `crates/nx-ffi` and `bindings/wasm`: the exports, and the ABI versions (the .NET
  `SupportedAbiVersion` follows the FFI).
- `specs/value-stream/runtime/`: session scripts with realized item steps.
- Docs: the session section of `docs/nx-value-stream.md` and the runtime guide.
- `@nx-lang/ir-runtime` must be released with the compiler that writes `record-keys-v1`: an older
  reader refuses any module with a keyed record. The fiddle's `nx` pins move with the compiler.
- The fiddle repository (`DrawnUi.FiddleEngine`, `nx/rust/`): built against a sibling NX checkout
  by path until the feature branch ships in a release, and done through Remote Control on the owner's
  machine.
