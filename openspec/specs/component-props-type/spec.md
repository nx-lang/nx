# component-props-type Specification

## Purpose
Defines `T.Props`, the derived record that holds a component's props, with its own
`T.Props.Property` and `T.Props.Update`. Visualizer declarations for a component bind `Target` to it, so
their property names are the component's props.
## Requirements
### Requirement: Every component has a derived props record
For every component `T`, concrete, abstract or external, the system SHALL make a derived record
named `T.Props` available without any declaration by the author. `T.Props` SHALL have one field per
prop of `T`, inherited props first and each list in declaration order, each with its declared type,
its optional mark and its `content` modifier, and SHALL carry no field defaults, so a `T.Props`
literal SHALL give every field that is not optional. `T.Props` SHALL have no field for a type
parameter, a state field or an emitted action; a generic component's `T.Props` SHALL declare the
component's type parameters, as a generic record's `R.Update` declares the record's. `T.Props` SHALL be a plain record in every other
respect: it SHALL have its own derived `T.Props.Update` and `T.Props.Property`, SHALL be accepted by
the update intrinsics as a record, SHALL be visible and importable wherever `T` is, and SHALL NOT be
abstract, an action record, or usable as the base of an `extends` clause. An element-style function
`F` (`let <F … /> = …`) SHALL have a derived `F.Props` by the same rules, one field per property in
declaration order, so a visualizer can name its properties; a paren-style function SHALL NOT. No
other declaration SHALL have a derived `Props`, so `T.Props.Props`, `T.State.Props`,
`T.Update.Props` and `R.Props` for a record `R` SHALL be rejected as unknown types.

#### Scenario: Props record has the props and not the state
- **WHEN** a file contains `component <Counter step:int = 1 label?:string /> = { state { count:int = 0 } <Label text={count} /> }` and `let p = <Counter.Props step=2 />`
- **THEN** type checking SHALL accept `Counter.Props` as a record with fields `step:int` and `label?:string`
- **AND** type checking SHALL reject `<Counter.Props step=2 count=1 />` because `count` is a state field, not a prop

#### Scenario: Props record carries no defaults
- **WHEN** a file contains `component <Counter step:int = 1 /> = { <Label /> }` and `let p = <Counter.Props />`
- **THEN** type checking SHALL reject the literal because `step` is required in `Counter.Props`

#### Scenario: Inherited props come first
- **WHEN** a file contains `abstract component <Question label:string help?:string />` and `component <SingleChoice extends Question allowsOther:boolean = false /> = { <Panel /> }` and `let keys: SingleChoice.Props.Property+ = { SingleChoice.Props.Property.label SingleChoice.Props.Property.allowsOther }`
- **THEN** type checking SHALL accept the binding
- **AND** the cases of `SingleChoice.Props.Property` SHALL be ordered `label`, `help`, `allowsOther`

#### Scenario: Props record has its own update record and property union
- **WHEN** a file contains `component <Card title:string subtitle?:string /> = { <Panel /> }` and `let patch = <Card.Props.Update title="New" />` and `let k: Card.Props.Property = {Card.Props.Property.subtitle}`
- **THEN** type checking SHALL accept both bindings
- **AND** evaluating `{apply(<Card.Props title="Old" />, patch)}` SHALL produce a `Card.Props` whose `title` is `New`

#### Scenario: A component with no props has an empty props record
- **WHEN** a file contains `component <Divider /> = { <Line /> }` and `let p = <Divider.Props />`
- **THEN** type checking SHALL accept the binding

#### Scenario: An external component has a props record
- **WHEN** a file contains `external component <SearchBox placeholder?:string /> = { state { query:string } }` and `let p = <SearchBox.Props placeholder="Search" />`
- **THEN** type checking SHALL accept `SearchBox.Props` as a record with the single field `placeholder?:string`

#### Scenario: A generic component's props record keeps its type parameters
- **WHEN** a file contains `component <List TItem:type items:TItem+ /> = { <Panel /> }` and `let p:<List.Props TItem=int/> = <List.Props TItem=int items={ 1 2 } />`
- **THEN** type checking SHALL accept the binding
- **AND** `List.Props.Property` SHALL have the single case `items`

#### Scenario: Only a component has a derived props record
- **WHEN** a file contains `type User = { name:string }` and `component <Card /> = { <Panel /> }` and `let a: User.Props = <User.Props />` and `let b: Card.Props.Props = <Card.Props.Props />`
- **THEN** type checking SHALL reject `User.Props` and `Card.Props.Props` as unknown types

#### Scenario: A props record of an imported component is available through the import
- **WHEN** library `ui` exports `component <Card title:string /> = { <Panel /> }` and a module imports `Card` from it and contains `let p = <Card.Props title="Hi" />`
- **THEN** type checking SHALL accept the reference without the library exporting anything named `Card.Props`

#### Scenario: An element function has a props record
- **WHEN** a file contains `let <Badge label:string tone:string = "neutral" /> = <Label text={label} />` and `let k: Badge.Props.Property = {Badge.Props.Property.tone}`
- **THEN** type checking SHALL accept the binding
- **AND** the cases of `Badge.Props.Property` SHALL be ordered `label`, `tone`

#### Scenario: A paren-style function has none
- **WHEN** a file contains `let double(x:int) = x * 2` and `let p: double.Props = <double.Props x=1 />`
- **THEN** type checking SHALL reject `double.Props` as an unknown type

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
