# The NX change stream, version 1

The change stream is the binary format in which an NX producer tells a host what its UI value is
and how it changes, and in which a host sends events back. One format serves every host: the DOM
applier, the reference mirror in tests, native and drawn UIs, devtools, and later a network peer.
The stream is shaped like the value, not like the DOM. A host learns types, nodes and fields. It
does not learn DOM operations.

The normative spec is `openspec/changes/add-change-stream/specs/change-stream/spec.md`, and the DOM
applier's is `specs/dom-applier/spec.md` beside it. This document explains the format and the
reasons for it, with a worked example. The implementations are:

- `crates/nx-change-stream`: the encoder and decoder, `HostMirror`, the reference producer
  `diff_values`, the derivation of stream templates from IR templates, and dispatch batches.
- `packages/change-stream` (`@nx-lang/change-stream`): `decodeBatch`, `HostMirror`, `DomApplier`
  and `encodeDispatch` for JavaScript hosts.
- `specs/change-stream/`: the golden streams. Both mirrors must read the recorded values back from
  them. `specs/change-stream/README.md` describes their layout and the tagged JSON form.

## Batches

A stream is a sequence of batches within a session. A batch is little-endian u32 cells, and it
starts with a seven-cell header:

| Cell | Meaning |
| --- | --- |
| 0 | magic `0x5343584E` (the bytes `NXCS`) |
| 1 | version `1` |
| 2 | flags: bit 0 is reset |
| 3 | direction: `0` producer to host, `1` dispatch from host to producer |
| 4 | epoch: the number of resets so far |
| 5 | sequence number, counted separately per direction, from `0` |
| 6 | the batch's cell count, header included |

A session's first batch has sequence `0`: either a plain batch in epoch `0`, which is what the
reference producer writes, or a reset batch in any epoch. After that, each reset raises the epoch by
one.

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
   record, union, union case, external component, authored component and element.
