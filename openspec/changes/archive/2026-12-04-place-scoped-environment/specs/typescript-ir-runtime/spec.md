## ADDED Requirements

### Requirement: TypeScript runtime places markup formulas
The TypeScript runtime SHALL accept modules that require `environment-v4`, SHALL evaluate
`envContent` nodes, stamp, place, run, settle and compare markup formulas, write and read their host
form, and run the handlers they make, as `nx-ir-format`, `environment-values` and
`component-action-handlers` define, with the same results and operation counts as the Rust IR
runtime. Every API that returns a component's rendered output or an entrypoint's result SHALL place
it.

#### Scenario: Markup placed under the child's provide
- **WHEN** a host initializes `Page`, whose `Box` content is `<div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div>`,
  and initializes `Box` from `Page`'s rendered descriptor, passing `Page`'s instance
- **THEN** `Box`'s rendered output SHALL hold the `div` with `mode` read under `Box`'s provide
- **AND** dispatching the button's token against the `Box` instance SHALL return `Page`'s state
  update as an effect, as for any content child's handler

#### Scenario: The corpus program passes
- **WHEN** the runtime's tests run the `environment-placed-content` corpus program
- **THEN** its values, rendered outputs, effects and operation counts SHALL equal the expected ones
