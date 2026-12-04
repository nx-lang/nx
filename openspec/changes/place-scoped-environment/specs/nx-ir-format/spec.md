## ADDED Requirements

### Requirement: Placed content that is a formula is an `envContent` node behind `environment-v4`
NX IR SHALL encode a placed-content item that is a content formula, as `environment-values` defines
both, as an `envContent` node, kind `33`, `[33, body]`, whose `body` is the item's node, in the
position the item takes in the component node's content list or property list. Every other
placed-content item SHALL be encoded as before. A module that holds an `envContent` node SHALL list
the required feature `environment-v4`, and a module that holds none SHALL NOT, and SHALL be the IR
emitted before this change. A runtime SHALL refuse, as malformed, a module that holds an
`envContent` node without listing `environment-v4`, and an `envContent` node outside the content list
or an element-typed property of a `component` node. The `explain` text SHALL print the node as
`content { … }`. Adding the node kind and the feature SHALL NOT change the IR schema version.

#### Scenario: Content that reads the environment is wrapped
- **WHEN** NX source renders `<Box><b>{env.mode}</b><Leaf /></Box>`, where `Box` is an authored
  component
- **THEN** the `component` node's first content item SHALL be an `envContent` node whose body builds
  the `b`
- **AND** its second content item SHALL be the `Leaf` component node, not wrapped
- **AND** the module SHALL list `environment-v4`

#### Scenario: Content that reads no environment is emitted as before
- **WHEN** NX source renders `<Box><Button onTapped=<State.Update last={env.mode} /> /></Box>`
- **THEN** the module SHALL hold no `envContent` node and SHALL NOT list `environment-v4`

#### Scenario: Content of an external component is not wrapped
- **WHEN** NX source renders `<Stack><span mode={env.colorMode} /></Stack>`, where `Stack` is an
  external component
- **THEN** the module SHALL hold no `envContent` node

#### Scenario: A node without its feature is refused
- **WHEN** a runtime prepares an image that holds an `envContent` node and whose module does not
  list `environment-v4`
- **THEN** preparing SHALL fail with the malformed-image diagnostic naming `environment-v4`

### Requirement: A content formula is captured, stamped and placed
A runtime that evaluates an `envContent` node SHALL NOT evaluate its body. It SHALL capture a content
formula holding the module, the declaration, the node, the module's fingerprint, the values of the
locals the node and the nodes beneath it read, found from the image as a handler's slots are, and,
when a node beneath it is an `actionHandler` with the environment flag, the `$env` entries of the
`envProvide` nodes being evaluated around it, outermost first, as `around`. The `envProvide` walk
that adds overrides to component descriptors SHALL also stop at each content formula and add the
overrides in front of any it holds. A runtime SHALL place the output of each component render and
the result of each entrypoint call: a walk through sequences, records, and the fields and content of
elements that are not authored component descriptors, which SHALL stop at each authored component
descriptor, and SHALL run each content formula it reaches, in the environment of the output's place
with the formula's stamps inside it, splicing the result where the formula stood and placing it in
turn. The run's result SHALL be checked against the declared type of the position it was bound to.

#### Scenario: A stamp reaches a content formula through a host element
- **WHEN** `Box`'s body evaluates to `<div env.mode="box">{body}</div>`, where `body` holds a content
  formula
- **THEN** the formula in the result SHALL hold one stamp, of `mode`, with the value `"box"`
- **AND** placing `Box`'s output SHALL run it with `mode` equal to `"box"`

#### Scenario: A formula in a child's props is not placed by the parent
- **WHEN** `Page`'s output holds a `Box` descriptor whose `body` prop holds a content formula
- **THEN** placing `Page`'s output SHALL NOT run it
- **AND** placing `Box`'s output, which holds it, SHALL run it

### Requirement: A content formula in a descriptor has a host form
A content formula that a host value holds inside an authored component descriptor SHALL be written
as `{ "$type": "$content", "module", "declaration", "node", "fingerprint", "locals", "$env"?,
"around"? }`, with `fingerprint` in the lossless form the program fingerprints use, `locals` in
canonical form, handlers among them as tokens, and `$env` and `around` as lists of `$env` entries,
each left out when empty. Entering such a value SHALL check only its shape. A content formula whose
module is not in the program, whose fingerprint differs from the module's, or whose node is not an
`envContent` node SHALL be refused with `nx-ir-boundary-type` when it is run. A host value SHALL
hold a content formula nowhere else, since every other one has been placed.

#### Scenario: A bare lifecycle hands content to the child
- **WHEN** a host initializes `Page`, whose output holds a `Box` descriptor with a content formula in
  `body`, and initializes `Box` from that descriptor, passing `Page`'s instance
- **THEN** `Page`'s rendered output SHALL hold `body` as a `$content` record
- **AND** `Box`'s rendered output SHALL hold the content's run, placed under `Box`'s overrides

#### Scenario: A stale content formula is refused when it runs
- **WHEN** a host stores a descriptor holding a `$content` record, the module is rebuilt with a new
  fingerprint, and the host initializes the child from the stored descriptor
- **THEN** entering the descriptor SHALL succeed
- **AND** placing the content in the child's output SHALL fail with `nx-ir-boundary-type`

### Requirement: Placed content has a defined cost
The format's documentation SHALL state the cost of placed content, and the runtimes SHALL count it
alike. Evaluating an `envContent` node SHALL cost one operation, with nothing for finding its locals
or capturing `around`. Adding an `envProvide`'s overrides to one content formula SHALL cost one
operation, as for one descriptor. Placing a content formula, and running it for an operation that
needs its value, SHALL cost its body's nodes each time, then the type check as normalization charges
it. Comparing two content formulas for the instance tree SHALL cost one operation for the pair, then
their captured locals in ascending slot index, then their stamps and their `around` as two lists of
values each, stopping at the first difference. Writing a content formula's host form SHALL cost one
operation and then its locals and entries as values are written. The conformance corpus SHALL hold
a program, `environment-placed-content`, with its results and operation counts, covering: content
placed under the placing component's provide; an element-typed prop; content placed twice; content
never placed; iteration over content under a provide; a formula override on the use read in the
content; a handler in placed content; a data prop and a function argument computed where written;
and a bare lifecycle that hands a `$content` record to the child.

#### Scenario: A capture costs one operation
- **WHEN** both runtimes evaluate a body that builds `<Box><b>{env.mode}</b></Box>` and never places
  the content
- **THEN** both SHALL count one operation for the `envContent` node and none for the `b`

#### Scenario: Content placed twice is charged twice
- **WHEN** both runtimes render a component that places one content formula in two places
- **THEN** both SHALL charge the formula's body nodes twice
