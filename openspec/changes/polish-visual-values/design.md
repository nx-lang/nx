## Context

See proposal.md for the problem. What the code does today:

- **Comments.** The source tree has one `comment` node per line comment, one per `/* */` block
  comment and one per `<!-- -->` markup comment (`crates/nx-language-service/src/source_tree.rs`,
  `trivia`); a `///` run is a `docComment` node, read as its declaration's doc. The viewer folds only
  groups, multi-line top-level declarations and runs of supporting declarations; `readingRuns` in
  `packages/viewer/src/source.ts` takes a comment into a run only when it sits over a supporting
  declaration with no blank line between. A document that opens with a twelve-line comment, a blank
  line and a `let` value, as the document in the test did, therefore folds nothing.
- **Cases.** A case written `{LayoutMode.standalone}` is already a `case` node with the `braced`
  flag (`source_tree.rs`, `braced` and `member_access`), with a child node for its qualifier, and
  `targetOf` in `packages/viewer/src/edit.ts` already gives it the case editor. Only the reading is
  code-like: `writeValue` in `source.ts` draws any non-literal between its quiet braces and writes
  its nodes with `writeNodes`, qualifier included. `showValue` in `packages/viewer/src/editors.ts`
  keeps the qualifier when it shows a chosen case, and `caseOptions` lists cases by their written
  names. The viewer spec still says "a bare case" in "Values edit in place when the host allows it";
  the code already edits qualified and braced cases.
- **Keeping the author's form.** `crates/nx-language-service/src/source_edit.rs` already rewrites
  only the part after the last `.` of a qualified case ("A case written qualified, `{ Status.open }`,
  keeps its qualifier"), and writes a bare case bare. No edit change is needed.
- **Names.** `writeValue` draws a reference, member chain or `env.` read between quiet braces, and
  only `writtenField` marks the cell `reference-token` (`source.ts`); a row's title, a value on a
  field's line and list items draw the same braces without the mark. The token shown while a chosen
  name waits for its tree is built with braces in `packages/viewer/src/index.ts`. Go to lives in the
  token's menu, and a click on a token opens the named-values popover only when `editable` is set
  (`#tokenPlaceOf` in `index.ts`).
- **Folded element values.** `headValue` in `source.ts` names a folded value by `titleOf` /
  `computedTitleOf` (the visualizer's `title`), its text content, its id, or `soleSetting`. A value
  whose visualizer says `title=title` reads its title; a value with no title that is not `inlineable`
  (more than four properties, a long string, or element values) reads its kind alone.
- **Element values inside element values.** Two readings draw a property's element value. In an
  inspector, `writtenField` (`packages/viewer/src/source.ts:1160`) gives an element value whose tag
  holds properties alone (`nestable`) to `writeNested`, a field with a chevron, its kind and
  `headValue`, unfolding into a nested inspector; `inlineable` (`source.ts:1270`) keeps any value
  holding an element value off its line, so this reading never draws tags. Everywhere else (a
  `let`'s value, and a value an inspector cannot nest, such as `QuestionFlow`, which holds content,
  so its field reads it below as a group), the element reads by `shapeOf` (`source.ts:658`): a
  group (`writeSheet`), a line (`writeLine`, `source.ts:1907`) or as written. `lineable`
  (`source.ts:691`) takes an element as a line when each property's value fits a line, an element
  value counting when it is itself a line (`inlineValue`, `source.ts:671`), and keeps it a line even
  when measured not to fit if it shows one property at most (`source.ts:707`). `markFit` measures
  only elements whose holder is a group (`source.ts:638`), so a line inside a line never wraps on
  its own. A line that shares its line with a property's name draws `<` and `/>`, and
  `writeLineValue` (`source.ts:1719`) draws a property's line-shaped element value as another line.
  So `completion=<FlowCompletion.continue screen=<CompletionScreen … primaryAction=<CompletionAction.continue
  label="Continue to chat" /> /> />` in a `QuestionFlow` group reads in its row's value cell as one
  line of tags three deep: `FlowCompletion.continue` shows one property, so it stays a line however
  long. ReachMe's walkthrough hit this inside the `QuestionFlow` of a chat link's initial
  experience. `defaultFolded` (`source.ts:210`) folds runs and their declarations only.
- **Selection inside an inspector's element value.** `#select` in `packages/viewer/src/index.ts`
  (`index.ts:1769`), with `reveal`, opens the inspector of the selection's row (`#openDetailsKeys`,
  `index.ts:942`), and `#selectNode` (`index.ts:1863`) unfolds the entries of `#folded` that hold
  the key. An element value in an inspector opens through the private `#valuesOpen`
  (`index.ts:469`), which only its chevron changes (`#toggleValue`, `index.ts:1017`), and
  `writeNested` draws its fields only when that set holds its key (`source.ts:1216`). So a host
  that sets `selection` to a property of a folded value too long for its field's line gets an open
  inspector, a value still shut and nothing selected on screen (a short value draws its properties
  on its line, so they select); `folded` reads `[]` then, and the host has no property that opens
  the value. After a new tree, the selection moves to a folded unit that holds it only when that
  unit is in `#folded` (`index.ts:1418`).
- **The stale badge.** The toolbar is a sticky row of height 0 at the top of the frame, and the
  badge is absolutely placed in it, `top: 4px; right: 8px` (`styles.ts:22`, `index.ts:681`), so it
  floats over whatever the reading draws at its top right: a long first line, a row's title, a
  value. It shows half a second after `stale` is set, as the muting does (`styles.ts:62`), and
  `stale`'s setter and `attributeChangedCallback` toggle its `hidden` (`index.ts:1197`,
  `index.ts:1322`). Nothing in the shadow root carries a `part`, so a host cannot move or hide it.
  The viewer spec's "Stale for a moment" says showing or hiding the badge does not move the reading.
