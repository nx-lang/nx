## Why

`fill=#2563eb` and `fill={env.color.accent}` are paints now, but Visual offers only named `Paint`s at a
`fill`, so in most drawings it offers nothing. To find the color tokens, a reader has to write the paint
out, `<Paint.color color=… />`, and open the popover of its `color`.

## What Changes

- Where a property or a typed `let` takes a union with an `implicit` case, Visual also offers the named
  values that fit that case's field. A `fill` offers `env.color.accent`, `standardPalette.blue600`, the
  component's own `tint: Color` and the file's colors, beside the named paints. Choosing one writes
  `fill={env.color.accent}`.
- It holds for any such union, not only `Paint`: a `Gap` with `implicit step { value: Spacing }` offers
  the spacing scale. A field typed by a bare number, as `Length.px`, adds nothing, because a bare number
  has no named values today either.
- A name whose type the checker can't know at the place, which it reports there since plain values at a
  union, is not offered at such a union: an unannotated `let` of another file, or one declared below the
  value that would read it.
- **Replace with value** works at such a union for a named number, string or boolean, as it does for a
  color.

## Non-goals

- Going from `auto` or `none` to a typed-in plain value in Visual. That still takes Source.
- Going through two implicit cases, which the type checker doesn't do either.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `value-suggestions`: a value also matches a union whose implicit case's field it fits.
- `source-tree`: a suggestion says when it fits a union through its implicit case.
- `viewer`: named values and Replace with value at a union with an implicit case.

## Impact

- `crates/nx-language-service`: which suggestions match a key.
- `packages/viewer`: Replace with value.
- `sites/playground`: the named-values browser check and a visual test case. The website's tokens tutorial.
