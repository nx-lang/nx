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
- Visualizers attached to registry libraries, or to the build context.
- Any change to compiled programs, NX IR or the runtimes.

## Decisions

### D1. A second list on the snapshot, not a flag on a document

`WorkspaceSnapshot` gains `with_visualizer_modules(Vec<DocumentInput>)`, kept in its own list beside
`documents`. The wasm payload and the Node snapshot take `visualizerModules` beside `implicitImports`;
`HostContext` gains `visualizerModules`; `createLanguageService` and the HTTP factory take the same
option and pass it through.

A list keeps the order the host gives, which is the order the modules apply in, and keeps them out of
every path that walks `documents` (diagnostics projection, color and hint diagnostics, document
symbols, URI lookup) without each path having to skip a flag. A client of the HTTP handler cannot
supply one: they are host context only, as the handler's context documents are.

*Alternative considered:* a `role` field on `LanguageDocument`. Rejected: every walk over documents
would have to check it, and a client could send one in a request.

### D2. One analysis, with the modules hidden from imports

Host visualizer modules join the workspace graph the snapshot already analyzes once, marked as
modules no other module may import. `nx-program`'s workspace graph resolves an import of a marked
identity as it resolves an identity it does not hold, so the diagnostic, hover and completion on that
import are the ones for a missing module, and no document's analysis changes. A marked module's own
imports resolve normally: documents, the build context's libraries and standard libraries. Implicit
imports do not apply to it, as they do not apply to context documents.

Analysis is part of the snapshot's cached `WorkspaceDeclarations`, so the cost is one more module in
the analysis that is already done once per snapshot, not a second pass over the documents.

*Alternative considered:* analyze documents alone, then analyze the visualizer modules in a second
workspace. Rejected: the second workspace has to analyze the documents again for the visualizer
modules' imports to resolve, which is the double analysis this change removes.

### D3. Applied after the program, before named modules

When a `sourceTree` request asks for `visualizers`, `ProgramVisualizers::gather` applies the program's
visualizer declarations, then the snapshot's host visualizer modules in the snapshot's order, then the
modules the request names. A host can keep per-request modules for a document of the set (the
playground passes none). Naming a host visualizer module's identity in `visualizers.modules` applies
it once, in its snapshot place, so a host that already names it keeps working. The visualizers'
duplicate rule is unchanged: host modules never conflict with each other or with the program.

### D4. Not reported, not queryable

A host visualizer module's diagnostics are dropped from `diagnostic_report`, including the
`editor-hint-range` warnings computed for documents that hold visualizers. A query that names its URI
(hover, completion, symbols, source tree, source edit) fails with the existing unknown-document error.
A visualizer declaration in it that does not analyze cleanly contributes nothing, as today for host
modules. A host tests its module by analyzing it as an ordinary document.

### D5. Identity collisions are refused at construction

An identity or URI shared by two host visualizer modules, or by one and a document, is the existing
`DuplicateIdentity`/`DuplicateUri` error. `contextCollision` in language-core also checks request
documents against the host's visualizer modules, so an HTTP request cannot shadow one.

## Risks / Trade-offs

- **Silent mistakes in a host module.** Its errors appear nowhere in the editor. Mitigation: the
  answer's existing `missing` list still names modules the snapshot could not find, and the README
  tells hosts to check the module as a document in their tests.
- **ABI change.** The wasm snapshot payload gains a field. It is additive JSON; if the module's ABI
  version is tied to payload shapes, bump it with this change (task 2.2 checks).

## Migration Plan

Additive. Hosts that name modules per request keep working (D3). ReachMe adopts it once released;
the fiddle may move its catalog visualizers into the host context as a follow-up.

## Open Questions

- Should `sourceTree` answers report a host visualizer module that has errors (beside `missing`), so a
  reader can show that its visualizers are incomplete? Not in this change.
