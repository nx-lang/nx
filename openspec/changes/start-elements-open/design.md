## Context

Three things opened by three rules: a row's inspector by the selection or a pin, an element value by its
own private state, a group inside a value by its fold. A reader sees one kind of thing, an element with a
chevron.

## Decisions

- **One state.** `folded` holds every element that folds, values included, so a host restores them all.
  `foldPlan` computes the defaults from the tree alone.
- **Opening by selection is drawn, not stored.** An element of a collapsed kind stays in `folded` while the
  selection opens it. Moving on closes it with nothing to undo, and a host hears no `nx-fold` for reading.
  An item its chevron opened leaves `folded`, which is why it stays open.
- **`collapsed` is one setting on the kind**, not on a property or a place. Every list of questions wants the
  same, and a per-property override can come when a case needs it.
- **"Fits on its line" is counted, not measured**: one to four simple values, a string of up to 24 characters.
  Measuring would refold values as the pane is dragged and give a host different defaults by width.
- **Items of a row's content keep their one line and pins.** A row's children are a layer list, which reads
  by its shape; opening each would lose it.

## Risks

- A long document of large elements opens long. `collapsed=true` on the kind, or `collapseAll()`, answers it.
