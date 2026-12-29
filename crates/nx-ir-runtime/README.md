# nx-ir-runtime

The NX IR runtime for Rust. It prepares NX IR images, links them by name and evaluates them, with
the same results, handler tokens and diagnostic codes as the TypeScript runtime
`@nx-lang/ir-runtime`.

It depends on `nx-ir`, the image format, `nx-value`, the host value type, and `nx-value-stream`,
the value stream a session writes, and on no part of the NX compiler. A host that holds compiled
images runs them with this crate alone.

```toml
[dependencies]
nx-ir-runtime = "0.7"
nx-value = "0.7"
```

The four crates are versioned with the NX release they ship in and require each other at exactly
that version, so name `nx-value` at the version you name `nx-ir-runtime` at. While NX is `0.x`
the API may change between minor versions.

The image format is documented in [`docs/nx-ir-format.md`](https://github.com/nx-lang/nx/blob/main/docs/nx-ir-format.md). Images
come from `nxlang codegen --target nx-ir`, or from `nx_codegen::emit_nx_ir` in process.

## Prepare, link, evaluate

`PreparedModule::prepare` validates an image completely and indexes its declarations. The bytes
are kept and read in place; nodes are decoded the first time evaluation reaches them. `Program::link`
resolves the modules the entry's table names through a resolver the host supplies.

```rust,no_run
use nx_ir_runtime::{LinkOptions, PreparedModule, Program, RuntimeOptions};

fn main() -> nx_ir_runtime::Result<()> {
    // Prepare the catalog once. A prepared module is shared, never copied, by every program
    // linked against it, and it is `Send + Sync`.
    let catalog = PreparedModule::prepare(std::fs::read("catalog.nxir").unwrap())?;

    let snippet = PreparedModule::prepare(std::fs::read("snippet.nxir").unwrap())?;
    let program = Program::link(
        &snippet,
        |identity| (identity == catalog.identity()).then(|| catalog.clone()),
        &LinkOptions::default(),
    )?;

    let rendered = program.evaluate_function("root", &[], &RuntimeOptions::default())?;
    println!("{}", rendered.to_json_string().unwrap());
    Ok(())
}
```

An image whose module table names only itself, or only itself and the prelude, needs no resolver:

```rust,no_run
use nx_ir_runtime::{Program, RuntimeOptions};
use nx_value::NxValue;

fn main() -> nx_ir_runtime::Result<()> {
    let program = Program::prepare(std::fs::read("main.nxir").unwrap())?;
    let total = program.evaluate_function("total", &[NxValue::Int(3)], &RuntimeOptions::default())?;
    assert_eq!(total, NxValue::Int(6));
    Ok(())
}
```

The prelude is the one module no host has to supply. The crate carries the compiled prelude of
its release and links it for the identity `@nx/prelude.nx` whenever the resolver returns nothing
for it. A resolver that does return a module for that identity is used instead.

Linking fails with `nx-ir-link-missing-module` when nothing supplies a module, with
`nx-ir-link-version` when a resolved module's version is not the one the entry recorded (unless
`LinkOptions::allow_version_mismatch` is set), with `nx-ir-link-missing-declaration` when a
declaration the entry references is absent, and with `nx-ir-templates-link` when a module's
templates assume of a linked declaration what the declaration linked no longer says: a field
reference, a union case's constness, a literal as a field's value, the content field, a default or
an emit. That can happen only across versions.

## Values

Values cross the API as `nx_value::NxValue`, which is the Rust form of a canonical value
(`docs/nx-ir-format.md`, *Host values*). A host passes one as it built it, whether it read it from
JSON or computed it; nothing is encoded on the way in or out, and an `NxValue` can hold nothing
that is not a value.

| NX | Accepted from the host | Returned to the host |
| --- | --- | --- |
| `int`, `int32`, `int64` | `Int32`, `Int`, an integral `Float` | `Int` |
| `float64`, `float32` | `Float32`, `Float`, `Int32`, `Int` | `Float` |
| `string`, `boolean` | `String`, `Bool` | `String`, `Bool` |
| a constant union case | `String` holding the case name | `String` |
| a record, a union case with fields | `Record`, `$type` optional where the site names the type | `Record` with its `$type` |
| a sequence (`T+`, `T*`) | `Array`, or a single value | `Array` |
| an optional (`T?`) that is empty | `Null`, the empty `Array`, or an omitted field | an omitted field |
| a function value | a `Function` record: `{ $type: "Function", module, name }` | the same record |
| an action handler | an `ActionHandler` record, through a parent instance | an `ActionHandler` record |

`Null` is written in two places only: an entry call's result whose type is a standalone `T?` and
holds nothing, and a cleared field of an update record.

Integer arithmetic is 64-bit. An `int32` site checks its range where a value meets it; arithmetic
on `int32` values is not wrapped at 32 bits, as in the JavaScript backends.

## Components

```rust,no_run
use nx_ir_runtime::{ComponentInit, Program, RuntimeOptions};
use nx_value::NxValue;
use std::collections::BTreeMap;

fn main() -> nx_ir_runtime::Result<()> {
    let program = Program::prepare(std::fs::read("counter.nxir").unwrap())?;
    let options = RuntimeOptions::default();

    // Render the component against its initial state.
    let initialized =
        program.initialize_component("Counter", &BTreeMap::new(), &ComponentInit::default(), &options)?;
    // `initialized.rendered` carries each handler as
    // `{ "$type": "ActionHandler", "action": "Button.Tapped", "token": "h1-1" }`.

    // The host reports an interaction by the token it read from the rendered output.
    let tap = NxValue::from_json_str(
        r#"{ "$type": "ActionHandlerInvocation", "token": "h1-1", "action": { "$type": "Button.Tapped" } }"#,
    )
    .unwrap();
    let dispatched = program.dispatch_component_actions(&initialized.instance, &[tap], &options)?;

    // `dispatched.rendered` is the body against the next state, with fresh tokens (`h2-1`);
    // `dispatched.effects` is what the handlers returned for the host; `dispatched.instance` is
    // what the next dispatch runs against. The instance given is never modified.
    let _ = (dispatched.rendered, dispatched.effects, dispatched.state, dispatched.instance);
    Ok(())
}
```

