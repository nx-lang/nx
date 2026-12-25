## Context

Earlier notes this builds on:

- `specs/env-future.md` (2026-11-22): NX will get `23%` literals as a general feature; colors should
  take them where CSS does, storing 0 to 1; the meaning "has to be settled per target type", since
  `Length.percent` stores 50.
- `docs/drawn-ui-proposal-nx-enhancements.md`, NXE2 and NXE18: `Length` (`120`, `auto`, `50%`) is
  modelled correctly by a union, and what costs is writing it. NXE2 recommends *contextual literal
  binding at typed sites*, which shipped for bare names. This change is the same idea for numbers.
- `docs/drawnui-proposal/core/core.nx` already spells the cases `auto`, `px { value }` and
  `percent { value }`.

Numeric literals already take their type from the site (`24` at a `float64` site is `24.0`), and
aliases are transparent, so `padding=12` works at `Spacing`.

## How others do it

| Language | Form | Who gives the suffix meaning |
| --- | --- | --- |
| CSS | `50%`, `12px`, `1fr`, `200ms` | The property's grammar; the set is fixed. |
| Slint | `12px`, `90deg`, `200ms`, `30%` | The language; a fixed set of unit types. At a `float`, `30%` is 0.30. |
| Typst | `50%`, `12pt`, `1fr`, `90deg` | The language; ratio, length, fraction and angle are types of their own. |
| C++ | `12_px` | A function in scope, `operator""_px`; must be imported. |
| JavaScript, TC39 Stage 1 | `3px` | A function in a separate suffix namespace; must be declared or imported. |
| Kotlin (Compose) | `12.dp`, `1.5.em` | An extension property in scope; must be imported. |
| F# | `5.0<kg>`, and `5I` through a module | The type system, for measures; a module in scope, for suffixes. |

UI languages fix the set; general-purpose ones look a function up in scope. NX has a third option,
because it always knows the site's type: the type says which suffixes it takes. Libraries can then
add units without imports at the use site, and a wrong unit is an error that can list the right ones.

## Decisions

### 1. The site's type gives a suffix its meaning

`width=50%` resolves against the type of `width`, as `width=auto` does. A suffix is never looked up
in scope, so nothing shadows it and nothing is imported. The other choice, suffix functions in
scope, needs an import in every file, cannot give `%` two meanings without overloads, and cannot be
inverted by an editor.

### 2. A union case lists its units

```nx
export type Length =
  | auto
  | px { value: float64 } units { px  in=96 }
  | percent { value: float64 } units { % }
  | fraction { value: float64 } units { fr }
```

The clause is explicit (Bret, 2026-12-24). An earlier draft let a suffix name any case with one
numeric field, as `width=auto` names one. That needed no syntax, but `Shape.circle { radius }` then
admitted `10circle`, nothing in a declaration showed that a literal was intended, `%` needed a
special rule, and a unit could not differ from its case's name.

It is the same clause as decision 3, not a second keyword such as `suffix px`, so one rule covers
both: a unit's factor says how much of the stored number it is. A case can then take several units.
The case must hold exactly one number, so there is no question of which field is meant, and a unit
belongs to one case of a union.

The clause follows the case's fields, outside the braces, because it is about writing the whole case.
Inside, `value: Duration` already has units of its own for `<Timeout.after value=2s />`.

### 3. A numeric type declares units in its alias

```nx
export type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }
```

Each factor is the number of base units in one of that unit, and 1 when left out. It allows only the
scaling every use so far needs, and stays data that hover and the Visual editor can read and invert.
The clause goes on an alias, after `where`, and not on an inline type; there `units` needs no
reservation, because nothing else can follow.

A unit is written `s=1000`, with no spaces around `=`. It is one entry of a list, like an attribute or
a `with { x=1 }` field, and unlike a declaration's `=`; without spaces, a list of units also reads as
separate items. Spaces parse too. The style guide will say so.

`%` may be listed too, for a type that doesn't store a plain fraction. `@nx/color` needs it twice.
The channels of `c.rgb` run from 0 to 255, so without `units { %=2.55 }` the
`c.rgb(100%, 50%, 0%)` that `env-future.md` asks for would be almost black. And 100% chroma is 0.4 in
CSS, so chroma declares `units { %=0.004 }`.

A union such as `| ms { value } | s { value }` would also type `1.5s`, but a duration would stop
being a number: no arithmetic, and every host would convert.

Units travel with the type as constraints do, through aliases, and are ignored by type equality and
satisfaction: `Duration`, `Spacing` and the same `float64 where …` inline stay interchangeable. They
can't stay on the site's type reference, because an argument is checked against a function type and
an operand's units come from its inferred type. So the constrained form of `nx_types::Type` carries
them, with an unbounded interval when there is no `where`, and with hand-written `Eq` and `Hash` that
skip units and treat an unbounded constrained type as its primitive. Code that matches
`Type::Primitive` directly has to go through the existing `numeric_item` instead; that audit is the
main risk in the checker work.

