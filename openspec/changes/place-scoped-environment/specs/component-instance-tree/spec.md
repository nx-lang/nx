## ADDED Requirements

### Requirement: A handler made by deferred markup runs against the instance that built it
A node's render SHALL place its output as `nx-ir-format` defines, before the tree reads the output's
tokens, so the node's rendered output holds the runs of the formulas it placed and no formula outside
an authored descriptor's props. A formula SHALL record the node whose render built it. A handler made
while a formula runs SHALL be run, when a host dispatches its token through the node named, against
the node the formula records, which SHALL be the node named or an ancestor of it, in that node's
environment, and SHALL read that node's state live when its node is in that component's body. A formula a host supplied records no node;
such a handler SHALL run against the ancestor farthest from the node named whose rendered output
holds the formula. A dispatch that finds no such node, or a recorded node that a dispatch or a pass
has since replaced, SHALL fail with `nx-ir-handler-token`, as a handler handed down from a replaced
instance does. A handler whose node is in a module-level function or value SHALL run against the
recorded node in the same way, for its environment; it reads no state, and its results SHALL be host
effects, as for such a handler made directly in that node's render today.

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
