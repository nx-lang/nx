## MODIFIED Requirements

### Requirement: `env.Update` is the type of a bundle of overrides
`env.Update` SHALL be an update record type whose fields are the environment values visible where it is
written, each optional, with a record-typed value taking that record's update type, so that a bundle can
update fields of it. That update type SHALL be recognized by the record's declaration, however the file
spells it, and the update type of another record with the same name SHALL be rejected. `<env.Update …/>`
SHALL construct one, and a field SHALL name an environment value as an `env.` read does. A bundle SHALL
identify each value by its declaration, not by its name, so that a main module that applies a bundle built
in another module applies it to the values that module meant, whether or not the main module can see them.
Two `env.Update` values built in different modules SHALL both be accepted by `provide`. A bundle SHALL
hold its overrides as an environment override holds its value: a value that reads no environment value is
computed where the bundle is built, and any other is kept as a formula with the locals it captured,
computed where a value is read. So a bundle SHALL mean the same wherever it is applied, whether it is
named, written inline, or passed through a prop, a local or a `for` item.

#### Scenario: A bundle field updates part of a record
- **WHEN** a bundle is `<env.Update color=<SemanticColors.Update accent=#f472b6 /> />` and the main
  module provides it
- **THEN** `env.color` with no override around it SHALL be the default with `accent` replaced

#### Scenario: A bundle passed as a prop still follows the mode
- **WHEN** `component <Banner theme: env.Update /> = { provide env with theme { <Hero /> } }`, a body
  renders `<Banner theme=marketing env.colorMode=dark />`, `marketing` is
  `<env.Update color={ if env.colorMode is { light => a dark => b } } />`, and `Hero` reads
  `env.color`
- **THEN** `Hero` SHALL read `b`

#### Scenario: The record is imported under an alias
- **WHEN** a file contains `import "@nx/design" as design` and `<env.Update radius=<design.RadiusScale.Update md=8px /> />`
- **THEN** it SHALL have the value that it has with a plain import and `RadiusScale.Update`
- **AND** the same field SHALL be accepted in `provide env with { … }` and in `brand with { … }`, where `brand` is an `env.Update`

#### Scenario: Another record with the same name
- **WHEN** a file imports a module with `as ui` that declares `environment radius: R`, declares its own `type R = { a: int = 9 }`, and writes `<env.Update radius=<R.Update a=5 /> />`
- **THEN** it SHALL be rejected, telling the two types apart by their modules
