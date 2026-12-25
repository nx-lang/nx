## MODIFIED Requirements

### Requirement: Any other value is checked where it enters a constrained site
The compiled program SHALL check a value when the program runs, at the binding, whenever the value
is bound to a constrained site its type does not satisfy with no check, as defined above, and it
SHALL fail with `nx-ir-constraint` when the interval does not admit it. The author SHALL write
nothing for the check. The sites SHALL be the ones the constant check covers, plus each item of a
`for` result or sequence bound to a constrained item type, a value bound to an optional constrained
property, and a field of an update record derived from a record or component state with a
constrained field. For a sequence or a value that may be empty, the check SHALL apply to each item,
and the empty value SHALL pass. `NaN` SHALL fail every constraint. In a record or union-case
default, each field declared before it, the inherited ones first, SHALL have its declared type, also where a
top-level value shares the field's name. A default SHALL be checked only when its type does not satisfy the
field, as any other value is: `{a}` needs no check where `a` has the same constraint, `{width - 1}`
does, and a call whose return type satisfies the field needs none. A default of a type that the field
does not accept SHALL be an error where it is declared.

#### Scenario: A computed argument
- **WHEN** a file contains `let fade(amount: float64 where in 0.0..=1.0) = { amount }` and `let twice(x: float64) = { fade(x * 2.0) }`, and `twice(0.75)` runs
- **THEN** evaluation SHALL fail with `nx-ir-constraint`, naming `amount` and `0.0..=1.0`
- **AND** `twice(0.25)` SHALL return `0.5`

#### Scenario: A returned value
- **WHEN** a file contains `let clampLow(x: int): int where >= 0 = { x }` and `clampLow(-1)` runs
- **THEN** evaluation SHALL fail with `nx-ir-constraint`

#### Scenario: A default read from a sibling field
- **WHEN** a file contains `type Stroke = { width: int  inset: int where >= 0 = {width - 1} }` and `<Stroke width=0 />` runs
- **THEN** evaluation SHALL fail with `nx-ir-constraint`
- **AND** with `let abs0(x: int): int where >= 0 = { if x < 0 { 0 - x } else { x } }`, a default `{abs0(width)}` for `inset` SHALL get no check
- **AND** with `width: int where >= 0`, a default `{width}` for `inset` SHALL get no check

#### Scenario: A default of the wrong type that reads a sibling field
- **WHEN** a file contains `type Req = { n: int  label: string = {n} }`
- **THEN** the default SHALL be an error that names `string` and `int`

#### Scenario: Each item of a computed sequence
- **WHEN** a file contains `type Score = int where >= 0` and `let scores(xs: int+): Score+ = { for x in xs { x - 1 } }`, and `scores({ 1 0 })` runs
- **THEN** evaluation SHALL fail with `nx-ir-constraint`, since the second item is `-1`

#### Scenario: The body relies on its parameter
- **WHEN** a file contains `let fade(amount: float64 where in 0.0..=1.0) = { inner(amount) }` and `let inner(a: float64 where in 0.0..=1.0) = { a }`
- **THEN** the emitted IR SHALL check `amount` at the call of `fade` and SHALL NOT check it again at
  the call of `inner`