- **Fonts.** `:host` sets `font-family: var(--nx-viewer-font-family, system-ui, …)`
  (`packages/viewer/src/styles.ts:9`), so the element does not take the page's font unless the host
  sets that property; `.source` sets the code font for the whole reading. Labels (`.field-lead`), row
  kinds, row titles and `uitext` strings use `var(--nx-viewer-prose-font-family, inherit)`, which
  inherits the code font when the host sets nothing; `.nested-kind` uses the code font outright
  (`styles.ts:297`). Plain strings stay in the code font: only `uitext` strings are prose ("Values
  lose their quotes and keep a style", the `uiText.has(at)` branch of `writeValue`). The README
  documents the prose default as "the code's font" and does not list `--nx-viewer-font-family`.
  ReachMe's Visual view sets no `--nx-viewer-*` property; the playground sets
  `--nx-viewer-prose-font-family` to Geist (`sites/playground/src/app.css:406`).
- **Completions.** `completions` in `crates/nx-language-service/src/lib.rs` takes a URI and a
  position only, tries `environment_completions` (a text scan for `env.` paths) and
  `with_completions`, then matches the position context: `PropertyValue` gets
  `property_value_members`, and every other context, `MemberAccess` included, falls through to
  `general_completion_items`, about 440 items in the tested workspace. Measured against the parser:
  - inside closed braces, `{Kind.⟨cursor⟩}`, `{ Kind.⟨cursor⟩ }`, the multi-line form,
    `{ Kind.person Kind.⟨cursor⟩ }` and `{Kind?.⟨cursor⟩}` parse as a `MEMBER_ACCESS_EXPRESSION`
    with an empty `IDENTIFIER` the parser inserts, so `member_access_context` in
    `crates/nx-language-service/src/positions.rs` already resolves them to
    `MemberAccess { member: "" }`;
  - in a condition, `if mode == Mode.⟨cursor⟩ { … }`, the tree is `BINARY_EXPRESSION "mode == Mode"`
    followed by a sibling `ERROR "."`, and in a call argument, `g(Kind.⟨cursor⟩)`, the call holds the
    argument's `VALUE_EXPRESSION "Kind"` followed by `ERROR "."`; both resolve to `Expression`;
  - with the brace not yet closed, `kind={Kind.⟨cursor⟩ />`, the whole declaration is an `ERROR`
    (`Unresolved`); Monaco and VS Code close `{` as it is typed (`autoClosingPairs` in the editor
    assets' language configuration), so this is the rare form;
  - a bracket list `[Kind.a, Kind.⟨cursor⟩]` degrades to text, and NX has no unbraced expression
    after `let k =` or `if` outside braces.
  Doc links already complete `Type.` members through `nx_types::doc_link_candidates`.
- **Triggers.** `NX_COMPLETION_TRIGGER_CHARACTERS` in `packages/monaco/src/index.ts` is `["<", ":"]`
  and `crates/nx-lsp/src/lib.rs` advertises `[":", "<"]`. The protocol's `CompletionsRequest`
  (`packages/language-protocol/src/index.ts`) carries a position only, and so do the wasm binding
  (`bindings/wasm/native/src/lib.rs`, `snapshot_completions`), the Node binding behind
  `@nx-lang/sdk-node` and `packages/language-http` (`bindings/node/native/src/lib.rs`), and `packages/language-core`
  (`answer.ts`, `cache.ts`), so the service cannot tell a typed `.` from Ctrl+Space. Measured:
  `<div w=1.⟨cursor⟩ />` is `Unresolved`, and `<div>Done.⟨cursor⟩</div>` and `title="a.⟨cursor⟩"`
  are `Expression`, so a `.` trigger with no further change would open the general list there.

## Goals / Non-Goals

**Goals:**
- Visual reads as a document: values in words where they are words, code where they are code.
- The viewer's changes are in the reading; the source tree and source edits stay as they are.
- Hosts keep control through the existing custom properties.
- A typed `.` opens completions only where it qualifies something.

**Non-Goals:**
- Folding or hiding comments in Source.
- Summaries on composition rows: a row keeps its one-value rule, as a design tool's layer list does.
- Server-side filtering of completions by the typed prefix.
- Member completion in a tag name or a type annotation (`<cl.`, `prop: cl.`), and in an unclosed
  brace or a bracket list.

## Decisions

### Long comments fold to their first sentence, at the top level and between rows

A comment block is a run of `comment` nodes with only line breaks between them (no blank line), or
one `/* */` or `<!-- -->` comment on its own. A block that spans more than three lines starts folded
in two places only: among the document's top-level declarations (a file's leading block included),
and between the rows of a group. Elsewhere comments read as today:

- a `///` doc comment, which is a declaration's doc, not a block;
- a comment inside code that reads as written (a declaration's or a function's body), which keeps
  the source's form;
- a comment among an element's attributes, drawn in its inspector;
- a comment inside a run of supporting declarations: the run folds it, and an open run shows it as
  written.

Folded, a block reads one line: its text with the markers dropped (`//` and one space after it,
`/*`, `*/`, a leading `*` on a line, `<!--`, `-->`) and line breaks as spaces, cut at the end of its
first sentence (the first `.`, `?` or `!` followed by white space or the end of the block, so
`example.com/page` and `1.5` do not end one), or, when no sentence ends in it, its first line. That
line reads in the prose font, faded where the pane cuts it, followed by a quiet `+N lines`, `N` the
block's source lines after its first. Its fold key is its first comment's key, so `folded`,
`nx-fold`, `collapseAll` and `expandAll` handle it as any other unit, and the fold control hangs
left of it as it does for groups. Selecting a comment folded away unfolds the block. A block is not
a node, so folding one that holds the selection clears the selection, as folding a run does.

*Alternatives:* fold only the leading block of a file (simplest, but a long note between rows reads
as badly); fold anywhere, inspectors and bodies included (a fold inside code that reads as written,
and inside an inspector with no left margin for the control); fold every comment to one line (hides
two-line notes that cost nothing); hide comments behind an icon (loses the first sentence, which
usually says what the file is). Three lines keeps the usual one- and two-line notes open.

### A case reads as its name in words, when its name is made of words

The chip text comes from `derivedLabel` in `packages/viewer/src/labels.ts`, the rule that turns
`outerRadius` into `Outer radius`, so `transcriptAndAiNotes` reads `Transcript and AI notes` and
`to_bottom_right` reads `To bottom right`; `ai` joins the acronym list for that, which also changes
derived property labels such as `aiNotes` (`AI notes`), as intended. A case keeps its written name
instead when the rule would mangle it:

- the name holds two capitals in a row (`GET`, `sRGB`, `HTTPMethod`): an abbreviation the author
  spelled on purpose;
- the name is three characters or fewer (`nps`, `sm`, `xl`, `md`): too short to tell a word from an
  abbreviation;
- two cases of the same union would read alike (`toLeft` and `to_left`): both keep their names.

Words made of letters and digits stay as the label rule writes them (`displayP3` reads
`Display p3`); a declared label can fix that later. The chip appears where the reading is a reading
(rows, inspector fields, values on a field's line, list items, summaries), not where source reads as
written. An element value's kind, `<Paint.color>`, still reads its case as written (`color`), since
it names a type, not a value.

The chip keeps every node: its text is the case in words, and the qualifier's node (`LayoutMode`,
or `cl.LayoutMode`) is drawn inside it as a `hidden` part, out of the accessibility tree, carrying
its key and text, so the reading still renders each node once and a host selecting the qualifier
selects the chip. The chip carries the case node's key and the case as written in an attribute
(`data-written`), which the filter and tests read.

The hover card is unchanged: `(case) Union.case` and the case's doc, as "The reading shows hover
cards" says, so the exact name stays one rest away.

*Alternatives:* the case name as written, without its qualifier (`standalone`): shorter, but still
code. The label rule for every name: `nps` reads `Nps` and `GET` reads `Get`. A label per case from a
visualizer: a union has no visualizer of its own today, and adding one is a language-library
change; declared labels can win over the derived words later. Dropping the qualifier's node: the
coverage test, which fails on any key not drawn exactly once, and a host selecting the qualifier,
would both break.

### Choosing a case keeps the author's form

The viewer keeps firing `setValue` with `{ kind: "case", name }`. `source_edit.rs` already keeps a
qualified case's qualifier and braces and writes a bare case bare. The viewer only changes what it
shows while it waits for the tree (`showValue`), to the chosen case in words.

*Alternative:* normalize to the bare form, which a property typed by the union accepts. Rejected: it
rewrites text the author did not touch, and a braced case inside an expression would not accept it.

### Names read as chips without braces

A name (reference, member chain, `env.` read) reads as a chip with the name as written, in the code
font, no braces; a swatch leads it as today. It does so wherever a case reads as a chip: a row's
title, an inspector field, a value on a field's line, an item of a list and a summary, and in the
token shown while a chosen name waits for its tree. Elsewhere, in code read as written, it keeps its
braces. Where the name starts from a declaration of this document, a Go to arrow shows under the
pointer and on selection, whether or not `editable` is set: going to a name is reading, not editing.
A click elsewhere on the chip opens the named-values popover when `editable` is set and the property
offers named values, and otherwise selects the property, as today. The menu keeps Go to, Replace
with value and Show in Source. Other braced expressions keep their quiet braces, so a computed value
still reads computed.

*Alternatives:* humanize names too (`Support agent`): rejected, a name is an identifier the reader
may search for in the named-values popover, and two names can humanize alike. Keep the braces:
rejected, the chip already says "this is a name", and braces read as code.

### A folded element value sums up its first few values

`headValue` keeps its order (title, text, id, sole setting) and gains a last step, for folded element
values in an inspector and folded deep element values in a group (see below) only: a quiet summary
of the first three set properties, in inspector order, whose value reads on one line as text, a case
(in words), a name, or a named element value, or, one level down, what an unnamed element value's
own summary reads. Which element values enter is stated once, in the delta's "A named element
value enters a summary by its name": a named element value is one `headValue` names by its title,
text or id, or by its sole setting when that setting's value would itself enter (text, a case or a
name), and it enters by that value, so `<Action.go label="Keep chatting" />` enters as `Keep
chatting`; every other element value is unnamed and lends one level down. Numbers, booleans and
colors are skipped: `30 · 60 · 21` says nothing without labels. The summary is a label, not a value,
so a click selects the element value rather than editing
a property. "A row names its element by one value" is modified to point at this step, so one
requirement states the rule.

