## 1. Rust

- [ ] 1.1 In `nx-program`'s workspace graph, let a module be marked as not importable: an import of a marked identity from any module resolves as an identity the workspace does not hold, while the marked module's own imports resolve normally. Verify with `nx-program` tests that the unresolved-import diagnostic is identical with and without the marked module, and that a marked module importing a workspace module analyzes cleanly
- [ ] 1.2 Add `WorkspaceSnapshot::with_visualizer_modules`, kept in its own ordered list; add the modules, marked, to the workspace the snapshot analyzes; refuse identity and URI collisions with documents and with each other. Keep them out of `documents()`, URI lookup, diagnostics projection, `merged_hint_diagnostics` and `color_diagnostics`. Verify with tests for each scenario in the `editor-language-service` delta, including equal diagnostics, hover and completion for documents with and without host modules
- [ ] 1.3 In `ProgramVisualizers::gather`, apply the snapshot's host visualizer modules after the program's and before request-named modules; a named identity that is a host visualizer module applies once and is not missing. Verify with `source_tree_tests` for each scenario in the `visualizer-declarations` delta
- [ ] 1.4 Run `cargo test -p nx-language-service -p nx-program` and `cargo clippy` for both. Verify all pass

## 2. Bindings

- [ ] 2.1 Wasm native: accept `visualizerModules` in `nx_wasm_snapshot_new`'s payload and pass them to the snapshot
- [ ] 2.2 Wasm TypeScript: add `visualizerModules` to `NxLanguageSnapshotOptions` and `NxLanguageServiceOptions`, send them in `createLanguageSnapshot`, and pass them through `createLanguageService` as host context. Check whether the module's ABI version must change for the payload and bump it if so. Verify with `language-service.test.ts` and `parity.test.ts` cases for each scenario in the `sdk-wasm` delta
- [ ] 2.3 Node binding: accept `visualizerModules` on the language snapshot. Verify with `language-snapshot.test.ts` that Node and wasm answers are equal

## 3. TypeScript packages

- [ ] 3.1 `@nx-lang/language-core`: add `visualizerModules` to `HostContext`, pass them to `createSnapshot` with the implicit imports, and extend `contextCollision` to them. Verify with `service.test.ts`
- [ ] 3.2 `@nx-lang/language-http`: accept them in the factory's host context. Verify with `handler.test.ts` for both scenarios in the `language-http-service` delta
- [ ] 3.3 Update the READMEs of `@nx-lang/sdk-wasm`, `@nx-lang/language-http` and `@nx-lang/viewer` ("Visualizer declarations"): show host visualizer modules passed once to the service, say they are not importable and not reported, and that a host checks its module by analyzing it as a document in its tests

## 4. Checks

- [ ] 4.1 Run `pnpm` build and tests for `bindings/wasm`, `bindings/node`, `packages/language-core`, `packages/language-http` and `packages/viewer`, and the playground's tests. Verify all pass
- [ ] 4.2 Add a changelog entry for the next release naming the new option on each entry point
