## Why

A percentage or a unit has no literal in NX. `<Length.percent value=50 />` is a long way to write
`50%`, a duration of `1500` does not say what it counts, and `alpha=0.5` is written where CSS takes
`50%`. Percentage literals were agreed in principle with the wide-gamut color work, which left one
question open (`specs/env-future.md`): `50%` is 0.5 for an opacity and 50 for `Length.percent`, so
its meaning has to be settled by the type it is written at.

## What Changes

- Add suffixed number literals: a number with `%` or letters glued to it, such as `50%`, `1.5s`,
  `-90deg` and `2fr`. They need no braces and no import.
- **The site's type decides what a suffix means**, as it already decides what a bare name means:
  - At a union, the suffix selects the case that lists it. With `px { value: float64 } units { px }`
    and `percent { value: float64 } units { % }`, `width=12px` is `<Length.px value=12 />` and
    `width=50%` is `<Length.percent value=50 />`.
  - At a numeric type that declares units, the suffix scales the number. `type Duration = float64
    where finite && >= 0.0 units { ms s = 1000 }` makes `duration=1.5s` the number 1500.
  - At any other floating-point type, `50%` is 0.5, and other suffixes are errors.
- Add the `units { … }` clause, on a type alias of a numeric type and on a union case that holds one
  number. Each unit has a factor, 1 when left out: `units { ms  s = 1000 }`.
- Beside `*` and `/`, `50%` is 0.5, so `{env.space.m * 50%}` halves a spacing. Beside `+`, `-` and
  comparisons a suffix takes the units of the other operand's type, so `{d + 1s + 50ms}` works.
- Give the standard library units: `Duration` takes `ms` and `s`; `Spacing`, `Radius`,
  `BorderWidth` and `FontSize` take `px`; hues take `deg` and `turn`, in fields and functions. Color
  channels, `alpha` and `Opacity` take percentages with no change; `c.rgb`'s 0 to 255 channels and
  chroma list `%` with their own factors, so that percentages mean what they do in CSS.
- Editors: highlighting, hover showing the value, and Visual number editing that keeps the suffix.
- **BREAKING**: `10%3`, with nothing between, is an error that asks for `10 % 3`. `{10px}` was a
  list of `10` and the variable `px`; it is now one literal.

Nothing after the type checker sees a suffix. `1.5s` and `1500` give the same IR, runtime value,
JSON and generated code, so no runtime changes.

## Non-goals

- A plain number at a union (`width=120` for `Length.px`). It is wanted for the same types, but it
  also covers `fill=#f00` and `padding=20`, so it is a change of its own. See design, "Next".
- Checking dimensions. `Spacing` and `Duration` stay interchangeable numbers.
- `calc()`-style sums of a percentage and a length.
- Writing `"50%"` in JSON. A case is still `{"$type": "Length.percent", "value": 50}`.

## Capabilities

### New Capabilities

- `unit-literals`: suffixed literals, how a site's type gives them meaning, the `units` clause,
  arithmetic, and diagnostics.

### Modified Capabilities

- `unbraced-literal-forms`: a sign may precede a suffixed literal.
- `design-tokens`: the token types declare units.
- `color-library`: hues, `rgb` channels and chroma declare units.
- `color-tooling`: the picker edits channels written as percentages.
- `source-tree`: a suffixed literal and an alias's units are described.
- `source-edits`: a number is set with a suffix.
- `viewer`: the number editor keeps the suffix.
- `editor-syntax-highlighting`: suffixes and the `units` clause are scoped.

## Impact

Grammar and validation (`crates/nx-syntax`), HIR (`nx-hir`), type checker (`nx-types`), IR builder
(`nx-codegen`, for literals that become a case), interface metadata for imported aliases
(`nx-program`), `std/design/types.nx` and `std/color/color.nx`, the language service and protocol,
the viewer, the TextMate grammar, and the website's types, expressions, design and color pages. The
IR format and both runtimes are untouched.