*Alternatives:* a visualizer field that names the summary's properties (`summary=[host, label]`):
the most precise, but a change to `@nx/visualizer` and the visualizer-declarations capability for a
case the derived rule covers; it can come later and would win over the derived summary. The first
string only: misses cases and nested titles. A property count: what a folded group shows, and what
the reader in the test found unhelpful.

### An element value that holds an element value reads as a folded group

An element is *deep* when it is a property's value and one of its own properties' values is an
element, or a list that holds one. A deep element never reads as a line: `lineable` answers no for
it, so it reads as a group when `sheetable` allows, and so does every element holding it.

Each deep value has one fold state, owned by the reading that draws it:

- **Drawn by the group reading** (`writeSheet`): its default fold is folded. The structure is known
  from the tree alone, so `defaultFolded` adds its key beside the runs', and it folds and unfolds as
  any group does, through `folded`, `nx-fold`, `collapseAll`, `expandAll`, the fold control and the
  arrow keys, and unfolds when something inside it is selected.
- **Drawn by an inspector** (`writtenField` gives a `nestable` value of a composition row's
  attribute, or of a value already drawn that way, to `writeNested`, `source.ts:1174`): it stays on
  `valuesOpen` as any element value field does, shut by default, opened by its chevron or a
  selection, and never in `defaultFolded` or `folded`, so no `nx-fold` fires for it. `defaultFolded`
  tells the two apart from the tree: `rowAt` (`isComposition` and the tag) and `nestable` are both
  structural.
