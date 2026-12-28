## MODIFIED Requirements

### Requirement: Canonical geometry values use float64 records
The library SHALL export Point with required float64 x/y fields, Size with required float64
width/height fields, and Rect with required float64 x/y/width/height fields. They SHALL be
positional, as `positional-records` defines, with their fields in this order. They SHALL be
ordinary NX records, with canonical declaration identities owned by the geometry root module.
They SHALL have no implicit property defaults, graphics appearance, element inheritance, or
renderer-specific payload.

#### Scenario: Fractional and large coordinates retain public precision
- **WHEN** a program evaluates a Rect with x=10000000.25, y=-2.5, width=0.125, and height=3.75
- **THEN** the value SHALL preserve those float64 fields without intermediate float32 conversion

#### Scenario: Missing dimensions are diagnosed
- **WHEN** a program constructs a Size or Rect without a required width or height
- **THEN** ordinary invocation checking SHALL diagnose the missing property

#### Scenario: Written by position
- **WHEN** a program writes `(10, 20)` where a Point is expected, `(200, 120)` where a Size is, and `(0, 0, 200, 120)` where a Rect is
- **THEN** the values SHALL equal the elements that name the same fields
