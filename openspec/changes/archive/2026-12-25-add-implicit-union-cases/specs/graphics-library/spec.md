## ADDED Requirements

### Requirement: A color is a paint
`Paint.color` SHALL be the implicit case of `Paint`, so that a `Color` can be written wherever a paint
is expected. The library's documentation and examples SHALL write a uniform paint as its color.

#### Scenario: A color as a fill
- **WHEN** a drawing contains `<Rectangle width=10 height=10 fill=#f00 />`
- **THEN** the rectangle SHALL be painted as with `fill=<Paint.color color=#f00 />`

#### Scenario: Other paints are unchanged
- **WHEN** a drawing writes `fill=none` or gives a gradient
- **THEN** it SHALL mean what it means without the modifier