- **Not sheetable** (`sheetable` refuses a comment among its attributes or a value a row cannot
  show, `source.ts:718`): it reads as written, tags included, as such an element does today, and
  stays out of `defaultFolded`. This is the one place a deep value still reads as tags; no group
  reading is possible there, and folding written code to a line is a separate reading this change
  does not add.

A deep value's group puts no property on its header, folded or open: `inHeader`
(`source.ts:681`) answers no for an element that is a property's deep value, so every property
reads on a row of its own whatever the pane's width, and a folded header reads its kind and the
value it is named by once, never also the header properties that value repeats. Without this an
unwrapped `Screen` in a wide pane would read `Screen  eyebrow="Thanks"  …  primaryAction=<Action.go
… />` on its header, tags one level down, and folded it would read `Thanks` twice.

Folded, a deep element's group reads on its property's row, in the value column (`spansLines`
answers no for a folded group): the fold control, its icon, its kind as written
(`FlowCompletion.continue`), and the value `headValue` names it by, as a folded element value in an
inspector reads (title, text, id, sole setting, then the summary), instead of a count of rows; with
none of these and an empty summary (a value whose properties are numbers, colors or lists), its
header alone.
Unfolded, it reads under its property's name, a step in, as a group does today: a row to each
property, each by these same rules, so `screen` reads its own folded `CompletionScreen` and a
`CompletionAction.continue` with nothing deep in it stays a line on its row.

