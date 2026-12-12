## Why

A session's live tree holds a slot for every component instance and almost every hole. The spike on
draft PR #107 measured what that costs on the js-framework-benchmark rows app (cloud figures, only
indicative):

- The inline row (`app.nx`, the gate's app) is 7 slots: the row, the row body's leaf, the `tr`
  instance, the `class` if block and its branch's leaf, and the id and label leaves. That is about
  3.7 KB a row against React's 2.3 to 2.5, and one third of the gate 4 heap gap.
- The same row written as a stateless `RowView` component, as most apps and most AI-written code
  would write it, adds a component instance, its body block, two prop cells and their reader lists.
  It roughly doubles the engine's create, replace and append time (create 1k 7.0 to 14.8 ms warm,
  42 to 74 ms in the cold tier), moves create 1k from 1.11x to 1.25x React, append from 1.14x to
  1.34x, and the JS heap from 6.57 to 7.85 MB.
- A static `class` alone (two block slots fewer per row) retains 1 MB less per 1,000 rows.

Solid shows the shape that avoids this: components run once and leave nothing, loop rows are the
owners of the reactive bindings under them, and a binding is a small record, not a node of a tree.
The owner chose this direction (open question 16 of `add-typescript-session`, and the thread "Spike a
lean session for benchmark rows").

## What Changes

- **Holders.** Only the root, stateful component instances, loop rows and realized items hold
  cells. Everything else is a template instance under one of them, or a block where content changes
  shape.
- **Stateless components are expanded where they are placed.** A component that declares no state
  creates no instance, scope or prop cells. Each prop is
  an *alias* of the cell it reads (when the compiler proved the types equal), a static entry, or a
  *prop entry*: a computation with the equality cutoff, on the placing instance. Emits route through
  the placement's handler entries. Reload paths, component depth, effects' component names and every
  batch stay as they are.
- **Holes are entries, not slots.** A template instance holds its holes' computations in arrays. A
  hole the compiler marks *scalar* (a string, number, boolean or constant case, never content) is
  one *value entry*, `if` and `for` inside it included, so the jfb row's `class`, id and label are
  three entries, not five block slots. A block position that is one construction holds its template
  instance directly, with no leaf.
- **Dirty sets per holder for exact entries.** An entry whose reads are static keeps no reader list;
  the flush still visits in today's tree order, so batches and fuel stop points agree in both
  runtimes.
- **Compiler marks** (`ir-templates`): bit 0 *scalar* and bit 1 *alias* in a value or items hole's
  `extra` cell, both checked at run time because an image may come from a stranger. Unmarked images
  run as today.
- **Fuel and meter counts change once**, by one stated rule, in both runtimes together: the session
  goldens and render-once records are written again from Rust. Batches do not change.
- **Gates** on the owner's Mac (design D8): create, replace and append at or under 1.05x React for
  the inline row, the `RowView` row within 5% of the inline row, and the JS heap after 1,000 rows
  reported against 4.65 MB.

Not in this change, kept possible by the design (D9): a client-only build that writes the DOM from
compiled hole bodies with no op log, and an unguarded build with no fork, journal or fuel. Compiled
hole bodies (stage 5) and a typed-array live tree stay separate changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: holders, expanded stateless components, entries in place of most block slots,
  per-holder dirty sets, and the fuel and meter rule that follows; batches unchanged.
- `ir-templates`: the scalar and alias marks on value and items holes, and their checks.

## Impact

- Rust: `crates/nx-ir-runtime/src/session/` (live tree, place, flush, dispatch, reload paths, meter),
  `crates/nx-ir` (templates section reader), the compiler's template lowering.
- TypeScript: `runtime/typescript/src/session/` (`live.ts`, `place.ts`, `flush.ts`, `dispatch.ts`,
  `identity.ts`, `meter.ts`, `derive.ts`), its templates reader.
- Goldens: session scripts, render-once records, the IR corpus images (new marks), stress replay.
- Bench: `packages/web/bench/jfb` gains the `RowView` app as a gate column.
- No host API, ABI or value-stream change.