### 4. `50%` is 0.5 at other floating-point types

This covers `alpha=50%`, `c.srgb(100%, 50%, 0%)`, `opacity=50%`, a line height of `150%` and an
unannotated `let half = 50%`, and it is what Slint does. Declaring units without `%` turns it off, so
`fontSize=50%` is an error that lists `px`, not a silent half-pixel font. A plain `x: float64`
coordinate does accept `50%` as 0.5; a type whose percentages mean something else should say so with
a union or with units. At an integer type `%` is an error.

### 5. Operators

What a suffix means beside an operator follows from what the operator does:

- **`*` and `/` scale**, so `%` is always the fraction there: `{space * 50%}` is half. `space * 2px`
  has no meaning and is an error.
- **`+`, `-` and comparisons put like beside like**, so a suffix takes the units of the other operand:
  `{env.motion.duration.fast + 50ms}`, `{d > 1s}`. `%` follows the same rule. `{opacity + 10%}` adds 0.1, and
  `{fontSize + 50%}` is an error, as `fontSize=50%` is.

A sum may be long, as in `{d + 1s + 50ms}`, though `d + 1s` is a plain number. So a chain of `+` and
`-` is resolved as a whole, from its first operand with units, or from the site for `{1s + 50ms}`.

### 6. Conversion is exact, then rounded once

`0.07` has no exact binary form, so multiplying floats can give `1.1 * 100 = 110.00000000000001`.
The checker computes the product, or the division by 100, in decimal and rounds the result once to
the site's type. `7%` is then the same number as `0.07`. An integer type with units
(`int units { B KB=1024 }`) takes a literal whose product is a whole number.

A whole-number result follows the rules plain integers already have, so one a `float64` can't hold
exactly is an error, not a rounding.

Range checks see the converted value, and the message gives both: `150% is 1.5, …`.

### 7. Lexing

One token: digits, an optional fraction and exponent, then `%` or letters, with no space. A
prototype of the grammar generated with no new conflicts and left `10 % 3`, `i%2`, `0..10`, `0x1F`
and `50%` in element text as they are. Two cases get a dedicated error, since both would otherwise
be read as a two-item list:

- `10%3`, `10%n` and `10%(n)`: "write `10 % 3` for a remainder". `10%-n` can also mean a subtraction, so
  its error offers both.
- `1e3`: "write `1.0e3`"; NX real literals need a fraction.

Hex literals take no suffix.

### 8. Literals resolve from the site down

The checker infers from the leaves up, and an `if` joins its branches before any site is known. A
suffixed literal has no type until then, so it infers as a pending type, as a bare name does. A join
of a pending side and a typed one is pending too. At the site, one walk goes down through the forms
the spec lists, resolves each literal, and works out the joined types again on the way up. A pending
type that reaches no site is a fraction for `%` and an error otherwise.

A value without an annotation has no type for the checker in another module, or in an earlier value's
initializer, as on main; nor does a call of a function that is inferred later. A literal that would
take its units from one asks for the annotation, `%` too, since that type might list `%` with another
meaning. Inferring types across modules would lift this and is a change of its own.

### 9. No suffix reaches the IR

After analysis, a literal at a numeric site is rewritten to a plain literal, as `24` at a float site
is. One at a union needs more than bare names do: the node they are rewritten to has no fields, and
elements find their type by a name that must be visible. So the HIR's resolved-case node gains
properties, addressed by the union's origin, and the IR builder emits it as the case record it already
emits for `<Length.px value=12 />`. The IR format and both runtimes are unchanged.

### 10. Visual editing keeps what was written

The number editor edits the number, shows the suffix beside it and writes both back. Bounds, hints and
steps are converted to the written unit. The step follows the existing rule, so `opacity=50%` steps by
10 and stops at 100%.

## Risks

- **Hue functions wrap and the `Hue` field doesn't**, so `1turn` is accepted by `c.hsl` and rejected
  in `<Color.oklch h=1turn />`, as 360 is today.
- **`10% 3` becomes a list of 0.1 and 3** where it was a remainder. No NX source in the repository
  writes a remainder with a glued `%` after a number.
- **`x=50%` at a plain `float64` is 0.5.** See decision 4.
- **Units on a type raise the question of dimensions.** `padding={env.motion.duration.fast}` stays
  accepted, as it is today.

## Next

- **A plain value at a union.** Let a union mark one case as the one a plain value becomes, so
  `width=120`, `width={size * 2}`, `fill=#f00` and `padding=20` work. PortableUI's canvas needs
  both: `x=100` or `x=50%`.
- **Bare names in lists.** `columns={auto 1fr 2fr}` needs `Track.auto` today, because a bare name
  inside braces is a variable.
- Suffixes in `where` bounds and match patterns (`where in 0%..=100%`).
- Printing evaluated values with suffixes, and suffix completion.
- Textual JSON forms such as `"50%"` (NXE18).
