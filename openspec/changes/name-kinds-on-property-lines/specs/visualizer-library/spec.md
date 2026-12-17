## ADDED Requirements

### Requirement: `ElementVisualizer` names its kind with `label`
`ElementVisualizer` SHALL have an optional field `label:string`, the name its target kind reads by
where a viewer names the kind.

#### Scenario: A kind's label
- **WHEN** a module declares `type Focused = { }` and `visualizer Focused = <ElementVisualizer label="Focused" />`
- **THEN** analysis SHALL accept the visualizer
