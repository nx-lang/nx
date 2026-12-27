## MODIFIED Requirements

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
