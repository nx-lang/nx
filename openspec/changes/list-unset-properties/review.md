# Review: list-unset-properties

## Scope
**Reviewed code:** the branch diff against `main`, by an independent reviewer that did not build it. It read the code and
did not run it. Every finding was checked against the code before it was fixed.

## Findings

### 🔴 Fixed - RF1 The list kept another popover's keys and clicks
An editor, a menu or named values opened with no press before them left the list open behind them. Each now closes it.

### 🔴 Fixed - RF2 The mark pushed a `let`'s named-values button to the row's end
The button goes before the mark, after the row's kind or title.

### 🟡 Fixed - RF3 The field being added outlived a refused edit and `editable` turned off
A new tree or a reading that only reads drops it, unless it is still being edited.

### 🟡 Fixed - RF4 What was open stood away from its anchor as the field went
The popover, the menu and the insets are placed again.

### 🟡 Fixed - RF5 State outlived the element leaving the page
The field, the list, the named values, the menu and a held button all go with it.

### 🟡 Fixed - RF6 A press that never says it ended kept the empty field
A press of another button, or with Ctrl, does not count, and the pointer moving with no button down or the window
losing the focus ends one.

### 🟡 Fixed - RF7 Counting what an element does not set read the whole tree
It reads the element's own children, and does not work out how each property edits.

### 🟡 Fixed - RF8 The mark showed for an element `+` did not list
One lookup now answers both. An outer value's named-values button hides with its menu under an inner one.

### 🟡 Fixed - RF9 Tab left the reading from the mark of a row with a hidden pin
The pin shows while it is a stop for Tab.

### 🟢 Fixed - RF10 The list's name, its autocompletion and its rows' state were not exposed

### 🟢 Fixed - RF11 Stale notes in the README and the visual test cases

### 🟢 Fixed - RF12 The filter's test passed with every row hidden

### 🔴 Fixed - RF13 Named values and a menu stayed open across a reconnect
Found while verifying RF5; both close as the element leaves the page.
