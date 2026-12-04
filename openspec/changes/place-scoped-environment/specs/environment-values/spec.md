## MODIFIED Requirements

### Requirement: A component's body sees the environment where its use is placed
A component's body SHALL run in the environment of the place where its use ends up in the
rendered output: the overrides around the use in the body that renders it, inside those around
that body's own use, and so on up to the root. Overrides written around a use where it is built
SHALL apply as well, and they SHALL be nearer than those around the place where another body puts
it. An expression SHALL see the overrides written around it in its body, except an expression inside
placed content that is a content formula, which SHALL see the environment of the place where the
content is placed, as the placed-content requirement defines. A function, a `let` value and a
default SHALL have no environment of their own: each SHALL read in the environment of the call or
read that evaluates it.

#### Scenario: Content a caller builds sees the override where it is placed
- **WHEN** `Page` renders `<Card><Label /></Card>`, `Card` renders its content inside
  `<div env.colorMode=dark>`, and `Label`'s body reads `env.colorMode`, whose default is `light`
- **THEN** `Label` SHALL read `dark`

#### Scenario: An element a caller writes in content sees the override where it is placed
- **WHEN** a module declares `environment mode: string = "light"`,
  `component <Box content body: Element+ /> = { <div>{provide env.mode="box" { body }}</div> }`,
  and `let page() = { provide env.mode="page" { <Box><b>{env.mode}</b></Box> } }`
- **THEN** the `b` in `page()`'s rendered output SHALL hold `"box"`

#### Scenario: An override written on the use wins over one where it is placed
- **WHEN** `Page` renders `<Card><Label env.colorMode=light /></Card>` and `Card` renders its
  content inside `<div env.colorMode=dark>`
- **THEN** `Label` SHALL read `light`

#### Scenario: A function reads where it is called
- **WHEN** a module declares `let label() = { env.locale }` and a body renders
  `<Text value={provide env.locale="fr-FR" { label() }} />`
- **THEN** the `Text`'s `value` SHALL be `"fr-FR"`

## ADDED Requirements

### Requirement: Content a component use carries is computed where it is placed
Placed content SHALL be, for a use of an authored component (a component declared with a body), each
item written between its tags, whichever prop it binds to, and the value of each attribute of the
use that is bound to an element-typed prop: a prop whose declared type, with its occurrence removed,
is `Element`, an element, a component, or a type the type checker accepts where `Element` is
expected. An item SHALL be one written child (an element, a text run, a braced expression, a `for`
or an `if`) or one such attribute value. A placed-content item SHALL be a *content formula* when its
construction read set is not empty, and SHALL be computed where it is written otherwise. The
construction read set SHALL be the static read set that makes an override a formula, following
`env.` reads, the functions and values they name, the defaults of the values they read, calls whose
callee is known only at run time and component uses whose prop defaults can read, leaving out, at
any depth, the bodies of action handlers, override values and bundle entries that are formulas, and
nested items that are content formulas. A content formula SHALL capture the locals it reads where it
is written, and SHALL be run in the environment of the place where it ends up in the output: the
overrides around it in the body that places it, inside the environment of that body's instance, with
the overrides inside the content nearest. It SHALL be run each time it is placed, and SHALL NOT be
run when it is never placed or used. A failure its run raises SHALL be raised where it is run, at
the node in the body that wrote it. The content of external components and plain elements, the
arguments of functions, element-style function calls included, props that are not element-typed,
records and lists passed as props even when they hold elements, and values computed before they are
passed SHALL NOT be placed content, and SHALL be computed where they are written.

#### Scenario: A design-system component themes slotted text
- **WHEN** a module declares `type Surface = light | dark`, `environment surface: Surface = light`,
  `component <Card content body: Element+ /> = { <section>{provide env.surface=dark { body }}</section> }`
  and a body renders `<Card><p class={if env.surface is { dark => "on-dark" light => "on-light" }}>Saved</p></Card>`
- **THEN** the `p` SHALL hold `class` `"on-dark"`

#### Scenario: An element-typed prop is placed content
- **WHEN** `component <Panel header: Element content body: Element+ /> = { provide env.mode="panel" { <div>{header}{body}</div> } }`
  and a body renders `<Panel header=<h1>{env.mode}</h1>><p>{env.mode}</p></Panel>` under
  `provide env.mode="page"`
- **THEN** both the `h1` and the `p` SHALL hold `"panel"`

#### Scenario: A data prop is computed where it is written
- **WHEN** `type Tab = { title: string body: Element }`, `component <Tabs tabs: Tab+ /> = { provide env.mode="tabs" { for tab in tabs { tab.body } } }`,
  and a body renders `<Tabs tabs={<Tab title="a" body=<b>{env.mode}</b> />} />` under
  `provide env.mode="page"`
