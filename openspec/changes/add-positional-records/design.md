## Context

Today `(10, 20)` is a syntax error, `Point(10, 20)` reports `record-construction-requires-element`, and
`Transform.rotate(45)` reports that the case "requires element-style payload construction". The rule for
records came with `complete-ir-construction-lowering`, which removed "an implicit positional constructor based
on field order". The objection was to *implicit*: every record had one, whether or not its order meant anything.

The checker already has what `(10, 20)` needs. A literal such as `50%`, and a bare name in braces such as `end`,
have no type until the place where they are written gives them one. Both are left pending, and
`infer/units.rs` walks down from the place through `if`, lists, `for`, `??` and the rest to give them theirs.

## How others do it

| Language | With the name | Without it | What decides |
| --- | --- | --- | --- |
| Go | `Point{0, 80}` | `[]Point{{0, 80}, {25, 45}}` | The list's element type |
| C# | `new Point(0, 80)` | `new(0, 80)` | The expected type |
| C++ | `Point{0, 80}` | `{0, 80}` | The expected type |
| Swift | `Point(x: 0, y: 80)` | `.init(x: 0, y: 80)` | The expected type |
| Dart | `Offset(0, 80)` | `.new(0, 80)` | The expected type |
| Typst | | `(20%, 0pt)` | Nothing; it is an array |
| CSS | `translate(10px, 5px)` | `polygon(0 0, 50% 1rem)` | The function |
| Rust, F# | `Shape::Circle(5.0)`, `Circle 5.0` | | |

- Go shows the risk and the remedy. `go vet` warns about a struct from another package written without field
  names, because a new field breaks or changes it. It exempts a list of types that "will never" get another,
  `image.Point` among them. Declaring a type with `( )` is that list, kept by the type's author.
- C#'s default style drops the name where the type is apparent. That is where NX allows it.
- A pitch for `(1, 2)` in Swift drew the objection that a reader can't tell what it makes. The opt-in limits
  that to types meant for it, and hover answers the rest.

## Decisions

### 1. The declaration opts in, with parentheses

```nx
type Point = (x: float64, y: float64)     // by position or by name
type User = { name: string  age: int }    // by name
```

NX functions make the same distinction: `let f(x: int)` is called by position or as an element, and
`let <F x:int />` only as an element. The rules for the list are the ones a function's parameters have,
so there is nothing new to learn: commas and no trailing one, defaults, `?`, constraints, a `content` field, no type
parameters, and everything that a caller may omit at the end.

| | Function | Record or case |
| --- | --- | --- |
| Declared | `let area(width: float64, height: float64): float64 = { … }` | `type Size = (width: float64, height: float64)` |
| By position | `{area(200, 120)}` | `{Size(200, 120)}` |
| By name | `<area width=200 height=120 />` | `<Size width=200 height=120 />` |
| Without braces | no | a case, `rotate(45)`, or no name, `(200, 120)` |
| An empty list | `let f() = …` | an error; a case without fields has no list |

Comparing them found two faults in functions, which this change fixes so that both behave alike. An argument that
doesn't fit is reported at the whole call, as "Argument 1" for the second one, and not by its parameter. And
`let f(a: int, a: int)` is accepted, while a record and an element-style function report the second `a`.

Alternatives considered:

- *Every record.* It is what was removed. Swapping two `string` fields would break callers without a message.
- *Parentheses after the name*, `type Point(x: float64, y: float64)`, as C#, Kotlin and Scala write it. It looks more
  like a function and like `Point(10, 20)`. But every `type` says what it is after the `=`, `type User = { … }` and
  unions included, and with `=` only the brackets differ between the two kinds of record.
- *A modifier*, `positional type Point = { … }`. It says the same with one more keyword, and the declaration
  doesn't look like the use.
- *A function*, `let pt(x: float64, y: float64): Point`. It works today, but gives each type a second name,
  can't be left out, and doesn't help a union's cases.

### 2. One declaration, two forms

`Point(10, 20)` works where nothing is expected, and `(10, 20)` where a `Point` is. The bare form is better in
lists and in properties that say what they hold (`size=(200, 120)`), and the name is better everywhere else.
They are one feature: the bare form is the named one with the name left out, and an error for one can suggest
the other.

The name doesn't say which value is which. `Shadow(#0000001a, 0, 4, 6)` is as unclear as
`(#0000001a, 0, 4, 6)`. That is why the declaration opts in for both.

### 3. A union's case always has its name

`(10, 5)` where a `Transform` is expected could be a move or a scale, so it is an error that shows the names.
There is no search for the one case that fits, since a new case would then change what existing code means.

A case's own name is enough where its union is expected, as it is for a case without fields. In braces a
visible function of that name wins, a function-typed prop included, and `Transform.scale(2)` is then the case;
the error says so. A record of that name doesn't win, as it doesn't for a bare name.

A prop or variable that isn't a function doesn't win either, unlike for a bare name. It can't be called, so
`scale(2)` can only mean the case, and a component with a prop `scale` shouldn't have to
write its name in full.

