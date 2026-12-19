## Why

ReachMe's chat link editor hosts `<nx-viewer>` for its Visual view and Monaco, with the wasm
language service, for Source. In a real test with a showcase link, Visual still read like code: the
comment block at the top of the file (12 to 14 lines) pushed the content about 300 px down, values
read as `{ChatLinkType.standalone}`, `{AssistantResponseMode.auto}` and `{brightfieldAgent}` (braces
and qualified names), property labels were monospace, and most folded element values showed only
their type name. In Source, Ctrl+Space after `kind={ChatIdentityKind.` offered about 440 keywords and
symbols instead of the union's cases. Each of these is small, but together they make Visual feel like
a second code editor rather than a reading of the document, which is the viewer's purpose.

## What Changes

- **Long comments start folded.** A comment block over three lines (a run of line comments with no
  blank line between them, or one block or markup comment) among the top-level declarations or
  between a group's rows reads folded to its first sentence, with a quiet `+N lines` expander. It
  folds and unfolds as any other unit, through `folded`, `collapseAll`, `expandAll` and `nx-fold`.
  Doc comments, comments in code read as written, among attributes and inside runs are unchanged.
- **Cases read as words.** In rows, inspectors, values on a field's line, list items and summaries, a
  union case reads as a chip with its name in words (`standalone` reads `Standalone`,
  `transcriptAndAiNotes` reads `Transcript and AI notes`), whether source writes it bare, qualified or
  braced; names the rule would mangle (`GET`, `sRGB`, `nps`, `sm`) read as written. The qualifier
  stays in the chip as a hidden part, so every node is still drawn. A click opens the case popover,
  whose rows and segmented buttons also read the cases in words. Choosing a case keeps the form the
  author wrote: `{LayoutMode.standalone}` becomes `{LayoutMode.embedded}`, `size=large` becomes
  `size=small`.
- **Names read as chips, not braces.** A reference to a named value (`{supportAgent}`,
  `{env.space.md}`, `{standardPalette.blue600}`) reads as a chip with the name, in the code font,
  without braces, in the same places as cases and in the token shown while an edit is pending, with
  a Go to arrow, editable or not, when the name starts from a declaration of this document. Any other
  braced expression keeps its quiet braces.
- **Folded element values sum up what they set.** A folded element value in an inspector that has
  no title, text, id or sole setting reads a quiet one-line summary: the values its first few
  set properties name, in inspector order. A visualizer's `title` still wins.
- **Element values that hold element values fold instead of reading as markup.** A property's
  element value that itself holds an element value (`completion=<FlowCompletion.continue
  screen=<CompletionScreen … primaryAction=<CompletionAction.continue … /> /> />`) never reads as one
  line of tags: in a group it reads as a group of its own that starts folded, its row reading its
  kind and, as a folded element value does, the value it is named by or its summary, with no
  properties on its header. Unfolded, its properties read as rows, by the same rules. In an
  inspector it stays an element value field, shut until its chevron or a selection opens it, and
  out of `folded`; one with a comment among its attributes reads as written, as today. A value
  named by its one setting (`<Action.go label="Keep chatting" />`) enters a summary by that value.
  A summary looks one level into an element value that nothing names, so `FlowCompletion.continue`
  reads `Thanks · See you on the mat · Your answers…`.
- **Selecting reveals a value an inspector folds away.** When the host's `selection` names a node
  that a shut element value in an inspector keeps from being drawn, the viewer opens every element
  value that holds it, as it already unfolds groups, runs and comment blocks; a property already
  drawn on a short value's line opens nothing. Today the inspector opens but the value stays shut,
  so the selection cannot be seen, and the host, which sees no such fold
  in `folded`, has no way to open it.
- **The "Out of date" badge never covers the reading.** The badge floats over the reading's top
  right corner today, over the text there. It moves into a row of its own above the reading that
  takes room only while the badge shows, after the same half second the muting waits, and the row
  and badge become the parts `toolbar` and `badge`, so a host can style, place or hide them.
- **Labels in the UI font.** `--nx-viewer-prose-font-family` defaults to the element's UI font
  (`--nx-viewer-font-family`, then the system UI stack) instead of the code font, and labels, kinds,
  case chips, summaries and comments read in it, as `uitext` strings already do. Plain strings,
  numbers, colors, ids, names and expressions keep the code font. A host that sets the prose property
  keeps its face, and sees nested kinds, case chips and summaries move into it; a host that wants its
  app's font sets `--nx-viewer-font-family`.
