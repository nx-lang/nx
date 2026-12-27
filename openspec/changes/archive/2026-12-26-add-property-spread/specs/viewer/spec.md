## MODIFIED Requirements

### Requirement: A property with a default, or an optional one, can be left out
The element SHALL let the reader leave out a property that has a default or is optional: when the
host has set `editable` and such a property's row is selected, Delete, or Cmd+Backspace (a Mac
laptop's delete key is Backspace), SHALL remove it. Backspace alone SHALL NOT, since a reader who meant
to change the text would press it. The row's menu SHALL offer the same removal, as Reset to default
for a property with a default and as Remove for an optional one, and the element SHALL offer no
button for it that a single click would take. A row whose property is required SHALL NOT be removed. Where a spread before the row always
sets its property, required or not, the menu SHALL offer the removal as Reset to `...` and the spread's
operand, and Delete SHALL do it. After the removal the element SHALL
select the element that held the row.

#### Scenario: Resetting
- **WHEN** the row `size` of a `Drink` whose `size` defaults to `medium` is selected and the reader
  presses Delete
- **THEN** the element SHALL fire `nx-edit` removing that attribute

#### Scenario: Backspace
- **WHEN** the row `color` of a `Drink`, whose `color` is optional, is selected and the reader presses
  Backspace
- **THEN** no `nx-edit` SHALL fire

#### Scenario: A required property
- **WHEN** the row `name` of a `Drink`, whose `name` is required, is selected and the reader presses
  Delete
- **THEN** no `nx-edit` SHALL fire

#### Scenario: Back to a spread's value
- **WHEN** the reader opens the menu of `Label` in `<Tag ...saved label="New" />`, where `saved` is a `Tag.Props` and `label` is required
- **THEN** it SHALL offer Reset to `...saved`, which fires one `nx-edit` removing `label`

### Requirement: An element lists what it does not set
An element that leaves out properties its type declares SHALL show their number, as `+3`, whether it is
drawn as a row or as a property's value, at the end of its header line, taking no line of its own and moving
nothing as it shows. Its title property and its content SHALL NOT count, nor one written under a
property-list condition or match. A property that only a spread sets SHALL count. The mark SHALL show while the pointer is over the element's header or
its value's field, while the element or a property in its inspector is selected, while it has the
focus, and while its list is open; of nested element values, only the innermost under the pointer, or
around the selection, SHALL show its own.

Clicking the mark, or pressing `+` with the selection in the element, SHALL open a list of those
properties, in the resolved property order: each its label, its default beside it or else its choices
or else its type, then its doc comment's first paragraph, its choices when a default took their place,
and `Required` when it must be set. A property that a spread always sets SHALL read `from ...cardLook`, with
the spread's operand, in place of its default and of `Required`; one that a spread may set SHALL read
`or from ...cardLook` after its default, or `maybe from ...cardLook` where it has none. Typing SHALL filter the list, with the filter in sight from the
start only for a long one; Up and Down SHALL move through it, and Escape, Tab, a second click on the
mark or a press elsewhere SHALL close it.

Where the host has set `editable`, choosing a property by a click or Enter SHALL open its element's
inspector if it is closed, show the property's empty field in its place there, and open its editor on
its default. A boolean SHALL turn from its default at once, and a property only named values edit SHALL
open those. A property no editor takes SHALL fire `nx-open` with the element's key. A field left with
nothing written SHALL go away, and never while a pointer is down, so that the click that left it lands
where it was aimed. Where the host has not set `editable`, the list SHALL only read.

#### Scenario: What a Card can take
- **WHEN** a Card declares `padding:int = 8`, `tone:Tone = quiet` and `imageURL?:string`, writes none
  of them, and the reader points at it and clicks `+3`
- **THEN** the list SHALL read `Padding` beside `8`, `Tone` beside `quiet` with `quiet · loud` under it,
  and `Image URL` beside `string`

#### Scenario: Adding a property
- **WHEN** the reader chooses `Padding`, types `12` and presses Enter
- **THEN** one `nx-edit` SHALL fire adding `padding` with `12` to the Card, and the mark SHALL read
  `+2` once the host's tree writes it

#### Scenario: Thinking better of it
- **WHEN** the reader chooses `Image URL` and presses Escape, or clicks another row
- **THEN** its field SHALL go, no `nx-edit` SHALL fire, and the row clicked SHALL be selected

#### Scenario: Reading only
- **WHEN** the host has not set `editable` and the reader opens the list and clicks `Padding`
- **THEN** the list SHALL stay open and nothing SHALL be added

#### Scenario: Overriding a spread's value
- **WHEN** the reader opens the list of `<Tag ...saved />`, where `saved` is a `Tag.Props`, chooses `Label`, types `New` and presses Enter
- **THEN** `Label` SHALL have read `from ...saved`, and one `nx-edit` SHALL fire adding `label` with `New`

## ADDED Requirements

### Requirement: A spread reads as one line among an element's properties
An element's inspector SHALL show a spread as a line of its own, in its place among the properties, as `...`
and its operand in the style of a reference, inside a fragment as a fragment's properties are shown. Where
the host has set `editable`, its menu SHALL offer to remove it, unless the element would then lack a
required property.

#### Scenario: A shared look
- **WHEN** a reader opens `<Box ...cardLook padding=24 />`
- **THEN** the inspector SHALL show `...cardLook`, then `Padding` with 24

#### Scenario: A spread that is needed
- **WHEN** the reader opens the menu of `...saved` in `<Tag ...saved />`, where only the spread sets the required `label`
- **THEN** it SHALL NOT offer to remove the spread
