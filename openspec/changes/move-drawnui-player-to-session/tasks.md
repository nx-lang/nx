## Part 1: NX repository (PR into `feature/template-runtime`)

## 0. Record keys in the image

- [ ] 0.1 `crates/nx-ir`: a trailing key-field list on record declarations, behind the required
      feature `record-keys-v1`, written and read. Validation follows the `nx-ir-format` delta.
- [ ] 0.2 The compiler writes the list for every emitted record declaration whose type has a key
      clause, own or inherited, in written order.
- [ ] 0.3 The TypeScript IR runtime's reader accepts `record-keys-v1` and validates the list, then
      ignores it.
- [ ] 0.4 Corpus: a keyed record, an inherited composite key, a record without a key, and a refused
      image without the feature. Regenerate the corpus.

## 1. Value stream version 2 and cell ops

- [ ] 1.1 `crates/nx-value-stream`: raise the header version to `2`. Add `CELL` (11), `CELL_INDEX` (12)
      and `CELL_CLOSE` (13) to the wire codes, encoder and decoder. Refuse version `1`.
- [ ] 1.2 Encoder support for the cell ops in the session's order: each `CELL` after its visit (an
      element's cells right after the element, in ascending id), then `CELL_INDEX` in visit order, then
      `CELL_CLOSE` with nested cells first, then `FREE`s.
- [ ] 1.3 Rust `HostMirror`: hold open cells (element node, field, index, content). Count cell content
      as placed. Refuse every invalid case the requirement lists (element not live or not an element,
      foreign field, id open elsewhere, index or close of a cell that is not open, element freed with
      open cells, by its own `FREE` or inside a freed subtree, detached content left unfreed). Don't
      check how cell ids are allocated. Add `cells()` / `cell(id)` and read cell values back
      in both value forms. A reset closes every cell.
- [ ] 1.4 `packages/value-stream`: the same in the JavaScript wire, mirror and types. `packages/web`
      `DomApplier` refuses cell ops before applying anything (`dom-applier` delta).
- [ ] 1.5 Goldens under `specs/value-stream/`: hand-built streams that open, replace, re-index and
      close cells, reuse a closed id, and reset with cells open; refused goldens for each refusal
      in 1.3. Both mirrors read and refuse them alike. Update `specs/value-stream/README.md` and
      `docs/nx-value-stream.md`.

## 2. Session cells

- [ ] 2.1 Live tree: a cell slot under an element node holding a block position for its content, with
      item and index source cells, its key, and its template and items field ids. Cells are recorded
      per element in open order.
- [ ] 2.2 `Session::open_cell(node, template, items, index, item, index_param) -> Result<u32>`:
      - validate (the `nx-session-cell` refusals), checking the parameter names against the
        template field's declared function type;
      - evaluate at once against the session as the last flush left it, with state and root values
        live;
      - run in its own guarded call: own fuel, stack measured from the call, component and instance
        depth continuing from the element, and `max_live_nodes` counting what it adds;
      - return the open cell for the same key and index, and refuse with `nx-ir-duplicate-key` for the
        same key at another index;
      - allocate the cell id by the session rule (lowest not open, not pending, not closed since the
        last written batch).

      A failure leaves the session unchanged. Node runs are taken as instances are built. Runs for
      content that is never written are released at the next batch, like freed runs, and a failed
      call restores the whole allocator.
- [ ] 2.3 Environment and ownership: the cell's position takes the element's environment, plus the
      overrides of `provide` blocks in the function's body. A handler made in the function body
      outside a component has no owner. Its results are effects with component `None`, it runs in the
      environment of the cell's position, and its written overrides are that position's override
      cells.
- [ ] 2.4 `Session::close_cell(cell)`: an input. The next flush detaches, frees and writes
      `CELL_CLOSE`. A cell opened and closed between flushes writes nothing.
