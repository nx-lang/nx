## ADDED Requirements

### Requirement: The update record of a props or state record stands on its own
A module SHALL be able to use `T.Props.Update` or `T.State.Update` without using `T.Props` or `T.State`
elsewhere, whether `T` is concrete, abstract, external, or imported.

#### Scenario: Only the update record is used
- **WHEN** a module contains only `external component <Text fontSize: int = 1 />` and `let root() = <Text.Props.Update fontSize=3 />`
- **THEN** it SHALL compile, and `root()` SHALL be a `Text.Props.Update` that holds only `fontSize`
