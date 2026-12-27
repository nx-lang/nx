# function-values Specification

## Purpose

Define a function name as a value: its type, where it may be bound, how a function-typed value is
invoked, and the canonical record a runtime renders for one, so that a template can be passed to a
host or an authored component and called there.
## Requirements
### Requirement: A visible function name is a value of its function type
In expression position, an identifier that names a visible function — an element function or a
paren function, declared in the same file, a same-library peer, or an imported library — SHALL
evaluate to a value of that function's type: its parameters, in declared order, with their names,
types and `content` marking, and its declared or inferred result type. A lexical binding of the
same name SHALL shadow the function, as it shadows any top-level name. A function value SHALL
capture nothing: it refers to the declaration alone, so two function values SHALL be equal exactly
when both name the same declaration, in every runtime and under every comparison the language
shares — `==`, match patterns and `diff`.

#### Scenario: A function is bound to a function-typed property
- **WHEN** a file contains `abstract external component <DrawnNode /> type Contact = { name:string } external component <SkiaLayout TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: DrawnNode /> let <ContactRow Item:Contact Index:int />: DrawnNode = <DrawnNode /> let contacts:Contact* = {} let v = <SkiaLayout TItem=Contact ItemsSource={contacts} ItemTemplate={ContactRow} />`
- **THEN** analysis SHALL accept `v`
- **AND** evaluation SHALL produce a `SkiaLayout` record whose `ItemTemplate` field is the function
  value for `ContactRow`

#### Scenario: A function is forwarded through an authored component
- **WHEN** a file contains `abstract external component <DrawnNode /> type Contact = { name:string } type RowTemplate = <function Item:Contact Index:int />: DrawnNode external component <SkiaLayout TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: DrawnNode /> component <Section extends DrawnNode Items:Contact* Row:RowTemplate /> = { <SkiaLayout TItem=Contact ItemsSource={Items} ItemTemplate={Row} /> } let <ContactRow Item:Contact Index:int />: DrawnNode = <DrawnNode /> let s = <Section Items={} Row={ContactRow} />`
- **THEN** analysis SHALL accept both the component body and `s`

#### Scenario: A paren function is a value too
- **WHEN** a file contains `let double(n:int): int = {n * 2} let f: <function n:int />: int = {double}`
- **THEN** analysis SHALL accept `f`

#### Scenario: Function values compare by the declaration they name
- **WHEN** a file contains `let <A Item:object />: string = "a" let <B Item:object />: string = "b" let f: <function Item:object />: string = {A} let g: <function Item:object />: string = {A} let h: <function Item:object />: string = {B} let same() = {f == g} let other() = {f == h}`
- **THEN** evaluating `same` SHALL produce `true` and `other` SHALL produce `false` in every runtime

#### Scenario: A function bound where a non-function is expected is a mismatch
- **WHEN** a file contains `let <Row Item:object />: string = "x" let s:string = {Row}`
- **THEN** analysis SHALL reject `s` as a mismatch between `<function Item:object />: string` and
  `string`

#### Scenario: An undefined name is still undefined
- **WHEN** a file contains `let v = {NoSuchFunction}`
- **THEN** analysis SHALL report `NoSuchFunction` as undefined

#### Scenario: A lexical binding shadows a function of the same name
- **WHEN** a file contains `let <Row Item:object />: string = "x" let pick(Row:string): string = {Row}`
- **THEN** analysis SHALL resolve `Row` in the body of `pick` to the parameter

### Requirement: A function-typed value is invocable as an element
A value of a function type SHALL be invocable as an element when it is a binding — a parameter, a
component prop, or a `let`, local or top-level — `<Name Prop={v} ... />`, or a dotted path: a field,
`<theme.button … />`, or an environment value, `<env.buttonTemplate … />`. Arguments SHALL bind to the
type's parameters by name and body content to its content parameter, and a tag that is such a binding or
path SHALL be that call rather than a lookup of a declared element. The checker SHALL require every
parameter of the type, SHALL reject an argument the type does not declare, and SHALL give the call the
type's result type. At run time the arguments SHALL reach the function by name: a parameter the function
does not declare SHALL be dropped, and a parameter it declares SHALL always be present, because the type
supplied it. A paren-style call on such a binding or path, or on any other function-typed value,
`Name(a, b)` or `theme.button(a, b)`, SHALL be rejected with a diagnostic that shows the element form,
because arguments by position would depend on the order of parameters the value's own declaration does not
share. Where the callee is neither a name nor a dotted path, `(a ?? b)(3)`, the diagnostic SHALL suggest
passing it to a function that has a parameter of its type. A declared function called by its name, with or without an import alias, `double(4)` or
`ui.sub(5, 2)`, SHALL stay a call by position.

