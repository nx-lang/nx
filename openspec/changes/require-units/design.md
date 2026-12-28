## Context

`add-unit-literals` (NX 0.15.0) made a plain number at a type with units the stored number, so that adding units to
`@nx/design` broke nothing. `limit-percent-to-declared-types` then met the cost of that with `Percentage`, where
`discount=20` is 2000%, and added a warning for that one type. This change makes the rule general.

What other languages do with a number that has no unit:

| | A length or a duration | A share or a ratio |
| --- | --- | --- |
| [CSS](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Values/length) | an error, except 0 | `opacity` takes both; [`line-height`](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/line-height) prefers a plain number |
| [Slint](https://snapshots.slint.dev/master/docs/slint/reference/primitive-types) | types of their own, whose numbers take a suffix; `0` converts to any of them | `opacity` is a `float`, so `0.5` and `50%` |
| Jetpack Compose | lengths are a type of their own, [`12.dp`](https://developer.android.com/reference/kotlin/androidx/compose/ui/unit/Dp) | a plain `Float` |
| SwiftUI, Flutter, React Native | lengths are plain numbers, in the framework's one unit | a plain number |

The languages that write units ask for them on lengths, and not on shares.

## Decisions

### 1. Needed by default, `optional` where a type says so

```nx
type Duration = float64 units { ms  s=1000 }
type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }
```

The default matters because most authors won't think about it. If they forget `optional`, the first plain number is an
error that they can act on. If they had to ask for the check, forgetting it would leave the silent
misreading that this change is about.

| Spelling | For | Against |
| --- | --- | --- |
| **`optional units { … }`** | reads as what it means | a new word, a keyword only here |
| `units? { … }` | short, and `?` marks an optional field | `?` follows a name or a type everywhere else, never a keyword |
| `units { implicit ms  s=1000 }` | the word that unions use, and says which unit is meant | can't say it for `Opacity`, where a plain `0.5` is 50% and not 0.5% |
| `required units { … }` | changes nothing that exists | the wrong default, as above |

An alias of an alias takes over the units and whether they are needed. If it has a clause of its own, that replaces both.
So `type Progress = Percentage where in 0.0..=1.0` needs `%`, and a library user can declare a looser type.

A union case takes no `optional`. There, `implicit` already says whether a plain number is accepted.

### 2. An error, not a warning

The value is a legal number, so a warning would do. But the reason for the rule is that everyone reading NX can rely on it,
and a warning leaves files that don't follow it. The fix is always a few letters, and the message gives them:

> `250` needs a unit here; write `250ms` (the same value) or `250s`

What it offers is accepted there, and it says which choice keeps the value, so that an old file can be fixed safely:

- With a unit that is worth 1, such as `ms` or `px`, the same number in each unit, that one first.
- Without one, as at `Percentage`, first the same value, `20%` for `0.2`. For 1 or more it also gives the likelier
  meaning, as the warning did: `20` offers `2000%` (the same value) or `20%`.
- A choice that the type's constraint rejects is left out. If none remains, the message only names the units. If the
  number itself is outside the constraint too, only that error is shown.
- At a union where the unit would select another case, the implicit case is written out: `<Len.part value=20% />`.

### 3. Which numbers

A number that is itself the value, directly or through a branch, a list, a range's bound, a fallback or a negation. This is what
the `Percentage` warning covers today, and the checker already finds those places. The rest:

| Written | |
| --- | --- |
| `0` | fine: it is the same in every unit, as in CSS |
| `{base * 2}`, `{gap + 4}`, `{elapsed > 250}` | not checked |
| `let short = 250`, then `duration={short}` | not checked: `short` is a plain number that someone named |
| `price * (1 - (discount ?? 20))` | an error: 20 stands in for the discount |
| `2 * if slow { 250 } else { delay }` | an error, for the same reason |
| `(discount ?? 0.2) * 2` at a union with a `%` case | fine: `20%` is an error there, since it could mean that case |
| a match pattern, a `where` bound, a unit's factor, a visualizer's `ValueChoice` | fine: they can't take a unit |
| `<Length.px value=12 />`, `value` a `float64` | fine: the case names the unit, and `float64` lists none |
| a number from JSON or the host | not checked: the host knows what the type stores |

So a plain number can still get in through a name. Closing that would take units that are part of the type, which
`add-unit-literals` decided against.

### 4. The standard library

| Needs a unit | `optional` |
| --- | --- |
| `Percentage` | |
| `design.Duration`, `Spacing`, `Radius`, `BorderWidth`, `FontSize` | `design.Opacity`, `LineHeight` |
| | `@nx/color`: channels, alpha, amounts, weights, chroma, `Hue` and the hue parameters |
| `@nx/graphics`: `Stroke.width`, `Text.fontSize`, `Rectangle.rx` and `ry`, which have the design types | gradient stops |
| | `@nx/math`: the position of `lerp` |

**Hue.** `h=250deg` is clearer, but CSS takes a plain number as degrees in every color function, and colors are
often pasted from there or written by a tool. The palette in `@nx/design` alone has 55 of them, written
`c.oklch(0.985, 0, 0)`.

**Lengths.** With one unit, `12` can't be misread, so here the unit only helps the reader: `padding=12px` can't be taken for a
step on a scale or a multiple of the text size. It also leaves room for a second unit later. But lengths are most of
the numbers that have to change, and they often stand beside lengths of types without units. PortableUI's own `Length` has none, so its
themes would have `radius.md=10px` near `padding=24`. Open question 1 is about this.

**Graphics.** A drawing mixes both too, because `x`, `width` and `r` have no units:
`<Rectangle x=10 width=100 height=40 rx=8px />`. `@nx/graphics` could have types of its own with
`optional units { px }`. But Visual offers design tokens by the type's name, so `rx` would no longer be offered
`env.radius.md`. So graphics follows whatever `@nx/design` does.

### 5. Visual writes the unit

The number editor keeps the suffix that a value has. It gets a **usual unit** for the cases where there is none: the unit
that is worth 1, or the first in the list. It uses it when the reader fills in a property that isn't set, replaces a token with a
number, or opens a number that lacks its unit. That last one opens as the same value, `0.2` as `20%`, and the source
changes only when the reader changes it. At a union where that unit is another case's, it leaves the number as written. The source tree says which types need a unit, so that the viewer doesn't have to
know the rule. It says so in the declaration table, and at an override like `env.radius.md=8px` or in the braces of a `with`,
whose properties the table doesn't list, on the value itself.

A client that writes edits itself, through `source-edits`, gives the text of the number. A number without a unit is written as given,
and the checker reports it.

### 6. Evaluated values print as they do now

`nxlang run` and the playground's output print `duration=250`. Pasted into a file, that is now an error that says to
write `250ms`, so it fails safely. The printer's comments promise text that reads back anywhere, which is no longer
true for these types. Printing the unit would need the types of imported libraries, which the printer
doesn't have. It stays in `specs/future.md`.

## Risks

- **Editing old files.** Each number needs its unit by hand. There is no tool for it, since there are few files and an AI
  or a search does it quickly with the message's help.
- **Types with one unit may feel strict.** `optional` is one word if a library's users disagree, and adding it breaks nothing.
  Removing it would.

## Open questions

1. **Should types whose only unit is `px` need it?** These are `Spacing`, `Radius`, `BorderWidth` and `FontSize`, in
   `@nx/design` and `@nx/graphics`. Recommended: yes, since `padding=12px` is easier to read, `px` in some files and not
   in others is what the rule is meant to end, and `optional` can be added later without breaking anything, but not removed.
   Against it: most of the edits come from here, and none of them prevents a wrong value.
2. **Should `{gap + 4}` and `{elapsed > 250}` need a unit too?** Recommended: not now. The 4 is as unclear there as in
   `gap=4`, and `{gap + 4px}` already works. But `{1 - rate}` and `{rate >= 1}` are common and clear, and would have to be
   `{100% - rate}`. It could follow later for types with more than one unit.
3. **`optional units` or `units?`** Recommended: `optional units`.