- [ ] 2.5 Flush: visit an element's open cells right after the element's own computations and content,
      in ascending id. Closing, failing, rebuilding, a reset or a freed element closes nested cells
      first, innermost first. When an element with open cells
      has its items field changed, compute every item's key from the item value's record type (key
      list from the image, else position; one `key` event each; `nx-ir-duplicate-key` on a repeat),
      match open cells, check each kept cell's new item against the item parameter (a mismatch fails
      the cell), write item and index
      cells, emit `CELL_INDEX` for changed indexes, and close cells whose key is gone. When the
      template field changes, rebuild each open cell with the same id. When an element is freed,
      close its cells first.
- [ ] 2.6 Failure: opened and closed cells join `DiscardedInput` (`Cell(id)` for an open and
      `CellClosed(id)` for a close), the copy-on-write snapshot covers cell tables, and a failed flush
      restores them.
- [ ] 2.7 Encoding: write the new ops in the fixed order, count cell nodes toward `max_live_nodes`, and
      count strings in cell content for string frees.
- [ ] 2.8 Metered build: `open_cell` reports its sites like any call, and the meter report covers it.
- [ ] 2.9 Cell failures: a computation inside a cell that fails during a flush (any diagnostic but
      `maxFuel`, `maxLiveNodes` or `maxBatchCells`) makes the cell failed. Drop its content and
      instances, write `CELL` with `empty`, keep it open, commit the rest, and record the failure.
      `Session::cell_failures()` returns the last successful flush's list. A failed cell keeps its
      record of reads and is rebuilt when any of them changes.
- [ ] 2.10 Reset closes every cell (no cell ops in the reset batch, cell ids restart from `0`).
      `rebuild`, `rebuilt` and session clones carry cells. Update the `Session` doc comment's list of
      inputs.

## 3. Transports

- [ ] 3.1 `crates/nx-ffi`: `nx_session_open_cell(handle, node, template, items, index, item,
      index_param, out_cell)`, `nx_session_close_cell(handle, cell)` and
      `nx_session_cell_failures(handle)`. Raise `NX_FFI_ABI_VERSION` to `16` and the .NET
      `SupportedAbiVersion` to match. Add a C test that opens a cell, flushes and checks the `CELL`
      op.
- [ ] 3.2 `bindings/wasm`: the exports, `openCell({…})`, `closeCell` and `cellFailures` on `NxSession`
      and `WasmSession`,
      with docs, and ABI `14`. Add a `session.test.ts` case that opens a cell over a templated list and
      reads it back with `HostMirror`.
- [ ] 3.3 `crates/nx-api` re-exports, if it wraps the session.

## 4. Conformance and tests

- [ ] 4.1 Session scripts: add `openCell` and `closeCell` steps to the runner (Rust) and to the
      script format in `specs/value-stream/README.md`. Expected files record open cells and their
      values, cell failures of a flush, and opened-cell failures. `closeCell` numbers count only
      `openCell` steps that opened a new cell.
- [ ] 4.2 Corpus program `cells` (new or under `specs/ir-conformance/`): a keyed and an unkeyed
      templated list, a list mixing keyed and unkeyed records, a template with only `Item`, a
      stateful component in a cell, a list in a
      `provide` block whose template reads the environment, a handler in a template body, and an
      `if` that removes the list. Scripts cover open, insert before an open cell, remove an item,
      switch templates, close, open-and-close before a flush (with a node created in the following flush, to pin when the runs are released), a duplicate key at open, a template that
      fails at open, a cell that fails in a later flush and is rebuilt, the unknown-parameter refusal,
      a reset with cells open, a flush failure that discards an open, an open followed by a dispatch
      that creates a main-tree node, and a cell that fails mid-visit (node-id order), cells nested in a cell's content (visit and
      close order), a failed cell healed by an environment change, an inherited key shared by two
      types, and a non-integer index parameter refused. Generate `.nxcs` and `.expected.json`.
- [ ] 4.3 Unit tests for every scenario of the `reactive-runtime` delta not covered by 4.2.
- [ ] 4.4 Rebuild model: hold open cells by element path, build them after their element at each
      build, take `openCell`/`closeCell` steps, add the cell step to identity paths, and treat a failed
      cell as empty and reported.
- [ ] 4.5 Session-vs-ordinary validation: for cells whose list is not inside a `provide` block, a
      cell's content equals `call_function` of the template with the bound arguments. A
      `provide`-scoped case is checked against a hand-written expected value.
