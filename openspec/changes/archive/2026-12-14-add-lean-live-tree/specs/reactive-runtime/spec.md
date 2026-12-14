## ADDED Requirements

### Requirement: A stateless component is expanded where it is placed
Placing a fragment of an authored component that declares no state SHALL be an *expanded placement*,
in both IR runtimes. An expanded placement SHALL be one slot of the live tree, unless it is folded
("A stateless placement is a level on the slot its body makes"), that
holds what a
component instance holds except its state: the fragment's creating scope, its captures as cells, its
stamps and around, the `$env` entries its descriptor carried, its prop and default computations, its
handler computations as its emit table, and its component's identity. It SHALL hold no state cell. Its
body SHALL be a block position, as a component instance's body is, whose content is placed where the
fragment was placed; a body that is one construction SHALL be held directly by the placement, with
no block between them. It
SHALL be the owner of the handlers its body makes, a step of reload paths, and one step of the
component depth.

Each prop SHALL be given in the form the placement's tnode and the compiler's marks allow:

- an *alias*, when the compiler marked the prop hole an alias, the link check of `ir-templates`
  held, and the engine does not evaluate the tnode whole (below): a read of the prop SHALL read the cell the hole's node reads, the prop SHALL be no computation
  and SHALL be normalized nowhere, and a change of that cell SHALL mark what read the prop;
- a *static entry*, read as `ir-templates` says, once;
- a *prop computation*: a tracked computation on the placement that evaluates the hole's node in the
  creating scope, normalizes the value at the prop's declared type and keeps it with the equality
  cutoff of "Every hole is a tracked computation with an equality cutoff", so a new value that is the
  same as the last SHALL mark nothing;
- a *whole evaluation*: when the component's tnode is evaluated whole today (a spread, a conditional
  default, a default that reads a later slot, or a prop with several entries), one computation on the
  placement SHALL evaluate the construction as it does for a component instance and give every prop,
  the emit table and the `$env` entries, charged as it is charged today. An alias mark on such a
  tnode SHALL have no effect.

The content prop SHALL be built from the template's content entries in order, static items,
fragments of the content subtrees and the items of its items holes, as for a component instance; an
items hole on the tnode SHALL be a prop computation that gives its part. A descriptor in data SHALL
give an expanded placement its fields as static entries, normalized once,
and its `$env` entries as stamps. A root entrypoint that is a stateless component SHALL be an expanded
placement under the root whose prop cells hold the host's arguments, normalized when the host gives
them, as today. An expanded placement SHALL be kept, with its computations, as long as its
fragment stays matched at its place, by the rule that keeps a component instance, and SHALL be dropped
with its content otherwise.

The values, batches, diagnostics, handler tokens, effects and their component names, and what each
dispatch does SHALL be what a component instance of the same component would give.

#### Scenario: A stateful component below a stateless one keeps its state
- **WHEN** a stateless `Card` places a `Counter` whose `count` is `4`, and the `Card`'s `title` prop
  changes
- **THEN** the `Counter` SHALL keep `count` equal to `4`

#### Scenario: An emit of a stateless component reaches the handler its placement bound
- **WHEN** a stateless `RowView` binds `onTapped=<RowView.Picked id={row.id} />` on a command, its
  placement binds `onPicked=<State.Update selected={action.id} />`, and the host dispatches the
  command's token
- **THEN** the page's `selected` SHALL be the row's id
- **AND** the metered report SHALL hold one handler run at the `RowView` component site and one at
  the page's

#### Scenario: A stamped stateless component reads the stamp
- **WHEN** an external component's property is `extra={provide env.locale="fr-FR" { <DateLabel /> }}`
  and `DateLabel` declares no state
- **THEN** the `DateLabel` placement SHALL hold the stamp and its body SHALL read `"fr-FR"` for
  `env.locale`

#### Scenario: An expanded placement is dropped with its place
- **WHEN** an expanded `Badge` is placed in `if shown { <Badge label={label} /> }` and `shown` becomes
  `false`
- **THEN** the placement, its computations and its content SHALL be dropped and its handler tokens
  retired

### Requirement: A stateless placement is a level on the slot its body makes
An expanded placement made from a fragment SHALL be *folded* when its component's declaration
*folds*. A declaration SHALL fold when it declares no state and its body's construction does not
lead back to a declaration already met. Whether a declaration folds SHALL be decided from the
linked image alone, with no schema, by following the body's construction from declaration to
declaration while the body is a construction held directly of an authored component that declares
no state, has a body and is not abstract: a declaration whose walk reaches a declaration already
on it SHALL NOT fold, and every other stateless declaration SHALL fold, whatever its body is. A
construction whose target does not resolve, or names an abstract or bodyless component, SHALL end
the walk and SHALL NOT keep the declaration from folding. The decision SHALL never fail and SHALL
be known before any prop of the placement runs. A target that fails SHALL fail where it fails for
a placement slot, when its construction is placed.

A declaration whose walk ends at an own part with `0x80000` computations or more (the first index
of a level's computations), counted from the program by an upper bound both runtimes share (twice
a template-instance end's IR hole count plus one, a stateful component end's tnode IR hole count
plus two, one for a block end or one plus a provide's overrides, and none for an unresolved,
abstract or bodyless target), SHALL NOT fold either; this SHALL be decided with the fold, once per
declaration from the image alone, in every build, and SHALL never fail a program. A slot that holds
no levels SHALL number its own part's computations from 0 with no such bound: there an index of
`0x80000` or more SHALL be its own part's, for every lookup, write, mark and undo of a computation.

An expanded placement SHALL keep its slot only when its declaration does not fold, when it is a
stateless root entrypoint, when it is a descriptor in data, since those two are made from no
fragment, or when it is the outer placement of a chain that would take its slot past a per-slot
bound on the references that name a level: more than `0xFF` levels, `0x10000` level cells or
`0x80000` level computations. Both runtimes SHALL apply the same bounds, decided for the whole
chain before its slot is reserved, from sums each folding declaration keeps for its walk, computed
once with its fold, and the counts of level 0 at the placement, so that the test walks no chain.
The level cells SHALL be counted as level 0's captures and, for every level, the props its
declaration declares, aliases included, an upper bound that decides no alias, so that a
declaration's test does not depend on which of its props a site makes aliases. The level
computations SHALL count, for every level, its construction tnode's IR hole count plus two (a held
record and a fixed group, whether or not the level has them), for level 0 at the placement's tnode
and for every later level at the body node before it: an upper bound that decides no alias, held
position or fixed node, so that a chain of two levels of one hole each, such as `Chained`'s, counts
six.
The test SHALL never be made inside a chain, but for the level cells: a later level whose `Made` is
not the one derived at the body above it keeps its fragment's captures as level cells, which the
count at level 0 does not see, so each later level SHALL be checked again as it is added, with the
level cells the levels before it took, its own captures and the props its declaration and the
declarations after it declare, and a later level that does not fit SHALL end the chain: it SHALL be
placed as the reserved slot's own part, a component instance, in both runtimes alike. The placement that the body of a kept slot makes
(a stateless root's, a descriptor's, or the outer placement's past a bound) SHALL fold or not by
its own declaration and, when its declaration folds, by its own bound test as the outer placement
of its own chain. A component that declares state SHALL never be folded.

A folded placement SHALL be no slot of the live tree. It SHALL be a *level* of the slot that the
body of the innermost placement of its chain makes, its *end slot*, with the levels outermost
first. The end slot's own part SHALL be what that body makes, built as a component's body position
builds it and in the same slot as the levels:

- a template instance, for a construction held directly whose derivation is a stream template: an
  element, an external component, or a record or union case;
- a component instance, for a construction of a component that declares state, with its prop and
  state cells, emit table and body, whose content is a slot of its own below the end slot;
- the next level, for a construction of a stateless component that folds;
- an if block, a for block, a sequence block, a provide scope block or a leaf, for an `if` or
  `ifIs`, a `for` or `forRange`, an `array`, an `envProvide` and any other node, an empty body
  included, as at any block position.

A level SHALL stay with its end slot while the slot stands: a block's rerun that changes its
content (another branch, other rows, other items, new overrides) SHALL keep the block's slot and its
levels, and a held body's rerun SHALL carry the new fragment of the same node to the slot as a held
construction's does.

A level SHALL hold everything "A stateless component is expanded where it is placed" gives an
expanded placement: its component's identity, its fragment's creating scope, captures, stamps and
around, its carried `$env` entries, its props and alias sources, its emit table, and, when its
outer position or the body position above it holds it directly, that held position's watch of the
provide scopes around it. The outermost level SHALL keep its fragment's `Made`. A level's scopes,
cells, computations and environment source SHALL be named by its slot and its index on the slot,
within the width each reference has today, and no reference to a level SHALL name a cell, scope,
computation or source of the slot's own part. Every other level whose fragment was made with no
run, and an own part that is a template instance of an element or external component or a
component instance, SHALL have the creating scope of the level above's body, with no captures, no
stamps and an empty around, as a component's body position gives today, through a `Made` derived
once per declaration and namespace; a level whose fragment a run or a forcing made SHALL keep a
`Made` of its own, as the outermost does, whose captures are level cells of that level. An own part that is a template
instance of a record or union case SHALL keep the environment it was made in, as a data fragment's
instance does. Each prop SHALL be a cell of the level, with its readers, and a prop computation,
a default or an items hole's part a computation of the level, as a placement slot's props and
computations were; an alias SHALL read the cell it aliases and keep an empty placeholder cell,
which takes a level cell number. A prop SHALL keep the equality cutoff, and each run of its
computation SHALL be one hole run at the prop's hole site. When the level's construction has static entries or
inline child constructions, the level SHALL hold one *fixed group* computation, as a placement
slot does: it SHALL evaluate those nodes in the level's fragment scope, the one that reads its
captures, record what it reads, hold
one value per node and be charged no hole run; a prop whose parts include a fixed part SHALL take
those values from it, and when it reruns every such prop SHALL be recombined from its parts and
written to its cell with the equality cutoff, as a placement slot's props were. A whole
evaluation SHALL be charged one hole run for each IR hole of its tnode, as today. Only a level
SHALL have aliases: a component instance end, which declares state, SHALL take none, and a prop of
its construction that reads a level's prop cell SHALL stay a prop computation that writes the
component instance's own prop cell.

Each level SHALL be an environment source of its own, with its own watchers, standing where its
placement slot stood, between the end slot's own part and the slot's parent: a change of a level's
around SHALL mark what a change of that placement slot's around marked (the level's own prop and
handler computations that captured it), and a change of its stamps or carried entries SHALL check
the readers of those entries, as for the slot. A computation of the own part (a template instance's
holes, a component instance's props, a block's own computation and a provide block's overrides)
SHALL have the sources and around it had below the placement slots, with each slot replaced by its
level. A new fragment at the outer position SHALL be carried to the outermost level, and SHALL NOT
be carried to the own part or to the components a template instance's own template uses.

A folded placement SHALL be, as a placement slot is: the owner of the handlers its body makes,
other than those a component instance's own body makes; one `component` event at the point at
which the placement slot's `component` event was charged, after its prop, default and handler hole
runs; one step of identity paths and reload paths, written as the slot's steps were; one step of
the component depth, checked where the slot's was; and the target of the reload seed's lookup. A
reload SHALL match a level as a path step only: a component instance end's state SHALL be its own
part's, kept or reset by the reload rule. Each level, and an own part that is a template instance
or a component instance, SHALL be checked against `maxInstanceDepth` where their fragments were
checked before folded placements, before the resolve of their target, and each such check SHALL
count the instances above the chain's outer position: a slot SHALL count as one instance only when
its own part is a template instance, so a slot that holds levels and no own part yet SHALL count as
none for the checks of its own levels and own part, and a slot SHALL count as its own part for
what is placed under it. Each held position, a level's body position that holds a construction
among them, SHALL count the one live item its leaf held. While a level's body is built, until the
next level is added or the own part is built into the slot, that body SHALL be pending, and a
computation that reads the environment at a pending body SHALL read what it read at a component
whose body was pending. A build that fails between levels SHALL leave a slot with levels and no
own part only for the rest of the failing step: the rollback of the call, or the snapshot that
undoes a caught failure, SHALL remove it, and no drop, census, flush or reload walk SHALL meet
one. Dropping the end slot SHALL drop its levels, in the order in which the placement slots and the
own part's slot were dropped, and SHALL clear the mark of every computation of the slot, its
levels' and its own part's, so that a slot that later takes the same id inherits no mark.

One slot id SHALL answer for each position it fills as the slot that filled that position answered
before folded placements. Asked as the content of its outer position (by its parent block, row,
root or realized item, by a hole's values, or by a realized list), a folded slot SHALL answer as
its outermost level: the `listed` flag of that held position, which SHALL be what normalizing the
held value at the position's field or function result gave (true for a construction normalized to
a sequence of one) and SHALL be kept for the position even where its held record is shared and
empty (or the flag of a placement a leaf placed), the outermost level's fragment as its one value, and a placement. Asked as the content of
a level's body position (a leaf's item composing the outermost level's body, or a held position
composing the next), it SHALL answer as the next level when there is one, and otherwise as the own
part: a template or component instance as a held construction, and a block as the block itself.
No value, `listed` flag, item count or op SHALL differ from the placement slots'.

