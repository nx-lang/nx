# @nx-lang/web

Runs the NX value stream in a browser. `DomApplier` applies the batches an NX producer sends to a
container element, with templates, the HTML, SVG and MathML namespaces, and external components
that send events back as dispatch batches. It builds on
[`@nx-lang/value-stream`](../value-stream/README.md), which decodes batches and writes dispatches,
and re-exports what its own API hands a host, so a browser host depends on this package alone.

| Export | What it does |
| --- | --- |
| `DomApplier` | Applies batches to a container element, with templates and external components. |
| `ListenArgs` | What `listen` calls with an event to build the action's fields. |
| `ExternalFactory`, `ExternalView`, `ExternalContext` | The types of an external component's factory, the view it returns, and its context. |
| `HostField`, `Handler`, `DispatchArg` | A field as a factory sees it, a handler field's value, and an argument to `dispatch`. |
| `DomApplierOptions`, `DomApplierStats` | The applier's options, and the counters it keeps. |
| `StreamError`, `DispatchValue` | Re-exported from `@nx-lang/value-stream`: the error `apply` throws for a refused batch, and a value `dispatch` takes as is. |

The `session` entry, `@nx-lang/web/session`, renders a TypeScript session of
[`@nx-lang/ir-runtime`](../../runtime/typescript/README.md) into the DOM with no batch in between:

| Export | What it does |
| --- | --- |
| `mountSession` | Starts a session on a `DomSink` in a container and sends its factories' events to it. |
| `DomSink` | The session's sink that renders its ops straight into a container. |
| `MountOptions`, `DomSinkOptions`, `DomSinkStats` | Their options, and the counters the sink keeps. |

It is the only entry that imports `@nx-lang/ir-runtime`, a peer dependency marked optional: a page
that imports only the root entry bundles no module of the runtime.

The wire format is specified in `openspec/changes/add-value-stream/specs/value-stream/spec.md`,
the applier in `openspec/changes/add-value-stream/specs/dom-applier/spec.md`, and both are
explained in [`docs/nx-value-stream.md`](../../docs/nx-value-stream.md).

## Applying batches to the DOM

```ts
import { DomApplier } from "@nx-lang/web";

const applier = new DomApplier(document.getElementById("app")!, {
  send: (bytes) => socket.send(bytes)
});

socket.binaryType = "arraybuffer";
socket.onmessage = (event) => applier.apply(new Uint8Array(event.data));
```

The first batch of a session has sequence `0`: a plain batch in epoch `0`, as the reference
producer writes it, or a reset batch, which a fresh applier takes in any epoch. Each later batch
must carry the session's epoch and the next sequence number. The applier checks every batch's structure, but it does not dry-run
batches the way `HostMirror` does: when an op fails while applying, the session is broken
(`applier.brokenReason` says why) and only the next reset batch mends it.

How values become DOM:

- An element type becomes `document.createElementNS` in its namespace (HTML, SVG or MathML).
- Field names are attribute names. A bool sets the attribute when `true` and removes it when
  `false`; ints, floats and cases are written as text; `absent`, `empty` and any other value (a
  list, a record, a node) remove the attribute.
- `value`, `checked` and `selected` are properties on `input`, `select`, `textarea` and `option`. A
  `select`'s `value` is set at the end of the batch, after its options exist.
- The content field's items are children, one DOM node per item: elements as themselves, strings
  and numbers as text nodes, anything else as a comment.
- A root list becomes the container's children.
- A template's structure is built once and cloned for each `INSTANCE`.

## External components and events

NX's intrinsic elements have no event handlers. Events reach NX through external components, which
the host renders. Given

```nx
action Tapped = { }
external component <Button label:string emits { Tapped } />
```

a page that renders `<Button label="Add" onTapped=<State.Update count={count + 1} /> />` sends a
`Button` node whose `onTapped` field holds a handler. Register a factory for `Button`:

```ts
const applier = new DomApplier(container, {
  send: (bytes) => socket.send(bytes),
  components: {
    Button: (context) => {
      const button = document.createElement("button");
      button.textContent = String(context.fields.label);
      context.listen(button, "click", "onTapped");
      return {
        node: button,
        update: (fields) => {
          button.textContent = String(fields.label);
        },
        dispose: () => {}
      };
    }
  }
});
```

- `context.fields` is always current. Strings, bools and cases arrive as JavaScript strings and
  booleans, ints as `bigint`, floats as numbers, nodes as their DOM nodes, lists as arrays, and a
  handler as `{ token, action }`.
