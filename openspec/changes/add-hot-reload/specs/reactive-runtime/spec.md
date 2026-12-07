## ADDED Requirements

### Requirement: A session reloads a new program and writes a reset batch
`Session::reload(program, options)` SHALL swap a new program into a live session. It SHALL build the
root of the same name in the new program's entry module from the session's root arguments, root
environment values and component state as they stand, the inputs not yet flushed included, with
each component instance's state carried as "A reload keeps a component's state when its state
declaration is unchanged" states, or with no state carried when the options ask to reset all. It
SHALL return a reset batch in the next epoch, with sequence `0` and new node, type, template,
string and token ids from `0`, built with stream and handler tables that hold only what the new
output uses, and a report that names, in tree order and by reload path written out, every instance
that started over: in `changed`, matched instances whose state declaration changed; in `below`,
instances that started over only because an instance above them did; in `unmatched`, old instances
that held state and that no new instance took; and `all` when every instance was reset. After a reload
the session SHALL have no input to flush, its dispatch sequence SHALL be `0`, and its next batch
SHALL follow the reload batch. A reload SHALL release every realized item and discard its state,
the reload batch SHALL hold no realized-item op, and realized item ids SHALL start again from `0`,
as for a reset. A dispatch batch from the epoch before the reload SHALL run nothing and report all
its tokens stale. The root arguments and root environment values SHALL be checked against the new
program as `start` checks them.

#### Scenario: A label edit keeps the count
- **WHEN** a session's `Counter` holds `count` equal to `3`, and the host reloads a program whose
  only change is the counter's label text
- **THEN** a fresh mirror that applies the reload batch SHALL read the new label with `count` equal
  to `3`, the batch SHALL have the reset flag, sequence `0` and the next epoch, and the report SHALL
  name no instance

#### Scenario: A reload takes the inputs that were not flushed
- **WHEN** a host dispatches a tap that takes a `Counter` from `3` to `4` and reloads with no flush
  between
- **THEN** the reload batch SHALL show `count` equal to `4`, and the next `flush` SHALL return no
  batch

#### Scenario: A token from before the reload is stale
- **WHEN** a host reloads and then sends a dispatch batch of the epoch before the reload
- **THEN** the dispatch SHALL run no handler and SHALL report its tokens stale

#### Scenario: A reload releases the realized items
- **WHEN** a session with two realized items is reloaded
- **THEN** the reload batch SHALL hold no realized-item op, and the next item realized SHALL get id
  `0`

#### Scenario: A reload frees the old program's tables
- **WHEN** a session whose output uses 200 element types is reloaded with a program whose output
  uses 3
- **THEN** the reload batch SHALL send 3 types, and the session's stream tables SHALL hold no type
  of the old program

### Requirement: A reload keeps a component's state when its state declaration is unchanged
A reload SHALL match each component instance of the new build to at most one instance of the old
tree by its *reload path*: from the root, one step for each component instance that encloses it and
one for itself, each step holding the component's module identity and declared name, the key of the
nearest keyed `for` row between the enclosing instance and this one when there is one, and the
number of instances of the same component with the same key that come before it under the same
enclosing instance, in tree order. Elements, blocks and unkeyed rows between two instances SHALL NOT
be part of the path. A matched instance SHALL keep its whole state when its component's state
declaration is unchanged: the same field names, each with the same declared type, where a type is the
same when it resolves to the same qualified names and every declaration it names is unchanged in
turn. The order of the fields SHALL NOT matter: kept values SHALL be placed by name. Otherwise, or
when its state holds a function, handler or component descriptor, the instance SHALL start from its
initial state, and so SHALL every component instance below it, whatever their own declarations. An
instance with no match SHALL start from its initial state. Every other instance SHALL keep its
state. With the reset-all option, every instance SHALL start from its initial state.

#### Scenario: An unchanged component keeps its state beside a changed one
- **WHEN** a page holds a `Counter` at `3` and a `Form` with typed text, and the program is reloaded
  with a `Form` that adds a `touched` state field
- **THEN** the `Counter` SHALL hold `3`, the `Form` SHALL hold its initial state, and the report
  SHALL name the `Form` in `changed`

#### Scenario: A reset parent resets its children
- **WHEN** a `Wizard` with a state field `step` places a `Question` component holding an answer, and
  the program is reloaded with a `Wizard` that adds a state field and an unchanged `Question`
- **THEN** both SHALL hold their initial state, and the report SHALL name the `Wizard` in `changed`
  and the `Question` in `below`

#### Scenario: A state field retyped
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program whose `count` field is
  a `string` initialized to `""`
- **THEN** the instance SHALL hold `count` equal to `""`

