## ADDED Requirements

### Requirement: Generated TypeScript names an inferred type by its declaration
Generated TypeScript that spells an inferred type naming a record, union or component SHALL refer to the
declaration that the type comes from, whatever that name means in the module being generated, and SHALL
import it when another module declares it.

#### Scenario: A type the module does not import
- **WHEN** `a.nx` exports `type Palette = { red: int }` and a `palette` of that type, and `main.nx` imports only `palette` and has `export let get() = { palette }`
- **THEN** the TypeScript of `main.nx` SHALL import `Palette` from the module generated for `a.nx`, and SHALL type-check

#### Scenario: A type whose name is taken
- **WHEN** `main.nx` also declares `type Palette = { other: string }`
- **THEN** the result of `get` SHALL still be the `Palette` of `a.nx`