The summary looks one level down: a property whose element value is unnamed, by the rule above,
lends the values its own summary would read, counted toward the three. So the
folded `FlowCompletion.continue`, whose one property is an unnamed `CompletionScreen`, reads
`Thanks · See you on the mat · Your answers…`, and the same holds for that value folded in an
inspector (`writeNested`). One level keeps the summary about the value itself and bounds the work.

A deep value's holder is often deep too: ReachMe's `QuestionFlow`, a property's value holding
`completion=<…>`, is itself a deep element, so it also starts folded, reading its title or summary,
and its `completion` row reads folded once it is opened.

Only deep elements change. A short element value with no element in it (`<Thickness …/>`,
`<CompletionAction.continue label="Continue to chat" />`) keeps its line on its row, tags included;
making every element value fold is a larger change to the group reading than the walkthrough asks.

*Alternatives:* the inspector's element value field (`writeNested`) in a group's row: it reads the
same, but brings an inspector's labels, its `Show N unset` line and its own fold state
(`valuesOpen`, which the host cannot set and `collapseAll` and `nx-fold` do not cover) into a
reading that elsewhere names properties as written. Let a deep line wrap at its nested elements:
still tags, and still one property per line deep. Drop only the one-property exception in
`lineable`: a deep value measured not to fit would become an open group, but one that fits a wide
pane would still read as tags, and nothing would fold. Fold deep values without summing up nested
values: the folded `FlowCompletion.continue` would read its kind alone, which is what the reader
found unhelpful.

### Selecting opens the element values that hold the selection

