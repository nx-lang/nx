## ADDED Requirements

### Requirement: A visualizer names an element's kind and chooses what starts open
`ElementVisualizer` SHALL have an optional field `label:string`, the name a viewer shows for the
element's kind, and an optional field `open:boolean`, whether an element value of that kind starts
open in a reading. `PropertyVisualizer` SHALL have an optional field `open:boolean`, whether the
property's element value starts open. Neither SHALL change what a document means.

#### Scenario: Naming a kind and opening it
- **WHEN** a module declares `type Appearance = { title?:string }`, `type Focused extends Appearance = { compact:boolean = false }` and `visualizer Focused = <ElementVisualizer label="Focused" open=true />`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: A property that starts folded
- **WHEN** a module declares `type Agent = { name:string instructions?:string }`, `type Link = { agent?:Agent }` and `visualizer Link = <ElementVisualizer><PropertyVisualizer property=agent open=false /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer
