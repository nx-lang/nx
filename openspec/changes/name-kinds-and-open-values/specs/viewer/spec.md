## ADDED Requirements

### Requirement: An element value reads on one header line
An element value an inspector draws as a field, unless read on its field's line, SHALL read one
header line: a chevron left of the property's label in the label column; then its icon, a kind chip
when a kind reads, and, folded, what names it or its summary; then its menu. No line SHALL read only
the kind. Unfolded, its fields SHALL read under its label, a step in. A click anywhere in its value
column SHALL select the element value, whose key SHALL be drawn there once.

#### Scenario: The type names the kind
- **WHEN** a ChatLinkConfig writes `identity=<ChatIdentity name="Jamie Rivera" … />`, its `identity`
  property typed `ChatIdentity`, and the reader unfolds it
- **THEN** the header line SHALL read `Identity`, the icon when the host draws icons, and no kind,
  and `Name` SHALL be the first field under it

#### Scenario: The type leaves the kind open
- **WHEN** a ChatLinkConfig writes `standaloneAppearance=<FocusedStandaloneChatAppearance … />`, the
  property typed by the abstract `StandaloneChatAppearance`, `FocusedStandaloneChatAppearance` has no
  label, and the reader unfolds it
- **THEN** the header line SHALL read `Standalone appearance` and the chip
  `Focused standalone chat appearance`, and the next line SHALL be its first field

#### Scenario: Nothing visible in the value column
- **WHEN** the host draws no icons and the reader unfolds `identity` as above, then clicks the empty
  value column of its header line
- **THEN** the `ChatIdentity` element value SHALL be selected

### Requirement: A kind's hover card is on its icon and chip
On an element value's header line the kind's hover card SHALL show on its icon and its kind chip.
When neither shows, the label's hover card SHALL give the kind's name as written after the
property's name.

#### Scenario: A label's card names the kind
- **WHEN** the host draws no icons and the pointer rests on the label `Identity` of an
  `identity=<ChatIdentity … />` value, `identity` typed `ChatIdentity`
- **THEN** the hover card SHALL give `identity` and `ChatIdentity`

### Requirement: A kind reads only what the property's type leaves open
Where an element value reads on its property's field or row, its kind SHALL read only what the
property's type leaves open. Taking the declared type without `?`, following an alias to what it
names and comparing last name segments: the element's own declaration reads no kind; a union whose
case the element is reads the case; anything else, a type the declaration table does not hold
included, reads the kind. A composition row SHALL always read its kind.

#### Scenario: An abstract base
- **WHEN** `standaloneAppearance` is typed `StandaloneChatAppearance?`, an abstract record, and holds
  a `FocusedStandaloneChatAppearance`
- **THEN** the kind SHALL read

#### Scenario: An alias of the record
- **WHEN** `type Who = ChatIdentity`, `identity` is typed `Who` and holds a `ChatIdentity`
- **THEN** no kind SHALL read

#### Scenario: An alias of a union
- **WHEN** `type Fill = Paint`, `background` is typed `Fill` and holds `<Paint.color color=#ffffff/>`
- **THEN** the case SHALL read, as `Color`

#### Scenario: A type the viewer cannot see
- **WHEN** a property the declaration table has no type for holds a `Contact`
- **THEN** the kind SHALL read, as `Contact`

### Requirement: A kind reads by its label or in words
Wherever the reading names an element's kind outside code, it SHALL read the kind's visualizer
`label` when set, and otherwise its name, or a case-qualified kind's case, in words as "A case's
words come from its name" gives a case's, with its exceptions (a plain kind has no siblings to
collide with); its `aria-label` SHALL read the same. Its hover card, an
element read as its tags, a declaration and Source SHALL keep the written name.

#### Scenario: A labelled kind
- **WHEN** `visualizer FocusedStandaloneChatAppearance = <ElementVisualizer label="Focused" />`
- **THEN** its chip SHALL read `Focused`, and its hover card SHALL name
  `FocusedStandaloneChatAppearance`

