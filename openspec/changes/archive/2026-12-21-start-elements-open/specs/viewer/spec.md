## ADDED Requirements

### Requirement: Elements start open
Until the host or the reader folds anything, an element SHALL start open, its properties showing, but
for one whose resolved visualizer says `collapsed=true`, one whose line shows all it sets, and an item of
another element's content, which SHALL start as one line unless its visualizer says `collapsed=false`.

#### Scenario: A page opens on what it says
- **WHEN** a document writes a `Page` with a `Theme` of six properties, and neither kind has a visualizer
- **THEN** the Page's properties SHALL show, and the Theme's under its label

#### Scenario: An item says it starts open
- **WHEN** a Panel's content holds a Card whose visualizer says `collapsed=false`
- **THEN** the Card's inspector SHALL be open with nothing selected

### Requirement: An added element starts as its kind does
Once the reader has folded anything, an element a newer tree adds SHALL start by the same rules, the viewer
firing `nx-fold`; a viewer's first tree SHALL fold exactly what `folded` holds. Each later tree
is an edit of the last, so a host SHALL give each document a viewer of its own.

#### Scenario: A new question
- **WHEN** the reader has opened every question and a newer tree adds one of a collapsed kind
- **THEN** the new question SHALL be folded and the others open

#### Scenario: A host that clears the tree for each update
- **WHEN** a host clears `tree`, hands back the folds last reported, and sets a tree with a question added
- **THEN** the new question SHALL be folded

### Requirement: A value whose line shows all it sets starts folded
An element value in an inspector SHALL start folded when it sets nothing, or when its line reads all it
sets, as "References and nested values read by what they name" says; so SHALL a row that would start open, whose
line SHALL then read its properties the same way. The count SHALL NOT depend on the pane's width.
`expandAll` SHALL leave these folded.

#### Scenario: A short value and a longer one
- **WHEN** a Box writes `x=<Size a=1 b=2 c=3 d=4 />` and another writes five properties
- **THEN** the first SHALL start folded, its line reading all four, and the second open

### Requirement: An element of a collapsed kind opens while the selection is in it
An element whose visualizer says `collapsed=true`, while folded, SHALL show open as long as the selection
is it or inside it, and closed again when the selection leaves, the row the reader acted on staying where it was on
screen. This SHALL NOT change `folded` nor fire `nx-fold`. A click on the selected one's header or chevron
SHALL close it until it is selected again, and a click on its header SHALL reopen it.

#### Scenario: One question at a time
- **WHEN** a flow lists three questions of a collapsed kind and the reader selects the first, then the second
- **THEN** the first SHALL open, then close as the second opens, and the flow that holds them SHALL stay open

### Requirement: A chevron opens a collapsed element to stay
Clicking the chevron of a closed element of a collapsed kind SHALL open it without selecting it, and it
SHALL stay open wherever the selection goes until its chevron closes it. An element of a collapsed kind read as a
row SHALL offer a pin for this, its chevron folding what it holds.

#### Scenario: Comparing two questions
- **WHEN** the first question is selected and the reader clicks the third's chevron, then selects the second
- **THEN** the second and third SHALL be open and the first closed

### Requirement: The arrows go through a list of a collapsed kind
With the selection in an element of an inspector's list that holds a collapsed kind, Up and Down SHALL select the
element before or after it in that list, whatever its kind, and past the list's ends SHALL move as they do
elsewhere.

#### Scenario: Down through the questions
- **WHEN** the first question is selected and the reader presses Down twice
- **THEN** the third question SHALL be selected and be the only one open

### Requirement: Supporting declarations start folded beside other content
A run of supporting declarations, and each declaration in it, SHALL start folded when the document holds
another top-level declaration, so its content comes first, and open when it holds nothing else but comments
or text that does not parse.

#### Scenario: A file of types
- **WHEN** a document holds only two types, one written over several lines
- **THEN** both SHALL read in full, with nothing folded

## MODIFIED Requirements

