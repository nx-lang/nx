## MODIFIED Requirements

### Requirement: An inherited prop that a component never uses is a warning
A component with a body that inherits props SHALL get the warning `unused-inherited-prop` when some of
them go nowhere. A prop is used when the component's declaration reads it by name or as `props.name`, when
it uses `props` as a whole value, which uses every prop, or when a `...props` is on an element that has a
property for it, whether or not a later entry replaces it there. The element's body content is not such an
entry: an inherited content prop that the body replaces SHALL NOT count as used. Reading a loop variable
or a state field of the same name is not a use. There SHALL be one warning for a component, at its
`extends` clause, that names those props. It SHALL suggest `...props`, except for a content prop that a body
replaces after `...props`, of which it SHALL say that. An abstract component, an external component and a
component's own props SHALL NOT be warned about.

#### Scenario: Props that go nowhere
- **WHEN** a component extends `UIElement`, whose props are `opacity`, `grow` and `key`, and its body reads only `grow`
- **THEN** checking SHALL succeed with one warning that names `opacity` and `key` and suggests `...props`

#### Scenario: Passed on
- **WHEN** the body holds `...props` on an element that extends `UIElement`
- **THEN** there SHALL be no such warning

#### Scenario: Skipped by the spread
- **WHEN** a component extends `LayoutElement`, which adds `columnSpan` to `UIElement`, and its body's only use of its inherited props is `...props` on an element that extends `UIElement` only
- **THEN** the warning SHALL name `columnSpan`

#### Scenario: Replaced on purpose
- **WHEN** a component inherits `transition` and its body holds `<Popup ...props transition=fade />`, where `Popup` has a `transition`
- **THEN** there SHALL be no warning for `transition`

#### Scenario: Content replaced by the body
- **WHEN** a component inherits the content prop `child` and its body holds `<Box ...props><Header /></Box>`, whose content prop is `child`
- **THEN** the warning SHALL name `child` and say that the content of `<Box>` replaces it
