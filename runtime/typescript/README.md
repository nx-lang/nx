# @nx-lang/ir-runtime

Evaluates persisted NX IR in JavaScript, in a browser or under Node, with no compiler and no NX
checkout. The IR is the schema 6 image `@nx-lang/sdk-wasm`, `@nx-lang/sdk-node`, the .NET SDK
and the `nxlang` CLI emit for one module of a compiled program: a binary a runtime reads in place.
This package links images by name and turns them into values.

Use it when JavaScript only needs to *execute* an already compiled program. When JavaScript needs
to *compile* NX source or answer editor queries over it, use `@nx-lang/sdk-wasm`, which emits the
artifacts this package runs.

## Prepare, link, evaluate

An artifact carries one module and a table naming the modules it references. A host prepares each
module once and links an entry module against the prepared modules a resolver supplies:

```ts
import { createNxHost } from "@nx-lang/sdk-wasm";
import { evaluateFunction, linkNxIrProgram, prepareNxIrModule } from "@nx-lang/ir-runtime";

// The catalog ships with the host as bytes and is prepared once per page.
const catalog = prepareNxIrModule(catalogBytes);

// Each snippet's image names the catalog and the version it was compiled against. Here the SDK
// emits it; a host that stores images hands over the bytes it stored.
const artifact = host.buildWorkspaceArtifact({
  modules: [{ identity: "input.nx", source }],
  entry: "input.nx",
  implicitImports: ["drawnui.nx"],
});
const [{ bytes }] = artifact.generateNxIr();
const snippet = prepareNxIrModule(bytes);
const program = linkNxIrProgram(snippet, {
  resolve: (identity) => (identity === catalog.identity ? catalog : undefined),
});
const root = evaluateFunction(program, "root");
```

`prepareNxIrModule` takes a `Uint8Array` or an `ArrayBuffer`. The tables are read as 32-bit cells
through typed-array views over the bytes given, so nothing is copied and no table is decoded up
front; a string is decoded the first time it is named. One exception: a `Uint8Array` whose byte
offset is not a multiple of four is copied first, since a `Uint32Array` needs alignment. The SDKs
answer with fresh buffers, so a host that passes their bytes through pays no copy.

An image's templates section, which describes the constructions of its node table, is checked at
preparation as the Rust reader checks it, and a malformed one is refused with `nx-ir-templates`.
The compiler never writes one, so only a damaged or hand-made image is refused for it. Nothing is
evaluated through the section yet.

Linking checks, before anything is evaluated, that the resolver supplies every module the entry
names, that each one's version equals the version the entry recorded, and that every declaration
the entry references exists in the resolved module. A mismatch is an `NxIrRuntimeError` naming the
module and, for a version, both versions. A host that wants a snippet compiled against catalog
version 9 to run on catalog 10 passes `allowVersionMismatch: true`; the declaration check still
applies, so a control the newer catalog dropped is reported by name rather than failing midway
through drawing. Linking also checks what a module's templates assume about the declarations of
the modules it is linked with, and a module compiled against other
declarations than the ones linked is refused with `nx-ir-templates-link`, naming the module, the
template and the declaration. Linking never copies a prepared module, so one prepared catalog serves
any number of programs.

One module never needs a resolver: the NX prelude, `@nx/prelude.nx`, which holds the declarations
every NX module sees without an import — `Range` today. This package ships the compiled prelude of
the compiler release it was built with, and linking serves it for that identity whenever the host's
resolver returns nothing for it, at any depth of the link. A host that wants its own prelude returns
a prepared module for that identity and linking uses that instead. The built-in prelude is prepared
at most once and reused across programs, so nothing is decoded for a program that never reaches it.

An artifact whose module table names only itself — or names only itself and the prelude — is a
program on its own: `prepareNxIrProgram` prepares and links it in one call, and a prepared module of
that shape can be passed to the evaluation APIs directly. A prepared module that names other modules
must be linked first, and the evaluation APIs say so.

`prepareNxIrModule` validates the whole image before it answers: the magic and schema version, the
recorded length against the bytes given, every section, offset array and string range, the string
blob's encoding, the runtime ABI and required features, and every entry of every table against its
layout, so every index the image holds is inside the table it names. What fails is an
`NxIrRuntimeError` naming the problem, and an image from another schema is refused naming both
versions, before anything is evaluated. A truncated or altered image is refused the same way, never
with an exception from inside the reader. `tryPrepareNxIrModule` and `tryLinkNxIrProgram` return
the same as a result instead of throwing.

## Components, instances and dispatch

`initializeComponent` normalizes the props, materializes the state, renders the body and returns
the rendered output, the initial state and an *instance*: an immutable value the host holds and
hands back to `dispatchComponentActions`, which runs a batch and returns the rendered output, the
effects, the next state and the next instance. Every handler in a lifecycle's rendered output is a
record `{ $type: "ActionHandler", action, token }`; the token is how the host names that handler in
a batch, and it is valid only for the instance returned with it. This is the `Counter` of
`examples/nx/component.nx`:

```ts
const { rendered, instance } = initializeComponent(program, "Counter", { step: 2 });
// rendered.children[1].onTapped is { $type: "ActionHandler", action: "Button.Tapped", token: "h1-1" }
const next = dispatchComponentActions(program, instance, [
  { $type: "ActionHandlerInvocation", token: "h1-1", action: { $type: "Button.Tapped" } },
]);
// next.state.count is 2; next.rendered carries tokens h2-1 and h2-2; next.effects is []
const reset = dispatchComponentActions(program, next.instance, [
  { $type: "ActionHandlerInvocation", token: "h2-2", action: { $type: "Button.Tapped" } },
]);
// reset.state.count is 0 and reset.effects is [{ $type: "Reset" }], for the host to route
```

A batch entry is either an action record the component emits, which runs the handler the parent
bound under `on<Emit>` and is a no-op when none was bound, or an `ActionHandlerInvocation` naming a
handler of the instance's most recent output by token, with the action to feed it. Entries run in
order. A handler the component's own body bound reads the state live, so two patches in one batch
compound, and every `<Component>.State.Update` it returns patches the state; every other returned record
is an effect. A handler bound anywhere else, at the root or in a parent whose content the component
renders, sees only what it captured, and everything it returns is an effect. A failure throws
`NxIrRuntimeError` before anything is returned, and the instance the call was given is unchanged
and still usable. Tokens are `h<generation>-<n>`: the generation is `1` at initialization and one
more after every dispatch, and the number is the handler's position in a walk that visits lists in
order and object keys in sorted order, the same walk the Rust runtime does, so the two runtimes
hand out the same tokens for the same program.

A host that initializes a child from a parent's rendered descriptor passes the descriptor's fields
as props and the parent's instance as `options.parent`:

```ts
const page = initializeComponent(program, "Page");
const { $type, ...props } = page.rendered.children[1];
const searchBox = initializeComponent(program, "SearchBox", props, { parent: page.instance });
const submitted = dispatchComponentActions(program, searchBox.instance, [
  { $type: "SearchSubmitted", searchString: "docs" },
]);
// submitted.effects is [{ $type: "DoSearch", search: "docs" }], the parent's handler's result
```

Every `ActionHandler` record among the props, at any depth, is replaced by the handler the parent
holds under its token; a token the parent does not hold is a diagnostic, and such a record with no
parent is an unknown field. A handler property is never in the child's scope: its body cannot read
`onSearchSubmitted`. The handler substituted is the parent's own value, not a copy: the handler a
child's table holds under one token is the same object the parent's table holds under another, so
a host holding both instances can find the instance whose body created a handler by looking for it
in each ancestor's table.

There is no "update props" operation. A host that has to re-render an instance whose props changed
initializes again with the new props and `options.state` set to the state the instance holds:

```ts
const kept = initializeComponent(program, "SearchBox", { placeholder: "Find" }, { state: instance.state });
```

The state is validated as a complete state for the component, as `evaluateComponent` validates
its state argument, and the new instance's tokens start at generation 1 again.

## Rendering a root once

`renderOnce`, of the `session` entry, renders a root through the template engine: the value a
host would get from `evaluateFunction` or `initializeComponent`, with every authored component in
it replaced by what its body renders.

```ts
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { renderOnce } from "@nx-lang/ir-runtime/session";

const program = prepareNxIrProgram(bytes);
const page = renderOnce(program, "Page", { title: "Orders" }, { maxFuel: 100_000 });
```

