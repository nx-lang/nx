# visualizer-declarations Specification

## Purpose
Defines visualizer declarations: `visualizer Target = <…Visualizer …/>` module members, written beside a
type or in any module that can see it, that tell a viewer how to present a record, action, component,
alias or element-style function. Covers which targets can have one, how the value is checked against `@nx/visualizer`, how
declarations merge along inheritance and across the program and the host's modules, and their diagnostics.

## Requirements

### Requirement: A `visualizer` declaration presents one declaration
The system SHALL accept, as a module member, a visualizer declaration `visualizer Target = Value`, where
`Target` is a type name, qualified or not, and `Value` is an expression. `visualizer` SHALL be a keyword
only as the first token of a module member, so a prop, field, parameter, binding or function named
`visualizer` SHALL keep working. A visualizer declaration SHALL take no visibility modifier, SHALL declare no
name, and SHALL NOT be referable from any expression or type. Analysis SHALL type-check its value
like any other module member. A visualizer declaration SHALL NOT be lowered to NX IR, SHALL NOT be
evaluated by any runtime, and SHALL NOT change the module's exports or
declaration schema.

#### Scenario: A visualizer beside its type
- **WHEN** a module imports `@nx/visualizer` and contains `type Choice = { value:string label:string }` followed by `visualizer Choice = <ElementVisualizer title=label id=value />`
- **THEN** analysis SHALL accept the module with no diagnostics

#### Scenario: `visualizer` stays an ordinary name elsewhere
- **WHEN** a file contains `type Settings = { visualizer:string }` and `let visualizer = "Ada"` and `component <Panel visualizer:string /> = { <Label text={visualizer} /> }`
- **THEN** analysis SHALL accept all three declarations

#### Scenario: A visualizer declaration takes no visibility
- **WHEN** a module contains `export visualizer Choice = <ElementVisualizer title=label />`
- **THEN** analysis SHALL reject the declaration with a diagnostic saying a visualizer declaration takes no visibility modifier

#### Scenario: Nothing reaches the IR
- **WHEN** a module with visualizer declarations is built to NX IR
- **THEN** the image SHALL be identical to the image of the same module with its visualizer declarations removed, apart from the module fingerprint, which hashes the module's source text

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

### Requirement: A visualizer declaration binds its visualizer records' `Target`
The system SHALL bind `Target` for every construction of an `@nx/visualizer` record in a visualizer
declaration's value that does not bind it, as if written `Target=X`. `X` SHALL be the target itself
when the target is a record, an action or an alias, and the target's derived props record
`T.Props` when the target is a component or an element-style function, so that its visualizer names
its props through `T.Props.Property`. A construction that binds `Target` explicitly SHALL bind it to `X`, and any other
binding SHALL be a diagnostic. This binding SHALL apply only inside a visualizer declaration's value;
everywhere else the ordinary rule that a generic record's construction binds every type parameter
SHALL hold.

