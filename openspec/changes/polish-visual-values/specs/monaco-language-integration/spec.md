## MODIFIED Requirements

### Requirement: Hover and completion are answered by the language service
When constructed with an `NxLanguageService`, the integration SHALL register a hover provider and a
completion provider for the `nx` language. Each SHALL convert Monaco's one-based line and column to
the protocol's zero-based UTF-16 position, send the current model text, convert answer ranges back,
and honor Monaco's cancellation token by cancelling the service call.

#### Scenario: Hover renders the service's markdown
- **WHEN** the user hovers a position the service has content for
- **THEN** Monaco SHALL show that markdown over the range the service reported

#### Scenario: Hover is silent where the service is
- **WHEN** the service answers a hover with an empty result
- **THEN** Monaco SHALL show no hover

#### Scenario: Completions use the language service's trigger characters
- **WHEN** the user types `<`, `:` or `.` in an `nx` model
- **THEN** the completion provider SHALL be invoked
- **AND** each item's kind SHALL be mapped from the protocol's completion kinds to Monaco's

#### Scenario: Unsaved text is what gets asked about
- **WHEN** the user edits and immediately hovers
- **THEN** the query SHALL carry the model's text at the moment of the hover, not a stale copy

#### Scenario: Cancellation propagates
- **WHEN** Monaco cancels a hover because the pointer moved
- **THEN** the service call SHALL be aborted

#### Scenario: A failing service does not break the editor
- **WHEN** a service call rejects
- **THEN** the provider SHALL return no result
- **AND** the failure SHALL be reported through the host's error hook rather than thrown into Monaco

## ADDED Requirements

### Requirement: The completion provider passes the trigger character on
The completion provider SHALL send, as the request's `triggerCharacter`, the trigger character
Monaco reports in its completion context, and none when Monaco reports none.

#### Scenario: The trigger character reaches the service
- **WHEN** Monaco asks the provider for completions with a context whose trigger character is `.`
- **THEN** the completions request SHALL carry `triggerCharacter` `.`
- **AND** WHEN Monaco asks with no trigger character, as on Ctrl+Space, the request SHALL carry none
