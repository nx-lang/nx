## ADDED Requirements

### Requirement: The DOM applier refuses cells
`DomApplier` SHALL refuse a batch that holds a `CELL`, `CELL_INDEX` or `CELL_CLOSE` op, before it
applies any op of the batch, with an error naming the op, since a DOM element has no cells. A page
that wants cells SHALL apply batches with `HostMirror` of `@nx-lang/value-stream`.

#### Scenario: A page refuses cells
- **WHEN** `DomApplier` applies a batch with a `CELL` op
- **THEN** it SHALL refuse the batch with an error naming `CELL`, and the page SHALL be unchanged
