---
title: 'Sessions'
description: 'How a host runs NX UI: a session renders a root, keeps it current as a value stream, undoes a flush the host could not apply, and hot reloads an edited program.'
---

A host that shows NX UI starts a _session_: a root function or component, rendered once and kept
current. The model is the one React and SwiftUI use. The output is a function of the root's
arguments, the environment and component state; a handler changes state; and only what depends on a
change runs again. The session's output is a value stream, batches of bytes that the host applies to
its own tree of views.

Every host has the same calls:

| Host       | Where                                                    |
| ---------- | -------------------------------------------------------- |
| Rust       | `Session` in `nx-ir-runtime`, or `nx-api` over a program artifact |
| C and .NET | `nx_session_*` in `bindings/c/nx.h`                      |
| TypeScript | `artifact.startSession()` in `@nx-lang/sdk-wasm`         |
| TypeScript, in process | `startSession()` in `@nx-lang/ir-runtime/session`, over a prepared program |

## Start, inputs and flush

Starting a session renders the root and returns the first batch, which builds the output from
nothing. After that the host gives the session _inputs_: a dispatch of the handlers a user tapped,
new root arguments, new root environment values. An input writes nothing. `flush` runs what the
inputs since the last flush changed and returns one batch for all of them, or nothing when nothing
changed.

```ts
using artifact = host.buildProgramArtifact(source, { fileName: "main.nx" });
using session = artifact.startSession({
  root: "Counter",
  arguments: { start: 2 },
  environment: { unit: "taps" },
  limits: { maxFuel: 1_000_000 },
  keepUndo: true
});
applier.apply(session.firstBatch);

session.dispatch(bytes); // a tap, encoded by @nx-lang/value-stream
const batch = session.flush();
if (batch !== undefined) {
  applier.apply(batch);
}
```

```rust
let options = SessionOptions { keep_undo: true, ..SessionOptions::default() };
let (mut session, first) =
    Session::start(&program, "Counter", &arguments, Environment::root(environment), &options)?;
mirror.apply(&first)?;

session.dispatch(&bytes)?;
if let Some(batch) = session.flush()? {
    mirror.apply(&batch)?;
}
```

```c
const char *request =
    "{ \"root\": \"Counter\", \"arguments\": { \"start\": 2 }, \"options\": { \"keepUndo\": true } }";
NxSessionHandle *session = NULL;
NxBuffer out = { 0 };
if (nx_session_start(artifact, (const uint8_t *)request, strlen(request), &session, &out) == NxEvalStatus_Ok) {
    apply(out.ptr, out.len); /* the first batch */
}
nx_free_buffer(out);

nx_session_dispatch(session, bytes, length, &out);
nx_free_buffer(out);
if (nx_session_flush(session, &out) == NxEvalStatus_Ok && out.ptr != NULL) {
    apply(out.ptr, out.len);
}
nx_free_buffer(out);
```

