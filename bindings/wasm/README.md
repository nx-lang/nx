# @nx-lang/sdk-wasm

Browser and Node access to the NX compiler, NX IR generation, the language service and a reactive
session over a built program, through one WebAssembly module. No server, no native addon.

A session runs UI from a program built in the same module: it renders a root and keeps the output
current as a value stream (see [Sessions](#sessions)). That is the only execution here. To evaluate
a function, or to run an already persisted NX IR image, use `@nx-lang/ir-runtime` under
`runtime/typescript`; `artifact.formatValue` then spells its result as NX text. Filesystem-backed
workflows, such as library registries loaded from disk and workspace directories, belong to
[`@nx-lang/sdk-node`](../node/README.md); this package sees only the source text it is handed,
including the sources of the libraries a host loads into a registry.

## Scope

| Provided                                                   | Not provided                                 |
| ---------------------------------------------------------- | -------------------------------------------- |
| Build a program artifact from in-memory modules            | Libraries and workspaces read from directories |
| Library registries loaded from in-memory modules           | Evaluating NX to JSON values (use the IR runtime) |
| Validate a workspace, answering diagnostics as data        |                                              |
| Emit one NX IR artifact per module, library modules too    |                                              |
| Format canonical values as annotated NX text                       |                                              |
| JSON Schema and documentation for a function or a type     | Deriving schemas from an NX IR image         |
| Hover, completions, diagnostics, document symbols          | Threads, streaming, incremental analysis     |
| An in-process `NxLanguageService` over host documents      |                                              |
| A reactive session that keeps a root's output current      | One-shot evaluation (use the IR runtime)     |

Everything here answers over in-memory documents. Nothing needs a file to exist.

## Toolchain

The module targets `wasm32-wasip1`, whose standard library bundles wasi-libc, so tree-sitter's C
runtime and the NX grammar link with no shims. Building it needs:

- The `wasm32-wasip1` rustup target — listed in `rust-toolchain.toml`, so `rustup` installs it with
  the toolchain.
- `clang`, to compile the C sources for that target.
- The pinned wasi-sdk `wasi-sysroot`, which `scripts/fetch-wasi-sysroot.mjs` downloads into a
  gitignored `.cache/` under the repository, verifies by SHA-256, and reuses afterwards.

`pnpm --filter @nx-lang/sdk-wasm build` runs all of that: the fetch, cargo for the wasm target under
the `wasm-release` profile, and a copy of the module to `dist/nx.wasm`. There is no emscripten, no
wasm-bindgen and no wasm-pack; the ABI is JSON in and JSON out over a hand-written loader, except
the NX IR calls, which carry an image's bytes (see *ABI* below).

```bash
pnpm install
pnpm --filter @nx-lang/sdk-wasm build
pnpm --filter @nx-lang/sdk-wasm test
```

## Loading: compile once, host many

The two halves of loading are separate on purpose. `compileNxModule` produces a `WebAssembly.Module`
— the expensive, cacheable half — and `createNxHost` instantiates it, which takes tens of
milliseconds. A caller keeps the module and creates hosts from it as often as it needs to.

```ts
import { compileNxModule, createNxHost } from "@nx-lang/sdk-wasm";

// In a browser: stream the module straight from the network.
const module = await compileNxModule(fetch(nxModuleUrl));
const host = createNxHost(module);

const artifact = host.buildProgramArtifact(source, { fileName: "input.nx" });
try {
  const [{ bytes, metadata }] = artifact.generateNxIr();
  console.log(metadata.identity, metadata.fingerprint, bytes.byteLength);
} finally {
  artifact.dispose();
}
```

`buildProgramArtifact` is the one-module case of a workspace build; see *Workspace builds* below.
A build that reports an error throws `NxEvaluationError`. One that succeeds can still have
warnings, such as a doc link that names nothing; `artifact.diagnostics()` returns them, with info and
hints, in the same shape.

`compileNxModule` also accepts the module's bytes or an already-compiled `WebAssembly.Module`, so a
caller that has one already can pass it through without a special case.

Two entry points are selected by the package's `exports` conditions, and both expose the same
`createNxHost`:

- the default entry supplies WASI through `@bjorn3/browser_wasi_shim`;
- the `node` entry supplies it through `node:wasi`, and adds `loadNxModule()` for callers reading the
  module from the filesystem. Node marks `node:wasi` experimental and warns on import; the package's
  own tests and the playground's example check run with `--no-warnings`.

## Language snapshots

```ts
const uri = "nx://tenant/form.nx";
const snapshot = host.createLanguageSnapshot([{ uri, version: 1, source }]);
try {
  const hover = snapshot.hover(uri, { line: 2, character: 3 });
  const completions = snapshot.completions(uri, { line: 2, character: 7 });
  const report = snapshot.diagnostics();
  const symbols = snapshot.documentSymbols(uri);
  const tree = snapshot.sourceTree(uri); // unstable
  // The value of `let greeting = "Hello"`, by its key in the source tree.
  const answer = snapshot.sourceEdit(uri, "greeting.value", {
    kind: "setValue",
    value: { kind: "string", value: "Hi" },
  }); // unstable
} finally {
  snapshot.dispose();
}
```

A snapshot is immutable: build a new one when a document changes. Analysis runs on the first query
and is cached for the snapshot's lifetime, so several queries against unchanged text cost one
analysis. Positions count UTF-16 code units, the way JavaScript strings and browser editors count,
and results are the `@nx-lang/language-protocol` shapes, re-exported here.

`sourceTree(uri)` answers every piece of a document as a typed node, with the declarations the nodes
refer to; the protocol's README describes the answer. It is **unstable**: its shape may change in any
release until a later one commits to it. `sourceEdit(uri, key, edit)`, unstable too, answers the
text edits that set a value, set a line of text or remove an attribute at the node with that key, or
why it cannot.

`createLanguageService(host, options)` implements the protocol's `NxLanguageService` over these
snapshots, with a bounded cache of analyses. A host whose context declarations live in a catalog
passes the catalog as a document of its own and names it as an implicit import:

```ts
const service = createLanguageService(host, {
  documents: [{ uri: "nx://host/drawnui.nx", identity: "drawnui.nx", source: catalog }],
  implicitImports: ["drawnui.nx"]
});
```

Every queried document then sees the catalog's exported declarations without an import line, and
because its text is analyzed as written, every answer is already in its own coordinates. A
diagnostic inside the catalog is reported against the catalog's URI, never the visitor's. The
answering and the cache are `@nx-lang/language-core`, the same code the HTTP handler runs.

## Workspace builds

A program can span several in-memory modules. The build takes them with an entry and, optionally,
identities every other module imports implicitly, as if it began with `import "<identity>"`:

```ts
const artifact = host.buildWorkspaceArtifact({
  modules: [
    { identity: "drawnui.nx", source: catalog, version: "9" },
    { identity: "input.nx", source }
  ],
  entry: "input.nx",
  implicitImports: ["drawnui.nx"]
});
try {
  const [snippet] = artifact.generateNxIr();
  // snippet.bytes names drawnui.nx at version "9" in its module table and carries none of it.
} finally {
  artifact.dispose();
}
```

An implicit import behaves exactly as the written wildcard import would, which means it sees what
the module exports; a catalog declares its controls with `export`. A build failure is an
`NxEvaluationError` whose diagnostics each carry a label against the identity of the module they
belong to, in that module's own lines and bytes.

`generateNxIr(options)` emits one image per requested module, the entry alone by
default: `{ modules: [] }` emits every module of the program, entry first, and `{ modules:
["drawnui.nx"] }` emits the catalog on its own. Each artifact's module table records the version
each module was given in `modules[].version`, or `""` for one given none. The debug section, spans and source
text, is left out unless `{ debug: true }` is passed; with it, the artifact differs from the one
without only in that section. The metadata beside each artifact names the module, its fingerprint,
the schema and ABI, the required features, and the module's function and component entrypoints by
name.

## Libraries

A server that compiles many tenants' NX against the same libraries loads them once per host into a
registry, then builds and validates every tenant's workspace against a build context from it. A
library is a logical root, an optional version, and its modules named relative to the root; one
library imports another by a relative path to its root, exactly as a directory library would:

```ts
const registry = host.createLibraryRegistry();
const libraryWarnings = registry.loadLibraries([
  { root: "libraries/chat-link", modules: [{ identity: "ChatLinkConfig.nx", source: chatLinkSource }] },
  { root: "libraries/question-flow", version: "3", modules: questionFlowModules }
]);
const context = registry.createBuildContext({
  implicitImports: ["libraries/chat-link", "libraries/question-flow"]
});

const diagnostics = host.validateWorkspace({ modules: tenantModules, buildContext: context });
const artifact = host.buildWorkspaceArtifact({
  modules: tenantModules,
  entry: "chat-link.nx",
  buildContext: context
});
```

`loadLibraries` loads a list in dependency order, whatever order it is given in; `loadLibrary`
loads one whose dependencies are already loaded. A library whose analysis reports errors, or that
imports a root nothing loaded, is not retained, and the call throws `NxEvaluationError` with the
diagnostics. A library that loads answers with its own warnings, info and hints, rendered against
its source; this is the one place a host sees them, since validation and builds of a workspace leave
them out. A root is immutable for the registry's life: loading it again with the same modules and
version does nothing, and loading it with different ones throws naming the root. A build context
holds the libraries it sees, so it stays usable after its registry is disposed; one created with
`visibleRoots` sees only those libraries and what they depend on, and a visible root that is not a
loaded library throws naming it.

An implicit import may name a loaded library's root as well as a workspace module, with the meaning
of a written wildcard import of the library, so tenant source uses the libraries' declarations with
no import line. An identity that is both a workspace module and exactly a library's root is refused
as ambiguous. `implicitImports` given to a build or validation replaces the context's own, so
`implicitImports: []` builds without them.

A library's root names its modules, so it reserves its whole namespace: a workspace module whose
identity lies under a visible or linked library's root, such as `libraries/question-flow/Step.nx`,
fails validation and the build with `workspace-module-in-library-root` rather than standing in for
the library's module.

`validateWorkspace` analyzes a workspace without building it and answers with every diagnostic of
the submitted modules — errors, warnings, info and hints — as data, never throwing for NX
diagnostics. An in-memory library's own warnings are not among them; its errors, which fail a
build, are. It is
what an editor or an authoring API reports to the person writing the source; a build then throws
only for what validation already said, with the same diagnostics.

Every module of a library a program links is a module of the program: `generateNxIr({ modules:
[] })` emits an image for each, named `<root>/<module>` (for example
`libraries/question-flow/QuestionFlow.nx`) and recording the library's version. A library module's
image is the same bytes whichever tenant's program emitted it — it carries every declaration a using
image could reach, derived ones included — so a runtime prepares it once with `@nx-lang/ir-runtime`
and links every tenant's entry image against it:

```ts
const prepared = new Map(libraryImages.map((image) => [image.identity, prepareNxIrModule(image.bytes)]));
const program = linkNxIrProgram(prepareNxIrModule(entry.bytes), {
  resolve: (identity) => prepared.get(identity)
});
```

## Standard libraries

A standard library is NX source the module itself carries, imported by a reserved name:
`import "@nx/agent"`. Nothing is loaded for it. Every entry point that analyzes or builds NX resolves
it with no registry, build context or option, and a `loadLibrary` whose root lies under `@nx/` is
refused with `library-root-reserved`. A path under `@nx/` that names no standard library is
reported as `unknown-standard-library`, listing those that exist.

`@nx/agent` is the first: product-neutral types for declaring an AI agent, its documents and its
tools. It is **unstable**, so its declarations may change incompatibly in any release, including a
patch release; a host gets a change only by moving its pin of the NX packages.

```ts
const registry = host.createLibraryRegistry();
// A host library that names an agent type writes the import itself: a module of an implicitly
// imported library receives no implicit imports.
registry.loadLibrary({
  root: "libraries/chat-link",
  modules: [{ identity: "ChatLink.nx", source: 'import "@nx/agent"\nexport type AssistantConfig = { agent?:Agent }' }]
});
// Naming the standard library's root as an implicit import puts it in scope for tenant source, so
// an authored config needs no import line.
const context = registry.createBuildContext({ implicitImports: ["libraries/chat-link", "@nx/agent"] });
const artifact = host.buildWorkspaceArtifact({ modules: tenantModules, entry: "main.nx", buildContext: context });

// The library's image is emitted like any library module's and stored with the program's others;
// no runtime carries it.
const images = artifact.generateNxIr({ modules: [] });
const library = prepareNxIrModule(images.find((image) => image.identity === "@nx/agent/agent.nx")!.bytes);
const version = library.version; // 16 hex digits derived from the library's source
```

A program links `@nx/agent/agent.nx` only if something it uses imports the library, and the image
is the same bytes whichever program emitted it. Its version is read from that image; a host that
needs it before any tenant compiles builds the one-line source `import "@nx/agent"` and emits the
library image from it. The library image lists the required feature `function-reference-type-v1`,
so the runtime that links it must be a release that supports that feature.

## Declaration schemas

A host that hands an NX function to a system that speaks JSON Schema — a language model's tool
interface, an MCP client — asks the artifact for it while it compiles. `functionSchema` answers with
JSON Schema (draft 2020-12) for the function's arguments and for its result, its `///` documentation,
and one entry per parameter:

```ts
const artifact = host.buildWorkspaceArtifact({
  modules: [{ identity: "tools.nx", source }],
  entry: "tools.nx"
});
try {
  const tool = artifact.functionSchema({ name: "findPlans" });
  tool.description;  // "Finds the plans that fit a team.\n\nPlans are sorted by price."
  tool.summary;      // "Finds the plans that fit a team."
  tool.inputSchema;  // { $schema, type: "object", properties: { teamSize: { type: "integer", … } }, … }
  tool.outputSchema; // { $schema, type: "array", items: { $ref: "#/$defs/Plan" }, $defs: { Plan: … } }
  tool.parameters;   // [{ name: "teamSize", type: "int", required: true, description: "…" }, …]

  const images = artifact.generateNxIr(); // the image a runtime calls the function from
  store(tool, images);
} finally {
  artifact.dispose();
}
```

with `tools.nx`:

```nx
/// A plan a team can buy.
type Plan = {
  name:string   /// The plan's display name.
}

/// Finds the plans that fit a team.
///
/// Plans are sorted by price.
let findPlans(
  teamSize:int,   /// Number of people who need a seat.
  maxMonthlyPrice?:int
): Plan* = { <Plan name="Team" /> }
```

These two queries are the supported way to read a program's types and documentation. The NX IR
image holds neither — it erases generic arguments, records no alias targets, and carries no doc
comments — so a host that only executes images, with `@nx-lang/ir-runtime`, derives the schemas
when it compiles and stores them beside the images. Doc comments and these queries first ship
together in release 0.6.0, the minimum version for both.

A function is named by the identity of its module and its name, the pair a `Function` record
carries, so a host holding one from an evaluated value asks for its schema directly. The module
defaults to the entry; a library module is named `<root>/<module>`, `@nx/agent/agent.nx` for the
agent library. Any function qualifies, exported or not. `typeSchema(reference, { direction })`
answers for a record, action, union, type alias, `<Target>.Update` or `<Target>.Property`.

| Option | Query | Meaning |
| ------ | ----- | ------- |
| `hostSuppliedTypes` | `functionSchema` | Types whose parameters the host fills in itself, such as `{ module: "@nx/agent/agent.nx", name: "ToolContext" }`. A parameter declared with one, with a record extending one, or with a type alias of either, is left out of `inputSchema` and its entry names the type as `hostSupplied`. A parameter whose type holds one without being one, under `+` or as a field of a record at any depth, stays in `inputSchema` and its entry lists the types it holds as `hostSuppliedWithin`. A type the program does not declare matches nothing. An entry's `typeRef` names the record or union the parameter is declared with, and through a type alias what the alias denotes. |
| `direction` | `typeSchema` | `output` (the default) describes a value a runtime returns: every record carries `$type`. `input` describes a value a host supplies: `$type` is asked for only where a runtime needs it to choose a shape, at an abstract record or a payload union case. |

A schema describes the canonical JSON encoding and nothing wider: a value valid against
`inputSchema` is accepted as the function's arguments by a runtime running the image from the same
artifact, and a value the function returns is valid against `outputSchema`; the package's tests
hold both against `@nx-lang/ir-runtime`. Objects are closed (`additionalProperties: false`), an
optional field or parameter is left out of `required` rather than made nullable, and `object` is
`{ "not": { "type": "null" } }`, any value but `null`. Records, unions and applied generic records are `$defs` entries the document refers to by
`$ref`, so a recursive type is described once. The mapping for every type form is on the website's
*Declaration schemas* reference page.

A type with no JSON form is reported, never approximated, and the answer is still returned: the
affected schema is absent and `diagnostics` says why, while the other side is answered.

| Code | Meaning |
| ---- | ------- |
| `schema-inexpressible-type` | A parameter, field or result has a function type, a function reference type (`FunctionTool.function`), a component type, markup, an abstract record nothing in the program extends, or a result the checker could not infer. Labeled at the member. |
| `schema-ambiguous-discriminator` | Two shapes at one abstract-record site share a `$type`, which a runtime refuses as ambiguous. |
| `schema-unknown-declaration` | The reference names nothing in the program. Thrown as `NxEvaluationError`, not answered. |

## Spelling a runtime value

The IR runtimes return values in canonical JSON. `artifact.formatValue(value, options)` spells such
a value as `{ text, nodes }` against the artifact's program, from the formatter `formatValue(value)` uses,
so a host that runs a program on `@nx-lang/ir-runtime` shows its values as the command line would.
The program is not evaluated.

```ts
const artifact = host.buildProgramArtifact(`external component <Button label:string emits { Tapped { } } />
type Size = { width:float64 }`);
try {
  artifact.formatValue({ $type: "Size", width: 3 }).text; // <Size width=3.0 />
  artifact.formatValue({
    $type: "Button",
    label: "Add",
    onTapped: { $type: "ActionHandler", action: "Button.Tapped", token: "h1-1" }
  }).text;
  // <Button
  //   label="Add"
  //   onTapped=<ActionHandler action="Button.Tapped" token="h1-1" />
  // />
} finally {
  artifact.dispose();
}
```

An `ActionHandler` record, which the runtimes return where a handler is bound, is spelled as that
record; `formatValue(value)` refuses one, since an interpreter handler has no token. Canonical JSON writes
a whole `float64` as it writes an `int`, and a constant union case as a bare string, so each number
and string is read by the type its record declares for it: `width=3.0` above. For a value with no
record around it, `options.type` gives its type (`formatValue(3, { type: "float64" })` is `3.0`). The
records may be declared in the entry module or in a library the program links. A field typed by a
type parameter is read as an `int` when whole, since the value does not carry the type argument.
`options.state` names a component, and the value is that component's state, spelled one
`name=value` per line in declaration order, each declared at its state field.

A value outside the canonical format throws `NxEvaluationError` with code `nx-value-invalid`, and
one with no NX spelling, a sequence directly in a sequence, `nx-text-unspellable`; either names the
pointer of the value at fault. The artifact stays usable. `undefined`, which JSON cannot carry,
throws `TypeError`; the empty value is `null` or `[]`.

## The image

`NxGeneratedNxIr.bytes` is the artifact as an NX IR image: a binary of 32-bit cells that
`@nx-lang/ir-runtime` reads in place, copied out of the module's memory so it outlives the artifact
and the host. It is byte for byte what the Node SDK, the .NET SDK and the CLI emit for the same
input, and no debug section unless asked for. `host.explainNxIr(bytes)` renders an image as the
text `nxlang ir explain` prints, with every table index resolved, and throws `NxEvaluationError`
for bytes that are not an image this build reads. The layout is documented in
`docs/nx-ir-format.md`.

## Sessions

`artifact.startSession(options)` renders a root, a function or a component of the entry module, and
keeps its output current. The model is the one React and SwiftUI use: the output is a function of
the root's arguments, the environment and component state; a handler changes state; and only what
depends on a change runs again. A session differs from them in three ways:

- **The output is a value stream, not a tree of objects.** `session.firstBatch` and each
  `session.flush()` are batches of [`docs/nx-value-stream.md`](../../docs/nx-value-stream.md), which
  `DomApplier` of `@nx-lang/web` applies to a DOM and `HostMirror` of `@nx-lang/value-stream` to a
  plain structure.
- **Nothing is written until the host flushes.** `dispatch`, `setArguments` and `setEnvironment`
  only record inputs. `flush()` returns one batch for all of them, or `undefined` when nothing
  changed.
- **A failed flush changes nothing.** It throws `NxEvaluationError`, the session is what it was
  after its last successful flush, and the first diagnostic's `note` lists the inputs it dropped.
  A limit that was reached is named in `help`.

```ts
import { createNxHost } from "@nx-lang/sdk-wasm";
import { DomApplier } from "@nx-lang/web";

using artifact = host.buildProgramArtifact(source, { fileName: "main.nx" });
using session = artifact.startSession({
  root: "Counter",
  arguments: { start: 2 },
  environment: { unit: "taps" },
  limits: { maxFuel: 1_000_000 }
});

const applier = new DomApplier(container, {
  // A tapped handler comes back as a dispatch batch. Actions no handler took are effects.
  send: (bytes) => {
    for (const effect of session.dispatch(bytes).effects) {
      console.log(effect.component, effect.action);
    }
    const batch = session.flush();
    if (batch !== undefined) {
      applier.apply(batch);
    }
  },
  components: { Button: (context) => makeButton(context) }
});
applier.apply(session.firstBatch);
```

`session.reset()` returns a batch that builds the whole output again, for a host that lost its
copy. A session holds what it needs of the program, so the artifact may be disposed first. Values
cross as canonical JSON, the form `@nx-lang/ir-runtime` uses. The limits are those of
`SessionOptions` in [`crates/nx-ir-runtime`](../../crates/nx-ir-runtime/README.md), under the names
its diagnostics use (`maxFuel`, `maxLiveNodes`, `maxLiveItems`, `maxStackBytes` and the rest).
`maxLiveNodes` and `maxLiveItems` are checked as the output grows, so a loop that does not end
fails at a bounded size; `maxBatchCells` bounds each batch the session hands to the page.

### Hot reload

`session.reload(program, { resetAll })` swaps a new program into the session, for an editor that
rebuilds on each edit. It is what React Fast Refresh and Flutter's hot reload do: each component
instance keeps its state where the new program declares that state as the old one did, at the same
place of the output, and an instance whose state declaration changed starts over with everything
below it. `resetAll` starts every instance over.

```ts
using edited = host.buildProgramArtifact(newSource, { fileName: "main.nx" });
const { batch, report } = session.reload(edited);
applier = new DomApplier(container, options); // a reload batch builds the output from nothing
applier.apply(batch);
for (const entry of report.changed) {
  console.log(`Reset: ${entry.component} (${entry.path})`);
}
```

The batch is a reset batch in the next epoch, as `reset()`'s: handler tokens and realized items of
the old epoch are gone. `report.changed` lists the instances that started over, `report.below` the
ones under them, and `report.unmatched` the ones the new output has no place for; after `resetAll`,
`report.all` is set and the lists are empty. A reload that
fails throws `NxEvaluationError` and changes nothing: the session goes on with the program it had.

### Undoing a flush

A host that cannot apply a batch (its tree is too deep to draw, say) drops the batch and calls
`session.undoFlush()`. The session is then what it was after the flush before, which is what the
host still shows, and the call answers with the inputs that are gone, such as `["dispatch 3"]`. It
undoes the last successful `flush`, `reset` or `reload`, once. A session keeps what this needs only
when started with `keepUndo: true`, and only until its next flush; without it `undoFlush` throws
`NxEvaluationError` with the code `nx-session-undo`.

### Realized items

A host that shows a few items of a long list realizes them one at a time, as a virtualized list in
React or SwiftUI renders its visible rows. The list is an external component with an items field
and a field that holds a template function:

```nx
external component <List TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />
```

```ts
const item = session.realizeItem({
  node, // the list's node id in the value stream
  template: "ItemTemplate",
  items: "ItemsSource",
  index: 12,
  item: "Item",
  indexParam: "Index"
});
mirror.apply(session.flush()!); // ITEM_REALIZE carries the item's content
session.releaseItem(item);
```

It differs from those lists in three ways:

- **The host decides what is realized.** The session builds content only for the items the host
  asked for, and never realizes or releases one by itself, except to release an item whose key
  left the list or whose element was removed.
- **Items are matched by the key of their record type.** When the list changes, a realized item
  follows the item with the same key (its position, for a type without a key) and the batch says
  its new index in `ITEM_INDEX`.
- **State lasts until release.** A component in an item's content keeps its state while the item
  is realized, however far the host scrolls.

An item whose content fails in a flush is emptied and stays realized, and the rest of the flush
goes through. `session.itemFailures()` lists the items the last flush emptied, with diagnostics.

`maxStackBytes` defaults to 512 KiB here, half the runtime's own default. It is measured on the
module's linear-memory stack (16 MiB, never the limit) and stands for the engine's native stack,
which a module can neither raise nor measure and whose overflow is a trap that ends the host. In
Node 22 the engine traps when the measured stack reaches about 1.17 times its native stack: about
1,150 KiB on V8's default stack. So the default ends a runaway build in a diagnostic naming
`maxStackBytes` on a default stack, with room for about 150 nested component instances. On an
engine thread with less than half a megabyte of native stack, lower it to what is free.

A request the session cannot read, such as a limit it does not have or a value that is no
canonical value, throws `NxEvaluationError` with the code `nx-session-request`, like any failed
call.

The package offers a session and no one-shot evaluation: to evaluate a function for its value, run
its image with `@nx-lang/ir-runtime`.

## A trap ends the host; the caller replaces it

The module targets `wasm32-wasip1`, where a panic aborts rather than unwinds. A panic or an
out-of-bounds access inside the module therefore ends the instance and its memory — there is no
`catch_unwind` that could hide it, and the request that trapped is lost.

The SDK makes that explicit rather than papering over it:

- the call that trapped throws `NxHostCrashedError`, naming the operation;
- every later call on that host throws the same error without entering the module, and `host.crashed`
  is `true`;
- `dispose()` on resources from a crashed host is tolerated, so cleanup paths never mask the crash;
- the caller recovers by calling `createNxHost` again on the compiled module it already has. That
  costs an instantiation, not a download or a recompilation.

```ts
try {
  return compile(host, source);
} catch (error) {
  if (error instanceof NxHostCrashedError) {
    host = createNxHost(module); // same module; no fetch
  }
  throw error;
}
```

The playground does exactly this inside its worker, so a compiler crash costs one request and the
editor stays live.

## Errors

| Error                      | Thrown when                                                          |
| -------------------------- | -------------------------------------------------------------------- |
| `NxEvaluationError`        | NX reports diagnostics: source that does not compile, a `root` that is missing, fails or has no NX spelling, an unparseable snapshot URI, duplicate identities, a library that cannot be loaded, a schema query for a declaration the program does not have. Carries `diagnostics`. |
| `NxDisposedResourceError`  | An operation is attempted on a disposed artifact, snapshot, registry, build context or host. Disposing twice is allowed. |
| `NxHostCrashedError`       | The module trapped, and on every later call to that host. Carries `operation`. |
| `NxWasmError`              | The module's ABI version is not the loader's, or it answered in a shape the loader cannot read. |

The names and shapes match `@nx-lang/sdk-node`, so code can move between the two bindings.

## ABI

The module exports `nx_wasm_abi_version`, which the loader checks before any other call and refuses
when it disagrees, naming both versions. The current version is 15, which added
`nx_wasm_session_reload`, `nx_wasm_session_reload_report` and `nx_wasm_session_undo_flush` and the
`keepUndo` start option; 14 added `nx_wasm_session_realize_item`, `nx_wasm_session_release_item`
and `nx_wasm_session_item_failures`; 13 added the other `nx_wasm_session_*` exports. Version 4 added library
registries (`nx_wasm_registry_new`, `nx_wasm_registry_load`, `nx_wasm_registry_free`), build
contexts (`nx_wasm_build_context_new`, `nx_wasm_build_context_free`) and
`nx_wasm_workspace_validate`, and gave `nx_wasm_workspace_build` a build-context handle argument
(null for none); 5 added `nx_wasm_program_diagnostics`; 6 added `nx_wasm_program_function_schema`
and `nx_wasm_program_type_schema`; 7 added `nx_wasm_snapshot_source_tree`; 8 added
`nx_wasm_program_format_value` and a `pointer` on every value node; 9 added
`nx_wasm_snapshot_source_edit`.

| Exports | Purpose |
| ------- | ------- |
| `nx_wasm_abi_version`, `nx_wasm_alloc`, `nx_wasm_free`, `nx_wasm_result_free` | The version check and the module's memory |
| `nx_wasm_program_build`, `nx_wasm_workspace_build`, `nx_wasm_workspace_validate` | Building and validating programs |
| `nx_wasm_registry_new`, `nx_wasm_registry_load`, `nx_wasm_registry_free`, `nx_wasm_build_context_new`, `nx_wasm_build_context_free` | Library registries and build contexts |
| `nx_wasm_snapshot_new`, `nx_wasm_snapshot_hover`, `nx_wasm_snapshot_completions`, `nx_wasm_snapshot_diagnostics`, `nx_wasm_snapshot_document_symbols`, `nx_wasm_snapshot_source_tree`, `nx_wasm_snapshot_free` | Language snapshots |
| `nx_wasm_ir_explain` | Explaining an image |
| `nx_wasm_session_start`, `nx_wasm_session_set_arguments`, `nx_wasm_session_set_environment`, `nx_wasm_session_dispatch`, `nx_wasm_session_realize_item`, `nx_wasm_session_release_item`, `nx_wasm_session_item_failures`, `nx_wasm_session_flush`, `nx_wasm_session_reset`, `nx_wasm_session_reload`, `nx_wasm_session_reload_report`, `nx_wasm_session_undo_flush`, `nx_wasm_session_free` | Reactive sessions |

Arguments cross as UTF-8 JSON in buffers from `nx_wasm_alloc`, or as an image's bytes for
`nx_wasm_ir_explain`; every operation answers with a pointer to a `{ status, ptr, len }` record
whose payload is UTF-8 JSON, except that `nx_wasm_program_nx_ir` answers with an NX IR bundle (a
`u32` header length, a JSON header `[{ identity, metadata, offset, length }]`, padding to four
bytes, then the images), released through `nx_wasm_result_free` before the call returns. A session
batch crosses as value-stream bytes: `nx_wasm_session_dispatch` takes one,
`nx_wasm_session_flush`, `nx_wasm_session_reset` and `nx_wasm_session_reload` answer with one (an
empty payload when a flush has nothing to say), and `nx_wasm_session_start` answers with the
session's handle as a little-endian `u32` followed by the first batch. Handles
to artifacts, snapshots, registries and build contexts are opaque to the loader, and a build
context is refused by any host but the one that created it.

The Rust side is `bindings/wasm/native` (crate `nx-sdk-wasm-native`), over `nx-api`, `nx-codegen` and
`nx-language-service`. Its NX IR, diagnostic and schema payloads are the ones the Node binding serializes, and
the package's parity tests compare the two bindings' answers on every test run, so a divergence fails
the build rather than reaching a site.

## Layout

| Path            | What it holds                                                       |
| --------------- | ------------------------------------------------------------------- |
| `native/`       | The Rust crate and its ABI                                          |
| `src/`          | The loader, the two WASI entry points, the language service, errors and types |
| `scripts/`      | The wasm build and clean scripts                                    |
| `test/`         | Loader, SDK, language service, trap, entry-point, schema agreement and Node-SDK parity tests |
| `test/fixtures/schema/` | The schema corpus: one NX source per mapping, with the documents the export answers and argument cases |
| `dist/nx.wasm`  | The built module (gitignored; produced by `pnpm run build`)         |

## Experimental graphics preparation

`artifact.prepareGraphics(request)` validates IR-evaluated graphics values using the shared
`nx-graphics` core and declaration identities resolved from this artifact. Its public unstable
`NxGraphicsPreparationRequest` / `NxGraphicsPreparation` interfaces describe values, construction
origins, viewport/resource limits and supplied text measurements. Origins/measurements are trusted
host reports, not an authentication boundary for arbitrary callers. No Skia is linked into the SDK.

Use `preflight: true` first: it validates identities and geometry/limits and returns deduplicated
`textRequests` (each with its `request`, first requesting element ID and provenance), with
`scene: null`. Measure those requests using the destination's supplied-font
service, then call again with `measurements` to obtain a prepared scene. A preflight never publishes
a scene with placeholder metrics. Diagnostics carry construction provenance and optional authored
call sites. Graphics numbers are checked for finiteness before JSON encoding; malformed requests
throw, and supported-profile preparation failures return structured diagnostics.

## Execution migration

`evaluateNx()` has been removed. Compile to IR and execute with `@nx-lang/ir-runtime`, then pass
its canonical value to `artifact.formatValue(value, options)`. Formatting does not execute source.
See the [migration guide](../../docs/hir-interpreter-retirement.md).
