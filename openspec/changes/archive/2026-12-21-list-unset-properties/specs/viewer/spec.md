## ADDED Requirements

### Requirement: An item's menu ends its header line
The menu mark of a list's item that has a header, wherever it is written, SHALL end that header inside
the row's highlight, in the column the buttons of rows and element values end in, however deep the
item is and whether it is open or folded. A folded item's line too long for its room SHALL be cut
before the mark, and an open one's SHALL wrap before it, whether or not the mark shows, so that
nothing moves as it does. The column SHALL follow the pane's width as it changes.

#### Scenario: Rows of every kind
- **WHEN** a flow's `presentation` field, one of its questions and one of a question's one-line choices
  are selected in turn
- **THEN** each `⋯` SHALL stand in the same column

#### Scenario: A long question
- **WHEN** a folded question's line is longer than the pane and the reader selects it
- **THEN** its text SHALL be cut before its `⋯`, and the `⋯` SHALL stand inside the highlight, under
  the `⋯` of the question above it

### Requirement: An element lists what it does not set
An element, drawn as a row or as a property's value, that leaves out properties its type declares
SHALL show their number, as `+3`, at the end of its header line, taking no line of its own and moving
nothing as it shows. Its title property and its content SHALL NOT count, nor one written under a
property-list condition or match. The mark SHALL show while the pointer is over the element's header or
its value's field, while the element or a property in its inspector is selected, while it has the
focus, and while its list is open; of nested element values, only the innermost under the pointer, or
around the selection, SHALL show its own.

Clicking the mark, or pressing `+` with the selection in the element, SHALL open a list of those
properties, in the resolved property order: each its label, its default beside it or else its choices
or else its type, then its doc comment's first paragraph, its choices when a default took their place,
and `Required` when it must be set. Typing SHALL filter the list, with the filter in sight from the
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

## MODIFIED Requirements

### Requirement: A selection is a unit of the reading
A click SHALL select the unit it falls in: an element read as a group, by its header or the room
beside its rows; a row of a group; an element read as a line; an element written as its tags that
starts a line; or a block written as it is, such as an `if`. The little room between two lines SHALL
belong to the nearer one, for a click and for the pointer, so a pointer that crosses it goes from one
line's highlight and buttons to the next's and never to what holds them. When the host has set `editable`, a
click on an editable value SHALL instead open its editor and leave the selection as it was. Outside every unit, a click SHALL select the
smallest node under it, and a drag that selects text SHALL select nothing. Selecting SHALL fire
`nx-select` with the node's key, role and range, and tell a screen reader what was selected. The host
SHALL be able to select a node by key through `selection` without the event; a key the tree does not
hold SHALL clear the selection. The up and down arrow keys SHALL select the previous and next unit, the
left arrow the unit that holds the selected one, and the right arrow the first one it holds. A
selection that is not itself a unit, such as a node the host selects inside a row, SHALL move from the
unit that holds it, or, outside every unit, to the nearest unit after or before it. The
selected unit and the one under the pointer SHALL be drawn as rows behind the text, from just before
the unit's start to near the reading's right edge, or, for an element inside a line, as a property's
value, to just past its end, a selected group's first line stronger than the rest of it, in colors a host sets through `--nx-viewer-selection`, `--nx-viewer-selection-inactive` and
`--nx-viewer-hover`.

#### Scenario: Selecting a line
- **WHEN** a reader clicks a word of an element on one line that is not an editable value
- **THEN** the element SHALL be selected and `nx-select` SHALL carry its key

#### Scenario: Selecting from the host
- **WHEN** the host sets `selection` to a node's key
- **THEN** that node SHALL be selected and no `nx-select` SHALL fire

#### Scenario: Walking the tree
- **WHEN** a group is selected and the reader presses the right arrow, the down arrow and the left
  arrow
- **THEN** the selection SHALL move to the group's first item, to its second, and back to the group

#### Scenario: Arrows from inside a row
- **WHEN** the host selects the string `"z"` in a group's row `note` and the reader presses the left
  arrow
- **THEN** the selection SHALL move to the row `note`, and from `"z"` the down arrow SHALL select the
  unit after that row

#### Scenario: From an origin to a node
- **WHEN** a value's origin names a byte range
- **THEN** `nodeAtSpan` SHALL give the node with exactly that range, an element where several share it

