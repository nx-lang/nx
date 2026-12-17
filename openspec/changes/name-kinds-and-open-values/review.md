# Review: name-kinds-and-open-values

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/viewer/spec.md, specs/visualizer-library/spec.md, specs/source-tree/spec.md (proposal only; no implementation exists)  
**Reviewed code:** packages/viewer/src/source.ts (`headValue`, `writtenField`, `writeNested`, `impliedKind`, `inlineable`, `nestable`, `writeRow`, `writeSheet`, `defaultFolded`), packages/viewer/src/index.ts (`#valuesOpen`, `#chosenFolded`, `folded`, `collapseAll`, `expandAll`, `#setFolded`, `#toggleValue`, `tree` setter), packages/viewer/src/labels.ts, packages/language-protocol/src/index.ts, crates/nx-language-service/src/visualizers.rs and source_tree.rs, crates/nx-program/src/std/visualizer/visualizer.nx, crates/nx-hir/src/records.rs  
**Reviewed specs:** openspec/specs/{viewer,visualizer-library,source-tree}, openspec/changes/polish-visual-values/specs/viewer  
**Motivating case:** /home/user/reachme/libs/nx-built-in (ChatLinkConfig.nx, visualizers/chat-link.nx) and the `personal-card` example link  

Note: `polish-visual-values` is specified but not implemented on this branch (no `caseWords`, no
`holdsElementValue`, `defaultFolded` lists runs only, every polish task unchecked), so the code this
proposal's Context describes (case words, summaries, deep values) does not exist yet.

## Findings

### ✅ Verified - RF1 `folded` and `opened` mix two models of fold state, and the modified requirement contradicts its own scenario
- **Severity:** High
- **Evidence:** Today `folded` is exhaustive: `#setFolded` stores exactly the set, `expandAll` is
  `#setFolded(new Set())`, and the first reader fold snapshots the defaults
  (packages/viewer/src/index.ts:1162-1190, 1375, 1550-1594). The ADDED "An inspector's element
  values are fold state" describes deltas from a default (`folded` = starts open and is folded,
  `opened` = starts folded and is open). The MODIFIED "The host and the reader share the folds" then
  applies the delta wording to everything ("`opened` the keys of what would start folded and is
  open; setting them SHALL fold exactly what they say"), yet keeps the scenario where the host sets
  `folded` to one group and runs, comments and deep element values read open although none is in
  `opened`. An implementer cannot tell: whether a run the reader opens enters `opened`; whether an
  inspector value that starts shut reads open or shut when the host sets `folded=[x]` and no
  `opened`; what `folded=[]` means; whether `expandAll` and `collapseAll` cover inspector values
  (if `expandAll` does, `opened` must list every default-shut element value in the document, drawn
  or not; if it does not, "unfold everything" is false). If inspector values followed the exhaustive
  model instead, a `folded` list saved by an earlier release would open every inspector value, which
  breaks the compatibility the proposal promises.
- **Recommendation:** Choose one model and write it down. Simplest: `folded` stays exhaustive for
  runs, declarations, comments and groups exactly as today; inspector element values alone are
  deltas (`folded` for start-open-now-shut, `opened` for start-shut-now-open) and `opened` never
  holds anything else. State what `collapseAll`, `expandAll`, `folded=[]`, and `folded` set with
  `opened` unset do to inspector values, and add a scenario for each. Consider the alternative of
  carrying inspector-value openness in `detailsState`/`nx-details`, which is already the
  host-kept state of inspectors, and say in design.md why it was not chosen.
- **Fix:** One model: `opened` is dropped and inspector element values that do not read on their lines join `folded` as ordinary units of the existing exhaustive model (new viewer requirement "An inspector's element values are fold units"; modified "The host and the reader share the folds" with scenarios for a host `folded`, `folded=[]` and `undefined`; "Expanding everything" and "Collapsing everything"). design.md compares deltas, `detailsState` and this model and says why this one: one key per element value in both readings, existing move/prune/`nx-fold` machinery. A `folded` saved by an earlier release opens inspector values once (risk noted; no compatibility promise yet).
- **Verification:** One model now: there is no `opened` property, and inspector element values that do not read on their lines are ordinary units of the exhaustive `folded` ("An inspector's element values are fold units"; "The host and the reader share the folds" with scenarios for a host `folded`, `[]` and `undefined`; "Expanding everything", "Collapsing everything"). It matches the code's model (`folded` getter returns the defaults until set, `#setFolded` stores exactly the set, index.ts:1158-1190, 1375), and design.md compares deltas, `detailsState` and this model. Which values are units is computable from the tree (`inlineable`, source.ts:1270). What is still unsaid, values in inspectors that are not open, is RF14.

### ✅ Verified - RF2 Three polish-visual-values requirements that say inspector values are not fold state are left unmodified
- **Severity:** High
- **Evidence:** polish-visual-values/specs/viewer/spec.md: "A deep value outside the group reading
  keeps its reading" says such a value "SHALL NOT enter `folded`" (scenario: "`folded` SHALL NOT
  list its key"); "Selecting opens the element values that hold the selection" says the values a
  selection opens "SHALL NOT enter `folded` and SHALL fire no `nx-fold`" (three scenarios assert
  `folded` unchanged and no event); "The element takes its properties whenever they are set" lists
  the properties without `opened`. This change's "An inspector's element values are fold state"
  and "each change … SHALL fire `nx-fold` with both" contradict the first two, and `opened` set
  before upgrade is unspecified (`PROPERTIES` at index.ts:158).
- **Recommendation:** Add MODIFIED blocks for all three. Decide whether a value a selection opens
  enters `opened` and fires `nx-fold` (a group revealed by selection does today, index.ts:1863-1868)
  and whether "A redraw selects the shut value that hides the selection" still holds unchanged.
- **Fix:** MODIFIED blocks for "A deep value outside the group reading keeps its reading" (a fold unit; `folded` lists it after a fold) and "Selecting opens the element values that hold the selection" (opened values leave `folded` and fire `nx-fold` with the selection, as groups do). With no new property, "The element takes its properties whenever they are set" needs no change. "A redraw selects the shut value…" stays as is (task 5.4).
- **Verification:** Both requirements are MODIFIED with polish's scenarios kept and their fold assertions deliberately reversed (the deep value's key is listed after a fold; a selection removes the keys and fires `nx-fold`, once for two values). No property is added, so "The element takes its properties whenever they are set" stands. "A redraw selects the shut value that hides the selection" and "Folds follow the selection" read correctly unchanged.

