## Why

A union's case read in the Visual view as its written name and nothing more, so a reader choosing
between `business` and `person`, or `standalone` and `embedded`, had to hover to learn what each
meant. A case's doc comment is written for someone reading the type, a full sentence that often
repeats the name; the reader of a config needs a few words saying what the name does not. And a
case edited in one of two pickers, a row of buttons or a list, though both opened as a popover, so
the second pattern cost a second look without saving a click. This change was built and tuned
interactively against ReachMe chat links in the playground, then written down.

## What Changes

- A union can have a visualizer: `UnionVisualizer`, holding `CaseVisualizer`s that give a case a
  short `description`, as `<CaseVisualizer case=person description="round mark" />`. `case` is checked against the
  union's cases. Descriptions merge across visualizer declarations by case, a later one winning.
- The language service carries a union's descriptions in its source tree visualizer, as `cases`, in the
  union's case order.
- A case value reads as its bare name, as written, in the prose font, with no chip. On a property's
  line its description follows, quieter, cut short where the line ends; lines and summaries show none.
- Every case opens one picker: a list of the union's cases, each name over its description, or its doc's
  first paragraph where it has no description, in the prose font. Five cases or fewer list with the filter
  out of sight; typing still filters.
- **BREAKING** `segmented` is no longer a `ValueEditor` case: `editor=segmented` is now an error, and
  a visualizer declaration with an error never applies. Hosts drop it when they take this release.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `visualizer-library`: `UnionVisualizer` and `CaseVisualizer`; `ValueEditor` loses `segmented`.
- `visualizer-declarations`: a union takes a `UnionVisualizer`; case visualizers merge by case.
- `source-tree`: a union's visualizer carries its cases' descriptions; `editor.kind` loses `segmented`.
- `viewer`: cases read as their names with their descriptions; one list picker for every case.
- `playground`: the visual test example's case is hinted as a dropdown.
- `fiddle-nx-catalog-visualizers`: the catalog no longer hints segmented editors.

## Impact

- `crates/nx-program/src/std/visualizer/visualizer.nx`: `UnionVisualizer`, `CaseVisualizer`,
  `ValueEditor` without `segmented`.
- `crates/nx-hir`, `crates/nx-types`, `crates/nx-program`: a union's visualizer record, its checks,
  and reading `CaseVisualizer`s.
- `crates/nx-language-service`: descriptions resolved and carried as `SourceVisualizer.cases`.
- `packages/language-protocol`: `SourceCaseVisualizer`, `SourceVisualizer.cases`, `SourceValueEditor`.
- `packages/viewer`: case values, descriptions, the one picker.
- The website's visualizer docs, the viewer and protocol READMEs.
- ReachMe and the DrawnUI fiddle catalog drop their `editor=segmented` attributes when they move to
  this release; ReachMe adds descriptions for its identity kinds and link types then.
