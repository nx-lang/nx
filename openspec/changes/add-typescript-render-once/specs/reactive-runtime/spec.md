## ADDED Requirements

### Requirement: Evaluate once binds every runtime that implements it
Every IR runtime that implements evaluate once SHALL match the render-once records and session script starts.
The render-once records (`specs/value-stream/render-once/`) SHALL hold, for every function
entrypoint of every conformance corpus program, the rendered value in the goldens' tagged form, the
fuel and the meter report, or the failure's code followed by `:` and the limit's name when it names
a limit. Those records and each session script's
`start` (`specs/value-stream/runtime/`) SHALL be the contract for the Rust runtime's `render_once`
and `Session::start` and for the TypeScript runtime's `renderOnce` alike; for a script's start it
includes the first batch's bytes, the mirror's value and the live-node count. The records SHALL be
written by the Rust runner, and a change that alters them SHALL pass in both runtimes before it is
archived. A runtime that cannot measure its stack MAY end a call that the Rust runtime ends with
`maxStackBytes` with another `nx-ir-resource-limit`, returning no value.

#### Scenario: A record changed by Rust fails the TypeScript runner until it matches
- **WHEN** a change regenerates a render-once record with a different fuel for an entrypoint
- **THEN** the TypeScript runner SHALL fail on that entrypoint until the TypeScript runtime spends the
  same fuel

#### Scenario: Records hold the rendered value
- **WHEN** the Rust runner writes `specs/value-stream/render-once/components.json`
- **THEN** the `main.nx::root` entry SHALL hold the tagged read of the entry's first batch, which
  equals the value `render_once` returns, beside its fuel and meter report