With `reveal`, as when the host sets `selection`, `#select` opens the inspectors as today and, when
the selected node is still not drawn (`#rendered` lacks its key) and a shut element value holds it,
adds to `#valuesOpen` the key of every element value that holds it (by the tree, as `#isInside`
asks, not by comparing key strings, so `a.b` never counts as holding `a.bc.x`), then unfolds
`#folded` entries as today. A node already drawn opens nothing: a short value (`inlineable`,
`source.ts:1270`) draws its properties on its field's line (`writeInlineProperties`,
`source.ts:1345`), so selecting one there selects it without unfolding the value, and a host that
follows the editor's cursor does not leave short values open behind it. The render that opens
values goes through the same path as the render that opens inspectors and as `#toggleValue`:
behind `finishEditing` (if it refuses, nothing opens and the selection is answered as today) and
inside `#keepRow`, so the selected row keeps its place. Group folds, the new folded element-value
groups included, keep unfolding
through `#folded` and `nx-fold`; the values it opens in an inspector stay out of `folded`, as the
chevron's do, and fire no `nx-fold`. The selected value itself is not opened, only what holds it.
Without `reveal` (a redraw), nothing opens; a redraw whose selection sits inside a shut value,
after a new tree or the chevron shutting the value over it, selects that value, as it selects the
folded group that hides a selection (`index.ts:1418` looks among drawn element values as well as
`#folded`).

The host's `selection` is the trigger that matters. Go to's goal is a top-level `let` or its value
(`#referenceGoal`, `index.ts:4498`), never a node inside an inspector's element value, and the
arrow keys move among drawn units (`index.ts:1735`), so neither can land inside a shut value; the
requirement names neither.

*Alternatives:* put inspector value folds into `folded` and `nx-fold`: the host would get control,
but every host would have to carry keys it never set, `collapseAll` would shut every value field
in every open inspector, and the inspector's folds would mix with the reading's; selection is the
one thing the host needs and it already has it. A host-settable `valuesOpen`: a second fold
property to keep in step for one case. Select the shut value instead of the node inside it: the
host asked for a node and would get another, and `nx-select` would disagree with `selection`.

### The stale badge takes a row of its own

The toolbar becomes a row in flow above the reading, no longer sticky, holding the badge at its
right; it takes room only while the badge shows, and it appears with the badge, half a second after
`stale` is set (the delay the muting uses, so a tree that comes quickly moves nothing), and goes at
once. Today the half second is an animation delay on the badge's opacity (`styles.ts:64`) while
`stale`'s setter clears `hidden` at once (`index.ts:1200`); in flow, that badge would take its row
the moment `stale` is set, invisible. So the delay moves into the element: setting `stale` (by the
property or the attribute) starts a 500 ms timer that clears the badge's `hidden`; clearing `stale`
cancels a pending timer and sets `hidden` at once. The toolbar holds only the badge and has no
padding of its own, so it takes no height while the badge is hidden. The badge's fade keeps its
0.15 s but loses its delay. The muting stays CSS (`opacity` with a 0.5 s transition delay), which
moves nothing. The badge's `hidden` is backed by `.badge[hidden] { display: none !important; }`:
the attribute alone is the browser's `display: none` at the lowest priority, which a host's
`::part(badge) { display: inline-flex }` would beat, showing the badge and its row for good; an
inner `!important` wins over `::part`. It scrolls away with the top of the reading; scrolled down,
the muting still says the reading
is out of date. The toolbar and badge get `part="toolbar"` and `part="badge"`, so a host can style
them, place the badge in a corner it keeps free, or hide it (`::part(badge) { display: none }`)
and show `stale` in its own chrome; a hidden badge takes no room. "One element shows a source tree
in any host", whose stale scenario said the badge never moves the reading, is removed and its
clauses kept in shorter requirements (the validator refuses a modified requirement that drops
scenarios): the element, its properties, string escapes, and the stale badge, where a brief stale
still moves nothing.

*Alternatives:* keep it floating with a background and shadow: still covers the text it sits on.
Reserve the row always: about 20 px at the top of every reading, the space the comment fold wins
back. Keep it sticky in flow: sticky content still overlaps the rows scrolled under it. Pad the
reading's first line on the right: the first line is a row, a comment or a fold, each laid out
differently, and a sticky badge would still cover later lines. A `::part` alone: every host would
have to place it to stop it covering text; the default must not cover anything.

### The prose face defaults to the element's UI font

`--nx-viewer-prose-font-family` falls back to `--nx-viewer-font-family` and then the system UI
stack, instead of inheriting the code font. Labels, kinds (`.nested-kind` included), case chips,
summaries, the unset-properties line, comments and `uitext` strings use it, as `uitext` strings
already do. Plain strings (ids, hosts, URLs, file names), numbers, colors, names and braced
expressions keep `--nx-viewer-source-font-family`. `:host` keeps its own font rule, so a host that
wants its app's font in the viewer sets `--nx-viewer-font-family` (for example to the value of its
own `font-family`); the README's styling table documents that property and the new default.

