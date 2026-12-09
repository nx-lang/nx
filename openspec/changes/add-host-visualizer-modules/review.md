# Review: add-host-visualizer-modules

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/editor-language-service/spec.md`, `specs/visualizer-declarations/spec.md`, `specs/sdk-wasm/spec.md`, `specs/sdk-node/spec.md`, `specs/language-http-service/spec.md`; checked against `openspec/specs/{visualizer-declarations,source-tree,editor-language-service,sdk-wasm,sdk-node,language-http-service}/spec.md`  
**Reviewed code:** proposal-only change (no implementation). I checked its claims against `crates/nx-language-service/src/{lib.rs,visualizers.rs,source_tree.rs,suggestions.rs,source_edit.rs}`, `crates/nx-program/src/{source_graph.rs,artifacts.rs,program_visualizers.rs}`, `crates/nx-hir/src/prepared.rs`, `packages/language-core/src/{answer.ts,service.ts,cache.ts}`, `packages/language-http/src/index.ts`, `bindings/wasm/src/{host.ts,language.ts,types.ts,abi.ts}`, `bindings/wasm/native/src/lib.rs`, `bindings/node/src/{index.ts,native.ts}`, and ReachMe's `openspec/changes/use-nx-workbench-in-chat-link-editor/design.md`.

Claims that hold: `ProgramVisualizers::gather` looks up named modules with `is_document(host)` and reports the rest as `missing` (`visualizers.rs:89-93`). A snapshot has one document list (`lib.rs:247-263`). `HostContext` has only `documents` and `implicitImports`, and `contextCollision` checks only context documents (`answer.ts:34-37,61-81`). Context documents' diagnostics come back in every answer. Program visualizers and host visualizers never count as duplicates of each other (`visualizers.rs:57-60,89-109`). `sourceEdit` reads a tree without visualizers (`source_edit.rs:145`). The test files named in the tasks exist.

## Findings

### 🟡 Fixed - RF1 D2 treats "not importable" as one change to import resolution, but `nx-program` reaches workspace modules through several other paths, and at least one of them changes a document's diagnostics.
- **Severity:** High
- **Evidence:** D2 and task 1.1 say a marked identity "resolves as an identity it does not hold". In `analyze_logical_module_graph`, the only place an import is resolved is the `identity_to_index` map in `apply_graph_imports` (`crates/nx-program/src/artifacts.rs:2839,2919,2964`). Other paths reach every workspace module by identity regardless of that map:
  - **Peers.** `add_graph_peer_modules` (`artifacts.rs:2816`), `share_graph_namespaces` (`:2527`) and `complete_graph_property_unions` (`:2590`) register every module as a peer of every other module. As a result, each document's `PreparedModule` holds the host module's raw module and namespace, and `PreparedModule::resolve_in_module` falls back to `peer_modules` (`crates/nx-hir/src/prepared.rs:621-659`).
  - **Provides (a concrete regression).** `add_provide_diagnostics_where` (`artifacts.rs:2373-2410`) builds `imported` from every module's imports. A host visualizer module that imports `survey.nx`, which the spec's first scenario requires, marks `survey.nx` as imported. If `survey.nx` holds a top-level `provide`, it then gets `provide-outside-main-module`. That breaks "Documents analyze the same".
  - **Duplicate visualizers.** `add_duplicate_visualizer_diagnostics` (`artifacts.rs:2280-2340`) walks each module's program with `program_modules` over a map of all workspace modules. A document that writes `import "host/visualizers.nx"` would still pull the host module into its program for this check. The host module's visualizers could then produce `duplicate-visualizer` on the document, even though the import itself is reported as missing.
  - **Implicit imports.** `unknown_implicit_import_diagnostics` uses `graph.contains_identity` (`artifacts.rs:2701-2740`), so an implicit import naming a host module identity is accepted. `synthesize_implicit_imports` then adds that import to every document.
  - **Language service.** `build_workspace_declarations` indexes any standard library that *any* module imports (`crates/nx-language-service/src/lib.rs:1430-1440`), so a host module's import changes what gets indexed. Source suggestions resolve import targets with `workspace.artifact(target)` (`suggestions.rs:1203`), which would find a host module that a document names.
  - **Plumbing.** Both analyses take a public `NxWorkspace` (`lib.rs:1266-1278`, `validate_workspace`/`analyze_workspace_modules` at `artifacts.rs:969,991`). The mark therefore has to travel through `NxWorkspaceModule`, `LogicalSourceModule` and `GraphSourceFile`. That is a public `nx-program` API change, which the proposal's "Programs are untouched" does not mention.
- **Recommendation:** In D2, list every path that must skip a marked module when the reader is unmarked:
  - the `apply_graph_imports` lookup;
  - the peer registration of marked modules into unmarked ones;
  - the `imported` set of the provide check;
  - `program_modules` in the duplicate-visualizer check;
  - implicit-import validation and synthesis (a marked identity is `implicit-import-not-found`);
  - standard-library reach in `build_workspace_declarations`;
  - `workspace.artifact` lookups the language service makes from a document's import paths.

  Decide whether the mark lives on the public `NxWorkspaceModule` or on a language-service-only entry point. Make task 1.1 name these paths, and add `nx-program` and `nx-language-service` tests for each, at minimum:
  - a host module that imports a document with a top-level provide;
  - a document that writes an import of the host identity and also loads a module declaring a visualizer for the same target;
  - an implicit import that names a host identity;
  - a host module that imports a standard library no document imports.

  Extend the "Documents analyze the same" scenario to cover these host modules, not just any host module.
- **Fix:** D2 rewritten: the documents' analyses are unchanged and host modules are analyzed apart, in a workspace of the host modules and their import closure, so no `nx-program` path sees them and `nx-program` is untouched. A new scenario covers a host module importing a document with a top-level `provide`. The one-analysis approach is recorded as a rejected alternative with these paths.

### 🟡 Fixed - RF2 Once `gather` applies snapshot host modules on its own, the language service's merged `editor-hint-range` warnings on documents will change, and D4 describes this the wrong way round.
- **Severity:** Medium
- **Evidence:** `merged_hint_diagnostics` calls `ProgramVisualizers::gather(..., &[])` for every document that holds visualizers, and reports the warnings on that document (`lib.rs:364-415`). The existing spec says the warning sits at the `min`/`max` "that is in force" after merging (`openspec/specs/visualizer-declarations/spec.md:231-262`). If D3 puts host modules inside `gather` unconditionally, a host module that sets `min`/`max` can add or remove warnings on a *document*. That contradicts "Documents analyze exactly as they would with no host visualizer modules". D4 says these warnings are "dropped from `diagnostic_report`", but they are document diagnostics, not the host module's, so dropping by host identity would not catch them.
- **Recommendation:** Keep host modules a parameter of `gather` (or add a flag). Have `merged_hint_diagnostics` gather without snapshot host modules, and have only `source_tree_with_options` include them. Reword D4 to say this, and add an `editor-language-service` scenario: a host module whose `min` overrides a document's range leaves the document's diagnostics unchanged.
- **Fix:** D4 now says `merged_hint_diagnostics` keeps gathering with no host modules, so a document's hint warnings do not depend on them; task 1.4 says so.

### 🟡 Fixed - RF3 Diagnostics projection does not drop a diagnostic from an unknown module; it sends it to `workspace`, so "keep them out of diagnostics projection" is not enough.
- **Severity:** Medium
- **Evidence:** `project_diagnostic` returns `ProjectedDiagnostic::Workspace` when the primary label's file is not in `by_identity` (`lib.rs:1335-1337`). A host module is kept out of `by_identity` by design (D1), so every one of its diagnostics would reach `DiagnosticReport.workspace`. That breaks the spec scenario "no workspace diagnostic SHALL carry it". Task 1.2 only says to keep host modules out of the projection's document walk.
- **Recommendation:** In D4 and task 1.2, require an explicit filter before projection: drop every diagnostic whose primary label (or first label) names a host visualizer module identity. Also drop secondary labels that point into a host module from document diagnostics, which `related` already does. Test it with a host module type error and a host module `duplicate-visualizer`.
- **Fix:** Diagnostics come from the documents-only analysis, which does not hold host modules, and the separate analysis's diagnostics are discarded (D5), so nothing reaches `workspace`.

### 🟡 Fixed - RF4 The deltas contradict existing requirements in `visualizer-declarations` and `source-tree` that the change does not modify, and `source-tree` is missing from the capabilities.
- **Severity:** Medium
- **Evidence:**
  - `visualizer-declarations` "Visualizer declarations are gathered from the program and from host modules" says a host visualizer module's "diagnostics SHALL be reported for that module" (`openspec/specs/visualizer-declarations/spec.md:119-127`). The new requirement says they are in no answer.
  - The merge requirement orders "the host's visualizer modules in the order the host names them" (`:141-148`), and the duplicate requirement says "the one named later SHALL apply later" (`:176-178`). Neither covers snapshot modules that apply before named ones.
  - `source-tree` "The answer carries resolved visualizer declarations when asked" resolves "the program's visualizer declarations and the named host visualizer modules" and reports as missing a module "the workspace snapshot does not hold" (`openspec/specs/source-tree/spec.md:211-232,264-266`). Snapshot host modules are held but are not documents, so "hold" becomes ambiguous, and unnamed modules now apply.
  - The proposal lists no `source-tree` change.
- **Recommendation:**
  - Add MODIFIED requirements to the `visualizer-declarations` delta. The diagnostics clause should apply only to modules named per request (documents). The order should become program, then snapshot host modules, then named modules.
  - Add a `specs/source-tree/spec.md` delta that modifies the visualizers requirement: it includes the snapshot's host visualizer modules, and "missing" means neither a document nor a snapshot host visualizer module.
  - List `source-tree` under Modified Capabilities.
- **Fix:** `visualizer-declarations` gathering requirement is MODIFIED (host modules apply as their requirements define; diagnostics of named document-set modules reported, snapshot host modules not), with a new requirement for named modules. The ADDED requirement states order and that a named host module is not missing. `source-tree` delegates gathering to `visualizer-declarations`, and a snapshot host module is held by the snapshot, so its `missing` rule holds without a delta.

### 🟡 Fixed - RF5 D1's `WorkspaceSnapshot::with_visualizer_modules(Vec<DocumentInput>)` cannot derive identities the way documents do, and its contract is not specified.
- **Severity:** Medium
- **Evidence:**
  - A document's identity, when omitted, comes from `identity_from_uri(&input.uri, workspace_root)` inside `from_documents`. The root is not stored on the snapshot (`lib.rs:247-311`). A builder called afterwards cannot derive a host module identity from a `file:` URI the same way, yet the spec says "optional identity" with the same refusal rules.
  - Collision checks need the snapshot's `by_uri`/`by_identity`, so the builder must return `Result`, unlike `with_build_context`.
  - Like `with_build_context` (`lib.rs:321-325`), the builder must reset the `declarations` `OnceLock`, or a snapshot that has already been queried keeps a stale analysis.
- **Recommendation:** Pass host modules to the constructor instead (for example `from_documents_with_visualizer_modules(root, documents, modules)`, or an options struct). Alternatively, keep the workspace root on the snapshot. State in D1 that the builder returns `Result<Self, SnapshotError>` and discards cached analysis, and add tests for identity derivation from a URI without an explicit identity.
- **Fix:** D1 and task 1.2 now use `from_documents_with_visualizer_modules(workspace_root, documents, visualizer_modules) -> Result`, deriving identities with the same root and refusing collisions before any analysis exists.

### 🟡 Fixed - RF6 D2 says implicit imports do not apply to context documents, which is not what the code does, and it leaves undecided whether host modules see the host's implicit imports.
- **Severity:** Low
- **Evidence:** `synthesize_implicit_imports` skips only a module that is itself one of the implicit imports (`artifacts.rs:2763-2773`). A context document that is not listed as an implicit import does get them. Leaving out host modules therefore needs new code that no task names. It also matters for ReachMe: the editor passes every built-in library module as a context document and exposes them through implicit imports (`reachme/openspec/changes/use-nx-workbench-in-chat-link-editor/design.md:61,69`). Without implicit imports, a host module there must import every context module that declares a type it targets. The sdk-wasm scenario (context `catalog.nx` plus implicit import `catalog.nx`) does not say whether the host module imports `catalog.nx` explicitly.
- **Recommendation:** Correct the rationale in D2. Then decide either way: implicit imports apply to host modules, which makes ReachMe's module simpler, or they do not. Add the matching branch to task 1.1/1.2, and make the sdk-wasm scenario state whether the host module writes `import "catalog.nx"`.
- **Fix:** D3 decides: the snapshot's implicit imports apply to host modules (ReachMe needs this); the earlier claim about context documents is gone.

### 🟡 Fixed - RF7 D2's cost argument covers only half the work: diagnostics run a second analysis that is not cached.
- **Severity:** Low
- **Evidence:** `diagnostic_report` calls `self.to_workspace()` and then `validate_workspace` (`lib.rs:353-355`). That runs `analyze_logical_module_graph` again (`artifacts.rs:969-983`), separately from the cached `WorkspaceDeclarations` (`lib.rs:1410-1418`). Both go through `to_workspace`, so the marked modules must be added there, and the design text should say so.
- **Recommendation:** Reword D2: host modules join `to_workspace`, which feeds both the cached declarations and diagnostics validation. Task 1.2 should test the mark on both paths.
- **Fix:** With D2's separate analysis the documents are not analyzed again; the host-module analysis is cached per snapshot and across snapshots. Task 1.5 measures warm and cold cost against today's two-snapshot workaround.

### 🟡 Fixed - RF8 The ABI decision is left open, although the code already says a payload change requires a bump, and an old module would silently drop the field.
- **Severity:** Low
- **Evidence:** `ABI_VERSION`'s doc comment says "Bump it whenever an export's signature, a status code or a payload shape changes" (`bindings/wasm/native/src/lib.rs:51-53`). `SnapshotRequest` has no `deny_unknown_fields` (`lib.rs:137-143`), so a stale module given `visualizerModules` ignores them and returns trees without the host's visualizers, with no error.
- **Recommendation:** State in the design and task 2.2 that the ABI goes from 15 to 16, in `native/src/lib.rs` and `src/abi.ts:4` together.
- **Fix:** D7 decides ABI 15 to 16; task 2.1 bumps it with the loader's expected version.

### 🟡 Fixed - RF9 Tasks leave out signatures that must change to carry the modules through.
- **Severity:** Low
- **Evidence:**
  - `SnapshotLanguageServiceOptions.createSnapshot` takes `{ implicitImports }` only (`packages/language-core/src/service.ts:47-49`).
  - The HTTP handler's injectable `createSnapshot` and its `snapshotOptions` carry only `buildContext`/`implicitImports` (`packages/language-http/src/index.ts:70-73,95-98`).
  - The Node native constructors are positional (`withBuildContext(documents, buildContext, implicitImports)`, `withImplicitImports(...)`, `bindings/node/src/native.ts:85-95`), so the native addon (`bindings/node/native/src/lib.rs`) needs a new argument or factory.
  - `NxHost.createLanguageSnapshot`'s options (`bindings/wasm/src/host.ts:1384-1396`) need the field as well.
- **Recommendation:** Name each of these in tasks 2.2, 2.3, 3.1 and 3.2, including the native Node addon. Add a `language-http` test that checks an injected `createSnapshot` receives the modules.
- **Fix:** Tasks 2.2, 2.3 and 3.1 now name `WasmHost.createLanguageSnapshot`, the Node `withBuildContext`/`withImplicitImports` constructors and addon, and language-core's `createSnapshot` options.

### 🟡 Fixed - RF10 Task 4.2 points to a changelog that does not exist.
- **Severity:** Low
- **Evidence:** The only changelog in the repo is `src/vscode/CHANGELOG.md`, and there is no `.changeset` directory. The SDK packages have no changelog to add "an entry for the next release" to.
- **Recommendation:** Name the actual target (release notes, the package-release-automation flow, or the READMEs), or drop the task.
- **Fix:** Task 4.2 now asks for the note in the pull request description for the next release's changelog.

## Questions
- Should `nx-lsp` (`crates/nx-lsp/src/lib.rs`, which also builds `WorkspaceSnapshot`s) take host visualizer modules? The proposal says "every entry point" but its list leaves it out. Either list it as a non-goal or include it.
- The proposal says ReachMe's second service is "used only for `sourceTree`". ReachMe's design also routes `sourceEdit` through it (`design.md:69`). This is harmless, since `sourceEdit` does not read visualizers, but the wording could match.
- Should a `sourceTree` answer flag a host module that has errors (the design's open question)? Since RF2/RF3 make those errors invisible everywhere, a `missing`-like `invalid` list may be worth bringing into scope.

## Summary
- Most claims about existing code are accurate, and the overall shape (a separate list on the snapshot, applied in `gather` without being named, host context only) fits the codebase.
- The central decision, D2, is under-specified. Hiding a module from imports in a single analysis means changing several `nx-program` paths (peers, provide check, duplicate-visualizer programs, implicit imports, standard-library reach) as well as import resolution. As written, a host module that imports a document would change that document's diagnostics (RF1).
- The specs also need MODIFIED requirements in `visualizer-declarations` and a new `source-tree` delta to stay consistent (RF4).
- D4 needs two corrections: merged hint warnings (RF2) and workspace-diagnostic routing (RF3).
- 10 findings: 1 High, 4 Medium, 5 Low.