- [ ] 4.6 Stress test: extend the session stress test with random cell opens and closes, and random
      item edits under open cells.
- [ ] 4.7 `session_bench`: a list of 10,000 keyed items with 20 open cells. Measure an edit to one
      item and an insert at `0` (which computes every key), and record both numbers in the PR.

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
- [ ] 6.2 Move the fiddle's `nx` language `@nx-lang/*` pins to packs built from the same checkout,
      since the compiler writes `record-keys-v1`. Run the fiddle's TypeScript tests.
- [ ] 6.3 Before changing code, run `the_walk_an_event_costs` and record the per-event numbers.
- [ ] 6.4 Replace `InstanceTree` and its passes with `Session::start("root", …)`. The player keeps
      `RuntimeOptions`-equivalent `SessionOptions` (fuel, stack budget from
      `emscripten_stack_get_free`).
- [ ] 6.5 Op applier: a node-id map to `Drawn` entries, each keeping its set properties, children and
      cell hosts. `CREATE`/`INSTANCE` build controls, `SET`
      goes through the generated setters (absent means default), list ops become child operations,
      `FREE` drops, and the cell ops drive cell hosts. Keep the "same hooks or rebuild in place" rule
      on handler-field and templated-ness changes. After `CELL_INDEX`, call `items_changed` for the
      affected indexes. Keep `LEFT_OUT`, the "NX: no X" stand-in, `DesignerAction`, and the
      once-per-program notices.
- [ ] 6.6 Events:
      - clone the `Session` (also before each cell bind), build a dispatch batch with `nx-value-stream`'s encoder, and call
        `dispatch` and then `flush`;
      - decode the batch and update the node-id, token and cell tables at once;
      - check its nesting, and on refusal restore the clone and report; hold the event's effects
        until its batch is taken;
      - change the controls after the event (`cx.after`);
      - tag hooks with the session's generation and drop events from an earlier program.

      Remove `rebind`. Route effects and cell failures to the console as today.
- [ ] 6.7 Cells: in `bind_cell`, open a cell for (node, `ItemTemplate`, `ItemsSource`, index, the
      catalog's item and index parameter names), flush, and draw it. Keep cells open across
      recycling, up to 1,000, closing the least recently bound past that. Never close a cell a batch
      closed. Reopen cells a failed flush discarded on their next bind. Remove the second tree, `cell_render`,
      `drop_cell_nodes` and the items comparison. Name a failing template once and leave the cell
      empty.
- [ ] 6.8 Runs: start a new session per run. Apply its first batch to a `HostMirror`, match the read
      value against the standing controls by position with `takes`, remap node ids and tokens, drop
      the old cells, and reset DrawnUI's items.
- [ ] 6.9 Nesting: count controls from the node map, with cells continuing their list's depth. Keep
      `MAX_NESTING`, and drop component counting in favor of the session's `maxComponentDepth`.
- [ ] 6.10 Keep the `patches`, `mounts` and `last_event_costs` counters meaningful (patches are setter
      calls and mounts are control builds).
- [ ] 6.11 Tests: keep all 27 headless tests passing, rewritten where they read tree keys. Add a
      `HostMirror` check after every batch in the tests, plus tests for env tokens in cells, cell
      state across an insert with a keyed item type, a handler in a template body, a control that
      gains a bound event or a template, two events in one frame where the first changes the
      second's token, a nesting refusal that restores the session, a run that keeps scroll and
      resets cell state, the open-cell cap, and a cell that fails after a handler changes its
      item. Run `npm run test:nx:rust` and
      `browser-check.mjs`.
- [ ] 6.12 Run `the_walk_an_event_costs` again and record both numbers in the fiddle PR, set against
      the 709 µs / 65 controls baseline.
- [ ] 6.13 Open the fiddle PR as a draft. It merges only after an NX release carries the session and
      the pins move to published crates.

## 7. Archive

- [ ] 7.1 After the owner accepts both parts, sync the deltas and archive the change on the NX PR, in
      the same commit as any hand edits the deltas can't make.