What a host sees:

- a host that sets no property (ReachMe today) gets labels, kinds and comments in the system UI
  font, and gets its app font once it sets `--nx-viewer-font-family`, a one-line change on its side;
- a host that sets `--nx-viewer-prose-font-family` (the playground) keeps that face for labels and
  comments, and now also sees nested kinds, case chips and summaries in it: a visible change there.

*Alternative:* a new `--nx-viewer-label-font-family` for labels alone. Rejected for now: no host
wants labels and prose in different faces, and the property can be added later without breaking
anyone. Moving every string without quotes to the prose font: rejected, plain strings are often
identifiers, hosts and URLs, and "Values lose their quotes and keep a style" keeps them in code on
purpose.

### Member completion resolves the qualifier from the analyzed tree

`MemberAccess` gains the qualifier as written (an identifier or a member chain of identifiers; none
for any other expression), read from the access's object node. Two shapes reach it:

- **Inside closed braces**, the parser already yields the member access with an empty member, so
  only the qualifier is new.
- **In a condition and a call argument**, `positions.rs` recognises an `ERROR` node whose text is
  `.` and whose previous sibling is a value expression ending exactly at the `.`; the qualifier is
  that expression's rightmost operand (for `mode == Mode`, `Mode`) when it is an identifier or a
  member chain. This reads the tree tree-sitter already builds, so no grammar change is needed.

`completions` answers `MemberAccess` after `environment_completions`, so `env.` keeps its own answer.
The qualifier resolves through the document scope: a visible union (`scope.visible`, alias-qualified
names such as `cl.ContactKind` included) gives its payloadless cases with their docs in declaration
order, through the lookup `property_value_members` uses; an import alias gives what can continue an
expression through it (values, functions, and unions, which continue to a case), named without the
alias; anything else, a value such as `user` or a literal such as `1` included, gives no items.

An unclosed brace and a bracket list stay out of this change: the first is rare once the editor
closes braces, and the second has no tree to read.

*Alternatives:* a text scan like `environment_completions`: simpler, but the editor-language-service
capability resolves positions from the analyzed document, and a scan cannot tell a string or text
from code. Amending the grammar so that `X.` recovers as a member access everywhere: tree-sitter
recovery is not directly controllable, and the `ERROR "."` shape is stable in the places measured.
`nx_types::doc_link_candidates`: it resolves `Type.` in the lowered module, but answers for doc links
(fields and emits as well as cases) and would need filtering; the scope already holds the union's
cases and docs. Filtering by the typed prefix in the service: rejected, the environment and doc-link
completions do not, and Monaco filters fuzzily itself.

### The completion request carries its trigger character

`CompletionsRequest` gains an optional `triggerCharacter`, the character whose typing asked for
completions, absent when the reader asked (Ctrl+Space) or typed a word. The protocol type, the wasm
binding's request, `language-core` and the HTTP service pass it through, and
`WorkspaceSnapshot::completions` takes it as an `Option<char>`. Monaco fills it from the provider's
`context.triggerCharacter`, and `nx-lsp` from LSP's `CompletionContext.triggerCharacter`.

When the trigger is `.`, the service answers only a member access (above), an `env.` path, or a doc
link in a comment; anywhere else, a decimal (`x=1.`, `{1.}`), a range (`0..`), text (`Done.`), a
string, a tag name (`<cl.`) or a type annotation (`prop: cl.`), it answers no items. Without a
trigger, or with `<` or `:`, every context answers as today, except that a member access now answers
its members instead of the general list. Typing a word after an empty answer still asks again
without a trigger, so `0..n` gets its names.

*Alternatives:* deciding from the text before the cursor: the capability resolves from the tree, and
"follows a `.`" is true of decimals and ranges. Making `.` a trigger only in expression contexts on
the client: the client has no tree. Answering tag names and type annotations after an alias with the
module's elements or types: useful, but `<cl.` falls to `ComponentTag` and `prop: cl.` is
`Unresolved` today; that is a separate change.

### `.` triggers completion

`.` joins Monaco's and the language server's trigger characters, so the cases appear as the author
types `ContactKind.`. The VS Code extension picks it up from the server's capabilities.

