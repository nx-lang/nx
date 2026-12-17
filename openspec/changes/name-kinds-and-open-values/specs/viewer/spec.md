## ADDED Requirements

### Requirement: An unfolded element value reads its kind on its property's line
An unfolded element value in an inspector SHALL read one header line (its chevron, the property's
label, a kind chip, its menu) with its fields under it, a step in. The kind chip SHALL read only what
the property's type leaves open: none for the record or component the type names, the kind for a
base, an abstract record or a union. A folded element value SHALL read the same line followed by
what it is named by or its summary.

#### Scenario: The type names the kind
- **WHEN** a ChatLinkConfig's appearance writes `identity=<ChatIdentity name="Jamie Rivera" … />`, its `identity` property is typed `ChatIdentity`, and the reader unfolds it
- **THEN** the header line SHALL read `Identity` and no kind, and `Name` SHALL be the first field under it

#### Scenario: The type leaves the kind open
- **WHEN** a ChatLinkConfig writes `standaloneAppearance=<FocusedStandaloneChatAppearance … />`, the property is typed by the abstract `StandaloneChatAppearance`, and the reader unfolds it
- **THEN** the header line SHALL read `Standalone appearance` and a chip for the kind, and no line SHALL follow it that reads only the kind

### Requirement: A kind reads by its label or in words
Wherever the reading names an element's kind outside code (a kind chip, a row's or a group's kind, a
folded value's header), it SHALL read the kind's visualizer `label` when set, and otherwise the kind's
name in words by the rule that derives a property's label from its name (a case-qualified kind as its
case in words). The hover card of a kind SHALL give its name as written. A group read as written, and
Source, SHALL keep the written name.

#### Scenario: A labelled kind
- **WHEN** `visualizer FocusedStandaloneChatAppearance = <ElementVisualizer label="Focused" />`
- **THEN** its chip SHALL read `Focused`, and its hover card SHALL name `FocusedStandaloneChatAppearance`

#### Scenario: A kind in words
- **WHEN** `WelcomeInitialExperience` has no label
- **THEN** its kind SHALL read `Welcome initial experience`

### Requirement: A visualizer chooses which element values start open
Until the host or the reader folds anything, an element value SHALL start open when its property's
visualizer says `open=true`, folded when it says `open=false`, and otherwise as its kind's visualizer
`open` says, and otherwise by the viewer's own rule. This applies to element values in inspectors
and to element values read as groups. The host's `folded` and `opened`, `collapseAll`, `expandAll`
and the reader's folds SHALL override it.

#### Scenario: A property that starts open
- **WHEN** ChatLinkConfig's visualizer lists `standaloneAppearance` with `open=true`, and the host sets no fold state
- **THEN** the standalone appearance SHALL read open in the config's inspector

#### Scenario: A kind that starts folded
- **WHEN** `visualizer Agent = <ElementVisualizer open=false />` and a link's assistant writes an Agent value
- **THEN** that value SHALL read folded to its header line

### Requirement: An inspector's element values are fold state
Which element values in an inspector are open SHALL be fold state the host can read and set. `folded`
SHALL list the keys of element values that would start open and are folded, and a new property
`opened` SHALL list the keys of element values that would start folded and are open. Each change the
reader makes SHALL fire `nx-fold` with both. Setting `opened` to `undefined` SHALL mean none, so a
host that keeps only `folded` keeps working.

#### Scenario: Keeping an opened value across views
- **WHEN** the reader opens an Agent value that starts folded, the host keeps `folded` and `opened` from `nx-fold`, shows Source, then shows Visual again setting both
- **THEN** the Agent value SHALL read open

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
value over several lines, as a list of elements, or an unfolded element value SHALL read under its
label, a step in; an unfolded element value SHALL read its header line as "An unfolded element
value reads its kind on its property's line" says, with its fields under it. A boolean SHALL read as a checkbox beside its label. A property the element does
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

### Requirement: An element value on its line reads the kind its type leaves open
On its field's line an element value's kind SHALL read only what the property's type leaves open:
nothing for the record the type names, and the case alone for a case of the union it names. Its
chevron SHALL still unfold it into the nested group, where the properties it does not set are,
under the header line "An unfolded element value reads its kind on its property's line" gives it.

#### Scenario: A case of the property's union
- **WHEN** Drawing writes `background=<Paint.color color=#ffffff/>`, `background` typed `Paint`
- **THEN** Background SHALL read `color` and the color on its line, and unfolded its header line SHALL
  read `Background` and the chip `Color`

### Requirement: The host and the reader share the folds
Until the host or the reader folds anything, each run, each declaration in it, each long comment
block and each element value holding an element value SHALL be folded and everything else open, so
the content comes first, except where a visualizer's `open` chooses otherwise, as "A visualizer
chooses which element values start open" says. `folded` SHALL hold the
keys of what is folded and `opened` the keys of what would start folded and is open; setting them
SHALL fold exactly what they say, and `undefined` for both SHALL restore the defaults. `collapseAll` and `expandAll` SHALL fold and unfold everything, and each change the reader
makes SHALL fire `nx-fold` with both lists.

#### Scenario: The host sets the folds
- **WHEN** the host sets `folded` to the key of one group
- **THEN** that group alone SHALL be folded, runs, long comments and element values that hold element
  values SHALL read open, and no `nx-fold` SHALL fire