- `context.dispatch(field, args)` encodes a `DISPATCH` with the handler's current token and an
  action value of the field's action type. `args` gives the action's fields by name: a string,
  boolean, `bigint` (int), number (float), array, or a `DispatchValue`. It returns `false`, sending
  nothing, when the field holds no handler.
- `context.listen(element, type, field, args?)` makes an event of `type` on `element` dispatch the
  handler in `field`, as `dispatch(field, args(event))` would; `args` may return `null` to send
  nothing for that event, and without `args` the action has no fields. See *Delegated events*.
- `update` is called once at the end of each batch that changed the node's fields, and `dispose`
  when the node is freed or the session resets. A factory may return a bare `Node` instead.
  `update` may dispatch: under `mountSession` the dispatch is flushed after the running flush or
  reset returns, never inside it. A `dispose` that throws during a reset does not stop it: the other
  views are disposed, the reset builds the new page, and then the first error goes to the
  options' `onError` (`reportError` or `console.error` by default). An `onError` that throws there
  does not fail the reset; its error goes to the default report.
- Once its node is freed or the session resets, a context's `dispatch` returns `false` and sends
  nothing, its listened elements send nothing, and its `listen` adds nothing, so a queued click or
  a timer from an old view never reaches the new session. A view freed while the views' `update`s
  run (by an `update` that unmounts, or a batch applied from one) gets no `update` after its
  `dispose`.
- A type with no factory renders as a comment naming the type.

For example, a text input that reports its value:

```ts
TextInput: (context) => {
  const input = document.createElement("input");
  context.listen(input, "input", "onChanged", () => ({ value: input.value }));
  return input;
}
```

### Delegated events

`listen` adds no listener to the element. The container gets one listener per event type, in the
capture phase, the first time a factory listens for that type, and records each listening element
and type in a `WeakMap`:

- An event that bubbles (`event.bubbles`) dispatches for the nearest listening element from its
  target up to the container, so one `listen` on a table takes the clicks of every row in it:

  ```ts
  DataTable: (context) => {
    const table = document.createElement("table");
    table.append(...[context.fields.body].flat());
    context.listen(table, "click", "onRowClicked", (event) => {
      const link = (event.target as Element).closest("a");
      return link === null ? null : { id: BigInt(link.closest("tr")!.firstChild!.textContent!) };
    });
    return table;
  }
  ```

- An event that does not bubble (`focus`, `blur`, `mouseenter`) reaches the container in the capture
  phase too, and dispatches only when its target itself listens, as a listener on the element
  would: a wrapper listening for `focus` is not told when a descendant gains focus.
- The container's listener runs in the capture phase, before any listener on the element, so a
  factory's own `stopPropagation` does not stop a delegated dispatch; a factory that needs to
  filter events returns `null` from `args`.
- For an event the user causes (a real click, a key), the platform runs its microtask checkpoint
  as soon as the container's capture listener returns, so under `mountSession`'s default flushing
  the delegated dispatch is flushed, and the DOM updated, before the element's own listeners see
  the event. A factory's own listener on the same element that also calls `context.dispatch`
  therefore takes a second flush. An event dispatched from script (`element.click()`) runs every
  listener before the microtask, so there the two share one flush.
- Only events that reach the container are delegated. A listened element that is not inside the
  container when its event fires, such as a dialog or menu a factory appends to `document.body`,
  sends nothing; give it its own `addEventListener` with `context.dispatch`. The walk follows the
  event's composed path, so an element inside an open shadow root in the container is found; one
  inside a closed shadow root is not (the event is seen at its host), and an event that is not
  composed (`change`, `select`, most custom events) does not leave its shadow tree.
- `DomApplier` and `DomSink` delegate the same way, so one set of factories runs under both. A
  factory's own `addEventListener` with `context.dispatch` keeps working.

## Rendering a session in place: `mountSession` and `DomSink`

```ts
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { mountSession } from "@nx-lang/web/session";

const program = prepareNxIrProgram(bytes);
const { session, unmount } = mountSession(program, { root: "Main" }, document.getElementById("app")!, {
  components: { Button, TextInput },
  onDispatched: ({ effects }) => effects.forEach(handleEffect),
  onError: (error) => showError(error)
});
// ... later, on a route change or a hot reload:
unmount();
```

`mountSession(program, start, container, options?)` starts a session with the guarded
`startSession` of `@nx-lang/ir-runtime/session` on a `DomSink` in `container` and returns an
`NxMount`: the `session`, and `unmount()`, which takes the mount down. `unmount` disposes the
session, cancels a queued flush, disposes every factory view, empties the container and removes
its delegated listeners; a dispatch after it sends nothing and reports nothing, and a second call
does nothing. The mount is also disposable (`using mount = mountSession(...)`). Take a mount down
with `unmount`, not `session.dispose()`, which leaves the views and the container as they are. A
start that throws (a factory that throws in the first build) disposes the views it made and
empties the container before the error reaches the caller.
A factory's dispatch, from `context.dispatch` or a listened element, goes to the session's
`dispatchActions`, with the action built from the factory's arguments by the action type's field
names and no dispatch batch encoded; an int argument is passed as a number.