#### Scenario: Reordered fields keep their values
- **WHEN** a component with state fields `a` and `b` is reloaded with a program that declares them as
  `b` and `a`, with the same types
- **THEN** the instance SHALL keep both values, each under its name

#### Scenario: A component renamed
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that renames the
  component to `Tally`
- **THEN** the `Tally` instance SHALL hold its initial state, and the report SHALL name the old
  `Counter` instance in `unmatched`

#### Scenario: A wrapped component keeps its state
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that wraps it in a new
  element inside the same parent component
- **THEN** the instance SHALL hold `count` equal to `3`

#### Scenario: Keyed rows keep their state after a move
- **WHEN** a list of `Row` components keyed by id holds state in each row, the rows are reordered,
  and the program is reloaded with a label change
- **THEN** each row SHALL hold the state of the row with its key

#### Scenario: Reset all
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with the same program and the reset-all
  option
- **THEN** the instance SHALL hold its initial state, and the report SHALL say `all`

### Requirement: A failed reload changes nothing
A failed reload SHALL report the runtime's diagnostics and SHALL leave the session exactly as it
was: its program, tree, tables, marks, journal, pending inputs, realized items, epoch, dispatch
sequence and what `undo_flush` would undo. A reload fails when the new program fails to build its
root, refuses the root arguments or root environment values, reaches a limit, has its batch refused,
or panics. A failed reload SHALL discard no input.

#### Scenario: A program that fails to render
- **WHEN** a host with a dispatch not yet flushed reloads a program whose root fails with a division
  diagnostic
- **THEN** `reload` SHALL return that diagnostic, and the next `flush` SHALL return the batch the
  dispatch gives under the old program

#### Scenario: A panic in a reload
- **WHEN** a reload panics after the new build has written to its tables
- **THEN** the session SHALL equal a clone taken before the reload, and a later flush SHALL match the
  rebuild model

### Requirement: A session undoes its last flush
`Session::undo_flush()` SHALL leave the session as it would be had its last successful `flush`,
`reset` or `reload` failed. After a `flush` or `reset`, the session SHALL hold what it held after the
successful flush before it: the live tree, the records, the kept results, the revision counter, the
batch sequence, the stream tables, the string counts, tokens and held handlers, the realized items,
the item failures of that flush and the source cells, with no mark. Every input since that earlier
flush SHALL be discarded and returned in order, as a failed flush lists them. After a `reload`, the
session SHALL hold exactly what it held before the reload, its program and pending inputs included,
and SHALL return the inputs taken since the reload as discarded. The dispatch sequence and the epoch
SHALL be restored only when a `reset` or `reload` is undone, to what they were before it. The host
SHALL NOT have applied the undone batch; the next batch SHALL carry the sequence the undone one
carried, and every id in it SHALL be valid for a host that applied the batches before the undone
one. A `flush` that had no input SHALL NOT count as a flush to undo, and a failed call SHALL NOT
change what can be undone. One flush SHALL be undoable: with nothing to undo, after `start` or after
an undo, `undo_flush` SHALL fail with `nx-session-undo` and change nothing. An undo SHALL copy no
stream, handler or token table.

#### Scenario: The player undoes a too-deep event
- **WHEN** a host dispatches a tap, flushes, refuses the batch without applying it, and calls
  `undo_flush`
- **THEN** `undo_flush` SHALL return that dispatch batch's sequence number as discarded, the state the
  tap changed SHALL hold its earlier value, and the next flush SHALL return no batch
- **AND** a later dispatch of a token the host read before SHALL run, and its flush's batch SHALL
  carry the refused batch's sequence number

#### Scenario: An undone flush drops the realized items it wrote
- **WHEN** a host realizes item `4`, flushes, and calls `undo_flush`
- **THEN** item `4` SHALL be listed as discarded, the session SHALL hold no realized item `4`, and
  the tables SHALL equal a clone's taken before the realize

#### Scenario: An undone reload brings back the old program
- **WHEN** a host reloads a session, refuses the reload batch, and calls `undo_flush`
- **THEN** the session's program, epoch and tokens SHALL be those before the reload, and a dispatch
  of a token from before the reload SHALL run

#### Scenario: One level only
- **WHEN** a host calls `undo_flush` twice after one flush
- **THEN** the second call SHALL fail with `nx-session-undo` and the session SHALL be as the first
  left it

#### Scenario: Undo after a failed flush
- **WHEN** a flush succeeds, a dispatch follows, the next flush fails, and the host calls
  `undo_flush`
- **THEN** the session SHALL hold what it held before the successful flush, and SHALL list as
  discarded the inputs before that flush, the failed flush having listed the dispatch after it

