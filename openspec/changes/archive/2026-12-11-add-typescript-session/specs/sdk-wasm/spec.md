## ADDED Requirements

### Requirement: The wasm SDK's session limits include the item limit
`NxSessionLimits` SHALL take `maxLiveItems` beside the other session limits, by that name, with
the Rust session's default when it is left out, and the SDK SHALL pass it to the session as it
passes `maxLiveNodes`. A value that is not a non-negative safe integer SHALL be refused as the
other limits' are.

#### Scenario: A page lowers the item limit
- **WHEN** a page starts a session with `limits: { maxLiveItems: 100 }` and a flush adds rows past
  it
- **THEN** `flush` SHALL throw an error carrying `nx-ir-resource-limit` naming `maxLiveItems`, and
  a later `dispatch` and `flush` that stay within it SHALL succeed
