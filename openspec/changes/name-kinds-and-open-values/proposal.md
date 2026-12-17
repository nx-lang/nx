## Why

ReachMe's chat link editor reads a whole `chat-link.nx` in `<nx-viewer>`. After the plainer source
(reachme PR 192) and the case and reference chips of `polish-visual-values`, two things still make
the reading feel like code. Bret's screenshot of a small personal link shows both:

- **Every unfolded element value spends a line on its type name.** `Standalone appearance` is
  followed on the next line by `FocusedStandaloneChatAppearance`, and `Identity` by `ChatIdentity`.
  The second name says nothing when the property's type already names it (`identity: ChatIdentity`),
  and when it does say something (`Focused` out of Focused, Split or Immersive) it says it as a
  type name.
- **What starts open is the viewer's guess.** A host cannot say "the identity and the brand start
  open, an agent's instructions start folded"; the visualizer that already names labels and icons
  has no way to say it either. Today an inspector's element values all start shut, and with
  `polish-visual-values` every deep element value in a group starts folded too.

This change is stacked on `polish-visual-values` (nx-lang/nx #106), which it builds on.

## What Changes

- **An element value's kind reads on its property's line, and only what the type leaves open.** An
  unfolded element value reads its property's label, then its kind, on one header line that carries
  the value's chevron and menu, and its fields start under it. The kind reads as a quiet chip, and
  only when the property's type leaves it open: nothing when the element is the record the type
  names (`Identity`, not `Identity` and `ChatIdentity`), the kind when the type is a base or a union
  of several (`Standalone appearance` · `Focused`). The line reading of a short value already follows
  this rule; the unfolded reading now does too.
- **Kinds read as words, and a visualizer can name them.** `ElementVisualizer` gains `label`, the
  name a viewer shows for the kind, such as `"Focused"` for `FocusedStandaloneChatAppearance`.
  Without it a kind reads in words by the rule that names properties (`Focused standalone chat
  appearance`), as `polish-visual-values` reads cases. Kinds keep their written name where code is
  shown: the hover card, Source, and a group read as written.
- **A visualizer chooses what starts open.** `ElementVisualizer` and `PropertyVisualizer` gain
  `open:boolean`: `true` starts an element value (of that kind, or in that property) open, `false`
  starts it folded. A property's choice wins over its kind's. Unset, the viewer's own rule applies.
  This is the starting reading only: a host's `folded` and the reader's folds win.
- **An inspector's open element values are fold state.** Today which element values in an inspector
  are open is private to the element, so a host cannot keep it across a reload or a switch to Source
  and back. They join `folded`: an element value that starts open and is folded is listed there, and
  one that starts folded and is open is listed under a new `opened` list beside it, both reported by
  `nx-fold`.
- **The source tree carries the new hints.** A resolved visualizer carries `label` and `open` for an
  element, and `open` for each property.

## Non-goals

- Reading `let root(): T = { <T …/> }` as if it were a root element. ReachMe now writes the root
  element; other hosts can do the same.
- A visualizer-declared summary for a folded value, or labels for cases (still in
  `polish-visual-values`' non-goals).
- Adding list items from Visual.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `visualizer-library`: `ElementVisualizer` gains `label` and `open`; `PropertyVisualizer` gains
  `open`.
- `source-tree`: resolved visualizers carry `label` and `open`.
- `viewer`: an unfolded element value's header line; kinds in words or by their label; starting
  folds from visualizers; inspector element values in the fold state.

## Impact

- `crates/nx-program/src/std/visualizer/visualizer.nx` and its docs page.
- `crates/nx-language-service` (`source_tree.rs` visualizer resolution) and tests; the protocol types
  in `packages/language-protocol` and the bindings that pass the tree through.
- `packages/viewer`: `source.ts` (nested value header, kind words, starting folds), `index.ts` (fold
  state with `opened`, `nx-fold`), `labels.ts`, README, tests.
- Hosts: ReachMe's chat link editor gets the header line and kind words with no change; it sets
  labels and `open` in its visualizer module in a follow-up ReachMe change after an NX release. A host
  that saved `folded` from an earlier release keeps working: a missing `opened` reads as none.