Every enumeration of component instances by identity path (the states a runtime reports, the
reload states and the rebuild's seed map) SHALL list each level as an entry with no state, at the
place in tree order its placement slot had. Every reader that keys those entries, or the enclosing
component of one, SHALL key them by the slot and the level, so that the levels and the own part of
one slot never share a key.

A run that a runtime defers and charges later in place of a marked run (TypeScript's exact-read
deferral) SHALL be deferred where it was deferred with placement slots and charged at the same
site: whether a reader may be deferred SHALL be decided by the running slot and level, so that a
reader in another level of the running slot stays eligible, and a deferred run of a level's
computation SHALL be charged at the IR hole of that level's construction.

Folding SHALL change no batch, value, diagnostic, handler token, dispatch result, effect, stale
report, live item count, identity path, reload path, reload report, fuel count or meter count,
except where the outcome is decided by native stack exhaustion: the host-defined stack budget
`maxStackBytes` in Rust, and in TypeScript, which ignores `maxStackBytes`, the JavaScript engine's
stack `RangeError` reported as `nx-ir-resource-limit` naming the limit `engine`. No other outcome
of the `engine` limit SHALL be excepted. A runtime's
structure census SHALL count a folded placement as `folded`, and not among its slots or its
`placements`, and SHALL count `held` by held positions.

#### Scenario: A stateless row keeps no instance
- **WHEN** a page renders `for row in rows key row.id { <RowView row={row} selected={row.id == selected} /> }`
  with `component <RowView row:RowData selected:boolean /> = <tr class={if selected { "danger" } else { "" }}>…</tr>`
  and 1,000 rows
- **THEN** the session SHALL hold no component instance and no placement slot for any row. Each
  row SHALL hold its `tr` instance directly, with the `RowView` placement folded into it as its one
  level, `row` an alias of the row's item cell, and `selected` a prop cell with a computation
- **AND** a selection change SHALL charge the 1,000 `selected` prop runs and the `class` value
  entries of the two rows whose `selected` changed, and write two `SET` ops

#### Scenario: A `RowView` row is two slots
- **WHEN** the jfb app with the row written as `RowView`, a stateless component whose body is one
  `tr`, renders 1,000 rows passed to `Main`
- **THEN** the census SHALL be: `root` 1, `components` 1, `placements` 0, `instances` 1,001, `blocks`
  8, `rows` 1,000, `slots` 2,011, `held` 2,001, `folded` 1,000, `valueEntries` 3,000, `propCells`
  1,001 and `aliases` 1,000
- **AND** each row SHALL be two slots, its row and its `tr` instance, as the inline row is
- **AND** one create SHALL charge 1,000 `component` events and the hole runs it charged before
  folding

#### Scenario: A handler in a folded placement runs against its level
- **WHEN** a folded `RowView`'s `tr` holds `<Command onTapped=<RowView.Picked id={row.id} /> />`, the
  page binds `onPicked=<State.Update selected={action.id} />` on the `RowView`, and the host
  dispatches the command's token
- **THEN** the handler SHALL run against the `RowView` level, its `Picked` SHALL reach the handler
  that the level's emit table holds, and the page's `selected` SHALL be the row's id
- **AND** the metered report SHALL hold one handler run at the `RowView` component site and one at
  the page's, as for a placement slot

#### Scenario: A reload keeps the state below a folded placement
- **WHEN** a stateless `Frame` whose body is `<div class={title}><Counter /></div>` is folded into
  its `div` instance, its `Counter` holds `count` equal to `3`, and the program is reloaded with a
  label change
- **THEN** the `Counter` SHALL hold `3`, its reload path SHALL be `Page#0/Frame#0/Counter#0`, and the
  report's lists SHALL be empty
- **AND** the batches, the identity paths and the report SHALL be those the session gave with
  `Frame` as a placement slot

#### Scenario: A chain of stateless components folds into one instance
- **WHEN** `component <Cell text:string /> = <td>{text}</td>` and
  `component <RowCell row:RowData /> = <Cell text={row.label} />` are placed as `<RowCell row={row} />`
- **THEN** one `td` template instance SHALL hold two levels, `RowCell` and then `Cell`, the census
  SHALL count `folded` 2 and `placements` 0 for them, and the build SHALL charge `RowCell`'s hole
  runs, its `component` event, `Cell`'s hole runs and its `component` event, in that order
- **AND** a new `row.label` SHALL run the `text` prop computation and the `td`'s hole, as it did
  with two placement slots

#### Scenario: A placement whose body is an `if` is a level on its if block
- **WHEN** `component <Maybe shown:boolean label:string /> = { if shown { <b>{label}</b> } }` is
  placed with `shown` `true`, and `shown` then becomes `false` and `true` again
- **THEN** the if block of the body SHALL hold the `Maybe` placement as its one level, the census
  SHALL count it in `folded` and not in `placements`, and `slots` SHALL be one fewer than with
  `Maybe` as a placement slot
- **AND** each change of `shown` SHALL drop or build the branch under the same block with the level
  kept, and the batches and counts SHALL be those of the placement slot

#### Scenario: A placement whose body is a `for` is a level on its for block
- **WHEN** `component <Items items:string[] /> = { for item in items { <li>{item}</li> } }` is
  placed and `items` gains, loses and reorders entries
- **THEN** the for block SHALL hold the `Items` placement as its one level, its rows SHALL be
  matched, built and dropped under it with the level kept, and the batches, `iteration` and `key`
  counts SHALL be those of the placement slot

#### Scenario: A body of several roots is a level on its sequence block
- **WHEN** a stateless `Pair` whose body is two roots, `<dt>{a}</dt>` and `<dd>{b}</dd>`, is
  placed in a list, and `b` changes
- **THEN** the sequence block of the body SHALL hold the `Pair` placement as its one level, and the
  `dd`'s hole SHALL run and write the op it wrote with `Pair` as a placement slot

#### Scenario: A body that provides is a level on its provide scope
- **WHEN** `component <Themed mode:string /> = provide env.colorMode={mode} { <Panel /> }` is
  placed, and `mode` changes
- **THEN** the provide scope block SHALL hold the `Themed` placement as its one level, its override
  computation SHALL run and mark the readers of `env.colorMode` below it, and the batch and counts
  SHALL be those of the placement slot

#### Scenario: A placement whose body is an external component is a level on its instance
- **WHEN** a stateless `Card` whose body is `<Panel title={title}>{content}</Panel>`, `Panel` an
  external component, is placed and `title` changes
- **THEN** the `Panel` template instance SHALL hold the `Card` placement as its one level, the
  census SHALL count it in `folded`, and the batch and counts SHALL be those of the placement slot

#### Scenario: A placement whose body is a stateful component is a level on that component's slot
- **WHEN** a stateless `Frame` whose body is `<Counter step={step} />` is placed under `Page`, the
  `Counter` holds `count` equal to `3`, `step` changes, and the program is then reloaded with a
  label change
- **THEN** the `Counter`'s slot SHALL hold the `Frame` placement as its one level, the census SHALL
  count `components` for the `Counter` and `folded` for the `Frame`, and the `step` prop run SHALL
  write the `Counter`'s prop cell as it did below a placement slot
- **AND** `step={step}` SHALL be no alias of the `Counter`, which declares state: each change of
  `step` SHALL run the `Counter`'s `step` prop computation once, charged one hole run, reading the
  `Frame` level's `step` (its cell, or its alias source) and writing the `Counter`'s own prop cell, and the fuel and meter counts
  SHALL be those of the placement slot
- **AND** after the reload the `Counter` SHALL hold `3`, its reload path SHALL be
  `Page#0/Frame#0/Counter#0`, and the report's lists SHALL be empty
- **AND** a handler the `Counter`'s body makes SHALL run against the `Counter`, and one its
  construction's handler property makes SHALL run against the `Frame` level

#### Scenario: A chain that ends at a block
- **WHEN** `component <Outer shown:boolean /> = <Maybe shown={shown} label="x" />` and `Maybe`
  of the scenario above are placed as `<Outer shown={true} />`
- **THEN** the if block of `Maybe`'s body SHALL hold two levels, `Outer` and then `Maybe`, `folded`
  SHALL count 2, and the build SHALL charge `Outer`'s hole runs, its `component` event, `Maybe`'s
  hole runs, its `component` event and the if block's hole run, in that order
- **AND** the identity path of the `b` instance SHALL be the one it was with two placement slots

#### Scenario: An empty body is a level on its empty block
- **WHEN** a stateless `Nothing` whose body makes no item is placed in a list beside a text item
- **THEN** the block of its body SHALL hold the `Nothing` placement as its one level, hold no
  item, count no live item and write nothing, and the batch and counts SHALL be those of the
  placement slot

#### Scenario: A self-construction and a cycle of two keep their slots
- **WHEN** `component <Loop /> = <Loop />` is placed, and in another script `component <A /> = <B />`
  with `component <B /> = <A />` is placed as `<A />`
- **AND** each script runs with `maxStackBytes` raised (128 MiB, as `tree` runs), so that the
  stack budget is not met first
- **THEN** neither declaration SHALL fold, every placement SHALL be a placement slot, and each
  script SHALL fail with `nx-ir-resource-limit` naming `maxComponentDepth` at the event at which it
  failed before folded placements

#### Scenario: A folded chain at the instance depth limit
- **WHEN** a chain of two stateless components that folds into one `td` is placed where the
  instances above its outer position number `maxInstanceDepth`, and in another run where they
  number one less
- **THEN** the first SHALL fail with `nx-ir-resource-limit` naming `maxInstanceDepth` at the outer
  placement's check, before its target is resolved and before any of its prop runs or `component`
  events, as it failed before folded placements
- **AND** the second SHALL build both levels and the `td` instance, the slot that holds them SHALL
  count as no instance for their checks, and a template instance placed in a hole of the `td`
  SHALL fail naming `maxInstanceDepth` as it did before folded placements

#### Scenario: A body that names an abstract component fails where it failed
- **WHEN** a hand-made image, since the compiler refuses to construct an abstract component, holds
  a stateless `Shell` whose body is `<Missing />` with `Missing` abstract, and `Shell` is placed
- **THEN** `Shell` SHALL fold, its prop runs and `component` event SHALL be charged, and the call
  SHALL then fail with `nx-ir-component` at the event at which it failed before folded placements,
  leaving a slot with one level and no own part, which the rollback removes
- **AND** in both runtimes the diagnostic, the events and fuel charged before it, and the tree
  after the rollback SHALL be those recorded from the same image with the unfolded engine

#### Scenario: A stateless root and a descriptor keep their slots
- **WHEN** the root entrypoint is a stateless `Main` whose body is `<main>{title}</main>`, and a
  record field holds a descriptor of a stateless `Tag` whose body is `<span>{label}</span>`
- **THEN** the root's placement and the descriptor's placement SHALL each be a placement slot, the
  census SHALL count them in `placements`, and a new host argument SHALL be written to the root's
  prop cell as before

#### Scenario: A provide's change around a folded placement marks only its own level
- **WHEN** a folded `RowView` is the body of `provide env.colorMode={mode} { … }`, its `tr` makes a
  handler and places a stateless `Tag` from its template, and `mode` changes
- **THEN** the computations marked to run SHALL be those marked with `RowView` as a placement slot:
  `RowView`'s own prop and handler computations that captured the override, and not the holes of
  the `tr` that make a handler or a fragment
- **AND** the `Tag` placed by the `tr`'s template SHALL be carried no new around, and the batch,
  the fuel and the meter counts SHALL be those of the placement slot
- **AND** with a folded `Dark`, whose body is `if env.colorMode == "dark" { <b>x</b> }`, in place
  of `RowView`, the if block's condition SHALL be marked as a reader of the changed `env.colorMode`
  entry, and SHALL NOT be marked to run for having captured the override, since a block's own
  computation has around 0 at its level, as it was below the placement slot

#### Scenario: A held fragment of a folded component placed under another provide
- **WHEN** a fragment of a folded `Pill`, stamped `env.locale="fr-FR"`, is passed as content and
  placed under `provide env.locale="de-DE"` by the component that receives it
- **THEN** the `Pill`'s body SHALL read `"fr-FR"` for `env.locale`, and a handler its body makes
  SHALL capture what it captured with `Pill` as a placement slot

#### Scenario: A folded placement in a realized item and as an item of a realized list
- **WHEN** a folded `RowView` construction is the whole body of a realized item's function, and in
  another script it is the row body of a `for` in a hole that a realized list reads, and in a
  third a folded `Items` whose body is a `for` is that row body
- **THEN** as the body of a realized item, the function's body SHALL be a leaf block, since the
  item's body is built as a block and filled, and the leaf's one item SHALL place the `RowView`
  (its `tr` instance with the level) and keep its fragment as a leaf keeps any fragment it placed,
  with no fragment rebuilt and no held position counted for the outer position in the census; the
  level's body position, the `tr`, SHALL count one in `held`, as it does today under a placement
  that a leaf placed
- **AND** as a row body read by a realized list, the construction SHALL be held directly, the value
  the list reads for each row SHALL be the fragment rebuilt from the outermost level's `Made`, the
  one the placement slot kept, and the census SHALL count that position in `held`
- **AND** in each script the realized items, their values, the batches and the counts SHALL be
  those of the placement slot

#### Scenario: A folded slot answers for the position it fills
- **WHEN** `component <Items items:string[] /> = { for item in items { <li>{item}</li> } }`,
  `component <Outer items:string[] /> = <Items items={items} />`, and a stateless `Frame` whose
  body is a stateful `List` whose body is a `for`, are each placed by a leaf: the fragment reaches
  a hole as a value (a prop `content` of the enclosing component, so the hole is a leaf and no held
  position); the hole is an items hole beside a static sibling, `<div><p>head</p>{content}</div>`,
  so its changes are written as list ops at its offset in the `div`'s children; the leaf first
  holds another item of one node (`<b>none</b>`), and an event then replaces that item with the
  placement, made with one row
- **THEN** for `Outer` and for `Frame` the replacement SHALL write one `LIST_SET` of the `div`'s
  children at offset 1, whose value, the incoming placement's, is its one node and not a list of
  one node, as the placement slots wrote it
- **AND** with `Items` placed alone the same way, the replacement SHALL write one `LIST_SET` of the
  `div`'s children at offset 1 whose value is the row's one node, the one item the placement is in
  the stream, as the unfolded engine writes it once a leaf's `LIST_SET` of a listed body is fixed
- **AND** the same three placements in a value hole whose leaf is the field's only content SHALL
  write one `SET` of the whole field, since a value hole writes list ops only while its length was
  and stays two or more, with the value the placement slots wrote; that case does not show the
  position a leaf's item asks about, and is kept only as a check that nothing moves
- **AND** with a data record placed by a leaf whose field holds `Outer` with one row, the record's
  `CREATE` SHALL hold that field as the one node, as with the placement slot
- **AND** with `if c { <Items items={xs} /> }` in a value hole at a field that is no sequence (an
  element's children), the if block SHALL read its branch's `listed` from the outermost level's
  held position, `listed` false, and the batches with one row and
  with two rows SHALL be those the placement slot wrote
- **AND** with `<Items … />` as the row body of a `for` whose hole a realized list reads, the
  realized list SHALL read one value per row, the `Items` fragment, and its items, keys and count
  SHALL be those it read with `Items` as a placement slot
- **AND** with a folded stateless `Box` held directly at a field typed `object+` (as `Framed` holds
  it at `Panel.children` in `environment-placed-handlers`), on a page of its own like `Framed`
  whose `provide` above the `Box` reads a state cell (`env.surface={saved}`) that an event changes,
  the outer position SHALL answer `listed` true, since its value is normalized to a sequence of
  one, and the level's body position `listed` false, at the build and again after the event, which
  marks the held record through the provide scope around it and runs it again, and the values and
  batches SHALL be those of the placement slot
- **AND** with a root function whose result type is a sequence and whose body is one folded
  construction, the outer position SHALL answer `listed` true and the level's body position
  `listed` false at the build, with the values and batches of the placement slot; no rerun is
  required there, since with no provide around it the held record watches no scope and nothing
  marks it

#### Scenario: A freed slot leaves no level mark behind
- **WHEN** in one call a handler writes a cell that a prop computation of a folded `Badge` reads
  (`label={"#" + name}`, no alias) and the condition of the `if` that holds it, so that the slot
  is dropped with that computation marked, and a folded `Badge` placed later in the same flush
  takes the freed slot id (both runtimes reuse a freed id last in, first out)
- **THEN** no computation of the new slot's levels SHALL run but its build, and the batch and every
  count SHALL be those the placement slots wrote

#### Scenario: A level past a per-slot bound keeps its slot
- **WHEN** a script lowers the bound on levels per slot to one through its test-only `foldBounds`
  option, which both runners pass to a test-only switch of their runtime, and a chain of two
  stateless components that folds into one `td` is placed
- **THEN** in both runtimes the outer placement SHALL keep its slot and the inner SHALL be the one
  level on the `td` instance, the census SHALL count one in `placements` and one in `folded`, and
  the batch, the identity path of the `td` and every count SHALL be those of the unbounded build
- **AND** with the level-cell bound lowered instead, and in another run the level-computation
  bound, each just below what the chain counts (two level cells and six level computations), the
  outer placement SHALL keep its slot in the same way, and each just at what it counts, the chain
  SHALL fold whole
- **AND** under lowered bounds a kept outer slot over a folded chain SHALL give the batches and
  counts of the unbounded build through prop writes, row moves, branch switches, drops and a
  reload that splits a chain
- **AND** a declaration placed at two sites that make different props aliases (`Badge` in `Shown`,
  with one alias, and in `Spread`, evaluated whole, with none) SHALL be counted the same at both
  sites, by its declared props, and so fold or keep its slot alike under the same lowered
  level-cell bound; the level-computation bound counts each site's construction tnode's IR holes,
  which a site's props decide, so it is not tested across them

#### Scenario: Enumerations by path list every level
- **WHEN** a page places a folded `Cards` whose body places a folded `Card` over an external
  `Panel`, and the session's states are read and the program reloaded
- **THEN** the states SHALL hold `"Cards#0/Card#0"` with no state, under the same key as with
  `Card` as a placement slot, and the reload states and the rebuild's seed map SHALL hold an entry
  for each level at the place in tree order its placement slot had
- **AND** with a folded `Frame` over a stateful `Counter`, the TypeScript identity report SHALL
  write `Page#0/Frame#0` for the `Frame` level and `Page#0/Frame#0/Counter#0` for the `Counter` in
  `instances`, and the `Frame` level as the `Counter`'s enclosing component in `enclosing`, as
  with `Frame` as a placement slot, though the two share one slot id

#### Scenario: A folded placement's fixed group tracks what it reads
- **WHEN** `Forwarded` places a folded `Wrap` with `row=<RowData id={n} label={"row " + n} />`, an
  inline construction of the `Wrap` construction's fixed group that reads `n`, the host dispatches
  `Next` and then the `Wrap` row's `Picked`
- **THEN** the `Wrap` level's fixed group SHALL record its read of `n` and run again on `Next`,
  charged no hole run, and `Wrap`'s `row` prop SHALL be recombined from it and written with the
  equality cutoff
- **AND** the displayed row, the `Picked` payload the page's handler receives, and the fuel and
  meter counts SHALL be those of the placement slot

#### Scenario: A deferred exact read of a level
- **WHEN** an outer level's prop write changes a cell that an exact read in an inner level of the
  same slot reads (a prop computation `selected={id == chosen}` of the inner level over the outer's
  `chosen` prop) and the read gives the value it holds, with TypeScript's deferral on and, in
  another run, off
- **THEN** with deferral on the inner read SHALL be deferred, though its slot is the one running,
  and its owed run SHALL be charged at the inner level's prop hole site
- **AND** an exact read of the end slot's own part over a level's prop computation (a row's `tr`
  class over its level's `sel={sel + 0}`) SHALL be deferred alike while the level runs
- **AND** the batch, the fuel and the meter counts SHALL be the same with deferral on and off, and
  those of the placement slots

#### Scenario: A folded placement evaluated whole
- **WHEN** a folded `Label` is placed with a construction whose tnode is evaluated whole (a
  spread, or a default that reads a later prop), and one prop's input changes
- **THEN** the level's one whole computation SHALL run once, and the batch and counts SHALL be those
  of the placement slot

#### Scenario: A default that reads an earlier prop
- **WHEN** a folded `Chip` declares `label:string` and a `title:string` whose default reads
  `label`, and is placed with `label` only, which then changes
- **THEN** `title`'s default SHALL run after `label`'s cell is written and read the new `label`,
  as it did with `Chip` as a placement slot

#### Scenario: A body that changes from an element to an `if` across a reload, and back
- **WHEN** a stateless `Frame` whose body is one `div` holding a `Counter` with `count` `2` is
  reloaded with the body `if shown { <div><Counter /></div> }`, and reloaded again with the first
  body
- **THEN** the `Frame` level SHALL stand on the `div` instance, then on the if block, then on a
  `div` instance again
- **AND** after each reload the `Counter` SHALL hold `2`, its reload path SHALL be the same, and
  the report's lists SHALL be empty

#### Scenario: A component that gains state across a reload leaves its level
- **WHEN** a stateless `Panel` whose body is `<div><Counter /></div>`, with the `Counter` at `3`, is
  reloaded with a `Panel` that declares a state field, and then with the stateless `Panel` again
- **THEN** after the first reload the `Panel` SHALL be a component instance of its own, the report
  SHALL name it in `changed` and the `Counter` in `below`, as with `Panel` as a placement slot
- **AND** after the second reload the `Panel` SHALL be a level on its `div` instance again, with
  the same reload path

#### Scenario: A folded placement is dropped with its row
- **WHEN** a row of the `RowView` page is removed
- **THEN** its `tr` instance SHALL be dropped with its level, prop cells and computations, its
  handler tokens SHALL be retired, and `folded` and `instances` SHALL each fall by one
- **AND** the batch SHALL be the one the session wrote with `RowView` as a placement slot
- **AND** a row whose body is a folded `Frame` over a `Counter` SHALL drop the `Counter`'s state,
  computations and tokens with the level, in the order the placement slot and the `Counter` were
  dropped

### Requirement: A leaf's list op holds the items of the stream its new item is
When a leaf in a list sink replaces one of its items, the op it writes SHALL hold the items of the
stream the incoming item is, flattened: a `LIST_SET` only when the replaced item was one item of
the stream and the incoming item is exactly one, with that item as its value, and a `LIST_SPLICE`
of the incoming items otherwise. A placement whose body is a listed block of one item is that one
item, never a list of one item, so that every batch the leaf writes is one that `decodeBatch`,
`HostMirror.apply` and `wire.rs` accept.

#### Scenario: A placement whose body is a `for` of one row replaces a leaf's item
- **WHEN** `component <Items items?:RowData+ /> = { for row in items { <p>{row.label}</p> } }` is
  placed by the leaf of `<div><p>head</p>{content}</div>`, where `content` is a prop, in place of
  `<b>none</b>`, with one row (`leaf-listed-body`, `Picked`)
- **THEN** the flush SHALL write one `LIST_SET` of the `div`'s children at position 1 whose value
  is the row's node
- **AND** both runners SHALL apply the batch to the host mirror

#### Scenario: The same placement with two rows, and back
- **WHEN** the same leaf replaces `<b>none</b>` with `Items` of two rows, and then replaces it again
  with `<b>none</b>`
- **THEN** each flush SHALL write one `LIST_SPLICE` at position 1, removing one item and inserting
  the two rows' nodes, then removing two and inserting the `b`'s node, as before this fix
- **AND** where the leaf is an element's only child the ops SHALL be the same at position 0
  (`leaf-listed-body`, `Shapes`)

### Requirement: A scalar hole is a value entry of its instance
A value or items hole on a stream tnode that the compiler marked scalar (`ir-templates`) SHALL be a
*value entry* of its template instance: a tracked computation held in the instance, in the order of
the template's hole list, that is no slot of the live tree and has no block or leaf below it. It SHALL
evaluate the hole's node as ordinary evaluation evaluates it, an `if` or `ifIs` inside it included,
normalize the value at the field's declared type as a hole's value is, keep it with the equality
cutoff, and write on a change the op that the block or leaf it stands for would have written: one
`SET` of the field for a value hole, and one `LIST_SET` at its position for an items hole. A value
entry whose value is not one scalar of the kind its mark allows SHALL fail the call with
`nx-ir-templates-scalar`, charged after its hole run.

#### Scenario: A row's holes are value entries
- **WHEN** the jfb rows app builds 1,000 rows of `<tr class={…}>…{row.id}…{row.label}…</tr>`
- **THEN** each `tr` instance SHALL hold three value entries, and the live tree SHALL hold no block
  slot for the `class`, the id or the label

#### Scenario: A content `if` with elements stays a block
- **WHEN** a hole's node is `if open { <Panel /> } else { <Empty /> }`
- **THEN** the compiler SHALL NOT mark it scalar, and it SHALL be an if block whose kept branch keeps
  its `Panel` instance

#### Scenario: A false scalar mark fails the call
- **WHEN** a hand-made image marks scalar a value hole whose node gives an element
- **THEN** the build SHALL fail with `nx-ir-templates-scalar` in both runtimes, at the same event, and
  change nothing

### Requirement: Expanded placements and value entries change no batch and are charged by one rule
Expanded placements, folded placements, value entries and slots held directly SHALL NOT change,
for a well-formed image, any batch a session or `render_once` writes, its values, its diagnostics,
its handler tokens, its effects, its stale reports or its live item counts, against the session in
which every authored component is an instance, every hole a block and every construction in a leaf.
They SHALL change only fuel and meter counts, and only as "The engine is specialized at build time
over one Meter" states. Folding a placement SHALL change no fuel or meter count either, against the
same session with that placement as a slot.
The session corpus goldens and the render-once records SHALL be written again from the Rust runtime
in the change that brings this, and the TypeScript runtime SHALL match them. An image whose holes
carry no mark SHALL run with blocks, prop computations and leaves of non-held positions as it would
with marks absent, and SHALL give the same batches.

#### Scenario: The corpus writes the same batches
- **WHEN** every session script of the corpus is run before and after this change
- **THEN** every batch and every live item count SHALL be the same, and the scripts whose fuel or
  meter counts changed SHALL be those whose programs hold a stateless component, a scalar mark or a
  construction held directly

#### Scenario: Folding writes no golden again
- **WHEN** every session script, render-once record, identity golden and stress replay is run
  before and after folded placements
- **THEN** every batch, value, diagnostic, handler token, dispatch result, live item count,
  identity path, reload report, fuel count and meter count SHALL be the same, except outcomes
  decided by native stack exhaustion (`maxStackBytes` in Rust, the stack `RangeError`'s `engine`
  limit in TypeScript), and no batch, count, identity or render-once golden SHALL be written
  again
- **AND** only a census's `slots`, `placements` and `folded` SHALL differ, and the `census` keys of
  the scripts that count them SHALL be edited by hand, with nothing written from a runtime

#### Scenario: A fuel limit still stops both runtimes at one event
- **WHEN** a corpus script that fails under `maxFuel` is run in both runtimes after the goldens are
  written again
- **THEN** both SHALL fail at the same event with the same diagnostic

## MODIFIED Requirements

### Requirement: The live tree is an arena of template instances, scopes and cells
A session SHALL hold its output as a live tree in an arena, addressed by index and never by pointer.
The tree SHALL be made of:

- *template instances*: one instantiation of an IR template (`ir-templates`), with a scope, an
  environment and one computation per hole. A hole the compiler marked scalar SHALL be a *value
  entry* of the instance, as "A scalar hole is a value entry of its instance" defines, and no slot;
- *expanded placements*: one placement of a stateless component, as "A stateless component is
  expanded where it is placed" defines: a slot with what its fragment carries and its prop and
  handler computations, and no state cells. A *folded* placement SHALL be no slot. It is a level of
  the slot its body makes (a template instance, a block or a component instance), holding the same
  parts;
- *scopes*: the slots a template's nodes read, each slot a *cell*. A component instance's scope SHALL
  hold its props and state fields. An expanded placement's scope SHALL hold the cells its fragment
  carries and the values of its prop computations. A row of a `for` block SHALL hold the item and the index. A
  fragment's scope SHALL hold the slots it captured. A slot a scope does not bind SHALL be read from
  the scope it was created in;
- *cells*: a value with the revision at which it last changed. A write of a value that is the same as
  the one held, as a host would see it written (the equality cutoff of `reactivity`), SHALL NOT change
  the cell;
- *blocks*, *component instances* and *provide scopes*, as the requirements below define.

Each scope SHALL have an *owner*: the component instance or expanded placement whose body, or a
function it called, created it, or the root. A folded placement is the owner of what its body
creates, named by its slot and its level, except what the own body of a component instance it
stands on creates, which that component instance owns. A fragment SHALL never outlive the scope it was made in: a fragment reaches
only content below its maker, since every value that leaves through a state patch, an emitted action
or a host effect is forced first.

#### Scenario: A slot is read through the creating scope
- **WHEN** `Page` has a prop `title` and renders `for row in rows { <li>{row.name}: {title}</li> }`
- **THEN** each row's `li` instance SHALL read `row` from the row's scope and `title` from `Page`'s
- **AND** a new `title` SHALL run only the holes that read `title`

#### Scenario: A keyed row is two slots
- **WHEN** the jfb rows app renders `for row in table.rows key row.id { <tr class={…}>…{row.id}…{row.label}…</tr> }`
  with 1,000 rows
- **THEN** each row SHALL be held as its row and one `tr` template instance with three value
  entries, and no block slot
- **AND** the same app with the row written as `<RowView row={row} selected={row.id == selected} />`,
  where `RowView` declares no state, SHALL also hold two slots per row: the row and the `tr`
  instance, with the `RowView` placement folded into the `tr` instance as its one level

### Requirement: A construction that yields a node is a fragment until it is placed
In the engine, a construction node SHALL yield a *fragment*, and SHALL NOT evaluate any hole, when it is
the root of an IR template whose derivation (`value-stream`) is a stream template or an authored
component. A fragment SHALL hold the template, the scope it was made in,
the values of the slots the template's nodes read that a function call or a loop outside a block
position bound (its *captures*, in ascending slot index), the overrides written around it where it
was made (its *around*: the `$env` entries of the provides being evaluated around its node, which
the handlers its holes make capture), and the overrides stamped on it. A fragment
SHALL be *placed* when it reaches the result of a computation at a block position, a field of a node
the session creates, or the root. Placing it SHALL instantiate its template there, in the environment
of that position, whichever scope made the fragment. A construction
whose derivation is inline SHALL be evaluated as ordinary evaluation evaluates it, and its value is
*data*.

An `envContent` node (`nx-ir-format`, "Deferred markup is an `envContent` node behind
`environment-v4`") SHALL yield the fragment of its body, which is the root of a template of its own
(`ir-templates`, "An `envContent` node is a hole"). It SHALL NOT be a computation: it is evaluated
inside the computation that reaches it. Where it is a branch, a loop body, a sequence element or a
provide body at a block position it SHALL NOT be a block either, as the construction it wraps is
not. The engine therefore defers every construction that roots a
template, whether or not the compiler wrapped it, where ordinary evaluation defers only the wrapped
ones. The two SHALL give the same values, because markup the compiler does not wrap reads no
environment or is placed where it is written (`environment-values`, "Markup is computed where it is
placed"). Inside a forced fragment an `envContent` node SHALL capture a markup formula, as ordinary
evaluation does. A markup formula that data holds, as a host's root argument or forced data can,
SHALL be placed as the fragment of its markup: its captured locals are the captures, its `$env`
entries the stamps and its `around` the around.

Any operation that needs what a fragment holds SHALL *force* it first: a member read, a pattern that
tests fields, a comparison by `==` or `!=`, text conversion and passing it to an external function.
These are the operations that run a markup formula (`environment-values`, "An operation that reads
deferred markup computes it where the operation runs"), and the two lists SHALL stay the same. A
fragment is one item of the type its root constructs, so iteration over a list that holds it,
counting, indexing, splicing, the presence operators and a pattern that tests no fields SHALL NOT
force it. A record intrinsic (`apply`, `merge`, `diff`, `changed`) and a pattern compared by
equality read whole values and run no markup formula. They SHALL force, at every depth, the
fragments of constructions the compiler did not wrap, which ordinary evaluation evaluates where they
are written, and SHALL leave the fragment an `envContent` node yielded as it is: `apply` and `merge`
copy it, and `diff` and such a pattern compare it as markup formulas compare (`value-equality`), by
computation. Such a fragment SHALL compare as the markup formula ordinary evaluation captures at
its node, with another such fragment and with a markup formula that forcing captured or a host
supplied alike, and nothing of either SHALL run. What such a fragment captured SHALL be compared as
ordinary evaluation holds it: a captured construction the compiler did not wrap is forced first.
Every value a
handler returns SHALL be forced at every depth before it is used: a state patch before it is written
to a state cell, an emitted action before the parent's handler runs, and a host effect before it is
returned. A state default SHALL be forced the same way when its component instance is created. This
is the settling `environment-values` requires ("Values written to state, actions and effects are
settled"), so state, actions and effects hold no fragment and no markup formula. Forcing SHALL
evaluate the construction as ordinary evaluation does, in the forcing
computation or handler run, and a computation's record SHALL take its reads. Markup SHALL be forced
in the environment of the forcing computation, with the fragment's stamps nearer, and the stamps
SHALL then be put on every fragment and descriptor the result holds, as a run of a markup formula
applies its stamps. A fragment whose root is a record or a union case SHALL be forced in the
environment it was made in. A handler made while a fragment is forced SHALL capture the fragment's
around, as one made by its placed instance does. A forced value is data,
and a snapshot: it SHALL NOT change when a cell its construction read changes later. Data that holds
an authored component's descriptor, when it is placed, SHALL place a component instance there, or an
expanded placement when the component declares no state, with the descriptor's fields as props
that never change and its `$env` entries as stamps. A check of a fragment against a
declared type SHALL use the type its root constructs and SHALL NOT force it. A fragment SHALL count
as one item, SHALL never be empty and SHALL never take a prop's default, which is what
`environment-values` says of a markup formula ("Markup is computed where it is placed"). Two
fragments SHALL be
*the same fragment* when they were made by the same construction (the same declaration of the same
module, the same construction node, the same template and template node, the same namespace, the
same deferred formula and the same `through`) in the same creating scope, with equal captures
compared in ascending slot index, equal stamped overrides and equal around, each compared as two
sequences, and an equal data environment (the environment a fragment whose root is a record or a
union case is forced in); the engine SHALL use that test, and never forcing, wherever it compares
cells. The call depth a fragment was made at SHALL NOT be compared: it is no part of the fragment's
value, and it is read only when the fragment is forced (a member read, a pattern or a key), where it
is the depth the calls of its holes start counting from; a placed fragment's holes count from 0, and
a held fragment the engine makes again from its construction has depth 0. A fragment kept for a same
one SHALL keep its own depth, so the two can differ only where `maxCallDepth` is met when the kept
fragment is forced, for any construction made at two call depths in one scope (a recursive function
or a plain wrapper); no value they give differs, and inside a realized item such a limit failure is
that item's failure. A fragment
that is never placed or forced SHALL never be evaluated, so a failure only its holes would raise is
not raised.

#### Scenario: Building a fragment reads nothing its holes read
- **WHEN** a component's items hole is `if open { <Panel text={label} /> }`, and `label` changes while
  `open` stays `true`
- **THEN** the `if`'s computation SHALL NOT run again
- **AND** only the hole that reads `label` SHALL run

#### Scenario: A member read forces a fragment
- **WHEN** a hole evaluates `pick(<Item label={name} />).label`, where `pick` returns its argument
- **THEN** the fragment SHALL be forced, the hole's value SHALL be `name`'s value, and the hole's
  record SHALL hold the read of `name`

#### Scenario: An element carried in an action is a snapshot
- **WHEN** a row's handler returns `<List.Picked view=<b>{row.name}</b> />`, the parent stores
  `action.view` in state and places it above the list, and the row's item then gets another `name`
- **THEN** the stored element SHALL keep the name it had when the handler ran
- **AND** the flush that follows the item's change SHALL write no op for the stored element

#### Scenario: A fragment that is dropped is not evaluated
- **WHEN** a hole evaluates `if false { <Item size={1 / zero} /> }`, or builds an `Item` whose `size`
  hole would fail and returns another value
- **THEN** the hole SHALL succeed

#### Scenario: A pattern that tests no fields does not force
- **WHEN** a hole evaluates `present(failing(0))`, where `failing(n)` is
  `<b tone={env.surface} size={10 / n} />` and `present(piece?: object)` is
  `if piece is { {} => "none" else => "some" }`
- **THEN** the hole's value SHALL be `"some"` and the division SHALL NOT run

#### Scenario: A record intrinsic copies deferred markup without running it
- **WHEN** `tab()` is `<Tab title="t" body={<b>{env.mode}</b>} />`, and a body places
  `apply(tab(), <Tab.Update title="u" />).body` under `provide env.mode="inner"` from inside
  `provide env.mode="outer"`
- **THEN** the `b` SHALL hold `"inner"`, as it does when `tab().body` is placed there
- **AND** `diff` of two records whose `body` is the same deferred construction with equal captures
  SHALL report no change, and a hole of that construction that would fail SHALL NOT run

#### Scenario: Deferred markup compares alike in either form
- **WHEN** `piece()` is `<b>{env.mode}</b>`, `tab()` is a record whose `body` is `piece()`, and
  `diff` compares a record holding `tab().body`, which forcing `tab()` captured as a markup formula,
  with one holding `piece()`
- **THEN** `diff` SHALL report no change, as ordinary evaluation does

#### Scenario: Deferred markup that captured markup written in place compares by what it captured
- **WHEN** `piece(x)` is `<b class={env.mode}>{x}</b>` and `diff` compares two records that each
  hold `piece(<i />)`
- **THEN** `diff` SHALL report no change, as ordinary evaluation does

#### Scenario: A literal pattern runs no deferred markup
- **WHEN** a list holds `<b tone={env.mode} size={10 / 0} />` and is the scrutinee of
  `if items is { "a" => "a" else => "other" }`
- **THEN** the result SHALL be `"other"` and the build SHALL NOT fail

#### Scenario: Equality forces markup where the comparison is
- **WHEN** `same(piece: Label)` is `provide env.mode="dark" { piece == <Label text="dark" /> }` and a
  hole evaluates `same(<Label text={env.mode} />)` where `env.mode` is `"light"`
- **THEN** the hole's value SHALL be `true`

#### Scenario: A state default that holds markup is forced where the component starts
- **WHEN** a component declares `state { kept:object = <b>{env.mode}</b> }`, is created where
  `env.mode` is `"light"`, and its body places `kept` inside `provide env.mode="later"`
- **THEN** the `b` SHALL hold `"light"`

### Requirement: Every hole is a tracked computation with an equality cutoff
Each hole of a template instance SHALL be a tracked computation (`reactivity`) that evaluates the
hole's node in the instance's scope and environment with the existing evaluator. It SHALL record the
cells, environment values and kept derived results it read, at run time, and SHALL run again only when
one of them changed. A hole's value SHALL be normalized at its field's declared type as the
construction's normalization would, before it is compared or sent. A hole whose new value is the same
as its last, as a host would see it written, with fragments compared as the same fragment, SHALL
write no op and SHALL notify nothing. A hole whose run read no source SHALL never run again.

The IR holes of one instance SHALL map to computations as follows:

- on a stream tnode, a value hole or an items hole SHALL be one computation: a value entry when the
  compiler marked it scalar, and at a block position otherwise;
- on an authored component's tnode, a value hole or an items hole SHALL be a plain computation that
  writes a prop cell of the component instance (an items hole giving its part of the content prop),
  or a prop of the expanded placement as "A stateless component is expanded where it is placed"
  defines;
- a spread hole SHALL be one computation that evaluates its bags and gives each field in its field
  list a value or `absent`;
- a default hole SHALL be one computation in the declaration's frame, after the fields before it. A
  conditional default SHALL run only while no spread sets its field;
- the IR holes of an inline-record tnode inside a stream template, and of a record or union case the
  schema does not hold, SHALL NOT be computations of their own: one computation SHALL evaluate the
  record's construction node as ordinary evaluation does and give the stream hole the whole record;
- a field with several sources SHALL keep one computation for each IR hole, and the stream hole's
  value SHALL be the spread's when a bag set the field, and otherwise the conditional default's or
  the static entry;
- a static entry SHALL be no computation. A static entry of an authored component's prop SHALL be read
  as `ir-templates` says and written to the prop cell once;
- a handler property hole SHALL be a computation that makes a handler, as the requirement on handlers
  defines.

#### Scenario: Selecting a row runs the holes that read the selection
- **WHEN** the `rows` corpus program, whose page renders
  `for row in rows { <RowView row={row} selected={row.id == selected} /> }` with `RowView` an authored
  component, holds 1,000 rows, and a dispatch changes `selected` from row `m`'s id to row `n`'s
- **THEN** the flush SHALL run the 1,000 `selected` prop holes and the `class` hole of rows `m` and
  `n`, and no other computation
- **AND** the batch SHALL hold exactly two `SET` ops

#### Scenario: An equal value stops the change
- **WHEN** a hole `class={if count > 0 { "on" } else { "off" }}` runs again because `count` went from
  `1` to `5`
- **THEN** it SHALL write no op and SHALL NOT mark anything that read its value
- **AND** with the scalar mark it SHALL be one value entry, with no if block below it

#### Scenario: An inline record with two holes is one computation
- **WHEN** an external component is written `<Chart range=<Range start={lo} end={hi} /> />`, and
  `lo` changes
- **THEN** one computation SHALL run, evaluate the whole `Range` and write one `SET` of `range`

#### Scenario: A constant hole runs once
- **WHEN** a template holds the hole `width={2 * 8}`
- **THEN** the hole SHALL run when the instance is built and at no later flush

### Requirement: `if`, `for`, `provide` and sequences at a block position are blocks
A *block position* SHALL be: the node of a value or items hole on a stream tnode that the compiler
did not mark scalar; the body of an authored component, of an expanded placement or of the root
entrypoint; a branch of an `if` or `ifIs` at a block position; the
body of a `for` or `forRange` at a block position; the body of an `envProvide` at a block position;
and each element of an `array` node at a block position. At a block position:

- an `if` or `ifIs` node SHALL be an *if block*: its condition or scrutinee is one computation, and
  the branch it selects is a block position. When the computation runs again and selects the same
  branch (the same truth value, or the same arm), the branch's content SHALL be kept untouched. When
  it selects another, the old branch's content SHALL be dropped and the new branch built, and in a
  list the change SHALL be one `LIST_SPLICE` at the block's first position that removes every old
  item and inserts every new one, or no op when both are none;
- a `for` or `forRange` node SHALL be a *for block*, as the next requirement defines;
- an `envProvide` node SHALL be a *provide scope*, as the requirement on environments defines;
- an `array` node SHALL be a sequence whose elements' contents follow one another in order;
- a construction node whose derivation is a stream template or an authored component, alone at the
  position (the position is a row body, a component's, expanded placement's or root's body, a
  branch's body or a provide scope's body, and the node is not an element of an `array`), SHALL be
  *held directly*: its template instance, component instance or expanded placement SHALL be the
  position's content, with no leaf, built when the position is built and dropped when it is
  dropped. When the expanded placement is folded, the slot its body makes is the content (a
  template instance, a component instance or a block), with the placement as its level, and the
  placement's body position is inside that slot: a held position when the body is a construction,
  and the block itself otherwise. The held slot SHALL do what the leaf around it did: when its construction can make
  a handler or a formula, it SHALL watch the provide scopes around the position and, when one of
  them changes, write the new around and stamps and mark what captured them, as the leaf's run would
  have; it SHALL count as the one live item the leaf held. A construction whose derivation is inline
  (a record or union case built whole) SHALL stay a leaf;
- any other node SHALL be a *leaf*: one computation whose value is a sequence of items, each a
  fragment or data.

When a leaf runs again, its new items SHALL be matched with its old ones by position. An old and a new
item at one position that are fragments of the same template of the same module in the same creating
scope SHALL keep the instance: each capture and each stamped override that differs SHALL be written to
its cell, and nothing else SHALL happen. Two data items that are *equal as data* SHALL be kept with
no op, together with every instance placed inside them. Any other pair SHALL drop the old item's
content and build the new one whole. A `for`, `if` or `provide` that is not at a block position SHALL
be evaluated inside its leaf as ordinary evaluation evaluates it, with its fragments matched by
position.

Two data values SHALL be equal as data when they are the same as a host would see them written, where
a fragment inside one is compared with what the other holds at the same place as *the same fragment*,
a fragment is never equal to data, and an authored component's descriptor is compared by value like
any other data. Data is replaced, never changed field by field, and what is placed inside it goes
with it: replacing a data item SHALL drop every instance and component instance placed inside it,
with their state and handler tokens, and SHALL build the ones the new item holds from their initial
state. So a component inside a record keeps its state only while the whole record stays equal as
data.

Dropping content SHALL drop its instances, component instances and their state, computations and
records, SHALL retire the tokens of its handlers, and SHALL free its nodes. A block that is the body
of a folded placement SHALL hold that placement as a level of its slot, SHALL keep it across every
rerun that changes the block's content (another branch, other rows, other items, new overrides),
and SHALL drop it only with the block.

#### Scenario: A held construction follows the provide scope around it
- **WHEN** a body is `provide env.mode={label} { <Button onTapped=<State.Update seen={env.mode} /> /> }`,
  so the `Button` construction is held directly, and `label` changes
- **THEN** the handler SHALL be made again with the new override captured, as it is when a leaf holds
  the `Button`'s fragment
- **AND** the batch SHALL be the one a leaf would have written

#### Scenario: A branch that stays selected is kept
- **WHEN** an items hole is `if items? { <List items={items} /> } else { <Empty /> }`, and `items`
  goes from two items to three
- **THEN** the if block's computation SHALL run and select the same branch
- **AND** the `List` instance SHALL be kept, with its state, and only the holes that read `items`
  SHALL run

#### Scenario: A branch that changes drops its state
- **WHEN** a `Page` renders `if shown { <Counter /> }`, the counter's `count` is `5`, `shown` becomes
  `false` and is flushed, and then becomes `true` and is flushed
- **THEN** the first flush SHALL splice the counter's output out and free its nodes
- **AND** the second SHALL build a `Counter` whose `count` is its initial value

#### Scenario: A record that changes drops the component it holds
- **WHEN** `let tab(title: string, body: Element) = <Tab title={title} body={body} />`, where `Tab` is
  a record type, so that the `Tab` template has no node child, its derivation is inline and its value
  is data; an external component's property is the hole `tab={tab(title, <Counter />)}`; the
  counter's `count` is `5`; and `title` changes
- **THEN** the two records SHALL NOT be equal as data, and the batch SHALL create a new counter's
  output and a new record, write one `SET` of `tab`, and free the old record and the old counter's
  nodes
- **AND** the new counter's `count` SHALL be its initial value

#### Scenario: A record that is equal as data keeps the component it holds
- **WHEN** with the same `tab` function the hole is `tab={tab(size(n), <Counter />)}`, where
  `let size(n: int) = if n < 10 { "few" } else { "many" }`, the counter's `count` is `5`, and `n`
  goes from `1` to `2`
- **THEN** the hole SHALL run, the two records SHALL be equal as data, with their `body` fragments
  the same fragment, and the flush SHALL write no op
- **AND** the counter's `count` SHALL stay `5`

#### Scenario: A record written with its element inline is a template node, not data
- **WHEN** an external component's property is written `tab=<Tab title={title} body=<Counter /> />`,
  so that `Tab` is a child tnode of that template, with `title` a value hole and the `Counter` an
  authored hole, the counter's `count` is `5`, and `title` changes
- **THEN** the `title` hole SHALL run and write one `SET` of the `Tab` node's `title`
- **AND** the counter's `count` SHALL stay `5`

#### Scenario: A call that returns the same template keeps the instance
- **WHEN** in another program, `rows-function`, a `for` body is the leaf
  `RowView(row, row.id == selected)`, where
  `let RowView(row: RowData, selected: boolean) = <tr class={if selected { "danger" } else { "" }}>…</tr>`,
  and `selected` changes
- **THEN** each row's leaf SHALL run again and give a fragment of the `tr` template, since a call is
  not a construction node held directly
- **AND** every `tr` instance SHALL be kept, and only the two whose `selected` capture changed SHALL
  run their `class` hole, so a selection is 1,000 leaf runs and 2 hole runs

### Requirement: An authored component is an instance with prop and state cells
Placing a fragment whose root is an authored component that declares state SHALL create a *component
instance*; a component that declares no state is *stateless*, and placing its fragment SHALL be an
expanded placement ("A stateless component is expanded where it is placed"). A component instance is a scope
whose prop cells are written by the prop computations of the template that holds it, in the creator's
scope, and by its own default holes; state cells initialized by the state defaults, evaluated once in
the instance's scope and environment when it is created and forced at every depth, with nothing they
read recorded; and a body, which is a block
position in the instance's scope and environment. The body's content SHALL be placed where the
fragment was placed, and a body that yields several items or none in a single-valued field SHALL be
written as a list or as `empty`. A component instance whose construction is the body of a folded
placement SHALL stand in the slot that holds that placement as a level: the level is no part of the
instance's scope, cells or state, and the instance's body SHALL be a block position of its own,
below that slot. The content prop SHALL hold the template's content entries in order:
static items, fragments of the content subtrees, and the items of its items holes. A handler property
SHALL NOT be a prop: the instance SHALL hold it in a table by emit. A session SHALL send no component
state and no authored component node.

A component instance SHALL live as long as its fragment stays matched at its place, by position or by
row key, and SHALL keep its state across any change that keeps it. A fragment of another component at
that place SHALL start from the initial state. A component instance or expanded placement nested more deeply than the
component depth of the options, counting itself and every component instance and expanded placement
above it, folded or not, SHALL fail with `nx-ir-resource-limit` naming `maxComponentDepth`, at the
event at which a placement slot would have failed.

#### Scenario: A prop the body does not read runs nothing
- **WHEN** `Badge`, which declares a state field `open`, has a body that reads `label` and not
  `tooltip`, and its parent's `tooltip` hole gives a new value
- **THEN** the `tooltip` prop cell SHALL change and no computation of `Badge` SHALL run
- **AND** a handler of `Badge` that captures `tooltip` SHALL be made again, because its computation
  read the cell

#### Scenario: State stays with a kept instance
- **WHEN** a `Card` whose `count` is `2` is under a parent whose hole gives it a new `title`
- **THEN** the `Card`'s holes that read `title` SHALL run with `count` still `2`

#### Scenario: A state default is read once
- **WHEN** `component <Counter initial:int = 0 /> = { state { count:int = initial } … }` is built with
  `initial` equal to `3`, and the parent later gives `initial` equal to `9`
- **THEN** `count` SHALL stay `3`

#### Scenario: A component that renders itself ends at the component depth
- **WHEN** a component renders itself without end under the default options
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxComponentDepth` with
  the value `100`

#### Scenario: A stateless component that renders itself ends at the component depth too
- **WHEN** `component <Tree n:int /> = <div><Tree n={n + 1} /></div>`, which declares no state, is the
  root's body under the default options
- **THEN** the build SHALL fail at the same event and with the same diagnostic as it does when `Tree`
  declares a state field it never reads

### Requirement: Every position has an environment, and a provide block is a scope of override cells
Every computation SHALL run in the environment of its position, which SHALL be, nearest first: the
overrides of the `envProvide` nodes being evaluated around the read inside the computation itself; the
provide scopes around the position, inside its instance; the overrides stamped on the instance's
fragment, last first; then the environment of the position where the fragment was placed, and so on up
to the root, whose environment is the host's root values, the entry module's provides and the
declarations' defaults. A read SHALL find its value by the precedence `environment-values` defines,
with these layers in place of the descriptor chain. All holes of one instance SHALL run in the
instance's environment, since an `envProvide` is always a hole's node.

A template instance's environment SHALL be its position's whichever scope made its fragment: markup
reads the environment where it is placed, as `environment-values` requires of ordinary evaluation
("Markup is computed where it is placed"), and this requirement is that rule for a session. Every
slot the instance reads SHALL still come from the scope that made the fragment, so a change of the
maker's state marks only the holes that read it. This is one rule for every fragment whose root is
an element or a component, however it reached its place: written between a use's tags, held by a
top-level value, returned by a function, kept in a list or in a record's field, forwarded or
iterated. A fragment whose root is a record or a union case is data, which is computed where it is
written: its holes SHALL run in the environment the fragment was made in, wherever it is placed, and
only the fragments its fields hold SHALL take the environment of the positions they are placed at.
An expression written in a component use's content or attributes (an `if`, an `if … is`, a `for`, a
call, a read, text) SHALL be a hole of the scope that wrote the use, evaluated in the environment of
the use's own position; only the fragments it yields SHALL take the environment of the positions
they are placed at. No other kind of hole is needed for it.

An `envProvide` at a block position SHALL be a *provide scope*. Each of its overrides SHALL be an
*override cell* written by a computation of its own that runs outside the scope, in the environment
and scope of the scope's position, in written order:

- a value override's computation SHALL evaluate the value, check it against the value's type, and
  write it;
- a formula override's computation SHALL capture the formula with the locals its node reads, and SHALL
  read exactly those locals;
- a bundle override's computation SHALL evaluate the bundle to its entries.

An override cell SHALL change only when the new value, capture or bundle is not the same as the one
held. A change SHALL mark only the computations under the scope whose last run found a value through
that cell. A hole of a fragment that another scope made and that is placed under this scope is such
a computation: it is a reader under the scope around its place, so an override that changes in the
placing component SHALL mark it, and an override around the position where the fragment was made
SHALL NOT, since the hole never found a value through that cell. The scope's body SHALL NOT be
evaluated again because an override changed. An element
written with `env.` attributes SHALL be a provide scope around the element, as `environment-values`
defines it.

An `envProvide` that is not at a block position SHALL be evaluated inside its computation as ordinary
evaluation evaluates it. Its overrides SHALL be stamped, in front of any already there, on every
fragment its result reaches: the walk SHALL go through sequences and data records and SHALL stop at
each fragment. A stamped override SHALL be a cell of the instance, component instance or expanded placement when
the fragment is placed. A folded placement's stamps and carried `$env` entries SHALL be the layers its
placement slot gave, in the same order: a position inside a level's body SHALL read that level's
stamps and then its carried entries, inner to the stamps and inside the layers of the levels
above; a level's own prop computations SHALL read the layers above the level and its own stamps,
and not its carried entries.

A component instance's or expanded placement's body SHALL run in the environment of the place its fragment was placed, with
the fragment's stamped overrides nearer than the place's. Content a parent built and a child placed
SHALL therefore read the child's provide scopes around the place, while every slot it reads comes
from the parent's scope.

#### Scenario: An override that changes runs only its readers
- **WHEN** `Page` keeps state `mode` and renders
  `provide env.colorMode={mode} { <Header /> <Body /> }`, only `Header`'s `class` hole reads
  `env.colorMode`, and a dispatch changes `mode`
- **THEN** the override's computation SHALL run, and then `Header`'s `class` hole
- **AND** the provide scope's body, `Body`'s holes and `Header`'s other holes SHALL NOT run

#### Scenario: An override evaluated to the same value stops there
- **WHEN** a provide scope's override is `env.dense={count > 10}`, and `count` goes from `11` to `12`
- **THEN** the override's computation SHALL run and the cell SHALL NOT change
- **AND** no reader of `env.dense` SHALL run

#### Scenario: Content reads the environment where it is placed
- **WHEN** `Page` renders `<Card><Label text={title} /></Card>`, `Card` renders its content inside
  `<div env.colorMode=dark>`, and `Label`'s body reads `env.colorMode`, whose default is `light`
- **THEN** `Label` SHALL read `dark`
- **AND** a new `title` in `Page` SHALL run the `text` prop hole in `Page`'s scope and nothing of
  `Card`

#### Scenario: A plain element in content reads the placing component's provide
- **WHEN** `component <Box content body: Element+ /> = { <div>{provide env.mode="box" { body }}</div> }`
  and `Page` renders `provide env.mode="page" { <Box><b>{env.mode}</b><Leaf /></Box> }`, where
  `Leaf`'s body is `<i>{env.mode}</i>`
- **THEN** the `b` and the `i` SHALL both hold `"box"`
- **AND** a change of an override of `mode` that `Box` wrote SHALL mark the `b`'s hole, and a change
  of `Page`'s override SHALL NOT

#### Scenario: A piece held by a top-level value reads each place it is put
- **WHEN** a module declares `let header = <h1>{env.tone}</h1>` and a body renders
  `<div>{provide env.tone="a" { header }}{provide env.tone="b" { header }}</div>`
- **THEN** the two `h1` instances SHALL hold `"a"` and `"b"`

#### Scenario: A record is computed where it is written, and the markup it holds where it is placed
- **WHEN** `let tab() = <Tab title={env.mode} body=<b>{env.mode}</b> />` is called under
  `provide env.mode="page"` and its result is placed under `provide env.mode="box"`
- **THEN** the record's `title` SHALL be `"page"` and its `b` SHALL hold `"box"`

#### Scenario: A choice written in a use's content is the builder's
- **WHEN** `Page` renders, where `env.mode` is `"page"`,
  `<Box>{if env.mode == "page" { <b /> } else { <i /> }}</Box>`, and `Box` places its content under
  `provide env.mode="box"`
- **THEN** the content SHALL be the `b`
- **AND** the `if` SHALL be a hole of `Page`'s scope, which runs again when `Page`'s `mode` changes
  and not when `Box`'s does

#### Scenario: An override written on the use is nearer than the place
- **WHEN** `Page` renders `<Card><Label env.colorMode=light /></Card>` and `Card` renders its content
  inside `<div env.colorMode=dark>`
- **THEN** `Label` SHALL read `light`

#### Scenario: A provide inside an expression stamps the fragments it returns
- **WHEN** a prop hole is `extra={provide env.locale="fr-FR" { <DateLabel /> }}` and the component
  places `extra` in its body
- **THEN** the `DateLabel` instance SHALL read `"fr-FR"` for `env.locale`

### Requirement: A dispatch runs each handler against its owner and routes what it returns
`dispatch` SHALL take a dispatch batch (`value-stream`) whole or not at all, and SHALL run its
dispatches in order. A held token SHALL name one handler. The handler SHALL run against its owner,
the component instance or expanded placement, folded or not, whose scope made it, or against no instance for a handler made by the root
entrypoint or in a realized item's function body outside any component: with its captured slots, its
owner's state read live, in the environment of its owner's place, or of its realized item's position
for an ownerless handler of a realized item, with its captured overrides inside it as
`component-action-handlers` defines. In that environment, what a flush computes SHALL be as the last
flush left it: every override cell, stamp, prop cell and capture. What is a source SHALL be live:
state and the host's root values. A formula, a default and an entry-module provide a read reaches
SHALL be computed at the read from those, using a kept result only when it is valid, and keeping
nothing. A handler's run SHALL NOT be a tracked computation, and what it reads SHALL be recorded
nowhere. Each value it returns SHALL be handled in order before the next:

- an update record of its owner's state SHALL patch the owner's state cells, field by field, and a
  field patched to the value it holds SHALL NOT change its cell;
- an action its owner emits, when the owner's emit table holds a handler for it, SHALL run that
  handler to its end, against that handler's own owner, with the action. An expanded placement's emit
  table SHALL be the handlers its placement's handler computations last made. An expanded placement
  holds no state, so no update record names it;
- any other value SHALL be a host effect, returned with the name of the component that produced it,
  or with none for the root.

A token the session does not hold, whether it was retired or never sent, SHALL run nothing and SHALL
be reported as stale, and the rest of the batch SHALL still run. `dispatch` SHALL
return the effects in the order they were produced and the stale tokens. A dispatch that fails, in the
handler it named or in one an emit reached, SHALL leave every state cell as it was before the call
and SHALL report the runtime's diagnostic. Emits that nest more deeply than the call depth SHALL fail
with `nx-ir-resource-limit` naming `maxCallDepth`.

#### Scenario: Two increments in one batch move twice
- **WHEN** one dispatch batch names the token of `<State.Update count={count + 1} />` twice
- **THEN** `count` SHALL be `2` after the call, and one flush SHALL write the text once

#### Scenario: A handler between flushes reads the override the last flush computed
- **WHEN** `Page` keeps state `label`, equal to `"a"`, and renders
  `provide env.mode={label} { <Child /> }`, a first dispatch sets `label` to `"b"`, and a second
  dispatch, with no flush between, runs a handler of `Child` that returns
  `<State.Update seen={env.mode} />`
- **THEN** `seen` SHALL be `"a"`
- **AND** the same tap after a flush SHALL give `"b"`

#### Scenario: A handler between flushes reads a root value live
- **WHEN** a host calls `set_environment` with `locale` changed to `"fr-FR"` and, with no flush,
  dispatches a handler that returns `<State.Update seen={env.locale} />`
- **THEN** `seen` SHALL be `"fr-FR"`

#### Scenario: An unknown token is stale and the batch goes on
- **WHEN** a dispatch batch names a token the session never sent and then a held token
- **THEN** the first SHALL be reported as stale and the second SHALL run

#### Scenario: A child's emit patches the parent
- **WHEN** `Card` emits `Logged`, `Page` renders `<Card onLogged=<State.Update last={action.text} />
  />`, and a handler in `Card` returns `<Card.Logged text="hi" />`
- **THEN** `Page`'s `last` SHALL be `"hi"` and the call SHALL return no effect

#### Scenario: An emit nobody bound is a host effect
- **WHEN** a handler returns an action its component emits and no parent bound a handler for it
- **THEN** `dispatch` SHALL return that action as an effect naming the component

#### Scenario: A chain that fails restores every state
- **WHEN** a child's handler patches the child and emits an action whose parent handler fails
- **THEN** `dispatch` SHALL fail with the parent handler's diagnostic
- **AND** the child's state SHALL be what it was before the call

#### Scenario: A root handler's results are effects
- **WHEN** the root function renders `<SearchBox onSearchSubmitted=<DoSearch
  search={action.searchString} /> />` and the host dispatches its token
- **THEN** `dispatch` SHALL return the `DoSearch` action as an effect with no component name

#### Scenario: A handler on a component descriptor placed from data runs against its writer
- **WHEN** `Btn` emits `Go`, `Page` keeps state `n` and `held`, whose default is
  `<Btn label="held" onGo=<State.Update n={n + 1} /> />`, and places `{held}`, and the host
  dispatches the token of the `Command` the placed `Btn` renders
- **THEN** the placed `Btn`'s emit table SHALL hold the descriptor's `onGo` handler, and `Page`'s
  `n` SHALL be `1`, with no effect
- **AND** the same SHALL hold when the descriptor is placed a second time under an `if`, in a keyed
  row whose handler captures the row, behind a chain of stateless components, as a realized item,
  and when a child's body wrote it and an emit carried it to `Page`'s state: the handler SHALL run
  against the instance whose body wrote it, reading that instance's state live

### Requirement: A component's boundary carries only values, placed output and actions
A component instance or an expanded placement, folded or not, SHALL exchange with the rest of the
session only:
prop values written to its prop cells or read through its aliases, its body's content placed at one position, emitted actions
handed to its emit table, and the environment of its place. A component instance SHALL own its state
cells and its body's computations, and no computation outside it SHALL read its state. The session
SHALL hold a handler token's side and SHALL write side `0` for every handler. This change SHALL define no transport for a component that lives in
another process.

#### Scenario: A parent cannot read a child's state
- **WHEN** a parent's hole runs
- **THEN** its record SHALL hold no cell of a state field of any component instance other than its
  own owner

#### Scenario: Handlers are sent with the producer's side
- **WHEN** a session sends a handler in a field of an external component
- **THEN** its value SHALL carry side `0`

### Requirement: Guards are always on
Every call of the engine that evaluates SHALL run under guards, in every build:

- *fuel*: `max_fuel` units for one call of `start`, `render_once`, `dispatch`, `realize_item`,
  `flush` or `reset`, 10,000,000 by default. Each event of the Meter SHALL cost one unit, and a
  `key` event the units its match costs, charged before the work it stands for. A charge that would
  take the count above the fuel SHALL fail the call with `nx-ir-resource-limit` naming `maxFuel`;
- *depth*: the call depth and the expression-nesting limit of the options, as the value-evaluation
  APIs apply them, to each computation's run; the stack budget, measured from where the call of the
  session began and not from each computation's run, so that building instances inside instances is
  bounded by one budget; the component depth, in which each folded placement is one step; and
  `max_instance_depth`, 500 by default, for the nesting of template instances in the live tree,
  named `maxInstanceDepth`, in which a slot that holds folded placements counts as one instance only
  when the rest of it is a template instance. A host SHALL be able
  to set the stack budget between calls (`Session::set_stack_budget(bytes)`), since it may call
  from different depths of its own stack, and the new budget SHALL apply to every call after it.
  Setting it is not an input: it SHALL change no output and no revision, and a failed call SHALL
  NOT put the earlier budget back. A realized item whose content meets `maxStackBytes` in a flush
  SHALL fail alone, like any item failure, and raising the budget later SHALL NOT build it again:
  a host that wants it back releases it and realizes it again;
- *output*: `max_live_nodes`, 1,000,000 by default, for the nodes live in the stream, named
  `maxLiveNodes`; and `max_live_items`, 4,000,000 by default, named `maxLiveItems`, which counts one
  for each row a for block holds, one for each item a leaf holds (a leaf of one value holds one, a
  leaf of a list holds its items, an empty leaf none), realized items' content included; a value
  hole that places several items holds them in its leaf and SHALL count them once, as that leaf's
  items. A block's own slot, a template instance, a component instance and an expanded placement are not
  counted by it, nor is a folded placement, except that a construction held directly at a block
  position, a level's body position that holds a construction among them, counts as the one item
  its leaf held. A value entry SHALL count the items its value holds, none or one, as the leaf or
  branch leaf it stands for did, so every count, and the event at which a call meets a limit, is as
  it was before value entries.
  Each count SHALL rise as the engine creates what it counts and fall as it drops it, and SHALL be
  checked every time it rises, during a build, a flush, a reset or a realization, so that a call
  fails while creating the node, instance or value that takes a count above its limit, and never
  holds more than the limit allows plus the nodes of that instance or the items of that value. The
  defaults bound a runaway program, not a host's memory; a host with a small heap SHALL be able to
  lower both. `max_batch_cells`, 16,777,216 by default, named `maxBatchCells`, SHALL bound the cells
  of one batch that a session hands to a host. Evaluate once, which hands no batch to a host, and a
  session whose sink writes no batch SHALL NOT be bound by it;
- *input*: the input limit of the options, for root arguments, root environment values and dispatch
  values.

Fuel SHALL be a function of the images, the inputs and what the session holds, so two runtimes stop at
the same event. The fuel a session reports for its last call (`fuel_spent`, `fuelSpent`) SHALL be
that of the last call whose run ended: a call whose run fails SHALL leave it where the call before
it left it, in every runtime, as a failed reload does, and what the failed run charged SHALL be
reported nowhere but by the metered build's test hooks. The order in which the engine drops and builds content SHALL be the same in every
runtime, so the output counts also stop two runtimes at the same event. A session SHALL NOT take an
operation budget, and the operation counts of `nx-ir-format` SHALL keep applying to the
value-evaluation APIs only. Exceeding a guard SHALL fail the call as any other failure does: the
action is discarded, and the host's tree stays at the last batch, which is the fallback a host
shows.

#### Scenario: A failed flush leaves the fuel of the call before it
- **WHEN** a session whose last call spent 0 fuel flushes, and the flush's run charges 2 fuel and
  then fails
- **THEN** the session SHALL report 0 fuel after the failure in both runtimes, and the metered
  build's hook SHALL report the 2 fuel and the events the run charged before it failed

#### Scenario: A loop that does not end stops at the output limit
- **WHEN** a handler sets `n` to `100000000` and a body renders `for i in 0..n { <i /> }` under a
  range length the host raised
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveNodes` with the
  value `1000000`, before the fuel runs out
- **AND** the host's tree SHALL be what it was, and `n` SHALL hold its earlier value

#### Scenario: A loop that makes no node stops at the item limit
- **WHEN** a handler sets `n` to `100000000` and a body renders `for i in 0..n { i }` under a range
  length the host raised
- **THEN** the flush SHALL fail with `nx-ir-resource-limit` whose limit is `maxLiveItems` with the
  value `4000000`, before the fuel runs out
- **AND** it SHALL fail creating the row of iteration 2,000,001, since each iteration holds a row
  and a leaf of one item

#### Scenario: A function that renders itself through fragments ends at the instance depth
- **WHEN** `let Tree(n: int) = <div>{ Tree(n + 1) }</div>` is the root
- **THEN** `start` SHALL fail with `nx-ir-resource-limit` naming `maxInstanceDepth`, `maxFuel` or
  `maxStackBytes`, whichever the options reach first, and SHALL NOT exhaust the native stack
- **AND** on a WebAssembly target whose stack is smaller than the default budget, with the budget
  set to what is free, it SHALL fail naming `maxStackBytes`

#### Scenario: A host with less stack free lowers the budget for one call
- **WHEN** a host sets the stack budget to less than a realization needs and calls `realize_item`
- **THEN** the call SHALL fail with `nx-ir-resource-limit` naming `maxStackBytes` and change nothing
- **AND** after the host sets a budget that is enough, the same call SHALL realize the item

#### Scenario: An output cap stops a flush as it grows
- **WHEN** a flush would create more live nodes than `max_live_nodes` allows
- **THEN** it SHALL fail with `nx-ir-resource-limit` naming `maxLiveNodes` at the node that passes
  the limit, build nothing after it, and write no batch

#### Scenario: A flush that replaces content counts its peak
- **WHEN** a flush replaces every row of a for block, building the new rows before it drops the
  old, under a `max_live_nodes` one below the call's peak
- **THEN** it SHALL fail naming `maxLiveNodes`
- **AND** under a `max_live_nodes` equal to the peak, the same flush SHALL succeed

#### Scenario: Evaluate once is not bound by the batch size
- **WHEN** `render_once` renders a root whose first batch would hold more cells than
  `max_batch_cells`, within every other limit
- **THEN** it SHALL return the rendered value
- **AND** `start` for the same root SHALL fail naming `maxBatchCells`

### Requirement: The engine is specialized at build time over one Meter
The engine SHALL report every costed event to a `Meter`, a Rust trait with no dynamic dispatch, and
SHALL be compiled against exactly one implementation chosen at build time: the *guard meter* by
default, and the *site meter* under the crate feature `metered`. The trait SHALL have one hook for
each event below, each given the event's source site, and the engine SHALL have one call site for each
hook, so both builds run the same engine code. The events SHALL be:

| Event | When | Site |
| --- | --- | --- |
| instantiation | a template instance is built | the template |
| hole run | a hole's, value entry's, block's, leaf's or override's computation runs, or an `envContent` node is evaluated | the hole, or the node |
| derived run | a top-level value, default or entry-module provide is evaluated | the declaration |
| component | a component instance or an expanded placement, folded or not, is created | the component |
| call | a `call` or `namedCall` node calls a function | the function |
| iteration | a `for` or `forRange` body runs once, in a block or not | the for block's own site; else the function whose body holds the loop; else the site of the computation that runs it |
| key | a for block matches one item's key to a row | the for block's own site |
| handler run | a dispatch runs a handler | the component, or the root function |

A site SHALL be a module identity, a kind (`template`, `hole`, `node`, `component`, `function` or
`value`) and an index or name inside the module: the template's index in the templates section, the
template's index and the hole's index in its hole list, the node's index in the module's node table,
or the declaration's name. A computation that an IR hole stands for SHALL use the `hole` site: a prop,
spread, default or handler hole, a value entry, and the block or leaf that is the node of a value or
items hole. A value entry's run SHALL be one hole run in place of every hole run today's engine
charges for the hole's node and every block, leaf and override below it (if blocks, their
branches' leaves, provide scopes and their overrides); the events its evaluation charges inside (`call`, `iteration`, `derived run`) SHALL be as
ordinary evaluation charges them. A prop of an expanded placement that it reads as an alias SHALL be no event, and
a slot held directly at a block position SHALL be no event beyond its own (`instantiation` or
`component`), for every component, stateful or not, and for the root. A folded placement SHALL be
charged as the placement slot it stands for: its prop, default and handler hole runs as they were,
then one `component` event at the component site, at the point at which the placement slot's
`component` event was charged.
Every other computation SHALL use the `node` site of its node: a block or leaf nested in a branch, a
row body or a sequence, the body of a component or of the root entrypoint, an inline record built
whole, and an override, by its value's node. A check of a record that does
not run its computation SHALL be no event.

Evaluating an `envContent` node outside a forced fragment SHALL be one hole run at the `node` site of
that node. It is the capture that `nx-ir-format` charges one operation for ("Deferred markup has a
defined cost"); it is not a computation, and it is charged beside the hole run of a hole whose
expression the node is. A fragment's instantiation and its holes SHALL be charged when it is placed,
at their own sites, once for each place, and never where the fragment is made. Placing a markup
formula that data holds SHALL be no event beyond those. Every node of a forced fragment SHALL be no
event, an `envContent` node among them.

#### Scenario: A component body that is an `if` has a node site
- **WHEN** `component <Gate open:boolean /> = { if open { <Panel /> } }` is metered while `open`
  changes
- **THEN** the report SHALL hold one hole run at the `node` site of the `if` node in `Gate`'s module

#### Scenario: Deferred markup is charged where it is made and where it is placed
- **WHEN** `let provided() = { provide env.mode="dark" { <p>{env.mode}</p> } }` is the root, so the
  `p` is an `envContent` node's body
- **THEN** the build SHALL spend 5 fuel: the root's body, the override's value, the `envContent`
  node, the `p`'s instantiation and its hole

#### Scenario: The default build pays for no attribution
- **WHEN** the crate is built without `metered`
- **THEN** the engine SHALL hold no per-site table, and each hook SHALL compile to the fuel
  subtraction and its check, or to nothing

#### Scenario: Both builds run the same engine
- **WHEN** the session corpus is run under the guard meter and under the site meter
- **THEN** both SHALL write identical batches

#### Scenario: A value-position `if` is one hole run
- **WHEN** a template holds `class={if row.id == selected { "danger" } else { "" }}`, which the
  compiler marked scalar, and the selection moves to its row
- **THEN** the report SHALL hold one hole run at that hole's site and none at a `node` site of either
  branch

### Requirement: The metered build reports deterministic counts by source site
Under the feature `metered`, a session and `render_once` SHALL be able to return a *meter report*:
for each site that had an event since the report was last taken, the count of each event kind,
sorted by module in link order, then kind, then index or name. The report SHALL also hold, for each
flush, the number of ops and cells written. A `realize_item` call SHALL be counted as a call of its
own, its events at their sites, and its ops counted in the flush that writes them. A `reload` SHALL
add one flush entry, as `reset` does, its events counted at the new program's sites. When a reload or
an undone reload changes the session's program, the counts not yet taken SHALL first be named from
the program they were counted under, and kept for the next report. An undone call's counts SHALL
stay reported. The counts SHALL be a function of the images, the inputs and what the session holds,
and SHALL be counted in the terms of the events above, so that a second runtime that implements
this capability reports the same numbers. The session corpus SHALL record the report of every
script, and of `render_once` for every corpus entrypoint. The report MAY also hold wall-clock time
for each flush, which SHALL NOT be recorded or compared. The crates released for hosts SHALL be
built without `metered`.

#### Scenario: Selecting a row is counted in template terms
- **WHEN** the rows page with 1,000 rows is metered over one selection
- **THEN** the report SHALL hold 1,000 hole runs at the `selected` prop hole's site, 2 at the `class`
  hole's site, none at a `node` site of a `class` branch, 1 handler run at the
  site of each component whose body bound a handler the selection ran (`RowView`, whose command
  emits the pick, and `Page`, which binds it), and no instantiation

#### Scenario: Evaluate once is measurable
- **WHEN** `render_once` runs a corpus entrypoint in the metered build
- **THEN** its report SHALL equal the report of a session's `start` for the same entrypoint

#### Scenario: Counts are the same on every run
- **WHEN** a corpus script is metered twice
- **THEN** the two reports SHALL be equal in every count

#### Scenario: Counts taken after a reload keep their names
- **WHEN** a session counts a dispatch under its program, is reloaded with a program that removes the
  handler's component, and the report is then taken
- **THEN** the dispatch's handler run SHALL be named with the removed component's name, and the
  report SHALL hold one flush entry for the reload

### Requirement: A reload keeps a component's state when its state declaration is unchanged
In this requirement an *instance* SHALL mean a component instance or an expanded placement. A reload
SHALL match each instance of the new build to at most one instance of the old
tree by its *reload path*: from the root, one step for each instance that encloses it and
one for itself, each step holding the component's module identity and declared name, the keys of
every keyed `for` row between the enclosing instance and this one, outermost first, and the number
of instances of the same component with the same keys that come before it under the same enclosing
instance, in tree order. An expanded placement, folded or not, SHALL be a step exactly where the
component instance of a stateless component was one, so every path is the one it was before expanded placements, and a
component that gains or loses its state across a reload is matched by the same path. A folded
placement SHALL be a step only, whatever slot it is a level of: a body that changes shape across a
reload moves the level from one slot to another and changes no path, and the state of a component
instance whose slot holds levels SHALL be that instance's own. Elements, blocks and unkeyed rows between two instances SHALL NOT be part
of the path. Instances under a realized item SHALL take no part: they have no reload path, carry no
state and count in no ordinal. A matched instance SHALL keep its whole state when its component's
state declaration is unchanged and every kept value passes the value check; otherwise the instance
SHALL start from its initial state, and so SHALL every component instance below it, whatever their
own declarations. A state declaration is unchanged when it has the same field names, each with a
type that is the same by structure across the two programs: primitives, sequences, function types
and constraints alike, and each record or union a type names, or that extends an abstract record a
type names in any linked module, with the same qualified name and the same fields, bases, cases and
key fields, in turn. The order of the fields SHALL NOT matter: kept values SHALL be placed by name.
The value check SHALL normalize each kept value against the new field's declared type as a prop is
normalized at a component's boundary, SHALL compare across the two programs the declaration of
every record and union case the value holds, and SHALL fail for a value holding a function, handler
or component descriptor. An instance with no match SHALL start from its initial state. Every other
instance SHALL keep its state. With the reset-all option, every instance SHALL start from its
initial state.

#### Scenario: An unchanged component keeps its state beside a changed one
- **WHEN** a page holds a `Counter` at `3` and a `Form` with typed text, and the program is reloaded
  with a `Form` that adds a `touched` state field
- **THEN** the `Counter` SHALL hold `3`, the `Form` SHALL hold its initial state, and the report
  SHALL name the `Form` in `changed`

#### Scenario: A reset parent resets its children
- **WHEN** a `Wizard` with a state field `step` places a `Question` component holding an answer, and
  the program is reloaded with a `Wizard` that adds a state field and an unchanged `Question`
- **THEN** both SHALL hold their initial state, and the report SHALL name the `Wizard` in `changed`
  and the `Question` in `below`

#### Scenario: A state field retyped
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program whose `count` field is
  a `string` initialized to `""`
- **THEN** the instance SHALL hold `count` equal to `""`

#### Scenario: An alias that changes its target
- **WHEN** a `Counter`'s `count` field is typed `Count`, with `type Count = int`, and the program is
  reloaded with `type Count = string`
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: A derived record gains a field
- **WHEN** a component's state field `current: Entity`, an abstract record, holds a `User` that
  extends it, and the program is reloaded with a `User` that adds a field
- **THEN** the instance SHALL hold its initial state

#### Scenario: An object field whose value's record changed
- **WHEN** a component's state field typed `object` holds a `Point`, and the program is reloaded with
  a `Point` that renames a field
- **THEN** the instance SHALL hold its initial state, and the report SHALL name it in `changed`

#### Scenario: Reordered fields keep their values
- **WHEN** a component with state fields `a` and `b` is reloaded with a program that declares them as
  `b` and `a`, with the same types
- **THEN** the instance SHALL keep both values, each under its name

#### Scenario: A component renamed
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that renames the
  component to `Tally`
- **THEN** the `Tally` instance SHALL hold its initial state, and the report SHALL name the old
  `Counter` instance in `unmatched`

#### Scenario: A wrapped component keeps its state
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with a program that wraps it in a new
  element inside the same parent component
- **THEN** the instance SHALL hold `count` equal to `3`

#### Scenario: Keyed rows keep their state after a move
- **WHEN** a list of `Row` components keyed by id holds state in each row, the rows are reordered,
  and the program is reloaded with a label change
- **THEN** each row SHALL hold the state of the row with its key

#### Scenario: Nested keyed rows keep their state after the outer rows move
- **WHEN** an outer loop keyed `a1`, `a2` holds an inner loop keyed `b1`, `b2` of stateful `Cell`
  components in one component, the outer rows are reordered, and the program is reloaded with a
  label change
- **THEN** each `Cell` SHALL hold the state of the `Cell` with its outer and inner keys

#### Scenario: Stateful realized rows are not reported
- **WHEN** a templated list has realized rows whose components hold state, and the program is
  reloaded with a label change
- **THEN** the realized items SHALL be released, and the report's lists SHALL be empty

#### Scenario: Reset all
- **WHEN** a `Counter` holding `count` equal to `3` is reloaded with the same program and the reset-all
  option
- **THEN** the instance SHALL hold its initial state, and the report's `all` SHALL be `true`

### Requirement: A reload reports every instance that started over
In this requirement an *instance* SHALL mean a component instance or an expanded placement. A
reload's report SHALL hold `all`, a boolean that is `true` only when the reset-all option was
given, and three lists, empty when `all` is `true`: `changed`, the matched instances that held state
whose state declaration changed or whose kept value failed the value check; `below`, the matched
instances that held state and started over only because an instance above them is in `changed` or
`below`; and `unmatched`, the old instances that held state and that no new instance took. An
instance holds state when its component declares at least one state field in the old program or in
the new one, so the root of every reset is in `changed`. Instances with no state, instances new in
the new program and instances under a realized item SHALL NOT be listed. `changed` and `below` SHALL
be in the new build's tree order and `unmatched` in the old tree's. Each entry SHALL be an object `{
"component", "module", "path" }`: the declared name, the identity of the declaring module, and the
reload path written out, each step as the component's name (written `module::Name` only when two
linked modules declare that name), then its keys, if any, in brackets, comma-separated and outermost
first, each written as `identity::signature` writes a key, then `#` and the ordinal, steps joined by
`/` from the root's component down, as in `Page#0/TodoList["a"]#0`. The report SHALL be kept with
the session: it answers for the last successful reload, and an undone reload SHALL restore the
report the session held before it, or none.

#### Scenario: A note from the report
- **WHEN** a page's `TodoList` keyed `"a"` under `Page` adds a state field in a reload
- **THEN** `changed` SHALL hold `{ "component": "TodoList", "module": <its module>, "path":
  "Page#0/TodoList[\"a\"]#0" }`

#### Scenario: A stateless component that gains state
- **WHEN** a stateless `Panel` places a `Counter` at `3`, and the program is reloaded with a `Panel`
  that declares a state field
- **THEN** the report SHALL name the `Panel` in `changed` and the `Counter` in `below`, and the
  `Counter` SHALL hold its initial state

#### Scenario: The report after an undone reload
- **WHEN** a session that was never reloaded is reloaded, and the reload is undone
- **THEN** the session SHALL report no reload
