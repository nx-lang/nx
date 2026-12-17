## ADDED Requirements

### Requirement: A kind's label names that kind alone
`ElementVisualizer`'s `label` SHALL resolve, in the merge order, only from the visualizer
declarations of the declaration itself, across the program's modules and the host's; a kind SHALL
not inherit its base's label.

#### Scenario: A kind does not inherit its base's label
- **WHEN** abstract `Appearance` has `visualizer Appearance = <ElementVisualizer icon="frame" label="Look" />`, `Focused extends Appearance` has `visualizer Focused = <ElementVisualizer label="Focused" />` and `Split extends Appearance` has no visualizer
- **THEN** `Focused` SHALL resolve the label `Focused` and the icon `frame`, and `Split` the icon `frame` and no label

## MODIFIED Requirements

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
