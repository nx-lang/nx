## Context

The session engine of both IR runtimes (`reactive-runtime`; Rust `crates/nx-ir-runtime/src/session`,
TypeScript `runtime/typescript/src/session`) keeps a live tree of slots: root, blocks, rows,
template instances, component instances and realized items. Every authored component placement is a
component instance with prop cells, and every hole of a stream template is a block slot with its
own computation record and content. `add-typescript-session` (archived 2026-12-11) met its speed
gates except gate 3 (five rows at 1.11 to 1.26x React) and gate 4 (6.53 MB against 4.65), and the
owner accepted those misses with three follow-ups in its D10 *Later*: this lean tree, a packed live
tree with less engine code in the page, and compiled hole bodies.

The spike (draft PR #107, commit 0a5a218, `packages/web/bench/jfb/spike/README.md`, whose scripts
are now `runtime/typescript/bench/steps.mjs`) measured, on the development
container (x86-64 Linux, Node 22 and headless Chromium 156, noisy):

| | Inline row (`app.nx`) | `RowView` row (`app-rowview.nx`) |
| --- | --- | --- |
| slots per row | 7 (row, row body leaf, `tr` instance, `class` if block, its branch leaf, id leaf, label leaf) | 9 (+ component, its body block) and 2 prop cells |
| engine create 1k, warm / cold tier (Node) | 7.0 / 42.4 ms | 14.8 / 74.4 ms |
| engine replace 1k, warm / cold tier | 9.3 / 54.9 ms | 18.4 / 91.8 ms |
| engine append 1k, warm / cold tier | 7.7 / 45.6 ms | 16.9 / 75.2 ms |
| retained heap, 1k rows (Node) | 3.69 MB | 5.73 MB |
| create / replace / append vs React (Chromium) | 1.11 / 1.12 / 1.14x | 1.25 / 1.29 / 1.34x |
| JS heap after 1k rows (Chromium) | 6.57 MB | 7.85 MB |
| meter, one create | holeRun 4,001 | holeRun 7,001, component 1,000 |

A static `class` (no `if` hole, two block slots fewer per row) retained 2.68 MB against 3.69 and
created in 5.5 ms against 7.0: about 0.5 KB a block slot.

## Goals / Non-Goals

**Goals:**

- A `RowView`-style stateless component costs what the same markup written inline costs.
- The inline row holds two slots (its row and its `tr` instance) and three value entries; the
  `RowView` row holds three (its row, the expanded placement and the `tr` instance), against nine
  slots and two prop cells today. With the amendment of D10, the `RowView` row holds two, like the
  inline row: the placement is folded into its `tr` instance. Under D10's general rule no stateless
  placement made from a fragment is a slot: it is a level on the slot its body makes.
- Batches, values, diagnostics, handler tokens and dispatch results unchanged for every well-formed
  image; fuel and meter counts change by one stated rule, in both runtimes in one change.
- The owner's Mac gates of D8.

**Non-Goals:**

- Compiled hole bodies (stage 5), a typed-array live tree, a smaller engine bundle.
- A change to NX semantics: state stays immutable values changed by update records.
- Any host API, C ABI, wasm ABI or value-stream change.
- The two build variants of D9, which this design leaves room for but does not build.
- Marking without reader lists (a dirty bitmask per instance or per holder). The review found it
  undefined for reads that cross rows, which is the jfb selection (the page's `selected` read by
  1,000 rows), and it adds marks that the journal, rollback and undo would have to carry. It stays
  under *Later* (D10 of `add-typescript-session`), now with that problem stated.

## Decisions

### D1. Cells stay with the slots that own them; everything else hangs off them

The root, component instances, loop rows and realized items are the slots with cells that inputs,
dispatches or loops write. (The first draft called them *holders*; the main spec already uses that
word for the stress oracles, so the deltas do not.) This is Solid's owner model (a `mapArray` row is
a root, a component is a function call that leaves its bindings with the nearest root), kept inside
NX's own tree so that fork, journal, reload and undo work as they do. The word *owner* keeps its
current meaning (the component instance or expanded placement a handler runs against).

### D2. Stateless means "declares no state"

A component that declares no state has nothing an instance keeps that its placement does not. The
other conditions D10 named do not need an instance:

- a `provide` at the body's top level is a provide scope block, which works under a placement as it does under an instance;
- a descriptor that carries `$env` entries needs somewhere to keep them, and the expanded placement
  is a slot (D3), so it keeps them as a component instance does;
- NX has no lifecycle handlers; "lifecycle" in the specs is the bare component lifecycle API.

Alternative considered: expand at compile time (inline the body into the caller's template). Rejected:
recursion (`Tree` placing `Tree`), descriptors in data and components across modules would need a
second mechanism, and the templates section would grow with every placement. Expanding at placement
keeps one template per declaration, which is what `ir-templates` and the stream's template table
assume.

### D3. An expanded placement is a slot without state

A first draft gave the placement no slot at all, its props as entries "on the placing instance". The
review showed there is often no placing instance (a construction that is its own template's root,
placed by a row's leaf; a fragment a function returns; a descriptor in data) and that a placement
must keep what its fragment carries: the creating scope, captures as cells, stamps, around, `$env`
entries, prop computations and the emit table, and be an owner, a reload step and a level of the
component depth. So it is a slot: a component instance minus its state cells. Its body is a block
position as a component's is, and a body that is one construction is held directly, with no block
between (D4). What goes away for `RowView` is the state cells, the body block (its body is one
`tr`), the row body's leaf and, with the alias, the `row` prop computation and its cell. An alias
mark on a tnode the engine evaluates whole has no effect, so one prop never has two forms.

### D3a. Props: alias, static entry, prop computation or whole evaluation

A prop is the cheapest form the compiler and the image allow:

- *alias*: the argument is a bare read whose static type is the prop's declared type (the compiler's
  mark, bit 1). No computation; a read of the prop reads the source cell, and the source cell's
  readers include the body's computations. `row={row}` is this.
- *static entry*: as today.
- *prop computation*: a tracked computation with the equality cutoff, which keeps today's semantics where
  a prop changed value but the body should not rerun (`selected={row.id == selected}` runs 1,000
  times on a selection and marks only the two rows whose value changed).
- *whole evaluation*: a tnode the engine evaluates whole today (a spread, a conditional default, a
  default that reads a later slot, a prop with several entries) stays one computation on the
  placement that gives every prop, the emits and the `$env` entries, charged as today.

Alternative considered: no prop computations, the argument expression substituted into each hole that
reads it (Solid's getters). Rejected: it changes the equality cutoff (a selection would rerun 1,000
`class` value entries over a recomputed boolean rather than 1,000 cheap prop computations and two
real reruns),
and the counts would depend on how many holes read a prop.

An alias skips normalization, which an untrusted image could abuse. The first draft checked values at
run time; the review pointed out that the check had no place in the call order and cost about what
it saved. Decision: the alias claim is a statement about declared types, which the image holds, so
both runtimes check it when linking (`nx-ir-templates-link`), as `ir-templates` already checks a
template's assumptions about linked declarations. The mark is limited to sources whose declared type
the image names: a parameter, prop or state field, or the item or index of a `for` over such a read
or a member path from one.

### D4. Value entries in place of block slots, and constructions held directly

The compiler's *scalar* mark (bit 0) says a hole's value is one scalar and never placed content. It is
allowed only on element tnodes, which a reader can tell by their `shape`; whether a record or union
case tnode is a stream tnode depends on the session's schema, which the readers do not have (review
RF16), so external components' and records' holes are not marked in this change. A field that a
spread also sets is not marked, since its value merges several sources, and neither is a value
hole's field that a second hole sets; items holes at different positions of one content field are
marked each on its own. The
mark is narrowed to the shapes where a whole evaluation writes exactly the op a block writes today,
so batches cannot change (review RF1): a value hole of a single-valued field (every change is one
`SET`, even when an `if` changes branch), and an items hole whose node is not block-forming and is
exactly one scalar (a leaf of one item today, every change one `LIST_SET`). A scalar `if` in element
content is not marked, because today's if block writes a `LIST_SPLICE` when it changes branch, and a
keyed `for` of strings is not marked, because it writes moves and checks keys. A value entry lives in
the instance in hole-list order and is no slot.

A construction alone at a block position whose derivation is a stream template or an authored
component is held directly: its instance or placement is the position's content, with no leaf. The
leaf did more than keep the instance (review RF8): for a construction that can make a handler or a
formula it watched the provide scopes around it and carried the new around and stamps on a rerun.
The held slot takes over that job, and counts as the one live item the leaf held (RF7), so neither
batches nor live item counts change. Inline derivations (records built whole) stay leaves.

