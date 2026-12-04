## ADDED Requirements

### Requirement: Deferred markup belongs to the render that places it
Running a formula (markup or item) where it is placed SHALL be part of the placing render: the render whose
output holds the formula when the output is placed. Every read the run makes SHALL be a read of that
render, recorded as its direct inputs as any read of the render's own body is, and the tree's reader
index SHALL point at the placing node for them. A markup formula SHALL NOT be a tracked computation
of its own, and its run's result SHALL NOT be kept within a call or across calls. Building a
formula SHALL count, for the render that builds it, as reading each state field and prop it
captures, except a state field it captures only because an action handler body beneath it reads it,
which SHALL NOT be a read, as a handler's state slots are not. A top-level value, default or
entry-module provide that holds a markup formula SHALL NOT count the reads of the formula's body as
its own. In the instance tree, two markup formulas SHALL compare equal, for a prop comparison and for
the equality cutoff, when they were captured by one node and their captured locals (state fields
captured only for handler bodies left out), stamps and `around` are equal, compared by the cutoff's
rule, without running either.

#### Scenario: A change at the place renders the placing node
- **WHEN** `Page` renders `<Box><b>{env.mode}</b></Box>`, `Box` places its content without an
  override of `mode`, and a host changes the root value of `mode`
- **THEN** the `Box` node SHALL render again and its output SHALL hold the new `mode` in the `b`
- **AND** the `Page` node SHALL NOT render again

#### Scenario: A captured state field renders the builder
- **WHEN** `Page` keeps state `label` and renders `<Box><b class={env.mode}>{label}</b></Box>`, and a
  dispatch patches `label`
- **THEN** the `Page` node SHALL render again, and the `Box` node SHALL render again because its
  `body` prop holds a formula with another captured `label`

#### Scenario: A state field only a handler in the markup reads does not render the builder
- **WHEN** `Page` keeps state `taps` and renders
  `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>`, and a
  dispatch patches only `taps`
- **THEN** the `Page` node SHALL keep its render
