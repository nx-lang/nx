## Why

The Visual view opened a document closed: every element read as one line until it was selected, so a
reader of a config clicked through it to see what it said. Opening everything instead buries a list of
long items, such as a survey's questions, that a reader works on one at a time. And a type file opened
on a single line saying how many types it held. This change was built and tuned interactively against
ReachMe chat links in the playground, then written down.

## What Changes

- An element starts open, its properties showing under it, unless its kind or its size says otherwise.
- `ElementVisualizer` takes `collapsed?: boolean`, inherited like `icon`. `collapsed=true` starts a kind as
  one line, and the one the selection is in opens while it is, so a reader goes through a list one item at a
  time. Its chevron opens an item without selecting it, and that one stays open, so two can be compared.
- An element value whose line shows all it sets starts folded to that line. A short computed value, such as
  `{env.color.accent}`, now counts as one that fits.
- An item of another element's content stays one line that opens while selected or pinned, as today;
  `collapsed=false` starts it open.
- A run of supporting declarations starts folded only when the document holds something else.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `visualizer-library`: `ElementVisualizer` gains `collapsed`.
- `source-tree`: a declaration's visualizer carries `collapsed`.
- `viewer`: what starts folded; a collapsed kind follows the selection; a row that starts open folds what it
  sets with what it holds.
- `fiddle-nx-visual-view`: a preset opens with the viewer's default folds.

## Impact

- `crates/nx-program/src/std/visualizer/visualizer.nx`, `crates/nx-language-service`: the attribute and its
  resolution.
- `packages/language-protocol`: `SourceVisualizer.collapsed`.
- `packages/viewer`: a new `folds.ts`, the fold state, the row and value drawing.
- The website's visualizer docs and the viewer and protocol READMEs.
- Hosts see `folded` hold element values too. ReachMe sets `collapsed=true` on its flow steps when it
  moves to this release.