#### Scenario: Kinds in words
- **WHEN** rows and chips name `WelcomeInitialExperience`, `LinearGradient`, `NPSQuestion` and
  `Finish.carryOn`, none labelled
- **THEN** they SHALL read `Welcome initial experience`, `Linear gradient`, `NPSQuestion` and
  `Carry on`

### Requirement: A visualizer chooses which element values start open
Until `folded` is set, an element value that is a fold unit SHALL start open when its property's
resolved visualizer says `open=true`, folded when it says `open=false`, else as its kind's resolved
`open` says, else by the viewer's own rule. `open` SHALL NOT change a value read on its field's
line, a list or a non-element value, and analysis SHALL NOT flag it there. Once `folded` is set, it
alone SHALL decide, and `open` SHALL NOT reach a unit an edit adds later.

#### Scenario: A property that starts open
- **WHEN** ChatLinkConfig's visualizer lists `standaloneAppearance` with `open=true`, its value is
  too long for its field's line, and the host sets no `folded`
- **THEN** the standalone appearance SHALL read open in the config's inspector

#### Scenario: A property's choice wins over its kind's
- **WHEN** `visualizer Appearance = <ElementVisualizer open=true />`, a Link's visualizer lists
  `fallback` with `open=false`, and the Link writes `look` and `fallback`, both Appearances too long
  for their lines
- **THEN** `look` SHALL read open and `fallback` folded

#### Scenario: A deep value that starts open
- **WHEN** `Finish`'s property `screen` is listed with `open=true` and a Survey group's `finish`,
  deep, is unfolded, and the host sets no `folded`
- **THEN** `screen` SHALL read as an open group

#### Scenario: A short value keeps its line
- **WHEN** `brand` is listed with `open=true` and holds `<BrandStyle brandColor=#2563eb
  onBrandColor=#ffffff />`, which reads on its field's line
- **THEN** it SHALL read on its line and not as an open value

#### Scenario: The host's folds win
- **WHEN** the host sets `folded` saved from an earlier `nx-fold` that lists `standaloneAppearance`'s
  element, whose property says `open=true`
- **THEN** it SHALL read folded

### Requirement: An inspector's element values are fold units
Each property's element value in the tree that an inspector reads as a field (its tag holding
properties alone, no comment among them) and not on its line SHALL be a fold unit keyed by its
element, drawn or not. It SHALL start folded by the viewer's own rule, be in `folded` while folded,
and fold by its chevron, `collapseAll` and `expandAll`, the reader's changes firing `nx-fold`; its
key SHALL follow a moved item and drop with its value.

#### Scenario: Keeping an opened value across views
- **WHEN** the reader unfolds an Agent value in an inspector, the host keeps `folded` from `nx-fold`,
  shows Source, then shows Visual again setting that `folded`
- **THEN** the Agent value SHALL read open and no `nx-fold` SHALL fire

#### Scenario: Expanding everything
- **WHEN** an inspector reads a shut Agent value and a short Thickness value on its line, and the host
  calls `expandAll`
- **THEN** the Agent value SHALL read open, the Thickness SHALL stay on its line, and `folded` SHALL
  be empty

#### Scenario: Collapsing everything
- **WHEN** a visualizer starts the Agent value open and the host calls `collapseAll`
- **THEN** the Agent value SHALL read folded and its key SHALL be in `folded`

#### Scenario: Values in closed inspectors
- **WHEN** no inspector is open, a Link's `agent` value, too long for its line, has a visualizer that
  starts it open, and the host calls `collapseAll`
- **THEN** `folded` SHALL list the Agent value's key, and opening the Link's inspector SHALL show it
  folded

### Requirement: An inspector shows unset properties on request
When an inspector's element's type declares properties it does not show, its last line SHALL read
`Show`, the number of them and `unset`, as `Show 3 unset`; pressing it SHALL show them as fields in
their places and turn the line into `Hide unset`, which hides them again, and the inspector SHALL
forget the choice when it closes. Tab from the inspector's last field SHALL reach that line.

