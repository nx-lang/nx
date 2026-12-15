## ADDED Requirements

### Requirement: Language snapshots and the in-process service take host visualizer modules
`createLanguageSnapshot` SHALL accept an optional ordered list of host visualizer modules, each with a
URI, source and optional identity, with the editor language service's meaning. `createLanguageService`
SHALL accept the same list and include it in every snapshot it builds, so one service answers
diagnostics, hover, completion and visualized source trees. Its answers SHALL equal those of the Rust
snapshot built from the same documents and modules.

#### Scenario: One service for diagnostics and Visual
- **WHEN** a service is created with a context document `catalog.nx`, the implicit import `catalog.nx` and a host visualizer module `host/visualizers.nx`
- **AND** a source-tree query with `visualizers: {}` and a diagnostics query arrive for the same document
- **THEN** the tree SHALL carry the host module's visualizers
- **AND** the diagnostics answer SHALL carry nothing located in `host/visualizers.nx`

#### Scenario: A query document cannot replace a host visualizer module
- **WHEN** a query's documents include one with the identity of a host visualizer module
- **THEN** the query SHALL be refused, naming that identity

#### Scenario: Rust parity
- **WHEN** the wasm SDK's parity tests compute diagnostics and visualized source trees with host visualizer modules through the wasm module and through the Rust snapshot
- **THEN** the answers SHALL be equal after JSON round-trip
