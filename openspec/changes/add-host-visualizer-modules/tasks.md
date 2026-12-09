## 1. Rust

- [ ] 1.1 Spike: check whether a module's `LocalDefinitionId`s depend only on its own source, by analyzing the same library module in two workspaces with different other modules and comparing the origins of its declarations. Record the result in `design.md` D2 and choose origin matching or the name-based fallback
- [ ] 1.2 Add `WorkspaceSnapshot::from_documents_with_visualizer_modules(workspace_root, documents, visualizer_modules) -> Result`, keeping host modules in their own ordered list, deriving identities with the same root, and refusing identity and URI collisions with documents and with each other. Leave `validate_workspace`, `WorkspaceDeclarations` and every path over `documents` unchanged. Verify with tests for each scenario in the `editor-language-service` delta, including equal diagnostics, hover, completion and symbols with and without host modules, and a document with a top-level `provide` that a host module imports keeping its diagnostics
- [ ] 1.3 Add the separate analysis of host modules: a workspace of the host modules, their import closure among documents and the snapshot's implicit imports, with the snapshot's build context; computed on the first visualized source-tree request and kept on the snapshot. Add a `VisualizerModuleCache` the caller passes to snapshots, owned per language service or handler (one build context and one set of host modules), keyed by closure sources and implicit imports, keeping 4 entries by default with least recently used dropped. Verify with tests that a host module importing a document's type applies to it, that its diagnostics appear nowhere, that a second snapshot with the same closure hits the cache, and that a host module importing an edited document keeps the cache at its bound
- [ ] 1.4 In `ProgramVisualizers::gather`, apply host module visualizers after the program's and before request-named modules; a named identity that is a host module applies once and is not missing. Keep `merged_hint_diagnostics` gathering with no host modules. Verify with `source_tree_tests` for each scenario in the `visualizer-declarations` delta
- [ ] 1.5 Measure, with a library set the size of ReachMe's built-in libraries and one host module, a diagnostics query plus a visualized source tree per edit, with the cache warm and cold, against two snapshots without host modules (today's workaround). Record the numbers in `design.md`
- [ ] 1.6 Run `cargo test -p nx-language-service` and `cargo clippy` for it. Verify all pass

## 2. Bindings

- [ ] 2.1 Wasm native: accept `visualizerModules` in `nx_wasm_snapshot_new`'s payload, let a snapshot take a cache handle that `createLanguageService` creates once per service, and bump `ABI_VERSION` to 16 with the loader's expected version
- [ ] 2.2 Wasm TypeScript: add `visualizerModules` to `NxLanguageSnapshotOptions` and `NxLanguageServiceOptions`, send them in `WasmHost.createLanguageSnapshot`, and pass them through `createLanguageService` as host context. Verify with `language-service.test.ts` and `parity.test.ts` cases for each scenario in the `sdk-wasm` delta
- [ ] 2.3 Node binding: add `visualizerModules` to the language snapshot options, the native `withBuildContext`/`withImplicitImports` constructors (or a new factory) and the addon, taking a cache handle that the language-http handler creates once per handler. Verify with `language-snapshot.test.ts` that Node and wasm answers are equal

## 3. TypeScript packages

- [ ] 3.1 `@nx-lang/language-core`: add `visualizerModules` to `HostContext` and to the `createSnapshot` options beside `implicitImports`, and extend `contextCollision` to them. Verify with `service.test.ts`
- [ ] 3.2 `@nx-lang/language-http`: accept them in the factory's host context and pass them to the Node snapshot. Verify with `handler.test.ts` for both scenarios in the `language-http-service` delta and a test that an injected `createSnapshot` receives the modules
- [ ] 3.3 Update the READMEs of `@nx-lang/sdk-wasm`, `@nx-lang/language-http` and `@nx-lang/viewer` ("Visualizer declarations"): show host visualizer modules passed once to the service, say they are not importable and not reported, and that a host checks its module by analyzing it as a document in its tests

## 4. Checks

- [ ] 4.1 Run `pnpm` build and tests for `bindings/wasm`, `bindings/node`, `packages/language-core`, `packages/language-http` and `packages/viewer`, and the playground's tests. Verify all pass
- [ ] 4.2 Note the new option on each entry point and the ABI bump in the pull request description, for the next release's changelog
