## ADDED Requirements

### Requirement: Deferred markup is an `envContent` node behind `environment-v4`
NX IR SHALL encode a deferred markup node or deferred item, as `environment-values` defines them, as
an `envContent` node, kind `33`, `[33, body]`, whose `body` is the `element` or `component` node, or
the item's node, in the place the node would take. Every other node SHALL be encoded as before. A module that holds an
`envContent` node SHALL list the required feature `environment-v4`, and a module that holds none
SHALL NOT, and SHALL be the IR emitted before this change. A runtime SHALL refuse, as malformed, a
module that holds an `envContent` node without listing `environment-v4`, and an `envContent` node
whose body is not an `element` or `component` node unless the `envContent` node is itself a direct
content item or property value of a `component` node. The `explain` text SHALL print the node as
`content { … }`. Adding the node kind and the feature SHALL NOT change the IR schema version.

#### Scenario: Markup in content that reads the environment is wrapped
- **WHEN** a component's body renders `<Box><b>{env.mode}</b><Leaf /></Box>`, where `Box` is an
  authored component
- **THEN** the `component` node of `Box` SHALL NOT be wrapped, since it is in output position
- **AND** its first content item SHALL be an `envContent` node whose body builds the `b`, and its
  second the `Leaf` component node, not wrapped
- **AND** the module SHALL list `environment-v4`

#### Scenario: Markup a function returns is wrapped
- **WHEN** a module declares `let badge() = <b>{env.mode}</b>`
- **THEN** the function's body SHALL be an `envContent` node whose body builds the `b`

#### Scenario: Markup in a component's own output is emitted as before
- **WHEN** a component's body renders `<div class={env.mode}><span>{env.mode}</span></div>`
- **THEN** the module SHALL hold no `envContent` node for it

#### Scenario: A deferred item is wrapped
- **WHEN** a component's body renders `<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>`,
  where `Card` is an authored component
- **THEN** `Card`'s content item SHALL be an `envContent` node whose body is the `if … is` node

#### Scenario: A body that is not markup outside a component's items is refused
- **WHEN** a runtime prepares an image whose function body is an `envContent` node whose body is a
  `record` node
- **THEN** preparing SHALL fail with the malformed-image diagnostic

#### Scenario: A node without its feature is refused
- **WHEN** a runtime prepares an image that holds an `envContent` node and whose module does not
  list `environment-v4`
- **THEN** preparing SHALL fail with the malformed-image diagnostic naming `environment-v4`

### Requirement: A markup formula is captured, stamped and placed
A runtime that evaluates an `envContent` node SHALL NOT evaluate its body. It SHALL capture a formula
(a markup formula when the body is an `element` or `component` node, an item formula otherwise)
holding the module, the declaration, the node, the module's fingerprint, the values of the
locals the node and the nodes beneath it read, found from the image as a handler's slots are, and,
as `around`, the `$env` entries of the `envProvide` nodes being evaluated around it, outermost first.
The `envProvide` walk that adds overrides to component descriptors SHALL also stop at each formula
and add the overrides in front of any it holds. A runtime SHALL place the output of each
component render and the result of each entrypoint call: a walk through sequences, records, and the
fields and content of elements that are not authored component descriptors, which SHALL stop at
each authored component descriptor, and SHALL run each formula it reaches in the environment of the
output's place, replacing the formula with its result (spliced, for an item formula) and placing that
in turn. Every run of a formula, to place it, for an operation or to settle it, SHALL evaluate its
body as an `envProvide` of its stamps would: the stamps SHALL be layers of the run's environment,
the last nearest, and SHALL then be added, in front of any already there, to every authored component
descriptor and formula the result reaches, by the walk an `envProvide` uses. While a formula runs,
the `$env` entries a handler or a nested `envContent` node captures SHALL start from the formula's
`around`, followed by the `envProvide` nodes evaluated inside the run, and SHALL NOT include the
stamps or the place. A markup formula's result SHALL NOT be checked against a type again, since the
formula was checked by the type its node names where it was bound; the values an item formula's run
gives SHALL be checked against the occurrence and item type of the position it was bound to.

#### Scenario: A stamp reaches a markup formula through a plain element
- **WHEN** `Box`'s body evaluates to `<div env.mode="box">{body}</div>`, where `body` holds a markup
  formula
- **THEN** the formula in the result SHALL hold one stamp, of `mode`, with the value `"box"`
- **AND** placing `Box`'s output SHALL run it with `mode` equal to `"box"`

#### Scenario: A formula in a child's props is not placed by the parent
- **WHEN** `Page`'s output holds a `Box` descriptor whose `body` prop holds a markup formula
- **THEN** placing `Page`'s output SHALL NOT run it
- **AND** placing `Box`'s output, which holds it, SHALL run it

#### Scenario: A run stamps the components it builds
- **WHEN** a markup formula `<p class={env.surface}><Icon /></p>` holds the stamp `surface` `dark`
  and is placed
