## ADDED Requirements

### Requirement: The DOM applier refuses realized items
`DomApplier` SHALL refuse a batch that holds an `ITEM_REALIZE`, `ITEM_INDEX` or `ITEM_RELEASE` op,
before it applies any op of the batch, with an error naming the op, since a DOM element has no
realized items. A page that wants realized items SHALL apply batches with `HostMirror` of
`@nx-lang/value-stream`.

#### Scenario: A page refuses realized items
- **WHEN** `DomApplier` applies a batch with an `ITEM_REALIZE` op
- **THEN** it SHALL refuse the batch with an error naming `ITEM_REALIZE`, and the page SHALL be
  unchanged
