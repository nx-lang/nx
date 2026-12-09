## ADDED Requirements

### Requirement: A number at an untyped position is written by its value
A producer SHALL choose the tag of a number at an untyped position from the number alone.
A position is typed when the declared item type of its field is `int`, `float` or `float32`. At a
`float` or `float32` position every number SHALL be written as a float. At an `int` position an int
SHALL be written as an int, and a float SHALL be written as the int of its value when it is integral
and from `-2^53` to `2^53` (`-0.0` as `0`) and as a float otherwise. Every other position is
untyped: an element's property or content, an open record's entry, the root, and a field whose
declared item type is `object`, a type alias or any other type that does not say int or float. At an
untyped position a float whose value is integral and from `-2^53` to `2^53` SHALL be written as the
int of that value, by the int rule of this capability, and every other float SHALL be written as a
float: `-0.0`, NaN, the infinities, a float with a fraction and an integral float beyond `2^53`. An
int SHALL be written as an int at every position, beyond `2^53` too, except in a runtime whose
numbers carry no int variant, where a computed int beyond `2^53` is a float and SHALL be written
as one. The rule SHALL hold for values
in ops, for template statics and for the reference producer, so that a runtime whose numbers carry
no int or float variant writes the same cells.

#### Scenario: An integral float at an element property is an int
- **WHEN** a producer writes `<meter value={1.0} />`, whose `value` property holds the float `1.0`
- **THEN** the property's value SHALL be the small int `1`
- **AND** a mirror's tagged read SHALL be `{"int": "1"}`

#### Scenario: A typed float field stays a float
- **WHEN** a producer writes a record whose field `size: float` holds `14.0`
- **THEN** the field's value SHALL be a float with the bits of `14.0`

#### Scenario: Negative zero and NaN stay floats
- **WHEN** a producer writes `-0.0` and NaN at fields of type `object`
- **THEN** both values SHALL be floats, with the bits `8000000000000000` and `7ff8000000000000`

#### Scenario: An integral float beyond 2^53 stays a float
- **WHEN** a producer writes the float `9007199254740994.0` at an element property
- **THEN** the value SHALL be a float
- **AND** the int `9007199254740993` at the same position SHALL be an int
