## MODIFIED Requirements

### Requirement: A component's body sees the environment where its use is placed
A component's body SHALL run in the environment of the place where its use ends up in the
rendered output: the overrides around the use in the body that renders it, inside those around
that body's own use, and so on up to the root. Overrides written around a use where it is built
SHALL apply as well, and they SHALL be nearer than those around the place where another body puts
it. An expression SHALL see the overrides written around it in its body, except inside markup that is
deferred, which SHALL see the environment of the place where it ends up, as the requirement on
markup defines. A function, a `let` value and a default SHALL have no environment of their own:
each SHALL read in the environment of the call or read that evaluates it, and markup they build
SHALL read where it is placed.

#### Scenario: Content a caller builds sees the override where it is placed
- **WHEN** `Page` renders `<Card><Label /></Card>`, `Card` renders its content inside
  `<div env.colorMode=dark>`, and `Label`'s body reads `env.colorMode`, whose default is `light`
- **THEN** `Label` SHALL read `dark`

#### Scenario: An element a caller writes in content sees the override where it is placed
- **WHEN** a module declares `environment mode: string = "light"`,
  `component <Box content body: Element+ /> = { <div>{provide env.mode="box" { body }}</div> }`,
  and `let page() = { provide env.mode="page" { <Box><b>{env.mode}</b></Box> } }`
- **THEN** the `b` in `page()`'s result SHALL hold `"box"`

#### Scenario: An override written on the use wins over one where it is placed
- **WHEN** `Page` renders `<Card><Label env.colorMode=light /></Card>` and `Card` renders its
  content inside `<div env.colorMode=dark>`
- **THEN** `Label` SHALL read `light`

#### Scenario: A function reads where it is called
- **WHEN** a module declares `let label() = { env.locale }` and a body renders
  `<Text value={provide env.locale="fr-FR" { label() }} />`
- **THEN** the `Text`'s `value` SHALL be `"fr-FR"`

## ADDED Requirements

### Requirement: Markup is computed where it is placed
Markup SHALL be an element or a component use (authored or external); a record or union case SHALL
be data, even when written in markup syntax. A markup node SHALL be deferred when its own read set
is not empty and its place is not known. Its own read set SHALL be the static read set of its
property values and content items, following `env.` reads, the functions and values they name, the
defaults of the values they read, calls whose callee is known only at run time, the prop defaults
of the component it constructs that construction evaluates, and every operation that runs a markup
formula: a member read or a pattern that tests fields whose operand's static type is or can be
markup, and `==`, `!=`, text conversion and an argument of an external function whose operand's
static type can be or hold markup, an operand of unknown type counting as one that can be markup. It
SHALL leave out, at any depth and through the functions and values it names, the bodies of action
handlers, override values and bundle entries that are formulas, and nested markup nodes that are
deferred. Its place SHALL be
known when it is in the output position of a component body: the body's result, reached through
`provide` bodies, `if` and `if … is` branches, `for` bodies, braced sequences, and the property
values and content items of a plain element or external component in output position, and through
nothing else.

An expression written in a component use's content or attributes that is not markup (an `if`, an
`if … is`, a `for`, a call, a read, text) SHALL be evaluated with the use that holds it, and only the
markup it yields SHALL be deferred, by this rule.

Markup that is not deferred SHALL be computed where it is written. Deferred markup SHALL be a markup
formula: it SHALL capture the locals it reads where it is written, and SHALL be run in the
environment of the place where its value ends up in the output, with the overrides inside it
nearest, then those around it on its way to the place, then the environment of the instance or call
whose output holds it. The overrides around it on its way to the place SHALL also reach what its run
builds, as the overrides of a `provide` around the run would: a component use the run builds SHALL
read them in its body, and a formula it builds SHALL carry them. A formula SHALL be run each time it
is placed, and SHALL NOT be run when it is never placed, read or settled. A failure its run raises
SHALL be raised where it runs, at the node in the body that wrote it. A value that is not markup SHALL
be computed where it is written, and markup a run builds SHALL follow the same
rule at that run.

#### Scenario: A design-system component themes slotted markup
- **WHEN** a module declares `type Surface = light | dark`, `environment surface: Surface = light`,
  `component <Card content body: Element+ /> = { <section>{provide env.surface=dark { body }}</section> }`
  and a body renders `<Card><p class={if env.surface is { dark => "on-dark" light => "on-light" }}>Saved</p></Card>`
- **THEN** the `p` SHALL hold `class` `"on-dark"`

#### Scenario: A piece named with `let` reads where it is placed
- **WHEN** a body under `provide env.mode="page"` declares `let header = <h1>{env.mode}</h1>` and
  renders `<Box>{header}</Box>`, where `Box` places its content under `provide env.mode="box"`