### ✅ Verified - RF3 Requirements and scenarios that still read the kind as written, or always, are not modified, and this delta disagrees with itself
- **Severity:** High
- **Evidence:** After this change these polish deltas would be false or ambiguous: "An element value
  reads as a field that unfolds" (field reads "the element's icon, kind and the value it is named
  by", unconditionally); "A folded element value is named as a row is" (scenario reads `Note` and
  `Call back`); "A folded element value sums up what it sets" ("summary after its kind"; scenarios
  read `Booking`, "its kind and `Northwind Bakery`", `Appearance`, `Screen` without saying the
  property's type); "A summary looks one level…" and the deep-value scenarios (`Finish.carryOn`);
  "A case reads as its name in words" (scenario "An element value's kind keeps its case": kind
  SHALL read `color` as written); "A folded element value group reads on its property's row" ("its
  kind as written", `Action.go`). Inside this delta, the MODIFIED scenario "A case of the
  property's union" keeps `color` on the field's line but `Color` unfolded, while "A kind reads by
  its label or in words" says every kind chip reads in words. The folded header rule ("the same
  line followed by what it is named by or its summary") also drops the kind where the type names
  it, which none of the above allow for.
- **Recommendation:** Add MODIFIED blocks (full text) for each, with the property's type stated in
  every scenario that asserts a kind or its absence, and make the line reading and the unfolded
  chip agree (`Color` in both, or state why the line keeps the written case).
- **Fix:** MODIFIED blocks with the property's type stated in each kind scenario: "An element value reads as a field that unfolds", "A folded element value is named as a row is" (plus "The type names the kind"), "A folded element value sums up what it sets" (plus "A folded value whose type names it"), "A named element value enters a summary by its name", "A summary looks one level…" (`Carry on`), "A case reads as its name in words" (kind reads `Color`), "An element value that holds an element value reads as a folded group", "A folded element value group reads on its property's row", and "References and nested values…" (`Color`). The line reading and the unfolded chip both read `Color`.
- **Verification:** Each polish requirement named in the finding is MODIFIED with every polish scenario kept or deliberately replaced (checked by diff against polish's text), the property's type stated wherever a kind or its absence is asserted, and line and chip both reading `Color`. Two leftovers are recorded separately and do not reopen this: the `Go` reading in "Unfolding a deep value" (RF13) and polish's "A visualizer keeps a value off its line", still unmodified (RF15).

### ✅ Verified - RF4 Whether rows and group headers read kinds in words is an open question in design.md but already normative in the spec
- **Severity:** Medium
- **Evidence:** "A kind reads by its label or in words" covers "a row's or a group's kind", so every
  composition row changes (`LinearGradient` reads `Linear gradient`) for every host, along with
  `aria-label`s, 19 viewer test references to `.sheet-kind`/`.nested-kind` and the playground
  browser script that finds rows by kind text (check-inspector-browser.mjs:131). Design's Open
  Questions still asks whether rows should. In the group reading property names are drawn as
  written (`writeSheet`, source.ts:1655-1660: rows read `screen`, `eyebrow`), so a worded kind
  above source-named rows is a mixed voice. "A group read as written" is ambiguous between the
  group reading and an element that cannot be a group and reads as its tags.
- **Recommendation:** Resolve the question before implementation and scope the requirement to the
  answer; define "outside code" by naming each reading (row, group header, inspector field, field
  line, summary, tags); add tasks for the tests and browser checks that assert kind text.
- **Fix:** Decided: rows and group headers read kinds in words too; the open question is removed from design.md, which explains the mixed voice with group-reading property names and lists the changed `aria-label`s and tests as a risk. "A kind reads by its label or in words" now says where it applies (outside code) and where the written name stays (hover card, tag reading, declarations, Source). Tasks 3.3 cover the tests and browser script.
- **Verification:** design.md has no open question left and states the decision and the mixed voice with group-row property names; the requirement names where the written name stays (hover card, tag reading, declarations, Source); task 3.3 covers the `.sheet-kind` / `.nested-kind` tests and `check-inspector-browser.mjs`. No main-spec scenario asserts a multi-word kind on a row, so none is contradicted.

### ✅ Verified - RF5 The words rule for kinds is underspecified, and some kinds cannot be labelled
- **Severity:** Medium
- **Evidence:** The property-label rule (`derivedLabel`, labels.ts:15-33) turns `NPSQuestion` into
  `Nps question` and `QRCode` into `Qr code`; polish's case rule keeps such names as written, but
  this spec invokes the property rule for kinds and only "its case in words" for case-qualified
  kinds, without saying whether the case exceptions (two capitals, three characters or fewer,
  sibling collisions) apply. A union case that is an element (`Paint.color`, `Finish.carryOn`) and
  an element function cannot take `label` or `open`: a visualizer cannot target a union (ReachMe's
  chat-link.nx says so in its header) and `FunctionVisualizer` gains neither field.
- **Recommendation:** State the kind rule with scenarios for an acronym-led name and a
  case-qualified kind; say which exceptions apply; say explicitly that cases and element functions
  have no label (or add one) and list it under non-goals.
- **Fix:** Kinds use the case-words rule with its exceptions (two capitals in a row, three characters or fewer); sibling collisions do not arise (design.md). Scenario "Kinds in words" covers `NPSQuestion` and `Finish.carryOn` → `Carry on`. proposal.md non-goals say cases and element functions take no `label` or `open`; source-tree says element functions and aliases carry neither.
- **Verification:** The rule and its two exceptions are in "A kind reads by its label or in words", with `NPSQuestion` and `Finish.carryOn` in the scenario; proposal.md's non-goals and the source-tree requirement say cases, element functions and aliases take no `label` or `open`. One scenario elsewhere breaks the three-character exception, and a case-qualified kind can collide with a sibling case, contrary to design.md: RF13.

### ✅ Verified - RF6 `open` is not defined against the short-value line reading, lists or non-element properties
- **Severity:** Medium
- **Evidence:** A short value reads on its field's line and has no unfolded state unless its
  chevron is used (`inline = !open && inlineable(at)`, source.ts:1229). The proposal's own example
  ("the identity and the brand start open") includes ReachMe's `brand=<BrandStyle brandColor=…
  onBrandColor=… />`, which is inlineable. The spec does not say whether `open=true` beats the line
  reading, how it combines with `inline=true`, what it means on a property holding a list of
  elements or a scalar, or whether analysis flags it there.
- **Recommendation:** Add the rule and a scenario each for `open=true` on a short value, on a list
  property and on a non-element property.
- **Fix:** "A visualizer chooses which element values start open": `open` does not change a value read on its field's line, a list or a non-element value, and analysis does not flag it there; scenario "A short value keeps its line" (ReachMe's brand). Short values on their lines are not fold units ("An inspector's element values are fold units"), so `expandAll` leaves them.
- **Verification:** "A visualizer chooses which element values start open" says `open` leaves a value on its field's line, a list and a non-element value alone and that analysis does not flag it, with the ReachMe `brand` scenario (`BrandStyle` with two colors is inlineable by source.ts:1270-1295). proposal.md points to `inline=false` for a host that wants such a value open.

### ✅ Verified - RF7 Starting folds from visualizers behave differently for groups and inspector values once anything is folded
- **Severity:** Medium
- **Evidence:** "Until the host or the reader folds anything" is, for groups, a snapshot taken at
  the first fold of anything (index.ts:1375, 1563): after that, or with any persisted `folded`, a
  visualizer's `open` no longer applies to groups, including ones added by later edits, while under
  the ADDED delta rule it keeps applying to inspector values. Polish's "An element value that holds
  an element value reads as a folded group" still says a deep group "SHALL start folded" with no
  exception for `open=true`. The proposal's claim that a host keeping `folded` sees "the
  visualizer's starting folds" holds only for a host that never sets `folded`.
- **Recommendation:** Say which behavior is intended for each reading, modify the deep-group
  requirement to admit `open`, and add a scenario with a persisted `folded` plus a visualizer
  `open`.
- **Fix:** One behavior for both readings: `open` is part of the defaults, which apply until `folded` is set; once set it alone decides and `open` does not reach units added later (stated in the requirement and design.md). The deep-group requirement admits `open`; scenarios "A deep value that starts open" and "The host's folds win" (persisted `folded` over `open=true`).
- **Verification:** One behavior for both readings: `open` is part of the defaults, `folded` once set is exact, and a unit added later reads open (requirement, design.md and its risks agree, and it is what a group added later does today). The deep-group requirement admits `open`; "A deep value that starts open" and "The host's folds win" cover the two cases asked for.

### ✅ Verified - RF8 A spec scenario cannot pass analysis, and the "type leaves open" rule omits cases design.md relies on
- **Severity:** Medium
- **Evidence:** visualizer-library "Naming a kind and opening it" declares `type Focused extends
  Appearance` over a non-abstract `Appearance`; analysis rejects that ("only abstract records may
  be extended", crates/nx-hir/src/records.rs:184), so "analysis SHALL accept" fails for an
  unrelated reason. The same fact makes "a base, an abstract record" one case. design.md says an
  alias of the record also drops the kind, but the requirement does not, and `impliedKind`
  (source.ts:1301-1321) compares the declared type string to the element's name without resolving
  aliases. The fallback when the property's type is unknown (undeclared attribute, declaration
  missing from the table) is unstated. The rule itself is computable from the tree: property
  `type` strings, the node's declaration and its `kind`, alias `type`, last-segment comparison for
  import aliases, `?`/`*`/`+` suffixes stripped.
- **Recommendation:** Write `abstract type Appearance` in the scenario; add alias scenarios (an
  alias of the record, an alias of a union) and the unknown-type fallback (show the kind) to the
  viewer requirement.
- **Fix:** Scenario uses `abstract type Appearance`. New requirement "A kind reads only what the property's type leaves open" states the computable rule (strip `?`, follow aliases, last segment, union case, unknown type shows the kind) with scenarios for an abstract base, an alias of the record, an alias of a union and an unknown type.
- **Verification:** The scenario uses `abstract type Appearance`, which `type Focused extends Appearance` may extend (records.rs:184; same form as record-type-inheritance's scenarios). "A kind reads only what the property's type leaves open" gives the rule with scenarios for an abstract base, an alias of the record, an alias of a union and an unknown type; ReachMe's `standaloneAppearance?: StandaloneChatAppearance` (abstract) and `identity?: ChatIdentity` fall out as the scenarios say.

### ✅ Verified - RF9 The header line leaves the icon, the element value's own hit target and the layout unspecified
- **Severity:** Medium
- **Evidence:** Today a field is label column plus value cell, with chevron, icon, kind and nested
  inspector all inside the cell under the element value's node (`writtenField`/`writeNested`,
  source.ts:1160-1262); the new header is "chevron, label, kind chip, menu", chevron before the
  label, with no icon (ReachMe gives each appearance kind one). When the chip is absent the header
  holds only the property's label: nothing on it selects the element value itself, shows the
  kind's hover card or doc, and the coverage test still needs the element's key drawn once. The
  shared label column (40% rule) and the layout pass that starts nested fields under the kind
  (index.ts:~4292-4320) both assume the old structure. A folded value with no kind, no name and no
  summary reads as a bare label.
- **Recommendation:** Specify where the icon goes, what the reader clicks to select the element
  value, where the kind's hover card lives when there is no chip (for example on the label's
  card), whether the header's label stays in the label column, and what a folded value with
  nothing to read shows.
- **Fix:** "An element value reads on one header line": chevron left of the label in the label column, then icon, chip, folded name or summary, then menu; the value column is the element value's node (click selects it, key drawn once, even when empty); "A kind's hover card is on its icon and chip" puts the card on the label when neither shows. A folded value with nothing to read shows its label and icon, as polish's "header alone". Layout pass in task 4.2.
- **Verification:** "An element value reads on one header line" places the chevron, label, icon, chip, folded name or summary and menu, makes the value column the element value's node (selectable when empty, key drawn once), and "A kind's hover card is on its icon and chip" covers the case with no icon and no chip. The three requirements split out of "The inspector shows properties as labeled fields" keep all of its clauses and scenarios. The requirement does not allow for a short value on its line: RF16.

### ✅ Verified - RF10 tasks.md is too thin to implement or verify from, and does not sequence after polish-visual-values
- **Severity:** Medium
- **Evidence:** Nine one-line tasks with no verification, against polish's per-task checks. Missing:
  the dependency on implementing polish first; the Rust tree types and the node and wasm bindings
  named in the proposal's Impact; remapping `opened` keys when an edit moves list items and firing
  `nx-fold`, as `#chosenFolded` does (index.ts:1045-1056, 1089-1092); pruning `opened` keys a new
  tree no longer has; `NxFoldDetail` and the `PROPERTIES` list; the layout pass; the playground
  browser scripts; one test per spec scenario.
- **Recommendation:** Expand tasks to one per requirement with a named test for each scenario, and
  state that work starts after polish-visual-values lands.
- **Fix:** tasks.md rewritten: 0.1 sequences after polish; per-area tasks naming files (visualizer.nx, visualizers.rs, source_tree.rs, protocol, bindings, labels.ts, source.ts, index.ts layout pass and `#chosenFolded` remapping, README, browser scripts) with one named test per scenario.
- **Verification:** tasks.md sequences after polish (0.1), names the files per area (library, `visualizers.rs`, `source_tree.rs`, protocol and bindings, `labels.ts`, `source.ts`, the `index.ts` layout pass and `#chosenFolded` remapping, README, browser scripts) and names a test per scenario. Task 5.2/5.3 do not say where the keys of undrawn inspector values come from: RF14.

### ✅ Verified - RF11 `opened = undefined` meaning "none" can shut what the reader opened for hosts that pass properties through
- **Severity:** Low
- **Evidence:** A host that sets every property on each render and keeps only `folded` would set
  `opened` to `undefined` after each `nx-fold`, closing the value the reader just opened;
  `folded`'s setter avoids the equivalent by ignoring a set equal to the current one
  (index.ts:1162-1173). The spec also does not say whether `undefined` for one of the two restores
  defaults for that half.
- **Recommendation:** Define `undefined` per property, and add a scenario for a host that handles
  `nx-fold` by setting only `folded`.
- **Fix:** Moot: `opened` is dropped. `folded` keeps its existing semantics, including `undefined` restoring the defaults; a host that handles `nx-fold` by setting `folded` keeps exactly what the reader chose.
- **Verification:** Moot as the fix says: `opened` appears only in design.md, as the alternative it rejects, and `folded` keeps its setter semantics (an equal set is ignored, `undefined` restores the defaults).

### ✅ Verified - RF12 `label` not inheriting needs its own resolution path and a scenario for several visualizers of one kind
- **Severity:** Low
- **Evidence:** `ResolvedVisualizer::apply` merges every attribute uniformly along the base chain
  and across modules (crates/nx-language-service/src/visualizers.rs:165-270), and property
  visualizers inherit the same way. `label` must apply only from visualizers of the kind itself
  while still merging the declaring module, other modules and host modules; the spec has no
  scenario for a host module's label over a library's, an empty `label`, or a property `open`
  inherited from a base's visualizer (ReachMe lists `identity` on `ChatAppearance`). The existing
  requirements that enumerate the fields (`ElementVisualizer and PropertyVisualizer describe an
  element`; source-tree "The answer carries resolved visualizer declarations when asked") are
  extended by parallel ADDED requirements rather than MODIFIED.
- **Recommendation:** Add those scenarios, and say that a property's `open` inherits with its
  property visualizer.
- **Fix:** "A kind's label names that kind alone" (visualizer-declarations ADDED) gives `label` its own resolution path; scenarios for a host module's label over a library's, an empty label, and a derived kind. "Property visualizers merge by property" adds an inherited property `open` scenario. The merge requirement is MODIFIED ("Every attribute SHALL be inherited, except a kind's `label`") and `ElementVisualizer` is MODIFIED. The source-tree and `PropertyVisualizer` field lists are extended by short ADDED requirements because the strict validator rejects MODIFIED blocks of the existing length.
- **Verification:** "A kind's label names that kind alone" gives `label` its own path with scenarios for a derived kind, a host module over a library and an empty label; "Property visualizers merge by property" carries the order rule out of the merge requirement unchanged and adds an inherited property `open` (ReachMe's `identity` on `ChatAppearance`). The merge requirement and `ElementVisualizer` are MODIFIED with every main scenario kept; `PropertyVisualizer`'s field list in the new requirement matches visualizer.nx plus `open`. The source-tree addition sits beside "The answer carries resolved visualizer declarations when asked" without contradicting it; the split is coherent.

## New Findings Discovered During 2026-12-17 12:26 Verification

### ✅ Verified - RF13 A two-letter case reads `Go`, against the kind rule, and case-qualified kinds can collide
- **Severity:** Low
- **Evidence:** "A kind reads by its label or in words" keeps a name as written "when it holds two
  capitals in a row or is three characters or fewer", and reads a case-qualified kind as its case.
  The modified scenario "Unfolding a deep value" ("A folded element value group reads on its
  property's row") has `<Action.go …/>` in a property typed `Action` read `Go`; by the rule it reads
  `go`, as polish's cases `nps` and `sm` do. Task 3.4 asks for a test of that scenario and task 3.1
  for the rule, so the two tests disagree. design.md says "Sibling collisions do not arise for kinds
  (one name, one declaration)", which is true of records but not of case-qualified kinds: with
  `Finish.carryOn` and `Finish.carry_on` a case chip reads `carryOn` (polish's collision exception)
  while the element's kind reads `Carry on`.
- **Recommendation:** Make the scenario read `go` (or use a case longer than three characters), and
  say whether a case-qualified kind takes the collision exception so a case reads the same as a chip
  and as a kind.
- **Fix:** Scenario now reads `go` (three characters or fewer kept as written). The kind rule takes polish's case-words exceptions whole, sibling collision included for case-qualified kinds; design.md corrected.
- **Verification:** "Unfolding a deep value" now reads `go`, kept as written; "A kind reads by its label or in words" takes "A case's words come from its name" with its exceptions, so a case-qualified kind keeps the sibling-collision exception and reads as its chip does, and design.md says the same. No other scenario asserts a kind of three characters or fewer in words. Left for implementation, not reopening: task 3.1's parenthesis names only two of the three exceptions and gives `kindWords(name)` no siblings to compare; the requirement governs.

### ✅ Verified - RF14 Inspector element values that are not drawn are not placed in or out of the fold state
- **Severity:** Medium
- **Evidence:** The unit is "an element value an inspector draws … one unit wherever it is drawn",
  but an inspector draws its values only while it is open, and most are closed. The defaults ("each
  inspector element value that does not read on its field's line SHALL be folded") and `collapseAll`
  ("fold … everything, inspector element values included") must therefore list values no inspector
  is drawing, or a value reads open the first time its inspector opens after the reader's first fold
  (the snapshot) or after `collapseAll`, since `folded` is exact once set. Today `defaultFolded` is
  computed from the tree (source.ts:210) but `collapseAll` collects keys from the fold controls in
  the DOM (`#foldKeys`, index.ts:1177-1185, 1544-1547), which never include a closed inspector's
  values. The first finding asked this ("drawn or not"); the requirement, the "Collapsing
  everything" scenario (it does not say whether the inspector is open) and tasks 5.2/5.3 do not
  answer it. The set is computable from the tree: every element that is a property's sole value,
  can read as a field and is not `inlineable`.
- **Recommendation:** Define the unit by the tree ("an element value an inspector would draw as a
  field that does not read on its line"), say that the defaults and `collapseAll` list such values
  whether or not their inspector is open, add a scenario (collapse everything, then open a row's
  inspector: its Agent value reads folded) and name the tree walk in tasks 5.2 and 5.3.
- **Fix:** Fold units are defined from the tree (every property's element value not read on its line, drawn or not); scenario "Values in closed inspectors"; design.md and tasks 5.2/5.3 say `collapseAll` and the defaults snapshot gather keys from the tree, not drawn controls.
- **Verification:** Done as asked: the unit is defined from the tree, "drawn or not"; scenario "Values in closed inspectors"; design.md and tasks 5.2/5.3 gather the defaults and `collapseAll` from the tree (`inlineable` is computable from the tree, source.ts:1270-1295). Still wrong: the definition is now wider than what an inspector can fold. "Each property's element value in the tree that would not read on its field's line" takes in a value an inspector cannot draw as a field at all (`nestable`, source.ts:1178, 1199-1203: a tag holding content or a comment among its attributes reads as written, with no chevron). (a) It contradicts this delta's own "A deep value that cannot be a group" ("SHALL NOT start folded and SHALL NOT enter `folded`"): by the fold-unit requirement that value is a unit, starts folded and is listed by `collapseAll`. (b) A property's element value that holds items is not deep and reads as an ordinary group in the group reading, open by default today; read literally it now starts folded, since it is "a property's element value that would not read on its field's line", keyed by the same element. design.md's "or a value that cannot read on a line" has the same width, and tasks 5.2/5.3 repeat it. To close: restrict the unit to an element value an inspector reads as a field (its tag holds properties alone, with no comment among them) that does not read on its line, in the requirement, design.md and tasks 5.2/5.3, as the original recommendation worded it.
- **Fix:** Fold units are now element values an inspector reads as a field (tag holding properties alone, no comment among them, as `nestable` decides) that do not read on their line, drawn or not. Values read as written are no units, consistent with "A deep value that cannot be a group". Updated in the fold-unit requirement, design.md and task 5.2.
- **Verification:** (2026-12-17 12:31) The unit is now "each property's element value in the tree that an inspector reads as a field (its tag holding properties alone) and not on its line … drawn or not", which is the set `writtenField` nests (`nestable`, source.ts:1175, 1199-1203) less `inlineable`. Both points of the 12:28 reopening are closed: (a) a value with a comment among its attributes is not read as a field, so it is no unit, does not start folded and is not listed by `collapseAll`, as "A deep value that cannot be a group" says; (b) a value that holds items is not read as a field, so the group reading's open default stands. design.md ("A value an inspector cannot read as a field reads as written and is no unit") and task 5.2 (per `nestable`) say the same; task 5.3's "inspector units" takes 5.2's definition. "Values in closed inspectors" is kept. The edit pushed the requirement text past 500 characters, which fails `openspec validate --strict`: RF17. Wording left for implementation, not reopening: the requirement's parenthesis omits "no comment among them", which design.md and task 5.2 state and `nestable` checks; "The host and the reader share the folds" still says "each inspector element value that does not read on its field's line", to be read as the units this requirement defines; and a deep value whose tag holds properties alone but which "a row cannot show" is a unit by its inspector field, so its key can be in `folded` while the group reading draws it as written with no fold.

### ✅ Verified - RF15 One polish scenario still asserts a kind without the property's type
- **Severity:** Low
- **Evidence:** polish-visual-values "A short element value reads on its field's line", scenario "A
  visualizer keeps a value off its line": "its field SHALL read its kind folded, with the chevron,
  and not its properties". It is not modified here. After this change the field reads no kind when
  the property's type names the element, and reads the value's name or summary (two short strings)
  after its icon, so the scenario is wrong or ambiguous in the same way the others were.
- **Recommendation:** Add a MODIFIED block for that requirement with the property's type stated
  (for example typed by an abstract base, so the kind reads) and what follows the kind.
- **Fix:** Polish's "A short element value reads on its field's line" is MODIFIED: the scenario states a property typed by the abstract `Item` and reads the kind `Note`.
- **Verification:** "A short element value reads on its field's line" is MODIFIED with polish's requirement text unchanged and its one scenario restated: a property typed by the abstract `Item` holds a `Note` with `inline=false`, and the field reads folded with the chevron and the kind `Note`, consistent with "A folded value named by its one setting". Task 3.4 lists it. The scenario does not say what follows the kind (by "A folded element value sums up what it sets", the two strings as a summary); "not its properties" is read as not as fields on its line.

### ✅ Verified - RF16 The header line requirement does not allow for a short value read on its line
- **Severity:** Low
- **Evidence:** "An element value reads on one header line" covers every element value an inspector
  draws as a field and lists what the value column holds ("its icon, a kind chip when a kind reads,
  and, folded, what names it or its summary") and that "a click anywhere in the value column, empty
  or not, SHALL select the element value". A short value shut on its line holds its properties there
  instead ("View box SHALL read `X 0  Y 0  Width 400  Height 240`"), each its own node: a click on
  one selects or edits that property and dragging its label scrubs it ("A short element value reads
  on its field's line", "A short value's property is already drawn"). Read literally the new
  requirement removes both.
- **Recommendation:** Say that a value read on its line holds its properties in place of a name or
  summary, and that a click in the value column selects the element value except on something inside
  it that is itself a node.
- **Fix:** The header-line requirement now excludes a value read on its field's line, which keeps its line reading with its properties as their own nodes; task 4.1 says so.
- **Verification:** "An element value reads on one header line" now applies to an element value an inspector draws as a field "unless read on its field's line", so a short value keeps its line with its properties as their own nodes, clicked and scrubbed as polish says; opened by its chevron it reads under the header line, whose chip reads what its line read. Task 4.1 says the same. The click rule needs no exception once line-read values are excluded: a header line's value column holds the icon, the chip and the name or summary, none a node of its own.

## Questions
- Should an inspector value's openness live in `folded`/`opened` at all, or in `detailsState`, which
  hosts already keep for inspectors?
- Does `expandAll` open inspector element values, and does `collapseAll` shut ones a visualizer
  starts open?
- Do composition rows and group headers read kinds in words (design.md's open question)?
- With `open=true` on a short value, does it read unfolded instead of on its line?

## Summary
- The motivating case works on paper: `standaloneAppearance` is typed by the abstract
  `StandaloneChatAppearance`, so the kind is open and reads as a chip; `identity` is typed
  `ChatIdentity`, so it reads none. Both sit in the root row's inspector, which is why `opened`
  matters for ReachMe. The rule is computable from the source tree as it stands.
- The visualizer-library and source-tree deltas are small and implementable (RF8, RF12).
- The viewer delta is not ready: the fold-state model is self-contradictory (RF1), and polish
  requirements that say the opposite on fold state and on kind reading are left unmodified (RF2,
  RF3). `openspec validate --strict` passes, with the expected note that two MODIFIED headers exist
  only once polish-visual-values is archived.
- 12 findings: 3 High, 7 Medium, 2 Low.

## Verification (2026-12-17 12:26)
- RF1 to RF12: all 12 verified; none reopened.
- New: RF13 (Low), RF14 (Medium), RF15 (Low), RF16 (Low), all open.
- `openspec validate name-kinds-and-open-values --strict`: valid, with the expected INFO that archive
  would refuse the viewer delta until `polish-visual-values` is archived. Thirteen of the fourteen
  MODIFIED viewer requirements depend on polish (twelve it adds, and "References and nested values
  read by what they name", whose text it rewrites), not two as the summary above said. Each keeps
  polish's scenarios or replaces them on purpose.

## Verification (2026-12-17 12:28)
- RF13, RF15, RF16: verified. RF14: reopened (the fold unit is defined wider than what an inspector
  can fold, against "A deep value that cannot be a group" and the group reading's open default).
- RF1 to RF12: left as verified. No new findings.
- `openspec validate name-kinds-and-open-values --strict`: valid, with the expected INFO that archive
  would refuse the viewer delta until `polish-visual-values` is archived (it names the first header
  not found, "An element value reads as a field that unfolds").

## Fix after 12:28 verification
- **RF14 Fix:** Fold units are now element values an inspector reads as a field (tag holding properties alone, no comment among them, as `nestable` decides) that do not read on their line, drawn or not. Values read as written are no units, consistent with "A deep value that cannot be a group". Updated in the fold-unit requirement, design.md and task 5.2.

## Verification (2026-12-17 12:31)
- RF14: verified. RF1 to RF16 are all verified.
- New: RF17 (Low), open.
- `openspec validate name-kinds-and-open-values --strict`: fails (exit 1) on one WARNING, RF17; the
  expected INFO about `polish-visual-values` is unchanged.

## New Findings Discovered During 2026-12-17 12:31 Verification

### 🟡 Fixed - RF17 The fold-unit requirement text is now over 500 characters and fails strict validation
- **Severity:** Low
- **Evidence:** `openspec validate name-kinds-and-open-values --strict` exits 1 with `WARNING
  viewer/spec.md: ADDED "An inspector's element values are fold units": Requirement text is very
  long (>500 characters)`. It was valid at the 12:26 and 12:28 verifications; the RF14 fix added
  "that an inspector reads as a field (its tag holding properties alone)" to the requirement's
  first sentence, on an unwrapped line.
- **Recommendation:** Shorten the requirement below 500 characters or split it, for example move
  "A value read on its line SHALL NOT be one: its chevron opens it while its inspector is open" to
  a requirement of its own with the "Expanding everything" Thickness case as its scenario, and
  rewrap the line to 100 columns. Keep "reads as a field" in the definition.
- **RF17 Fix:** The fold-unit requirement is shortened (the line-read sentence moved to its own requirement "A value read on its line is not a fold unit", with a scenario); its parenthesis now says "no comment among them", and "The host and the reader share the folds" says "each inspector element value that is a fold unit". `openspec validate --strict` passes again.
