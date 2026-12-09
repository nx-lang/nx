## ADDED Requirements

### Requirement: A snapshot holds host visualizer modules apart from its documents
A workspace snapshot SHALL accept, beside its documents, an ordered list of host visualizer modules,
each with a URI, source text and an optional identity. They SHALL be analyzed apart from the documents, and
their imports SHALL resolve as a document's do (documents, the build context's libraries and the
standard libraries), with the snapshot's implicit imports. An identity or URI shared with a document or another
host visualizer module SHALL be refused.

#### Scenario: A host visualizer module imports a document's types
- **WHEN** a host visualizer module imports `survey.nx`, a document of the snapshot, and declares a visualizer for its `Question`
- **THEN** the module SHALL analyze cleanly and its visualizer SHALL apply to `Question`

#### Scenario: Shared identities are refused
- **WHEN** a host visualizer module has the identity or URI of a document, or of another host visualizer module
- **THEN** building the snapshot SHALL fail with the duplicate identity or duplicate URI error

### Requirement: Host visualizer modules are hidden from documents and answers
No document SHALL be able to import a host visualizer module: an import of its identity SHALL be
analyzed and reported exactly as an import of an identity the snapshot does not hold. Its diagnostics
SHALL NOT appear in any diagnostics answer, and a query naming its URI SHALL fail as for an unknown
document. A document's diagnostics, hover, completion and symbols SHALL be the same with and without
host visualizer modules.

#### Scenario: An import of a host visualizer module is unknown
- **WHEN** a snapshot holds a document `form.nx` with `import "host/visualizers.nx"` and a host visualizer module with identity `host/visualizers.nx`
- **THEN** the diagnostics answer SHALL report that import with the same code and message as when the snapshot has no such module

#### Scenario: A host visualizer module's errors are not reported
- **WHEN** a host visualizer module has a type error
- **THEN** no document of the diagnostics answer, and no workspace diagnostic, SHALL carry it

#### Scenario: Documents analyze the same
- **WHEN** the same documents are analyzed with and without a host visualizer module
- **THEN** their diagnostics, and a hover and a completion at the same position, SHALL be equal

#### Scenario: A host module's import does not change the imported document
- **WHEN** a host visualizer module imports `survey.nx`, a document with a top-level `provide`
- **THEN** the diagnostics of `survey.nx` SHALL be the same as without the host module

#### Scenario: A host visualizer module cannot be queried
- **WHEN** a hover or source-tree query names a host visualizer module's URI
- **THEN** it SHALL fail with the unknown-document error
