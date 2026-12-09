## ADDED Requirements

### Requirement: Evaluate once binds every runtime that implements it
Every IR runtime that implements evaluate once SHALL match the render-once records and the start of every session script.
The render-once records (`specs/value-stream/render-once/`) and each session script's `start`
(`specs/value-stream/runtime/`) SHALL be the contract for the Rust runtime's `render_once` and
`Session::start` and for the TypeScript runtime's `renderOnce` alike: the rendered value, the fuel,
the meter report in the terms of this capability's events and, for a script's start, the first
batch's bytes, the mirror's value and the live-node count. The records SHALL stay written by the
Rust runner, and a change that alters what they hold SHALL pass in both runtimes before it is
archived. A runtime that cannot measure its stack MAY end a call that the Rust runtime ends with
`maxStackBytes` with another `nx-ir-resource-limit` instead; it SHALL return no value for that call.

#### Scenario: A record changed by Rust fails the TypeScript runner until it matches
- **WHEN** a change regenerates a render-once record with a different fuel for an entrypoint
- **THEN** the TypeScript runner SHALL fail on that entrypoint until the TypeScript runtime spends the
  same fuel

#### Scenario: A stack limit may be reported differently
- **WHEN** an entrypoint's Rust render fails naming `maxStackBytes`
- **THEN** the TypeScript render SHALL fail with `nx-ir-resource-limit` naming `maxStackBytes`,
  `maxInstanceDepth`, `maxFuel` or `engine`, and return no value
