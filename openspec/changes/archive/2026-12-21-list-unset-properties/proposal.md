## Why

Each inspector ended with a line, `Show 3 unset`, for the properties its element does not write. With
elements open by default, that line repeats down the whole reading and takes height from what the
document says. It is also about changing the document, where the rest of the view is about reading it.
What a reader wants there is mostly to learn what can be configured, often to ask an AI for it.

## What Changes

- The `Show N unset` line goes, and with it showing every unset property as a dashed field.
- A quiet `+3` at the end of an element's header line counts what it does not set. It shows only under the
  pointer or in the selected element, and takes no room.
- Clicking it, or pressing `+`, lists the properties with their defaults, choices and docs. Choosing one
  opens its field in the inspector; a field left empty goes away.
- The list opens, to read, where the reading is not editable.
- An element value's `⋯` menu ends its line inside the row's highlight, beside the `+3`, in one column at
  every depth. So do the menus of written rows and of a list's items, whose text ends
  before it; what changes a value, as its choices, stays beside the value. Properties and items that
  share a line keep theirs beside them.
- The little room between two rows belongs to the nearer one, for the highlight, the buttons and a click,
  so crossing from one to the next never lights up what holds them.
- **BREAKING** for hosts that style it: `--nx-viewer-more-color` is gone; the mark uses
  `--nx-viewer-quiet-color`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewer`: how an element shows what it does not set, and where an element value's menu stands.

## Impact

- `packages/viewer`: the row and value headers, the list, the field of a property being added, its README.
- `sites/playground`: the browser checks and the visual test cases' notes.
