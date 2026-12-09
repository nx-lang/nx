# Review: polish-visual-values

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/viewer/spec.md, specs/editor-language-service/spec.md, specs/monaco-language-integration/spec.md (commit 9aff51c, proposal only; `openspec validate polish-visual-values --strict` passes)  
**Reviewed code:** `packages/viewer/src` (`source.ts`, `index.ts`, `edit.ts`, `editors.ts`, `labels.ts`, `named.ts`, `styles.ts`), `packages/viewer/test` (`coverage.test.ts`, `dom.ts`), `packages/viewer/README.md`, `packages/monaco/src/index.ts` and tests, `crates/nx-language-service/src` (`lib.rs`, `positions.rs`, `source_tree.rs`, `source_edit.rs`), `crates/nx-lsp/src/lib.rs`, `bindings/wasm` tests, `sites/playground` (styles, scripts), and the existing specs `viewer`, `editor-language-service`, `monaco-language-integration`, `source-tree`, `source-edits`  
**Method:** every claim in design.md's Context was checked against the code. The language-service claims were also run: a temporary test in `nx-language-service` (removed afterwards) printed the position context, the completions and the parse tree for each cursor place named below.

Claims that hold: one `comment` node per line and comments keyed by the sibling they precede; a braced, qualified case is a `case` node that `targetOf` already edits (`edit.ts:324`); `source_edit.rs:365` keeps the qualifier; `showValue` and `caseOptions` read as described; `headValue` order and `inlineable`; the font rules in `styles.ts` and the README default; `["<", ":"]` in Monaco and `[":", "<"]` in nx-lsp; Monaco inserts over the word before the cursor; ReachMe's `VisualView.tsx` sets no `--nx-viewer-*` property and keeps `folded` in memory only; the Brightfield header is 12 lines.

## Findings

