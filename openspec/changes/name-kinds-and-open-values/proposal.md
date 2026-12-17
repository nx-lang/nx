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
  unfolded element value in an inspector reads one header line: its chevron, the property's label,
  then, in the value column, its icon and a kind chip, and its menu; its fields start under it. The
  chip reads only when the property's type leaves the kind open: none when the element is the record
  the type names (`Identity`, not `Identity` and then `ChatIdentity`), the kind when the type is an
  abstract base (`Standalone appearance` · `Focused`), the case when the type is a union
  (`Background` · `Color`). The same rule now governs every place an element value reads on its
  property's row or field: on its line, folded, summed up, or as a group in the group reading.
- **Kinds read as words, and a visualizer can name them.** `ElementVisualizer` gains `label`, the
  name a viewer shows for the kind, such as `"Focused"` for `FocusedStandaloneChatAppearance`.
  Without it a kind reads in words by the rule `polish-visual-values` gives cases
  (`Welcome initial experience`, a case-qualified kind as its case: `Carry on`), which keeps names
  such as `NPSQuestion` as written. Rows, group headers, inspector fields and summaries all read
  kinds this way; the hover card and Source keep the written name. A `label` names that kind alone:
  derived kinds do not inherit it.
- **A visualizer chooses what starts open.** `ElementVisualizer` and `PropertyVisualizer` gain
  `open:boolean`: `true` starts an element value (of that kind, or in that property) open, `false`
  starts it folded. A property's choice wins over its kind's; unset, the viewer's own rule applies.
  Like the viewer's own rule, this sets the defaults only: once the host or the reader sets the
  folds, `folded` says exactly what is folded. `open` does not change a short value that reads on its
  field's line (`inline=false` keeps a value off its line), and has no effect on a list or a scalar.
- **An inspector's element values are fold state.** Today which element values in an inspector are
  open is private to the element, so a host cannot keep it across a reload or a switch to Source and
  back, and a selection opens values without telling the host. An inspector element value that does
  not read on its field's line becomes a fold unit keyed by its element, as a deep value in the group
  reading already is: listed in `folded` while shut, covered by `collapseAll` and `expandAll`, and
  reported by `nx-fold`. There is no new property; `folded` stays exhaustive.
- **The source tree carries the new hints.** A resolved visualizer carries `label` and `open` for an
  element, and `open` for each property.

## Non-goals

- Reading `let root(): T = { <T …/> }` as if it were a root element. ReachMe now writes the root
  element; other hosts can do the same.
- A visualizer-declared summary for a folded value, or labels for cases (still in
  `polish-visual-values`' non-goals). A case-qualified kind (`<Paint.color …/>`) cannot be labelled:
  a visualizer cannot target a union or its cases. An element function (`let <Name … />`) takes no
  `label` or `open` either; its value reads its name in words.
- Starting folds for list items or composition rows: `open` applies to a property's single element
  value.
- Adding list items from Visual.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `visualizer-library`: `ElementVisualizer` gains `label` and `open`; `PropertyVisualizer` gains
  `open`.
- `visualizer-declarations`: `label` on an element visualizer is not inherited.
- `source-tree`: resolved visualizers carry `label` and `open`.
- `viewer`: an element value's header line; when a kind reads and how (its label or words); starting
  folds from visualizers; inspector element values in the fold state. Several requirements
  `polish-visual-values` adds are modified here, so this change applies after it.

## Impact

- `crates/nx-program/src/std/visualizer/visualizer.nx` and its docs page.
- `crates/nx-language-service` (`source_tree.rs` visualizer resolution) and tests; the protocol types
  in `packages/language-protocol` and the bindings that pass the tree through.
- `packages/viewer`: `source.ts` (header line, kind words, which kind reads, starting folds),
  `index.ts` (inspector values in `folded`, defaults, selection, layout pass), `labels.ts`, README,
  tests, playground browser scripts.
- Hosts: ReachMe's chat link editor gets the header line and kind words with no change; it sets
  labels and `open` in its visualizer module in a follow-up ReachMe change after an NX release. A host
  that saved `folded` from an earlier release sees inspector element values open once (they were
  not in the list); NX has no compatibility promise yet, and the next fold the reader makes saves
  them.