The start options are the session's limits, by the names diagnostics give them (`maxFuel`,
`maxLiveNodes`, `maxLiveItems`, `maxBatchCells`, `maxStackBytes` and the rest), and `keepUndo`,
described [below](#undoing-a-flush). `maxLiveNodes` bounds the nodes of the output and
`maxLiveItems` the rows of loops and the items of values; both are checked as the output grows, so
a loop that does not end fails at a bounded size, and the call fails as any other does.

`reset` flushes and returns a _reset batch_: one that builds the whole output again from nothing,
in the next _epoch_. A host that lost its tree applies it to an empty one. Handler tokens belong to
an epoch, so a dispatch from the epoch before runs nothing.

## Failed calls

A call that fails changes nothing. The session reports diagnostics and goes on:

- A failed input (a batch it cannot read, arguments the root refuses, a handler that fails) leaves
  the session as it was before the call.
- A failed `flush` or `reset` leaves the session as it was after its last successful flush. The
  inputs since then are discarded, and the failure lists them. The host's tree is still the
  session's output.
- A limit that was reached is named, so the host can tell which one to raise.

## Undoing a flush

Sometimes the session's flush succeeds and the host still cannot use the batch: the tree it
describes is too deep to draw, or a view fails to build. The host drops the batch and calls
`undo_flush` (`undoFlush` in TypeScript, `nx_session_undo_flush` in C). The session is then what
it was after the flush before, which is what the host still shows.

```ts
const batch = session.flush();
try {
  applier.apply(batch);
} catch {
  const discarded = session.undoFlush(); // ["dispatch 3"]
}
```

- **What it undoes.** The last successful `flush`, `reset` or `reload`, once. A second call fails
  until another flush succeeds.
- **What the host does.** It must not have applied the batch. It keeps its tree, and forgets
  whatever it holds for the inputs the call lists as discarded: `dispatch 3` (a dispatch batch, by
  its sequence number), `setArguments`, `setEnvironment`, `realizeItem 2` and `releaseItem 2` (by
  item id). A host that did apply the batch calls `reset` after the undo.
- **What it costs.** The session must keep what it held before its last flush until the next one.
  That is a second copy of the results it keeps between flushes, about a quarter more memory on a
  page with thousands of kept results, and after a reload the whole old program. So it is opt-in:
  start the session with `keepUndo` (`SessionOptions::keep_undo` in Rust). Without it the session
  keeps nothing and `undo_flush` fails with the diagnostic `nx-session-undo`.

## Hot reload

An editor that rebuilds the program on each edit does not need a new session. `reload` swaps the
new program into the running one and keeps component state where it still fits.

```ts
using edited = host.buildProgramArtifact(newSource, { fileName: "main.nx" });
const { batch, report } = session.reload(edited);
applier = new DomApplier(container, options);
applier.apply(batch);
for (const entry of report.changed) {
  console.log(`Reset: ${entry.component}`);
}
```

```rust
let reloaded = session.reload(&new_program, ReloadOptions::default())?;
mirror = HostMirror::new();
mirror.apply(&reloaded.batch)?;
for entry in &reloaded.report.changed {
    println!("Reset: {} at {}", entry.component, entry.path);
}
```

```c
if (nx_session_reload(session, new_artifact, 0, &out) == NxEvalStatus_Ok) {
    rebuild(out.ptr, out.len); /* a reset batch */
}
nx_free_buffer(out);
nx_session_reload_report(session, &out); /* { "all", "changed", "below", "unmatched" } */
nx_free_buffer(out);
```

A reload first takes the inputs not yet flushed, as a flush would. It returns a reset batch in the
next epoch, so the host rebuilds its tree from it and the handler tokens it held are stale. Root
arguments and environment values stay as the host last set them. A reload that fails (the new
program does not link, does not render, or refuses the root's arguments) changes nothing: the
session goes on with the old program.

### Which state is kept

State is kept or reset per component instance, never per field:

1. **The instance is matched.** An instance of the new output takes the state of the old instance
   of the same component (the same name in the same module) at the same place. The place is the
   chain of component instances that enclose it and, inside its parent instance, the keys of the
   keyed rows it stands in and its position among the instances of that component. Elements, `if`
   branches and unkeyed rows in between do not count.
2. **Its state declaration is unchanged.** The component declares the same state fields with the
   same types. Field order does not matter. A type is the same when everything it names is: a
   record that gained a field, an alias with a new target, or a record derived from an abstract
   one that changed all make the field's type different.
3. **Its values still fit.** A field typed `object` can hold any record, so each kept value is also
   checked against the new program. A value never fits when it holds a function, a handler,
   markup or the descriptor of an authored component, since those are code of the old program. Nor
   does a record whose type neither program declares, such as an undeclared element `<b />` kept
   in an `object` field: nothing says what it holds. A union case held where no declared type names
   its union, such as `warm` kept in an `object` field, is data, as a string is: its union may gain
   a case, lose it or go, and the state is kept. Where a declared type names the union, the union's
   declaration is part of the field's type, and an edit to it resets the instance.

An instance that passes all three keeps its whole state. One that fails the second or third starts
from its initial state, **and so does every instance below it**: a child may have built its state
from what its parent passed down. Keeping some fields and not others could make a combination the
code can never reach, so the rule is all or nothing.

```nx
component <Counter /> = {
  state { count:int = 0 }
  <Button label={"Count " + count} onTapped=<State.Update count={count + 1} /> />
}
```

Changing the label to `"Taps " + count` keeps the count. Adding `step:int = 1` to the state resets
this counter and leaves every other component alone.

Instances of one component under one parent are matched by position unless they stand in keyed
rows. A survey whose questions are an unkeyed list of one stateful component hands each answer to
the question that now stands at its old position when a question is inserted above it, and the
report is empty, since no declaration changed. Key the rows of repeated stateful components
(`for question in questions key question.id`), so each one's state follows it across inserts and
moves.

The Rust session and the TypeScript session of `@nx-lang/ir-runtime` reload by the same rule: for
the same programs and inputs they keep the same state and write the same batch and report, which
the session scripts of `specs/value-stream/runtime/` check in both.

### The reload report

The report says what started over, so that an editor can show it:

| Member      | What it lists                                                                    |
| ----------- | -------------------------------------------------------------------------------- |
| `changed`   | Instances that started over because their declaration or a value no longer fits. |
| `below`     | Instances that started over because one above them did.                          |
| `unmatched` | Instances of the old output that the new one has no place for.                   |
| `all`       | `true` after a reset-all reload. The lists are then empty.                       |

Each entry is `{ component, module, path }`. The path is written for a person:
`Page#0/TodoList["a"]#0` is the first `TodoList` in the row keyed `"a"`, inside the first `Page`.
Only instances that held state are listed.

### Reset all

When kept state gets in the way, a reload can start every instance over: `{ resetAll: true }` in
TypeScript, `ReloadOptions { reset_all: true }` in Rust, the flag `NX_RELOAD_RESET_ALL` in C. It is
what an editor's "restart" does, without a new session.

### Realized items

A reload releases every realized item of a templated
list, as a reset does, with the state of the components in it. The host realizes the visible items
again after it applies the reload batch.

## Stateless components

A component that declares no `state` keeps no state and no instance to inspect, and no slot of its
own in the session's live tree. Where it is placed, the session folds it into the slot its body
makes: the instance of the element or external component the body constructs, the block of an
`if`, `for` or provide body, or the instance of a stateful component the body places. That slot
holds the stateless component as a *level*: what the component's markup needs (its props, its
handlers, the environment around it) and no state cells. A chain of stateless components, each
placing the next, folds into one slot, with a level for each. A prop passed straight through, such
as `text={title}` below, is read from the cell it names, with no computation of its own. Any other
prop, such as `selected={row.id == selected}`, is still computed: once per change of what it reads,
and what reads the prop runs again only when its value changed. So a row written as a component
adds no slot and no instance to the tree, and costs less than it did before stateless components
were folded, but it still costs more than the same markup written inline: the level keeps the
component's props, handlers and the fragment it was placed from. On the TypeScript session's steps
bench (`runtime/typescript/bench/steps.mjs`, Node), creating 1,000 rows written as a stateless
`RowView` takes about 9.9 ms against 7.2 ms inline, and the session holds about 2.6 MB against
1.9 MB.

A few stateless components still keep a slot of their own, a *placement*: the root of a session
when it is a stateless component, one placed from a descriptor held in data, the declarations on a
cycle of components that place each other, a declaration whose chain ends at a body with more
computations than one slot can number beside its levels, and the outer component of a chain that
would put more levels, level cells or level computations on one slot than a slot can name (255,
65,536 and 524,288). No ordinary program comes near the last two. What they place folds as usual.

```nx
component <Label text:string /> = {
  <Text value={text} />
}

component <Counter /> = {
  state { count:int = 0 }
  <Button label={"Count " + count} onTapped=<State.Update count={count + 1} /> />
}

component <Panel title:string /> = {
  <Stack>
    <Label text={title} />
    <Counter />
  </Stack>
}
```

`Panel` and `Label` declare no state, so a session that renders `Panel` keeps one instance, the
`Counter`'s. `Label`'s `text` reads `Panel`'s `title` itself, so a new `title` runs only the hole
that sets the `Text`'s `value`.

What it means for tools:

- **There is nothing to inspect.** A devtools panel that lists a session's live component
  instances shows the `Counter` and not `Panel` or `Label`: they hold no state to show or edit.
  What names them is the source: value origins and the meter's sites still point into `Label` for
  the hole that wrote `value`, the meter counts a `component` event for each placement, and an
  editor's component tree (`sourceTree`) is read from the source, not from the session.
- **It is still named.** A level is no slot, but every place a stateless component was named
  still names it: the reload paths of the instances below it (a step for each level, as for a
  component with state), the handlers and emits its markup makes and the effects they run, value
  origins, and the metered build's report, whose `component` events and sites are those of the
  placement written out. The census a test reads counts levels as `folded`, apart from `slots`.
- **Reload has nothing to keep.** A stateless component is never in a reload's report and has no
  state to carry. It is still a step of the place of the instances below it, exactly as a
  component with state is, so the `Counter` keeps its count across an edit of `Panel`'s markup,
  and the places of every instance are the same whether the components around them hold state or
  not. If an edit adds a state field to `Panel`, `Panel` gains an instance and starts from its
  initial state: the report names it in `changed` and the `Counter` in `below`, as for any
  component whose state declaration changed.
- **Output and counts.** The batches a host applies, the values, the handler tokens and the
  diagnostics are those of the component written out in full. Only fuel and the meter's counts tell
  the difference, since a prop passed straight through and a body that is one construction no
  longer run as computations of their own.

## Compared with React Fast Refresh

The idea is the same. An edit swaps code in a running app. State is kept or reset per component. A
component keeps its state when it is the same component at the same place, by key where there is
one. A renamed component, or one whose state changed shape, starts over with its whole subtree, as
a React remount does. There is a reset-all escape hatch, and an edit that fails to build changes
nothing.

The differences:

- **Shape is the state declaration, not the order of hooks.** A component keeps its state when
  its state fields have the same names and types. Reordering the fields keeps state; in React,
  reordering hooks resets it.
- **Wrapping a component keeps its state, on purpose.** A place counts only instances of the same
  component under the same parent instance, so wrapping a component in a new element, adding an
  element beside it or moving it into an `if` keeps its state. React matches by position among the
  rendered children, so a new wrapper remounts the component; that is a side effect of how React
  reconciles, not something Fast Refresh intends. Inserting a second instance of the same component
  before one, without keys, shifts the state in both.
- **Reset all is an option on the call,** not a `// @refresh reset` comment in a file.
- **The report says what reset.** React resets silently.
- **The host rebuilds its tree.** A reload writes a reset batch, so state the host keeps outside NX
  (focus, scroll position) survives only where the host matches its old views to the new tree.
- **Realized items start over.** The rows of a virtualized list are released by a reload.
- **The whole program reloads,** not one module.
- **A reload can be undone.** A host that cannot apply the reload batch calls `undo_flush` and is
  back on the old program. React has no such call.
