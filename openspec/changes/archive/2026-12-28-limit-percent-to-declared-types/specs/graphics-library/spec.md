## MODIFIED Requirements

### Requirement: Gradient paints are ordinary reusable NX values
Paint SHALL expose color for a uniform canonical Color, linearGradient with explicit float64 x1/y1/x2/y2 and
stops, and radialGradient with explicit float64 cx/cy/radius and stops. Each GradientStop SHALL have a float64
offset, whose type declares `units { %=0.01 }`, and canonical Color, and SHALL be positional, as
`positional-records` defines, in that order.
Coordinates SHALL be element-local user units. Gradients SHALL be accepted in geometric fills, strokes, text
fills, Drawing backgrounds and helper Paint parameters through ordinary typed values and calls. They SHALL
require neither new graphics IR operations nor a paint registry. The earlier solid, linear and radial case
names SHALL NOT be retained as aliases. Coordinates and radii SHALL declare no units. The initial contract
SHALL clamp outside endpoint stops and SHALL expose no spread, units or interpolation-space option.

#### Scenario: Reuse across fill and stroke
- **WHEN** an imported function returns a named gradient Paint used by a Rectangle fill, a Line stroke and a Star helper
- **THEN** Rust and TypeScript IR evaluation SHALL preserve the same gradient geometry, ordered stops and canonical Color values in each use
- **AND** no renderer callback SHALL be required during evaluation

#### Scenario: Text and background accept gradients
- **WHEN** a Drawing background and a supported single-line Text fill use radial and linear Paint values
- **THEN** both SHALL type-check and evaluate with their gradient values intact
- **AND** text strokes SHALL remain unsupported

#### Scenario: Stops by position
- **WHEN** a gradient is written with `stops={(0, #dc2626) (0.5, #f59e0b) (1, #059669)}`
- **THEN** the stops SHALL equal the `GradientStop` elements with those offsets and colors

#### Scenario: A stop at a percentage
- **WHEN** a file writes `<GradientStop offset=50% color=#f00 />` and `<Circle cx=50% cy=0 r=1 />`
- **THEN** the offset SHALL be 0.5, and `cx=50%` SHALL be an error