The root is a function or a component of the entry module, and the arguments are by name: a
function's parameters, or a component's props and content. A component in the value is rendered
where it stands, with its state at its defaults, and so is every component its body places; each
piece of markup reads the environment of the place it is put, so content passed into a `provide`
sees what the `provide` gives. A handler is an `ActionHandler` record whose `token` is a decimal
string. Nothing is kept after the call: there is no instance, and no dispatch against what was
rendered. Rendering is the first build of the Rust runtime's session and nothing after it. The
value is built from the build's ops directly: no batch is written, applied to a mirror and read
back. Measured beside `evaluateFunction` of the same root, a render takes about 0.6 to 0.8 times as
long where the root is mostly literal markup (`large-catalog`), 1.5 to 2.4 times on `question-flow`
and, for a root of a few microseconds (`components`), 3.5 to 8 times, the range being how the two
are run: in one isolate in turn (`bench/run.mjs --interleave`) or each alone (see
[Performance](#performance)).

Every image of the program must have been compiled with its templates section, which is what the
compiler SDKs and the CLI emit by default. A program with an image that has none is refused with
`nx-ir-templates`, naming the module; the other APIs still run it.

A render runs under fuel and guards that are always on, each with the Rust runtime's default:

| Option | Default | What it bounds |
| --- | --- | --- |
| `maxFuel` | `10_000_000` | The events of the call: a template instantiated, a hole or block run, a derived result evaluated, a component instance, a call, a loop iteration, a handler run, and what matching keys costs. |
| `maxInstanceDepth` | `500` | How deeply template instances nest. |
| `maxComponentDepth` | `100` | How deeply component instances nest. |
| `maxLiveNodes` | `1_000_000` | The nodes of the rendered tree. |
| `maxLiveItems` | `4_000_000` | The rows of loops and the items of values the render holds: one for each row of a `for` block and one for each item of a leaf (a value hole's items among them). |
| `maxBatchCells` | `16_777_216` | The size of a batch a session hands to a host, in 4-byte cells. A render hands none, so it is not bound by it. |
| `maxCallDepth`, `maxRangeLength`, `maxInputSize` | As in *Limits* | As in *Limits*. |

One that is reached fails the call with `nx-ir-resource-limit`, and the diagnostic's `limit` names
it. `maxOperations` and `origins` are ignored, so one options object serves a render and an
evaluation. With `usage`, a render that returns sets `usage.fuel`, the fuel it spent, and a render
that throws leaves the object empty. `environment` is the root environment, as for the other
APIs.

`maxLiveNodes` and `maxLiveItems` are what bound the memory of a render. Each is checked every
time its count rises, as the Rust runtime checks it, so a render fails while creating the node,
template instance or row that takes a count above its limit, at the same event as the Rust
runtime, and holds at most the limit and what it was creating. A template instance's nodes are
counted together, after its holes; a new leaf's items together, before they are placed; a row
when it is created, before its iteration is charged. A loop that does not end therefore stops at
an output limit: `for i in 0..n { <i /> }` fails with `maxLiveNodes` while creating the
1,000,001st `<i />`, and `for i in 0..n { i }`, which holds a row and a leaf of one item an
iteration, fails with `maxLiveItems` while creating the row of iteration 2,000,001. A list a
program builds whole as a value before placing it is bounded by `maxRangeLength` for each loop
and by the fuel.

The defaults are a ceiling against runaway programs, not a memory budget: a render's live tree
holds about 180 bytes for a live node and 130 for a live item on the `rows` page (`node --expose-gc
bench/memory.mjs`), so the defaults allow about 0.7 GB, 180 MB of nodes and 500 MB of items. A host
with a small heap, a browser tab or a worker, lowers both. For a 128 MB worker, such as a Durable Object, the profile

```js
{ maxLiveNodes: 25_000, maxLiveItems: 50_000 }
```

fits with room for the host. What a render needs under it depends on the program, since a node's
or an item's cost does (a row's nested blocks are not counted, and an item's value can be large), so measure your
own pages. On the `rows` page, which holds about 5,000 rows under the profile, `bench/memory.mjs`
measures 4,990 rows (24,960 nodes and 34,936 items): the engine holds about 4.5 MB once the
render is built, but a whole `renderOnce`, which also holds its ops and the value it returns while
it runs, needs a heap of about 55 MB (`--max-old-space-size`), against 8 MB for ten rows (89 MB
before the value was built from the ops, when a render also held its batch and the mirror). A flush needs more than the tree it leaves for the same reason. In the Rust runtime
the same started session holds about 38 MB and its start needs about 43 MB at its peak.

The package has two builds of the entry. `@nx-lang/ir-runtime/session` is the one a client ships:
it counts fuel and nothing else. `@nx-lang/ir-runtime/session/metered` is the same engine with its
meter, for a server or a test that wants to know what a render ran: its `renderOnce` also takes
`meter`, an object it fills with `sites`, the events counted at each source site, and `flushes`,
the ops and cells of the batch, in the form `specs/value-stream/README.md` describes. Both import
`@nx-lang/value-stream`, a dependency of this package, and take the evaluator from the root entry,
so a page that loads both entries holds one copy of the runtime.

For the same images and arguments the value, the fuel and the meter report are those of the Rust
runtime's `render_once`, and the batch behind the value is byte for byte the first batch of its
`Session::start`. Two things may differ, and no corpus program reaches them: this runtime has
no stack bound of its own, so a render nested deeper than the JavaScript engine allows fails with
the limit `engine`; and a loop whose keys hold both an `int` and a float of the same value reports
a duplicate key, because a JavaScript number does not say which it was.

## A live session

`startSession`, of the `session` entry, renders a root and keeps it: the session of the Rust
runtime, run in JavaScript, with the members of `@nx-lang/sdk-wasm`'s `NxSession`. Its first batch
builds the output, inputs change what the session holds and write nothing, and `flush` writes one
batch that brings the host's tree up to date.

```ts
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";
import { HostMirror, encodeDispatch } from "@nx-lang/value-stream";

const session = startSession(prepareNxIrProgram(bytes), {
  root: "Page",
  arguments: { count: 3 },
  environment: { locale: "en" },
  limits: { maxFuel: 1_000_000 },
});
const mirror = new HostMirror();
mirror.apply(session.firstBatch);

// A click: run the handler the host's tree holds a token for, then write what changed.
session.dispatchActions([{ token, action: { $type: "Button.Tapped" } }]);
const batch = session.flush(); // undefined when nothing is to be said
if (batch !== undefined) {
  mirror.apply(batch);
}
session.dispose();
```

| Member | What it does |
| --- | --- |
| `firstBatch` | What the first build wrote: apply it first. |
| `dispatch(batch)` | Runs the handlers a dispatch batch names (`encodeDispatch` of `@nx-lang/value-stream`), and answers with `effects`, the actions no handler took, each with the `component` that emitted it, and `stale`, the tokens the output no longer holds. The batch must carry the session's epoch and `nextDispatchSequence`. |
| `dispatchActions(actions)` | The same with no bytes: each entry a handler `token` and its `action` as a canonical host value with its `$type`. It is one dispatch batch and takes the next sequence number, so a host may mix the two. An action that is not the handler's action type is refused with `nx-ir-dispatch`. |
| `nextDispatchSequence` | The sequence number the next dispatch batch must carry. |
| `setArguments(values)`, `setEnvironment(values)` | Give the root new arguments, or the program new root environment values, by name. Values the same as the ones held change nothing. |
| `flush()` | Runs what the inputs since the last flush changed and writes it, or returns `undefined`. |
| `reset()` | Flushes with no batch for it and writes the whole output again, in the next epoch, for a host that lost its tree. |
| `realizeItem(options)`, `releaseItem(item)`, `itemFailures()` | Build one item of a templated list at the host's request, let it go, and read which items the last flush emptied (*Realized items*). |
| `reload(program, options?)` | Swaps an edited program into the session, keeping component state where it still fits, and answers with the reset `batch` and the `report` of what started over (*Hot reload*). |
| `undoFlush()` | Takes back the last successful flush, reset or reload of a session started with `keepUndo` (*Undoing a flush*). |
| `liveNodes`, `fuelSpent` | The nodes the output holds, and the fuel the last call spent. |
| `dispose()` | Releases what the session holds: its trees, its tables, its engine, the arguments and environment it was given, its sink and its program, so a host that keeps the disposed object keeps none of them. It may be called again; any other member then throws with `nx-session-disposed`. |

A session holds copies of the values it is given, as the Rust session does: the arguments, the
environment values and the actions of `dispatchActions` are copied, every array and plain object
of them, once the call's input is measured and before anything reads it. A host may change or
reuse an object after passing it; the session sees a change only when the value is passed again,
and then compares it with the copy it holds. The copy costs about 70 µs for 1,000 small records.

A call that fails throws `NxIrRuntimeError` and leaves the session as it was before the call, the
stream tables and the schema later type entries are written from included. A
dispatch whose batch was taken and whose handler then failed still spends its sequence number. A
failed `flush` or `reset` goes back to the last successful flush: the inputs since are discarded,
and the first diagnostic's `note` names them, as `Discarded inputs: setArguments, dispatch 3.`
The limits are those of a render (*Limits*), given under `limits` by the names diagnostics use, and
`maxBatchCells` binds each batch. One bound is fixed, as it is in the Rust session: a state patch
may not leave a field it supplies nested more than 256 levels deep (a list, a record and a
handler's capture each count as a level), and the dispatch that would fails with
`nx-ir-resource-limit` naming `maxValueNesting` and patches nothing.

### Realized items

A host that shows a few items of a long list realizes them one at a time, as a virtualized list
renders its visible rows. The list is an external component with an items field and a field that
holds a template function:

```nx
external component <List TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />
```

```js
const item = session.realizeItem({
  node, // the list's node id in the value stream
  template: "ItemTemplate",
  items: "ItemsSource",
  index: 12,
  item: "Item",
  indexParam: "Index", // left out for a template that takes only the item
});
mirror.apply(session.flush()); // ITEM_REALIZE carries the item's content
session.releaseItem(item);
```

`realizeItem` calls the template with the item, and its index when `indexParam` names a parameter,
at the place of the list: the content reads the environment overrides around the list, and its
handlers dispatch as any other. The call returns the item's id, and the next flush's batch holds
the content in `ITEM_REALIZE`. The session works as the Rust one does:

- **The host decides what is realized.** The session builds content only for the items the host
  asked for, and releases one by itself only when its key left the list or its element was removed.
- **Items are matched by the key of their record type.** When the list changes, a realized item
  follows the item with the same key (its position, for a type without a key), and the batch says
  its new index in `ITEM_INDEX`. Realizing an item the session already holds returns the id it has
  and builds nothing.
- **State lasts until release.** A component in an item's content keeps its state while the item
  is realized. `releaseItem` drops the content, and the next flush says `ITEM_RELEASE`; an id the
  session does not hold is ignored.
- **A failed item fails alone.** A `realizeItem` that fails (a parameter the template's type does
  not have, an item the parameter does not admit, a template that divides by zero) throws and
  changes nothing. An item whose content fails in a later flush is emptied and stays realized
  while the rest of the flush goes through, and `itemFailures()` lists the items the last flush
  emptied, each with its diagnostics. A failed item loses the state of its components. It is
  built again when its item, its template or an environment value of its position changes, or
  when the host releases it and realizes it again. A failure that names `maxFuel`,
  `maxLiveNodes`, `maxLiveItems` or `maxBatchCells` is the whole call's: it fails the flush, as
  with no realized item. An item whose content runs past the JavaScript engine's stack (the limit
  `engine`) fails alone, as one that meets `maxStackBytes` does in the Rust session.
- **The content counts.** An item's nodes and rows count against `maxLiveNodes` and
  `maxLiveItems` as they are made, with the rest of the output.

A `reset` releases every realized item: the host realizes again what it still shows. With a sink,
the session realizes items only when the sink's `takesItems` is `true`; otherwise `realizeItem`
fails with `nx-session-item` and changes nothing.

### Undoing a flush

A host that cannot apply a batch (its tree is too deep to draw, say) drops the batch and calls
`session.undoFlush()`. The session then holds what it held after the flush before, which is what
the host still shows: its tree, its realized items and their failures, its stream tables and the
number its next batch takes. The call answers with the inputs that are gone, those the undone call
flushed and then those taken since, by the names a failed flush gives them, such as
`["dispatch 3", "realizeItem 2"]`. The sequence numbers of the dispatches stay spent. An undone
`reset` also gives back the epoch and the dispatch sequence it changed.

It undoes the last successful `flush`, `reset` or `reload`, once: a second call, a call before the first
flush, and a call on a session started without `keepUndo: true` fail with `nx-session-undo` and
change nothing. A flush with no input is not a flush to undo and leaves the one before it to be
undone, and so does a flush or reset that failed. `keepUndo` costs one more reference to the tree
the session held before its last flush and that flush's records in the tables' journal, and after a
reload the whole old session; undoing copies nothing. An undone reload puts back the session the
reload replaced, its program, its epoch, its pending inputs and its report included, and discards
the inputs taken since the reload. The flush before the reload can then no longer be undone, as in
Rust.

### Hot reload

`session.reload(program, options?)` is the Rust session's `reload`: it builds the same root again
under `program`, a prepared program or entry module as `startSession` takes, from the root arguments
and environment values the host last set and from the state of the session's component instances,
the inputs not yet flushed included.

```ts
const edited = linkNxIrProgram(prepareNxIrModule(newBytes), { resolve });
const { batch, report } = session.reload(edited);
mirror = new HostMirror();
mirror.apply(batch); // a reset batch in the next epoch
for (const entry of report.changed) {
  console.log(`started over: ${entry.path}`); // such as Page#0/TodoList["a"]#0
}
```

An instance keeps its whole state when the new build has the same component (its name and module)
at the same place, under the same enclosing instance, with the keys of the keyed rows around it,
the n-th of its component there, and when its state declaration is unchanged (the same field names
with the same types, in any order) and every value it holds fits the new program. Otherwise it
starts over, and so does every instance below it. Instances are matched by position unless keyed,
so key the rows of repeated stateful components (`for item in items key item.id`), such as the
questions of a survey, for their state to follow them when one is inserted above. A union case held
where no declared type names its union (an `object` field) is data, as a string is. The report has
`all`, and `changed`, `below` and `unmatched`, each entry `{ component, module, path }`, as
`sdk-wasm`'s; `{ resetAll: true }` starts every instance over. Options are read as `sdk-wasm` reads
them: any other value is no options. The batch and the report are the Rust session's for the same
programs and inputs (`test/session-scripts.test.mjs`). A reload releases every realized item, and
a dispatch batch of the epoch before runs nothing and reports its tokens stale.

A reload that fails (the new program lacks the root, fails to build it, refuses its arguments,
reaches a limit, or has its batch refused) changes nothing, `fuelSpent` included: the session goes
on with the old program and its pending inputs. With a sink, a reload is a reset frame: `begin`
with the next epoch, sequence `0` and the reset flag. It mends a session whose sink threw, as
`reset` does.

### Sinks

With `sink`, a session writes no bytes. Each call that writes ops (the start, a flush, a reset, a reload)
first numbers and checks them as the byte path does, and once the call has succeeded gives them to
the sink: `begin` with the epoch, the sequence and whether it is a reset, then one call for each op
in order (`root`, `create`, `createOpen`, `instance`, `set`, `listSplice`, `listSet`, `listMove`,
`free`, and the realized-item ops), each stream type and template told once through `type` and
`template` before the op that first uses it, then `end`, whose result the session's call returns.
Node ids, type and template ids, handler tokens, the epoch and the sequence are the byte path's: a
call takes a sequence number exactly when its batch would, so a `begin` carries the sequence that
batch would carry, and the numbers a sink sees may skip one where a batch would hold nothing but
freed strings. A value's `type` is a
schema key, which the frame's `typeId` maps to the stream type's id, and a handler value carries a
handle, which the frame's `token` maps to its token.

A call that fails gives the sink nothing. A session with a sink counts the strings its values hold
as the byte path does, for the sequence, and is told none of them; it is not bound by
`maxBatchCells`, and `keepUndo` with a sink is refused with `nx-ir-options`, since a
sink's output cannot be taken back.

A sink that throws has applied part of a call's ops, so the session is *broken*: the call throws
with `nx-session-sink`, its `note` the sink's message, and every later call but `reset`, `reload`
and `dispose` throws with `nx-session-sink` too. The session itself took the call, so `reset` or
`reload` writes the whole output to the sink again in a new epoch, and mends it.

### Against `@nx-lang/sdk-wasm`

A session started without a sink is assignable to `sdk-wasm`'s `NxSession` without `reload`, whose
program is this runtime's prepared program where `sdk-wasm`'s is its artifact, and `itemFailures`;
the options of one start the other, and a reload's options, report and result pass between the two.
Three things differ:

- **The error class.** A failed call throws `NxIrRuntimeError`, where `sdk-wasm` throws
  `NxEvaluationError`. The diagnostics carry the same codes, limits and notes.
- **Item failures.** `itemFailures` gives each item's `NxIrDiagnostic`s, the runtime's own.
- **`maxStackBytes`.** It is checked as every limit is and then ignored: this runtime has no stack
  budget, and a call nested deeper than the JavaScript engine allows fails with the limit `engine`.

The metered entry's sessions also have `takeMeterReport()`, which gives what
the calls since the last report ran by source site and what each wrote.

## Environment values

A program that declares `environment` values reads them with `env.name`. A host gives an evaluation
its root values with the `environment` option, an `NxEnvironment` that `environment(values)` makes
from values named by their simple name, or by their qualified name, `identity::name`, where two
environment values share one. An unknown or ambiguous name is `nx-ir-environment-name`, and a value
of the wrong type is refused as any host value is. A rendered component descriptor carries the
overrides written around it in `$env`; the host renders the child with
`environment.enter(descriptor)`, which adds them inside the ones it holds, and a malformed `$env` is
`nx-ir-boundary-type`. A component never sees `$env` among its props.

```ts
const dark = environment({ colorMode: "dark" });
const { rendered } = initializeComponent(program, "Page", {}, { environment: dark });
// A child descriptor in `rendered` may carry `$env`; render it in `dark.enter(child)`.
```

See *Environment values* in `docs/nx-ir-format.md` for the lookup order and the cost.

## Host values

What a host passes to an evaluation API, and what it gets back, are plain JavaScript data: `null`,
a boolean, a number, a string, an array, or a plain object, which is an object whose prototype is
`Object.prototype` or that has none. That is the JavaScript form of an NX value, and
`docs/nx-ir-format.md` (*Host values*) has the whole of it. JSON is one way to get such a value
and not the only one: an object the host built a moment ago is passed exactly as one it read with
`JSON.parse` is, with the same result and the same cost, and nothing is encoded on the way in.

```ts
// `greet` is declared `let greet(person:Person): string`, with
// `type Person = { name:string nickname?:string title:string = "Dr" }`.
evaluateFunction(program, "greet", [{ name: "Ada" }]);
evaluateFunction(program, "greet", [JSON.parse('{ "name": "Ada" }')]); // the same call
evaluateFunction(program, "greet", [{ name: "Ada", nickname: undefined }]); // and so is this
```

A member of a plain object that is `undefined` is a member left out, at any depth, which is what
an optional property of a TypeScript type produces. A field with a default takes its default, an
optional field is empty, and a required field is reported missing. The program is not given the
member, and the host's object is not changed: when a member is left out, the objects on the way
down to it are copied without it, and everything else is passed as it is.

Anything else is refused where it is passed, with `nx-ir-boundary-type` and the path to it: an
instance of a class, a `Date`, a `Map`, a `Set`, a typed array, a function, a symbol, a big
integer, and an item of an array that is `undefined`, which cannot be left out. That holds at any
depth, inside a value typed `object` too, and in every value the input limit covers. The runtime
converts none of these: a host that has a `Date` passes the text or the number it means, and one
that has an instance of a class spreads it.

```ts
class Person { name = "Ada"; }
// TypeScript refuses an instance where a host value is expected. Past a cast, the runtime does:
evaluateFunction(program, "greet", [new Person() as never]);
// nx-ir-boundary-type: Expected person to be null, a boolean, a number, a string, an array or a
// plain object, got an instance of Person, which is not a plain object.
evaluateFunction(program, "greet", [{ ...new Person() }]); // a plain object
```

What holds the values is read by the same rule: positional arguments, content and a batch are
each an array, and props, a state, a patch and arguments by name are each a plain object. The
evaluation functions take their input as `NxHostValue` and `NxHostRecord`, which admit a member
that is `undefined`, and return `NxCanonicalValue`, which has none, so what the runtime returns
can always be passed back.

The values the runtime returned are accepted back as they are, a state that holds a function value
included. The input is read once in a call, after the input limit and before anything is checked
or evaluated, and reading it charges nothing to `maxOperations`. An object that holds itself is
refused the same way. The same object held twice, side by side, is two values, read and measured
once for each place it is held: a value that shares one object in many places is as large as the
tree it spells, and `maxInputSize` is what bounds the reading of it, not `maxOperations`.

**What reading costs.** Plain data with nothing to leave out is checked in one pass and used as
it was passed, with no copy: up to about 30 ns for a record of three fields, measured by the
`input` phase of the harness below (*Performance*) on one machine. A value the check does not
settle is read again by a slower walk that keeps track of where it is and of the objects it is
inside, at about 100 ns for each record. Three things send a value there: a member that is
`undefined`, anywhere in it, nesting deeper than 32 levels, and an object made in another realm,
a `vm` context or a frame. It is the whole value that takes the slower walk, not the part that
caused it. A positional argument, an argument by name, an item of content and an entry of a batch
are each a value of their own; props, a state and a patch are each one value, so one `undefined`
member anywhere in a state sends the state. None of this is
noticed on a call of ordinary size, where it is microseconds. A host that passes thousands of
records on a path that runs often keeps to the fast one by leaving an absent member out instead
of setting it to `undefined`:

```ts
const row = { id, label, ...(note === undefined ? {} : { note }) }; // not { id, label, note }
```

The slower walk can be made cheaper, and has not been. `specs/future.md` (*Reading a host value
costs up to 30 ns a record, and about 100 on the slow path*) lists how: it can drop its set of
the objects it is inside when `maxInputSize` has already measured the value, since a value within
the limit holds nothing that holds itself; it can read an object's members as the fast check does
instead of listing their names first; and the input measure can report that it met only plain
data with no `undefined` member, which would let a call that sets a limit skip the reading
altogether.

## Limits

Every evaluation API takes runtime options:

| Option | Default | What it does |
| --- | --- | --- |
| `maxOperations` | Unlimited | The most operations one call may cost. |
| `maxInputSize` | Unlimited | The largest input one call may be given: its arguments, props, content, state, batch and patch. |
| `maxCallDepth` | `100` | The deepest chain of calls one evaluation may make. |
| `maxRangeLength` | `1_000_000` | The most integers one range may hold when a `for` iterates it. |
| `usage` | None | An object the runtime reports what the call used to: `operations` and `inputSize`. |
| `origins` | None | An object the runtime reports where the records of the call's value were constructed to: `entries`. |

**Set `maxOperations` for any code you did not write.** It is the only option that bounds work and
allocation; the other two do not. Three nested loops over ranges of a thousand run a billion
bodies inside both, and a function that doubles a list or a string on each of its 100 permitted
calls asks for 2^100 items. Unset, a call is unlimited, so a host that runs only its own programs
sees no change.

An operation is a unit of work on a value:

- a node evaluated;
- an item placed in a sequence a node builds (a list, a loop's result, an element's content), or
  in the list a call binds to a content parameter;
- 64 UTF-16 code units of a string a concatenation produces;
- a value checked against a declared type, where a record is one and then each of its fields;
- a pair of values an equality compares, and 64 code units of text it reads to compare them;
- a value written for the host, and 64 code units of text written.

Text is a string, and also a record's type name and field names, which a host can make as long as
it likes in a value it passes at `object`; declared names are short and cost nothing.

The rules are in `docs/nx-ir-format.md`, under *Evaluation cost*. The count depends on the images
and the input alone, so the Rust runtime, `nx-ir-runtime`, counts the same number and stops at the
same place. One budget covers one call and everything it does: the arguments and props it checks,
parameter and field defaults, value initializers, a component's state defaults and body, for
`dispatchComponentActions` every handler of the batch and the render after it, and the result it
writes. Each call starts with the whole budget, so options can be shared. A charge that would
exceed the budget fails the call before the operation runs, with `nx-ir-resource-limit` naming the
declaration and, for a charge made for a node of an image with a debug section, the span:

```ts
evaluateFunction(program, "tool", [input], { maxOperations: 100_000 });
```

A program costs what it evaluates, what it is given and what it returns: a loop over a thousand
items with a small body is a few thousand operations, and so are a thousand rows passed in or
returned. As a rough guide to what a budget buys, `for i in 0..1000000 { i * i }` is five million
operations, four million to run and one million to write its result, and takes about 130 ms in
Node 24 on a current laptop, some 40,000 operations a millisecond.

The rules are written so that every step that touches a value in proportion to its size is charged
in proportion, and the time and the memory of a call are proportional to its count. It is a claim
about every step of the runtime, and review has several times found a step that broke it, each
time through a large or unusual value a host passed at `object`. Four things back it now: the
input limit, which bounds what a step nobody has found can cost; a differential test that runs
generated host values through this runtime and the Rust one and requires the same count, input
size and failures; bounds on the Rust runtime's allocations for every generated case; and a time
report, which does not block a merge, of cases whose time grows faster than their count. What is
still open is the list of known findings in `crates/nx-codegen/tests/cost/mod.rs`, and steps
driven by a value a program builds, which only fixed probes exercise; `docs/nx-ir-format.md` has
the details under *Validation against generated host values*. So treat the budget as the first
limit on code you did not write, set `maxInputSize` beside it to bound what you hand that code
(see *The input limit* below), and keep a limit of your own on time and memory as well where you
have one: a CPU limit, or a separate isolate. The same holds for a
value held in many places too: a record that names one value twice, forty levels deep, costs a few
hundred operations to build and is 2^40 values to anything that walks it, so the type check, the
equality and the result that walk it are what pay. Two things follow that are worth knowing when
choosing a budget:

- Typed data is checked each time it meets a type. A list of `n` items returned through `k` calls
  that declare their result costs about `k × n`, and nested records are checked again by each
  record built around them.
- Two lists are compared item by item up to the first pair that differs, so two long lists that
  differ early are cheap to compare. Two records are compared field by field to the end under a
  budget, even after one field differs, so that the cost does not depend on the order fields are
  held in. The result is the same either way.

A value that is not a non-negative safe integer, `NaN` included, is refused with `nx-ir-options`
before anything is evaluated, never read as unlimited.

### The input limit

`maxInputSize` bounds what the host hands one call. The *input size* is defined in
`docs/nx-ir-format.md`, under *Input size*, and is measured the way a value written for the host
is charged: one for each value, a list, an empty one and a `null` included, and one more for every
64 UTF-16 code units of a string, of a `$type` and of each field name. It covers the arguments of
`evaluateFunction`; the function record and the arguments of `callFunction`; the props and the
content of `constructComponentDescriptor`; the props of `initializeComponent` and the `state` its
options carry; the props and the state of `evaluateComponent`; the batch of
`dispatchComponentActions`; the state of `normalizeComponentState`; and the state and the patch of
`applyComponentStatePatch`. Props, a state, a patch and arguments by name are each measured as one
record, and props left out are an empty record, which is one. An instance, and the `parent` of
`initializeComponent`, are not input: the runtime made them.

```ts
evaluateFunction(program, "tool", [input], { maxOperations: 100_000, maxInputSize: 1_000 });
```

A call whose input is larger fails with `nx-ir-resource-limit` whose `limit` is
`{ name: "maxInputSize", value }`, before the program is looked at and before any value is checked
against a type, so it is reported ahead of any other fault of the call, and a batch is measured
whole before its first entry runs. The diagnostic names no declaration. Measuring stops as soon as
the size passes the limit and does not recurse, so a value that is too large, that nests deeply or
that holds itself is refused by the limit and not by the engine. A member that is `undefined` is
a member left out and counts nothing. A value that is no canonical value, a `Date`, a `Map`, a
function, an instance of a class, counts as one and is not entered; a call within the limit then
refuses it (see *Host values*).
Unset, nothing is measured. The limit charges nothing to `maxOperations`, and a value that is not a
non-negative safe integer is refused with `nx-ir-options`.

Choose it together with the budget. Every step the runtime takes is meant to be charged in
proportion to the values it touches, and the limit is there for one that is not and that nobody
has found: with a budget `B` and a limit `C`, a step that does work in proportion to a host value
for a fixed charge costs at most about `B × C` in one call. At `maxOperations: 100_000` and
`maxInputSize: 1_000` that is about 10^8 values or 64-code-unit pieces of text, seconds at the
worst, where without a limit it had no ceiling. A tool's arguments are tens to hundreds of values,
so a limit in the low thousands refuses nothing ordinary. What the limit does not bound: a step
driven by a value the program builds itself, which is bounded by the budget squared; the state an
instance holds, which is bounded only when every call that wrote it had a budget; and the one
listing of an object's names that refusing a very wide object costs, about half a second for two
million names. So keep the limit on time and memory as well.

`measureInputSize(value, limit?)` measures one value as the limit does, without a call, so a host
can hold one part of what it passes, a model's arguments say, to a number of its own. With a limit
it stops as soon as the size passes it and returns some number greater than the limit. An object
is measured as the one record props, a state, a patch and arguments by name are; an array measured
as one value is one more than its items add to a call that takes them as arguments, content or a
batch. Pass a limit for any value that did not come from JSON: a value that holds itself has no
finite size, and measuring one with no limit does not return.

```ts
if (measureInputSize(modelArguments, 1_000) > 1_000) {
  return { error: "invalid-input", message: "The arguments are too large." };
}
```

### What a call used

Give a call a `usage` object and the runtime reports what it used: `operations` when
`maxOperations` is set, and `inputSize` when `maxInputSize` is set and the input was within it.
The runtime removes both members when the call begins and sets them when it ends, whether it
returns or throws, so the object never carries an earlier call's numbers. For a call that returns,
`operations` is its count, the least budget it succeeds under; for one that throws it is what was
charged before the failure, never more than the budget.

```ts
const usage: NxRuntimeUsage = {};
try {
  return evaluateFunction(program, "tool", [input], { maxOperations: 100_000, maxInputSize: 1_000, usage });
} finally {
  console.log(`tool used ${usage.operations} operations on an input of ${usage.inputSize ?? "more than 1000"}`);
}
```

Nothing is counted for the report alone: with no budget `operations` stays absent, so a host that
wants the count and no limit sets a budget it cannot reach. That is how to choose a budget from
measurement, by running the programs you mean to allow and reading what they cost:

```ts
const usage: NxRuntimeUsage = {};
let most = 0;
for (const input of representativeInputs) {
  evaluateFunction(program, "tool", [input], { maxOperations: Number.MAX_SAFE_INTEGER, usage });
  most = Math.max(most, usage.operations!);
}
const maxOperations = most * 4; // headroom over the largest count measured
```

The object must be one the runtime can write to: a frozen or non-extensible object, or a value
that is no object, is refused with `nx-ir-options` before anything runs. A write that fails when
the call ends is dropped, so it never replaces what the call returned or threw. Calls that overlap
and share one object, tool calls started together and awaited later, leave the numbers of
whichever ended last; give each call its own.

A range makes an enormous loop one token long — `for i in 0..2000000` is four tokens — so the count
is checked before the body runs at all, and a range above the limit fails with
`nx-ir-resource-limit` naming the limit. The default admits any loop a program is likely to write on
purpose. A host with a legitimately larger loop raises the limit:

```ts
evaluateFunction(program, "rows", [], { maxRangeLength: 5_000_000 });
```

Two limits are not options. Expressions may nest at most 1,000 deep across every call of one
evaluation, the bound the Rust runtime holds, so raising `maxCallDepth` does not let recursion reach
the engine's stack. And a `RangeError` the JavaScript engine raises during evaluation — a call
stack, a string or an array past what the engine holds — is reported as `nx-ir-resource-limit`
rather than thrown as itself. That failure depends on where the runtime runs, which its limit's
name, `engine`, says.

### Where records came from

Give a call an `origins` object and the runtime reports where each record of the call's value was
constructed, which is what links a preview back to the source: clicking a question in the output
finds the element that built it. When `evaluateFunction`, `callFunction`, `initializeComponent`,
`evaluateComponent` or `dispatchComponentActions` returns, `origins.entries` holds one entry for
each record of its value, or of its rendered output, that has an origin:

```ts
const origins: NxRuntimeOrigins = {};
const { rendered } = initializeComponent(program, "Greeting", { name: "Ada" }, { origins });
for (const { path, module, start, end } of origins.entries!) {
  // `path` is the record's JSON pointer within `rendered`: "" for `rendered` itself,
  // "/Children/0" for the first of its `Children`. `module` is a module identity, and
  // `start` and `end` the UTF-8 byte span, in that module's source, of the element.
}
```

A record's origin is the element expression that constructed it, or the range expression for a
range, and it stays with the record wherever the program takes it: bound to a name, passed as a
prop or an argument, held in state, placed in a list, returned. So a question a module declares
once and a component shows through `<Step question={roleQuestion} />` points at its own
`<SingleChoice … />`, not at the `Step`, and every record a loop builds points at the one element
in the loop body. A record `apply`, `merge`, `diff` or an update record builds takes the expression
that built it as its origin. Entries are in the order of the walk that numbers handler tokens:
depth first, a record before its fields, a list's items in order and a record's fields by name.

Spans come from the images' debug sections, so a record of a module whose image was built without
one has no origin and a report over stripped images stays empty; that is not an error. The runtime
replaces `entries` with an empty list when a call begins and fills it when the call returns, so a
call that throws, and every other call, leaves it empty. Nothing is collected for a call given no
report, so a host that never asks pays nothing and a record built during such a call has no origin
later. Neither does a record the host passes in, even one the runtime handed it in a state earlier.
Hosts that need to map helper expansion back to authored calls can opt into
`origins: { includeCallSites: true }`. Each entry then also has a `callSites` array of source locations,
innermost first. Its original `module/start/end` still identifies construction; callers must not use
call sites to resolve the constructed declaration. Default reports are unchanged. This optional
TypeScript host feature does not change values, IR encoding or charged evaluation operations.

A record rebuilt from another keeps its origin in every call, so an instance keeps the origins of
its state through every dispatch, reported or not. The report changes neither a call's operation
count nor its value, and records with origins are equal to records without. As with `usage`, the
object must be one the runtime can write to, or the call is refused with `nx-ir-options` before
anything runs, and calls that overlap should each have their own.

## Diagnostics

A runtime diagnostic names the declaration the failing expression belongs to, as
`identity::name`. When the artifact carries its debug section, which the CLI writes and the SDKs
emit on request, the diagnostic also carries the expression's span in the module's source. The
runtime never reads a source file.

Every `nx-ir-resource-limit` diagnostic carries `limit`, the limit that was reached, so a host tells
an exhausted budget from runaway recursion without reading the message:

| `limit.name` | `limit.value` | Reached when |
| --- | --- | --- |
| `maxOperations` | The budget | The call cost more operations than its budget. The diagnostic has no `source` when the charge was for a type check or for the result written, which belong to no node. |
| `maxInputSize` | The limit | The host passed the call more input than the limit allows. Nothing was evaluated, so the diagnostic has no `declaration` and no `source`. |
| `maxCallDepth` | The depth | Calls nested deeper than the option allows. |
| `maxRangeLength` | The length | A loop's range holds more integers than the option allows. |
| `maxExpressionNesting` | `1000` | Expressions nested deeper than the fixed bound. |
| `engine` | none | The JavaScript engine refused: its stack, or a string or an array too long for it. |

No other diagnostic carries `limit`. Runtime options the runtime cannot use are refused with
`nx-ir-options` before anything is evaluated.

A diagnostic may carry `note`, more context for the failure. A session's failed `flush` or `reset`
names the inputs it discarded there, and a sink's failure carries the sink's message
(*A live session*).

A diagnostic for a failure in an argument of the function a host called, through `callFunction`
or `evaluateFunction`, carries `argument`: the declared name of the parameter the value was passed
for, whether the arguments were passed by name or by position.

```ts
// `findPlans` is declared `let findPlans(teamSize:int, note?:string): string`.
const findPlans = { $type: "Function", module: "main.nx", name: "findPlans" };
try {
  callFunction(program, findPlans, { teamSize: "five" });
} catch (error) {
  if (error instanceof NxIrRuntimeError) {
    const [diagnostic] = error.diagnostics;
    console.log(diagnostic.code, diagnostic.argument); // nx-ir-boundary-type teamSize
  }
}
```

It is set for a value that does not fit its parameter's type, at any depth inside the value
(`nx-ir-boundary-type`, `nx-ir-boundary-field`), for a value inside it that is no host value at
all, a `Date` say (`nx-ir-boundary-type`, see *Host values*), for a `Function` record in the value that names
no function (`nx-ir-function-value`), and for a required parameter given nothing
(`nx-ir-arguments`). It says the failure is in what the host passed, so nothing else carries it,
even when the runtime finds the failure while it checks an argument:

- a failure a default raises, a parameter's or a record field's, by its expression, by a function
  it calls or by its value not fitting its type: a record's defaults are filled in while the
  argument that holds the record is checked, and they are the program's own;
- a resource limit, the budget spent while an argument is checked included;
- a failure in the function's body or in its result, more positional arguments than the function
  has parameters, and the `Function` record `callFunction` is given to say which function to call;
- a failure of any other entry point.

The Rust runtime names the same argument for the same call.

## Exports

| Export | What it does |
| --- | --- |
| `prepareNxIrModule`, `tryPrepareNxIrModule` | Validate and index one artifact. |
| `linkNxIrProgram`, `tryLinkNxIrProgram` | Link a prepared entry module against resolved modules. |
| `prepareNxIrProgram`, `tryPrepareNxIrProgram` | Prepare and link a self-contained artifact. |
| `evaluateFunction` | Evaluate a function entrypoint by name with positional arguments. The arguments may stop before trailing parameters that are optional or have a default; the function fills those itself. |
| `constructComponentDescriptor`, `initializeComponent`, `evaluateComponent` | Build a component's descriptor, initialize it into an instance, and evaluate it from explicit state. |
| `dispatchComponentActions` | Run a batch of actions and handler invocations against an instance. |
| `callFunction` | Call the function a `{ $type: "Function", module, name }` record names — a rendered template, say — with arguments keyed by parameter name; an argument the function does not declare is dropped, a parameter it declares and the arguments lack is a diagnostic naming it. |
| `NxFunctionRecord` | The type of that record: `$type` the literal `"Function"`, `module` and `name`. It is what a member declared at a function type renders as, and what a host supplies there. |
| `normalizeComponentState`, `applyComponentStatePatch` | Bring component state into its declared shape and apply a patch. |
| `measureInputSize` | The size of one value as `maxInputSize` measures it, without a call; given a limit, it stops as soon as the size passes it. |
| `NxRuntimeOptions`, `NxRuntimeUsage` | The options every evaluation function takes, and the type of the `usage` object among them that the runtime reports a call's `operations` and `inputSize` to. |
| `NxRuntimeOrigins`, `NxOriginEntry` | The type of the `origins` object among the options, and of each of its `entries`: a record's JSON pointer within the call's value, and the module identity and byte span of the element that constructed it. |
| `applyUpdate`, `mergeUpdates`, `diffRecords`, `changedFields` | Record update arithmetic over host-held values. |
| `float32Text` | The canonical text of a `float32` carried as a `number`: the shortest digits that round-trip as a `float32`, which is what a `text` node naming `float32` prints. |
| `colorToSrgb` | The `[red, green, blue, alpha]` channels, each in `[0, 1]`, that an sRGB screen shows for an `@nx/color` `Color` value: a color outside sRGB is gamut-mapped as NX graphics maps it, and every channel is rounded to `float32`. It matches the Rust runtime's `nx_value::color::srgb_channels`, so a host draws a color the same way under either runtime. Throws an `Error` with `code` `color-invalid-channel` for a value that is not a valid `Color`, including a channel that is not exactly a `float32` value. |
| `NX_IR_SCHEMA_VERSION`, `NX_IR_RUNTIME_ABI` | The schema and ABI this runtime accepts. |
| `NX_IR_REQUIRED_FEATURE_*` | The required features this runtime knows, including `ranges-v1` for iteration over a range and `keys-v1` for a loop's key, which this runtime validates and walks but does not evaluate, since a loop's key does not change its value. An image listing a feature this runtime does not know is refused by name. |
| `NX_PRELUDE_MODULE_IDENTITY`, `NX_DEFAULT_MAX_CALL_DEPTH`, `NX_DEFAULT_MAX_RANGE_LENGTH` | The prelude's reserved identity, and the defaults of the call-depth and range-length limits. |
| `nodeKinds`, `typeKinds`, `constantKinds`, `declarationKinds` | The kind numbers of the schema. |
| `NxIrRuntimeError` | Thrown for an artifact the runtime cannot run, with its diagnostics. |
| `NxIrLimit` | The type of a resource-limit diagnostic's `limit`: a `name` and, for a numeric limit, its `value`. |

The `session` entry, `@nx-lang/ir-runtime/session`, and its metered build,
`@nx-lang/ir-runtime/session/metered`, export:

| Export | What it does |
| --- | --- |
| `renderOnce` | Render a root once through the template engine, with arguments by name (*Rendering a root once*). The metered build's also fills `options.meter`. |
| `startSession` | Start a live session over a root (*A live session*). |
| `NxSession`, `NxSessionStart`, `NxSessionLimits` | The session, the options it starts from, and its limits by the names diagnostics use. |
| `NxSessionDispatched`, `NxSessionEffect`, `NxActionDispatch` | What a dispatch answers with, one of its effects, and one entry of `dispatchActions`. |
| `NxRealizeItemOptions`, `NxIrItemFailure` | The request of `realizeItem`, and one entry of `itemFailures`. |
| `NxSink`, `SinkFrame`, `SinkValue`, `StreamTypeEntry`, `StreamTemplateEntry` | The sink contract (*Sinks*): the sink, what it reads of a call, a value of an op, and a stream type and template as a sink is told of them. |
| `NxSessionOptions` | The options of a render: the runtime options and `maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`, `maxLiveItems` and `maxBatchCells`. |
| `NxMeteredSessionOptions`, `NxMeteredSession`, `NxMeterReport`, `NxMeterSite` | The metered build's options, with `meter`, its session, with `takeMeterReport`, and the types of the report and of each of its sites. |
| `NX_DEFAULT_MAX_FUEL`, `NX_DEFAULT_MAX_INSTANCE_DEPTH`, `NX_DEFAULT_MAX_COMPONENT_DEPTH`, `NX_DEFAULT_MAX_LIVE_NODES`, `NX_DEFAULT_MAX_LIVE_ITEMS`, `NX_DEFAULT_MAX_BATCH_CELLS` | The defaults of the render limits. |

The root entry's `$internals` and the session entries' `$session` are how the package's own
entries and tests reach one another. In the metered entry `$session` also holds what the tests
read of a session: `dump`, `clone`, `setLimits`, `identity` and `probe`, the counts of the session's own
mechanism and the faults a test plants; the guarded bundle holds none of them. They are internal
and test-only: not an API, and they change without notice. The declarations keep `$internals` and
`$session` (marked `@internal`) rather than strip
them with `stripInternal`, which would also strip the internal members of public types and the
`$internals` the session entries are built against.

The opened image (`NxIrImage`), the prepared types (`NxPreparedModule`, `NxPreparedProgram`,
`PreparedDeclaration`) and the instance (`NxComponentInstance`) are exported so a host can read the
program it runs and type what it holds; the instance's fields are the runtime's, not an API. The image's layout is
documented in `docs/nx-ir-format.md`; `nxlang ir explain`, or `explainNxIr` from either SDK,
renders one as text.

A host that needs a function's types or documentation, to describe it to a language model or an MCP
client say, does not read them from the prepared declarations: the image erases generic type
arguments, records no alias targets, carries a function's result type only when the source declares
one, and holds no doc comments. It derives JSON Schema with a compiler SDK when it compiles, through
`functionSchema` and `typeSchema` on a program artifact from `@nx-lang/sdk-wasm` or
`@nx-lang/sdk-node`, and stores the schemas with the image. A schema derived from the same artifact
as the image agrees with this runtime's boundary validation: arguments valid against it are
accepted, and what the function returns is valid against its result schema.

## Integers outside the safe range

A JavaScript number holds integers exactly only up to 2^53, and this runtime carries every number as
one. So it cannot hold a larger integer exactly, and a program that reaches a literal outside the
safe range fails there with `nx-ir-number`, naming the function and the literal. Only literals are
refused: arithmetic whose result passes 2^53 gives the nearest number a double holds, as JavaScript
does, and a number a host passes at a parameter typed `int` is taken as the number it is. The image
still prepares, and every path that does not reach the literal runs. The Rust runtime, which has
64-bit integers, runs the same program.

Canonical JSON spells such an integer as `{ "$type": "nx.int", "value": "<digits>" }`. A host that
passes that record at a parameter typed `object` passes a record like any other: it is returned
unchanged and what it holds is paid for like any record's fields. At a parameter typed `int` it is
refused, as any value that is not a number is.

## Function records

A member declared at a function type renders as `{ $type: "Function", module, name }`, and
`callFunction` calls the function it names with arguments keyed by that function's own parameter
names, each validated against the parameter's declared type:

```ts
import { callFunction, evaluateFunction, type NxFunctionRecord } from "@nx-lang/ir-runtime";

// type Tool = { fn: <function ... />: object* }
// let double(n:int): int = {n * 2}
// let root() = <Tool fn={double} />
const tool = evaluateFunction(program, "root") as { fn: NxFunctionRecord };
callFunction(program, tool.fn, { n: 4 }); // 8
```

A member typed `<function ... />: R` takes a function of any parameters. Supplied by a host, the
record must name a function declaration of the linked program; the runtime does not compare that
function's result with `R`, so a host that accepts records it did not read from the program checks
the value the function returns.

Read function records only from members declared at a function type. An element named `Function`
renders a record of the same shape, and at an `object`-typed member nothing tells the two apart or
resolves the record against the program.

A host that gives such functions to an AI model as tools can use
[`@nx-lang/agent`](../../packages/agent), which is unstable. It is built on `callFunction`, and
adds each tool's JSON Schemas, a budget and input limits for every call, and results that say why
a call failed.

## Versions

Install this package and `@nx-lang/sdk-wasm` at the same release version. The two are released
together from one tag, and the artifacts the SDK emits at that version satisfy this runtime's
format, schema and feature checks. The repository's tests run every SDK's emitted IR and the
conformance corpus through this runtime on every build.

## Performance

`bench/` holds a harness that times each call a host makes, on programs of the size hosts run. It
is not part of the published package; run it from a checkout.

```bash
pnpm --filter @nx-lang/ir-runtime bench          # every call, cold and warm, as a table and as JSON
pnpm --filter @nx-lang/ir-runtime bench:compare  # this tree against the revision it is based on
node bench/run.mjs --interleave                  # renderOnce over evaluateFunction, the two in one isolate
```

**What is timed.** Two programs of the conformance corpus, read from their committed images, so
nothing is compiled: `large-catalog`, a snippet against a library of 45 external components, and
`question-flow`, a component with state over a library of 31 question kinds, whose script answers
30 questions. A third workload makes calls that take input, against functions the corpus already
has. Two more are the template engine's: `components`, whose two roots are evaluated and rendered,
and `rows`, a page of 1,000 rows, each an authored component, that a session builds and flushes.

| Phase | The call |
| --- | --- |
| `load` | Importing the runtime module. Cold only. |
| `prepare` | `prepareNxIrModule` for every image of the program |
| `link` | `linkNxIrProgram` of the entry against the prepared modules |
| `evaluate` | `evaluateFunction` of a function that takes no arguments |
| `render` | `renderOnce` of the same function, from the `session` entry: its row beside `evaluate` is what the template engine costs over evaluation. It takes no operation budget, so it is timed once. |
| `initialize` | `initializeComponent` with props |
| `resume` | `initializeComponent` with `options.state`, a state stored after 15 answers: what a host that keeps only the state does |
| `evaluate with state` | `evaluateComponent` with props and that state |
| `dispatch` | `dispatchComponentActions` with one answer: the 30 answers in order, reported for one |
| `input` | `evaluateFunction` given 10,000 records: at `object` as plain data, with one member `undefined` in the last record, and inside 33 objects; and as records of a declared type, plain and with one member `undefined` |
| `tool call` | `callFunction` by name with arguments, and with a context record |
| `first build` | `startSession` of the `rows` page with 1,000 rows, disposed at once: on the byte path, reading `firstBatch`, and with a sink that keeps nothing. Beside them, `render` is `renderOnce` of the same page. |
| `flush` | On one session of that page: a dispatch that selects the next row and the flush that follows, on the byte path; and a flush with nothing marked |

Every phase that evaluates is timed twice: with no limits, and with `maxOperations`,
`maxInputSize` and `usage` set to values the call does not reach. The difference is what setting
limits costs, and the second is where the report's operations and input size come from. A count
is exact and the same on every machine; where the corpus records one, the harness's test checks
that the report gives it.

**What a number means.** *Warm* is a call after it has run until its time stopped falling: the
median and the 95th percentile of 200 samples, a call shorter than 0.1 ms being sampled in
batches. Each call is warmed and timed in an isolate of its own (a `worker_threads` worker), so
no call runs on what another taught the engine; a host's isolate runs a mix of calls, and its
times are not below these. An isolate now and then settles on slower code for a call than the
others do, so `bench` times each call in three and reports the one whose median is in the
middle. *Cold* is the first execution of a call in a fresh isolate after the
runtime module was loaded there, over 15 isolates: it includes the engine compiling the runtime's
code for that call. It approximates the first request an isolate serves and is not another
engine's cold start. `ns/op` is the warm time with no limits divided by the operations, which is
the number to compare across phases.

**`renderOnce` over `evaluateFunction`.** The table's `render` and `evaluate` rows are each timed
alone, and `evaluateFunction` alone in an isolate runs up to twice as fast as it does in an isolate
that has also run the session engine, which is every host that renders. `node bench/run.mjs
--interleave` (after a build) measures the ratio where both run: for each root with both rows it
warms the two in turn and samples them in turn in one isolate, in each of 5 isolates
(`--isolates`), and reports the median of the isolates' ratios with the least and the largest. Over
14 runs on a shared 4-core container, Node 22.23: `large-catalog` 0.76 to 0.84x, `question-flow` 1.52
to 1.67x, `components` `labels` 3.5 to 4.55x and `root` 3.97 to 5.37x (single isolates from 2.8x to
13.4x). A root of a few microseconds moves by more than a gate's margin on a shared machine:
`components` straddles its 4x gate, and `root` was above it in 11 of the 14 runs. The JSON goes to
`bench/out/render-ratio.json`.

**Comparing two revisions.** `bench:compare` answers whether a change made a call slower. It
reads the base revision's committed build (`dist/src`) and its corpus images from Git, the merge
base with `origin/main` unless `--base <ref>` names another, and in each of 7 rounds times every
call once for the base and once for the working tree, one straight after the other. It compares
three kinds of time:

| Time | What it is | Named beyond |
| --- | --- | --- |
| Warm | A call's warm median in a round, with no limits and with limits | 7% |
| Load | The time the runtime module takes to load in a fresh isolate, the median of a round's isolates | 7% |
| Cold | A call's first execution in a round's fresh isolate, one sample a round | 20% |

A step is named as slower, or faster, when the median of its seven ratios is beyond that fraction
and at least 6 of the 7 rounds are beyond half of it the same way. One round's ratio is noisy and
the median of seven is not: a build compared with itself forty times, on a desktop and on GitHub
runners, was named for none of 1,200 warm, 340 cold and 20 load steps, and the same ratios made
10% larger are named 84% of the time for a warm step and 15% larger 96%; a cold step has to be
30% slower to be named nine times in ten. So a slowdown of a few percent passes, which is what
the comparison with the last release, below, is for.

The command exits with 1 when a step is slower, and with 2 when it could not compare at all;
with `--report-only` a slower step is reported and does not fail it, which is how CI runs the
comparison with the last release.
Both operation counts are in the report, so a call that costs more operations shows without any
noise. A call is reported as not comparable when its program's sources differ between the two
revisions, when the base has no such program, when the base's runtime lacks a function the call
uses, or when the call fails on either side. Nothing measured on another machine is kept or
compared with, and there is no baseline file. `--base-runtime <dir>` and `--head-runtime <dir>`
compare two build directories directly.

CI runs the comparison in a job that reports in its summary and does not block a merge: on every
pull request against the revision the change is based on, and on every push to `main` against
the last release (`--base v<x.y.z>`), which is what names several small slowdowns that no one
pull request was named for. The release steps in `docs/deployment.md` say to read it before a
tag.

**What an origins report costs.** Measured with `bench:compare` on one Linux x64 machine (Node
22.22, 7 rounds of 40 samples). Without a report a call costs what it did before origins: against
the revision before them, the comparison named no step slower or faster, and run again named one,
`seatCount` with limits, a 2 µs call at 1.09x that the first run had at 0.98x. With a report, over
images with their debug sections, the warm medians with no limits were:

| Step | Without a report | With one | Ratio |
| --- | --- | --- | --- |
| `question-flow` initialize | 48.1 µs | 64.6 µs | 1.40x |
| `question-flow` dispatch, each of 30 | 148 µs | 178 µs | 1.20x |
| `question-flow` evaluate with state | 70.6 µs | 101 µs | 1.31x |
| `question-flow` evaluate `definition` | 331 µs | 457 µs | 1.25x |
| `large-catalog` evaluate `root` | 2.33 ms | 2.51 ms | 1.09x, not named |
| `held, plain`: 10,000 records a host passed, which have no origins, returned | 8.05 ms | 8.95 ms | 1.15x |

A report pays for remembering the node of every record a call builds and for writing an entry for
each record of the value: a fifth to two fifths more on the question flow's calls. That comparison
ran the build against itself, through a module that adds `origins: {}` to every call's options,
over a copy of the corpus whose stripped images were replaced by those with debug sections; its
`load` row, 1.09x, is that extra module and not the runtime.

**Running the steps in another engine.** `bench/core.mjs` builds the steps and is the only part
a host needs. It loads no module, reads no clock and uses nothing of Node, and it is handed the
runtime, so it runs the host's own bundled build:

```js
import * as runtime from "@nx-lang/ir-runtime";
import { buildSteps } from "./core.mjs";

// `corpus` holds each program of `PROGRAMS` by name, read however the host reads files:
// { manifest: <its program.json>, images: { <module identity>: <its .stripped.nxir as a Uint8Array> } }
const steps = buildSteps(runtime, corpus);
const step = steps.find((step) => step.phase === "dispatch" && step.variant === "unlimited");
step.ready(); // prepares, links and initializes, outside what is timed
for (let run = 0; run < 1000; run += 1) {
  step.run(); // the 30 dispatches; `step.divisor` is 30
}
```

How to time them is the host's to decide. In a deployed Cloudflare Worker `performance.now()` and
`Date.now()` do not advance while code runs, so a loop like this one is timed from outside: by
the caller of a request that runs it a known number of times, or from the CPU time the platform
reports for the request.

**The session engine on the js-framework-benchmark app.** `bench/steps.mjs` times the session
engine's steps on the keyed app of `packages/web/bench/jfb` with a sink that does nothing, so the
time is the engine's alone: create, replace, update every tenth row, append and clear 1,000 rows,
and create 10,000. It runs `app.nx` (`inline`, the row written as a `tr` in the `for` body) and
`app-rowview.nx` (`rowview`, the row as a stateless `RowView` component) and `bench/steps-rowprop.nx`
(`rowprop`, a `RowView` given the selection itself, so a selection updates every row's prop and two
rows' class), each in a warm tier and
in a cold one (`--no-opt --no-maglev`, near what a page's first clicks run), and reports the heap
a session holds with 1,000 rows, its live-tree census (`$session.census`: `root`, `realized`, `components`, `placements`, `instances`, `blocks`, `rows`, `slots`, `folded`, `held`, `valueEntries`, `propCells` and `aliases`, as a session script's `census` names them in `specs/value-stream/README.md`; `RowView`'s rows are `folded` levels, not `placements`) and the meter totals of a create. It compiles
the apps with `cargo run -p nx-cli`, so it needs a Rust toolchain, and `--repository` names another
checkout to measure that revision's compiler and runtime with the same steps:

```bash
node bench/steps.mjs                                    # this checkout, after `node build.mjs`
node bench/steps.mjs --repository /tmp/nx-main          # a worktree of another revision, built
node bench/steps.mjs --app noclass=bench/steps-noclass.nx --app inline=../../packages/web/bench/jfb/app.nx
```

`bench/steps-noclass.nx` is `app.nx` with a static row class, which prices the class hole, and
`bench/steps-rowchain.nx` is `rowprop` with the selection passed through two levels of each row. The
numbers of the lean live tree (`add-lean-live-tree`) were measured with it; they are for comparing
two builds on one machine, and the harness in `packages/web` measures what a page costs.

## Layout

| Path | What it holds |
| --- | --- |
| `src/index.ts` | The package's exports, and nothing else |
| `src/image.ts` | The image reader, `NxIrImage`, and preparation: every table's checks |
| `src/templates.ts` | The templates section's reader: its checks at preparation and at linking |
| `src/construct.ts` | What a node constructs, asked by the templates checks, as `nx_ir::construct` answers it |
| `src/link.ts` | Linking prepared modules into a program |
| `src/evaluate.ts` | The evaluator |
| `src/environment.ts` | Environment values |
| `src/host.ts` | Host values: reading what a host passes and writing what it is given |
| `src/lifecycle.ts` | Components, instances and dispatch |
| `src/limits.ts` | Limits, fuel and what a call used |
| `src/internals.ts` | What the session entries take from the root entry, exported from it as `$internals` |
| `src/session/` | The session, ported from `crates/nx-ir-runtime/src/session`: `index.ts` (`renderOnce`, `startSession`, the `session` entry) and `metered.ts` (the `session/metered` entry), `session.ts` (`startSession` and the session's calls: inputs, flush, reset, reload, undo, failure and dispose), `reload.ts` (the reload rule: the comparison of declarations, the value check, a new instance's kept state and the report), `engine.ts` (the run of one computation: scopes, the environment of a position, kept results, the schema and derivations a call may add to, fuel), `place.ts` (instantiation, placement, components, keys), `flush.ts` (the update: running what is marked, blocks, rows, list ops and frees), `lean.ts` (the lean live tree: constructions held directly at a block position, value entries for scalar holes, alias props of expanded placements, and the census), `dispatch.ts` (running a handler and what it produced), `items.ts` (realized items: realizing and releasing one, matching by key, and an item that fails alone), `live.ts` (the live tree, its forks and its write barrier), `kept.ts` (the derived results kept across calls, with their edges and revisions), `journal.ts` (the stream tables, the handler table and the marks, with the journal a failed call is undone by), `tables.ts` (node ids in runs), `commit.ts` (numbering and checking a call's ops, and writing them as a batch through `@nx-lang/value-stream`), `sink.ts` (the sink contract and the replay of a call's ops to one), `identity.ts` (the identity path and the reload path of a component instance), `bodies.ts` (the hole bodies: every computation the engine asks of the IR evaluator), `schema.ts` and `derive.ts` (the stream schema and stream-template derivation of `nx-value-stream`), `options.ts` (the session limits), `meter.ts` (fuel and the meter report) and `probe.ts` (what the metered build counts of the session's own mechanism, and the faults a test plants) |
| `build.mjs` | The build: `tsc`, then the root entry `dist/src/index.js` written as one file that imports nothing, then the two session bundles, `dist/src/session/index.js` and `dist/src/session/metered.js`, minified, which import the root entry and `@nx-lang/value-stream` |
| `test/templates.test.mjs` | Refuses every image of `specs/ir-templates/refused` and every pair under its `link` with the diagnostic the Rust reader gives |
| `test/session-encode.test.mjs` | Lifts the first batch of every session script of `specs/value-stream/runtime` back to symbolic ops over this runtime's schema and derivations, encodes it again and compares the bytes with the Rust session's |
| `test/session-meter.test.mjs` | The session limits' defaults and refusals, the fuel each event costs and the meter report's form |
| `test/session-static-reads.test.mjs` | Static slot reads: each corpus node's exactness against the rule, what an exact read answers over a frame, and every render-once entrypoint rendered the same with exact reads and without, and that exact reads and held fragments made with no run were taken only with them |
| `test/render-once.test.mjs` | Renders every record of `specs/value-stream/render-once` and the start of every session script of `specs/value-stream/runtime` with the metered entry, and compares the batch, the value, the fuel, the live nodes and the meter report with the Rust runtime's; and replays the limit probes of `specs/value-stream/runtime/probes`, comparing the start's outcome at every value where it changes. Its `expected` list, empty now, is where a difference that is meant is named with its reason |
| `test/session-scripts.test.mjs` | Runs every session script of `specs/value-stream/runtime` step by step and compares each batch, fuel and failure with the Rust session's, dumps the session around every failed step, and compares the identity paths and reload paths with Rust's |
| `test/session-stress.test.mjs` | The differential stress replay: every run the Rust stress test wrote as a script under `NX_SESSION_STRESS_DIR` (`NX_SESSION_STRESS_EMIT` on the Rust side, reloads included), run as the session scripts are, three times each; with no directory named it has nothing to replay and says so |
| `test/session-shortcuts.test.mjs` | The values the engine makes with no run held to the run: every session script, and a quarter of the stress runs when `NX_SESSION_STRESS_DIR` names them, run with the metered build's `shortcutCheck` on, which makes each held construction's fragment and each exact prop again by the run and fails on any field, read or forgotten kept result that differs; and that the scripts reach a held fragment of markup under `$env` entries with kept results standing, one that forgets them, and one of data |
| `test/session-api.test.mjs` | The session's API, its sink path, its rollback, its realized items and its undo: a recording sink against the byte path over every script (ops, ids, sequence, string table, fuel), the options and a disposed session, what a failed call takes back (tables, marks, schema), the write barrier's lint, and the Rust session's own tests this runtime ports |
| `test/session-journal.test.mjs` | The journaled stream tables and the node id allocator as units: the Rust `tables.rs`' own test, ported, and the allocator's |
| `test/session-bundles.test.mjs` | The guarded bundle holds no meter code and no dump writer or copy path of a session, both bundles import only the root entry and `@nx-lang/value-stream`, and both write the same batch and fuel for the corpus |
| `test/session.test.mjs` | `renderOnce` over programs it compiles through the CLI: the scenarios of the specification, the limits, the host form, and that every hole the meter reports was asked of the hole bodies |
| `test/session-audit.test.mjs` | The `nx-api` session tests no corpus program can hold, over programs it compiles through the CLI: roots the session renders and ordinary evaluation fails, the session against ordinary evaluation over every shape of markup, a repeated key's diagnostic for each kind of key, and what a key costs, and that ordinary evaluation compares markup formulas alike with and without an operation budget |
| `test/runtime.test.ts` | Preparation, linking and boundary tests over images written by the test |
| `test/corpus.test.mjs` | Evaluates every image of `specs/ir-conformance` against the Rust IR runtime's results, drives every lifecycle it names, and refuses every truncation and cell overwrite of them |
| `test/emitted-ir.test.mjs` | Compiles NX through the CLI and runs the emitted IR, comparing with the native evaluator |
| `test/cost-runner.mjs` | This runtime's side of the cost validation: run by the harness in `crates/nx-codegen/tests/cost_differential.rs` over generated cases, not by `pnpm test` |
| `bench/core.mjs` | The steps the performance harness times; runs in any JavaScript engine |
| `bench/run.mjs`, `bench/compare.mjs` | The Node drivers behind `bench` and `bench:compare`, with `measure.mjs`, `sample.mjs`, `worker.mjs`, `corpus.mjs`, `report.mjs` and `verdict.mjs`, the rule a step is named by |
| `bench/steps.mjs`, `bench/steps-*.nx` | The session engine's steps, heap and census on the js-framework-benchmark app, inline and with a `RowView` component |
| `bench/core.test.mjs` | Runs every step once against the committed build and checks the counts the corpus records, that the corpus's generated catalog is what its script writes, and the rule a step is named by |

`pnpm test` needs a Rust toolchain as well as Node: `session.test.mjs`, `session-audit.test.mjs`,
`emitted-ir.test.mjs`, `math.test.mjs` and `graphics.test.mjs` compile NX source by building and
running the compiler with `cargo run -p nx-cli` from the repository root, so the first run builds
`nx-cli`. The session tests pass `--locked`, so they fail rather than rewrite `Cargo.lock`.

`declarationAtOrigin(program, origin)` resolves a reported construction span to its nominal
declaration in the linked program, when debug metadata is present. It follows the constructor's
module slot, so aliases and same-name declarations remain distinct. Untyped elements and sites
that do not directly construct a nominal type return `undefined`; call-site ancestry is not used
for type identity. Hosts can use this metadata to select type-specific renderers.
