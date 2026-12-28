## MODIFIED Requirements

### Requirement: A property offers the named values of its type
When the host has set `editable` and the tree carries suggestions, a property in an inspector SHALL
offer its named values: the tree's suggestions whose key is the property's `suggestionKey`, leaving
out each one whose `scope` is not the top-level declaration the property is written in and each one
marked `self` with that declaration. A property with none SHALL offer nothing and read as it does
without this requirement. A `let` value whose declaration carries a `suggestionKey` SHALL offer them
the same way, except that one without a written type SHALL leave out those marked `implicit`, which
would change its type.

A property that offers named values SHALL show a quiet named-values button after its value and
before its `⋯`, written or unset; for a `let` whose value is drawn as an element row, after the
row's kind or title and before its pin. It SHALL show while the property is under the pointer, selected or open in an
editor, drawn with the host's `named-values` icon or the viewer's own when the host draws none. The
button SHALL NOT be a Tab stop. A click on it, and Ctrl+Space or Alt+Escape (Option+Esc on a Mac,
where the system may take Ctrl+Space) with the property selected or its field open, SHALL open the
named-values popover; a click on it while the popover is open SHALL close
it. The search field's placeholder SHALL read `Search named values` for a property and `Named <type>
values for <name>` for a `let`, `<type>` written as the source writes it, without a constraint
(`Named g.Paint values for accent`).

The popover SHALL open over the reading, placed by the value, and move nothing. It SHALL hold a
search field over a list of the named values by group, each group under its label, in the tree's
order, the popover as wide as its widest row within the room it has. Each row SHALL read the name,
in full but without its leading `env.` under the Environment group or the import alias a whole group
is spelled through, as `color.text.muted` and `standardPalette.gray50` read. A name still too long SHALL
be cut in the middle, dropping whole middle parts before characters and keeping its end; its row
SHALL then carry the whole name as its accessible name, and the lines under the list SHALL give the
whole name.
In a second column each row SHALL show its preview: for a color, a swatch with a faint
border and its hex; a color outside sRGB SHALL read `P3` (or `wide` outside Display P3 too) before
its swatch and its nearest sRGB hex, and the lines under the list SHALL give its exact value; and
the text of a number, string, boolean or case. When the property has a default, a `Default` row and
the default SHALL lead the list, set off by a rule, as the choices list's does. The row whose name is
the property's current value SHALL be marked, active, and scrolled to the middle of the list when the
popover opens. Typing SHALL keep the rows each of whose words typed is found in the name or starts a word of
the doc the row shows, ignoring case and taking `.` as a space, and the groups that still hold rows. Up and Down
SHALL move through the rows, from the marked row when none is active yet, Enter SHALL choose the
active row, and Escape or a click elsewhere SHALL close the popover and keep the selection. The list
SHALL scroll inside the popover, its group labels staying at its top as it scrolls, and never scroll
the reading. Two lines above the foot, each kept while the popover is open so it keeps its size, and
each left out when no row of the list fills it, SHALL give the active row's doc,
then, quieter, a wide color's exact value rounded to 3 places (hue to 1) with `outside sRGB`, or `outside sRGB and Display P3` for a `wide` one; a
doc that only restates the value is left out, a line too long for the popover ends in an ellipsis
with its full text as its title, and rows carry no hover card, since pointing at a row makes it
active. When the list holds an environment value, or a parameter or state field previewed by its
default, the popover's foot SHALL read, quieter, `Values shown are defaults, before any override`. The search field SHALL be a combobox over a listbox, with the active
row announced.

#### Scenario: Spacing for a padding
- **WHEN** a Card typed with `padding: Spacing = 16px` writes `padding=8px` in a document that imports
  `@nx/design`, and the reader opens the named-values popover of `Padding`
- **THEN** the popover SHALL read `Default 16px`, then under `Environment` `space.none` through
  `space.xxxl`, each with its number, and no `radius` row

#### Scenario: Colors with their swatches
- **WHEN** a document imports `@nx/graphics` and `@nx/design`, a Circle writes
  `fill=<Paint.color color=#2563eb/>`, whose case field `color` is typed `Color`, and the reader
  opens the popover of that `Color` in Circle's inspector
