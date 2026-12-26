## MODIFIED Requirements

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
