## MODIFIED Requirements

### Requirement: `ElementVisualizer` and `PropertyVisualizer` describe an element
`ElementVisualizer` SHALL be a record with the type parameter `Target`, optional fields `title` and
`id`, each typed `Target.Property`, a field `idPosition:IdPosition` defaulting to `start`, an
optional field `icon:string` naming an icon from the Lucide set, an optional field `label:string`
(the name a viewer shows for the element's kind), an optional field `open:boolean` saying whether an
element value of that kind starts open in a reading, an optional field `inline:boolean`
saying whether an element value reads its set properties on its field's line, an optional field
`preview:PreviewVisualizer`, and an optional content field
`properties` holding one or more `<PropertyVisualizer Target=Target/>`. `IdPosition` SHALL be the
constant union `start | end`. `PropertyVisualizer` SHALL be the record
"`PropertyVisualizer` describes one property" gives.

#### Scenario: An element visualizer with property visualizers
- **WHEN** a module declares `type Choice = { value:string label:string description?:string }` and `visualizer Choice = <ElementVisualizer title=label id=value idPosition=end icon="circle-dot"><PropertyVisualizer property=description format=id /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: A property visualizer names a property of its target
- **WHEN** a module declares `type Choice = { label:string }` and `visualizer Choice = <ElementVisualizer><PropertyVisualizer property=value /></ElementVisualizer>`
- **THEN** analysis SHALL reject `property=value` because `value` is not a case of `Choice.Property`

#### Scenario: A property with editor hints
- **WHEN** a module declares `type Card = { title:string padding:int = 8 body?:string }` and `visualizer Card = <ElementVisualizer><PropertyVisualizer property=padding min=0 max=48><ValueChoice value=8 label="md" /></PropertyVisualizer><PropertyVisualizer property=body multiline=true placeholder="What it says" /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: Labels
- **WHEN** a module declares `type Box = { x:float64 y:float64 width:float64 fill?:string }` and `visualizer Box = <ElementVisualizer icon="square"><PropertyVisualizer property=x label="X" /><PropertyVisualizer property=width label="Width" /><PropertyVisualizer property=fill label="Fill" /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: Naming a kind and opening it
- **WHEN** a module declares `abstract type Appearance = { title?:string }`, `type Focused extends Appearance = { compact:boolean = false }` and `visualizer Focused = <ElementVisualizer label="Focused" open=true />`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: A property that starts folded
- **WHEN** a module declares `type Agent = { name:string instructions?:string }`, `type Link = { agent?:Agent }` and `visualizer Link = <ElementVisualizer><PropertyVisualizer property=agent open=false /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer

#### Scenario: Neither changes what a document means
- **WHEN** the same module adds `open=true` to `Link`'s visualizer and a document constructs `<Link agent=<Agent name="Ava" /> />`
- **THEN** the document's value SHALL be the same as without the visualizer

## ADDED Requirements

### Requirement: `PropertyVisualizer` describes one property
`PropertyVisualizer` SHALL be a record with the type parameter `Target`, a required field
`property:Target.Property`, and optional fields `label:string` (the name a viewer shows for the
property), `open:boolean` (whether its element value starts open), `format:ValueFormat`, and the
editor hints `editor:ValueEditor`, `min:float64`, `max:float64`, `step:float64`,
`multiline:boolean` (default `false`), `placeholder:string` and a content field `choices` holding
one or more `ValueChoice`.

#### Scenario: A property that starts open
- **WHEN** a module declares `type Identity = { name:string }`, `type Card = { identity?:Identity }` and `visualizer Card = <ElementVisualizer><PropertyVisualizer property=identity label="Who" open=true /></ElementVisualizer>`
- **THEN** analysis SHALL accept the visualizer
