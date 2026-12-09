# The NX value stream, version 2

The value stream is the binary format in which an NX producer tells a host what its UI value is
and how it changes, and in which a host sends events back. One format serves every host: the DOM
applier, the reference mirror in tests, native and drawn UIs, devtools, and later a network peer.
The stream is shaped like the value, not like the DOM. A host learns types, nodes and fields. It
does not learn DOM operations.

The normative spec is `openspec/changes/add-value-stream/specs/value-stream/spec.md`, and the DOM
applier's is `specs/dom-applier/spec.md` beside it. This document explains the format and the
reasons for it, with a worked example. The implementations are:

- `crates/nx-value-stream`: the encoder and decoder, `HostMirror`, the reference producer
  `diff_values`, the derivation of stream templates from IR templates, and dispatch batches.
- `packages/value-stream` (`@nx-lang/value-stream`): `decodeBatch`, `HostMirror`, `encodeBatch`
  and `encodeDispatch` for any JavaScript host. It needs no DOM.
- `packages/web` (`@nx-lang/web`): `DomApplier`, which applies batches to the DOM in a browser and
  renders external components. It depends on `@nx-lang/value-stream`.
- `specs/value-stream/`: the golden streams. Both mirrors must read the recorded values back from
  them. `specs/value-stream/README.md` describes their layout and the tagged JSON form.

## Batches

A stream is a sequence of batches within a session. A batch is little-endian u32 cells, and it
starts with a seven-cell header:

| Cell | Meaning |
| --- | --- |
| 0 | magic `0x5343584E` (the bytes `NXCS`) |
| 1 | version `2`; a host refuses any other, version `1` included |
| 2 | flags: bit 0 is reset |
| 3 | direction: `0` producer to host, `1` dispatch from host to producer |
| 4 | epoch: the number of resets so far |
| 5 | sequence number, counted separately per direction, from `0` |
| 6 | the batch's cell count, header included |

A session's first batch has sequence `0`: either a plain batch in epoch `0`, which is what the
reference producer writes, or a reset batch in any epoch. After that, each reset raises the epoch by
one.