| Operation | What it does |
| --- | --- |
| `construct_component_descriptor` | Builds a component's descriptor from props and content, as an element in a body would. |
| `initialize_component` | Renders the body against the initial state, or a supplied one; returns the rendered output, the state and an instance. `ComponentInit::parent` resolves `ActionHandler` records in the props through the parent's instance. |
| `evaluate_component` | Renders the body from props and explicit state. The output carries no tokens. |
| `dispatch_component_actions` | Runs a batch of emitted actions and handler invocations in order, then renders once. |
| `normalize_component_state` | Validates a complete state. |
| `apply_component_state_patch` | Applies a partial state or a `<Component>.State.Update` record to a state. |
| `call_function` | Calls the function a `Function` record names, with arguments by parameter name. |
| `apply`, `merge`, `diff`, `Program::changed` | The update intrinsics, over values the host holds. |

### Storing an instance

An instance is plain data and implements `serde::Serialize`. `Program::restore_component_instance`
is the only way back from the serialized form. It checks the instance against the program once:
the program must be linked from the same images, byte for byte; every handler and function the
instance holds must be one of that program; and its props, state and handler properties must be
ones the component accepts. Dispatch then compares only a hash of each image, so a host that keeps
instances in memory pays for no validation.

The serialized form is a flat table that holds each value once, however many handlers captured it,
so its size follows the data and not the number of handlers, and it nests a fixed few levels
whatever the values do: a deserializer with a recursion limit, such as `serde_json`'s, reads any
instance the runtime wrote. The layout is the runtime's own and may change between releases; a
stored instance is for the release and the images that wrote it. It holds no origins (see *Where
records came from*), so the state of a restored instance has none.

The check is against mistakes, not against an adversary. Someone who can rewrite a stored instance
can give it any state the component accepts, or point a token at another handler of the same
component. A host that stores instances where others can write should authenticate them.

```rust,no_run
use nx_ir_runtime::{ComponentInit, Program, RuntimeOptions};
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = Program::prepare(std::fs::read("counter.nxir")?)?;
    let initialized = program.initialize_component(
        "Counter",
        &BTreeMap::new(),
        &ComponentInit::default(),
        &RuntimeOptions::default(),
    )?;

    let stored = serde_json::to_string(&initialized.instance)?;

    // Later, in a process that prepared the same images:
    let restored = program.restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))?;
    assert_eq!(restored.component(), "Counter");
    Ok(())
}
```

## Environment values

A program that declares `environment` values reads them with `env.name`, and a host gives an
evaluation its root values through `RuntimeOptions::environment`. `Environment::root` makes one
from values named by their simple name, or by their qualified name, `identity::name`, where two
environment values share one. The values are checked against their declared types, and an unknown
or ambiguous name is `nx-ir-environment-name`.

A rendered component descriptor carries the overrides written around it in `$env`. A host renders
the child in the environment `environment.enter(descriptor)` gives, which adds those overrides
inside the ones it holds; a malformed `$env` is `nx-ir-boundary-type`. A component never sees
`$env` among its props. See *Environment values* in `docs/nx-ir-format.md` for the lookup order and
the cost.

Within one call, a top-level value, a default, an entry-module provide and a formula are evaluated
again only when a value their last evaluation read would now be found from another override: every
layer of the call's environment has an identity, and each kept result records, for every value it
read, the layer that supplied it. A reused result costs nothing beyond the node that asked for it,
and nothing is kept from one call to the next (*Reusing derived results* in
`docs/nx-ir-format.md`).

```rust,no_run
use nx_ir_runtime::{Environment, Program, RuntimeOptions};
use nx_value::NxValue;

fn main() -> nx_ir_runtime::Result<()> {
    let program = Program::prepare(std::fs::read("app.nxir").unwrap())?;
    let options = RuntimeOptions {
        environment: Environment::root([("colorMode", NxValue::String("dark".into()))]),
        ..RuntimeOptions::default()
    };
    let _ = (program, options);
    Ok(())
}
```

A session does this for a host (see *Sessions* below). `Session::start` takes the root values, and
each computation of the output runs in the environment its place gives it and records what it
read: each root value, each value an override supplied, and an edge to each derived result the
session kept for it. The session keeps top-level values, defaults and entry-module provides across
flushes, so a palette is evaluated once for the whole output, not once for each reader.
`Session::set_environment` replaces the root values, and the overrides entered with
`Environment::enter`, all or nothing. The next flush runs again only the computations whose
inputs changed; a root's default that reads the environment is computed again then too. A kept result that comes back the same value stops the
change there.

## Rendering a root with templates

`Program::render_once` and `Session::start` render a root entrypoint of the entry module, a
function or a component, through the template engine: every authored component the root reaches
is rendered in place, with its state at its defaults and the environment of its place, so the
result holds no descriptor of an authored component. The root's arguments are given by name.

```rust,no_run
use nx_ir_runtime::{Environment, Program, Result, Session, SessionOptions};
use nx_value::NxValue;
use nx_value_stream::HostMirror;
use std::collections::BTreeMap;

fn show(program: &Program) -> Result<()> {
    let arguments = BTreeMap::from([("count".to_string(), NxValue::Int(4))]);
    let options = SessionOptions::default();

    // Once: the rendered value, with nothing kept.
    let page = program.render_once("Page", &arguments, Environment::default(), &options)?;

    // As a session: the first batch of a value stream, which a host applies to its own
    // structure or to a mirror.
    let (session, first) =
        Session::start(program, "Page", &arguments, Environment::default(), &options)?;
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the session's batch applies");
    assert_eq!(mirror.read_value(), page);
    assert_eq!(mirror.live_nodes() as u64, session.live_nodes());
    Ok(())
}
```

The engine reads each image's templates section, so a program with an image that has none is
refused with `nx-ir-templates`, naming the module; the value-evaluation methods still run it. In
the engine a construction that yields a node is not evaluated where it is written. It is a
*fragment* until it is placed in the output, where its template is instantiated and its holes run,
or until an operation needs what it holds (a member read, `==`, a pattern that tests fields), which
evaluates it as the value-evaluation methods do. A fragment that is neither placed nor read is
never evaluated, so a failure only its holes would raise is not raised.

