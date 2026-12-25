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
- **WHEN** a Card typed with `padding: Spacing = 16` writes `padding=8` in a document that imports
  `@nx/design`, and the reader opens the named-values popover of `Padding`
- **THEN** the popover SHALL read `Default 16`, then under `Environment` `space.none` through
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
- **THEN** the element SHALL fire `nx-edit` setting the number `14`

#### Scenario: A spacing token at a union
- **WHEN** a Box writes `gap={env.space.md}`, `gap` typed `Gap` with `implicit step { value: Spacing }`, and
  the reader chooses Replace with value, types `14` and presses Enter
- **THEN** the element SHALL fire `nx-edit` setting the number `14`

#### Scenario: Two implicit cases
- **WHEN** a Box writes `padding={two}`, `padding` typed `Insets` with `implicit all { size: Gap }`, and
  `let two: Gap = 2`
- **THEN** the token's menu SHALL NOT offer Replace with value

#### Scenario: A case of the field's own type
- **WHEN** a Box writes `padding={closed}`, `padding` typed `Insets` with `implicit all { size: Gap }`, both
  unions having a case `none`, and `let closed: Gap = none`
- **THEN** the token's menu SHALL NOT offer Replace with value