#### Scenario: Reaching the line by Tab
- **WHEN** focus is on the last field of a Card's inspector and the reader presses Tab
- **THEN** focus SHALL be on the `Show N unset` line

### Requirement: A property the element does not write reads as an empty value
A property the element does not write SHALL show as an empty value with a dashed outline and its
default, if any, as a quiet placeholder, else, for text, "Add" and its label, as `Add description`;
setting it SHALL write it. A menu on a written property SHALL offer Reset to default or Remove as
the row menu does.

#### Scenario: An unset description
- **WHEN** a Card with no default for `description` does not write it and the reader shows its unset
  properties
- **THEN** `Description` SHALL read beside an empty dashed value reading `Add description`

### Requirement: Inspector labels carry hover cards, not tooltips
No label or field of an inspector SHALL carry a browser tooltip; a label's hover card SHALL give the
property's name as written in source.

#### Scenario: A label's hover card
- **WHEN** the pointer rests on the label `Center X` of Star's `cx`
- **THEN** a hover card SHALL give `cx` and no browser tooltip SHALL show

### Requirement: A value read on its line is not a fold unit
An element value read on its field's line SHALL NOT be a fold unit: its chevron SHALL open it while
its inspector is open, and `collapseAll` and `expandAll` SHALL leave it on its line.

#### Scenario: A short value opened by its chevron
- **WHEN** the reader opens a short Thickness value by its chevron, closes the inspector and opens it
  again
- **THEN** the Thickness SHALL read on its line, and `folded` SHALL not have changed

## MODIFIED Requirements

### Requirement: The inspector shows properties as labeled fields
An inspector SHALL show, as a field, each property its element writes and its title property
whether written or not, one to a line, in the resolved property order, with no group headings; the
`title` and `id` properties SHALL read as fields too. A field SHALL show the property's resolved
label on the left and its value on the right; a field's label SHALL show no icon; the labels SHALL
share a column as wide as the longest, up to about 40% of the inspector, and a longer label SHALL
wrap. A value over several lines, as a list of elements, SHALL read under its label, a step in; an
element value SHALL read as "An element value reads on one header line" says. A boolean SHALL read
as a checkbox beside its label.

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

#### Scenario: An element value under its label
- **WHEN** a ChatLinkConfig's inspector reads `identity=<ChatIdentity name="Jamie Rivera" … />`, its
  `identity` property typed `ChatIdentity`, and the reader unfolds it
- **THEN** `Identity` SHALL read on its header line and `Name` SHALL read under it, a step in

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
  SHALL read `Color` and the color, `background` typed `Paint`, and dragging the `Width` label SHALL scrub `width` in that Rect

### Requirement: An element value reads as a field that unfolds
A property whose value is an element SHALL read as a field on the header line "An element value
reads on one header line" describes: the element's icon, its kind when the property's type leaves
it open, and, folded, the value it is named by. It SHALL unfold into a nested group of that
element's fields, edited as an inspector's fields are.

#### Scenario: Unfolding a paint
- **WHEN** a Circle writes `fill=<Paint.linearGradient x1=0 y1=0 x2=100 y2=0 stops={ … } />`, `fill`
  typed `Paint`, and the reader unfolds its `Fill` field
- **THEN** its header line SHALL read `Fill` and the chip `Linear gradient`, a nested group SHALL show
  the paint's fields, and changing `x2` SHALL edit `x2` in that paint

### Requirement: A folded element value is named as a row is
A folded element value, in an inspector or as a folded group on a property's row, SHALL be named by
the rule that names a row, or else, when it sets just one thing on one line, by that value, as a
paint by its color, or else by the summary that "A folded element value sums up what it sets"
describes. It SHALL read after its kind when its kind reads, and directly after its icon otherwise.

