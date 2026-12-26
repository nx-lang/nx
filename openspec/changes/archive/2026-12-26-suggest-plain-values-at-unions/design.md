## Decisions

- **The language service matches, not the viewer.** A `fill` keeps its one key, `Paint`, and the list
  holds an entry with that key for each value that fits. The alternative is a second key on the property.
  It avoids repeating the entries, but each client would then combine two lists, and an entry could not
  say that it is left out at one of the keys, which the next point needs. The repetition adds about
  25 KB to the tree of the playground's graphics example, where 74 colors now have two entries.
- **Only what the checker accepts is offered.** At a union with an implicit case, the checker reports a
  value of unknown type, since it can't tell a `Paint` from a color. That is an unannotated value of another
  module, or, inside a `let` or an environment value, an unannotated value declared below it. The first is
  left out for such a union, and the second lists the declarations above it in `self`, the list that already
  keeps a value from being offered inside itself. A `Color` property still offers both.
- **An untyped `let` keeps its union.** `let paint = <Paint.color … />` has the key `Paint` from its value.
  Writing a color there would make `paint` a color, and break what reads it as a paint, so it is offered
  paints only, as before. An entry that fits only through the implicit case is marked `implicit`, and the
  viewer leaves it out as that `let`'s own value. `self` would leave it out of everything inside the `let`.
- **One list, in the usual order.** Paints and colors stand together under each group's label. Splitting
  them would add headings to say what the names and swatches already show.
- **Replace with value follows the field, except for a case.** A number, a string or a boolean written at
  the union can only fill the field, so the preview's kind picks the editor. A bare case name always means a case of
  the union itself. So a name that fits only the field, and previews as a case, has no Replace with value.

## Risks

- A `fill`'s popover is now as long as a color's, about 75 rows with `@nx/design`. It has the same search
  and groups.
