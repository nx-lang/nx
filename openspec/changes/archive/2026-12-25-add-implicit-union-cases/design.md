## Context

`add-unit-literals` left this for a change of its own (`specs/future.md`, "Numbers With Units").
Before it, NXE2 in `docs/drawn-ui-proposal-nx-enhancements.md` split the wish into two: a union that
has a bare number as an alternative, which is expensive and narrow, and a short way to write a union
that is already right, which is cheap and general. This is the second one.

Today, `<Box width=120 />` and `<Box width={n} />` report "expects Length, found int" (or `float64`).
When only one branch of an `if` is a number, the message says "found object".

## How others do it

| Language | Form | What converts |
| --- | --- | --- |
| Swift | `let n: Int? = 5` is `.some(5)` | Any value, but only for `Optional`, whose case is built in. |
| Rust, with `thiserror` | `Io(#[from] io::Error)` on a case | Any value, where `?` returns an error. The case may have no other data field. |
| C# 15 unions | `union Pet(Cat, Dog)` | Any value of any case's type; an error when two cases fit equally. |
| Swift | `ExpressibleByFloatLiteral` | Literals only; `size * 2` needs `.px(size * 2)`. |
| C#, Scala | `implicit operator Length(double)`, `given Conversion` | Any value; user code runs, so scope and ambiguity rules are needed. |
| Haxe | `abstract Length(Float) from Float` | Any value; declared on the type, no code. |
| Rust | `impl From<f32> for Length` | Any value, where the callee writes `impl Into<Length>`. |
| TypeScript | `number \| "auto"` | Nothing converts; the union is untagged. |

NX can do what Swift does for `Optional`, for any union, by marking the case as `thiserror` does. The
type says so once, no code runs, and the declaration is all a reader or an editor has to look at. Like
Haxe, whose casts aren't transitive, it takes one step.

Zig doesn't convert plain values to its tagged unions. One reason its users give is that a later change
to the union could quietly change which case a value becomes. The mark avoids that: only it decides the case, and moving it
is a visible change to the declaration.

## Decisions

### 1. The case is marked `implicit`

```nx
export type Length =
  | auto
  | implicit px { value: float64 } units { px  in=96 }
  | percent { value: float64 } units { % }
```

It is explicit for the reason units are: without the word, adding a second numeric case to a union
would silently stop `width=120`, and nothing in the declaration would show that a plain value was
meant.

The word goes before the name, where NX puts `abstract`, `external` and `content`. Alternatives
considered:

- `default px`. It suggests the value used when none is given, which in NX is written `= auto` on a
  property.
- `plain px`. It reads well for `120`, less so for `{theme.accent}`, and no other language uses it.
- `| px { value: float64 } units { px  in=96  _ }`, one more entry in `units`. It covers numbers only.
- On the union, `type Length from px = …`. It separates the fact from the case it is about.

`implicit` is what C# and Scala call the same thing, and what NX's own specs call a conversion nobody
writes. It is a keyword only before a case's name, so a case may still be called `implicit`. A trial
of the grammar generated with no new conflicts.

### 2. The value is read as if written at the case's field

`width=120` means `<Length.px value=120 />`, and everything follows from that one sentence. The
literal takes the field's type, the field's constraint applies, other fields take their defaults, and
an `int` widens to `float64`. No rule is needed for each kind of value, so colors, strings, records
and functions work as numbers do.

The case needs exactly one field without a default or `?`, since that is the field a single value can
fill. The field's type can't have an occurrence, and no value may fit both the union and the field:
`object`, the union itself, or a record the union extends would leave no obvious reading.

### 3. A value of the union is never converted

If the value already is a `Length`, it stays as it is, and only otherwise is it tried at the field. So
marking a case can't change a program that compiles today.

### 4. It applies to expressions, at every typed site

Literals alone would leave `width={size * 2}` out, which is what people write next. It applies where
numeric widening does: properties, defaults, record fields, annotated `let`s, results, arguments, list
items and content.

It doesn't apply beside operators. At a site one side is fixed and the other adapts; beside `==`
either could, and `{width + 10}` has no meaning for `auto`. `{width == 10px}` already works.

### 5. The site reaches into an expression's branches

`{if wide {n} else {50%}}` joins a number with a pending unit, and `{if wide {n} else {other}}` joins a
number with a `Length`, which today gives `object`. Converting the joined value can't work, because
which case it is differs by branch. So the walk that `add-unit-literals` added, down from the site
through `if`, match, lists, `for`, `??`, blocks and parentheses, now also runs when the site is a
union with an implicit case. Each leaf is kept, converted or reported on its own, and the joined types
are then worked out again on the way up.

A leaf that holds several values is converted one by one, as widening is: `{xs}` with `xs: float64+` at
`Length+` is `{for x in xs { <Length.px value={x} /> }}`, and an optional number at an optional site
stays empty when it is empty. The checker can write exactly that `for`, which already keeps the
occurrence, so nothing is evaluated twice and no runtime support is needed. Three details:

