# Review: polish-visual-values

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/viewer/spec.md, specs/editor-language-service/spec.md, specs/monaco-language-integration/spec.md (commit 9aff51c, proposal only; `openspec validate polish-visual-values --strict` passes)  
**Reviewed code:** `packages/viewer/src` (`source.ts`, `index.ts`, `edit.ts`, `editors.ts`, `labels.ts`, `named.ts`, `styles.ts`), `packages/viewer/test` (`coverage.test.ts`, `dom.ts`), `packages/viewer/README.md`, `packages/monaco/src/index.ts` and tests, `crates/nx-language-service/src` (`lib.rs`, `positions.rs`, `source_tree.rs`, `source_edit.rs`), `crates/nx-lsp/src/lib.rs`, `bindings/wasm` tests, `sites/playground` (styles, scripts), and the existing specs `viewer`, `editor-language-service`, `monaco-language-integration`, `source-tree`, `source-edits`  
**Method:** every claim in design.md's Context was checked against the code. The language-service claims were also run: a temporary test in `nx-language-service` (removed afterwards) printed the position context, the completions and the parse tree for each cursor place named below.

Claims that hold: one `comment` node per line and comments keyed by the sibling they precede; a braced, qualified case is a `case` node that `targetOf` already edits (`edit.ts:324`); `source_edit.rs:365` keeps the qualifier; `showValue` and `caseOptions` read as described; `headValue` order and `inlineable`; the font rules in `styles.ts` and the README default; `["<", ":"]` in Monaco and `[":", "<"]` in nx-lsp; Monaco inserts over the word before the cursor; ReachMe's `VisualView.tsx` sets no `--nx-viewer-*` property and keeps `folded` in memory only; the Brightfield header is 12 lines.

## Findings

