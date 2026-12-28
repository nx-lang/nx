## Why

`50%` means different things in two places that look the same. In PortableUI, `<CanvasPoint x=50% />` is
half the canvas, because `x` is a union with a `percent` case. `<Offset x=50% />` is 0.5 units, because
`x` is a plain number and NX reads `%` as hundredths at any floating-point type. Nothing reports the
second, though nobody writes it on purpose. The same rule accepts `<CanvasLength.percent value=50% />`
and stores half a percent.

A number type should take `%` only when its author says what a percentage of it is, as it already must
for `px` and `s`.

## What Changes

- **BREAKING** A floating-point type takes `%` only if its `units` list it. A fraction says so:

  ```nx
  export type Opacity = float64 where in 0.0..=1.0 units { %=0.01 }
  type TaxRate = float64 units { %=0.01 }

  <Box opacity=50% />          // 0.5
  <TaxBracket rate=22% />      // 0.22
  <Offset x=50% />             // error: `x` takes no percentage
  ```

- **BREAKING** `let half = 50%` is an error that asks for a type, as `let gap = 12px` is. So is a `%` in
  a sum or a comparison with a number whose type doesn't list it: `{n + 10%}`, `{n > 50%}`.
- `%` still scales beside `*` and `/`: `{total * 8.25%}`, `{price * (1 - 20%)}`.
- **BREAKING** It doesn't scale where the expected type gives `%` another meaning. `x={part * 100%}` at a
  `CanvasPoint` is an error; today it is silently `part` units, not a percentage. For half of a size,
  write `width={size * 0.5}` there.
- **BREAKING** On a number type, `%` needs a factor. `type TaxRate = float64 units { % }` would store 8
  for `8%`, so NX asks for `%=0.01` or `%=1`. A union case, such as `percent { … } units { % }`, needs none.
- `@nx/design`, `@nx/color`, `@nx/graphics` and `@nx/math` declare `%` where a percentage makes sense:
  opacity, line height, color channels and amounts, gradient stops, and the position in `lerp`. What
  people write there doesn't change.

## Non-goals

- A percentage type of its own, whose values stay percentages through variables and arithmetic.
- Checking dimensions. A `TaxRate` is still accepted where an `Opacity` is expected.
- A public `Fraction` type in the standard library. See design, "Next".

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `unit-literals`: where `%` is accepted, alone and beside operators, and its factor on a number type.
- `implicit-union-cases`: an expression that scales by a percentage is not a plain value where the union lists `%`.
- `color-library`, `design-tokens`, `graphics-library`, `math-library`: which types declare `%`.
- `viewer`: the number editor offers `%` only where the type lists it.

## Impact

The type checker (`crates/nx-types`), the `units` clause check, four standard library modules, the
viewer's unit list (`packages/viewer/src/edit.ts`), one conformance program, a playground example, and the website's types,
expressions, design and style guide pages. The syntax, the IR format, both runtimes and generated code don't
change.

A program that uses `%` at a plain number has to add `units { %=0.01 }` to the type, or write the decimal.
PortableUI's NX, its open pull request 7 included, uses `%` only at unions, so nothing there changes.