- **Member completion in Source.** After `TypeName.` inside braces, in a condition or in a call
  argument, the language service offers the union's payloadless cases with their docs; after an
  import alias `alias.`, the values, functions and unions visible through it. The completion request
  carries the character that triggered it, so a typed `.` in a number, a range, text, a string, a
  tag name or a type annotation answers nothing. Monaco and the language server ask for completions
  when `.` is typed.
- **Spec catch-up.** Existing viewer requirements that this change contradicts are modified with it
  ("Values edit in place when the host allows it",
  "A row names its element by one value", and "The reading folds", whose folded group now reads
  the value an element value is named by rather than a count). The long fold and reference requirements are split into
  shorter ones with their clauses kept, and "One element shows a source tree in any host", whose
  stale scenario said the badge never moves the reading, is removed in favour of four shorter
  requirements that keep its other clauses; two intended wording changes ride along: the short element
  value rule says "a case" rather than "a bare case", as the code already does, and editing a case
  no longer says "bare".

## Non-goals

- Linking the preview and the source both ways through value origins (selecting in the preview
  selects in Visual and Source).
- Go to definition in Source.
- Member completion on values (`user.` offering a record's fields from the inferred type), beyond
  the `env.` paths that complete today; member completion in a tag name, a type annotation, an
  unclosed brace or a bracket list.
- A visualizer field that declares a summary or labels for cases.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewer`: long comment folding, case chips, reference chips without braces, folded element
  value summaries, element values that hold element values read as folded groups rather than
  lines, the UI font as the default prose and label face, selection that opens the element values
  holding it, and a stale badge in room of its own, exposed as parts.
- `editor-language-service`: member completions after a type or import alias qualifier in an
  expression, and completions that honour the trigger character.
- `language-protocol`: the completions request carries an optional trigger character.
- `monaco-language-integration`: `.` becomes a completion trigger character, and the trigger
  character reaches the service.
- `language-server-protocol`: the server advertises `.` and passes LSP's trigger character on.

## Impact

- `packages/viewer`: `src/source.ts` (reading, folds, summaries, chips), `src/index.ts` (fold state,
  case popover, Go to, pending token, `#select` opening element values, the toolbar's parts), `src/editors.ts` (case options), `src/labels.ts` (case words,
  `ai`), `src/styles.ts`, `README.md`, tests under `packages/viewer/test`, and a made-up fixture.
- `crates/nx-language-service`: `src/lib.rs` (`completions`), `src/positions.rs` (the qualifier of a
  member access, recovery of `X.` in a condition or argument), tests. No grammar change.
- `packages/language-protocol`, `packages/language-core`, `packages/language-http`,
  `bindings/node` (`@nx-lang/sdk-node`, which the HTTP service answers over), `bindings/wasm`: the optional `triggerCharacter` on a completions request.
- `crates/nx-lsp` and so the VS Code extension: `.` as a trigger character, the LSP trigger passed on.
- `packages/monaco`: `NX_COMPLETION_TRIGGER_CHARACTERS`, the trigger passed on, `README.md`.
- `sites/playground`: the browser checks for named values and the inspector, which assert on tokens
  and case text.
- No source tree or source edit change: cases and names already carry what the reading needs, and
  `sourceEdit` already keeps a case's qualifier.
- Hosts: a host that relied on the badge taking no room sees the reading move down one row while a
  tree stays stale past half a second; `::part(badge)` lets it hide the badge and show staleness in
  its own chrome. ReachMe's Visual view sets no `--nx-viewer-*` property today, so its labels move to the
  system UI font; setting `--nx-viewer-font-family` gives it its app font. The playground sets
  `--nx-viewer-prose-font-family` and keeps its face, with nested kinds, case chips and summaries now
  in it.
- Hosts: every deep element value in the group reading now starts folded, so the first reading of a
  document a host already shows changes (ReachMe's `QuestionFlow` and its `completion` start
  folded). A host that keeps `folded` from `nx-fold`, as the playground does, keeps the reader's
  choice; one that sets `folded` itself and omits a deep value's key reads it open.
