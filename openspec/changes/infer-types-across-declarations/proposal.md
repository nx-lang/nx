## Why

`let red = #f00` has a type: it is a `Color`. NX works that out, but forgets it when `red` is read from
another file, or from a `let` above it, so this is an error:

```nx
// colors.nx
export let red = #f00

// main.nx
import "@nx/graphics"
import "./colors.nx"

let dot = <Circle cx=5 cy=5 r=5 fill={red} />
//                                    ^^^ Nothing says whether this is a `Paint` or a plain value
```

It isn't only about `fill`. Everywhere else NX accepts a value whose type it has lost, whatever the
value is, and functions are worse off than values. All of these were tried on `main`:

| Written | Today |
| --- | --- |
| `let w: int = {title}` above `let title = "hi"`, or with `title` in another file | Accepted. It is wrong, and fails when it runs, if at all. |
| `{"v" + n}` above `let n = 5` | Accepted. It is right, and fails when it runs: "Operator 'add' requires numeric operands". |
| `let a: int = { f() }` above `let f() = { 1 }`, or with `f` in another file | Rejected, though it is right: "expects int, found T0". |
| `<Box kid=<Title/> />` above `let <Title/> = <Text t="x" />`, or with `Title` in another file | Rejected in the same way. |
| `{if s is { on => 1 off => 2 }}` above a `let s` that is a `State` | "unresolved contextual name cannot be emitted" |
| `n * fact(n - 1)` inside `let fact(n: int) = …` | "Mul cannot be applied to types int and T1" |
| `let a = {b}` with `let b = {a}` | Accepted, and runs out of stack. |

Libraries keep some of the types they infer, but by name only, and that goes wrong in its own ways:

| Written | Today |
| --- | --- |
| `export let chained = {other}`, with `other` untyped in another file of the library | Importers get "Undefined identifier 'chained'". |
| `export let red = {palette.red}`, where the library has another type with the same name as `red`'s | Importers get the wrong type. |
| `let a: int = <Title/>`, with `let <Title/>: Text` in a library and `Text` not imported here | Accepted. |

A written type can also get lost, when it is inherited. With `component <Panel extends q.Base />` in one
file and `pad: Pad` on `Base` in another, `<Panel pad="x" />` in a third file is accepted. If that file has
a `Pad` of its own, a right value is rejected.

## What Changes

- **A `let` without a type has the type of its value everywhere**: above it, below it, in other files,
  and in programs that import the library it is in. The same goes for the result of a function
  without a result type, called as `f()` or as `<Title/>`.
- **A type has to be written only on a circle.** A function that calls itself, and declarations that
  read each other in a loop, need a type on one of them. The error names the declarations on the circle:

  ```nx
  let fact(n: int) = { if n == 0 { 1 } else { n * fact(n - 1) } }
  // The result type of 'fact' depends on itself; write it, as in `let fact(n: int): int = …`
  ```

- **A type from a library keeps its identity**, so it doesn't depend on what the importing file has
  imported, or on another type with the same name. So does the type of an inherited property.
- Visual offers `red` at every `fill`, and hover shows its type in every file.

**BREAKING.** Some programs that are accepted today become errors:

- A wrong value whose type was lost, as in the first row above. This is the point of the change.
- A recursive function without a result type. Some work today, such as
  `let tree(n: int) = { if n > 0 { <div>{tree(n - 1)}</div> } else { <i /> } }`. The fix is a result type.

One kind of program changes its result without an error: `x={n / 2}` with `n` an untyped 5 in another file,
or further down, gives 2.5 today where `x` is a `float64`. It will give 2, an integer division, as it
already does when `n` is above it or has a type. Write `{n / 2.0}` for the old result.

## Non-goals

- Working out the type of a recursive function from its other branches. See design, decision 3.
- Inferring the types of parameters, properties, fields, state or environment values. They stay required.
- A circle of values that all have types, `let a: int = {b}` with `let b: int = {a}`. Nothing is
  missing for the checker there; it fails when it runs, as it does today.
- Inferring a type from how a value is used. `let gap = 12` is an `int`, not a `Spacing`, and
  `let gap = 12px` still needs a type.
- Widening a case to its union. `let s = { State.on }` has the type `State.on`, not `State`, so
  `if s is { on => … }` is an error for it, as it is today below `s`.

## Capabilities

### New Capabilities

- `type-inference`: where a declaration without a type has one, the order types are worked out in,
  circles, and what an error in one declaration does to the ones that read it.

### Modified Capabilities

- `implicit-union-cases`: a plain value at a union no longer needs an annotation where it is declared.
- `unit-literals`: a suffix beside an unannotated value takes that value's units.
- `value-suggestions`: values without a type are offered at a union with an implicit case like others.
- `nominal-type-identity`: an inherited property's type is read where it was declared.
- `artifact-model`: a library publishes every exported declaration, with the type it inferred.

## Impact

- The type checker (`crates/nx-types`), how a workspace and a library are analyzed (`crates/nx-program`),
  and the interface of a library's items (`crates/nx-hir`).
- The language service: suggestions lose the special cases that
  [PR 123](https://github.com/nx-lang/nx/pull/123) adds. **This change builds on PR 123**, and is
  implemented after it has merged.
- The website's types page and design tokens tutorial, which tell authors to annotate exports.
- The grammar, the IR format, both runtimes and the APIs don't change. The IR of a program can: an
  expression whose type was lost now gets the conversions its type calls for.
