## Context

Host visualizer modules exist today only as a `sourceTree` option: `visualizers.modules` names
identities, and `ProgramVisualizers::gather` (`crates/nx-language-service/src/visualizers.rs`) looks
each one up among the snapshot's documents (`is_document(host)`), reporting the ones it cannot find as
`missing`. A snapshot has one kind of document. `@nx-lang/language-core`'s `HostContext` adds the
host's `documents` to every query's set, so a host visualizer module has to be one of them, and from
then on it is an ordinary workspace module: importable by identity, analyzed and reported with the
rest.

Two hosts want the opposite. ReachMe's chat link editor names `reachme-editor/visualizers.nx`, which
its compiler never sees, and the DrawnUI fiddle names its catalog visualizers on every Visual request.
Both want the module to shape the Visual reading and do nothing else.

## Goals / Non-Goals

**Goals:**

- One snapshot, and one service, answers diagnostics, hover, completion and visualized source trees
  for a host whose visualizers are not part of any program.
- Documents analyze exactly as they would with no host visualizer modules: same diagnostics, same
  hover and completion, same import resolution.
- Every entry point (Rust, wasm, Node, language-core, HTTP) takes them the same way.

**Non-Goals:**

- Reporting a host visualizer module's own diagnostics through the service.
- `nx-lsp`: it serves files from a folder and has no host context; it can adopt this later.
- Visualizers attached to registry libraries, or to the build context.
- Any change to compiled programs, NX IR or the runtimes.

## Decisions

### D1. A second list on the snapshot, not a flag on a document

`WorkspaceSnapshot` gains a constructor that takes host visualizer modules beside the documents,
`from_documents_with_visualizer_modules(workspace_root, documents, visualizer_modules) -> Result`, so
a module without an identity derives one from its URI with the same root, and collisions are refused
before any analysis exists to invalidate. They are kept in their own ordered list. The wasm payload
and the Node snapshot (`NxLanguageSnapshotOptions`, the native constructors) take `visualizerModules`
beside `implicitImports`; `HostContext` gains `visualizerModules`, and language-core's `createSnapshot`
options carry them with the implicit imports; `createLanguageService` and the HTTP factory take the
same option and pass it through.

A list keeps the order the host gives, which is the order the modules apply in, and keeps them out of
every path that walks `documents` (diagnostics projection, color and hint diagnostics, document
symbols, URI lookup) without each path having to skip a flag. A client of the HTTP handler cannot
supply one: they are host context only, as the handler's context documents are.

*Alternative considered:* a `role` field on `LanguageDocument`. Rejected: every walk over documents
would have to check it, and a client could send one in a request.

### D2. The documents' analysis does not change; host modules are analyzed apart

The snapshot's analyses (`validate_workspace` for diagnostics and the cached `WorkspaceDeclarations`
for everything else) stay exactly as they are, over the documents only. A host visualizer module is
therefore invisible to them by construction: an import of its identity is an import of an identity
the workspace does not hold, and no peer registration, `provide` check, duplicate-visualizer walk,
implicit-import check or standard-library indexing can see it.

Host visualizer modules are analyzed in a workspace of their own: the host modules, the documents they
import directly or through other documents (their import closure, implicit imports included), and the
same build context. The visualizer declarations gathered from it are matched to the documents'
declarations by `DeclarationOrigin` (module identity and local definition id). That holds if a
module's local definition ids depend only on its own source; task 1.1 confirms it before anything is
built, and if it does not hold, matching falls back to the declaration's module identity and name.

This analysis runs only when a source-tree request asks for visualizers, at most once per snapshot. It
is also cached across snapshots in a `VisualizerModuleCache` that the snapshot's owner passes in: one
per in-process language service and one per HTTP handler, so each cache serves one build context and
one set of host modules and the build context needs no comparison. Entries are keyed by the import
closure's sources and the implicit imports, and the cache keeps a small number of them (4 by default,
least recently used dropped), so a host module that imports a document clients edit cannot grow it. For a host like ReachMe, whose host modules import only the
context documents, every snapshot after the first hits the cache, so an edit is analyzed once.

*Alternative considered:* one analysis over documents and host modules, with host modules marked as
not importable. Rejected after review: `nx-program` reaches workspace modules by identity on several
paths besides import resolution (peer modules, provides, duplicate visualizers, implicit imports,
standard-library indexing, suggestions), at least one of which changes a document's diagnostics, and
the mark would be a public `NxWorkspace` API change.

### D3. Implicit imports apply to host modules

The snapshot's implicit imports apply to a host visualizer module as to a document, except that a
host module that is itself named as an implicit import imports nothing implicitly (the existing rule
for any module). A host whose libraries are reached through implicit imports, as ReachMe's are, can
then write visualizers for their types without import lines. Naming a host module's identity as an
implicit import resolves as an unknown identity, since the documents' analysis does not hold it.

### D4. Applied after the program, before named modules

When a `sourceTree` request asks for `visualizers`, `ProgramVisualizers::gather` applies the program's
visualizer declarations, then the snapshot's host visualizer modules in the snapshot's order, then the
modules the request names. A host can keep per-request modules for a document of the set (the
playground passes none). Naming a host visualizer module's identity in `visualizers.modules` applies
it once, in its snapshot place, and does not list it as missing. Host modules never conflict with each
other or with the program, as today.

The `editor-hint-range` warnings that `merged_hint_diagnostics` computes for a document holding
visualizers stay as they are: that path gathers with no host modules today and keeps doing so, so a
document's diagnostics do not depend on the host's modules.

### D5. Not reported, not queryable

A host visualizer module's diagnostics are never in a diagnostics answer: diagnostics come from the
documents' analysis, which does not hold it, and the separate analysis's diagnostics are discarded. A
query that names its URI (hover, completion, symbols, source tree, source edit) fails with the existing
unknown-document error. A visualizer declaration in it that does not analyze cleanly contributes
nothing, as today for host modules. A host tests its module by analyzing it as an ordinary document.

### D6. Identity collisions are refused at construction

An identity or URI shared by two host visualizer modules, or by one and a document, is the existing
`DuplicateIdentity`/`DuplicateUri` error. `contextCollision` in language-core also checks request
documents against the host's visualizer modules, so an HTTP request cannot shadow one.

### D7. ABI version 16

The wasm snapshot payload gains `visualizerModules`. An older module would ignore the field and
answer without the host's visualizers, so the payload change bumps `ABI_VERSION` from 15 to 16 and the
loader's expected version with it.

## Risks / Trade-offs

- **Silent mistakes in a host module.** Its errors appear nowhere in the editor. Mitigation: the
  answer's existing `missing` list still names modules the snapshot could not find, and the README
  tells hosts to check the module as a document in their tests.
- **Second analysis of the import closure.** On a cache miss (first Visual request, or a host module
  that imports a document being edited) the closure is analyzed again. Task 1.5 measures it on
  ReachMe-sized libraries.
- **Origin matching across analyses.** If local definition ids are not stable per module source, the
  name-based fallback in D2 must handle overloads and nested declarations; task 1.1 decides.

## Migration Plan

Additive. Hosts that name modules per request keep working (D4). ReachMe adopts it once released;
the fiddle may move its catalog visualizers into the host context as a follow-up.

## Open Questions

- Should `sourceTree` answers report a host visualizer module that has errors (beside `missing`), so a
  reader can show that its visualizers are incomplete? Not in this change.