### Requirement: The reading folds
An element read as a group and a top-level declaration written over several lines SHALL each fold:
a group to its header, followed by its title's value when its visualizer names a title and otherwise
by how many properties and children it hides, cut to one line; a declaration to its first line. The
children SHALL be counted as the group shows them open: each element and each expression that gives
elements, such as `{Children}`, once, and inside an `if`, a match or a `for`, what every branch or its
body writes, while text and comments SHALL NOT count. A run of
top-level declarations that support the document (imports, types, actions, components with no body
of their own, external or abstract, visualizer declarations, and functions other than `root` and
element functions, whatever modifiers they are written with), with the
comments written over them, SHALL fold to one line saying what it holds, such as `6 types · 2
visualizers`. A fold control SHALL hang to the left of each such unit, so folding moves nothing; it
SHALL show while the pointer is over the reading and always on what is folded. Clicking it SHALL fold
or unfold the unit, and an Alt+click SHALL fold or unfold everything inside it as well. With a group
selected, the left arrow SHALL fold it and the right arrow unfold it before they move the selection.
An element value in an inspector SHALL fold the same way. `folded` SHALL hold the keys of what is
folded, setting it SHALL fold exactly those, but for what a newer tree adds, and setting `undefined` SHALL
go back to the defaults.
`collapseAll` SHALL fold everything, and `expandAll` unfold everything but what "A value whose line shows all it sets starts folded" keeps folded. Each change the reader makes SHALL
fire `nx-fold` with the keys folded. Selecting a node folded away SHALL unfold what hides it; folding a unit
that holds the selection, by the reader, `collapseAll` or the host, SHALL keep it folded and select
the outermost folded unit still drawn that holds the selection, or clear the selection when that
unit is a run, which is not a node. `nx-fold` SHALL carry the selection that results. `if` and
`for` blocks SHALL NOT fold.

#### Scenario: Supporting declarations come folded
- **WHEN** a document imports a library, declares two types, a function and a visualizer, and then a
  value, and the host sets no `folded`
- **THEN** the reading SHALL show one line, `1 import · 2 types · 1 function · 1 visualizer`, before
  the value

#### Scenario: Opening a run
- **WHEN** the reader clicks that line
- **THEN** the run SHALL open, each declaration in it SHALL show its first line, and `nx-fold` SHALL fire

#### Scenario: A folded group
- **WHEN** the reader folds a group whose visualizer names `title` as its title and which sets
  `title="Ship the site"`
- **THEN** the group SHALL show its header and `Ship the site`, and none of its rows

#### Scenario: A folded group counts its children
- **WHEN** the reader folds a group with no title that holds an element, a comment, an `if` writing
  two elements and an `else` writing one, a `for` writing one, and a match with two arms writing one
  each
- **THEN** the group SHALL show its header and `7 children`

#### Scenario: Selecting into a fold
- **WHEN** the host selects a property of a folded group
- **THEN** the group SHALL unfold and the property SHALL be selected

#### Scenario: Folding over the selection
- **WHEN** a row of a group is selected and the reader folds the group
- **THEN** the group SHALL stay folded and SHALL be selected

#### Scenario: Folding a run over the selection
- **WHEN** a declaration in a run is selected and the reader folds the run
- **THEN** the run SHALL stay folded, nothing SHALL be selected, and `nx-fold` SHALL carry no selection

### Requirement: An element in the composition reads as one row
The viewer SHALL read each element in the composition as one row whatever the pane's width: an
element outside the value of another element's non-content property, content children included
(inside `if`, `for` and braced lists too). The row SHALL show, on one line, the child fold chevron
when the element holds content or starts open, its icon, its kind and the one value it is named by, and SHALL be
exactly one source line tall, its icon centered on the line and starting at the element's column in
the source, its chevron hanging to the left. Rows, and the lines of an `if` or a `for`
among them, SHALL follow one another a source line apart with no extra room between them, as a design
tool's layers do; an open inspector SHALL bring its own margins. As the line fills, that value SHALL be cut and faded. An element inside a property's
value SHALL read inside its owner's inspector, not as a row. Comments, `if` and `for` SHALL read as
written between rows, and an element whose syntax a row cannot show losslessly SHALL keep its
as-written reading. Declarations other than `let` values (types, functions' and components'
signatures, visualizers) SHALL keep their existing reading. The viewer SHALL NOT evaluate anything
to draw a row.

