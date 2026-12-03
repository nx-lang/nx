## Why

The runtime plan ("NX template runtime and change stream") gives every host one contract: a binary
change stream that describes changes to an NX value, plus actions sent back. Today each host gets
whole values (`NxValue`, a `BTreeMap<String, NxValue>` per record) and diffs them itself, or reads
`take_changes`, which names changed component nodes but not what changed in them. In the
binary-runtime spike, a value-shaped stream of u32 cells was within about 10% of plain JS on the DOM.
Its interned strings were decoded once per batch.

This change is phase 2. It defines the stream and its encoding, and builds a reference producer and
decoder in Rust plus a JavaScript decoder and DOM applier. It lands before the reactive runtime
(phase 3), so the runtime has a fixed, tested target. It runs in parallel with `add-template-ir`,
whose field indices and templates the stream uses.

## What Changes

- **A versioned binary stream of batches** in little-endian u32 cells, specified to the cell:
  - a seven-cell header with a reset flag, a direction and an epoch;
  - sections in a fixed order: strings, types, templates, ops, frees;
  - one list encoding, `none` reserved, and deterministic, transport-safe ids with stated lifetimes.
- **A schema sent before use and extendable.** Types carry their kind (record, union, union case,
  external or authored component, or element), module and name, and an element namespace. Fields
  carry their value kind, occurrence, a content flag and a handler's action type. Element types are
  one per namespace and tag, merging every module's shapes in link order.
- **Packed cells:** an op word holds the op code and the op's field (or other first operand), and a
  value's tag cell holds the tag and a small operand (a string or node id, a count, a bool, a signed
  28-bit int), with an escape to the next cell when the operand does not fit.
- **Values as tagged cells:**
  - `absent` and empty;
  - bool, small int, i64, f64 (canonical NaN) and string;
  - constant case, node and list;
  - inline record and open record;
  - handler (token, side, action type) and function.

  Whether a record is a node or inline follows from its type.
- **Ops:** `ROOT`, `CREATE`, `INSTANCE`, `SET`, `SET_NAMED`, `LIST_SPLICE`, `LIST_SET`, `LIST_MOVE`
  and `FREE`. Ownership is single, and a batch may not leak a node.
- **Templates** with addressable nodes only, and a fixed rule for deriving stream templates from IR
  templates: authored components become holes, spreads become per-field holes, defaults become
  holes.
- **Strings** batched into one UTF-8 blob with UTF-16 offsets, decoded once per batch with
  `ignoreBOM` and `fatal`.
- **Dispatch batches** going back, with batch-local strings. Handler tokens are never reused, an
  equal handler keeps its token, and a stale dispatch is ignored and reported.
- **Two-level validation:** every host checks structure, and the mirror also checks semantics.
- **Events.** NX intrinsic elements have no handlers, so DOM events reach NX through external
  components rendered by host factories.
- **Reference implementation** (`crates/nx-change-stream`): an encoder, a decoder, a host mirror, and
  a positional reference producer that takes the program's schema. Phase 3's runtime replaces the
  producer, not the format.
- **JavaScript:** `@nx-lang/change-stream`, a decoder, a mirror and a dispatch encoder for any
  JavaScript host; and `@nx-lang/web`, a DOM applier with a setter table, one DOM node per content
  item, and template cloning.
- **Goldens** in `specs/change-stream/`, of three kinds: producer streams, hand-built streams and
  dispatch batches. Expected values are tagged JSON, which both mirrors must read back exactly.

## Capabilities

### New Capabilities

- `change-stream`: the batch format, schema, values, ops, strings, actions, determinism, versioning
  and the reference producer and mirror.
- `dom-applier`: the JavaScript decoder, mirror, dispatch encoder and DOM applier.

### Modified Capabilities

None. `InstanceTree` and `take_changes` are replaced in phase 3, not here.

## Impact

- **New crate** `crates/nx-change-stream`, which depends on `nx-value` and `nx-ir` (declarations and
  templates, for the schema and the stream-template rule).
- **New package** `packages/change-stream` (`@nx-lang/change-stream`), with no dependencies and no
  DOM.
- **New package** `packages/web` (`@nx-lang/web`), the DOM applier, which depends on
  `@nx-lang/change-stream`.
- **Corpus:** `specs/change-stream/`, holding golden batches with their source values.
- **Docs:** `docs/nx-change-stream.md`, the format reference, with a worked example from the spike's
  rows page.
- **No change** to the IR, either runtime, the SDKs or any host. Hosts adopt the stream in phase 5.
