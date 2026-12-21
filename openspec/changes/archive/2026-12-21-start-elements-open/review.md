# Review: start-elements-open

## Scope
**Reviewed code:** the branch diff against `main`, by an independent reviewer that did not build it. It read the code and
did not run it. Every finding was checked against the code before it was fixed; the fixed bugs have tests, but for RF11.

## Findings

### 🔴 Fixed - RF1 A property selected in a folded row stayed hidden
A row that starts open folds its properties too, so selecting one unfolds it.

### 🔴 Fixed - RF2 Collapse all forgot what closed inspectors hold
It folds every element value a closed inspector holds, and so does Alt+click.

### 🔴 Fixed - RF3 A host's selection under a fold fired `nx-select`
The reading drawn on the way to a selection no longer selects what hides it.

### 🔴 Fixed - RF4 `collapsed=true` did nothing to what a row holds
A row of a collapsed kind folds its children until the selection is in it. It keeps its pin.

### 🔴 Fixed - RF5 The header of a collapsed element value did not open it
A click on it selects the element, not its property.

### 🔴 Fixed - RF6 An item stayed open as another value was edited
The reading is drawn again when the edited value's selection closes an item.

### 🔴 Fixed - RF7 A tree after folds the host set was folded further
Each tree is an edit of the last, and a document has a viewer of its own, whose first tree folds exactly those. A moved item's folds no longer look new. Not changed: keys absent from a tree stay in `folded`, so a
syntax error for a moment loses no fold.

### 🟡 Fixed - RF8 Closing the selected item by its chevron fired `nx-fold`
### 🟡 Fixed - RF9 Expand all dropped an entry that could not be taken
### 🟡 Fixed - RF10 The arrows skipped an item of another kind
They stop at each element of the list, and go on from it. The rest of the finding, that Down enters an item's own rows, does not happen: the
arrows do not walk inside an inspector.

### 🟡 Fixed - RF11 Focus was lost, and an item closed by hand stayed closed, in rare cases
### 🟡 Fixed - RF12 A row named by its title hid the text it holds
It starts open. A short item with `collapsed=false` still starts folded to a line that shows all it sets; the spec now says so.

### 🟢 Fixed - RF13 The spec, README and website said more or less than the code
Left and Right now fold an element value too.

### 🟡 Fixed - RF14 Tests that no longer tested what they said
The short expression, the invalid entry and the item folded apart from its inspector are tested again.

### 🟢 Fixed - RF15 Work done twice for each drawing

## Second pass
The same reviewer read the fixes. It confirmed most of them and found ten more problems, some brought in by the fixes. All
are fixed. Those that belong to a finding above are described there.

### 🔴 Fixed - RF16 The first fix for RF7 went wrong both ways
Folds equal to the last ones were not seen as set, and folds set on a tree already drawn kept later elements from starting
folded. The second fix, for which clearing `tree` started another document, was wrong too (RF22).

### 🟡 Fixed - RF17 Opening one item reopened the selected item the reader had closed
### 🟡 Fixed - RF18 A selected element value had no highlight, and Left and Right did not fold it
### 🟡 Fixed - RF19 An item stayed open as a swatch, a named value or its row's own value opened for editing
### 🟢 Fixed - RF20 An `id` that is not a string counted as shown on the row

## Third pass
The reviewer confirmed all ten fixed, found the change ready to merge, and reported one more small problem.

### 🟢 Fixed - RF21 Collapse all and Expand all with no tree reported the last document's folds

## After the review
### 🔴 Fixed - RF22 An added question started open in ReachMe and the playground
Found while checking the hosts, not by the reviewer. Both clear `tree` for every update, so each edit counted as another
document. The reviewer then showed that nothing a host sets tells the two apart safely. Both hosts already make a viewer
for each document, so that is now the rule, and the guess is gone. A test updates as the hosts do.

### ⚪ Not changed - RF23 A question added in Source starts open where the host removes the viewer meanwhile
Once the reader has folded anything, a host such as ReachMe hands a new viewer the folds alone, which do not say what is new.
Keeping what the reader opened as well as what they folded would fix it, and is left for later.

## Final pass
The reviewer judged RF23 fit to leave, and found two more bugs. Both are fixed and tested.

### 🟡 Fixed - RF24 The playground showed the last example in the new viewer for a moment
Its selection carried over too, and could unfold the new example's supporting declarations. A new document now starts with no
tree and no selection.

### 🟡 Fixed - RF25 Something selected inside an item the reader had closed stayed hidden
What was open is now worked out before the selection moves. The reviewer checked this and found it still failed for a
row whose inspector is pinned, whose children also did not follow the selection. Inspectors and children are now told apart.

### 🟡 Fixed - RF26 An item closed by hand opened again, or stayed closed, at the wrong times
Selecting a property already shown in it opened it; editing a value elsewhere did not end its being closed. It now stays
closed until the selection leaves it or goes to something it hides, and editing selects as a click does. The item that takes
a deleted one's place opens too, and clicking the title of a closed value opens it only while the selection is in it.

### ⚪ Not changed - RF27 A row that takes the selection as it folds shows its inspector only at the second click
Folding a row over a selected child selects the row with its inspector closed. So it was before this change.

### ⚪ Not changed - RF28 Two rare cases of a row of a collapsed kind that has children
Selecting something hidden in its inspector, from Source, also opens the children the reader had closed. And Collapse all
leaves such a row open when it is selected and nothing around it folds.
