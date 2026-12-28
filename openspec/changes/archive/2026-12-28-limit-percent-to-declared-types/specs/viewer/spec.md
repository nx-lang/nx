## MODIFIED Requirements

### Requirement: The number editor keeps a suffix
A suffixed literal SHALL open the number editor on its number with the suffix shown beside it, and an
edit SHALL write the same suffix back. The author MAY type another suffix the type accepts, as the
source tree lists them; the editor SHALL NOT commit one it does not, `%` at a number type without
units included.

At a numeric site, bounds and the `min`, `max` and `step` hints SHALL be divided by the suffix's
factor, and notes SHALL be in the written unit. With no `step` hint, the step SHALL be derived as "A
number's editor keeps within its constraint" says, from the converted range, and SHALL be 1 where that
gives none. At a union site the case's field supplies the bounds.

#### Scenario: Step a percentage
- **WHEN** the author steps up `opacity=85%` twice, at `float64 where in 0.0..=1.0 units { %=0.01 }` with no hints
- **THEN** the source SHALL read `opacity=95%` and then `opacity=100%`

#### Scenario: A note in the written unit
- **WHEN** the author types `150` in that field
- **THEN** nothing SHALL be committed and the note SHALL read `At most 100%`

#### Scenario: A percentage of a coordinate
- **WHEN** the author types `50%` in the field of `x=10`, at `float64`
- **THEN** nothing SHALL be committed

#### Scenario: A step hint
- **WHEN** a `Duration` is hinted `step=100` and the author steps up `1.5s`
- **THEN** the source SHALL read `1.6s`
