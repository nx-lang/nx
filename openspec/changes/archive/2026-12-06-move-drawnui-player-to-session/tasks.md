## Part 1: NX repository (PR into `feature/template-runtime`)

## 0. Record keys in the image

- [x] 0.1 `crates/nx-ir`: a trailing key-field list on record declarations, behind the required
      feature `record-keys-v1`, written and read. Validation follows the `nx-ir-format` delta.
- [x] 0.2 The compiler writes the list for every emitted record declaration whose type has a key
      clause, own or inherited, in written order.
- [x] 0.3 The TypeScript IR runtime's reader accepts `record-keys-v1` and validates the list, then
      ignores it.
- [x] 0.4 Corpus: a keyed record, an inherited composite key, a record without a key, and a refused
      image without the feature. Regenerate the corpus.

## 1. Value stream version 2 and realized item ops

- [x] 1.1 `crates/nx-value-stream`: raise the header version to `2`. Add `ITEM_REALIZE` (11),
      `ITEM_INDEX` (12) and `ITEM_RELEASE` (13) to the wire codes, encoder and decoder. Refuse
      version `1`.
- [x] 1.2 Encoder support for the realized-item ops in the session's order: each `ITEM_REALIZE`
      after its visit (a template instance's realized items after all of the instance's computations
      and content, in ascending id among them), then
      `ITEM_INDEX` in visit order, then `ITEM_RELEASE` with nested realized items first, then
      `FREE`s.
- [x] 1.3 Rust `HostMirror`: hold realized items (element node, field, index, content). Count
      realized item content as placed. Refuse every invalid case the requirement lists (element not
      live or not an element, foreign field, id realized elsewhere, index or release of an item that
      is not realized, element freed with realized items, by its own `FREE` or inside a freed
      subtree, detached content left unfreed). Don't check how realized item ids are allocated. Add
      `realized items()` / `realized item(id)` and read realized item values back in both value
      forms. A reset releases every realized item.
- [x] 1.4 `packages/value-stream`: the same in the JavaScript wire, mirror and types. `packages/web`
      `DomApplier` refuses realized item ops before applying anything (`dom-applier` delta).
- [x] 1.5 Goldens under `specs/value-stream/`: hand-built streams that realize, replace, re-index
      and release items, reuse a released id, and reset with items realized; refused goldens for
      each refusal in 1.3. Both mirrors read and refuse them alike. Update
      `specs/value-stream/README.md` and `docs/nx-value-stream.md`.

## 2. Session realized items

- [x] 2.1 Live tree: a realized item slot under an element node holding a block position for its
      content, with item and index source cells, its key, and its template and items field ids.
      Realized items are recorded per element in realization order.
- [x] 2.2 `Session::realize_item(node, template, items, index, item, index_param) -> Result<u32>`:
      - validate (the `nx-session-item` refusals), checking the parameter names against the
        template field's declared function type;
      - evaluate at once against the session as the last flush left it, with state and root values
        live;
      - run in its own guarded call: own fuel, stack measured from the call, component and instance
        depth continuing from the element, and `max_live_nodes` counting what it adds;
      - return the realized item for the same key and index, and refuse with `nx-ir-duplicate-key`
        for the same key at another index;
      - allocate the realized item id by the session rule (lowest not realized, not pending, not
        released since the last written batch).

      A failure leaves the session unchanged. Node runs are taken as instances are built. Runs for
      content that is never written are released at the next batch, like freed runs, and a failed
      call restores the whole allocator.
- [x] 2.3 Environment and ownership: the realized item's position takes the element's environment,
      plus the overrides of `provide` blocks in the function's body. A handler made in the function
      body outside a component has no owner. Its results are effects with component `None`, it runs
      in the environment of the realized item's position, and its written overrides are that
      position's override cells.
- [x] 2.4 `Session::release_item(realized item)`: an input. The next flush detaches, frees and writes
      `ITEM_RELEASE`. An item realized and released between flushes writes nothing.
