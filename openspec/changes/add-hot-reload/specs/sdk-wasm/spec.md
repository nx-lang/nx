## MODIFIED Requirements

### Requirement: The wasm SDK runs a reactive session over a built program
The SDK SHALL start a session of `reactive-runtime` over a program artifact it built, for a root
entrypoint with arguments and root environment values in the SDK's value form, and SHALL return a
session object with `dispatch`, `setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`,
`flush`, `reset`, `reload`, `undoFlush` and `dispose`, and an `itemFailures()` method.
`realizeItem({ node, template, items, index, item, indexParam })` SHALL name the element by its
stream node id and its fields and parameters by name, and SHALL return the realized item's id.
`releaseItem(realized item)` SHALL return nothing. `itemFailures()` SHALL return the realized item
failures of the last successful flush, each a realized item id and the SDK's diagnostics.
`reload(program, { resetAll })` SHALL take another program artifact the SDK built, which the caller
may dispose after the call, and an optional `resetAll` that starts every component instance over,
and SHALL return `{ batch, report }`: the reload's reset batch and the report of the instances that
started over, `{ all, changed, below, unmatched }`, where `all` is a boolean and each list holds `{
component, module, path }` entries as `reactive-runtime` gives them. `startSession` SHALL take a
`keepUndo` option, off by default, which starts the session with `keep_undo`; without it
`undoFlush()` SHALL throw `nx-session-undo`. `undoFlush()` SHALL return the discarded inputs,
written as a failed flush's note writes them. The first batch and each flush's and reload's batch
SHALL be returned as a `Uint8Array` the caller owns, copied out of the module's memory before the
result is released, and a flush that writes no batch SHALL return `undefined`. `dispatch` SHALL take
the bytes `@nx-lang/value-stream` encodes and SHALL return the effects and the stale tokens. A
failed call SHALL throw the SDK's diagnostics error and SHALL leave the session usable; a failed
`reload` or `undoFlush` that returns diagnostics SHALL leave it as it was. A panic in the module
traps and ends the instance, as for every call. A root argument or a dispatch value in the SDK's
value form MAY hold a markup formula in host form (`{ "$type": "$content", … }`, `nx-ir-format`),
which the session SHALL enter as the Rust runtime enters one and place where the program puts it.
The batches hold none, and the mirror and `DomApplier` of `@nx-lang/value-stream` and `@nx-lang/web`
that a page applies them with SHALL accept the content type kind `6` all the same, as `value-stream`
requires. The module SHALL be built with the guard meter. Adding the exports SHALL raise the ABI
version, to `15` for `reload` and `undoFlush`, and the SDK SHALL still expose no `evaluateNx()`.


#### Scenario: A browser host drives a counter end to end
- **WHEN** a page builds a `Counter` program with the SDK, starts a session, applies the first batch
  with `DomApplier` from `@nx-lang/web`, and its button factory dispatches the handler's token
- **THEN** `dispatch` followed by `flush` SHALL return a batch that `DomApplier` applies, and the
  page SHALL show the incremented count

#### Scenario: A flush with no change returns nothing
- **WHEN** `flush` is called with no input since the last flush
- **THEN** it SHALL return `undefined`

#### Scenario: A failed flush throws and the session goes on
- **WHEN** a flush fails for the fuel
- **THEN** the SDK SHALL throw an error carrying `nx-ir-resource-limit`, and a later `dispatch` and
  `flush` on the same session SHALL succeed

#### Scenario: A page realizes an item
- **WHEN** a page starts a session whose root renders a templated list, applies the first batch with
  `HostMirror` from `@nx-lang/value-stream`, calls `realizeItem` for index `0` with `item` `Item`,
  and then `flush`
- **THEN** `realizeItem` SHALL return a realized item id, and the mirror SHALL read that realized
  item's content back after applying the flush's batch

#### Scenario: A page hot reloads a counter
- **WHEN** a page's counter shows `3`, the page builds an edited program that changes the label,
  calls `reload` with it and applies the batch to a new `HostMirror`
- **THEN** the mirror SHALL read the new label with `3`, and the report's lists SHALL be empty

#### Scenario: A page reloads with reset all
- **WHEN** a page's counter shows `3` and the page calls `reload` with the same program and
  `{ resetAll: true }`
- **THEN** a new mirror that applies the batch SHALL read the initial count, and the report SHALL
  have `all` set

#### Scenario: A page undoes a flush it refuses
- **WHEN** a page starts a session with `keepUndo: true`, dispatches a tap, flushes, does not apply
  the batch, and calls `undoFlush`
- **THEN** `undoFlush` SHALL return `["dispatch 0"]`, and the next `flush` SHALL return `undefined`
