## ADDED Requirements

### Requirement: An element value reads on one header line
An element value in an inspector SHALL read on its property's line: its fold chevron left of the
property's label, then in the value column its icon, its kind as a quiet chip where it reads, the
value it is named by, and its menu. No line SHALL read only its kind. Folded, it SHALL always show
an icon; unfolded, its icon SHALL show only with its kind. A title or inline properties SHALL sit
as close to the icon as each other.

#### Scenario: Unfolded under its label
- **WHEN** a ChatLinkConfig writes `standaloneAppearance=<FocusedStandaloneChatAppearance identity=<ChatIdentity name="Jamie Rivera" /> />` and the reader unfolds `Standalone appearance`
- **THEN** that line SHALL read the chevron, `Standalone appearance`, the icon and the kind chip, and
  `Identity` SHALL read under the label, a step in, folded, with its icon and `Jamie Rivera`

### Requirement: A kind reads only what the property's type leaves open
An element value's kind SHALL read, folded or unfolded, only what its property's type leaves open,
the type taken without `?` and an alias followed, names compared by their last segment: nothing
when the type names the element's own declaration, the case alone, as written, for a case of the
union it names, and the kind otherwise, as for an abstract base or an unknown type.

#### Scenario: A named record and an abstract base
- **WHEN** `identity` is typed `ChatIdentity` and holds a ChatIdentity, and `standaloneAppearance`
  is typed by the abstract `StandaloneChatAppearance` and holds a `FocusedStandaloneChatAppearance`
- **THEN** `Identity` SHALL read no kind and `Standalone appearance` SHALL read its kind

#### Scenario: An alias
- **WHEN** `type Mark = Tag` and `tag?: Mark` holds a `Tag`
- **THEN** `Tag` SHALL read no kind

### Requirement: A kind reads by its label or in words
A kind SHALL read by its resolved visualizer's `label`, and otherwise in words by the rule a
property's label is derived with, except that a name of three characters or fewer, or with two
capitals in a row, SHALL read as written. Its hover card SHALL keep the written name.

#### Scenario: Words, a label, and a name as written
- **WHEN** the kinds `SplitPageLook`, `FocusedPageLook` with `label="Focused"` and `NPSQuestion` read
- **THEN** they SHALL read `Split page look`, `Focused` and `NPSQuestion`

## MODIFIED Requirements

### Requirement: The inspector shows properties as labeled fields
An inspector SHALL show, as a field, each property its element writes and its title property
whether written or not, one to a line, in the resolved property order. When its element's type
declares other properties, its last line SHALL read `Show`, the number of them and `unset`, as `Show 3 unset`;
pressing it SHALL show them as fields in their places and turn the line into `Hide unset`, which
hides them again, and the inspector SHALL forget the choice when it closes. Tab from the
inspector's last field SHALL reach that line. A field SHALL show the property's resolved label on the
left and its value on the right; a field SHALL show no icon; the labels SHALL share a
column as wide as the longest, up to about 40% of the inspector, and a longer label SHALL wrap. A
value over several lines, as a list of elements, SHALL read under its label, a step in; an unfolded
element value's fields SHALL start under its property's label, a step in, and its menu SHALL stay
on its label's line. A boolean SHALL read as a checkbox beside its label. A property the element does
not write SHALL show as an empty value with a dashed outline and its default, if any, as a quiet
placeholder, else, for text, "Add" and its label, as `Add description`; setting it SHALL write it,
and a menu on a written property SHALL offer Reset to default or Remove as the row menu does today.
The inspector SHALL have no group headings. No label or field SHALL carry a browser tooltip; a
label's hover card SHALL give the property's name as written in source. The `title` and `id`
properties SHALL read in the inspector as fields too.

#### Scenario: Star's inspector
- **WHEN** Star's visualizer lists `cx` and `cy` with the labels `Center X` and `Center Y`, then
  `outerRadius`, `innerRadius` and `pointCount`, and Star writes all five but no `stroke`
- **THEN** the inspector SHALL show `Center X` beside `150` and `Center Y` beside `55` first, then the
  three labels with no icons, then a line counting the properties Star does not write
- **AND WHEN** the reader presses that line
- **THEN** `Stroke` SHALL read in its place beside an empty dashed value

#### Scenario: Unset properties hide again
- **WHEN** the reader shows a Card's unset properties, selects another row and selects the Card again
- **THEN** its inspector SHALL show only what the Card writes and its title, and the `Show N unset` line

#### Scenario: A list of elements under its label
- **WHEN** a Page writes `actions={ <Button label="Export" /> <Button label="Invite" /> }` and the
  reader opens Page's inspector
- **THEN** `Actions` SHALL read on its own line, with the two Buttons under it, a step in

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
one header line" says, and SHALL unfold into a nested group of that element's fields, edited the same
way. A short element value SHALL instead read its set properties on its field's line, each its label
and its value, edited and scrubbed there as an inspector's fields are, wrapping under the first where
the line runs out: one that holds only properties, one to four of them, each one simple value on one
line (a number, a boolean, a color, a bare case, a reference, or a string of at most 24 characters).
Its visualizer's `inline` SHALL decide instead when it is set: `true` reads any such value of one-line
properties on its line, `false` never does. A sole property, or the title, SHALL read without its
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