### ✅ Verified - RF1 Member completion is promised in places where the parser gives no member access, and the design rules out the only fallback
- **Severity:** High
- **Confidence:** High (run against the parser)
- **Evidence:** The design resolves the qualifier "from the analyzed document" and rejects a text scan. Measured with the current parser:
  - `kind={Kind.⟨cursor⟩}`, `{ Kind.⟨cursor⟩ }`, the multi-line form, `{ Kind.person Kind.⟨cursor⟩ }` and `{Kind?.⟨cursor⟩}` already resolve to `MemberAccess { member: "" }` (the parser adds an empty `IDENTIFIER`). So design.md's "a trailing `ChatIdentityKind.` may not have [an identifier]" is wrong for braces, and most of task 1.1 is already true there.
  - `{ if mode == Mode.⟨cursor⟩ { 1 } else { 2 } }` parses as `BINARY_EXPRESSION "mode == Mode"` followed by `ERROR "."`; the context is `Expression`. This is the delta's own scenario "Cases outside an attribute" (`if mode == Mode.⟨cursor⟩ { … }`).
  - `{ g(Kind.⟨cursor⟩) }` (task 1.1's "an argument") is `Expression`, not a member access.
  - `kind={Kind.⟨cursor⟩ />` with the brace not yet closed is `Unresolved`.
  - Unbraced forms are not NX at all: `let k = Kind.business` and `if … Mode.light { }` outside braces do not parse even when complete (`let k = Kind` then an `ERROR` that swallows the rest of the file). The proposal's "a `let`'s value, a condition, a list item" reads as if they did.
- **Recommendation:** Decide the fallback in design.md: either recognise `ERROR "."` after an identifier expression (and the call-argument shape) in `positions.rs`, or allow a bounded text scan as `environment_completions` already does, and say which. Reword the proposal and task 1.1 to "inside braces", add scenarios for a condition, an argument and an unclosed brace, and drop the unbraced `let` wording.
- **Fix:** Design now states what the parser yields (measured again): closed braces already give `MemberAccess` with an empty member; a condition and a call argument give `ERROR "."` after the operand, which `positions.rs` recovers from the tree (rightmost operand as qualifier), with no grammar change; unclosed braces and bracket lists are out of scope (editors auto-close `{`). Proposal, delta (new requirement "Language service finds a member access from the tree" with condition, argument, multi-line and unclosed-brace scenarios) and task 1.1 reworded; the unbraced `let`/list wording is gone.
- **Verification:** Re-ran a temporary position probe in `nx-language-service` (removed afterwards). `{Kind.⟨cursor⟩}`, the spaced, multi-line, sequence, `?.`, `cl.Kind.` and `Kind.bu` forms resolve to `MemberAccess` (empty member where none is written). `if mode == Mode.⟨cursor⟩ { … } else { … }` (component body and function, with and without `else`, also under `&&` and in parentheses) is `VALUE_EXPRESSION "mode == Mode"` followed by a sibling `ERROR "."` that starts where the operand ends; `g(Kind.⟨cursor⟩)`, `h(1, Kind.⟨cursor⟩)` and `g(cl.Kind.⟨cursor⟩)` hold the argument's `VALUE_EXPRESSION` followed by `ERROR "."`; all resolve to `Expression` today, so the recovery the design describes has the tree it needs, and a literal operand (`n == 1.`, `g(1.)`) has the same shape with no identifier to take. The unclosed brace is `Unresolved` and the bracket list is an `ERROR` of text. Proposal, delta and task 1.1 match; the unbraced wording is gone.

### ✅ Verified - RF2 "A dot that qualifies nothing completes nothing" cannot be told from the tree in the cases that matter once `.` is a trigger
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The completions request carries a position only, no trigger character. Measured: `<div w=1.⟨cursor⟩ />` turns the whole declaration into an `ERROR` (context `Unresolved`, general list), so typing a decimal in a bare attribute would open the general list (about 440 items in ReachMe) on every `.`. `<div>Done.⟨cursor⟩</div>` and `title="a.⟨cursor⟩"` resolve to `Expression` and also get the general list. `w={1.⟨cursor⟩}` is a `MemberAccess` on `1`, which is fine. The requirement is worded by the text before the cursor ("the position follows a `.`"), which the existing requirement "Language service resolves editor queries against the analyzed document" and this design's own rejection of text scans both argue against. `0..⟨cursor⟩` in a range also "follows a `.`" and would lose the names it needs.
- **Recommendation:** Specify by construct: no completions inside text content, a string literal or a numeric literal (dot or not), and say what a number being typed in a bare slot (`x=1.`) does. Add scenarios for `x=1.`, `{1.}` and `0..`, and add them to task 1.2's Verify list. If text before the cursor is needed, say so in the design.
- **Fix:** The completion request now carries an optional `triggerCharacter` (protocol, language-core, HTTP, wasm, nx-lsp, Monaco). With `.` the service answers only a member access, `env.` and doc links, else nothing; without a trigger the old answers stay. Requirement reworded by construct; scenarios for `x=1.`, `{1.}`, `0..`, text, a string, asking without a trigger; tasks 1.2 and 2.1-2.3; new `language-protocol` delta.
- **Verification:** Measured again: `w=1.` is `Unresolved`, `{1.}` is a `MemberAccess` on a literal, `0..` in a `for` is `Expression` inside an `ERROR`, text and a string are `Expression`, a doc link is `Comment` with its prefix. The requirement is worded by construct and by the trigger, each has a scenario, and tasks 1.2 and 2.1 to 2.3 cover them. The pass-through list misses the Node binding; see RF14.

### ✅ Verified - RF3 The `.` trigger also fires in tag names and type annotations, which no scenario covers, and the alias scenario offers types inside an expression
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** Aliased names are typed mostly in `<cl.Thing` and `prop: cl.Type`. `let x: Kind.⟨cursor⟩` is `Unresolved` today (general list); a `.` in a tag name falls to `ComponentTag`. With `.` as a trigger these open whatever those contexts return, unasked. The alias requirement is limited to "a member access in an expression", and its scenario (`fill={g.⟨cursor⟩}` offering `Paint` and `Color`) offers declarations an expression cannot write on their own (records, components), while the places where an alias completion helps are left out.
- **Recommendation:** Add scenarios for `.` after an alias in a tag name and in a type annotation (complete the module's elements and types there, or state that they answer nothing). In an expression, limit alias completions to what can continue one: values, functions and unions.
- **Fix:** Decided: a `.`-triggered request in a tag name or a type annotation answers nothing in this change (scenario "A dot in a tag name or a type annotation"); Ctrl+Space there is unchanged. In an expression, alias completions are limited to values, functions and unions; the scenario now uses a made-up `lib` and excludes a record.
- **Verification:** The scenario "A dot in a tag name or a type annotation" and the narrowed alias requirement are in the delta, and the design's non-goals say the same. Measured: `let x: cl.⟨cursor⟩` is `Unresolved`; `<cl.⟨cursor⟩` is `ComponentTag` only when attributes follow, otherwise `Unresolved` or `Expression`. None is a member access, so the rule answers nothing in each; the design's "falls to `ComponentTag`" is true of one form only, which changes nothing.

### ✅ Verified - RF4 A case chip without its qualifier drops a node, against "The reading keeps every node"
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** A qualified case is a `case` node with a child node for its qualifier (`source_tree.rs` `member_access`: `self.expression(child, Some(index), "union", …)`). `writeValue` draws it with `writeNodes`, so both keys appear. The chip "with no braces or qualifier" leaves the qualifier's key undrawn, and `coverage.test.ts` opens every inspector (`details: elements, valuesOpen: elements`) and fails on any key not drawn exactly once. The design's Risks section covers the coverage test for comment folds only.
- **Recommendation:** Say in the design and the delta how the qualifier's node stays in the reading (for example kept in the chip, visually hidden and out of the accessibility tree), and add the coverage test to task 5.2's Verify step.
- **Fix:** The qualifier's node stays in the chip as a `hidden`, `aria-hidden` part carrying its key; selecting it selects the chip. New requirement "A case chip keeps its qualifier's node" with a coverage scenario; design decision and risk updated; task 5.2 runs the coverage test.
- **Verification:** Requirement "A case chip keeps its qualifier's node", the design decision, the risk and task 5.2 agree. `coverage.test.ts` counts `[data-key]` elements whatever their visibility, so a `hidden` part with the qualifier's key satisfies it.

### ✅ Verified - RF5 Existing viewer requirements that the delta leaves untouched now contradict it
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** In `openspec/specs/viewer/spec.md`:
  - "Values edit in place when the host allows it" says "a bare union case" twice, and its scenario "Picking a case" says the popover lists `small`, `medium` and `large`. The delta's "The case popover reads cases in words" lists `Small`. The code already edits qualified cases, so the spec was behind the code already.
  - "Editor hints choose and shape a value's editor" describes the segmented buttons by the cases, with no word form.
  - "A row names its element by one value" states the whole naming rule for a folded element value ("by the same rule, or else, when it sets just one thing"). The summary is added as a separate requirement, so two requirements now define the same thing differently.
  - "The reading shows hover cards" fixes the card as `(case) Union.case`. The delta says "the case as written", which differs for a bare case (`auto`) and an aliased one.
- **Recommendation:** Add these four as MODIFIED requirements (or reword the delta to match them: hover as `Union.case`), so that archiving leaves one statement of each rule.
- **Fix:** Added MODIFIED blocks for "Values edit in place when the host allows it" (any case form, popover and scenario in words; its long body split into ADDED requirements with all original scenarios kept in the MODIFIED block) and "A row names its element by one value" (folded element values point to the summary; rows read no summary). The hover delta now says `(case) Union.case`, matching "The reading shows hover cards", so that requirement needs no change. "Editor hints choose and shape a value's editor" is not contradicted (it never named the case form); the ADDED popover requirement covers the segmented editor's words.
- **Verification:** The delta is right: the MODIFIED blocks for "Values edit in place when the host allows it" and "A row names its element by one value" keep every scenario of the current spec (compared by script), the moved clauses are all in ADDED requirements, and the hover wording matches. But proposal.md's "Spec catch-up" bullet, added by this fix, still lists "Editor hints choose and shape a value's editor" among the requirements modified, and the delta does not modify it. Drop it from the bullet (or add the MODIFIED block if the segmented buttons should say "in words" there).
- **Fix (second pass):** dropped "Editor hints choose and shape a value's editor" from the Spec catch-up bullet in proposal.md; the delta does not modify it.
- **Verification (2026-12-09, second pass):** The Spec catch-up bullet now names "Values edit in place when the host allows it" and "A row names its element by one value" only, which are the two requirements the viewer delta modifies for this reason. "Editor hints" appears nowhere else in proposal.md, design.md or tasks.md.

### ✅ Verified - RF6 The delta moves every unquoted string to the prose font; the design, proposal and tasks do not
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** "Prose and labels default to the UI font" lists "strings read without their quotes" and its scenario has `font="Inter"` read `Inter` in the UI font. design.md and task 3.1 list labels, kinds, case chips, summaries and the unset line only. The existing requirement "Values lose their quotes and keep a style" puts only `uitext` strings in the prose font, and `writeValue` follows it (`source.ts`, the `uiText.has(at)` branch); plain strings such as `name="brightfield-assistant"`, hosts and URLs stay in the code font on purpose.
- **Recommendation:** Pick one. Either drop "strings read without their quotes" and `Inter` from the delta, or record the decision in design.md, add it to task 3.1 and modify "Values lose their quotes and keep a style".
- **Fix:** Only `uitext` strings read in the prose font, as today; plain strings keep the code font. Delta ("What reads in the prose font" and its scenario, now with a `uitext` label and a plain `host`), design and task 3.1 agree; design records the alternative.
- **Verification:** Delta ("What reads in the prose font", the `Label`/`Host` scenario), design and task 3.1 all keep plain strings in the code font, as "Values lose their quotes and keep a style" does.

### ✅ Verified - RF7 "A host that sets the prose property sees no change" is false, and the UI font hook is undocumented
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `.source .nested-kind` uses the source font outright (`styles.ts:297`). Moving it to the prose font changes the playground, which sets `--nx-viewer-prose-font-family` to Geist (`sites/playground/src/app.css:406`), so task 3.2's Verify ("the playground … looks unchanged in a before/after screenshot") cannot pass; case chips and tokens also change there. `--nx-viewer-font-family`, the new fallback, is read at `styles.ts:9` but is not in the README's styling table. `:host` does not inherit the page's font, so ReachMe gets the system UI font, not its app font, unless it sets that property; "ReachMe needs no code change" is true only in that sense.
- **Recommendation:** Correct the claim in proposal.md and design.md, change task 3.2's check to name what may differ (nested kinds), document `--nx-viewer-font-family` in the README, and note that ReachMe should set it to its app font.
- **Fix:** Proposal, design and migration plan now say what changes: a host setting the prose property sees nested kinds, case chips and summaries move into it; a host setting nothing gets the system UI font and sets `--nx-viewer-font-family` for its app font (scenario "A host that sets its app font"). Task 3.3 documents `--nx-viewer-font-family` in the README; task 3.2 checks fonts in real Chromium with stated pass criteria.
- **Verification:** Checked against `styles.ts:9` and `:297` and `sites/playground/src/app.css:406`. Proposal, design, migration plan and the scenario "A host that sets its app font" now state what each kind of host sees; tasks 3.2 and 3.3 match.

### ✅ Verified - RF8 Several Verify steps cannot be run as written
- **Severity:** Medium
- **Confidence:** Medium for 3.1 (jsdom behaviour not run here), High for the rest
- **Evidence:**
  - 3.1 reads the computed `font-family` in a viewer test. Viewer tests run in jsdom (`test/dom.ts`), which does not resolve `var()` fallbacks for styles in a shadow root, so the test would not show the font.
  - 2.1 asks for "a test that typing `.` invokes the provider (fake Monaco)". The fake can only show the registered `triggerCharacters` (`monaco.test.ts:320`).
  - 2.2 says `test/readme-examples.ts` "still passes"; that file is type-checked, not executed, and does not cover the README's prose.
  - 5.4 and 5.3 change what `sites/playground/scripts/check-named-values-browser.mjs` and `check-inspector-browser.mjs` assert on (braced tokens, case text), and 7.2's full checks do not run `test:named-values-browser` or `test:inspector-browser`, nor `pnpm --filter @nx-lang/sdk-wasm test` from 1.4.
  - 4.2 and 7.1 rest on screenshots with no stated pass criterion beyond reading them.
- **Recommendation:** Check fonts in the Playwright checks the playground already has, or assert on the stylesheet text. Reword 2.1 to the trigger list. Add the two browser checks and the wasm test to 7.2. Give the screenshot steps a measurable check (for example the first element's top offset).
- **Fix:** 3.1 now asserts on stylesheet text and DOM classes; 3.2 reads computed fonts in the playground's Playwright check. 2.3 tests the trigger list and the trigger passed on; 2.4 checks the README by grep plus the type-checked examples. Tasks 5.5 and 7.2 run `test:named-values-browser`, `test:inspector-browser` and the wasm test. 7.1 has measurable checks (header `+11 lines`, first row within three line heights, no `{` in chips, the summary text); screenshots are only for review.
- **Verification:** Each Verify step now names something that runs: stylesheet text and DOM classes (3.1), Chromium computed fonts (3.2), the trigger list and the request's field (2.3), grep (2.4), the two browser scripts and the wasm test (5.5, 7.2; both scripts exist in `sites/playground/package.json`), measurable checks (7.1).

### ✅ Verified - RF9 Comment folding is specified "anywhere" but only two places have scenarios, and several kinds of comment are undefined
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The design folds blocks "top level, between rows, or in a tag", and task 4.1 says "anywhere in the reading". The scenarios cover the top of a file and a short comment between rows. Not defined: doc comments (`///` runs are `docComment` nodes, a different role), HTML block comments (`<!-- -->`, also `comment` nodes per `source_tree.rs:2029`), a block inside an as-written declaration or function body (a fold inside a fold, in code that "reads as written"), a block among an element's attributes (drawn in an inspector, where nothing hangs left), a long comment in an opened run (folded or open?), what selecting a hidden comment line does, and what "selected" means when a comment block that holds the selection folds (the block is not a node). The first-sentence rule has no definition: the Brightfield header itself holds `reachme.chat/brightfield`, and commented-out code has no sentence.
- **Recommendation:** Narrow this change to top-level blocks and blocks between rows, line and block comments only, and say so; or add a scenario for each place above. Define a sentence end (a `.`, `?` or `!` followed by a space or the block's end) and the fallback (first line).
- **Fix:** Narrowed to blocks among top-level declarations and between a group's rows; line, block and markup comments; doc comments, code read as written, attributes and runs excluded (requirement "Comments elsewhere do not fold on their own"). Sentence end defined (`.`, `?`, `!` followed by white space or the end; else the first line). Scenarios added for a block between rows, commented-out code, a block comment, a dotted name, a doc comment, a function body, selecting a hidden line and folding over the selection (selection clears, as for runs).
- **Verification:** The delta narrows folding to top-level blocks and blocks between rows, defines the sentence end and the fallback, and has a scenario for each place and kind listed; "The host and the reader share the folds" and "Folds follow the selection" carry the comment block.

### ✅ Verified - RF10 The label rule mangles case names that are not plain words
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `derivedLabel` lower-cases every word that is not in its acronym list. ReachMe's `ScaleSemantics = generic | nps | …` would read `Nps`; `sRGB` reads `S rgb`, `GET` reads `Get`, `displayP3` reads `Display p3`. Two cases of one union can read alike (`toLeft`, `to_left`), which is the reason the design gives for not humanizing names. An element's kind for a case of the same union still reads as written (`color` for `<Paint.color>`), so one field can show `color` beside `Dark`. Adding `ai` changes every derived property label too.
- **Recommendation:** Keep a word that source writes in capitals, and state the limits in the design. Consider bringing the "labels declared by a visualizer" question forward, since the rule has no escape hatch in this change.
- **Fix:** Case words keep the written name when it has two capitals in a row (`GET`, `sRGB`), is three characters or fewer (`nps`, `sm`), or would read like a sibling case; `ai` joins the acronyms (property labels change too, as intended); element kinds keep the case as written; `displayP3` limitation stated. New requirement "A case's words come from its name" with scenarios; task 5.1.
- **Verification:** Requirement "A case's words come from its name" with its three scenarios, the modified label requirement (`ai`, `aiNotes`), the design's limits (`displayP3`, element kinds) and task 5.1 agree.

### ✅ Verified - RF11 Where a name reads as a chip is not listed, and the pending token is not in the tasks
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** For cases the delta lists the places (row, field, field's line, summary). For names it does not: `writeValue` also draws a row's title, an inline value and list items, and only `writtenField` adds `reference-token` (`source.ts:1189`). The token shown while an edit is pending is built with braces in `index.ts` (around line 5101), which task 5.4 does not mention. A token's click opens the popover only when `editable` is set (`#tokenPlaceOf`), and the delta does not say whether the Go to arrow works when it is not.
- **Recommendation:** List the places for names as for cases, add the pending token and the read-only Go to arrow to task 5.4, with a scenario for a name in a row's title or a list.
- **Fix:** New requirement "A name reads as a chip" lists the places (row title, field, field's line, list items, summaries, pending token) with row-title and list scenarios; the Go to arrow works without `editable`, and a click elsewhere opens the popover only when `editable` (scenarios for both). Task 5.4 covers the pending token in `index.ts` and the read-only arrow.
- **Verification:** "A name reads as a chip" lists the places with row-title and list scenarios; "A token goes to its name" and "A click on a token opens its named values" cover the arrow and the click with and without `editable`; task 5.4 names the pending token in `index.ts`.

### ✅ Verified - RF12 Splitting the long requirements changed their meaning in three places
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The proposal says the split keeps "their meaning unchanged apart from this change". Against the current spec: "A token without a preview … SHALL NOT offer Replace with value" lost "without a preview"; "a bare case" became "a case" in the short-element-value rule (this matches `inlineable`, but it is a change); "An action value, a component's `State.Update` included" lost the `State.Update` clause; the list of editors Replace with value opens was dropped.
- **Recommendation:** Restore the dropped clauses, or list these as intended changes in the proposal.
- **Fix:** Restored "without a preview" and the color-tooling clause ("Only a token whose preview fits offers Replace with value"), the `State.Update` clause and the list of editors Replace with value opens. The proposal now lists the two intended wording changes ("a case" in the short element value rule, no "bare" in editing).
- **Verification:** Compared clause by clause with the current spec: "without a preview" and the color-tooling clause, the `State.Update` clause and the list of editors are back, and no scenario of a split requirement is lost. The proposal names the two wording changes.

### ✅ Verified - RF13 Smaller gaps: the language server's trigger has no spec delta, docs tasks are missing, and ReachMe content enters the NX repository
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** Task 2.1 changes `crates/nx-lsp` (and so the VS Code extension) but only `monaco-language-integration` gets a delta; `language-server-protocol` has none and the Impact section does not name the extension. The README describes tokens as `{blue}` and `{env.space.md}` (lines 110, 420) and has no text for comment folds, case chips or summaries; only the styling table has a task. Task 7.1 copies ReachMe's Brightfield document and its libraries into `packages/viewer/test/fixtures`, the delta's scenarios use ReachMe's type names, and design.md cites files in another repository; the header comment names internal details of ReachMe's showcase workspace. design.md also says the coverage test "calls `renderSource` with an empty fold list": it passes no `folded` at all (the `[]` is `colors`), which is why no run is drawn there.
- **Recommendation:** Add a `language-server-protocol` scenario or note for the trigger, a README task per reading change, and a made-up fixture in place of the ReachMe copy unless the owner wants it there. Fix the coverage-test sentence.
- **Fix:** Added a `language-server-protocol` delta (trigger characters, trigger passed on) and named the VS Code extension in Impact; README tasks 2.4, 3.3, 4.3, 5.6 and 6.2; fixtures are made up (`long-header`, `visual-polish`) and scenarios use made-up names; design no longer cites ReachMe files; the coverage-test sentence now says it passes no `folded` (its `[]` is `colors`).
- **Verification:** The `language-server-protocol` delta modifies two requirements that exist, keeping their scenarios; Impact names the VS Code extension; README tasks 2.4, 3.3, 4.3, 5.6 and 6.2 exist; no fixture, scenario or design citation uses another repository's content (the proposal's Why still quotes the values seen in the test, which is context); the coverage-test sentence is right (`[]` is `colors`, no `folded`).

## New Findings Discovered During 2026-12-09 21:04 Verification

### ✅ Verified - RF14 The Node binding also calls `completions` and is in no task
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Task 1.2 changes the signature of `WorkspaceSnapshot::completions`. Besides the callers the tasks name, `bindings/node/native/src/lib.rs:332` calls it and `bindings/node/src/index.ts:626` exposes it as `LanguageSnapshot.completions(uri, position)` in `@nx-lang/sdk-node`. `packages/language-http` answers over `@nx-lang/sdk-node` (its `package.json`), so task 2.1's "the HTTP service passes it through" has nothing to pass it to, and the language-protocol delta's "the language service bindings SHALL pass it through" is unmet there. `bindings/wasm/test/standard-libraries.test.ts:246` compares wasm completions with the Node snapshot's, which is where task 2.1's "parity case" would go. Neither `bindings/node` nor `@nx-lang/sdk-node` is in the tasks, in Impact, or in 7.2's checks; the wasm snapshot's TypeScript method (`bindings/wasm/src/host.ts:1274`) is not named either.
- **Recommendation:** Add `bindings/node` (native and TypeScript) and `bindings/wasm/src/host.ts` to task 2.1 and to Impact, with the trigger as an optional argument of each snapshot's `completions`, and add `pnpm --filter @nx-lang/sdk-node test` to 2.1 and 7.2. Say in design.md whether the `sdk-node` and `sdk-wasm` specs need a delta for the new argument.
- **Fix:** task 2.1 now passes the trigger through the Node binding (`bindings/node/native/src/lib.rs`, `bindings/node/src/index.ts`) and `bindings/wasm/src/host.ts`, with an `@nx-lang/sdk-node` test and an HTTP forwarding test; Impact lists `bindings/node`; task 7.2 runs `pnpm --filter @nx-lang/sdk-node test`.
- **Verification:** Checked against the code. Task 2.1 names both halves of the Node binding (`bindings/node/native/src/lib.rs:332`, which calls `WorkspaceSnapshot::completions`, and `bindings/node/src/index.ts:624`) and `bindings/wasm/src/host.ts` (the interface at line 460 and the method at 1274). `packages/language-http/src/index.ts` copies request fields one by one, so the forwarding test the task asks for is needed, and `packages/language-http/test/handler.test.ts` is where it goes; `bindings/node/test/language-snapshot.test.ts` holds the `@nx-lang/sdk-node` case. With these, every non-test caller of `completions` is in a task: `language-core/src/answer.ts:150`, `nx-lsp`, the two bindings and Monaco; the playground worker hands the whole request to `language-core`, so it needs nothing. Impact lists `bindings/node`, and 7.2 runs `pnpm --filter @nx-lang/sdk-node test` (the package has that script). Not done, and not reopened for it: design.md's two pass-through sentences (Context "Triggers" and "The completion request carries its trigger character") still leave out the Node binding, and it does not say whether the `sdk-node` and `sdk-wasm` specs need a delta. They do not: both specs say only that the snapshot answers completions at a position, which an optional argument leaves true.

## Questions
Each is answered in design.md's Open Questions with the default this change takes (Bret delegated the choices): summaries on folded element values in inspectors only; no ReachMe fixture, a made-up one; `.` in a tag name or type annotation answers nothing; `nps`, `GET`, `sm` read as written.

- Is the reader's complaint about folded rows of the composition, or about folded element values in an inspector? The proposal summarises only the latter and leaves rows as an open question; the brief says "a folded element row".
- May ReachMe's showcase document and library declarations be checked into the NX repository as a fixture?
- Should typing `.` in a tag name or a type annotation complete anything in this change (RF3)?
- Is an HTTP method or size token (`nps`, `GET`, `sm`) acceptable as `Nps`, `Get`, `Sm` until visualizers can label cases (RF10)?

## Summary
- The viewer half is well grounded: its claims about the code hold, and the edit path for qualified cases already exists. Its gaps are in the spec (RF4 to RF7, RF9) rather than in feasibility.
- The language-service half needs a design change before implementation: completion inside closed braces is nearly free, but the condition, argument and "dot in a number or text" scenarios cannot be met by the approach the design chooses (RF1, RF2).
- 13 findings: 1 High, 8 Medium, 4 Low. None verified by implementation, since there is none yet.

## Verification (2026-12-09 21:04)
- Verified: RF1 to RF4 and RF6 to RF13 (12).
- Reopened: RF5, for one stale line in proposal.md; the delta itself is right.
- New: RF14 (Medium), the Node binding left out of the trigger-character tasks.
- `openspec validate polish-visual-values --strict` passes.

## Verification (2026-12-09, second pass)
- Verified: RF5 and RF14 (2). All 14 findings are now verified.
- Reopened: none.
- New: none.
- `openspec validate polish-visual-values --strict` passes.

## New Findings Discovered During 2026-12-10 04:30 Review

Scope: only what commits 91faadf (element values that hold element values) and 6b0e44c (selection
reveal in inspector values, the stale badge's row and parts) added to proposal.md, design.md,
specs/viewer/spec.md and tasks.md (sections 7, 8 and 9.1). Checked against `packages/viewer/src`
(`source.ts`, `index.ts`, `styles.ts`), `packages/viewer/test`, `sites/playground` and
`openspec/specs/viewer/spec.md`. The line citations in the two new Context paragraphs are right.

### 🟡 Fixed - RF15 A deep value drawn in an inspector gets two fold states, and the new selection scenarios contradict the new default fold
- **Severity:** High
- **Confidence:** High
- **Evidence:** The design has `defaultFolded` add the key of every deep element "from the tree alone". An element value whose tag holds properties alone is drawn in an inspector by `writeNested` (`source.ts:1174`, `nestable`), which reads only `layout.valuesOpen` (`source.ts:1216`) and has no fold control with a `foldKey`. So for the commonest case (a row's inspector with `finish=<Finish.carryOn screen=<Screen … /> />`) the key sits in `#folded` and in `folded` with nothing drawn for it. Then `#selectNode` (`index.ts:1863`) finds it in `#folded` as hiding the selection and calls `#setFolded`, which changes `folded` and fires `nx-fold` (`index.ts:1550`). That breaks "Two values deep" and the requirement's "SHALL NOT enter `folded` and SHALL fire no `nx-fold`": the outer of two nested values is deep by definition, so it is in `folded` by default. The delta's "An element value that holds an element value … SHALL read as a group … wherever it is" also contradicts the unchanged `writeNested` reading the design keeps for inspectors (its summary step names `writeNested`). The ReachMe case only works because `QuestionFlow` holds content and is not `nestable`.
- **Recommendation:** Say which state owns a deep value in each reading. Simplest: the default fold covers only deep values a group draws (not a `nestable` value of a composition row's attribute, which `isComposition` and the tree can tell), and the requirement says "in a group" rather than "wherever it is"; inspector values stay on `valuesOpen`. Add a scenario for a deep value in an inspector (`folded` does not list it) and a task 7.2 test for it.
- **Fix:** Each deep value has one fold state, owned by the reading that draws it (design.md): the group reading's deep values enter `defaultFolded`; a `nestable` value an inspector draws (a composition row's attribute, or inside such a value) stays on `valuesOpen`, shut by default, out of `defaultFolded`/`folded`, no `nx-fold`. The requirement now says "in the group reading" and states the inspector case; new scenario "A deep value in an inspector"; "Two values deep" now says `folded` unchanged and no `nx-fold`. Task 7.1's fixture was also wrong for the group reading (a top-level `let` is a composition row, so its `finish` was an inspector value): `deepValues` now holds the Survey as an `Experience`'s `flow` (content, so not `nestable`, read as a group, as ReachMe's `QuestionFlow`), plus a `quick` Survey row for the inspector case. Recorded as a default in design.md's Open Questions.

### 🟡 Fixed - RF16 Unfolded, a deep value's group still puts its properties and their tags on its header
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `writeSheet` appends every `inHeader` attribute to the header before it looks at `folded` (`source.ts:1634`), and `inHeader` is true for any unwrapped group whose attribute passes `inlineValue` (`source.ts:681`). In a pane wide enough, the unfolded `Screen` is not wrapped, so its header reads `Screen  eyebrow="Thanks"  headline=…  primaryAction=<Action.go label="Keep chatting" />`: one line with tags, which is what this change removes, one level down. Folded, the header keeps those properties too and then adds the summary, so the row reads `Thanks` twice. The scenario "Unfolding a deep value" expects rows `eyebrow`, `headline`, `body`, `primaryAction`, which holds only when the group is measured as wrapped; under the unit tests nothing is measured, so the test in task 7.2 fails or passes by what it passes as `wrapped`. Neither the design nor task 7.2 mentions `inHeader`.
- **Recommendation:** Decide and state it: a group that is a property's deep value shows no properties on its header (folded or open), each on a row. Add that to task 7.2 and a scenario for the wide pane, as "A deep value that fits the pane still folds" does for the fold.
- **Fix:** A deep element value puts no property on its group's header, open or folded (`inHeader` answers no), stated in the requirement, design.md (with why) and task 7.2; new scenario "A deep value's header holds no properties" (wide pane, `wrapped` lacking the key) and "A deep value that fits the pane still folds" now checks `Thanks` reads once. Open-question default added.

### 🟡 Fixed - RF17 A deep element that cannot be a group still reads as tags
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `shapeOf` is `lineable ? line : sheetable ? group : written` (`source.ts:663`). Making `lineable` answer no sends a deep element to `sheetable`, which refuses an element with a comment in an attribute or a value a cell cannot show (`source.ts:718`); it then reads as written, tags and all, with no fold control. The requirement says "SHALL read as a group, never as its tags, and SHALL start folded", and `defaultFolded` would still list its key.
- **Recommendation:** Add "when it can read as a group" to the requirement and keep such keys out of the default fold, or fold an as-written deep value to its first line.
- **Fix:** Picked the simpler reading: a deep element `sheetable` refuses reads as written, as today, and stays out of the default fold; the requirement and design say explicitly this is the one place a deep value keeps its tags (no group reading is possible). New scenario "A deep value that cannot be a group" and a 7.2 test. Open-question default added.

### 🟡 Fixed - RF18 Which values enter a summary is stated three ways, and a value named by its one setting falls between them
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The delta's summary requirement takes "an element value so named" after a sentence listing "title, text, id or sole setting"; design.md and task 6.1 say "named by its own title, text or id"; the new one-level rule lends only from a value that "nothing names", sole setting included. `<Action.go label="Keep chatting" />` is named by its sole setting (`soleSetting`, `source.ts:1113`), so by the design it neither enters nor lends, and by the delta's wording it enters. The new scenario "A folded element value group reads what names it" expects `Thanks · See you soon` (it is left out), while "Unfolding a deep value" reads the same value as `Keep chatting` on its row. A reader of the folded `Screen` loses the one value its action shows, though an unnamed value two levels richer would be read.
- **Recommendation:** Pick one rule and write it once in the requirement: either a value named by its sole setting enters the summary by that value (then the scenarios with two strings read `Thanks · See you soon · Keep chatting`, and task 9.1's check follows), or say outright that it is left out and why.
- **Fix:** One rule, stated once in "A folded element value sums up what it sets": a named element value is one named by title, text or id, or by its sole setting when that value would itself enter; it enters by that value; every other element value lends one level down ("A summary looks one level…" now references it). design.md and tasks 6.1/7.3 reference that rule. "A folded element value group reads what names it" now reads `Thanks · See you soon · Keep chatting`; the `Appearance` scenario gains an `Action.go` and colour-only brand/background so it stays consistent with the one-level rule. Open-question default added.

### 🟡 Fixed - RF19 Selection reveal would open short values whose properties already read on the field's line
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Task 8.1 adds "the key of every element value that holds the selected node" to `#valuesOpen`. A shut value that is `inlineable` (`source.ts:1270`) draws each property on its line as a keyed field (`writeInlineProperties`, `source.ts:1345`), so the node is drawn and can be selected today. The scenario and the 8.1 test use `<Badge label="new" count=3 />` on the `panel` source, which is exactly that case: `inspector.test.ts:322` reads its properties inline "the value still folded". So the Context claim ("a value still shut and nothing selected on screen") is false for the fixture chosen, and the rule would unfold every short value a host's selection passes through and leave it open, a regression for hosts that follow the editor's cursor (the playground's `ReadingView` sets `selection` from Source).
- **Recommendation:** Open a value only when the selected node is not drawn (`#rendered` lacks its key) with the value shut. Change the scenario and test to a value that is not inline (`<Box a=1 b=2 c=3 d=4 e=5 />` in `inspector.test.ts:477`, or one with a long string), and add a scenario that selecting a property of an inline value opens nothing.
- **Fix:** Reveal opens shut values only when the selected key is still not in `#rendered` after the inspectors open. The scenario and 8.1 test use the `holder` source's `<Box a=1 … e=5 />`; new scenario "A short value's property is already drawn" (panel's Badge `label` selects on its line, the value stays shut). Context paragraph in design.md corrected. Proposal wording updated.

### 🟡 Fixed - RF20 Smaller gaps in the selection reveal: the new-tree rule has no task, and the Go to test has no reachable case
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:**
  - The design says a new tree whose selection sits in a shut value "selects that value". Today that path looks only in `#folded` (`index.ts:1423`) and otherwise clears the selection. No scenario states it and task 8.1's test only checks that nothing opens.
  - `#select` renders only when the set of open inspectors changes, behind `finishEditing` (`index.ts:1788`). Selecting into a shut value of an inspector already open changes only `#valuesOpen`; the task says "render when that set changed" but not that it goes through `finishEditing` and the scroll-keeping that render has.
  - Task 8.1 asks for "a test that Go to a name inside a shut value opens it". Go to selects `#referenceGoal`'s declaration (`index.ts:4550`); the tasks name no fixture in which a goal lies inside an inspector's element value, and a top-level `let` never does.
- **Recommendation:** Add the new-tree scenario and a line in 8.1 (or drop the sentence from the design); say the `#valuesOpen` render shares the guarded path; name the fixture for the Go to test or drop "Go to" from the requirement's list.
- **Fix:** New scenario "Shutting a value over the selection" (chevron shut, then a new tree) and an 8.1 line extending the redraw's holder search at `index.ts:1423` to drawn element value fields. 8.1 and design.md say the `#valuesOpen` render goes behind `finishEditing` and inside `#keepRow`, with a refusal test. Go to and the keys are dropped from the requirement: no reachable fixture exists, since Go to's goal is always a top-level `let` or its value (`#referenceGoal`) and the keys move among drawn units; design.md says so.

### 🟡 Fixed - RF21 The half-second delay is CSS opacity today and cannot delay a row that takes room; the tests would not catch it
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `stale`'s setter clears the badge's `hidden` at once (`index.ts:1200`); the half second is an animation delay on its opacity (`styles.ts:64`). Moved into flow, the badge takes its row the moment `stale` is set, invisible, so "Stale for a moment … SHALL NOT be … moved" fails on every edit (the playground sets `stale` on each one, `ReadingView.tsx:250`). Task 8.2 says "appearing with it after the half-second delay" but not how: it needs a timer, or a delayed discrete `display`/`height` animation. The existing test asserts `hidden === false` right after `stale = true` (`element.test.ts:110`, `:128`), which a timer breaks and 8.2 does not mention. Task 8.3's check that "setting and clearing `stale` within 200 ms leaves the first row's top unchanged" passes even when the row jumps, unless the top is sampled while `stale` is still set.
- **Recommendation:** Name the mechanism in design.md and 8.2 (for example a 500 ms timer that clears `hidden`, cancelled when `stale` clears; update the two existing tests with fake timers). In 8.3, read the first row's top at about 100 ms, while `stale` is set, and again after a second.
- **Fix:** Mechanism named in design.md and 8.2: a 500 ms timer started by `stale` (setter and attribute) clears the badge's `hidden`; clearing `stale` (or disconnecting) cancels it and hides at once; the toolbar holds only the badge with no padding, so it has no height while hidden; the badge's fade loses its delay; the muting stays CSS. 8.2 updates `element.test.ts:110`/`:128` to `hidden === true` right after `stale = true` and `false` after 500 ms, and adds a set-and-clear test. 8.3 samples the first row's top at ~100 ms while `stale` is set and again at a second, for both the lasting and the brief case.

### 🟡 Fixed - RF22 A host that styles `::part(badge)` with a `display` un-hides the badge for good
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The badge is hidden by the `hidden` attribute alone, which is the browser's `display: none` at the lowest priority. A host rule such as `nx-viewer::part(badge) { display: inline-flex }`, the obvious way to "style or place" it, beats it, and the badge and its row then show always. Nothing in the delta, the README task (8.4) or the tests covers this. The row appearing also shifts what `keyAtTop` and a host's scroll sync see, which the Risks entry mentions only as "moves down one row".
- **Recommendation:** Add `.badge[hidden] { display: none !important; }` (an inner `!important` wins over `::part`) to task 8.2 with a stylesheet assertion, and a README line in 8.4.
- **Fix:** `.badge[hidden] { display: none !important; }` in design.md and task 8.2 with a stylesheet assertion; requirement says a badge the viewer hides stays hidden whatever `display` a host gives the part; new scenario "A host styles the badge's display" checked in 8.3 with `::part(badge) { display: inline-flex }`; 8.4's README covers it. The `keyAtTop`/scroll-sync shift is added to the Risks entry.

### 🟡 Fixed - RF23 Smaller points in the new text
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:**
  - "The reading folds" keeps the scenario "A folded group" (title, else count) and adds "A group that is a property's element value SHALL instead fold to … the value it is named by … and SHALL read no count". An element value group with children and nothing naming it, with no summary values (numbers only), reads its header alone: say so, as "Nothing names the value" does for the inspector.
  - Default folds now change the first reading of documents hosts already show: every deep value in a group starts folded, and a host that keeps `folded` from `nx-fold` (the playground, `App.tsx:218`) gets them open again after the reader's first fold only if they were unfolded. This is in Risks; the proposal's Impact "Hosts" paragraph names only the badge and the font.
  - Tasks 7.5 and 8.4 verify the README by `grep` for a phrase the task itself dictates, which proves little; 9.1 checks `Thanks · See you soon`, a prefix that passes for either answer to RF18.
  - Removing "One element shows a source tree in any host" could not be checked against the open change `add-host-visualizer-modules` (its branch is not in this clone); if that change modifies the same requirement, whichever archives second fails.
- **Recommendation:** Add the header-alone clause; add a line on default folds to Impact; tighten the greps or drop them for a review of the section; check PR 103's viewer delta for the removed requirement's name.
- **Fix:** Header-alone clause added to "The reading folds" and design.md, with scenario "A folded element value group with nothing to read" (a `backdrop` Frame in `deepValues`); proposal Impact gains a Hosts line on the default fold of deep values; 7.5 and 8.4 now verify by a point-by-point review against the requirements (8.4's CSS example is the one 8.3 injects) instead of a self-dictated grep; 9.1's example drops the Screen's `body` so its check `Thanks · See you soon · Keep chatting` distinguishes the RF18 rule. PR 103's open change does not modify "One element shows a source tree in any host" (checked by the caller), so the removal does not collide.

## Questions (2026-12-10 review)
- Should a deep value in an inspector (drawn by `writeNested`) start shut as it does today and stay out of `folded` (RF15's recommendation), or should inspectors move to the group reading?
- Does a value named by its one setting (`<Action.go label="Keep chatting" />`) belong in its holder's summary (RF18)?
- Does `add-host-visualizer-modules` (PR 103) touch "One element shows a source tree in any host" (RF23)?

## Summary (2026-12-10 review)
- 9 findings on the two commits: 1 High (RF15), 4 Medium (RF16, RF18, RF19, RF21), 4 Low (RF17, RF20, RF22, RF23). RF1 to RF14 are untouched.
- The Context claims and line citations of both commits hold, with one exception: the selection claim is false for short inline values, which is the fixture the scenario uses (RF19).
- The deep-value rule is sound for a group's row (the ReachMe case) but is not thought through for inspector values (RF15) or for a group's header (RF16). The badge's row needs a real delay mechanism (RF21).
- `openspec validate polish-visual-values --strict` passes.
