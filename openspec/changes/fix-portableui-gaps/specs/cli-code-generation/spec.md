## ADDED Requirements

### Requirement: `run` and `codegen` show every diagnostic with its severity
`nxlang run` and `nxlang codegen` SHALL print each diagnostic of the program they analyze to standard
error, labeled with its own severity, whether or not there are errors. Only an error SHALL stop the
command and change its exit code. Standard output and generated files SHALL be the same with and without
warnings.

#### Scenario: A warning alone
- **WHEN** a file's only diagnostic is the warning `unused-inherited-prop`, and it is passed to `nxlang run` and to `nxlang codegen`
- **THEN** each SHALL print it once, labeled as a warning, with its place in the source
- **AND** each SHALL succeed, with the output it has without the warning

#### Scenario: A warning beside an error
- **WHEN** a workspace has that warning and a type error, and is passed to `nxlang codegen`
- **THEN** the first SHALL be labeled as a warning and the second as an error, and the command SHALL fail
