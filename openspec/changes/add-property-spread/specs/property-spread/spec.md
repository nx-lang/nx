## ADDED Requirements

### Requirement: A spread is an entry of a property list
A property list SHALL accept a spread, `...` followed by an operand, wherever it accepts a property,
inside conditional fragments included. The operand SHALL be a name or a dotted path, written bare, or any
expression in braces. Any other bare operand SHALL be a syntax error whose message shows the operand in
braces. A spread SHALL be accepted on an element of any kind that takes properties: a component, an
element function, a record, an update record, a union case and an element with no declaration.

#### Scenario: A bare name and a path
- **WHEN** a file contains `<Box ...cardLook padding=24 />` and `<Box ...theme.card />`
- **THEN** both SHALL parse, the first with a spread of `cardLook` followed by the property `padding`

#### Scenario: A longer expression
- **WHEN** a file contains `<Box ...{lookFor(size)} />`
- **THEN** it SHALL parse as a spread of the call
- **AND** `<Box ...lookFor(size) />` SHALL be a syntax error whose message shows `...{lookFor(size)}`

#### Scenario: In a fragment
- **WHEN** a file contains `<Box if raised { ...cardLook } else { padding=0 } />`
- **THEN** the spread SHALL set its properties only when `raised` is true

#### Scenario: The function type is unchanged
- **WHEN** a file contains `type View = <function ... />: object`
- **THEN** it SHALL still parse as a function type with unspecified parameters

### Requirement: A spread of a base passes on the props that came from it
A spread SHALL accept, as a bare operand, the name of an abstract component that the enclosing component
extends, directly or through other bases. For each prop of that base, its own inherited ones included, it
SHALL set the property of that name to the component's value of the prop. A qualified name, as in `...UI.UIElement`,
SHALL work where `extends` accepts it. The spread SHALL be reported when the name is that of a component
that the enclosing component does not extend, or when it stands outside a component. When a value in scope
has the same name as the base, the spread SHALL be reported as ambiguous. Emitted actions and type
parameters SHALL NOT be passed on.

#### Scenario: Passing on a base
- **WHEN** a file contains `abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />`, `external component <Box extends UIElement content child?: UIElement />`, `component <Tag extends UIElement label: string /> = { <Box ...UIElement><p>{label}</p></Box> }` and `<Tag label="New" grow=2 />`
- **THEN** the `Box` that the tag draws SHALL have `grow=2` and `opacity=1`
- **AND** the result SHALL equal that of `<Box opacity={opacity} grow={grow}>`

#### Scenario: Part of a chain
- **WHEN** `Field extends LayoutElement`, `LayoutElement extends UIElement`, and `Field`'s body holds `<TextLine ...UIElement />`, whose element extends `UIElement` only
- **THEN** the spread SHALL set `UIElement`'s props and none that `LayoutElement` adds

#### Scenario: Not a base
- **WHEN** a component that does not extend `Container` holds `<Box ...Container />`
- **THEN** checking SHALL report that the component does not extend `Container`

#### Scenario: A value of the same name
- **WHEN** a component extends `Look`, declares a prop named `Look`, and holds `<Box ...Look />`
- **THEN** checking SHALL report that `Look` is both a base and a value

### Requirement: A spread of a record sets the property of each field
An operand whose type is a record, a derived props or state record included, SHALL set the property named
by each field of that type to the field's value, an empty optional field included. A field SHALL be checked
as the property written with its value would be. A field that the element's declaration has no property for
SHALL be reported, in one diagnostic that names every such field. The operand SHALL be evaluated at most
once, and only on the paths where the spread applies. An operand of any other type SHALL be reported with
its type.

#### Scenario: Data to an element
- **WHEN** a file contains `type Person = { name: string age: int }`, `component <PersonRow name: string age: int selected: boolean = false /> = { <p>{name}</p> }` and `for person in people { <PersonRow ...person /> }`
- **THEN** each row SHALL have its person's `name` and `age`, and `selected` SHALL be false

#### Scenario: Building one record from another
- **WHEN** a file contains `type User = { name: string }`, `type Admin = { name: string level: int }` and `<Admin ...user level=3 />`
- **THEN** the result SHALL be an `Admin` with the user's name and level 3

#### Scenario: Fields without a property
- **WHEN** `PersonRow` has no `age` and no `email`, `Person` has both, and a file contains `<PersonRow ...person />`
- **THEN** checking SHALL report one error that names `age` and `email`

#### Scenario: A field of the wrong type
- **WHEN** `Person.age` is a `string` and `PersonRow.age` an `int`
- **THEN** checking SHALL report the mismatch at the spread, naming `age`

#### Scenario: Not a record
- **WHEN** a file contains `<Box ...title />` where `title` is a `string`
- **THEN** checking SHALL report that a spread needs a record and that `title` is a `string`

