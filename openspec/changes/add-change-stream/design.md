## Context

- **Hosts today.** A host gets an `NxValue` tree, either as JSON or as a Rust value. A record is a
  `BTreeMap<String, NxValue>` with `$type`. The Rust instance tree adds `take_changes`, a set of
  component nodes that changed. The host re-reads those nodes' values and diffs them itself. No host
  uses `take_changes` yet.
- **The spike** (`spikes/binary-runtime`, branch `claude/project-thread-zpy43m`) wrote an op stream
  of u32 cells (`ops.rs`) and applied it in JS (`web/bench.js`, `Applier`). Building 1,000 rows took
  3.8 ms, against 3.4 ms for plain JS. The JSON route cost 2–3 ms more per 1,000 rows than the
  binary one. Most of a stream's bytes were strings, and per-string `TextDecoder` calls dominated
  until the strings were batched.
- **`add-template-ir`** gives every construction a template with field indices: flattened
  declaration fields, component props, emits, and per-module element shapes.
- **Decided in the plan:** the stream is value-shaped, not DOM-shaped. It is transport-safe so
  server components can use it later. Handler tokens know their side. Keys are not sent, because a
  keyed reorder arrives as moves.

## Goals / Non-Goals

**Goals:**

- One format every host reads: DOM, DrawnUI, native, tests, devtools, and later a network peer.
- Applying an op is an array index and a call, with no string compares on the common path.
- Bytes are deterministic, so golden streams can pin the format and phase 4 can require byte
  parity between the Rust and TS runtimes.
- A reference producer and mirror, so the format is testable before the reactive runtime exists.

**Non-Goals:**

- Producing streams from the runtime (phase 3) and switching hosts over (phase 5).
- Server components and their routing (a later change). This change only reserves the handler side
  bit.
- Compression and framing on a network. A transport sends batches as opaque bytes.
- A .NET applier (phase 5).

## Decisions

### 1. Batches of u32 cells, stateful per session

A **session** is one producer talking to one host. The host keeps four tables, each filled
incrementally by the batches: types, templates, strings and live nodes. A batch is:

```
header   magic "NXCS", version 1, sequence, cell count
types    count, then entries
tmpls    count, then entries
strings  first id, count, byte length, UTF-16 end offsets × count, UTF-8 blob (padded)
freed    count, (first string id, count) ranges
ops      the rest
```

Every section is present, and an empty one is a count of `0`. Sequence numbers start at `0` and
increase by one, so a host detects a lost or reordered batch and refuses it. A version the host
does not know is refused, as is an op code. There is no partial application: a host decodes and
validates the whole batch before it applies any op, so a bad batch leaves the host unchanged.

Alternatives: JSON patches cost 2–3 ms more per 1,000 rows, repeat names, and need a parse.
FlatBuffers or Cap'n Proto messages bring a schema compiler and still need a delta model on top.
Cells match the IR's own encoding, so the same reader idioms serve both.

### 2. Ids

Node, type, template and string ids are u32s that the producer assigns. Node ids are dense and are
reused after `FREE`, so a host can keep nodes in an array. `INSTANCE` takes a base id and uses
`base … base + n − 1` for a template's `n` nodes. That gives one op per row in the spike's table.
Assignment is deterministic: the lowest free ids, in order.

### 3. Schema

A type entry is:

```
[type id, kind, name str, [field...], [case str...]]
field: [name str, value kind]
kind:  0 record · 1 union · 2 external component · 3 element
```

A type is sent in the batch before its first use. A record's or union case's fields follow the
flattened declaration order, an external component's follow its prop list, and emits come after the
props as handler-kind fields. An element's fields are the property names used on that tag across
every module of the program, in first-use order. The producer maps each module's element shape and
declaration field references onto host field indices, so a host sees one field list per type. The
value kind (string, int, float, bool, node, list, any) lets a host precompute a setter per
`(type, field)`. For the DOM, that's an attribute, a property or a listener. For DrawnUI it's a
delegate. A union's constant cases travel as `(type, case index)`, so their names come from the
schema too.

### 4. Values

```
0 empty
1 bool    b
2 int     lo hi           (i64)
3 float   lo hi           (f64 bits)
4 string  id
5 case    type index      (a constant union case)
6 node    id
7 list    count, values
8 record  type, count, (field, value) × count   (inline, immutable)
9 handler token side      (side 0 local, 1 remote)
```

A JS host reads an int as a number when it is within the safe range, and as a `BigInt` otherwise.
The producer sends a record as a `node` when it may change the record's fields later: every
construction a template instantiates, and every external component. It sends a record inline
otherwise, which covers data passed through, action payloads and anything the reference producer
cannot track. Hosts treat the two alike when they read a value back.

### 5. Ops

