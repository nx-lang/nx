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
- The inline row holds two slots (its row and its `tr` instance) and three entries.
- Batches, values, diagnostics, handler tokens and dispatch results unchanged for every well-formed
  image; fuel and meter counts change by one stated rule, in both runtimes in one change.
- The owner's Mac gates of D8.

**Non-Goals:**

- Compiled hole bodies (stage 5), a typed-array live tree, a smaller engine bundle.
- A change to NX semantics: state stays immutable values changed by update records.
- Any host API, C ABI, wasm ABI or value-stream change.
- The two build variants of D9, which this design leaves room for but does not build.

## Decisions

### D1. Holders hold cells; everything else hangs off a holder

The root, stateful component instances, loop rows and realized items are *holders*: the only slots
with cells that inputs, dispatches or loops write. This is Solid's owner model (a `mapArray` row is
a root, a component is a function call that leaves its bindings with the nearest root), kept inside
NX's own tree so that fork, journal, reload and undo work as they do. The word *owner* keeps its
current meaning (the component a handler runs against), so the spec says *holder* for the new idea.

### D2. Stateless means "declares no state"

A component that declares no state has nothing an instance keeps that its placement does not. The
other conditions D10 named do not need an instance:

- a `provide` at the body's top level is a provide scope block, which works under any holder;
- a descriptor that carries `$env` entries is the one case that needs a slot to hold them, and it
  keeps a component instance (spec: "A fragment that carries `$env` entries SHALL be placed as a
  component instance");
- NX has no lifecycle handlers; "lifecycle" in the specs is the bare component lifecycle API.

Alternative considered: expand at compile time (inline the body into the caller's template). Rejected:
recursion (`Tree` placing `Tree`), descriptors in data and components across modules would need a
second mechanism, and the templates section would grow with every placement. Expanding at placement
keeps one template per declaration, which is what `ir-templates` and the stream's template table
assume.

### D3. Props: alias, static entry or prop entry

A prop is the cheapest of three forms the compiler and the image allow:

- *alias*: the argument is a bare read whose static type is the prop's declared type (the compiler's
  mark, bit 1). No computation; a read of the prop reads the source cell, and the source cell's
  readers include the body's entries. `row={row}` is this.
- *static entry*: as today.
- *prop entry*: a tracked computation with the equality cutoff, which keeps today's semantics where
  a prop changed value but the body should not rerun (`selected={row.id == selected}` runs 1,000
  times on a selection and marks only the two rows whose value changed).

Alternative considered: no prop entries, the argument expression substituted into each hole that
reads it (Solid's getters). Rejected: it changes the equality cutoff (a selection would rerun 1,000
`class` entries' reads of a recomputed boolean rather than 1,000 cheap entries and two real reruns),
and the counts would depend on how many holes read a prop.

An alias skips normalization, which an untrusted image could abuse; both runtimes check the value at
the prop's type when the cell is first read and when it changes (`nx-ir-templates-alias`). The check
is a walk only for records and lists; whether its cost eats the gain on large row records is open
question 2.

### D4. Entries in place of block slots

A template instance holds its holes' computations as entries in arrays, in hole-list order. The
compiler's *scalar* mark (bit 0) says a hole's value is never placed content, so the runtime can
evaluate an `if` or `for` inside it as ordinary evaluation does and write one op, with no if block,
no branch leaf and no content list. A construction alone at a block position (a row body that is one
`tr`) holds its template instance directly, since the leaf around it would always keep it.

Block slots remain for content that changes shape: content `if`s with elements (a kept branch keeps
its instances' state), for blocks, provide scopes, sequences and leaves of items.

### D5. Exact entries keep no reader lists

Part C1 of `add-typescript-session` already derives, per hole, whether its reads are static
(*exact*). Here an exact entry keeps no list of cells it read and a cell keeps no list of exact
readers; a write sets a bit in its holder's dirty set for each entry that the derivation says reads
the cell (one table per template, shared by every instance). The flush still visits marked entries in
today's pre-order (D10's concern was that a bitmask would change that order; it does not, because
the bit only marks and the visit order is the tree's), so op order and fuel stop points are pinned by
the corpus as today. Entries that read the environment, kept results or dynamic cells keep records.

### D6. One counting rule, written again once

Counts change only as the spec's "Expansion and entries change no batch and are charged by one new
rule" lists: an alias and a directly held instance are no event, a value entry is one hole run where
an if block and its branch's leaf were two, and `component` is charged per placement, expanded or
not (it bounds recursion the same way and keeps the event's meaning for tooling). The Rust runtime
writes the goldens again; the TypeScript runtime must match them before the change merges. Batches
are checked byte-identical against the goldens before the rewrite, which is the strongest oracle the
change has.

### D7. Order of work

1. The compiler marks and both readers (no behavior change: unmarked and marked images run alike).
2. Rust engine: holders, expanded placements, entries, dirty sets; goldens written again.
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
4. No row of the nine slower than `2026-12-11-2.json` by more than 3%; `nx-wasm` (Rust) gets the
   same check against its own column.

A gate that misses is put to the owner in writing in *As built*, as before.

### D9. Later build variants this design keeps room for

Both are build-time specializations, like the guarded and metered builds, not redesigns:

- *Direct DOM, no stream.* With compiled hole bodies (stage 5), a client-only build can write the
  DOM from the entries and skip the op log and its replay. The stream stays the specification of what
  happens; the build is tested as `DomSink` is, node by node against `DomApplier` after every step.
  It applies only to client components: server components, workers and the wasm engine keep the
  stream at their boundary.
- *Unguarded.* A build with no fork, no journal and no fuel, where a failed flush leaves the DOM part
  updated and breaks the session until `reset`, as a throwing sink does today. It cannot offer
  `undoFlush`, `keepUndo` (hot reload, time travel), the deferred-run retry of part C3, or a failed
  dispatch that leaves no trace, so it suits production clients and not the previewer or tools.

Nothing in D1 to D6 depends on the stream or on rollback in a way these builds would have to undo:
entries are what both would run, and holders are where both would keep state.

## Risks / Trade-offs

- [Prop entries add a computation that the component instance had as a prop computation, so
  `selected`-style props save less than aliases] → measured by the `RowView` gate; the instance,
  body block and cells are still gone.
- [A wrong compiler mark] → both marks are checked at run time with their own diagnostics; the
  corpus gains refused images for each.
- [Reload paths must count expanded placements] → the spec keeps a step per placement; reload
  scripts in the corpus cover a stateful component under a stateless one, and a component that gains
  state across a reload.
- [Devtools and Visual lose the stateless component as a live node] → entries keep their sites, and
  `sourceTree` and value origins already name the placement; nothing reads component instances for
  stateless components today.
- [Golden churn] → one rewrite, from Rust, with a script that lists which scripts' counts moved and
  why (D6), reviewed by the owner.

## Migration Plan

No host migration: no API, ABI or stream change. Images built before the change run with blocks and
prop entries (no marks) and give the same batches; their fuel counts follow the new rule for what
they do use (instance-free placements apply to them too, since statelessness is read from the
declaration).

## Open Questions

1. Should `component` events for expanded placements be charged (D6 says yes, for recursion and
   tooling), or should an expanded placement be free, as a function call's fragment is?
2. Is the alias check (D3) cheap enough on rows with large records, or should a link-time check of
   the source's declared type replace it where the source is a parameter, prop or state field?
3. Should a value entry also cover a record-valued hole with no content inside (an inline `Range`),
   which today is one computation over a whole record? It already has no block of its own; the
   question is only whether the scalar mark should name it.
4. Should the `RowView` app stay a permanent column of the jfb harness and the CI DOM performance
   check, or only for this change's gate?
