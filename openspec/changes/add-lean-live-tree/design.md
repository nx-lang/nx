## Context

The session engine of both IR runtimes (`reactive-runtime`; Rust `crates/nx-ir-runtime/src/session`,
TypeScript `runtime/typescript/src/session`) keeps a live tree of slots: root, blocks, rows,
template instances, component instances and realized items. Every authored component placement is a
component instance with prop cells, and every hole of a stream template is a block slot with its
own computation record and content. `add-typescript-session` (archived 2026-12-11) met its speed
gates except gate 3 (five rows at 1.11 to 1.26x React) and gate 4 (6.53 MB against 4.65), and the
owner accepted those misses with three follow-ups in its D10 *Later*: this lean tree, a packed live
tree with less engine code in the page, and compiled hole bodies.

The spike (draft PR #107, `packages/web/bench/jfb/spike/README.md`) measured, on the development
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
  slots and two prop cells today.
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
   components.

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
