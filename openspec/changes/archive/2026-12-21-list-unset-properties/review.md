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

### 🔴 Fixed - RF14 In a narrow pane a folded row's buttons, or a question's menu, ran past the highlight
The title, then the id and the summary, are cut before them.

### 🔴 Fixed - RF15 An open item's text ran under its menu in a narrow pane
Its header keeps the menu's room, and a name or an id too long for the rest breaks inside.

### 🟡 Fixed - RF16 The mark floated mid-row on a row with no pin

### 🟡 Fixed - RF17 A header that starts past the column's end took a margin without its width

### 🟡 Fixed - RF18 The buttons waited for a dragged divider to settle
They follow the pane's width on each frame.

### 🟡 Fixed - RF19 The menu's tests missed shared lines, open and folded items, other rows' buttons and resizing

### 🟢 No code change - RF20 An item among others inside a `let`'s braces keeps its menu at the end of their line
It shares that line, as before this change; the requirement now says it is about items on lines of their own.

### 🟡 Fixed - RF21 A folded question's id was cut while its title still had room
Found while verifying RF14, with a long name that still pushed the menu out: the title gives way first, then the id
and the summary, then the name.

### 🟡 Fixed - RF22 A folded item was measured without its menu's room

### 🟡 Fixed - RF23 The narrow-pane check passed with the menu outside the highlight
It now checks every folded item's menu at 360 pixels, and a unit test covers the arithmetic.

### 🔴 Fixed - RF24 Moving along a one-line item to its menu lit up a neighbor or what holds the list
The item has its whole line, past its text too.

### 🔴 Fixed - RF25 What keeps a narrow row under the pointer covered the lines under it, and showed read-only
It is there only while the row is under the pointer, along its first line, where the reading is editable.

### 🔴 Fixed - RF26 A one-line item's highlight ended at its text, with its menu outside

### 🔴 Fixed - RF27 A row's menu went out of sight with the pointer on an element in its value
Only a row or an item with a menu of its own puts it out of sight.

### 🟡 Fixed - RF28 A field's own line gave its label's room to the rows around it

### 🟡 Fixed - RF29 Looking for the nearest line took sixteen hit tests on each move
It takes two, and more only between two lines.

### 🟡 Fixed - RF30 Tests missed shared lines, the way to a menu, a list's groups and the empty room beside rows

### 🟢 Fixed - RF31 The column went stale as an open field widened its group

### 🟢 Fixed - RF32 The README still put the menu and the named values where they were

### 🟢 Not a problem - RF33 A drag was said to leave the item it started on highlighted
Starting one already clears it.

### 🟡 Fixed - RF34 A group widened by an open field stayed wide once the field was shorter again
Found while verifying RF31, with two smaller points: the way to a menu reached into the next line, and a reading taken
off the page was still held.

### 🟡 Fixed - RF35 The boxes of nested fields ended short of those around them, so `⋯` stood in, on or past them
Found by trying it. All end at one place, with the buttons in a column of their own past them.

### 🔴 Fixed - RF36 Boxes in an element inside another still ended short of those around them
A row in another took its indentation off its width twice. It now runs to where the outer one ends, measured from where
it starts, so rows in a match's arms, an `if` on one line and text line up too.

### 🟡 Fixed - RF37 A folded element value's named-values button stood across the edge of its box
It stands inside the box, with room kept for it.

### 🟡 Fixed - RF38 The browser check had no nested elements or element values open, and passed with no boxes
Its first fix looked for named-values buttons where there were none; it now needs to find some, and rows in an `if` are
checked as well.

### 🟢 Fixed - RF39 Fitting the column read and wrote the page's layout by turns, and rounded where menus go

### 🟢 Left as is - RF40 Text after an element on the same line starts at the pane's edge
As in `if show { <Badge /> }`: a row takes the rest of its line, as it did before this change to within a few characters.
