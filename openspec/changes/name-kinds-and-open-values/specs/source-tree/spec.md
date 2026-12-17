## ADDED Requirements

### Requirement: A resolved visualizer carries kind labels and starting folds
When a `sourceTree` request asks for `visualizers`, the `visualizer` value of a record, action or
component entry SHALL also carry its resolved `label` and `open` when set, and each entry of its
`properties` list SHALL also carry its resolved `open` when set, as the visualizer-declarations
capability resolves them. An element function's and an alias's `visualizer` value SHALL carry
neither. The values SHALL round-trip through JSON without loss.

#### Scenario: Label and open on an element and a property
- **WHEN** a client asks with `visualizers` for the source tree of a document whose library declares `visualizer Focused = <ElementVisualizer label="Focused" open=true />` and `visualizer Link = <ElementVisualizer><PropertyVisualizer property=agent open=false /></ElementVisualizer>`
- **THEN** the entry for `Focused` SHALL carry the label `Focused` and `open` `true`, and the `agent` property of `Link` SHALL carry `open` `false`

#### Scenario: A derived kind carries open and no label
- **WHEN** `visualizer Appearance = <ElementVisualizer label="Appearance" open=true />`, `Appearance` is abstract, and `Focused` extends it with no visualizer of its own
- **THEN** the entry for `Focused` SHALL carry `open` `true` and no `label`

#### Scenario: Nothing set
- **WHEN** neither `Focused`'s nor `Link`'s visualizer sets `label` or `open`
- **THEN** their entries and properties SHALL carry no `label` and no `open`
