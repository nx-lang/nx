## Why

`width=50%` and `width=auto` now work where a `Length` is expected, but `width=120` doesn't. Neither
does `width={size * 2}`, since a computed number can't take a suffix. The same is true of every union
with one everyday case: a paint is almost always one color, and has to be written
`fill=<Paint.color color=#f00 />`. PortableUI's canvas needs both `x=100` and `x=50%`.

## What Changes

- A union can mark one case `implicit`:

  ```nx
  export type Length =
    | auto
    | implicit px { value: float64 } units { px  in=96 }
    | percent { value: float64 } units { % }
  ```

  Where a `Length` is expected, a number is then `Length.px` with that number:

  ```nx
  <Card width=120 />               // <Length.px value=120 />
  <Card width={size * 2} />        // <Length.px value={size * 2} />
  <Card width={if wide {n} else {50%}} />
  <Grid columns={80 1fr 2fr} />
  ```

- It works for any type the case's field has, not only numbers: `fill=#f00`, `fill={theme.accent}`,
  `image="logo.png"`.
- `Paint.color` in `@nx/graphics` becomes implicit, so `fill=#f00` works there.
- Hover, the source tree and Visual understand it: `width=120` opens the number editor, and
  `fill=#f00` the color picker.

No program that is accepted today changes its meaning, because every use this adds is a type error
now. Two kinds of program become errors:

- A value of a union with an implicit case, `Paint` included, whose declaration has no type annotation
  and is in another module or later in the file. The checker doesn't know its type there, so it can't
  tell whether to convert it, and asks for the annotation.
- A default that reads a sibling field of the wrong type, which goes unnoticed today.

Nothing after the type checker sees the difference: `width=120` and
`<Length.px value=120 />` give the same IR, runtime value, JSON and generated code.

## Non-goals

- Untagged unions, such as `type Length = float64 | auto`. A value still knows its case.
- Several implicit cases in one union, or going through two implicit cases in one step.
- Conversions beside operators. `{width == 120}` stays an error, and `{width == 120px}` works.
- Plain numbers in host data. JSON for a `Length` is still `{"$type": "Length.px", "value": 120}`.
- Token suggestions for a plain value in Visual. See design, "Next".
- Element text, as in `<Button>Save</Button>` with a `Label` union. See design, "Next".

## Capabilities

### New Capabilities

- `implicit-union-cases`: the `implicit` modifier, which values it applies to and where, and its
  diagnostics.

### Modified Capabilities

- `discriminated-unions`: the declaration syntax takes `implicit`.
- `unit-literals`: a suffix no case lists can be one that the implicit case's own field accepts.
- `graphics-library`: `Paint.color` is implicit.
- `source-tree`: a value read as the implicit case, and which case is implicit, are described.
- `viewer`: such a value is edited as what was written.
- `editor-syntax-highlighting`: `implicit` is scoped as a keyword.

## Impact

Grammar and validation (`crates/nx-syntax`), HIR (`nx-hir`), type checker (`nx-types`), interface
metadata for imported unions (`nx-program`), `std/graphics/graphics.nx`, the language service and
protocol, the viewer, the TextMate grammar, and the website's types, graphics and style guide pages.
The IR format, both runtimes and generated code are untouched.
