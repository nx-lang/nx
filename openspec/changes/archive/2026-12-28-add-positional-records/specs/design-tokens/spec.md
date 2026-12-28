## MODIFIED Requirements

### Requirement: `@nx/design` is an unstable standard library of token types and tokens
The system SHALL provide a standard library `@nx/design`, imported as `import "@nx/design"`, that depends only
on `@nx/color` and the prelude, is free of diagnostics, and states in its source header and reference page
that it is `unstable`. It SHALL export the value types `Color` (the `@nx/color` type), `Spacing`, `Radius`,
`BorderWidth`, `FontSize`, `LineHeight`, `FontWeight`, `FontFamily`, `Opacity` and `Duration` as constrained
aliases, and the records `Easing`, `Shadow` and `TextStyle`. `Easing` SHALL be positional, as
`positional-records` defines, in the order of CSS's `cubic-bezier`: `x1`, `y1`, `x2`, `y2`. `Shadow` and
`TextStyle` SHALL NOT be. Each alias SHALL stay transparent to type checking, so a value of its base type is
accepted where it is expected.

#### Scenario: A spacing value accepts a plain number
- **WHEN** a module imports `@nx/design` and declares `let gap: Spacing = 12`
- **THEN** analysis SHALL accept it

#### Scenario: A constraint is enforced
- **WHEN** a module declares `let weight: FontWeight = 0`
- **THEN** analysis SHALL report the value as outside the type's constraint

#### Scenario: A curve
- **WHEN** a module declares `let snappy: Easing = (0.2, 0, 0, 1)`
- **THEN** it SHALL equal `<Easing x1=0.2 y1=0 x2=0 y2=1 />`
