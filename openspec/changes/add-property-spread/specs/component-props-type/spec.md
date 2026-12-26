## ADDED Requirements

### Requirement: `props` holds the enclosing component's props
In the body of a component `T`, in its state fields' initial values and in its handlers, `props` SHALL be a
value of type `T.Props` that holds the component's current props, inherited ones included. In the body of an
element function `F`, it SHALL be a value of type `F.Props`. It SHALL be usable as any record is: read by
field, passed to a function, compared, or changed with `with`. Reading `props.name` SHALL read that prop and
nothing else, and SHALL give the prop where a loop variable or a state field hides its name. A prop's default SHALL NOT read
`props`. A paren-style function SHALL NOT have it.

In a component with a body and in an element function, a prop, a state field and a loop variable SHALL NOT be
named `props`; each SHALL fail with `reserved-name`, an inherited prop at the `extends` clause. An external
component, whose state has no body to go with it, and an abstract one SHALL NOT have the value or the
restriction. In a body, `props` SHALL mean the component's props and hide
a module's declaration of that name.

#### Scenario: Reading a prop
- **WHEN** a file contains `component <Tag label: string /> = { <Text text={props.label} /> }` and `<Tag label="New" />`
- **THEN** the text SHALL be `New`

#### Scenario: Passing all of them
- **WHEN** a file contains `let titleFor(p: Tag.Props): string = { p.label }` and the body of `Tag` holds `<Text text={titleFor(props)} />`
- **THEN** the text SHALL be the tag's label

#### Scenario: In an element function
- **WHEN** a file contains `let <Badge label: string tone: string = "neutral" /> = <Text text={props.tone} />` and `<Badge label="1" />`
- **THEN** the text SHALL be `neutral`

#### Scenario: A prop named props
- **WHEN** a file contains `component <Tag props: string /> = { <Text text={props} /> }`
- **THEN** checking SHALL fail with `reserved-name` at the prop

#### Scenario: A generic component
- **WHEN** the body of `component <List TItem: type items: TItem+ /> = { <Rows items={props.items} /> }` is checked
- **THEN** `props` SHALL be a `<List.Props TItem=TItem />`, and `props.items` a `TItem+`

#### Scenario: In a prop's default
- **WHEN** a file contains `component <Tag label: string title: string = {props.label} /> = { <Text text={title} /> }`
- **THEN** checking SHALL report that a prop's default can't read `props`

### Requirement: The update record of a component's props stands on its own
A module SHALL be able to use `T.Props.Update` without using `T.Props` elsewhere, whether `T` is concrete,
abstract, external, or imported.

#### Scenario: Only the update record is used
- **WHEN** a module contains only `external component <Text fontSize: int = 1 />` and `let root() = <Text.Props.Update fontSize=3 />`
- **THEN** it SHALL compile, and `root()` SHALL be a `Text.Props.Update` that holds only `fontSize`