| Code | Op | Cells | Meaning |
| --- | --- | --- | --- |
| 1 | `ROOT` | value | The displayed root value. |
| 2 | `CREATE` | node, type, count, (field, value) × count | A node of a type with its fields. |
| 3 | `INSTANCE` | base, template, hole values | A template's nodes at consecutive ids, with each hole filled in order. |
| 4 | `SET` | node, field, value | Sets one field. Setting a node-valued field to another node replaces a subtree. |
| 5 | `SET_NAMED` | node, string, value | Sets a field by name, for `object`-typed and open records. |
| 6 | `LIST_INSERT` | node, field, position, value | Inserts into a list field. |
| 7 | `LIST_REMOVE` | node, field, position | Removes from a list field. |
| 8 | `LIST_MOVE` | node, field, from, to | Moves within a list field. |
| 9 | `FREE` | node | Releases the node and every node it owns. |

There is no separate replace op. A replace is a `SET` followed by a `FREE` of the old node, which
keeps the op set small. A value-shaped `REPLACE` would only save the `FREE`. An items hole's
contribution to a list field is a run of list items, so moves and inserts address final positions.
A list field holding one item still follows the declaration's occurrence. The mirror applies the
same one-item content rule evaluation uses when it reads a value back.

### 6. Templates in the stream

A template entry carries what `INSTANCE` needs: its nodes in pre-order, each with a host type id,
its parent `(node, field, position)` and its static fields as `(field, value)`, then its holes as
`(node, field, position?, kind)`. Default holes and spread holes are resolved by the producer, so a
host only sees value holes and items holes. A host builds the static part of a template once, such
as a DOM `template` element or a DrawnUI factory, and clones it per instance. A host may also skip
templates and expand `INSTANCE` into creates. The mirror does that.

### 7. Strings

The batch's new strings are one UTF-8 blob plus UTF-16 end offsets. A JS host makes one
`TextDecoder.decode` call per batch and slices with `substring` by the offsets. A .NET host decodes
the blob into one string and uses `AsSpan` slices. The producer frees strings by id ranges once no
live node or template references them, and it reuses freed ids. Ids stay below `2^31`.

### 8. Actions

The host sends `DISPATCH token value` batches the other way, in the same cell format with the same
header. A handler value's side bit tells a host or a relay where the token belongs: `0` means the
runtime that sent it, and `1` means a remote peer. Nothing produces `1` until server components
exist.

### 9. What hosts see of components

Authored components are transparent: the stream shows their rendered output where the descriptor
was. This matches what a host displays. It is also what the reference producer gets from today's
lifecycle values by substituting each component's render. External components are nodes with their
props, because the host implements them. Component state never travels in the stream.

### 10. Reference implementation and golden streams

`crates/nx-change-stream` holds:

- the encoder and decoder;
- `HostMirror`, which applies batches to an arena and reads back an `NxValue`;
- `diff_values(old, new)`, a positional reference producer like the spike's `Mirror`. It emits
  `CREATE`, `SET`, list ops and `FREE`, and uses no templates.

`specs/change-stream/` holds:

- a build stream for every corpus function entrypoint result;
- hand-written value pairs whose diffs cover every op, including moves, named fields, inline
  records, handlers and string freeing.

Each golden case stores the batch bytes and the value(s) the mirror must read back. The JS package
decodes the same files. A golden stream pins the reference producer's bytes. Phase 3's runtime is
held to the mirror's read-back values and to its own goldens, not to the reference producer's bytes,
because it uses `INSTANCE`.

### 11. The DOM applier

`@nx-lang/change-stream` exports `decodeBatch`, `HostMirror` and `DomApplier`. For each element type,
`DomApplier` precomputes:

- the tag;
- per field, a setter: a property for `value`, `checked` and `selected`, a listener for
  handler-kind fields (`onClick` becomes a `click` listener calling the host's dispatch with the
  token), and an attribute otherwise. A string-valued `style` is set as an attribute;
- the content field, whose items become children, with strings as text nodes.

Templates become cloned `template` elements. Non-element node types render through a host-supplied
factory, or as a placeholder comment when there is none. The applier holds no NX logic.

## Risks / Trade-offs

- **Two producers until phase 3.** The reference diff and the future runtime write different but
  valid streams. The mirror's read-back values are the shared check.
- **Transparent authored components** lose component boundaries in devtools. A later debug section
  can carry them, and they are not needed for display.
- **Element type merging across modules** puts some cost in the producer. It's done once per tag
  per session.
- **Stateful sessions.** A lost batch breaks the session. Recovery is a fresh session (`ROOT` of a
  full build), which the transport layer decides to request.

## Migration Plan

Nothing to migrate. The crate, package and corpus are new and unused until phase 3.

## Open Questions

- Should external components declare their own DOM mapping, for custom elements? That can wait
  until a host needs it.
