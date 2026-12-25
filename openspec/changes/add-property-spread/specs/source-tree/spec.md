## ADDED Requirements

### Requirement: Spreads are described
A spread SHALL be a node with the role `spread`, in source order among the element's attributes, with its
operand as its child. A base SHALL be a `reference` to the base's declaration. The node SHALL carry the
names of the properties that it always sets and of those that it may set, without the ones that a later
entry always sets. The tree SHALL have no `attribute` nodes for those properties. The key segment of the
node SHALL be `$spread` with its position among the element's spreads, as `$spread[0]`, which no property
can spell.

#### Scenario: A spread between attributes
- **WHEN** a document holds `<Box key="a" ...cardLook padding=24 />`, where `cardLook` is a `Box.Props.Update`
- **THEN** the element SHALL have an `attribute`, a `spread` and an `attribute`, in that order
- **AND** the spread SHALL refer to `cardLook`, always set nothing, and may set `Box`'s properties except `padding`

#### Scenario: A base
- **WHEN** a component's body holds `<Pressable ...UIElement />`
- **THEN** the spread's child SHALL be a `reference` to `UIElement`, and the node SHALL list `UIElement`'s props as always set