- **THEN** the rows under `Environment` SHALL include `color.accent` with a swatch, and the rows
  under `@nx/design` SHALL include `standardPalette.blue600` with a swatch

#### Scenario: Colors at a plain fill
- **WHEN** the same document writes a Circle with `fill=#2563eb`, and another without a `fill`
- **THEN** the popover of each `Fill` SHALL offer `color.accent` and `standardPalette.blue600` with their
  swatches, and the document's named `Paint`s in the same list
- **AND** choosing `env.color.accent` SHALL write `fill={env.color.accent}`

#### Scenario: A let without a type
- **WHEN** a document declares `let paint = <Paint.color color=#00f />`,
  `let typed: Paint = <Paint.color color=#00f />` and `let sunset: Paint = #f59e0b`
- **THEN** the popover of `typed` SHALL offer `sunset` and the color tokens, and that of `paint` only `sunset`

#### Scenario: Filtering
- **WHEN** the reader types `text mu` in the popover of a `Color`
- **THEN** the list SHALL hold `color.text.muted` and no row whose name and doc lack either word

#### Scenario: Searching descriptions
- **WHEN** the reader types `ring` in the popover of a `Color`
- **THEN** the list SHALL hold `color.focus`, whose doc reads "The focus ring."

#### Scenario: A property without named values
- **WHEN** a property is typed `string`
- **THEN** it SHALL show no named-values button, and Ctrl+Space SHALL open nothing

#### Scenario: A component's own property is offered inside it
- **WHEN** `component <Badge tint: Color /> = { <Dot fill={env.color.accent} /> }` and the reader
  opens the popover of Dot's `Fill`
- **THEN** the list SHALL hold `tint` under `Badge`, and a Dot outside `Badge` SHALL NOT offer `tint`

#### Scenario: Not editable
- **WHEN** the host has not set `editable`
- **THEN** no named-values button SHALL show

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

At a union with an implicit case, a preview that is a number, a string or a boolean SHALL open the number
or text field or be written, as at a property of that case's field's type. Where that field is itself
typed by a union with an implicit case, Replace with value SHALL NOT be offered for a plain value, a color
included, since it could not be written there. A name that fits only the field and previews as a case SHALL
NOT offer it either, since a bare case name there is the union's own.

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
- **THEN** the element SHALL fire `nx-edit` setting the number `14px`

#### Scenario: A spacing token at a union
- **WHEN** a Box writes `gap={env.space.md}`, `gap` typed `Gap` with `implicit step { value: Spacing }`, and
  the reader chooses Replace with value, types `14` and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `14px`

#### Scenario: Two implicit cases
- **WHEN** a Box writes `padding={two}`, `padding` typed `Insets` with `implicit all { size: Gap }`, and
  `let two: Gap = 2px`
- **THEN** the token's menu SHALL NOT offer Replace with value

#### Scenario: A case of the field's own type
- **WHEN** a Box writes `padding={closed}`, `padding` typed `Insets` with `implicit all { size: Gap }`, both
  unions having a case `none`, and `let closed: Gap = none`
- **THEN** the token's menu SHALL NOT offer Replace with value

### Requirement: The number editor keeps a suffix
A suffixed literal SHALL open the number editor on its number with the suffix shown beside it, and an
edit SHALL write the same suffix back. The author MAY type another suffix the type accepts, as the
source tree lists them; the editor SHALL NOT commit one it does not, `%` at a number type without
units included.

At a type whose units are not optional, or a union whose implicit case's field has such a type, the editor SHALL use the
type's usual unit where the value has none: the unit with the factor 1, or else the first in the list. A property that
isn't set and has no default with a suffix, and a name replaced with a value, SHALL show it beside the field, and a number
typed there SHALL be written with it. A visualizer's choice SHALL be converted to the suffix that the value has, or else to
the usual unit, and SHALL NOT be offered where that can't be written exactly. A plain number already in the source SHALL open
as the same value in the usual unit, where that can be written exactly, and as it is otherwise, and the source SHALL
change only when the reader changes the value. The editor SHALL NOT commit a number other than 0 without a unit there.
At a union where another case lists the usual unit, which would select that case, a number SHALL be edited as written
instead.