#### Scenario: Children take the target too
- **WHEN** a module declares `type Choice = { value:string label:string }` and `visualizer Choice = <ElementVisualizer title=label><PropertyVisualizer property=value format=id /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer, checking `property=value` against `Choice.Property`

#### Scenario: A component's visualizer names its props
- **WHEN** a module declares `component <Question label:string help?:string /> = { <Panel /> }` and `visualizer Question = <ElementVisualizer title=label id=help />`
- **THEN** analysis SHALL accept the visualizer, checking `title` and `id` against `Question.Props.Property`

#### Scenario: A misspelled property is a type error
- **WHEN** a module declares `type Choice = { label:string }` and `visualizer Choice = <ElementVisualizer title=lable />`
- **THEN** analysis SHALL reject `lable` because it is not a case of `Choice.Property`

#### Scenario: A wrong explicit target
- **WHEN** a module declares `type Choice = { label:string }` and `type Other = { name:string }` and `visualizer Choice = <ElementVisualizer Target=Other title=name />`
- **THEN** analysis SHALL reject the binding `Target=Other` because the visualizer declaration's target is `Choice`

#### Scenario: Outside a visualizer declaration the rule is unchanged
- **WHEN** a module imports `@nx/visualizer` and contains `let h = <ElementVisualizer />`
- **THEN** analysis SHALL reject the element because `Target` was not specified

#### Scenario: An element function's visualizer names its properties
- **WHEN** a module declares `let <Badge label:string tone:string = "neutral" /> = <Label text={label} />` and `visualizer Badge = <FunctionVisualizer icon="badge"><PropertyVisualizer property=tone label="Tone" /></FunctionVisualizer>`
- **THEN** analysis SHALL accept the visualizer, checking `tone` against `Badge.Props.Property`

### Requirement: A visualizer declaration's value is constant
A visualizer declaration's value SHALL be built only from constructions of `@nx/visualizer` records, string
literals, boolean literals, and bare names that resolve contextually to a property or a case. A
braced expression, a reference to a value, a spread, a conditional, a loop, an interpolated string or a call
in a visualizer declaration's value SHALL be a diagnostic saying a visualizer's values must be written
out. The system SHALL therefore be able to read every visualizer declaration without evaluating it.

#### Scenario: A computed label is rejected
- **WHEN** a module declares `type Choice = { label:string }` and `let prefix = "Pick"` and `visualizer Choice = <ElementVisualizer icon={prefix} />`
- **THEN** analysis SHALL reject `{prefix}` with a diagnostic saying a visualizer's values must be written out

#### Scenario: Literals and bare names are accepted
- **WHEN** a module declares `component <Question label:string required:boolean = true /> = { <Panel /> }` and `visualizer Question = <ElementVisualizer icon="circle-help" title=label idPosition=end><PropertyVisualizer property=label format=id /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: A spread is rejected
- **WHEN** a module declares `visualizer Choice = <ElementVisualizer ...shared />`
- **THEN** analysis SHALL reject `...shared` with a diagnostic saying a visualizer's values must be written out

### Requirement: Visualizer declarations are gathered from the program and from host modules
The visualizer declarations that apply to a program SHALL be every visualizer declaration in the program's
modules: the entry module and every module it imports, directly or through other modules, the
standard libraries included. A visualizer declaration SHALL apply without being exported or imported,
and one in a module the program does not load SHALL NOT apply. A host MAY name further visualizer
modules, by module identity, when it asks for visualizers; each SHALL be analyzed against the program's
view of the declarations it imports, and its visualizer declarations SHALL apply after the program's. A
host visualizer module that does not analyze cleanly SHALL contribute the visualizer declarations that do,
and its diagnostics SHALL be reported for that module.

#### Scenario: A library's visualizers come with it
- **WHEN** a library module declares `export type Choice = { label:string }` with `visualizer Choice = <ElementVisualizer title=label />`, and a document imports `Choice` from it
- **THEN** the document's resolved visualizer for `Choice` SHALL have the title `label`

#### Scenario: A host module overrides a library
- **WHEN** the program's library declares `visualizer SingleChoice = <ElementVisualizer icon="list" />`, and the host names a visualizer module containing `visualizer SingleChoice = <ElementVisualizer icon="list-todo" />`
- **THEN** the resolved visualizer for `SingleChoice` SHALL have the icon `list-todo`

#### Scenario: An unloaded module's visualizer declarations do not apply
- **WHEN** a workspace holds a module with `visualizer Choice = <ElementVisualizer icon="option" />` that the document's program does not import and the host does not name
- **THEN** the document's resolved visualizer for `Choice` SHALL NOT have the icon `option`

### Requirement: Visualizer declarations merge along inheritance and across sources
The resolved visualizer of a declaration SHALL be built by applying visualizer declarations in order, each
later one overriding only what it sets. The order SHALL be: for each declaration from the furthest
base to the declaration itself, first the visualizer declaration in the module that declares that
declaration, then visualizer declarations in other modules of the program, then the host's visualizer modules
in the order the host names them. Overriding SHALL work attribute by attribute: an attribute a later
one sets SHALL replace the earlier value, and one it leaves unset SHALL keep it.
`PropertyVisualizer` children SHALL merge by their `property`, attribute by attribute. The resolved
order of `PropertyVisualizer`s SHALL be the later declaration's, in its order, followed by the
earlier declaration's that the later one does not name, in their order. Every attribute but `label`
SHALL be inherited.

#### Scenario: A derived kind inherits its base's visualizer
- **WHEN** an abstract component `Question` with props `id` and `label` has `visualizer Question = <ElementVisualizer title=label id=id icon="list-checks" />`, and `SingleChoice extends Question` has `visualizer SingleChoice = <ElementVisualizer icon="list" />`
- **THEN** the resolved visualizer for `SingleChoice` SHALL have the title `label`, the id `id` and the icon `list`

