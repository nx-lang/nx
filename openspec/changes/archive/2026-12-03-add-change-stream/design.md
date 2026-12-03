## Context

- **Hosts today.** A host gets an `NxValue` tree, either as JSON or as a Rust value. A record is a
  `BTreeMap<String, NxValue>` with `$type`. The Rust instance tree adds `take_changes`, a set of
  component nodes that changed. The host re-reads those nodes' values and diffs them itself. No host
  uses `take_changes` yet.
- **The spike** (`spikes/binary-runtime`, branch `claude/project-thread-zpy43m`) wrote an op stream
  of u32 cells (`ops.rs`) and applied it in JS (`web/bench.js`). Building 1,000 rows took 3.8 ms,
  against 3.4 ms for plain JS. Most of a stream's bytes were strings, and per-string `TextDecoder`
  calls dominated until the strings were batched.
- **`add-template-ir`** gives every construction a template with field indices: flattened
  declaration fields, component props and emits, and per-module element shapes, plus spread and
  default holes.
- **Decided in the plan:** the stream is value-shaped, not DOM-shaped. It is transport-safe so server
  components can use it later, and handler tokens know their side. Keys are not sent, because a
  keyed reorder arrives as moves.

The spec is the normative wire format. This document explains the choices.

## Goals / Non-Goals

**Goals:**

- One format every host reads: DOM, DrawnUI, native, tests, devtools, and later a network peer.
- Applying an op is an array index and a call, with no string compares on the common path.
- Bytes are deterministic, so golden streams pin the format and phase 4 can require byte parity
  between the Rust and TS runtimes.
- A reference producer and mirror, so the format is testable before the reactive runtime exists.

**Non-Goals:**

- Producing streams from the runtime (phase 3) and switching hosts over (phase 5).
- Server components and their routing. This change reserves the handler side bit and the reset flag,
  and states that a relay remaps ids. The routing design is a later change.
- Event handlers on intrinsic elements. NX has none today. External components own DOM events
  (Decision 9).
- Compression and framing on a network. A transport sends batches as opaque bytes.
- A .NET applier (phase 5).

## Decisions

### 1. Batches of u32 cells, stateful per session

A session is one producer talking to one host. The host keeps types, templates, strings and live
nodes, all filled incrementally. The header has seven cells: magic, version, flags, direction,
epoch, sequence and cell count. Every list in the format is a count followed by its elements. Sections come
in the order strings, types, templates, ops and frees, so every name a type or template uses is
already defined, and frees happen after the ops that stop using the strings.

The reset flag starts the session over at sequence `0` and a new epoch, which is how a host recovers
from a lost batch or a broken session. A dispatch carries the epoch it was made in, so a dispatch
that crosses a reset is reported stale instead of hitting a token of the new session. Direction `1` is a dispatch batch with its own sequence numbers.

Alternatives: JSON patches cost 2–3 ms more per 1,000 rows in the spike, repeat names and need a
parse. FlatBuffers or Cap'n Proto bring a schema compiler and still need a delta model on top. Cells
match the IR's own encoding.

### 2. Ids and their lifetimes

| Id | Assignment | Reuse |
| --- | --- | --- |
| Node | the lowest free id; a run for `INSTANCE` takes the lowest-starting run of free ids | from the batch after its `FREE` |
| Type, template | from `0`, in order of first use | never within a session |
| String | from `0`, in order of first use | never; frees release memory only |
| Handler token | from `0`, in order of first appearance | never; a handler keeps its token while it stays in the value |

Append-only string and token ids remove the reuse ambiguities and make a stale dispatch detectable:
a token that is gone is never another handler's, and never the same handler's again either. A
handler that leaves the value and comes back gets a new token, so a dispatch that was in flight for
its old token is still reported stale. A session that nears `2^32` strings or tokens
resets.

### 3. Schema

