# Value stream goldens

Golden batches of the NX value stream (`docs/nx-value-stream.md`), which the Rust crate
`nx-value-stream` and the JavaScript package `@nx-lang/value-stream` must both read back to the
same values. Each directory holds an `expected.json` and one `<name>.nxcs` file per golden: the
golden's batches end to end, each a header whose cell count says where it ends. In a file name,
`/` is written `__` and `::` is written `--`.

| Directory | What it holds |
| --- | --- |
| `producer/<program>/` | A build stream for every function entrypoint result of the conformance corpus program (`specs/ir-conformance/<program>`), written by the reference producer from the program's schema. |
| `diffs/` | Positional diffs of value sequences: the rows page from the binary-runtime spike (create, select, update, swap, append, clear, id reuse), root kinds, an open-record node, SVG namespaces, type extension and a corpus program's component tree. Each entry records its `inputs`. |
| `hand/` | Hand-built streams for what a positional diff never writes: `INSTANCE` with the `RowView` template, `LIST_MOVE`, open records (one with an entry named `__proto__`), string frees, type extension, reset, U+FEFF and astral strings, i64 and small-int edges, node ids and a handler token that escape the packed cells' 28 bits, NaN, `-0.0`, a widened `float32`, every schema kind and namespaces. |
| `dispatch/` | Dispatch batches, with the epoch, sequence and dispatches each encodes, one of them for a token that escapes. |
| `runtime/<program>/` | Session scripts over conformance corpus programs, with the batches the Rust runtime's session writes for each and what a mirror reads after each step. See [Session scripts](#session-scripts). |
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

`cargo test -p nx-value-stream --test goldens` rebuilds every golden and compares it with these
files, and checks that each committed batch decodes and encodes to the same bytes. After an
intended change, regenerate them and review the diff:

```sh
NX_UPDATE_CORPUS=1 cargo test -p nx-value-stream --test goldens
```

## Session scripts

A session script drives the runtime's template engine (`Session` of `nx-ir-runtime`) over a
conformance corpus program, and the files beside it pin what the session writes. A script holds no
token, node id or string id, so any runtime that implements the session can run it. Each script is
three files in `runtime/<program>/`, named for the module and the root, `/` written `__`:

| File | What it holds |
| --- | --- |
| `<module>--<root>.json` | The script. |
| `<module>--<root>.nxcs` | The batches the session writes, end to end. |
| `<module>--<root>.expected.json` | What is recorded for the start and for each step. |

A script is one JSON object:

```json
{
  "program": "rows",
  "module": "main.nx",
  "root": "Page",
  "arguments": { "count": 4 },
  "environment": {},
  "options": { "maxFuel": 100000 },
  "steps": []
}
```

| Member | Meaning |
| --- | --- |
| `program` | The corpus program, a directory of `specs/ir-conformance`. |
| `module` | The identity of the program's module that is linked as the entry. |
| `root` | A function or component entrypoint of that module. |
| `arguments` | The root's arguments by name, as canonical NX values. |
| `environment` | The root environment values by name, as canonical NX values. |
| `options` | The session options that differ from the defaults, by the names the limits have in diagnostics: `maxFuel`, `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells`, `maxCallDepth`, `maxComponentDepth`, `maxRangeLength`, `maxStackBytes`, `maxInputSize`. |
| `steps` | What the host does after the start, in order. |

A step is an object with one member:

| Step | Meaning |
| --- | --- |
| `{ "setArguments": { ... } }` | Give the root new arguments, by name. |
| `{ "setEnvironment": { ... } }` | Give new root environment values, by name. |
| `{ "dispatch": [{ "handler": k, "action": ... }] }` | Dispatch one batch. Each dispatch names its handler by `k`: the `k`-th handler value, from `0`, in the value the mirror holds when the step runs, in document order (pre-order, a node's fields ascending, list items in order). Its action is in the tagged form above. |
| `{ "flush": true }` | Flush the session. |
| `{ "reset": true }` | Reset the session. |

A dispatch may name its handler by `"token": n` in place of `"handler": k`, to send a token the
output does not hold.

`<script>.expected.json` holds a `start` entry and one entry of `steps` for each step. An entry
whose `batch` is `true` wrote the next batch of the `.nxcs` file, and its `value` is the tagged
value a mirror reads once that batch is applied. It also records `liveNodes`, the nodes the output
holds, and `fuel`, the costed events of the call: the build for `start`, and for a flush the
computations it ran. An entry whose `batch` is `false` wrote nothing:

| Step | What its entry records |
| --- | --- |
| `setArguments`, `setEnvironment` | Nothing more, or `failure` when the values were refused. |
| `dispatch` | `effects`, each the emitting `component` and its `action`, and `stale`, how many dispatches named a token the session does not hold. Or `failure`. |
| `flush` | `"batch": false` alone when nothing changed. A flush that failed records `failure` and `discarded`, the inputs since the last flush that the failure dropped: `{ "dispatch": sequence }`, `"setArguments"` or `"setEnvironment"`. |
| `reset` | As a flush that wrote a batch; the mirror starts again from it. |

A `failure` is the diagnostic's `code` and, for a resource limit, the `limit` it names. A start
that fails records `"batch": false` and `failure`, and its `.nxcs` file is empty.

Every component lifecycle of the conformance corpus has a script whose root is the component and
whose arguments are the lifecycle's props, and a few function roots have one: the rows pages,
roots that place authored components, and `session-updates` `sized` and `localized`, which are
written by hand because they take an argument. A script's steps are written by hand, and the runner keeps them when
the corpus is regenerated: a lifecycle's batches name the handlers of one component's own render
and a session's the handlers of the whole output, so they do not convert. The scripts of
`session-updates` and `rows` exercise each kind of update (a branch that switches, rows added,
dropped and moved by key and by position, an override computed from state, data that holds a
component, a bound emit, new arguments and environment values, a refused argument, a reset); the
others tap each handler of their output once, then one twice before a flush.

After every flush and reset the runner also checks the session against its rebuild model: a mirror
of `Session::rebuild`, the first batch of a session started from the same arguments, environment
and state, must read what the session's mirror reads.

`cargo test -p nx-ir-runtime --test session_scripts` runs every script and compares the session's
batches and the read-backs with these files byte for byte, and checks that `render_once` returns
what the mirror reads. `@nx-lang/value-stream`'s tests apply each `.nxcs` file to the JavaScript
mirror and compare its read-backs with the same expectations. After an intended change to the
engine, regenerate and review the diff:

```sh
NX_UPDATE_CORPUS=1 cargo test -p nx-ir-runtime --test session_scripts
```
