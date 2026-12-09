## Why

A host that ships visualizers for its own libraries keeps them apart from the libraries: they are
editor metadata, and putting them in a library would put them in every program built from it and in
its fingerprint. `sourceTree` already lets a host name such modules (`visualizers.modules`), but the
module must be a document of the snapshot, and for an in-process service or the HTTP handler that
means a context document. A context document joins every query's document set, so:

- authored code can `import` it, although the host's compiler, which has no such module, reports that
  import as unknown, so the editor accepts what Save rejects;
- its warnings come back in every diagnostics answer, mixed with the host's other context documents;
- the host must name it again in every `sourceTree` request.

ReachMe's chat link editor (`use-nx-workbench-in-chat-link-editor`) works around this with two language
services over the same documents: one for diagnostics, hover and completion, and one that also holds
the visualizer module, used only for `sourceTree`. That analyzes every edit twice
while Visual is open, keeps two caches, and takes the tree and the diagnostics from different
snapshots. The DrawnUI fiddle's catalog visualizers have the same shape.

## What Changes

- **Host visualizer modules in the language context.** A language snapshot, and the services built on
  one, take host visualizer modules beside their documents: a URI, a source and an optional identity
  each, in an order. They are analyzed with the snapshot, so they can import what a document can
  (documents, the build context's libraries, standard libraries), and they import nothing implicitly.
- **Not importable, not reported.** No document can import one: such an import is reported exactly as
  an import of an identity the snapshot does not hold. Their own diagnostics are not in any answer,
  and they cannot be queried by URI. They change no document's analysis.
- **Applied without being named.** A `sourceTree` request that asks for `visualizers`
  applies the host visualizer modules after the program's visualizer declarations and before any
  modules the request names, in the order the host gave them. A request that does not ask for
  visualizers is unchanged.
- **Every entry point.** The Rust `WorkspaceSnapshot`, the wasm SDK's `createLanguageSnapshot` and
  `createLanguageService`, the Node SDK's language snapshot, `@nx-lang/language-core`'s host context
  and the HTTP handler's factory all take them. An identity shared by a host visualizer module and a
  document is refused as two documents sharing an identity are today.
- **Programs are untouched.** Building, compiling, emitting NX IR and running are unchanged; host
  visualizer modules exist only in language snapshots.

Not in this change: a way to read a host visualizer module's own diagnostics through the service (a
host checks its module by analyzing it as an ordinary document in its tests); visualizers on
libraries loaded through a registry.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-language-service`: a snapshot holds host visualizer modules apart from its documents.
- `visualizer-declarations`: a snapshot's host visualizer modules apply without being named.
- `sdk-wasm`: language snapshots and the in-process service take host visualizer modules.
- `sdk-node`: language snapshots take host visualizer modules.
- `language-http-service`: the handler's host context takes host visualizer modules.

## Impact

- **Rust**: `nx-language-service` (`WorkspaceSnapshot`, visualizer gathering, diagnostics projection,
  URI lookup) and `nx-program`'s workspace graph (a module that other modules cannot import).
- **Bindings**: the wasm native snapshot payload and `host.ts`/`language.ts`/`types.ts`; the Node
  binding's snapshot; the ABI version if the payload change requires one.
- **TypeScript packages**: `@nx-lang/language-core` (`HostContext`, collision check), `@nx-lang/language-http`
  (factory option), README examples in `@nx-lang/viewer` and the SDKs.
- **Hosts**: the DrawnUI fiddle can pass its catalog visualizers once instead of naming them per
  request (optional follow-up). ReachMe's editor can run one language service.
- No change to NX IR, the runtimes, or compiled programs.
