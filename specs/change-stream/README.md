# Change stream goldens

Golden batches of the NX change stream (`docs/nx-change-stream.md`), which the Rust crate
`nx-change-stream` and the JavaScript package `@nx-lang/change-stream` must both read back to the
same values. Each directory holds an `expected.json` and one `<name>.nxcs` file per golden: the
golden's batches end to end, each a header whose cell count says where it ends. In a file name,
`/` is written `__` and `::` is written `--`.

| Directory | What it holds |
| --- | --- |
| `producer/<program>/` | A build stream for every function entrypoint result of the conformance corpus program (`specs/ir-conformance/<program>`), written by the reference producer from the program's schema. |
| `diffs/` | Positional diffs of value sequences: the rows page from the binary-runtime spike (create, select, update, swap, append, clear, id reuse), root kinds, an open-record node, SVG namespaces, type extension and a corpus program's component tree. Each entry records its `inputs`. |
| `hand/` | Hand-built streams for what a positional diff never writes: `INSTANCE` with the `RowView` template, `LIST_MOVE`, open records (one with an entry named `__proto__`), string frees, type extension, reset, U+FEFF and astral strings, i64 and small-int edges, node ids and a handler token that escape the packed cells' 28 bits, NaN, `-0.0`, a widened `float32`, every schema kind and namespaces. |
| `dispatch/` | Dispatch batches, with the epoch, sequence and dispatches each encodes, one of them for a token that escapes. |
| `refused/` | Batches every host must refuse, one per refusal the mirrors implement: string section, header, op, value and static errors (packed op words and tag cells with an unknown code, reserved bits set, an escape that was not needed or an int that should be small, at the small-int edges too), and sequence, epoch, liveness, ownership, schema and template errors, and dispatch batches the producer refuses. |

In `producer/`, `diffs/` and `hand/`, an entry's `values` is the tagged value the mirror reads back
after each batch. In the tagged form, ints are decimal strings and floats the 16 hex digits of
their bits, so large ints, NaN and `-0.0` compare exactly, and handler tokens are numbered by order
of first appearance:

| Value | Tagged form |
| --- | --- |
| empty | `{"empty": true}` |
| empty on an update record | `{"null": true}` |
| bool, int, float, string | `{"bool": true}`, `{"int": "-9"}`, `{"float": "3ff0000000000000"}`, `{"string": "a"}` |
| constant case | `{"case": "dark", "union": "ThemeMode"}` |
| list | `{"list": [...]}` |
| record, union case, component | `{"record": "Name", "fields": {...}}` |
| element | `{"element": "td", "ns": 0, "fields": {...}}` |
| open record | `{"open": {...}}` |
| handler | `{"handler": 0, "side": 0, "action": "Button.Tapped"}` |
| function | `{"function": {"module": "main.nx", "name": "f"}}` |

Fields read back by their occurrence and the element content rule, so an absent field is left out.
A refused entry's `kind` is `structural` (the decoder refuses the batch), `semantic` (the batch
decodes and the mirror refuses it) or `dispatch` (a dispatch batch, with no prefix, that the
dispatch decoder refuses). Its file holds a prefix of batches that apply, whose read-backs
are its `values`, then the refused batch from byte `refusedAt`. Both mirrors must refuse that batch
and stay unchanged.

A dispatch entry's `dispatches` hold each token and action value in the host-value form:
`{"record": 3, "fields": [[0, {"string": "a"}]]}`, `{"open": [["key", {...}]]}`,
`{"case": [type, index]}`, and the scalar, list and empty forms above.

`cargo test -p nx-change-stream --test goldens` rebuilds every golden and compares it with these
files, and checks that each committed batch decodes and encodes to the same bytes. After an
intended change, regenerate them and review the diff:

```sh
NX_UPDATE_CORPUS=1 cargo test -p nx-change-stream --test goldens
```