A session's hot reload writes a reset batch too: the new program's output, built from nothing in
the next epoch, with node, type, template, string and token ids from `0`. The stream has no other
form for a reload. A dispatch batch carries the epoch its tokens were written in, so every token of
the epoch before a reload or a reset is stale: a dispatch that names one runs nothing. A producer
whose host could not apply a batch may take the batch back (a session's `undo_flush`): the host
drops it, and the next batch follows the last batch the host applied. After an undone flush it
carries the sequence number the dropped batch carried. After an undone reset or reload, whose
dropped batch was a reset batch in the next epoch, it is an ordinary batch in the epoch before,
numbered as if the call had not run.

`0xFFFFFFFF` (`none`) marks an absent optional cell and is never an id or a count. Lists are a count
followed by their elements, and 64-bit payloads are two cells with the low word first.

After the header, a producer batch holds five sections in this order, each one a list:

1. **Strings.** The first id, the count, the byte length of a UTF-8 blob, the cumulative UTF-16 end
   offset of each string, and then the blob padded to four bytes. With no strings the section is
   just `none, 0`. A host decodes the whole blob with one
   `TextDecoder("utf-8", { ignoreBOM: true, fatal: true })` call and slices it by the offsets. Both
   options matter: without them, a leading U+FEFF or an invalid byte would shift every later offset.
2. **Types.** Each entry is `id, kind, flags, module?, name, ns, union?, case?`, then
   `[name, value kind, occurrence, flags, action?]` per field, then the case names. The kinds are
   record, union, union case, external component, authored component, element and content. Content
   (kind `6`) is the reserved `$content` type of a deferred markup formula, with module `none`,
   `ns` `0` and the fields `module`, `declaration`, `node`, `fingerprint`, `locals` (an open record
   by local name), `$env` and `around` (records, `*`) and `token` (string, `?`: reserved, and
   written by no runtime), in that order.
3. **Templates.** Static structure with holes, described under [Templates](#templates).
4. **Ops.** These change the value.
5. **Freed strings.** `(first id, count)` ranges.

New strings, types and templates take effect before the ops, and string frees take effect after
them.

### Packed cells

Ops and values start with a **packed cell**: the low four bits are a code (an op code or a value
tag) and the high 28 bits an operand. A host reads one aligned cell and splits it with a mask and a
shift:

```js
const code = cell & 0xf;
const operand = cell >>> 4;
```

Where the operand is a u32 (a field index, an id or a count), it is the operand itself when it is
below `0x0FFFFFFF`. The operand `0x0FFFFFFF` is an escape: the u32 is the next cell, which is then
at least `0x0FFFFFFF`, so every operand has exactly one encoding. Codes `14` and `15` are never
used, so a packed cell is never `none`. Ops and values that have no operand set it to `0`, and a
host refuses any other operand there. A bool's operand is `0` or `1`, and a host refuses any other.
A bool's and a small int's operands are values rather than u32s, so they never escape: `0xFFFFFFF2`
is a refused bool, and `0xFFFFFFFD` is the small int `-1`.

### Values

A value is a tag cell, which may carry an operand, followed by the rest of its payload:

| Tag | Value | Operand | Then |
| --- | --- | --- | --- |
| 0 | absent | `0` | nothing: only as the value of `SET`, `SET_NAMED` or a value hole |
| 1 | empty | `0` | nothing: the empty sequence |
| 2 | bool | `0` or `1` | nothing |
| 3 | int | `0` | i64, two cells, for an int outside the small-int range |
| 4 | float | `0` | f64 bits, two cells, with NaN as `0x7FF8000000000000` |
| 5 | string | string id | nothing |
| 6 | case | case index | type id |
| 7 | node | node id | nothing |
| 8 | list | count | the values (at least one, none of them `empty` or a list) |
| 9 | record | field count | type id, then (field, value) pairs in field order |
| 10 | open record | entry count | (string id, value) pairs in UTF-8 name order |
| 11 | handler | token | side, action type id |
| 12 | function | module string id | name string id |
| 13 | small int | signed 28-bit int | nothing |

An int from `-2^27` to `2^27 - 1` is always a small int: the cell is `(value << 4) | 13`, and an
arithmetic shift right by four reads it back (`(cell | 0) >> 4` in JavaScript). Any other int is
tag `3` and its i64. So `5` is the cell `0x5D`, `-1` is `0xFFFFFFFD`, and `2^27` is the three cells
`3 0x08000000 0`.

Whether a number is written as an int or a float depends on where it is written. At a field whose
declared item type is `int`, `float` or `float32` the type says: an int is an int and a float a
float. A host may still pass a float where a parameter says `int`, which no runtime refuses, and
at an `int` field such a float is written as at an untyped position, except that the TypeScript
runtime writes `-0` there as the int `0`, as the Rust runtime does once its binding has made a
host's `-0.0` an int. So `1e20` at an `int` field is a float in every runtime, and never an int
wrapped to 64 bits. Every other position is untyped: an element's property or content, an open
record's entry, the root, and a field of type `object`, of a type alias or of any other type that names no number.
There a float whose value is integral and from `-2^53` to `2^53` is written as that int, and every
other float stays a float: `-0.0`, NaN, the infinities, a float with a fraction and an integral
float beyond `2^53`. An int is always an int. So `1` and `1.0` at an element's property are the
same cell, `0x1D`, and a runtime whose numbers have no int or float variant, as JavaScript's have
none, writes what the Rust runtime writes. Ops, template statics and the reference producer all
follow the rule (`nx_value_stream::schema::float_as_int`).

### Ops

An op is an op word, a packed cell whose code is the op code, then its other operands:

| Code | Op | Operand | Then |
| --- | --- | --- | --- |
| 1 | `ROOT` | `0` | value |
| 2 | `CREATE` | field count | node, type?, then (field, value) pairs |
| 3 | `INSTANCE` | template | base, hole count, then the hole values |
| 4 | `SET` | field | node, value |
| 5 | `SET_NAMED` | string id | node, value |
| 6 | `LIST_SPLICE` | field | node, position, remove count, insert count, then the inserted values |
| 7 | `LIST_SET` | field | node, position, value |
| 8 | `LIST_MOVE` | field | node, from, to |
| 9 | `FREE` | node | nothing |
| 10 | `DISPATCH` | token | value (dispatch batches only) |
| 11 | `ITEM_REALIZE` | field | element node, item, index, value |
| 12 | `ITEM_INDEX` | `0` | item, index |
| 13 | `ITEM_RELEASE` | `0` | item |

So `SET` of a string is three cells: the op word, the node and the string's tag cell. Setting field
`2` of node `7` to string `40` is `0x24 7 0x285`. A field index of `0x10000000` escapes:
`0xFFFFFFF4 0x10000000 7 ...`.

Ownership is single. Each node is placed in exactly one field, list item or the root. `SET`,
`LIST_SPLICE`, `LIST_SET` and a new `ROOT` detach the nodes they replace. `FREE` releases a detached
node and every node it holds. When a batch ends, every live node must be placed and reachable from
the root or from a realized item's content.

The list ops work on a field that holds a list, `empty` or nothing, and a list left with no items
becomes `empty`. A template node without an id can never be detached, because nothing could free it
or place it again: ops change only the items that holes produced, and a host refuses an op that would
detach such a node.

### Realized items

A virtualizing host shows a few items of a long list, as React, SwiftUI and XAML list views do. The
producer builds content only for the items the host asked for, and the stream carries each beside
the element's fields: a *realized item* is a content slot of one field of one live element node,
named by an item id.

- `ITEM_REALIZE` places a value as an item's content. A new id realizes the item; an id already
  realized under the same node and field has its content replaced, and the old content detached.
- `ITEM_INDEX` tells the host an item's new position in its list. The content does not change.
- `ITEM_RELEASE` ends an item and detaches its content, which the batch then frees.

An item's content counts as a placement, like the root: its nodes are owned by the item and must
be reachable from it once. A host refuses `ITEM_REALIZE` on a node that is not live or not of an
element type, or on a field out of range, an id realized under another node or field, an
`ITEM_INDEX` or `ITEM_RELEASE` of an id that is not realized, and a `FREE` that would release a
node that still has realized items, directly or in its subtree. A reset releases every item, and
a reset batch holds none of these ops. Item ids are the producer's: the lowest id not in use, so
they stay small and are reused.

`DomApplier` realizes no items, since a DOM list shows every item. It refuses a batch that holds
one of these ops before it applies anything.

## A worked example: the rows page

The rows page is the benchmark table: a `div.container` holding a heading and a
`table > tbody` of rows. Each row is

```html
<tr class=""><td class="col-md-1">1</td><td class="col-md-4"><a class="lbl">pretty red table</a></td>
<td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove"></span></a></td>
<td class="col-md-6"></td></tr>
```

The golden `specs/value-stream/diffs/rows-select.nxcs` comes from the reference producer, which
builds a five-row page, selects the first row, and then moves the selection.

**Batch 0 builds the page.** The string section lists 27 strings in order of first use: `h1`,
`content`, `NX rows`, `div`, `class`, and so on. The type section has one element type per tag,
each with its namespace and the fields the program uses: `h1 { content }`,
`div { class, content }`, `td { class, content }`, `span { class }` and so on. The `content` field
has occurrence `*` and the content flag. The ops create children before their parents, then set
the root:

```text
CREATE 0 h1  { content: ["NX rows"] }
CREATE 1 div { class: "col-md-6", content: [node 0] }
...
ROOT node 46
```

**Batch 2 moves the selection** from the first row (node `19`) to the fifth (node `35`). The `tr`'s
field `0` is `class`, and both strings already exist, so the batch is 19 cells:

```text
5343584e 2 0 0 0 2 13      header: magic, version 2, no reset, producer, epoch 0, sequence 2, 19 cells
ffffffff 0                 strings: none
0                          types: none
0                          templates: none
2                          two ops
  4 13 125                 SET field 0, node 19, string 18 ("")
  4 23 1b5                 SET field 0, node 35, string 27 ("danger")
0                          freed strings: none
```

The selection change is two `SET` ops in document order and no DOM diff. The DOM applier turns
each one into a single `setAttribute` through the setter it built when the `tr` type arrived.

**With a template**, a row costs one op. The hand-built golden `hand/instance-rows.nxcs` sends a
`RowView` template once: a `tr` root with a `class` value hole, the `td` that holds `row.id`
through an items hole, the `a` that holds `row.label` through an items hole, and the static cells
around them. Then it adds each row with

```text
INSTANCE template 0, base, ["", 1, "pretty red table"]
LIST_SPLICE tbody content, position, 0, [node base, ...]
```

Only the three tnodes that are the root or hold a hole get ids (`base` to `base + 2`). The DOM
applier builds the row's static structure once and clones it for each `INSTANCE`.

## Why the format is this way

### Nodes and inline records

A value of an element, external-component or authored-component type is a **node**, and so is a
markup formula and any record that holds a node at any depth. Every other record is **inline**: it
is written in full wherever it appears, and it never contains a node, except the open records that
are an authored component's `$env` entries and a `$content` node's `locals`, whose values may be
nodes owned by the node that holds them.

A markup formula is markup an authored component's descriptor holds unrendered, in a prop or its
content, because it reads the environment of the place the child puts it. It is sent as a node of
the `$content` type, its fields never change, and a mirror reads it back as the host form
`{ "$type": "$content", … }`. A host never runs one: it hands it back unchanged when it initializes
the child.

Nodes are what a host must address: an element it keeps a DOM node for, or a component it renders.
Giving them ids lets one `SET` change one attribute of one element. Data records such as `RowData`
have no identity on the host and are small, so ids would cost a table entry and an op per record
while saving nothing. The rule depends only on the value and the schema, so two producers give the
same answer. The reference producer applies it to the value itself: a record that holds a node at
any depth is a node, even when its declared type would allow an inline value.

### Why cells are packed

Most ops and values carry a small number: a field index, a string or node id, a count, a small int.
Packing it into the op word or tag cell cuts the rows benchmark's batches by 32% (creating 1,000
rows by 30%, clearing 2,000 by 50%) while every cell stays four-byte aligned, so a JavaScript host
still reads the batch as a `Uint32Array` without copying. A build of a corpus program shrinks less,
about 5%, because most of it is strings and types, which the packing leaves alone. The escape keeps
large ids and fields legal at the cost of one cell, and because it may be used only when the operand
does not fit, the same value always encodes to the same bytes.

### Ids

Ids are plain u32 numbers, in a cell of their own or in a packed cell's operand, never pointers or
offsets, so a batch means the same thing in another process or across a socket.

- **Nodes.** Ids are allocated and freed in runs: a `CREATE` takes a run of one, and an `INSTANCE`
  a run of its addressable tnodes. A run of `n` takes the lowest-starting free run that was
  allocated as a run of exactly `n`, and the `n` ids after the highest id the session has ever
  allocated when there is none. A freed run becomes free whole, and is never split or joined with
  another, so an allocation never searches the free runs of another length. A run freed in a batch
  becomes free from the next batch, so within one batch an id always names one node.
- **Strings, types and templates.** These are numbered from `0` in order of first use as the
  encoder writes the ops: depth-first and left to right, with a type after the types it names and
  its strings in entry order. They are never reused within a session.
- **Handler tokens.** Each is unique within a session and never reused. A handler keeps its token
  while it stays in the value; if it leaves and comes back, it gets a new token, so a late dispatch
  for the old one is stale.

A session of the Rust runtime follows these rules with one allocator for the whole output: a row
that leaves frees its run, and a later batch's row of the same template takes it. It counts the
places that hold each string, in live nodes' fields, list items, inline values and open-record
names, and lists a string in the frees of the batch that drops its last holder. A string a sent
type or template names is never freed, and one that leaves and returns within a batch is kept. A
freed text that comes back gets a new id.

A flush writes its ops in the order its computations run, parents before children. Each
computation creates what its new content needs, children before parents and one `INSTANCE` for each
template instance, then places it: a value hole and the root are written whole (`SET`, `ROOT`), except that a value
hole that held and holds two or more items changes by `LIST_SET`, `LIST_SPLICE` and `LIST_MOVE`, a
block that switches writes one splice, and a loop writes its creates, then removes, moves and
inserts. Node frees come last, in ascending id. A session's stream never defines a type of kind `6`
(`$content`): the session places deferred markup itself, where the reference producer writes the
formula as a record.

Together these rules make streams deterministic: the same program and the same inputs write the
same bytes. That is what lets the goldens be compared byte for byte, and lets a reset replay a
session exactly.

### Realized items in a session

A session of the Rust runtime realizes items for a host that asks: `Session::realize_item` names a
live element node, its template field (a function) and its items field (a list), an index, and
the function type's item and index parameters. The session calls the template with that item and
keeps the content current like any other output. It is a virtualized list as React, SwiftUI and
XAML have them, with these differences:

- **The host decides visibility.** The session builds content only for the items the host
  realized, and releases one only when the host calls `release_item`, when the item's key leaves
  the list, or when the element is freed.
- **Items are keyed by the item type's key.** A record whose type has a key clause is matched by
  that key and other values by position. When the items field changes, a kept item's new position
  is written as `ITEM_INDEX`. Two items with one key fail the flush with `nx-ir-duplicate-key`.
- **State lasts until release.** A component in a realized item keeps its state while the item is
  realized, whatever the host scrolls past. A new template function builds each item again, with
  the same id and no state.

`realize_item` refuses an element that is not part of a markup template's instance, and a field
that no expression sets: one left out, or set by a literal or by one record written out
(`ItemsSource={<Contact ... />}`).

A realization is built at once and written by the next flush. A flush writes the realized items of
a template instance's elements after all of that instance's own ops, in ascending item id among
them, then every `ITEM_INDEX`, then every
`ITEM_RELEASE` with nested items first, then the frees. An item realized and released between two
flushes writes nothing, and its id is free again after that flush. A reset batch holds no item ops:
the session releases every item, and ids start again from `0`.

The items field crosses whole once. After that a change to it is written with list ops, so an edit
to one of 10,000 items sends one record. The session still evaluates, compares and keys the whole
list on each change.

An item whose content fails in a flush does not fail the flush, unless the failure is `maxFuel`,
`maxLiveNodes`, `maxLiveItems` or `maxBatchCells`, the guards that bound the whole call. The item is written as `empty`, stays realized, and is listed
by `Session::item_failures`. The failure discards the state of the components in the item, as an
error boundary that remounts its content does. The item is built again, with fresh state, when its
item or index changes, when its template field holds another function, when any override or root
environment value of its position changes (whether or not the template read it), or when the host
releases it and realizes it again. A build that fails again writes no op and is listed again.

### Validation in two levels

**Structural validation** covers the header, the layout, op codes, operand shapes and id bounds. It
is cheap, and every host does it. **Semantic validation** covers liveness, single ownership and the
end-of-batch rule, and it needs a dry run. `HostMirror` always does both. It applies a batch to a
copy and keeps the copy only when every check passes, so a refused batch leaves it unchanged.

The DOM applier skips the dry run. When an op fails while it is applying, it marks the session
broken and waits for a reset. Validating twice would cost two passes over every batch on the hot
path, while a producer bug shows up in the mirror-based tests.

### Events

NX intrinsic elements have no event handlers: `onClick` on a `button` is an ordinary property.
Handlers exist only as `on<Emit>` fields on components that emit an action. So DOM events reach NX
through external components. The host registers a factory for each external-component type. The
factory renders the element and reports events by sending a dispatch batch,
`DISPATCH token value`, where the token is the handler field's and the value is a record of the
field's action type. Dispatch batches carry their own strings, local to the batch. A token that is
no longer live is ignored and reported. The producer takes a dispatch batch whole: if any held
token's value is not a record of its action type, it refuses the batch and its sequence number is not
used up. The package README shows a factory.

## Tagged JSON and the goldens

Expected values are written in a tagged JSON form, so both mirrors compare exactly:

- ints are decimal strings and floats are 16 hex digits of their bits, which keeps large ints, NaN
  and `-0.0` exact;
- records name their type, and elements their tag and namespace;
- handlers are numbered by order of first appearance;
- a content field that holds `empty` is left out, on an element and on a component alike, so a
  field whose content gave no items reads as one that was never set. On an update record it reads
  `null`, as every `empty` field there does.

The `refused/` goldens hold batches that every host must refuse, each after a prefix it applies,
with the refusal's kind: structural (the decoder refuses it) or semantic (it decodes, and the mirror
refuses it). Both mirrors run them and must stay unchanged.

The `runtime/` goldens are session scripts: inputs for a session of the Rust runtime, the batches
it writes for them, byte for byte, and for each call its fuel and its meter report, the count of
each engine event by source site. `render-once/` holds, for `render_once` of every corpus
entrypoint, the rendered value as a mirror reads it from the first batch, the fuel and the same
report. `specs/value-stream/README.md` gives the script and report forms.

`NX_UPDATE_CORPUS=1 cargo test -p nx-value-stream --test goldens` regenerates the `producer/`,
`diffs/`, `hand/`, `dispatch/` and `refused/` goldens; the `runtime/` and `render-once/` goldens
are regenerated by the runtime's tests under `--features metered`, with the commands in
`specs/value-stream/README.md`. Run the first command on its own: the test that checks the committed
goldens reads the same files.
