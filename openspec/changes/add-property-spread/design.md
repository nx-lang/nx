## Context

A property list holds `name=value` entries and conditional fragments. The checker rejects a property
that two entries can supply on one path. Conditional fragments run through the IR's `$spread` bags,
whose names must be known when the module is compiled.

A component's inherited props are plain names in its body. `T.Props` is a record of a component's
props, and `T.Props.Update` a patch of it that holds only the fields that were written.

## Goals / Non-Goals

**Goals:** pass on a base's props with one entry; set properties from a record; report what would be
lost; add nothing at run time.

**Non-Goals:** passing on emitted actions; spreads in `with { … }`, `provide` blocks, calls or
sequences; records whose fields are not known when compiling; removing fields from a spread.

## Decisions

### 1. `...X`, with braces only around longer expressions

After `=`, a bare word is a union case, so expressions need braces there. Nothing like that can follow
`...`, so a name or a dotted path is clear without them. Anything longer needs braces to show where it
ends: `...f(x) y=1` and `...a - b` would otherwise depend on what follows.

*Alternatives.* `{...x}`, React's spelling: in NX, braces hold a value, not an entry. `...{x}` always:
more to type for the usual case, and it made two forms out of one. `...props` for all of a component's
own props: it also passes on `label` or `template`, which the inner element may not have.

`...` is also the whole parameter list of a function type, `<function ... />`. A spread takes an operand
and stands in an element's property list, so the two never meet.

### 2. A base names the props that came from it

`...UIElement` stands for `p={p}` for each prop `p` of `UIElement`, its own bases' included. The base can
be any the component extends, at any distance, so a component that extends `LayoutElement` can pass on
only `UIElement`'s part. It can go on any element in the body, more than once.

A top-level name is unique in a module, so a base and a value only meet when a prop, state field or
loop variable has the base's name. That is an error rather than a rule about which one is meant.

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

`...UIElement` always sets its props, defaults included, because a component can't tell whether its
caller wrote a value. So the caller's value can't win over one the body writes on the same element. The
body can combine them: `<Pressable ...UIElement opacity={opacity * 0.5}>`.

*Alternative: the caller wins,* as in Vue, QML and Slint. NX would have to track which props a caller
wrote, in both runtimes, and the body could no longer combine the two values.

### 4. A field without a property is an error

React passes everything on, and TypeScript allows extra fields in a spread. Dropping one silently is
the problem this change is meant to solve, and NX knows both types. The message lists every such field.
On an element with no declaration, any name is a property, so every field is accepted.

### 5. A warning for inherited props that a component ignores

A spread that is forgotten would leave today's silence. So a component with a body warns when it never
reads a prop that it inherits, anywhere in its declaration. One warning, at the `extends` clause, names
all of them and suggests `...Base` for the closest base that covers them.

It applies to inherited props only: a base is a contract that the author agreed to as a whole, while a
prop of the component's own that isn't used is a different question. It is a warning since the program
still means something, and a host may read the props of a component it places itself.

### 6. A spread is compiled away after checking

The checker keeps a spread as one entry, so an update record with twenty fields doesn't multiply the
paths that conditional fragments already enumerate. After checking, a rewrite beside the one for `with`
turns each spread into existing entries, walking the list from the end:

- A field that a later entry always sets is left out.
- A field from a base or a required record becomes `f={X.f}`.
- A field from an update record becomes `if X.f? { f={X.f} }`. A field that is not optional in the
  target can't be present and empty, so the test is exact. For an optional field, present and empty
  means "clear it": that only differs from absent when an earlier entry sets the same property, and
  there the test is whether `changed(X)` holds the field.
- A record that may be empty puts its fields under `if X? { … }`.
- An earlier property that a later spread may set is put under the opposite test, in whichever
  fragment it stands. A spread's field that a later fragment may set moves into that fragment's other
  branches.

An operand in braces is bound once with the internal `let` that `with` paths use, around the element, or
as an `if` or `match` of the same shape when the spread stands in a fragment, so that it still runs only
on its path. A name or path is read where it is needed.

So images, both runtimes, sessions and generated code see only what they have today.

*Alternative: a spread of any record in the IR.* The `$spread` entry looks made for it, but templates
list the fields that a spread can set and find them in the bags under it. A new kind of bag would need a
feature flag and work in both runtimes, to save entries that are cheap.

### 7. Editing with spreads

`addProperty` writes after the last entry of the tag. That is already the right side of a spread, so a
value set in the Visual view wins. A property that comes only from a spread isn't written on the element,
so it can still be added, and it is listed with the unset ones, marked with the spread it comes from.

## Risks / Trade-offs

- **More properties on each element.** `...UIElement` gives the outermost element of a component up to
  twelve property reads, most of them defaults. Measure a list of 1,000 components with and without it,
  in both runtimes, before merging. If it costs too much, a prop that no caller in the program writes
  could be left out by the compiler.
- **An update record becomes a fragment for each field that is not known.** A twenty-field record gives
  twenty. When the record is a construction in the same module, its fields could be read off it; that is
  left until it shows in a profile.
- **New warnings in existing code.** The repository's own sources are fixed in this change. ReachMe's
  are reported with the change.
- **`...` reads as "left out" in prose.** Docs use a spread only in examples that show its operand.

## Open Questions

- Should the warning have a way to turn it off for one component? None is proposed: NX has no such
  syntax yet, and reading the prop is enough.
- Later: passing on a base's emitted actions, and a spread in `with { … }`.