### 4. Without braces, still a literal

`from=(0, 0)` and `transform=rotate(45)` need no braces. The rule for unbraced values is that a reader can
recognize them without knowing what is in scope, and it holds:

- Each value in unbraced parentheses is itself an unbraced value. `(idle, 20)` has the case `idle`, and
  an expression takes braces: `({x + 1}, 20)`.
- An unbraced `name(…)` is a case of the expected union and nothing else, just as the unbraced `end` is. It
  is never a function, and never a record: where a record is expected, the name says nothing new. So
  `at=Point(1, 2)` is an error that shows `at=(1, 2)`, and `at=f(1)` one that shows `at={f(1)}`.

Inside braces, everything is an expression: `{(x + 1, 20)}`.

### 5. The parenthesis touches the name

`Point(1, 2)` is a construction and `{Point (1, 2)}` is a list of two items, as calls already work. Parentheses
around one value only group it, so `(5)` is never a record. A record of one field can be declared, and
is written `Id("a")`.

### 6. The site decides, as it does for `50%`

A bare `(…)` is a third kind of pending value. The walk that serves the other two gives it the record type of
its place, and then checks each value at its field, where the same walk may continue: `((0, 0), (10, 20))` at a
`Segment`. So it reaches the same places, `==` included: `{p == (0, 0)}`.

At a union with an implicit case, it is read at that case's field, as `120` is. That stays one implicit
step, since `(…)` without a name is a spelling of the field's value and not a conversion.

A pending value at no type, at `object`, or at an abstract type is an error with its own code. The message
gives both ways out: a type for the declaration, or the name.

`??` follows the rule for `50%` too: the place types both sides, and one side doesn't type the other. Beside
`==` a plain value is never read as an implicit case, and neither is `(…)`.

### 7. The checker rewrites it to a record

After checking, the expression becomes the record literal that element syntax lowers to, with the values under
their fields' names and in their written order. Everything later sees one form. The rewrite runs where
the implicit cases' does and for the same reasons (`add-implicit-union-cases`, decision 9).

### 8. A base's fields are not in the list

`type Tagged extends Base = (tag: string)` would be constructed from fields declared in two places. The list
holds only the type's own fields, so a base may contribute only fields that can be omitted. A union's base
follows the same rule for its positional cases.

### 9. Visual sees an element

`(0, #f00)` is reported in the source tree as an `element` that refers to `GradientStop`, with the attributes
`offset` and `color`, all marked as positional. Rows, inspector, labels, editors, keys and list reordering
then work as they do for the long form, and moving a library type to `( )` loses nothing in Visual. The
alternative, a node kind of its own, would have to repeat each of these.

What differs is adding and removing: by position, only the next field can be added and only the last one removed.
Rewriting the value as an element to allow the others would surprise more than it helps.

### 10. Which library types

The rule for the style guide: `( )` for two to four fields whose order most readers know, and `{ }` for the rest.

| Type | Order | |
| --- | --- | --- |
| `Point`, `Size`, `Rect` | `x y`, `width height`, `x y width height` | yes |
| `Easing` | CSS `cubic-bezier` | yes |
| `GradientStop` | position, color | yes |
| `HttpParam` | name, value | yes |
| `Transform.translate`, `scale`, `rotate`, `skewX`, `skewY` | SVG's functions of these names | yes |
| `Transform.matrix` | SVG's, but six bare numbers | no |
| `Shadow` | five values, and CSS puts the color last | no |
| `Stroke`, `TextStyle`, token groups | none that is known | no |
| `Paint` | the gradients take four numbers and a list | no |

### 11. Values are still printed as elements

A printed value has no place that would give `(10, 20)` a type, and the long form names what it shows.

## Trial

The grammar was changed for all of this and generated. It needs two new declared conflicts, both for telling
`type A = (B)` from `type A = (b: B)`. All 204 `.nx` files outside the parser's own fixtures parse as before.

## Risks

- **Order becomes a promise.** Moving a field, or adding one before the end, changes what callers wrote, silently
  when the types agree. It is the author's choice, and the docs say so where they introduce the form.
- **`(a, b)` hides the type from someone reading a diff.** Hover, the opt-in and the style rule limit it.
- **Two ways to write a point.** The style guide prefers `( )` for these types, and Visual shows both alike.
- **Common names.** A function called `rotate` or `scale` hides the case in braces. The error shows the full name.

## Next

- **Actions**, so that a handler can write `ValueChanged(5)`.
- **A key** for a positional record, perhaps `type Option = (value: string, label: string) key value`. Until
  then such a type is declared with braces, or its lists match by position or by the loop's own `key`.
- **Records with type parameters**, such as `Pair("a", 1)`, which needs the arguments to be inferred.
- **Taking values apart** in `let`, `for` and patterns. `(a, b)` is free in all three.
- **`spring` for `spring()`** where every field of a case has a default.
- **Records where nothing is expected**, `let p = (10, 20)`, only if NX gets tuple types.