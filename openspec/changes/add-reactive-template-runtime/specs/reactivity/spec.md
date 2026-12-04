## MODIFIED Requirements

### Requirement: Reactivity follows one model of tracked computations
The runtimes SHALL decide what to compute again when data changes by one model. A *source* SHALL be
data that can change: an environment value, which an override, a host root value, an entry-module
provide or a default supplies; a component's state field; and a prop. A *tracked computation* SHALL
be a computation of a session's live tree (a hole, a block, a leaf or an override of a provide scope,
as `reactive-runtime` defines them), a component render of the bare lifecycle, a top-level value
declaration's value, an environment value's default, an entry-module provide or a captured formula. A tracked computation SHALL record the sources it read
at run time, at any depth, and what it found, and a read of another tracked computation, evaluated
or reused, SHALL add that computation's reads to its record, directly within one call and through
an edge to it in a session. A tracked computation SHALL be reused only while every recorded
read would find the same thing, and SHALL be computed again otherwise. Within one call a read SHALL
compare by the identity of what supplied it. In a session, across calls, a read of a cell, of a root
value, of an override cell or of another kept computation SHALL compare by revision, a kept result's
read SHALL first be classified by whether an override supplies it at the use, a read classified
otherwise than it was recorded SHALL count as changed, and a computation evaluated again to the same
value SHALL count as unchanged for everything that used it.
The language SHALL have no syntax for reactivity: authors write plain values and components.

#### Scenario: A branch not taken is not a dependency
- **WHEN** a tracked computation reads `env.colorMode` only in a branch it did not take
- **THEN** a change of `colorMode` SHALL NOT cause it to be computed again

#### Scenario: Reads through another computation count
- **WHEN** a render reads `env.button`, whose default reads `env.color`, whose default reads
  `env.colorMode`
- **THEN** a change of `colorMode` SHALL reach the render, through `color`'s and `button`'s
  defaults

#### Scenario: A hole is the unit that runs again
- **WHEN** a component's body holds two holes, one reading the state field `count` and one reading
  the prop `title`, and a dispatch changes `count`
- **THEN** the hole that read `count` SHALL run again and the other SHALL NOT

### Requirement: A runtime reuses derived results within one call
Within one call of an evaluation API, a runtime SHALL keep the last result of each *derived result*
it evaluates: a top-level value declaration's value checked against its declared type, an
environment value's default checked against its type, a targeted entry-module provide's value, an
entry-module bundle provide's bundle for the value being read, and a captured formula's value. A
bundle provide's result SHALL be identified by the provide and the value being read, since the
bundle is evaluated under a cap for that value. With each result the runtime SHALL record every
environment value the evaluation read, at any depth, including reads inside derived results it
evaluated or reused, each with its *token*. An evaluation SHALL begin at the environment stack as it
stands when the derived result is asked for, before the evaluation pushes its own cap. The token of
a value at a read SHALL identify the topmost layer that overrides the value or caps reads of it,
among the layers below where the derived result's evaluation began, or SHALL be none when no such
layer exists. Every layer the call pushes, the host's layers and caps included, SHALL have an
identity of its own, so a new override has a new token even when it sets an equal value.

At a later use of a derived result in the same call, the runtime SHALL reuse the kept result when
the current token of every recorded value equals the recorded token, and SHALL otherwise evaluate
it again and keep the new result in its place. A reused result's recorded reads SHALL count as reads
of any derived result being evaluated around the use, and as reads of the computation when a
session records them, each with its token computed again against where that enclosing evaluation
began. Results SHALL NOT be kept from one call to the next, except as a session keeps them, and in a session
one run of one computation SHALL count as one call.
The Rust and TypeScript IR runtimes SHALL make the same reuse decisions, so their operation counts
stay equal. Reuse SHALL change no result. Because it does less work, a call MAY stay under a depth,
native-stack or operation limit that evaluating every use afresh would reach, and both runtimes
SHALL do so alike.

#### Scenario: A default is evaluated once in one environment
- **WHEN** a call reads `env.button.radius` and then `env.button.fill`, with no override between
  them, and `button`'s default reads `env.color`
- **THEN** `button`'s default and `color`'s default SHALL each be evaluated once

#### Scenario: An override of a value read evaluates the default again
- **WHEN** `color`'s default reads `env.colorMode`, and a call reads `env.color.accent` outside and
  then inside `provide env.colorMode=dark`
- **THEN** `color`'s default SHALL be evaluated twice, once for each mode

#### Scenario: An override of an unrelated value reuses the default
- **WHEN** `color`'s default reads only `env.colorMode`, and a call reads `env.color.accent` outside
  and then inside `provide env.locale="fr-FR"`