- The loop has no key, even when the item type has a `key` clause. With one, a list that repeats an item
  would fail with a duplicate key in a loop the author never wrote.
- Its variable has a name that can't be written in source, so it neither hides nor captures another.
- The field's runtime check is made on that variable.

### 6. One step, not a chain

If `Insets` has `implicit all { value: Length }`, `padding=<Length.percent value=5 />` works and
`padding=20` doesn't, though `20` would be a `Length`. Each step would be clear on its own, but two at
once are hard to see in the source, and an error would have to explain both. Allowing it later breaks
nothing.

Bare names also stay with the union that is expected: `padding=auto` doesn't look inside `Length`.
`padding=20px` does work: `px` says which `Length` it is, so only one step is implicit.

### 7. Suffixes

A suffix is first looked up in the union's cases, as now. If none lists it, it may be a unit of the
implicit case's own field, so that with `| implicit after { delay: Duration } | never`,
`hide=1.5s` works because `hide=1500` does. The field's type has to have the unit: a numeric type with
that unit, or a union with a case that lists it. The rule that `%`
is a fraction at any float doesn't apply, or `50%` at a `Length` without a percentage case would be
half a pixel.

### 8. A value of unknown type is reported

The checker has no type for a value that another module exports without an annotation. Such a value
satisfies any site today, so `width={size}` with `export let size = 12` is accepted and fails later. With
an implicit case that would be worse: whether to convert depends on the type, so the number would reach
the union unconverted. The checker therefore asks for an annotation, as it does for `{size > 1s}`.

This is only at unions that mark a case. A `Paint` or another marked union passed by an unannotated export
gets the error too, although it works today; the fix is to annotate the export. No library in this
repository has one.

The type is unknown in two other places in the same file. A top-level value or environment default that
reads an unannotated value declared later gets the same error, and so does a call of a function declared
later without a result type. Inferring declarations in the order they need each other would lift both;
that is a change of its own, and suffixes would gain from it too.

A default that reads a field of its own record or union case is no longer such a place. The declaration
has the field's type, and the default gets it. A record is built in order, inherited fields first, so a
default sees only the fields before it; its own name and a later field's mean what they mean in the
module, or nothing. This is the rule that component props, state and parameters already have. It reports
defaults that are accepted by mistake today, such as `{ n: string = "a"  flag: boolean = {n} }`, and it
changes one result: `100 / n` is an integer division when `n` is an `int`, as it is everywhere else.

### 9. The checker rewrites, and nothing below it knows

`Expr::ResolvedUnionCase` already has properties, added for suffixed literals. The checker's rewrite
moves the written expression to a new node and puts the case in its place, with the expression as the
field's value. The IR builder then emits the record it emits for the long form.

Several results of checking are kept by expression, and have to end up on the moved one. So this rewrite
runs last, after `apply_constraint_checks`, which puts the field's check inside the case, and it moves
the entries that pass moves (`range_for_expressions`, `loop_keys`) and the ones editors read
(`unit_literals`). A leaf needs two types: its own, for the value, and the case, for typing the `if` or
list around it again. The moved expression keeps its span and the case gets the same one, so whatever
finds an expression by position has to prefer the written one. That order is the main risk, and a test
compares the IR with the long form's for every kind of leaf.

Today `settled_at` and `resolve_units` walk only forms whose type is pending, and content with several
items doesn't go through `check_typed_binding_for`. Both have to change.

### 10. Editors show what was written

`width=120` is a number in the source, so Visual edits it as one, with the bounds of the case's field.
Typing `50%` there gives the percentage case, which works already. The source tree says which case the
value became, as it does for `50%`.

## Risks

- **An expected error disappears.** Passing a number of milliseconds to a `Length` is accepted, as it
  is at `float64`. That is what marking the case asks for.
- **A misleading message.** With an implicit case there are two ways to be wrong. The message names
  the union and says what the implicit case takes: "expects Length, or a float64 for `Length.px`".
- **Library changes.** Adding a second required field to an implicit case is an error at the
  declaration, so it can't silently change what a plain value means.
- **An unannotated export of a marked union is an error.** See decision 8.

## Next

- **Suggestions in Visual.** At `fill`, a color token such as `env.colors.accent` becomes a valid value, but
  Visual suggests only values of the declared type, `Paint`. Going from `auto` or `none` to a plain value
  is also left to Source.
- **A bare name for the implicit case's field**, such as `place=center` when the field is an alignment.
- **Element text.** `<Button>Save</Button>` with `| implicit text { value: string } | rich { … }`.
  Text has its own rules for joining runs and braces, so it needs its own look.
- **Two steps**, such as `padding=20` through `Insets` and `Length`, if a real library needs it.
- **Several implicit cases** whose field types can't overlap, such as a string and a list.
- **Plain values in host data**, with the textual JSON forms of NXE18.
