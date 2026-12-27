## Context

The seven parts are independent, and only the first is a language decision. What each does today was checked on
main (`c95a2edf`).

Two of them build on recent work. `add-unit-literals` taught the checker to leave a literal such as `1fr`
open until the type of its place is known. `infer-types-across-declarations` orders untyped declarations by the
names they read.

## How others do bare cases

| Language | A case where its type is expected | A variable of the same name |
| --- | --- | --- |
| Swift | `.end`, with a dot | No conflict |
| Kotlin ([KEEP 379](https://github.com/Kotlin/KEEP/issues/379)) | `END` | The variable wins, so that existing code keeps its meaning |
| TypeScript, with string unions | `"end"` | No conflict |
| NX, unbraced | `align=end` | Not looked at |

## Decisions

### 1. In braces, a visible value wins over a case

An unbraced value is never a variable, so `align=end` can only be the case. Braces hold an expression,
where a name has always meant the value that is in scope. So there the case comes second: it is what
a name means when no value has it.

- **No existing code changes.** A name that would now be a case is an "Undefined identifier" today, or, if it
  names a type or a component, an error when the IR is built.
- **A library can add a case** without changing what `{end}` means in code that has an `end`.
- **The other direction is safe enough.** A new variable `end` takes over `{end}` in its scope. Its type rarely
  fits, and then the error names the case as well: "`end` here is the prop `end: float64`. For the case, write
  `Align.end`".

Types and components can't be used as values, so they don't get in the way. A name that two imports make
ambiguous is visible, and stays the error it is.

Alternatives:

- **The case wins,** as for unbraced values and match patterns. `width={size}` could then change meaning when the
  union gets a case `size`, or when someone changes the property's type.
- **An error when both exist.** It would break code that works today: a component with a prop `start` that passes
  `align={start}`.
- **A leading dot,** as in Swift. It avoids the question, but NX would have two spellings of a case,
  `align=end` and `{.end}`.

### 2. A case is found where a suffix is

`{auto 1fr}` mixes the two, so both have to reach the same places: list items, branches, loops, `??`, blocks,
function results and arguments. The walk that gives suffixes their meaning (`resolve_units` in
`crates/nx-types/src/infer/units.rs`) is extended to names. A name that no value has gets the same pending
type as a suffix. The place that knows the type resolves it, and the rewrite that follows is the one that
unbraced names already have, so the IR is that of the qualified form.

The scope check in `crates/nx-hir/src/scope.rs` reports undefined names before there are types. It will
hand those names to the checker, which reports each one that no place took, once, with the same code
(`undefined-identifier`). Names that are not a whole expression at such a place (`foo.bar`, `foo + 1`,
`if foo { … }`) can't become a case and are reported as today.

`size == small` is not included. Suffixes don't work there either (`delay > 1s`), and `if size is { small => … }`
covers the common use.

### 3. `else if` stays out

Bret's choice: the condition list is the one way to write several conditions. The parser's error is
recognized by an `else` with `if` after it, and is reported once for a chain, whatever surrounds it. The message
shows the condition list. After `else`, an `if x is { … }` can't go in a condition list, so there it shows
`else { if x is { … } }`.

### 4. Only an always empty handler is an error

`conditional-result-types` says that an `if` without `else` is empty everywhere, and handlers were the one
exception. The rule becomes: a handler's result may be empty, but its type may not be `{}`. That catches
`onTapped={}` and accepts `if`, `for`, an optional value and `else => {}`.

The runtimes can't tell the two apart and don't need to. An empty result has no effects. A result that is not a record is still an error there.

### 5. A dotted tag that starts with a value is a value

`<a.b.c … />` is read in this order:

1. If `a.b.c`, read as an expression, is a function-typed value, the tag calls it. `env.x` is such an expression.
2. Otherwise, if the tag names a declaration, it is that: `<ui.Button />` through an import alias,
   `<LoadState.failed />`, `<State.Update />`.
3. Otherwise, if `a` is a visible value or `env`, it is an error that says what `a.b.c` is.
4. Otherwise it is an element with no declaration, as today.

This is the order that a tag of one name already has. The third step is new, and for dotted tags only: `<label />`
beside a prop `label: string` stays the element, since HTML names and prop names overlap.

The value's type is the one the same words have in an expression, so `if theme.button? { <theme.button … /> }`
works. Without the check it is an error: the template can be empty. The same holds for a tag of one name, where
an optional template silently becomes an element today, even inside `if template? { … }`.

Alternative: a separate form for calling a value, `<{theme.button} … />`. It would allow any expression, but it
is a second way to do what `<template … />` does, and `let` covers the rest:
`let button = theme.button ?? defaultButton`.

The IR's call by name takes any expression as its function, so neither its format nor the runtimes change.
Generated TypeScript and JavaScript don't support calls of function values yet, and keep saying so.

**Calls by position.** `function-values` rejects `template(5, 2)` on a function-typed name, because the function
that is there may order its parameters differently. The check looks at plain names only. `theme.button(5, 2)` is
accepted, and with a function that declares its parameters in the other order it swaps the arguments: a
subtraction gave -3 in place of 3. It becomes the same error, now that there is a tag to write instead.

### 6. A prop set after `...props` is used

The warning looks for props that a caller can set to no effect by mistake. When the body sets the prop itself
after `...props`, the author chose that. So `...props` uses each prop that the element has a property for, whether
or not a later entry replaces it.

Body content is the exception. `<Box ...props><Header/></Box>` drops the caller's `content` without naming it
anywhere, which is the mistake the warning is for.

### 7. The command line shows every diagnostic

`run` and `codegen` print each diagnostic to stderr with its own severity, whether or not there are errors. Only
an error changes the exit code. `typegen` stays as it is: it generates types from sources that don't fully
check, on purpose. A `--quiet` or "warnings as errors" flag can come when someone needs
it.

### 8. Bundles compare declarations

An `env.Update` field that holds a record accepts that record's update record. The check compares
spelled names, so an alias breaks it, and a different type with the same name passes. It will compare the
declarations, as `nominal-type-identity` asks elsewhere.

## Risks

- **A typo's error arrives later.** An undefined name is now reported by the type checker. It must be reported
  even where the checker doesn't reach, and only once. The checker keeps the list of names that the scope check
  handed over and reports the ones left at the end.
- **A mistake is accepted.** `{if a { end } …}` where `end` was meant to be a variable that is missing now
  compiles if the union has a case `end`. The unbraced form has the same risk.
- **A component's prop hides a case.** A `Grid` with a prop `start` can't write `{start}` for the case, and gets
  the error of decision 1.
- **Undeclared dotted elements.** `<foo.bar />` stays an element unless `foo` is a value. An error for unknown tags
  in general is its own topic (`specs/future.md`).

## Not included

- `else if`, comparisons with a bare case, and the first item of a list.
- Bare names of types in braces (`TItem={Contact}`).
- Bare names of the cases of an implicit case's field. The unbraced form doesn't have them either.
