## Context

- **The plan.** NX moves to templates with prop-level holes, per-hole reactivity and a binary change
  stream to hosts. Rust comes first (this phase), then a TypeScript port with byte-identical streams
  (phase 4), then hosts (phase 5), then performance work (phase 6).
- **What exists.**
  - `ir-templates` (#90): every construction is a template node with static entries and value,
    items, default and spread holes. A test-only expander proves templates rebuild values.
  - `value-stream` and `dom-applier` (#91): packed u32 cells, ten ops, stream templates derived from
    IR templates by a fixed rule, a positional reference producer, two mirrors and `DomApplier`.
  - `reactivity` (#78): tracked reads, revisions, the equality cutoff and kept derived results with
    variants. Today they serve `InstanceTree`, whose unit of work is a whole component render.
  - `type-keys` (#94): `key` clauses and `for … key …`, with the loop's key as a trailing operand
    behind `keys-v1`. It is merged, so Decision 6's prerequisite is met.
  - `place-scoped-environment` (#95): markup reads the environment where it is placed. A markup
    node that reads the environment where its place is not known is wrapped in an `envContent` node
    (kind `33`, behind `environment-v4`) and captured as a *markup formula*, which ordinary
    evaluation runs where its value ends up. That change lists what this one has to change;
    "Changes from `place-scoped-environment`" below says where each item landed.
- **What is wrong with today's shape.** A host walks output, chooses a key per place, visits each
  descriptor and diffs the nodes `take_changes` lists. A changed prop renders a whole body. No host
  in this repository uses `InstanceTree`.
- **Decided by the owner, not reopened here:** type-level `key` clauses and `for … key …`; one
  implementation specialized over a zero-cost `Meter`, with guards always on and a metered build;
  hybrid state (each component lives on one side, with its state); Rust first.

The spec deltas are normative. This document gives the reasons.

## Goals / Non-Goals

**Goals:**

- The Rust runtime produces valid value streams from a running program, and only for what changed.
- The rules for a hole that runs alone are exact where it meets `provide`, formulas and handlers.
- Streams are deterministic to the byte, so phase 4 can compare them.
- A cost model that cannot be switched off (guards) and one that can be measured (metered build).
- `InstanceTree` is gone, with its tests and stress run retargeted.

**Non-Goals:**

- The `key` grammar, type rule and IR operand, and how a key is emitted (Decision 6).
- The TypeScript engine (phase 4) and moving hosts (phase 5).
- Server components and their transport (Decision 21 only keeps the door open).
- Changing the value-evaluation APIs, their operation counts or the TypeScript runtime.
- Time profiling UI, a metered CLI, and metering in released bindings.
- Saving and restoring a session.
- Constant folding and normalized static values in the image (Decision 17).

## Decisions

### 1. One engine in `nx-ir-runtime`, two modes

The engine lives in `crates/nx-ir-runtime/src/session/`. It reuses the evaluator for hole expressions,
`environment.rs` for lookup, and `kept.rs` and `reuse.rs` for derived results. `nx-ir-runtime` gains
one dependency, `nx-value-stream`, for the schema, the stream-template derivation and the wire
encoder. That crate depends only on `nx-ir` and `nx-value`, so the runtime still builds without the
compiler.

`nx-ir-runtime` is published to crates.io, and `nx-value-stream` is `publish = false` today, so the
dependency would fail packaging from the first stage A commit that adds it. `nx-value-stream`
therefore becomes the fourth published runtime crate, in stage A, before the dependency is added: it
joins `runtimeCrates` and `internalDependencies` in `scripts/runtime-crates.mjs`, the release and
publish workflows, the WebAssembly build check and `verify-crates.mjs`. Its development dependencies
on `nx-program` and `nx-codegen` are path-only and must be left out of the package. A Rust host needs
the crate anyway, for the mirror and the dispatch encoder (Open Question 11).

`Program::render_once` is `Session::start` with tracking off: no records, no cells kept, and the
result returned as a value instead of a batch. It runs the same instantiation code and makes the same
meter counts, which is what lets phase 6 measure evaluate-once (finding 7).

```rust
let (mut session, first) = Session::start(program, root, environment, &options)?;
host.apply(&first);
let report = session.dispatch(&dispatch_bytes)?;   // effects, stale tokens
if let Some(batch) = session.flush()? { host.apply(&batch); }
```

*Alternatives.* A new crate `nx-session` would need the evaluator's internals made public, and an
unpublished one would keep the session away from the Rust hosts it is for. Rebuilding
`evaluate_function` on templates now would change operation counts that the TypeScript runtime must
match before phase 4, so the value-evaluation APIs stay untouched.

### 2. Fragments: a construction is lazy until placed

In the engine, a construction node that is the root of a stream template or of an authored component
yields a *fragment*: the template, the scope it was made in, a few captured slots, the overrides
written around it (`around`, for its handlers) and the overrides stamped on it. None of its holes
run. Placing it instantiates the template, in the environment of the place (Decision 8).

This is the engine's form of the rule `place-scoped-environment` set for ordinary evaluation, and it
is wider on purpose. Ordinary evaluation defers only markup the compiler wrapped in `envContent`:
markup that reads the environment where its place is not known. The engine defers every construction
that roots a template, wrapped or not, because per-hole reactivity needs it. The two agree, since
markup the compiler does not wrap either reads no environment or is placed where it is written. An
`envContent` node is therefore nothing special to the engine: it yields the fragment of its body,
which roots a template of its own, and it is no computation.

This one rule gives per-hole reactivity everywhere:

- The computation that builds `<Panel text={label} />` does not read `label`. Only the `text` hole
  does.
- `RowView(row, selected)` in a loop body returns a fragment of the `tr` template. When the call runs
  again it returns a fragment of the same template, so the instance is kept and only the captures
  that differ are written.
- Content a parent builds and a child places keeps reading the parent's cells for its slots, and
  reads the child's overrides for its environment.

Anything that needs a fragment's contents forces it: a member read, a pattern that tests fields,
`==`, text, an external function's argument, and every value a handler returns or a state default
gives. That is the list of operations that run a markup formula, and the two stay the same. A
fragment is one item of a known type, so iteration over a list that holds it, counting, the presence
operators and a pattern that tests no fields do not force it. Forcing markup evaluates it in the
environment of the forcing computation, with its stamps nearer. Inline records are never fragments.
They are data and evaluate eagerly, where they are written. A record that roots a template is a
fragment, and still data: its own holes run in the environment it was made in, and only the markup
it holds reads the place.

*Cost of the rule.* A fragment that is never placed or forced is never evaluated, so a failure only its
holes would raise is not raised. Ordinary evaluation raises it. The spec states this, and the model in
the tests avoids it (Open Question 2).

*Alternatives.*
- **Eager values and a tree diff.** Run the hole, build the whole element subtree as a value, diff
  against the last. Simple, but a hole that returns a 1,000-row table reads everything its rows read,
  and nested templates have no holes of their own. This is `InstanceTree` with smaller units.
- **Compiler-marked blocks.** New IR node kinds for blocks and a per-hole read set. It changes the
  format in a phase whose format is meant to be settled, and tracking at run time already gives exact
  read sets.

### 3. Scopes, cells and owners

A scope holds slots as cells. Three things make scopes: a component instance (props and state), a row
of a `for` block (item and index), and a placed fragment (its captures). A slot a scope does not bind
is read from the scope it was created in, so a row's `li` reads `row` from the row and `title` from the
component.

A fragment captures only slots bound by a function call or by a loop outside a block position, because
those frames are gone when the call returns. Slots of live scopes are referenced, not copied. Copying a
prop would leave a placed instance stale when the prop changes and its builder does not run.

Every scope has an owner: the component instance (or the root) whose body, or a function it called,
created it. The owner decides which state a handler reads and which overrides it captures (Decision
9).

A fragment never outlives the scope it was made in, because a fragment can only travel down: through
props, content, captures and stamps. Everything a handler returns (a state patch, an emitted action,
a host effect) is forced at every depth first, so what travels up or into state is data, a snapshot.
That is what makes one pre-order pass enough (Decision 11): no unforced fragment can sit above the
cells it reads. A forced value that holds an authored component's descriptor still renders when it
is placed, from the descriptor's fields as fixed props.

### 4. Holes are computations, and block positions give structure

Each IR hole is one computation with a record of what it read. At a *block position* (a hole on a
stream node, a component's body, and recursively a branch, a loop body, a provide body or a sequence
element) four node kinds are structural:

| Node | Block | Its own computation | What stays when it runs again |
| --- | --- | --- | --- |
| `if`, `ifIs` | if block | the condition or scrutinee | the branch, when the same one is selected |
| `for`, `forRange` | for block | the iterable | rows matched by key or position |
| `envProvide` | provide scope | one per override | the body, always |
| `array` | sequence | none | each element by itself |

Anything else is a leaf: one computation whose items are matched with the old ones by position.

Blocks are normative, not an optimization, because the number of hole runs is part of the metered
report and of fuel, and both must match in phase 4.

*Alternatives.* Hole-only granularity (a `for` hole runs every body again) makes "select a row" cost
every row's body. Tracking every sub-expression costs memory per node and gives nothing a block does
not.

### 5. Reconciliation: position, key, and a stated move rule

A leaf matches by position: same template, same creating scope, keep the instance. A for block matches
by key. The ops are removes, then moves, then inserts.

Moves keep the longest increasing subsequence of old positions and move the rest. The spec fixes which
subsequence (left-to-right scan, smallest tail per length, read back through predecessors), so two
runtimes write the same moves. Swapping two of 1,000 rows is 2 moves and rotating the first row to the
end is 1.

*Alternative.* A forward pass that moves whatever is wrong at position `i` is a few lines and needs no
rule for ties, but it writes 996 moves for the swap, which is a standard benchmark step.

### 6. The `key` feature is a prerequisite change, `add-type-keys`

**Recommendation: a small change of its own, merged before stage B of this one (Decision 22).**

- It is a language feature with its own surface: the `key` clause grammar in the one parser
  (tree-sitter) and the two highlighters, the field-not-path and inherited-field rules, the key-type
  rule, diagnostics, hover, docs and a required IR feature, `keys-v1`. There is no key type: no
  `T.Key`, and no generated C# or TypeScript type changes. None of that needs a runtime.
- It has three other users (component state, Update records on lists, Visual identity) that are not
  part of this phase.
- `add-template-ir` already listed "type-level keys and keyed `for`" as a separate change before
  phase 3.
- This change is already three pull requests.

What this change assumes from it, and nothing more: the `for` and `forRange` nodes gain one optional
trailing key node behind `keys-v1`, which the compiler fills from `for … key <expr>` or from the item
type's `key` clause (`key email`, `key { workspace email }`), its own or inherited. Absent means
position. The key reads the loop's item and index slots, so it is evaluated with the item and its
index bound, before the item is matched to a row, not in a row's scope. It may read the index:
`for m, i in ms key i` is legal and matches as position does, so nothing here assumes a key is
independent of position. Its value is a scalar, a list (a composite key) or a record (a key field
whose type is a record of key types), compared as values are written. `add-type-keys` already links
the key, captures what it reads and lists its feature, and the value-evaluation APIs skip it. This
change evaluates it and does not change how it is emitted.

The runtime side is specified here and is implemented and tested here once the operand exists: keyed
rows, the move rule, when a key is evaluated, what it costs, and `nx-ir-duplicate-key`. A for block
evaluates each item's key once per run of its iterable, before matching, as part of the iterable's
computation. The key's nodes cost what any node costs in a session. Matching costs one `key` event per
item, whose fuel is what the `nx-ir-format` comparison rule charges for comparing the key with an equal
copy of itself, so a wide record key pays for its width and two runtimes count it alike whatever
structure they look keys up in. The value-evaluation APIs evaluate no key, so their operation counts
and the corpus `operations.json` don't move. A duplicate fails with `nx-ir-duplicate-key`, which
prints the key as written and names the item's type when its key clause supplied the key, or says
the loop wrote it, and suggests `key i`: every loop over a keyed type now has a key it never wrote,
so a list that repeats an item fails where it rendered before. A runtime tells the two apart by the
key's debug spans, since a type's key carries the whole loop's span; an image without its debug
section names the item's type and says the key is the loop's or that type's. A keyed image that does
not list `keys-v1` is refused by the reader, which this change tests.

`add-type-keys` is a prerequisite of *archiving* this change, not of starting it: the keyed
requirements here would otherwise enter the main specs with nothing able to satisfy them. Stages A and
B can land with positional rows, and the keyed tasks (section 7, and the keyed part of the stress
test) follow as a small pull request once the operand exists. If the owner decides `add-type-keys`
will not land in time, the keyed text and scenarios move out of this change into that one before
archive, and the positional rule stays (Open Question 1).

### 7. Components are instances

A component instance is a scope with prop cells and state cells, an emit table and a body at a block
position. Prop holes run in the creator's scope and write the cells. Default holes run in the
instance's own frame. State defaults run once at creation and record nothing, so a later prop change
does not reset state. This matches today, where a node initialized again keeps the state it holds.

Output is transparent, as `value-stream` requires: the body's content goes where the fragment was
placed, and no component node or state is sent. Identity is the place: position in a leaf, key in a
for block. Keyed rows therefore keep component state across a reorder, which is the owner's "keys are
also used for component state".

### 8. Environment: a place, provide scopes, and stamps

The environment of a computation is a chain of layers, nearest first:

1. `envProvide` nodes being evaluated inside the computation itself;
2. provide scopes around its position;
3. overrides stamped on its instance's fragment;
4. the environment of the place the fragment was put, and so on up;
5. root values, entry-module provides, defaults.

The list is by *position*, never by where the fragment was made. A fragment made in `Page`'s scope
and placed by `Box` under `provide env.mode="box"` reads `"box"`, and its slots still read `Page`'s
cells. That is the owner's decision of 2026-12-04, made in `place-scoped-environment` for ordinary
evaluation, and it closes review finding RF36. It matches SwiftUI's environment, Compose's
`CompositionLocal` and React context. What a fragment keeps from where it was made is only `around`,
the overrides its author wrote around it, for the handlers its holes make (Decision 9). Layers 2
and 3 are the same thing seen from two sides: a provide scope around a position stamps the fragments
that pass through it, and the stamps are what the instance reads.

Two things are not markup and stay where they are written:

- **Data.** A record or union case that roots a template is a fragment whose holes run in the
  environment it was made in. `<Tab title={env.mode} body=<b>{env.mode}</b> />` built under `"page"`
  and placed under `"box"` has `title` `"page"` and a `b` that holds `"box"`.
- **Expressions in a component use's content.** An `if`, a `for`, a call or text written between a
  use's tags is a hole of the scope that wrote the use, evaluated at the use's own position. Only the
  fragments it yields read the place they end up in. So
  `<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>` picks by the
  caller's surface, and a choice that must follow the place goes inside a component or an element.

Three facts keep this simple:

- **An `envProvide` always splits a template.** It is never a construction node, so it is always a
  hole's node. All holes of one instance therefore share one environment.
- **A `provide` at a block position is a scope.** Each override is a cell written by its own
  computation, which runs outside the scope. When the cell changes, only computations that found a
  value through it are marked. The body is not run again.
- **A `provide` inside an expression behaves as today.** It pushes layers while it is evaluated and
  stamps its overrides on the fragments its result reaches, as it stamps `$env` on descriptors now.
  The stamps become cells of the instance when the fragment is placed.

```nx
component <Page /> = {
  state { mode: Mode = light }
  provide env.colorMode={mode} {      // provide scope; the override is one cell
    <Header />                        // only holes that read env.colorMode run when mode changes
    <Body />
  }
}
```

*Formulas* (`environment-values`: "every environment value is computed where it is read") need no new
rule beyond naming the reader: the hole that reads `env.gap` evaluates the formula, in its own
environment, and the formula's reads are that hole's reads. The override's computation only captures
the formula and reads the locals it captures. So a root change to `space` runs readers of `env.gap`,
never the provide scope, and an override nearer one reader affects that reader alone.

*Alternative.* Treating every `envProvide` as an expression (stamping only) would run a whole provide
body again when an override value changes, which is exactly the coarse render this phase removes.

### 9. Handlers

A handler is made by the computation that evaluates its node. Today's capture rule already says what
that computation depends on:

| The handler captures | The computation reads |
| --- | --- |
| the slots its node reads, except its owner's state | those cells |
| nothing more, when the node has no environment flag | nothing more |
| the written overrides around it, when flagged | those override cells |

State is read live at dispatch, so a tap that changes `taps` does not make
`<State.Update taps={taps + 1} />` again and the button keeps its token.

A handler in a fragment that another instance places is still its author's code. It captures the
fragment's `around` and the provides inside the fragment, never the stamps or the place, and it runs
against the owner of the scope that made the fragment, reading that owner's state live. The instance
tree needed a recorded builder node and a `token` on each formula to find that owner
(`place-scoped-environment`, Decision 7). A session does not: an instance holds its fragment's
creating scope. So a session writes no token on a formula, and it sends no formula at all, because
it renders every authored component and forces what a handler returns.

"Written overrides" replaces "the `envProvide` nodes being evaluated around the node", which assumed
one render call per body. It is the same set: the provide scopes and stamps around the handler that the
handler's owner wrote, plus inline `envProvide` nodes in the same computation. Overrides another body
put around the place are excluded by the owner test, which keeps the rule lexical (`Page`'s handler in
`Box`'s content reads `"page"`).

When a handler is made again, handler equality decides: equal keeps the token and writes nothing;
unequal writes a `SET` with a new token and retires the old one, as `value-stream` requires. A handler
bound for an authored component's emit has no token, since it is never sent.

Rebinding (`component-instance-tree`: "a kept child is rebound to its parent's new handlers")
disappears. It existed because every render made new handler objects and new tokens.

### 10. Dispatch and failure

`dispatch` runs handlers and changes state cells. It runs no hole.

Between a dispatch and the next flush the live tree is behind the state. A handler that runs then
reads the environment by one rule: what a flush computes (override cells, stamps, prop cells,
captures) is as the last flush left it, and what is a source (state, root values) is live. Formulas
and defaults are computed at the read from those. This is today's behavior written down: a handler's
captured values are already snapshots of its last render, and `component-instance-tree` already says
a root change reaches a handler without a render. The alternative, evaluating the place's overrides
afresh for each handler run, would run hole code inside `dispatch`, twice when a flush follows, and
would make a handler see a `provide` value the screen does not show yet (Open Question 12). A handler's results are handled in
order: a state update patches cells; an emit the parent bound runs that handler to its end before the
next result; anything else is a host effect. A root handler's results are all effects, so the tree's
"inert handler" report is gone.

Failure is all or nothing at two levels. A failed dispatch restores state cells. A failed flush
restores the session to its last successful flush and discards every input since. The host's tree is
then still the session's output, which is the fallback: the last good UI plus a diagnostic. Two
things are not rolled back, because the host already has them: the inbound dispatch sequence, so the
host's next dispatch batch is accepted, and effects a discarded dispatch returned. The failure lists
the discarded inputs, dispatch batches by sequence number, so a host can tell which effects belong to
actions that did not take.

*Alternative for a failed flush.* Keep the new state and mark the session broken until a reset. The
reset would fail the same way, and the host would hold a tree that matches no state.

The engine keeps an undo journal for cells, arena slots, records and stream tables during a call. It
buffers ops and writes the batch only when the flush completes.

### 11. Flush: mark, then one pre-order pass

Inputs bump revisions. A flush marks computations from the changed cells through reverse indexes, then
walks the live tree in pre-order, entering only subtrees that hold a marked computation. A marked
computation checks its record first and runs only if an input does not hold.

Pre-order is correct because data only flows down: a computation writes prop cells, captures, row
cells, override cells and placed content, all below it. So a parent always runs before a child it
might drop (`if item? { <Detail name={item.name} /> }` never evaluates `item.name` on an empty
`item`), and one pass is enough.

*Alternatives.* Height-ordered scheduling needs heights kept up to date under moves. Running effects
eagerly at the write (push) re-runs a hole once per changed input.

### 12. Producing the stream

- One batch per flush that has something to send. An empty flush writes nothing and uses no sequence
  number.
- Ops are written in visit order. For each computation: create what its new content needs (children
  before parents, one `INSTANCE` per template instance), then place it.
- Content in a list uses list ops at offsets that count the field's statics and other content. Each
  kind of block has one rule: a leaf sets replaced positions and splices its tail; an if block that
  switches writes one splice; a for block writes creates, removes, moves, inserts.
- A value hole and the root are written whole (`SET`, `ROOT`), with kept nodes placed again.
- Data that holds a fragment or a component's descriptor takes what it holds with it. Two data items
  are *equal as data* when a host would see the same value, with fragments inside compared as the
  same fragment; equal items are kept with everything inside them, and any other pair is replaced
  whole, so the instances inside are dropped and built again from their initial state. Keeping them
  by position inside the data instead would save the state of an `<Editor />` in
  `tab(t, <Editor />)` when `t` changes, but it needs a second matching rule, kept nodes placed
  inside new data, and identity steps through values, all of which phase 4 must reproduce byte for
  byte. Open Question 14.
- A record is data only when its template's derivation is inline, that is, when no child tnode of
  the template is a node. The element then reaches it through a hole, as in
  `let tab(title: string, body: Element) = <Tab title={title} body={body} />`. A record written with
  its element inline, `<Tab title={t} body=<Editor /> />`, is a stream tnode of the template around
  it, or a fragment where it is a template's root (a branch or a function body). Either way a new
  `t` is one `SET` by the `title` hole, and the editor keeps its state. So the rule above
  applies only to records built from values, and only where the whole record is placed. A body that
  places a record's element field (`{tab.body}`) has the fragment itself as its item and keeps its
  state through the leaf rule. A body that places the whole record (`{tab}`), or a hole that sends it
  to the host, replaces it whole when any field changes.
- Data (inline records, records that hold nodes, lists of scalars) is encoded straight from the
  runtime's `Value` and replaced whole. The session never diffs inside data and never calls the
  reference producer, which works on `NxValue` and name-keyed maps (`producer.rs`), the very thing
  Decision 16 removes from this path. The two share the wire encoder and the value rules only.
- `FREE`s come last, in ascending id.

Selecting a row, as cells (sequence 2, `tr` nodes 4 and 13, strings 3 and 9):

```
5343584E 00000001 00000000 00000000 00000000 00000002 00000013   header, 19 cells
FFFFFFFF 00000000                                                no new strings
00000000 00000000                                                no types, no templates
00000002                                                         two ops
00000004 00000004 00000035                                       SET field 0 of node 4 to string 3
00000004 0000000D 00000095                                       SET field 0 of node 13 to string 9
00000000                                                         no frees
```

**The reference producer's goldens.** The owner asked for equality with them where possible. Bytes
cannot be equal: the reference producer writes `CREATE` for every node and keeps authored descriptors
unrendered, and the session writes `INSTANCE` and renders them (`add-value-stream` design, Risks:
"two producers… the mirror's read-back values are the shared check"). So the requirement is equality
of what a mirror reads, for every corpus result with no authored component, and equality with the
models for the rest. The session gets its own goldens, `specs/value-stream/runtime/`, which are what
phase 4 must match byte for byte.

### 13. Node ids are allocated in runs (finding 2: in)

`value-stream` said "a run of `n` nodes takes the lowest-starting run of `n` consecutive free ids".
Freeing every other row leaves thousands of 3-id holes, and each 4-id instance then scans them all.

New rule: ids are allocated and freed in runs. A run of `n` takes the lowest-starting free run that was
allocated as exactly `n`, else fresh ids above the highest ever used. Runs are never split or joined.

- It is a per-length min-heap: an allocation is logarithmic in the free runs of its own length and
  never looks at another length. It is a dozen lines in TypeScript. The test counts comparisons; it
  does not time anything.
- **No existing byte changes.** The reference producer allocates only single nodes, and "lowest free
  single" is the same under both rules. The mirrors never checked the policy. The task list has a test
  that the goldens stay identical.
- Cost: lengths do not share ids, so the id space can reach (number of run lengths) × (peak live
  nodes). Hosts index node tables by id, so that is a bounded amount of slack.

*Alternative.* A LIFO stack per length is `O(1)` but makes ids depend on free order. Lowest-first keeps
the spirit of the old rule.

### 14. Strings are freed when nothing live holds them (finding 1: in)

A session that shows a clock or a counter sends a new string every tick. Without frees the host's
table grows until a reset. The session counts the places that hold each string (fields, list items,
inline values, open-record names of live nodes). Strings named by sent types and templates are pinned.
At the end of a batch, strings at count zero are listed in the freed section, as ascending ranges, and
forgotten. A string that leaves and returns within one batch is not freed (the select-a-row case).

*Alternative.* Free in bulk past a threshold. It saves re-sending a string that leaves and returns in
the next batch, but adds a tunable that both runtimes must share. Start with the simple rule and
measure (Open Question 8).

### 15. Cost model: what lands here (finding 7)

```rust
pub trait Meter {
    fn instantiation(&mut self, site: Site) -> Result<(), Limit>;
    fn hole_run(&mut self, site: Site) -> Result<(), Limit>;
    fn derived_run(&mut self, site: Site) -> Result<(), Limit>;
    fn component(&mut self, site: Site) -> Result<(), Limit>;
    fn call(&mut self, site: Site) -> Result<(), Limit>;
    fn iteration(&mut self, site: Site) -> Result<(), Limit>;
    fn key(&mut self, site: Site, units: u64) -> Result<(), Limit>;
    fn handler_run(&mut self, site: Site) -> Result<(), Limit>;
}
#[cfg(not(feature = "metered"))] type ActiveMeter = GuardMeter;   // fuel only
#[cfg(feature = "metered")]      type ActiveMeter = SiteMeter;    // fuel and per-site counts
```

- **In:** the trait; `GuardMeter` (one fuel subtraction per event); the depth and output guards;
  `SiteMeter` with a deterministic report by source site; the report recorded in the runtime goldens,
  for sessions and for `render_once`; the rows page as a performance-harness workload.
- **Out:** wall-clock profiling beyond an optional, unrecorded time per flush; a CLI or devtools view;
  metered builds of the bindings; policies for untrusted servers.

One implementation, chosen at build time by a type alias, so the evaluator is not made generic and is
compiled once.

Deferred markup costs one event where it is made and the usual events where it is placed: evaluating
an `envContent` node is one hole run at the node's own site (the capture `nx-ir-format` charges one
operation for), and the fragment's instantiation and holes are charged at each place. A hole whose
expression is an `envContent` node is charged its own run as well, as any hole is. A second counter
for captures would be one more thing for phase 4 to match; the node site already tells them apart in
the metered report.

**Fuel is not operations.** The value-evaluation APIs keep their per-node operation budget, which the
TypeScript runtime matches today. A session takes no operation budget: it counts fuel at coarse
points (hole run, instantiation, call, iteration, key, handler, derived result). Fuel is always on, with a
finite default, and is deterministic, so both runtimes stop at the same event. Whether the two models
merge is a phase 6 question (Open Question 6).

### 16. Field indexes on the reactive path (finding 3: in for nodes, deferred for data internals)

- **In.** A stream node is never built as a record: its fields are template field references mapped to
  stream field indexes once per module. Values are encoded to cells straight from the runtime's
  `Value`, with no `NxValue` and no `BTreeMap`. A test build counts name lookups and conversions in a
  flush and expects zero.
- **Deferred to phase 6.** The evaluator's data records stay `Vec<(name, value)>`. Encoding one maps
  names to indexes through a per-type table built once. Making records index-addressed inside the
  evaluator changes every member read and belongs with Decision 17.

### 17. Static values and constant holes (findings 4 and 5: out, phase 6)

- **Precomputed static values.** The stream side already has them: the derivation computes each
  static once per session and sends it once in the template entry, so an `INSTANCE` carries no
  static. What remains is statics the runtime itself reads (a literal prop of an authored component,
  literals in inline records). Each is one literal node. Storing normalized values in the image is a
  format change that pays off together with index-addressed records. Phase 6.
- **Constant expressions.** A hole that reads no source runs once per instance and never again, and
  has no record to keep. Folding the roughly 140 corpus holes in the compiler saves that first run.
  The metered report shows each site's run count, so phase 6 can size the gain before doing it.

### 18. One construction resolver, and link checks (finding 6: in)

RF30 of `add-template-ir` left "what does this node construct" written in the extractor, the reader,
`ir explain`, the expander, and since then the stream-template derivation. The engine would be the
sixth copy. `nx-ir` gets one resolver, and all six use it. Five of them read an image. The extractor
does not: it runs on the in-memory `NxIrArtifact` before the image is encoded, and it finds linked
declarations through the compiler's `CodegenProgram`. So the resolver is written over a small trait
(node operands, a declaration's fields, props, emits and defaults, a union's cases) with two
implementations, image cells and the codegen model. The rules stay in one place, and one table-driven
test runs the same fixtures through both.

The same resolver, asked about a linked module, gives the link-time checks `add-template-ir` deferred
to this phase: `nx-ir-templates-link` when a template's assumptions about a linked declaration no
longer hold (possible under `allow_version_mismatch`).

### 19. Exposure

- **`nx-ffi`:** `nx_session_start`, `_set_arguments`, `_set_environment`, `_dispatch`, `_flush`,
  `_reset`, `_free` over a program artifact handle. Batches are byte buffers; values use the formats
  the library has. No managed wrapper yet (phase 5).
- **`@nx-lang/sdk-wasm`:** the same as exports of the existing module, wrapped as a `Session` object.
  The SDK's rule that it "leaves execution to an IR runtime" is narrowed, not dropped: a session is
  the only execution it offers, and it still evaluates no function and no persisted IR.
  With `@nx-lang/web`'s `DomApplier` this is the first end-to-end path in a browser, which the
  playground can use before phase 4.

*Alternative.* A separate runtime-only wasm module is smaller for a production page. The TypeScript
engine of phase 4 is the production path for the web, so a second module and package is not worth its
release machinery now (Open Question 5).

### 20. Removing `InstanceTree`

`tree.rs` is deleted with `InstanceTree`, `TreeChanges`, `HostEffect` (re-made as the dispatch
report's effect), passes, `is_settled`, `atomically`, rebinding and the two internal lifecycle entries
only the tree used. `component-instance-tree` retires. Its tests become session scripts against the
model, where their scenario still exists (state lifetime, emit routing, environment, kept results),
and are dropped where it does not (keys, visits, passes, rebinding).

The old model could be built on the bare lifecycle because the host chose every key. Now the session
decides identity from block structure, which an evaluated value no longer shows: a keyed row keeps
state across a reorder, and `if a { <Counter /> } else { <Counter /> }` drops it though the output
position is the same. So there are two models. The *build model* is independent of the engine: value
evaluation plus the bare lifecycle at initial state, compared with every first batch. The *rebuild
model* checks everything incremental: it holds source cells and one state per identity path, and
builds the whole output again with tracking off, carrying nothing else over. It builds at the start,
at each flush and at each reset, and nowhere else: a handler between flushes sees what the last flush
computed (Decision 10), so the model runs taps against the handlers of its last build, with state and
root values live. An identity path names everything the session's keep rule tests: block steps, a
leaf item's template and creating scope, a data item by its value with steps inside it, and the
component's declaration at the end. A fragment made in one scope and placed by another instance
hangs from the placing instance, since that is where it lives in the output: its steps follow the
placing instance's path, and the creating scope appears only inside the item's own step. A state is reused only when the whole path matches, so `<B />`
where `<A />` was never gets `A`'s state. It
shares the instantiation code with the engine, which the build model covers, and none of the cells,
records, reconciliation, kept results or rollback, which are what can go stale. The identity path is
normative, so phase 4 implements the same rule.

The stress test keeps its method: a model that caches nothing. It is
renamed `ir_session_stress`, with `NX_SESSION_STRESS_*` variables, and the nightly workflow follows.
Its precision check changes from "a node that rendered had a reason" to "no op of a batch leaves the
mirror as it was".

### 21. Server components are not precluded

No transport is designed. Three properties are kept so one can be added:

- everything in a batch is an id, and tokens carry a side;
- a component instance exchanges only prop values, placed output, emitted actions and its place's
  environment, and nothing outside reads its state;
- a fragment never needs to cross: the side that built it instantiates it, and its output nodes are
  what a relay would carry.

### 22. Splitting the work

One change, three pull requests into `feature/template-runtime`, each green:

| Stage | Content | `InstanceTree` |
| --- | --- | --- |
| A. Build | publish `nx-value-stream`; resolver and link checks; Meter and guards; fragments, scopes, instantiation; `render_once`; first batch; build goldens; model for builds | still present |
| B. Update | cells and records; blocks; reconciliation; environment; handlers; dispatch; flush; string frees; run allocator; rollback; stress test; **remove `InstanceTree`** | removed |
| C. Expose | `nx-ffi`; sdk-wasm; metered report in goldens; performance workloads; docs | — |

Keyed rows land in B when `add-type-keys` is merged, and otherwise as a follow-up.

## Risks / Trade-offs

- **Laziness changes which failures surface** (Decision 2). → Stated in the spec; the model's programs
  avoid it; Open Question 2.
- **Rollback of a live tree is intricate.** → One journal for all mutable tables, and the stress test
  fails operations at random and checks nothing changed.
- **Per-hole records cost memory.** → A hole with no reads keeps none; the metered report and the
  allocation tests show the rest; phase 6 tunes.
- **Selecting a row runs one hole per row.** → It is 1,000 comparisons and two ops. A selector
  primitive would be a language change.
- **Two producers remain.** → The reference producer is a test oracle only, for values without
  components. The session has its own encoder over `Value`.
- **The rebuild model shares instantiation code with the engine.** → The build model does not, and
  covers that code against value evaluation.
- **A fourth published crate.** → `nx-value-stream`'s API becomes public surface. Its version tracks
  the other three.
- **The byte format of updates is fixed here before a second implementation exists.** → The op-order
  rules are stated procedurally, and the goldens pin them.
- **Size.** → Three stages (Decision 22).

## Migration Plan

- Rust hosts replace `InstanceTree` with `Session` and apply batches to their own structure or to a
  `HostMirror`. There is no shim.
- The DrawnUI fiddle's Rust player pins a released runtime and is unaffected until it moves in
  phase 5.
- Images need no change. An image without a templates section cannot start a session and still
  evaluates.
- `nx-ffi` and the wasm module raise their ABI versions.

## Open Questions

All decided. The owner approved the change with each question's recommended answer, so each is
recorded below as decided with that answer.

1. **Is `key` a prerequisite change, and must it land before this change is archived?** Decided, as recommended:
   yes to both. `add-type-keys` is a prerequisite of archive; if it will be late, the keyed text moves
   into it before archive (Decision 6).
2. **Is it acceptable that an unplaced fragment's failure is not raised?** Decided, as recommended: yes. It is
   inherent in lazy templates, and both engines will agree.
3. **Should a failed flush discard every input since the last flush?** Decided, as recommended: yes (Decision 10).
4. **Guard defaults:** fuel 10,000,000, instance depth 500, live nodes 1,000,000, batch cells
   16,777,216. Decided, as recommended: start here and adjust from the corpus's metered counts.
5. **Wasm exposure through the SDK module or a runtime-only module?** Decided, as recommended: the SDK module, and
   report its size change in stage C.
6. **Should the value-evaluation APIs move to fuel, or sessions also honor an operation budget?**
   Decided, as recommended: neither now; decide in phase 6 with measurements.
7. **A value hole is written whole with `SET`.** A long list in a single-valued field is re-sent when
   one item changes. Decided, as recommended: accept; such fields are untyped element properties, and list
   content uses items holes.
8. **Strings are freed at the end of the batch that drops them.** Decided, as recommended: accept, and revisit if
   the harness shows churn.
9. **Emits run depth-first, in result order.** `InstanceTree` batched them per node. Decided, as recommended:
   depth-first; it needs no batching rule, and tokens no longer retire on render.
10. **`fiddle-nx-rust-language` still says "instance tree".** Decided, as recommended: leave it until the player
    moves in phase 5, since it describes a host that pins a released runtime.
11. **Should `nx-value-stream` become a published crate?** Decided, as recommended: yes, as the fourth runtime
    crate, in stage A (Decision 1). The alternative keeps the session out of the published runtime.
12. **Which environment does a handler see between a dispatch and the next flush?** Decided, as recommended: what
    the last flush computed for override cells, props and captures, with state and root values live
    (Decision 10).
13. **`component-instance-tree` is kept as a one-requirement tombstone**, because OpenSpec cannot
    archive a spec left with no requirements. Decided, as recommended: keep it; delete the folder by hand later
    if the pointer is not wanted. A delta cannot change a spec's Purpose, so the archive step edits
    it (task 11.5).
14. **Does a component inside a data record that is placed whole keep its state when another field of
    the record changes?** Decided, as recommended: no. Data is replaced whole and takes what it holds with it; it
    is kept, with what it holds, only while it is equal as data (Decision 12). This is about a record
    built from values (inline derivation) and placed as one item. A record written with its element
    inline is a node of a template and keeps state, and so does a body that places `{tab.body}`.
    The other choice keeps
    instances by position inside the data, which is kinder to state and costs a second matching rule
    that both runtimes must share. It can be added later, but it would change recorded streams.

## Changes from `place-scoped-environment`

`place-scoped-environment` (#95) set the rule for ordinary evaluation: markup reads the environment
where it is placed, handlers see the overrides where they are written, and data is computed where it
is written. Its design lists eighteen things this change has to change ("Changes #92 needs"). Each
is recorded here with where it landed. "Spec" is the `reactive-runtime` delta unless another is
named. Stage A code is in `crates/nx-ir-runtime/src/session/engine.rs` unless another file is named,
and its tests are in `crates/nx-api/tests/codegen/ir_session_tests.rs`.

| # | Item | Where it landed |
| --- | --- | --- |
| 1 | A fragment instance uses the environment of its position; the fragment keeps `around`; slots still read the builder's scope | Decisions 2 and 8. Spec: "A construction that yields a node is a fragment…" (around) and "Every position has an environment…" (the position rule). Stage A code: `instance()`, `component_fragment()`, `environment_at()`, `Fragment::around`, `Machine::in_environment`. Stage B: task 4.7 |
| 2 | The test becomes `markup_reads_the_environment_of_its_place`, with a `let`-bound piece, a helper's result, a record field, and a handler that still reads `"page"` | Stage A tests: `markup_reads_the_environment_of_its_place`, `a_fragment_passes_through_the_overrides_of_every_body_on_its_way`, and `a_handler_in_placed_markup_captures_the_overrides_where_it_was_written` and `a_handler_keeps_the_override_it_was_written_under_when_another_body_places_it` (`session/mod.rs`), which pin the capture: empty for markup written under no provide, and exactly the builder's `"page"` entry for the `Framed` root, whose button `Box` places under `"box"`. A build cannot tap, so the handler that reads `"page"` when dispatched is task 5.2 |
| 3 | The build model's values come out placed; the model and the descriptor normalization accept `$content` records | Spec: "The session is validated against ordinary evaluation". Stage A code: `session/model.rs` passes `$content` through; `descriptor()` normalizes props that hold one and `formula()` places it. Test: `a_markup_formula_a_host_supplies_is_placed_where_the_component_puts_it`; the model test over 456 roots |
| 4 | Rewrite the note "Environment by position"; close RF36 | Implementation notes, stage A. review.md: RF36 Fixed |
| 5 | Spec text: the instance's environment is its position's even when its slots are another scope's; scenarios for a plain element in content and a `let`-bound piece; refer to `environment-values` | Spec: "Every position has an environment…", scenarios "A plain element in content reads the placing component's provide" and "A piece held by a top-level value reads each place it is put" |
| 6 | The instance tree is retired: remove or rehome what #95 added for it; a handler made by a fragment's hole runs against the builder's scope's owner; two fragments compare by template, captures, stamps and `around` | Deltas: `component-instance-tree` removes "A handler made by deferred markup runs against the instance that built it"; `reactivity` modifies "Deferred markup belongs to the render that places it" for a session; `rust-ir-runtime` modifies "Rust runtime places markup formulas" (no rebinding); `nx-ir-format` and `value-stream` modify the host form's `token` text. Spec: "A handler is made by a computation…" and the same-fragment test. Decision 9. Stage B: tasks 3.1, 5.1, 8.1, 8.2 |
| 7 | A type check does not force a fragment; keep the two texts in step | Spec: "A construction that yields a node is a fragment…" now says a fragment is one item, never empty, and never takes a default, citing `environment-values`. No code change (`fragment_fits` in `normalize.rs`) |
| 8 | Forcing what handlers return is the settling of #95 | Spec: the same requirement cites "Values written to state, actions and effects are settled" and adds state defaults. Stage A code: `component()` settles state defaults; test `a_state_default_that_holds_markup_is_settled_where_the_component_starts`. Stage B: task 5.2 |
| 9 | Which scope a placed fragment's identity hangs from | Decision 20. Spec: "The session is validated against ordinary evaluation" (the placing instance). Stage B: task 4.9 |
| 10 | A kept top-level value that holds a fragment keeps no instance across environments | Spec: "The session keeps derived results across flushes", with a scenario. Stage A: such a result is not reused at all (Implementation notes), tested by `a_top_level_element_reads_the_environment_of_each_place_it_is_read_in`. Stage B: task 4.2 |
| 11 | The resolver, the template reader and the link checks accept node kind `33`; a hole whose node is `envContent` yields a fragment of its body's template | Delta `ir-templates`: "One helper says what a node constructs". Stage A code: `Engine::content`. Tests: the resolver fixture and corpus (`ir_templates_tests.rs`), `deferred_markup_is_checked_at_link_like_any_template` |
| 12 | Reader marking: a hole of a fragment placed by another instance is a reader under the scope around its place | Spec: "Every position has an environment…" (override cells). Stage B: task 4.7 |
| 13 | The meter table adds the `envContent` capture as one event and charges a fragment's holes at its place | Decision 15. Spec: "The engine is specialized at build time over one Meter" (a hole run at the node's site), with a scenario. Stage A code: `Engine::content`; test `fuel_counts_derived_runs_bodies_and_overrides`. Stage C: task 9.2 |
| 14 | A fragment rooted at a record or union case keeps the environment it was made in | Decisions 2 and 8. Spec: "Every position has an environment…", scenario "A record is computed where it is written…". Stage A code: `Fragment::environment`, `made_in()`, `environment_of()`; test `a_record_that_holds_markup_is_data_computed_where_it_is_written`. Stage B: task 4.7 |
| 15 | The force list loses iteration and type-only patterns | Decision 2. Spec: "A construction that yields a node is a fragment…". Stage A code: `taken_arm` and `eval_equality` in `eval.rs`, `forced()`; test `an_operation_that_reads_markup_runs_it_where_the_operation_is` |
| 16 | An expression in a component use's content stays a hole of the builder's scope | Decision 8. Spec: "Every position has an environment…", scenario "A choice written in a use's content is the builder's". Stage A: no code of its own (the use's content is evaluated with the use); the `text` and `choice` cases of `markup_reads_the_environment_of_its_place`. Stage B: task 4.7 |
| 17 | This change's goldens move | Stage A: `design-tokens-theme` `root` spends 103 fuel where it spent 101, one for the capture at each of its two `envContent` nodes (the root's body, and the body of the `provide` in the outer `Box`), with the same bytes; no other runtime golden moved, since no other scripted root has deferred markup. New scripts: `environment-placed-handlers` `Page` and `Framed`, and five roots of `environment-placed-content`. Stage B: task 6.3 |
| 18 | The mirrors and the `value-stream` and `sdk-wasm` deltas accept the content type kind `6` and `$content` nodes | Deltas: `value-stream` modifies "A formula is sent as a node of the reserved content type" (a session sends none; the mirrors and `DomApplier` accept it); `sdk-wasm`: "The wasm SDK runs a reactive session over a built program". The Rust and TypeScript mirrors accept the kind since #95. Stage C: task 10.4 |

Three things in this list are choices, not transcriptions:

- **The capture is a hole run, not a new kind of event** (item 13). See Decision 15.
- **A session sends no `$content` node** (item 18). The reference producer sends authored
  descriptors unrendered, so it sends the formulas in their props. A session renders every authored
  component and forces what handlers return, so nothing it sends can hold one. The type kind stays
  in the format for the reference producer and for hosts that compose instances by hand.
- **The `token` on a formula's host form is ignored once the tree is gone** (item 6). It named a
  formula in a tree render's output so the node below could find the builder. No other runtime
  writes one. The field stays in the format, so a stream or a stored value that carries one still
  reads.

## Implementation notes

What stage A built, where it reads the design one way out of several, and what it left for stage B.

### Stage A

- **The resolver has four implementations of its module interface**, not two: image cells
  (`ImageSource`), the artifact model (`ArtifactSource`, for `ir explain` and the tests), the
  compiler's model (`CodegenSource`) and the stream schema (`SchemaSource`). The table-driven test
  runs the fixture, and every corpus program that builds as a plain workspace, through the first
  three. A record or union the stream
  schema does not hold derives as a foreign construction, as it did before.
- **The link checks reuse the reader's validation** over the linked images: `check_linked_templates`
  resolves each field reference, hole and default against the declaration the program links, and
  a failure is `nx-ir-templates-link`.
- **A fragment is checked against a declared type by its root's type name.** Where that does not
  settle it (a primitive, a sequence type, an update record), the fragment is forced and the value
  is checked as ordinary evaluation checks it.
- **A stream node's holes are run by evaluating its construction one level deep.** Placing a
  fragment evaluates each stream node's construction node with the ordinary evaluator, in the frame
  the fragment captured, with every child node of the template and every authored component left
  as a fragment. Each hole's value is then read from the resulting record by the field's name
  (resolved to the stream field once, when the template is derived), and an items hole's items are
  its slice of the content list, found from the item counts of the entries before it. Spreads,
  conditional defaults, merged sources and normalization are therefore exactly the evaluator's.
  The tracked engine of stage B replaces this with one computation per hole (task 4.0); the
  values, the op order and the bytes are meant to stay. Until then the requirement "The reactive
  path addresses fields by index" is **not met**: a stream node is built as a record value, a
  hole's value is read from it by name, and a data record's field is found in its type's table by
  a name search (`TypeTable::index`). One difference is visible before stage B: every hole of a
  stream node runs before any of them is placed, so when a later hole of a node fails, an earlier
  hole's content has not been instantiated, where the per-hole engine will have instantiated it.
  A failed build writes no batch, so no golden pins this.
- **Hole runs are counted from a static class of each node**, built once per program from the
  derivations in the HTML namespace: a value or items hole's expression is one hole run at the
  hole's site; a spread or default hole is one hole run when its stream node is evaluated, whether
  or not a spread set the field; a branch of an `if` or `ifIs`, a loop body, a sequence element and
  a provide body nested in a hole, and an inline record that holds a hole, are one hole run each at
  the node's own site. A construction that roots a template at such a position costs nothing
  there, and neither does the `envContent` node that wraps one: it is no block, and costs its
  capture alone (review RF46). An instantiation, a component instance, a call and a loop iteration are one
  event each. The rest of the Meter table's build events are charged too: a derived run at the
  declaration's site each time a top-level value, an environment default or an entry-module
  provide is evaluated (a kept result that is reused is no event); a hole run at the `node` site
  of a component's body and of the root entrypoint's body; and, for a provide scope only, a hole
  run at the `node` site of each override's value: evaluating a value or a bundle, or capturing a
  formula. A provide scope is an `envProvide` at a block position (a hole's expression, or a
  branch, loop body, sequence element or provide body nested in one) or one that is the body of a
  component or of the root entrypoint's own invocation (a call of the root function from inside
  a hole is part of that hole). An `envProvide` anywhere else, every `envUpdate`, and
  every node of a forced fragment are evaluated inside their computation and are no events, and
  computing a formula is part of the computation that reads it. An `envContent` node evaluated
  outside a forced fragment is one hole run at its `node` site, beside the hole run of a hole whose
  expression it is; placing a markup formula that data holds is no event of its own. A
  loop in a component's body is charged to the body's node site, one in a state default to the
  component's site, and one in a function to the function. The goldens record the fuel of each
  build, so they pin these counts; the counts by site are compared between `render_once` and
  `start`, and stage C records them.
- **A kept top-level result that holds a fragment is not reused.** A fragment holds `around`,
  and one that is data holds the environment it was made in; neither is a read the kept result
  records. So a result that is or holds a fragment (at any depth of lists and records) is
  evaluated again at each use, and each evaluation is a derived run. Either way a kept value never
  holds an instance: each place the fragment reaches instantiates it in that place's environment.
  Stage B's override cells make what the fragment holds a read, and the result can be kept again
  (task 4.2; stage B does not keep it yet, see *Stage B*, *Updates*).
- **Equality forces every fragment its operands hold; an operation that only reads whole values
  does not run deferred markup.** `==` and `!=` evaluate the fragments inside lists and records,
  at any depth, before they compare. They then run the markup formulas that placing the forced
  operands would run, in the environment of the comparison, and a formula in an authored
  descriptor's props is compared by computation, both as `value-equality` defines. A pattern
  compared by equality and the record intrinsics (`changed`, `apply`, `merge`, `diff`) are not on
  the force list. They force only the fragments ordinary evaluation would have evaluated where
  they are written, the constructions the compiler did not wrap (`force_written`). A fragment an
  `envContent` node yielded is marked `deferred` and stays as it is: `apply` and `merge` copy it,
  so it still reads its place. `diff` and a literal pattern compare it as the markup formula
  ordinary evaluation captures at that node (`ProgramData::formula_of`: the same identity, the
  locals its markup reads as the fragment captured them, its stamps and its around), by
  `value-equality`'s rule for formulas. So two such fragments, and a fragment and the `$content`
  formula that forcing a record captured for the same markup, compare alike, and a state field
  only a handler body reads is left out as it is for formulas (review RF45, RF49). A formula's
  locals hold what ordinary evaluation made of markup written in place around it (`piece(<i />)`
  captures the element), so when `force_written` meets a deferred fragment it forces the
  fragments in its captures that are not deferred, and the copy with forced captures is what is
  compared and passed on (review RF50). One table-driven test,
  `comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup`, runs `diff`, `==` and a
  literal pattern over every pair of some thirty shapes of markup, a host's formula among
  them, in the session and in ordinary evaluation, and requires the same answers. The shapes
  include a component descriptor, alone and captured, and a union case that holds markup. Markup
  that holds a handler is compared in component roots against the bare lifecycle's first render,
  and the value a copy passes on (`apply`, `merge`, `diff`) is placed under a provide and the
  rendered output compared. Two handlers of one construction never meet in it, since a handler
  is written only in a component's body. A fragment that
  is itself the scrutinee of a pattern compared by equality is not forced: it is one element,
  which no literal or constant case equals. A handler's capture is compared as it stands.
- **A descriptor the engine did not just build is normalized before it is rendered.** A
  descriptor that reaches a place as a record (a host's root argument, or one inside forced data)
  has its props checked as the boundary checks them: unknown fields refused, each prop checked
  against its type, defaults evaluated in the instance's environment, handler properties split
  off, an `ActionHandler` record at any depth refused with `nx-ir-boundary-field` (such a record
  names a handler only through a parent instance, and a descriptor placed as data has none), and
  its `$env` entries checked to name this program's environment values. A descriptor
  built from a component construction the engine evaluates itself is normalized by that
  construction and is not checked twice; one that comes out of forced data is checked a second
  time, which changes nothing.
- **Root environment values count against `maxInputSize`** together with the root arguments, as
  one input.
- **Element field indexes follow the stream format's rule, plus first use for a property no
  module writes.** An element type starts with the tag's merged shape: modules in link order,
  each module's element shape as its templates section lists it (`value-stream`, "An element type
  SHALL be one per `(namespace, tag)`"). A second runtime can follow that from the images alone.
  The engine adds to that only for an element record placed as data that carries a property
  outside the shape, which a host-supplied record can. The property is appended to the type when
  the build first places such a record: the record's properties are taken in the order the
  record holds them (ascending UTF-8 order of the names for a host's record), and each gets its
  index before the value it holds is placed. The reference producer appends in the same order,
  and the goldens hold no such record, so every index they pin comes from the merged shapes.
- **The type order and the value rules are shared with the reference producer.**
  `Schema::resolve_type`, `Schema::resolve_case`, `Schema::send_type` and `Schema::type_entry` in
  `nx-value-stream` decide which type a named record has, where a case is sent as a `Case`, and
  the order types and their strings get ids in. The session's encoder and the reference producer
  both call them; neither has a copy.
- **A program's templates are derived once.** The statics of a program hold every template's
  derivation in the HTML namespace with what the engine reads of it, and every call shares them.
  A call derives for itself only a template it meets in another namespace (SVG, MathML). Each
  call still copies the program's schema, because placing a host-supplied element or deriving in
  another namespace can add an element type or field, and builds its data type tables at first
  use. An overlay for those additions would remove the copy; it is left for the profiling of
  stage C.
- **A fragment captures every slot its nodes read**, as they stand, and not only the slots a call
  or a loop bound: with nothing tracked there is no live scope to refer to. Stage B narrows the
  capture to the design's rule.
- **A placed fragment's holes run at call depth 0.** The call that made the fragment has returned,
  so `let Tree(n: int) = <div>{ Tree(n + 1) }</div>` ends at the instance depth, the fuel or the
  stack budget, as the spec says, and not at `maxCallDepth`. A forced fragment is evaluated at the
  depth it was made at. The build model evaluates a root as one evaluation, so it ends at
  `maxCallDepth` where output nests through more calls than that; the validation requirement now
  excepts that failure, and the model test accepts it and nothing else from the model alone.
- **Environment by position** is one rule for markup. A fragment whose root is an element or a
  component runs its holes in the environment of its place: the environment of the component
  instance whose output is being placed, with the fragment's stamps inside it. The stamps are the
  provide scopes around the position, in the placing body and in every body the fragment passed
  through, since each `envProvide` stamps what its result holds and each instance stamps what its
  holes yield. They are layers of the instance and they reach the fragments and descriptors its
  holes yield. A component instance's body runs in the same environment, with its descriptor's own
  `$env` entries innermost. The fragment keeps `around`, the `$env` entries of the provides being
  evaluated around it where it was made, and a handler its holes make captures that list and the
  provides inside the fragment, never the stamps or the place; a component's body starts with an
  empty list, so its handlers capture only the provides the body writes. This is what ordinary
  evaluation followed by the lifecycle gives since `place-scoped-environment`, which the build model
  checks, and it closes RF36. Stage A has no cells, so the environment is the list of entries
  itself; stage B's override cells (task 4.7) take its place without changing a value.
- **A fragment that is data keeps the environment it was made in.** A fragment whose root is a
  record or a union case takes, when it is made, the whole environment of the computation that
  makes it: the entries of the instance running, then the provides being evaluated. Its holes run
  there wherever it is placed, and forcing it evaluates it there. Markup it holds that reads the
  environment is an `envContent` node, so a template of its own, and reads its place.
- **An `envContent` node is its body's fragment.** With the engine attached the node charges one
  hole run at its own site and evaluates its body, which is a template's root and so a fragment.
  Inside a forced fragment it captures a markup formula, as ordinary evaluation does, and is no
  event.
- **A markup formula that reaches a place is placed as a fragment.** Only a host's value and forced
  data hold one: a root argument that is or holds a `$content` record (the bare lifecycle hands
  them out in descriptors), or the fields of a forced element. The engine binds the formula's
  locals, evaluates its body in the environment of the position with the formula's stamps inside,
  which yields a fragment, puts the stamps on it and places it. A formula that is not this
  program's is refused with `nx-ir-boundary-type`, as ordinary evaluation refuses it. A `token` on
  the host form is ignored.
- **Forcing follows the operations that run a markup formula.** A member read and the first pattern
  of an `if … is` that tests fields force a fragment and run a formula. A literal, a constant case,
  an interval and `{}` are answered by the fragment as it is. Forced markup is evaluated in the
  environment of the operation, with its stamps as layers and its `around` as what handlers
  capture, and the stamps then go on the result, exactly as `run_content` runs a formula.
- **A state default is settled when its component instance is created.** Every fragment it holds
  is forced, and every formula the forced values hold is run, in the instance's environment. State
  then holds no fragment, which the corpus program `environment-placed-handlers` pins: `seed` reads
  `"light"` where it is shown under `"later"`. The same forcing of what a handler returns is stage
  B's (task 5.2).
- **`render_once` reads its value from a mirror** that it applies the first batch to. It runs the
  same build as `start` and keeps nothing; a direct conversion can replace the mirror later
  without changing the value.
- **Template ids are given in the order `INSTANCE` ops are written**, children before parents, and
  a type gets its id after the types its entry names. A handler value gets a new token each time
  it is encoded.
- **A union case is sent as a `Case` only where the field's declared type is its union**, as the
  reference producer does; elsewhere it is its name as a string.
- **The build model cannot express two corpus roots**: `handlers` `root`, whose value holds a
  descriptor with a handler and no parent instance to resolve it through, and
  `design-tokens-theme` `root`, whose components are a linked module's, which the lifecycle renders
  only as an entry module's and so without the entry's provides. The model finds both cases itself,
  before it calls the lifecycle, and reports each with a code of its own; no diagnostic's text is
  read. The test names exactly these two roots, and a second test pins the value each builds
  against something the engine did not produce: the source for `handlers`, and for
  `design-tokens-theme` the corpus's recorded results for the environment values its boxes and
  buttons read in each mode. The other 454 roots are compared, the `keys`,
  `environment-placed-content` and `environment-placed-handlers` programs among them: 425 build
  what the model builds and 29 fail as it does.
- **A component's empty content field reads back absent** (review RF47, task 6.3). An items hole
  always has a value, so a `Panel` whose content gave no items is an instance whose `children` is
  `empty`, where the model's record, which the reference producer sends field by field, has no
  `children` at all. The corpus first met this in `environment-placed-handlers`
  (`<Panel>{kept}</Panel>` with `kept` unset). Stage A's comparison dropped such a field from both
  sides (`without_empty_content`). Stage B settles it in the format: a session does not leave the
  field out. It sends an items hole with no items as `empty` on an element and on a component
  alike, which is also what a list op leaves when it removes the last item, so the field holds the
  same thing after an update as after a build. A mirror reads a content field that holds `empty`
  back as absent on both kinds of node, where it did so for an element only. Leaving the field out
  of the batch instead would have needed a `SET` to nothing wherever a splice empties a
  component's content, to keep an update equal to a rebuild. The wire bytes do not change. One
  read-back does (`environment-placed-handlers` `Page`, whose two `Panel`s lose `children`), and
  `without_empty_content` is gone from the comparison. An update record's `empty` field still
  reads back present.
  `render_once` is compared with the first batch's read-back as before.
- **Session scripts have no steps yet.** The format defines them, and every corpus lifecycle has a
  script that starts its component with the lifecycle's props. Converting each lifecycle batch to
  a `dispatch` step followed by `flush` needs the session's dispatch, so it is stage B's (task
  6.x), and it will add steps to these files.

### Moved out of stage A

- **3.1, the arena, scopes, cells and owners**, with the prop cells and emit table of 3.5 and the
  same-fragment test of 3.2. A build that updates nothing has no reader for a cell, an owner or an
  emit table, and a fragment is compared only where cells are. The build runs over the evaluator's
  frames and the fragment's captures instead, and stage B adds the arena under the same
  instantiation rules. The task is now the first of section 4.
- **The `wasm32-wasip1` run of 3.13.** The stack budget is measured from the start of the session
  call, and the self-rendering function is tested on a native thread with a small stack, where it
  fails naming `maxStackBytes`. A run on `wasm32-wasip1` needs a wasm host that can start a
  session, which the module gets in stage C (task 10.2a).

### Stage B

What stage B built, where it reads the design one way out of several, and where it departs from it.

**Structure**

- **The live tree is an arena that is copied on write**, not one with an undo journal (decision 10).
  Each slot is shared between the session's two copies of the tree, the one after its last flush
  and the one with every input since; a call changes a copy and the session keeps it only when the
  call succeeds. The kept results, the stream tables and the id runs are held the same way. What a
  host sees is what the design states: a failed flush goes back to the last flushed state, and a
  failed dispatch or `set_*` to the state before it. Task 5.4's journal is not written.
  The cost: each call copies the slot vector, one pointer per slot, and the first write to a table
  (the kept results, the stream tables) copies that table whole, so a call costs time in proportion
  to the tree where a journal would cost time in proportion to the change. That is negligible for
  trees of a few thousand slots; for very large trees with small updates it may show, and a chunked
  persistent representation would bring the cost back to the change. Stage C's rows workload
  (task 9.3) measures it; the option is recorded in `specs/future.md`.
- **One computation per IR hole**, with two exceptions. A stream node with a spread has one
  *group* computation for its spreads, the plain properties a spread may also set, and its
  conditional defaults, since their order and precedence are one evaluation; an authored
  component's template node with a spread is likewise one computation of its whole construction,
  which charges one hole run for each IR hole (`Props::Whole`). A value hole's content is one whole
  `SET`.
- **A component's template node has one computation for each of its holes** (task 4.0,
  `Props::Holes`, found once for the node from the IR template). A hole is addressed by the field
  reference the template gives it, which is the index of the prop or of the emit in the
  component's declaration and the stream field index of the component's type; no descriptor record
  is built and no prop is read by name. A value hole gives its prop normalized, as the
  construction's evaluation normalizes it; a handler property's hole gives the handler, checked
  against the emit; a default hole evaluates the default, over the instance's own prop cells when
  it reads a prop declared before it, so it runs again when that prop changes. The node's literals
  and child constructions are one more computation, which reads nothing, is charged no hole run
  and makes the child fragments again when the overrides written around the node change. A prop
  made of several content items (child constructions, literals and items holes) is put together
  from what those computations gave and normalized outside any of them. On a flush each marked
  hole runs by itself, then each prop one of them gave is written, in declaration order, with each
  default run as its prop is reached. Two things differ from the one evaluation this replaces. A
  prop is normalized as its hole runs, not after every property has been evaluated, so when two
  entries of one construction both fail, the earlier entry's failure is the one reported. And a
  handler or a fragment a reading default makes belongs to the instance's own scope.
- **A build fills the holes of an instance in stream order, a flush in IR hole order.** A plain
  computation (a default or a group) runs where its first hole stands among the stream holes, which
  is the order the build model evaluates in.
- **An `array` or `envProvide` at a block position has no computation of its own**, as the table of
  decision 4 says, but one that is a hole's expression still charges that hole's run, and a
  provide's body is charged at its own site when it is a block or a leaf that computes.
- **Items under a block are checked one by one.** A leaf's items are normalized against the item
  type with the list's occurrence relaxed, because a branch or a row gives part of a list. The
  occurrence of the whole list is not checked again when a row is added or dropped.

**Updates**

- **A leaf's item that is not exactly one node is replaced by a splice**, not a `LIST_SET`: a
  component instance that yields no node or several has no one position to set.
- **Data is never changed in place, and nothing inside it needs to be.** A template instance
  inside a data value writes its holes to its own nodes. A component inside one has a body of one
  fixed construction, which a flush always keeps, so the list of the data field that holds the
  component never changes under it. The path that wrote a data item again when content inside it
  changed shape (`Sink::Data`, `replace_item`) could not be reached and is removed (RF57);
  `sink_of` fails with an internal error if a change ever arrives there. A `FREE` names only the
  root of what was detached, since a mirror frees what that node holds.
- **Strings are counted when a value is placed**, not when it is encoded, so a value written again
  whole keeps its count. Type and template strings are pinned. A string no placed value holds is
  freed as a range and forgotten; its id is not used again.
- **A handler written again gets a new token**, and the old one is retired, so a tap sent before
  the batch that replaced the handler is stale.
- **`maxLiveNodes` is checked at the end of a build, a flush and a reset**, not at each node, so a
  flush that drops rows before it adds some is measured by what it leaves.
- **An override, stamp or root value that changes marks its readers only** (task 4.7). Each
  computation that read the environment, or made a fragment or a handler that captures the
  overrides around it, is registered as a *watcher* of the slots its environment takes entries
  from: the provide scopes around it, the instances and components whose stamps and carried
  layers are above it, and the root for the host's values. The walk is the one `environment_of`
  and `around_of` make, and a slot never moves, so the set is fixed while the computation lives.
  A provide entry that changes marks the watchers of that provide alone, which are all under its
  body: one whose record names a value the old or the new entry sets (or holds an edge to a kept
  result, whose own record decides) is marked to be checked, and runs only if its record no
  longer holds at its place; one that captured the entry runs. A stamp or a carried layer that
  changes marks the watchers of its instance the same way, and a new `around` marks the
  computations of the instance's own content that captured it. `set_environment` marks the
  root's watchers by the root values that changed. A computation that read a value through an
  `envProvide` inside its own expression runs when anything it watches changes, since its record
  cannot hold that read; so does one that made data, which holds the whole environment it was
  made in.
- **A fragment follows the overrides written around it only where its template can capture
  them** (RF51, RF60). A handler in a fragment captures the overrides around where the fragment
  was made, so a computation that made such a fragment has captured them: it runs when an entry
  of a slot it watches changes, the leaf that places the fragment keeps the instance and carries
  the new `around` to it, and the computations inside that captured run. Whether a fragment can
  capture is a property of its template node, found once per node (`Statics::captures`): the
  subtree holds a handler with the environment flag or a deferred piece (`envContent`), or uses
  a declaration that evaluates one where the use is. The search follows every such
  declaration, each once: a function's body and parameter defaults, a top-level value, the
  field defaults of a record and of a union's cases, with their bases, and a component's prop
  defaults (RF60: `<Saver />` whose prop default holds a handler). A read of an environment
  value is evaluated where the read is, through its default, a formula or a bundle, so it
  captures unless the value's declared type can hold nothing that does: text, a number, a
  boolean, an enumeration, or a list of those (RF60: `env.saver` of type `object`). A call
  whose callee is not a name captures, since what it makes is not known, and so does anything
  the search cannot resolve. The rule errs toward capturing: a fragment wrongly counted costs
  a run, and one wrongly left out keeps a stale handler.
  A fragment whose template has none of these is not a capture, so a provide scope's body, a
  component use and content handed to a component do not run when an override around them
  changes: *An override that changes runs only its readers* holds
  (`an_override_that_changes_runs_only_its_readers`), and
  `an_override_around_where_markup_was_written_does_not_run_its_placed_hole` spends 2 fuel again.
  `Themed`'s two flushes that change the override spend 3, for the `Read` button's handler prop,
  which does capture it.
- **An instance carries its around to the components its template uses** (RF64). A component
  written in an element's template (`<Panel><Host>…</Host></Panel>`) is no computation's item:
  the instance places it when it is built, from a fragment it makes of its own around, and the
  component's prop computations capture what the component holds. So when a kept instance
  takes a new around (`carry`), it writes that around to each such component as a leaf does to
  an item it keeps (`carry_around`), which marks the component's computations that captured
  and goes on to the components of the component's own uses. Every other position under an
  instance is a computation whose watched slots reach the instance, and is marked there.
  Without this a handler in the content of `Host` kept the overrides of the build
  (`a_handler_in_content_of_a_component_under_an_element_follows_the_override_above`; the
  script root `Nested`; and `handlers_under_random_nestings_follow_the_overrides_around_them`,
  which nests provides, elements, components, content, branches and loops at random around
  handlers that read the environment and compares every handler with the rebuild model's
  after each flush).
- **A capture is not marked by key.** A reader is marked by the names its record holds because
  the record is checked at its place before it runs. A handler has no record until it is
  tapped: which values it will read is decided then, and a value of the environment is found
  through defaults and formulas that read other values, so the names written in the handler's
  body are not all it depends on. A computation that can capture therefore runs when any entry
  of an override or stamp it watches changes. What bounds the cost is the property above and
  the watcher set, which holds only the slots around the computation.
- **A flush is one pass.** Every mark a computation places is on its own slot, where it is taken
  before the slot is left, or under it, where the pass has yet to come: a cell is written by the
  slot above its readers, and the watchers of a slot are under it. A default that reads a prop
  of its own component is marked by that prop's write while the component's slot is running;
  the mark is taken when the default's prop is reached, later in the same run, and does not mark
  the slot again. `update` visits the tree once and fails with an internal error if a slot it
  ran still holds a marked computation, or if a slot it has passed is marked again (RF55).
- **A kept result records the overrides it captured as a read** (task 4.2, RF51). A top-level
  value that makes a fragment or a handler makes one that holds the overrides around the use,
  and no read of a value stands for them: kept without them, the result of the first use was
  handed to a use under other overrides, and a handler in it read the wrong value. The record
  of such a result has an input `Around`, the overrides a computation at the use captures, and
  one whose evaluation made data has an input `Place`, the `$env` entries of the use. Each holds
  at a place that gives the same list, by identity or as written; at another place the variant
  is another's, and that place keeps a variant of its own. So a top-level value that holds
  markup is kept across flushes (`a_top_level_value_that_holds_markup_is_kept_across_flushes`),
  a use under an override that changed is evaluated again, and the use under one that did not
  is not (`a_kept_fragment_is_made_again_when_the_override_around_it_changes`). A result whose
  template cannot capture has no such input and is one result for every place. Within a call,
  such a result is not taken by the call's own reuse, which tells uses apart by the values they
  read, and it is neither kept nor taken under a provide the expression itself evaluates, where
  what would be captured is no place's. A computation that takes such a result has captured, or
  made data, as the evaluation would have. Ordinary evaluation outside the engine reuses such a
  result within a call as before.
- **A kept result that holds a fragment or a handler is its scope's alone** (RF62). A fragment
  holds the scope it was made in and a handler its owner, which is that scope's, so the result
  of a top-level value that made either is kept with the scope of the computation that
  evaluated it (`Variant::scope`), and only a computation of that scope takes it. Another
  component that uses the same value evaluates it and keeps a variant of its own, so a handler
  in it emits as that component
  (`a_top_level_handler_two_components_use_belongs_to_each`). Such a result is not reused
  within a call either. A record check runs outside every scope, so it never evaluates such a
  result: a stale one leaves the edge stale and the computation that used it runs and
  evaluates it in its own scope, and a result that turns out to hold a fragment or a handler
  when a check evaluates it is not kept. The cost is the equality cutoff for these results: a
  user of a stale one runs even when the new value would have been the same. A variant no
  computation uses any longer is swept as before, so a scope that ends leaves none behind.
- **A computation's environment is its place.** The provide scopes and stamps around a computation
  are layers of its place, as the host's entries were for a node of the instance tree: a read
  through one is an override-supplied input of the record, and a top-level value or default
  evaluated under them is a kept result with a variant for that place. The kept session forgets
  what it found valid when it moves to a computation with another environment. `design-tokens-theme`
  `root` therefore spends one derived run fewer than in stage A, where a result evaluated under a
  provide scope was not kept.

**Dispatch, failure and reset**

- **A dispatch runs without keeping derived results.** A handler's reads are not recorded, and
  what it evaluates is kept only for the length of the call.
- **A dispatch batch whose handler fails uses up its sequence number**, and every state is as it
  was; a batch that is malformed or out of sequence does not, and the turn stays open.
- **A root's defaults are computed when its arguments are bound**, at `start`, at
  `set_arguments` and at `set_environment`, not as computations of the tree. A default may read
  the environment, so `set_environment` binds the held arguments again and writes the root's
  cells; a cell written the value it holds marks nothing (RF52). A `set_environment` whose
  binding fails is refused and changes nothing.
- **Overrides a host enters with `Environment::enter` are an input of the session.** A
  `set_environment` that changes them, with or without the root values, marks every watcher of
  the root to be checked, and no kept result is carried over as valid: the entries may set any
  value, and a read made where none was set has only the root's revision to tell it by.
- **`flush` returns `FlushFailure`**, the diagnostic with the list of inputs that were discarded
  (each dispatch by its sequence number, `set_arguments`, `set_environment`), so a host can tell
  what to send again.
- **`reset` writes the build without running any computation.** It flushes pending inputs first
  and then writes the tree it holds with new node ids.

**Keyed rows**

- **A position is a key.** A loop with no key runs the keyed rule with each item's position as its
  key, which gives the positional scenario's ops: kept rows in place, one trailing splice.
- **A repeated key is found before its `key` event is charged**, so the item that repeats costs
  nothing, and the items before it cost their match.
- **A key that is a construction is evaluated before it is matched**, as an operation that reads a
  fragment does.
- **A kept row's index cell is written as well as its item**, so a body that reads the index
  follows a move.
- **The refusal of a keyed image without `keys-v1` is the reader's** (`a for key requires keys-v1`,
  from `add-type-keys`): `Program::link` never gets such an image, so `start` cannot be reached
  with one, and task 7.6 adds no session test for it.

**The rebuild model and the tests**

- **`Session::rebuilt` is the rebuild model's hook.** It, `Session::rebuild` and
  `Session::states` are `pub` so the test crates reach them and `#[doc(hidden)]`, since they are no
  part of the session's interface (RF61). `rebuilt` gives a session
  started from this session's arguments, environment and state, with its first batch
  (`Session::rebuild` gives the batch alone). State is found by identity path: block node, row
  key or position, leaf item, template or component, and for a leaf item that is a fragment the
  path of the scope that made it, which is what a flush's keep rule tests. After every flush and
  reset the tests check three things (RF54). The mirror reads what the model's mirror reads, by
  the tagged reading, which leaves handler tokens out. The two hold the same state at the same
  paths (`Session::states`). And each handler of the output, tapped in a clone of the session
  and in a clone of the model, leaves the same effects and the same state: a handler a flush
  kept with a stale capture, a stale override or another owner does other than the one a build
  makes. The comparison covers the component each effect is emitted as. The model's build
  evaluates a top-level value at every use and keeps and reuses no result (`Engine::fresh`), so
  it owes nothing to the rules for sharing a result and a result handed to the wrong scope
  shows as another owner (RF62). `ir_session_update_tests.rs` taps every handler, the script runner up to six spread
  over the output, and the stress test two drawn at random.
- **The rebuild model shares the engine's build.** It checks that updating reaches what building
  gives, which is what a flush can get wrong. The build itself is checked by stage A's build model,
  which shares no code with the engine.
- **Lifecycle batches are not converted to steps mechanically** (task 6.3). A lifecycle's tokens
  number the handlers of one component's own render, and a session's the handlers of the whole
  output, so each script's steps are written by hand, naming a handler by its place in the output.
  The runner keeps a script's steps when the corpus is regenerated.
- **The stress test is `crates/nx-ir-runtime/tests/session_stress.rs`**, not a test of `nx-api`: it
  runs every scripted root, so it needs no compiler. Its program for keyed rows, branches, data
  that holds components and overrides from state is the corpus program `session-updates`. An
  environment change draws a value for some of the program's declared environment values
  (`Program::environment_names`), by the kind of each one's default, and clears the others; an
  argument change draws from the values the root's script gives. One seed in three runs with
  `maxLiveNodes` a few nodes above the first build, so flushes fail and restore. The test fails
  if a default run sees no environment change, no argument change or no failed flush (RF53).
- **`session-updates` gained two cases.** `Tabs` holds a record built from values (`held`), whose
  counter starts again when its title changes, beside the records written with their element
  inline, which keep theirs: the comment there had claimed the second kind was replaced. The
  root `localized` has a default that reads `env.locale`, with `setEnvironment` and
  `setArguments` steps.
- **Per-hole props move the fuel of update steps only** (task 4.0). No batch and no build's fuel
  changes, and only the `rows` scripts move. A flush now runs the hole of the prop that reads what
  changed, where it ran every hole of the component's node. `Page`, by step: 1, 11 to 5; 3, 13 to
  7; 5, 7 to 6; 11, 13 to 11; 17, 11 to 5. `page`: 1, 14 to 6; 3, 16 to 8; 5, 7 to 6; 7, 17 to 15;
  11, 13 to 11; 17, 14 to 6. The flushes that rebuild every row (37 and 49) and the one that
  clears (1) are as they were.
- **A data record's fields are found by walking its type's table once** (task 4.0). The name
  search `TypeTable::index` is gone. A record of a declared type holds its fields in the type's
  order, so `data_fields` walks the record and the table side by side, each field found at or
  after the one before it. A record whose fields are out of that order, which only a host value in
  an untyped position can be, starts the walk again from the table's first field for the field
  that is out of place.
- **Stage A's scripts moved in fuel only.** Their bytes are the same. A component's prop holes are
  hole runs now (`rows` `page` 55 to 67 and `Page` 43 to 52, `environment-handlers` 35 to 45 and 36
  to 46, `handlers` `Page` 20 to 22, `environment-placed-content` `unrendered` 9 to 10,
  `environment-placed-handlers` `Framed` 16 to 17), and `design-tokens-theme` `root` went from 103
  to 102 as above.

- **What #95 added for the tree alone is gone from the bare lifecycle** (task 8.1): the builder
  noted on a formula and on a handler (`Note::builder`, `Handler::builder`, `NodeRef`),
  `Machine::running` and `building`, the formula tokens a render numbered and resolved
  (`Tokens::formulas`, `Render::formulas`), the reads a render recorded for the tree
  (`Render::reads`), and the `tree` parameter of `initialize` and of the dispatch, with the
  tracked machine and the render track only the tree's calls used. Three things follow. A
  dispatch of the bare lifecycle always renders: the path that kept the render when no state field
  it read changed was the tree's. A formula's note holds its refusal alone, and a stored instance
  writes it as `refusal` on the record where it wrote `note`; a stored handler has no `builder`.
  A `token` on a formula's host form is dropped as the value is entered, so it is no field of the
  formula; the `$content` type of the value stream keeps its `token` field (decision 6 above).

### Left by stage B

- **Task 8.2 keeps three of the tree's tests as session tests** and the keyed and failure
  scenarios beside them (`ir_session_update_tests.rs`); the tree's other scenarios are covered by
  the scripts and the stress test against the rebuild model, not rewritten one by one.
- **`docs/nx-ir-format.md` still describes kept results in the tree's words** in *Results a session
  keeps*, and `specs/future.md` still has the tree's section, with a note. Section 11 rewrites both.

### Stage C

Stage C adds the site meter and its reports, exports the session through `nx-ffi` and the wasm
module, and rewrites the documentation. The engine's batches are unchanged: no `.nxcs` golden
moved.

**Metering**

- **The recorded report form.** A report is `{ "sites": [...], "flushes": [{ "ops", "cells" }] }`.
  A site entry holds `module`, `kind` and what names the site (`template`, `template` and `hole`,
  `node`, or `name` for a declaration), then one member for each event it counted
  (`instantiation`, `holeRun`, `derivedRun`, `component`, `call`, `iteration`, `key`,
  `handlerRun`). Sites are sorted by module in link order, kind (template, hole, node, component,
  function, value), index, hole and name. `specs/value-stream/README.md` documents it. In Rust a
  report is a flat `Vec<SiteCount>`, one entry for each site and event, in the same order. The
  time of a flush is in `FlushCount::time` and is never written.
- **A failed call reports nothing.** The counts of a call that fails are dropped with what it
  built, so a report covers the calls that changed the session. A flush or a reset takes its
  counts only once its batch is encoded and within `maxBatchCells`, so one whose batch is refused
  reports none either (review RF65).
- **`Session::take_meter_report` replaces `take_meter_counts`**, and `Rendered::report` replaces
  `counts`. Nothing needed the bare counts.
- **`render_once` reports are files of their own**, `specs/value-stream/render-once/<program>.json`,
  one entry for each entrypoint and lifecycle start with its fuel and its report, or its failure.
  They are not beside the session scripts because the TypeScript goldens test reads every
  `*.expected.json` there as a script's expectations.
- **Only the metered build writes or compares reports.** `NX_UPDATE_CORPUS=1` refuses to run
  without `--features metered`. The default build compares every other member of the goldens, so
  it still pins the batches, the values and the fuel. CI runs clippy and the runtime's tests in
  both builds, and the session scenarios of `nx-api` under `metered`.
- **`nx-api` has a `metered` feature** that turns on the runtime's, so the scenarios that compile
  NX source can read reports (`tests/codegen/ir_session_meter_tests.rs`).
- **The scenario "Selecting a row is counted in template terms" was amended** in the delta spec.
  A selection runs two handlers, the row's and the page's, and enters a `class` branch at a `node`
  site in the old and the new row; the scenario named one handler run and no branch.
- **The counter of task 9.4 is a test-only probe** (`session/probe.rs`): thread-local counts of
  name hashes (a lookup in a module's or the environment's name-keyed index), name scans (a field
  found by comparing names, in `get_field`, `set_field` and a spread bag's entries), member reads
  (the evaluator answering `row.id`, counted apart), name-keyed maps built (record comparison),
  and `NxValue` conversions at the API. It compiles to nothing outside the crate's tests. A flush
  that selects a row and one that replaces a held record count zero of each but the member reads,
  one for each row whose `selected` hole reads `row.id`. The delta spec now says what is outside
  the claim: member reads in a hole's own expression, and the by-name match of a descriptor to
  props where a node gives them through a spread or a conditional property (`Props::Whole`). No
  corpus program a session script runs has such a node, so no third flush covers that path
  (review RF66). Getting to zero needed three fixes:
  - **A component's prop table and a handler's capture table are kept by the session**, in
    `Caches`, not rebuilt by each call's engine. Every call that succeeds keeps the caches it
    filled, `dispatch` and the `set` calls included (RF67).
  - **A nominal reference caches where it resolved** (`Ref::found`, keyed by the linked module's
    id), so normalizing a record of a named type no longer hashes the declaration's name on each
    use.
  - **Normalizing a record matches fields in declared order by position.** A record the runtime
    built holds its fields in declared order, and `normalize_fields` takes them in one pass;
    input in another order, as a host may give it, is matched by name as before.
- **A dispatch still hashes a fixed number of names**, nine on the rows page whatever its size:
  a handler value names its module, its declaration and its action so that it serializes, and
  running one finds each by name. The spec's zero covers a flush; a scenario now pins the
  dispatch's count as fixed. A state update also normalizes the whole state record, not only the
  fields it patches, which is the larger cost of a dispatch on a page that holds its rows in
  state; neither is changed here.
- **A flush with no input returns at once**, without copying the tree (RF73). Nothing can be
  dirty then: every call that changes the session records an input. The metered build still
  records the flush, with no ops and no cells.
- **A call changes the session only when its engine work is done.** `set_environment` marks a
  copy of the live tree and `dispatch` takes its sequence number after the call, so a panic part
  way through leaves the session as it was, which a test pins with a test-only panic point
  (RF70). `nx-ffi` therefore leaves the handle usable after `NxEvalStatus_Panic`.
- **The harness's assertions gate CI and its timings do not.** The Rust test job runs it with
  `--quick`, so a crash, a failed assertion or a corpus root that should start and does not
  fails the build; the `session-performance` job times the full run and only reports (RF72).
- **The harness is a Rust example**, `crates/nx-api/examples/session_bench.rs`, not a workload of
  `runtime/typescript/bench`, which runs the TypeScript runtime and has no session to time. It is
  in `nx-api` because the one-cell workload compiles its page from source. CI runs it in a job of
  its own that reports and compares nothing: timings on a shared runner are noise, and the event
  counts are pinned by the goldens.
- **What copying on write costs.** A flush that changes one cell of a page of rows costs 102 µs
  at 1,000 rows, 1.3 ms at 10,000 and 39 ms at 100,000 (0.1 to 0.39 µs a row for each call),
  nearly all of it the copy, and `set_arguments` about half as much. A flush with no input costs
  under a microsecond since RF73. `specs/future.md`
  has the table and what would remove it. The rows page with components is slower again for each
  call (2 ms a dispatch and 6 ms a selection flush at 1,000 rows, where the flush runs 1,000 hole
  runs); nothing in this stage optimizes it.

**Exposure**

- **Values cross as canonical JSON**, in `nx-ffi` and in the wasm module. The start request is one
  JSON object, `{ root, arguments?, environment?, options? }`, with the limits under the names
  diagnostics give them; unknown members are refused. Dispatch answers
  `{ "effects": [{ "component", "action" }], "stale": [token] }`. Batches cross as bytes. The glue
  is `nx_api::session`, shared by both.
- **A failed flush names what it dropped in the first diagnostic's `note`**
  ("Discarded inputs: dispatch 0, setArguments."), and a diagnostic for a limit names it in `help`
  ("The limit reached is maxFuel (200)."). `NxDiagnostic` has no member for either, and both
  transports already serialize it.
- **A request a host wrote that cannot be read is a diagnostic, `nx-session-request`,** in both
  transports: JSON that does not parse, a member or limit the call does not have, a value that
  is no canonical value. Only what the transport itself cannot carry (bytes that are not UTF-8,
  a result that does not serialize) is a transport error (RF69).
- **`nx_session_flush` leaves a null buffer** for a flush with nothing to say, and the wasm export
  an empty payload. `nx_wasm_session_start` answers the handle as a little-endian `u32` followed by
  the first batch, so one call returns both.
- **ABI versions.** `NX_FFI_ABI_VERSION` is 15 and the .NET binding's `SupportedAbiVersion` with
  it, though it wraps no session yet (phase 5). The wasm module's is 13, and the delta spec's
  scenario "An older wrapper is rejected" names 13. `bindings/c/nx.h` was regenerated with
  cbindgen 0.29.4, which also changed how the header spells the status enum for C23.
- **The wasm module's default stack budget is 512 KiB, chosen from a measurement** (RF68). The
  budget is measured on the module's linear-memory stack, which `build.rs` links at 16 MiB and
  which never runs out first. What traps is the engine's native stack, which the module cannot
  measure. Measured in Node 22 over a function and a component that render themselves, with the
  nesting limits out of the way: the engine traps when the linear-memory stack has used about
  1.17 times the native stack's size (about 1,150 KiB on V8's default 984 KB stack, 580 KiB on
  half of it, 300 KiB on a quarter). So the runtime's default, a mebibyte, sits just under the
  trap on a default stack, and 512 KiB is under half of it and still stops a run on a native stack
  of half the size. It allows about 150 nested component instances or 400 template instances.
  The SDK tests run the default budget on the default stack (a diagnostic naming
  `maxStackBytes`), and in a child process with `--stack-size=246`, a native stack smaller than
  the default budget: there the default traps, and a budget fitted to the stack, 128 KiB, ends
  the run naming `maxStackBytes`. `nx_api::start_session` takes the defaults for that.
- **`nx-ffi` lowers the default stack budget to 512 KiB**, from a measurement (the review's
  question, then RF74). In a release build a component nested in itself uses about 8 KiB of
  native stack for each level and a template instance about 4 KiB:

  | Budget | Nested components | Nested template instances |
  | --- | --- | --- |
  | 256 KiB | 30 | 62 |
  | 512 KiB | 62 | 125 |
  | 1 MiB | 125 | 253 |

  A debug build renders a quarter of that. Reaching the default `maxComponentDepth` of 100
  needs about 820 KiB, and a thread given half a mebibyte of stack (a macOS secondary thread)
  can spare about 256 KiB, so no one default both reaches the depth limit and is safe there.
  256 KiB, tried first, failed ordinary pages past 30 components. 512 KiB renders about 60,
  and is safe on a thread with a mebibyte of stack; the header and the C README state the depth
  and tell a caller on a smaller stack to set `maxStackBytes` to what it has free. The runtime's
  own default stays a mebibyte.
- **The SDK's options are `limits`,** not `options`, in `startSession({ root, arguments,
  environment, limits })`, and `firstBatch` is a property of the session.
- **The module grew by a quarter**, from 5,055,403 to 6,385,570 bytes (1,688,670 to 2,151,665
  gzipped): before this stage it linked no runtime at all. The design's alternative, a runtime-only module, stays open (Open Question 5).

**Documentation**

- **`specs/future.md`'s instance tree section became "The Session: what was left for later"**:
  what the session settled, and what is still open (the TypeScript port, hosts to move, lazily
  instantiated items, the bare lifecycle's dispatch skip, variant lookup order, phase 6).
