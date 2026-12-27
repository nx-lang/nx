## ADDED Requirements

### Requirement: The files of a program are type-checked together
The files of a workspace, and the files of a library, SHALL be type-checked as one unit, so that a
declaration without a type has its inferred type in each of them, as `type-inference` says. The result
SHALL NOT depend on the order in which files are submitted.

Analysis of one prepared module on its own SHALL infer that module's declarations. A declaration without a
type in a peer module that isn't analyzed with it SHALL have an unknown type there.

#### Scenario: Two files that read each other
- **WHEN** a workspace has `a.nx` with `export let x = {y}` and `export let z = 3`, and `b.nx` with `export let y = {z}`, each importing the other
- **THEN** analysis SHALL succeed, whichever file is submitted first

#### Scenario: An error in one file
- **WHEN** a file of a workspace has a syntax error
- **THEN** the other files SHALL still be checked together
