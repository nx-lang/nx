## ADDED Requirements

### Requirement: Placed content belongs to the render that places it
Running a content formula where it is placed SHALL be part of the placing render: the render whose
output holds the formula when the output is placed. Every read the run makes SHALL be a read of that
render, recorded as its direct inputs as any read of the render's own body is, and the tree's reader
index SHALL point at the placing node for them. A content formula SHALL NOT be a tracked computation
of its own, and its run's result SHALL NOT be kept within a call or across calls. Building a content
formula SHALL count, for the render that builds it, as reading each state field and prop it captures,
as a formula override's captures count. A top-level value, default or entry-module provide that holds
a content formula SHALL NOT count the reads of the formula's body as its own. In the instance tree,
two content formulas SHALL compare equal, for a prop comparison and for the equality cutoff, when
they were captured by one node and their captured locals, stamps and `around` are equal, compared
by the cutoff's rule, without running either.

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

#### Scenario: An equal formula keeps the child's render
- **WHEN** `Page` renders again for a reason that leaves the locals its `Box` content captures
  unchanged
- **THEN** the `Box` node SHALL keep its render