#### Scenario: Crossing from one question to the next
- **WHEN** the pointer moves straight down a list of folded questions with a little room between them
- **THEN** each question SHALL be highlighted in turn and the flow that holds them SHALL NOT be, and a
  click in that room SHALL select the question highlighted

### Requirement: A selected row has a menu
When the host has set `editable`, a written row SHALL show a quiet `⋯` at the end of its first line, inside
its highlight, in one column with every other row's however deep it is, while the pointer is over it or
on the way to it along the highlight, and while it is selected; the boxes of an inspector's fields SHALL
all end at one place before that column, at every depth; of rows inside one another, only the
innermost under the pointer SHALL show its own. A value too long for its room SHALL wrap before that
column, and what changes the value, as its choices and its named values, SHALL stay just past it. Opening it SHALL list Reset to default for a property with a
default, followed, quieter, by the default as the reading draws it when it is a short literal, Remove
for an optional one, and Show in Source for every row; Reset and Remove SHALL fire
`nx-edit` removing the attribute, as Delete does, and Show in Source SHALL fire `nx-open` with the
row's value. The menu SHALL open over the reading, move nothing, and close on Escape, a choice or a
click elsewhere. Dimmed rows SHALL have no menu. A property written on a line SHALL have the same
menu: a click on its name or its `=` SHALL select the property, drawn just around it, and while it
is selected its `⋯` SHALL show right after it, taking room in the line, and Delete SHALL remove it as it removes a row.

#### Scenario: Resetting from the menu
- **WHEN** the reader opens the menu of the row `size=large` of a `Drink` whose `size` defaults to
  `medium` and chooses Reset to default
- **THEN** the item SHALL have read `Reset to default` and `medium`, and the element SHALL fire
  `nx-edit` removing that attribute

#### Scenario: Removing a property written on a line
- **WHEN** a `Drink` reads on one line with the optional `color="#6f4e37"`, and the reader clicks
  `color` and opens the `⋯` shown after it
- **THEN** the menu SHALL list Remove and Show in Source, and Remove SHALL fire `nx-edit` removing
  that attribute

#### Scenario: Clicking a label selects
- **WHEN** the reader clicks the label of `size=16` without dragging
- **THEN** the property SHALL be selected and its field SHALL take focus, and Up SHALL make it `17`

### Requirement: A selected item has a menu
A selected item that moves or can be deleted SHALL show a quiet `⋯` at the end of its first line, in
the column a written row has it, or, where it shares its line with others, right after it, whose menu lists Move up when the item moves and an item stands before it, Move
down when it moves and one stands after it, Delete when it can be deleted, and Show in Source, which
fires `nx-open` with the item's key; the first three SHALL fire the same `nx-edit` as Alt+Up, Alt+Down
and Delete. The menu SHALL open from the context-menu key and Shift+F10 too, and look and close as a
row's menu does.

#### Scenario: The first item's menu
- **WHEN** the reader opens the `⋯` menu of the first of three steps
- **THEN** it SHALL list Move down, Delete and Show in Source, and no Move up

### Requirement: The inspector shows properties as labeled fields
An inspector SHALL show, as a field, each property its element writes and its title property
whether written or not, one to a line, in the resolved property order, and the property being added
from the list of what the element does not set, while it is. A field SHALL show the property's resolved label on the
left and its value on the right; a field SHALL show no icon; the labels SHALL share a
column as wide as the longest, up to about 40% of the inspector, and a longer label SHALL wrap. A
value over several lines, as a list of elements, SHALL read under its label, a step in; an unfolded
element value's fields SHALL start under its property's label, a step in, and its menu SHALL stay
on its label's line. An element value's menu, open or folded, SHALL end that line inside the row's
highlight, in one column however deep the value is, and SHALL NOT show while the pointer is over an
element value inside it, unless its property is selected. A boolean SHALL read as a checkbox beside its label. A property the element does
not write, where it shows, SHALL show as an empty value with a dashed outline and its default, if any, as a quiet
placeholder, else, for text, "Add" and its label, as `Add description`; setting it SHALL write it,
and a menu on a written property SHALL offer Reset to default or Remove as the row menu does today.
The inspector SHALL have no group headings. No label or field SHALL carry a browser tooltip; a
label's hover card SHALL give the property's name as written in source. The `title` and `id`
properties SHALL read in the inspector as fields too.

