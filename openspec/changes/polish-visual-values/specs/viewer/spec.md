## MODIFIED Requirements

### Requirement: The reading folds
An element read as a group and a top-level declaration written over several lines SHALL each fold:
a group to its header, followed by its title's value when its visualizer names a title and otherwise
by how many properties and children it hides, cut to one line; a declaration to its first line. A
group that is a property's element value SHALL instead fold to its header followed by the value it is
named by, as "A folded element value is named as a row is" says, and SHALL read no count; when
nothing names it and its summary is empty, it SHALL read its header alone. `if` and `for` blocks
SHALL NOT fold.

#### Scenario: A folded group
- **WHEN** the reader folds a group whose visualizer names `title` as its title and which sets
  `title="Ship the site"`
- **THEN** the group SHALL show its header and `Ship the site`, and none of its rows

#### Scenario: A folded group counts its children
- **WHEN** the reader folds a group with no title that holds an element, a comment, an `if` writing
  two elements and an `else` writing one, a `for` writing one, and a match with two arms writing one
  each
- **THEN** the group SHALL show its header and `7 children`

#### Scenario: A folded element value group reads what names it
- **WHEN** the group of a property's value is folded, the value being
  `<Screen eyebrow="Thanks" headline="See you soon" primaryAction=<Action.go label="Keep chatting" /> />`
- **THEN** the group SHALL show its header and, quieter, `Thanks · See you soon · Keep chatting`, and
  no count, the `Action.go` value entering by the one value it sets

#### Scenario: A folded element value group with nothing to read
- **WHEN** the group of a property's value is folded, the value being
  `<Frame gap=4 layers={ <Layer opacity=0.5 /> } />`, and `Frame` has no visualizer title
- **THEN** the group SHALL show its header alone: no count and no summary

#### Scenario: Supporting declarations come folded
- **WHEN** a document imports a library, declares two types, a function and a visualizer, and then a
  value, and the host sets no `folded`
- **THEN** the reading SHALL show one line, `1 import · 2 types · 1 function · 1 visualizer`, before
  the value, which SHALL be open

#### Scenario: Opening a run
- **WHEN** the reader clicks that line
- **THEN** the run SHALL open, each declaration in it SHALL show its first line, and `nx-fold` SHALL fire

#### Scenario: Selecting into a fold
- **WHEN** the host selects a property of a folded group
- **THEN** the group SHALL unfold and the property SHALL be selected

#### Scenario: Folding over the selection
- **WHEN** a row of a group is selected and the reader folds the group
- **THEN** the group SHALL stay folded and SHALL be selected

#### Scenario: Folding a run over the selection
- **WHEN** a declaration in a run is selected and the reader folds the run
- **THEN** the run SHALL stay folded, nothing SHALL be selected, and `nx-fold` SHALL carry no selection

### Requirement: References and nested values read by what they name
A value source writes in braces SHALL keep them, quiet as an `if`'s braces and with the spaces inside
dropped, so it reads as computed; a literal SHALL read without them. A value that is a name, as the
source-edits capability defines it (a reference to a top-level `let`, a parameter or a state field, a
member chain on one, or an `env.` read such as `{env.color.accent}`), SHALL instead read as a token,
as "A name reads as a chip" says. An action value, a component's `State.Update` included, SHALL show
the action icon. Any other expression SHALL read as written, code-styled, and open in Source.

#### Scenario: An expression keeps its braces
- **WHEN** a Box writes `w={1 + 2}` and `label="plain"`
- **THEN** its `W` field SHALL read `{1 + 2}`, its braces quiet and its tokens in their code colors,
  and its `Label` field SHALL read `plain`

#### Scenario: A reference to an element value
- **WHEN** an `Assistant` writes `agent={supportAgent}`, and `let supportAgent: Agent = <Agent … />`
  is declared in the document
- **THEN** its `Agent` field SHALL read the token `supportAgent` without braces, and its Go to arrow
  SHALL select `supportAgent`'s value

#### Scenario: A shared paint
- **WHEN** Star writes `fill={blue}` and `let blue: Paint = <Paint.color color=#2563eb/>`
- **THEN** Star's `Fill` field SHALL read a `#2563eb` swatch and the token `blue`, with no braces,
  and its `⋯` menu's Go to `blue` and the token's Go to arrow SHALL each select `blue`'s value

#### Scenario: An environment token
- **WHEN** a Card writes `background={env.color.surface}`, and the tree carries the suggestion
  `env.color.surface` with a color preview
- **THEN** Card's `Background` field SHALL read that color's swatch and the token
  `env.color.surface`, with no braces and no Go to arrow

#### Scenario: A nested element value
- **WHEN** Drawing writes `viewBox=<Rect x=0 y=0 width=400 height=240/>` and the reader unfolds it
- **THEN** a nested group SHALL show the Rect's fields, and changing its width SHALL edit `width` in
  that Rect

#### Scenario: A short element value on its field's line
- **WHEN** Drawing writes `viewBox=<Rect x=0 y=0 width=400 height=240/>` and
  `background=<Paint.color color=#ffffff/>`
- **THEN** View box SHALL read `X 0  Y 0  Width 400  Height 240`, with no `Rect`, and Background
  SHALL read `color` and the color, and dragging the `Width` label SHALL scrub `width` in that Rect

### Requirement: Choosing a named value writes its name
Choosing a named value SHALL fire `nx-edit` setting the property's value to the name, as a `name`
value of the source-edits capability, when the property is written, and adding the property with
that value when it is unset; choosing the row of the current value SHALL fire nothing. Choosing the
`Default` row SHALL leave the attribute out, as the row's Reset to default does, or, on an unset
property, add nothing. The field SHALL then read the name as a token, without braces, muted as
stale, until the host sets a newer tree.

#### Scenario: Binding a padding to a token
- **WHEN** the reader opens the popover of `padding=8` and chooses `env.space.md`
- **THEN** the element SHALL fire `nx-edit` setting the name `env.space.md`, and the field SHALL
  read the token `env.space.md`, without braces

#### Scenario: Adding an unset property as a token
- **WHEN** a Card does not write `background`, typed `Color`, and the reader shows its unset
  properties, opens the popover of `Background` and chooses `env.color.surface`
