## MODIFIED Requirements

### Requirement: The reading folds
An element read as a group and a top-level declaration written over several lines SHALL each fold:
a group to its header, followed by its title's value when its visualizer names a title and otherwise
by how many properties and children it hides, cut to one line; a declaration to its first line.
`if` and `for` blocks SHALL NOT fold.

#### Scenario: A folded group
- **WHEN** the reader folds a group whose visualizer names `title` as its title and which sets
  `title="Ship the site"`
- **THEN** the group SHALL show its header and `Ship the site`, and none of its rows

#### Scenario: A folded group counts its children
- **WHEN** the reader folds a group with no title that holds an element, a comment, an `if` writing
  two elements and an `else` writing one, a `for` writing one, and a match with two arms writing one
  each
- **THEN** the group SHALL show its header and `7 children`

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
source-edits capability defines it (a top-level `let`, a parameter, a state field, a member chain on
one, or an `env.` read), SHALL instead read as a token: a chip with the name as written, in the code
font, without braces. An action value SHALL show the action icon. Any other expression SHALL read as
written, code-styled, and open in Source.

#### Scenario: An expression keeps its braces
- **WHEN** a Box writes `w={1 + 2}` and `label="plain"`
- **THEN** its `W` field SHALL read `{1 + 2}`, its braces quiet and its tokens in their code colors,
  and its `Label` field SHALL read `plain`

#### Scenario: A reference to an element value
- **WHEN** an `AssistantConfig` writes `agent={brightfieldAgent}`, and `let brightfieldAgent: Agent =
  <Agent … />` is declared in the document
- **THEN** its `Agent` field SHALL read the token `brightfieldAgent` without braces, and its Go to
  arrow SHALL select `brightfieldAgent`'s value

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
value of the source-edits capability, or adding the property with it when unset; choosing the
current value's row SHALL fire nothing. Choosing the `Default` row SHALL leave the attribute out, as
Reset to default does, or, on an unset property, add nothing. The field SHALL then read the name as
a token, muted as stale, until the host sets a newer tree.

#### Scenario: Binding a padding to a token
- **WHEN** the reader opens the popover of `padding=8` and chooses `env.space.md`
- **THEN** the element SHALL fire `nx-edit` setting the name `env.space.md`, and the field SHALL
  read the token `env.space.md`, without braces

#### Scenario: Adding an unset property as a token
- **WHEN** a Card does not write `background`, typed `Color`, and the reader shows its unset
  properties, opens the popover of `Background` and chooses `env.color.surface`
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

## ADDED Requirements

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
Until the host or the reader folds anything, each run, each declaration in it and each long comment
block SHALL be folded and everything else open, so the content comes first. `folded` SHALL hold the
keys of what is folded; setting it SHALL fold exactly those, and `undefined` SHALL restore the
defaults. `collapseAll` and `expandAll` SHALL fold and unfold everything, and each change the reader
makes SHALL fire `nx-fold` with the keys folded.

#### Scenario: The host sets the folds
- **WHEN** the host sets `folded` to the key of one group
- **THEN** that group alone SHALL be folded, runs and long comments SHALL read open, and no
  `nx-fold` SHALL fire

### Requirement: Folds follow the selection
Selecting a node folded away SHALL unfold what hides it. Folding a unit that holds the selection, by
the reader, `collapseAll` or the host, SHALL keep it folded and select the outermost folded unit
still drawn that holds the selection, or clear the selection when that unit is a run, which is not a
node. `nx-fold` SHALL carry the selection that results.

#### Scenario: Collapsing everything over the selection
- **WHEN** a property inside a group is selected and the host calls `collapseAll`
- **THEN** the outermost folded group still drawn that holds it SHALL be selected, and `nx-fold`
  SHALL carry that selection

### Requirement: A token shows its color and goes to its name
A token SHALL show a swatch before its name when the `let` it names is a literal color or an element
whose visualizer formats a property as a color, or when its suggestion previews a color. When the name starts from a declaration of this document, the token SHALL
show a quiet Go to arrow while under the pointer or selected, and its menu SHALL offer Go to and the
name; either SHALL select the value it names. The menu SHALL also offer Show in Source, and Replace
with value when `editable` is set.

