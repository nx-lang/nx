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
| `hand/` | Hand-built streams for what a positional diff never writes: `INSTANCE` with the `RowView` template, `LIST_MOVE`, open records (one with an entry named `__proto__`), string frees, type extension, reset, U+FEFF and astral strings, i64 and small-int edges, node ids and a handler token that escape the packed cells' 28 bits, NaN, `-0.0`, a widened `float32`, every schema kind, namespaces, and realized items (realized, replaced, re-indexed, released, an id reused, and a reset with items realized). |
| `dispatch/` | Dispatch batches, with the epoch, sequence and dispatches each encodes, one of them for a token that escapes. |
| `runtime/<program>/` | Session scripts over conformance corpus programs, with the batches the Rust runtime's session writes for each and what a mirror reads after each step. See [Session scripts](#session-scripts). |
| `identity/` | One `<program>.json` for each program with session scripts: the identity paths and the reload paths of the session's component instances, with their state, after each script's start and after each step that changed them. See [Identity records](#identity-records). |
| `render-once/` | One `<program>.json` for each conformance corpus program: the rendered value, the fuel and the meter report of `render_once` for every function entrypoint. A lifecycle's start is in its session script, not here. See [Meter reports](#meter-reports). |
| `refused/` | Batches every host must refuse, one per refusal the mirrors implement: string section, header, op, value and static errors (packed op words and tag cells with an unknown code, reserved bits set, an escape that was not needed or an int that should be small, at the small-int edges too), and sequence, epoch, liveness, ownership, schema and template errors, the realized-item refusals (an element that is not live or not an element, a field out of range, an id realized elsewhere, an index or release of an id not realized, a `FREE` of an element with realized items or of an ancestor of one, leaked content, an item op in a reset batch), and dispatch batches the producer refuses. |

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

An entry whose stream realizes items also has `items`: for each batch, the realized items the
mirror holds after it, in ascending id, each as
`{"item": 0, "element": "List", "field": "ItemTemplate", "index": 2, "content": {...}}`. Handler
tokens in item contents are numbered after the root's.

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

A second script of the same root has a name of its own after the root, as
`main.nx--Labeled.undo-flush.json`: the runner takes the program, the module and the root from the
script, not from its file name.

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
| `options` | The session options that differ from the defaults, by the names the limits have in diagnostics: `maxFuel`, `maxInstanceDepth`, `maxLiveNodes`, `maxLiveItems`, `maxBatchCells`, `maxCallDepth`, `maxComponentDepth`, `maxRangeLength`, `maxStackBytes`, `maxInputSize`. One more key is test-only, for the runners alone and no option of a session: `foldBounds`, an object that lowers the per-slot bounds of folded placements (`levels`, `levelCells`, `levelComputations`, each optional), so that a script reaches a chain past one. |
| `steps` | What the host does after the start, in order. |
| `census` | Optional. Counts of the session's live tree after the start, which a runner checks against its session's census; a count left out is not checked. |

A step is an object with one member, the step, and optionally `census`, checked as the script's is
once the step is over. A census names its counts by kind: `root`, `realized` (realized items),
`components` (component instances, of components that declare state), `placements` (the
placement slots kept, of components that declare none: a stateless root, descriptors in data, the
declarations on a cycle or whose fold walk ends at an own part with too many computations, and a
placement kept at a per-slot bound), `instances` (template instances), `blocks`, `rows`, `slots`
(the sum of those seven), `folded` (folded placements: the levels the slots hold, which are no
slots), `held` (held positions: the constructions held directly at a block position, a level's
among them), `valueEntries` (holes marked scalar, held by their instances), `propCells` (the prop
computations of components, placements and levels) and `aliases` (alias props, which have no
computation).
The counts are the ones the scenarios of the reactive runtime's lean live tree state, written by hand.

| Step | Meaning |
| --- | --- |
| `{ "setArguments": { ... } }` | Give the root new arguments, by name. |
| `{ "setEnvironment": { ... } }` | Give new root environment values, by name. |
| `{ "dispatch": [{ "handler": k, "action": ... }] }` | Dispatch one batch. Each dispatch names its handler by `k`: the `k`-th handler value, from `0`, in the value the mirror holds when the step runs, in document order (pre-order, a node's fields ascending, list items in order). Its action is in the tagged form above. |
| `{ "flush": true }` | Flush the session. |
| `{ "reset": true }` | Reset the session. |
| `{ "realizeItem": { "element": k, "template": "ItemTemplate", "items": "ItemsSource", "index": i, "item": "Item", "indexParam": "Index" } }` | Realize the item at `index` of an element's list. The element is the `k`-th node, from `0`, that has the `template` field, in document order in the value the mirror holds: the root first, then each realized item's content in ascending item id. `indexParam` may be left out. |
| `{ "releaseItem": n }` | Release the item the `n`-th `realizeItem` step that realized a new item returned, from `0`. A step that failed or returned an item already realized is not counted. |
| `{ "reload": "rows.v2" }`, `{ "reload": { "program": "rows.v2", "resetAll": true } }` | Reload the session with another corpus program, linked from the module of the same identity. `resetAll` starts every component instance over. |
| `{ "undoFlush": true }` | Undo the session's last successful flush, reset or reload. A script with such a step starts its session with `keep_undo`. |

A dispatch may name its handler by `"token": n` in place of `"handler": k`, to send a token the
output does not hold. A dispatch step with `"epoch": "before"` beside `dispatch` sends its batch
in the epoch before the session's, as a host that has not applied a reload batch does.

`<script>.expected.json` holds a `start` entry and one entry of `steps` for each step. An entry
whose `batch` is `true` wrote the next batch of the `.nxcs` file, and its `value` is the tagged
value a mirror reads once that batch is applied. It also records `liveNodes`, the nodes the output
holds, `liveItems`, the rows and leaf items it holds, and `fuel`, the costed events of the call:
the build for `start`, and for a flush the computations it ran, and `meter`, the call's [meter report](#meter-reports). An entry whose `batch`
is `false` wrote nothing:

| Step | What its entry records |
| --- | --- |
| `setArguments`, `setEnvironment` | Nothing more, or `failure` when the values were refused. |
| `dispatch` | `effects`, each the emitting `component` and its `action`, and `stale`, how many dispatches named a token the session does not hold. Or `failure`. |
| `flush` | `"batch": false` alone when nothing changed. A flush that failed records `failure` and `discarded`, the inputs since the last flush that the failure dropped: `{ "dispatch": sequence }`, `"setArguments"` or `"setEnvironment"`. |
| `reset` | As a flush that wrote a batch; the mirror starts again from it. |
| `realizeItem` | `item`, the realized item's id, and `new`, whether the step realized it. Or `failure`, which changes nothing. |
| `releaseItem` | Nothing more. |
| `reload` | As a reset, with `report`, the reload report: `all`, and `changed`, `below` and `unmatched`, each entry a `component`, its `module` and its written `path`. Or `failure`, which changes nothing. |
| `undoFlush` | `discarded`, the inputs that are gone with the undone call, in the form a failed flush records them. Or `failure` when the session has nothing to undo. |

Every entry of `steps` also records `nextDispatchSequence`, the sequence number the session's
next dispatch batch must carry once the step is over. A dispatch that was taken spends one whether
its handlers ran or failed, a failed flush and an undone flush give none back, and an undone reset
gives back the number the session had before the reset. A suite compares it after every step: a
runner that sends each dispatch with the number its own session asks for would otherwise agree
with itself.

An `undoFlush` step that undid a batch also marks the entry of the step that wrote it with
`"undone": true`. The batch stays in the `.nxcs` file, and the entry's `value` is what a mirror
reads with it applied; but a host does not keep an undone batch, so a suite that replays the file
applies it to a copy of its mirror, or leaves it out, and goes on from the mirror it had before.

The entry of a flush or reset also records `items` when the mirror holds realized items: each
one's `item` id, the `element` type and `field` it is realized under, its `index`, and its
`content` as a tagged value. A flush records `itemFailures` when realized items failed in it: each
`item` and its `failure`. The `discarded` inputs of a failed flush name a realization as
`{ "realizeItem": id }` and a release as `{ "releaseItem": id }`.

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
component, a bound emit, new arguments and environment values, a refused argument, a reset);
`rows` `Page.deferred-fuel` updates rows whose ids read the same after it and fails flushes under
`maxFuel`, which pins the fuel of a run a runtime may charge without making. The
scripts of `realized-items` realize and release items of templated lists. The scripts of
`lean-live-tree` cover the lean live tree and check its census: the `RowView` rows page through a
selection, an update, a swap, a removal and a clear (`Rows`), a stateful counter under a stateless
card whose title changes (`Cards`, and `Cards.reload` through a reload with `lean-live-tree.v2`), a
component that gains state and one that loses it across that reload (`Changing.reload`), alias props
and value entries kept across a reload and its undo (`Forwarded.undo-reload`), a stateless
component that renders itself and the same with an unread state field, which end at
`maxComponentDepth` alike (`tree`, `statefulTree`), a stamped stateless component (`Stamped`), a
held construction under a changing provide (`Provided`), a spread and an alias-marked prop on one
tnode (`Spread`), an expanded placement dropped with its branch (`Shown`), and a `maxFuel` that stops
a flush inside a value entry's calls (`Spelled.fuel-10`). The scripts of `lean-live-tree-cases`
pin the cases the fold is most exposed in: keyed rows of three levels, with an alias through each,
a default and a handler at each, picked, swapped, removed, cleared and refilled (`Deep`), an outer
level's prop write that leaves an inner level's exact read as it was (`Deferring`), divisions by
zero in a flush inside an inner level's prop, a default, a block end's condition and an outer
level's prop, each rolled back (`Failing`), one declaration folded in HTML and inside an `svg`
(`Namespaced`) and placed outside a provide, under one and under two, alone, in a chain and through
a level whose body is a provide (`Placing`), a leaf in a list sink whose item goes through every end
kind and back (`Sinking`), branches exchanged in one flush between chains of different ends
(`Exchanging`), a descriptor in data whose prop holds markup and one replaced by another
(`Described`), a chain's fragment compared with `==` and held as a state default (`Compared`), and
chains in keyed rows that the reload to `lean-live-tree-cases.v2` splits (a level between two
gains state) and joins (a stateful end loses it), with the reload undone (`Splitting.reload`).
`Deep`, `Sinking`, `Exchanging` and `Splitting.reload` also run under lowered fold bounds
(`.fold-levels-1`, `.fold-comps-4`, `.fold-cells-1`), so a kept outer slot over a folded chain
meets prop writes, row moves, branch switches, drops and a reload. The scripts of `leaf-listed-body`
replace a leaf's one item with a placement whose body is a `for` block, with one row and with two
and back: beside a static sibling (`Picked`), as an element's only child and among an external
component's children, beside an `if` block that does the same (`Shapes`); with one row the
replacement is one `LIST_SET` whose value is the row's node. The scripts of
`hot-reload` reload the session with `hot-reload.v2`, one root for each kind of edit, and undo a
flush, a reset and a reload. The three scripts of `environment-reuse` set root environment values
under kept derived results: one a kept default read, to a value that leaves the default as it
was, which evaluates the default again and runs no hole that used it (`toned`), one it read on
no branch, and one it reads beneath a provide of the root's own. The 25 scripts of
`session-audit` are the programs of the `nx-api` session tests that no other program held: keyed
rows that are appended to, swapped, rotated, reversed and given a repeated key, a flush that
reaches a limit, a token the session never gave, markup and handlers placed under overrides
computed from state, top-level values that hold markup or a handler, and root values set under
them. The others tap each handler of their output once, then one twice before a flush.

The output limits `maxLiveNodes` and `maxLiveItems` are checked as the engine counts, and a script
records only which limit a failed step reached, not where. Two kinds of file pin where:

- **Peak pairs.** `session-updates/main.nx--Toggle.peak-live-nodes.json` flips `Toggle`'s branch,
  a flush that builds the new side's counter before it drops the old one's, under the
  `maxLiveNodes` the runner measured as that flush's peak, and succeeds;
  `main.nx--Toggle.below-peak-live-nodes.json` runs it at the peak less one and fails at the
  flush. `peak-live-items` and `below-peak-live-items` are the same pair for `maxLiveItems`. The
  runner writes these scripts, with their options, when it regenerates.
- **Limit probes.** `probes/<program>.json`, for `rows`, `session-updates` and `realized-items`,
  names one script of the program and, for each of `maxFuel`, `maxLiveNodes` and `maxLiveItems`,
  sweeps every value from `0` up to the least under which every call gives what it gives under
  the defaults. It lists each value at which an outcome changes, with the outcome of every call,
  the start first: `ok`, or the failure's code with `:` and the limit's name. A value not listed
  gives what the listed value below it gives. `crossed` holds the same kind of sweep with other
  limits fixed (`fixed`, the limit swept in `swept`, its changes in `changes`), which pins where
  a count rises among the fuel's charges and against the other count: `maxFuel` under each value
  of a live limit under which the start fails, and under both live limits at one below the least
  the start passes; and `maxLiveItems` under each value of `maxLiveNodes` below the least under
  which every call gives what it gives under the defaults. `the_limit_probes_are_recorded` in
  `tests/session_scripts.rs` writes them with `NX_UPDATE_CORPUS=1` and compares them otherwise;
  every runtime that implements a session replays them, the TypeScript one through every
  step it runs (see below).

After every flush and reset the runner also checks the session against its rebuild model: a mirror
of `Session::rebuild`, the first batch of a session started from the same arguments, environment
and state, must read what the session's mirror reads. The rebuild realizes the same items again
by their element's path, and reads the same realized items, with a failed item as `empty`.

`cargo test -p nx-ir-runtime --test session_scripts` runs every script and compares the session's
batches and the read-backs with these files byte for byte, and checks that `render_once` returns
what the mirror reads. The default build compares everything but the `meter` members, and a build
with `--features metered` compares those too. `@nx-lang/value-stream`'s tests apply each `.nxcs`
file to the JavaScript mirror and compare its read-backs with the same expectations. After an
intended change to the engine, regenerate with the metered build, which alone can write the
reports, and review the diff:

```sh
NX_UPDATE_CORPUS=1 cargo test -p nx-ir-runtime --features metered --test session_scripts
NX_UPDATE_CORPUS=1 cargo test -p nx-ir-runtime --features metered --lib every_corpus_root
```

The second command writes `render-once/`.

The TypeScript runtime runs both. `runtime/typescript/test/render-once.test.mjs` renders every
entry of `render-once/` with `renderOnce` of `@nx-lang/ir-runtime/session/metered` and compares the
value, the fuel and the meter report, or the failure, with the record; and for every script here it
applies the script's options, arguments and environment and compares the first batch's bytes, the
mirror's value, the fuel, the live nodes, the live items and the meter report with the script's
`start`. A difference fails the test,
naming the program, the entry or script, and the first differing byte, site or path, so a record
or script regenerated for a change to the Rust engine fails there until the TypeScript engine
makes the same change. The runner writes no golden.

`runtime/typescript/test/session-scripts.test.mjs` then runs the steps, through `startSession` of
the metered entry: after every step it compares what the script records for it, the batch's bytes,
the mirror's value, the fuel, the live nodes, the live items and the meter report, a dispatch's
effects and stale tokens, or the failure and the inputs a failed flush discarded. After every
failed step it also compares the session's state with what a failed call must leave: the state
after the last flush, with the inbound sequence kept, after a failed flush or reset; the state
before the step otherwise, with the inbound sequence one higher after a dispatch whose handler
failed. It runs every script three times, on the metered bundle, on the guarded bundle, and with
its dispatches sent in process through `dispatchActions`, and replays every sweep of the limit
probes through the steps. After every undo it compares the session's state with the state it
held before the undone call, and after every reload it compares the batch, the fuel and the
report with Rust's. Every script runs to its end: no runtime cuts a step.

### The stress replay

The scripts above are written by hand. The Rust stress test
(`crates/nx-ir-runtime/tests/session_stress.rs`) drives every script's root through random taps,
flushes, resets, argument and environment changes, realized and released items, tight limits and
undone flushes, and can write each run as one more script. Scripts with the same root
and inputs, the arguments their steps set included, would make the same runs, so only the first of
them by name makes any:

```sh
NX_SESSION_STRESS_EMIT=/tmp/stress \
  cargo test -p nx-ir-runtime --features metered --test session_stress
NX_SESSION_STRESS_DIR=/tmp/stress node runtime/typescript/test/session-stress.test.mjs
```

`NX_SESSION_STRESS_EMIT=<dir>` writes every run under `<dir>/<program>/` as
`<module>--<root>.seed-<seed>.json`, with the `.nxcs` file and the `.expected.json` file the script
runner records for it; the `metered` build records the meter reports too. A tap names its token,
since the run picked it from the mirror it held; an item names its element among the mirror's; and
a call the run tried and the session refused is a step that fails. The script's session must end
holding what the run's session holds, or the Rust test fails. The runs keep their reloads, with
inputs pending and undone, and the TypeScript replay compares them as every other step.
`NX_SESSION_STRESS_NO_RELOAD` leaves the reloads out of the runs, for local use only;
`NX_SESSION_STRESS_SEEDS`, `NX_SESSION_STRESS_ITERATIONS`, `NX_SESSION_STRESS_BASE_SEED` and
`NX_SESSION_STRESS_SEED` choose the runs as they do without it. The files are written to be
replayed and thrown away: none is committed.

`runtime/typescript/test/session-stress.test.mjs` replays the directory `NX_SESSION_STRESS_DIR`
names, each script as `session-scripts.test.mjs` runs one: three times, every batch byte for byte,
with the state the session holds after every failed step and after every undo. With no directory
named it has nothing to replay and says so; a directory with no script fails. `NX_SCRIPT_ONLY`
keeps the scripts whose name holds it, and `NX_SESSION_STRESS_SHARD=<i>/<n>` every `n`-th script
from the `i`-th. One difference is expected: the Rust runtime bounds its stack in bytes and the
TypeScript one does not (`docs/nx-ir-format.md`, *The stack*), so a script is replayed up to the
first step the Rust session failed naming `maxStackBytes`, and the run says how many were.

The pull request build writes the default four seeds of 40 steps for every root and replays them
(the `typescript` job of `.github/workflows/build.yml`), and the nightly run writes and replays the
seeds it ran (`.github/workflows/thorough.yml`), 25 seeds at a time, writing the next 25 while it
replays the ones before.

## Identity records

A session tells its component instances apart two ways, and `identity/<program>.json` records
both for every script of the program, so that two runtimes tell them apart alike. An *identity
path* says where an instance stands in the session's tree, in terms a second build of the same
output gives the same instance: a build that starts over carries state from one tree to the next
by it. A *reload path* says where an instance stands among the instances of its component, in
terms that hold across two programs: `Page#0/TodoList["a"]#0` is the first `TodoList` under the
keyed row `"a"` of the first `Page`.

A file is one object with a member for each script, by the script's file name without `.json`.
A script's value is a list of entries, the first for the session after its start (`"step": null`)
and one more for each step after which anything differs from the entry before, with the step's
number. An entry holds until the next one:

| Member | Meaning |
| --- | --- |
| `step` | `null` for the start, or the number of the step the entry is the state after. |
| `states` | For each component instance, its identity path written out, with its state values. The members are in the order of the paths' texts. |
| `instances` | Each component instance outside realized items, in tree order: its reload path written out, and its state values. |

An identity path is written as Rust's `{:?}` writes its steps, from the root down:
`Component(module, declaration)`, `Instance(module, template, node)`, `Hole(index)`,
`Node(module, node)` for a block, `Row(index)` or `Keyed(key)` for a row,
`Item { index, data, ordinal, creator }` for an item of a value hole, and
`Realized(node, field, key)` for a realized item. A state value and a key are written as a path
tells data apart: a string in quotes with Rust's escapes, an int in decimal, a float as `f` and
the hex digits of its bits, a list as its items each followed by `,` in brackets, and a record as
its type name and its fields, each `name=value,`, in braces.

`the_identity_paths_are_recorded` in `tests/session_scripts.rs` writes the files with
`NX_UPDATE_CORPUS=1` and compares them otherwise. The TypeScript session computes both paths over
its own tree (`session/identity.ts`), and `test/session-scripts.test.mjs` compares them with the
entry in force after the start and after every step it runs.

## Meter reports

A meter report says what one call of the engine ran, by source site, and what it wrote. It is the
same for the same images and inputs on every machine, so a change that makes an update run more
shows up as a diff of these files.

```json
{
  "sites": [
    { "module": "main.nx", "kind": "template", "template": 3, "instantiation": 4 },
    { "module": "main.nx", "kind": "hole", "template": 3, "hole": 0, "holeRun": 4 },
    { "module": "main.nx", "kind": "node", "node": 41, "holeRun": 1, "iteration": 4, "key": 4 },
    { "module": "main.nx", "kind": "component", "name": "Page", "component": 1, "handlerRun": 1 },
    { "module": "main.nx", "kind": "function", "name": "label", "call": 4 },
    { "module": "main.nx", "kind": "value", "name": "palette", "derivedRun": 1 }
  ],
  "flushes": [{ "ops": 6, "cells": 479 }]
}
```

| Site `kind` | Named by | Events counted there |
| --- | --- | --- |
| `template` | `template`, its index in the module's templates section | `instantiation` |
| `hole` | `template` and `hole`, the hole's index in it | `holeRun`, and `iteration` and `key` of a loop that is the hole's expression |
| `node` | `node`, the expression's index in the module | `holeRun` for a block (a branch, a loop body, a sequence element, a provide body or override, a component's or the root's body, an `envContent` node), `iteration`, `key` |
| `component` | `name` | `component` for each instance, `handlerRun`, and `iteration` and `key` of a loop in a state default |
| `function` | `name` | `call`, and `iteration` and `key` of a loop in the function |
| `value` | `name`, a top-level value, an environment default or an entry-module provide | `derivedRun` |

A site appears once, with a member for each event it counted. Sites are sorted by module in link
order, then kind in the order of the table, then index, hole and name. `flushes` has one entry for
each `start`, `flush` and `reset` that succeeded, with the op count and the cells of its batch, or
`0` and `0` for a flush that had nothing to write. A `dispatch` or a `set` call that succeeds adds
its site counts and no entry. A call that fails reports nothing: no site count and no entry.

`render-once/<program>.json` maps `module::entrypoint`, with `#case` for an entrypoint's case, to
`{ "value", "fuel", "meter" }`, or to `{ "failure" }` for a root `render_once` refuses: the
diagnostic's code, followed by `:` and the limit's name when it names a limit. `value` is the
tagged value, in the form above, that a mirror reads from the first batch of a session started
for the entry, which is the value `render_once` returns. It is recorded in the tagged form so that
a runtime with one kind of number can compare it: an int and a float stay apart there. The records
hold function entrypoints only. The runtime's tests also check that `render_once` reports the
sites `Session::start` does for the same root.

A number at a position that names no number type is written by its value (`docs/nx-value-stream.md`,
*Values*): `host-values` has the entrypoints `numberProperty`, `numberField`, `numberLiterals` and
`fieldLiterals`, which place `1`, `1.0`, `1.5`, `-0.0` and an integral float beyond `2^53` at an
element's property and at a field of type `object`, as arguments and as literals. `typedFields`
places a host's number at an `int` field: a fraction and a whole number beyond `2^53` (`2^53 + 2`,
`2^60`, `1e20`, `1e300`) stay the floats they are, and `-0.0`, `4.0` and `±2^53` are ints.
`squared` and `negated` place an int the program computed, within the range the runtimes share.
