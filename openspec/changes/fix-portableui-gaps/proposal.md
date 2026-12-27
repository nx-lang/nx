## Why

PortableUI's NX was rewritten with what is new since 0.14.0: plain colors, `50%`, `1fr` and `...props`. It
compiles, but seven things are still clumsy or wrong. They should be fixed before the release that
PortableUI's docs and examples move to.

## What Changes

1. **Bare case names work inside braces.** `columns={auto 1fr}` and `align={if checked { end } else { start }}`
   mean what `columns={GridLength.auto 1fr}` and `align={if checked { Align.end } else { Align.start }}` mean
   today, and so does `size == small`. A visible value of that name wins, so existing code keeps its meaning.
2. **`else if` gets a useful error.** It is still not NX. The error shows the condition list,
   `if { a => … b => … else => … }`, in place of "Invalid element syntax" or "Invalid function definition".
3. **A handler may do nothing.** `if` without `else`, and anything else that can be empty, is allowed in a
   handler. A handler that is always empty, `onTapped={}`, stays an error.
4. **A template can be drawn from where it is.** `<theme.button label="Save" />` calls the function in
   that field, and `<env.buttonTemplate … />` the one in the environment. Today the first silently becomes an
   element of that name, as `<template … />` does when `template` is optional, and the second fails late.
5. **No warning for a prop replaced on purpose.** `<Popup ...props transition=fade>` no longer counts
   `transition` as an inherited prop that goes nowhere.
6. **The command line shows warnings as warnings.** Today `run` and `codegen` show them only when there
   is an error too, and `codegen` on a directory labels them "error".
7. **Overriding part of a token group works with an import alias.** With `import "@nx/design" as design`,
   `<env.Update radius=<design.RadiusScale.Update md=8 /> />` is refused today.

**BREAKING**, in places where a mistake goes unnoticed today:

- `theme.button("Save")`, a call by position of a function read from a field or from `env`, is an error, as
  `template("Save")` already is. Its arguments follow the parameter order of whichever function is there, so
  they can land in the wrong ones without a message. So is a call on the result of an expression, `pick(true)(4)`.
- A dotted tag that starts with a value, `<theme.name />`, is an error when it isn't a function. It is an unknown
  element today.
- `<template … />` where `template` is a function that can be empty is an error without a check for it. It is an
  unknown element today, or the declared element of that name.
- A closing tag has to repeat the whole dotted name. Today only the part before the first dot is compared, so
  `<theme.frame>…</theme.other>` passes.
- In an `env.Update`, an update record of another type that has the same name is an error. Today it is accepted.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `discriminated-unions`, `unbraced-literal-forms`: a bare name inside braces can be a case.
- `conditional-result-types`: the error for `else if`.
- `component-action-handlers`: a handler's result may be empty.
- `function-values`: a dotted tag, a tag that can be empty, and calls by position.
- `property-spread`: what counts as using an inherited prop.
- `cli-code-generation`: how `run` and `codegen` show diagnostics.
- `content-properties`: a closing tag repeats the whole name of a dotted tag.
- `environment-values`: a bundle's field matches a record's update type by its declaration.
- `editor-language-service`, `source-tree`, `source-edits`: bare cases in braces, and dotted tags.

## Impact

- `crates/nx-syntax` (the grammar reads `else if`, to reject it), `crates/nx-hir`, `crates/nx-types`,
  `crates/nx-codegen`, `crates/nx-ir-runtime`, `runtime/typescript`, `crates/nx-cli`, `crates/nx-language-service`.
- No change to the IR format. Both runtimes stop rejecting an empty handler result; an older runtime still does.
- Docs: types, expressions, `if`, functions, elements, environment, the style guide and the grammar spec.
- PortableUI can then write bare cases in lists and branches, drop the repeated action in `Slider`, and drop
  its nine `Draw…` helpers.