#### Scenario: A kind with no visualizer inherits its base's
- **WHEN** `Question` has `visualizer Question = <ElementVisualizer title=label icon="list-checks" />` and `MultiChoice extends Question` has no visualizer
- **THEN** the resolved visualizer for `MultiChoice` SHALL have the title `label` and the icon `list-checks`

#### Scenario: Property visualizers merge by property
- **WHEN** a library's visualizer for `Question` has `<PropertyVisualizer property=help format=id />`, and a host visualizer module declares `visualizer Question = <ElementVisualizer><PropertyVisualizer property=label format=id /></ElementVisualizer>`
- **THEN** the resolved property visualizers SHALL give both `help` and `label` the format `id`

#### Scenario: Order puts the later visualizer's properties first
- **WHEN** `Question`'s visualizer lists property visualizers for `help`, and `SingleChoice`'s visualizer lists `allowsOther`
- **THEN** the resolved property visualizers for `SingleChoice` SHALL be in the order `allowsOther`, `help`, then the rest in declaration order

### Requirement: Duplicate visualizer declarations at one level are an error
Two visualizer declarations for the same target in one module SHALL be a `duplicate-visualizer` error at
the second, naming the first. Two visualizer declarations for the same target in two modules of the
program, neither of which declares the target, SHALL be a `duplicate-visualizer` error naming both,
reported on each document whose program loads both: at the visualizer declaration when the document
holds one, and otherwise at the document's import through which the program loads the module
holding the other. Neither of the two SHALL apply. Visualizer declarations for one target in the
declaring module, in another program module and in host modules SHALL NOT conflict, since they apply
in order. Two host visualizer modules MAY declare a visualizer for the same target; the one named later
SHALL apply later.

#### Scenario: Twice in one module
- **WHEN** a module declares `type Choice = { label:string }` and two visualizer declarations `visualizer Choice = …`
- **THEN** analysis SHALL report `duplicate-visualizer` at the second visualizer declaration, naming the first

#### Scenario: Two program modules declare a visualizer for the same target
- **WHEN** a library declares `Choice`, and two other modules of the program each declare `visualizer Choice = <ElementVisualizer icon=… />`
- **THEN** analysis of a document that imports both modules SHALL report `duplicate-visualizer` naming both visualizer declarations
- **AND** the resolved visualizer for `Choice` SHALL take neither icon

### Requirement: A property's format comes from its visualizer or its type
The resolved format of a property SHALL be the `format` of its resolved `PropertyVisualizer` when that
sets one; otherwise, when the property's declared type names an alias with a `ValueVisualizer`, that
visualizer's `format`; otherwise none. The alias SHALL be read from the property's declared type as
written, through occurrence suffixes (`Color?`, `Color+`), even though aliases are transparent to
type checking.

#### Scenario: An alias formats every property that uses it
- **WHEN** a module declares `type Color = string` with `visualizer Color = <ValueVisualizer format=color />`, and `type Choice = { label:string tint?:Color }`
- **THEN** the resolved format of `Choice.tint` SHALL be `color`

#### Scenario: A property visualizer overrides its type's format
- **WHEN** `Color` has the format `color` and `Choice`'s visualizer has `<PropertyVisualizer property=tint format=id />`
- **THEN** the resolved format of `Choice.tint` SHALL be `id`

### Requirement: A property's editor hints come from its visualizer or its type
Each editor hint of a property SHALL resolve on its own (`editor`, `min`, `max`, `step`,
`multiline`, `placeholder` and `choices`): to the value its resolved `PropertyVisualizer` sets, and
otherwise, for the hints `ValueVisualizer` has, to the value set by the `ValueVisualizer` of the alias
the property's declared type names, read through occurrence suffixes as `format` is; otherwise to
none. A `PropertyVisualizer` that sets some hints SHALL leave the others to the alias. The choices
are one hint: a visualizer that gives any that fit SHALL replace all of an earlier or an alias's, in
its order. A hint, or a set of choices none of which fit, reported as `editor-hint-mismatch` SHALL
leave in force the one it would have replaced: a derived or later visualizer's leaves its base's or
the earlier one's, and a property's leaves its alias's.

