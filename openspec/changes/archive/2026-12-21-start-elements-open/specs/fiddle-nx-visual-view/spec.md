## MODIFIED Requirements

### Requirement: The switch offers folding, and folds are kept
While Visual shows, the switch SHALL also offer Collapse outline and Expand outline, which change
folds only, not pins nor the inspectors a selection opens. What the visitor folds
SHALL be kept while they switch between Visual and Source and between engines, and forgotten when
another preset or share is loaded or another language is selected.

#### Scenario: Folds survive a trip to Source
- **WHEN** the visitor folds a row's children in Visual, switches to Source, edits a line outside that
  element and switches back
- **THEN** the row SHALL still be folded

#### Scenario: A new preset starts from the defaults
- **WHEN** the visitor folds a row and then loads another preset
- **THEN** the new preset's reading SHALL be folded as the viewer folds by default

### Requirement: NX Visual reads elements as rows with inline inspectors
The playground SHALL show NX Visual, on both engines, with the viewer's element rows and inline
inspectors, from the source tree and visualizers it already asks for. Inspectors SHALL edit through
the existing source-edit and undo paths and SHALL NOT need a running preview. A selection the host
sets, such as one carried from Source, SHALL open the inspector that holds it.

#### Scenario: A preset opens
- **WHEN** a visitor loads an NX preset
- **THEN** Visual SHALL show its rows with the viewer's default folds and no pins

#### Scenario: No preview running
- **WHEN** the snippet is not running
- **THEN** selecting, pinning and editing in Visual SHALL still work
