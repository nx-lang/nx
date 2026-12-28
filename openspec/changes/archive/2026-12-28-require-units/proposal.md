## Why

`duration=250` doesn't say whether that is milliseconds or seconds. NX takes a plain number at a type with
units as the stored number, so the reader has to look up the type, and a writer who guesses wrong gets a
value 1000 times too small, with nothing reported. The author of `Duration` listed `ms` and `s` because the
number means nothing without one.

`Percentage` already warns about this. Unions already have it right: `width=120` is a `Length` only where the
union marks a case `implicit`. The other types should work the same way.

## What Changes

- **BREAKING** A number written where a type lists units needs one of them. Without one it is an error,
  `missing-unit`, that shows what to write:

  ```nx
  type Duration = float64 units { ms  s=1000 }

  <Fade duration=250ms />
  <Fade duration=250 />        // error: write `250ms` (the same value) or `250s`
  <Fade duration=0 />          // 0 needs no unit
  <Fade duration={base * 2} /> // a calculated value needs none
  ```

- A type whose plain numbers are just as clear says so with `optional`:

  ```nx
  type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }

  <Box opacity=50% />
  <Box opacity=0.5 />
  ```

- **BREAKING** `Percentage` follows the general rule. `discount=0.2` becomes an error, and the warning made for
  it, `percentage-without-unit`, is removed.
- **BREAKING** In `@nx/design`, `Duration`, `Spacing`, `Radius`, `BorderWidth` and `FontSize` need their unit:
  `padding=12px`. So do the properties of `@nx/graphics` that have those types: a stroke's `width`, `fontSize`,
  `rx` and `ry`.
- Opacity, line height, gradient stops, everything in `@nx/color`, and the position in `lerp` are `optional`.
  Nothing written there changes.
- Visual writes the unit when it fills in a number at such a type.

## Non-goals

- Units as part of a type. A `Duration` is still a `float64`, so a value read by name, a calculated value and a
  value from the host are never checked.
- Numbers in calculations and comparisons, such as `{gap + 4}` or `{elapsed > 250}`. See the design's open
  questions.
- Printing evaluated values with units.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `unit-literals`: a written number needs a unit unless the type's units are `optional`.
- `language-prelude`: `Percentage` without a warning of its own.
- `design-tokens`, `color-library`, `graphics-library`, `math-library`: which types are `optional`.
- `source-tree`: says where a unit is needed.
- `viewer`: the number editor writes one.
- `editor-syntax-highlighting`: `optional`.
- `source-edits`, `value-suggestions`, `environment-values`: examples only.

## Impact

The grammar, the type checker (`crates/nx-types/src/infer/units.rs`), the source tree and its protocol, the viewer's
number editor, the prelude, four standard libraries, the conformance corpus, examples, and the website's types, design,
graphics, tokens and style guide pages. The IR format and both runtimes don't change.

A program has to add a unit to each number it writes at such a type. In this repository that is mostly `@nx/design`'s own
scales, the graphics examples and the playground. PortableUI does too when it moves to the release that has this: about 20 lines
with a duration, `duration=500ms`, and 14 radii and text sizes in its two themes, `radius.md=10px`. ReachMe uses a release from before units.