#### Scenario: A folded value named by its one setting
- **WHEN** a property typed by the abstract `Item` holds, folded, a `Note` whose visualizer sets
  `inline=false` and which writes only `text="Call back"`
- **THEN** its field SHALL read `Note` and `Call back`

#### Scenario: The type names the kind
- **WHEN** the property is typed `Note` instead
- **THEN** its field SHALL read its label and `Call back`, and no kind

### Requirement: A short element value reads on its field's line
An element value that holds only properties, one to four, each one simple value on one line (a
number, a boolean, a color, a case, a reference, or a string of at most 24 characters), SHALL read
its set properties on its field's line, each its label and its value, edited and scrubbed there,
wrapping where the line runs out. Its visualizer's `inline`, when set, SHALL decide instead: `true`
for any one-line properties, `false` never. A sole property, or the title, reads without its label.

#### Scenario: A visualizer keeps a value off its line
- **WHEN** a property typed by the abstract `Item` holds a `Note` that sets two short strings, and
  `Note`'s visualizer sets `inline=false`
- **THEN** its field SHALL read folded, with the chevron and the kind `Note`, and not its properties

### Requirement: An element value on its line reads the kind its type leaves open
On its field's line an element value's kind SHALL read only what the property's type leaves open,
as "A kind reads only what the property's type leaves open" says: nothing for the record the type
names, and the case alone, in words, for a case of the union it names. Its chevron SHALL still
unfold it into the nested group, where the properties it does not set are, under its header line,
whose chip SHALL read what its line read.

#### Scenario: A case of the property's union
- **WHEN** Drawing writes `background=<Paint.color color=#ffffff/>`, `background` typed `Paint`
- **THEN** Background SHALL read `Color` and the color on its line, and unfolded its header line SHALL
  read `Background` and the chip `Color`

### Requirement: A case reads as its name in words
Where the reading shows a value in a row, an inspector field, a value on its field's line, an item of
a list or a summary, a union case SHALL read as a chip with its name in words, however source writes
it: bare, qualified, under an import alias or braced, with no braces and no visible qualifier. The
hover card SHALL read `(case) Union.case` and the case's doc, as "The reading shows hover cards"
says. Elsewhere a case SHALL read as written. A case-qualified element's kind SHALL read as "A kind
reads by its label or in words" says.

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

#### Scenario: An element value's kind reads its case in words
- **WHEN** a field typed `Paint` holds `<Paint.color color=#2563eb/>`
- **THEN** its kind SHALL read `Color`

### Requirement: A folded element value sums up what it sets
A folded element value that nothing names by title, text, id or sole setting SHALL read a quiet
summary after its kind, or after its icon when no kind reads: the first three of its set properties,
in inspector order, whose value reads on one line as text, a case, a name or a named element value,
each as its field reads it, joined by ` · `, cut and faded as a title is. Numbers, booleans and
colors SHALL NOT enter it. A click on it SHALL select the element value. A composition row SHALL NOT
read a summary.

#### Scenario: A folded value with a title
- **WHEN** a `Preview` whose visualizer has `title=title` writes `title="Northwind Bakery"` and a
  description, as the value of a property typed by the abstract `Card`, folded
- **THEN** its field SHALL read `Preview` and `Northwind Bakery`, and no summary

#### Scenario: A folded value sums up its text
- **WHEN** a property typed by the abstract `Action` holds, folded, `<Booking host="orders@example.com"
  duration={30} label="Book a pickup" minimumNoticeMinutes={60} maxDaysAhead={21} />`, whose type has
  no visualizer title
- **THEN** its field SHALL read `Booking` and, quieter, `orders@example.com · Book a pickup`

#### Scenario: A folded value whose type names it
- **WHEN** the same `Booking` is the value of `booking`, typed `Booking`
- **THEN** its field SHALL read `Booking`, its label, and, quieter, `orders@example.com · Book a
  pickup`, with no kind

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
- **WHEN** a property typed by the abstract `Look` holds, folded, an `Appearance` whose `identity` is
  a `Contact` titled by `name="Northwind Bakery"`, whose `action` is `<Action.go label="Order ahead" />`
  and whose `brand` and `background` are elements with no title, text or id that each set two colors
