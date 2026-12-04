## ADDED Requirements

### Requirement: Generated code places markup formulas
Generated TypeScript and JavaScript SHALL compute deferred markup as the IR runtimes do, with the
results they give; generated code counts no operations. A markup node the compiler wraps in
`envContent` SHALL be generated as an object holding a function of no arguments that closes over the
locals it reads and reads the environment through the generated helpers, with the runtime's `module`
and `locals` in place of its `declaration`, `node` and `fingerprint`. Generated code SHALL stamp,
place, run, settle and compare it as `environment-values`, `value-equality` and `nx-ir-format`
define. Serializing one with `JSON.stringify` SHALL throw an error naming the component and the prop
that hold it. The conformance comparison with the IR runtimes SHALL compare a markup formula by its
`module` and `locals` and by the value placing it gives.

#### Scenario: Generated JavaScript places markup under the child's provide
- **WHEN** generated JavaScript renders `Box` from a `Page` whose `Box` content is `<b>{env.mode}</b>`
  and `Box` places its content under `provide env.mode="box"`
- **THEN** the `b` SHALL hold `"box"`, as in the IR runtimes

#### Scenario: Generated equality runs markup
- **WHEN** generated JavaScript evaluates `body == <b>x</b>` for a body whose markup gives `<b>x</b>`
  at the comparison
- **THEN** the result SHALL be `true`, as in the IR runtimes