- `flush: "microtask"` (the default) queues one microtask at the first dispatch after a flush, so
  every dispatch made before it runs, the two of one event listener among them, shares one flush.
  `flush: "sync"` flushes after each dispatch. Under either, a dispatch made while the session
  writes to the sink (from a factory, during a flush or reset the mount or the host runs) is
  flushed once after that call returns, never inside it: after the mount's own flush at once, and
  after a call the host made on `session` in a microtask.
- `onDispatched` receives what each dispatch gave: the effects no handler took, and the stale
  tokens.
- `onError` receives what a dispatch or a flush threw; neither throws into the event listener.
  Without it the error goes to `reportError` where the platform defines it, and to
  `console.error` where it does not (Node 22). A failed flush leaves the container as the last
  flush left it. A flush whose sink threw (a factory that throws, say) breaks the session; every
  later flush fails until the host calls `session.reset()` or `session.reload(program)`, which
  build the container again.
- `startSession` runs another entry's `startSession`, such as the metered one, for tests.

### Hot reload of a mounted session

An editor that rebuilds the program on each edit reloads the mount's session; nothing else of the
mount changes:

```ts
const { report } = session.reload(prepareNxIrProgram(editedBytes));
report.changed.forEach((entry) => console.log(`started over: ${entry.path}`));
```

A reload is a reset frame to the sink: `DomSink` disposes every factory view and builds the
container again from the new program, with each component's state kept where its state declaration
is unchanged. So the DOM is new, and focus, selection and scroll inside the container start over. A
dispatch a factory makes while the reload writes is flushed after it returns, as for a reset. A
reload that fails changes nothing, the container included. A reload also mends a session whose sink
threw.

State is matched by place: the same component under the same parent instance, by its position among
the instances of that component there, unless it stands in a keyed row. Key the rows of repeated
stateful components (`for item in items key item.id`), such as the questions of a survey, so that
each one's state follows it when one is inserted above it or the rows move.

`DomSink` renders what `DomApplier` renders from the same session's batches, with the same setter
table, namespaces, factories and placeholders; the package's tests compare the two, node by node,
after every step of the runtime's session scripts. It differs in how:

- A template's static DOM is built once. An instance clones it and reaches the nodes it needs by a
  walk of `firstChild` and `nextSibling` steps worked out once; a hole that is its element's only
  content has a text node in the template, whose `data` the instance sets.
- Only the template nodes an op can name get a record when an instance is made, kept in a dense
  array by node id; the others, and every node's fields, are made when something needs them.
- A `LIST_SET` or `SET` that replaces a string with a string sets the text node's `data`.
- A reset disposes every factory view and builds the container's content again.

A `DomSink` takes no realized items (`realizeItem` is refused on its session). `domOf(id)` gives a
node's DOM node, `stats` counts the templates built and cloned and the texts set in place,
`listenedTypes` lists the container's delegated event types, and `writing` says whether a session
call is writing to the sink (from its `begin` until its `end` returns).

## Development

```sh
pnpm --filter @nx-lang/web test       # DOM tests and every golden stream, under jsdom
pnpm --filter @nx-lang/web bench      # the rows benchmark, in headless Chrome and jsdom
pnpm --filter @nx-lang/web bench:jfb  # js-framework-benchmark's keyed rows, against React 19 and Solid
```

