# Review: start-elements-open

## Scope
**Reviewed code:** the branch diff against `main`, by an independent reviewer that did not build it. It read the code and
did not run it. Every finding was checked against the code before it was fixed; the fixed bugs have tests, but for RF11.

## Findings

### 🔴 Fixed - RF1 A property selected in a folded row stayed hidden
A row that starts open folds its properties too, so selecting one unfolds it.

### 🔴 Fixed - RF2 Collapse all forgot what closed inspectors hold
What is not drawn keeps the fold it had or starts with.

### 🔴 Fixed - RF3 A host's selection under a fold fired `nx-select`
The reading drawn on the way to a selection no longer selects what hides it.

### 🔴 Fixed - RF4 `collapsed=true` did nothing to what a row holds
A row of a collapsed kind folds its children until the selection is in it. It keeps its pin.

### 🔴 Fixed - RF5 The header of a collapsed element value did not open it
A click on it selects the element, not its property.

### 🔴 Fixed - RF6 An item stayed open as another value was edited
The reading is drawn again when the edited value's selection closes an item.

### 🔴 Fixed - RF7 A tree after folds the host set was folded further
It folds exactly those. A moved item's folds no longer look new. Not changed: keys absent from a tree stay in `folded`, so a
syntax error for a moment loses no fold.

### 🟡 Fixed - RF8 Closing the selected item by its chevron fired `nx-fold`
### 🟡 Fixed - RF9 Expand all dropped an entry that could not be taken
### 🟡 Fixed - RF10 The arrows skipped an item of another kind
They stop at each element of the list. The rest of the finding, that Down enters an item's own rows, does not happen: the
arrows do not walk inside an inspector.

### 🟡 Fixed - RF11 Focus was lost, and an item closed by hand stayed closed, in rare cases
### 🟡 Fixed - RF12 A row named by its title hid the text it holds
It starts open. A short item with `collapsed=false` still starts folded to a line that shows all it sets; the spec now says so.

### 🟢 Fixed - RF13 The spec, README and website said more or less than the code
Left and Right now fold an element value too.

### 🟡 Fixed - RF14 Tests that no longer tested what they said
The short expression, the invalid entry and the item folded apart from its inspector are tested again.

### 🟢 Fixed - RF15 Work done twice for each drawing
