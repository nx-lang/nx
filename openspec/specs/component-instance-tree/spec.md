# component-instance-tree Specification

## Purpose
Retired. The instance tree, its visits and passes, and `take_changes` are gone; a program whose components
use other components runs as a session, which `reactive-runtime` defines. This spec keeps only the
requirement that records the retirement.
## Requirements
### Requirement: The instance tree is retired
The Rust IR runtime SHALL NOT provide an instance tree: no `InstanceTree`, no visits, passes or keys
chosen by a host, and no `take_changes`. A program whose components use other components SHALL be run
as a session of `reactive-runtime`, which places component instances itself and reports what changed
as a value stream. This capability SHALL keep only this requirement, so that its name still leads a
reader to its replacement.

#### Scenario: A host composes nothing itself
- **WHEN** a Rust host runs a program whose `Page` renders a `Card` that renders a `Counter`
- **THEN** it SHALL start one session and apply its batches, and SHALL visit no descriptor

