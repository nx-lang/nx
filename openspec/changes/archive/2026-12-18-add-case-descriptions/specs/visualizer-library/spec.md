## ADDED Requirements

### Requirement: A union's visualizer gives its cases descriptions
The library SHALL export `UnionVisualizer`, generic over `Target`, with an optional content field
`cases` holding one or more `CaseVisualizer`, and `CaseVisualizer`, generic over `Target`, with a
required field `case:Target`, the case it describes, one that holds no properties, and an optional
field `description:string`, a few words that say what the case means where its name does not. Their doc comments SHALL say so.

#### Scenario: Descriptions for a union's cases
- **WHEN** a module declares `type Kind = business | person` and `visualizer Kind = <UnionVisualizer><CaseVisualizer case=person description="round mark" /></UnionVisualizer>`
- **THEN** analysis SHALL accept the visualizer

## MODIFIED Requirements

### Requirement: Editor hints say how a value is edited
`ValueEditor` SHALL be the constant union `field | dropdown`, each case with a doc comment saying
the editor it asks for: a number field, and a list of a union's cases. `ValueChoice` SHALL be a record with a required field `value:object`, the
value a choice writes, and an optional field `label:string`, the name shown beside it. The doc
comments SHALL say that `min`, `max` and `step` bound and step a number, that `multiline` lets a string's field hold line breaks, that `placeholder`
is shown in an empty field and never written, and that `choices` are values a viewer offers to pick,
in order, which suggest and never restrict. A hint SHALL change how a
viewer edits a value, never what the value is.

#### Scenario: A hint is not a constraint
- **WHEN** a module's `Card` has `padding` hinted `max=48` and a document writes `<Card padding=64 />`
- **THEN** analysis SHALL report no diagnostic for the value
