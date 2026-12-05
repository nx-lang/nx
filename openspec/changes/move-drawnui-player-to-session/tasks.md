## Part 1: NX repository (PR into `feature/template-runtime`)

## 1. Value stream version 2 and cell ops

- [ ] 1.1 `crates/nx-value-stream`: raise the header version to `2`. Add `CELL` (10), `CELL_INDEX` (11)
      and `CELL_CLOSE` (12) to the wire codes, encoder and decoder. Refuse version `1`.
- [ ] 1.2 Cell ids: their own allocator in the producer (lowest free id, freed from the next batch), and
      the op order rule (CELL after content creation, then CELL_INDEX, then CELL_CLOSE, ascending id).
- [ ] 1.3 Rust `HostMirror`: hold open cells (element node, field, index, content). Count cell content
      as placed. Refuse every invalid case the requirement lists (element not live or not an element,
      foreign field, id open elsewhere, index or close of a cell that is not open, element freed with
      open cells, detached content left unfreed). Add `cells()` / `cell(id)` and read cell values back
      in both value forms. A reset closes every cell.
- [ ] 1.4 `packages/value-stream`: the same in the JavaScript wire, mirror and types. `packages/web`
      `DomApplier` refuses cell ops with an error naming the op.
- [ ] 1.5 Goldens under `specs/value-stream/`: hand-built streams that open, replace, re-index and
      close cells, reuse a closed id, and reset with cells open; refused goldens for each refusal
      in 1.3. Both mirrors read and refuse them alike. Update `specs/value-stream/README.md` and
      `docs/nx-value-stream.md`.

## 2. Session cells

- [ ] 2.1 Live tree: a cell slot under an element node holding a block position for its content, with
      item and index source cells, its key, and its template and items field ids. Cells are recorded
      per element in open order.
- [ ] 2.2 `Session::open_cell(node, template, items, index) -> Result<u32>`: validate (the
      `nx-session-cell` refusals), read the template's declared function type from the image, bind
      the item and index parameters by type, evaluate at once in its own guarded call (own fuel, stack
      measured from the call, component and instance depth continuing from the element), and return
      an existing open cell for the same key. A failure leaves the session unchanged.
- [ ] 2.3 Environment and ownership: the cell's position takes the element's environment, plus the
      overrides where the function is written. A handler made in the function body outside a
      component has no owner, and its results are effects with component `None`.
- [ ] 2.4 `Session::close_cell(cell)`: an input. The next flush detaches, frees and writes
      `CELL_CLOSE`.
- [ ] 2.5 Flush: when an element's items field changes, match open cells by key (key clause or index,
      `key` events charged like for rows, `nx-ir-duplicate-key` on a repeat), write item and index
      cells, emit `CELL_INDEX` for changed indexes, and close cells whose key is gone. When the
      template field changes, rebuild each open cell with the same id. When an element is freed,
      close its cells first.
- [ ] 2.6 Failure: opened and closed cells join `DiscardedInput` (`Cell(id)` for an open and
      `CellClosed(id)` for a close), the copy-on-write snapshot covers cell tables, and a failed flush
      restores them.
- [ ] 2.7 Encoding: write the new ops in the fixed order, count cell nodes toward `max_live_nodes`, and
      count strings in cell content for string frees.
- [ ] 2.8 Metered build: `open_cell` reports its sites like any call, and the meter report covers it.

## 3. Transports

- [ ] 3.1 `crates/nx-ffi`: `nx_session_open_cell(handle, node, template, items, index, out_cell)` and
      `nx_session_close_cell(handle, cell)`. Raise `NX_FFI_ABI_VERSION` to `16` and the .NET
      `SupportedAbiVersion` to match. Add a C test that opens a cell, flushes and checks the `CELL`
      op.
- [ ] 3.2 `bindings/wasm`: the exports, `openCell` and `closeCell` on `NxSession` and `WasmSession`,
      with docs, and ABI `14`. Add a `session.test.ts` case that opens a cell over a templated list and
      reads it back with `HostMirror`.
- [ ] 3.3 `crates/nx-api` re-exports, if it wraps the session.

## 4. Conformance and tests

- [ ] 4.1 Session scripts: add `openCell` and `closeCell` steps to the runner (Rust) and to the
      script format in `specs/value-stream/README.md`. Expected files record open cells and their
      values, and opened-cell failures.
- [ ] 4.2 Corpus program `cells` (new or under `specs/ir-conformance/`): a keyed and an unkeyed
      templated list, a template with only `Item`, a stateful component in a cell, a list in a
      `provide` block whose template reads the environment, a handler in a template body, and an
      `if` that removes the list. Scripts cover open, insert before an open cell, remove an item,
      switch templates, close, a failing template, the ambiguous-type refusal, and a flush failure
      that discards an open. Generate `.nxcs` and `.expected.json`.