- [x] 2.5 Flush: visit the realized items of a template instance's elements after all of that
      instance's computations and content, in ascending id among that instance's items. Releasing,
      failing, rebuilding, a reset or a freed element releases nested realized items first,
      innermost first. When an element with realized items has its items field changed, compute
      every item's key from the item value's record type (key list from the image, else position;
      one `key` event each; `nx-ir-duplicate-key` on a repeat), match realized items, check each
      kept realized item's new item against the item parameter (a mismatch fails the realized item),
      write item and index cells, emit `ITEM_INDEX` for changed indexes, and release realized items
      whose key is gone. When the template field changes, rebuild each realized item with the same
      id. When an element is freed, release its realized items first.
- [x] 2.6 Failure: realized and released items join `DiscardedInput` (`Item(id)` for a realization
      and `ItemReleased(id)` for a release), the copy-on-write snapshot covers realized item tables,
      and a failed flush restores them.
- [x] 2.7 Encoding: write the new ops in the fixed order, count realized item nodes toward
      `max_live_nodes`, and count strings in realized item content for string frees.
- [x] 2.8 Metered build: `realize_item` reports its sites like any call, and the meter report covers it.
- [x] 2.9 Realized item failures: a computation inside a realized item that fails during a flush
      (any diagnostic but `maxFuel`, `maxLiveNodes` or `maxBatchCells`) makes the realized item
      failed. Drop its content and instances, write `ITEM_REALIZE` with `empty`, keep it realized,
      commit the rest, and record the failure. `Session::item_failures()` returns the last
      successful flush's list. The failure discards the state of the components in the content. A failed
      realized item records its item and index cells and the environment of its position, and is
      rebuilt with fresh state when its item or index cell changes, its template field holds
      another function, or any override or root environment value of its position changes. A
      rebuild that fails again writes no op and is reported again.
- [x] 2.10 Reset releases every realized item (no realized item ops in the reset batch, realized
      item ids restart from `0`). `rebuild`, `rebuilt` and session clones carry realized items.
      Update the `Session` doc comment's list of inputs.
- [x] 2.11 A value hole that held and holds two or more items changes through `LIST_SET`,
      `LIST_SPLICE` and `LIST_MOVE` from the leaf's change list, and any other change writes it whole
      with `SET`. A leaf in a value hole first sets aside the equal run of node-less items at its end.
- [x] 2.12 Cost in proportion to the work: paged copy-on-write tables for the live tree, a guard
      only around a visit that has work, an undo journal for the stream tables in place of a copy,
      an index from stream node to instance and from realized item id to slot, each instance's
      realized items sorted by id and by key hash, a key descriptor cached per record type, and
      `realize_item` reading the one item.
- [x] 2.13 `Session::set_stack_budget(bytes)` and `nx_session_set_stack_budget`: a host that calls
      from different depths of its native stack sets the budget of the calls that follow. A limit
      that the index parameter's check runs into is returned as itself.

## 3. Transports

- [x] 3.1 `crates/nx-ffi`: `nx_session_realize_item(handle, node, template, items, index, item,
      index_param, out_item, out_buffer)`, `nx_session_release_item(handle, item, out_buffer)` and
      `nx_session_item_failures(handle, out_buffer)`. Every export answers through the `NxBuffer`:
      the failures as JSON, or a failed call's diagnostics. Raise `NX_FFI_ABI_VERSION` to `16` and
      the .NET
      `SupportedAbiVersion` to match. Add a C test that realizes an item, flushes and checks the
      `ITEM_REALIZE` op.
- [x] 3.2 `bindings/wasm`: the exports, `realizeItem({…})`, `releaseItem` and `itemFailures` on
      `NxSession` and `WasmSession`, with docs, and ABI `14`. Add a `session.test.ts` case that
      realizes an item over a templated list and reads it back with `HostMirror`.
- [x] 3.3 `crates/nx-api` re-exports, if it wraps the session.

## 4. Conformance and tests

