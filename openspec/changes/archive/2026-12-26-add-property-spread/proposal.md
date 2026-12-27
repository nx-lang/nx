## Why

A component that extends a base takes the base's props, and has to pass each one on by hand:
`<Pressable grow={grow} alignSelf={alignSelf} justifySelf={justifySelf} …>`. PortableUI's `UIElement`
has twelve such props. The trial's `Button`, `Switch` and `Input` pass on three, so
`<Button opacity=0.5>` and `<Button columnSpan=2>` compile and do nothing, with no message.

There is also no way to set several properties from one value. A look that several elements share, or
settings for a part inside a component, has to be written out property by property, although `T.Props`
and `T.Props.Update` already are such values.

The options that were compared are in https://claude.ai/artifact/3FRKhzJ9zuYkxrQS2PQiH7.

## What Changes

- **`props`,** inside a component or an element function, is its props as a value: a `Button.Props` in
  `Button`.
- **A spread in a property list,** `...X`, sets the properties that `X` holds:
  - `<Pressable ...props label={label}>` passes on each prop that `Pressable` has a property for;
  - `<Box ...cardLook padding=24>`, where `cardLook` is a record, sets the property named by each field.
- **Braces only where needed.** A name or a dotted path is written bare, `...theme.card`. Any other
  expression takes braces, `...{cardLookFor(size)}`.
- **The later one wins,** as in React. A property written before a spread that always sets it could
  never count, so it is an error.
- **Update records set only what they hold.** `<Box padding=8 ...changes>` keeps `8` unless `changes`
  has a `padding`. An optional record sets nothing when it is empty.
- **Nothing is dropped silently.** `...props` skips the props that the element doesn't have, and a component
  gets a warning for an inherited prop that it neither uses nor passes on. In a spread of any other record, a
  field with no property of its name is an error.
- **Fix:** a `T.Props.Update` value compiles in a module that uses `T.Props` nowhere else. Today it fails
  with `nx-ir-reference`.
- **Editors:** highlighting, completion after `...`, hover, and the Visual view.

No change to the IR format or the IR runtimes: after checking, a spread becomes the properties and conditional
fragments that NX has today, in the same place in the list.

## Capabilities

### New Capabilities

- `property-spread`: the spread entry, what `...props` and records set, which binding wins, its diagnostics,
  and the warning for unused inherited props.

### Modified Capabilities

- `component-props-type`: the value `props`; the update record of a props record can be used on its own.
- `property-list-fragments`, `content-properties`, `executable-code-generation`: a spread is an entry of a
  property list, and the duplicate rules leave room for it.
- `visualizer-declarations`: a visualizer's value can't hold a spread.
- `source-tree`, `source-edits`, `viewer`: a spread is a node, and edits and unset properties take it
  into account.
- `editor-language-service`, `editor-syntax-highlighting`: completion, hover and color.

## Impact

- `crates/nx-syntax`, `crates/nx-hir`, `crates/nx-types`, `crates/nx-codegen` (the fix,
  and the JavaScript and TypeScript emitters, for a prop read under a loop variable of its name and for a
  property set twice), `crates/nx-language-service`, `packages/language-protocol`, `packages/viewer`, `src/vscode`.
- Docs: the elements and functions reference, the style guide, `nx-grammar.md`, `nx-grammar-spec.md`.
- Existing sources keep their meaning, except that a component's prop, state field or loop variable can't be
  named `props`, and a module's own `props` is hidden in the bodies of components and element functions.
  Neither this repository nor ReachMe has one. Some components get the new warning.
- PortableUI's components can then replace their hand-written lists with `...props`.
