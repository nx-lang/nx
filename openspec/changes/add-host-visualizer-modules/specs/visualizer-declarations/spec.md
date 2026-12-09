## ADDED Requirements

### Requirement: A snapshot's host visualizer modules apply without being named
When a source-tree request asks for visualizers, the visualizer declarations of the snapshot's host
visualizer modules SHALL apply after the program's and before the modules the request names, in the
order the snapshot holds them. A host visualizer module the request also names SHALL apply once, in
its snapshot place. A request that does not ask for visualizers SHALL be unaffected by them.

#### Scenario: A host module shapes the reading with no name in the request
- **WHEN** a snapshot holds a host visualizer module declaring `visualizer SingleChoice = <ElementVisualizer icon="list-todo" />`, and a source-tree request with `visualizers: {}` asks for a document that constructs `<SingleChoice … />`
- **THEN** the entry for `SingleChoice` SHALL carry the icon `list-todo`

#### Scenario: A named module applies after host modules
- **WHEN** a host visualizer module sets `SingleChoice`'s icon to `list-todo` and a request names a document `extra.nx` of the set that sets it to `list-checks`
- **THEN** the resolved icon SHALL be `list-checks`

#### Scenario: Naming a host module again changes nothing
- **WHEN** a request names the identity of a host visualizer module the snapshot holds
- **THEN** the answer SHALL equal the answer of the same request without that name
- **AND** the module SHALL NOT be listed as missing

#### Scenario: No visualizers asked
- **WHEN** a source-tree request does not ask for visualizers
- **THEN** the answer SHALL equal the answer from a snapshot without host visualizer modules