### 🔴 Open - RF1 Member completion is promised in places where the parser gives no member access, and the design rules out the only fallback
- **Severity:** High
- **Confidence:** High (run against the parser)
- **Evidence:** The design resolves the qualifier "from the analyzed document" and rejects a text scan. Measured with the current parser:
  - `kind={Kind.⟨cursor⟩}`, `{ Kind.⟨cursor⟩ }`, the multi-line form, `{ Kind.person Kind.⟨cursor⟩ }` and `{Kind?.⟨cursor⟩}` already resolve to `MemberAccess { member: "" }` (the parser adds an empty `IDENTIFIER`). So design.md's "a trailing `ChatIdentityKind.` may not have [an identifier]" is wrong for braces, and most of task 1.1 is already true there.
  - `{ if mode == Mode.⟨cursor⟩ { 1 } else { 2 } }` parses as `BINARY_EXPRESSION "mode == Mode"` followed by `ERROR "."`; the context is `Expression`. This is the delta's own scenario "Cases outside an attribute" (`if mode == Mode.⟨cursor⟩ { … }`).
  - `{ g(Kind.⟨cursor⟩) }` (task 1.1's "an argument") is `Expression`, not a member access.
  - `kind={Kind.⟨cursor⟩ />` with the brace not yet closed is `Unresolved`.
  - Unbraced forms are not NX at all: `let k = Kind.business` and `if … Mode.light { }` outside braces do not parse even when complete (`let k = Kind` then an `ERROR` that swallows the rest of the file). The proposal's "a `let`'s value, a condition, a list item" reads as if they did.
- **Recommendation:** Decide the fallback in design.md: either recognise `ERROR "."` after an identifier expression (and the call-argument shape) in `positions.rs`, or allow a bounded text scan as `environment_completions` already does, and say which. Reword the proposal and task 1.1 to "inside braces", add scenarios for a condition, an argument and an unclosed brace, and drop the unbraced `let` wording.

### 🔴 Open - RF2 "A dot that qualifies nothing completes nothing" cannot be told from the tree in the cases that matter once `.` is a trigger
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The completions request carries a position only, no trigger character. Measured: `<div w=1.⟨cursor⟩ />` turns the whole declaration into an `ERROR` (context `Unresolved`, general list), so typing a decimal in a bare attribute would open the general list (about 440 items in ReachMe) on every `.`. `<div>Done.⟨cursor⟩</div>` and `title="a.⟨cursor⟩"` resolve to `Expression` and also get the general list. `w={1.⟨cursor⟩}` is a `MemberAccess` on `1`, which is fine. The requirement is worded by the text before the cursor ("the position follows a `.`"), which the existing requirement "Language service resolves editor queries against the analyzed document" and this design's own rejection of text scans both argue against. `0..⟨cursor⟩` in a range also "follows a `.`" and would lose the names it needs.
- **Recommendation:** Specify by construct: no completions inside text content, a string literal or a numeric literal (dot or not), and say what a number being typed in a bare slot (`x=1.`) does. Add scenarios for `x=1.`, `{1.}` and `0..`, and add them to task 1.2's Verify list. If text before the cursor is needed, say so in the design.

### 🔴 Open - RF3 The `.` trigger also fires in tag names and type annotations, which no scenario covers, and the alias scenario offers types inside an expression
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** Aliased names are typed mostly in `<cl.Thing` and `prop: cl.Type`. `let x: Kind.⟨cursor⟩` is `Unresolved` today (general list); a `.` in a tag name falls to `ComponentTag`. With `.` as a trigger these open whatever those contexts return, unasked. The alias requirement is limited to "a member access in an expression", and its scenario (`fill={g.⟨cursor⟩}` offering `Paint` and `Color`) offers declarations an expression cannot write on their own (records, components), while the places where an alias completion helps are left out.
- **Recommendation:** Add scenarios for `.` after an alias in a tag name and in a type annotation (complete the module's elements and types there, or state that they answer nothing). In an expression, limit alias completions to what can continue one: values, functions and unions.

### 🔴 Open - RF4 A case chip without its qualifier drops a node, against "The reading keeps every node"
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** A qualified case is a `case` node with a child node for its qualifier (`source_tree.rs` `member_access`: `self.expression(child, Some(index), "union", …)`). `writeValue` draws it with `writeNodes`, so both keys appear. The chip "with no braces or qualifier" leaves the qualifier's key undrawn, and `coverage.test.ts` opens every inspector (`details: elements, valuesOpen: elements`) and fails on any key not drawn exactly once. The design's Risks section covers the coverage test for comment folds only.
- **Recommendation:** Say in the design and the delta how the qualifier's node stays in the reading (for example kept in the chip, visually hidden and out of the accessibility tree), and add the coverage test to task 5.2's Verify step.

### 🔴 Open - RF5 Existing viewer requirements that the delta leaves untouched now contradict it
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** In `openspec/specs/viewer/spec.md`:
  - "Values edit in place when the host allows it" says "a bare union case" twice, and its scenario "Picking a case" says the popover lists `small`, `medium` and `large`. The delta's "The case popover reads cases in words" lists `Small`. The code already edits qualified cases, so the spec was behind the code already.
  - "Editor hints choose and shape a value's editor" describes the segmented buttons by the cases, with no word form.
  - "A row names its element by one value" states the whole naming rule for a folded element value ("by the same rule, or else, when it sets just one thing"). The summary is added as a separate requirement, so two requirements now define the same thing differently.
  - "The reading shows hover cards" fixes the card as `(case) Union.case`. The delta says "the case as written", which differs for a bare case (`auto`) and an aliased one.
- **Recommendation:** Add these four as MODIFIED requirements (or reword the delta to match them: hover as `Union.case`), so that archiving leaves one statement of each rule.

### 🔴 Open - RF6 The delta moves every unquoted string to the prose font; the design, proposal and tasks do not
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** "Prose and labels default to the UI font" lists "strings read without their quotes" and its scenario has `font="Inter"` read `Inter` in the UI font. design.md and task 3.1 list labels, kinds, case chips, summaries and the unset line only. The existing requirement "Values lose their quotes and keep a style" puts only `uitext` strings in the prose font, and `writeValue` follows it (`source.ts`, the `uiText.has(at)` branch); plain strings such as `name="brightfield-assistant"`, hosts and URLs stay in the code font on purpose.
- **Recommendation:** Pick one. Either drop "strings read without their quotes" and `Inter` from the delta, or record the decision in design.md, add it to task 3.1 and modify "Values lose their quotes and keep a style".

### 🔴 Open - RF7 "A host that sets the prose property sees no change" is false, and the UI font hook is undocumented
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `.source .nested-kind` uses the source font outright (`styles.ts:297`). Moving it to the prose font changes the playground, which sets `--nx-viewer-prose-font-family` to Geist (`sites/playground/src/app.css:406`), so task 3.2's Verify ("the playground … looks unchanged in a before/after screenshot") cannot pass; case chips and tokens also change there. `--nx-viewer-font-family`, the new fallback, is read at `styles.ts:9` but is not in the README's styling table. `:host` does not inherit the page's font, so ReachMe gets the system UI font, not its app font, unless it sets that property; "ReachMe needs no code change" is true only in that sense.
- **Recommendation:** Correct the claim in proposal.md and design.md, change task 3.2's check to name what may differ (nested kinds), document `--nx-viewer-font-family` in the README, and note that ReachMe should set it to its app font.

### 🔴 Open - RF8 Several Verify steps cannot be run as written
- **Severity:** Medium
- **Confidence:** Medium for 3.1 (jsdom behaviour not run here), High for the rest
- **Evidence:**
  - 3.1 reads the computed `font-family` in a viewer test. Viewer tests run in jsdom (`test/dom.ts`), which does not resolve `var()` fallbacks for styles in a shadow root, so the test would not show the font.
  - 2.1 asks for "a test that typing `.` invokes the provider (fake Monaco)". The fake can only show the registered `triggerCharacters` (`monaco.test.ts:320`).
  - 2.2 says `test/readme-examples.ts` "still passes"; that file is type-checked, not executed, and does not cover the README's prose.
  - 5.4 and 5.3 change what `sites/playground/scripts/check-named-values-browser.mjs` and `check-inspector-browser.mjs` assert on (braced tokens, case text), and 7.2's full checks do not run `test:named-values-browser` or `test:inspector-browser`, nor `pnpm --filter @nx-lang/sdk-wasm test` from 1.4.
  - 4.2 and 7.1 rest on screenshots with no stated pass criterion beyond reading them.
- **Recommendation:** Check fonts in the Playwright checks the playground already has, or assert on the stylesheet text. Reword 2.1 to the trigger list. Add the two browser checks and the wasm test to 7.2. Give the screenshot steps a measurable check (for example the first element's top offset).

### 🔴 Open - RF9 Comment folding is specified "anywhere" but only two places have scenarios, and several kinds of comment are undefined
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The design folds blocks "top level, between rows, or in a tag", and task 4.1 says "anywhere in the reading". The scenarios cover the top of a file and a short comment between rows. Not defined: doc comments (`///` runs are `docComment` nodes, a different role), HTML block comments (`<!-- -->`, also `comment` nodes per `source_tree.rs:2029`), a block inside an as-written declaration or function body (a fold inside a fold, in code that "reads as written"), a block among an element's attributes (drawn in an inspector, where nothing hangs left), a long comment in an opened run (folded or open?), what selecting a hidden comment line does, and what "selected" means when a comment block that holds the selection folds (the block is not a node). The first-sentence rule has no definition: the Brightfield header itself holds `reachme.chat/brightfield`, and commented-out code has no sentence.
- **Recommendation:** Narrow this change to top-level blocks and blocks between rows, line and block comments only, and say so; or add a scenario for each place above. Define a sentence end (a `.`, `?` or `!` followed by a space or the block's end) and the fallback (first line).

### 🔴 Open - RF10 The label rule mangles case names that are not plain words
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `derivedLabel` lower-cases every word that is not in its acronym list. ReachMe's `ScaleSemantics = generic | nps | …` would read `Nps`; `sRGB` reads `S rgb`, `GET` reads `Get`, `displayP3` reads `Display p3`. Two cases of one union can read alike (`toLeft`, `to_left`), which is the reason the design gives for not humanizing names. An element's kind for a case of the same union still reads as written (`color` for `<Paint.color>`), so one field can show `color` beside `Dark`. Adding `ai` changes every derived property label too.
- **Recommendation:** Keep a word that source writes in capitals, and state the limits in the design. Consider bringing the "labels declared by a visualizer" question forward, since the rule has no escape hatch in this change.

### 🔴 Open - RF11 Where a name reads as a chip is not listed, and the pending token is not in the tasks
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** For cases the delta lists the places (row, field, field's line, summary). For names it does not: `writeValue` also draws a row's title, an inline value and list items, and only `writtenField` adds `reference-token` (`source.ts:1189`). The token shown while an edit is pending is built with braces in `index.ts` (around line 5101), which task 5.4 does not mention. A token's click opens the popover only when `editable` is set (`#tokenPlaceOf`), and the delta does not say whether the Go to arrow works when it is not.
- **Recommendation:** List the places for names as for cases, add the pending token and the read-only Go to arrow to task 5.4, with a scenario for a name in a row's title or a list.

### 🔴 Open - RF12 Splitting the long requirements changed their meaning in three places
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The proposal says the split keeps "their meaning unchanged apart from this change". Against the current spec: "A token without a preview … SHALL NOT offer Replace with value" lost "without a preview"; "a bare case" became "a case" in the short-element-value rule (this matches `inlineable`, but it is a change); "An action value, a component's `State.Update` included" lost the `State.Update` clause; the list of editors Replace with value opens was dropped.
- **Recommendation:** Restore the dropped clauses, or list these as intended changes in the proposal.

### 🔴 Open - RF13 Smaller gaps: the language server's trigger has no spec delta, docs tasks are missing, and ReachMe content enters the NX repository
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Task 2.1 changes `crates/nx-lsp` (and so the VS Code extension) but only `monaco-language-integration` gets a delta; `language-server-protocol` has none and the Impact section does not name the extension. The README describes tokens as `{blue}` and `{env.space.md}` (lines 110, 420) and has no text for comment folds, case chips or summaries; only the styling table has a task. Task 7.1 copies ReachMe's Brightfield document and its libraries into `packages/viewer/test/fixtures`, the delta's scenarios use ReachMe's type names, and design.md cites files in another repository; the header comment names internal details of ReachMe's showcase workspace. design.md also says the coverage test "calls `renderSource` with an empty fold list": it passes no `folded` at all (the `[]` is `colors`), which is why no run is drawn there.
- **Recommendation:** Add a `language-server-protocol` scenario or note for the trigger, a README task per reading change, and a made-up fixture in place of the ReachMe copy unless the owner wants it there. Fix the coverage-test sentence.

## Questions
- Is the reader's complaint about folded rows of the composition, or about folded element values in an inspector? The proposal summarises only the latter and leaves rows as an open question; the brief says "a folded element row".
- May ReachMe's showcase document and library declarations be checked into the NX repository as a fixture?
- Should typing `.` in a tag name or a type annotation complete anything in this change (RF3)?
- Is an HTTP method or size token (`nps`, `GET`, `sm`) acceptable as `Nps`, `Get`, `Sm` until visualizers can label cases (RF10)?

## Summary
- The viewer half is well grounded: its claims about the code hold, and the edit path for qualified cases already exists. Its gaps are in the spec (RF4 to RF7, RF9) rather than in feasibility.
- The language-service half needs a design change before implementation: completion inside closed braces is nearly free, but the condition, argument and "dot in a number or text" scenarios cannot be met by the approach the design chooses (RF1, RF2).
- 13 findings: 1 High, 8 Medium, 4 Low. None verified by implementation, since there is none yet.
