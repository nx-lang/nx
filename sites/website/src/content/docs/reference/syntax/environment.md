---
title: 'Environment values'
description: 'Values a program reads from where it is placed: declaring, reading and providing them.'
---

An **environment value** is a value with a type and a default that any body can read without it
being passed down as a property: the color mode, the locale, the spacing scale. A part of the
output can override it for everything inside, and the host can set it for the whole program.
Design-system tokens are environment values.

## Declaring a value

```nx
export type ColorMode = light | dark

/// The color scheme the program is shown in.
export environment colorMode: ColorMode = light

/// The gap between items, in pixels.
export environment space: int = 4
```

- `environment name: Type = default` declares one at the top level of a module. The type and the
  default are both required.
- `export` and `private` work as they do on a `let` value. Without one, the value is internal to
  its library.
- `environment` is a keyword only at the start of a declaration, so a field named `environment`
  keeps working.

## Reading a value

`env.name` reads a value, and its type is the declared type. A member access after it reads a field:

```nx
type Palette = { accent: string surface: string }

environment color: Palette = <Palette accent="#2563eb" surface="#ffffff" />
environment space: int = 4

let gap() = { env.space * 2 }
let accent() = { env.color.accent }
```

- The name is found among the environment values the module can see: its own, the internal ones of
  its library, and the exported ones of every module it imports, under any alias. A read is never
  qualified by the alias: `env.space`, not `design.env.space`.
- A name that matches none is `unknown-environment-value`. A name two imported modules both export
  is `ambiguous-environment-value`, naming both.