### Requirement: The rebuild model follows reloads and undone flushes
The rebuild model SHALL follow a `reload` step by carrying its state for each identity path through
reload paths and the rule of "A reload keeps a component's state when its state declaration is
unchanged", subtree resets and the reset-all option included, taking the new program, dropping its
realized items and building again; and an `undoFlush`
step by going back to the source cells, state and realized items it held after the build before its
last one. Each step's mirror SHALL be compared with the model's build, as for the other steps.

#### Scenario: A reload matches the model
- **WHEN** a script dispatches three taps, flushes, reloads a twin program whose parent component
  adds a state field, and dispatches once more
- **THEN** after each step, the session's mirror SHALL read the value of the model's build

## MODIFIED Requirements

### Requirement: A session changes only through inputs, and writes one batch per flush
A session SHALL take five kinds of input: new root arguments (`set_arguments`), new root environment
values (`set_environment`), dispatch batches (`dispatch`), realized items (`realize_item`) and
released realized items (`release_item`). An input other than `realize_item` SHALL change only
source cells and realized items: argument cells, root environment values, component state and which
items are realized. It SHALL run no hole. `realize_item` SHALL evaluate its realized item at once,
as its requirement states. No input SHALL write an op. `flush` SHALL run the computations whose
inputs changed and SHALL return one producer batch, or none when no op, type, template, string or
free is to be sent. A session SHALL write nothing between flushes, and the batches of a session
SHALL be a function of the program, the root, the options and the sequence of inputs, flushes,
reloads and undone flushes. Root arguments and root environment values SHALL be checked at the
boundary as the value-evaluation APIs check them, and a refused input SHALL change nothing. Every
input SHALL have the equality cutoff: an argument or a root environment value set to the value it
holds, as a host would see it written, and a root value cleared that was not set, SHALL change no
cell and take no revision.

`Session::reset` SHALL first bring the live tree up to date as `flush` does, writing no batch for
it, and SHALL then write a reset batch that builds that tree's output, with new node, type,
template, string and token ids from `0` and the epoch raised by one. Component instances and their
state SHALL be kept, except in realized items: a reset SHALL release every realized item and discard
its state, the reset batch SHALL hold no realized-item op, and realized item ids SHALL start again
from `0`. A reset that fails SHALL leave the session as a failed flush does, and SHALL write
nothing.

`Session::reload` SHALL write a reset batch under a new program, as "A session reloads a new program
and writes a reset batch" states, and `Session::undo_flush` SHALL write nothing and take the session
back as "A session undoes its last flush" states. Neither is an input.

#### Scenario: Two dispatches and one flush give one batch
- **WHEN** a host sends two dispatch batches, each tapping a `Counter` whose handler is
  `<State.Update count={count + 1} />`, and then flushes once
- **THEN** `flush` SHALL return one batch that sets the counter's text to the value two taps give

#### Scenario: A flush with nothing to say writes no batch
- **WHEN** a dispatch patches only a state field that no computation read, and the host flushes
- **THEN** `flush` SHALL return no batch, and the next batch's sequence number SHALL be the one this
  flush would have used

#### Scenario: An input equal to what is held changes nothing
- **WHEN** a host calls `set_environment` with the root values the session holds, and
  `set_arguments` with the arguments it holds, and flushes
- **THEN** no computation SHALL be marked or checked, and `flush` SHALL return no batch

#### Scenario: A reset takes the inputs that were not flushed
- **WHEN** a host dispatches a tap that takes a `Counter` from `3` to `4` and calls `reset` with no
  flush between
- **THEN** a fresh mirror that applies the reset batch SHALL read the output with `count` equal to
  `4`, and the next `flush` SHALL return no batch

#### Scenario: A reset rebuilds from the session's own state
- **WHEN** a session whose `Counter` holds `count` equal to `3` is reset
- **THEN** the reset batch SHALL have the reset flag, sequence `0` and the next epoch
- **AND** a fresh mirror that applies it SHALL read the output with `count` equal to `3`

#### Scenario: A reset releases the realized items
- **WHEN** a session with two realized items is reset
- **THEN** the reset batch SHALL hold no realized-item op, and the next item realized SHALL
  get id `0`