- **THEN** `color`'s default SHALL be evaluated once

#### Scenario: Only the reads a default made are its dependencies
- **WHEN** `tone`'s default reads `env.colorMode` only when `env.highContrast` is `true`,
  `highContrast` is `false`, and a call reads `env.tone` outside and then inside
  `provide env.colorMode=dark`
- **THEN** `tone`'s default SHALL be evaluated once

#### Scenario: An equal override is still a new override
- **WHEN** `colorMode` is `light` and a call reads `env.color.accent` outside and then inside
  `provide env.colorMode=light`
- **THEN** `color`'s default SHALL be evaluated twice

#### Scenario: A field override is applied to a reused default
- **WHEN** a call reads `env.color.accent`, and then reads it again inside
  `provide env.color.accent=red`
- **THEN** the second read SHALL be `red`
- **AND** `color`'s default SHALL be evaluated once, because the field override is a source of
  `color` applied on top of the default, not a read the default made

#### Scenario: A bundle that reads a value it sets is kept for each value read
- **WHEN** the entry module provides `env with makeTheme(env.scale)`, which sets `scale` and `gap`,
  and a call reads `env.gap`, then `env.scale`, then both again
- **THEN** each read SHALL give what evaluating every source afresh gives: `scale` built from
  `scale`'s default, and `gap` built from the provided `scale`
- **AND** the bundle SHALL be evaluated once for `gap` and once for `scale`, and not for the reads
  that follow

#### Scenario: Results do not survive the call
- **WHEN** a host makes the same call twice
- **THEN** both calls SHALL count the same operations

### Requirement: Deferred markup belongs to the render that places it
Running a markup formula where it is placed SHALL be part of the placing render, in the
value-evaluation APIs and the bare component lifecycle: the render whose output holds the formula
when the output is placed. Every read the run makes SHALL be a read of that render, as any read of the
render's own body is. A markup formula SHALL NOT be a tracked computation of its own, and its run's
result SHALL NOT be kept within a call or across calls. A top-level value, default or entry-module
provide that holds a markup formula SHALL NOT count the reads of the formula's body as its own.

In a session (`reactive-runtime`) deferred markup SHALL be a fragment, and what places it SHALL be
the instance of its template at the position it is placed. Each hole of that instance SHALL be a
tracked computation under the scopes around its place: a read of an environment value SHALL be
recorded through the override cells around the place, up through the placing instance, and a read of
a slot SHALL be a read of a cell of the scope that made the fragment. Making the fragment SHALL read
nothing its holes read. It SHALL read only the cells of the captures it copies, as
`reactive-runtime` defines them; a slot of a live scope is referenced and is a read of the hole that
reads it, and a state field only a handler body beneath the markup reads SHALL be no read at all,
since the handler reads it live. Two fragments in a prop cell SHALL be compared by the same-fragment
test of `reactive-runtime`: one template, one creating scope, equal captures, equal stamps and equal
around, without forcing either.

#### Scenario: A change at the place runs the hole that read it
- **WHEN** `Page` renders `<Box><b>{env.mode}</b></Box>`, `Box` places its content without an
  override of `mode`, and a host changes the root value of `mode`
- **THEN** the `b`'s hole SHALL run again and the batch SHALL set the new `mode`
- **AND** no computation of `Page`'s body and no other computation of `Box`'s SHALL run

#### Scenario: A captured state field runs only the hole that reads it
- **WHEN** `Page` keeps state `label` and renders `<Box><b class={env.mode}>{label}</b></Box>`, and a
  dispatch patches `label`
- **THEN** the hole that reads `label` SHALL run again, in `Page`'s scope
- **AND** the `class` hole, the fragment's maker and every computation of `Box` SHALL NOT run

#### Scenario: A state field only a handler in the markup reads runs nothing
- **WHEN** `Page` keeps state `taps` and renders
  `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>`, and a
  dispatch patches only `taps`
- **THEN** no computation SHALL run and the button SHALL keep its token

#### Scenario: A value that holds markup does not read what the markup reads
- **WHEN** a module declares `let header = <h1>{env.tone}</h1>` and one call places `header` under
  `provide env.tone="a"` and under `provide env.tone="b"`
- **THEN** `header` SHALL be evaluated once in the call, and the two placements SHALL read `"a"` and
  `"b"`

## ADDED Requirements

