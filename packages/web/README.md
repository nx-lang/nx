# @nx-lang/web

Runs the NX change stream in a browser. `DomApplier` applies the batches an NX producer sends to a
container element, with templates, the HTML, SVG and MathML namespaces, and external components
that send events back as dispatch batches. It builds on
[`@nx-lang/change-stream`](../change-stream/README.md), which decodes batches and writes dispatches,
and re-exports what its own API hands a host, so a browser host depends on this package alone.

| Export | What it does |
| --- | --- |
| `DomApplier` | Applies batches to a container element, with templates and external components. |
| `ExternalFactory`, `ExternalView`, `ExternalContext` | The types of an external component's factory, the view it returns, and its context. |
| `HostField`, `Handler`, `DispatchArg` | A field as a factory sees it, a handler field's value, and an argument to `dispatch`. |
| `DomApplierOptions`, `DomApplierStats` | The applier's options, and the counters it keeps. |
| `StreamError`, `DispatchValue` | Re-exported from `@nx-lang/change-stream`: the error `apply` throws for a refused batch, and a value `dispatch` takes as is. |

The wire format is specified in `openspec/changes/add-change-stream/specs/change-stream/spec.md`,
the applier in `openspec/changes/add-change-stream/specs/dom-applier/spec.md`, and both are
explained in [`docs/nx-change-stream.md`](../../docs/nx-change-stream.md).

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
pnpm --filter @nx-lang/web test    # DOM tests and every golden stream, under jsdom
pnpm --filter @nx-lang/web bench   # the rows benchmark, in headless Chrome and jsdom
```

The tests apply every golden stream in `specs/change-stream/` to a `DomApplier` and check that it
refuses the template-node golden in `refused/`. Build `@nx-lang/change-stream` first;
`pnpm -r build` builds both in order.