Where a tag is a value, it SHALL have the type that the same words have as an expression, narrowing
included. A tag whose value is a function type that can be empty SHALL be rejected, with a message that
suggests a presence test. This SHALL hold where a declaration has the same name too, as
the call of a function that can't be empty does. A dotted tag that is not a function-typed value SHALL be
the declaration that it names, if there is one: through an import alias, a union case, or an update, state
or props record, `env.Update` included. That SHALL hold even where a value has the alias's name. Any other
dotted tag SHALL be rejected where a leading part of it names a value, `theme`, `ui.theme` or `env`: with
the type of the value where the whole path has one, and otherwise with the error that the path gives as an
expression. It SHALL NOT become an element with that name. A tag that reads a value SHALL count as a read
of it wherever reads matter: the order in which types are inferred, captured variables, environment reads
and the warning for unused props.

#### Scenario: A function-typed prop is invoked as an element
- **WHEN** a file contains `abstract external component <DrawnNode /> type Contact = { name:string } component <Section extends DrawnNode Item:Contact Row:<function Item:Contact Index:int />: DrawnNode /> = { <Row Item={Item} Index=0 /> } let <ContactRow Item:Contact Index:int />: DrawnNode = <DrawnNode /> let s = <Section Item=<Contact name="a" /> Row={ContactRow} />`
- **THEN** analysis SHALL accept the body of `Section`, resolving the tag `Row` to the prop
- **AND** evaluating `s` SHALL render what `ContactRow` renders for that item

#### Scenario: A function-typed parameter of a paren function is invoked as an element
- **WHEN** a file contains `let invoke(f: <function n:int />: int, n:int): int = <f n={n} /> let double(n:int): int = {n * 2} let v = {invoke(double, 4)}`
- **THEN** analysis SHALL accept `v` at type `int`
- **AND** evaluation SHALL produce `8`

#### Scenario: A top-level `let` of function type is invoked as an element
- **WHEN** a file contains `external component <Box Label?:string /> let <Wrap Item:object />: string = "w" let F: <function Item:object />: string = {Wrap} let root() = <Box Label=<F Item="x" /> />`
- **THEN** analysis SHALL accept the call, resolving the tag `F` to the declaration
- **AND** evaluating `root` SHALL produce `<Box Label="w" />` in every runtime

#### Scenario: A paren-style call on a function-typed value is rejected
- **WHEN** a file contains `let invoke(f: <function n:int />: int, n:int): int = {f(n)}`
- **THEN** analysis SHALL reject the call `f(n)`
- **AND** the diagnostic SHALL show `<f n=... />` as the form to use

#### Scenario: A missing argument is reported against the type
- **WHEN** a file contains `component <Section Row:<function Item:object Index:int />: string /> = { <Row Item="a" /> }`
- **THEN** analysis SHALL reject the call
- **AND** the diagnostic SHALL say `Row` requires `Index`

#### Scenario: An argument the type does not declare is reported
- **WHEN** a file contains `component <Section Row:<function Item:object />: string /> = { <Row Item="a" Extra=1 /> }`
- **THEN** analysis SHALL reject `Extra` as a property `Row` does not have

#### Scenario: The function ignores a parameter the type supplied
- **WHEN** a file contains `type Contact = { name:string } component <Section Item:Contact Row:<function Item:Contact Index:int />: string /> = { <Row Item={Item} Index=3 /> } let <Compact Item:Contact />: string = {Item.name} let s = <Section Item=<Contact name="a" /> Row={Compact} />`
- **THEN** evaluating `s` SHALL produce `"a"`, with `Index` dropped