A type entry carries a kind, a module identity (so two modules' `Card` records differ), a name, a
namespace, fields and case names. A field carries its value kind, occurrence, a content flag and,
for a handler field, the action's type. Occurrence and the content flag let the mirror bind content
the way evaluation does and let a host find the content field. The value kind lets a host
precompute one setter per `(type, field)`.

An element type is one per namespace and tag. Its fields merge the element shapes of every module
in link order. That order is fixed for a program, so both producers number fields alike. A type can
be extended by sending it again with fields appended, which covers a module linked later or a remote
peer that uses a new property.

Namespaces are part of the type because DOM elements must be created in the right namespace, and
`a`, `title`, `style` and `script` exist in both HTML and SVG. The producer knows the namespace from
the element's place in the output: inside `svg` it is SVG, except under `foreignObject`.

### 4. Values, and node versus inline

The value tags cover the NX value model, including `absent` (a field removed, distinct from the
empty value), case values, open records for untyped data, handlers and functions. `int32` and
`float32` are widened. NaN is canonical and `-0.0` is preserved, so bytes are deterministic.

Whether a record is a node or inline is decided by its type, not by the producer's intent. Element,
external-component and authored-component values are nodes, and so is any record holding one at any
depth. Every other record is inline and never contains a node. Both producers then agree, and goldens
are fixed. A change inside an inline record re-sends the field.

### 5. Ops

The op set is `ROOT`, `CREATE`, `INSTANCE`, `SET`, `SET_NAMED`, `LIST_SPLICE`, `LIST_SET`,
`LIST_MOVE` and `FREE`. `LIST_SPLICE` covers insert, remove, append and clear in one op, so clearing
1,000 rows is one splice plus frees. `LIST_SET` updates one item, such as a text label, without
recreating its neighbours. `LIST_MOVE` is defined as remove-then-insert in the resulting list.

Ownership is single: a node has one placement, and replacing it detaches it. `FREE` takes only a
detached node and cascades through its fields. A batch must end with every live node placed or the
root, so leaks show up at once in the mirror.

### 6. Templates

A stream template has fixed-shape entries: a pre-order tnode list and holes sorted by
`(tnode, field, position)`. Only addressable tnodes get ids: the root and nodes holding holes. A
child's static structure needs no id, because a later change to it arrives through a hole. A
`RowView` row then uses 3 ids instead of 8. `INSTANCE` carries its hole
count, so a validator or relay can skip it without the template.

Stream templates are derived from IR templates. Authored components become holes, because hosts see
rendered output. Spreads become one value hole per field they can set, with `absent` where no bag
set it. Defaults become value holes, and a field with several sources gets one hole computed in
evaluation order. Each namespace context gets its own template. An authored component at a
template's root has no stream template; its body templates are instantiated in its place.
Constructions in an authored component's props are not stream structure, since only its rendered
output reaches the host. Template ids follow first instantiation, so the derivation is
deterministic.

### 7. Strings

New strings are one UTF-8 blob with cumulative UTF-16 end offsets. A JS host makes one
`TextDecoder` call per batch with `ignoreBOM` and `fatal`, then checks the last offset. Without
those options, a leading U+FEFF or an invalid byte would shift every offset, which was a latent bug
in the spike.

### 8. Validation in two levels

Structural validation (header, layout, op codes, operand shapes, id bounds) is cheap and every host
does it. Semantic validation (liveness, ownership, the end-of-batch rule) needs a dry run. The
mirror always does it. The DOM applier may skip it and treat a semantic error found while applying
as a broken session that needs a reset. That avoids two passes over every batch on the hot path.

### 9. Actions and events

A handler value carries a token, a side and its action type. Dispatch batches carry
`DISPATCH token value`, with batch-local strings for text the host creates, such as an input's
value. The producer sends an action type in or before the batch that sends a handler for it, so the
host can encode the action. A stale token is ignored and reported.

In NX, handlers bind only as `on<Emit>` on a component that emits the action. Intrinsic elements
have none, and `onClick` on a `button` is an ordinary property. So DOM events reach NX through
external components: the host registers a factory per external-component type, the factory renders
the element and calls the dispatch function with the handler field's token. A catalog of intrinsic
element events is a possible later language change (Open Questions).

### 10. What hosts see of components

A producer that renders components (phase 3) places their output where the descriptor was, and
sends no component state. The reference producer works on values, which hold authored descriptors
unrendered in function results, so it encodes them as nodes of their component type. The mirror
reads them back unchanged, which is what lets every corpus function result round-trip.

### 11. Reference implementation and goldens

`crates/nx-change-stream` holds the encoder and decoder, the mirror, and `diff_values`. That
function is a positional reference producer which takes the linked program's schema, so it can
tell a constant case from a string and knows field order and occurrence. It creates
children before parents, then writes field and list changes in document order, then frees in
ascending id order.

The goldens come in three kinds:

- producer goldens, from builds of every corpus function result and from positional diffs;
- hand-built streams for what a positional diff never writes, such as `INSTANCE`, `LIST_MOVE`, type
  extension and reset;
- dispatch batches.

Expected values are tagged JSON, with ints as decimal strings and floats as hex bits, so both
mirrors compare exactly, including large ints, NaN and `-0.0`. Handler tokens are compared by order
of first appearance, because today's `h<gen>-<n>` tokens have no stream equivalent.

### 12. The DOM applier

`DomApplier` lives in its own package, `@nx-lang/web` (`packages/web`), which depends on
`@nx-lang/change-stream`. The core package keeps the decoder, `HostMirror` and the encoders, and
builds without the DOM library, so a non-browser host such as a native or drawn UI, a worker or a
devtools process takes it without DOM types or a DOM test stack. The core exports `setOwn` and the
`MValue` model the applier reuses, and nothing DOM-specific.

`DomApplier` precomputes the namespace, tag and a setter per field, following the setter table in
the spec:

- a bool means presence;
- numbers and cases become text;
- `absent` and `empty` remove the attribute;
- `value`, `checked` and `selected` are properties only on form elements, and a `select`'s value is
  set after its children.

Each content item is one DOM node, so list positions are child indices. Strings and numbers become
text nodes, and anything else becomes a comment placeholder. Templates become cloned structures in
their namespace. External components render through host factories.

### 13. Clarifications found while implementing

The spec left these points open or could not be followed literally. Each is settled the simplest way
that keeps streams deterministic, and both mirrors and the goldens follow it. Every point that
changes bytes or what a host accepts (1, 2, 3, 6, 8 to 13, and 16 to 20) is now normative text in
the `change-stream` and `dom-applier` deltas; this list keeps the reasons.

1. **`$type` on open records.** A host value whose `$type` names no schema type and no element tag
   (prelude `Range`, host-only types, `nx.int`) becomes an open record that keeps `$type` as a
   string entry. It reads back as that type name.
2. **List ops on `empty` and absent fields.** `LIST_SPLICE`, `LIST_SET` and `LIST_MOVE` apply to a
   field that holds a list, `empty` or nothing. A list left with no items becomes `empty`, since a
   list value holds at least one item. The producer diffs an element's absent content as `empty`, so
   clearing a table is one splice, as the spec's scenario requires.
3. **Link order.** This is a depth-first pre-order walk from the entry module over the module
   tables. Images the entry does not reach are appended in the order given. `link_order` does both,
   so every caller of `Schema::from_modules` gets the same order.
4. **Node or inline is decided on the value.** A record that holds a node at any depth is a node,
   even when its declared type also admits inline values.
5. **The tagged JSON form** is defined in `specs/change-stream/README.md`.
6. **Type extensions.** An extended type is re-sent at the start of the types section, in id
   order, before the batch's new types.
7. **String frees.** The reference producer never frees strings. The mirrors accept and check
   frees, and a hand-built golden covers them.
8. **Items holes.** An inline-record tnode with holes at a list position becomes an items hole,
   because a value hole has no position.
9. **The first batch.** A fresh host accepts a plain batch in epoch `0` with sequence `0`, which is
   what the reference producer writes, or a reset batch in any epoch, which is how a host joins a
   session already under way. Later resets must raise the epoch by one.
10. **Extra refusals.** The mirrors refuse a node id freed earlier in the same batch, and a node
    inside an inline record.
11. **Handler fields** have occurrence `?`.
12. **A union's value kind** is `case` when every case is constant, `record` when none is, and `any`
    when the cases are mixed.
13. **Untyped fields.** A value in an `object` field carries no type hint, so a constant case there
    stays a string.
14. **The DOM applier keeps template fields lazily.** It registers only an instance's addressable
    tnodes. It builds a tnode's fields from the template's plan when an op first needs them, and
    frees an instance's other tnodes through the template's structure.
15. **The JavaScript package also exports `encodeBatch`.** Its tests and the rows benchmark build
    streams with it. A decoded batch encodes back to its bytes, and the tests check this for every
    golden.
16. **A returning handler gets a new token.** The producer forgets a handler's token when the
    handler leaves the value. Keeping it would make the old token live again, and a late dispatch
    for it would run instead of being stale.
17. **Template nodes without an id are never detached.** Nothing could free one or place it again,
    and releasing it at the end of the batch would need a rule every host implements alike. The
    producer only changes the items holes produced, so the simplest rule is that an op detaching
    such a node is refused, by both mirrors and by `DomApplier`. A refused golden covers it.
18. **A list item is never `empty` or a list**, in statics and dispatch values as in ops. A list
    holds at least one item, so a nested empty list or a nested list has no single encoding; the
    producer fails on such a host value rather than guessing a flattening.
19. **A dispatch batch is taken whole.** The producer converts and type-checks every held
    dispatch before it advances the dispatch sequence, so a bad value consumes no sequence number
    and drops no event.
20. **Unmapped values remove an attribute.** A list, record or node in an attribute field removes
    the attribute instead of leaving the previous value showing.
21. **Element shapes and templates come from the IR.** With `add-template-ir` (#90) merged, the
    schema reads each module's element shapes from its templates section, and the derivation reads
    the section's templates: each tnode is resolved against the module and the schema, a static
    entry is read as `ir-templates` says (a number at a `float32` field rounded to `float32`), a
    constant case of a linked union held as a tnode is a static value, and a record whose type the
    schema does not hold, such as a prelude `Range`, or a case of a union it does not hold, is one
    hole that carries the whole record. Stream template ids are keyed by module identity and
    template index, since every module's section starts at template `0`. Hole
    sources name the IR template's tnodes and its hole list, so a producer can find each hole's
    expression. Every template of every corpus program derives.
22. **Refused goldens.** `specs/change-stream/refused/` holds batches every host must refuse, with
    the refusal's kind: structural (`decodeBatch` refuses) or semantic (it decodes and the mirror
    refuses). Both mirrors run them and must stay unchanged.

### 14. Packed op words and tag cells

An op starts with an op word and a value with a tag cell. Both are packed cells: the code (op code
or value tag) in bits 0 to 3 and a 28-bit operand in bits 4 to 31. The operand is the op's field
index (`SET`, the list ops), its string (`SET_NAMED`), its template (`INSTANCE`), its pair count
(`CREATE`) or its node (`FREE`), and for a value its string or node id, its count (list, record,
open record), its case index, its token, its function module or its bool. A small int (tag `13`)
holds a signed 28-bit int, and only an int outside `-2^27 … 2^27 - 1` takes tag `3` and an i64. The
operand `0x0FFFFFFF` escapes to the next cell, which must be at least `0x0FFFFFFF`. `DISPATCH` moves
from code `16` to `10` so every op code fits in four bits. The format version stays `1`, since
nothing has shipped.

Measured on the decoded goldens and the rows benchmark's batches before the change (cells in each
layout; "ops" counts the ops and template statics, the part the packing touches):

