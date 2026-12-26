## ADDED Requirements

### Requirement: Language service completes and explains spreads
After `...` in a property list, completion SHALL offer the bases that the enclosing component extends, when
the element has all of their props, and the values in scope whose type is a record or update record with no
field that the element lacks. Where an entry can start, completion SHALL offer `...` with the closest such
base while the component has inherited props that it does not use. Hover on a spread SHALL show the properties
that it sets, with their types, and which of them later entries override. Go to definition on the operand
SHALL lead to its declaration. Completion of property names SHALL still offer a property that only an earlier
spread sets, and SHALL NOT offer one that a later spread always sets.

#### Scenario: Completion after the dots
- **WHEN** the cursor is after `<Pressable ...` in a component that extends `UIElement`, in a module that declares `let pressLook = <Pressable.Props.Update enabled=false />` and `let title = "Hi"`
- **THEN** completion SHALL offer `UIElement` and `pressLook`, and not `title`

#### Scenario: Hover
- **WHEN** the cursor is on `UIElement` in `<Pressable ...UIElement opacity=0.5 />`
- **THEN** the hover SHALL list `UIElement`'s props and say that `opacity` is overridden