Block slots remain for content that changes shape: content `if`s with elements (a kept branch keeps
its instances' state), for blocks, provide scopes, sequences and leaves of items.

### D5. Reader lists stay; the TypeScript deferral covers value entries

Cells keep their reader lists (part C3 already made them exact-size short lists). Marking without
them is left for later (Non-Goals). What the TypeScript engine needs is its part C3 deferral for the
new shape: today it defers an if block's exact condition and a one-item leaf (`runsToSame`), and the
jfb `class` becomes a value entry whose node is an `if` with an exact condition and literal branches.
The engine evaluates the condition over the old and new value, as it does for the block, and charges
the owed run; counts are those of the run, so this is a TypeScript optimization under "TypeScript
session optimizations change no output", not a rule change. Rust runs the entry.

### D6. One counting rule, written again once

Counts change only as the Meter requirement states, event by event:

| Today | After |
| --- | --- |
| a scalar hole's block or leaf run, plus every block, leaf and override run below it (if blocks, branch leaves, provide scopes and their overrides) | one hole run at the hole's site |
| `call`, `iteration`, `derived run` inside a scalar hole | unchanged (ordinary evaluation; the narrowed mark admits no block-level `for`) |
| a prop computation of an expanded placement's prop marked alias, on a tnode not evaluated whole | no event |
| a prop computation of any other prop (a component instance's props included), a whole evaluation | unchanged |
| the leaf run of a construction alone at a block position (charged today for a component's or the root's body) | no event, for stateful components and the root too |
| `component` for a component instance | `component` for a component instance or an expanded placement (decision, was open question 1: it bounds recursion the same way and keeps the event's meaning for tooling) |
| `instantiation`, `key`, `handler run`, live item counts | unchanged |

The Rust runtime
writes the goldens again; the TypeScript runtime must match them before the change merges. Batches
are checked byte-identical against the goldens before the rewrite, which is the strongest oracle the
change has.

### D7. Order of work

1. The compiler marks, the required feature `template-marks-v1`, both readers and the link check.
   Marked images are refused by runtimes released before this change, by the feature's name (review
   RF13); unmarked images run as today.
2. Rust engine: expanded placements, value entries, held constructions; goldens written again.
3. TypeScript engine to match the new goldens.
4. Bench and gates on the owner's Mac.

Rust first follows the project's rule that Rust writes the goldens; the TypeScript port follows in
the same change so the runtimes never disagree at a commit on `main`.

### D8. Gates

Run on the owner's Mac with `bench-jfb.mjs --gate --apps react,solid,nx-wasm,nx-sink,nx-sink-rowview`:

1. Create, replace and append 1k at or under 1.05x React for `nx-sink` (inline). Expected about 0.95
   to 1.05x.
2. `nx-sink-rowview` within 5% of `nx-sink` on every row, and on the JS heap.
3. JS heap after 1,000 rows reported against React's 4.65 MB; expected about 5.3 to 5.8 MB, the rest
   being compiled engine code (stage 5's work). A target, not a gate.
4. No row of the nine slower than a baseline run of `main` in the same session, on the same machine,
   by more than 3% (review RF14: a file from another day drifts more than that); `nx-wasm` (Rust) gets
   the same check against its own column.

A gate that misses is put to the owner in writing in *As built*, as before.

### D9. Later build variants this design keeps room for

Both are build-time specializations, like the guarded and metered builds, not redesigns:

- *Direct DOM, no stream.* With compiled hole bodies (stage 5), a client-only build can write the
  DOM from value entries and holes and skip the op log and its replay. The stream stays the specification of what
  happens; the build is tested as `DomSink` is, node by node against `DomApplier` after every step.
  It applies only to client components: server components, workers and the wasm engine keep the
  stream at their boundary.
- *Unguarded.* A build with no fork, no journal and no fuel, where a failed flush leaves the DOM part
  updated and breaks the session until `reset`, as a throwing sink does today. It cannot offer
  `undoFlush`, `keepUndo` (hot reload, time travel), the deferred-run retry of part C3, or a failed
  dispatch that leaves no trace, so it suits production clients and not the previewer or tools.

Nothing in D1 to D6 depends on the stream or on rollback in a way these builds would have to undo:
value entries and placements are what both would run, and the slots with cells are where both would keep state.

### D10. A stateless placement is a level on the slot its body makes

*Amendment, after part 7.* Part 7's third finding is where `RowView`'s remaining cost is. Per row,
`RowView` still holds a component slot, its `Made` with the creator's scope reference, the
`RowView` fragment its `Held` keeps, the `Held` record, and the `selected` prop's computation
record, plain entry and cell. That is 1.21 MB per 1k rows in Node over the inline row (3.32 MB
against 2.11) and 0.73 MB in Chromium (6.58 against 5.85, +12%). On the owner's Mac, before part 7
(`results/2026-12-12-mac-lean.json`, at `5d2ac61`), `nx-sink-rowview` was 1.11 to 1.13x `nx-sink`
on create, replace, append, select, clear and create 10k, and its heap was 1.20x (7.10 MB against
5.93). Gate 2 asks for 5%. Part 7 concluded that this needs a placement that is not a component
slot. This decision gives it one.

**The owner's choice (2026-12-13).** The first text of this decision folded a placement only when
its body was one element construction, or a chain of stateless components that ended at one, and
kept a slot for every other body. Three rules were put to the owner: *elements only* (that text),
*elements and external components* (its open question 2), and a *general rule*. The owner chose
the general rule:

> A stateless placement is never a slot of its own. It is a level on whatever slot its body makes.

The narrower rules are under *Alternatives considered*. What the review of the first text forced
(RF35 to RF48: environment sources and watchers per level, `Made` per level, the building order
with the `maxInstanceDepth` check, identity steps, the forcing sites and the fallback, copying a
written slot) holds for every kind of slot below, and every guarantee stays: no batch, value,
diagnostic (outcomes decided by native stack exhaustion excepted: `maxStackBytes` in Rust, the
JavaScript engine's stack `RangeError` in TypeScript; *Counting*), handler token, dispatch result, live
item, identity path, reload path or report, fuel count or meter count moves, and `component` is
still charged once per placement. Only the census changes.

Words used below. A *level* is a folded placement, and only that. The slot that holds a chain of
levels is the slot the innermost level's body makes, its *end slot*. The end slot's *own part* is
what the slot would be with no levels: a template instance, a block or a component instance. A
slot that holds levels and has no own part yet, while it is being built, is *reserved*. The
component depth is counted in *steps* (`maxComponentDepth`), never in levels. A *held position* is
a block position that holds a construction directly (D4): level 0's outer position when it is one,
and the body position of each level whose content is a construction (the next level, a template
instance or a component instance). The body position of a level whose body makes a block is no
held position: the block is its content, as a component's body block is today.

**Which placements fold.** Every expanded placement made from a fragment (`component_fragment`)
folds, except a placement whose declaration keeps its slot (a declaration on a cycle, or one whose
walk ends at an own part too large to be named beside levels, both below) and the outer placement
of a chain past a per-slot bound (*References to a level*); the four cases in which a placement
keeps its slot are listed after this paragraph's rule. Whether a declaration folds is a property of
the declaration alone, so it is computed once per declaration, from the linked image, before
anything is placed. It is found by following the body's construction from declaration to
declaration with a visited set. The walk goes on from a declaration only when its body node is held
directly (D4: a lazy node that is a construction) and is a construction of an authored component
that declares no state, has a body and is not abstract; it then goes to that component's
declaration. A declaration whose walk meets a declaration already on the walk *keeps its slot*:
the fold is the least fixed point of the rule. Every other declaration *folds*: its walk ends at a
body that makes a slot (any body that is not such a construction), at a construction of a
component that declares state, or at a construction whose target does not resolve or names an
abstract or bodyless component. One more test is made where the walk ends, with the same image and
in every build (review RF57): the end's own part would take its computations from 0 below `LEVEL`
(*References to a level*), and how many it has is fixed by the program (a template instance's
hole computations, value entries and held record, from its tnode; a component instance's prop
computations or whole evaluation, fixed group (when its tnode has fixed nodes) and held record,
from the construction; a block's one computation, or 1 plus a provide block's entries).
A declaration whose end has `LEVEL` computations
or more keeps its slot, as do the declarations whose walk reaches it; a slot with no levels names
any index, so nothing is ambiguous there and no program fails for it. No program comes near it; the
test exists so that the bound is a rule and not an assertion. A walk that ends at a target that does
not resolve, or names an abstract or bodyless component, has no own part and passes the test.
*Bodyless* here means an authored component whose declaration has no body, which the body check
refuses (`nx-ir-component`). An external component is never such a target, though it has no body
either: its construction is a stream tnode, so it ends the walk at its template instance (the
second row of the table below), an own part with hole computations, value entries and a held
record, which this test counts like any template instance's (review RF65).

*As built (review RF71):* the end test counts an upper bound both runtimes share, not the exact
computations above (part 8, deviation 5: twice a template-instance end's IR hole count plus one, a
stateful component end's tnode IR hole count plus two, one for a block end or one plus a provide's
overrides, none for an unresolved, abstract or bodyless target), and the fold is computed per
declaration on its first use, not before anything is placed (part 8, deviation 4); both are
functions of the image alone, so no result differs.

So `component <Loop /> = <Loop />`, `A` whose body is `<B />` with `B` whose body is `<A />`, and
a declaration whose walk reaches such a cycle, keep their slots, and fail at `maxComponentDepth`
(or the stack) as they do today; each is a recursion that never ends, since every body on the walk
is one construction. A recursion through anything else is no cycle of the walk: `Tree`, whose body
is `<div><Tree … /></div>`, folds into its `div`, a `Tree` whose body is `if n > 0 { <Tree … /> }`
folds onto its if block, and a stateless component whose body places a stateful one that places it
again folds onto that component instance's slot. The computation never fails. A target that does
not resolve, an abstract component or one with no body no longer stops the fold, as it did in the
first text: the placement that names it folds, its slot stays reserved when the body's
construction fails (*Building*), and the failure stays where it is today, at the point where that
construction is placed (`nx-ir-component` from the body check, or the resolve error), after the
outer placement's prop runs and `component` event. The compiler refuses a construction of an
abstract component (`infer.rs`, "Cannot instantiate abstract component", and `builder.rs`), so
only an image made by hand reaches this case, and its baseline comes from such an image (task 5.9;
review RF65). Both runtimes compute it the same way, with no
schema, and store it beside the declaration (Rust in the linked module's statics, TypeScript in
`engine.statics`).

A placement **keeps its slot** (it is an expanded placement as D3 defines, with its body held or in
a block) in four cases only:

- its declaration keeps its slot (a cycle, or an end with `LEVEL` computations or more, above);
- it is a stateless root entrypoint: its props are the host's arguments, written through
  `CellRef::Prop` by `set_arguments`, and `root_value` and `reset` tell it by a component slot
  with no `held`;
- it is a descriptor in data: its props are fixed cells and its `$env` entries are `carried`;
- it is the outer placement of a chain that would pass one of the per-slot bounds of *References to
  a level* (below): more levels on one slot, more level cells or more level computations than the
  references can name. No program in the corpus comes near them; the rule exists so that no
  reference is ever ambiguous.

The root and a descriptor have no fragment and no `Made`, so a level's `Made`, the fragment rebuilt
from it and the leaf match would each need a rule of their own, for two placements per tree at
most. A placement that keeps its slot is the outer end of no chain: the placement its body makes
folds or not by its own declaration and, when it folds, by its own bound test as the outer
placement of a chain of its own (the chain below the kept slot, a suffix of the one tested; RF57),
so a stateless root whose body is `<RowView … />` keeps its slot
and the `RowView` below it folds. A component that declares state is never folded, and its slot can
be an end slot. A stateless placement inside its body folds by the same rule as anywhere else.

**The slot a body makes.** The innermost level's body position is built as a component's body
position is today (`build_position` with the body's `Spec`: `body` set, the component's `ns`, no
`field` and no `result`), and what it makes is built into the reserved slot instead of being
inserted as a slot of its own:

| Body of the innermost level | End slot's own part | Body position |
| --- | --- | --- |
| an element construction whose derivation is a stream template | its template instance | held |
| a construction of an external component | its template instance (its tnode is a stream tnode) | held |
| a record or union case construction held directly | its template instance, which is data | held |
| a construction of a component that declares state | that component instance, with its prop and state cells, emit table and body | held |
| a construction of a stateless component that folds | none: the next level, added to the same slot | held |
| an `if` or `ifIs` | an if block | not held |
| a `for` or `forRange` | a for block | not held |
| an `array` (a body of several roots) | a sequence block | not held |
| an `envProvide` at its top | a provide scope block, with its override cells | not held |
| any other node: a call, a read, text, a record built whole | a leaf block | not held |
| an empty body | the block its node makes, with no items | not held |

*An empty body* (decision). An empty body is a body node that makes no item. It is not a
declaration with no body: placing one of those fails with `nx-ir-component` (`new_component`,
`place.rs`), folded or not, before any level is added for it. An empty body is a node like any
other: an empty `array` makes a
sequence block with no elements, and an empty value makes a leaf with no items. The level stands on
that block. The block writes nothing, counts no live item and is charged its own hole run, as the
placement slot's body block was. Keeping a slot for an empty body was considered and not taken: the
block exists today as well, so the exception would keep one slot more and add a rule with no gain.

*The fallback* (part 2's deviation 4, review RF37 and RF48). A held construction that gives no
fragment of its own makes a leaf. It is taken only when the evaluator does not make fragments,
while a forcing is under way, and neither engine builds a block position inside a forcing. Rust has
six forcings: a handler's run (`dispatch.rs`), a forced fragment (`engine.rs`), a default evaluated
whole and a state default's settling (`place.rs`), equality's `place_output` of its two sides
(`eval.rs`) and a read of markup content (`run_if_content`, `content.rs`). TypeScript has the first
five (`dispatch.ts`, `engine.ts`, `bodies.ts` twice, `evaluate.ts`) and reads markup content
(`runIfContent`) with no forcing. Each wraps a run of the evaluator only, which places nothing. So
the fallback cannot be met at a level's body. Under the general rule it needs no rule of its own
there: the leaf it would make is a leaf block, which the level stands on as on any other block,
and its item places the next fragment as a leaf places one (the first text's internal error is
dropped). The outer position of level 0 keeps the fallback as today, since it can have a `field`
or a `result`: the leaf is made and places the end slot as its item, a placement a leaf placed.

**A level stays with its end slot.** The end slot's own part is the content of the innermost
level's body position, which is one node of one declaration, so it is never replaced while its
levels stay:

- a block's rerun changes the block's content and keeps the block's slot. An `if` that selects
  another branch drops the old branch's content and builds the new one under the same block; a for
  block's rows are matched, added, moved and dropped under it; a leaf's items are matched in place;
  a provide scope's overrides are written in its cells; a sequence's elements are fixed. The levels
  are in the slot, not in the block's content, so none of these touches them;
- a held construction at a level's body is the same construction node on every run, so its rerun
  gives a fragment of that node, which is carried (D4) and never replaced;
- a template instance's or a component instance's own part is kept by the rules that keep it today,
  and a component instance keeps its state with it.

So the end slot and its levels are made together and dropped together: only the drop of the outer
position's content (a leaf item that changes, a branch, a row or a realized item above) or a
reload's rebuild replaces them, and then the whole slot goes.

**What a level holds, and where each part goes.** A level is everything D3 gives an expanded
placement except the slot:

| Part | Placement slot today | Folded |
| --- | --- | --- |
| component identity (module, declaration, name, `ns`) | `Component.module`, `index`, `name`, `ns` | the level. It names the `component` event's site, a handler run's site, an effect's component name and the reload step |
| owner of the handlers its body makes (emit routing, effects, handler runs) | the slot | the level, named by the slot and the level's index. `owner_of` and `ownerOf` stop at a level's body scope as they stop at a placement slot's body scope. Of the own parts, a component instance owns what its own body makes, as today; a template instance and a block own nothing, so a handler made in them, or in the props of a component instance's construction, is owned by the innermost level |
| creating scope, captures as cells, stamps, around, data environment | the slot's `Made` | level 0 stores its `Made`. Every other level's, and the own part's when it is a template instance or a component instance, is derived (below), except a record or union case instance's, which stays stored. A block has none |
| the fragment the position holds (`Held.value`) | kept | rebuilt where `Held.value` is read (a hole's values read as a value, `block_values` and `block_value` in `items.rs`, as a realized list's item reads them): from level 0's `Made` at the outer position, from a derived `Made` at a body position. Which position a reader asks about, and so which fragment it gets, is given by *Which position a slot answers for* (below): those two functions test for levels before they test for a block. A rebuilt fragment has call depth 0 and no `deferred` node, as every held construction's fragment has. Only `Held.value` goes. A placement a leaf placed has no `Held`: the leaf's item keeps its fragment as today, with whatever call depth and `deferred` node it has (`carry_around` reads and writes it there, and the leaf match compares it with level 0's `Made` through `kept_made`) |
| the held position's computation (watching the provide scopes, carrying around and stamps) | the slot's `Held.comp` | one held record per held position: level 0's for the outer position, then level `k`'s body position's, when it is a held position (it holds level `k + 1`, a template instance or a component instance), in that order. A record whose computation read nothing and captured nothing is the shared empty one. What belongs to the position and not to the computation (its `listed` flag, and level 0's `ctx` and `within`) is held by the level beside the record's handle, never in the record, so a shared empty record loses none of it, and a rerun of the record writes the position's flag again, as `rerun_held` writes `Held.listed` today (review RF58). Each held position still counts its one live item. A block end has no held record for the innermost body position, as a placement slot's body block had none |
| carried `$env` entries | `Component.carried` | the level |
| props | `props` cells and `plain` computations | *prop entries* of the level (below) |
| alias sources | `Component.aliases` | the level's alias list: an alias has no entry, but its source is still listed |
| emit table | `Component.emits` | the level |
| environment source and its watchers | the slot (`Slot.watchers`, a `Comp.sources` entry) | the level (*Environment sources* below) |
| scope references | `ScopeRef { id, generation, body }` | the same with a level field (*References to a level*): a level's fragment scope reads its captures and its body scope its props. The own part reads its creator, the innermost level's body scope: a template instance's template and a component instance's prop holes through the derived `Made`, a block's computations through `scope_at` |
| cell references | `CellRef::Prop(slot, i)`, `Capture(slot, i)` | a prop entry or capture of a level: a cell of a new kind, `Level(slot, n)`, with `n` numbered through the slot's levels (*References to a level*). A component instance's own `Prop`, `State` and `Capture` cells and a template instance's `Capture` cells name the slot with no level, as today |
| what a leaf holds for it | `Placed::Component(slot)`, as many items as its body | `Placed::Instance(slot)` when the own part is a template instance (one item and one node, as for any template instance, and as the held positions of the placement slots gave: each held one construction, not listed); otherwise `Placed::Component(slot)`, whose items are those of level 0's body position: where `placed_len`, `refs`, `refs_into`, the leaf's offset walk and `again_block` read a component's body, they read the content of level 0's body position as *Which position a slot answers for* gives it (level 1 when there is one, else the own part: a block itself, or a component instance as a held construction, never that component instance's own body directly). Every reader that asks whether a placed item is a placement (`carry_around`, the leaf match) also takes a slot that holds levels, whose fragment is level 0's |
| component depth | one step per component slot | one step per level, and one for a component instance's own part (*Building* below) |
| identity path | `Item`, `Node`, `Component` steps of the slot | the same steps, built from the levels, outermost first. Level 0's steps are those its placement slot had: for a placement a leaf placed, the leaf's `Item` (its index, data, the slot's `ordinal` and creator path), then its `Component`; for a placement held at a block position, the `Node` of the held construction and an `Item` (index 0, no data, the slot's `ordinal`, the creator path), then its `Component` (`path_within`, `identity.rs`). Each later level adds, at the body position it stands at, a `Node` and an `Item` (index 0, no data, ordinal 0, the creator path to the level above) and its `Component`. The own part adds what it added as a slot of its own: a template instance the same `Node` and `Item` and its `Instance`; a component instance the same `Node` and `Item` and its `Component`; a block its own `Node` alone, as a component's body block does today. A folded slot has one `ordinal`, level 0's: `number` gives one only to a slot placed under a leaf (`flush.rs`), so a slot held at a component's body has 0 today, and each inner step writes 0. `creator_of` (whose `scope.id == id` guard compares the slot and the level), `enclosing_instance` and `Build.placed` (keyed by slot id today) take a slot and a level |
| reload path and report | one step per placement slot | one step per level, then the component instance's own step when the own part is one. The reload walk treats each level as an enclosing instance in turn, and asks the reload seed for each level where the placement slot asked it, so matching, `unmatched` and the report are unchanged |
| devtools, `sourceTree`, value origins | name the placement's site | unchanged: they read sites, not slots. The metered TypeScript `dump` lists the levels on the slot, and it is compared only within one runtime (undo) |

*As built (review RF71):* a leaf holds `Placed::Component(slot)` for every folded chain, an
instance end included (part 8, deviation 3), and a level's props are cells and computations as a
placement slot's were, not prop entries (part 8, deviation 2; *Prop entries* below). A level's
`Made` is derived only where its fragment is the plain one (part 10, 1).

**Which position a slot answers for** (review RF49). Today a placement slot and each slot below it
are separate ids, and several readers answer by the kind of the slot they are given. Folded, one id
stands for the outer position and for the body position of every level, and the answers differ
when the own part is a block or a component instance. So a reader never asks a folded slot "what
are you"; it asks "what does this position hold", and the position is one of:

- *position 0*, the outer position: what the slot's parent (or the leaf that placed it) sees;
- *position `k + 1`*, the body position of level `k`, for `k` from 0 to the number of levels less
  one; the last of these is the innermost level's body, whose content is the own part.

Position `p` holds level `p` while `p` is less than the number of levels, and the own part
otherwise. Every reader answers for a position as the slot that held that position answered
before folded placements:

| Position holds | `listed` | its one value (`block_values`, `block_value`) | a placement (`carry_around`, the leaf match, `fail_item`'s "held a component") | scope (`frame_of`, `item_of`) |
| --- | --- | --- | --- | --- |
| level `p`, held (`p` is 0 at a held position, or `p > 0`) | that held position's flag, as `Held.listed` of the placement slot: what `items_of` (`itemsOf`) gave when it normalized the held value at the position's field or function result. At position 0 that can be true: a construction held at a sequence-typed field or result is normalized to a sequence of one, so it is listed (review RF58). At a body position (`p > 0`) it is false, since a body position has no field and no result and nothing normalizes there | the fragment rebuilt from level `p`'s `Made` (level 0's stored, later levels' derived) | yes, with level `p`'s fragment | level `p`'s scopes |
| level 0, placed by a leaf (no held record) | true, as `listed_of` gives a component slot with no `Held` | not asked: a leaf's item keeps its fragment | yes, with the item's fragment | level 0's scopes |
| the own part, a template instance | its held position's flag (false: it is a body position) | its fragment rebuilt from its `Made` (derived, or stored for a record or union case) | no | the instance's |
| the own part, a component instance | its held position's flag (false: it is a body position) | its fragment rebuilt from its derived `Made` | yes (a component slot, as today) | the component's |
| the own part, a block | the block's own `listed` | the block's values, descending into its branches, rows, elements or items, as today | no | none: a block is no scope, as today |

So every function that takes a slot and branches on its kind tests for a level first and the own
part's kind second, given the position it is asked about: `listed_of` (`live.rs`; `listedOf`,
`live.ts`), `block_values` and `block_value` (`items.rs`; `blockValues`, `items.ts`), `frame_of`
and `item_of` (`engine.rs`), `fail_item` (`items.rs`), `compose`, `refs`, `refs_into`,
`placed_len` and the leaf's offset walk (`place.rs`, `place.ts`), and `again_block`. Which
position each caller asks about is fixed by where it stands:

- the slot's parent (a provide block or an if block reading its body's `listed`, the root, a row,
  a realized item, `compose` of a parent block, a hole's `block_values` and `block_value`, a
  realized list reading its items, `fail_item` for a realized item's content) asks position 0;
- a leaf's item that placed level 0 (`Placed::Component`: `placed_len`, `refs`, `refs_into`, the
  offset walk, `again_block`) composes level 0's body, so it asks position 1, as `refs` of a
  placement slot composed that slot's body;
- a held position's own reader (the content of level `k`'s body, composed when position `k` is
  composed) asks position `k + 1`; a component instance own part's body is a slot of its own below
  the end slot and is read as today;
- a scope reference names its level (*References to a level*), so `frame_of` and `item_of` answer
  for that level's scope when the reference has one and for the own part's otherwise.

Worked through the cases that differ: with `if c { <Items items={xs} /> }` at a field that is no
sequence (an element's children) and `Items` a `for` body, the if block reads position 0 of the
folded slot, level 0 held, `listed` false, so a list of one row writes its node as it did, not a
list of one node; at a field typed `object+` position 0 is listed, as the `Framed` case below.
A leaf that placed `Outer` over `Items`
reads position 1, which is level 1 (`Items`, held, `listed` false); a leaf that placed `Items`
alone reads position 1, which is the for block, whose own `listed` (true) is what it read as the
placement slot's body block (with one row the leaf's `LIST_SET` holds the row's node, the one item
`refs_into` gives: see *A leaf's `LIST_SET` of a listed body*, below).
A leaf that placed `Frame` over a stateful `Counter` whose body is a
`for` reads position 1, the component instance held at `Frame`'s body (`listed` false), not the
`Counter`'s body block. A realized list whose items are a row body `<Items … />` reads position 0
of each row's content, one value per row, the `Items` fragment, not the rows of the for block. In
`environment-placed-handlers`, `Framed` holds a stateless `Box` (folded onto its `Panel` instance)
as a provide's body at `Panel.children: object+`: level 0's held position normalizes the `Box`
fragment to a sequence of one, so position 0 answers `listed` true, and the `Box` body position,
position 1, answers false, as the held `Box` slot and its body's held `Panel` answered today. A
root function whose result type is a sequence and whose body is one folded construction is the
same case through `result`. No value, `listed` flag, item count or op moves.

**A leaf's `LIST_SET` of a listed body (fixed in this change, before the fold; review RF68).**
Today's engine had a defect on this path, in both runtimes, that has nothing to do with the fold,
and this change fixes it as a part of its own, before section 5 (tasks, section 4b), so that the
baseline of task 5.1 holds valid batches. When a leaf in a list sink replaced one item of one node
with a `Placed::Component` whose body is a listed block of one item (`Items` alone, a for block of
one row), the counts were one and one, so the leaf wrote `Change::Set` with `refs` of the incoming
item, and `refs` of a `Placed::Component` composes the body block, which `compose` gives as a list
of one node because the block is listed (`place.rs`, `refs` and `compose`). The batch then had a
`LIST_SET` whose value is a list, which both decoders refuse ("a list item … is empty or a list":
`decodeBatch` and `HostMirror.apply`, `packages/value-stream/src/wire.ts`; `wire.rs`). The fix,
alike in `reconcile` (`flush.rs`) and its TypeScript twin (`flush.ts`): a replaced item's ops are
built from `refs_into` of the incoming item, which flattens (one entry per item of the stream), and
the leaf writes `Change::Set` with that one entry only when the old item was one item and
`refs_into` gave exactly one; otherwise it writes the splice, as it did. Every other replacement
writes what it wrote: `refs_into` of a placement whose body is not listed, of an instance, of data
or of an inline value is the `refs` the `Set` held. A whole-property hole (`SET` of the field) and
an `if` block (a splice from `block_refs`) never took this path. The `leaf-listed-body` corpus
program pins it: `Picked` replaces `<b>none</b>` beside a static sibling with `Items` of one row
(one `LIST_SET` whose value is the row's node), of two rows (one splice of the two nodes), and back;
`Shapes` does the same where the leaf is an element's only child (position 0) and among an external
component's children, beside an `if` block. No other golden moved. The fold keeps the fixed
behavior: position 1 of a folded `Items` alone is the for block, as the placement slot's body block
was, and the leaf's `Set` holds the item `refs_into` gives.

**The `Made` each level keeps.** Level 0's `Made` is the one its placement slot holds today, from
the fragment placed at the outer position: module, declaration, node, template, tnode, `ns`,
creator and `through`, captures, stamps, around, data environment and `is_data` (false, since a
component construction is no data). Level `k + 1`'s `Made`, and the own part's when it is a
template instance or a component instance, are what the body position of level `k` gives by
construction, and are derived, not stored, in both runtimes:

- module and declaration: level `k`'s component's; node: that declaration's body node; template
  and tnode: that node's (it is held directly, so it is lazy);
- creator: level `k`'s body scope, with `through` set; no captures; no stamps;
- around: **empty**. A component's body starts from nothing: `around_under` (`engine.rs`) and
  `aroundUnder` (`live.ts`) take no base from a component whose body is the position, so the `tr`
  of `RowView` has an empty around today, and so does each inner level and a stateful component
  held at a body. It is never the around of level `k`'s own fragment;
- environment: empty, and `is_data` false, for an element, an external component or an authored
  component;
- `ns`: the namespace of the body position, which is level `k`'s `ns`.

One own part is not derived: a template instance of a record or union case construction is data.
Its fragment holds the whole environment it was made in (`fragment` in `engine.rs`: `is_data`, and
`made_in` of the place), which a rerun of its held record writes again when a provide around the
slot changes, so no rule gives it from the levels. Its `Made` stays stored, as the instance's is
today. A block has no `Made`: its module, declaration, node, sites, `body` flag and `ctx` are the
block's own fields, as today.

`session-shortcuts.test.mjs` keeps comparing a derived `Made` with what the run makes, in the
metered build, since `Rendered.heldFragments` may fall where inner fragments are no longer made.

*As built (review RF71):* a level after the first, or an own part, takes the `Made` derived for
its declaration's body (one per declaration and namespace, creator `BODY`) only where its fragment
gives what that body gives by construction: made with no run through the level's body scope, with
no capture, stamp, around or data environment (part 10, 1; `derivedMade`, `place.ts`). A fragment
that a run or a forcing made (under an operation budget, for one) keeps a `Made` of its own, as
level 0's, and its captures are level cells of that level, after level 0's; the bound's cell count
does not count them (*References to a level*, below). TypeScript places a later construction
there from the derived `Made` with no run (`holdBody`), which its metered build checks against the
leaf's run as it checks a held fragment (review RF73; part 11).

**Environment sources and watchers.** Both engines track the environment of a computation by
slot: `Comp.sources` lists the slots its environment takes entries from, innermost first, `around`
says how many of the first of them give what it captures, and each source slot holds the
computation in its `watchers` (`live.rs`, `sources_of`; `live.ts`, `aroundUnder`). A change at a
source marks its watchers: `mark_watchers(source, …, around)` runs every watcher that captured and
has the source among its first `around` sources, and checks the readers of changed entries.
Folded, a *source* is a slot or a level, named by the slot and the level's index (the own part is
the slot; *References to a level* gives the encoding), and each level holds its own watcher set. The levels stand between the own part and the
slot's parent, where the placement slots stood, and every walk upward (`sources_of`,
`environment_under`, `around_under`, `scope_at`, `owner_of`) treats them as the slots they replace:
from the own part the walk goes to the innermost level, from level `k + 1` to level `k`, and from
level 0 to the slot's parent. Where a walk asks whether a position is a component's body
(`component.body == Some(below)`), level `k`'s body is level `k + 1`, or the own part for the
innermost level. So every computation has the sources and `around` it has today, with each
placement slot replaced by its level:

- a level's own prop, default and handler computations start the walk at the level (`own`):
  sources `[level, …]`, around 1, as `[P, …]` with around 1 today;
- a template instance end: a computation of the instance's own template has sources
  `[instance, innermost level, …]` with around 1: a level is its source but not its around, as `P`
  is for `[I, P, …]` today;
- a component instance end: its own prop, default and handler computations have
  `[component, innermost level, …]` with around 1, as `[C, P, …]` today, and the content of its
  body walks through it as today;
- a block end: the block's own computation (an `if`'s condition, a `for`'s list, a leaf's run) and
  a provide block's override computations start the walk above the block, where they started at
  the placement slot today: at the innermost level, whose body is the block, so the body test
  leaves their around 0 there, as `[P, …]` with around 0 today. Content inside the block (a
  branch, a row, a sequence element, a provide's body) walks through the block (a provide block is
  a source of its body) and then the levels, as it walked through the block and the placement
  slots;
- a held position's record starts the walk above its position: level 0's at the slot's parent, as
  a held slot's computation starts at its parent today; level `k + 1`'s, and the own part's when it
  is held, at level `k`, where the body test leaves its around 0;
- a data instance end closes the layers at the instance, as today: the levels are no sources of the
  computations inside it, as the placement slots were none;
- under a realized item, which captures the whole environment of its position, the levels are
  sources and around of what is inside the item, as the placement slots were (`whole` in
  `sources_of`); a realized item of a template instance end stands under the instance's own part,
  and the instance's realized items are visited after its content, as today.

A change at level `k` marks what a change at placement slot `k` marked, and nothing else: a new
around marks level `k`'s own computations that captured (its props and handlers), and a change of
its stamps or carried entries checks every reader of those entries, inside the level and below it,
whatever the own part is. `mark_entries` and `mark_watchers` are called with the level as the
source. `take_mark`'s place of a computation is a slot and a level: `own` and
`environment_of(at, own)` and `around_of` take the level, so a checked record is checked in the
environment it was recorded in. The order of a level's layers is the placement slot's: a
computation of the level's own reads the layers above it and the level's stamps; a computation
inside the level's body reads the level's stamps and then its carried entries, inner to the
stamps. Neither reads another level's carried entries except as a position inside that level's
body.

`carry` of a new fragment at the outer position (a held position's rerun, a leaf's kept item, or
`carry_around` of the instance above) writes level 0's `Made`: each capture to level 0's capture
cell, its stamps and data environment, and its around. It marks level 0's watchers, as it marks a
placement slot's. It never reaches `carry_around` for the folded slot: `carry_around` carries a
*template instance's own* around to the components its template uses, a placement slot has none
(`live.instance(id)` is none, so it returns at once today), and a template instance end's own
around is the derived empty one, which no fragment writes. A slot with levels that a template
places is reached by `carry_around` of that template's instance through the item that holds it,
whatever its `Placed` kind (above), and is carried as level 0, never to its own part.

**References to a level** (review RF51). A level is named by its slot and its index on that slot,
0 for the outermost. Every reference that names a level does so within the room the references
have today, so no packing changes width:

- *Scope references.* `ScopeRef` gains a `level` field: the level's index, or none for the slot's
  own part. Rust holds it as a `u16` with `u16::MAX` for none, in the padding of
  `{ id: u32, generation: u32, body: bool }`, so a `ScopeRef` stays 12 bytes. TypeScript adds a
  `level` field to the object, `-1` for none. `kept_made` and `sameScope` compare it with the other
  fields; a scope with a level and one without are never the same scope.
- *Cells.* A level's captures and prop entries are cells of one new kind, `Level(slot, n)`, in
  both runtimes: Rust `CellRef::Level(Id, u32)`, whose payload is the size of `Prop`'s, so
  `CellRef` stays 12 bytes; TypeScript `CellKind.level = 7`, the one value of the 3-bit kind no
  cell uses, with `n` in the existing 16-bit index field of `(id * 0x10000 + n) * 8 + kind`. `n`
  is numbered through the slot's levels, outermost first: level 0's captures, then level 0's prop
  entries in declaration order (an alias has no entry and takes no number), then level 1's prop
  entries, and so on (only level 0 has captures, since every later level's `Made` is derived).
  *As built (review RF71):* each level's captures, then every prop its declaration declares, an
  alias's placeholder included (part 8, deviation 2); a later level has captures when its `Made`
  is not derived (*The `Made` each level keeps*).
  Each level stores the first number it uses. The numbering is stable, since levels are only
  added while the slot is built and never removed while it stands. The own part's `Prop`, `State`
  and `Capture` cells keep their kinds and indices, so nothing below the own part changes.
- *Computations.* D10 already numbers a slot's computations through its levels and then its own
  part. To keep every own part's index what it is today, a level's computations take the indices
  from `LEVEL = 0x80000` upward, numbered through the levels as cells are, and the own part's
  keep theirs from 0. The index is a name, not the order (*Flushing* gives the order). TypeScript's
  `compRef(slot, index)` (`slot * 0x100000 + index`) is unchanged; Rust's `CompRef { slot, index }`
  is the same with the same base. An own part with `LEVEL` computations or more cannot be named
  beside levels, so a declaration whose walk ends at one keeps its slot, decided with the fold
  when the program is prepared, in every build (*Which placements fold*; review RF57). Only a slot
  with no levels holds such an own part, and its indices are unambiguous there as today (nothing
  checks the 0x100000 bound today, and nothing starts to). The metered build (a debug assertion in
  Rust) asserts that a slot with levels has fewer than `LEVEL` own computations, as a check of
  that rule, not in its place.
- *Enumerating a slot's computations* (review RF56). A slot's computations are two index ranges:
  the levels' from `LEVEL` to `LEVEL` plus the level computation count (each level stores its
  first index, and the slot the total, as for cells), and the own part's from 0 to the own part's
  count. `computations(id)` returns the two counts (Rust `Computations { own: u32, levels: u32 }`;
  TypeScript two methods on `MarkedTree`, `ownComputations(id)` and `levelComputations(id)`), never one count
  that a caller would read as `0..count`. Every loop that walks a slot's computations by index
  walks both ranges: in Rust `Marks::holds` (`tables.rs:213`) and `clear_slot` (`tables.rs:795`),
  in TypeScript `holdsMark` and `clearSlot` (`journal.ts:469`, `:655`), which clears each
  index's mark and its deferral. So `clear_slot` of a slot about to be freed clears every level
  computation's mark too, and a slot that takes the id later, with levels of its own, inherits
  no mark. These four loops are the only callers of `computations` in either runtime today; any
  loop added later walks both ranges the same way.
- *Environment sources.* A source is a slot or a level. Rust's `Comp.sources` holds a
  `Source { id: Id, level: u16 }` (8 bytes for 4 today) with `u16::MAX` for the slot itself.
  TypeScript packs a source in one number, `slot * 0x100 + (level + 1)`, with `0` in the low
  field for the slot itself, so that it stays a small integer (review RF57): V8's small integers
  are 31 bits with pointer compression (Chromium) and a bare slot id is one up to 2^30, so the
  packed source is one while the slot id is below 2^22 (4,194,304), and a `sources` list keeps 4
  bytes an element. A wider low field would make it a double from slot 16,384 on (`0x10000`) and
  every list that holds one 8 bytes an element. Slot ids are reused from a free list, so they
  track the live slots, and 2^22 live slots is past any heap a session runs in; past it the packed
  number is still exact (below 2^42, since slot ids are below 2^34) and costs 8 bytes an element,
  which is accepted. The low field bounds the levels on one slot to `0xFF` (*the bounds*, below).
  Every reader of `sources` decodes it; a watcher set is found by the slot and, for a level, in
  that level.

The bounds per slot are then: at most `0xFF` levels (TypeScript's source field; every level is a
component step, so a chain past it needs `maxComponentDepth` raised above its default of 100); at
most `0x10000` level cells (`n` below `0x10000`, TypeScript's index field); and at most `0x80000`
level computations. Rust's wider fields are held to the same bounds, so both runtimes fold the
same placements. A whole chain is known when its outer placement is about to reserve its slot: the declarations on the walk of its
declaration are fixed (the walk is a property of the declaration), each level's computations (its
held record, prop computations or whole evaluation, fixed group and handler properties; *Prop
entries*) come from its construction's tnode (the outer one at the placement's site, every later
one a body node), and the captures, which only level 0 has, from the fragment being placed. The
prop entries a chain takes are not fixed per declaration: an alias takes no number, and whether a
prop is an alias depends on the construction, on whether it is evaluated whole and on whether a
source cell is found for it, so one declaration placed as `Badge` is in `Shown` (one alias, one
entry) and in `Spread` (evaluated whole, no alias, two entries) takes different counts (review
RF59). So the level-cell test does not count entries: it counts, for every level, the props its
declaration declares, an upper bound of the entries it takes, decided by the declarations alone.
The test is a rule and not a measure, so an upper bound serves: the numbers a chain takes are at
most what it counts, and both runtimes count the same. A chain whose entries would fit but whose
declared props do not keeps its outer slot, which no program comes near. All of it but level 0's
captures and level 0's computations is fixed per declaration, so it is summed once, with the
fold, when the program is prepared (review RF57): each folding declaration stores, beside its
fold, the sums over its walk from itself on (the number of levels, the declared props of every
level, and the computations of every level after the first, from the body nodes, its fixed group
counted). The test at a placement is then a few additions and comparisons: the declaration's
stored sums, plus level 0's captures (the fragment's capture count) and level 0's computations
(from the construction's tnode at the site: its held record when the outer position is held, its
prop hole computations, its fixed group when the tnode has fixed nodes, or its one whole
evaluation), against the three bounds. The computation test, like the cell test, decides no
alias: it counts every prop hole of each level's tnode, an alias's and a default's included, as
`plain` is sized today (`Badge` under `Shown` counts two prop holes with one of them an alias), so
both runtimes count the same at a site. The two tests differ across sites in one way: the cell
count is a declaration's declared props wherever it is placed, while the computation count
follows the construction (`Badge` takes its held record and two prop holes under `Shown`, one
whole evaluation under `Spread`). It decides no alias and walks no chain, so the 1,000
`RowView` rows of a page pay one such test each. The placement a kept slot's body makes is tested
from its own declaration's sums, which are those of the suffix. The test is made there, after level 0's body and depth checks and before the slot
is reserved: when the chain's levels, level cells or level computations would pass a bound, the
outer placement keeps its slot (the fourth case of *Which placements fold*), and the placement its
body makes is the outer placement of a chain of its own, tested the same way when it is placed.
Since that chain is a suffix of the first, it is shorter, so the test ends. The test is never made
in the middle of a chain, so a kept slot is never the own part of an end slot (open question 8's
reason holds here too). That changes the census only. The
depth of a chain is bounded by the stateless declarations on its acyclic walk and by
`maxComponentDepth` (100 by default, below the level bound), so no program in the corpus comes
near these bounds;
a test-only lowered bound in both runtimes (tasks 5.3 and 5.8) is the only way a script reaches
them. A session script lowers them with a test-only `foldBounds` key of its `options` (`levels`,
`levelCells`, `levelComputations`, each optional), which the Rust runner (`session_scripts.rs`)
and the TypeScript runner (`session-runner.mjs`) pass to a switch that only tests reach: in Rust
an option compiled under `cfg(test)` or a test-only feature that `nx-ir-runtime`'s tests enable,
in TypeScript an internal option of the session that the public `SessionOptions` type does not
list. A script without the key runs with the bounds of every build.

