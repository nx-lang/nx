## ADDED Requirements

### Requirement: A handler made by placed content captures the overrides around the content where it was built
A runtime SHALL capture, for a handler whose node carries the environment flag and that it makes
while it runs a content formula, the content formula's `around` entries, followed by the overrides of the
`envProvide` nodes inside the content that are being evaluated around the handler, outermost first.
It SHALL NOT capture the formula's stamps, the overrides of the placing body or the environment of
the place. The handler's captured slots SHALL be taken from the content formula's captured locals.
The Rust and TypeScript IR runtimes SHALL capture alike.

#### Scenario: A handler in content placed under another provide
- **WHEN** a component renders
  `{ provide env.mode="page" { <Box>{provide env.tone="inner" { <Button onTapped=<State.Update last={env.mode + env.tone} /> /> }}<b>{env.mode}</b></Box> } }`
  and `Box` places its content under `provide env.mode="box"`
- **THEN** the handler SHALL hold two captured overrides, `mode` `"page"` and then `tone` `"inner"`
- **AND** tapping it SHALL set `last` to `"pageinner"`
