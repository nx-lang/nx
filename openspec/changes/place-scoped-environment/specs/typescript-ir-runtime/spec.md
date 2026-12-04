## ADDED Requirements

### Requirement: TypeScript runtime places content formulas
The TypeScript runtime SHALL accept modules that require `environment-v4`, SHALL evaluate
`envContent` nodes, stamp, place, run and compare content formulas, write and read their host form,
and run the handlers they make, as `nx-ir-format`, `environment-values` and
`component-action-handlers` define, with the same results and operation counts as the Rust IR
runtime. Every API that returns a component's rendered output or an entrypoint's result SHALL place
it.

#### Scenario: Content placed under the child's provide
- **WHEN** a host initializes `Page`, whose `Box` content reads `env.mode`, and initializes `Box`
  from `Page`'s rendered descriptor, passing `Page`'s instance
- **THEN** `Box`'s rendered output SHALL hold the content with `mode` read under `Box`'s provide
- **AND** dispatching a token of a handler in that content against the `Box` instance SHALL return
  `Page`'s state update as an effect, as for any content child's handler

#### Scenario: The corpus program passes
- **WHEN** the runtime's tests run the `environment-placed-content` corpus program
- **THEN** its values, rendered outputs, effects and operation counts SHALL equal the expected ones
