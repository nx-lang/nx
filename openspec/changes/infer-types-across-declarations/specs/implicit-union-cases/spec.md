## MODIFIED Requirements

### Requirement: A value of unknown type is not passed through
A site whose union has an implicit case SHALL keep a value, or read it as that case, by the value's
inferred type where it is declared without an annotation or is a call of a function without a result
type, wherever that declaration is, as `type-inference` says. A value whose type is not known SHALL NOT reach the site as it is: it
SHALL be reported there, unless an error has been reported for it already, in this module or another. A
default that reads a field before it in its own record or union case SHALL know that field's declared type.

#### Scenario: An imported value without an annotation
- **WHEN** another module has `export let size = 12` and a file writes `width={size}` or `width={size * 2}` at a `Length` whose `px` case is implicit
- **THEN** each SHALL be `Length.px`, as it is with `export let size: int = 12`

#### Scenario: An imported value of the union
- **WHEN** another module has `export let half = <Length.percent value=50 />` and a file writes `width={half}`
- **THEN** it SHALL be that value, unchanged

#### Scenario: A default that reads a sibling
- **WHEN** a record declares `size: float64 = 3  width: Length = {size}`
- **THEN** `width` SHALL default to `Length.px` with `size`
- **AND** with `width` declared first and a top-level `let size: float64 = 5`, `width` SHALL default to `Length.px` with 5, whatever the type of the field `size`

#### Scenario: A value declared later in the file
- **WHEN** a file has `let card = <Card width={size} />` and, below it, `let size = 12`
- **THEN** `width={size}` SHALL be `Length.px` with 12
- **AND** the same SHALL hold for `width={size()}` and `let size() = { 12 }`

#### Scenario: A value with an error
- **WHEN** another module has `export let size = {nope}`, with no `nope`, and a file writes `width={size}`
- **THEN** only the undefined name SHALL be reported
