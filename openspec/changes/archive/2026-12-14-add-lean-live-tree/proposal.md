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

- **Only the root, component instances, loop rows, realized items and expanded placements hold
  cells**, the last only for what their fragment carries. Everything else is a template instance or a
  block where content changes shape.
- **Stateless components are expanded where they are placed.** A component that declares no state is
  placed as an *expanded placement*: a slot that keeps what its fragment carries (creating scope,
  captures, stamps, `$env` entries, prop and handler computations) but no state cells. A prop is an
  *alias* of the cell it reads (when the compiler marked it and linking confirms the declared types
  are equal), a static entry, a prop computation with the equality cutoff, or the whole evaluation
  used today for spreads. Emits, effects, reload paths, reload reports and component depth behave as
  they do today.
- **Scalar holes are value entries, not block slots.** On an element, a value hole of one scalar
  (string, number, boolean, constant case) or an items hole that is exactly one scalar and not block-forming is a
  value entry of its template instance, `if` inside it included. The mark is narrowed so that every
  change is the one `SET` or `LIST_SET` the block writes today.
- **Constructions held directly.** A template instance or placement alone at a block position (a
  row body that is one `tr`) is the position's content, with no leaf; it watches the provide scopes
  around it as the leaf did and counts as the leaf's one live item.
- **The result:** the inline jfb row goes from 7 slots to 2, and the `RowView` row from 9 slots and
  2 prop cells to 3 slots, and to 2 with the amendment below.
- **Compiler marks** (`ir-templates`): bit 0 *scalar* and bit 1 *alias* in a value or items hole's
  `extra` cell, behind the required feature `template-marks-v1`. The alias mark is checked at link
  time and the scalar mark at run time. Unmarked images run as today.
- **Batches and live item counts do not change.** Fuel and meter counts change once, by a rule stated
  event by event, in both runtimes together: the session goldens and render-once records are written
  again from Rust.
- **Gates** on the owner's Mac (design D8): create, replace and append at or under 1.05x React for
  the inline row, the `RowView` row within 5% of the inline row, and the JS heap after 1,000 rows
  reported against 4.65 MB.

**Amendment (design D10): fold stateless placements.** After the speed pass (design *As built*,
part 7), a `RowView` row still holds a placement slot of its own, and that slot is most of its
heap over the inline row. The owner chose the general rule (2026-12-13, over "elements only" and
"elements and external components"): a stateless placement is never a slot of its own; it is a
*level* on whatever slot its body makes. That slot is the template instance of an element, an
external component, or a record or union case; the block a body makes (an `if`, `ifIs`, `for` or
`forRange` body, a body of several roots, an `envProvide` at its top, a leaf body, and an empty
body's empty block); the instance of a stateful component it places; or, for a chain, the slot the
last stateless placement's body makes. Whether a component folds is decided once per declaration
from the image; a declaration on a cycle of bodies (a self-construction, `A` and `B` placing each
other) keeps its slot, and so do a stateless root and a descriptor in data, which have no
fragment. Each level stays an environment source of its own, standing where its placement slot
stood, so a change around it marks what it marked as a slot; a level stays with its slot when a
block's content changes, and a reload treats it as a path step only. One slot id then stands for
the outer position and for each level's body, and every reader answers for the position it asks
about as the slot that held it answered, so no value or `listed` flag moves; every list of
components by path still lists each level. A level is named within the widths the references have
today, and a chain that would pass a per-slot bound, or a declaration whose end has too many
computations to name beside levels (none in the corpus), keeps its outer slot. The
`RowView` row becomes two
slots, like the inline row, and every other stateless placement in an app loses its slot too.
Owners, emits, effects, reload paths and reports, identity paths, component depth and every fuel
and meter count are unchanged (outcomes decided by native stack exhaustion excepted: the host's
`maxStackBytes` in Rust, the JavaScript engine's stack `RangeError` in TypeScript), so no
batch, count, identity or render-once golden is written again. Only the census changes (`slots`,
`placements`, and a new `folded`), and its keys in the session scripts are edited by hand. The Mac
gate of D8 is then run once, after the fold.

One defect of today's engine sits on a path the fold touches, and this change fixes it first, as a
part of its own before the fold (D10, *A leaf's `LIST_SET` of a listed body*; review RF68; open
question 11, resolved by the owner): a leaf in a list sink that replaced one item with a stateless
component whose body is a `for` of one row wrote a `LIST_SET` whose value is a list, which both
decoders refuse. The leaf now writes the one item `refs_into` gives, and a new corpus program,
`leaf-listed-body`, pins it in both runtimes; no other golden moves.

Not in this change, kept possible by the design (D9): a client-only build that writes the DOM from
compiled hole bodies with no op log, and an unguarded build with no fork, journal or fuel. Compiled
hole bodies (stage 5), a typed-array live tree and marking without reader lists (a dirty bitmask,
which the review found undefined for reads across rows) stay separate changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reactive-runtime`: expanded placements of stateless components (folded as levels of the slot
  their body makes), value entries for
  scalar holes, constructions held directly, and the fuel and meter rule that follows; batches and
  live item counts unchanged.
- `ir-templates`: the scalar and alias marks on value and items holes, their layout, validation,
  link check and `explain` output.
- `nx-ir-format`: the required feature `template-marks-v1`.

## Impact

- Rust: `crates/nx-ir-runtime/src/session/` (live tree, place, flush, dispatch, reload paths, meter),
  `crates/nx-ir` (templates section reader), the compiler's template lowering.
- TypeScript: `runtime/typescript/src/session/` (`live.ts`, `place.ts`, `flush.ts`, `dispatch.ts`,
  `identity.ts`, `meter.ts`, `derive.ts`), its templates reader.
- Goldens: session scripts, render-once records, the IR corpus images (new marks and feature),
  refused images, stress replay.
- Compatibility: images with a mark are refused by runtimes released before this change, by the
  feature's name.
- Bench: `packages/web/bench/jfb` gains the `RowView` app as a gate column.
- No host API, ABI or value-stream change.
