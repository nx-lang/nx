## ADDED Requirements

### Requirement: Other declarations cannot have a visualizer
Any target the record rule does not name SHALL be a diagnostic naming the target and saying it cannot
have a visualizer: a paren-style function, a value, an alias of a non-primitive type, a generic
record or component, and a derived declaration (`T.Update`, `T.Property` and the property union it
names, `T.State` and its companions, `T.Props` and its companions).

#### Scenario: A derived property union
- **WHEN** a module declares `type User = { name:string }` and `visualizer User.Property = <UnionVisualizer />`
- **THEN** analysis SHALL reject the declaration saying `User.Property` cannot have a visualizer

### Requirement: A case visualizer names one of its union's cases
A `CaseVisualizer`'s `case` SHALL name one of its union's cases that hold no properties, checked as
a bare name against the union, and a `CaseVisualizer` SHALL appear only in a `UnionVisualizer`.

#### Scenario: A case the union does not have
- **WHEN** a module declares `type Size = small | large` and `visualizer Size = <UnionVisualizer><CaseVisualizer case=huge description="big" /></UnionVisualizer>`
- **THEN** analysis SHALL report that `huge` is not a case of `Size`

#### Scenario: A case visualizer outside a union visualizer
- **WHEN** `Cup`'s `ElementVisualizer` holds a `CaseVisualizer`
- **THEN** analysis SHALL reject it as content that is not a `PropertyVisualizer`

### Requirement: Case descriptions merge by case
A union's descriptions SHALL resolve as its visualizer declarations apply, in the order other visualizer
declarations do: a later `CaseVisualizer` of a case SHALL replace the description an earlier one gave it,
an empty description SHALL clear it, and a case whose last description is empty, or that none gives a description, SHALL
have none.

#### Scenario: A later description wins
- **WHEN** a union's visualizer gives `person` the description `round mark` and a later `CaseVisualizer` in it gives `person` the description `circle`
- **THEN** `person`'s resolved description SHALL be `circle`

## MODIFIED Requirements

### Requirement: A visualizer declaration's target decides its visualizer record
The target of a visualizer declaration SHALL resolve, through the module's ordinary name resolution, to
a declaration the module can see, and the declaration's value SHALL have the visualizer record of the
target's kind as its type: `ElementVisualizer` for a record, an action (an inline emitted action
included) or a component, concrete, abstract or external; `ValueVisualizer` for an alias of a
primitive type; `FunctionVisualizer` for an element-style function; and `UnionVisualizer` for a
union. A target that does not resolve SHALL be reported as an unknown name.

#### Scenario: Each kind takes its record
- **WHEN** a module imports `@nx/visualizer` and declares `type Choice = { label:string }`, `type Color = string` and `component <Card title:string /> = { <Panel /> }`, with `visualizer Choice = <ElementVisualizer title=label />`, `visualizer Color = <ValueVisualizer format=color />` and `visualizer Card = <ElementVisualizer title=title />`
- **THEN** analysis SHALL accept all three visualizer declarations

#### Scenario: The wrong record for the kind
- **WHEN** a module declares `type Color = string` and `visualizer Color = <ElementVisualizer />`
- **THEN** analysis SHALL reject the value because `ElementVisualizer` is not `ValueVisualizer`

#### Scenario: A target that cannot have a visualizer
- **WHEN** a module declares `let answer = 42` and `visualizer answer = <ValueVisualizer format=id />`, and `type Range = { T:type start:T end:T }` and `visualizer Range = <ElementVisualizer />`
- **THEN** analysis SHALL reject both declarations, each with a diagnostic naming its target and saying it cannot have a visualizer

#### Scenario: A derived declaration is not a target
- **WHEN** a module declares `type User = { name:string }` and `visualizer User.Update = <ElementVisualizer />`
- **THEN** analysis SHALL reject the declaration saying `User.Update` cannot have a visualizer

#### Scenario: An emitted action is a target
- **WHEN** a module declares `component <Form emits { Submitted { email:string } } /> = { <Panel /> }` and `visualizer Form.Submitted = <ElementVisualizer title=email />`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: Element functions have presentation-only visualizers
- **WHEN** an element function declares a FunctionVisualizer icon
- **THEN** analysis SHALL accept it and reject ElementVisualizer for that function
- **AND** a paren-style function SHALL remain an unsupported visualizer target

#### Scenario: A union takes a UnionVisualizer
- **WHEN** a module declares `type Size = small | large` with `visualizer Size = <ElementVisualizer />`
- **THEN** analysis SHALL reject the value because `ElementVisualizer` is not `UnionVisualizer`

### Requirement: An editor hint that does not fit its property is a warning
Analysis SHALL report an `editor-hint-mismatch` warning at a hint that does not fit the type of the
property it resolves for, and a viewer SHALL ignore that hint: `editor=field`, `min`, `max` or
`step` where the type is not `int`, `int32`, `int64`, `float32`, `float64` or an alias of one;
`editor=dropdown` where it is not a union of cases with no properties;
`multiline` or `placeholder` where it is not a string or an alias of one; and a `ValueChoice` whose
`value` is not a number literal, signed or not, where the type is a number, or not a string literal
where it is a string, and any choice where the type is neither. A `ValueVisualizer`'s hint
SHALL be checked against its target. `min` greater than `max` SHALL be reported as an
`editor-hint-range` warning. The language service SHALL also report `editor-hint-range` for a range
that only merging empties, since that depends on the declarations a document merges with rather than
on one visualizer: where a visualizer's own `min` and `max` leave a range but the resolved ones, with
its base's, an earlier visualizer's or its alias's, do not, the warning SHALL be at the `min` or `max`
it writes that is in force. These SHALL be warnings, not errors, since a hint never changes what a
program means.

#### Scenario: A field on a string
- **WHEN** `Card`'s visualizer has `<PropertyVisualizer property=title editor=field />` and `title` is a `string`
- **THEN** analysis SHALL report `editor-hint-mismatch` at `editor=field`

#### Scenario: A string choice for a number
- **WHEN** `Card`'s visualizer has `<PropertyVisualizer property=padding><ValueChoice value="wide" /></PropertyVisualizer>` and `padding` is an `int`
- **THEN** analysis SHALL report `editor-hint-mismatch` at `value="wide"`

#### Scenario: An empty range
- **WHEN** a `ValueVisualizer` sets `min=10 max=0`
- **THEN** analysis SHALL report `editor-hint-range`

#### Scenario: A range that merging empties
- **WHEN** `Spacing` is hinted `min=0 max=64` and `Card`'s visualizer has `<PropertyVisualizer property=padding min=100 />`, where `padding` is typed `Spacing`
- **THEN** the language service's diagnostics SHALL include `editor-hint-range` at `min=100`, and the resolved `padding` SHALL have neither a minimum nor a maximum