- **THEN** the `Icon` descriptor in the run's result SHALL hold `$env` with the `dark` entry
- **AND** settling the same formula into state SHALL give an `Icon` descriptor with that entry too

#### Scenario: A nested formula built during a run keeps the builder's overrides
- **WHEN** a formula captured inside `provide env.mode="page"` runs at a place inside
  `provide env.mode="box"`, and its run builds a nested markup formula that holds a handler
- **THEN** the nested formula's `around` SHALL hold the `"page"` entry and not the `"box"` one

### Requirement: A markup formula in a descriptor has a host form
A runtime SHALL write a formula that a host value holds inside an authored component descriptor's
props, in the value of an `$env` entry, or in a handler's captured slots or captured overrides, as
`{ "$type": "$content", "module", "declaration", "node", "fingerprint", "locals", "$env"?,
"around"? }`, with `fingerprint` in the lossless form the program fingerprints use, `locals` in
canonical form, handlers among them as tokens, and `$env` and `around` as lists of `$env` entries,
each left out when empty. Entering such a value SHALL check only its shape. A formula whose
module is not in the program, whose fingerprint differs from the module's, or whose node is not an
`envContent` node SHALL be refused with `nx-ir-boundary-type` when it is run. When a formula a host
supplied first runs, the type its node names, or its node's static type for an item formula, SHALL
be checked against the declared type of the prop or position it was entered in, and a mismatch SHALL
be refused with `nx-ir-boundary-type`. A host value SHALL hold a formula nowhere else, since an
output or a result is placed before it is converted and state, actions and effects are settled.

#### Scenario: A bare lifecycle hands markup to the child
- **WHEN** a host initializes `Page`, whose output holds a `Box` descriptor with a markup formula in
  `body`, and initializes `Box` from that descriptor, passing `Page`'s instance
- **THEN** `Page`'s rendered output SHALL hold `body` as a `$content` record
- **AND** `Box`'s rendered output SHALL hold the formula's run, placed under `Box`'s overrides

#### Scenario: A host-supplied formula of the wrong type is refused
- **WHEN** a host enters a `Card` descriptor whose `body` prop, typed `Heading`, holds a `$content`
  record whose node builds a `Logo`
- **THEN** entering SHALL succeed, and placing it SHALL fail with `nx-ir-boundary-type`

#### Scenario: A formula in an override's value is written in host form
- **WHEN** a body declares `let g = <Glyph>{env.size}</Glyph>` and renders
  `provide env.icon={g} { <Box /> }`, and the result is converted for a host
- **THEN** the `Box` descriptor's `$env` entry for `icon` SHALL hold `to` as a `$content` record

#### Scenario: A stale markup formula is refused when it runs
- **WHEN** a host stores a descriptor holding a `$content` record, the module is rebuilt with a new
  fingerprint, and the host initializes the child from the stored descriptor
- **THEN** entering the descriptor SHALL succeed
- **AND** placing the markup in the child's output SHALL fail with `nx-ir-boundary-type`

### Requirement: Deferred markup has a defined cost
The format's documentation SHALL state the cost of deferred markup, and the Rust and TypeScript IR
runtimes SHALL count it alike. Evaluating an `envContent` node SHALL cost one operation, with nothing
for finding its locals or capturing `around`. Adding an `envProvide`'s overrides to one markup
formula SHALL cost one operation, as for one descriptor, and so SHALL adding a run's stamps to one
descriptor or formula its result reaches. The placement walk SHALL cost nothing.
Running a markup formula, to place it, for an operation that reads it, or to settle it, SHALL cost its
body's nodes each time, and a run that fails SHALL be charged up to the node that fails, as any
evaluation is. Comparing two markup formulas by computation SHALL cost one operation for the pair,
then their captured locals in ascending slot index, then their stamps and their `around` as two lists
of values each, stopping at the first difference. Writing a markup formula's host form SHALL cost one
operation and then its locals and entries as values are written. The conformance corpus SHALL hold a
program, `environment-placed-content`, with its results and operation counts, covering: markup in a
component's content placed under the placing component's provide; a component inside themed markup
(`<Card><p class={env.surface}><Icon /></p></Card>`); markup that reads forwarded markup; a choice
written in content and one computed before; a `let`-bound piece, a helper
function's result and an element in a record field, each placed under a provide; a wrapper that maps
its children before handing them on; markup placed twice; markup never placed; a member read of
deferred markup; a formula override on the use read in the markup; a handler made by a run, tapped
twice and placed twice; a value settled into state; data in content computed where written; and a
bare lifecycle that hands a `$content` record to the child.

#### Scenario: A capture costs one operation
- **WHEN** both runtimes evaluate a function that builds `<Box><b>{env.mode}</b></Box>`, where `Box`
  never places its content
- **THEN** both SHALL count one operation for the `envContent` node and none for the `b`

#### Scenario: Markup placed twice is charged twice
- **WHEN** both runtimes render a component that places one markup formula in two places
- **THEN** both SHALL charge the formula's body nodes twice
