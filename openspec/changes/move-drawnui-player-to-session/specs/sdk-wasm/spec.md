## MODIFIED Requirements

### Requirement: WASM compiler SDK leaves execution to an IR runtime
The WASM compiler SDK SHALL NOT expose `evaluateNx()` or its native evaluation export. The only
execution it offers SHALL be a reactive session, run by the Rust IR runtime inside the module over a
program the SDK built; it SHALL offer no function evaluation and SHALL NOT execute persisted NX IR.
It SHALL retain IR generation and `formatValue()` without linking the retired interpreter. Removal
of a native export SHALL be reflected in a new ABI version and corresponding wrapper compatibility
checks.

#### Scenario: Compile execute and format are separate operations
- **WHEN** a host builds source, executes the emitted IR in a runtime and formats the canonical result
- **THEN** the formatter SHALL return annotated NX text without executing source

#### Scenario: An older wrapper is rejected
- **WHEN** the wrapper built by this change loads a module of the ABI version before it, which has no
  realized item exports, or an older one that still exports `nx_wasm_program_evaluate_nx`
- **THEN** loading SHALL fail with the version mismatch error, naming the wrapper's version, 14, and
  the module's
- **AND** it SHALL fail before calling any export whose shape changed

#### Scenario: The SDK offers a session and no evaluation
- **WHEN** a consumer lists the SDK's exports
- **THEN** they SHALL include starting a session and SHALL include no function that evaluates a
  function entrypoint or an NX IR artifact


### Requirement: The wasm SDK runs a reactive session over a built program
The SDK SHALL start a session of `reactive-runtime` over a program artifact it built, for a root
entrypoint with arguments and root environment values in the SDK's value form, and SHALL return a
session object with `dispatch`, `setArguments`, `setEnvironment`, `realizeItem`, `releaseItem`,
`flush`, `reset` and `dispose`, and an `itemFailures()` method. `realizeItem({ node, template, items,
index, item, indexParam })` SHALL name the element by its stream node id and its fields and
parameters by name, and SHALL return the realized item's id. `releaseItem(realized item)` SHALL
return nothing. `itemFailures()` SHALL return the realized item failures of the last successful flush,
each a realized item id and the SDK's diagnostics. The first batch and each flush's batch SHALL be
returned as a `Uint8Array` the caller owns, copied out of the module's memory before the result is
released, and a flush that writes no batch SHALL return `undefined`. `dispatch` SHALL take the bytes
`@nx-lang/value-stream` encodes and SHALL return the effects and the stale tokens. A failed call
SHALL throw the SDK's diagnostics error and SHALL leave the session usable. A root argument or a
dispatch value in the SDK's value form MAY hold a markup formula in host form (`{ "$type":
"$content", … }`, `nx-ir-format`), which the session SHALL enter as the Rust runtime enters one and
place where the program puts it. The batches hold none, and the mirror and `DomApplier` of
`@nx-lang/value-stream` and `@nx-lang/web` that a page applies them with SHALL accept the content
type kind `6` all the same, as `value-stream` requires. The module SHALL be built with the guard
meter. Adding the exports SHALL raise the ABI version, and the SDK SHALL still expose no
`evaluateNx()`.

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
