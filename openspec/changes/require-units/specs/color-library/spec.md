## MODIFIED Requirements

### Requirement: Color is a union of color spaces
`Color` SHALL be a union with the cases `srgb { r g b alpha }`, `displayP3 { r g b alpha }`, `oklab
{ l a b alpha }` and `oklch { l c h alpha }`, each field float32 and each `alpha` non-premultiplied
with default 1. The library SHALL export `Hue = float32 where >= 0.0 && < 360.0 optional units { deg turn=360 }`. `r`, `g`, `b`, `l` and every
`alpha` SHALL have type `float32 where in 0.0..=1.0` and SHALL declare `optional units { %=0.01 }`. Oklch `c`
SHALL be constrained to `>= 0.0` and `h` SHALL have type `Hue`. Oklab `a` and `b` SHALL be finite
and otherwise unconstrained. The types of `c`, `a` and `b` SHALL declare `optional units { %=0.004 }`, so
that 100% is 0.4 as in CSS. `srgb` and `displayP3` channels SHALL be encoded with the sRGB transfer
curve, using the sRGB and Display P3 primaries respectively. Because the ranges are value
constraints, an ordinary record construction SHALL be checked by the existing constant and runtime
constraint rules. `validate` SHALL accept any case and fail with `color-invalid-channel`, naming the
field, for a value that bypassed those rules, such as one read without a typed boundary. Library
functions SHALL validate every Color input. Constructors SHALL validate before narrowing, SHALL
round stored channels to IEEE float32 nearest/ties-to-even, and SHALL normalize signed zero. No
library function SHALL expose a channel of a color without naming its space, through a case or a
conversion.

#### Scenario: Omitted alpha and precision
- **WHEN** srgb receives (0.123456789, 0.4, 0.8) without alpha
- **THEN** it SHALL return `Color.srgb` with those channels rounded to float32 and alpha 1, without byte quantization

#### Scenario: A constrained record is checked
- **WHEN** a module declares `let c: Color = <Color.srgb r=2 g=0 b=0 />`
- **THEN** analysis SHALL report `2.0` as outside the constraint for `r`

#### Scenario: Invalid SDK record
- **WHEN** an SDK client passes a `Color.oklch` with `c` = -1 to a function whose parameter is typed
  with Color
- **THEN** the call SHALL fail at the boundary with `nx-ir-boundary-constraint` before the function
  runs
- **AND** when a value reaches the library without a typed boundary, as graphics preparation reads a
  scene, a channel out of range, NaN or infinity SHALL fail with color-invalid-channel

#### Scenario: A wide color keeps its space
- **WHEN** a program evaluates `oklch(0.7, 0.3, 145)`
- **THEN** the result SHALL be `Color.oklch` with those channels, although the color is outside sRGB and Display P3

#### Scenario: A field takes percentages and hue units
- **WHEN** a file writes `<c.Color.oklch l=70% c=50% h=0.5turn />`
- **THEN** it SHALL equal `<c.Color.oklch l=0.7 c=0.2 h=180 />`

#### Scenario: A hue field does not wrap
- **WHEN** a file writes `h=1turn` in that element
- **THEN** it SHALL be reported as outside the constraint for `h`, as `h=360` is

### Requirement: Color functions take percentages and hue units
A function's parameter SHALL take the suffixes its color field takes. Channels, lightness,
saturation, whiteness, blackness and alpha that range from 0 to 1, and the `amount` and `weight` of the
functions that adjust and mix colors, SHALL declare `units { %=0.01 }`, as SHALL the fields in [0, 1] of the
channel records that conversions return. The 0 to 255 channels of `rgb` and `rgba` SHALL declare `units { %=2.55 }`, and Oklch
chroma and Oklab `a` and `b` SHALL declare `units { %=0.004 }`. Hue parameters and the `degrees` of
`rotateHue` SHALL declare `units { deg turn=360 }` without a range, since these functions wrap.
Stored values SHALL NOT change. The units of every type in the library SHALL be `optional`, as plain numbers are usual
in colors: each clause named here is written `optional units { … }`.

#### Scenario: Percentages
- **WHEN** a file evaluates `c.rgb(100%, 50%, 0%)`
- **THEN** it SHALL equal `c.rgb(255, 127.5, 0)` and `c.srgb(100%, 50%, 0%)`

#### Scenario: An amount
- **WHEN** a file evaluates `c.lighten(x, 10%)`
- **THEN** it SHALL equal `c.lighten(x, 0.1)`

#### Scenario: Hue
- **WHEN** a file evaluates `c.hsl(120deg, 50%, 50%)` and `c.rotateHue(x, -90deg)`
- **THEN** they SHALL equal `c.hsl(120, 0.5, 0.5)` and `c.rotateHue(x, -90)`
