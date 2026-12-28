## ADDED Requirements

### Requirement: A construction by position reads as an element
A record or case constructed by position SHALL have the row, the inspector and the editors that the element with
the same fields has, each value under the name or label of its field. In code that reads as written, it SHALL keep
its parentheses.

Where the host has set `editable`, the menus and the list of properties that an element does not set SHALL offer only
what the source edit takes: adding the property with the next position, and removing the last value where it may
be omitted. The other properties SHALL still be listed.

#### Scenario: A stop
- **WHEN** a reader opens the first item of `stops={(0, #dc2626) (1, #059669)}`
- **THEN** the inspector SHALL show `Offset` with 0 and `Color` with its swatch, as for `<GradientStop offset=0 color=#dc2626 />`
- **AND** picking another color SHALL write it in the same place

#### Scenario: Reordering
- **WHEN** the reader drags the first stop below the second
- **THEN** one `nx-edit` SHALL fire that moves it
