## Decisions

- **One field, for the property being added.** The dashed field stays as what a value is typed into, so
  every editor, named value and scrub works on it as before. The viewer keeps the one property being
  added, not a set of elements showing all.
- **A field left empty is taken out of the page, not drawn away.** Drawing again would replace what the
  pointer is pressing, and the click that left the field would be lost. It also waits for the press to end.
- **No switch to show everything.** The list gives the same facts with docs and choices, in less room.
- **The menu's column is measured.** Element values nest with padding on their right, so a fixed offset
  steps in at each level.

- **The room between rows is resolved by a hit test, not by taller rows.** Padding rows instead would make
  their highlights touch. The viewer looks a few pixels up and down for the nearest line, and that line
  shows its buttons as it does under the pointer.

## Risks

- The mark is out of sight until the pointer or the selection is there. A touch reader selects the element
  first.