- **THEN** its field SHALL read `Appearance` and, quieter, `Northwind Bakery · Order ahead`

#### Scenario: A value named by its one setting enters by it
- **WHEN** a property typed by the abstract `Ending` holds, folded, `<Screen headline="See you soon"
  primaryAction=<Action.go label="Keep chatting" /> />`, and `Screen` has no visualizer title
- **THEN** its field SHALL read `Screen` and, quieter, `See you soon · Keep chatting`

### Requirement: A summary looks one level into an unnamed element value
In a summary, a property whose element value is not named, as "A named element value enters a
summary by its name" says, SHALL lend the values that value's own summary reads, each
counted toward the three, one level down only.

#### Scenario: A summary looks one level into an unnamed value
- **WHEN** a property typed `Finish` holds, folded, `<Finish.carryOn screen=<Screen eyebrow="Thanks"
  headline="See you soon" body="Your answers are in." primaryAction=<Action.go label="Keep chatting" />
  /> />`, and neither `Finish` nor `Screen` has a visualizer title
- **THEN** its field SHALL read `Carry on` and, quieter, `Thanks · See you soon · Your answers are in.`

### Requirement: An element value that holds an element value reads as a folded group
An element that is a property's value and one of whose properties' values is an element, or a list
that holds one, is deep. A deep element SHALL NOT read as a line, and nor SHALL any element that
holds it. In the group reading it SHALL read as a group, never as its tags, keyed by its element,
with no property on its header, folded or open. It SHALL start folded unless a visualizer starts it
open, as "A visualizer chooses which element values start open" says. An element value with no
element in it SHALL read as it does today.

#### Scenario: A survey's completion reads folded
- **WHEN** an `Experience` row's `flow` property holds `<Survey title="Studio survey"
  finish=<Finish.carryOn screen=<Screen eyebrow="Thanks" headline="See you soon" body="Your answers
  are in." primaryAction=<Action.go label="Keep chatting" /> /> />>` holding a step, so its field
  reads the Survey below it as a group, `finish` typed `Finish`, the host sets no `folded`, no
  visualizer sets `open`, and the reader unfolds the Survey, itself deep and so folded at first
- **THEN** Survey's `finish` row SHALL read the fold control, `Carry on` and, quieter,
  `Thanks · See you soon · Your answers are in.` on one line, cut and faded where the pane ends
- **AND** no `<`, `/>` or `screen=` SHALL read on that row

#### Scenario: A deep value that fits the pane still folds
- **WHEN** the same document is read in a pane wide enough for the whole `finish` value on one line
- **THEN** `finish` SHALL still read as a folded group, not as a line, and its row SHALL read
  `Thanks` once

#### Scenario: A deep value's header holds no properties
- **WHEN** the reader unfolds `finish` and its `screen` in a pane wide enough for each value's
  properties on its header line
- **THEN** the `screen` group's header SHALL read no properties, and `eyebrow`, `headline`, `body`
  and `primaryAction` SHALL each read on a row of their own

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
A deep element an inspector draws as an element value field SHALL read as that field does, a fold
unit as "An inspector's element values are fold units" says, shut until its chevron, a selection or
a visualizer opens it. A deep element that cannot read as a group (a comment among its attributes,
or a value a row cannot show) SHALL read as written, as such an element does today, SHALL NOT start
folded and SHALL NOT enter `folded`.

#### Scenario: A deep value in an inspector
- **WHEN** a composition row's inspector reads a property typed `Finish` whose value is
  `<Finish.carryOn screen=<Screen eyebrow="Thanks" … /> />`, its tag holding properties alone, the
  host sets no `folded` and no visualizer sets `open`
- **THEN** the property's field SHALL read shut, its chevron, `Carry on` and its summary
- **AND WHEN** the reader then folds anything else
- **THEN** `folded` SHALL list its key

