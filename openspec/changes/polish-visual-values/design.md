## Context

See proposal.md for the problem. What the code does today:

- **Comments.** The source tree has one `comment` node per line comment
  (`crates/nx-language-service/src/source_tree.rs`, `trivia`). The viewer folds only groups,
  multi-line top-level declarations and runs of supporting declarations; `readingRuns` in
  `packages/viewer/src/source.ts` takes a comment into a run only when it sits over a supporting
  declaration with no blank line between. The Brightfield example
  (`reachme/packages/database-bootstrap/src/examples/chat-links/showcase-brightfield/chat-link.nx`)
  opens with 12 comment lines, a blank line and a `let` value, so nothing folds it.
- **Cases.** A case written `{ChatLinkType.standalone}` is already a `case` node with the `braced`
  flag (`source_tree.rs`, `braced` and `member_access`), and `targetOf` in
  `packages/viewer/src/edit.ts` already gives it the case editor. Only the reading is code-like:
  `writeValue` in `source.ts` draws any non-literal between its quiet braces and writes the node's
  text, qualifier included. `showValue` in `packages/viewer/src/editors.ts` keeps the qualifier when
  it shows a chosen case, and `caseOptions` lists cases by their written names.
- **Keeping the author's form.** `crates/nx-language-service/src/source_edit.rs` already rewrites
  only the part after the last `.` of a qualified case ("A case written qualified, `{ Status.open }`,
  keeps its qualifier"), and writes a bare case bare. No edit change is needed.
- **Names.** `writeValue` draws a reference, member chain or `env.` read between quiet braces, and
  `writtenField` marks the cell `reference-token`; Go to lives in the token's menu
  (`packages/viewer/src/index.ts`).
- **Folded element values.** `headValue` in `source.ts` names a folded value by `titleOf` /
  `computedTitleOf` (the visualizer's `title`), its text content, its id, or `soleSetting`. ReachMe's
  `LinkPreview` reads `Brightfield Advisory` because its visualizer says `title=title`
  (`reachme/libs/nx-built-in/visualizers/chat-link.nx`); `SchedulingConfig`,
  `WelcomeInitialExperience` and `SplitStandaloneChatAppearance` have no title and are not
  `inlineable` (more than four properties, a long string, or element values), so they read their
  kind alone.
- **Fonts.** `:host` sets `--nx-viewer-font-family` (a system UI stack) and `.source` sets the code
  font for the whole reading (`packages/viewer/src/styles.ts`). Labels (`.field-lead`), row kinds and
  row titles use `var(--nx-viewer-prose-font-family, inherit)`, which inherits the code font when the
  host sets nothing; `.nested-kind` uses the code font outright. The README documents the prose
  default as "the code's font". ReachMe's Visual view
  (`packages/peoplethread-extension/src/components/chat-link-editor/VisualView.tsx` there) sets no
  `--nx-viewer-*` property; the playground sets `--nx-viewer-prose-font-family`
  (`sites/playground/src/app.css`).
- **Completions.** `completions` in `crates/nx-language-service/src/lib.rs` tries
  `environment_completions` (a text scan for `env.` paths) and `with_completions`, then matches the
  position context: `PropertyValue` gets `property_value_members`, and every other context, the
  `MemberAccess` that `positions.rs` resolves for hover included, falls through to
  `general_completion_items`, about 440 items in the ReachMe workspace. `member_access_context` in
  `crates/nx-language-service/src/positions.rs` needs an `IDENTIFIER` under the access, which a
  trailing `ChatIdentityKind.` may not have: the parser invents the missing member (`source_tree.rs`
  notes "`x.` mid-edit is a member access whose member the parser invented"). Doc links already
  complete `Type.` members through `nx_types::doc_link_candidates` (`doc_link_completion_items`).
- **Triggers.** `NX_COMPLETION_TRIGGER_CHARACTERS` in `packages/monaco/src/index.ts` is `["<", ":"]`
  and `crates/nx-lsp/src/lib.rs` advertises the same, so typing `.` asks for nothing; the reader
  in the test pressed Ctrl+Space and got the general list. The wasm SDK passes completions through
  unchanged (`bindings/wasm/native/src/lib.rs`), and Monaco filters the answer by the word before
  the cursor.

## Goals / Non-Goals

**Goals:**
- Visual reads as a document: values in words where they are words, code where they are code.
- Every change is in the reading or the language service; the source tree, protocol and source
  edits stay as they are.
- Hosts keep control through the existing custom properties.

**Non-Goals:**
- Folding or hiding comments in Source.
- Summaries on composition rows: a row keeps its one-value rule, as a design tool's layer list does.
- Server-side filtering of completions by the typed prefix.

## Decisions

### Long comments fold to their first sentence

A comment block is a run of comment nodes with only line breaks between them (no blank line), or one
block comment. One that spans more than three lines starts folded, wherever it is: top level, between
rows, or in a tag. Folded, it reads its first sentence, joined across lines without `//` markers, in
the prose font, cut to one line and faded, followed by a quiet `+N lines`. Its fold key is its first
comment's key, so `folded`, `nx-fold`, `collapseAll` and `expandAll` handle it as any other unit, and
a block inside a folded run stays part of the run.

*Alternatives:* fold only the leading block of a file (simplest, but long notes inside an element
read as badly); fold every comment to one line (hides two-line notes that cost nothing); hide comments
behind an icon (loses the first sentence, which usually says what the file is). Three lines keeps
the usual one- and two-line notes open.

### A case reads as its name in words, by the label rule

The chip text comes from `derivedLabel` in `packages/viewer/src/labels.ts`, the rule that already
turns `outerRadius` into `Outer radius`, so `transcriptAndAiNotes` reads `Transcript and AI notes`
and `to_bottom_right` reads `To bottom right`. `ai` joins the acronym list for that. The chip
appears where the reading is a reading (rows, inspector fields, values on a field's line,
summaries), not where source reads as written. The hover card keeps the written form, so nothing is
hidden.

*Alternatives:* the case name as written, without its qualifier (`standalone`): shorter, but still
code. A label per case from a visualizer: a union has no visualizer of its own today (ReachMe's
`chat-link.nx` says so), and adding one is a language-library change; the derived rule can give way
to declared labels later.

### Choosing a case keeps the author's form

The viewer keeps firing `setValue` with `{ kind: "case", name }`. `source_edit.rs` already keeps a
qualified case's qualifier and braces and writes a bare case bare. The viewer only changes what it
shows while it waits for the tree (`showValue`), to the chosen case in words.

*Alternative:* normalize to the bare form, which a property typed by the union accepts. Rejected: it
rewrites text the author did not touch, and a braced case inside an expression would not accept it.

### Names read as chips without braces

A name (reference, member chain, `env.` read) reads as a chip with the name as written, in the code
font, no braces; a swatch leads it as today. Where the name starts from a declaration of this
document, a Go to arrow shows on hover and selection; the menu keeps Go to, Replace with value and
Show in Source. A click elsewhere on the chip opens the named-values popover, as a token click does
today. Other braced expressions keep their quiet braces, so a computed value still reads computed.

*Alternatives:* humanize names too (`Brightfield agent`): rejected, a name is an identifier the
reader may search for in the named-values popover, and two names can humanize alike. Keep the
braces: rejected, the chip already says "this is a name", and braces read as code.

### A folded element value sums up its first few values

`headValue` keeps its order (title, text, id, sole setting) and gains a last step: a quiet summary of
the first three set properties, in inspector order, whose value reads on one line as text, a case
(in words), a name, or an element value named by its own title, text or id. Numbers, booleans and
colors are skipped: `30 · 60 · 21` says nothing without labels. The summary is a label, not a value,
so a click selects the element value rather than editing a property.

*Alternatives:* a visualizer field that names the summary's properties (`summary=[host, label]`):
the most precise, but a change to `@nx/visualizer` and the visualizer-declarations capability for a
case the derived rule covers; it can come later and would win over the derived summary. The first
string only: misses cases and nested titles, which are most of ReachMe's values. A property count:
what a folded group shows, and what the reader in the test found unhelpful.

### The prose face defaults to the element's UI font

`--nx-viewer-prose-font-family` falls back to `--nx-viewer-font-family` and the system UI stack
instead of inheriting the code font, and labels, kinds (`.nested-kind` included), case chips,
summaries and the unset-properties line use it. Numbers, colors, ids, names and braced expressions
keep `--nx-viewer-source-font-family`. A host that sets the prose property, as the playground does,
sees no change; ReachMe, which sets none, gets UI-font labels and comments.

*Alternative:* a new `--nx-viewer-label-font-family` for labels alone. Rejected for now: no host
wants labels and prose in different faces, and the property can be added later without breaking
anyone.

### Member completion resolves the qualifier from the analyzed document

`positions.rs` gets a context for a member access whose member may be missing or partly written,
carrying the qualifier as written; `completions` handles it after `environment_completions`, so
`env.` keeps its own answer. The qualifier resolves through the document scope: a visible union
(`scope.visible`, qualified names such as `cl.ChatIdentityKind` included) gives its payloadless cases
with their docs, as `property_value_members` does; an import alias gives the visible declarations
spelled under it, without the alias; anything else gives no items. Right after a `.` that is not a
member access in code (text, a string, a number), the answer is empty, so `.` as a trigger character
does not open the general list in prose.

*Alternatives:* a text scan like `environment_completions`: simpler, but the editor-language-service
capability resolves positions from the analyzed document, and a text scan cannot tell a string from
code. `nx_types::doc_link_candidates`: it resolves `Type.` in the lowered module, but it answers for
doc links (fields and emits as well as cases) and would need filtering to what an expression may
write; the scope already holds the union's cases and docs. Filtering by the typed prefix in the
service: rejected, the environment and doc-link completions do not, and Monaco filters fuzzily
itself, which a prefix filter would undo.

### `.` triggers completion

`.` joins Monaco's and the language server's trigger characters, so the cases appear as the author
types `ChatIdentityKind.`.

## Risks / Trade-offs

- [A folded comment hides a warning in its later lines] → the first sentence stays visible with
  `+N lines`, and one click opens it; hosts can restore open comments through `folded`.
- [The coverage test renders "with nothing folded"; default comment folds could break it] →
  `packages/viewer/test/coverage.test.ts` calls `renderSource` with an empty fold list, so defaults
  do not apply there; the comment folds come from the element's defaults, not from `renderSource`.
- [Words lose the exact case name the source uses] → the hover card and the popover filter keep the
  written name.
- [Summaries add text to rows of fields that were quiet] → at most three values, quieter than a
  title, cut to the line; a title wins.
- [A host relied on monospace prose without setting the property] → the README's styling table says
  so, and setting the property restores it.
- [`.` as a trigger sends more completion requests] → the service answers at once with nothing where
  `.` is not a member access, and Monaco cancels stale requests.

## Migration Plan

None. Hosts pick the changes up with the next `@nx-lang/viewer`, `@nx-lang/monaco` and sdk-wasm
release; ReachMe needs no code change.

## Open Questions

- Is three lines the right threshold for folding a comment, or should only the first comment block
  of a file fold by default?
- Should composition rows with nothing that names them also show the summary, or keep the layer-list
  rule?
- Should a visualizer be able to name a summary's properties or label a union's cases, in a later
  change?