- **THEN** the `b` SHALL hold `"page"`

#### Scenario: A value computed earlier keeps its value
- **WHEN** a body declares `let x = <b>{env.mode}</b>` under `provide env.mode="page"` and renders
  `<Box>{x}</Box>`, where `Box` places its content under `provide env.mode="box"`
- **THEN** the `b` SHALL hold `"page"`

#### Scenario: A function argument is computed where it is written
- **WHEN** a module declares `let wrap(inner: Element) = { provide env.mode="wrap" { <div>{inner}</div> } }`
  and a body renders `wrap(<b>{env.mode}</b>)` under `provide env.mode="page"`
- **THEN** the `b` SHALL hold `"page"`

#### Scenario: Content placed twice runs twice
- **WHEN** `component <Twice content body: Element+ /> = { provide env.mode="a" { body } provide env.mode="b" { body } }`
  and a body renders `<Twice><i>{env.mode}</i></Twice>`
- **THEN** the output SHALL hold an `i` with `"a"` followed by an `i` with `"b"`

#### Scenario: Content never placed never runs
- **WHEN** `component <Drop content body?: Element+ /> = { <hr /> }` and a body renders
  `<Drop><i>{1 / (env.zero)}</i></Drop>`, where `env.zero` is `0` and dividing by it fails
- **THEN** rendering SHALL succeed with the `hr`
- **AND** with `Drop` rendering `{body}`, the failure SHALL be raised when the content is placed,
  at the division node in the body that wrote it

#### Scenario: Content that reads no environment is computed where it is written
- **WHEN** a body renders `<Box><Button label="Go" onTapped=<State.Update last={env.mode} /> /></Box>`
- **THEN** the content SHALL NOT be a content formula, since the handler body is left out of the
  construction read set, and the `Button` descriptor SHALL be built where it is written

#### Scenario: A component use's content reaches a formula override on the use
- **WHEN** `env.space` is `4` at a place, and a body there renders
  `<Box env.gap={env.space * 2}><b>{env.gap}</b></Box>`, where `Box` places its content under
  `provide env.space=1`
- **THEN** the `b` SHALL hold `2`

### Requirement: An operation that needs placed content computes it where it runs
A content formula SHALL be, to every operation that needs its value, the value its run gives in the
environment of that operation, with the overrides that reached it on the way nearer: a member read,
`is` and `if … is`, the presence operators, iteration, text and concatenation, arithmetic, `==` and
`!=`, and a check against a type. It SHALL be run at each such operation. Binding it to a local,
passing it as an argument or prop, returning it, putting it in a list or record and placing a
`provide` around it SHALL NOT run it.

#### Scenario: Iteration computes children at the `for`
- **WHEN** `component <List content items: Element+ /> = { <ul>{provide env.mode="list" { for item in items { <li>{item}</li> } }}</ul> }`
  and a body renders `<List><span>{env.mode}</span></List>`
- **THEN** the `span` SHALL hold `"list"`

#### Scenario: A provide on a wrapper after the `for` does not reach an item
- **WHEN** the same `List` writes `for item in items { <li env.mode="li">{item}</li> }` with no
  provide around the `for`, and its place sets `mode` to `"page"`
- **THEN** the `span` SHALL hold `"page"`

#### Scenario: A presence check computes the content
- **WHEN** `component <Maybe content body?: Element+ /> = { if body? { <div>{body}</div> } else { <hr /> } }`
  and a body renders `<Maybe>{if env.show { <b /> }}</Maybe>` with `show` `false` at the place
- **THEN** the output SHALL be the `hr`

### Requirement: A handler in placed content sees the overrides where it is written
A handler made while a content formula runs SHALL see the overrides written around it in the body
that wrote the content: the overrides of the provides around the content where it was built, then
those inside the content around the handler. It SHALL NOT see the overrides around the place, nor
the stamps the content gathered on its way there. It SHALL run against the instance whose body built
the content. Content is part of the tree it is placed in; a handler is its author's code, run later
against its author's state, so it keeps its author's overrides, as every handler does.

#### Scenario: A handler in content that reads the environment
- **WHEN** a component with state `last: string` renders
  `{ provide env.mode="page" { <Box><b>{env.mode}</b><Button onTapped=<State.Update last={env.mode} /> /></Box> } }`,
  `Box` places its content under `provide env.mode="box"`, and the button is tapped
- **THEN** the `b` SHALL hold `"box"`
- **AND** the component's `last` SHALL be `"page"`