#### Scenario: A root element starts under the lets before it
- **WHEN** a module's root `<Drawing>` follows `let blue: Paint = …`
- **THEN** Drawing's icon SHALL start where `let` does, its chevron to the left of it

#### Scenario: Rows keep a steady rhythm
- **WHEN** a Row holds two Text rows and then `if customer.returning { <Badge /> }`
- **THEN** the Row, the two Texts, the `if` line, the Badge and the closing brace SHALL each start one
  source line below the one before

#### Scenario: A narrow pane keeps the structure
- **WHEN** the pane holding `<Text x=250 y=165 fontSize=18>NX graphics</Text>` is narrowed until
  its text does not fit
- **THEN** Text SHALL still read as one row, its text cut and faded, and nothing SHALL wrap

#### Scenario: A long title stays on its line
- **WHEN** a `SelectQuestion` row's title is a question longer than the room left on its line
- **THEN** the row SHALL read its kind and the question's first words, faded where cut, on one line

#### Scenario: A paint is not a row
- **WHEN** a `Circle` has `fill=<Paint.radial …/>`
- **THEN** Circle SHALL have a row and the paint SHALL read in Circle's inspector, not as a row

### Requirement: A row names its element by one value
A row SHALL show, after its kind, at most one value and no label, as a design tool's layer list
shows a layer's name: the element's title when its visualizer names one and the element writes it on
one line; else the text content it holds, with no element or block in it, however many lines it
runs; else its id when its visualizer names one. An element with none of these SHALL show its icon
and kind alone. The value SHALL read on one line, as its inspector field would, faded where it is
cut, and SHALL stay while the inspector is open. No other property SHALL read on the row, but on one folded to a line that shows all it sets. A row SHALL
have no fold for its text content alone; open, the inspector SHALL show that text as its first field.
Content that holds elements SHALL read as the row's children. A folded element value in an
inspector SHALL be named by the same rule, or else, when it sets just one thing on one line, by
that value, as a paint by its color.

A click on that value SHALL select its property, open the element's inspector if it is closed, and
open the property's field for editing, as a click on the field's value does; a value that cannot be
edited in place SHALL select its property.

#### Scenario: A title names the row
- **WHEN** a `Button` whose visualizer has `title=label` writes `<Button label="Save changes" kind=primary />`
- **THEN** its row SHALL read its icon, `Button` and `Save changes`, and not `primary`

#### Scenario: Text content names the row
- **WHEN** a document writes `<Text x=250 y=165 fontSize=18>` and `NX graphics` on its own line before `</Text>`
- **THEN** Text's row SHALL read `NX graphics` after its name, with no closing tag and no font
  size, and its inspector SHALL show `NX graphics` as its first field

#### Scenario: An id names the row only without a title
- **WHEN** `Workspace`'s visualizer has `title=name id=slug` and a document writes
  `<Workspace name="Hive5 Tools" slug="hive5-tools" … />`
- **THEN** its row SHALL read `Hive5 Tools` and not `hive5-tools`, which SHALL read in its inspector

#### Scenario: Nothing names the row
- **WHEN** a `Star` with no title, text or id writes `pointCount=5 fill={blue}`
- **THEN** its row SHALL read its icon and `Star` alone

#### Scenario: Editing the row's value
- **WHEN** a closed row reads `Hive5 Tools` and the reader clicks it
- **THEN** Workspace SHALL be selected with its inspector open and its Name field open for editing

### Requirement: Selecting an element opens its inspector under its row
An element that starts open SHALL show its inspector directly under its row whenever it is not folded. For
any other, selecting its row, or any node inside its element's property values, SHALL open that element's
inspector directly under its row; selecting another element SHALL close it unless it is pinned.
Clicking a selected row again, or pressing Enter on it, SHALL close and reopen its inspector
without changing the selection. When the element is a union case with its own doc, or else when its
declaration has a doc, the inspector SHALL open with that doc's first paragraph as one quiet line, as plain words, cut where it runs out. Its labels SHALL start under its row's kind,
however deep the element is and whether or not it sits inside an `if` or a `for`. Opening or closing any inspector SHALL keep the row the
reader acted on where it was on screen, where the scroll range allows; a selection made from
outside the viewer SHALL scroll only when its row is off screen, just far enough to show it.