#### Scenario: Star's inspector
- **WHEN** Star's visualizer lists `cx` and `cy` with the labels `Center X` and `Center Y`, then
  `outerRadius`, `innerRadius` and `pointCount`, and Star writes all five but no `stroke`
- **THEN** the inspector SHALL show `Center X` beside `150` and `Center Y` beside `55` first, then the
  three labels with no icons, and nothing for the properties Star does not write

#### Scenario: Unset properties hide again
- **WHEN** the reader chooses a property from the list of what a Card does not set, writes nothing and
  selects another row, then the Card again
- **THEN** its inspector SHALL show only what the Card writes and its title

#### Scenario: A list of elements under its label
- **WHEN** a Page writes `actions={ <Button label="Export" /> <Button label="Invite" /> }` and the
  reader opens Page's inspector
- **THEN** `Actions` SHALL read on its own line, with the two Buttons under it, a step in

### Requirement: Rows and inspectors are keyboard accessible
Rows SHALL be tree items with their selection and expansion exposed; Up and Down SHALL move between
rows, Left and Right fold as today, and Enter SHALL close and reopen the selected row's inspector.
Tab SHALL move from a row to its mark of what it does not set, then its pin, where it has them, and then
into its open inspector's fields. The pin SHALL be a button with
an element-specific name and a pressed state, reachable without hover and with a visible focus ring.
Arrow keys in a field SHALL NOT move between rows. Closing an inspector that holds focus SHALL move
focus to its row. Opening, closing and pinning SHALL be announced briefly.

#### Scenario: Keyboard comparison
- **WHEN** a keyboard user selects Star, tabs past its `+N` to its pin, presses Space and moves down to Circle
- **THEN** both inspectors SHALL be open and the pin SHALL report pressed

### Requirement: Editor hints choose and shape a value's editor
The element SHALL edit a value as its property's resolved editor hints, from the tree's visualizer
values, say:

- a number's field, arrows and scrubbing SHALL stay within `min` and `max` and step by `step`,
  Shift by ten steps, and a typed number outside them SHALL stay in the field with a note saying the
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
field's note. Choosing the default's row SHALL leave the attribute out, as the row's Reset to
default does, or, for an unset property, add nothing. The field SHALL stay typeable: the choices suggest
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
- **THEN** no `nx-edit` SHALL fire, and the field SHALL stay open holding `99` with the note
  `At most 10`

#### Scenario: Out of range
- **WHEN** the reader types `80` in the field of a number hinted `max=64` and presses Enter
- **THEN** no `nx-edit` SHALL fire and a note beside the field SHALL read `At most 64`

#### Scenario: A line break in a string
- **WHEN** the reader edits `note="Ask for oat milk"`, with no hints, and presses Shift+Enter after
  `Ask` and then Enter
- **THEN** the element SHALL fire `nx-edit` setting a string holding a line break after `Ask`

### Requirement: Choosing a named value writes its name
Choosing a named value SHALL fire `nx-edit` setting the property's value to the name, as a `name`
value of the source-edits capability, when the property is written, and adding the property with
that value when it is unset; choosing the row of the current value SHALL fire nothing. Choosing the
`Default` row SHALL leave the attribute out, as the row's Reset to default does, or, on an unset
property, add nothing. The field SHALL then read the name as a token, muted as stale, until the host
sets a newer tree.

