## Context

`add-unit-literals` (NX 0.15.0) lets the type of the place give a suffix its meaning. `%` got one exception:
at a floating-point type with no `units` it is hundredths. Its design noted the risk: "`x=50%` at a plain
`float64` is 0.5", and "a type whose percentages mean something else should say so". That puts the duty on
the wrong side. `Offset` has no percentages at all, and its author has no reason to say anything.

What NX 0.15.0 does today, checked with the type checker:

| Written | Result | Wanted |
| --- | --- | --- |
| `<Offset x=50% />`, `x` a plain number | 0.5 | error |
| `<CanvasLength.percent value=50% />` | 0.5 percent | error |
| `x={part * 100%}` at a union with a `%` case | `part` units | error |
| `let half = 50%`, later `x={half}` at that union | 0.5 units | error at `50%` |
| `type TaxRate = float64 units { % }`, then `8%` | 8 | error at the clause |
| `opacity=50%` | 0.5 | 0.5 |
| `{price * (1 - 20%)}` | 80% of the price | the same |

## Where a percentage of a plain number makes sense

- **A share of a whole:** opacity, a color channel, a gradient stop, progress.
- **A rate:** a tax, a discount, interest. It may be above 100%.
- **A multiple of something else:** line height, scale.

It makes none for a coordinate, a length, an angle, a duration or a count. Nothing in `float64` tells these
apart, and a range doesn't either: a tax rate and a line height have no upper bound of 1.

## Options

| | Accepts `50%` at | For | Against |
| --- | --- | --- | --- |
| A. Today | every float without units | nothing to declare | the silent cases above |
| B. Unions only | union cases that list `%` | shortest rule | loses `opacity=50%` and `c.rgb(100%, 50%, 0%)` |
| C. By range | floats constrained to 0 to 1 | nothing to declare | leaves out tax rates and line heights; adding a `where` changes what may be written |
| **D. Declared** | types that list `%` | one rule for all suffixes | a clause to write for each such type |
| E. A percentage type | places typed `percent` | keeps its meaning through variables | a new kind of number in the type system, both runtimes and JSON |

**D is recommended.** It removes an exception instead of adding one, and the feature is already there:
`@nx/color` declares `units { %=2.55 }` for channels from 0 to 255. It also fits the earlier choice that a
union case lists its units explicitly.

Slint, whose rule NX followed, reads `30%` as 0.3 at any `float`. It can afford that better, because its
lengths, angles and durations are types of their own, and a coordinate is never a plain `float`. Typst and
CSS both decide per place whether a percentage is allowed.

## Decisions

### 1. `%` is a unit like any other

A numeric type without `%` in its `units` reports it, whether or not it has other units. A place with no
type, or typed `object`, reports it as it does `px`. The message gives both ways out:

> `x` takes no percentage, because its type `float64` lists no `%`. For 0.5, write `0.5`. If a percentage
> makes sense for this type, declare `units { %=0.01 }`.

### 2. `%` still scales beside `*` and `/`

`{total * 8.25%}` can only mean one thing, and `{total * 0.0825}` is harder to read. The other choice,
allowing `%` only where a type lists it, gives a shorter rule but makes taxes and discounts worse.

A sum inside a product scales too: in `{price * (1 - 20%)}`, `20%` is 0.2. This works today only because
every plain number takes `%`, so it needs a rule of its own. Units in the sum still win:
`{(opacity + 10%) * 2}` reads `10%` by `Opacity`.

Sums and comparisons don't get this. In `{n + 10%}`, a reader may expect 10% more of `n`, as a calculator
gives, and NX would add 0.1.

### 3. A scaled number is not a plain value where the union lists `%`

`x={part * 100%}` reads as "make `part` a percentage" and gives `part` as a length. Where the union lists `%`,
such a product is an error:

> `part * 100%` is a plain number here, not a percentage of the kind `CanvasCoordinate` takes. For a number,
> write `part * 1`. For a percentage, write `<CanvasCoordinate.percent value={part * 100} />`.

This also rejects `width={size * 50%}`, where half of `size` was meant. That one is clear to most readers, but
nothing tells it from the other, and `{size * 0.5}` is as short. The check looks at the expression written at
the place, so `let w: float64 = {part * 100%}` and `x={w}` still pass.

`{size * (1 - 20%)}` stays accepted: a percentage inside a sum isn't read as the result's unit.

Numeric types with their own `%`, such as a 0 to 255 channel, don't get this check. `{r * 50%}` is a channel
either way, and halving one is common.

### 4. `%` on a number type needs its factor

A unit without a factor is 1 of the stored number, so `units { % }` stores 8 for `8%`. With this change, every
author of a fraction writes such a clause, and the shortest form would be wrong by a factor of 100. So a numeric
alias has to say `%=0.01`, or `%=1` for a type that stores percentages. A union case needs no factor, because
its name says what it stores, and `percent { value: float64 } units { % }` is the usual form.

The alternative, making 0.01 the default for `%` on number types, is shorter. But `units { % }` would then
mean two things, one on a case and one on an alias.

### 5. What the libraries declare

| Library | Lists `%=0.01` | Doesn't |
| --- | --- | --- |
| `@nx/design` | `Opacity`, `LineHeight` | `Spacing`, `FontSize` and the others, as today; `Easing`, `Shadow` |
| `@nx/color` | 0 to 1 channels, alpha, amounts and weights | the records that conversions return |
| `@nx/graphics` | `GradientStop.offset` | coordinates, sizes, angles, scales |
| `@nx/math`, `@nx/geometry` | | everything |

Units aren't part of a type's identity, so adding them breaks no assignment. `scale` could take `%`, as CSS
does. It is left out until someone asks, since adding a unit later breaks nothing.

## What it breaks

A prototype of decisions 1 and 2, with the libraries updated, ran against the `nx-types`, `nx-program` and
`nx-api` tests:

- In `nx-types`, 7 tests failed. All 7 assert the old rule.
- In `nx-api`, 29 tests failed. The errors come from two test sources with an undeclared `opacity`: one
  conformance program, which most of the 29 load, and one test's own library.

No example, library function or document in the repository uses `%` at a plain number by design, apart from
the pages that explain the rule. Decisions 3 and 4 weren't in the prototype. Two existing tests use
`{size * 50%}` at a union and change with decision 3.

## Risks

- **People will meet the error on their own types.** `opacity: float64` in a component no longer takes `50%`.
  The message has the clause to add, and `design.Opacity` is there to use.
- **`units` is only allowed on an alias**, so a field can't declare `%` inline. One named type for each kind of
  rate is usually better anyway.

## Next

- A public `Fraction` in the standard library, if many projects declare the same alias.
- `units` on an inline type.
