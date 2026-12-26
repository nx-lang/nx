## ADDED Requirements

### Requirement: An inherited property's type is read where it was declared
The type of an inherited property SHALL be read in the module of the declaration that wrote it, at every
use of the component or record that inherits it. It SHALL NOT be read in the module of the inheriting
declaration, nor in the one that uses it, whether or not either can name the type.

#### Scenario: The type is not in scope
- **WHEN** `base.nx` declares `type Pad = | none | some { n: int }` and `abstract component <Base pad: Pad />`, `mid.nx` has `import "./base.nx" as q` and `component <Panel extends q.Base /> = …`, and a third file imports only `mid.nx` and writes `<Panel pad="x" />`
- **THEN** it SHALL be reported as expecting `Pad`

#### Scenario: Another type with the same name
- **WHEN** `mid.nx`, or the file that uses `Panel`, declares its own `type Pad = float64`
- **THEN** `pad` SHALL take a `Pad` of `base.nx`, and SHALL NOT take a number

### Requirement: An element that calls a function has the result type the function declares
An element that calls a function SHALL have the function's declared result type, read in the module that
declares the function, as a call written `f()` has.

#### Scenario: A result type the importer has not imported
- **WHEN** a library has `export type Text = { t: string }` and `export let <Title/>: Text = <Text t="x" />`, and a file imports only `Title` and writes `let n: int = <Title/>`
- **THEN** it SHALL be reported as finding `Text`
- **AND** the same SHALL hold when the file declares a `Text` of its own
