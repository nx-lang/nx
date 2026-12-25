## ADDED Requirements

### Requirement: A plain value at a union is edited as written
At a property whose type is a union with an implicit case, a literal read as that case SHALL open the
editor its own kind has: the number editor, the color picker or the text editor. A number's bounds and
step SHALL be those of the case's field, and it SHALL be written back without a suffix. The author MAY
type a suffix the union accepts, and the editor SHALL then write it.

#### Scenario: A plain number
- **WHEN** the reader clicks `120` in `width=120` and types `140`
- **THEN** the source SHALL read `width=140`

#### Scenario: Changing to a percentage
- **WHEN** the reader types `50%` in that field
- **THEN** the source SHALL read `width=50%`

#### Scenario: Another case keeps its editor
- **WHEN** the reader clicks `auto` in `width=auto`
- **THEN** the choices SHALL be the union's cases as they are without the modifier, and a plain value is written in Source

#### Scenario: A color at a paint
- **WHEN** the reader clicks the color in `fill=#f00`
- **THEN** the color picker SHALL open, and a picked color SHALL be written as a color