### Requirement: A failed call changes nothing
A failed call SHALL report the runtime's diagnostics, whether it is `start`, `dispatch`,
`set_arguments`, `set_environment`, `realize_item`, `release_item`, `flush`, `reset`, `reload` or
`undo_flush`, and SHALL leave the session able to continue. A failed `dispatch`, `set_arguments`,
`set_environment` or `realize_item` SHALL leave every source cell and every realized item as it was
before the call. A failed `reload` or `undo_flush` SHALL leave the session exactly as it was before
the call. A failed `flush` SHALL write no batch and SHALL restore the session to what it held after
its last successful flush: the live tree, the records, the kept results, the revision counter, the
outbound stream tables, the string counts and tokens, the realized items, and the source cells, so
that every input since that flush is discarded and the host's tree is still the session's output.
The inbound dispatch sequence and the epoch SHALL NOT be restored: a dispatch batch the session took
stays taken. An effect a discarded dispatch returned SHALL NOT be undone, since the host already has
it. The failure SHALL list the inputs it discarded, in order: each dispatch batch by its sequence
number, each `set_arguments` and `set_environment`, each realized item by its id, and each released
item by its id. A failed `flush` SHALL leave what `undo_flush` would undo as it was. A realized item
that fails inside a successful flush SHALL NOT fail the flush, as "A realized item that fails in a
flush is emptied and the flush goes on" states. A failed `start` SHALL return no session.

#### Scenario: A hole that fails discards the action
- **WHEN** a dispatch sets `divisor` to `0`, and the flush fails with a division diagnostic in a hole
  that reads it
- **THEN** `flush` SHALL return the diagnostic and no batch, and `divisor` SHALL hold its earlier
  value
- **AND** the failure SHALL list that dispatch batch's sequence number as discarded
- **AND** a later dispatch of a token the host read before SHALL run

#### Scenario: A failed flush leaves the stream in step
- **WHEN** a flush fails and the next flush succeeds
- **THEN** the next batch's sequence number SHALL follow the last batch the host applied, and every
  id in it SHALL be valid for a host that applied no batch in between

#### Scenario: The next dispatch after a failed flush is accepted
- **WHEN** a host sends dispatch batches `4` and `5`, the flush fails, and the host sends batch `6`
- **THEN** the session SHALL take batch `6`, and SHALL refuse a batch numbered `4`

#### Scenario: An effect of a discarded dispatch stays returned
- **WHEN** a dispatch returns a `DoSearch` effect and patches state, and the flush then fails
- **THEN** the state patch SHALL be discarded, and the session SHALL NOT report the effect again or
  withdraw it

#### Scenario: A failed flush discards an item realized since the last flush
- **WHEN** a host realizes item `4` and the next flush fails in a hole elsewhere
- **THEN** the failure SHALL list realized item `4` as discarded, and the session SHALL hold no
  realized item `4`

### Requirement: The session is exported through the C ABI
The `nx-ffi` library SHALL export the session over a program artifact handle: start, set arguments,
set environment, dispatch, realize an item, release a realized item, flush, read the last flush's
realized item failures, set the stack budget of later calls (`nx_session_set_stack_budget(handle,
bytes, out_buffer)`), reset, reload, read the last reload's report, undo the last flush and free.
Batches SHALL cross as byte buffers the library owns until the caller releases them, with a null
buffer for a flush that writes no batch. Root arguments, root environment values and effects SHALL
cross in the value formats the library already uses. A realized item's element SHALL be named by its
node id and its fields and parameters by name, a realized item's id SHALL be returned, and realized
item failures SHALL cross as the library's diagnostics, each with its realized item id. Every
session export SHALL answer through an `NxBuffer` the caller passes (`out_buffer`), which holds the
batch, the failures, the report, the discarded inputs or a failed call's diagnostics:
`nx_session_realize_item(handle, node, template, items, index, item, index_param, out_item,
out_buffer)`, `nx_session_release_item(handle, item, out_buffer)`,
`nx_session_item_failures(handle, out_buffer)`, `nx_session_reload(handle, program_artifact_ptr,
flags, out_buffer)`, whose payload is the reload batch and whose `flags` bit `0`
(`NX_RELOAD_RESET_ALL`) asks to reset all, every other bit `0` or the call is refused,
`nx_session_reload_report(handle, out_buffer)`, whose payload is the JSON `{ "all", "changed",
"below", "unmatched" }` of the last successful reload, and
`nx_session_undo_flush(handle, out_buffer)`, whose payload is a JSON array of the discarded inputs
written as a failed flush's first note writes them. The session SHALL copy what it needs of the
artifact `nx_session_reload` names, which may be freed after the call. A failure SHALL return the
diagnostics the library already returns for a failed call, and a session handle SHALL stay usable
after one. The ABI version SHALL be `17`. The exports SHALL be built with the guard meter, and no
managed wrapper is required by this change.

#### Scenario: A C host drives a counter
- **WHEN** a C caller starts a session for a `Counter`, applies the first batch to a mirror, encodes
  a dispatch of the button's token, calls dispatch and then flush