#### Scenario: An alias's hints reach every property it types
- **WHEN** a module declares `type Spacing = int` with `visualizer Spacing = <ValueVisualizer min=0 max=64><ValueChoice value=8 label="md" /></ValueVisualizer>`, and `type Card = { padding:Spacing = 8 gap?:Spacing }`
- **THEN** the resolved hints of `Card.padding` and `Card.gap` SHALL be the minimum `0`, the maximum `64` and the choice `8` labeled `md`

#### Scenario: A property visualizer overrides one hint
- **WHEN** `Spacing` is hinted as above and `Card`'s visualizer has `<PropertyVisualizer property=padding max=32 step=2 />`
- **THEN** the resolved hints of `Card.padding` SHALL be the minimum `0`, the maximum `32`, the step `2` and the choice `8` labeled `md`

#### Scenario: A derived visualizer's mismatched hints leave its base's in force
- **WHEN** a base element's visualizer has `<PropertyVisualizer property=width editor=field max=10>` with the choices `4` and `8`, `width` is an `int`, and a derived element's visualizer has `<PropertyVisualizer property=width editor=dropdown placeholder="Wide">` with the choice `"x"`
- **THEN** the resolved hints of the derived element's `width` SHALL be the kind `field`, the maximum `10`, and the choices `4` and `8`, with no placeholder

#### Scenario: A property's choices replace its type's
- **WHEN** `Spacing` is hinted as above and `Card`'s visualizer has `<PropertyVisualizer property=gap><ValueChoice value=2 /><ValueChoice value=4 /></PropertyVisualizer>`
- **THEN** the resolved choices of `Card.gap` SHALL be `2` and `4`, without labels, and those of `Card.padding` SHALL be `8` labeled `md`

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

### Requirement: A constrained numeric type takes numeric editor hints as its base does
Analysis SHALL treat a constrained numeric type, written inline or through an alias, as its base type
when it decides whether an editor hint fits a property, so `editor=field`, `min`, `max`, `step` and a
number `ValueChoice` SHALL fit an `int where …` or `float64 where …` property and SHALL NOT be
reported as `editor-hint-mismatch`. A `min` or `max` hint the constraint's interval does not admit
(compared at the base type, so a `float32` hint as the `float32` it rounds to) SHALL be reported as an
`editor-hint-range` warning at that hint, naming the hint, the property and the constrained type;
the viewer keeps within the constraint whatever the hint says, as `viewer` requires. A hint inside
the interval narrows it and SHALL NOT be reported.

#### Scenario: A max hint on a constrained property
- **WHEN** an element has `columns: int where in 1..=1000` and its visualizer has `<PropertyVisualizer property=columns max=12>`
- **THEN** analysis SHALL report no `editor-hint-mismatch` for `max=12`

#### Scenario: A hint through a constrained alias
- **WHEN** a file contains `type Ratio = float32 where in 0.0..=1.0`, an element with `opacity: Ratio`, and `<PropertyVisualizer property=opacity step=0.05>`
- **THEN** analysis SHALL report no `editor-hint-mismatch` for `step=0.05`

#### Scenario: A hint wider than the constraint
- **WHEN** an element has `columns: int where in 1..=1000` and its visualizer has `<PropertyVisualizer property=columns min=0 max=2000>`
- **THEN** analysis SHALL report `editor-hint-range` at `min=0` and at `max=2000`

### Requirement: Labels resolve like other hints
A property's `label` SHALL resolve on its own, as the editor hints do: to what its
resolved `PropertyVisualizer` sets, the derived or later visualizer winning, and otherwise to none.
A viewer SHALL derive a label for a property without one from its name.

#### Scenario: A derived visualizer relabels one property
- **WHEN** a base element's visualizer gives `x` the label `"X"` and the editor hint `min=0`, and a derived element's visualizer gives `x` only the label `"Left"`
- **THEN** the derived element's `x` SHALL resolve to the label `Left` and keep `min` 0

### Requirement: A kind's label names that kind alone
`ElementVisualizer`'s `label` SHALL resolve, in the merge order, only from the visualizer
declarations of the declaration itself, across the program's modules and the host's; a kind SHALL
not inherit its base's label.

#### Scenario: A kind does not inherit its base's label
- **WHEN** abstract `Appearance` has `visualizer Appearance = <ElementVisualizer icon="frame" label="Look" />`, `Focused extends Appearance` has `visualizer Focused = <ElementVisualizer label="Focused" />` and `Split extends Appearance` has no visualizer
- **THEN** `Focused` SHALL resolve the label `Focused` and the icon `frame`, and `Split` the icon `frame` and no label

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