Markup reads the environment where it is placed, in a session as in the value-evaluation methods.
A fragment's holes run in the environment of its place: the placing component's, with the
`provide`s around the position inside it. So in

```nx
environment mode: string = "light"

component <Box content body: object+ /> = { <div>{provide env.mode="box" { body }}</div> }

let page() = { provide env.mode="page" { <Box><b>{env.mode}</b></Box> } }
```

the `b` holds `"box"`. A record is data and is computed where it is written, and so is text or an
`if` written directly between a component's tags; a handler sees the overrides where it was
written. A component's state holds no markup that still waits for a place: a state default that
builds markup reads the environment the component starts in.

The first batch creates the output children before parents, one `INSTANCE` op for each template
instance, and defines types, templates and strings in order of first use
([`docs/nx-value-stream.md`](https://github.com/nx-lang/nx/blob/main/docs/nx-value-stream.md)).
`render_once` returns what a mirror reads from that batch.

A session and `render_once` run under `SessionOptions`. They count *fuel* in place of operations:
one for each template instantiated, each hole and nested block run, each component instance, each
function call and each loop iteration, and one for each piece of markup deferred to its place (an
`envContent` node).

| Limit | Default | Set by | Name in a diagnostic |
| --- | --- | --- | --- |
| Fuel one call may spend | 10,000,000 | `SessionOptions::max_fuel` | `maxFuel` |
| Template instances nested in one another | 500 | `SessionOptions::max_instance_depth` | `maxInstanceDepth` |
| Nodes the output may hold | 1,000,000 | `SessionOptions::max_live_nodes` | `maxLiveNodes` |
| Rows and leaf items the session may hold | 4,000,000 | `SessionOptions::max_live_items` | `maxLiveItems` |
| Cells one batch a session hands to a host may hold | 16,777,216 | `SessionOptions::max_batch_cells` | `maxBatchCells` |

The two output limits are checked each time their count rises, during a build, a flush, a reset
and a realization, not once the batch is written, so a loop that does not end fails at a bounded
size. `maxLiveNodes` counts what is created at once: one for a node of data, a template's nodes
together for its instance. `maxLiveItems` counts one for each row of a for block and one for each
item of a leaf (a leaf of one value is one, a leaf of a list its items, an empty leaf none; a value
hole's placed items are its leaf's), realized items' content included, and nothing for a block's
own slot, a template instance or a component instance, which nodes bound. A call fails while
creating the node, instance or row that takes a count above its limit, so it holds at most the
limit and what it was creating. The engine builds new content before it drops what it replaces,
so a flush that replaces content needs both at once: the peak is what is checked, and what memory
sees. `for i in 0..n { <i /> }` with `n` a hundred million fails with `maxLiveNodes` at the
1,000,001st node; `for i in 0..n { i }`, a row and a leaf of one item an iteration, fails with
`maxLiveItems` at the row of iteration 2,000,001. A range a loop iterates is read by position, so
it allocates nothing for the integers it holds; a keyed range lists its keys first.
`render_once` hands no batch to a host and is not bound by `maxBatchCells`.

The defaults are a ceiling against runaway programs, not a memory budget. A session holds about
880 bytes for a live node and 460 for a live item on a 64-bit target (`session_bench --memory`),
so the defaults allow about 2.7 GB. A host with a small heap lowers both: `max_live_nodes` 25,000
and `max_live_items` 50,000 is the worker profile of the TypeScript runtime's README. What a call
needs under it depends on the program; on the `rows` page at 4,990 rows (24,960 nodes and 34,936
items) `session_bench --memory` measures a started session holding about 38 MB, its start needing
about 43 MB at its peak (the live tree with the call's ops and batch), and `render_once`, which
also builds a mirror and the value it returns, about 87 MB.

`max_call_depth`, `max_component_depth`, `max_range_length`, `max_stack_bytes` and
`max_input_size` are the limits of the same names below. The stack budget is measured from the
start of the host's call, so a host with a small stack sets it to what is free and gets a
diagnostic naming `maxStackBytes` where the build would have overflowed.

### Metering

Fuel is the guard every build has. The crate feature `metered` compiles the engine against a second
meter that also counts each event at its source site, for tests and for finding what an update ran.
`Session::take_meter_report` gives a `MeterReport` of the calls since the last one taken, and
`Program::render_once_reported` the report of one render:

```rust,ignore
let (mut session, _first) = Session::start(&program, "Page", &arguments, environment, &options)?;
session.dispatch(&select_row_7)?;
session.flush().map_err(|failure| failure.error)?;
let report = session.take_meter_report();
for site in &report.sites {
    // main.nx hole 3.0: holeRun 2
    println!(
        "{} {} {}.{}: {} {}",
        site.module,
        site.kind.name(),
        site.index,
        site.hole,
        site.event.name(),
        site.count
    );
}
println!("{} ops in {} cells", report.flushes[0].ops, report.flushes[0].cells);
```

A site is a template (instantiations), a hole of one (hole runs), an expression node (the run of a
branch, loop body or other block), or a declaration, which `name` names: a component (instances
and handler runs), a function (calls) or a top-level value (derived runs). A loop's iterations and
key matches are counted where the loop is: at the hole whose expression it is, at its node when it
is nested in a block, or at the component or function that holds it. The report is
sorted by module, kind and index, and is the same for the same images and inputs, so the runtime
goldens record one for every scripted call (`specs/value-stream/README.md`, *Meter reports*). Each
`start`, `flush` and `reset` that succeeds also records its op count, its cells and, outside the
recorded form, the time it took; a call that fails reports nothing. The two
builds write the same batches. The crates released for hosts are built without the feature, and
pay for none of it.

`cargo run --release -p nx-api --example session_bench` is the performance harness: the rows page
(create, select, update, swap, append, clear), a build of every scripted corpus root, and a flush
that changes one cell of a page of 1,000 to 100,000 rows, which measures what a call costs
whatever it changes. `--quick` runs each workload briefly; CI runs that as a test, since the
harness asserts what its workloads do, and reports the full run's timings without comparing them.
`--memory` gives the bytes a session holds for a live node and a live item, and the peak of a
whole start and `render_once` of the `rows` page at the worker profile.

## Sessions

A session holds the output of one root and keeps it current. The model is the one React and
SwiftUI use: the output is a function of the root's arguments, the environment and component
state, a handler changes state, and what depends on a change runs again. A session differs in
four ways:

- **The output is a value stream.** `Session::start` returns the first batch and each flush one
  more ([`docs/nx-value-stream.md`](https://github.com/nx-lang/nx/blob/main/docs/nx-value-stream.md)),
  which a host applies to its own structure.
- **The unit that runs again is a hole, not a component's body.** A flush runs each computation
  whose inputs changed, once, parents before children. A hole whose value comes back the same
  writes nothing and wakes nothing below it.
- **Nothing is written until the host flushes.** `dispatch`, `set_arguments` and
  `set_environment` only record inputs, each all or nothing. `flush` returns one batch for all of
  them, or `None` when nothing changed. `reset` returns the whole output again as a first batch,
  for a host that lost its copy.
- **An action no handler takes comes back to the host.** `dispatch` runs each handler against
  the component that wrote it; a state update writes the state, an action a parent bound a
  handler for runs that handler, and any other action is returned as an effect.

```rust,no_run
use nx_ir_runtime::{Environment, Program, Result, Session, SessionOptions};
use nx_value::NxValue;
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use std::collections::BTreeMap;

fn tap_once(program: &Program) -> Result<()> {
    let arguments = BTreeMap::from([("count".to_string(), NxValue::Int(4))]);
    let (mut session, first) = Session::start(
        program,
        "Page",
        &arguments,
        Environment::default(),
        &SessionOptions::default(),
    )?;
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch applies");

    // The first handler of the output, with the type of the action it takes.
    let (token, action) = mirror.handlers()[0];
    let tapped = HostValue::Record { ty: action, fields: Vec::new() };
    let batch = encode_dispatch(
        session.epoch(),
        session.next_dispatch_sequence(),
        &[(token, tapped)],
    )
    .expect("the action encodes");
    let outcome = session.dispatch(&batch)?;
    for effect in &outcome.effects {
        println!("{:?} emitted {:?}", effect.component, effect.action);
    }

    // One batch for everything the dispatch changed, or none.
    match session.flush() {
        Ok(Some(batch)) => mirror.apply(&batch).expect("the batch applies"),
        Ok(None) => {}
        // The session is as it was after its last flush; the failure lists the inputs it dropped.
        Err(failure) => return Err(failure.error),
    }
    Ok(())
}
```

A flush that fails, on a diagnostic or a limit, writes nothing and changes nothing: the session
goes back to what it held after its last successful flush, which is still what the host holds, and
`FlushFailure::discarded` lists the inputs given since. A dispatch that fails leaves every state
as it was.

Rows of a loop in the output are kept by key: the key the loop writes (`for m in members key m.id`)
or the `key` clause of the items' type, and by position when there is neither. A row that keeps
its key keeps its component instances and their state when the list is reordered, and the stream
moves its nodes instead of writing them again. A list that repeats a key fails with
`nx-ir-duplicate-key`; `for m, i in members key i` matches rows by position.

`Session::rebuilt` gives a session started now from this one's arguments, environment and state,
with its first batch, without changing the session, and `Session::rebuild` the batch alone. A host
does not need them, and they are hidden from the crate's documentation; after every flush the
tests compare what a mirror holds with that batch, the component state of the two
(`Session::states`), and what a handler does when it is tapped in a clone of each.

A component that declares no state keeps no slot of its own in the session's live tree: it is a
*level* on the slot its body makes (an element's or external component's instance, a block, or a
stateful component's instance), so a chain of them folds into one slot. A stateless root, a
component placed from a descriptor in data and the declarations on a cycle keep a placement slot.
`Session::census`, also hidden from the documentation, counts the live tree for the session
scripts' `census` (`specs/value-stream/README.md`): `root`, `realized`, `components`,
`placements` (the placement slots kept), `instances`, `blocks` and `rows`, whose sum is `slots()`,
then `folded` (the levels, which are no slots), `held`, `value_entries`, `prop_cells` and
`aliases`.

### Realized items

A host that shows a few items of a long list realizes them one at a time, as a virtualized list in
React or SwiftUI renders its visible rows. The list is an external component with an items field
and a field that holds a template function, and `realize_item` calls the template with one item:

```rust,no_run
use nx_ir_runtime::{RealizeItem, Result, Session};

fn show_row(session: &mut Session, list: u32, index: u32) -> Result<u32> {
    // `list` is the element's node id in the value stream.
    let item = session.realize_item(RealizeItem {
        node: list,
        template: "ItemTemplate",
        items: "ItemsSource",
        index,
        item: "Item",
        index_param: Some("Index"),
    })?;
    // The next flush writes the item's content in an `ITEM_REALIZE` op.
    Ok(item)
}
```

It differs from those lists in three ways. The host decides what is realized: the session builds
only what was asked for. Items are matched by the key of their record type when the list changes
(by position for a type without a key), and a kept item's new position is written as `ITEM_INDEX`.
State lasts until release: a component in an item keeps its state until `release_item`, or until
the item's key leaves the list.

A realization that fails changes nothing. An item whose content fails in a later flush is emptied
and stays realized while the rest of the flush goes through, and `item_failures` lists the items
the last flush emptied. A failed item loses the state of its components. It is built again when its
item, its template or an environment value of its position changes, or when the host releases it
and realizes it again.

`realize_item` refuses a field that no expression sets, such as `ItemsSource={<Contact ... />}`
with one record written out. A change to the items list is written with list ops, so the host does
not read the whole list again.

### Hot reload and undo

`Session::reload` swaps a new program into a session, for an editor that rebuilds on each edit.
Each component instance keeps its whole state when the new program has the same component at the
same place with an unchanged state declaration, and its values still fit; otherwise the instance
starts over, with every instance below it. `ReloadOptions { reset_all: true }` starts every
instance over.

```rust,ignore
let reloaded = session.reload(&new_program, ReloadOptions::default())?;
mirror = HostMirror::new();
mirror.apply(&reloaded.batch).expect("the reload batch applies");
for entry in &reloaded.report.changed {
    println!("Reset: {} at {}", entry.component, entry.path);
}
```

A reload takes the inputs not yet flushed and writes a reset batch in the next epoch: the host
builds its tree again from it, the tokens of the old epoch are stale, and realized items are
released, as by `reset`. The report lists the instances that started over because they changed
(`changed`), because one above them did (`below`), and those the new output has no place for
(`unmatched`). A reload that fails, or panics, changes nothing.

A session started with `SessionOptions::keep_undo` keeps, until its next successful flush, what it
held before the last one. `Session::undo_flush` then backs out the last successful `flush`, `reset`
or `reload` for a host that could not apply its batch, and returns the inputs that are gone with
it. It is off by default: with it a session holds its kept results twice between two flushes, and
the whole old program after a reload. Without it `undo_flush` fails with `nx-session-undo`. The
website's *Sessions* page describes both calls for hosts.

## Limits

| Limit | Default | Set by | Name in a diagnostic |
| --- | --- | --- | --- |
| Operations one call may cost | Unlimited | `RuntimeOptions::max_operations` | `maxOperations` |
| Input one call may be given | Unlimited | `RuntimeOptions::max_input_size` | `maxInputSize` |
| Call depth | 100 | `RuntimeOptions::max_call_depth` | `maxCallDepth` |
| Component instances nested in one another in a session's output | 100 | `RuntimeOptions::max_component_depth` | `maxComponentDepth` |
| Integers one range may hold when a loop iterates it | 1,000,000 | `RuntimeOptions::max_range_length` | `maxRangeLength` |
| Nested expressions, across every call of one evaluation | 1,000 | fixed | `maxExpressionNesting` |
| Native stack one call may use, from where it began | 1 MiB | `RuntimeOptions::max_stack_bytes` | `maxStackBytes` |
| Nesting of a value crossing the host boundary, and of component state after each patch | 256 | fixed | `maxValueNesting` |
| Nesting of the values of a serialized instance | 1,024 | fixed | |
| Values one value of a serialized instance holds, written out | 16,777,216 | fixed | |

Exceeding any of them fails with `nx-ir-resource-limit`, or with `nx-ir-component` for a
serialized instance. The nesting limits and the stack budget are what keep an image, a host value
or a raised call depth from exhausting the native stack, so the thread that calls the runtime
needs the stack budget free: 1 MiB unless the host says otherwise. Checking a value against a
declared type and converting one at the host boundary are under the stack budget as well, so an
unoptimized build, whose frames are larger, refuses a deeply nested value sooner than 256 levels,
and can meet the stack budget before a thousand expressions nest.

### Small stacks

The runtime recurses on the native stack and cannot ask how much of it a thread has, so the budget
is the host's statement of what is free where it calls. The default suits a native thread. It does
not suit a WebAssembly module, whose whole stack is often 1 MiB or less and partly used by the time
the host calls the runtime: under the default budget the runtime believes it has more than there
is, and an evaluation that recurses far enough overruns the stack, which ends the module without a
diagnostic. A host on such a stack does one of two things:

- **States what is free.** Set `max_stack_bytes` to the stack that is free where the call is made,
  less a margin. An evaluation that needs more then fails with `nx-ir-resource-limit` naming
  `maxStackBytes` and the budget that was in force. A budget may be lower than a legitimate
  program needs, in which case that program gets the diagnostic too.
  A session's budget is set at `Session::start` and can be set again before any call with
  `Session::set_stack_budget`, for a host that calls from different depths of its stack, such as
  `realize_item` from inside a list's layout.
- **Links a larger stack.** With the deepest evaluation's need free below the deepest point the
  host calls from, the nesting limit is met before the stack is.

The budget covers one call, from where that call begins. It does not cover the host. A session
builds a component inside the call that places it, so a component that renders itself goes deep
within one call and meets a limit there: `max_component_depth` counts the component instances
nested in one another, and a build or a flush that would nest more fails with
`nx-ir-resource-limit` naming `maxComponentDepth`. Records the host interprets itself can nest as
deeply as a program writes them, so a host that recurses over a mirror bounds that depth itself.

How much the deepest evaluation needs was measured on `wasm32-unknown-emscripten`, in a release
build linked with a 1 MiB stack and run in Chromium, with a function that recurses until the
nesting limit stops it:

| Stack free where the call began | Default budget | Budget = free stack less a margin |
| --- | --- | --- |
| 162 KiB and more | the nesting diagnostic | the nesting diagnostic |
| 153 KiB | the page ended | a `maxStackBytes` diagnostic |
| 100 KiB, then 24, 15, 11, 7 and 2 KiB | the page ended at 100 KiB; not tried below | a `maxStackBytes` diagnostic |

So that evaluation needs a little under 160 KiB in an optimized WebAssembly build, and with the
budget stated every call came back as a diagnostic, for margins of 8, 16, 32 and 64 KiB. An unoptimized
build's frames are several times larger: a native debug build meets the default budget of 1 MiB
before a thousand expressions nest. The numbers are for that function and that build, so read them
as the size of the need, not as a constant. They were taken with a probe that used up a chosen
amount of stack in frames of its own and called `evaluate_function` from there, on a fresh page
for each depth, since an overrun ends the module.

The margin is for what the runtime uses between two checks of its budget, which it makes at every
expression and every value it walks, and to report a failure, which takes the same stack however
deep the value it is in. A budget equal to the free
stack is too large by that much: the check passes on the last frame that fits and the next one
does not.

On `wasm32-unknown-emscripten` the free stack is one call away:

```rust,ignore
use nx_ir_runtime::RuntimeOptions;

/// The limits of one call into the runtime, made from here.
fn options() -> RuntimeOptions {
    unsafe extern "C" {
        fn emscripten_stack_get_free() -> usize;
    }
    // What the runtime uses between two checks of its budget, and to report that it met it.
    const MARGIN: usize = 32 << 10;
    RuntimeOptions {
        max_stack_bytes: unsafe { emscripten_stack_get_free() }.saturating_sub(MARGIN),
        ..RuntimeOptions::default()
    }
}
```

Build the options where the call is made, not once at startup: what is free depends on how deep
the host is when it calls. The budget covers every walk a call that takes options makes:
evaluation, the check of a value against a type, the conversion at the host boundary, a
comparison of two values, and the check of how deeply state nests. The calls that take no options
(`apply`, `merge`, `diff`, `Program::changed`, `restore_component_instance`, and
`ComponentInstance::same_handler` and `bound_handler_is`) walk under the default budget, so a host
that cannot give them a mebibyte keeps the values it hands them shallow. The crate itself has no `unsafe` and nothing specific to a platform, so
it builds for `wasm32-unknown-emscripten` and `wasm32-wasip1` as it is, and CI checks both.

**Set `max_operations` for any code you did not write.** It is the only limit that bounds work and
allocation: three nested loops over ranges of a thousand run a billion bodies inside the others,
and a function that doubles a list on each of its 100 permitted calls asks for 2^100 items, an
allocation failure that aborts the process. An operation is a unit of work on a value: a node
evaluated, an item placed in a sequence a node builds or bound to a content parameter, 64 UTF-16
code units of a string a concatenation produces, a value checked against a declared type, a pair
of values an equality compares, or a value written for the host, with text read or written
charged by its length, as `docs/nx-ir-format.md` defines them under
*Evaluation cost*; the TypeScript runtime counts the same number and stops at the same place. One
budget covers one call of a method, for `dispatch_component_actions` the whole batch and the render
after it, and each call starts with the whole budget. `restore_component_instance` evaluates no
node and takes no options.

```rust
use nx_ir_runtime::{Program, Result, RuntimeOptions};
use nx_value::NxValue;

fn run_tool(program: &Program, input: NxValue) -> Result<NxValue> {
    let options = RuntimeOptions {
        max_operations: Some(100_000),
        ..RuntimeOptions::default()
    };
    program.evaluate_function("tool", &[input], &options)
}
```

The rules are written so that every step that touches a value in proportion to its size is charged
in proportion, and the time and the memory of a call are proportional to its count. It is a claim
about every step of the runtime, and review has several times found a step that broke it, each
time through a large or unusual value a host passed at `object`. Four things back it now: the
input limit, which bounds what a step nobody has found can cost; a differential test that runs
generated host values through this runtime and the TypeScript one and requires the same count,
input size and failures; bounds on this runtime's allocations for every generated case; and a
time report, which does not block a merge, of cases whose time grows faster than their count. What
is still open is the list of known findings in `crates/nx-codegen/tests/cost/mod.rs`, and steps
driven by a value a program builds, which only fixed probes exercise; `docs/nx-ir-format.md` has
the details under *Validation against generated host values*. So treat the budget as the first
limit on code you did not write, set `max_input_size` beside it to bound what you hand that code
(see *The input limit* below), and keep a limit of your own on time and memory as well. The same
holds for a
value held in many places too: a record that names one value twice, forty levels deep, costs a few
hundred operations to build and is 2^40 values to anything that walks it, so the type check, the
equality and the conversion for the host that walk it are what pay. The one walk the runtime makes
for itself, the check that state nests no deeper than 256, looks only at the fields a patch
supplies and remembers, for the call, what it found under each shared value. Typed data is
checked each time it meets a type: a list of `n` items returned through `k` calls that declare
their result costs about `k × n`. Two lists are compared item by item up to the first pair that
differs, so two long lists that differ early are cheap to compare; two records are compared field
by field to the end under a budget, so that the cost does not depend on the order fields are held
in. The result is the same either way. A budget failure made for a type check, or for the result
written, names its declaration and has no span, since it belongs to no node.

### The input limit

`RuntimeOptions::max_input_size` bounds what the host hands one call. The *input size* is defined
in `docs/nx-ir-format.md`, under *Input size*, and is measured the way a value written for the
host is charged: one for each value, a list, an empty one and a `null` included, and one more for
every 64 UTF-16 code units of a string, of a type name and of each field name. It covers every host
value passed to a method that takes options: the arguments of `evaluate_function`; the function
record and the arguments of `call_function`; the props and the content of
`construct_component_descriptor`; the props of `initialize_component` and the state of its
`ComponentInit`; the props and the state of `evaluate_component`; the batch of
`dispatch_component_actions`; the state of `normalize_component_state`; and the state and the patch
of `apply_component_state_patch`. A map of props, of state or of arguments by name is measured as
one record. An instance is not input, and `restore_component_instance`, which takes no options,
keeps the bounds it has.

A call whose input is larger fails with `nx-ir-resource-limit` naming `maxInputSize`, before the
program is looked at and before anything is converted, so it is reported ahead of any other fault
of the call, a batch is measured whole before its first entry runs, and input that is refused is
not copied. The diagnostic names no declaration. The measuring pass builds nothing, does not
recurse and stops as soon as the size passes the limit; text far longer than the limit allows is
refused from its byte length without being read. The input limit is applied before the nesting
bound: input over the limit is reported for its size, and input within it that nests more than 256
deep is still refused for its nesting. Unset, nothing is measured, and the limit charges nothing
to the budget. The TypeScript runtime measures the same size, so the same input is refused under
the same limit in both.

Choose it together with the budget. Every step the runtime takes is meant to be charged in
proportion to the values it touches, and the limit is there for one that is not and that nobody
has found: with a budget `B` and a limit `C`, a step that does work in proportion to a host value
for a fixed charge costs at most about `B × C` in one call. At a budget of 100,000 and a limit of
1,000 that is about 10^8 values or 64-code-unit pieces of text, where without a limit it had no
ceiling. What the limit does not bound is a step driven by a value the program builds itself,
which is bounded by the budget squared, and the state an instance holds, which is bounded only
when every call that wrote it had a budget. So keep the limit on time and memory as well.

`input_size` measures one value as the limit does, without a call, and `record_input_size` a map
of named values as the one record a call measures it as, so a host can hold one part of what it
passes to a number of its own. With a limit each stops as soon as the size passes it and returns
some number greater than the limit. A list measured as one value is one more than its entries add
to a call that takes them as arguments, content or a batch.

### What a call used

Share a `Usage` with a call through `RuntimeOptions::usage` and the runtime reports what the call
used: `operations()` when a budget is set, and `input_size()` when an input limit is set and the
input was within it. The report is cleared when the call begins and filled when it ends, whether
it succeeds or fails. For a call that succeeds the operations are its count, the least budget it
succeeds under; for one that fails they are what was charged before the failure, never more than
the budget.

```rust
use nx_ir_runtime::{Program, Result, RuntimeOptions, Usage};
use nx_value::NxValue;
use std::sync::Arc;

fn run_tool(program: &Program, input: NxValue) -> Result<NxValue> {
    let usage = Arc::new(Usage::new());
    let options = RuntimeOptions {
        max_operations: Some(100_000),
        max_input_size: Some(1_000),
        usage: Some(Arc::clone(&usage)),
        ..RuntimeOptions::default()
    };
    let result = program.evaluate_function("tool", &[input], &options);
    println!(
        "tool used {:?} operations on an input of {:?}",
        usage.operations(),
        usage.input_size()
    );
    result
}
```

Nothing is counted for the report alone: with no budget `operations()` is `None`, so a host that
wants the count and no limit sets a budget it cannot reach. That is how to choose a budget from
measurement, by running the programs you mean to allow and reading what they cost:

```rust
use nx_ir_runtime::{Program, Result, RuntimeOptions, Usage};
use nx_value::NxValue;
use std::sync::Arc;

fn budget_for(program: &Program, representative_inputs: &[NxValue]) -> Result<u64> {
    let usage = Arc::new(Usage::new());
    let options = RuntimeOptions {
        max_operations: Some(u64::MAX),
        usage: Some(Arc::clone(&usage)),
        ..RuntimeOptions::default()
    };
    let mut most = 0;
    for input in representative_inputs {
        program.evaluate_function("tool", std::slice::from_ref(input), &options)?;
        most = most.max(usage.operations().unwrap_or(0));
    }
    // Headroom over the largest count measured.
    Ok(most.saturating_mul(4))
}
```

`RuntimeOptions` is `Clone` and no longer `Copy`, since it can hold the shared report. Calls that
run at the same time and share one `Usage` overwrite each other; give each its own.

### Where records came from

Share an `Origins` with a call through `RuntimeOptions::origins` and the runtime reports where each
record of the call's value was constructed, which is what links a preview back to the source:
clicking a question in the output finds the element that built it. When `evaluate_function`,
`call_function`, `initialize_component`, `evaluate_component` or `dispatch_component_actions`
succeeds, `entries()` holds one `OriginEntry` for each record of its value, or of its rendered
output, that has an origin:

```rust
use nx_ir_runtime::{ComponentInit, Origins, Program, Result, RuntimeOptions};
use nx_value::NxValue;
use std::collections::BTreeMap;
use std::sync::Arc;

fn show_origins(program: &Program, props: &BTreeMap<String, NxValue>) -> Result<()> {
    let origins = Arc::new(Origins::new());
    let options = RuntimeOptions {
        origins: Some(Arc::clone(&origins)),
        ..RuntimeOptions::default()
    };
    program.initialize_component("Greeting", props, &ComponentInit::default(), &options)?;
    for entry in origins.entries() {
        // `path` is the record's JSON pointer within the rendered output: "" for the output
        // itself, "/Children/0" for the first of its `Children`. `source` is the module identity
        // and the UTF-8 byte span, in that module's source, of the element.
        let span = &entry.source;
        println!("{} {}:{}..{}", entry.path, span.identity, span.start, span.end);
    }
    Ok(())
}
```

A record's origin is the element expression that constructed it, or the range expression for a
range, and it stays with the record wherever the program takes it: bound to a name, passed as a
prop or an argument, held in state, placed in a list, returned. So a question a module declares
once and a component shows through `<Step question={roleQuestion} />` points at its own
`<SingleChoice … />`, not at the `Step`, and every record a loop builds points at the one element
in the loop body. A record `apply`, `merge`, `diff` or an update record builds takes the expression
that built it as its origin. Entries are in the order of the walk that numbers handler tokens:
depth first, a record before its fields, a list's items in order and a record's fields by name.
They are the TypeScript runtime's entries for the same call, which the corpus checks.

Spans come from the images' debug sections, so a record of a module whose image was built without
one has no origin and a report over stripped images stays empty; that is not an error. The report
is cleared when a call begins and filled when it succeeds, so a call that fails, and every other
call, leaves it empty. The internal record is given its module and node only in a call given a
report, so a host that never asks pays nothing, a record built during a call given none has no
origin later, and neither does a record the host passes in. A record rebuilt from another keeps its
origin in every call, so an instance keeps the origins of its state through every dispatch,
reported or not. An instance restored with `restore_component_instance` has none: the serialized
form does not hold origins, so a record of its state has an origin again only once a call given a
report builds it again. The report changes
neither a call's operation count nor its value, and records with origins are equal to records
without. Calls that run at the same time and share one `Origins` overwrite each other; give each
its own.

The crate has no performance harness, so the cost was measured with a timing loop over the
`question-flow` lifecycle, initialization and its 30 dispatches, linked once: a release build, the
median of 61 samples of 20 lifecycles, in three runs alternating with the revision before origins,
on one Linux x64 machine. A lifecycle took about 1.9 ms. Without a report it took what it took
before origins, within 2% either way (+0.6%, −0.6%, +2.0%). With a report, over images with their
debug sections, it took 3% to 6% more (+4.3%, +5.6%, +3.0%).

## Diagnostics

Every API returns `Result<_, NxIrRuntimeError>`. The error holds one or more diagnostics, each
with a `code`, a `message`, the declaration the failing expression belongs to as `identity::name`
when evaluation had reached one, and the expression's span when the image carries its debug
section. An `nx-ir-resource-limit` diagnostic also carries `limit`, a `Limit` holding the name the
table under *Limits* gives and the limit's value, so a host tells an exhausted budget from runaway
recursion without reading the message; no other diagnostic carries one. The runtime never reads a
source file and never panics on an image, a host value or an instance.

A diagnostic for a failure in an argument of the function a host called, through `call_function`
or `evaluate_function`, carries `argument`, the declared name of the parameter the value was
passed for, whether the arguments were passed by name or by position:

```rust
use nx_ir_runtime::{Program, RuntimeOptions};
use nx_value::NxValue;
use std::collections::BTreeMap;

/// The parameter a refused call's argument was passed for, if the failure is in an argument.
fn refused_argument(
    program: &Program,
    function: &NxValue,
    args: &BTreeMap<String, NxValue>,
) -> Option<String> {
    // `{ "teamSize": "five" }` for `findPlans(teamSize:int)` fails with `nx-ir-boundary-type`,
    // and its diagnostic's `argument` is `teamSize`.
    let error = program
        .call_function(function, args, &RuntimeOptions::default())
        .err()?;
    error.diagnostics.first()?.argument.clone()
}
```

It is `Some` for a value that does not fit its parameter's type, at any depth inside the value,
for a `Function` record in the value that names no function, and for a required parameter given
nothing. It says the failure is in what the host passed, so it is `None` for everything else,
even when the runtime finds the failure while it checks an argument: a failure a default raises
(a record's defaults are filled in while the argument that holds the record is checked), a
resource limit whenever it is reached, a failure in the body or the result, more positional
arguments than the function has parameters, the `Function` record `call_function` is given to say
which function to call, and a failure of any other entry point. The TypeScript runtime names the
same argument for the same call, and the conformance corpus holds the two to it.

| Code | Reported when |
| --- | --- |
| `nx-ir-format`, `nx-ir-schema-version`, `nx-ir-malformed` | The bytes are not an image, are of another schema version, or break the format. |
| `nx-ir-runtime-abi`, `nx-ir-required-feature` | The image needs a runtime ABI or a feature this runtime does not implement. |
| `nx-ir-duplicate-declaration`, `nx-ir-entrypoint`, `nx-ir-reference` | The module's declarations, entrypoints or references are inconsistent. |
| `nx-ir-link-missing-module`, `nx-ir-link-version`, `nx-ir-link-identity`, `nx-ir-link-missing-declaration`, `nx-ir-templates-link`, `nx-ir-prelude-image` | Linking failed. |
| `nx-ir-unlinked` | A module that names other modules was used as a program without linking. |
| `nx-ir-missing-entrypoint`, `nx-ir-component` | The name is not a function or component entrypoint, or the instance belongs to another program. |
| `nx-ir-arguments`, `nx-ir-call`, `nx-ir-function-value` | A call has the wrong arguments, or its callee is not a function. |
| `nx-ir-boundary-type`, `nx-ir-boundary-field`, `nx-ir-schema` | A value does not fit the type of the site it reached. |
| `nx-ir-state-field`, `nx-ir-state-patch` | A state patch names an unknown field or is another component's update record. |
| `nx-ir-handler-token`, `nx-ir-handler-result`, `nx-ir-component-action` | A dispatch entry names no handler, a handler returned something that is not a record (an empty result is fine, and does nothing), or the component does not emit the action. |
| `nx-ir-duplicate-key` | Two items of a loop in a session's output have the same key. The diagnostic prints the key and suggests `key i`. |
| `nx-ir-division-by-zero`, `nx-ir-number`, `nx-ir-operator`, `nx-ir-type` | An operator met an operand it cannot take. |
| `nx-ir-member`, `nx-ir-slot`, `nx-ir-for`, `nx-ir-record`, `nx-ir-union`, `nx-ir-intrinsic` | An expression could not be evaluated as written. |
| `nx-ir-resource-limit` | A limit above was exceeded. |

## Tests

`cargo test -p nx-ir-runtime` runs the template engine's build over every corpus entrypoint and
lifecycle start against a model that shares no code with it (the root evaluated by the
value-evaluation methods, each authored component replaced by what the bare lifecycle renders),
with `render_once` checked against the first batch in value and in fuel, and the session scripts
of `specs/value-stream/runtime`, whose batches are pinned byte for byte
(`tests/session_scripts.rs`), with the meter reports beside them compared under
`--features metered`, which CI also runs; the engine's scenarios that compile NX source are in
`cargo test -p nx-api --test codegen_parity ir_session`. It also runs the conformance corpus in `specs/ir-conformance` (every
entrypoint and lifecycle, with and without debug sections, with and without an origins report),
`tests/origins.rs` (the origin of a record built in a loop, shown through a step, built by a
library or by `apply`, held in state through a dispatch given no report, passed back by the host
and restored, a function value passed back from the state, the reports of `call_function` and `evaluate_component`, and the report over
stripped images and after a failure), the damage runs (every truncation of
every corpus image, and every cell of one image overwritten), the preparation and linking
tests, and `tests/allocation.rs`, which counts the bytes a refused concatenation allocates to show
that the budget is charged before a string is built, and the bytes refused input allocates to show
that it is measured before it is copied. The tests that compile NX source, including
the differential run against the interpreter, need the compiler and live in `nx-api/tests/codegen`
(`cargo test -p nx-api --test codegen_parity ir_runtime`), as do the session's update scenarios
(`cargo test -p nx-api --test codegen_parity ir_session_update`). Beside them, a differential
stress test (`cargo test -p nx-ir-runtime --test session_stress`) drives a session over every
scripted root with seeded random taps, flushes, resets, argument changes and environment changes,
and after each flush checks it against the rebuild model, a session started from the same
arguments, environment and state: a mirror reads the same value, the two hold the same component
state, and two handlers drawn at random do the same in a clone of each. An environment change
sets some of the environment values the program declares to values drawn by the kind of their
defaults and clears the others; an argument change draws from the values the root's script gives
it. One seed in three runs with `maxLiveNodes` just above the first build, and half of those with
`maxLiveItems` just above it too, so some flushes fail and the session restores; after each flush
the live items must be what a walk of the tree counts. A flush right after a flush must write nothing. `NX_SESSION_STRESS_SEEDS` and `NX_SESSION_STRESS_ITERATIONS` set how much it runs
(4 seeds of 40 steps for each root by default), `NX_SESSION_STRESS_BASE_SEED` the first seed (1 by
default, so a pull request's run always tries the same seeds), and `NX_SESSION_STRESS_SEED` runs
one seed. A failure names the seed, the step and the root. The nightly `thorough.yml` workflow
runs 500 seeds of 100 steps, split between four jobs, from a base seed it derives from the run's
id, so each night tries new seeds; it can also be started by hand with other counts, a base seed and a branch, and its job
summary gives the base seed and the command that reruns a failing seed.
The cost tests remain in `nx-codegen`; they run generated host values
through this runtime and the TypeScript one and hold this runtime's allocations to its counts
(`cargo test -p nx-codegen --test cost_differential` and `--test cost_allocation`).