- **THEN** the `h1` SHALL hold `"box"`

#### Scenario: A helper function's markup reads where it is placed
- **WHEN** a module declares `let badge() = <b>{env.mode}</b>` and a body under
  `provide env.mode="page"` renders `<Box>{badge()}</Box>`
- **THEN** the `b` SHALL hold `"box"`

#### Scenario: Markup in a record field reads where it is placed
- **WHEN** `type Tab = { title: string body: Element }`,
  `component <Tabs tabs: Tab+ /> = { provide env.mode="tabs" { for tab in tabs { tab.body } } }`, and
  a body under `provide env.mode="page"` renders `<Tabs tabs={<Tab title="a" body=<b>{env.mode}</b> />} />`
- **THEN** the `b` SHALL hold `"tabs"`
- **AND** the `Tab` record's `title` SHALL be the string `"a"`, a value computed where written

#### Scenario: A wrapper that maps its children keeps them themable
- **WHEN** `component <Frame content body: Element+ /> = { <div>{provide env.surface=dark { body }}</div> }`,
  `component <List content items: Element+ /> = { <Frame>{for item in items { <li>{item}</li> }}</Frame> }`,
  and a body renders `<List><span>{env.surface}</span></List>` with `surface` `light` at the place
- **THEN** the `span` SHALL hold `dark`

#### Scenario: Data in content is computed with the markup that holds it
- **WHEN** `component <Label content text: string /> = { provide env.locale="fr-FR" { <span>{text}</span> } }`
  and a body under `provide env.locale="en-US"` renders `<Label>{env.locale}</Label>`
- **THEN** the `span` SHALL hold `"en-US"`, since `text` is a string computed at `Label`'s place

#### Scenario: Markup a component outputs is computed where it is written
- **WHEN** a component's body renders `<div class={env.mode}><Leaf /></div>` as its output
- **THEN** the `div` SHALL NOT be deferred, since its place is known, and it SHALL hold the `mode` of
  the component's place

#### Scenario: Markup placed twice runs twice
- **WHEN** `component <Twice content body: Element+ /> = { provide env.mode="a" { body } provide env.mode="b" { body } }`
  and a body renders `<Twice><i>{env.mode}</i></Twice>`
- **THEN** the output SHALL hold an `i` with `"a"` followed by an `i` with `"b"`

#### Scenario: Markup never placed never runs
- **WHEN** `component <Drop content body?: Element+ /> = { <hr /> }`,
  `environment zero: int = 0`, and a body renders `<Drop><i>{1 / env.zero}</i></Drop>`, where dividing
  by zero fails
- **THEN** rendering SHALL succeed with the `hr`
- **AND** with `Drop` rendering `{body}`, the failure SHALL be raised when the `i` is placed, at the
  division node in the body that wrote it

#### Scenario: Markup whose reads are only in a handler is not deferred
- **WHEN** a body renders `<Box><Button label="Go" onTapped=<State.Update last={env.mode} /> /></Box>`
- **THEN** the `Button` SHALL NOT be deferred, since the handler body is left out of its own read
  set, and its descriptor SHALL be built where it is written

#### Scenario: A formula override on the use is read at the place
- **WHEN** `env.space` is `4` at a place, and a body there renders
  `<Box env.gap={env.space * 2}><b>{env.gap}</b></Box>`, where `Box` places its content under
  `provide env.space=1`
- **THEN** the `b` SHALL hold `2`

#### Scenario: A component inside themed markup sees the theme
- **WHEN** `component <Icon /> = { <i>{env.surface}</i> }`, `Card` places its content under
  `provide env.surface=dark`, and a body under `surface` `light` renders
  `<Card><p class={env.surface}><Icon /></p></Card>`
- **THEN** the `p` SHALL hold `class` `dark`
- **AND** the `Icon`'s body SHALL read `dark`

#### Scenario: Markup that reads forwarded markup is deferred
- **WHEN** `component <Frame content body: Element+ /> = { <div>{provide env.mode="frame" { body }}</div> }`,
  `component <Titled content body: Heading /> = { <Frame><h2>{body.title}</h2>{body}</Frame> }`,
  where `Heading` is an external component, and a body under `provide env.mode="page"` renders
  `<Titled><Heading title={env.mode} /></Titled>`
- **THEN** the `h2` SHALL hold `"frame"`, as the `Heading` placed below it does

#### Scenario: A choice written in content reads where it is written
- **WHEN** `Card` places its content under `provide env.surface=dark`, and a component's body under
  `surface` `light` renders `<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>`