The tests apply every golden stream in `specs/value-stream/` to a `DomApplier` and check that it
refuses the template-node golden in `refused/`; run every session script of
`specs/value-stream/runtime/` with no realized item or undo step, reloads included, on a `DomSink` and on the
byte path with a `DomApplier`, comparing the two containers node by node after every step (and
the same for a few programs compiled with the SDK: SVG, form properties, sole-content holes, two
list holes in one parent); test `listen`,
`mountSession` and the sink's template clones and text in place; check that a bundle of the root
entry holds no module of `@nx-lang/ir-runtime`; run the benchmark's NX app on its three paths under
jsdom; check that the benchmark harness refuses an app that is not keyed; and check in Chromium the
order of a delegated dispatch's flush and the element's own listeners for a real and a scripted
click. Build the workspace first; `pnpm -r build` builds every package in order. The app's test
reads the SDK's build from `bindings/wasm/dist`, which this package cannot declare (the SDK depends
on it): without that build its tests are skipped with a message, and under CI (`CI` set) they fail.
The harness and order tests need Chromium (`CHROME`, or playwright-core's own) and are skipped
without it. In CI the `browser-tests` job of `build.yml` installs Chromium and runs them on every
pull request, and a failure there fails the workflow.

### The js-framework-benchmark harness

`bench/jfb/` holds the keyed rows of
[js-framework-benchmark](https://github.com/krausest/js-framework-benchmark) (create 1,000
rows, replace them, update every 10th, select, swap, remove, create 10,000, append 1,000 and clear)
for three apps:

- React 19 and Solid: the benchmark's `react-hooks` and `solid` apps, vendored in
  `bench/jfb/vendor/` as the upstream toolchain built them at a pinned commit, with their
  licenses and the versions in `vendor.json`. `node bench/jfb/vendor.mjs [commit]` rebuilds them
  (it needs git, npm and the network).
- NX: `bench/jfb/app.nx`. The `tbody` and every row's `tr`, `td`, `a` and `span` are intrinsic
  elements, so NX builds, keys and updates every row and its own list operations insert, move and
  remove the `tr`s. Two external components carry the events, since intrinsic elements take no
  handlers: `DataTable` makes the `table` around the `tbody` and takes every row's clicks with one
  `listen`, and `Command` makes each top-bar button. `DataTable`'s `args` reads the row's id from
  the row's first cell and tells select from remove by the link's class, in the app's code, where
  React's and Solid's apps bind each row's id through the framework: js-framework-benchmark marks
  that as manual event delegation, and the harness's report says so under its table. It stays
  until NX elements can carry a handler or a `data-id`. As in the other apps, the host builds the row
  data with the benchmark's label generator and passes it in the create and append actions.

The NX app runs in three columns, each holding one session for the whole page and flushing after
each dispatch: on `@nx-lang/sdk-wasm`'s session with `DomApplier`; on the TypeScript runtime's
session through the byte path with `DomApplier`; and on `DomSink` under `mountSession`, the column
the gate is judged on. A probe page, which no column times, measures the engine's first build
alone, a create's script by part (with part H's `DomSink` prototype, `bench/jfb/nx/dom-sink-spike.js`,
beside `DomSink`), and checks that both sinks build what `DomApplier` builds.

`bench/jfb/app-rowview.nx` is `app.nx` with the row written as a stateless `RowView` component,
`<RowView row={row} selected={row.id == selected} />`, as most apps write rows. Its `DomSink`
column, `nx-sink-rowview`, runs only when `--apps` names it, like the vanilla JS and Effect UI
columns. The engine's own steps on both apps, with no DOM, are `bench/steps.mjs` of
`@nx-lang/ir-runtime`.

`scripts/bench-jfb.mjs` builds the NX pages (`app.nx` compiled with the SDK, bundled with esbuild in
production mode), runs the benchmark's keyed checks on every app and reports none that fails them,
then times each row in headless Chromium as the benchmark does: a fresh page per iteration, its
warm-ups and CPU slowdown, and the time from the click's event to the end of the following paint,
read from a Chrome trace. One full run takes 15 iterations of each row (5 of create 10,000); `--runs
<n>` makes several and reports the median of their medians, and `--gate` makes the five of the gate
run. The JSON also gives each row's script time and, under `parts`, the trace's style, layout,
pre-paint, paint and collection time and `idle`, the time between the click and its commit in which
the main thread ran no task: on a machine where the click's work ends before the next frame tick the
frame waits there, and the row's time then follows the tick rather than the script. `--traces <dir>`
keeps every measured iteration's trace. It also reports memory after creating 1,000 rows: the JS
heap after a forced collection (`JSHeapUsedSize`), which leaves out DOM and WebAssembly memory, and
beside it js-framework-benchmark's own measure at the pinned commit,
`performance.measureUserAgentSpecificMemory()` (the server sends the cross-origin isolation headers
it needs); the bundle sizes, which DOM the factories built, and the TypeScript engine's first build
alone. A failed iteration is retried up to three times and then dropped; every failed attempt is
listed in the JSON and the report, which are written whatever happens. It writes the table to the
console and the JSON to `bench/jfb/results/<date>.json` (`<date>-2.json` and on when that exists),
with whether the working tree differed from the commit; `CHROME` names the browser, and the options
are listed at the top of the script. CI's `dom-performance` job (`performance-reports.yml`, each
night and on demand) makes one full run and writes the table to its summary; a shared runner is too
noisy to hold a threshold, so it never fails the workflow.
