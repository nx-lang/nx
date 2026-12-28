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
type, or typed `object`, reports it as it does `px`. The message says what to do at that place:

> `float64` has no unit `%`, so it does not take `50%`; for the number 0.5, write `0.5`; if its values are
> percentages, use the type `Percentage`

At `float32`, or where the module has its own `Percentage`, it offers a whole alias instead, `type Fraction =
float32 units { %=0.01 }`, because `units` can't be written on a field's type. Inside a case that
lists `%`, as in `<Length.percent value=50% />`, the message offers `50` instead, since `0.5` would be half a
percent. An integer type gets neither offer.

### 2. `%` still scales beside `*` and `/`

`{total * 8.25%}` can only mean one thing, and `{total * 0.0825}` is harder to read. The other choice,
allowing `%` only where a type lists it, gives a shorter rule but makes taxes and discounts worse.

`{price * (1 - 20%)}` works too: in a product, a sum of nothing but plain numbers and percentages is a
fraction. A sum with a value in it isn't, unless that value's type lists `%`. So `{(price + 10%) * 2}` is an
error, as `{price + 10%}` is. There a reader may expect 10% more of `price`, as a calculator gives, and NX
would add 0.1.

A default stands in for a value, so `discount ?? 20%` in a calculation is read by the type of `discount`,
as `if` and match are by a value in another branch. With no such type in it, `price * (n ?? 20%)` scales. On its own,
`let d = {discount ?? 20%}`, it is read by the type of the place, as any suffix is.

Comparisons follow the same rule as sums. `{width > 50%}` is as unclear as `width=50%`, and the checker can't
tell it from `{done / total > 50%}`, where the meaning is plain. The second has to be written `> 0.5`.

### 3. It doesn't scale where `%` means something else

`x={part * 100%}` reads as "make `part` a percentage" and gives `part` as a length. So where the expected type
gives `%` a meaning other than hundredths, a percentage in the arithmetic written there is an error:

> `100%` would be the number 1 here, and since `%` is a `CanvasCoordinate.percent`, it could be meant as
> either; for the number, write `1`; for a percentage, write the case, as in
> `<CanvasCoordinate.percent value={…} />`.

The same goes for a number type such as a 0 to 255 channel, where 100% is 255, and for the number inside a
`percent` case.

A sum with a fraction is the same: with `half` a `Rate`, `width={half + 10%}` could mean 60% of the width,
and would be 0.6 of a pixel. A case that itself stores hundredths, `| implicit relative { fraction: float64 }
units { %=0.01 }`, has only one reading, so percentages scale there.

This also rejects `width={size * 50%}`, where half of `size` was meant. Most readers would get that one right,
but the checker can't tell the two apart, and `{size * 0.5}` is as short. A narrower check, for a product that
is the whole value, would let `{part * 100% - 8}` through, which looks like CSS `calc(50% - 8px)`.

Only the expression written at the place is checked. `let w: float64 = {part * 100%}` and then `x={w}` passes.

### 4. `%` on a number type needs its factor

A unit without a factor is 1 of the stored number, so `units { % }` stores 8 for `8%`. With this change, every
author of a fraction writes such a clause, and the shortest form would be wrong by a factor of 100. So a numeric
alias has to say `%=0.01`, or `%=1` for a type that stores percentages. A union case needs no factor, because
`percent { value: float64 } units { % }` is the usual form and its name says what it stores. A case such as
`relative { fraction: float64 } units { % }` would still store 50, as it does today. If the field's type is
itself one that lists `%=0.01`, the two disagree, and the clause is an error.

The alternative, making 0.01 the default for `%` on number types, is shorter. But `units { % }` would then
mean two things, one on a case and one on an alias.

### 5. What the libraries declare

| Library | Lists `%=0.01` | Doesn't |
| --- | --- | --- |
| `@nx/design` | `Opacity`, `LineHeight` | `Spacing`, `FontSize` and the others, as today; `Easing`, `Shadow` |
| `@nx/color` | 0 to 1 channels, alpha, amounts and weights, also in the records that conversions return | hues |
| `@nx/graphics` | `GradientStop.offset` | coordinates, sizes, angles, scales |
| `@nx/math` | the position `t` of `lerp` | everything else |
| `@nx/geometry` | | everything |

Units aren't part of a type's identity, so adding them breaks no assignment. `scale` could take `%`, as CSS
does. It is left out until someone asks, since adding a unit later breaks nothing.

### 6. `Percentage` is built in

Without it, everyone with a discount or a progress bar would meet the error and declare the same alias. The
prelude is the right place: the error can name the type without asking for an import, and a module that has its
own `Percentage` keeps it.

**The name.** Languages have no common one. `Fraction` is an exact number such as 1/3 in Python and Smalltalk, and
the `fr` unit in Typst. Typst's type for `50%` is `ratio`, as in the unit libraries UnitsNet and uom, but `Ratio`
is also a rational number in Haskell, and few people would look for it. Power Query has a percentage type that
holds 0.123 for 12.3%, as this one does. `Percentage` is the word people use. Its weakness is that
`discount: Percentage = 20` looks right.

**The warning.** So a number without `%` is a warning there, `percentage-without-unit`. It also covers `0.2`, since
a type called `Percentage` leaves a reader unsure whether that is 20% or 0.2%. Only 0 is the same either way. It
is not an error, because the value is a legal `float64`, and one a generated file may well write.

What the warning says to write is accepted there and means the same. So it leaves out `2000%` at a type limited
to 0% to 100%, and writes out a union's implicit case where a plain `20%` is another case. A number in a
calculation gets no warning, since `used / 40` divides by a count, but the 20 of `price * (1 - (discount ?? 20))`
does: it stands in for the discount, and `20%` there is 0.2. Where `discount ?? 20` is itself the value of
another type, `20%` would be an error or another number, so there is no warning.

Only a number that is itself the value counts. In `{used / 40}` and `{1 - rate}` a plain number is right, and
`{rate >= 1}` is common. A 20 that comes from a variable, or from the host, is not noticed.

**Only this type.** `opacity=0.5`, `srgb(0.2, 0.4, 0.6)` and `lerp(a, b, 0.5)` are how people write those, so the
libraries keep types of their own that list `%`. The rule is tied to the prelude's alias rather than to a new
form of the `units` clause, which can come if other types want it.

**In other languages.** Generated TypeScript declares the alias. C# has none to declare, so the member is a
`double`. A compiled module refers to `float64`, never to the prelude, so a runtime from before this change
runs it. The prelude's version stays 1: its rule was to change it with any declaration's shape, and a new
declaration changes none.

## What it breaks

In this repository:

- Tests that assert the old rule, or whose sources have an undeclared `opacity`. Most of those that failed
  load one conformance program, `specs/ir-conformance/unit-literals`, which now declares an `Opacity`.
- Two tests that use `{size * 50%}` at a union, which decision 3 makes an error.
- `fade` in the playground's "Visual test cases", whose type now lists `%`.
- The viewer's fallback for a percentage with no declared type, `let half = 50%`, which nothing can reach any
  more and is removed.
- `lerp` is an external function, whose parameters had to be written `float64`. An alias of `float64` that the
  same file declares above it is now accepted too, so that `t` can declare `%`.

## Risks

- **People will meet the error on their own types.** `opacity: float64` in a component no longer takes `50%`.
  The message names `Percentage`, and `design.Opacity` is there to use.
- **`units` is only allowed on an alias**, so a field can't declare `%` inline. One named type for each kind of
  rate is usually better anyway.

## Next

- The warning for other types, declared in their `units`.
- `units` on an inline type.