| Batches | Cells before | Cells after | Saved | Ops before → after |
| --- | --- | --- | --- | --- |
| producer goldens (every corpus build) | 42,115 | 39,829 | 5.4% | 8,507 → 6,221 (26.9%) |
| positional diffs | 5,785 | 4,530 | 21.7% | 3,640 → 2,385 (34.5%) |
| hand-built | 1,391 | 1,255 | 9.8% | 413 → 277 (32.9%) |
| dispatch | 96 | 80 | 16.7% | 54 → 38 (29.6%) |
| rows benchmark, create 1,000 rows | 16,697 | 11,695 | 30.0% | |
| rows benchmark, update every 10th | 1,260 | 1,060 | 15.9% | |
| rows benchmark, append 1,000 to 1,000 | 15,433 | 10,432 | 32.4% | |
| rows benchmark, clear 2,000 rows | 4,019 | 2,018 | 49.8% | |
| rows benchmark, every batch | 37,844 | 25,608 | 32.3% | 28,721 → 16,485 (42.6%) |

Per kind across the producer goldens, a small int goes from 3 cells to 1, a bool, string or node
from 2 to 1, a list or open-record head from 2 to 1, and a record head from 3 to 2; floats (518 of
them) and large ints are unchanged. A corpus build saves only 5% because most of its cells are the
string blob and type entries, which the packing leaves alone; the gate was 20% on either the
producer goldens or the bulk benchmark batches, and the bulk batches clear it. An `INSTANCE` row
goes from 10 cells to 6, a `FREE` from 2 to 1 and each placed node from 2 to 1.