## Risks / Trade-offs

- [A folded comment hides a warning in its later lines] → the first sentence stays visible with
  `+N lines`, and one click opens it; hosts can restore open comments through `folded`.
- [Default comment folds could break the coverage test] → `packages/viewer/test/coverage.test.ts`
  calls `renderSource` with no `folded` in its layout (its `[]` is the `colors` argument), so nothing
  folds there; the comment folds come from the element's defaults, not from `renderSource`. The
  hidden qualifier part keeps every case's qualifier key drawn once; the test is run after each
  viewer task.
- [Words lose the exact case name the source uses] → the hover card and the popover filter keep the
  written name, and names the rule would mangle read as written.
- [Summaries add text to fields that were quiet] → at most three values, quieter than a title, cut to
  the line; a title wins.
- [Deep values fold where a reader saw everything at once] → the row keeps the value's kind and
  summary, one click opens it, and a host that wants them open sets `folded`. Groups the tests
  measure today with a deep value in them change shape; those expectations change with the rule.
- [A host relied on monospace prose without setting the property] → the README's styling table says
  so, and setting the property restores it.
- [`.` as a trigger sends more completion requests] → outside a member access the service answers at
  once with nothing, and Monaco cancels stale requests.
- [A client that sends no trigger character] → it gets today's answers plus members in a member
  access; only the empty answer on a `.` depends on the field.

- [The reading moves down one row when a tree stays stale] → only past half a second, once, and back
  at once when the tree arrives; a host that wants no move hides the badge through `::part(badge)`.
  The row also shifts what `keyAtTop` reports and what a host syncing scroll sees, by that one row
  while it shows.
- [Opening values on selection leaves them open] → they stay open as a chevron's do, which is what
  the reader then sees; the chevron shuts them again.

## Migration Plan

None in this repository. Hosts pick the changes up with the next `@nx-lang/viewer`,
`@nx-lang/monaco`, language-core and sdk-wasm release. ReachMe needs no code change to get the
member completion and the reading; to get its app font rather than the system UI font in labels, it
sets `--nx-viewer-font-family`.

## Open Questions

Bret delegated these choices; each has the default this change takes, open to his override.

- Is the complaint about folded rows of the composition, or about folded element values in an
  inspector? **Default:** folded element values in an inspector get the summary; composition rows
  keep the one-value rule.
- Should an element value with no element in it (`<Thickness …/>`) also stop reading as tags on a
  group's row? **Default:** no, only values that hold element values change in this change.
- Is three lines the right threshold for folding a comment? **Default:** more than three lines, at
  the top level and between rows.
- May ReachMe's showcase document be checked into the NX repository as a fixture? **Default:** no;
  the tests and the playground use a small made-up document of the same shape.
- Should typing `.` in a tag name or a type annotation complete anything? **Default:** no, it answers
  nothing in this change; Ctrl+Space there answers as today.
- Are `nps`, `GET` and `sm` acceptable as `Nps`, `Get` and `Sm` until visualizers can label cases?
  **Default:** no; names of three characters or fewer and names with two capitals in a row read as
  written.
- Should a visualizer be able to name a summary's properties or label a union's cases? **Default:**
  yes, in a later change, winning over the derived rules.
- Should a deep value an inspector draws (`writeNested`) fold through `folded` as a group's does, or
  should inspectors move to the group reading? **Default:** neither; it stays on `valuesOpen`, shut
  by default there, out of `defaultFolded` and `folded`, firing no `nx-fold`. The folded-group rule
  applies to the group reading only.
- Should a deep value's group show properties that fit on its header line? **Default:** no; a deep
  element value never puts a property on its group's header, open or folded, so a folded header
  never repeats the value it is named by.
- Should a deep value that cannot read as a group (a comment among its attributes) be made
  sheetable or folded to a line? **Default:** neither; it reads as written, as today, the one place a
  deep value keeps its tags, and starts open.
- Does a value named by its sole setting (`<Action.go label="Keep chatting" />`) enter its holder's
  summary? **Default:** yes, by that value (`Keep chatting`), when the value would enter on its own.
- Should selecting a property of a short value read on its field's line open the value?
  **Default:** no; a selection opens a shut inspector value only when the selected node is not
  already drawn.
