## Why

In an inspector, an element value held by a property cost two lines and two indents: the property's
label on one line, the element's kind on the next, and its fields under the kind. A kind read as
written, `FocusedStandaloneChatAppearance`, even where the property's type already said it, as
`identity` holding a `ChatIdentity`. ReachMe's chat links, which nest appearances, identities and
openings, read as a tower of type names. This change was built and tuned interactively against two
ReachMe chat links in the playground, then written down.

## What Changes

- An element value in an inspector reads on its property's line: the fold chevron hangs left of the
  property's label, and the value column holds the element's icon, a quiet kind chip, and the menu.
  Unfolded, its fields start under the label, one step in, so each level costs one indent.
- The kind reads only where the property's type leaves it open, folded or unfolded: nothing when the
  type (an alias followed) names the element's own declaration, the case alone for a case of the
  union it names, and the kind otherwise, as for an abstract base.
- A kind reads in words, by the rule a property's label is derived with
  (`FocusedStandaloneChatAppearance` reads `Focused standalone chat appearance`), keeping a name
  of three characters or fewer, or with two capitals in a row (`NPSQuestion`), as written. Its hover
  card keeps the written name.
- `ElementVisualizer` gains `label:string`, the name a kind reads by (`label="Focused"`). Unlike the
  other attributes it is not inherited: it applies only from visualizer declarations of the kind
  itself, still merged across modules and host modules. The language service carries it in the
  source tree's visualizer.
- A folded element value always shows an icon, so it reads as an element and not a simple value. An
  unfolded one whose kind the type names shows neither icon nor kind. A title or inline properties
  sit right after the icon, at the same gap.

Not in this change: case chips in words, which values start open, summaries, reference chips.

## Capabilities

### Modified Capabilities

- `viewer`: element values read on their property's line, their kind only where the type leaves it
  open, in words.
- `visualizer-library`: `ElementVisualizer` gains `label`.
- `visualizer-declarations`: a kind's `label` is not inherited.

## Impact

- `crates/nx-program/src/std/visualizer/visualizer.nx`: `label` on `ElementVisualizer`.
- `crates/nx-language-service` (`visualizers.rs`, `source_tree.rs`): `label` resolved from the
  kind's own visualizer declarations and carried in `SourceVisualizer`.
- `packages/language-protocol`: `SourceVisualizer.label`.
- `packages/viewer` (`source.ts`, `labels.ts`, `styles.ts`, `index.ts`): the header line, the kind
  rule, kinds in words, the nested inspector's inset.
- Hosts may add `label`s to their visualizer modules; ReachMe will once a release carries it.
