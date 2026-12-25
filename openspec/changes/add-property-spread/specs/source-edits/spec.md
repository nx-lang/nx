## ADDED Requirements

### Requirement: Edits take spreads into account
`addProperty` SHALL write a property after an element's last attribute or spread, so that its value wins.
A property that only a spread sets SHALL NOT count as one the element already writes. `remove` SHALL take a
spread, with its separating space.

#### Scenario: Overriding a spread
- **WHEN** a client adds `padding` with the number `24` to `<Box ...cardLook />`
- **THEN** the document SHALL read `<Box ...cardLook padding=24 />`

#### Scenario: Removing a spread
- **WHEN** a client removes the spread in `<Box ...cardLook padding=24 />`
- **THEN** the document SHALL read `<Box padding=24 />`
