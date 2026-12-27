## ADDED Requirements

### Requirement: A bare name inside braces is a case where no value has that name
Inside braces, a name that no visible value has SHALL be read as the unbraced form reads it: as the
payloadless case of that name of the union expected there, with or without an import of the union. The
expected type SHALL reach a name through the forms by which it reaches a suffixed literal, as
`unit-literals` defines: parentheses, list items, the branches of `if` and match, the body of `for`,
`let … in` and `provide`, both sides of `??`, a block's result, and a function's declared result. Each
place that gives a suffixed literal its type from a union SHALL give a name its type: a property, a
function argument, a default, an override, and the other side of `==` or `!=`.

A visible value of that name SHALL win, whatever its type is: a parameter, a prop, a state field, a local
binding, a loop variable, or a value or function of the module or of an import. In a field's default, the
field itself and the later fields of its declaration SHALL count as values, although the default can't
read them, so such a name stays an error. A type, a component or an action is not a value and SHALL NOT
win. Where the value that wins doesn't fit the place and the expected union has a case of that name, the
type error SHALL say so. It SHALL show the unbraced form, `align=end`, where the name is the whole value
of a property, and otherwise the qualified form where the file can name the union.

A name that is neither SHALL be reported once, as `undefined-identifier`, at the name. Where a union is
expected, the message SHALL name the union and suggest a case with a similar name, and for a case with a
payload it SHALL show the constructor. Where no union is expected, the name SHALL stay undefined: in a
`let` without a type, as an operand of any other operator, or as a condition or
the subject of a match. There a name that is only a type, a component or an action SHALL stay the error
it is. A name before a `.`, as in `Align.end`, SHALL keep its meaning.

#### Scenario: A list
- **WHEN** `columns` has type `Track+`, `Track` has the cases `auto` and `fr { value: float64 } units { fr }`, and a file writes `columns={auto 1fr}`
- **THEN** the value SHALL be that of `columns={Track.auto <Track.fr value=1 />}`

#### Scenario: A branch
- **WHEN** a file contains `type Align = start | end`, `external component <Box align: Align />` and `component <Switch checked: boolean /> = { <Box align={if checked { end } else { start }} /> }`
- **THEN** each branch SHALL be the case of `Align`

#### Scenario: A result, an argument and a fallback
- **WHEN** a file contains `let side(a?: Align): Align = { a ?? start }` and `let s = { side(end) }`
- **THEN** both names SHALL be cases of `Align`

#### Scenario: Beside a plain value
- **WHEN** `width` has type `Length` with the cases `auto` and `implicit px { value: float64 }`, and a file writes `width={if wide { 120 } else { auto }}`
- **THEN** the branches SHALL be `Length.px` with 120 and `Length.auto`

#### Scenario: A variable wins
- **WHEN** a function has a parameter `end: Align` and its body writes `<Box align={end} />`
- **THEN** `align` SHALL be the parameter, and `<Box align=end />` in the same body SHALL be the case

#### Scenario: A variable that doesn't fit
- **WHEN** `component <Bar end: string /> = { <Box align={end} /> }` is checked
- **THEN** the error SHALL say that `align` expects `Align` and that `end` here is a `string`, and SHALL show `align=end` for the case
- **AND** for `align={if on { end } else { start }}` it SHALL show `Align.end`, or say that `Align` has the case where the file can't name it

#### Scenario: A type of the same name
- **WHEN** a file declares `type Shape = Circle | Square` and a component `Circle`, and writes `shape={Circle}` at a `Shape` property
- **THEN** the value SHALL be `Shape.Circle`

#### Scenario: A misspelled case
- **WHEN** a file writes `columns={atuo 1fr}`
- **THEN** the only error SHALL be `undefined-identifier` at `atuo`, naming `Track` and suggesting `auto`

#### Scenario: No expected union
- **WHEN** a file contains `let a = { end }` and `let b = { end == start }`, with no value of these names
- **THEN** each name SHALL be reported as undefined

#### Scenario: A comparison
- **WHEN** a file contains `let isEnd(x: Align): boolean = { x == end }`
- **THEN** `end` SHALL be the case of `Align`

#### Scenario: A default that names a later field
- **WHEN** a file contains `component <Bar align: Align = {end} end: Align = start />` or `state { end: Align = {end} }`
- **THEN** `end` in braces SHALL be reported as undefined, as `component-syntax` requires
