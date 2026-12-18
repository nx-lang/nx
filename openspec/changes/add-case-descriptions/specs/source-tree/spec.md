## ADDED Requirements

### Requirement: A union's visualizer carries its cases' descriptions
When a `sourceTree` request asks for `visualizers`, a union's entry SHALL carry a `visualizer` with
`cases`, one entry for each case its resolved visualizer gives a description, in the union's case order, each
with the case's `name` and its `description`. A union whose visualizer gives no case a description SHALL carry no
`visualizer`.

#### Scenario: Descriptions in case order
- **WHEN** `type Kind = business | person | team` and its visualizer gives `person` the description `round mark`, then `business` the description `square mark`, and `team` an empty description
- **THEN** `Kind`'s `visualizer.cases` SHALL be `business` with `square mark`, then `person` with `round mark`

## MODIFIED Requirements

### Requirement: A resolved visualizer carries its editor hints
Each property in a declaration's `visualizer` `properties` list SHALL carry, when a `sourceTree`
request asks for `visualizers`, besides its name and format, an `editor` value holding its resolved
editor hints that fit its type, as the visualizer-declarations capability resolves them: `kind`
(`field` or `dropdown`), `min`, `max`, `step`, `multiline`, `placeholder` and `choices`, each only when set. `choices` SHALL list the choices that fit, in order, each with its
`value` typed as a `setValue` value is (`{ kind: "number", text }` or `{ kind: "string", value }`)
and its `label` when it has one. A hint or choice reported as `editor-hint-mismatch` SHALL be left
out, and a mismatched hint SHALL NOT hide the hint of the same name it would have replaced: its
base visualizer's, an earlier visualizer's or its type's. A resolved `min` above the resolved `max`,
reported as `editor-hint-range`, SHALL leave out both.
An alias's `visualizer` value SHALL carry its own hints the same way. A property with no hints SHALL
carry no `editor` value, and an entry whose only resolved values are hints SHALL carry a `visualizer`
value as one with a format does. The values SHALL round-trip through JSON without loss.

#### Scenario: A number's hints and choices
- **WHEN** a client asks with `visualizers` for the source tree of a document that constructs
  `<Card padding=8 />`, where `Card.padding` is typed `Spacing`, hinted `min=0 max=64`
  with the choices `<ValueChoice value=4 label="sm" />` and `<ValueChoice value=8 label="md" />`
- **THEN** the `properties` entry for `padding` in `Card`'s `visualizer` value SHALL carry an `editor`
  value with the minimum `0`, the maximum `64`, and the choices `4` labeled `sm` and
  `8` labeled `md`

#### Scenario: A mismatched hint is left out
- **WHEN** `Card.title` is a `string` hinted `editor=field placeholder="Title"`, with the choices
  `<ValueChoice value="Hi" />` and `<ValueChoice value=3 />`
- **THEN** the entry for `title` SHALL carry an `editor` value with the placeholder `Title`, the one
  choice `Hi`, and no kind

#### Scenario: An empty range is left out
- **WHEN** `Card.padding` is typed `Spacing`, hinted `min=10 max=0`
- **THEN** the entry for `padding` SHALL carry neither a minimum nor a maximum