- **THEN** the flush's buffer SHALL be a batch that sets the counter's text

#### Scenario: A failed flush leaves the handle usable
- **WHEN** a flush through the C ABI fails for the fuel
- **THEN** the call SHALL return the `nx-ir-resource-limit` diagnostic, and a later dispatch and flush
  on the same handle SHALL succeed

#### Scenario: A C host realizes an item
- **WHEN** a C caller realizes an item for index `0` of a list node and flushes
- **THEN** the call SHALL return the realized item's id, and the flush's buffer SHALL hold an
  `ITEM_REALIZE` op with it

#### Scenario: A C host reloads and undoes
- **WHEN** a C caller with a `Counter` at `3` reloads, with `flags` `0`, a program artifact that
  changes the label, frees that artifact, and then calls `nx_session_undo_flush`
- **THEN** the reload's buffer SHALL be a reset batch that reads `count` equal to `3`, and after the
  undo a dispatch of the old button's token and a flush SHALL succeed with the old label

### Requirement: Session scripts and runtime goldens have one runtime-neutral form
A session script SHALL be a JSON file `specs/value-stream/runtime/<program>/<script>.json` that
names a conformance corpus program, the root entrypoint, its arguments, the root environment values,
the session options that differ from the defaults, and a list of steps. A step SHALL be one of
`setArguments`, `setEnvironment`, `dispatch`, `realizeItem`, `releaseItem`, `flush`, `reset`,
`reload` and `undoFlush`. A `reload` step SHALL name another conformance corpus program, the program
to reload, and MAY ask to reset all. A `realizeItem` step SHALL name its element by a number `k`,
the `k`-th node in document order whose type has the named template field, together with the
template field, the items field, the index and the parameter names. A `releaseItem` step SHALL name
a realized item by `k`, the `k`-th `realizeItem` step of the script, from `0`, that realized a new
item; a `realizeItem` that returned a realized item or failed SHALL not be counted, and releasing a
realized item the session already released SHALL change nothing. A `dispatch` step SHALL hold the
dispatches of one batch, each naming its handler by a number `k`, the `k`-th handler value from `0`
in the value a mirror holds when the step runs, the root first and then each realized item in
ascending id, in document order (pre-order, each node's fields ascending, list items in order), and
its action in the tagged value form of the value stream's goldens. After an `undoFlush` step the
runner's mirror SHALL be the one it held before the undone batch. A script SHALL never hold a token,
a node id, a realized item id or a string id. Beside each script the corpus SHALL record: the
batches the session writes, end to end, in `<script>.nxcs`; and in `<script>.expected.json`, for
each step, the mirror's value after it, the realized items and their values, the realized item
failures of a flush, the effects and stale reports of a dispatch, a realized item's failure, a
failure's diagnostic code and discarded inputs, the report of a reload, the discarded inputs of an
undo, and the meter report. Each component lifecycle of the conformance corpus SHALL be converted
once to a script: its initialization to the root, and each batch to one `dispatch` step followed by
`flush`, each `h<generation>-<n>` token replaced by the number of the handler at that place. The
format SHALL be documented in `specs/value-stream/README.md`. A second runtime SHALL reproduce every
`.nxcs` file byte for byte and every recorded report count for count.

#### Scenario: A script names a handler without a token
- **WHEN** a script's step is `{ "dispatch": [{ "handler": 1, "action": { "record": "Button.Tapped",
  "fields": {} } }] }`
- **THEN** the runner SHALL dispatch the token of the second handler in the mirror's current value

#### Scenario: A golden pins the bytes
- **WHEN** the runtime goldens are rebuilt without a change to the engine
- **THEN** every file SHALL be byte-identical

#### Scenario: A corpus lifecycle becomes a script
- **WHEN** the `handlers` corpus program's lifecycle dispatches `h1-1` and then `h2-1`
- **THEN** its script SHALL hold two `dispatch` steps, each naming the handler by its number, each
  followed by `flush`

#### Scenario: A script realizes an item without a node id
- **WHEN** a script's step is `{ "realizeItem": { "element": 0, "template": "ItemTemplate", "items":
  "ItemsSource", "index": 2, "item": "Item", "indexParam": "Index" } }`
- **THEN** the runner SHALL realize an item for the first `List` node in the mirror's value, and the
  expected file SHALL record the realized item's value after the next `flush`

#### Scenario: A script reloads a twin program
- **WHEN** a script's step is `{ "reload": "counter.v2" }`
- **THEN** the runner SHALL reload the session with the corpus program `counter.v2`, apply the reload
  batch to a fresh mirror, and the expected file SHALL record the mirror's value and the report