### Requirement: A session computation's record holds direct inputs
In a session, the record of a computation's last run and a kept result's record SHALL have one form:
the direct inputs of the evaluation, in the order it first read them. A read of a scope's slot SHALL
be a cell read, holding the cell's revision. A read of an environment value that no layer of the
position sets SHALL be a root read, holding the revision of the value's root value and, when a
provide or the default supplied it, an edge to that kept result. A kept result the evaluation used
otherwise SHALL be an edge to it. A read that a layer of the position sets, wholly or at a field
path, SHALL be an override-supplied read, holding each override cell it went through with its
revision, followed by the direct inputs of what lies beneath a field override. Reads made inside a
kept result SHALL NOT be direct inputs of the records that use it: the edge stands for them, and
checking an edge SHALL validate the used result first, evaluating it again with the equality cutoff
when it is not valid, the edge holding when that result has not changed since the record was last
found valid. An evaluation that is not a kept result (a formula, a formula entry of a bundle, and a
result evaluated under an `envProvide` inside the computation) SHALL give its direct inputs to the
record that encloses it, so a record holds every read, at any depth, that no kept result stands for.
A read inside the source of a layer SHALL be a read of what is beneath that layer. A value SHALL
compare as a host would see it written: of the same number kind, with `-0.0` distinct from `0.0`, a
NaN the same as nothing, and fragments and handlers by their own equality. A computation SHALL hold
the revision at which its record was last found valid, and a flush SHALL check a marked computation's
record before it runs it.

#### Scenario: An equal result stops a change from spreading
- **WHEN** a kept `direction` result reads `env.locale`, a hole reads only `env.direction` through
  it, and a host changes `locale` from `en-US` to `en-GB`
- **THEN** `direction` SHALL be evaluated again and give `ltr` as before
- **AND** the hole SHALL NOT run again

#### Scenario: A result evaluated again to a value written otherwise is a change
- **WHEN** a kept result of type `object` evaluates to `1` and, after a root change, to `1.0`
- **THEN** the result SHALL count as changed, and every hole that used it SHALL run again

#### Scenario: A read under the computation's own override follows its other reads
- **WHEN** `loud`'s default reads `env.mode` and `env.locale`, and a hole evaluates
  `provide env.mode="dark" { env.loud }`
- **THEN** a host change of the root value of `mode` SHALL NOT run the hole again
- **AND** a host change of the root value of `locale` SHALL run it again

#### Scenario: A prop default that reads the environment is a source
- **WHEN** a component leaves out a prop whose default is `{ env.mode }`, and the host changes the
  root value of `mode`
- **THEN** the default hole SHALL run again, and then the holes that read the prop

### Requirement: A state change runs only the computations that read the field
In a session, each state field of a component instance SHALL be a cell. A computation SHALL record a
state field it read through its `slot` node, and a state field a formula it captured reads. A
handler's state reads SHALL NOT be recorded, since a handler reads its owner's state live. After a
dispatch, a flush SHALL run only the computations whose records hold a state cell that changed, and a
field patched to the value it held, by the equality cutoff, SHALL change no cell. A dispatch that
changes no cell any computation read SHALL lead to no batch, no new token and no handler made again.
The bare lifecycle APIs of the Rust and TypeScript IR runtimes SHALL keep rendering the body after
every batch.

#### Scenario: A field only handlers read causes no batch
- **WHEN** a `Toggle`'s holes read `on` and not `pressedAt`, and a dispatch's handler patches only
  `pressedAt`
- **THEN** the next flush SHALL write no batch
- **AND** a later handler that reads `pressedAt` SHALL see the new value, and a token read before the
  dispatch SHALL still dispatch

#### Scenario: A field a hole read runs that hole
- **WHEN** a dispatch's handler patches `on` to another value
- **THEN** the flush SHALL run the holes that read `on` and no other hole of the component

#### Scenario: A field patched to the value it had runs nothing
- **WHEN** a dispatch's handler patches `on` to the value it already holds
- **THEN** the next flush SHALL write no batch

#### Scenario: The bare lifecycle renders on every dispatch
- **WHEN** a host dispatches, through `dispatch_component_actions` or the TypeScript runtime's
  dispatch, a batch that patches only a field the body does not read
- **THEN** the body SHALL be rendered again with fresh tokens

## REMOVED Requirements

### Requirement: The instance tree's records hold direct inputs
**Reason**: The instance tree is removed. Its records were per node; the session's are per
computation.
**Migration**: "A session computation's record holds direct inputs", added to this capability.

### Requirement: A dispatch in the instance tree renders again only when a state field the render read changed
**Reason**: The instance tree is removed, and a session has no whole-body render to skip.
**Migration**: "A state change runs only the computations that read the field", added to this
capability.
