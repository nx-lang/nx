## ADDED Requirements

### Requirement: A field's default reads the fields before it
Within the default of a record or union-case field, a name SHALL mean the field of that name declared
before it, if there is one, and otherwise what it means in the module. The inherited fields SHALL come
before the declaration's own. The default's own field and the fields after it SHALL NOT be in scope, and
neither SHALL the fields of another case. A name that means nothing SHALL be reported as an undefined
identifier where it is written. A field SHALL have its declared type in the default, and the default SHALL
be checked against the type of the field it is for. These are the rules for the defaults of component
props, state fields and function parameters.

#### Scenario: A default that reads an earlier field
- **WHEN** a file contains `type Box = { a: int = 3  half: float64 = {a / 2} }` and `<Box />` runs
- **THEN** `half` SHALL be `1.0`, since both operands are integers

#### Scenario: A top-level value that shares a later field's name
- **WHEN** a file contains `let size: string = "top"` and `type O = { label: string = {size}  size: int = 3 }`
- **THEN** it SHALL be accepted, and `<O />` SHALL have the label `top`
- **AND** `type O = { size: int = {size} }` SHALL be an error that names `int` and `string`

#### Scenario: An optional field
- **WHEN** a file contains `type O = { a?: int  b: int = {a} }`
- **THEN** the default SHALL be an error that names `int` and `int?`
- **AND** `{a ?? 0}` SHALL be accepted

#### Scenario: A field declared after the default
- **WHEN** a file contains `type R = { b: int = { a + 1 }  a: int }` and no top-level `a`
- **THEN** `a` SHALL be reported as an undefined identifier
- **AND** so SHALL it be in a case of a union whose other case has a field `a`