A click on a token value SHALL open the named-values popover of its property when the property
offers named values, and SHALL otherwise select the property as a click on a value it cannot edit
does. Replace with value in a token's menu SHALL open the property's own editor (its number or text
field, its color's parts or popover, or its case popover) holding the token's preview, as if the
value were written so; committing it SHALL fire `nx-edit` setting that value over the token, and
cancelling SHALL leave the token. A token without a preview, or with one the property's editor does
not take, SHALL NOT offer Replace with value; for a color, the color-tooling capability decides,
offering it only for a color inside sRGB.

#### Scenario: Binding a padding to a token
- **WHEN** the reader opens the popover of `padding=8` and chooses `env.space.md`
- **THEN** the element SHALL fire `nx-edit` setting the name `env.space.md`, and the field SHALL
  read the token `{env.space.md}`

#### Scenario: Adding an unset property as a token
- **WHEN** a Card does not write `background`, typed `Color`, and the reader chooses
  `Background` from the list of what it does not set, then `env.color.surface` from its popover
- **THEN** the element SHALL fire `nx-edit` adding `background` with the name `env.color.surface`

#### Scenario: Swapping one token for another
- **WHEN** a Card writes `background={env.color.surface}` and the reader clicks the token
- **THEN** the popover SHALL open with `env.color.surface` marked, and choosing
  `env.color.surfaceMuted` SHALL fire `nx-edit` setting that name

#### Scenario: A wide color token keeps its name
- **WHEN** a Card writes `fill={standardPalette.green500}`, whose preview is outside sRGB, and the reader opens the token's menu
- **THEN** the menu SHALL offer Go to where it applies and Show in Source, and no Replace with value

#### Scenario: Back to a plain number
- **WHEN** a Card writes `padding={env.space.md}`, whose preview is `12`, and the reader chooses
  Replace with value in the token's menu, types `14` and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `14`

### Requirement: References and nested values read by what they name
A value source writes in braces SHALL keep them, in the quiet color of an `if`'s braces and with the
spaces inside them dropped, so that it reads as computed; a literal SHALL read without them. A
property whose value is a name, as the source-edits capability defines it (a reference to a
top-level `let`, a parameter or a state field, a member chain on one, or an `env.` read such as
`{env.color.accent}`), SHALL read as a token with that name in its braces; when
the `let` is written as a literal color, or as an element whose visualizer formats one property as a
color, or when the tree's suggestion with that name has a color preview, the token SHALL show that
color's swatch before its braces. The token's menu SHALL offer Go to and the name, as Go to `blue`,
when the name starts from a declaration of this document, selecting the value it names; Replace
with value, as "Choosing a named value writes its name" says, when the host has set `editable`; and
Show in Source. A property whose value is an element SHALL read as its header line, as "An element value reads on
one header line" says, and SHALL open into a nested group of that element's fields, edited the same
way. A short element value SHALL instead read its set properties on its field's line, each its label
and its value, edited and scrubbed there as an inspector's fields are, wrapping under the first where
the line runs out: one that holds only properties, one to four of them, each one simple value on one
line (a number, a boolean, a color, a bare case, a reference, a string of at most 24 characters, or another expression written in at most 26).
Its visualizer's `inline` SHALL decide instead when it is set: `true` reads any such value of one-line
properties on its line, `false` never does. One holding content SHALL NOT. A sole property, or the title, SHALL read without its
label. Its kind SHALL read as "A kind reads only what the property's type leaves open" says. Its chevron
SHALL unfold it into the nested group. An action value, a component's `State.Update` included, SHALL show the action icon. Any other expression SHALL read as written, code-styled, and open in Source.

#### Scenario: A shared paint
- **WHEN** Star writes `fill={blue}` and `let blue: Paint = <Paint.color color=#2563eb/>`
- **THEN** Star's `Fill` field SHALL read a `#2563eb` swatch and the token `{blue}`, and its `⋯`
  menu's Go to `blue` SHALL select `blue`'s value

#### Scenario: An expression keeps its braces
- **WHEN** a Box writes `w={1 + 2}` and `label="plain"`
- **THEN** its `W` field SHALL read `{1 + 2}`, its braces quiet and its tokens in their code colors,
  and its `Label` field SHALL read `plain`

#### Scenario: A short element value on its field's line
- **WHEN** Drawing writes `viewBox=<Rect x=0 y=0 width=400 height=240/>` and
  `background=<Paint.color color=#ffffff/>`
- **THEN** View box SHALL read `X 0  Y 0  Width 400  Height 240`, with no `Rect`, and Background
  SHALL read `color` and the color, and dragging the `Width` label SHALL scrub `width` in that Rect

#### Scenario: A nested element value
- **WHEN** Drawing writes `viewBox=<Rect x=0 y=0 width=400 height=240/>` and the reader unfolds it
- **THEN** a nested group SHALL show the Rect's fields, and changing its width SHALL edit `width` in
  that Rect

#### Scenario: An environment token
- **WHEN** a Card writes `background={env.color.surface}`, and the tree carries the suggestion
  `env.color.surface` with a color preview
- **THEN** Card's `Background` field SHALL read that color's swatch and the token
  `{env.color.surface}`
