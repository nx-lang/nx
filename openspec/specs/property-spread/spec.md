# property-spread Specification

## Purpose
How a property list spreads a record's fields as properties, how `...props` passes a component's props on to an
element, and which value wins where a spread and a written property set the same one.
## Requirements
### Requirement: A spread is an entry of a property list
A property list SHALL accept a spread, `...` followed by an operand, wherever it accepts a property,
inside conditional fragments included. The operand SHALL be a name or a dotted path, one that starts with
`env` or `props` included, written bare, or any expression in braces. Any other bare operand SHALL be a
syntax error whose message shows the operand in braces. A spread SHALL be accepted on an element of any kind
that takes properties: a component, a function, a record, an update record, a union case and an element with
no declaration.

#### Scenario: A bare name and a path
- **WHEN** a file contains `<Box ...cardLook padding=24 />`, `<Box ...theme.card />` and `<Box ...env.cardLook />`
- **THEN** each SHALL parse, the first with a spread of `cardLook` followed by the property `padding`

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

### Requirement: `...props` passes on the props that the element has
The spread `...props`, in a component or an element function, SHALL set each property of the element that has
the name of one of the enclosing declaration's props, inherited ones included, to the value of that prop.
Props that the element has no property for SHALL NOT be passed and SHALL NOT be reported at the spread. A
prop SHALL be passed even where a loop variable or a state field hides its name. It SHALL be checked and
converted as a record's field is, and not checked when a later entry always sets the property. A prop with the name
of one of the element's handlers, emitted actions and type parameters SHALL NOT be passed. A spread that
passes nothing because no name matches SHALL be an error. On an element with no declaration, every prop
SHALL be passed. This applies only to the bare operand `props`: `...{props with { … }}` is a spread of a
record, and `...{props}` SHALL be an error whose message shows `...props`.

#### Scenario: Passing on inherited props
- **WHEN** a file contains `abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />`, `external component <Text extends UIElement text: string />`, `external component <Box extends UIElement content child?: UIElement />`, `component <Tag extends UIElement label: string /> = { <Box ...props><Text text={label} /></Box> }` and `<Tag label="New" grow=2 />`
- **THEN** the `Box` that the tag draws SHALL have `grow=2` and `opacity=1`, and no `label`
- **AND** the result SHALL equal that of `<Box opacity={opacity} grow={grow}>`

#### Scenario: Own props with the same name
- **WHEN** `component <Button extends UIElement label: string enabled: boolean = true />` holds `<Pressable ...props />`, and `Pressable` extends `UIElement` and declares `enabled: boolean = true`
- **THEN** the pressable's `enabled` SHALL be the button's

#### Scenario: Changing what is passed
- **WHEN** `Field` and `Button` both declare `label: string`, and `Field`'s body holds `<Button ...props label="Clear" />`
- **THEN** the button's `label` SHALL be `Clear`

#### Scenario: A prop of another type
- **WHEN** `Card` declares `size: CardSize`, a union, and its body holds `<Text ...props text="Hi" />`, where `Text` declares `size: float64 = 14`
- **THEN** checking SHALL report at the spread that `size` expects a `float64`
- **AND** `<Text ...props text="Hi" size=20 />` SHALL be accepted

#### Scenario: A loop variable with a prop's name
- **WHEN** a component that inherits `opacity` holds `for opacity in levels { <Box ...props /> }`
- **THEN** each box SHALL have the component's `opacity`, not the loop's

#### Scenario: Nothing to pass
- **WHEN** no prop of the component is a property of `Divider`, and its body holds `<Divider ...props />`
- **THEN** checking SHALL report that `...props` passes nothing to `Divider`

### Requirement: A spread of a record sets the property of each field
An operand other than the bare `props` whose type is a record, a derived props or state record included, SHALL
set the property named by each field of that type to the field's value, an empty optional field included. A
field SHALL be checked, and its value converted, as a property written with a value of its type would be. A
field that a later entry always sets SHALL NOT be checked against the property's type. A field that the
element's declaration has no property for, or that has the name of one of its handlers, SHALL be reported, in
one diagnostic that names every such field. An operand of any other type SHALL be reported with its type.
The type of an operand declared without one SHALL be the type that `type-inference` gives it, wherever it is
declared. An operand whose type is still not known when the module has been checked, unless an error has been
reported for it already, in this module or another, SHALL be reported as one, with what would give it a
type; one that names a type SHALL be reported as a type.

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

