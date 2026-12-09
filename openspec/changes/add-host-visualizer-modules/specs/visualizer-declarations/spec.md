## MODIFIED Requirements

### Requirement: Visualizer declarations are gathered from the program and from host modules
The visualizer declarations that apply to a program SHALL be every visualizer declaration in the program's
modules: the entry module and every module it imports, directly or through other modules, the
standard libraries included. A visualizer declaration SHALL apply without being exported or imported,
and one in a module the program does not load SHALL NOT apply. A host's visualizer modules SHALL also
apply, after the program's, as the requirements on host visualizer modules define.

#### Scenario: A library's visualizers come with it
- **WHEN** a library module declares `export type Choice = { label:string }` with `visualizer Choice = <ElementVisualizer title=label />`, and a document imports `Choice` from it
- **THEN** the document's resolved visualizer for `Choice` SHALL have the title `label`

#### Scenario: A host module overrides a library
- **WHEN** the program's library declares `visualizer SingleChoice = <ElementVisualizer icon="list" />`, and the host names a visualizer module containing `visualizer SingleChoice = <ElementVisualizer icon="list-todo" />`
- **THEN** the resolved visualizer for `SingleChoice` SHALL have the icon `list-todo`

#### Scenario: An unloaded module's visualizer declarations do not apply
- **WHEN** a workspace holds a module with `visualizer Choice = <ElementVisualizer icon="option" />` that the document's program does not import and the host does not name
- **THEN** the document's resolved visualizer for `Choice` SHALL NOT have the icon `option`

## ADDED Requirements

### Requirement: A snapshot's host visualizer modules apply without being named
When a source-tree request asks for visualizers, the visualizer declarations of the snapshot's host
visualizer modules SHALL apply after the program's and before the modules the request names, in the
order the snapshot holds them. A host visualizer module the request also names SHALL apply once, in
its snapshot place, and SHALL NOT be listed as missing. Their diagnostics SHALL NOT be reported. A
request that does not ask for visualizers SHALL be unaffected by them.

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

### Requirement: A host can name visualizer modules of the document set
A host MAY name visualizer modules of the document set, by module identity, when it asks for
visualizers. Each SHALL be analyzed against the declarations it imports, and its visualizer
declarations SHALL apply after the program's and the snapshot's host visualizer modules. One that does
not analyze cleanly SHALL contribute the visualizer declarations that do, and its diagnostics SHALL be
reported for that module, as for any document.

#### Scenario: A named document's error is reported
- **WHEN** a request names `extra.nx`, a document of the set with a type error in one of its two visualizer declarations
- **THEN** the other visualizer declaration SHALL apply
- **AND** the diagnostics answer SHALL report the error under `extra.nx`
