## ADDED Requirements

### Requirement: A library publishes every declaration with its type
A library's published interface SHALL include each of its exported and library-visible declarations, whether
or not its type is written. Where a type is inferred, dependent analysis SHALL use the type that the
library's own analysis found, with the declaring origin of every record and union in it. A declaration
whose type could not be inferred because of an error SHALL still be published, without a type.

#### Scenario: A value that reads a sibling file
- **WHEN** one file of a library has `export let chained = {other}` and another has `export let other = 3`
- **THEN** a file that imports the library SHALL see `chained` as an `int`

#### Scenario: A function that calls a sibling file's
- **WHEN** one file of a library has `export let total() = { count() }` and another has `export let count() = { 3 }`
- **THEN** a file that imports the library SHALL see `total()` as an `int`
