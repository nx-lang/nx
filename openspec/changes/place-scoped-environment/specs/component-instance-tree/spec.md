## ADDED Requirements

### Requirement: A handler made by deferred markup runs against the instance that built it
A node's render SHALL place its output as `nx-ir-format` defines, before the tree reads the output's
tokens, so the node's rendered output holds the runs of the markup formulas it placed and no markup
formula outside an authored descriptor's props. A handler made while a markup formula runs SHALL be
run, when a host dispatches its token through the node named, against the node whose body built the
formula: the node named, or the ancestor farthest from it whose rendered output holds that formula,
which is where markup a component passed down was built. It SHALL read that node's state live. A
dispatch whose formula no such node holds SHALL fail with `nx-ir-handler-token`, as a handler handed
down from a replaced instance does.

#### Scenario: A tap in deferred markup patches the builder
- **WHEN** `Page` renders `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>`,
  `Box` places its content, and the host dispatches the button's token through the `Box` node twice,
  with a pass between
- **THEN** the `Page` node's state SHALL hold `taps` equal to `2`
- **AND** the `Box` node's own state SHALL be unchanged

#### Scenario: The rendered output holds the run
- **WHEN** a `Box` node places a markup formula that `Page` built
- **THEN** the `Box` node's rendered output SHALL hold the elements the run gave, and no `$content`
  record
