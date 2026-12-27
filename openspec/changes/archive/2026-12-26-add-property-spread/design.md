## Context

A property list holds `name=value` entries and conditional fragments. The checker rejects a property
that two entries can supply on one path. Conditional fragments run through the IR's `$spread` bags,
whose names must be known when the module is compiled.

A component's inherited props are plain names in its body. `T.Props` is a record of a component's
props, and `T.Props.Update` a patch of it that holds only the fields that were written.

## Goals / Non-Goals

**Goals:** pass on a base's props with one entry; set properties from a record; report what would be
lost; add nothing to the IR format or the runtimes.

**Non-Goals:** passing on emitted actions; spreads in `with { … }`, `provide` blocks, calls or
sequences; records whose fields are not known when compiling; removing fields from a spread.

## Decisions

### 1. `...X`, with braces only around longer expressions

After `=`, a bare word is a union case, so expressions need braces there. Nothing like that can follow
`...`, so a name or a dotted path is clear without them. Anything longer needs braces to show where it
ends: `...f(x) y=1` and `...a - b` would otherwise depend on what follows.

*Alternatives.* `{...x}`, React's spelling: in NX, braces hold a value, not an entry. `...{x}` always:
more to type for the usual case, and it made two forms out of one.

`...` is also the whole parameter list of a function type, `<function ... />`. A spread takes an operand
and stands in an element's property list, so the two never meet.

### 2. `props` is the component's props, and `...props` passes on what fits

React's `{...props}`, Vue's `v-bind="$props"` and Svelte 4's `$$props` do this, so the name and the idea are
known. NX has the type already, `Button.Props`; `props` is the value of it.

`...props` sets only the properties that the element has. In React, props that were meant for the outer
component leak into the inner one, and removing them by hand is the usual pattern. NX knows both
declarations when it compiles, so it leaves them out, and the warning of decision 5 reports an inherited prop
that ends up nowhere.

Props are matched by name, so an own prop goes along when the element has one of the same name: a `Field`
with a `label` that holds `<Button ...props>` gives the button its label. That is usually wanted, as with
`enabled`. Where it isn't, a property written after the spread overrides it, a prop of another type is an
error, and hover lists what is passed.

`props` holds only props, the component's own and the inherited ones. State fields and loop variables aren't in
it, as in React, so state reaches a child only where the body writes it: `<Button ...props pressed={pressed}>`.

A prop, a state field or a loop variable can't be named `props`, as nothing can be named `env`, so `...props`
always means one thing. They can still hide a prop's plain name: inside `for opacity in …`, `opacity` is the
loop's and `props.opacity` the component's. The same goes for a state field that has a prop's name, which NX
accepts today.

Only the bare operand skips what doesn't fit. `...{props}` would look the same and be stricter, so it is an
error that shows `...props`; `...{props with { … }}` is a spread of a record like any other.

*Alternative: the name of a base,* `...UIElement`, for the props that came from it. It passes on exactly one
base's props and never matches by accident. But we know of no UI language in which a
type's name stands for values, it looks like a value and isn't one, it needs rules for a clash with a value of the same
name, and it can't pass on own props. `...props` covers what it was for, since the element that extends only
`UIElement` takes only those.

*Alternative: only inherited props.* Safer by a little, but `enabled` would still be written by hand, and
`props` would mean something else after `...` than elsewhere.

### 3. Later wins, and a dead property is an error

NX rejects a duplicate property today, and that stays for two written properties. A spread is where a
value is meant to be overridden, so order decides there, as in React:

| Written | Result |
| --- | --- |
| `...look padding=24` | 24 |
| `padding=8 ...look`, where `look` always sets `padding` | error: 8 can never count |
| `padding=8 ...changes`, where `changes` is an update record | `changes`'s value if it has one, else 8 |
| `...a ...b` | `b`'s value where it sets one, else `a`'s |
| `...look if wide { padding=24 }` | 24 if wide, else `look`'s |

TypeScript reports the same mistake for object spreads. Two spreads that overlap are not an error,
since each usually also sets something the other doesn't.

`...props` always sets the props that fit, defaults included, because a component can't tell whether its
caller wrote a value. So the caller's value can't win over one the body writes on the same element. The
body can combine them: `<Pressable ...props opacity={opacity * 0.5}>`.

*Alternative: the caller wins,* as in Vue, QML and Slint. NX would have to track which props a caller
wrote, in both runtimes, and the body could no longer combine the two values.

### 4. For other records, a field without a property is an error

`...props` is a whole that is meant to be passed on in part. A record such as `...person` or `...cardLook` was
chosen for this element, so a field that doesn't fit is more likely a mistake: TypeScript allows it, and the
value is lost without a word. The message lists every such field. On an element with no declaration, any name
is a property, so every field is accepted.

A field named like a handler of the element, `onSaved`, is an error too. Written out, it would become the body
of a handler, which is not what a record's field means.

### 5. A warning for inherited props that go nowhere

A spread that is forgotten would leave today's silence. So a component with a body warns when an inherited
prop is neither read nor passed on to an element that takes it. One warning, at the `extends` clause, names
all of them and suggests `...props`.

It applies to inherited props only: a base is a contract that the author agreed to as a whole, while a
prop of the component's own that isn't used is a different question. It is a warning since the program
still means something, and a host may read the props of a component it places itself.

### 6. A spread becomes existing entries, in its own place

The checker keeps a spread as one entry, so an update record with twenty fields doesn't multiply the
paths that conditional fragments already enumerate. After checking, a rewrite beside the one for `with`
replaces each spread, where it stands, with entries that NX has today:

