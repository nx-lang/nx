## ADDED Requirements

### Requirement: Rust runtime places markup formulas
The Rust IR runtime SHALL accept modules that require `environment-v4`, SHALL evaluate `envContent`
nodes, stamp, place, run, settle and compare markup formulas, write and read their host form, and run
the handlers they make, as `nx-ir-format`, `environment-values` and `component-action-handlers`
define, with the same results and operation counts as the TypeScript runtime. Every API that returns
a component's rendered output or an entrypoint's result SHALL place it. A stored instance SHALL write
a formula held in its props, in an `$env` entry's value or in a handler's captured slots or captured
overrides in host form, and restoring SHALL check it as captured overrides
are checked, failing with a diagnostic, not a panic. Rebinding a kept instance SHALL replace a
handler held in a markup formula's captured locals as it replaces one in a handler's captured slots.

#### Scenario: Operation counts match the TypeScript runtime
- **WHEN** both runtimes evaluate and dispatch the `environment-placed-content` corpus program
- **THEN** their results, rendered outputs, effects and operation counts SHALL be the same

#### Scenario: A restored instance keeps its markup
- **WHEN** a host serializes a `Box` instance whose `body` prop holds a markup formula and restores
  it in a process that has prepared the same images
- **THEN** rendering the restored instance SHALL give the output the original gave
