## ADDED Requirements

### Requirement: A completions request may carry its trigger character
A `completions` request SHALL accept an optional `triggerCharacter`, the one character whose typing
asked for completions, and SHALL leave it out when the user asked for completions or typed a word.
Every client implementation and the language service bindings SHALL pass it through unchanged, and
a request without it SHALL be answered as a request with no trigger.

#### Scenario: A typed dot reaches the service
- **WHEN** a client sends a completions request with `triggerCharacter` set to `.`
- **THEN** the request SHALL round-trip through JSON with the field, and the language service SHALL
  receive `.` as the trigger

#### Scenario: A request without a trigger
- **WHEN** a client sends a completions request with no `triggerCharacter`
- **THEN** the language service SHALL answer it as a request the user asked for
