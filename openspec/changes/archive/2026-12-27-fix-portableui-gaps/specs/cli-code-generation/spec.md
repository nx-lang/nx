## ADDED Requirements

### Requirement: `run` and `codegen` show every diagnostic with its severity
`nxlang run` and `nxlang codegen` SHALL print each diagnostic of the source files they compile to standard
error, labeled with its own severity, whether or not there are errors, and in the same format for a file
and for a workspace. Warnings in a library that the program imports, a standard library included, SHALL
NOT be printed. Only an error SHALL stop the command and change its exit code. Standard output and
generated files SHALL be the same with and without warnings.

#### Scenario: A warning alone
- **WHEN** a file's only diagnostic is the warning `unused-inherited-prop`, and it is passed to `nxlang run` and, alone and in a workspace directory, to `nxlang codegen`
- **THEN** each SHALL print it once, labeled as a warning, with its place in the source
- **AND** each SHALL succeed, with the output it has without the warning

#### Scenario: A warning beside an error
- **WHEN** a workspace has that warning and a type error, and is passed to `nxlang codegen`
- **THEN** the first SHALL be labeled as a warning and the second as an error, and the command SHALL fail