#### Scenario: A deep value that cannot be a group
- **WHEN** a property's deep element value has a comment among its attributes
- **THEN** it SHALL read as written, its tags included, and `folded` SHALL NOT list its key

### Requirement: A folded element value group reads on its property's row
A folded group that is a property's element value SHALL read on its property's row, in the value
column: its fold control, its icon, its kind when the property's type leaves it open, by its label
or in words, and the value it is named by. Unfolded, it SHALL read under its property's name, a step
in, a row to each of its properties.

#### Scenario: Unfolding a deep value
- **WHEN** a `Survey` group's `finish` row, typed `Finish`, holds the folded `<Finish.carryOn
  screen=<Screen … primaryAction=<Action.go label="Keep chatting" /> /> />`, `screen` typed `Screen`
  and `primaryAction` typed `Action`, and the reader unfolds it
- **THEN** a row `screen` SHALL read, folded, no kind and `Thanks · See you soon · Your answers are
  in.`, and unfolding it SHALL show rows `eyebrow`, `headline`, `body` and `primaryAction`, the last
  reading `go`, kept as written as a name of three characters or fewer, and `Keep chatting` as a line on its row

### Requirement: The host and the reader share the folds
Until the host or the reader folds anything, each run, each declaration in it, each long comment
block, each element value holding an element value that reads as a group and each inspector element
value that is a fold unit SHALL be folded and everything else open, so the content
comes first, except where a visualizer's `open` chooses otherwise, as "A visualizer chooses which
element values start open" says. `folded` SHALL hold the keys of what is folded; setting it SHALL
fold exactly those, and `undefined` SHALL restore the defaults. `collapseAll` and `expandAll` SHALL
fold and unfold everything, inspector element values included, and each change the reader makes
SHALL fire `nx-fold` with the keys folded.

#### Scenario: The host sets the folds
- **WHEN** the host sets `folded` to the key of one group
- **THEN** that group alone SHALL be folded; runs, long comments, element values that hold element
  values and inspector element values SHALL read open; and no `nx-fold` SHALL fire

#### Scenario: Nothing folded
- **WHEN** the host sets `folded` to an empty list
- **THEN** everything SHALL read open, inspector element values included

#### Scenario: Back to the defaults
- **WHEN** the host sets `folded` to `undefined` after the reader folded several units
- **THEN** each unit SHALL read as its default says, visualizer `open` included

### Requirement: Selecting opens the element values that hold the selection
Selecting, by the host's `selection`, a node that an element value shut in an inspector keeps from
being drawn SHALL open every element value that holds it, as well as the inspector and every folded
group that holds it, so the node reads selected on screen. A node already drawn, as a property of a
short value read on its field's line, SHALL open no value. The values it opens SHALL leave `folded`
and fire `nx-fold` with the selection, as the groups it opens do.

#### Scenario: The host selects into a folded value
- **WHEN** a Holder's inspector reads its `box` value `<Box a=1 b=2 c=3 d=4 e=5 />` shut, too long for
  its field's line, and the host sets `selection` to the key of that Box's `a` property
- **THEN** the inspector and the `box` value SHALL open, `a`'s field SHALL read selected and be
  scrolled into view, `folded` SHALL no longer list the Box's key, and `nx-fold` SHALL fire with
  that selection

#### Scenario: A short value's property is already drawn
- **WHEN** a Panel's inspector reads its `badge` value `<Badge label="new" count=3 />` shut, its
  properties on its field's line, and the host sets `selection` to the key of that Badge's `label`
- **THEN** `label` SHALL read selected on that line, the `badge` value SHALL stay shut, and no
  `nx-fold` SHALL fire

#### Scenario: Two values deep
- **WHEN** the host selects a property of an element value held by another element value, both shut
  in an inspector, the outer one deep
- **THEN** both values SHALL open, the property SHALL read selected, `folded` SHALL list neither and
  `nx-fold` SHALL fire once
