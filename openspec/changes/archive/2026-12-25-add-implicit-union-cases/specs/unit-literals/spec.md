## MODIFIED Requirements

### Requirement: A union case declares its units
A union case SHALL accept a `units` clause after its fields. The case SHALL have exactly one field,
inherited fields included, of a numeric type with no occurrence; anything else SHALL be an error at
the clause. A unit listed by two cases of one union SHALL be an error. A case without the clause
SHALL take no suffix, whatever its name.

At a union site, a suffix SHALL select the case that lists it, and the literal SHALL be equal in every
respect to constructing that case with the number multiplied by the factor, including the field's own
checks. A suffix that no case lists SHALL be read at the field of the union's implicit case, when it
has one and the field's type is a numeric type that has that unit or a union with a case that lists it.
Otherwise it SHALL be an error that lists the suffixes accepted there, those of the implicit case's
field included, or says that it accepts none. The units of any other field's type SHALL apply only
where that field itself is written, not at the union.

#### Scenario: Unit and percentage cases
- **WHEN** `type Length = | auto | px { value: float64 } units { px in=96 } | percent { value: float64 } units { % }` types a site
- **THEN** `12px` SHALL equal `<Length.px value=12 />`, `1in` SHALL equal `<Length.px value=96 />` and `50%` SHALL equal `<Length.percent value=50 />`

#### Scenario: A unit named differently from its case
- **WHEN** a case is `fraction { value: float64 } units { fr }`
- **THEN** `2fr` SHALL be that case with 2
- **AND** `2fraction` SHALL be an error that lists `fr`

#### Scenario: A case with no clause
- **WHEN** `type Shape = | circle { radius: float64 } | square { side: float64 }` types a site
- **THEN** `10circle` SHALL be an error

#### Scenario: Two cases claim a unit
- **WHEN** two cases of one union list `px`
- **THEN** the second SHALL be an error naming the first

#### Scenario: The field's constraint applies
- **WHEN** the case is `fr { value: float64 where > 0.0 } units { fr }`
- **THEN** `0fr` SHALL be reported as a constraint violation

#### Scenario: A clause on a case that cannot hold one number
- **WHEN** a case with no field, with two fields, or with a string field has a `units` clause
- **THEN** the clause SHALL be an error

#### Scenario: A unit of the implicit case's field
- **WHEN** `type Hide = | implicit after { delay: Duration } | never` types a site and `Duration` declares `units { ms s=1000 }`
- **THEN** `1.5s` SHALL equal `<Hide.after delay=1.5s />`

#### Scenario: The implicit case's field is a union
- **WHEN** `type Insets = | implicit all { value: Length } | none` types `padding`, and `Length` has cases that list `px` and `%`
- **THEN** `padding=20px` SHALL equal `<Insets.all value=20px />` and `padding=5%` SHALL equal `<Insets.all value=5% />`
- **AND** `padding=20kg` SHALL be an error that lists `px` and `%`

#### Scenario: A percentage is not a fraction at a union
- **WHEN** a union has `implicit px { value: float64 }` and no case that lists `%`
- **THEN** `50%` SHALL be an error
