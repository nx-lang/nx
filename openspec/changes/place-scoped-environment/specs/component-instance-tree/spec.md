## ADDED Requirements

### Requirement: A handler made by placed content runs against the instance that built the content
A node's render SHALL place its output as `nx-ir-format` defines, before the tree reads the output's
tokens, so the node's rendered output holds the runs of the content formulas it placed and no
content formula outside an authored descriptor. A handler made while a content formula runs SHALL be
run, when a host dispatches its token through the node named, against the node whose body built the
content: the node named, or the ancestor farthest from it whose rendered output holds that content
formula, which is where content a component passed down was built. A dispatch whose content formula
no such node holds SHALL fail with `nx-ir-handler-token`, as a handler handed down from a replaced
instance does.

#### Scenario: A tap in placed content patches the builder
- **WHEN** `Page` renders `<Box><b>{env.mode}</b><Button onTapped=<State.Update taps={taps + 1} /> /></Box>`,
  `Box` places its content, and the host dispatches the button's token through the `Box` node
- **THEN** the `Page` node's state SHALL hold `taps` equal to `1`
- **AND** the `Box` node's own state SHALL be unchanged

#### Scenario: The rendered output holds the content's run
- **WHEN** a `Box` node places a content formula that `Page` built
- **THEN** the `Box` node's rendered output SHALL hold the elements the run gave, and no `$content`
  record
