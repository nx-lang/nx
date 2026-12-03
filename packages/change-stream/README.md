# @nx-lang/change-stream

The NX change stream for JavaScript hosts. An NX producer describes a UI as a stream of binary
batches; this package reads them, checks them, and writes the dispatch batches that send events
back. It has no runtime dependencies and needs no DOM, so it runs in any JavaScript host.
[`@nx-lang/web`](../web/README.md) applies the batches to the DOM.

| Export | What it does |
| --- | --- |
| `decodeBatch(bytes)` | Decodes one producer batch and validates its structure. |
| `HostMirror` | Keeps the session's value, validates every batch semantically, and reads the value back. |
| `encodeDispatch(input)` | Writes a dispatch batch, byte-identical to the Rust encoder's. |
| `encodeBatch(batch)` | Writes a producer batch from its decoded form, for tests and tools. |
| `setOwn(target, name, value)` | Sets an own property, even one named `__proto__`, as `JSON.parse` does. |

The wire format is specified in `openspec/changes/add-change-stream/specs/change-stream/spec.md`
and explained in [`docs/nx-change-stream.md`](../../docs/nx-change-stream.md).

## Validating a stream

`HostMirror` is the reference host. It applies each batch to a copy of its state and keeps the copy
only when every op and the end-of-batch rule pass, so a refused batch leaves it unchanged.
`readTagged()` returns the value in the tagged JSON form the golden streams record, with ints as
decimal strings and floats as their bits.

```ts
import { HostMirror } from "@nx-lang/change-stream";

const mirror = new HostMirror();
mirror.apply(batch);
console.log(mirror.readTagged());
```

## Development

```sh
pnpm --filter @nx-lang/change-stream test    # goldens, mirror and encoder tests
```

The tests apply every golden stream in `specs/change-stream/` to `HostMirror`, re-encode every
batch, encode every dispatch golden, and check that `decodeBatch` and `HostMirror` refuse every
batch in `refused/`. The package builds against the ES2022 library only, without the DOM types.
