## ADDED Requirements

### Requirement: Generated code places content formulas
Generated TypeScript and JavaScript SHALL compute placed content as the IR runtimes do: a
placed-content item the compiler marks as a content formula SHALL be generated as an object holding a
function of no arguments that closes over the locals it reads and reads the environment through the
generated helpers, with the runtime's `module` and `locals` in place of its `declaration`, `node` and
`fingerprint`. Generated code SHALL stamp, place and run it, and SHALL compute it for every operation
that needs its value, with the results the IR runtimes give. Serializing one with `JSON.stringify`
SHALL throw an error naming the component and the prop that holds it. The conformance comparison with
the IR runtimes SHALL compare a content formula by its `module` and `locals` and by the value placing
it gives.

#### Scenario: Generated JavaScript places content under the child's provide
- **WHEN** generated JavaScript renders `Box` from a `Page` whose `Box` content is `<b>{env.mode}</b>`
  and `Box` places its content under `provide env.mode="box"`
- **THEN** the `b` SHALL hold `"box"`, as in the IR runtimes
