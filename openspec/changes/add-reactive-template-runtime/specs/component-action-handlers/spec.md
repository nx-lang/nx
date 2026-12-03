## MODIFIED Requirements

### Requirement: A handler that can read the environment captures the overrides around it
When a runtime makes an action handler whose node carries the environment flag, it SHALL capture
the overrides of the `envProvide` nodes being evaluated around the node, outermost first, in the
form of `$env` entries. Each entry SHALL be one of three kinds. An override evaluated where it was
written is held with its value. A formula is held as its captured data, with the locals it captured.
A bundle applied by a block is held as one entry with its entries. The runtime SHALL capture neither
the overrides of the component's descriptor chain nor the host's root values. In a session of `reactive-runtime`, where a body is not
one evaluation, the overrides around the node SHALL be its position's written overrides, as that
capability defines them: the same overrides, found from the provide scopes and stamps the handler's
owner wrote and from the `envProvide` nodes being evaluated in the handler's own computation. A
handler whose node
does not carry the flag SHALL capture no overrides. The compiler SHALL set the flag exactly when the
handler body's static read set is not empty, by the rule that makes an override a formula. Capturing
SHALL cost nothing beyond evaluating the node. The Rust and TypeScript IR runtimes SHALL capture
alike.

#### Scenario: A handler that reads the environment captures the provide around it
- **WHEN** a body renders `{ provide env.mode="block" { <Button onTapped=<State.Update last={env.mode} /> /> } }`
- **THEN** the handler SHALL hold one captured override, of `mode`, with an empty path and the value
  `"block"`

#### Scenario: A formula is captured as a formula
- **WHEN** a body renders `{ provide env.gap={env.space * 2} { <Button onTapped=<State.Update last={env.gap} /> /> } }`
- **THEN** the handler SHALL hold the `gap` override as a formula, not as a value

#### Scenario: A handler that reads no environment captures nothing
- **WHEN** a body renders `{ provide env.mode="block" { <Button onTapped=<State.Update count={count + 1} /> /> } }`
- **THEN** the handler node SHALL NOT carry the environment flag, and the handler SHALL hold no
  captured overrides

#### Scenario: A read through a function sets the flag
- **WHEN** a module declares `let current() = { env.mode }` and a handler's body is
  `<State.Update last={current()} />`
- **THEN** the handler node SHALL carry the environment flag

#### Scenario: A session captures what the bare lifecycle captures
- **WHEN** a body renders `{ provide env.mode="block" { <Button onTapped=<State.Update last={env.mode} /> /> } }`
  in a session and through the bare lifecycle
- **THEN** both handlers SHALL hold one captured override, of `mode`, with the value `"block"`