#### Scenario: A non-function binding is not a tag
- **WHEN** a file contains `external component <Label /> component <Section Label:string /> = { <Label /> }`
- **THEN** analysis SHALL resolve the tag `Label` to the declared component, not to the `string` prop

#### Scenario: A function in a field is invoked as an element
- **WHEN** a file contains `type Theme = { button: <function label: string />: Element }`, `let <Plain label: string />: Element = <b>{label}</b>` and `let draw(theme: Theme): Element = <theme.button label="Save" />`
- **THEN** `draw(<Theme button={Plain} />)` SHALL be `<b>Save</b>` in both runtimes, in a session as well
- **AND** `<theme.button />` SHALL be reported because `label` is missing

#### Scenario: A template from the environment
- **WHEN** a file declares `environment buttonTemplate: ButtonTemplate = {Plain}`, a component draws `<env.buttonTemplate ...props />`, and a caller overrides `env.buttonTemplate` around it
- **THEN** the component SHALL draw with the override

#### Scenario: A template that is untyped and declared later
- **WHEN** a function's body holds `<look.button label="Save" />`, and `let look = <Theme button={Plain} />` is declared below it
- **THEN** the tag SHALL be the call

#### Scenario: A template that can be empty
- **WHEN** a component declares `template?: ButtonTemplate` and draws `<template label="Save" />`
- **THEN** analysis SHALL reject the tag, and SHALL accept `if template? { <template label="Save" /> }`
- **AND** the same SHALL hold for a field, `<theme.button label="Save" />` and `if theme.button? { … }`

#### Scenario: A field that is not a function
- **WHEN** a tag is written `<theme.name />` and `name` is a `string`
- **THEN** analysis SHALL reject it, saying that `theme.name` is a `string` and can't be used as a tag

#### Scenario: A value behind an import alias
- **WHEN** a file imports a module `as ui` that exports the value `theme`, and writes `<ui.theme.name />` and `<ui.theme.nope />`
- **THEN** the first SHALL be rejected as `<theme.name />` is, and the second because `ui.theme` has no `nope`

#### Scenario: A value with the name of an alias
- **WHEN** a component has a prop `ui: Theme` with no `Button`, and the file imports a module that exports a component `Button` with `as ui`
- **THEN** `<ui.Button />` in its body SHALL be the imported component

#### Scenario: An import alias
- **WHEN** a file contains `import "./ui.nx" as ui` and `<ui.Button />`, where `ui.nx` exports a component `Button`
- **THEN** the tag SHALL be that component

#### Scenario: A field called by position
- **WHEN** a file writes `theme.button("Save")` and `theme.make()`
- **THEN** analysis SHALL reject both calls and show `<theme.button label=... />` and `<theme.make />`
- **AND** `ui.sub(5, 2)`, where `ui` is an import alias and `sub` a declared function, SHALL be accepted

### Requirement: A function value renders as a Function record
Where a runtime renders a function value into canonical output — a rendered element or component
record, a function result, a serialized value — it SHALL render a record with `$type`
`"Function"`, `module` set to the identity of the module that declares the function, and `name` set
to the function's declared name. Both the Rust and TypeScript runtimes SHALL render the same
record for the same program. A host that supplies a `Function` record where a function-typed
value is expected SHALL have it resolved to the declaration it names, and one that names no
function declaration in the linked program SHALL be refused with a diagnostic.

#### Scenario: A function-typed field renders as a Function record
- **WHEN** the module `app/main.nx` declares `let <ContactRow Item:object Index:int />: string = "r"` and `external component <List ItemTemplate:(<function Item:object Index:int />: string)? /> let root() = <List ItemTemplate={ContactRow} />`
- **AND** `root` is evaluated by either runtime
- **THEN** the `ItemTemplate` field of the result SHALL be `{ "$type": "Function", "module": "app/main.nx", "name": "ContactRow" }`

#### Scenario: A Function record that names nothing is refused
- **WHEN** a host supplies `{ "$type": "Function", "module": "app/main.nx", "name": "Missing" }`
  where a function-typed value is expected
- **THEN** the runtime SHALL refuse it with a diagnostic naming `Missing`

