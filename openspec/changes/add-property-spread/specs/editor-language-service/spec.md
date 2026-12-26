## ADDED Requirements

### Requirement: Language service completes and explains spreads
After `...` in a property list, completion SHALL offer `props` where it is defined and the element has a
property for one of the props, and the values in scope whose type is a record or update record with no field
that the element lacks. Where an entry can start, completion SHALL offer `...props` while the component has
inherited props that it does not use. Hover on a spread SHALL show the properties that it sets, with their
types, and which of them later entries override; for `...props` it SHALL also name the props that the element
has no property for. Go to definition on the operand SHALL lead to its declaration, and on `props` to the
enclosing declaration. Completion of property names SHALL still offer a property that only an earlier spread
sets, and SHALL NOT offer one that a later spread always sets.

#### Scenario: Completion after the dots
- **WHEN** the cursor is after `<Pressable ...` in a component that extends `UIElement`, in a module that declares `let pressLook = <Pressable.Props.Update enabled=false />` and `let title = "Hi"`
- **THEN** completion SHALL offer `props` and `pressLook`, and not `title`

#### Scenario: Hover
- **WHEN** the cursor is on `...props` in `<Pressable ...props opacity=0.5 />`, in a component with a prop `label` that `Pressable` lacks
- **THEN** the hover SHALL list the props it passes, say that `opacity` is overridden, and say that `label` is not passed