- **THEN** the element SHALL fire `nx-edit` adding `background` with the name `env.color.surface`

#### Scenario: Swapping one token for another
- **WHEN** the host has set `editable`, a Card writes `background={env.color.surface}` and the reader
  clicks the token
- **THEN** the popover SHALL open with `env.color.surface` marked, and choosing
  `env.color.surfaceMuted` SHALL fire `nx-edit` setting that name

#### Scenario: A wide color token keeps its name
- **WHEN** a Card writes `fill={standardPalette.green500}`, whose preview is outside sRGB, and the reader opens the token's menu
- **THEN** the menu SHALL offer Go to where it applies and Show in Source, and no Replace with value

#### Scenario: Back to a plain number
- **WHEN** a Card writes `padding={env.space.md}`, whose preview is `12`, and the reader chooses
  Replace with value in the token's menu, types `14` and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `14`

### Requirement: A property without a label is named from its name
Where a property has no resolved label, the viewer SHALL derive one from its name: split it into
words at a lowercase or digit before an uppercase letter, at an uppercase letter before an uppercase
and a lowercase letter, and at `_`, `-` and spaces; write a known acronym (`id`, `url`, `uri`, `ui`,
`ai`, `api`, `html`, `css`, `json`) in upper case; capitalize the first word and lower the rest; and
drop a boolean's leading `is` or `has` when other words follow.

#### Scenario: Derived labels
- **WHEN** properties are named `outerRadius`, `imageURL`, `max_length`, `isRequired`, `x1` and
  `aiNotes`
- **THEN** their labels SHALL be `Outer radius`, `Image URL`, `Max length`, `Required`, `X1` and
  `AI notes`

