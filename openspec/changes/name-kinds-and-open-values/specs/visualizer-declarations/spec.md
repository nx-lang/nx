## MODIFIED Requirements

### Requirement: Visualizer declarations merge along inheritance and across sources
The resolved visualizer of a declaration SHALL be built by applying visualizer declarations in order, each
later one overriding only what it sets. The order SHALL be: for each declaration from the furthest
base to the declaration itself, first the visualizer declaration in the module that declares that
declaration, then visualizer declarations in other modules of the program, then the host's visualizer modules
in the order the host names them. Overriding SHALL work attribute by attribute: an attribute a later
visualizer declaration sets SHALL replace the earlier value, and one it leaves unset SHALL keep it.
`PropertyVisualizer` children SHALL merge as "Property visualizers merge by property" says.
Every attribute SHALL be inherited, except a kind's `label`, as "A kind's label names that kind
alone" says.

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

## ADDED Requirements

### Requirement: Property visualizers merge by property
`PropertyVisualizer` children SHALL merge by their `property`, attribute by attribute, `open`
included. The resolved order of `PropertyVisualizer`s SHALL be the later declaration's, in its
order, followed by the earlier declaration's that the later one does not name, in their order.

#### Scenario: A property's open is inherited
- **WHEN** `abstract type ChatAppearance` has `visualizer ChatAppearance = <ElementVisualizer><PropertyVisualizer property=identity open=true /></ElementVisualizer>` and `Focused extends ChatAppearance` has `visualizer Focused = <ElementVisualizer><PropertyVisualizer property=identity label="Who" /></ElementVisualizer>`
- **THEN** `Focused`'s resolved `identity` property visualizer SHALL have `open` `true` and the label `Who`

### Requirement: A kind's label names that kind alone
`ElementVisualizer`'s `label` SHALL NOT be inherited. It SHALL resolve from the visualizer
declarations of the declaration itself alone, in the usual order (its own module, other modules of
the program, then the host's modules), a later one replacing an earlier one, and an empty `label`
SHALL resolve to none.

#### Scenario: A derived kind does not take its base's label
- **WHEN** `abstract type Appearance` has `visualizer Appearance = <ElementVisualizer label="Appearance" open=true icon="palette" />` and `Focused extends Appearance` has no visualizer
- **THEN** the resolved visualizer for `Focused` SHALL have `open` `true`, the icon `palette` and no label

#### Scenario: A host module relabels a kind
- **WHEN** a library declares `visualizer Focused = <ElementVisualizer label="Focused" />` and a host visualizer module declares `visualizer Focused = <ElementVisualizer label="Focused look" />`
- **THEN** the resolved visualizer for `Focused` SHALL have the label `Focused look`

#### Scenario: An empty label
- **WHEN** the host module's visualizer for `Focused` sets `label=""`
- **THEN** the resolved visualizer for `Focused` SHALL have no label