### Requirement: A spread of an update record sets only the fields it holds
An operand whose type is an update record SHALL set the property of each field present in the value and
leave the others as they are without it: to an earlier entry, or to the element's default. A present empty
field SHALL clear the property, over an earlier entry too. An operand of an optional type, `T?`, SHALL set
nothing when it is empty. An update record or optional operand SHALL NOT count as supplying a required
property.

#### Scenario: A shared look
- **WHEN** a file contains `let cardLook = <Box.Props.Update padding=16 cornerRadius=8 />` and `<Box ...cardLook cornerRadius=0 />`
- **THEN** the box SHALL have `padding` 16 and `cornerRadius` 0, and its other properties SHALL have their defaults

#### Scenario: Over an earlier property
- **WHEN** a file contains `<Box padding=8 ...changes />` with `changes: Box.Props.Update`
- **THEN** `padding` SHALL be the value in `changes` when it holds one, and 8 when it doesn't

#### Scenario: Clearing an optional property
- **WHEN** `Box` declares `note?: string` and a file contains `<Box note="a" ...changes />`
- **THEN** `note` SHALL be empty when `changes` is `<Box.Props.Update note={} />`, and `"a"` when `changes` holds no `note`

#### Scenario: An optional operand
- **WHEN** a component declares `look?: Box.Props.Update`, holds `<Box padding=8 ...look />`, and is used without `look`
- **THEN** the box SHALL have `padding` 8

#### Scenario: A required property
- **WHEN** `TextEditor` requires `label` and a file contains `<TextEditor ...input />` with `input: TextEditor.Props.Update`
- **THEN** checking SHALL report that `label` is missing
- **AND** `<TextEditor label="Search" ...input />` SHALL be accepted

### Requirement: The later entry wins where a spread takes part
Where a spread and another entry can set one property on the same path, the later one SHALL win, whether the
other is a property, a fragment's property or another spread. Two written properties SHALL still be
rejected as duplicates. A written property followed on every path that reaches it by spreads that always
set it SHALL be rejected, with a message that names the spread and suggests writing the property after
it. An element's body SHALL count as the last entry for its content property.

#### Scenario: A property after a spread
- **WHEN** a component's body holds `<Pressable ...UIElement opacity={opacity * 0.5} />` and the caller writes `opacity=0.8`
- **THEN** the pressable's `opacity` SHALL be 0.4

#### Scenario: A property that can never count
- **WHEN** a component's body holds `<Pressable opacity=0.5 ...UIElement />`
- **THEN** checking SHALL reject `opacity=0.5`, saying that `...UIElement` always sets it

#### Scenario: A later fragment
- **WHEN** a file contains `<Box ...look if wide { padding=24 } />` and `look` always sets `padding`
- **THEN** `padding` SHALL be 24 when `wide` is true and `look`'s otherwise

#### Scenario: Two spreads
- **WHEN** a file contains `<Box ...base ...changes />`, a props record and an update record
- **THEN** each property SHALL be that of `changes` where it holds one, and that of `base` otherwise

#### Scenario: Body content
- **WHEN** a file contains `<Card ...saved>New</Card>` and `saved: Card.Props` has a content field
- **THEN** the card's content SHALL be `New`

### Requirement: An inherited prop that a component never uses is a warning
A component with a body that inherits props SHALL get the warning `unused-inherited-prop` when some of them
are read nowhere in its declaration, by name or through a spread. There SHALL be one warning for a
component, at its `extends` clause, that names those props and suggests a spread of the closest base that has
all of them. An abstract component, an external component and a component's own props SHALL NOT be warned
about.

#### Scenario: Props that go nowhere
- **WHEN** a component extends `UIElement`, whose props are `opacity`, `grow` and `key`, and its body reads only `grow`
- **THEN** checking SHALL succeed with one warning that names `opacity` and `key` and suggests `...UIElement`

#### Scenario: Passed on
- **WHEN** the body holds `...UIElement` on any element
- **THEN** there SHALL be no such warning

### Requirement: A spread means the same in every engine
A program written with spreads SHALL give the same results, in both IR runtimes, in a session and in
generated code, as the program with each spread written out as properties and conditional fragments. It SHALL
need no IR feature that the written-out program does not need. In a session, a change to one field of a
spread record SHALL update the property it sets.

#### Scenario: The same image
- **WHEN** a component's `...UIElement` is replaced with `opacity={opacity} grow={grow}`, in the base's order
- **THEN** the two programs SHALL have the same IR apart from source positions

#### Scenario: A change in a session
- **WHEN** a session shows `<Tag ...UIElement />` in a component whose caller changes `grow` from 1 to 2
- **THEN** the batch SHALL set `grow` on the element that the tag draws, and nothing else on it