#### Scenario: Going to a name from its arrow
- **WHEN** Star writes `fill={blue}`, `blue` is a top-level `let` of the document, and the reader
  clicks the Go to arrow on Star's `Fill` token
- **THEN** `blue`'s value SHALL be selected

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

### Requirement: A token opens its named values or its value
A click on a token, other than on its Go to arrow, SHALL open its property's named-values popover
when it offers any, and otherwise select the property. Replace with value in a token's menu SHALL
open the property's own editor holding the token's preview; committing SHALL fire `nx-edit` setting
that value over the token, and cancelling SHALL leave it. A token whose preview the editor does not
take, or a color outside sRGB, SHALL NOT offer Replace with value.

#### Scenario: A click on a token
- **WHEN** a Card writes `padding={env.space.md}`, whose property offers named values, and the
  reader clicks the token's name
- **THEN** the named-values popover SHALL open with `env.space.md` marked

### Requirement: Long comments start folded
A comment block over three lines, a run of line comments with no blank line between them or a block
comment, SHALL fold as a unit of the reading, keyed by its first comment, and SHALL start folded. Folded,
it SHALL read its first sentence, without comment markers and with line breaks as spaces, in the
prose font, cut to one line, then a quiet `+N lines`, `N` the block's lines after its first; a click
on either SHALL unfold it. A block inside a folded run SHALL fold with the run alone.

#### Scenario: A long comment at the top
- **WHEN** a document starts with twelve `//` lines whose first sentence is `The showcase's main link:
  Brightfield Advisory, a made-up firm giving small businesses part-time finance help (cash flow,
  monthly reviews, a financial health check).`, then a blank line and a `let` value, and the host
  sets no `folded`
- **THEN** the comment SHALL read on one line, cut where the pane ends, followed by `+11 lines`, and
  the `let` SHALL start on the next line

#### Scenario: Opening a long comment
- **WHEN** the reader clicks that comment's `+11 lines`
- **THEN** all twelve lines SHALL read as written and `nx-fold` SHALL fire without the comment's key

#### Scenario: A short comment stays open
- **WHEN** a group holds a two-line comment between two rows
- **THEN** both lines SHALL read as written and no fold control SHALL show beside them

#### Scenario: The host's folds
- **WHEN** the host sets `folded` to a list that does not hold the long comment's key
- **THEN** the comment SHALL read open, and `collapseAll` SHALL fold it again

### Requirement: Prose and labels default to the UI font
Where the host sets no `--nx-viewer-prose-font-family`, prose SHALL read in the element's UI font,
`--nx-viewer-font-family` or else the system's UI font, not in the code font. Labels, kinds, cases
read in words, summaries, the line counting unset properties and strings read without their quotes
SHALL read in the prose font. Numbers,
colors, ids, names of values and braced expressions SHALL keep the code font.

#### Scenario: A host that sets no font
- **WHEN** a host sets none of the viewer's font properties and an inspector shows `Corner radius`
  beside `cornerRadius={CornerRadius.round}` and `Font` beside `font="Inter"`
- **THEN** `Corner radius`, `Font`, `Inter`, the case's `Round` and any comment SHALL read in the
  element's UI font

#### Scenario: A host that sets the prose font
- **WHEN** a host sets `--nx-viewer-prose-font-family` to `Geist`
- **THEN** labels, kinds, comments and text shown to people SHALL read in `Geist`, and a field
  holding `16` or `#1e3a8a` SHALL read in the code font

### Requirement: A case reads as its name in words
Where the reading shows a value in a row, an inspector field, a value on its field's line or a
summary, a union case SHALL read as a chip with the case's name in words, by the rule that derives a
property's label from its name, however source writes it: bare, qualified, under an import alias or
braced. It SHALL read with no braces or qualifier, and its hover card SHALL give the case as written
and its doc. Elsewhere a case SHALL read as written.

#### Scenario: A braced, qualified case
- **WHEN** a `ChatLinkConfig` writes `linkType={ChatLinkType.standalone}` and the reader opens its
  inspector