| Spread of | becomes |
| --- | --- |
| `props` or a record `X` | `f={X.f}` for each field |
| an update record, field `f` that can't be cleared | `if X.f? { f={X.f} }` |
| an update record, field `f` that can be cleared | `if` `changed(X)` holds `f` `{ f={X.f} }` |
| an optional `X` | the above, under `if X? { … }` |

Nothing else in the list moves or is copied. Both IR runtimes, sessions and generated code already apply a
property list in its written order and let the later value stand; only the checker stops two entries from
setting one property. So `padding=8 ...changes` needs no "unless `changes` sets it" around the 8. This was
tried with that check turned off: properties before and after fragments that set the same ones, on an external
and on an authored component, gave the same results in the Rust and TypeScript IR runtimes, in both sessions
over state changes, and in generated JavaScript. A session wrote only the properties that changed and kept the
state of the components.

The rewrite follows these rules:

- **Two plain entries never set one property,** which the IR's templates forbid. A spread's field that a later
  entry always sets is left out, as is a content field when the element has a body.
- **An element as a property's value is wrapped when a spread may override it.** Sessions refuse a
  constructed element that shares its property with a spread. `icon=<Icon /> ...changes` becomes
  `if true { icon=<Icon /> } …`, which makes it a value like one in any fragment.
- **Conversions are recorded.** Writing a value at a property may widen it, wrap it in an implicit case, or add
  a constraint check. The checker keeps these by the expression it saw, and a spread's `X.f` doesn't exist yet
  then. So it records, for each spread and field, what the property needs, and the rewrite applies it to the
  entries it makes.
- **An operand in braces, or read from `env`, is bound once,** with the internal `let` that `with` paths use.
  In the IR that `let` is a loop over the value, so an empty value would drop the element and a list repeat it.
  The rewrite therefore binds a holder that is always one value, and reads the operand from its field. The
  holder is an element with no declaration, `$spread`, so the module needs no type for it. With an operand
  that is empty, in a fragment that is off, or an update record with no, one or several changed keys, the
  element is made once, and it keeps its state as they change.
  A fragment can't hold a `let`, so it goes around the element, inside the element's `env.` overrides, which the
  operand sees. For a spread in a fragment, it is evaluated under the same tests, as an `if` or `match` of that
  shape, and is empty otherwise. Those tests then run twice. They have no effects, so that costs time only.
- **`changed(X)` is bound once for each spread** that has a field that can be cleared, in the same holder. NX
  has no test for "holds this key", so the rewrite writes it as a loop over the keys.
- **A prop is read as the prop,** also where a loop variable or a state field has its name. Generated JavaScript
  reads props by their plain names today, so its emitter needs a name that neither can hide.
- **`props` as a value** becomes `props.f` → the prop `f`, and elsewhere a `T.Props` made of all of them.

*Alternative: a spread of any record in the IR.* The `$spread` entry looks made for it, but templates
list the fields that a spread can set and find them in the bags under it. A new kind of bag would need a
feature flag and work in both runtimes, to save entries that are cheap.

*Alternative: settle every override when compiling,* with the opposite of a spread's test around each earlier
entry. That needs no overlap at run time, but entries move between branches or are copied, an element's state
is lost when a test flips, and tests repeat.

### 7. Editing with spreads

`addProperty` writes after the last entry of the tag. That is already the right side of a spread, so a
value set in the Visual view wins. A property that comes only from a spread isn't written on the element,
so it can still be added, and it is listed with the unset ones, marked with the spread it comes from.

The source tree gives each spread the properties it always sets, those it may set, and those it would set had
a later entry not. The last list tells the Visual view that removing a written property leaves the spread's
value, so its menu says "Reset to ...props" there, and that the property isn't required.

## Risks / Trade-offs

- **Matching by name.** A prop added later to the inner element starts to receive the outer prop of that name.
  A type mismatch is an error; otherwise only hover shows it. This is the price of `...props` in every
  framework that has it.
- **More properties on each element.** With PortableUI's bases, `...props` gives the outermost element of a
  component at least twelve property reads, most of them defaults. A list of 1,000 components, each of which
  extends a base with twelve numbers and is given one of them, starts in (median ms in TypeScript, mean in
  Rust, on the same cloud machine):

  | the component passes on | TypeScript session | Rust session |
  | --- | --- | --- |
  | nothing | 13 | 11 |
  | three props, by hand | 18 | 17 to 26 |
  | all twelve, by hand | 36 | 37 to 39 |
  | `...props` | 37 | 37 to 40 |

  So a spread costs what the same properties cost by hand, about 2 µs for each when the session starts.
  A prop that no caller in the program writes could be left out by the compiler; `specs/future.md` has it.
- **An update record becomes a fragment for each field that is not known.** A twenty-field record gives
  twenty, and each field that can be cleared adds a loop over the changed keys. When the record is a
  construction in the same module, its fields could be read off it; that is left until it shows in a profile.
- **A holder for some spreads.** An element whose spread has an operand in braces or from `env`, or a field that
  can be cleared, makes one small record each time.
- **New warnings in existing code.** The repository's own sources are fixed in this change. ReachMe's
  are reported with the change.
- **`...` reads as "left out" in prose.** Docs use a spread only in examples that show its operand.

## Open Questions

- Should the warning have a way to turn it off for one component? None is proposed: NX has no such
  syntax yet, and any read of the prop is enough. Tests in this repository that declare a base with props and
  expect no diagnostics need an edit; most extend bases without props.
- Should a spread that later entries override completely be reported? It has no effect, like a dead property.
  Not proposed: two spreads that overlap by chance would start to fail when a field is added.
- Later: passing on a base's emitted actions, and a spread in `with { … }`.