#### Scenario: Selecting a sibling below
- **WHEN** Star's inspector is open and the reader clicks Circle's row lower down
- **THEN** Star's inspector SHALL close, Circle's SHALL open, and Circle's row SHALL stay where it was
  on screen

#### Scenario: Closing the selected element's inspector
- **WHEN** Star is selected with its inspector open and the reader clicks Star's row
- **THEN** Star SHALL stay selected and its inspector SHALL close; a second click SHALL reopen it

#### Scenario: A deep element
- **WHEN** an element five levels deep is selected
- **THEN** its inspector's labels SHALL start under the element's kind and the inspector SHALL use
  the rest of the pane's width

#### Scenario: An element inside a condition
- **WHEN** a Text inside `if order.note? { … }` and a Button after the block are each selected
- **THEN** each inspector's labels SHALL start under its own row's kind

#### Scenario: A union case's own doc
- **WHEN** `@nx/graphics`' `Paint` union documents its `solid` case ("Paints uniformly with one
  color, …") and a `let blue: g.Paint = <g.Paint.solid … />` value is open
- **THEN** its inspector's doc line SHALL read the `solid` case's doc, not `Paint`'s

### Requirement: A pin keeps an inspector open
Each row whose inspector the selection opens SHALL offer a pin, shown while the row is hovered or selected and always while pinned.
Pinning SHALL keep the element's inspector open when the selection moves elsewhere; unpinning SHALL
close it unless the element is selected. Pins SHALL not change the selection or folds. Several
elements MAY be pinned at once. Read-only documents SHALL allow pinning.

#### Scenario: Comparing two elements
- **WHEN** the reader selects Star, pins it, and selects Circle
- **THEN** both inspectors SHALL be open, Star's pin shown as on

### Requirement: Folding children is separate from the inspector
A row whose inspector the selection opens and whose element holds content SHALL fold and unfold its children with its chevron, Left and
Right, and Alt+click for the subtree, as groups fold today; such a row without content SHALL show no
chevron. A row that starts open SHALL fold its inspector with its children, by the same chevron and keys. For the others, folding SHALL NOT open, close or unpin an inspector, and opening an inspector SHALL NOT
fold or unfold children. Folding over the selection SHALL select the folded element without
unfolding it, keeping a selection in that element's own properties. `collapseAll` and `expandAll`
SHALL change folds only.

#### Scenario: Inspecting a folded container
- **WHEN** a Group in Drawing's content holds two shapes, and the reader folds the Group and selects it
- **THEN** the Group's inspector SHALL open with its children still hidden

#### Scenario: Folding a row that starts open
- **WHEN** a document's Drawing holds two shapes and the reader clicks Drawing's chevron
- **THEN** its inspector and its shapes SHALL both be hidden, and a second click SHALL show both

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
SHALL unfold it into the nested group, where the properties it does not set are. An action value, a component's `State.Update` included, SHALL show the action icon. Any other expression SHALL read as written, code-styled, and open in Source.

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

### Requirement: Rows and inspectors are keyboard accessible
Rows SHALL be tree items with their selection and expansion exposed; Up and Down SHALL move between
rows, Left and Right fold as today, and Enter SHALL close and reopen the selected row's inspector.
Tab SHALL move from a row into its open inspector's fields and its pin, when it has one. The pin SHALL be a button with
an element-specific name and a pressed state, reachable without hover and with a visible focus ring.
Arrow keys in a field SHALL NOT move between rows. Closing an inspector that holds focus SHALL move
focus to its row. Opening, closing and pinning SHALL be announced briefly.

#### Scenario: Keyboard comparison
- **WHEN** a keyboard user selects Star, tabs to its pin, presses Space and moves down to Circle
- **THEN** both inspectors SHALL be open and the pin SHALL report pressed