- **THEN** its `Link type` field SHALL read the chip `Standalone`, with no braces and no
  `ChatLinkType.`

#### Scenario: Words from a case's name
- **WHEN** fields hold `{MeetingTranscription.transcriptAndAiNotes}`,
  `{GradientDirection.to_bottom_right}` and the bare case `auto`
- **THEN** they SHALL read `Transcript and AI notes`, `To bottom right` and `Auto`

#### Scenario: Hover keeps the source's form
- **WHEN** the pointer rests on the chip `Standalone`
- **THEN** the hover card SHALL read the case as `ChatLinkType.standalone` and its doc

#### Scenario: A case in a declaration
- **WHEN** a type declares `mode: Mode = Mode.light` over several lines
- **THEN** the declaration SHALL read `Mode.light` as written

### Requirement: The case popover reads cases in words
The case popover, a segmented case editor included, SHALL read each case in words, its doc's first
paragraph after it, and typing in its filter SHALL keep the cases whose name in words or as written
holds what was typed. Choosing a case SHALL fire `nx-edit` with the case's name; the source SHALL
keep the author's form, a bare case bare and a qualified case with its qualifier and braces. Until
a newer tree, the chip SHALL read the chosen case in words, muted as stale.

#### Scenario: Choosing a case keeps its qualifier
- **WHEN** the host has set `editable`, the reader clicks the chip `Standalone` and chooses `Embedded`
  in the popover
- **THEN** the element SHALL fire `nx-edit` setting the case `embedded`, and the source SHALL then
  read `linkType={ChatLinkType.embedded}`

#### Scenario: Choosing a bare case keeps it bare
- **WHEN** `<Drink code="SPC" size=large />` is open and the reader chooses `Small` in the popover of
  `Size`
- **THEN** the source SHALL then read `size=small`

#### Scenario: Filtering by either name
- **WHEN** the reader types `ainotes` or `AI notes` in the popover of `transcription`
- **THEN** `Transcript and AI notes` SHALL stay in the list

### Requirement: A folded element value sums up what it sets
A folded element value in an inspector that nothing names, by title, text, id or sole setting, SHALL
read a quiet summary after its kind: the first three of its set properties, in inspector order,
whose value reads on one line as text, a case, a name or an element value so named, each as its field
reads it, joined by ` · `, cut and faded as a title is. Numbers, booleans and colors SHALL NOT enter
it. A click on it SHALL select the element value.

#### Scenario: A folded value with a title
- **WHEN** a `LinkPreview` whose visualizer has `title=title` writes `title="Brightfield Advisory"`
  and a description, as a property's value, folded
- **THEN** its field SHALL read its kind and `Brightfield Advisory`, and no summary

#### Scenario: A folded value sums up its text
- **WHEN** a property's value, folded, is `<SchedulingConfig host="host@showcase.invalid"
  duration={30} label="Book a call" minimumNoticeMinutes={60} maxDaysAhead={21} />`, whose type has
  no visualizer title
- **THEN** its field SHALL read `SchedulingConfig` and, quieter, `host@showcase.invalid · Book a call`

#### Scenario: A folded value sums up what its values are named by
- **WHEN** a property's value, folded, is a `SplitStandaloneChatAppearance` whose `identity` is a
  `ChatIdentity` titled by `name="Brightfield Advisory"` and whose `brand` and `background` are
  elements with no title, text or id
- **THEN** its field SHALL read `SplitStandaloneChatAppearance` and, quieter, `Brightfield Advisory`

#### Scenario: Cases in a summary
- **WHEN** a folded `MeetingConfig`, whose visualizer sets `inline=false`, sets
  `transcription={MeetingTranscription.transcriptAndAiNotes}` and
  `contactAccess={MeetingContactAccess.aiNotes}`
- **THEN** its summary SHALL read `Transcript and AI notes · AI notes`

#### Scenario: Rows keep their rule
- **WHEN** a `Star` row with no title, text or id writes `pointCount=5 fill={blue}`
- **THEN** its row SHALL read its icon and `Star` alone, with no summary
