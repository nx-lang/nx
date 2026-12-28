## Why

A point is written `<Point x=10 y=20 />`, so three points of a line take three lines, and a gradient's stops
repeat `offset` and `color` each time. Small records like these have an order that everyone knows, and most
languages write them as `(10, 20)` or `Point(10, 20)`.

NX rejects `User("Bob", 42)` on purpose: it would make the order of every record's fields part of how it is
used. This change lets the author of a type say that its order is meant to be used.

## What Changes

- **A record or a union case can be declared with parentheses.** Its fields are written as a function's
  parameters are:

  ```nx
  export type Point = (x: float64, y: float64)

  export type Transform =
    | translate(x: float64 = 0, y: float64 = 0)
    | rotate(degrees: float64)
  ```

- **It can be constructed by name, in braces, anywhere:** `{Point(10, 20)}`, `{Transform.rotate(45)}`.
- **Where a `Point` is expected, the name can be left out:**

  ```nx
  let start: Point = (10, 20)
  <Polyline points={(0, 80) (25, 45) (50, 60)} />
  <Line from=(0, 0) to=({width}, 20) />
  ```

- **Where a union is expected, a case needs only its own name:** `transform={translate(10, 5) rotate(45)}` and
  `transform=rotate(45)`. The name of the case is never left out.
- **Element syntax keeps working** for these types, and all the forms give the same value, JSON and generated
  code. Types declared with `{ }` keep their rule: `User("Bob", 42)` stays an error.
- **Standard libraries:** `Point`, `Size` and `Rect` in `@nx/geometry`, `Easing` in `@nx/design`, `GradientStop`
  and the cases of
  `Transform` in `@nx/graphics`, and `HttpParam` in `@nx/agent` are declared this way. `Shadow` and the others are not.
- **Functions:** an argument that doesn't fit is reported at the argument, by its parameter's name, and a repeated
  parameter name is an error. Both already hold for elements.
- **Editors:** Visual shows and edits `(0, #f00)` as it does `<GradientStop offset=0 color=#f00 />`, with the
  names of the fields. Hover on a value says which field it is.

No program that is accepted today changes its meaning. One is refused that was accepted by mistake: a paren-style function
with two parameters of the same name.

## Non-goals

- **Tuples.** `(10, 20)` has no type of its own, so `let p = (10, 20)` is an error and there is no type
  `(float64, float64)`.
- **Taking a value apart**, as in `let (x, y) = p` or a pattern `(0, 0) =>`.
- **Names beside values**, as in `Point(x: 10, y: 20)`. Element syntax is the form with names.
- **Actions and emitted actions**, **records with type parameters** and **record keys**. See design, "Next".
- **Where `%` is allowed.** That is a change of its own. Here each value is read by its field, whatever
  the rule for `%` is.

## Capabilities

### New Capabilities

- `positional-records`: the declaration, the two forms of construction, what the expected type decides, and the
  diagnostics.

### Modified Capabilities

- `function-parameters`: errors in a call name the parameter, and a parameter's name is used once.
- `source-analysis-pipeline`: `record-construction-requires-element` is for records declared with `{ }`.
- `discriminated-unions`: a case can be declared with parentheses and constructed by position.
- `unbraced-literal-forms`: `(10, 20)` and `rotate(45)` need no braces around them.
- `braced-value-sequences`: `(10, 20)` is an item of a list.
- `implicit-union-cases`: `(10, 20)` at a union is read at its implicit case's field.
- `geometry-library`, `design-tokens`, `graphics-library`, `agent-library`: which types are declared this way.
- `record-type-inheritance`, `record-type-parameters`, `type-keys`: what a declaration with parentheses can't have.
- `source-tree`, `source-edits`, `viewer`: such a value is an element with its properties.
- `editor-language-service`, `editor-syntax-highlighting`: hover, completion and scopes.

## Impact

Grammar and validation (`crates/nx-syntax`), HIR (`nx-hir`), type checker (`nx-types`), interface metadata
(`nx-program`), four standard libraries, the language service and protocol, the viewer, the TextMate
grammar and the website. The IR format, both runtimes and the shape of generated types are untouched.
PortableUI's own types can move over after the next release.