3. **Templates.** Static structure with holes, described under [Templates](#templates).
4. **Ops.** These change the value.
5. **Freed strings.** `(first id, count)` ranges.

New strings, types and templates take effect before the ops, and string frees take effect after
them.

### Values

A value is a tag cell followed by its payload:

| Tag | Value | Payload |
| --- | --- | --- |
| 0 | absent | none: only as the value of `SET`, `SET_NAMED` or a value hole |
| 1 | empty | none: the empty sequence |
| 2 | bool | `0` or `1` |
| 3 | int | i64, two cells |
| 4 | float | f64 bits, two cells, with NaN as `0x7FF8000000000000` |
| 5 | string | string id |
| 6 | case | type id, case index |
| 7 | node | node id |
| 8 | list | count, then values (at least one, none of them `empty` or a list) |
| 9 | record | type id, count, then (field, value) pairs in field order |
| 10 | open record | count, then (string id, value) pairs in UTF-8 name order |
| 11 | handler | token, side, action type id |
| 12 | function | module string id, name string id |

### Ops

| Code | Op | Operands |
| --- | --- | --- |
| 1 | `ROOT` | value |
| 2 | `CREATE` | node, type?, then (field, value) pairs |
| 3 | `INSTANCE` | base, template, then the hole values |
| 4 | `SET` | node, field, value |
| 5 | `SET_NAMED` | node, string, value |
| 6 | `LIST_SPLICE` | node, field, position, remove count, then the inserted values |
| 7 | `LIST_SET` | node, field, position, value |
| 8 | `LIST_MOVE` | node, field, from, to |
| 9 | `FREE` | node |
| 16 | `DISPATCH` | token, value (dispatch batches only) |

Ownership is single. Each node is placed in exactly one field, list item or the root. `SET`,
`LIST_SPLICE`, `LIST_SET` and a new `ROOT` detach the nodes they replace. `FREE` releases a detached
node and every node it holds. When a batch ends, every live node must be placed and reachable from
the root.

The list ops work on a field that holds a list, `empty` or nothing, and a list left with no items
becomes `empty`. A template node without an id can never be detached, because nothing could free it
or place it again: ops change only the items that holes produced, and a host refuses an op that would
detach such a node.

## A worked example: the rows page

The rows page is the benchmark table: a `div.container` holding a heading and a
`table > tbody` of rows. Each row is

```html
<tr class=""><td class="col-md-1">1</td><td class="col-md-4"><a class="lbl">pretty red table</a></td>
<td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove"></span></a></td>
<td class="col-md-6"></td></tr>
```

The golden `specs/change-stream/diffs/rows-select.nxcs` comes from the reference producer, which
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
field `0` is `class`, and both strings already exist, so the batch is 23 cells:

```text
5343584e 1 0 0 0 2 17      header: magic, version 1, no reset, producer, epoch 0, sequence 2, 23 cells
ffffffff 0                 strings: none
0                          types: none
0                          templates: none
2                          two ops
  4 13 0 5 12              SET node 19, field 0, string 18 ("")
  4 23 0 5 1b              SET node 35, field 0, string 27 ("danger")
0                          freed strings: none
```

The selection change is two `SET` ops in document order and no DOM diff. The DOM applier turns
each one into a single `setAttribute` through the setter it built when the `tr` type arrived.

**With a template**, a row costs one op. The hand-built golden `hand/instance-rows.nxcs` sends a
`RowView` template once: a `tr` root with a `class` value hole, the `td` that holds `row.id`
through an items hole, the `a` that holds `row.label` through an items hole, and the static cells
around them. Then it adds each row with

```text
INSTANCE base, template 0, ["", 1, "pretty red table"]
LIST_SPLICE tbody content, position, 0, [node base, ...]
```

Only the three tnodes that are the root or hold a hole get ids (`base` to `base + 2`). The DOM
applier builds the row's static structure once and clones it for each `INSTANCE`.

## Why the format is this way

### Nodes and inline records

A value of an element, external-component or authored-component type is a **node**, and so is any
record that holds a node at any depth. Every other record is **inline**: it is written in full
wherever it appears, and it never contains a node.

Nodes are what a host must address: an element it keeps a DOM node for, or a component it renders.
Giving them ids lets one `SET` change one attribute of one element. Data records such as `RowData`
have no identity on the host and are small, so ids would cost a table entry and an op per record
while saving nothing. The rule depends only on the value and the schema, so two producers give the
same answer. The reference producer applies it to the value itself: a record that holds a node at
any depth is a node, even when its declared type would allow an inline value.

### Ids

Ids are plain u32 cells, never pointers or offsets, so a batch means the same thing in another
process or across a socket.

- **Nodes.** A new node takes the lowest free id, and an `INSTANCE` takes the lowest run of free
  ids that fits. An id freed in a batch becomes free from the next batch, so within one batch an id
  always names one node.
- **Strings, types and templates.** These are numbered from `0` in order of first use as the
  encoder writes the ops: depth-first and left to right, with a type after the types it names and
  its strings in entry order. They are never reused within a session.
- **Handler tokens.** Each is unique within a session and never reused. A handler keeps its token
  while it stays in the value; if it leaves and comes back, it gets a new token, so a late dispatch
  for the old one is stale.

Together these rules make streams deterministic: the same program and the same inputs write the
same bytes. That is what lets the goldens be compared byte for byte, and lets a reset replay a
session exactly.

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
- handlers are numbered by order of first appearance.

The `refused/` goldens hold batches that every host must refuse, each after a prefix it applies,
with the refusal's kind: structural (the decoder refuses it) or semantic (it decodes, and the mirror
refuses it). Both mirrors run them and must stay unchanged.

`NX_UPDATE_CORPUS=1 cargo test -p nx-change-stream --test goldens` regenerates the goldens. Run it
on its own: the test that checks the committed goldens reads the same files.