- [x] 4.1 Session scripts: add `realizeItem` and `releaseItem` steps to the runner (Rust) and to the
      script format in `specs/value-stream/README.md`. Expected files record realized items and
      their values, realized item failures of a flush, and `realize_item` failures. `releaseItem`
      numbers count only `realizeItem` steps that realized a new item.
- [x] 4.2 Corpus program `realized-items` (new or under `specs/ir-conformance/`): a keyed and an
      unkeyed templated list, a list mixing keyed and unkeyed records, a template with only `Item`,
      a stateful component in a realized item, a list in a `provide` block whose template reads the
      environment, a handler in a template body, and an `if` that removes the list. Scripts cover
      realization, insert before a realized item, remove an item, switch templates, release,
      realize-and-release before a flush (with a node created in the following flush, to pin when
      the runs are released), a duplicate key at realization, a template that fails at realization,
      a realized item that fails in a later flush and is rebuilt, the unknown-parameter refusal, a
      reset with items realized, a flush failure that discards a realization, a realization followed
      by a dispatch that creates a main-tree node, and a realized item that fails mid-visit (node-id
      order), realized items nested in a realized item's content (visit and release order), a failed
      realized item healed by an environment change, an inherited key shared by two types, and a
      non-integer index parameter refused, a failure caused by state inside an item that is then built
      again by an environment change, an item change and a release (`Fragile`), an items field no
      expression sets (`Solo`), and an id reused after a flush that writes no batch (`Notes`).
      Generate `.nxcs` and `.expected.json`.
- [x] 4.3 Cover every scenario of the `reactive-runtime` delta not covered by 4.2 with further
      session scripts (`Scraps`, `Fragile`, `Solo`, each checked against the rebuild model after
      every step) and with the FFI and wasm tests.
- [x] 4.4 Rebuild model: hold realized items by element path, build them after their element at each
      build, take `realizeItem`/`releaseItem` steps, add the realized item step to identity paths,
      and treat a failed realized item as empty and reported. Hold each item's index (duplicate keys
      in a list no flush matched yet), build each item with fresh state, and hold empty an item
      whose failure dropped component state only while the build finds what the item had from outside
      at the failure (item, index, template function, environment of its position) unchanged.
- [x] 4.5 Session-vs-ordinary validation: for realized items whose list is not inside a `provide`
      block, a realized item's content equals `call_function` of the template with the bound
      arguments. A `provide`-scoped case is checked against a hand-written expected value.
- [x] 4.6 Stress test: extend the session stress test with random realizations and releases, and
      random item edits under realized items. Count the item failures it meets, and require some.
- [x] 4.7 `session_bench`: a list of 10,000 keyed items with 0 and 20 realized items, and a list of
      2,000 with 20, 1,000 and 2,000 realized. Measure realizing, the first flush, an edit to one
      item and an insert at `0` (which computes every key), and record the numbers in design.md and
      the PR.

## 5. Docs and future notes

- [x] 5.1 Docs: a "Realized items" section in the session part of `docs/nx-value-stream.md`, and the
      runtime guide on the website if it covers the session. Say it's the same as a virtualized list
      in React or SwiftUI, then state the differences: the host decides visibility, realized items
      are keyed by the item type's key, and state lasts until the realized item is released.
- [x] 5.2 `specs/future.md`: in "The Session: what was left for later", reword "Items a host
      instantiates lazily" so that realized items cover function-valued templates. Keep the
      `for`-block range and the whole-list transfer of items as open items. Move "Hosts still to
      move" to point at this change.
- [x] 5.3 Run `openspec validate move-drawnui-player-to-session --strict`, `cargo test` for the
      touched crates, `cargo test --features metered`, the value-stream and wasm package tests, and
      the FFI and .NET tests.

## Part 2: Fiddle repository (`DrawnUi.FiddleEngine`, via Remote Control on the owner's machine)

## 6. Player on the session

- [x] 6.1 On a fiddle branch: point `nx/rust/Cargo.toml` at a sibling checkout of
      `feature/template-runtime` by path (`nx-ir-runtime`, `nx-value`, `nx-value-stream`). Record in
      the manifest's comment that this state must not merge into main. Build the images with
      `@nx-lang/sdk-wasm` from the same checkout.