- **THEN** the output SHALL hold `LogoLight`, since the `if` runs with the `Card` use
- **AND** with `let logo = if env.surface is { dark => <LogoDark /> light => <LogoLight /> }` and
  `<Card>{logo}</Card>` in its place, the output SHALL hold `LogoLight` too

#### Scenario: A choice inside markup follows the place
- **WHEN** the same body renders `<Card><Logo /></Card>`, where
  `component <Logo /> = { if env.surface is { dark => <LogoDark /> light => <LogoLight /> } }`, or
  `<Card><span>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</span></Card>`
- **THEN** the output SHALL hold `LogoDark` in both cases

### Requirement: An operation that reads deferred markup computes it where the operation runs
A markup formula SHALL stand for one element of the type its node names. A check against a declared
type SHALL NOT run it: it SHALL count as one item, SHALL never be empty and so SHALL never take a
default, and SHALL be checked by the type its node names. An operation on a sequence (iteration,
counting, indexing, the presence operators and splicing) and a pattern that tests only the type SHALL
NOT run it. An operation that reads an element (a member read, a pattern that tests its fields, `==` and `!=`, and text) SHALL
run the formula. Every run for an operation SHALL be in the environment of that operation, with the
overrides that reached the formula on its way nearer, each time. Binding a formula to a local,
passing it as an argument or prop, returning it, putting it in a list or record and placing a
`provide` around it SHALL NOT run it.

#### Scenario: A presence check does not run markup
- **WHEN** `component <Maybe content body?: Element+ /> = { if body? { <div>{body}</div> } else { <hr /> } }`
  and a body renders `<Maybe><b>{env.mode}</b></Maybe>`
- **THEN** the output SHALL be a `div` holding the `b`, and the `b`'s body SHALL run once, at its
  place

#### Scenario: A member read runs markup where the read is
- **WHEN** `component <Titled content body: Element /> = { provide env.mode="inner" { <i>{body.title}</i> } }`
  and a body under `provide env.mode="outer"` renders `<Titled><Heading title={env.mode} /></Titled>`,
  where `Heading` is an external component
- **THEN** the `i` SHALL hold `"inner"`

### Requirement: Values written to state, actions and effects are settled
A runtime SHALL settle a value before it writes it to a component's state (a state default or an
update), emits it as an action, returns it as a host effect or passes it to an external function: every markup
formula it holds, at any depth, authored component descriptors' props included, SHALL be run in the
environment of the write, with the overrides that reached it on its way nearer and reaching what
it builds as the requirement on markup defines, and replaced by its result.

#### Scenario: Markup a handler writes to state reads the handler's environment
- **WHEN** a handler runs `<State.Update saved=<b>{env.mode}</b> />` with `mode` `"page"` in its
  environment, and the component later renders `{saved}` inside `provide env.mode="later"`
- **THEN** the `b` SHALL hold `"page"`

### Requirement: A handler in deferred markup sees the overrides where it is written
A handler made while a markup formula runs SHALL see the overrides written around it in the body
that wrote the markup: the overrides of the provides around the markup where it was built, then
those inside the markup around the handler. It SHALL NOT see the overrides around the place, nor the
stamps the markup gathered on its way there. It SHALL run against the instance whose render built the
formula, in that instance's current environment with its captured overrides inside, as a handler
that render made directly would. A handler whose node is in a component's body SHALL read that
instance's state live; one whose node is in a module-level function or value has no state to read,
and its results SHALL be routed by type as for a handler bound outside any component body, so they
are host effects, as they are today for a handler such a function makes during a render. Markup is part of the tree it
is placed in; a handler is its author's code, run later against its author's state, so it keeps its
author's overrides, as every handler does.

#### Scenario: A handler inside deferred markup
- **WHEN** a component with state `last: string` renders
  `{ provide env.mode="page" { <Box><div class={env.mode}><Button onTapped=<State.Update last={env.mode} /> /></div></Box> } }`,
  `Box` places its content under `provide env.mode="box"`, and the button is tapped
- **THEN** the `div` SHALL hold `class` `"box"`
- **AND** the component's `last` SHALL be `"page"`

#### Scenario: Two taps on a handler in deferred markup compound
- **WHEN** a component with state `taps: int = 0` renders
  `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>` and
  the button is tapped twice with no render between the taps
- **THEN** `taps` SHALL be `2`

#### Scenario: Markup placed twice makes two handlers of one owner
- **WHEN** the `Twice` component above places `<div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div>`
  twice, and each of the two buttons is tapped once
- **THEN** the builder's `taps` SHALL be `2`
