## ADDED Requirements

### Requirement: A resolved visualizer carries kind labels and starting folds
When visualizers are asked for, the `visualizer` value of a record, action or component entry SHALL
carry its resolved `label` and `open` when set, and each entry of its `properties` SHALL carry its
resolved `open` when set. A kind that extends another SHALL inherit `open` as it inherits `icon`, and
SHALL NOT inherit `label`, which names that kind alone.

#### Scenario: Label and open on an element and a property
- **WHEN** a client asks with `visualizers` for the source tree of a document whose library declares `visualizer Focused = <ElementVisualizer label="Focused" open=true />` and `visualizer Link = <ElementVisualizer><PropertyVisualizer property=agent open=false /></ElementVisualizer>`
- **THEN** the entry for `Focused` SHALL carry `label` `Focused` and `open` `true`, and the `agent` property of `Link` SHALL carry `open` `false`

#### Scenario: A derived kind
- **WHEN** `visualizer Appearance = <ElementVisualizer label="Appearance" open=true />` and `Focused` extends `Appearance` with no visualizer of its own
- **THEN** the entry for `Focused` SHALL carry `open` `true` and no `label`
