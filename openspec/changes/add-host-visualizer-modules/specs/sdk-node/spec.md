## ADDED Requirements

### Requirement: Node language snapshots accept host visualizer modules
The Node SDK's language snapshot SHALL accept, beside its build context and implicit imports, an
optional ordered list of host visualizer modules, with the editor language service's meaning.

#### Scenario: Node and wasm agree
- **WHEN** the same documents and host visualizer modules are given to a Node snapshot and a wasm snapshot
- **THEN** their diagnostics and visualized source trees SHALL be equal
