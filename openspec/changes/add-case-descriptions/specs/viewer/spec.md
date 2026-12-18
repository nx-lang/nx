## ADDED Requirements

### Requirement: A case reads as its bare name
A bare case of a union that is a whole value SHALL read as its bare name, as written, however source
qualifies it, in the reading's prose font and value color, with no chip. Its hover card SHALL keep
its written name and its doc comment.

#### Scenario: A qualified case
- **WHEN** `kind=ChatIdentityKind.person` reads in an inspector
- **THEN** its value SHALL read `person`

### Requirement: A case's description follows it on a property's line
On a property's line in an inspector, the description its union's resolved visualizer gives a case SHALL
follow the case, quieter, on the same line, cut short with an ellipsis where the line ends. A case
with no description, and a case on a line, in a summary or in a folded value, SHALL read no description. Choosing
another case SHALL show that case's description.

#### Scenario: A description after a case
- **WHEN** `kind` holds `person` and its union's visualizer gives `person` the description `round mark`
- **THEN** `Kind` SHALL read `person` and, quieter, `round mark`

### Requirement: A case's popover lists each case with its description
A case's popover SHALL list the union's cases that hold no properties, one to a row, each case's name
in the prose font and, quieter under it, the description its union's visualizer gives it, or else its doc
comment's first paragraph. With five cases or fewer, the filter SHALL be out of sight until something
is typed, and still take it, so typing filters and shows what was typed; Up, Down and Enter SHALL
still move and choose.

#### Scenario: Two cases with descriptions
- **WHEN** the reader opens `kind`'s popover, where `business` has the description `rounded square mark` and `person` the description `round mark`
- **THEN** it SHALL list `business` over `rounded square mark` and `person` over `round mark`, `person` marked, and no filter in sight

## MODIFIED Requirements

### Requirement: Editor hints choose and shape a value's editor
The element SHALL edit a value as its property's resolved editor hints, from the tree's visualizer
values, say:

- a number's field, arrows and scrubbing SHALL stay within `min` and `max` and step by `step`,
  Shift by ten steps, and a typed number outside them SHALL stay in the field with a description saying the
  bound, such as `At most 64`, and SHALL NOT be committed; `editor=field` asks for the number field,
  which every number has;
- a case SHALL list the union's cases in its popover whatever its hints say; `editor=dropdown` asks
  for that list;
- a string with `multiline` SHALL edit in a field that holds line breaks, where Enter makes a line
  break and Ctrl or Cmd+Enter commits;
- a field whose property has a `placeholder` SHALL show it, quieter, while the field is empty, and
  SHALL NOT write it.

A number or a string whose hints give `choices` SHALL offer them in a list under its field, Paper-style:
each choice reading its label, and its value after it, quieter, in a second column; a choice with no
label reads its value alone, in one column when none has a label. When the property has a default, a
row of its own above the choices, set off by a rule, SHALL read `Default` and the default. The choice
equal to the current value SHALL be marked. While the field is open, a chevron past it SHALL show
that the list is there, and so SHALL one past the value while its property is selected; a click on it, or Alt+Down, SHALL open the list (a
click on the selected property's chevron opening the field with it), and so SHALL typing, the list
then holding the choices whose label or value holds what was typed. While the list is closed, Up and
Down SHALL step a number; while it is open, they SHALL move through it, from the current value's row
when no row is active yet, Enter SHALL choose the active
row, and Escape SHALL close the list before the field. Choosing a choice SHALL commit its value as
the field would: a value the field would refuse SHALL stay in the field, the list closed, with the
field's description. Choosing the default's row SHALL leave the attribute out, as the row's Reset to
default does, or, on a dimmed row, add nothing. The field SHALL stay typeable: the choices suggest
and never restrict, and any entry the field takes SHALL commit.

A
case's chevron SHALL show inside its field, as the choices chevron does, and a click on it SHALL open the case's popover, as a click on
the value does, or close it when open.

In any string field, Shift+Enter SHALL make a line break. A string literal written over several lines
SHALL edit in a field that holds line breaks; one written with an escape other than `\"` and `\\`
SHALL still fire `nx-open`.

#### Scenario: Picking a labeled choice
- **WHEN** the reader opens `size=16`, hinted with the choices `12` labeled `sm`, `16` labeled `base`
  and `20` labeled `lg`, where `size` defaults to `16`, opens the list and chooses `lg`
- **THEN** the list SHALL have shown a `Default 16` row above `sm 12`, `base 16` and `lg 20`, `base`
  marked, and the element SHALL fire `nx-edit` setting the number `20`

#### Scenario: Back to the default from the list
- **WHEN** the reader opens the list of the written `size=20` above and chooses its `Default 16` row
- **THEN** the element SHALL fire `nx-edit` removing the attribute

#### Scenario: Typing past the choices
- **WHEN** the reader types `17` in that field and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `17`

#### Scenario: Stepping with the keyboard
- **WHEN** the reader focuses the field of `padding=8` and presses Up, and then Shift+Up
- **THEN** the element SHALL fire `nx-edit` setting the number `9`, and then the number `19`

#### Scenario: A case's chevron
- **WHEN** the reader opens the inspector of `<Drink code="SPC" size=large />`, selects the field of
  `size=large` and clicks the chevron past its value
- **THEN** the chevron SHALL sit inside the field, covering nothing, SHALL stay shown, and the popover
  of `Size`'s cases SHALL open

#### Scenario: A refused choice
- **WHEN** the reader opens a number hinted `max=10` with the choices `5` and `99`, and chooses `99`
- **THEN** no `nx-edit` SHALL fire, and the field SHALL stay open holding `99` with the description
  `At most 10`

#### Scenario: Out of range
- **WHEN** the reader types `80` in the field of a number hinted `max=64` and presses Enter
- **THEN** no `nx-edit` SHALL fire and a description beside the field SHALL read `At most 64`

#### Scenario: A line break in a string
- **WHEN** the reader edits `description="Ask for oat milk"`, with no hints, and presses Shift+Enter after
  `Ask` and then Enter
- **THEN** the element SHALL fire `nx-edit` setting a string holding a line break after `Ask`