- [ ] 4.3 Unit tests for every scenario of the `reactive-runtime` delta not covered by 4.2.
- [ ] 4.4 Session-vs-ordinary validation: a cell's content equals `call_function` of the template
      with the bound arguments, evaluated in the element's environment.
- [ ] 4.5 Stress test: extend the session stress test with random cell opens and closes, and random
      item edits under open cells.
- [ ] 4.6 `session_bench`: a list of 10,000 keyed items with 20 open cells; measure an edit to one
      item.

## 5. Docs and future notes

- [ ] 5.1 Docs: a "Cells" section in the session part of `docs/nx-value-stream.md`, and the runtime
      guide on the website if it covers the session. Say it's the same as a virtualized list in React
      or SwiftUI, then state the differences: the host decides visibility, cells are keyed by the item
      type's key, and state lasts until the cell closes.
- [ ] 5.2 `specs/future.md`: in "The Session: what was left for later", reword "Items a host
      instantiates lazily" so that cells cover function-valued templates. Keep the `for`-block range
      and the whole-list transfer of items as open items. Move "Hosts still to move" to point at this
      change.
- [ ] 5.3 Run `openspec validate move-drawnui-player-to-session --strict`, `cargo test` for the
      touched crates, `cargo test --features metered`, the value-stream and wasm package tests, and
      the FFI and .NET tests.

## Part 2: Fiddle repository (`DrawnUi.FiddleEngine`, via Remote Control on the owner's machine)

## 6. Player on the session

- [ ] 6.1 On a fiddle branch: point `nx/rust/Cargo.toml` at a sibling checkout of
      `feature/template-runtime` by path (`nx-ir-runtime`, `nx-value`, `nx-value-stream`). Record in
      the manifest's comment that this state must not merge into main. Build the images with
      `@nx-lang/sdk-wasm` from the same checkout.
- [ ] 6.2 Before changing code, run `the_walk_an_event_costs` and record the per-event numbers.
- [ ] 6.3 Replace `InstanceTree` and its passes with `Session::start("root", …)`. The player keeps
      `RuntimeOptions`-equivalent `SessionOptions` (fuel, stack budget from
      `emscripten_stack_get_free`).
- [ ] 6.4 Op applier: a node-id map to `Drawn` entries. `CREATE`/`INSTANCE` build controls, `SET`
      goes through the generated setters (absent means default), list ops become child operations,
      `FREE` drops, and the cell ops drive cell hosts. Keep the "same hooks or rebuild in place" rule
      on handler-field changes. Keep `LEFT_OUT`, the "NX: no X" stand-in, `DesignerAction`, and the
      once-per-program notices.
- [ ] 6.5 Events: build dispatch batches with `nx-value-stream`'s encoder from the handler token and
      payload, call `dispatch` then `flush`, and draw after the event (`cx.after`). Remove `rebind`.
      Route effects to the console as today.
- [ ] 6.6 Cells: in `bind_cell`, open a cell for (node, `ItemTemplate`, `ItemsSource`, index), flush,
      and draw it. Keep cells open across recycling. Remove the second tree, `cell_render`,
      `drop_cell_nodes` and the items comparison. Name a failing template once and leave the cell
      empty.
- [ ] 6.7 Nesting: count controls from the node map, with cells continuing their list's depth. Keep
      `MAX_NESTING`, and drop component counting in favor of the session's `maxComponentDepth`.
- [ ] 6.8 Keep the `patches`, `mounts` and `last_event_costs` counters meaningful (patches are setter
      calls and mounts are control builds).
- [ ] 6.9 Tests: keep all 27 headless tests passing, rewritten where they read tree keys. Add a
      `HostMirror` check after every batch in the tests, plus tests for env tokens in cells, cell
      state across an insert with a keyed item type, a handler in a template body, a control that
      gains a bound event, and two events in one frame. Run `npm run test:nx:rust` and
      `browser-check.mjs`.
- [ ] 6.10 Run `the_walk_an_event_costs` again and record both numbers in the fiddle PR, set against
      the 709 µs / 65 controls baseline.
- [ ] 6.11 Open the fiddle PR as a draft. It merges only after an NX release carries the session and
      the pins move to published crates.

## 7. Archive

- [ ] 7.1 After the owner accepts both parts, sync the deltas and archive the change on the NX PR, in
      the same commit as any hand edits the deltas can't make.
