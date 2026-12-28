## ADDED Requirements

### Requirement: An argument that doesn't fit is reported by its parameter
In a call by position, an argument that doesn't fit its parameter SHALL be reported at the argument, naming the
parameter and its type, as a value in a construction by position is reported by its field. A wrong number of
arguments SHALL be reported with the names of the required parameters that are missing, or with the number of
arguments that the function takes.

#### Scenario: The second argument
- **WHEN** a file contains `let f(a: int, b: string) = { a }` and calls `f(1, 2)`
- **THEN** the error SHALL be at `2`, and SHALL say that `b` expects `string`

#### Scenario: A missing argument
- **WHEN** the file calls `f(1)`
- **THEN** the error SHALL name `b`

### Requirement: A paren-style function declares each parameter once
Two parameters of one paren-style function SHALL NOT have the same name. The second SHALL be an error that names
it, as it is for an element-style function and for the fields of a record.

#### Scenario: A repeated name
- **WHEN** a file contains `let f(a: int, a: int) = { a }`
- **THEN** the second `a` SHALL be rejected
