# @nx-lang/web

Runs the NX value stream in a browser. `DomApplier` applies the batches an NX producer sends to a
container element, with templates, the HTML, SVG and MathML namespaces, and external components
that send events back as dispatch batches. It builds on
[`@nx-lang/value-stream`](../value-stream/README.md), which decodes batches and writes dispatches,
and re-exports what its own API hands a host, so a browser host depends on this package alone.

| Export | What it does |
| --- | --- |
| `DomApplier` | Applies batches to a container element, with templates and external components. |
| `ExternalFactory`, `ExternalView`, `ExternalContext` | The types of an external component's factory, the view it returns, and its context. |
| `HostField`, `Handler`, `DispatchArg` | A field as a factory sees it, a handler field's value, and an argument to `dispatch`. |
| `DomApplierOptions`, `DomApplierStats` | The applier's options, and the counters it keeps. |
| `StreamError`, `DispatchValue` | Re-exported from `@nx-lang/value-stream`: the error `apply` throws for a refused batch, and a value `dispatch` takes as is. |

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
      button.addEventListener("click", () => context.dispatch("onTapped"));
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
- `update` is called once at the end of each batch that changed the node's fields, and `dispose`
  when the node is freed or the session resets. A factory may return a bare `Node` instead.
- Once its node is freed or the session resets, a context's `dispatch` returns `false` and sends
  nothing, so a queued click or a timer from an old view never reaches the new session.
- A type with no factory renders as a comment naming the type.

For example, a text input that reports its value:

```ts
TextInput: (context) => {
  const input = document.createElement("input");
  input.addEventListener("input", () => context.dispatch("onChanged", { value: input.value }));
  return input;
}
```

## Development

```sh
pnpm --filter @nx-lang/web test       # DOM tests and every golden stream, under jsdom
pnpm --filter @nx-lang/web bench      # the rows benchmark, in headless Chrome and jsdom
pnpm --filter @nx-lang/web bench:jfb  # js-framework-benchmark's keyed rows, against React 19 and Solid
```

The tests apply every golden stream in `specs/value-stream/` to a `DomApplier` and check that it
refuses the template-node golden in `refused/`, run the benchmark's NX app on `@nx-lang/sdk-wasm`
under jsdom, and check that the benchmark harness refuses an app that is not keyed. Build the
workspace first; `pnpm -r build` builds every package in order. The app's test reads the SDK's
build from `bindings/wasm/dist`, which this package cannot declare (the SDK depends on it): without
that build its two tests are skipped with a message, and under CI (`CI` set) they fail. The
harness test needs Chromium (`CHROME`, or playwright-core's own) and is skipped without it. In
CI it runs only in the report-only `dom-performance` job, so a failure there shows on that job but
does not fail the workflow; run it locally when changing the harness.

### The js-framework-benchmark harness

`bench/jfb/` holds the keyed rows of
[js-framework-benchmark](https://github.com/krausest/js-framework-benchmark) (create 1,000
rows, replace them, update every 10th, select, swap, remove, create 10,000, append 1,000 and clear)
for three apps:

- React 19 and Solid: the benchmark's `react-hooks` and `solid` apps, vendored in
  `bench/jfb/vendor/` as the upstream toolchain built them at a pinned commit, with their
  licenses and the versions in `vendor.json`. `node bench/jfb/vendor.mjs [commit]` rebuilds them
  (it needs git, npm and the network).
- NX: `bench/jfb/app.nx`. Every row's `tr`, `td`, `a` and `span` is an intrinsic element, so NX
  builds, keys and updates every row; two external components carry the events, since intrinsic
  elements take no handlers: `Rows` makes the `tbody`, keeps the rows in content order and takes
  their clicks, and `Command` makes each top-bar button. The rows are `Rows`' content, so the
  tbody's children are placed by the benchmark's own `reconcile` in `bench/jfb/nx/factories.js`
  (with a clear and a one-fragment create as fast paths), not by `DomApplier`'s list operations;
  the report says so. As in the other apps, the host builds the
  row data with the benchmark's label generator and passes it in the create and append actions.

The NX app runs in three columns: on `@nx-lang/sdk-wasm`'s session with `DomApplier`; on the
TypeScript runtime's first build through the byte path with `DomApplier`; and on that first build
replayed to `DomSink`'s prototype (`bench/jfb/nx/dom-sink-spike.js`) with no batch. The last two
dispatch to no session yet, so they render the page again on each create and are timed on the create
rows only; the session of the build on the page is kept until the next build replaces it, as the
other columns keep their state, so the benchmark's forced collection before a timed click finds the
engine in use and the memory row counts a live session.

`scripts/bench-jfb.mjs` builds the NX pages (`app.nx` compiled with the SDK, bundled with esbuild in
production mode), runs the benchmark's keyed checks on every app and reports none that fails them,
then times each row in headless Chromium as the benchmark does: a fresh page per iteration, its
warm-ups and CPU slowdown, and the time from the click's event to the end of the following paint,
read from a Chrome trace. One full run takes 15 iterations of each row (5 of create 10,000);
`--runs <n>` makes several and reports the median of their medians, and `--gate` makes the five of
the gate run. It also reports memory after creating 1,000 rows: the JS heap after a forced
collection (`JSHeapUsedSize`), which leaves out DOM and WebAssembly memory, and beside it
js-framework-benchmark's own measure at the pinned commit, `performance.measureUserAgentSpecificMemory()`
(the server sends the cross-origin isolation headers it needs); the bundle sizes, which DOM the
factories built, and the TypeScript engine's first build alone. A failed iteration is retried up
to three times and then dropped; every failed attempt is listed in the JSON and the report, which
are written whatever happens. It writes the table to the console and the JSON to
`bench/jfb/results/<date>.json` (`<date>-2.json` and on when that exists), with whether the working
tree differed from the commit; `CHROME` names the browser, and the options are listed at the top
of the script. CI's `dom-performance` job makes one full run and writes the table to its summary;
a shared runner is too noisy to hold a threshold, so it never fails the workflow.