#### Scenario: A field that is converted
- **WHEN** `look` is a record with `padding: int` 3, `opacity: int` 1 and `level: int` 0, and `<Box ...look />` is written where `Box` declares `padding: Length`, whose implicit case is `px { value: float64 }`, `opacity: float64` and `level: int where >= 1`
- **THEN** `padding` SHALL be `<Length.px value=3.0 />` and `opacity` 1.0, as when each is written as a property
- **AND** `level` SHALL fail its constraint, as when it is written as a property

#### Scenario: A field with a handler's name
- **WHEN** `Editor` emits `Saved`, `Look` has a field `onSaved`, and a file contains `<Editor ...look />` with `look: Look`
- **THEN** checking SHALL report `onSaved` as a field that a spread can't set

#### Scenario: Not a record
- **WHEN** a file contains `<Box ...title />` where `title` is a `string`
- **THEN** checking SHALL report that a spread needs a record and that `title` is a `string`

#### Scenario: An operand declared without a type
- **WHEN** another module has `export let cardLook = <Box.Props.Update padding=16 />` and a file contains `<Box ...cardLook />`
- **THEN** the box SHALL have `padding` 16, as it does with `export let cardLook: Box.Props.Update = …`
- **AND** the same SHALL hold for a `let` declared below the one that spreads it, and for `...{look()}` with a function `look` that has no result type

#### Scenario: An operand with an error
- **WHEN** another module has `export let cardLook = {nope}`, with no `nope`, and a file contains `<Box ...cardLook />`
- **THEN** only the undefined name SHALL be reported

#### Scenario: An operand that is a type
- **WHEN** a file contains `<Box ...Look />` and `Look` is a type
- **THEN** checking SHALL report that a spread needs a value and that `Look` is a type

### Requirement: A spread of an update record sets only the fields it holds
An operand whose type is an update record SHALL set the property of each field present in the value and
leave the others as they are without it: to an earlier entry, or to the element's default. A field that the
update record can clear SHALL be checked as a value that may be empty, and when it is present and empty it
SHALL set the property to empty, over an earlier entry too, or be present and empty in a target that is an
update record. An operand of an optional type, `T?`, SHALL set nothing when it is empty. An update record or
optional operand SHALL NOT count as supplying a required property.

#### Scenario: A shared look
- **WHEN** a file contains `let cardLook = <Box.Props.Update padding=16 cornerRadius=8 />` and `<Box ...cardLook cornerRadius=0 />`
- **THEN** the box SHALL have `padding` 16 and `cornerRadius` 0, and its other properties SHALL have their defaults

#### Scenario: Over an earlier property
- **WHEN** a file contains `<Box padding=8 ...changes />` with `changes: Box.Props.Update`
- **THEN** `padding` SHALL be the value in `changes` when it holds one, and 8 when it doesn't

#### Scenario: Clearing an optional property
- **WHEN** `Box` declares `note?: string` and a file contains `<Box note="a" ...changes />`
- **THEN** `note` SHALL be empty when `changes` is `<Box.Props.Update note={} />`, and `"a"` when `changes` holds no `note`

#### Scenario: Into another update record
- **WHEN** `User` declares `email?: string` and a file contains `<User.Update ...changes name="Ann" />` with `changes` being `<User.Update email={} />`
- **THEN** the result SHALL hold `name` and an empty `email`, as `merge` gives

#### Scenario: A property that can't be empty
- **WHEN** `A.Update` can clear `note`, `B` declares `note: string = "d"`, and a file contains `<B ...changes />` with `changes: A.Update`
- **THEN** checking SHALL report that `note` may be empty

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
it. An element's body SHALL win over a spread that sets its content property.

#### Scenario: A property after a spread
- **WHEN** a component's body holds `<Pressable ...props opacity={opacity * 0.5} />` and the caller writes `opacity=0.8`
- **THEN** the pressable's `opacity` SHALL be 0.4

#### Scenario: A property that can never count
- **WHEN** a component that inherits `opacity` holds `<Pressable opacity=0.5 ...props />`
- **THEN** checking SHALL reject `opacity=0.5`, saying that `...props` always sets it