In the rows benchmark (headless Chrome, median of 15), the bytes per scenario fall by the same
amounts (creating 1,000 rows from 66,788 to 46,780 bytes, clearing 2,000 from 16,076 to 8,072), and
decoding stays at 0.1–0.2 ms per 1,000 rows. Script time does not change measurably, because the
DOM work dominates it: about 2.5 times vanilla to create 1,000 rows and 1.3–1.4 times to clear them,
before and after.

Alternatives: putting the value's tag in the op word as well as the field saves nothing once values
carry their operand: `SET` of a string, a bool, a node or a small int is three cells either way, and
values would no longer read the same in ops, statics and dispatches. An 8-bit op code with a 24-bit
operand would need a second escape width. Variable-length bytes (LEB128) would shrink further but
lose the aligned `Uint32Array` read. Packing types, templates and the string offsets was not worth
it: they are sent once per session.

## Risks / Trade-offs

- **Two producers until phase 3.** The reference diff and the future runtime write different but
  valid streams. The mirror's read-back values are the shared check.
- **Transparent authored components** lose component boundaries in devtools. A later debug section
  can carry them.
- **Stateful sessions.** A lost batch breaks the session, and recovery is a reset with a full build.
- **Relays for server components** must remap ids. Values tag themselves and `INSTANCE` carries its
  hole count, so a relay can do it without understanding templates deeply. The design is left to
  the server-components change.
- **No intrinsic events.** Web apps need a small library of external components for interactive
  elements until NX gets an element event catalog.

## Migration Plan

Nothing to migrate. The crate, package and corpus are new and unused until phase 3.

## Open Questions

- Should intrinsic elements get a declared event catalog (`<button onClick=…>` with a `Click`
  action), or should DOM events stay with external components? This is a language question for
  Bret, and it doesn't block this change.
- Should external components declare their own DOM mapping, for custom elements? That can wait until
  a host needs it.