- A value that is a function is called with a tag, `<env.buttonTemplate label="Save" />`. See
  [Invoking a function-typed value](/reference/syntax/functions#invoking-a-function-typed-value).
- `env` is reserved. A declaration, parameter, `for` item or property named `env` is `reserved-name`.
  A record field named `env`, read as `x.env`, still works.

## Overriding a value for an element

An `env.` attribute overrides a value for an element and everything inside it, on any element:

```nx
type ColorMode = light | dark
environment colorMode: ColorMode = light

component <Label text: string /> = {
  <span class={if env.colorMode is { light => "ink" dark => "paper" }}>{text}</span>
}

component <Footer /> = {
  <section env.colorMode=dark>
    <Label text="About" />
    <Label text="Contact" />
  </section>
}
```

- The override reaches the components inside any element, an external component's content
  included, though the element's own output carries nothing for it.
- The attribute is not a property: it is not checked against the element's props, doesn't satisfy a
  required one, and doesn't appear in the element's fields.
- `env.name.field=value` overrides one field of a record value and keeps the rest.
- Overrides of one value on one element apply in the order written, each on the result of the one
  before.

## `provide` blocks

`provide` overrides values for an expression, which is its body. It is written wherever an
expression or markup content can be:

```nx
environment locale: string = "en-US"

let label() = { env.locale }
let french() = { provide env.locale="fr-FR" { label() } }
```

In an element's content, a block sits among the other children:

```nx fragment
<Page>
  <Intro />
  provide env.colorMode=dark {
    <Footer />
  }
</Page>
```

Content text can't begin with `provide env` followed by `.` or a space, since that starts a block;
other text with the word, such as "provide feedback", "provided" or a bold `<b>provide</b>`, is still
text. A block starts a content item, so it comes first in the content or right after an element or a
`{…}` value. After prose it is read as more prose: `Intro text provide env.x=1 { … }` is text and a
braced value, so put the text in an element or a `{"…"}` value first, as you would for `if` and `for`.

`provide` begins a block wherever it starts an expression, so it can't be the name of a
declaration, parameter or binding (`reserved-name`); a record field named `provide` still works.

`french()` is `"fr-FR"`: a function has no environment of its own, and reads in the environment of
the call. An element with `env.` attributes means a `provide` with the same overrides around the
element.

### Computed where it is read

An override's value that reads the environment is computed where the value is read, not where the
override is written. Inside it, a read of the value it overrides sees the sources outside the
override, so it can build on the value it replaces:

```nx
environment space: int = 4

let doubled() = { provide env.space={env.space * 2} { env.space } }
```

`doubled()` is `8`. Because the value is computed at the read, a value it reads that is overridden
nearer the reader is the nearer one:

```nx
environment space: int = 4
environment gap: int = 0

let nested() = { provide env.gap={env.space * 2} { provide env.space=1 { env.gap } } }
```

`nested()` is `2`, not `8`: `gap` means "twice the space here", wherever it is read. Locals the
value reads keep the values they had where the override was written. A value that reads no
environment value, such as `env.locale="fr-FR"`, is the same wherever it is read.

### Bundles in a block

`provide env with` applies a bundle, an `env.Update` value, to the body:

```nx
environment space: int = 4
environment gap: int = 0

let dense: env.Update = <env.Update space=2 gap={env.space * 3} />

let list() = { provide env with dense { env.gap } }
let tighter() = { provide env with dense with { space=1 } { env.gap } }
let inline() = { provide env with { space=3 } { env.space } }
```

- The bundle may be a name, a call, an element or a braced expression, and `with` steps after it
  apply their entries after the bundle's. A field list right after `env with` is an inline bundle.
- The bundle's entries are computed where a value is read, like any override, so `list()` is `6`:
  `dense`'s `gap` reads the `space` the bundle sets. `tighter()` is `3`.
- A value or field the bundle doesn't set falls through to the sources outside it, so a bundle
  patches the place around it rather than resetting values to their defaults.
- A block holds `env.` overrides or one `env with` chain, never both. To set a value beside a
  bundle, write it as a step: `provide env with dense with { locale="fr-FR" } { … }`. A mixed block
  is a syntax error that suggests that chain, in the order written.
- `env with` is written only after `provide`; elsewhere it is `reserved-name`.

## App-wide values in the main module

The main module, the entry module the host runs, can set values for the whole program:

```nx fragment
import "./design.nx"

provide env.space = 8
provide env.color.accent = "#e11d48"
```

A module that another module imports, or a library module that exports a declaration, can't
contain a top-level `provide`; each one is `provide-outside-main-module`. A module nothing imports, such as a library's own `app.nx` for
previews, may contain them, and they take effect only when it is the entry module.

### Bundles

An `env.Update` value is a bundle of overrides. A module can build one and the main module can apply
it with `provide env with`:

```nx fragment
// brand.nx
import "./design.nx"

export let theme: env.Update = <env.Update space=12 color=<Palette.Update accent="#e11d48" /> />
```

```nx fragment
// app.nx
import "./brand.nx" as brand

provide env with brand.theme
provide env with brand.theme with { radius=0 }
```

Each field of `<env.Update>` names an environment value as an `env.` read does, and a record value
takes that record's `.Update` type, so a bundle can set some of its fields. A bundle remembers which
declarations it means, so it applies to the right values in a main module that doesn't import them.
`bundle with { … }` and `bundle with other` are bundles too, with the right side's entries after the
left's, so a bundle can be built from another and passed around as a value.

## Which value a read sees

Environment values work like React context, SwiftUI's environment and Compose's
`CompositionLocal`: markup reads a value from where it ends up in the UI. A `Card` that provides
`env.surface` themes the content passed into it:

```nx
type Surface = light | dark
environment surface: Surface = light

component <Card content body: Element+ /> = {
  <section class="card">{ provide env.surface=dark { body } }</section>
}

// The `p` ends up inside Card's provide, so its class is "dark".
let saved() = { <Card><p class={env.surface}>Saved</p></Card> }
```

Two things are also the same as on those platforms:

- A handler is the author's code. It sees the state and environment where it is written, as a React
  callback closes over its parent's scope (see [In an action handler](#in-an-action-handler)).
- A condition or loop written in content runs where it is written, as in JSX and SwiftUI view
  builders. A choice that must follow the place goes in a component:

```nx fragment
// Picks by the caller's surface: the `if` runs where it is written.
let callers() = { <Card>{ if env.surface is { dark => <LogoDark /> light => <LogoLight /> } }</Card> }

// Picks by the surface Card places it under: the choice is inside `Logo`.
component <Logo /> = { if env.surface is { dark => <LogoDark /> light => <LogoLight /> } }
let placed() = { <Card><Logo /></Card> }
```

What differs is short. There is no `useContext` or `@Environment` declaration: any `env.x` inside
markup reads at the place. And the rule holds however markup travels: through a `let`, a helper
function's result or a record field, it still reads where it is finally placed.

When nothing around the place sets a value, a read takes the host's root value, then the main
module's provides (a later one first), then the declaration's default. An override that sets one
field takes the rest of the value from those.

## In an action handler

A handler reads the environment where it is written, not where it is placed:

```nx
environment mode: string = "outer"

component <Page /> = {
  state { last: string = "" }
  <Button env.mode="attr" label="Attr" onTapped=<State.Update last={env.mode} /> />
}
```

A tap sets `last` to `"attr"`. A handler written in a parent and passed to a child doesn't see the
overrides inside the child. A child that wants its parent to know a value of its environment puts
it in a field of the action it emits, as `<LocaleList.Picked item={item} locale={env.locale} />`.

### Details

- **Operations that run markup.** A member read, a field pattern, `==`, `!=` and text interpolation
  of markup run it in the environment of the operation, so `<Card>{ a == b }</Card>` compares what
  `a` and `b` give at the comparison. Counting, indexing and other sequence operations don't run it.
- **Settling into state.** Markup written to state, put in an emitted action or returned by a
  handler is run there, in the handler's environment, and stored as its result.
- **Errors at the place.** An error in placed markup, such as a failed read or an override cycle, is
  reported when the markup runs at its place, not where it is written. Markup that is never placed
  never runs.
- **A component's own output.** Markup a component returns as its result is already at its place
  and runs as it is evaluated; only markup passed elsewhere waits for its place.
- **Defaults.** A default, and the value of a main-module provide, is evaluated each time a read uses
  it, in the environment of the read, so a default that reads another value follows its overrides. A
  default that can read its own value is rejected with `environment-cycle`. An override that reads
  the value it sets is fine: it sees the sources after it. A cycle an override placed by another body
  closes while the program runs fails with the runtime error `nx-ir-environment-cycle`.

## Root values from the host

A host sets root values by name when it evaluates a program, and they are checked against the
declared types. `nxlang run` takes them with `--env`:

```sh
nxlang run app.nx --env colorMode=dark --env locale=fr-FR
```

A value declared `string` is its text as written, so `--env version=1.0` is the string `1.0`. Any
other value is JSON, or a bare word, read as a union case's name or a string. An unknown name, or one
two environment values share, is an error before the program runs. NX code has no way to read the
operating system's environment.

## In the editor

- Completion after `env.` offers the values the module can see, with their types and documentation,
  and after `env.name.` the fields of the value.
- Hover on a read or an override shows the declaration, `environment space: int = 4`, and its
  documentation.
- Hover on a function, value or component lists the environment values it reads, directly or through
  the functions and values it calls.
- Hover on a top-level `provide`, or on a block's `env with`, lists what it sets, following a
  bundle to its `<env.Update>` and through its `with` steps.
- Completion in a bundle's field list, `provide env with { … }` or `theme with { … }`, offers the
  environment values, and after `name.` the fields of the value.