- [x] 6.2 Move the fiddle's `nx` language `@nx-lang/*` pins to packs built from the same checkout,
      since the compiler writes `record-keys-v1`. Run the fiddle's TypeScript tests.
- [x] 6.3 Before changing code, run `the_walk_an_event_costs` and record the per-event numbers.
- [x] 6.4 Replace `InstanceTree` and its passes with `Session::start("root", …)`. The player keeps
      `RuntimeOptions`-equivalent `SessionOptions` (fuel, stack budget from
      `emscripten_stack_get_free`).
- [x] 6.5 Op applier: a node-id map to `Drawn` entries, each keeping its set properties, children
      and cell hosts. `CREATE`/`INSTANCE` build controls, `SET` goes through the generated setters
      (absent means default), list ops become child operations, `FREE` drops, and the realized-item
      ops drive cell hosts. Keep the "same hooks or rebuild in place" rule on handler-field and
      templated-ness changes. After `ITEM_INDEX`, call `items_changed` for the affected indexes.
      Keep `LEFT_OUT`, the "NX: no X" stand-in, `DesignerAction`, and the once-per-program notices.
- [x] 6.6 Events:
      - clone the `Session` (also before each realized item bind), build a dispatch batch with
        `nx-value-stream`'s encoder, and call `dispatch` and then `flush`;
      - decode the batch and update the node-id, token and realized item tables at once;
      - check its nesting, and on refusal restore the clone and report; hold the event's effects
        until its batch is taken;
      - change the controls after the event (`cx.after`);
      - tag hooks with the session's generation and drop events from an earlier program.

      Remove `rebind`. Route effects and realized item failures to the console as today.
- [x] 6.7 Realized items: in `bind_cell`, realize an item for (node, `ItemTemplate`, `ItemsSource`,
      index, the catalog's item and index parameter names), flush, and draw it. Keep items realized
      across recycling, up to `MAX_REALIZED_ITEMS` (1,000), releasing the least recently bound past
      that. Never release a
      realized item a batch released. Realize again the items a failed flush discarded on their next
      bind. Remove the second tree, `cell_render`, `drop_cell_nodes` and the items comparison. Name
      a failing template once and leave the realized item empty.
- [x] 6.8 Runs: start a new session per run. Apply its first batch to a `HostMirror`, match the read
      value against the standing controls by position with `takes`, remap node ids and tokens, drop
      the old realized items, and reset DrawnUI's items.
- [x] 6.9 Nesting: count controls from the node map, with realized items continuing their list's
      depth. Keep `MAX_NESTING`, and drop component counting in favor of the session's
      `maxComponentDepth`.
- [x] 6.10 Keep the `patches`, `mounts` and `last_event_costs` counters meaningful (patches are setter
      calls and mounts are control builds).
- [x] 6.11 Tests: keep all 27 headless tests passing, rewritten where they read tree keys. Add a
      `HostMirror` check after every batch in the tests, plus tests for env tokens in realized
      items, realized item state across an insert with a keyed item type, a handler in a template
      body, a control that gains a bound event or a template, two events in one frame where the
      first changes the second's token, a nesting refusal that restores the session, a run that
      keeps scroll and resets realized item state, the realized-item cap, and a realized item that
      fails after a handler changes its item. Run `npm run test:nx:rust` and `browser-check.mjs`.
- [x] 6.12 Run `the_walk_an_event_costs` again and record both numbers in the fiddle PR, set against
      the 709 µs / 65 controls baseline.
- [x] 6.13 Open the fiddle PR as a draft. It merges only after an NX release carries the session and
      the pins move to published crates. Deferred by the owner's OK to merge: the fiddle branch
      `nx-session` stays local on BretPC until an NX release carries the session.

## 7. Archive

- [x] 7.1 After the owner accepts both parts, sync the deltas and archive the change on the NX PR, in
      the same commit as any hand edits the deltas can't make.
