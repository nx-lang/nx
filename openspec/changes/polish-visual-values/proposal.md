## Why

ReachMe's chat link editor hosts `<nx-viewer>` for its Visual view and Monaco, with the wasm
language service, for Source. In a real test with the Brightfield showcase link, Visual still read
like code: the comment block at the top of the file (12 lines in the checked-in example, 14 in the tested
copy) pushed the content about 300 px down, values
read as `{ChatLinkType.standalone}`, `{AssistantResponseMode.auto}` and `{brightfieldAgent}` (braces
and qualified names), property labels were monospace, and most folded element values showed only
their type name. In Source, Ctrl+Space after `kind={ChatIdentityKind.` offered about 440 keywords and
symbols instead of the union's cases. Each of these is small, but together they make Visual feel like
a second code editor rather than a reading of the document, which is the viewer's purpose.

## What Changes

- **Long comments start folded.** A comment block over three lines (a run of line comments with no
  blank line between them, or one block comment) reads folded to its first sentence, with a quiet
  `+N lines` expander. It folds and unfolds as any other unit, through `folded`, `collapseAll`,
  `expandAll` and `nx-fold`.
- **Cases read as words.** In rows, inspectors and their summaries, a union case reads as a chip with
  its name in words (`standalone` reads `Standalone`, `transcriptAndAiNotes` reads `Transcript and AI
  notes`), whether source writes it bare, qualified or braced. A click opens the case popover that
  bare cases already have, whose rows also read the cases in words. Choosing a case keeps the form the
  author wrote: `{ChatLinkType.standalone}` becomes `{ChatLinkType.embedded}`, `size=large` becomes
  `size=small`.
- **Names read as chips, not braces.** A reference to a named value (`{brightfieldAgent}`,
  `{env.space.md}`, `{standardPalette.blue600}`) reads as a chip with the name, in the code font,
  without braces, with a Go to arrow when the name starts from a declaration of this document. Any
  other braced expression keeps its quiet braces.
- **Folded element values sum up what they set.** A folded element value in an inspector that has
  no title, text, id or sole setting reads a quiet one-line summary: the values its first few
  set properties name, in inspector order. A visualizer's `title` still wins.
- **Labels in the UI font.** `--nx-viewer-prose-font-family` defaults to the element's UI font
  (`--nx-viewer-font-family`) instead of the code font, and labels, kinds, case chips and summaries
  read in it. Numbers, colors, ids, names and expressions keep the code font. A host that already
  sets the property sees no change.
- **Member completion in Source.** After `TypeName.` in an expression (inside braces, a `let`'s
  value, a condition, a list item), the language service offers the union's payloadless cases with
  their docs, and after an import alias `alias.`, the declarations visible through it. Monaco and the
  language server ask for completions when `.` is typed.

## Non-goals

- Linking the preview and the source both ways through value origins (selecting in the preview
  selects in Visual and Source).
- Go to definition in Source.
- Member completion on values (`user.` offering a record's fields from the inferred type), beyond
  the `env.` paths that complete today.
- A visualizer field that declares a summary or labels for cases.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewer`: long comment folding, case chips, reference chips without braces, folded element
  value summaries, and the UI font as the default prose and label face. The long requirements this
  touches (folds, references and tokens) are split into shorter ones along the way, with their
  scenarios kept and their meaning unchanged apart from this change.
- `editor-language-service`: member completions after a type or import alias qualifier in an
  expression.
- `monaco-language-integration`: `.` becomes a completion trigger character.

## Impact

- `packages/viewer`: `src/source.ts` (reading, folds, summaries, chips), `src/index.ts` (fold state,
  case popover, Go to), `src/editors.ts` (case options), `src/labels.ts` (derived words reused for
  cases), `src/styles.ts`, `README.md`, tests under `packages/viewer/test`.
- `crates/nx-language-service`: `src/lib.rs` (`completions`), `src/positions.rs` (a member-access
  context with no member yet), tests.
- `crates/nx-lsp`: completion trigger characters.
- `packages/monaco`: `NX_COMPLETION_TRIGGER_CHARACTERS`.
- No protocol, source tree or source edit change: cases and names already carry what the reading
  needs, and `sourceEdit` already keeps a case's qualifier.
- Hosts: ReachMe's Visual view sets no `--nx-viewer-*` property today, so it gets the UI-font labels
  without a change; the playground sets `--nx-viewer-prose-font-family` and keeps its face.