*As built (review RF71):* the sums are computed with the fold on a declaration's first use (part 8,
deviation 4), and a level's computations are counted as its construction tnode's IR hole count
plus two (a held record and a fixed group, always), for level 0 at the placement's tnode and for
every later level at the body node before it (part 8, deviation 5): an upper bound that decides no
alias, held position or fixed node, so `Chained`'s two levels of one hole count six, which its
`fold-comps-5` and `fold-comps-6` scripts pin. Level cells count level 0's captures and every
level's declared props; a later level's captures, which only a level whose fragment a run made has,
are not counted.

**Prop entries.** A prop of a level is a *prop entry*: one record of the level that holds the
value, its readers and, when the prop has a computation, that computation's record. Today the
cell and the plain computation are two records. The forms are those of D3a:

- an *alias* is no entry. There is no placeholder cell: a read of the prop reads the source cell,
  which the level's alias list names, and part 2's deviation 1 (an empty cell kept so that a
  prop's index stays its declaration index) becomes an index into the level's entries that skips
  aliases;
- a *static entry* holds its value and readers, with no computation of its own: its value comes
  from the level's fixed group (below);
- a *prop computation*, a default hole or an items hole's part of the content prop holds its
  computation record with the value. The equality cutoff is kept: a run whose normalized value is
  the same as the one held writes nothing and marks nothing. Each run is one hole run at the
  prop's hole site, as today. Part C3's deferral (`propRunsToSame`) and `exactProp` apply
  unchanged, and a default that reads an earlier prop reads that prop's entry or alias source;
- a *whole evaluation* is one computation of the level that gives every prop, the emit table and
  the `$env` entries, charged as today. Its props are entries with no computation of their own;
- a handler property hole is a computation of the level that writes the level's emit table;
- the *fixed group* (review RF60) is one computation of the level when the construction's tnode
  has fixed nodes (`PropHoles.fixed`: its static entries and the constructions inline among its
  children), as each placement slot has one today (`plain[holes.len()]`, `place.rs`, `run_prop`;
  TypeScript `computations = holes + (fixed ? 1 : 0)`, `place.ts`, with no site). It evaluates
  every fixed node in the level's fragment scope (the one that reads its captures; TypeScript
`scopeRef(id, false)`, `place.ts`), records what it reads, holds one value per fixed
  node, and is charged no hole run, since it is no hole. It is the level's computation after its
  prop holes', in that order of running. A prop whose parts include a fixed part (a static entry,
  or a content prop built from static items, inline constructions and items holes) takes those
  values from the group's. When the group reruns, every prop with a fixed part is recombined from
  its parts (the values its holes hold and the group's new values), before the defaults are
  reached, and written to its entry with the equality cutoff, as `rerun`'s `Props::Holes` branch
  does today (`flush.rs`; `flush.ts`). So `Wrap` in `Forwarded`, whose inline `RowData` reads `n`,
  keeps that read and its rerun after the fold. The group counts as a level computation in the
  bounds, and nothing in its run is charged, as today.

A whole evaluation stays charged as today, one hole run for each IR hole of the tnode
(`place.rs`, `place.ts`), and has no fixed group: its one computation gives every prop.

For every other purpose a prop entry is a cell: a change marks its readers, the alias of a nested
level may name it as its source (review RF22), and the census counts it in `propCells`. A
component instance end has no alias (review RF62): a component that declares state takes none
(`aliases`, `lean.rs`; `lean.ts`), so a direct read such as `Counter`'s `step={step}` stays a prop
computation of the component instance, which reads the level's entry, normalizes, and writes the
component instance's own prop cell, one hole run each time. A component instance end keeps its own
prop cells and plain computations, its fixed group among them, as today: it is a component
instance, not a level.

*As built (review RF71):* prop entries were not built. A level keeps a placement slot's props and
computations (cells beside plain computations, an alias with an empty placeholder cell that takes
a level cell number; part 8, deviation 2), since merging them would change the cell and computation
numbering both runtimes and the bounds share for about 150 bytes a row (part 10). What this
paragraph says of a prop entry holds of the prop's cell and computation.

**Copying a written slot.** Both engines copy a slot whole on its first write in a call (Rust
`Arc::make_mut` in `Live::get_mut`, TypeScript `cloneSlot`). Today a prop computation's record or
a prop write copies the placement slot: its `Component` with its props, plain computations and
`Made`. An instance slot's copy is the instance's own record: in Rust `Instance` is cloned with its
`made`, `plain`, `holes`, `entries`, `held`, `realized` and `keyed` (`live.rs`), and `cloneSlot`
copies `made`, `plain`, `holes`, `entries` and the watchers (`live.ts`). A Rust block's copy clones
its `Block` with its content (a leaf's items, a for block's rows, a provide's entries and
computations), and a component instance's its `Component` with its cells. Folded, with the levels
inside the own part's record, a level's write would copy that record and every level: in Rust a
selection writes the 1,000 `selected` records, so it would copy 1,000 instances with their levels
where it copied 1,000 placements, about twice the bytes, and a level on a for block of 1,000 rows
would copy the rows' list on every prop write. Holding the levels apart from the record alone does
not help that case: with one level per slot, a level's write would still copy the own part.

So both the levels and the own part are held behind handles of their own, and the slot itself
keeps only a shell: the slot's fields (`parent`, `ordinal`, the watchers of the own part) and two
handles. Every slot that can hold levels, which is a block, a template instance and a component
instance, has this shape, folded or not; rows, the root and realized items hold no levels and keep
theirs. In Rust the own part (the instance's `made`, `key`, `stream`, `base`, `plain`, `holes`,
`entries`, `held`, `realized` and `keyed`; the block's `Block`; the component instance's
`Component`) is one `Arc`, and each level is its own `Arc` in a list the shell holds; `get_mut`
copies the shell, which copies the list of level handles and shares every part, and a write then
copies only the part it writes (`Arc::make_mut` on the level, or on the own part). In TypeScript
the barrier today is the slot's: `writable(id)` (`live.ts`) copies a slot whose `generation` is not
the tree's with `cloneSlot`, which copies every cell with its slot; a cell has no generation and is
never copied on its own. Folded (review RF52), the barrier is per part. Each level, and the own
part of an instance or a component instance, carries a `generation` of its own, as a slot does.
`cloneSlot` copies the shell (with the shell's generation, its watchers and the level list,
shallowly) and shares every part. A write to a part goes through that part's barrier,
`writableLevel(id, k)` or `writableOwn(id)`: it makes the shell writable first, then copies the
part when the part's generation is not the tree's and gives the copy the tree's generation. A cell
is copied with the part that holds it: a prop entry's value and readers with its level, a
component instance's prop and state cells and an instance's capture cells with the own part. Every
site that writes a level (its entries, emit table, carried entries, watchers, held record) or an
own part (an instance's `made`, `plain`, `holes`, `entries`, `held` and the rest; a component
instance's cells, `plain` and `held`), where it now calls `writableInstance(id)` or reads a part
after `writable(id)`, goes through the part's barrier. A block's own part is already immutable
content, replaced whole, so its copy stays the spread it is today and its barrier is the shell's.
`snapshot` and `restore` only change which generation may write in place, so they hold part by
part once each part has its own. Since only the types hold the barriers in place, the lint of
`session-api.test.mjs` that makes `writable` the one way in is extended to the part barriers and
counts their copies, and the metered build freezes the parts a snapshot keeps, so a write that
skips a barrier throws there instead of corrupting the tree a failed step or an undo puts back.
*As built (review RF71):* the metered build freezes nothing; the write-barrier lint of
`session-api.test.mjs` refuses a write past a barrier instead (part 9, deviation 3).
So in both runtimes a level's write copies the shell, the list of level handles and that level; a
write to the own part copies the shell, that list and that part, and no level. An unfolded slot's
write copies the shell as well as its part, a few words more than today. A level's records (its
prop entries' computations) are part of the level's copy.

The shell has a cost of its own on every slot that can hold levels, folded or not, the inline app's
included: in Rust two reference counts and the level list's header per slot, with no allocation,
since a `Block`, `Instance` and `Component` are already boxed inside the slot (`Kind`, `live.rs`);
in TypeScript an object for each instance's and component instance's own part, the level list
field and a generation per part. That is small against the 0.29 MB per 1k rows that gate 2 allows
on the heap, but the heap gate is about even odds (*Expected gains*) and the inline app's heap is
reported against React's, so task 5.11 reports the shell's bytes per slot on both apps, before
and after. The test-only copy probes (`Copies.slot_pages` in Rust, `slotCopy` and `pageCopy` in
TypeScript) count slot and page copies, which move with the slot ids and the part copies; they
are not among the counts that must not move, and task 5.7 may pin them again, with the reason.

This is the decision; the other way (levels apart, the own part in the shell) would leave the
selection's copy where it is, and is not taken. Task 5.11 is still the guard: it measures the Rust
selection and an update of every row's prop, on the inline app and on `RowView`, and a flush that
rewrites many leaf blocks, before and after; the fold must not make any of them slower beyond the
run's noise.

**Building.** The order is the engine's today, per placement, in both runtimes
(`instantiate`, `component_fragment`, `new_component` and `start` in `place.rs`; `place.ts` the
same). `instantiate` comes first, for every fragment placed, a component's as well as an
element's: look up the fragment's stream (`stream`, `streamOf`; this can fail), then the
`maxInstanceDepth` check, which counts the instance slots from the fragment's owner upward, the
owner included, and no component slot. Only then does a component's fragment go on: resolve the
construction's target; make the fragment's `Made`; the body check (`nx-ir-component` for an
abstract or bodyless component); the `maxComponentDepth` check; insert the slot, number and adopt
it; run the prop holes the construction wrote, in hole order, then each default as its prop is
reached; set the emit table; then `start`: the `component` event, the state defaults' run (with no
state for a stateless component), the reload seed's and the reload state's lookup, then the body
position. A held body position evaluates its construction (`run_held`), counts its one live item,
and places the fragment: for a component, the same steps again; for an element, the
`instantiation` event and the instance's holes. A body position that is not held makes a block
(`new_block`) and fills it: the block's hole run, then its content.

Folded, each step stays where it is, for each level in turn. For level 0 the slot is reserved where
the placement slot was inserted, after level 0's body and depth checks: it is inserted, numbered and
adopted once, with level 0 and no own part. Level `k + 1` is added to that slot where its placement
slot would have been inserted, after its own body and depth checks. The own part is built into the
same slot where it would have been inserted as a slot of its own, and nothing else changes:

- a template instance: after its stream lookup and `maxInstanceDepth` check, the `instantiation`
  event and the instance's holes, as today;
- a component instance: after its stream lookup, `maxInstanceDepth` check, resolve, `Made`, body
  check and `maxComponentDepth` check; then its prop holes, defaults and emit table, its `start`
  (its `component` event, its state defaults' run, the seed's and the reload state's lookup) and
  its own body position, which is a position of its own: what that body makes is a slot under the
  end slot, never the end slot itself;
- a block: the block that `new_block` would have inserted, with the same fields (module,
  declaration, node, site, `within`, `body` set, `ctx`), then `fill`: its hole run and its content,
  as today. The fallback leaf of a held body, were it met, is the same.

Each level, and a template or component instance's own part, still goes through `instantiate`'s
two steps first, in the order above: level 0's stream lookup and `maxInstanceDepth` check come
before its resolve, and level `k + 1`'s, and the own part's, come at the start of the body position
of level `k`, before that level's or the own part's resolve and checks. The depth checks count by
what each slot holds when the check is made:

- `maxComponentDepth`: every level of every slot on the walk is one step, and so is a component
  instance's own part, so the check of level `k + 1` counts the levels already in the slot, and a
  component instance end's check counts every level of its slot, as each counted the placement
  slots above it;
- `maxInstanceDepth`: a slot counts as one instance when its own part is a template instance. A
  reserved slot has no own part and counts as none; a block or a component instance end counts as
  none at any time. Level 0's check counts from its owner, the slot's parent, as today. Level
  `k + 1`'s, and the own part's, count from the reserved slot, which counts as none: today their
  owner is placement slot `k`, a component slot, which the count skips, so each counts the instances
  above the outer position, and so does the folded count. Every check of one chain counts what
  level 0's counts;
- whatever is placed under the end slot after its own part is made (a template instance's holes'
  content and realized items, a block's branches, rows and items, a component instance's body)
  counts the slot as its own part, as it counted that slot today: one instance for a template
  instance, none for a block, one step for a component instance plus one step per level.

So a chain fails `maxInstanceDepth` at the same step as today: at level 0's check, before its
resolve, its body check and its `maxComponentDepth` check, and no inner check of the chain can fail
where level 0's passed. The events come as they came: level 0's hole runs, its `component`, level
1's hole runs, its `component`, …, then the own part's: the `instantiation` and the instance's
holes; the component instance's hole runs, its `component` and its body; or the block's hole run
and its content. Slot ids move (one slot where there were two or more), and no output carries a
slot id: handler tokens and node ids come from their own counters and runs.

*A pending body* (review RF50). From the moment a level is reserved or added until the next level
is added or the own part is built into the slot, that level's body is *pending*. Today a component
names `PENDING` as its body while its `start` runs (`place.rs`, `lean.rs`), so
`environment_under(Some(id), PENDING)` takes the component's carried entries and `around_under`
takes no base, for the state defaults' run and the held construction's run. Folded, the body test
of the walks ("level `k`'s body is level `k + 1`, or the own part for the innermost level") holds
for a pending body: a computation that starts its walk at the pending position reads the level's
carried entries and gets around 0 there, as with `PENDING`. A reserved slot always has exactly one
pending level, its innermost; a slot with an own part has none.

A build that fails between two levels, or between the innermost level and its own part (a depth
check, a prop run, a resolve error, a body check of a target that is abstract or has no body, or
`maxFuel`), leaves a reserved slot with levels and no own part only for the rest of the failing
step. Nothing drops it. A failing call is rolled back as today. A failure that is caught is
undone by putting a snapshot back, not by a drop: `guarded` (`items.rs`; `items.ts`) restores
the tree it copied before the step, and `fail_item` then drops the body the restored tree holds,
which is whole or none; `realize_seeds` does the same. So no drop, census, flush or reload walk
ever meets a reserved slot, and *Dropping* has no case for one.

**Flushing.** The computations of a slot with levels run in the order of the slots they replace:
level 0's held record, level 0's prop and handler computations and its fixed group (in the order of
its placement slot's `plain`), the next level's held record and computations, and so on, then the own part's computations in today's order: a template instance's
held record, plain computations, and value entries interleaved with blocks in hole order; a
component instance's held record and then its prop computations or whole evaluation, as `rerun`
runs them; a block's own computation and a provide block's overrides, as `rerun_block` runs them.
That is the old pre-order, since `visit` runs a slot's computations before its children.
This is an order of running, not of indices: the levels' computations are named from `LEVEL` and
the own part's from 0 (*References to a level*), and a walk of a slot's marks visits both ranges
(*Enumerating a slot's computations*). When a level's prop write marks a computation of the own part (a hole of
the instance, a prop computation of the component instance, the condition of the if block), that
computation runs in the same visit, after the level, as it ran when the own part was a child slot.
A level never marks the computations of a level above it, since an outer level reads no inner prop.
A block's rerun that changes its content (above) works on its children only, and the visit goes
on to them as today.

*TypeScript's deferral* (part C3; review RF63). A write defers a reader that `runsToSame` finds
exact, and `chargeDeferred` later charges the run at the site `deferredSite` finds. Both assume
that a computation's slot tells what it is, and with levels it does not:

- `runsToSame` refuses a reader in the slot that is running (`live.running === id`), since a
  computation does not defer its own slot's. Folded, the running position is a slot and a level:
  `live.running` names the slot for scheduling, as today, and the deferral test compares the
  reader's position with a running *position* (`runningLevel` beside `running`, `-1` for the own
  part). A reader in another level of the running slot, or in its own part while a level runs, is
  eligible as it was when they were separate slots; a reader in the running position is not.
- `runsToSame` and `deferredSite` switch on the slot's kind. A reader whose index is from `LEVEL`
  is a level's computation and is resolved through the level record first: its prop entry's
  computation (the level's case of `runsToSame`, which costs what `entryRunsToSame` does) and,
  for the charge, the level's construction and the IR hole index of that computation, the site a
  placement slot's `deferredSite` gave (`holes.first + index`). Only an index below `LEVEL` is
  the own part's and switches on its kind as today, so a level's deferred charge never takes a
  block's site or an instance's entry, and never falls through to `internal(...)`.

So deferral defers what it deferred with placement slots, and charges each owed run at the same
site, deferral on or off.

*As built:* part 9 compared slots only (its deviation 4); review RF70 built the running position as
this paragraph gives it (`Live.runningLevel`, set by `rerun` level by level and `-1` for the own
part), with the metered switch `$session.setDeferral` that runs a script with deferral off (part 11).

**Dropping.** Dropping the end slot drops its levels with it. Tokens are retired, nodes freed and
live item counts lowered (one `items_gone(1)` per held position) in the order that dropping the
placement slots and the own part's slot used: each level's computations and tokens, outermost
first, then the own part as its slot was dropped (a template instance's holes and realized items,
a component instance with its state and body, a block's content).

**Journal, undo and reload.** A level is part of its slot. A failed call restores the tree it
started from, so a level is restored with its slot's shell, and `undoFlush` and `keepUndo` (hot
reload, time travel) restore the slots with their levels; per-level copying gives the same
restored tree, since it changes what is copied and not what is kept. A reload builds the new tree by
the ordinary place path and matches each component instance and expanded placement by its reload
path, which has one step per placement, a level or a slot, so nothing needs to migrate:

- a component that gains state across a reload was a level and is now a component slot (an end
  slot of its own or of the levels above it); a component that loses its state was a component
  slot and is now a level. Its reload path is the same, and the report is what it was with a
  placement slot (`changed`, `below`, as "A stateless component that gains state" states);
- a body that changes shape across a reload (one element to an `if`, an `if` to a `for`, a
  stateful component's construction to an element) moves the level from one kind of end slot to
  another. Reload paths hold components only, so the path of every instance below is the same;
- matching treats a level as a path step only. State belongs to a component instance's own part,
  which keeps or resets it by the reload rule; a level holds none, and the seed's lookup for a
  level finds no state, as it found none for a stateless placement slot. A component instance end
  is matched by its own step after its slot's levels, as it was matched below the placement slots;
- every enumeration of component instances by path lists each level as an entry with no state, at
  the place in tree order its placement slot had (review RF53). These are `states` (`identity.rs`;
  `identity.ts`), which walks every slot id and takes the component slots, so it lists stateless
  placement slots today with an empty state (the identity goldens hold `"Cards#0/Card#0", []`
  under `instances` and a key for it under `states`); `reload_states` (`identity.rs`; `reloadStates`,
  `identity.ts`), which pushes one entry per component slot in tree order; and the seed map of
  the rebuild model, built from `states`. Folded, each takes every level of a slot, outermost
  first, then the own part when it is a component instance, at the place its slot stands, so the
  identity goldens and the reload entries are unchanged. An enumeration that took only slots would
  lose every folded entry, which task 5.7 would show as a moved identity golden;
- a reader that keys those entries by slot id must key them by the logical component, a slot and
  a level (review RF61). TypeScript's identity reporter (`session.ts`, `identity`) builds
  `written`, a `Map` from each reload state's `id` to its written reload path, and looks it up for
  `instances` and for `enclosing` (`written.get(above)` after `enclosingInstance`). Folded, the
  entries of one slot's levels and own part share an id, so the later paths would overwrite the
  earlier and every entry of a `Frame` over `Counter` would be written with the `Counter`'s path.
  So `ReloadState` carries its level (`-1` for the own part) beside its `id`, `written` is keyed
  by the pair (a string or a packed number of slot and level), and `enclosingInstance` returns
  the enclosing component as a slot and a level, looked up by the same key. Rust has no such
  reporter; its one lookup of this kind, `Build.placed` after `enclosing_instance` in
  `reload_state` (`reload.rs`), already takes the pair (the table above).

**Counting.** The aim, and the decision: no count moves. Batches, values, diagnostics, handler
tokens, dispatch results, effects and their component names, stale reports, live item counts,
identity paths (`specs/value-stream/identity/`), reload paths and reports, and every fuel and meter
count are the same, with one exception: an outcome decided by native stack exhaustion (below). No
batch, count or identity golden is written again. Event by event, in D6's form:

| Event or count | Expanded placement slot (D6) | Folded placement |
| --- | --- | --- |
| `component` | one per placement, at the component site, after its prop runs | one per level, at the same point and site, whatever the end slot is |
| hole run of a prop computation, default, items part, handler property or whole evaluation | one per run at the hole site (a whole evaluation one per IR hole of its tnode) | unchanged |
| a fixed group's run (static entries and inline constructions) | no event | unchanged: one uncharged computation of the level |
| alias prop | no event | unchanged |
| held construction, at the outer position or a level's body | no event; one live item each | unchanged |
| a block's own run (if, for, sequence, provide, leaf), its overrides and its content | as D6 | unchanged: the block is built into the slot, with its sites |
| a component instance end's events | as D6 | unchanged |
| `instantiation`, `key`, `call`, `iteration`, `derived run`, `handler run` | as D6 | unchanged |
| `maxComponentDepth` | each placement slot one step | each level one step; fails at the same event |
| `maxInstanceDepth` | counts template instances; checked in `instantiate` for every fragment, a component's too | unchanged: a level is no instance, a reserved slot counts as none, and an end slot counts as its own part (*Building*) |
| `maxLiveItems`, `maxLiveNodes` | as D6 | unchanged |

Only these change: the census (`slots` and `placements` fall by the number of folded placements,
and a new `folded` count rises by it; `held`, `blocks`, `instances`, `components`, `propCells` and
`aliases` stay), the metered dump's shape, and the TypeScript package's own
`Rendered.heldFragments`. That last count falls if the inner levels' fragments are no longer made;
no meter report holds it, as with part 7's `exactReads`. So the batch, count, identity and
render-once goldens are unchanged, and the `census` keys of the session scripts that count folded
placements are edited by hand (task 5.6); nothing is written from a runtime. No event was found
that has to move, so this decision adds no D6 row.

Native stack use per placement falls. How much native stack a runtime has is not the program's to
say, and each runtime meets its end differently (review RF64):

- Rust measures it against the host-defined budget `maxStackBytes` and fails naming that limit;
- TypeScript validates `maxStackBytes` and ignores it (`session.ts`). Its stack ends where the
  JavaScript engine's does, with a `RangeError` that `engineLimit` (`evaluate.ts`) reports as
  `nx-ir-resource-limit` naming the limit `engine`, for a whole call or, through `guarded`
  (`items.ts`), for one realized item alone.

So which limit a deep stateless nest meets first (the stack's, `maxComponentDepth` or
`maxInstanceDepth`), the event at which the call stops, and which realized item fails alone, may
move: an outcome decided by native stack exhaustion, `maxStackBytes` in Rust and the engine's stack
`RangeError` in TypeScript, is excepted from "no count moves", as the byte budget already is. The
exception is only the stack's: any other `RangeError` the `engine` limit reports (an array or a
string past the JavaScript engine's length, say) is not excepted, and moves nothing. Under the general rule
this reaches more programs than under the first text (a recursion through an `if` or through a
stateful component now folds too). The scripts that reach the stack limit (`tree` and
`statefulTree` run at 128 MiB so as to fail at `maxComponentDepth`,
`session-audit/main.nx--Linked.nesting`, any other script or probe that names
`maxStackBytes`, and any TypeScript script or test whose expected outcome is the `engine` limit
from a stack `RangeError`) are listed in task 5.7 with what each does after the fold, in each
runtime. If an implementation
finds any other event that has to move, it stops, and the move is added here as a D6 row with its
reason before any golden is written.

**Census.** `folded` counts folded placements, the levels of every end slot, whatever its own part.
`placements` counts placement slots only, which are now a stateless root, descriptors in data,
the declarations on a cycle or whose walk ends at an own part with `LEVEL` computations or more,
and a placement kept at a per-slot bound (none of the last two in the corpus), and `slots()` counts no level. A reserved slot is counted by its own
part once it has one; a census is taken between calls, when none is reserved. `held` counts held
positions (level 0's outer position and each level's held body position among them), not slots.
For the jfb `RowView` app with 1,000 rows, after the fold: root 1, components 1, placements 0,
instances 1,001, blocks 8, rows 1,000, slots 2,011 (3,011 before), held 2,001, folded 1,000, value
entries 3,000, prop cells 1,001 and aliases 1,000. That is two slots per row, as `app.nx` has.

Alternatives considered:

- *Elements only* (the first text of this decision): fold a placement only into the template
  instance of an element body, or of a chain that ends at one, and keep a slot for every other
  body. One fold target keeps the first test surface small. Not taken by the owner: in the corpus
  and in apps whose primitives are external components, or whose stateless components wrap an
  `if`, a `for`, several roots or a stateful component, most stateless placements keep their
  slots; each kept body needed its own exclusion (a provide's override cells, a stateful
  instance's state, the schema for records), and the cost of the slot it kept is the same
  whatever the body is.
- *Elements and external components* (its open question 2): the same, with an external
  component's instance as a second target, since its tnode is a stream tnode. Not taken: it
  covers the corpus's `Card` and `RowLabel` and still keeps a slot for every block body and every
  stateful body, so the rule keeps its list of exclusions.
- *A. A memory-only TypeScript pass*: keep the placement slot, but share or drop what it holds
  (a smaller `Component`, the kept fragment rebuilt from `Made`, cell and computation merged per
  prop). Rejected as a separate step. Each of those edits rewrites the same records the fold
  rewrites (the `Component` object, `Held`, the prop cells and plain computations), so doing it
  first would mean writing that code twice. Its two parts that do not need the fold are absorbed:
  the fragment rebuilt from `Made`, and prop entries.
- *B. Inline the body at compile time.* Already rejected in D2: recursion, descriptors in data and
  components across modules would need a second mechanism, and the templates section would grow
  with every placement. The fold gets the runtime effect of inlining while keeping one template
  per declaration and the placement's identity.

The general rule costs the first text nothing it had decided: an element end is the case that text
described, word for word, and the other ends reuse its mechanism, with the walks' body test, the
building step and the copy shape extended to blocks and component instances. What it adds is a
slot of three kinds that can hold levels, and the scripts of task 5.9 for each kind.

**Expected gains**, grounded in part 7's numbers (Node, development container):

- Heap, jfb. Unchanged by the general rule, since `RowView`'s body is one `tr`. What goes per
  `RowView` row is the component slot and its `Component` object with its lists, the second `Held`
  record, the kept `RowView` fragment, the `tr`'s own `Made` and scope reference (now derived), and
  the separate `selected` cell and plain entry (merged into one prop entry). What stays over the
  inline row is the level, level 0's `Made` with its creator reference, the alias source list, and
  the `selected` prop entry with its value, its reader list and a record of two cells. By the sizes
  part 7 reports that is about 0.3 to 0.45 KB per row: the gap over inline falls from 1.21 MB to
  about 0.3 to 0.5 MB per 1k rows in Node (heap ratio 1.57x to about 1.15 to 1.25x), and from 0.73
  MB to about 0.2 to 0.35 MB in Chromium (+12% to about +3 to 6%). The Chromium figure is the Node
  figure scaled by 0.73 / 1.21. Gate 2 allows 5% of 5.85 MB, 0.29 MB per 1k rows, which lies inside
  that range: the heap gate is about even odds, not likely, and it may miss by the `selected` entry
  alone. Two savings hold only in part: the shared empty held record applies only to a held
  construction that captures nothing (a row whose `tr` makes a handler keeps a record with
  sources), and the `tr`'s `Made` is saved only because it is derived (above). The references to a level add a little back (*References to a level*): a
  `level` field on every TypeScript `ScopeRef` (Rust's fits in padding), and 8 bytes for 4 per
  environment source in Rust's `Comp.sources` (TypeScript's packed source stays a small integer of
  4 bytes while slot ids are below 2^22, which every page measured is, so it adds nothing there); with the shell's own bytes (*Copying a written
  slot*) they are counted in the same report. Task 5.11 reports
  bytes per row by part, as part 7's third finding did, and the shell's bytes per slot. If the heap gate misses, the part left is
  the `selected` entry's record, which could be shared across rows of one shape; that is a further
  change, put to the owner under D8, not part of this one.
- Heap and time, other apps (what the general rule adds). Every stateless placement made from a
  fragment loses its slot, its `Component` object with its lists, the kept fragment of its held
  position, and the second record of each prop computation, whatever its body: in the corpus
  `Card` over `Panel`, `RowLabel` over `Command`, `Gains`, `Badge`, `DateLabel` and `Greeter`
  (external bodies), `Maybe`-style wrappers whose body is an `if`, list components whose body is a
  `for`, fragments of several roots, and wrappers over a stateful component (`Frame` over
  `Counter`). Per placement that is of the order of what a `RowView` row saves less its
  `selected` parts: about 0.5 to 0.8 KB in Node by part 7's sizes, at the low end for a block end,
  which had no inner `Held` or `Made` to save, and unmeasured as a whole. A page made mostly of
  stateless components over external primitives, or of conditional and list wrappers, holds one
  slot fewer per stateless placement, and its create saves one slot insert, a `Component` object,
  one adoption and one props lookup for each. Task 5.11 measures two such pages.
- Time, jfb. The fold removes one slot insert, a `Component` object, one adoption and one props
  lookup per row. It does not remove the `selected` prop's computation, which is a counted hole
  run. Expected: create 1k warm, `RowView` against inline, from 1.38x to about 1.2 to 1.25x in
  Node. This is an estimate: part 7 did not measure apart what remains per row (alias resolution,
  the depth walk, the seed lookup, the outer fragment). In Chromium, create, replace and update
  were already within 5% after part 7.
- Select (1.09 to 1.10x in Chromium after part 7). The `selected={row.id == selected}` prop is
  already not run 1,000 times in TypeScript: part C3's deferral has a component case
  (`propRunsToSame`), which defers a prop hole whose node is an exact read giving the value held,
  and `static-reads` takes a strict `==` of two exact reads as exact. So a selection checks each
  of the 1,000 props at the write and charges the owed run. What differs from the inline row is
  that check (`propRunsToSame` looks the props up with `propsOf` for each reader, where
  `entryRunsToSame` reads the instance), the 1,000 owed charges, and noise (React's own medians
  moved by up to 15% in those runs, and the select script time is 15 ms). The fold gives select
  only what it can: after it the reader is a level's computation, and the level's case of
  `runsToSame` is written to cost what a value entry's does (task 5.8). Before the Mac run, a
  selection is profiled on both apps in the container (task 5.11) to say where `RowView`'s extra
  time is. If select still misses 5% after the fold, what gate 2 asks of the select row is the
  owner's call under D8, put before the single re-gate.

**Gates.** D8 is unchanged. Task 4.3, the gate run on the owner's Mac, is taken once after
section 5 of the tasks, with a baseline of `main` in the same session. It measures part 7 and the
fold together, so there is no separate re-gate for part 7. The engine steps are recorded on the
Mac in the same session, as `results/2026-12-12-mac-steps.md` was.

## Risks / Trade-offs

- [`selected`-style props keep their computation, so they save less than aliases] → measured by the
  `RowView` gate; the state cells, body block, leaf and alias props are still gone.
- [A wrong compiler mark] → the alias mark is checked at link time, the scalar mark at run time,
  each with its own diagnostic; the corpus gains refused images for each.
- [The compiler has no expression types where the extractor runs] → the extractor gets the types
  it needs from the type checker (task 1.1); where a type is unknown, no mark is set.
- [Reload paths must count expanded placements] → the spec keeps a step per placement; reload
  scripts in the corpus cover a stateful component under a stateless one, and a component that gains
  state across a reload.
- [Devtools and Visual lose the stateless component as a live node] → value entries and placements keep their sites, and
  `sourceTree` and value origins already name the placement; nothing reads component instances for
  stateless components today.
- [Golden churn] → one rewrite, from Rust, with a script that lists which scripts' counts moved and
  why (D6), reviewed by the owner.
- [The fold reorders a flush or a drop] (D10) → it must change no batch, count, identity or
  render-once golden. Every session script, render-once record, identity golden and stress replay
  is compared before and after the fold, first without counts (`NX_COMPARE_WITHOUT_COUNTS=1`) and
  then whole, with nothing written from a runtime; only `census` keys are edited by hand. A golden
  that moves stops the work until D10 states the move. Outcomes decided by native stack exhaustion
  (`maxStackBytes` in Rust, the JavaScript engine's stack `RangeError` in TypeScript) are the one
  stated exception.
- [Scopes and cells gain a level] (D10) → each runtime keeps the level inside its existing
  `ScopeRef` and `CellRef` forms. The differential driver of the review and
  `session-shortcuts.test.mjs` check the TypeScript engine against the run, held fragments and
  exact props of folded levels included.
- [A level is missed as an environment source] (D10) → a level is its own source with its own
  watchers, so an outer level's new around marks only its own prop and handler computations. The
  scripts of task 5.9 put a folded placement under a changing provide, with a handler and a
  component made in its body, and put levels on an if block, a provide block and a component
  instance, whose computations start their walks at the innermost level.
- [A level's write copies the whole end slot] (D10) → each level and the own part (a template
  instance's parts, a block, a component instance) sit behind handles of their own, so a level's
  write copies the slot's shell and that level only, and task 5.11 checks the Rust selection, a prop
  update of every row and a flush of many leaf blocks, inline and `RowView`. An unfolded slot's
  write copies the shell as well, a few words more than today.
- [Three kinds of end slot widen the test surface] (D10, the general rule) → each kind has its own
  scripts in task 5.9 (an `if`, a `for`, several roots, an `envProvide`, an empty body, an
  external component, a record, a stateful component, a chain that ends at a block), each run
  with the fold switched off as well, and the stress roots hold a level on a block and on a
  component instance (task 5.10).
- [A level outlives a change of its end slot's content] (D10) → the own part is one node of one
  declaration, so a block's rerun keeps its slot and a held body's rerun carries, never replaces;
  scripts switch an `if` body's branch, change a `for` body's rows and drop a row whose body is a
  folded chain.

## Migration Plan

No host API, ABI or stream change. Images built before the change carry no mark and run with blocks
and prop computations, with the same batches; expanded placements and held constructions apply to
them too, since they are read from the declaration and the node, so their fuel counts follow the new
rule. Images built after the change carry `template-marks-v1` when they have a mark, and runtimes
released before it refuse them by that name: hosts upgrade the runtime with the compiler, as for
every earlier required feature.

## Open Questions

Decided after the review (were open questions 1 to 3): `component` is charged per placement (D6);
the alias claim is checked at link time (D3a); record-valued holes are not scalar in this change
(an inline record is already one computation with no block of its own; widening the mark would
change its definition and the goldens again).

1. Should the `RowView` app stay a permanent column of the jfb harness and of the CI DOM performance
   check, or only for this change's gate? Recommended: permanent, since most real apps write rows as
   components. Until the owner answers, `nx-sink-rowview` stays opt-in (`testOnly`: it runs only
   when `--apps` names it, so CI's default run leaves it out), and the engine-steps bench runs the
   `RowView` app by default beside the inline one.
2. (D10) Decided by the owner (2026-12-13): a stateless placement folds whatever its body makes,
   an external component's instance included (the general rule). Was: should it also fold into the
   instance of an external component's construction?
3. (D10) Withdrawn as first written: it asked for a deferral of a prop that compares two exact
   reads, which part C3's `propRunsToSame` already gives (D10, *Expected gains*). What is left for
   the owner: if the select row of gate 2 stays near 1.09x after the fold, with the deferral in
   place and the level's `runsToSame` case as cheap as a value entry's, is select gated at 5% or
   accepted with an account of where the time goes? Recommended: decide before the single Mac
   re-gate, from the container profile of task 5.11.
4. (D10) Decided by the owner (2026-12-13): a stateless placement whose body is a stateful
   component's construction is a level on that component instance's slot. Reload matching treats
   the level as a path step only, and the state stays the component instance's. Was recommended
   no, for the reasons D10 now answers: levels on a component instance are sources of their own,
   between its own part and its parent, as on any end slot.
5. (D10) Decided by the owner (2026-12-13), as recommended: a stateless root entrypoint and a
   descriptor in data keep their slots (no fragment, no `Made`); the placement their body makes
   folds by its own declaration and its own bound test, as the outer placement of a chain of its
   own.
6. (D10) An empty body: decided in D10, for the owner to confirm. The level stands on the block the
   empty body makes (an empty sequence or a leaf with no items), which writes nothing and counts no
   item, as the placement slot's body block did. Recommended: keep it so. A slot kept for an empty
   body would be one more exception for a body that has a block today anyway.
7. (D10) The fallback at a level's body: decided in D10, for the owner to confirm. It cannot be met
   (no block position is built inside a forcing); were it met, the leaf it makes is a leaf block
   that the level stands on, where the first text failed with an internal error. Recommended: keep
   it so, since under the general rule a leaf is an end slot like any other, and an internal error
   would be a rule for a case no program reaches.
8. (D10) Should a declaration whose walk reaches a cycle without being on it (`A` whose body is
   `<B />`, with `component <B /> = <B />`) fold onto `B`'s kept slot? Recommended: no, as written.
   Every such program recurses without end and fails at `maxComponentDepth` or the stack whatever
   is folded, and one rule ("a walk that meets a declaration already on it keeps its slot") is
   simpler to state and to keep alike in two runtimes than a rule that folds the declarations in
   front of a cycle.
9. (D10) Should every block have the shell shape (its `Block` behind a handle of its own), or only
   a block that holds levels? Recommended: every block, as written, so that there is one slot shape
   to read and a level's write never copies a block's content (a level on a for block of 1,000
   rows would otherwise copy the rows' list on each prop write). Per runtime (review RF52): in Rust
   a `Block` is already boxed inside the slot, so the shell costs two reference counts and the
   level list's header per block, with no allocation, and it gives one slot shape; in TypeScript
   the question does not arise for blocks, whose content is replaced whole and copied as a spread
   of its fields, so a level on a for block never copies the rows there. TypeScript's cost is on
   instances and component instances (an own part object and a generation each), and it is heap,
   not time. Task 5.11 measures a flush of many leaf blocks before and after in both runtimes and
   reports the shell's bytes per slot on the inline app and on `RowView`; if either regresses
   beyond noise the owner chooses between the shell on slots with levels only and that cost.
10. (D10) `placements` now counts only a stateless root, descriptors in data, declarations on a
   cycle or with an end past `LEVEL`, and a placement kept at a per-slot bound. Should the census key be renamed (`keptPlacements`) or dropped? Recommended: keep the key
   and its meaning (placement slots), so the census keys of every script stay comparable and a
   kept slot is still visible.
11. (D10; review RF68) Resolved: fix it here (owner, 2026-12-13). The defect of *A leaf's
   `LIST_SET` of a listed body* (a leaf in a list sink replacing one item with a
   `Placed::Component` whose body block is listed and holds one item wrote a `LIST_SET` whose value
   is a list, refused by `decodeBatch`, `HostMirror.apply` and `wire.rs`) is fixed in this change,
   as a part of its own before section 5 (tasks, section 4b): the leaf's `Set` path is taken only
   when `refs_into` of the incoming item gives exactly one entry, and writes that entry; otherwise
   the leaf writes the splice from `refs_into`. Rust wrote the goldens of the `leaf-listed-body`
   program, and TypeScript matches them byte for byte.

## As built

### Part 1: marks, feature, readers and link check

- The emitter records the checker's static type of each node an expression writes
  (`ModuleEmitter::node_types` in `crates/nx-codegen/src/ir.rs`) and hands it to the extractor,
  which sets the marks after it has every spread's field list for a tnode. The alias decision reads
  the node table (a `slot` node, the frame's leading slots, the `for` nodes that bind loop slots)
  and the compiler's resolved declared types, which are what the image's type table is written
  from, so the compiler and both link checks decide over the same facts.
- A constant union case is recognised for *scalar* from the static type's declaring origin: a
  `UnionCase` of a constant case, or a `Union` or named union whose cases are all constant.
- Both readers refuse a mark where the validation list allows none, and both runtimes confirm every
  alias mark at link, local components' included, so a module with an alias is checked at link
  even when it links nothing. The TypeScript reader keeps the templates with an alias in
  `TemplatesSection.aliased` beside `linked`; linking walks both lists in template order, alias
  marks first, so the two runtimes refuse with the same message.
- The `two-module` corpus program gained a `Badge` component in `shared/model.nx` placed from
  `app/main.nx` with `who={u}`, so both runtimes' corpus suites confirm an alias across two images.
  Its values and operation counts are unchanged, as are every other program's, and no session
  golden moved.

Deviations from the specs:

1. The explain scenario "A template prints as a tree" still expects `class={hole 0: value @n}` on
   the `RowView` `tr`. With the marks that hole is scalar (its `if` yields a `string`), so explain
   prints `class={hole 0: value scalar @n}`, as the same requirement's first sentence says it must.
   The scenario should read `value scalar` when the delta is synced.
2. The alias scenarios name `size:float`; NX has no `float` type, so the tests use `float64`.
3. The reader refuses a scalar mark on a value hole of a declared field that admits many values
   with its own message, before the "not an element" refusal, so the refused image *scalar on a
   many-valued value hole* differs from *scalar on a hole of a component or record tnode*. NX
   source cannot set a field both plainly and through a spread, so the two *field a spread sets*
   images are made by renaming a bag's property in the node table, which the reader otherwise
   accepts.
4. The validation list says the alias node "reads a parameter, loop item, loop index, prop or state
   field and nothing else". The reader can see only that the node is a `slot` node; which source
   the slot is, and its declared type, is confirmed at link with the types, and a slot that is no
   such source fails linking with `nx-ir-templates-link`.
5. The link check of an alias walks the frame's defaults and body once per declaration to find
   the `for` that binds a loop slot. That walk is linear in the declaration's nodes for every
   image the compiler writes; an image that shares nodes between many declarations could make it
   quadratic at link time (opening the image stays linear).

For part 2: the marks have no runtime effect yet in either engine. An alias bypasses
normalization only; the engine must still apply a prop's declared default where its rules apply
one to a present but empty argument (check `normalize` before treating an alias as a plain read of
the source cell). `nx-ir-templates-scalar` is not raised anywhere yet.

### Part 2: the Rust engine

- `crates/nx-ir-runtime/src/session/lean.rs` holds what is new: held constructions
  (`holds_directly`, `build_position`, `run_held`, `rerun_held`, `adopt`), alias resolution
  (`aliases`, `origin_of`), value entries (`build_entry`, `run_entry`, `rerun_entry`,
  `entry_changed`, `entry_value`) and the census (`Live::census`). `live.rs` adds `ValueEntry` and
  `Held` to template instances and components, and `aliases` to components; `place.rs`, `flush.rs`
  and `identity.rs` route through them.
- An expanded placement is the existing `Kind::Component` slot of a component that declares no
  state: it has no state cells, so the census counts it as a placement, and dispatch, reload,
  effects and the component depth treat it as they treat a component instance, unchanged. A
  component that gains or loses state across a reload is matched as before; the census moves it
  between `components` and `placements` (`lean-live-tree/main.nx--Changing.reload`).
- A held construction is the computation at index `plain.len() + entries.len()` of the instance
  (`plain.len()` of a component) whose leaf it replaces; it reads the environment around the
  position and is run again when an override it read changes, as the leaf was. While it runs, the
  owning slot names a placeholder child (`PENDING`), which `adopt` replaces with the instance or
  component the construction makes. Identity paths keep the `Item` and `Node` steps a leaf gave,
  synthesized from the held slot, so the recorded identity and reload paths are unchanged.
- A value entry is held in its instance at the computation index `plain.len() + entry`, with the
  hole's slot in `holes` set to a sentinel; a flush visits entries in the template's hole order,
  interleaved with blocks. It writes a `SET` for a value hole and the list ops the leaf or if block
  wrote for an items hole: when the branch taken changed, it writes when the old or new item count
  is not zero, and otherwise when the item changed or its listed form flipped.
- Batches and live item counts are unchanged: before the goldens were written again, every session
  script and render-once record was compared without fuel and meter
  (`NX_COMPARE_WITHOUT_COUNTS=1`), and all matched except the scripts tuned to a fuel value.
  `golden-moves.md` lists each moved golden (182, by reason: held construction -478 hole runs,
  value entry -70, alias prop -43) and is written by `tests/golden_moves.rs`, which fails on a move
  that D6 does not explain.
- `rows/main.nx--Page.deferred-fuel` ran under `maxFuel` 130 in the window 70 to 149 in which its
  two flushes fail; the window is now 60 to 112, and the script runs under 93, the same 19 below
  the top. `session-audit` `Owed`'s edges did not move (Rust fails the flush with `maxFuel` up to
  116 and with the repeated key from 117), so `Owed.fuel-96`, `fuel-97`, `fuel-116` and `fuel-117`
  keep their names.
- The census (`Session::census`, `nx_ir_runtime::Census`) counts slots by kind (`root`,
  `realized`, `components`, `placements`, `instances`, `blocks`, `rows`, with `slots()` their sum)
  and `held`, `value_entries`, `prop_cells` and `aliases`. Scripts name the counts in camel case
  (`specs/value-stream/README.md`); the Rust runner checks a script's or a step's `census`.
- The jfb apps with 1,000 rows passed as `rows` to `Main`: `app.nx` holds 2,011 slots (1 root,
  1 component, 1,001 instances, 8 blocks, 1,000 rows) and 3,000 value entries, three per row; its
  build is 6,010 events (7,011 before). `app-rowview.nx` holds 3,011 slots (1,000 placements more),
  3,000 value entries, 1,000 aliases and 1,001 prop cells (each row's `selected`, and `rows`); its
  build is 8,010 events (11,011 before).
- Three hand-written count assertions of `nx-api` moved with D6:
  `fuel_counts_derived_runs_bodies_and_overrides` (`plain` 2 to 1, `derived` 4 to 3: the root's
  body is held), `selecting_a_row_is_counted_in_template_terms` (the `class` branch texts are part
  of the value entry, so no node-site runs) and `a_components_props_run_hole_by_hole` (a `b` change
  is 6 events, not 7: the row's label is held).

Deviations from the specs:

1. An alias prop keeps an empty cell in the component's prop list, so a prop's index stays its
   declaration index; `aliases` names the source cell. An alias whose source has no cell (a value
   computed in place, not a slot of a scope) falls back to a prop computation.
2. A tnode evaluated whole (one with a spread or another condition D3a lists) ignores its alias
   marks: every prop is part of the one computation, as D6's row says ("on a tnode not evaluated
   whole"). `lean-live-tree/main.nx--Spread` records `aliases` 0 there.
3. The part 1 note on normalization needs no special case: a session's prop computation only
   normalizes a present argument and never applied a declared default to a present but empty one,
   so an alias read of the source cell gives what the computation gave.
4. A held position falls back to a leaf when its construction does not give its own fragment (a
   construction evaluated whole inside a forcing), as it was before.
5. An `envProvide` inside a value entry is ordinary evaluation, with no provide scope of its own
   to track; the reader's rules keep provides out of items entries, and a value entry's provide is
   evaluated again with the entry.
6. The stateless and stateful self-recursion scripts (`tree`, `statefulTree`) raise
   `maxStackBytes` to 128 MiB: under the runner's defaults both fail at `maxStackBytes` first,
   alike; with the stack raised both fail at `maxComponentDepth`, as the scenario states.
7. The rows page of the corpus has no remove command, so the `RowView` rows script is a new
   program, `lean-live-tree`, with its own page (select, update, swap, remove, clear).
8. The false scalar mark is not a session script, since session scripts run compiled corpus
   programs: it is a hand-made image under `specs/ir-templates/run/` with `run.json`, written and
   checked by `a_false_scalar_mark_fails_the_build` in `crates/nx-codegen/src/ir_templates_tests.rs`.
   `render_once` and a session's start fail alike with `nx-ir-templates-scalar` ("Template 1 marks
   hole 0 scalar, but its value is not one scalar.").
9. `Spelled.fuel-10` stops a flush inside a value entry's calls: the flush is the class entry's hole
   run, 13 calls and the id entry, and fails at every `maxFuel` from 8 to 14. It pins the outcome,
   not the event; the probes of `rows`, `session-updates` and `realized-items` pin event counts.
10. The damage sweep leaves `lean-live-tree` and `.v2` out: their images are above its 20 KiB
    limit.

For part 3, the TypeScript engine (`runtime/typescript/src/session/`) must match the goldens:

- `live.ts`: value entries and a held construction on template instances, a held construction and
  alias sources on components, the computation indices above, and the census with the same counts.
- `place.ts`: build a block position through the held path when its node is a construction
  (element, component, record or union case) of the lazy class, with the placeholder child and
  adoption; scalar holes as value entries in hole order; alias props read from the source cell
  (`originOf`: captures, then the creator's scope chain) on stateless placements of tnodes not
  evaluated whole; no leaf charge for a held position, one hole run per entry, none for an alias.
- `flush.ts`: visit entries interleaved with blocks in the template's hole order, write `SET` or the
  list ops by the rules above, run a held construction again before an instance's holes, drop held
  slots and entries with their tokens and items, and count entry strings and held slots as live
  items as the leaf and block did.
- `identity.ts`: synthesize the `Item` and `Node` steps of a held slot.
- Fail an entry whose value is not one scalar with `nx-ir-templates-scalar` and the same message,
  after its hole run; run `specs/ir-templates/run/run.json` in `templates.test.mjs`.
- Test runners: skip (and then check) a step's `census` key, which the Rust runner writes before
  the step's own key since it sorts a step's keys; `session-api.test.mjs` takes a step's first key
  that is not `epoch` as its kind and fails on `lean-live-tree/main.nx--Cards.json` step 4, and
  `render-once.test.mjs` compares the start failure of `tree` and `statefulTree` as a string
  against the recorded object.

### Part 3: the TypeScript engine

- `runtime/typescript/src/session/lean.ts` mirrors `lean.rs`: held constructions (`holdsDirectly`,
  `buildPosition`, `adopt`, `runHeld`, `rerunHeld`), alias resolution (`aliasesOf`, `originOf`),
  value entries (`buildEntry`, `runEntry`, `rerunEntry`, `entryChanged`, `entryValue`) and the
  census (`censusOf`). `live.ts` adds `ValueEntry`, `Held`, the `ENTRY` and `PENDING` sentinels,
  `entries` and `held` on instances and `aliases` and `held` on components, with the computation
  indices of part 2; `place.ts`, `flush.ts` and `identity.ts` route through them. `dispatch.ts` and
  `meter.ts` needed no change: an expanded placement is a component slot, as in Rust, and every
  count comes from the place and flush paths.
- Part C3's deferral (`runsToSame` in `flush.ts`) now also covers a value entry whose node is an
  exact read giving its one item, a value entry whose node is an `if` with an exact condition and
  literal branches that takes the branch it took, and a prop hole (not a default) of a component
  not evaluated whole whose node is an exact read giving the value the prop holds. The owed run is
  charged at the entry's or the prop's hole site; the retry rule (`markDeferred`, `clearSlot`
  undeferring every computation of a slot, entries and held included) is unchanged. On the session
  scripts the new checks defer 96 entry runs and 712 prop runs, with every count equal to Rust's.
- `runEntry` reads an exact entry, and an `if` entry with an exact condition whose taken branch is
  a literal, from the cells of the scope with no evaluation, as a leaf's exact read is; any other
  entry is evaluated through the `entry` body. Counts are those of the run either way.
- Test runners: `session-runner.mjs` checks a script's `census` after start and a step's after the
  step; `session-scripts`, `session-api` and `packages/web`'s session test skip the key when they
  take a step's kind. `render-once.test.mjs` compares the start failure of `tree` and
  `statefulTree` as the `code:limit` string. `templates.test.mjs` runs `specs/ir-templates/run/
  run.json` through `render` and `startSession`, guarded and metered. The runner stops a script at
  its first `reload` (21 scripts), as task 3.3 says.

Deviations and notes:

1. The census is `censusOf(live)` in `lean.ts`, reached only through the metered internals
   (`$session.census`), so it is not in the guarded bundle; Rust has `Live::census`.
2. `engine.ts` names the hole marks as local constants (`SCALAR` 1, `ALIAS` 2) rather than
   importing them from `../templates.js`: the session bundles take the runtime's modules from the
   root `$internals`, which does not carry the templates reader's constants.
3. Bundle size (esbuild minified, gzip level 9) of `dist/src/session/index.js`, the guarded build:
   162,917 / 52,624 bytes before, 176,060 / 56,652 after (+13,143 / +4,028). The metered build:
   179,654 / 58,301 to 194,136 / 62,653 (+14,482 / +4,352).
4. Engine steps in Node with a sink that does nothing (`spike/steps.mjs`, now
   `runtime/typescript/bench/steps.mjs`; before = the runtime at
   part 2, after = part 3), min ms of 40 rounds warm and of 15 with `--no-opt --no-maglev`:

   | Step | Inline warm | RowView warm | Inline cold-tier | RowView cold-tier |
   | --- | --- | --- | --- | --- |
   | create 1k | 8.6 to 6.8 | 15.1 to 14.4 | 46.6 to 39.7 | 87.0 to 62.3 |
   | replace 1k | 12.5 to 8.5 | 19.0 to 17.0 | 61.7 to 50.5 | 104.9 to 83.2 |
   | append 1k | 9.1 to 8.0 | 18.1 to 15.4 | 50.5 to 44.0 | 88.9 to 70.4 |
   | update | 2.15 to 2.06 | 3.11 to 2.85 | 7.9 to 8.2 | 11.1 to 9.1 |
   | create 10k | 116 to 95 | 202 to 171 | 550 to 456 | 1,013 to 755 |
   | retained heap, 1k rows | 3.64 to 2.45 MB | 5.82 to 4.39 MB | | |

   `spike/census.mjs` after two creates (2,000 rows): inline 14,012 slots to 4,011 (2 per row: the
   row and its `tr` instance), RowView 18,012 to 6,011 (3 per row); one create's `holeRun` 4,001 to
   3,001 inline and 7,001 to 4,001 RowView, and its `node` events (178 inline, 140 RowView) go.
5. The jfb harness in headless Chromium 158 (`bench-jfb.mjs --apps react,nx-sink,nx-sink-rowview`,
   10 iterations, one run, not checked in): median ms from click to paint, script ms in brackets,
   and the ratio to React, against `results/2026-12-11-cloud-rowview-spike.json`. This container
   ran React itself 1.2x to 1.8x slower than the spike's run, so the timings are noisy and only
   the JS heap and the script times say much. The heap after 1k rows fell from 6.57 to 5.97 MB
   inline and from 7.85 to 7.14 MB with `RowView` (React 4.68 both times).

   | Row | React 19 | DomSink, inline | DomSink, RowView |
   | --- | --- | --- | --- |
   | create 1k | 77.6 (17.4) | 116.0 (33.5) 1.49x, spike 1.11x | 108.4 (44.5) 1.40x, spike 1.25x |
   | replace 1k | 122.6 (39.1) | 134.9 (47.0) 1.10x, spike 1.12x | 147.1 (59.1) 1.20x, spike 1.29x |
   | append 1k | 96.6 (19.7) | 137.2 (37.5) 1.42x, spike 1.14x | 144.3 (50.1) 1.49x, spike 1.34x |
   | create 10k | 1,013.5 (259.6) | 919.4 (239.4) 0.91x, spike 0.86x | 961.1 (306.3) 0.95x, spike 0.99x |

   An earlier run with one app per run gave inline 1.39x, 1.07x, 1.11x and RowView 1.15x, 1.27x,
   1.66x for create, replace and append, so the ratios move by 0.3 between runs here. The gate
   of D8 (task 4.3) is the owner's Mac.

### Part 4: bench and docs

- The spike's Node scripts are folded into the runtime's bench as `runtime/typescript/bench/steps.mjs`
  (`spike/steps.mjs` and `spike/census.mjs` in one), and `spike/app-noclass.nx` is
  `runtime/typescript/bench/steps-noclass.nx`; the spike folder is gone. The bench compiles
  `app.nx` and `app-rowview.nx` with `cargo run -p nx-cli` in `--repository`, runs each in a warm
  child process and a cold one (`--no-opt --no-maglev`), and reports least and median ms of each
  step, the heap a session holds with 1k rows, the census (or, on a runtime without one, the dump's
  slots by kind) and the meter totals of a create. `--repository` measures another checkout's
  compiler and runtime with the same steps, which is how *before* below was run.
- `app-rowview.nx` and the `nx-sink-rowview` column stay; the column stays opt-in (open question 1).
  `results/2026-12-11-cloud-rowview-spike.json` stays as the spike's record.
- Engine steps before (commit 0a5a218, `main` with the spike, in a worktree with its own compiler
  and its built runtime) and after (this change), on the development container (x86-64 Linux, 4
  cores, Node 22.23), three runs of each side taken in turn: the least ms of 40 warm rounds and of
  15 cold-tier rounds, the least over the three runs, and the heap of each run. Cloud numbers, only
  indicative: the container is shared, a side's medians moved by up to a third between runs, and
  the gate is D8's run on the owner's Mac (task 4.3).

  | Step | Inline warm | RowView warm | Inline cold-tier | RowView cold-tier |
  | --- | --- | --- | --- | --- |
  | create 1k | 7.61 to 6.07 | 15.89 to 13.18 | 40.2 to 35.6 | 77.6 to 61.7 |
  | replace 1k | 11.83 to 8.44 | 18.59 to 15.56 | 56.7 to 42.4 | 104.7 to 76.8 |
  | update every 10th | 2.28 to 1.72 | 2.68 to 2.09 | 8.3 to 7.2 | 10.1 to 7.6 |
  | append 1k | 9.20 to 7.38 | 18.03 to 14.72 | 46.3 to 38.8 | 86.8 to 64.7 |
  | clear | 4.40 to 3.18 | 7.24 to 4.57 | 22.1 to 15.1 | 29.3 to 20.5 |
  | create 10k | 111 to 89 | 208 to 169 | 526 to 406 | 959 to 737 |
  | retained heap, 1k rows | 3.44-3.62 to 2.25-2.39 MB | 5.55-5.59 to 4.00-4.31 MB | | |

  The live tree with 1,000 rows: inline 7,012 slots (1 root, 1 component, 1,001 instances, 5,009
  blocks, 1,000 rows) to 2,011 (8 blocks), with 1,001 held constructions and 3,000 value entries;
  `RowView` 9,012 (1,001 components, 6,009 blocks) to 3,011 (1,000 placements, 8 blocks), with
  2,001 held, 3,000 value entries, 1,001 prop cells and 1,000 aliases. One create's meter:
  `holeRun` 4,001 to 3,001 inline and 7,001 to 4,001 `RowView`; `component` stays 1,000, one per
  placement (D6), and the other counts do not move. `steps-noclass.nx` now holds the same 2,011
  slots as `app.nx` with 2,000 value entries: the class hole that cost two block slots a row before
  is one value entry.
- The session reference page (`sites/website/src/content/docs/reference/concepts/sessions.md`) says
  that a stateless component keeps no instance and what that means for devtools and reload, and D10
  of the archived `add-typescript-session` design points here and at the marking problem in
  *Non-Goals*.
- The delta scenarios follow parts 1's deviations 1 and 2: the explain tree prints
  `value scalar` for the `RowView` `class` hole, and the alias scenarios name `float64`.

### Part 5: implementation review fixes (RF22 to RF29)

- RF22: the Rust engine built a body's frame from a prop's own cell whenever the alias's source was
  itself a prop cell (`CellRef::Prop` of the placement above), so a stateless component that
  forwarded a computed prop to a nested stateless one read an empty value (a scalar wrote nothing,
  a record failed the flush). `frame_under` now picks the source cell whenever the prop has an
  alias, as the TypeScript engine did. `lean-live-tree/main.nx--Forwarded` forwards a computed
  `tone` and a computed `row` record through `Forward` and `Wrap` to `Tag` and `RowLabel`, whose
  handler reads the forwarded record, and checks the census (4 aliases, 4 placements, 3 prop
  cells); both runtimes write `class` `"cool"`, then `"warm"`.
- RF23: a realized list read its items from blocks only, so a construction held directly at a block
  position (a row body, a branch, a provide body, the hole itself) was no item. Both runtimes'
  readers (`block_values` and `block_value` in `items.rs`, `blockValues` and `blockValue` in
  `items.ts`) now read a held slot as the one item its leaf held, its `Held.value`.
  `realized-items/main.nx--Holding` realizes items of a `for` of constructions and of an `if`
  whose branches are a construction and a stateless component, then changes both lists (an item
  appended and realized, the branch flipped twice, which rebuilds the realized item) and releases
  two items.
- RF24: the format stays as it is; an image may bind a slot from more than one node. The alias link
  check now counts the binders of each slot of the frame (each `for` and `forRange` item and index
  and each handler's action slot, every node the frame reaches walked once) and refuses with
  `nx-ir-templates-link` an alias whose slot has more than one binder, or has a binder and is a
  leading slot: the engine resolves a slot nearest first, so the claim linking confirms holds only
  for a slot with one binder. The compiler gives every binder a slot of its own, so no compiled
  image is refused. The refused pair is `specs/ir-templates/refused/link/
  alias-of-a-slot-bound-twice` (the review's `page(x:int, ss:string+)` with the loop's item slot
  renumbered to `x`'s), written by `an_alias_of_a_slot_bound_twice_fails_linking`; the
  `ir-templates` delta (with a scenario) and `docs/nx-ir-format.md` state the rule.
- RF25: besides the two scripts above, `Forwarded`'s last `p` has a `class` hole of a constant
  union case (`shade:Shade`, `type Shade = cool | warm`), marked scalar, whose value changes from
  `cool` to `warm`. The new components are appended to `lean-live-tree` and to `.v2` alike, so
  the reload scripts and every earlier golden are unchanged. The reload scripts
  (`Cards.reload`, `Changing.reload`) stay checked in Rust only: the TypeScript runner stops at a
  script's first `reload` until `add-typescript-hot-reload`, on its own unmerged PR, lands (task
  3.3). `Spelled.fuel-10` still pins an outcome, as part 2's deviation 9 says.
- RF26: the check of a computation marked to be checked (`take_mark` in `flush.rs`,
  `recordHolds` in `engine.ts`) now takes a held slot's own computation in the environment and
  around of its position, below its parent, as it runs (`run_held`, `runHeld`) and as
  `Live::sources_of` walks it; no golden moved.
- RF27: a stateless root component keeps prop cells, not aliases of the root's argument cells, and
  the delta now says so. A component root has no argument cells: the host's normalized arguments
  are written to the component's prop cells (`place.rs` at the start, `flush.rs` on new arguments),
  which are the only cells that hold them, so an alias would have no other cell to read and would
  only move the cells. Output is the same either way; the census keeps counting them as prop
  cells (`rows` of `Main`).
- RF28: `golden_moves.rs` attributes a fall at a `node` site whose node is no construction to a
  value entry only when the node is the node of a hole marked scalar or below one; any other is
  unexplained. `golden-moves.md` is the same when written again (all 70 such moves qualify).
- RF29: the session reference page says that a stateless component keeps no state and no instance
  to inspect, that a prop passed straight through is read from its source, and that any other prop
  is still computed once per change.
- The producer goldens of `lean-live-tree` and `.v2` (`specs/value-stream/producer/`, empty, since
  the program lists no entrypoints) were missing, so `nx-value-stream`'s golden test failed; they
  are written now.

### Part 6: hot reload in TypeScript

- `main` with `add-typescript-hot-reload` (#108, `9f4dfd1`) is merged in with a merge commit. Git
  merged `reload.ts`, `engine.ts`, the test runners and the goldens on its own; the conflicts were
  the imports of `session.ts` (the census and the meter sites both kept), the module list of the
  runtime's README (`reload.ts` and `lean.ts` both listed), and the two session bundles in `dist`,
  built again.
- The TypeScript reload path needed no change for the lean tree. A reload path is the identity
  path's components, which `identity.ts` already gives with a step per expanded placement (a
  `Kind::Component` slot, as in Rust) and with the `Item` and `Node` steps of a held slot
  synthesized from it; `reload.ts` matches instances by those paths, and the new tree is built by
  the ordinary place path, so value entries, held constructions and alias props are built as at a
  start. The undo of a reload puts back the whole session it replaced, entries and aliases with it.
- The runner's `cut` list is empty: every one of the 24 reload scripts runs in both runtimes, the
  lean `Cards.reload` and `Changing.reload` among them. `lean-live-tree/main.nx--Forwarded.undo-reload`
  is new: it reloads `Forwarded` (four aliases, four placements, three prop cells and its scalar
  `class` entries) with `.v2`, undoes the reload, flushes and reloads again, checking the census
  after the undo and the second reload; its report keeps every instance. CI sets no
  `NX_SESSION_STRESS_NO_RELOAD`, so the Rust stress runs and their TypeScript replay include
  reloads: 512 of 512 scripts pass, 42 of them lean reload runs.
- The goldens `main` added for its new roots, `hot-reload/main.nx--Cases` and `--Layers`, were
  written again from Rust (`NX_UPDATE_CORPUS=1`, default and `--features metered`). Compared
  without counts (`NX_COMPARE_WITHOUT_COUNTS=1`) every script matched before they were written, so
  their batches are those `main` recorded; only fuel and `node`-site hole runs fell (held
  constructions, -12 and -8, D6). #108's D11 (a union case held where no declared type names its
  union is data) moved no lean golden. `golden-moves.md` is written against `9f4dfd1`: 184 goldens
  moved, held construction -498, value entry -70, alias prop -43, none unexplained.
- Bundle size (minified, gzip level 9) of `dist/src/session/index.js`, the guarded build: `main`
  173,257 / 55,630 bytes, this change before the merge 176,289 / 56,556, after it 186,629 / 59,730
  (+13,372 / +4,100 against `main`). The metered build: `main` 189,381 / 61,118, before the merge
  194,365 / 62,591, after 204,092 / 65,545. Part 3's figures were taken with another gzip, so they
  differ from these by some tens of bytes.

### Part 7: speed pass

The owner chose a speed pass after the Mac gate run (`packages/web/bench/jfb/results/
2026-12-12-mac-lean.json`) missed gate 1 (create, replace and append 1k at 1.09, 1.06 and 1.10x
React) and gate 2 (`nx-sink-rowview` 11 to 13% slower than `nx-sink` on six rows, its heap 20%
above). Every change is a TypeScript session optimization under "TypeScript session optimizations
change no output": no batch, value, diagnostic, handler token, dispatch result, live item count,
fuel or meter count moved, no golden was written again, and the Rust engine is unchanged. (The
package's own test count `Rendered.exactReads`, which no meter report holds and Rust has no
counterpart of, did move: an exact prop is a hole run as an exact read and is counted there. See
the review fixes at the end of this part.) The
census and the meter totals of one create that `bench/steps.mjs` reports are the same before and
after, for both apps.

Where the time went (development container, x86-64, 4 cores, Node 22.23, headless Chromium 158;
`node --cpu-prof` over the readable bundle, `NX_SESSION_READABLE=1`, and CDP profiles of the
DomSink page):

- A `RowView` row ran four full engine runs where the inline row ran one: the held `RowView`
  construction, the state run of a component that declares no state, the `selected={row.id ==
  selected}` prop and the held `tr`, against the held `tr` alone; each value entry was already an
  exact read. A run builds a frame from a walk of the scopes, a context, the environment of its
  position (a walk to the root) and the evaluator's environment state, for a construction that
  only makes a fragment, or a prop that is an exact read.
- `exact` spent most of its own time in `Array.prototype.fill` over a range, clearing the two lists
  the scope walk binds into.
- A placement held lists grown by pushes, each with room for sixteen more (its props, its plain
  computations, an instance's value entries), fresh empty state and emits lists, an empty values
  list per plain computation not run, and an alias's placeholder cell: about 650 bytes a `RowView`
  row in Node, 150 an inline row.
- Every instance built its stream key twice and looked its stream up by that new string, and every
  placement built another key to find its props.
- After the changes below, in Chromium a create of 1k inline rows (CDP profile, about 15.6 ms of
  flush with the profiler on) is engine 8.6 ms and the DomSink replay 7.1 ms: the template clone
  3.2, the instance's node walk and text writes 1.9, the row inserts 1.1. The DomSink side is close
  to what a cloning renderer must do; the dispatch, 2.0 ms, makes the handler's 1,000 `RowData`
  records (`normalizeFields`, including one `WeakMap` insert per record into `settledAs`).

The changes, in commit order. *Before* and *after* are the least ms of a create 1k in Node
(a scratch script running the two bundles in turn, several runs of 200 creates each, the least
of each run; cloud numbers, only indicative):

| Change | `RowView` create | Inline create |
| --- | --- | --- |
| A component that declares no state skips its state run at start (the reload seed is still asked) | 14.5-15.0 to 12.8-14.1 | |
| A prop hole whose node is an exact read giving a boolean, number or string is read from the cells at build (`exactProp`), normalized as the prop body normalizes it; a run again still runs the body | 12.6-14.2 to 11.7-13.1 | |
| A held construction's fragment is made with no run (`Engine.heldFragment`): it reads no cell and no environment value and captures nothing, since every slot it reads is a cell of the scope; it falls back to the run under a forcing, a budget or the nesting limit. Checked field by field against the run on 8,332 fragments of the session scripts and 47,559 of the Rust stress replay; the check is now a test (`session-shortcuts.test.mjs`, review RF31) | 11.8-12.3 to 10.0-10.4 | 7.6-7.8 to 6.7-7.0 |
| Exact-size props, plain computations and value entries; one shared empty list for a slot with none, one shared record for a plain computation not run, one shared placeholder cell for an alias | median 15.0-15.4 to 13.6-14.2 | |
| The scope walk's lists cleared by a loop, not `fill` | | 6.8-6.9 to 6.5-6.8 |
| The environment of a held construction's position walked only when it is data or the build holds kept results found at another place, and none for an exact prop | 9.7-10.8 to 9.1-9.4 | |
| The program's own streams with their keys, and each node's props, kept by module, template and node: no key built, one key string for every instance of a template | 9.1-9.2 to 8.5-8.8 | 6.4-6.5 to 6.0-6.3 |
| `live.record` writes nothing for a computation that read nothing again, and writes an entry's or a held slot's record whole rather than spread | 8.5-8.8 to 8.3-8.6 (six runs of 300) | |

Tried and dropped, as no measurable gain: the string table's records written whole rather than
spread (`holdString`), and the alias candidates of a template node computed once per node.

Engine steps (`node runtime/typescript/bench/steps.mjs`), the runtime at `cd65b7b` (its `dist`
under `bench/out/`, with `--runtime`) against this part, two runs of each side taken in turn: ms,
least (median) of 40 warm rounds and the least of 15 cold-tier ones, and the heap a session holds
with 1k rows.

| Step | Inline warm | `RowView` warm | Inline cold-tier | `RowView` cold-tier |
| --- | --- | --- | --- | --- |
| create 1k | 8.1-8.9 (10.4-11.3) to 6.6-6.7 (8.7-8.9) | 15.1-15.3 (17.4-18.1) to 9.1-9.2 (11.4-11.5) | 47.5-47.6 to 41.5-42.2 | 82.9-85.3 to 57.1-58.2 |
| replace 1k | 10.2-10.9 to 8.8-8.9 | 18.2-18.8 to 12.0-12.9 | 58.5-59.1 to 53.8-54.9 | 97.7-98.8 to 73.4-74.6 |
| update every 10th | 2.2 to 2.1-2.3 | 2.2-2.3 to 2.2-2.3 | 9.8 to 9.7-9.9 | 10.2-10.4 to 10.1-10.2 |
| append 1k | 9.3-9.4 to 7.9 | 16.7 to 10.4-11.6 | 51.2-52.0 to 46.5-47.2 | 87.9-89.5 to 63.4 |
| clear | 3.5-3.7 to 3.5-3.6 | 4.7-5.0 to 4.2-4.4 | 18.9-19.7 to 19.5 | 24.3-25.0 to 23.6-26.0 |
| create 10k | 100-105 to 85-87 | 183 to 117 | 489-495 to 448-451 | 877-886 to 622-637 |
| heap, 1k rows | 2.35-2.41 to 2.11-2.12 MB | 4.07-4.17 to 3.32 MB | | |

`RowView` against inline, create warm least: 1.73 to 1.87x before, 1.38 to 1.40x after; heap 1.72
to 1.57x.

The jfb harness in headless Chromium (`bench-jfb.mjs --apps react,nx-sink,nx-sink-rowview --rows
01,02,03,04,08,09`, 15 iterations, one run each, four runs alternated: before, after, before,
after, with the session bundle swapped): ratio to React of the median ms from click to paint, the
two runs of each side, and the script ms in brackets.

| Row | React script | `nx-sink` before | `nx-sink` after | `nx-sink-rowview` before | `nx-sink-rowview` after |
| --- | --- | --- | --- | --- | --- |
| create 1k | 16.6-17.2 | 1.13, 1.08 (25.3, 24.6) | 1.05, 1.05 (20.1, 20.0) | 1.26, 1.23 (35.8, 35.3) | 1.06, 1.08 (23.3, 23.0) |
| replace 1k | 28.6-30.0 | 1.07, 1.06 (35.3, 34.3) | 0.98, 1.00 (28.8, 27.9) | 1.21, 1.18 (47.4, 44.7) | 1.01, 1.01 (33.2, 31.5) |
| update every 10th | 11.2-13.2 | 1.30, 1.20 (31.5, 28.7) | 1.23, 1.26 (27.5, 26.9) | 1.24, 1.17 (29.7, 27.9) | 1.22, 1.26 (27.4, 26.2) |
| select a row | 7.1-8.1 | 1.44, 1.44 (15.9, 14.6) | 1.40, 1.35 (15.0, 13.5) | 1.48, 1.53 (16.7, 16.5) | 1.53, 1.48 (16.0, 15.2) |
| append 1k to 1k | 17.1-21.1 | 1.09, 1.08 (30.7, 29.5) | 1.04, 1.09 (29.0, 24.9) | 1.22, 1.20 (43.8, 42.4) | 1.11, 1.21 (34.8, 31.4) |
| clear 1k | 45.5-51.9 | 0.95, 0.91 | 0.96, 0.95 | 1.09, 1.08 | 1.03, 0.99 |
| JS heap, 1k rows | 4.68 MB | 5.98 MB | 5.85 MB | 7.16 MB | 6.58 MB |

React's own medians moved by up to 15% between these runs (append 87.3 to 101.5 ms), so a ratio
moves by several hundredths; the script times move less. After the pass, `nx-sink-rowview` against
`nx-sink`: create 1.01 and 1.02, replace 1.04 and 1.01, update 1.00 and 1.00, select 1.09 and 1.10,
append 1.06 and 1.11, clear 1.07 and 1.05, heap 1.12. Swap, remove one and create 10k were not run
here.

Bundle size (minified, gzip level 9) of `dist/src/session/index.js`, the guarded build: 186,629 /
59,735 bytes before, 188,856 / 60,506 after (+2,227 / +771); the metered build 204,092 / 65,550 to
206,319 / 66,305.

Tests: `pnpm test` in `runtime/typescript` and in `packages/web`, and the TypeScript replay of the
Rust stress scripts with reloads (`NX_SESSION_STRESS_EMIT`, then `NX_SESSION_STRESS_DIR`: 512 of
512 pass). One check changed with the exact prop path: `session-api`'s RF62 check makes the prop
`start={Item.weight}` overflow the stack from a wrapped `bodies.run`, which only a run reaches, so
the exact path is taken at build and not on a run again (a changed exact prop is run, as part C3's
deferral already decides), and the check is unchanged.

What is left for the gates, to be judged on the Mac:

1. Gate 1: in this container create and append are 1.04 to 1.09x React and replace about 1.00x.
   The rest of the engine's time is spread out (`live.record`, the scope walk, the string table's
   journal, which writes two records for each string a row holds), and the dispatch's 1,000
   `RowData` records cost a `WeakMap` insert each in the evaluator's `settledAs`, which a marker
   on the record could replace but which is shared with ordinary evaluation.
2. Gate 2 on time: create, replace and update are within 5% of `nx-sink`; select (1.09 to 1.10x)
   still runs 1,000 `selected` prop computations through the deferral and two real reruns, and
   append and clear move with the noise.
3. Gate 2 on heap: `RowView` still holds, per row, a component slot, its `Made` with the creator's
   scope reference, the `RowView` fragment its `Held` keeps, the `Held` record, and the `selected`
   prop's computation record, plain entry and cell: 1.21 MB per 1k rows in Node over inline (3.32
   against 2.11), 0.73 MB in Chromium (6.58 against 5.85, +12%). Within 5% needs a placement that
   is not a component slot with a `Made` and a kept fragment (the fragment rebuilt from `Made` on
   demand, `Made` and `Held` folded into the placement, prop computations kept like value
   entries), a structural change past a speed pass.

Review fixes (RF30 to RF33):

- `Engine.heldFragment` gives markup no environment, as the run's `#fragment` does; it gave the
  place's list where it had looked the place up for the kept results (RF30). Markup's
  `Made.environment` is read by nothing but `carry`'s comparison (`flush.ts`): `forced`,
  `environmentUnder` and `environmentOf` read a fragment's or a `Made`'s environment for data
  only. The layer ids a skipped run does not take (`nextId`) are no concern: an environment state
  is made for each evaluation call (`evaluate`, `newEnvironmentState`), a layer's id is only ever
  compared for equality with a token taken in that same state, and ids only grow, so the ids a
  skipped run would have taken are never another layer's.
- The field-by-field check is kept as a test (RF31). Under the metered build's
  `$session.shortcutCheck.on`, `Engine.recheck` makes each held fragment and each exact prop again
  by the run from the state the value made with no run began in, and fails on any field of the
  value, of the reads, or on a difference in what was forgotten of the kept results; the state the
  value made with no run left stands after. `test/session-shortcuts.test.mjs` runs every session
  script so, against Rust's goldens, and a quarter of the stress runs when CI writes them: 7,121
  held fragments and 2,664 exact props on the scripts, 39,177 and 4,644 with all 516 stress runs
  added (the stress test now also runs `KeptAround`, 516 runs where there were 512). A
  new root, `lean-live-tree`'s `KeptAround` (script `main.nx--KeptAround`, written from Rust with
  `NX_UPDATE_CORPUS=1`), reaches the branch where kept results stand: a record that holds markup,
  a handler that reads the environment and markup holding a placement, each held as a provide's
  body beside a `Greeter` that read the derived `greeting`, and a stateless `Facts` with exact
  props of each scalar kind, an alias and a default that reads an earlier prop; it steps through
  an override change, an undone flush and a reload to `lean-live-tree.v2`. The test requires held
  fragments of markup under `$env` entries with kept results standing, ones that forget them, and
  ones of data. With RF30's fault put back the goldens still pass and the check fails on the new
  script's start (`value.environment.length`). No other golden moved.
- `exactReads` counts an exact prop, as its doc now says, and no longer counts one whose read
  gave no scalar and whose hole was run after all; `Rendered.heldFragments` counts the fragments
  made with no run, and `session-static-reads.test.mjs` requires both with the engine's own
  bodies and neither without (223 and 149 over the render-once entrypoints) (RF32).
- The shared "never written" objects of `place.ts` are frozen (`shared`), so a write to one throws
  rather than changing every placement: `bench/steps.mjs` saw no cost from it (create 1k warm least
  inline 6.51, `RowView` 8.85 ms frozen against 6.51 to 6.82 and 8.96 to 9.76 at `fe7fc31`; every
  other step within the runs' spread). `place.ts`'s `NO_CELLS` and `NO_STATE` are `NO_SLOT_CELLS`
  and `NO_STATE_VALUES`, apart from the engine's constants of those names; `stream` and `run` have
  their doc comments back; `streamOf` keys by `NAMESPACES`, the count of `Namespace`'s values (RF33).
- Bundle size (minified, gzip level 9) of `dist/src/session/index.js`, the guarded build: 188,856 /
  60,501 bytes at `fe7fc31`, 189,229 / 60,609 after; the check and its counts are in the metered
  build alone (206,319 / 66,305 to 207,973 / 66,908).

### Part 8: the fold (D10), Rust

**Baseline (task 5.1).** Recorded at the commit before any engine change of section 5 (after
`d8f5444`, RF68's fix): every session script, render-once record and identity golden passes in
both runtimes (`cargo test -p nx-ir-runtime`, default and `--features metered`; `pnpm test` in
`runtime/typescript`: 157 of 157 session scripts, 3,094 identity comparisons, 8,423 held
fragments and 3,118 exact props compared with the run by `session-shortcuts`). The Rust stress
test's emit (`NX_SESSION_STRESS_EMIT`) of that commit, with the new roots below among its roots, is
kept outside the repository, at `/home/user/nx-fold-baseline/stress` in the development container,
for the TypeScript replay and for a byte comparison with the emit after the fold.

New scripts of task 5.9, written with the unfolded engine (Rust wrote the goldens with
`NX_UPDATE_CORPUS=1`; TypeScript matches them byte for byte): `lean-live-tree` and `.v2` gain, after
their earlier declarations so that no earlier golden moves, the roots `Chained` (a chain of two
folded into one `td`), `Framing` (a stateless `Frame` over the stateful `Counter`, through a
reload), `Stepping` (a stateless `StepFrame` over a stateful `Stepper` whose `step={step}` is a
prop computation of the component instance, with a handler made in its body and one in its
construction, and a reload), `Switching` (an `if` body whose branch switches both ways, and a
chain that ends at it), `Listing` (a keyed `for` body whose rows are added, removed and moved),
`Shapes` (a leaf body, a provide body whose override changes, and an empty body placed in a
list), `Recorded` (a record held directly as the body), `ProvidedFold` (a folded `tr` held as a
provide's body whose override changes, whose `tr` makes a handler and places a stateless
component; and a folded `Dark` whose `if` condition reads the override), `Carrying` (folded
placements with an instance end and a block end that a held `section`'s template places, whose
around changes), `Reshaping` (a body that goes from an element to an `if` and back across two
reloads, and stateless `if` bodies that gain and lose state), `Realizing` (folded placements as a
realized item's whole function body and as the row bodies a realized list reads, with an instance
end and a block end), `InData` (a descriptor in data, with a folded placement beside it), `Cell2`
(a stateless root), `Positions` (a leaf in a list sink replaced by `Outer` over `Plain`, by a
stateless `ForFrame` over a stateful component whose body is a `for`, and by `Plain` alone; and a
folded `Plain` as the branch of an `if` in a value hole), `Boxed` (a folded `Box` held at
`Panel.children: object+` under a provide that reads a state cell an event changes), `Exchanged`
(a call that drops a folded `Badge` with a marked prop computation and places another),
`Cardlists` (a folded `CardList` over a folded `Card`), `Selecting` (an outer level's prop write
that leaves an inner level's exact read unchanged), and the function roots `ifTree`,
`viaStateful`, `loop`, `cycle`, `front` (`maxComponentDepth` at the same event, `maxStackBytes`
raised as `tree` runs) and `boxes` (a root function whose result is a sequence and whose body is
one folded construction). Their steps carry the full census before the fold.

Not written as scripts: a body of several roots (`Pair` first had one, `<b>…</b> <i>…</i>`, but a
component body of several roots is no syntax NX accepts, so no `array` body can be written; `Pair`
is a leaf body instead), the hand-made image of a body naming an abstract component (RF65), and the
bound scripts (`foldBounds`), which need the fold to exist.

**The engine (tasks 5.2 to 5.7).** Built as D10 says, with these deviations, each the simplest
correct form the code allowed; none moves a batch, count, identity path or render-once record:

1. *Stored, not derived.* Every level stores its own `Made` and its held record's `Held.value`,
   as the placement slot did; D10 derives inner levels' `Made` and rebuilds `Held.value` where it
   is read. Behaviour is the same (a derived `Made` would equal the stored one); only memory
   differs. TypeScript may derive or store, as long as the results match.
2. *Prop entries not merged.* A level keeps the `Component` record a placement slot held
   (`props` cells beside `plain` computations, `aliases`, `emits`, `carried`), so a prop is still
   a cell and a computation. An alias still keeps an empty placeholder cell, and so takes a level
   cell number: `CellRef::Level(slot, n)` numbers each level's captures and then *every* declared
   prop, aliases included. The bound counts declared props anyway, so no bound moves.
3. *The leaf holds `Placed::Component(slot)` for every folded chain*, an instance end included,
   not `Placed::Instance(slot)`. `placed_len`, `refs`, `refs_into`, the offset walk in `sink_of`,
   `again_block`, `kept_instance` and `carry_around` test for levels and answer for position 1
   (`compose_at(slot, 1)`); an instance end gives the same one node, unlisted, so nothing differs.
4. *The fold and its sums are computed per declaration on first use* (`Statics::fold`, cached
   under a lock beside `captures`), not when the program is prepared. It is a function of the
   image alone, so the result is the same. The walk requires the declaration itself to declare
   no state.
5. *Counts in the bounds and the `LEVEL` end test are upper bounds, defined once for both
   runtimes.* A level's computations count as its construction tnode's IR `hole_count` + 2 (a
   fixed group and a held record, always), for level 0 at the placement's tnode and for every
   later level at the body node before it. The `LEVEL` end test counts a template-instance end as
   2 × the template's hole count + 1, a stateful component end as its tnode's `hole_count` + 2, a
   block end as 1, or 1 plus a provide's overrides, and an unresolved, abstract or bodyless
   target as 0. Level cells count level 0's captures plus every level's declared props. The
   TypeScript side must count exactly the same way, so that `foldBounds` scripts agree.
6. *Shells.* A slot's own part (`Realized`, `Component`, `Instance`, `Block`) is held behind an
   `Arc`, and each level behind its own `Arc`. So a write to the shell or to one level copies no
   own part and no other level, as *Copying a written slot* asks.
7. *The test switch* is a thread-local set through `nx_ir_runtime::set_fold_bounds`. It is
   compiled only under the `test-hooks` feature, which only the crate's own tests enable (a
   self dev-dependency). `session_scripts`' runner sets it from `options.foldBounds` and puts it
   back when the script ends.

Rust results: `cargo test -p nx-ir-runtime`, default and `--features metered`, all pass (lib 106
and 108 tests, `session_scripts` 6, `session_stress`, `damage` and the rest).
`NX_UPDATE_CORPUS=1` runs of `session_scripts` (metered), the metered lib and `nx-api
codegen_parity ir_corpus` write nothing but the hand-edited census keys. `NX_SESSION_STRESS_EMIT`
after the fold matches the 5.1 baseline byte for byte (1,200 files). The `census` of 40 script
steps in 29 files was edited by hand: in every one, `placements` and `slots` fell by exactly the
new `folded` count, and nothing else moved. The bound scripts (`Chained.fold-{levels-1,levels-2,
cells-1,cells-2,comps-5,comps-6}`, `Shown.fold-cells-1`, `Spread.fold-cells-1`) hold the same
batches, `.nxcs` and identity record as their unbounded scripts, byte for byte. Below a bound the
outer `Cell2` keeps its slot and `Cell1` folds (placements 1, folded 1, slots 7); at the bound the
chain folds whole (`Chained`'s counts are levels 2, cells 2, computations 6). `Badge` keeps its
slot under `levelCells: 1` in both `Shown` and `Spread` (2 declared props each). The stack-limited
scripts (`tree`, `statefulTree`, `ifTree`, `viaStateful`, `loop`, `cycle`, `front`,
`session-audit/main.nx--Linked.nesting`) give the same outcomes in Rust after the fold.

### Part 9: the fold (D10), TypeScript

**The engine (task 5.8).** `runtime/typescript/src/session` folds as Rust does, with Rust's
deviations 1 to 7 of part 8 taken over exactly: every level stores its own `Made` and held record;
a level keeps the component record a placement slot held (props as cells, `plain`, `aliases`,
`emits`, `carried`), so a level cell numbers each level's captures and then every declared prop,
an alias's placeholder included (`CellKind.level = 7`); the leaf holds a component placement for
every folded chain and answers for position 1; `Statics.fold` walks a declaration on first use and
caches the result per declaration, with the same counts and the same `LEVEL` end test; the bound
check is the same, skipped when the owner is a reserved slot. A slot reference is packed as
`At = slot * 256 + (level + 1)`, the own part as `slot * 256`, a small integer while slot ids are
below 2^22; a level's computations are numbered from `LEVEL = 0x80000`; `ScopeRef.level` is `-1`
for the own part. `censusOf` gains `folded`. The test switch is `$session.setFoldBounds`, an
internal member of the `$session` object the runners already use, which `SessionOptions` does not
list; `session-runner.mjs` sets it from a script's `options.foldBounds` and puts it back when the
script ends, and `limitsOf` leaves the key out of the session's options.

TypeScript's own deviations, none of which moves a batch, count, identity path or render-once
record:

1. *The own part is not a separate object.* An instance's and a component instance's own part
   stays in the slot's object, with an `ownGeneration` beside the shell's `generation`;
   `cloneSlot` copies the object shallowly (sharing the own part's arrays and the levels) and
   `writableInstance` and `writableComponent` copy the own part's arrays in place when
   `ownGeneration` is not the tree's (`copyOwn`). `writableLevel(at)` copies one level
   (`cloneLevel`) when its `generation` is not the tree's. So a write of one level copies the shell
   and that level only, as *Copying a written slot* asks, with no own-part object per slot. A
   block's own part stays the spread it was. Only instance and component slots carry
   `ownGeneration` and `levels` (as in-object fields, so that adding a level moves no hidden
   class); other kinds carry `levels` only once they hold one.
2. *A single level is stored without a list.* `levels` holds one level object, or an array once a
   slot holds two; `levelCount` and `levelAt` read either. RowView's rows hold one level each, so
   no array is made per row.
3. *No metered freezing of parts.* The metered build does not freeze the parts a snapshot keeps.
   The write-barrier lint of `session-api.test.mjs` is extended instead: a write through a cast to
   a level, reserved or part type, or through `writable(...)` to a field of an own part, is refused,
   and `live.ts` must hold `writableLevel`, `writableInstance`, `writableComponent` and the probe's
   `partCopy`; the metered probe counts part copies (`partCopies`).
4. *The deferral's running guard compares slots only* (superseded: review RF70 built the guard by
   slot and level, part 11). `live.running` stays a slot id, so a level
   computation whose slot is running is not deferred: it is marked and runs in the same rerun of
   the slot (the slot reruns its levels outermost first, then its own part). The fuel and the
   meter are the same either way, since a deferred run is charged where it would run
   (`Selecting`, an outer level's prop write that leaves an inner level's exact read unchanged, gives Rust's fuel and meter); only the work saved differs. The runtime has no switch that turns the deferral off, so the script is run with it on only.
   `runsToSame` and `deferredSite` reach a level's prop computation by `Live.levelOfComp`, one
   slot lookup with no `propsOf` per reader; the guarded build's `deferredSite` skips the props
   lookup it needs only for a metered site.
5. *The identity reporter* keys `written` and the `enclosing` lookup by `At` (`PathState.id`,
   `ReloadState.id`), and `enclosingInstance` takes an `At`, as RF61 asks.

Tests (`pnpm test` in `runtime/typescript`, all green): 165 of 165 session scripts on three runs
(4,257 steps), 3,154 identity comparisons, 898 render-once records, crossed sweeps and limit
probes (217 sweeps, 739 runs), 92 session API checks, 14 audit checks; `session-shortcuts` compares
8,473 held fragments and 3,118 exact props with the run (the same counts as at 5.1, so no
`Rendered.heldFragments` fell). The replay of 5.1's stress emit (`/home/user/nx-fold-baseline/stress`)
gives 600 of 600 scripts (90,486 steps, the one `maxStackBytes` stop expected), and
`session-shortcuts` over a quarter of it compares 14,457 held fragments and 3,570 exact props.

**Stress (task 5.10).** The stress roots are every session script's root, so the four folded
chains 5.10 names are among them through the scripts of 5.9, and were in 5.1's emit: under a
provide (`ProvidedFold`, `Shapes`), inside a realized item (`Realizing`), a level on an if block
whose branch switches (`Switching`), and a level on a stateful component instance (`Framing`,
`Stepping`). The Rust stress test passes, its emit after the fold equals 5.1's byte for byte (part
8), and the TypeScript replay passes as above. A longer run in the container, standing in for the
nightly thorough run (release, metered, 10 seeds from 1001, 100 iterations, emitted: 1,580
scripts), passes in Rust in 197 s; the TypeScript replay of it passes 1,564 of 1,580. The 16 that
differ all fail the same check, `the state after the failure differs at /undo` after a refused
flush or reset late in a run (`Spelled`, `Owed`, `Rows`, `Mixed`), and the TypeScript engine of 5.1
fails exactly the same 16 with the same message: a difference between the runtimes that predates
the fold and that the default 40-step runs do not reach. It is left for its own fix.

**Task 5.9's leftovers.** A body of several roots stays no script: NX has no syntax for a
component body of several roots (part 8). The hand-made image of a body naming an abstract
component (RF65) is `specs/ir-templates/run/body-naming-an-abstract-component.nxir`, written by
`ir_templates_tests.rs` (`a_body_naming_an_abstract_component_fails_where_it_is_placed`) as the
false scalar mark's is: `Shell`'s body is a concrete `Missing`, then `Missing` is marked abstract
in the image. `page(on)` places `Shell` in an `if`; `render_once` with `on` fails, and a session
started with `on` false (fuel 3, 3 live nodes) fails its flush after `on` is set, with
`nx-ir-component`, `Component 'Missing' cannot be rendered because it has no body.`, and holds its
3 live nodes after the rollback, with nothing left to flush. `run.json` records the start's
arguments, fuel and live nodes, the failing arguments, the diagnostic and the live nodes after the
rollback; `run.json` is now written entry by entry (`run_entry`), so the two tests that write it
keep each other's entries. `templates.test.mjs` checks every entry in both builds, and the
TypeScript engine of 5.1 gives the same (and the same meter report). Not recorded: the fuel a
failed flush reports, which differs between the runtimes before and after the fold (Rust keeps the
fuel of the call before, here 0; TypeScript gives the failed call's, here 2), and the meter events,
since `nx-codegen`'s tests link the runtime without its `metered` feature. The session scripts
already leave the fuel of a failed step unchecked.

**Bench (task 5.11).** `bench/steps.mjs` gains a `select` step (a second row click, which moves
the selection from one row to another) and two pages for the general rule, Node only:
`bench/steps-rowexternal.nx` (`RowView`'s body is an external component, `RowCells`) and
`bench/steps-rowif.nx` (its body is an `if` of two `tr`s). Before is the TypeScript build of 5.1
(`--runtime`), after is this one, in the same session; ms, least of 40 warm rounds and 15 cold
ones; heap of 1k rows. The container is noisy: runs of the same build differ by up to about 10%.

| step | inline before / after | `RowView` before / after | external body before / after | `if` body before / after |
| --- | --- | --- | --- | --- |
| create 1k, warm | 6.90 / 7.13 | 9.58 / 10.35 | 9.63 / 11.19 | 10.72 / 10.65 |
| create 1k, cold | 44.3 / 47.5 | 60.3 / 67.5 | 64.4 / 74.6 | 59.0 / 68.1 |
| replace 1k, warm | 9.80 / 9.46 | 12.53 / 12.87 | 13.06 / 16.66 | 12.23 / 14.46 |
| update, warm | 2.24 / 2.06 | 2.38 / 2.32 | 2.37 / 2.42 | 2.41 / 2.66 |
| select, warm | 0.63 / 0.64 | 0.72 / 0.72 | 0.69 / 0.79 | 0.83 / 0.92 |
| select, cold | 3.03 / 3.10 | 3.05 / 3.36 | 3.13 / 3.53 | 3.27 / 3.70 |
| create 10k, warm | 94.0 / 95.8 | 126.7 / 138.1 | 129.8 / 150.2 | 134.3 / 143.1 |
| heap, 1k rows (MB) | 2.24 / 2.10 | 3.25 / 3.15 | 4.11 / 4.04 | 3.32 / 3.34 |
| slots, 1k rows | 2,011 / 2,011 | 3,011 / 2,011 | 6,011 / 5,011 | 4,011 / 3,011 |

The census moves as D10 says: each row's placement slot becomes a `folded` level (1,000), and
nothing else moves (`held`, `propCells`, `aliases`, `valueEntries` unchanged). The time does not
fall: create of 1k `RowView` rows is about 3 to 8% slower warm and 10 to 20% slower cold, the
external-body page more, and the heap is about even (within the noise of runs of one build).
Before `Live.levelOfComp` and the single-level paths of `compPlace`, a `RowView` selection was a
third slower than before the fold (0.66 to 0.88 ms warm); a profile of 3,000 selections put the
time in `compPlace` and the level walk of `runsToSame` (`levelCount`, `levelIndex`), and after the
fix the two builds' loops of selections take the same time (1,963 ms each). What a create still
pays is the reserved slot each folded placement inserts and then builds into, the level record
(deviation 2 of part 8 keeps a component record per level, so the `Component` object D10 expected
to save is still made), the fold lookup per placement, and the `At` arithmetic of the reads; a
profile of the warm steps shows it spread over `cell`, `record`, `instantiate`, `aliasesOf` and
`folds` rather than in one place. The cold tier pays for more code.

Heap by part (a heap snapshot of a `RowView` session with 1k rows, before and after): JS objects
+16.6 KB, arrays -23 KB, hidden classes +4.5 KB, so about 2 bytes per row less; the rest of the
difference between the snapshots is code. The placement slot's shell goes, and its component
record comes back as the level; every instance and component slot gains two in-object fields
(`ownGeneration`, `levels`), 8 bytes with pointer compression, on the inline app as well. So D10's
expected heap gain of 0.3 to 0.45 KB per `RowView` row is not reached in TypeScript: it assumed
the derived `Made` and the merged prop entries that deviations 1 and 2 of part 8 leave out. The
shell's own bytes per slot in Rust were not measured here.

jfb in headless Chromium 158 (`bench-jfb.mjs --apps react,nx-sink,nx-sink-rowview`, one run of 15
iterations each, before with the dist of 5.1 put in place), median ms, script time in brackets:

| row | `nx-sink` before / after | `nx-sink-rowview` before / after | React before / after |
| --- | --- | --- | --- |
| create 1k | 86.8 (20.3) / 99.5 (26.6) | 92.8 (26.1) / 101.9 (33.8) | 85.8 / 89.0 |
| replace 1k | 112.5 / 103.9 | 130.7 / 113.7 | 120.9 / 113.2 |
| update every 10th | 92.6 / 89.5 | 85.6 / 86.0 | 77.6 / 73.8 |
| select a row | 29.0 (16.8) / 28.8 (16.8) | 28.7 (16.3) / 28.0 (17.0) | 21.4 / 21.5 |
| create 10k | 920.7 / 1010.7 | 948.4 / 1092.7 | 1112.0 / 1208.9 |
| append 1k | 107.8 / 108.1 | 119.0 / 117.8 | 102.4 / 105.2 |
| JS heap, 1k rows (MB) | 5.85 / 5.91 | 6.58 / 6.69 | 4.68 / 4.68 |

One run each is not a gate: React itself moved by 4 to 9% between the runs, and the inline app's
create moved as much as `RowView`'s. Within it, `RowView` against inline is 1.07x (before) and
1.02x (after) on create, 0.99x and 0.97x on select, and the heap gap is 0.73 and 0.78 MB. The
Mac re-gate (5.14) is the measure; it should expect no heap gain from the fold in TypeScript.

Not done: Rust's own engine-steps benches for a selection, an update of every row's prop and a
flush of many leaf blocks, since the crate has no such bench to extend; and the shell's bytes per
slot in Rust.

**Bundle.** The guarded session bundle (`dist/src/session/index.js`) grows from 189,246 to 200,504
bytes, 60,619 to 64,382 gzipped (-9), +3,763 bytes (+6.2%); the metered one from 208,125 to
220,828, 66,982 to 71,077 gzipped.

**Docs (task 5.12).** The session reference page (`concepts/sessions.md`, *Stateless components*)
says that a stateless component keeps no slot and is a level on the slot its body makes, what
keeps a placement slot, and what still names it (reload paths, handlers and effects, value
origins, the metered report, the census's `folded`). `crates/nx-ir-runtime/README.md` (*Sessions*)
and `runtime/typescript/README.md` (the bench) list the census keys.

Commits: `5545d669` (the TypeScript fold), `a4d0f1da` (the abstract-component image), `df0bb3d6`
(docs), `b966da08` (the level lookups, the `select` step and the two pages).

### Part 10: slimming the fold

Parts 8 and 9 kept deviations 1 and 2 of part 8, so a folded placement saved its slot's shell and
nothing else: in TypeScript `RowView` create was 3 to 8% slower warm and 10 to 20% slower cold than
before the fold, inline create about 3% slower warm and 9% cold, and the heap about even. This part
makes the fold pay what D10 meant, in both runtimes, and moves no batch, count, identity path,
render-once record or census.

**Profile (TypeScript).** A CPU profile of `steps.mjs`'s create (cold tier, `--no-opt
--no-maglev`, where the time follows the calls) and heap snapshots of 1k rows, read by object
shape. Inline create paid for the `At` arithmetic and level tests on every upward walk
(`scopeAtPlace`, `up`, `atId`, `isLevel`, `levelOf`), two slot lookups per step of a walk,
`buildInto`'s owner lookup, and `writableInstance`; nothing of it was a fold. `RowView` create also
paid `level()`, `writableLevel`, `creatorAt`, `addLevel` and the level lookups. Per row, the
snapshot of the as-built fold held for `RowView`, beyond inline: the level object (160 B, 18
fields), a second `Made` (136 B) and its `ScopeRef` (56 B) for the `tr`, two fragments (the
`RowView` placement's and the `tr`'s held `value`, 152 B each), the level's held record (80 B), a
body `Ctx` per row (64 B) and the prop cell, computation and arrays; every instance and component
object carried 16 B more (`ownGeneration`, `levels`). Snapshot totals, bytes per row: inline 4,656
before the fold, `RowView` 5,941 before and 6,091 as built.

**What changed, in both runtimes:**

1. *A derived `Made` (deviation 1 of part 8 withdrawn).* A construction held at the body of a level
   whose fragment gives what that position gives by construction (no data, made through the
   level's body scope, no capture, stamp, around or data environment) takes the `Made` derived for
   that body: one per declaration and namespace, kept in the statics beside the fold cache
   (TypeScript `Statics.levelInfo`, `LevelInfo.body`; Rust `Statics::decl`, `Decl.body`, a
   `OnceLock`), whose creator is the sentinel `BODY`. Every reader of a creator goes through
   `creatorAt` / `Live::creator_at`, which reads `BODY` as the body scope of the level just above
   the place. In Rust `Made` is behind an `Arc` (`Instance.made`, `Component.made`), so the
   derived one is shared, and a write of a capture or the stamps copies it for that place only.
2. *No kept fragment.* A held position whose fragment its `Made` gives again (call depth 0, no
   deferred node, made through, no capture and no stamp, and the namespace its template node
   names) keeps none: `Held.value` is `undefined` / `None`, and `heldValue` /
   `Engine::held_value` makes it again where a hole's values are read (`heldAt`, `block_values`,
   `block_value`) from the `Made` and the node's type name. The metered builds check, at every
   such placement, that the fragment made again is the one placed. The rerun of a held
   computation applies the same rule to its new fragment.
3. *Shared held records.* A held record that keeps no fragment and has read nothing is shared with
   an alike one given in the last four (`Engine.shareHeld` / `Engine::share_held`). In Rust the
   record is an `Arc<Held>` written through `Arc::make_mut`, and `Live::record` no longer writes a
   record that would be written as it was, so a shared record stays shared.
4. *Shared declaration data.* The declaration, name and namespace of a component placement are one
   record per declaration and namespace (TypeScript `LevelInfo`, which a level reads through
   getters; Rust `Decl`, which a `Component` holds as `decl`, read through `module()`, `index()`,
   `name()`, `ns()`). TypeScript's level is a class of its own (`LevelW`) holding only what varies
   per row: generation, watchers, `Made`, props, emits, computations, aliases, carried entries,
   held record and its first cell and computation numbers. Rust's level keeps the `Component`
   shape, whose `state` and `body` stay empty: an empty `Vec` allocates nothing, so a separate
   level type would save 32 inline bytes per level against a view type over about 40 call sites.
   The bound counts are unchanged in both: a level still numbers its captures and every declared
   prop, an alias's placeholder included.

TypeScript only: once a level's body gave its derived `Made`, a later construction held there is
placed from it with no run and no fragment (`Engine.heldBody`, `holdBody`, `placeBody`), guarded as
`heldFragment` is; the walks upward read the slot they hold (`upFrom`), `scopeAt` walks ids, the
level lookups and the write barriers of a level or an instance have single-level fast paths,
`buildInto` looks up no owner until a slot was reserved, and a component body's `Ctx` is one per
namespace. Rust places each body construction by its run as before; it has no steps bench to show
a need.

Struct sizes in Rust (`size_of`, 64-bit): `Component` 176 B (about 328 before: an inline
`Option<Made>` of 136 B and the names), so a level 216 B (about 368), `Instance` 168 B (296),
`Held` 184 B. Per `RowView` row the `tr` keeps no `Made`, no held record and no fragment of its
own, about 650 bytes less with the smaller level and instance; inline rows lose the `tr`'s
fragment and held record. Rust heap per row was not measured: the crate has no steps bench.

**Bench (TypeScript, `bench/steps.mjs`, two runs of each build in one session, least of the
runs; ms warm / cold; heap of 1k rows, both runs).** Before is the build of 5.1 (`d8f5444a`),
as built is part 9's (`3408e1c6`), after is this one.

| step | before | as built | after |
| --- | --- | --- | --- |
| inline create 1k | 7.48 / 43.45 | 7.25 / 47.52 | 7.34 / 44.30 |
| inline replace 1k | 9.88 / 55.57 | 9.61 / 58.70 | 9.52 / 57.61 |
| inline create 10k | 97.43 / 481.82 | 99.57 / 527.11 | 94.10 / 528.63 |
| inline heap (MB) | 2.15, 2.26 | 2.31, 2.14 | 1.97, 1.88 |
| `RowView` create 1k | 9.43 / 60.70 | 10.27 / 68.99 | 9.60 / 61.27 |
| `RowView` replace 1k | 12.60 / 78.10 | 13.73 / 84.65 | 12.30 / 77.12 |
| `RowView` select | 0.72 / 3.00 | 0.80 / 3.39 | 0.72 / 3.26 |
| `RowView` append 1k | 10.96 / 63.88 | 12.15 / 72.69 | 11.09 / 66.13 |
| `RowView` create 10k | 128.79 / 671.74 | 145.47 / 761.50 | 126.17 / 693.20 |
| `RowView` heap (MB) | 3.19, 3.32 | 3.16, 3.20 | 2.41, 2.50 |
| external body create 1k | 9.72 / 65.32 | 10.93 / 74.41 | 10.25 / 68.04 |
| external body heap (MB) | 3.95, 4.17 | 4.11, 3.94 | 3.34, 3.12 |
| `if` body create 1k | 9.70 / 58.83 | 10.88 / 70.31 | 9.95 / 65.39 |
| `if` body heap (MB) | 3.28, 3.35 | 3.40, 3.42 | 2.71, 2.95 |

The census is unchanged (`RowView`: slots 2,011, held 2,001, propCells 1,001, aliases 1,000,
folded 1,000). Snapshot totals after, bytes per row: inline 4,468, `RowView` 5,326.

Against the targets: inline create is back within the noise of before (warm -2%, cold +2%);
`RowView` create is back to before warm (+2%, inside the ±10% noise) and cold (+1%), and replace
and create 10k are at or below before; `RowView`'s heap falls from 3.25 to 2.45 MB (-24%). Not
reached: `RowView`'s heap within about 10% of inline. Inline fell too (2.21 to 1.93 MB, since the
rule of a held position with no fragment and a shared record applies to every plain held position),
so the gap is 0.53 MB (+27%), about 850 bytes per row in the snapshots: the `RowView` placement
itself, which captures `row` and so keeps its own `Made` with the capture cell, its held record and
its fragment, the level record, and its prop's computation, cell, readers and arrays. D10's merged
prop entries would remove the prop's computation and cell (about 150 bytes per row); they are not
built, because they change the cell and computation numbering both runtimes and the bounds share,
for a gain that leaves most of the gap. Also not reached: the `if` body page's cold create (+11%
against before) and `RowView`'s cold select (+9%), which pay the cold tier's larger code.

**Bundle.** The guarded session bundle (`dist/src/session/index.js`) is 205,391 bytes, 65,900
gzipped (`gzip -9`): +5,281 (+8.7%) against before's 60,619 and +1,518 against part 9's 64,382.
The metered one is 226,262 bytes, 72,762 gzipped (66,982 before).

**Tests.** Rust: `cargo test -p nx-ir-runtime`, default and `--features metered`, all pass (lib 106
and 108, `session_scripts` 6, `session_stress` and the rest); a probe run of `session_scripts`
placed 1,506 constructions from a derived `Made`; `NX_UPDATE_CORPUS=1` runs of the metered crate
and of `nx-api codegen_parity ir_corpus` write nothing; clippy and fmt clean. TypeScript: `pnpm
test` in `runtime/typescript` all green (165 of 165 session scripts, 4,257 steps, 3,154 identity
comparisons, 898 render-once records, 92 session API checks; `session-shortcuts` compares 8,473
held fragments and 3,118 exact props). The replay of 5.1's stress emit passes 600 of 600 (90,486
steps); `session-shortcuts` over a quarter of it compares 12,957 held fragments (14,457 as built:
a construction placed from a body's derived `Made` makes no fragment to compare) and 3,570 exact
props.

### Part 11: review RF70 to RF76

**Deferral by level (RF70).** `runsToSame` now refuses only a reader in the position that is
running, as D10's *TypeScript's deferral* gives it: `Live.runningLevel` stands beside
`live.running`, `rerun` sets it to each level's index as it runs the level and to `-1` for the own
part, and `visit` puts it back. A reader in another level of the running slot, or in the own part
while a level runs (a row's `tr` class over its level's `sel={sel + 0}`), is eligible again, as it
was when the positions were slots of their own. That was half of the loss the review measured. The
other half was the own part's scan: before the fold the `tr` instance whose reads were all
deferred was no marked slot and was not visited, while folded the row's slot is visited for its
level and `rerun` then took the mark of every own computation and walked the value entries. The
tables now keep the slots whose own part may hold a marked computation (`Journaled.#ownMarked`: a
mark of an index below `LEVEL` adds the slot, as does an undo that puts one back, and `visit` takes
it out once the own part ran and holds no mark), and `rerun`, the entries loop and `holdsMark` skip
an own part not in it. The set is a superset, so it can cost a look and never a run. Neither
change moves a batch, count or golden (deferral charges what the mark gives; part C3).

The metered build gains `$session.setDeferral(on)`, which turns part C3's deferral off for the
sessions of a test, and `$session.deferredRuns(session)`, the runs `chargeDeferred` charged with
none made (counted on their own: `exactReads` also counts the exact runs a mark makes, so it could
not tell the two apart). `session-api.test.mjs` runs `lean-live-tree-cases`' `Deferring` (an inner
level's exact read over an outer level's prop computation) and `Deep` (each row's `tr` over its
third level's prop computation) with deferral on and off: the batches, fuel and meter are the same,
and deferral on defers 4 and 3 runs where off defers none. With the slot-wide guard of part 9 put
back (either half) the check fails with 0 deferred. This is the scenario's run with deferral off
that part 9 could not make.

`bench/steps.mjs` gains a third default app, `rowprop` (`bench/steps-rowprop.nx`: `RowView`
given the selection itself, `sel={selected + 0}`, so a selection updates every row's prop and two
rows' class), and `bench/steps-rowchain.nx` gives the selection through two levels of each row.
Two runs of each build in one session, interleaved; least of the two runs' least (40 warm rounds,
15 cold, one selection timed per round); heap of 1k rows, both runs. Before is the build of 5.1
(`d8f5444a`), as built is part 10's (`12e60a9c`), after is this one.

| step | before | as built | after |
| --- | --- | --- | --- |
| `rowprop` select, warm | 5.69 | 7.35 | 6.08 |
| `rowprop` select, cold | 28.98 | 37.84 | 32.01 |
| `RowView` select, warm | 0.69 | 0.77 | 0.75 |
| `RowView` select, cold | 3.17 | 3.32 | 3.35 |
| `RowView` create 1k, warm | 9.47 | 9.51 | 9.88 |
| `RowView` create 1k, cold | 61.52 | 62.12 | 63.56 |
| `RowView` replace 1k, warm | 13.25 | 12.34 | 12.24 |
| `RowView` create 10k, warm | 132.09 | 122.32 | 120.02 |
| inline create 1k, warm | 6.94 | 7.47 | 7.22 |
| inline create 1k, cold | 43.69 | 45.41 | 45.89 |
| inline heap (MB) | 2.29, 2.09 | 1.90, 1.97 | 1.87, 2.00 |
| `RowView` heap (MB) | 3.36, 3.15 | 2.44, 2.37 | 2.62, 2.56 |

A selection timed once per round is noisy, so the review's probe was also run as a loop: 2,000
rows of `rowprop` and of `rowchain`, 300 selections, least per flush, two runs per build.
`rowprop`: before 11.39 and 12.25 ms, as built 13.30 and 13.76, after 11.31 and 11.58; `rowchain`:
before 23.62 and 24.32, as built 24.34 and 23.95, after 22.09 and 21.83. So the every-row prop
update is back to before in the loop (it was 17 to 20% slower as built), and in `steps.mjs` it is
within about 7% warm and 10% cold of before (29% and 31% slower as built), where the cold tier
pays for more code. A CPU profile of 1,500 selections over 2,000 rows puts the two builds within
2% of each other, the difference spread over `visit`, `takeMark` and the level's copy-on-write.

The numbers of part 10 measured fresh (RF74): `RowView` create is 9.88 ms warm against 9.47
before (+4%) and 63.56 cold against 61.52 (+3%); part 10's "+2% warm, +1% cold" holds for its own
build (9.51 and 62.12 here), and the review's own two runs gave +7%: within the noise of this
container, `RowView` create is at most a few percent slower than before the fold. Against inline,
`RowView` create is +37% warm and +38% cold and its heap +31 to +37%, which is what the reference
page now says (`concepts/sessions.md`, *Stateless components*), with the numbers, in place of
"about what the same markup written inline costs"; the page's list of what keeps a slot now names
the end past `LEVEL` and the per-slot bounds.

**The text brought to the code (RF71).** The delta spec now says what was built: a level's props are
cells and computations as a placement slot's (an alias keeps a placeholder cell, which takes a level
cell number); a level's computations count as its construction tnode's IR hole count plus two, for
every level (so `Chained` counts six, as `fold-comps-5` and `fold-comps-6` pin); the end test's
upper bound; the fold computed once per declaration from the image, on first use; a later level's
`Made` derived only where its fragment is the plain one, and otherwise kept with its captures as
level cells; and the deferral scenario's own-part case. D10 carries an *As built* pointer at each
paragraph that was not built as written (the end test, the leaf's `Placed`, the `Made` each level
keeps, the cell numbering, the bounds, prop entries, the metered freezing, the deferral), and tasks
5.2, 5.3 and 5.8 are reworded to what was built, with pointers. One gap stays, now stated: the
level-cell count of the bound counts level 0's captures only, so a later level whose fragment a
run made (under an operation budget, say) takes cells past the count; both runtimes count alike,
so the lowered-bound scripts agree, and the real bound of `0x10000` cells is far from any program.

**A descriptor whose prop holds markup (RF72).** `resolveParentHandlers` (`lifecycle.ts`) walked
every object of a descriptor's props, a fragment included, and a fragment's fields lead to its
module and frame and back: `startSession` overflowed the stack. It now walks lists and plain
records only and keeps a value of the runtime's own classes as it is, as Rust does.
`lean-live-tree-cases`' `Described` places the review's page and replaces a descriptor in data by
another; Rust wrote its goldens and TypeScript matches them.

**The placement from a derived `Made` checked (RF73).** `holdBody` now does what `runHeld` does in
the metered build: it takes the check mark before `heldBody`, makes the fragment the body's derived
`Made` gives at this position (the body scope of the level above, or the `Made`'s own creator), and
`recheck`s it against the leaf's run, its reads and its kept results; it also counts the placement
in `heldFragments`. With the scripts part 10 ran, `session-shortcuts` now compares 8,509 held
fragments (8,473 at part 9's `3408e1c6`, 7,305 at `12e60a9c`, the count part 10 gave as 8,473);
with the new scripts, 9,163. Giving the check another creator makes it fail at the first such
placement (`value.scope differs`).

**Tasks and claims (RF74).** 5.11's Rust engine-steps benches and the shell's bytes per slot are
split out as 5.11a, unticked and deferred: `nx-ir-runtime` has no steps bench to extend, which
`specs/future.md` (*A Steps Bench For The Rust Session Engine*) now tracks. 5.11's every-row prop
update is `rowprop` above. For 5.7, the scripts and probes that reach native stack exhaustion in
TypeScript are none: after these fixes no session script, render-once record, limit probe or
replayed stress script ends with the `engine` limit (each is compared with Rust's outcome, and none
of those names `maxStackBytes`). The scripts that raise
`maxStackBytes` in Rust (`tree`, `statefulTree`, `ifTree`, `viaStateful`, `loop`, `cycle`, `front`,
which end at `maxComponentDepth` in both runtimes, and `session-audit`'s `Linked.nesting`, which
ends at `maxValueNesting`) give the same outcome in TypeScript. The review found two `engine`
outcomes, both now fixed: RF72's endless walk, and RF77's, the same walk entering a handler in a
descriptor's prop (`Described` pins it).

**The `/undo` difference of the replay (RF75).** The runner's model was wrong, not the engine:
after an `undoFlush` that undoes a reload the session holds no undo (D6), and the state a later
failed flush goes back to is the one settled before the reload with no undo, which the runner now
expects. The thorough replay (`session_stress` with 12 seeds of 80 iterations, metered, release;
2,100 scripts with the new roots) passes 2,100 of 2,100 in TypeScript, 651,117 steps on three runs,
`Exchanged.seed-9` and `Switching.seed-9` to their end.

**Scripts of the exposed cases (RF76).** A new corpus program, `lean-live-tree-cases`, and its
`.v2`, with ten roots, each with a script whose goldens Rust wrote (no earlier golden moved):
`Deep` (three levels in keyed rows, an alias through each, a default and a handler at each, picked,
swapped, removed, cleared, refilled), `Deferring`, `Failing` (a division by zero in a flush inside
an inner level's prop, a default, a block end's condition and an outer level's prop, each rolled
back, then mended), `Namespaced` (HTML and `svg`), `Placing` (outside a provide, under one and two,
alone, in a chain, through a level whose body is a provide), `Sinking` (a leaf in a list sink
between two static siblings whose item goes from markup to a chain over a stateful end, a level on
a `for` of no rows and of three, a chain of two, a stateful component and back), `Exchanging`,
`Described`, `Compared` (a chain's fragment compared with `==` and held as a state default) and
`Splitting` (chains in keyed rows that the reload splits, a middle level gaining state, and joins, a
stateful end losing it, with the reload undone). `Deep.fold-levels-1`, `Deep.fold-comps-4`,
`Sinking.fold-levels-1`, `Exchanging.fold-cells-1` and `Splitting.fold-levels-1.reload` run the
same steps under lowered bounds, with a census that shows the kept slots (`Deep` under one level:
placements 8, folded 4). The roots are stress roots, so the thorough run above covers them. The
image is above the damage sweep's limit, so it joins `LEFT_OUT_OF_THE_SWEEP`.

**Bundle.** The guarded session bundle is 205,921 bytes, 66,087 gzipped (`gzip -9`), +530 and +187
against part 10; the metered one 227,186 and 73,087.

**Tests.** Rust: `cargo test -p nx-ir-runtime`, default and `--features metered`, all pass;
`nx-api codegen_parity ir_corpus` passes; `NX_UPDATE_CORPUS=1` of the metered `session_scripts`
writes the new program's files and nothing else; clippy and fmt clean. TypeScript: `pnpm test` in
`runtime/typescript` all green (182 of 182 session scripts, 4,749 steps on three runs, 3,516
identity comparisons, 93 session API checks).

### Part 12: the Codex implementation review (RF82 to RF89)

An independent Codex review of the implementation (`review-codex-impl.md`) found eight things; one is
RF80 again (RF83, deferred with it), and seven are fixed here, in both runtimes where both had them.
Their probes are a new corpus program, `lean-live-tree-fixes`, with three roots and nine scripts whose
goldens Rust wrote and TypeScript replays byte for byte.

**`carry` keeps the copied capture cells (RF82).** TypeScript's `carry` built a slot's new `Made`
from the `Made` it read before taking the writable part, so a level, template instance or component
whose stamps, environment or around changed while its captures stayed equal took back the forked
tree's capture cells, and a later record of a reader changed the saved tree's readers: after a failed
flush or an undo the reader went stale. It now builds the new `Made` from the writable part's own.
Rust wrote the writable `Made` in place and kept its copy. `Stamping` (an instance and a level whose
hole reads a capture under one stamp only) pins it, with a failed flush and an undone one.

**An index past `LEVEL` on a slot with no levels (RF84).** D10's rule that a slot with no levels
names any computation index is now kept by every lookup: `names_level` (`live.rs`) and `namesLevel`
(`live.ts`) read an index from `LEVEL` as a level's only on a slot that holds levels, in `comp`,
`comp_mut`, `comp_place`, `compOf`, `#setComp`, `runsToSame`, `deferredSite` and the journal's
`#ownMarked`, to which an undo of a mark now adds its slot whatever the index. A unit test in each
runtime holds a provide block of `0x80000` overrides. TypeScript's computation reference still packs
the index below `0x100000`.

**The same fragment in what the session compares (RF85).** The delta spec has always compared a
fragment in a cell or in data as *the same fragment*; neither engine did (TypeScript's `sameWritten`
gave false for any fragment, and Rust's `Engine::same` called `same_written`, which had no case for
one), so a component written as another's prop, a descriptor record whose `content` holds a
fragment, was rebuilt on every rerun, with its state and tokens. `same_data` and `sameData`, used
where Rust used `Engine::same`, compare two fragments by module, declaration, node, template,
tnode, namespace, deferred formula, creating scope and `through`, then captures by slot, stamps,
around and data environment. The store's comparisons, `==` and the charged ones are unchanged.
`Equaling` pins it; four goldens moved in fuel and meter only (fewer reruns of readers of a cell
written the same fragment), no batch.

**The cell bound inside a chain (RF86).** Each later level is checked again as it is added, with the
cells the levels before it took, its own captures and the props from it on (`FoldBounds::cells_fit`,
`cellsFit`); one that does not fit is placed as the reserved slot's own part. Nothing reaches it
today (an instrumented TypeScript run of every script, probe and stress script added no later level
with captures), so part 11's stated gap is closed by a rule rather than a moved golden; Rust's debug
build and TypeScript's metered build assert the level cells as each level is added.

**Fuel after a failed run (RF87) and what it charged (RF89).** TypeScript set the fuel it reports
in a `finally`, so a failed flush reported its run's, where Rust and TypeScript's own reload kept
the call's before. It now sets it after the run, as Rust does, which the delta spec's guards
requirement states; both script runners check it at every failed flush and reset. What the failed
run charged is given by the metered builds' test hooks, `Session::take_failed_call` and
`$session.takeFailedCall`, and `specs/ir-templates/run/failed-call.json` pins it for the
abstract-component fixture, folded and with folding off, in both runtimes (2 fuel: one hole run and
`Shell`'s `component` event), which was part 9's leftover.

**The depth boundary (RF89).** `Depthed.depth-1` and `Depthed.depth-2` place two folded chains of two
levels under the root's one template instance at `maxInstanceDepth` 1 (both fail at the outer
placement, with no prop run or `component` event) and 2 (the first builds, the second fails at the
template instance in its `td`'s hole); their `.unfolded` twins, with folding off, have the same
goldens byte for byte.

**A shared held record stays shared (RF88).** Rust's `Engine::record` wrote `verified` through
`comp_mut` on every record, which copied a held record that `share_held` shared; it now writes only a
changed one, as TypeScript does. A unit test checks the sharing of `Rows`' rows.

**Tests.** Rust: `cargo test -p nx-ir-runtime`, default and `--features metered`, all pass (the three
new unit tests and `a_failed_flush_charges_what_the_unfolded_engine_charged` among them);
`nx-api codegen_parity ir_corpus` passes; `NX_UPDATE_CORPUS=1` of the metered `session_scripts`
writes the new program's files, `failed-call.json` and RF85's four moved goldens and nothing else;
`cargo test -p nx-value-stream` passes with the new program's producer goldens; the stress test
(8 seeds of 60 steps, metered, release) passes and its 1,552 emitted scripts replay in TypeScript
(363,345 steps on three runs); clippy and fmt clean. TypeScript: `pnpm test` in
`runtime/typescript` all green (201 of 201 session scripts, 5,349 steps on three runs, 3,954
identity comparisons, 95 session API checks), and `pnpm test` in `packages/value-stream`.

### Part 13: review RF90 to RF92

**A stateful end of RF82's fix (RF90).** `lean-live-tree-fixes` has `StampingStateful` beside
`Stamping`: `counted(p)`, a fragment of the stateful `SShows`, under `provide env.mode={m}`, so the
component branch of `carry` (`flush.ts`) is the one that writes the new `Made`. Its `.fail` and
`.undo` scripts take `Stamping`'s steps, and fail in TypeScript with that branch put back to the old
assignment.

**Spliced dumps in the replay (RF91).** The TypeScript runner's expected state after a failed flush
or reset is the last settled dump with the caches and item failures of the dump before the step.
`$session.dump` numbers every object in walk order, so the splice could leave `$seen` numbers after
it off by the difference. The runner now rewrites every dump it takes with `seenByPath`, each held
object named by the path of its first place, and the splice compares whatever the spliced sections
hold. `$session.dump` is unchanged.

**Small points (RF92).** The delta spec's *same fragment* names every part both engines compare
(`same_fragment`, `sameFragment`): the declaration, construction node, template and template node,
namespace, deferred formula, `through` and creating scope, then the captures, stamps, around and
data environment. The call depth is left out on purpose, and the requirement says why: it is where
the holes' calls start counting toward the call depth, no part of the value; a held fragment made
again already has depth 0 (part 10), and the depth is read only when a fragment is forced (a placed
fragment's holes count from 0); a fragment kept for a same one keeps its own depth, which can move
only where `maxCallDepth` is met when it is forced, for any construction made at two call depths in
one scope (a recursive function or a plain wrapper; review RF93), and inside a realized item that is
the item's failure. `folds` (`place.ts`) is exported for a session API test that drives it with a
hand-made reserved slot, since no program reaches a later level that does not fit (a later level's
fragment is its body construction, with no captures); `Capped` pins the nearest case, a run's
fragment with a capture below a chain, which starts its own chain and keeps its slot under a cell
bound of 2. `Growing.cap` refuses a flush's batch for its size (`maxBatchCells` 200): Rust's runner
records the fuel after it (121, the run's) and TypeScript's compares its own. Both runners record
what a failed step's run charged: Rust's metered runner writes `failedRun` (`take_failed_call`'s
fuel and sites; none for a run that charged nothing or for a call that ended) and TypeScript's
compares `$session.takeFailedCall` with it, so `Depthed.depth-1` shows its failed runs charged one
hole run and no prop run or `component` event. 22 goldens gained `failedRun` on failed steps,
nothing else moved; the new roots added their own files. With them the program's stripped image is
above the damage sweep's limit, so `lean-live-tree-fixes` joins `LEFT_OUT_OF_THE_SWEEP`.

**Tests.** See RF90 to RF92 in `review.md`. The thorough replay ran from base seeds 9001 and 5001 (6
seeds of 60 steps each, 2,412 scripts, 574,650 steps on three runs), all equal.

### Part 14: the Mac re-gate and the owner's decision

**The re-gate (task 5.14).** On the owner's Mac on 2026-12-14 (`2026-12-14-mac-steps.md`, branch
9f587f4b against `main` 9f4dfd16, five runs each). Gate 1 misses: `nx-sink` is 1.07x React on create
1k and 1.10x on append; replace passes at 1.02x. Gate 2 misses on four rows and the heap: `RowView`
is 1.10x `nx-sink` on create, 1.11x on replace, 1.08x on append, 1.06x on create 10k and 1.09x on the
heap. Gate 3 is in range (5.74 MB). Gate 4 passes (the worst row is 1.012x `main`). Every gate row
moved the right way since 12-12: `RowView`'s heap ratio went from 1.20x to 1.09x, and its engine
create step from 5.63 to 2.97 ms.

**The profile after it.** Done the same day, in the container and on the Mac; report in the
project's files (`lean-live-tree/profile-2026-12-14.md`). Style, layout and paint are equal for
React and both NX apps; the misses are script and GC. `RowView`'s extra work is the prop's own
computation (about 1 ms per 1k rows) and the placement (about 1 ms). Append re-checks and re-indexes
every existing row (about 0.9 ms). The gate's forced major GC before each measured iteration made
V8 drop more optimized code on the level path than on the inline path; a run without it on the Mac
halved the `RowView` gap on create and replace (1.04x and 1.06x) but left append (1.07x) and create
10k (1.07x), and gate 1 still missed. The gate keeps the forced GC, as upstream does.

**The decision.** The owner accepted the gate 1 and 2 misses on 2026-12-14 and asked for this change
to be archived and merged. The speed work the profile points to (append without re-indexing, stable
object shapes and fewer objects per level, lighter per-placement work for `RowView`) is a separate
change, measured against this one's gate as its baseline.

**Left as it stands.** RF34, RF93 and RF94 (all Low; a test gap and two wording points) are fixed
and not verified. RF80 and RF83 are deferred (`specs/future.md`), and so is task 5.11a.