At a numeric site, bounds and the `min`, `max` and `step` hints SHALL be divided by the suffix's
factor, and notes SHALL be in the written unit. With no `step` hint, the step SHALL be derived as "A
number's editor keeps within its constraint" says, from the converted range, and SHALL be 1 where that
gives none. At a union site the case's field supplies the bounds.

#### Scenario: Step a percentage
- **WHEN** the author steps up `opacity=85%` twice, at `float64 where in 0.0..=1.0 units { %=0.01 }` with no hints
- **THEN** the source SHALL read `opacity=95%` and then `opacity=100%`

#### Scenario: A note in the written unit
- **WHEN** the author types `150` in that field
- **THEN** nothing SHALL be committed and the note SHALL read `At most 100%`

#### Scenario: A percentage of a coordinate
- **WHEN** the author types `50%` in the field of `x=10`, at `float64`
- **THEN** nothing SHALL be committed

#### Scenario: A step hint
- **WHEN** a `Duration` is hinted `step=100` and the author steps up `1.5s`
- **THEN** the source SHALL read `1.6s`

#### Scenario: Filling in a property
- **WHEN** the reader adds `padding`, typed `Spacing`, and types `12`
- **THEN** the source SHALL read `padding=12px`, and typing `1.5s` at an unset `Duration` SHALL write `1.5s`

#### Scenario: A number that lacks its unit
- **WHEN** the reader opens `discount=0.2` at a `Percentage`
- **THEN** the field SHALL show `20` beside `%`, and typing `30` SHALL write `discount=30%`
- **AND** closing the field without a change SHALL leave the source as it was

#### Scenario: An override
- **WHEN** the reader types `12` at `<Card env.radius.md=8px />`, where `radius.md` is typed `Radius` with the unit `px`
- **THEN** the source SHALL read `env.radius.md=12px`, and the same SHALL hold for a number in the braces of a `with`

#### Scenario: Optional units
- **WHEN** the reader adds `opacity`, whose units are optional, and types `0.5`
- **THEN** the source SHALL read `opacity=0.5`

#### Scenario: A choice
- **WHEN** a `Percentage` property is hinted `<ValueChoice value=0.5 label="Half" />` and the reader chooses `Half`
- **THEN** the source SHALL hold `50%`

#### Scenario: A union where the unit is another case
- **WHEN** the reader opens `0.2` at `type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }` and types `0.3`
- **THEN** the source SHALL hold `0.3`, which the checker reports, and not `0.3%`, which is `Len.percent`

### Requirement: A plain value at a union is edited as written
At a property whose type is a union with an implicit case, a literal read as that case SHALL open the
editor its own kind has: the number editor, the color picker or the text editor. A number's bounds and
step SHALL be those of the case's field, and one written without a suffix SHALL be written back without
one, except where the field needs a unit, as "The number editor keeps a suffix" says. The author MAY type a suffix the site accepts, and the editor SHALL then write it. A suffixed
literal SHALL keep its suffix, as in "The number editor keeps a suffix", with the bounds of the
numeric field its number ends up in.

#### Scenario: A plain number
- **WHEN** the reader clicks `120` in `width=120` and types `140`
- **THEN** the source SHALL read `width=140`

#### Scenario: Changing to a percentage
- **WHEN** the reader types `50%` in that field
- **THEN** the source SHALL read `width=50%`

#### Scenario: A suffix of the case's field
- **WHEN** `hide=1.5s` is read at `Hide.after`, whose field is a `Duration`, and the reader types `2`
- **THEN** the source SHALL read `hide=2s`

#### Scenario: Another case keeps its editor
- **WHEN** the reader clicks `auto` in `width=auto`
- **THEN** the choices SHALL be the union's cases as they are without the modifier, and a plain value is written in Source

#### Scenario: A color at a paint
- **WHEN** the reader clicks the color in `fill=#f00`
- **THEN** the color picker SHALL open, and a picked color SHALL be written as a color

#### Scenario: A field that needs a unit
- **WHEN** the reader opens `hide=250` at that `Hide.after` and types `300`
- **THEN** the source SHALL read `hide=300ms`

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
- **WHEN** the pane holding `<Text x=250 y=165 fontSize=18px>NX graphics</Text>` is narrowed until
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
- **WHEN** a document writes `<Text x=250 y=165 fontSize=18px>` and `NX graphics` on its own line before `</Text>`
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
