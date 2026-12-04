## ADDED Requirements

### Requirement: A handler made by deferred markup captures the overrides where the markup was written
A runtime SHALL capture, for a handler whose node carries the environment flag and that it makes
while it runs a markup or item formula, the formula's `around` entries followed by the overrides of the
`envProvide` nodes inside the run that are being evaluated around the handler, outermost first. It
SHALL NOT capture the formula's stamps, the overrides of the placing body or the environment of the
place. The handler's captured slots SHALL be taken from the formula's captured locals, and a state
field among them SHALL still be read live when the handler runs against its owner. The Rust and
TypeScript IR runtimes SHALL capture alike.

#### Scenario: A handler made at the place
- **WHEN** a component renders
  `{ provide env.mode="page" { <Box><div class={env.mode}>{provide env.tone="inner" { <Button onTapped=<State.Update last={env.mode + env.tone} /> /> }}</div></Box> } }`
  and `Box` places its content under `provide env.mode="box"`
- **THEN** the `div` SHALL hold `class` `"box"`
- **AND** the handler SHALL hold two captured overrides, `mode` `"page"` and then `tone` `"inner"`
- **AND** tapping it SHALL set `last` to `"pageinner"`

#### Scenario: A handler made by a helper function the markup calls
- **WHEN** a module declares `action Ping = { mode: string }` and
  `let pinger() = <Button onTapped=<Ping mode={env.mode} /> />`, and a component renders
  `{ provide env.mode="page" { <Box><div class={env.mode}>{pinger()}</div></Box> } }`, where `Box`
  places its content under `provide env.mode="box"`
- **THEN** the `div` SHALL hold `class` `"box"`
- **AND** dispatching the button's handler SHALL give the host effect `<Ping mode="page" />`