### Requirement: Values edit in place when the host allows it
When the host sets `editable`, the element SHALL let the reader edit a value where it reads; otherwise
it SHALL offer no editing and read as it does without this property. A value SHALL be editable when
it is a literal or a union case, bare, qualified or braced, that is a whole value (an attribute's
value, an item of a braced sequence, or a parameterless `let`'s value), or a run of plain text
content written on one line, and an editor fits it.

#### Scenario: Editing a string
- **WHEN** the host has set `editable`, the reader selects the row `name` of a `Drink` whose name is
  `"Latte"`, presses Enter, types `Flat white` over it and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the string value of the row's literal to
  `Flat white`, and SHALL read `Flat white` until the host sets a newer tree

#### Scenario: Picking a case
- **WHEN** the reader opens the editor of `size=medium`, typed `Size = small | medium | large`
- **THEN** a popover SHALL list `Small`, `Medium` and `Large`, `Medium` marked, and choosing `Large`
  SHALL fire `nx-edit` setting the case `large`

#### Scenario: A click edits where it falls
- **WHEN** the host has set `editable` and the reader clicks in the middle of the value `"Latte"`,
  with nothing selected
- **THEN** a field SHALL open on `Latte` with the caret between the characters the click fell
  between and no text selected, and its property SHALL be selected

#### Scenario: A click on a name selects
- **WHEN** the reader clicks the name of the row `name`
- **THEN** the row SHALL be selected and no editor SHALL open

#### Scenario: Toggling
- **WHEN** a row `iced` reading a cross is selected and the reader presses Space, or clicks the cross
- **THEN** the element SHALL fire `nx-edit` setting the boolean `true`

#### Scenario: Cancelling
- **WHEN** the reader opens a text field, types, and presses Escape before typing pauses
- **THEN** no `nx-edit` SHALL fire, the value SHALL read as before and the unit SHALL stay selected

#### Scenario: Not editable by default
- **WHEN** the host has not set `editable` and the reader double-clicks a value
- **THEN** no editor SHALL open and no `nx-edit` SHALL fire

#### Scenario: Saying why
- **WHEN** the reader types `12px` in a number field and presses Enter
- **THEN** no `nx-edit` SHALL fire and a note beside the field SHALL read `Not a number`

#### Scenario: Nothing moves
- **WHEN** the reader opens the editor of a value on a one-line element
- **THEN** every other part of the reading SHALL stay where it was drawn

#### Scenario: A qualified case edits
- **WHEN** the host has set `editable` and the reader clicks the chip of `layout={LayoutMode.standalone}`
- **THEN** the case popover SHALL open

### Requirement: A row names its element by one value
A row SHALL show, after its kind, at most one value and no label, as a design tool's layer list
shows a layer's name: the element's title when its visualizer names one and the element writes it on
one line; else the text content it holds, with no element or block in it, however many lines it
runs; else its id when its visualizer names one. An element with none of these SHALL show its icon
and kind alone, with no summary.

#### Scenario: A title names the row
- **WHEN** a `Button` whose visualizer has `title=label` writes `<Button label="Save changes" kind=primary />`
- **THEN** its row SHALL read its icon, `Button` and `Save changes`, and not `primary`

#### Scenario: Text content names the row
- **WHEN** a document writes `<Text x=250 y=165 fontSize=18>` and `NX graphics` on its own line before `</Text>`
- **THEN** Text's row SHALL read `NX graphics` after its name, with no fold, no closing tag and no font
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

## ADDED Requirements

### Requirement: The viewer is one element any host can use
The repository SHALL publish `@nx-lang/viewer`, defining an `<nx-viewer>` custom element that shows
a `SourceTree`, as `@nx-lang/language-protocol` types it, and the text it describes as a reading of
that text. It SHALL depend on no UI framework, keep its markup and styles in a shadow root and follow
the page's light or dark scheme. Without a DOM, importing the package SHALL do nothing; the package
SHALL export a function that defines the element in a registry the host chooses.

#### Scenario: A plain page
- **WHEN** a page with no framework imports the package, adds `<nx-viewer>` and sets its `tree` and
  `text`
- **THEN** the element SHALL show the document's reading

#### Scenario: Host styles don't reach in
- **WHEN** the host page styles `div`, `span` or `button` elements globally
- **THEN** the element's rendering SHALL not change

### Requirement: A folded group counts its children as it shows them
A folded group's count SHALL count its children as the group shows them open: each element and each
expression that gives elements, such as `{Children}`, once, and inside an `if`, a match or a `for`,
what every branch or its body writes. Text and comments SHALL NOT count.

#### Scenario: A list of elements in braces
- **WHEN** the reader folds a group that holds `{Children}` and two elements
- **THEN** the group SHALL show its header and `3 children`

### Requirement: Supporting declarations fold into one line
A run of top-level declarations that support the document (imports, types, actions, components with
no body of their own, external or abstract, visualizer declarations, and functions other than `root`
and element functions, whatever their modifiers), with the comments written over them, SHALL fold to
one line saying what it holds, such as `6 types · 2 visualizers`.

#### Scenario: A component with a body ends a run
- **WHEN** a document declares two types, a component with a body, and a visualizer
- **THEN** the reading SHALL show `2 types`, the component, and `1 visualizer`, each run on its own line

### Requirement: A fold control hangs left of what folds
A fold control SHALL hang to the left of each unit that folds, so folding moves nothing; it SHALL show
while the pointer is over the reading and always on what is folded. Clicking it SHALL fold or unfold
the unit, and an Alt+click SHALL fold or unfold everything inside it as well. With a group selected,
the left arrow SHALL fold it and the right arrow unfold it before they move the selection.

#### Scenario: Folding a subtree
- **WHEN** the reader Alt+clicks the fold control of an open group that holds two open groups
- **THEN** the group and both groups inside it SHALL fold

#### Scenario: Folding from the keyboard
- **WHEN** an open group is selected and the reader presses the left arrow
- **THEN** the group SHALL fold and stay selected

### Requirement: The host and the reader share the folds
Until the host or the reader folds anything, each run, each declaration in it, each long comment
block and each element value holding an element value SHALL be folded and everything else open, so
the content comes first. `folded` SHALL hold the
keys of what is folded; setting it SHALL fold exactly those, and `undefined` SHALL restore the
defaults. `collapseAll` and `expandAll` SHALL fold and unfold everything, and each change the reader
makes SHALL fire `nx-fold` with the keys folded.

#### Scenario: The host sets the folds
- **WHEN** the host sets `folded` to the key of one group
- **THEN** that group alone SHALL be folded, runs, long comments and element values that hold element
  values SHALL read open, and no `nx-fold` SHALL fire

### Requirement: Folds follow the selection
Selecting a node folded away SHALL unfold what hides it. Folding a unit that holds the selection, by
the reader, `collapseAll` or the host, SHALL keep it folded and select the outermost folded unit
still drawn that holds the selection, or clear the selection when that unit is a run or a comment block,
which are not nodes. `nx-fold` SHALL carry the selection that results.

#### Scenario: Collapsing everything over the selection
- **WHEN** a property inside a group is selected and the host calls `collapseAll`
- **THEN** the outermost folded group still drawn that holds it SHALL be selected, and `nx-fold`
  SHALL carry that selection

### Requirement: Text, numbers and booleans edit in fields and toggles
A string, a `uitext` string or an id SHALL edit in a text field holding the value without quotes or
escapes, and a run of text in a text field that takes one line. A number, typed `int`, `float32` or
`float64` or by an alias of one, or a numeric literal where no type is declared, SHALL edit in a
number field whose up and down arrows step by 1, by 10 with Shift, and that changes as its label is
dragged left or right. A boolean SHALL be a toggle, with no field.

#### Scenario: Stepping a count
- **WHEN** the reader opens the field of `count=3`, typed `int`, and presses Shift+Up and Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `13`

### Requirement: A case edits in a popover of its cases
A case of a union SHALL edit in a popover listing the union's cases that hold no properties, each in
words as "A case reads as its name in words" says and with its doc, the current one marked, filtered
as the reader types.

#### Scenario: Only cases without properties
- **WHEN** the reader opens the editor of `state=open`, typed `State = open | closed { reason:string }`
- **THEN** the popover SHALL list `Open` alone

### Requirement: A color edits by its parts or in a popover
A string a visualizer formats as `color` SHALL edit in a popover with a hex field and the browser's
color picker. A color literal in an inspector SHALL show its parts in its value's place, as a design
tool shows a color: its swatch, its six-digit hex and its opacity in whole percent. Elsewhere a color
literal SHALL read as written and open its popover.

#### Scenario: A color literal's parts
- **WHEN** an inspector shows `fill=#2563eb80`
- **THEN** its field SHALL read a swatch, `2563eb` and `50%`

### Requirement: Each part of a color edits on its own
A click on a color literal's swatch SHALL open the browser's color picker, which keeps the opacity; a
click on the hex SHALL edit it in place, keeping the opacity; a click on the opacity SHALL edit its
percent in place, keeping the hex. Dragging the `%` sideways SHALL scrub the opacity by 1 percent for
each 3 pixels, by 10 with Shift, between 0 and 100, committed once on release. A part left as it
opened SHALL write nothing.

#### Scenario: Editing the hex
- **WHEN** the host has set `editable`, the reader clicks the hex of `fill=#2563eb80`, types `1e3a8a`
  and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the color `#1e3a8a80`

### Requirement: An editor opens in the value's place
The element SHALL find a value's type through its element's declaration and the aliases it names, in
the tree's declaration table. An editor SHALL take the value's own place in the reading, and a
popover SHALL open over the reading, so that opening an editor moves nothing else. A popover SHALL be
placed by its value before anything in it is brought into view, and SHALL scroll only its own list,
never the reading. Opening an editor SHALL close any hover card.

#### Scenario: A long list scrolls itself
- **WHEN** the reader opens the popover of a case whose union has thirty cases
- **THEN** the popover SHALL scroll its own list and the reading SHALL keep its scroll position

### Requirement: A click on a value edits it
A click on an editable value SHALL edit it and SHALL select its property: a field SHALL open with a
collapsed caret where the click fell, a click on a check or cross SHALL toggle the boolean, and a case
or a color SHALL open its popover; a click anywhere else in a unit, as on a property's name, SHALL
select the unit and open nothing. The second click of a double-click SHALL NOT toggle a boolean
again, and a click on a value whose popover is open SHALL close it, as a dropdown's does.

#### Scenario: A second click closes a popover
- **WHEN** a case's popover is open and the reader clicks the case's value again
- **THEN** the popover SHALL close

### Requirement: An editable value shows that it is
Under the pointer, an editable value SHALL show a faint mark and a text cursor, or a hand for one that
toggles or opens a popover. An open field SHALL read as an input, with a ring of its own apart from
the selection's color. A text field SHALL grow with its text and wrap within the reading's width.

#### Scenario: A field reads as an input
- **WHEN** the reader opens the field of `name="Latte"`
- **THEN** the field SHALL show its own ring, apart from the selection's color

### Requirement: Keys open, commit and cancel an editor
Enter or F2 with a unit selected SHALL open the editor of its value, or of its first value when it
holds several, with the field's text selected; Space SHALL toggle a boolean. Enter or leaving the
field SHALL commit, Escape SHALL cancel and keep the selection, and Tab and Shift+Tab SHALL commit and
open the next and previous editable value, selecting its property.

#### Scenario: Tab to the next value
- **WHEN** the field of `name` is open and the reader presses Tab
- **THEN** the element SHALL commit `name` and open the next editable value, selecting its property

### Requirement: An entry an editor cannot take says why
An entry an editor cannot take, such as a number field holding `12px`, SHALL stay in the field marked
as invalid and SHALL NOT be committed. Once typing pauses, or at once when the reader tries to commit
it, a note beside the field, or under it where the reading has no room beside it, SHALL say why, and
SHALL go when the entry can be taken or the editor closes.

#### Scenario: The note goes
- **WHEN** a number field holds `12px` with the note `Not a number` and the reader deletes `px`
- **THEN** the note SHALL go

### Requirement: A dragged number commits once
A number SHALL be committed once when a drag ends, while the drag's values go live as "Edits go live
while the reader changes a value" says.

#### Scenario: Dragging a number
- **WHEN** the reader drags the label of `padding=8` nine pixels to the right and releases
- **THEN** one `nx-edit` SHALL fire, setting the number `11`

### Requirement: A row's value reads on one line
The value that names a row SHALL read on one line, as its inspector field would, faded where it is
cut, and SHALL stay while the inspector is open. No other property SHALL read on the row. A row SHALL
have no fold for its text content; open, the inspector SHALL show that text as its first field.
Content that holds elements SHALL read as the row's children.

#### Scenario: A long title is cut
- **WHEN** a row's title runs past the row's width
- **THEN** it SHALL read on one line, faded where it is cut, and SHALL stay when the inspector opens

### Requirement: A folded element value is named as a row is
A folded element value, in an inspector or as a folded group on a property's row, SHALL be named by
the rule that names a row, or else, when it sets just one thing on one line, by that value, as a
paint by its color, or else by the summary that "A folded element value sums up what it sets"
describes.

#### Scenario: A folded value named by its one setting
- **WHEN** a property's value, folded, is a `Note` whose visualizer sets `inline=false` and which
  writes only `text="Call back"`
- **THEN** its field SHALL read `Note` and `Call back`

### Requirement: A click on a row's value edits it
A click on the value that names a row SHALL select its property, open the element's inspector if it
is closed, and open the property's field for editing, as a click on the field's value does; a value
that cannot be edited in place SHALL select its property.

#### Scenario: A value that cannot be edited in place
- **WHEN** a closed row's title is the token `greeting` and the reader clicks it
- **THEN** the title's property SHALL be selected, the inspector open, and no field open

### Requirement: A name reads as a chip
A token SHALL read as a chip with the name as written, in the code font, without braces, wherever the
reading shows a value: a row's title, an inspector field, a value on a field's line, an item of a
list and a summary, and while a chosen name waits for a newer tree. In code that reads as written, a
declaration or a function's body, a name SHALL keep the source's form, braces included.

#### Scenario: A name in a row's title
- **WHEN** a `Button` whose visualizer has `title=label` writes `<Button label={greeting} />`, and
  `let greeting: uitext = "Hello"` is declared in the document
- **THEN** its row SHALL read `Button` and the chip `greeting`, with no braces

#### Scenario: A name in a list
- **WHEN** a field holds the braced sequence `{blue red}`, where `blue` and `red` are top-level `let`
  values
- **THEN** each item SHALL read as a chip, `blue` and `red`, with no braces around them

### Requirement: A token shows its color
A token SHALL show a swatch before its name when the `let` it names is a literal color or an element
whose visualizer formats a property as a color, or when its suggestion previews a color.

#### Scenario: A swatch before the name
- **WHEN** Star writes `fill={blue}` and `let blue: Paint = <Paint.color color=#2563eb/>`
- **THEN** the token SHALL read a `#2563eb` swatch before `blue`

### Requirement: A token goes to its name
When the name starts from a declaration of this document, the token SHALL show a quiet Go to arrow
while under the pointer or selected, whether or not `editable` is set, and its menu SHALL offer Go to
and the name, as Go to `blue`; either SHALL select the value it names. The menu SHALL also offer Show
in Source, and Replace with value when `editable` is set.

#### Scenario: Going to a name from its arrow
- **WHEN** Star writes `fill={blue}`, `blue` is a top-level `let` of the document, and the reader
  clicks the Go to arrow on Star's `Fill` token
- **THEN** `blue`'s value SHALL be selected

#### Scenario: Going to a name in a reading that is not editable
- **WHEN** the host has not set `editable` and the reader clicks the Go to arrow on Star's `Fill`
  token
- **THEN** `blue`'s value SHALL be selected and no popover SHALL open

### Requirement: An element value reads as a field that unfolds
A property whose value is an element SHALL read as a field with the element's icon, kind and the
value it is named by, and SHALL unfold into a nested group of that element's fields, edited as an
inspector's fields are.

#### Scenario: Unfolding a paint
- **WHEN** a Circle writes `fill=<Paint.linearGradient x1=0 y1=0 x2=100 y2=0 stops={ … } />` and the
  reader unfolds its `Fill` field
- **THEN** a nested group SHALL show the paint's fields, and changing `x2` SHALL edit `x2` in that
  paint

### Requirement: A short element value reads on its field's line
An element value that holds only properties, one to four, each one simple value on one line (a
number, a boolean, a color, a case, a reference, or a string of at most 24 characters), SHALL read
its set properties on its field's line, each its label and its value, edited and scrubbed there,
wrapping where the line runs out. Its visualizer's `inline`, when set, SHALL decide instead: `true`
for any one-line properties, `false` never. A sole property, or the title, reads without its label.

#### Scenario: A visualizer keeps a value off its line
- **WHEN** an element value sets two short strings and its visualizer sets `inline=false`
- **THEN** its field SHALL read its kind folded, with the chevron, and not its properties

### Requirement: An element value on its line reads the kind its type leaves open
On its field's line an element value's kind SHALL read only what the property's type leaves open:
nothing for the record the type names, and the case alone for a case of the union it names. Its
chevron SHALL still unfold it into the nested group, its kind in full, where the properties it does
not set are.

#### Scenario: A case of the property's union
- **WHEN** Drawing writes `background=<Paint.color color=#ffffff/>`, `background` typed `Paint`
- **THEN** Background SHALL read `color` and the color on its line, and unfolded its kind SHALL read
  `Paint.color`

### Requirement: A click on a token opens its named values
When the host has set `editable`, a click on a token, other than on its Go to arrow, SHALL open its
property's named-values popover when the property offers named values; otherwise, or when `editable`
is not set, it SHALL select the property, as a click on a value it cannot edit does.

#### Scenario: A click on a token
- **WHEN** the host has set `editable`, a Card writes `padding={env.space.md}`, whose property offers
  named values, and the reader clicks the token's name
- **THEN** the named-values popover SHALL open with `env.space.md` marked

#### Scenario: A click on a token that cannot be edited
- **WHEN** the host has not set `editable` and the reader clicks that token's name
- **THEN** the `Padding` property SHALL be selected and no popover SHALL open

### Requirement: A token can be replaced with its value
Replace with value in a token's menu SHALL open the property's own editor (its number or text field,
its color's parts or popover, or its case popover) holding the token's preview, as if the value were
written so; committing it SHALL fire `nx-edit` setting that value over the token, and cancelling
SHALL leave the token.

#### Scenario: Cancelling a replacement
- **WHEN** a Card writes `padding={env.space.md}`, whose preview is `12`, and the reader chooses
  Replace with value in the token's menu and presses Escape
- **THEN** no `nx-edit` SHALL fire and the field SHALL read the token `env.space.md`

### Requirement: Only a token whose preview fits offers Replace with value
A token without a preview, or with one the property's editor does not take, SHALL NOT offer Replace
with value; for a color, the color-tooling capability decides, offering it only for a color inside
sRGB.

#### Scenario: A token without a preview
- **WHEN** a field holds a token whose suggestion has no preview and the reader opens its menu
- **THEN** the menu SHALL NOT offer Replace with value

### Requirement: Long comments start folded
A comment block is a run of line comments with no blank line between them, or one block (`/* */`) or
markup (`<!-- -->`) comment. A block over three lines, among the document's top-level declarations
or between the rows of a group, SHALL fold as a unit of the reading, keyed by its first comment, and
SHALL start folded. Selecting a comment folded away SHALL unfold its block.

#### Scenario: A long comment at the top
- **WHEN** a document starts with twelve `//` lines whose first sentence is `The demo site's main
  page: Northwind Bakery, a made-up shop that sells bread and cakes (see example.com/menu for the
  weekly list).`, then a blank line and a `let` value, and the host sets no `folded`
- **THEN** the comment SHALL read on one line, that sentence cut where the pane ends, followed by
  `+11 lines`, and the `let` SHALL start on the next line

#### Scenario: Opening a long comment
- **WHEN** the reader clicks that comment's `+11 lines`
- **THEN** all twelve lines SHALL read as written and `nx-fold` SHALL fire without the comment's key

#### Scenario: A long comment between rows
- **WHEN** a group holds a five-line `//` comment between two rows
- **THEN** the comment SHALL read folded to its first sentence with `+4 lines`, and a fold control
  SHALL hang left of it

#### Scenario: A short comment stays open
- **WHEN** a group holds a two-line comment between two rows
- **THEN** both lines SHALL read as written and no fold control SHALL show beside them

#### Scenario: Selecting a hidden comment line
- **WHEN** the host selects the third comment of a folded block
- **THEN** the block SHALL unfold and that comment SHALL be selected

#### Scenario: The host's folds
- **WHEN** the host sets `folded` to a list that does not hold the long comment's key
- **THEN** the comment SHALL read open, and `collapseAll` SHALL fold it again

#### Scenario: Folding a block over the selection
- **WHEN** a comment in an open long block is selected and the reader folds the block
- **THEN** the block SHALL stay folded, nothing SHALL be selected, and `nx-fold` SHALL carry no
  selection

### Requirement: A folded comment reads its first sentence
A folded comment block SHALL read one line in the prose font: its text with the comment markers
dropped and line breaks as spaces, up to the end of its first sentence, the first `.`, `?` or `!`
followed by white space or the block's end, or its first line when no sentence ends in it; cut where
the pane ends, then a quiet `+N lines`, `N` the block's source lines after its first. A click on
either SHALL unfold it.

#### Scenario: A sentence with a dotted name in it
- **WHEN** a folded block's first line is `// The menu lives at example.com/menu. It changes weekly.`
- **THEN** the folded line SHALL read `The menu lives at example.com/menu.`

#### Scenario: Commented-out code
- **WHEN** a top-level block of six `//` lines holds commented-out code with no `.`, `?` or `!`
  followed by a space
- **THEN** the folded block SHALL read its first line without the `//`, followed by `+5 lines`

#### Scenario: A block comment
- **WHEN** a top-level `/* … */` comment spans five lines and its first line is `/*` alone
- **THEN** the folded block SHALL read its first sentence, from the text on its later lines, without
  `/*`, `*/` or leading `*`, followed by `+4 lines`

### Requirement: Comments elsewhere do not fold on their own
A doc comment, a comment in code that reads as written, a comment among an element's attributes and a
comment inside a run of supporting declarations SHALL NOT fold on their own; the run folds the last.

#### Scenario: A doc comment does not fold
- **WHEN** a type declaration has a five-line `///` doc comment
- **THEN** the doc comment SHALL read as it did before this change, with no fold of its own

#### Scenario: A comment inside a function's body
- **WHEN** a function's body, which reads as written, holds a five-line `//` comment
- **THEN** the comment SHALL read as written, with no fold of its own

### Requirement: Prose and labels default to the UI font
Where the host sets no `--nx-viewer-prose-font-family`, prose SHALL read in the element's UI font,
`--nx-viewer-font-family` or else the system's UI font, not in the code font. The element SHALL NOT
take the page's font unless the host sets `--nx-viewer-font-family`.

#### Scenario: A host that sets no font
- **WHEN** a host sets none of the viewer's font properties and an inspector shows `Corner radius`
  beside `cornerRadius={CornerRadius.round}`, `Label` beside `label="Save"` typed `uitext`, and
  `Host` beside `host="example.com"` typed `string`
- **THEN** `Corner radius`, `Label`, `Save`, `Host`, the case's `Round` and any comment SHALL read in
  the element's UI font, and `example.com` SHALL read in the code font

#### Scenario: A host that sets its app font
- **WHEN** a host sets `--nx-viewer-font-family` to `Inter` and no prose property
- **THEN** labels, kinds and comments SHALL read in `Inter`

### Requirement: What reads in the prose font
Labels, kinds, nested kinds, cases read in words, summaries, the line counting unset properties,
comments and text shown to people (`uitext` strings) SHALL read in the prose font. Other strings,
numbers, colors, ids, names of values and braced expressions SHALL keep the code font.

#### Scenario: A host that sets the prose font
- **WHEN** a host sets `--nx-viewer-prose-font-family` to `Geist`
- **THEN** labels, kinds, nested kinds, case chips, summaries, comments and text shown to people
  SHALL read in `Geist`, and a field holding `16` or `#1e3a8a` SHALL read in the code font

### Requirement: A case reads as its name in words
Where the reading shows a value in a row, an inspector field, a value on its field's line, an item of
a list or a summary, a union case SHALL read as a chip with its name in words, however source writes
it: bare, qualified, under an import alias or braced, with no braces and no visible qualifier. The
hover card SHALL read `(case) Union.case` and the case's doc, as "The reading shows hover cards"
says. Elsewhere a case SHALL read as written.

#### Scenario: A braced, qualified case
- **WHEN** a `Page` writes `layout={LayoutMode.standalone}` and the reader opens its inspector
- **THEN** its `Layout` field SHALL read the chip `Standalone`, with no braces and no visible
  `LayoutMode.`

#### Scenario: Hover keeps the source's form
- **WHEN** the pointer rests on the chip `Standalone`
- **THEN** the hover card SHALL read `(case) LayoutMode.standalone` and the case's doc

#### Scenario: A case in a declaration
- **WHEN** a type declares `mode: Mode = Mode.light` over several lines
- **THEN** the declaration SHALL read `Mode.light` as written

#### Scenario: An element value's kind keeps its case
- **WHEN** a field holds `<Paint.color color=#2563eb/>`
- **THEN** its kind SHALL read `color` as written

### Requirement: A case chip keeps its qualifier's node
The qualifier's node of a qualified case SHALL be drawn inside its chip as a hidden part, out of the
accessibility tree, so the reading still renders every node once, and selecting the qualifier SHALL
select the chip.

#### Scenario: The qualifier is drawn once
- **WHEN** the coverage test renders `layout={LayoutMode.standalone}` with every inspector open
- **THEN** the key of the qualifier `LayoutMode` SHALL appear exactly once, inside the chip

### Requirement: A case's words come from its name
The chip's text SHALL be the case's name in words, by the rule that derives a property's label from
its name, except that the case's name as written SHALL be kept when it holds two capitals in a row,
when it is three characters or fewer, or when another case of the same union would read the same in
words.

#### Scenario: Words from a case's name
- **WHEN** fields hold `{Recording.transcriptAndAiNotes}`, `{GradientDirection.to_bottom_right}` and
  the bare case `auto`
- **THEN** they SHALL read `Transcript and AI notes`, `To bottom right` and `Auto`

#### Scenario: Names kept as written
- **WHEN** fields hold the cases `GET`, `sRGB`, `nps` and `sm`
- **THEN** they SHALL read `GET`, `sRGB`, `nps` and `sm`

#### Scenario: Two cases that read alike
- **WHEN** a union declares `toLeft` and `to_left` and a field holds `toLeft`
- **THEN** the field SHALL read `toLeft`

### Requirement: The case popover reads cases in words
The case popover, a segmented case editor included, SHALL read each case as the chip does, its doc's
first paragraph after it, and typing in its filter SHALL keep the cases whose name in words or as
written holds what was typed, ignoring case and spaces.

#### Scenario: Filtering by either name
- **WHEN** the reader types `ainotes` or `AI notes` in the popover of `recording`
- **THEN** `Transcript and AI notes` SHALL stay in the list

### Requirement: Choosing a case keeps the author's form
Choosing a case SHALL fire `nx-edit` with the case's name; the source SHALL keep the author's form,
a bare case bare and a qualified case with its qualifier and braces. Until a newer tree, the chip
SHALL read the chosen case in words, muted as stale.

#### Scenario: Choosing a case keeps its qualifier
- **WHEN** the host has set `editable`, the reader clicks the chip `Standalone` and chooses `Embedded`
  in the popover
- **THEN** the element SHALL fire `nx-edit` setting the case `embedded`, and the source SHALL then
  read `layout={LayoutMode.embedded}`

#### Scenario: Choosing a bare case keeps it bare
- **WHEN** `<Drink code="SPC" size=large />` is open and the reader chooses `Small` in the popover of
  `Size`
- **THEN** the source SHALL then read `size=small`

### Requirement: A folded element value sums up what it sets
A folded element value that nothing names by title, text, id or sole setting SHALL read a quiet
summary after its kind: the first three of its set properties, in inspector order, whose value
reads on one line as text, a case, a name or a named element value, each as its field reads it,
joined by ` · `, cut and faded as a title is. Numbers, booleans and colors SHALL NOT enter it. A
click on it SHALL select the element value. A composition row SHALL NOT read a summary.

#### Scenario: A folded value with a title
- **WHEN** a `Preview` whose visualizer has `title=title` writes `title="Northwind Bakery"` and a
  description, as a property's value, folded
- **THEN** its field SHALL read its kind and `Northwind Bakery`, and no summary

#### Scenario: A folded value sums up its text
- **WHEN** a property's value, folded, is `<Booking host="orders@example.com" duration={30}
  label="Book a pickup" minimumNoticeMinutes={60} maxDaysAhead={21} />`, whose type has no visualizer
  title
- **THEN** its field SHALL read `Booking` and, quieter, `orders@example.com · Book a pickup`

#### Scenario: Cases in a summary
- **WHEN** a folded `Meeting`, whose visualizer sets `inline=false`, sets
  `recording={Recording.transcriptAndAiNotes}` and `sharing={Sharing.aiNotes}`
- **THEN** its summary SHALL read `Transcript and AI notes · AI notes`

#### Scenario: Rows keep their rule
- **WHEN** a `Star` row with no title, text or id writes `pointCount=5 fill={blue}`
- **THEN** its row SHALL read its icon and `Star` alone, with no summary

### Requirement: A named element value enters a summary by its name
An element value enters a summary only when it is named: by its title, text or id as "A folded
element value is named as a row is" says, or by its sole setting when that setting's value would
itself enter a summary. It SHALL enter by the value it is named by. This is the one rule for which
element values enter a summary.

#### Scenario: A folded value sums up what its values are named by
- **WHEN** a property's value, folded, is an `Appearance` whose `identity` is a `Contact` titled by
  `name="Northwind Bakery"`, whose `action` is `<Action.go label="Order ahead" />` and whose `brand`
  and `background` are elements with no title, text or id that each set two colors
- **THEN** its field SHALL read `Appearance` and, quieter, `Northwind Bakery · Order ahead`

#### Scenario: A value named by its one setting enters by it
- **WHEN** a property's value, folded, is `<Screen headline="See you soon" primaryAction=<Action.go
  label="Keep chatting" /> />`, and `Screen` has no visualizer title
- **THEN** its field SHALL read `Screen` and, quieter, `See you soon · Keep chatting`

### Requirement: A summary looks one level into an unnamed element value
In a summary, a property whose element value is not named, as "A named element value enters a
summary by its name" says, SHALL lend the values that value's own summary reads, each
counted toward the three, one level down only.

#### Scenario: A summary looks one level into an unnamed value
- **WHEN** a property's value, folded, is `<Finish.carryOn screen=<Screen eyebrow="Thanks"
  headline="See you soon" body="Your answers are in." primaryAction=<Action.go label="Keep chatting" />
  /> />`, and neither `Finish` nor `Screen` has a visualizer title
- **THEN** its field SHALL read `Finish.carryOn` and, quieter, `Thanks · See you soon · Your answers
  are in.`

### Requirement: An element value that holds an element value reads as a folded group
An element that is a property's value and one of whose properties' values is an element, or a list
that holds one, is deep. A deep element SHALL NOT read as a line, and nor SHALL any element that
holds it. In the group reading it SHALL read as a group, never as its tags, and SHALL start folded,
keyed by its element, with no property on its header, folded or open. An element value with no
element in it SHALL read as it does today.

#### Scenario: A survey's completion reads folded
- **WHEN** an `Experience` row's `flow` property holds `<Survey title="Studio survey"
  finish=<Finish.carryOn screen=<Screen eyebrow="Thanks" headline="See you soon" body="Your answers
  are in." primaryAction=<Action.go label="Keep chatting" /> /> />>` holding a step, so its field
  reads the Survey below it as a group, the host sets no `folded`, and the reader unfolds the
  Survey, itself deep and so folded at first
- **THEN** Survey's `finish` row SHALL read the fold control, `Finish.carryOn` and, quieter,
  `Thanks · See you soon · Your answers are in.` on one line, cut and faded where the pane ends
- **AND** no `<`, `/>` or `screen=` SHALL read on that row

#### Scenario: A deep value that fits the pane still folds
- **WHEN** the same document is read in a pane wide enough for the whole `finish` value on one line
- **THEN** `finish` SHALL still read as a folded group, not as a line, and its row SHALL read
  `Thanks` once

#### Scenario: A deep value's header holds no properties
- **WHEN** the reader unfolds `finish` and its `screen` in a pane wide enough for each value's
  properties on its header line
- **THEN** the `screen` group's header SHALL read its kind alone, and `eyebrow`, `headline`, `body` and
  `primaryAction` SHALL each read on a row of their own

#### Scenario: A short element value keeps its line
- **WHEN** a property of the same Survey group holds `<Thickness left=1 top=2 />`
- **THEN** it SHALL read as a line on its row, as before, and SHALL NOT fold

#### Scenario: Selecting into a deep value
- **WHEN** the host selects `headline` inside the folded `finish` value
- **THEN** `finish` and its `screen` SHALL unfold and `headline`'s row SHALL be selected

#### Scenario: Collapsing and expanding everything
- **WHEN** the reader unfolds `finish`, then the host calls `collapseAll`, then `expandAll`
- **THEN** `finish` SHALL fold with everything else, then unfold with everything else

### Requirement: A deep value outside the group reading keeps its reading
A deep element an inspector draws as an element value field SHALL read as that field does, shut
until its chevron or a selection opens it, and SHALL NOT enter `folded`. A deep element that cannot
read as a group (a comment among its attributes, or a value a row cannot show) SHALL read as
written, as such an element does today, and SHALL NOT start folded.

#### Scenario: A deep value in an inspector
- **WHEN** a composition row's inspector reads a property whose value is
  `<Finish.carryOn screen=<Screen eyebrow="Thanks" … /> />`, its tag holding properties alone, and
  the host sets no `folded`
- **THEN** the property's field SHALL read shut, its chevron, `Finish.carryOn` and its summary, and
  `folded` SHALL NOT list its key

#### Scenario: A deep value that cannot be a group
- **WHEN** a property's deep element value has a comment among its attributes
- **THEN** it SHALL read as written, its tags included, and `folded` SHALL NOT list its key

### Requirement: A folded element value group reads on its property's row
A folded group that is a property's element value SHALL read on its property's row, in the value
column: its fold control, its icon, its kind as written and the value it is named by. Unfolded, it
SHALL read under its property's name, a step in, a row to each of its properties.

#### Scenario: Unfolding a deep value
- **WHEN** a `Survey` group's `finish` row holds the folded `<Finish.carryOn screen=<Screen …
  primaryAction=<Action.go label="Keep chatting" /> /> />` and the reader unfolds it
- **THEN** a row `screen` SHALL read, folded, `Screen` and `Thanks · See you soon · Your answers are
  in.`, and unfolding it SHALL show rows `eyebrow`, `headline`, `body` and `primaryAction`, the last
  reading `Action.go` and `Keep chatting` as a line on its row

### Requirement: The element takes its properties whenever they are set
The element's properties SHALL be `tree`, `text`, `colors`, `icons`, `markdown`, `folded`,
`selection`, `stale` and `editable`, and a property set before the element is defined SHALL take
effect once it is.

#### Scenario: Properties set early
- **WHEN** a page sets `tree`, `text` and `stale` on an `<nx-viewer>` before the element is defined
- **THEN** once it is defined, the element SHALL show that tree, muted as stale

### Requirement: A string without its quotes reads its escapes
Where the reading shows a string without its quotes, or with quiet quotes of its own, as a
property's value, UI text or an id, it SHALL read the string's `\"` and `\\` escapes as the quote and
backslash they stand for; a string drawn as code, between its own quotes, and a string holding any
other escape SHALL read as written.

#### Scenario: A quote in a string
- **WHEN** a property's value, shown in a property sheet, is written `"Say \"hi\""`
- **THEN** the reading SHALL read `Say "hi"`, as its field does

### Requirement: A stale reading is badged in room of its own
While `stale` is set the reading SHALL read muted and selection SHALL still work. Once `stale` has
stayed set for half a second, an "Out of date" badge SHALL show in a row of its own above the
reading, which takes room only while the badge shows, so the badge SHALL never cover the reading.

#### Scenario: A stale tree
- **WHEN** the host sets the element's `stale` property while it computes a newer tree
- **THEN** the element SHALL mute its reading, show the "Out of date" badge once half a second has
  passed, and selection SHALL still work

#### Scenario: Stale for a moment
- **WHEN** the host sets `stale` and clears it again within half a second, as while an edit's tree is
  on its way
- **THEN** the reading SHALL NOT be muted, badged or moved

#### Scenario: The badge never covers the reading
- **WHEN** the reading's first line runs to the pane's right edge and `stale` stays set for a second
- **THEN** the badge SHALL read above that line, and its box SHALL overlap no line of the reading

### Requirement: The badge and its row are parts
The badge's row and the badge SHALL be the parts `toolbar` and `badge`, so a host can style, place
or hide them; a badge a host hides SHALL take no room, and a badge the viewer hides SHALL stay
hidden whatever `display` a host gives the part.

#### Scenario: A host hides the badge
- **WHEN** the host styles `nx-viewer::part(badge)` with `display: none` and sets `stale` for a
  second
- **THEN** no badge SHALL show, the reading SHALL NOT move, and it SHALL still read muted

#### Scenario: A host styles the badge's display
- **WHEN** the host styles `nx-viewer::part(badge)` with `display: inline-flex` and `stale` is not set
- **THEN** no badge SHALL show and the reading SHALL NOT move

### Requirement: Selecting opens the element values that hold the selection
Selecting, by the host's `selection`, a node that an element value shut in an inspector keeps from
being drawn SHALL open every element value that holds it, as well as the inspector and every folded
group that holds it, so the node reads selected on screen. A node already drawn, as a property of a
short value read on its field's line, SHALL open no value. The values it opens SHALL stay open,
SHALL NOT enter `folded` and SHALL fire no `nx-fold`.

#### Scenario: The host selects into a folded value
- **WHEN** a Holder's inspector reads its `box` value `<Box a=1 b=2 c=3 d=4 e=5 />` shut, too long for
  its field's line, and the host sets `selection` to the key of that Box's `a` property
- **THEN** the inspector and the `box` value SHALL open, `a`'s field SHALL read selected and be
  scrolled into view, `folded` SHALL be unchanged and no `nx-fold` SHALL fire

#### Scenario: A short value's property is already drawn
- **WHEN** a Panel's inspector reads its `badge` value `<Badge label="new" count=3 />` shut, its
  properties on its field's line, and the host sets `selection` to the key of that Badge's `label`
- **THEN** `label` SHALL read selected on that line and the `badge` value SHALL stay shut

#### Scenario: Two values deep
- **WHEN** the host selects a property of an element value held by another element value, both shut
  in an inspector, the outer one deep
- **THEN** both values SHALL open and the property SHALL read selected, `folded` SHALL be unchanged
  and no `nx-fold` SHALL fire


### Requirement: A redraw selects the shut value that hides the selection
A redraw, after a new tree or a chevron, SHALL open no element value: when its selection sits
inside a shut value, that value SHALL be selected instead, as the folded group that hides a
selection is.

#### Scenario: Shutting a value over the selection
- **WHEN** a property inside an open element value of an inspector is selected and the reader shuts
  the value by its chevron
- **THEN** the element value SHALL be selected and nothing SHALL open
- **AND** a new `tree` of the same text SHALL keep the element value selected and open nothing

## REMOVED Requirements

### Requirement: One element shows a source tree in any host
**Reason**: Split into shorter requirements, its clauses kept: "The viewer is one element any host
can use", "The element takes its properties whenever they are set", "A string without its quotes
reads its escapes" and "A stale reading is badged in room of its own", which replaces its stale
scenarios, whose badge floated over the reading's text.
**Migration**: None for hosts beyond the badge: it now takes a row above the reading after half a
second, and a host can hide it through `::part(badge)`.
