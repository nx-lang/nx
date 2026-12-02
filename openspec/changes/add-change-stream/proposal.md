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

- **A versioned binary stream of batches** in little-endian u32 cells, transport-safe: every
  reference is an id that means the same thing on both ends of a socket, with no pointers or memory
  offsets. A batch holds new schema types, new templates, new strings, freed strings, and ops.
- **A schema sent incrementally.** A host type is a record, union, external component or element
  tag, with its fields in order (name and value kind) and union case names. Field indices follow
  `ir-templates`. Element shapes for one tag from several modules merge into one host type.
- **Values as tagged cells:** empty, bool, int (i64), float (f64), string (interned id), constant
  case (type, case index), node (id), list, inline record (type, then field and value pairs), and
  handler (token, side).
- **Value-shaped ops**, addressed by `(node, field)`:
  - `ROOT` sets the displayed root.
  - `CREATE` makes a node of a type with its fields. `INSTANCE` makes a template's nodes from
    consecutive ids, given the hole values.
  - `SET` sets a field, and `SET_NAMED` sets a name-keyed field for `object`-typed and open
    records.
  - `LIST_INSERT`, `LIST_REMOVE` and `LIST_MOVE` change a list field. A keyed reorder is a move.
  - `FREE` releases a node and the nodes it owns.
- **Strings.** Each batch carries its new strings as one UTF-8 blob plus UTF-16 end offsets, so a JS
  host decodes the batch with one `TextDecoder` call and slices it. The producer frees strings by id
  range, so the table does not grow without bound.
- **Actions back.** A host dispatches `(token, value)`. A handler value carries its side: local, or
  remote for a server component. That lets a later `add-server-components` change route actions
  without changing the format.
- **What hosts see.** Authored components are transparent: the host sees their rendered output.
  External components and elements are nodes. A record value is a node when the producer may change
  it later, and inline otherwise.
- **Reference implementation** (`crates/nx-change-stream`): an encoder, a decoder, a host mirror
  that applies a stream and reads back the value, and a slow reference producer that diffs two
  values into ops. Phase 3's runtime replaces the producer, not the format.
- **JavaScript** (`@nx-lang/change-stream`): a decoder and mirror, and a DOM applier. The applier
  maps element types to tags, fields to attributes, properties or event listeners through setters
  precomputed per `(type, field)`, and content to children.
- **Golden streams** in `specs/change-stream/`: a build stream for every corpus function
  entrypoint's result, plus hand-written value-pair diffs. The Rust and JS decoders must read every
  golden stream back to the expected values.

## Capabilities

### New Capabilities

- `change-stream`: the batch format, schema, values, ops, strings, actions, determinism, versioning
  and the reference producer and mirror.
- `dom-applier`: the JavaScript decoder, mirror and DOM applier.

### Modified Capabilities

None. `InstanceTree` and `take_changes` are replaced in phase 3, not here.

## Impact

- **New crate** `crates/nx-change-stream`, which depends on `nx-value` and `nx-ir` (templates and
  declarations, for the schema).
- **New package** `packages/change-stream` (`@nx-lang/change-stream`), with no dependencies.
- **Corpus:** `specs/change-stream/`, holding golden batches with their source values.
- **Docs:** `docs/nx-change-stream.md`, the format reference, with a worked example from the spike's
  rows page.
- **No change** to the IR, either runtime, the SDKs or any host. Hosts adopt the stream in phase 5.