#### Scenario: A later fragment
- **WHEN** a file contains `<Box ...look if wide { padding=24 } />` and `look` always sets `padding`
- **THEN** `padding` SHALL be 24 when `wide` is true and `look`'s otherwise

#### Scenario: A spread in a fragment after a property
- **WHEN** a file contains `<Box padding=8 if wide { ...look } />` and `look` always sets `padding`
- **THEN** checking SHALL accept it, and `padding` SHALL be `look`'s when `wide` is true and 8 otherwise

#### Scenario: Two spreads
- **WHEN** a file contains `<Box ...base ...changes />`, a props record and an update record
- **THEN** each property SHALL be that of `changes` where it holds one, and that of `base` otherwise

### Requirement: A spread's operand is evaluated once
An operand in braces, or a path that starts with `env`, SHALL be evaluated once for each time the element is
made, before the element's properties, and only when the spread applies. It SHALL see the `env.` attributes
of its element, as a property's value does.

#### Scenario: On its path only
- **WHEN** a file contains `<Box if raised { ...{lookFor(10 / n)} } />`, `raised` is false and `n` is 0
- **THEN** the box SHALL be made once, with no error

#### Scenario: An empty operand
- **WHEN** a file contains `<Box padding=8 ...{maybeLook()} />` and `maybeLook()` is empty
- **THEN** there SHALL be one box, with `padding` 8

#### Scenario: Beside an environment override
- **WHEN** a file contains `<Box env.size=5 ...{lookFor(env.size)} />`
- **THEN** `lookFor` SHALL be called with 5

### Requirement: An inherited prop that a component never uses is a warning
A component with a body that inherits props SHALL get the warning `unused-inherited-prop` when some of
them go nowhere. A prop is used when the component's declaration reads it by name or as `props.name`, when
it uses `props` as a whole value, which uses every prop, or when a `...props` is on an element that has a
property for it, whether or not a later entry replaces it there. The element's body content is not such an
entry: an inherited content prop that the body replaces SHALL NOT count as used. Reading a loop variable
or a state field of the same name is not a use. There SHALL be one warning for a component, at its
`extends` clause, that names those props. It SHALL suggest `...props`, except for a content prop that a body
replaces after `...props`, of which it SHALL say that. An abstract component, an external component and a
component's own props SHALL NOT be warned about.

#### Scenario: Props that go nowhere
- **WHEN** a component extends `UIElement`, whose props are `opacity`, `grow` and `key`, and its body reads only `grow`
- **THEN** checking SHALL succeed with one warning that names `opacity` and `key` and suggests `...props`

#### Scenario: Passed on
- **WHEN** the body holds `...props` on an element that extends `UIElement`
- **THEN** there SHALL be no such warning

#### Scenario: Skipped by the spread
- **WHEN** a component extends `LayoutElement`, which adds `columnSpan` to `UIElement`, and its body's only use of its inherited props is `...props` on an element that extends `UIElement` only
- **THEN** the warning SHALL name `columnSpan`

#### Scenario: Replaced on purpose
- **WHEN** a component inherits `transition` and its body holds `<Popup ...props transition=fade />`, where `Popup` has a `transition`
- **THEN** there SHALL be no warning for `transition`

#### Scenario: Content replaced by the body
- **WHEN** a component inherits the content prop `child` and its body holds `<Box ...props><Header /></Box>`, whose content prop is `child`
- **THEN** the warning SHALL name `child` and say that the content of `<Box>` replaces it

### Requirement: A spread means the same in every engine
A program with spreads SHALL give the same results in both IR runtimes, in a session and in generated code.
It SHALL need no IR feature that a program with conditional fragments does not need. In a session, a change
to one field of a spread record SHALL update only the property it sets, and SHALL NOT make again an element
or a component that another entry of the list holds.

#### Scenario: The same image
- **WHEN** a component's `...props` is replaced with `opacity={opacity} grow={grow}`, the two props that the element has, in the order the component's props are declared
- **THEN** the two programs SHALL have the same IR apart from source positions

#### Scenario: A change in a session
- **WHEN** a session shows `<Tag ...props />` in a component whose caller changes `grow` from 1 to 2
- **THEN** the batch SHALL set `grow` on the element that the tag draws, and nothing else on it

