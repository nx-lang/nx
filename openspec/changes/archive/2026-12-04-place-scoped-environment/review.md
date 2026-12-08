# Review: place-scoped-environment

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the ten spec deltas under `specs/`
(`environment-values`, `nx-ir-format`, `ir-templates`, `reactivity`, `component-instance-tree`,
`component-action-handlers`, `value-equality`, `rust-ir-runtime`, `typescript-ir-runtime`,
`executable-code-generation`), at head `6990c5f1`.
**Reviewed code:** none is changed; this is a review of the spec. The code the spec describes was
read to check its claims: `crates/nx-codegen/src/formulas.rs`, `crates/nx-ir-runtime/src/eval.rs`
(`bind_content`, `bind_parameter`), `normalize.rs`, `environment.rs` (`captured_overrides`),
`reuse.rs`, `crates/nx-ir/src/model.rs`, `crates/nx-types/src/infer.rs`
(`named_type_is_element_like`), `crates/nx-hir/src/prepared.rs`, the conformance corpus, and the main
specs `environment-values`, `reactivity`, `component-instance-tree`, `component-action-handlers`,
`value-equality`, `value-stream`, `typescript-ir-runtime`.
**Also read (read-only):** `add-reactive-template-runtime` (PR #92) design.md, its `reactive-runtime`
delta, its review.md (RF32–RF36) and `ir_session_tests.rs`.

**Checks that passed:**
- `OPENSPEC_TELEMETRY=0 openspec validate place-scoped-environment --strict` reports the change
  valid. Every requirement has `SHALL` on its first line. The one MODIFIED requirement carries the
  whole requirement, with its three existing scenarios.
- Node kind `33` and the feature `environment-v4` are free on the base branch (kinds end at `32`,
  features at `environment-v3`; `keys-v1` from #94 takes no kind) and on #92's branch.
- The claim that no corpus golden moves holds for the programs I read by hand (`handlers`,
  `environment-handlers`, `environment`, `design-tokens`, `design-tokens-theme`, whose `Box` and
  `Stack` are external or whose content reads the environment only in handler bodies and formula
  overrides). It depends on the exclusions of Decision 2 being implemented exactly; task 1.6 checks
  it.
- Content passed through several layers by plain forwarding works as specified: `{body}` and
  `{provide … { body }}` in a wrapper's own component use have an empty read set, so they are
  evaluated where written, which only stamps and forwards the formula, and the last component
  places it under every stamp.

## Findings

### ✅ Verified - RF1 An item that operates on forwarded content has an empty read set, so it runs the content where the wrapper writes it and ignores the place
- **Severity:** High
- **Confidence:** High
- **Location:** design.md Decision 2 ("Content that reads no environment gives the same value at any
  place"), Decision 4; specs/environment-values "Content a component use carries…" (construction
  read set) and "An operation that needs placed content…"
- **Evidence:** the construction read set is static and counts only `env.` reads, named
  functions and values, run-time callees and prop defaults (`formulas.rs` `direct_reads`). A read of
  a local is not in it. A local can hold a content formula, and Decision 4 makes iteration, `?`,
  `is`, `==`, text and member reads run that formula in the environment of the operation. So in

  ```nx
  component <Frame content body: Element+ /> = { <div>{provide env.surface=dark { body }}</div> }
  component <Card content items: Element+ /> = {
    <Frame>{for item in items { <li>{item}</li> }}</Frame>
  }
  ```

  with `<Card><span>{env.surface}</span></Card>`, the `for` item in `Card` has an empty read set. It
  is computed where it is written, in `Card`'s body. The iteration runs the caller's content there,
  and the `span` reads `light`. `Frame`'s provide never reaches it. The same holds for
  `<Frame>{if body? { body }}</Frame>` (the check runs early) and for any wrapper that maps, counts or
  tests its children before handing them on. This is the layered design-system case the change is
  for, and the result is silently the old behaviour. Decision 2's premise is false for such an item:
  its value depends on the environment through a captured formula.
- **Recommendation:** add to the construction read set every operation of Decision 4 whose operand
  may hold a content formula. The static type decides it: an operand whose type is element-typed, or
  `object`, or a sequence or record that can hold one. Plain forwarding (`{body}`, a `provide`
  around it, passing it as a prop) stays out. State the rule in the requirement and add the `Card`
  and `Frame` scenario. Recount the corpus afterwards, since items such as `for child in children`
  in an authored component's content now become formulas.
- **Fix:** Moot under the general rule the owner chose (markup reads where it is placed, wherever
  written). A markup formula is always one element, so iteration, counting and presence never run it
  (environment-values "An operation that reads deferred markup…"); the `li` in `Card` is built where
  written holding the formula, and `Frame` runs it under its provide. Scenario "A wrapper that maps
  its children keeps them themable" pins the `Card`/`Frame` case. The corpus was recounted under the
  new rule (design Decision 11).
- **Verification (2026-12-04 06:05):** The reported case is fixed. Sequence operations and type checks no longer run a formula (environment-values, "An operation that reads deferred markup…"), so the `li` holds the formula and `Frame` runs it; the scenario "A wrapper that maps its children keeps them themable" pins it. The same flaw remains for the operations that still run a formula (member read, field pattern, `==`, text), which the own read set does not count. That is opened as RF18.

### ✅ Verified - RF2 "Changes #92 needs" item 1 is wrong: fragments that are not placed content can read the environment and must keep the environment they were made in
- **Severity:** High
- **Confidence:** High
- **Location:** design.md "Changes #92 needs", item 1 ("Other fragments read no environment at
  construction, so any of the rules gives them the same values; #92 should use the place for all of
  them and drop the made-in environment"); #92 design.md Decision 2 and its `reactive-runtime`
  requirement "A construction that yields a node is a fragment until it is placed"
- **Evidence:** in #92's engine every construction that roots a stream template is a lazy fragment,
  whatever wrote it: `let x = <b>{env.mode}</b>`, `wrap(<b>{env.mode}</b>)`, a `Tab` record's
  `body`, the content of an external component, a function's result. Their holes read the
  environment. This change requires each of them to read where it is written (scenarios "A value
  computed earlier keeps its value", "A function argument is computed where it is written", "A data
  prop is computed where it is written"). If #92 instantiates all fragments in the environment of
  the place, those three scenarios give `"box"`, `"wrap"` and `"tabs"`.
- **Recommendation:** rewrite item 1. A fragment made by an `envContent` node runs its holes in the
  environment of its place. Every other fragment keeps the environment it was made in, as stage A
  does now. Say that #92 therefore carries both rules, and count that cost when judging RF9.
- **Fix:** Rewrote "Changes #92 needs" item 1 for the general rule: #92's fragments are already lazy
  everywhere, and every fragment instance now uses the environment of its place, which is what
  ordinary evaluation gives for every markup node (deferred, or computed where written only when
  that gives the same value). The three scenarios that contradicted it (let, function argument,
  record) now read the place, so #92 keeps one rule.
- **Verification (2026-12-04 06:05):** Item 1 now gives one rule for every fragment, and the three scenarios that contradicted it read the place. One kind of fragment still does not fit, a record that roots a template; that is opened as RF20.

### ✅ Verified - RF3 The "Changes #92 needs" list leaves out what #92 removes and several rules that disagree with this change
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md "Changes #92 needs"; specs/component-instance-tree; specs/reactivity (last
  sentence); tasks 2.7, 2.8; #92 design.md Decisions 2, 9, 20 and its `reactive-runtime` delta
- **Evidence:** the list has eight items and misses these.
  1. #92 retires the instance tree (`component-instance-tree` "The instance tree is retired",
     Decision 20 deletes `tree.rs` and rebinding). This change adds a requirement to that capability,
     tree sentences to `reactivity`, and tasks 2.7 and 2.8 on `tree.rs`. #92's deltas need to remove
     or rehome them, and the session needs its own rule for the owner of a handler made by a content
     fragment (the builder's scope, not the placing instance) and for comparing two content
     fragments in a prop cell.
  2. #92 says "A check of a fragment against a declared type … SHALL NOT force it". This change
     lists a check against a type among the operations that run a content formula (RF7).
  3. #92 forces every value a handler returns, at every depth, before it is written to state or
     emitted. This change lets state and stored instances hold content formulas (Decision 8). The
     build and rebuild models compare the two paths, so they would differ.
  4. #92 normalizes host-supplied descriptors and refuses handler records in them (its RF34 and
     commit `8042372b`). The build model renders children through the bare lifecycle, which now
     hands `$content` records in descriptors. #92 has to accept them there.
  5. #92's identity path names a fragment item by its template and creating scope. A content
     fragment is created in the builder's scope and instantiated under the placing instance. The
     path rule needs a sentence for it.
  6. #92's kept top-level results (its RF32) must not keep a run of a content fragment across
     environments.
  7. #92's "One helper says what a node constructs" has to list kind `33` (item 8 mentions the
     reader and link checks only).
- **Recommendation:** add these to the list. Decide whether tasks 2.7 and 2.8 are worth doing on a
  tree #92 deletes, or whether the tree gets the least support that keeps its tests passing.
- **Fix:** Added items 6-13 to "Changes #92 needs": the retired tree (rehome the tree requirements,
  owner and fragment comparison in the session), type checks do not force (now the same rule here),
  forcing handler results (this change settles the same values, Decision 4), `$content` in host
  descriptors and #92's normalization (item 3), identity paths, kept top-level results, node 33 in
  the construction helper, reader marking and cost. Tree work (task 2.10) is limited to what keeps
  its tests and specs passing until #92 retires it.
- **Verification (2026-12-04 06:05):** Items 3 and 6 to 11 cover the seven points, and task 2.10 limits the tree work. Three smaller gaps in the list are in RF20.

### ✅ Verified - RF4 "Element-typed prop" is not defined precisely, and the type checker's test it points at accepts record types
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decision 1, item 2; specs/environment-values "Content a component use
  carries…" ("a type the type checker accepts where `Element` is expected") and its scenario "A data
  prop is computed where it is written"; task 1.2 ("the type checker's element-like test");
  `crates/nx-types/src/infer.rs:9129` `named_type_is_element_like`;
  `crates/nx-hir/src/prepared.rs:60`
- **Evidence:** the checker accepts a named type where `Element` is expected when the name is
  `Element`, or resolves in the element namespace, or does not resolve at all. Records are in the
  element namespace (`PreparedItemKind::Record => [Type, Element]`), and so are functions. By that
  test `tabs: Tab+` with `type Tab = { … }` is element-typed, and the attribute
  `tabs={<Tab … body=<b>{env.mode}</b> />}` is placed content. The scenario says the `b` holds
  `"page"`. The text also contradicts itself for lists: a prop `actions: Element[]` is element-typed
  once its occurrence is removed, yet "records and lists passed as props even when they hold
  elements SHALL NOT be placed content". `title: string | Element`, a common design-system prop, is
  not accepted where `Element` is expected, so its markup reads where written.
- **Recommendation:** define the test in the requirement without reference to the checker: the
  prop's item type is `Element`, or a component (authored, external or abstract), or a union all of
  whose members are such. Say what a record type, `object`, a union with a non-element member and a
  list literal bound to an `Element[]` prop are. Add a scenario for each side.
- **Fix:** Moot: the general rule defers markup by node kind (element or component), not by prop
  type, so no element-typed test is needed. Records and union cases are data even in markup syntax;
  markup in their fields is deferred as markup anywhere is (scenario "Markup in a record field reads
  where it is placed").
- **Verification (2026-12-04 06:05):** The element-typed test is gone. Deferral is by node kind (`element` or `component`), and the reader checks only that (nx-ir-format, scenario "A body that is not markup is refused").

### ✅ Verified - RF5 Capturing the state a handler reads contradicts "a handler reads state live" and makes every tap render the builder
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/nx-ir-format "A content formula is captured, stamped and placed" ("the values
  of the locals the node and the nodes beneath it read"); specs/component-action-handlers ("The
  handler's captured slots SHALL be taken from the content formula's captured locals");
  specs/reactivity ("Building a content formula SHALL count … as reading each state field and prop
  it captures"); main `reactivity` spec line 185; main `component-action-handlers` ("A state field
  read in a handler body SHALL evaluate to the field's value at the moment the handler" runs)
- **Evidence:** take `<Box><div class={env.mode}><Button onTapped=<State.Update taps={taps + 1} /> /></div></Box>`.
  The item is a content formula and `taps` is read only in the handler body beneath it. By the text
  the formula captures `taps` by value and the handler takes its slot from that capture, so two taps
  without a render in between both write `1`. The main spec says state is live. If the capture
  counts as a read of the builder instead, each tap renders `Page`, makes a formula with another
  capture, and renders `Box`, with new tokens. The main spec says "A handler's state slots SHALL NOT
  count as reads". The bare lifecycle has the same gap: a handler made in `Box`'s render needs
  `Page`'s current state, and the host form describes only token resolution for handlers in
  `locals`.
- **Recommendation:** state that slots read only inside handler bodies beneath the node are captured
  as a handler captures them: the owner's state is read at dispatch from the instance that built the
  content, is not part of the formula's captured locals for comparison, and is not a read of the
  builder. Say where the bare lifecycle gets that state. Add a scenario with two taps.
- **Fix:** A state field a formula captures only because a handler body beneath it reads it is not a
  read of the builder and takes no part in comparing formulas (reactivity delta, scenario "A state
  field only a handler in the markup reads does not render the builder"); the handler reads its
  owner's state live (environment-values and component-action-handlers deltas, scenario "Two taps …
  compound"). The bare lifecycle behaves as for any content child today: the effect is computed from
  the state captured at build, as stated in design Decision 7.
- **Verification (2026-12-04 06:05):** The reactivity delta leaves handler-only state out of the builder's reads and out of the comparison, the handler reads state live against its owner, and Decision 7 says what the bare lifecycle computes from. Scenarios for two taps and for the builder keeping its render are present.

### ✅ Verified - RF6 `around` is captured only when the node holds a flagged handler, which misses handlers made by functions the content calls and nested content
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md Decision 3 and Decision 7; specs/nx-ir-format "A content formula is
  captured…" ("when a node beneath it is an `actionHandler` with the environment flag");
  `crates/nx-ir-runtime/src/environment.rs:1557` `captured_overrides`
- **Evidence:** a handler captures the provides being evaluated around it at run time, across calls.
  Content such as `<Box><div class={env.mode}>{pinger("a")}</div></Box>`, where the function
  `pinger` makes a flagged handler, has no `actionHandler` node beneath the `envContent` node, so
  `around` is not captured. The handler made when the content runs then sees none of the provides
  the builder wrote around the content, which today it does. The text also does not say what a
  nested `envContent` node captures as `around` when it is evaluated during a run at the place: by
  the wording it would be the provides being evaluated there, which include the placing side.
- **Recommendation:** capture `around` always (the cost table already makes it free), or whenever
  the node's read set holds a call. Define `around` of a nested content formula as the outer
  formula's `around` followed by the provides inside the outer content, as the handler rule does.
- **Fix:** `around` is captured always (free). While a formula runs, the capture list starts from
  its `around`, so a handler made by a helper function the markup calls, and a nested `envContent`
  built during the run, see the builder's overrides and not the place's (nx-ir-format "A markup
  formula is captured…", scenarios for a helper function and a nested formula).
- **Verification (2026-12-04 06:05):** `around` is always captured, and a run's capture list starts from it for handlers and for nested `envContent` nodes (nx-ir-format, scenario "A nested formula built during a run keeps the builder's overrides"). The helper-function scenario itself is not valid NX; see RF23.

### ✅ Verified - RF7 Type checks of content formulas are contradictory and leave occurrence, absence and defaults undefined
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decisions 3 and 4; specs/environment-values "An operation that needs
  placed content…" ("a check against a type" runs it; "passing it as an argument or prop" does not);
  `eval.rs:1559` (`bind_parameter` normalizes every argument), `normalize.rs:159`, `:510`, `:525`
- **Evidence:** the runtime checks a value against the declared type when it binds a function
  parameter and when it normalizes a component's props. So passing a content formula as an argument
  or prop is a check against a type, and the requirement says both that it runs the formula and that
  it does not. Further:
  - `body: Element+` requires at least one item, and a single-valued prop requires exactly one. A
    formula such as `{if env.show { <b /> }}` yields a number of items known only by running it.
    The text says the result is "checked against the declared type of the position it was bound
    to", which does not say who checks the count for a list that mixes eager items and formulas, or
    when.
  - Normalization drops a prop whose value is empty and then applies the default. A content formula
    is never empty before it runs, so `content body: Element* = <Placeholder />` stops getting its
    default when the content turns out empty.
  - It is not said whether a check that runs a formula replaces the value with the result (a
    snapshot) or leaves the formula in place and discards the run.
- **Recommendation:** list the boundaries one by one: function parameter, component prop, `let`
  with a type, state patch, emitted action, host effect, external function argument. For each say
  whether the formula passes unrun (checked by the type its node constructs), or is run and
  replaced. State when the count of a `+` or single-valued content prop is checked and what a
  default does. Align with #92, which does not force on a type check.
- **Fix:** Type checks never run a formula: it is one element of the type its node names, counts as
  one item, is never empty and never takes a default (environment-values; design Decision 2). Design
  Decision 4 lists each boundary: locals, arguments, props, typed lets, lists and fields pass unrun;
  placement replaces; state, actions, effects and external function arguments are settled at every
  depth. This matches #92's "a check of a fragment … SHALL NOT force it".
- **Verification (2026-12-04 06:05):** Decision 4 lists each boundary, a formula is checked by the type its node names, counts as one item and never takes a default, and the result is not checked again. This matches #92's rule. A host-entered formula is then never checked at all; see RF24.

### ✅ Verified - RF8 Body content counts "whichever prop it binds to", so strings, numbers and records become lazy values
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md Decision 1, item 1, and Open Question 1; specs/environment-values "Content
  a component use carries…"
- **Evidence:** `component <Label content text: string />` used as `<Label>{env.locale}</Label>`
  binds a content formula to a `string` prop. That value can then be a key, a field of a state
  patch, an emitted action's payload, an argument of an external function, or a host effect. The
  non-goal says "Records, lists, function arguments, `let` values and props of other types are
  evaluated where they are written", and Open Question 1 refuses `object` attributes because "data
  stays data". Decision 8 already allows for formulas in state and stored instances, which shows how
  far this reaches.
- **Recommendation:** either make body content a content formula only when the content prop is
  element-typed by the RF4 test (plus `object`, which #92's test uses), or keep the wider rule and
  state where a non-element formula is run and replaced. The first is simpler and still gives the
  theming case.
- **Fix:** Moot: only markup is deferred; data is never a formula. `<Label>{env.locale}</Label>`
  binds a string computed with the `Label` markup at its place (scenario "Data in content is
  computed with the markup that holds it"); text in content is Open Question 1 with a
  recommendation.
- **Verification (2026-12-04 06:05):** Only markup is deferred. A `string` content prop gets a string, pinned by the scenario "Data in content is computed with the markup that holds it".

### ✅ Verified - RF9 The rule themes only markup written directly in the use, and three look-alike forms silently read where written
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md Decision 1 ("Not placed content", alternatives) and Open Questions 3 and 4
- **Evidence:** the rule delivers the `Card` example. It does not deliver these, with no diagnostic:
  - a piece computed first: `let header = <h1 class={env.tone}>…</h1>` then `<Card>{header}</Card>`.
    Naming a piece before the return markup is ordinary style, so extracting a local changes what
    the content reads;
  - an element-style function call: `<Bar>…</Bar>` reads the place when `Bar` is a component and the
    caller when `Bar` is a function, and the use site looks the same;
  - an element in a record (`Tab.body`) against the same element in an element-typed prop.
  SwiftUI and React avoid this because an element value is always a description and only component
  bodies read context. NX has inline `env.` reads, so the comparison holds only for the syntactic
  case. The explanation a user needs is "markup written inside a component's tags, including calls
  made there, reads the place; anything computed before, passed to a function or put in a record
  does not", which is teachable but has sharp edges.
- **Recommendation:** keep the narrow rule if the owner wants it, and add a compiler warning when a
  local whose initializer has a non-empty construction read set is used as placed content, and when
  an element-style function call's content reads the environment. Reconsider the rejected "every
  element expression" alternative with #92 in view: its fragments are already lazy for every
  construction, so that rule would let #92 keep one environment rule (RF2), at the cost Decision 1
  names for ordinary evaluation.
- **Fix:** Fixed by the general rule: a `let` piece, a helper function's result and an element in a
  record field read the place like content in the tags (three scenarios). Element-style function
  calls likewise: the markup they return is deferred.
- **Verification (2026-12-04 06:05):** A `let` piece, a helper function's result, a record field and an element-style function call's result all read the place, each with a scenario. One look-alike remains: an `if`, a `for` or a call written directly in a component's content; see RF19.

### ✅ Verified - RF10 The value stream and printed results do see `$content`, so Open Question 5 has to be answered in this change
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decision 8 ("`nxlang run` and the canonical output print rendered values
  as before") and Open Question 5; main `value-stream` spec lines 126–129 and 477
- **Evidence:** the reference producer "encodes authored-component descriptors as nodes of their
  component type, unrendered", so it does send such props. An authored component's content field has
  the kind and occurrence of its declared type (`Node+` is record, `+`). A `$content` open record of
  kind any does not fit a field of kind record. An entrypoint that returns an authored descriptor
  (`let root() = { <Box><b>{env.mode}</b></Box> }`) is not placed past the descriptor, so its
  canonical output holds a `$content` record with the module fingerprint, and a result golden for it
  changes with every edit of the module.
- **Recommendation:** add a `value-stream` delta now: how a content formula in a typed field is
  sent and read back. Correct the sentence about printed results, and say whether the canonical
  output writes the fingerprint.
- **Fix:** Added a `value-stream` delta: a reserved type kind `6` content, type `$content`, sent as
  a node wherever a field's kind is node or any, read back as the host form, with a producer golden.
  Design Decision 8 corrected: an entrypoint result is placed before conversion, and a `$content` in
  an authored descriptor's props keeps its fingerprint, as `$env` formula entries in goldens already
  do.
- **Verification (2026-12-04 06:05):** The `value-stream` delta defines kind `6` and the `$content` type with a producer golden, and Decision 8 states the fingerprint in results. The delta should modify the two requirements it changes; see RF22.

### ✅ Verified - RF11 No scenario exercises a handler made while a content formula runs
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/component-action-handlers scenario "A handler in content placed under another
  provide"; specs/environment-values scenario "A handler in content that reads the environment";
  specs/component-instance-tree scenario "A tap in placed content patches the builder"
- **Evidence:** items are decided one by one. In all three scenarios the `Button` with the handler
  is an item of its own, or sits in an item whose only environment reads are in the handler body and
  literal overrides. Its construction read set is empty, so it is built where it is written and its
  handler is made by the builder under today's rule. The `<b>{env.mode}</b>` beside it is a separate
  item. None of the three tests `around`, slots taken from the formula's locals, or routing to the
  builder for a handler made at the place. The corpus line "a handler in placed content" can be met
  the same way.
- **Recommendation:** put the handler inside the item that reads the environment, for example
  `<Box><div class={env.mode}><Button onTapped=<State.Update last={env.mode} /> /></div></Box>`, in
  each of the three scenarios and in the corpus program. Add the case where the content is placed
  twice.
- **Fix:** Every handler scenario now puts the handler inside the markup that reads the environment
  (`<div class={env.mode}><Button …/></div>`), in environment-values, component-action-handlers,
  component-instance-tree, reactivity and typescript-ir-runtime, with two taps and placing twice;
  the corpus list names a handler made by a run, tapped twice and placed twice.
- **Verification (2026-12-04 06:05):** The handler scenarios in all five deltas now put the handler inside markup that reads the environment, with two taps and two placements.

### ✅ Verified - RF12 Operations on a sequence or record that holds content formulas, and `==` in particular, are underspecified and inconsistent with how handlers and formulas compare
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md Decision 4; specs/value-equality; specs/environment-values "An operation
  that needs placed content…"
- **Evidence:** a content prop is usually a list that mixes values and formulas, and each formula
  can yield any number of items. Only `==` says "is, or holds". For `?`, a count, an index,
  iteration and `is` on such a list, the text speaks of "a content formula" as the operand. It is
  also not said how deep "holds" goes: `==` on two `Box` descriptors would run the content in their
  props, in the environment of the `==` and not of any place, at the cost of both subtrees, and can
  raise the content's errors there. In the same descriptor, `$env` formulas and handlers compare by
  computation. The instance tree compares by computation too, so the language and the tree can
  disagree about whether a prop changed.
- **Recommendation:** state that an operation on a sequence runs every formula item and splices it
  first. Limit `==` to formulas that are operands or items of the operands, and compare a formula
  inside an authored descriptor's props by computation, as its other captured parts compare. Add
  scenarios for a mixed list under `?` and for two descriptors.
- **Fix:** Sequence operations never run formulas (one element each). `==` runs what placing an
  operand would run, in the comparison's environment, and compares formulas inside authored
  descriptors' props by computation, like their `$env` formulas and handlers (value-equality delta,
  scenarios for markup and for two descriptors; design Decision 6). The tree uses the same
  computation rule, so the two agree on descriptors.
- **Verification (2026-12-04 06:05):** Sequence operations do not run formulas. `==` runs what the placement walk would reach and compares a formula in an authored descriptor's props by computation, with a scenario for each.

### ✅ Verified - RF13 A check in the body and the placement can run the same content in two environments and disagree
- **Severity:** Low
- **Confidence:** High
- **Location:** design.md Decision 4, Risks, Open Question 2; specs/environment-values scenario "A
  presence check computes the content"
- **Evidence:** in `if body? { <div>{provide env.show=true { body }}</div> } else { <hr /> }` the
  check runs in the body's environment and the placement under the provide. Content
  `{if env.show { <b /> }}` gives the `hr` although it would not be empty where it is placed. The
  run for the check also makes handlers that are thrown away. The risk list covers the cost and not
  the disagreement.
- **Recommendation:** document it with the provide-around-the-check fix, as for the `for`, and add
  it to the risks. Reuse (Open Question 2) does not remove it, since the environments differ.
- **Fix:** Presence checks no longer run markup, so the reported case no longer disagrees. The
  remaining case (a member read or `==` in the body and placement under another provide) is in Risks
  with the fix (put the provide around the read), and noted as not removed by reuse.
- **Verification (2026-12-04 06:05):** Presence checks no longer run markup, and the remaining member-read case is in Risks with its fix.

### ✅ Verified - RF14 The malformed-image rule needs the callee's prop types, which the design says the runtime never needs
- **Severity:** Low
- **Confidence:** High
- **Location:** specs/nx-ir-format "Placed content that is a formula…" ("an `envContent` node outside
  the content list or an element-typed property of a `component` node"); task 1.5; design.md
  Decision 1 ("the rule costs no runtime type test")
- **Evidence:** to refuse an `envContent` node on a property that is not element-typed, a reader has
  to resolve the component, which may be in another module, and test its prop's type by the RF4
  rule. That is a link-time check in three readers that must agree, for no gain in safety.
- **Recommendation:** refuse it only when it is not a direct content item or property value of a
  `component` node.
- **Fix:** The reader now refuses `envContent` only without `environment-v4` or when its body is not
  an `element` or `component` node; no prop types are needed.
- **Verification (2026-12-04 06:05):** The reader refuses `envContent` only without `environment-v4` or with a body that is not an `element` or `component` node.

### ✅ Verified - RF15 The parity and cost claims say more than the targets can do
- **Severity:** Low
- **Confidence:** High
- **Location:** proposal.md ("Both IR runtimes and generated JavaScript implement the rule alike,
  with the same results and operation counts"); design.md Goals; design.md Decision 8 against
  specs/executable-code-generation; specs/nx-ir-format cost requirement
- **Evidence:** generated JavaScript counts no operations (`crates/nx-codegen/src/runtime.rs` has no
  meter), so only the two IR runtimes can agree on counts. Decision 8 says `JSON.stringify` throws
  "naming the component prop", the spec says "the component and the prop". The cost table does not
  say what a run costs when it fails partway, or what the capture costs when `around` is taken
  (RF6). The "no golden moves" scan covers the corpus, `specs/value-stream` and DOM fixtures. It
  does not cover website examples, the fiddle catalog or `examples/`, which tasks 5.3 and 6.5 only
  partly reach.
- **Recommendation:** limit the count claim to the IR runtimes, align the two sentences, and add a
  task to scan the remaining example sources. If RF1 is fixed, repeat the scan.
- **Fix:** Count claims are limited to the two IR runtimes (proposal, goals, cost requirement;
  executable-code-generation says generated code counts no operations). The `JSON.stringify` wording
  is "the component and the prop that hold it" in both places. The cost table adds failed runs
  (charged up to the failing node), the free walk and the free `around`. Task 6.4 scans playground,
  website, fiddle and `examples/`; design Decision 11 lists the playground files found.
- **Verification (2026-12-04 06:05):** Count claims are limited to the two IR runtimes, the `JSON.stringify` sentences agree, the cost table covers a failed run, and task 6.4 scans the other example sources.

### ✅ Verified - RF16 tasks.md leaves out work the specs require
- **Severity:** Low
- **Confidence:** High
- **Location:** tasks.md
- **Evidence:** there is no Rust runtime test task (3.2 covers TypeScript only, 5.1 the corpus). No
  task covers `==` and the other operations in generated JavaScript, the element-typed test of RF4
  in the compiler, or `kept.rs` and `reuse.rs`, which the proposal lists under Impact. No task
  covers the format documentation for the node, feature and host form beyond cost (2.9). Task 7.1
  tells #92's owner and nothing in this change tracks the corrected list (RF2, RF3).
- **Recommendation:** add those tasks, and a task for each scenario group so the handler, error
  timing and never-placed cases have a named test in both runtimes.
- **Fix:** tasks.md rewritten: Rust tests per scenario group (2.14), `normalize.rs`, `kept.rs`,
  `reuse.rs` (2.4, 2.11), generated equality and operations (4.3), value stream (5.x), format
  documentation (7.1), image check against the moved list (1.7), and 8.1 tracks the 13 #92 items.
- **Verification (2026-12-04 06:05):** tasks.md has Rust tests per scenario group (2.14), TypeScript tests (3.2), generated operations (4.3), `kept.rs` and `reuse.rs` (2.11), the value stream (5.x), format documentation (7.1) and tracking of the #92 list (8.1).

## Open questions in design.md: my view
1. **Element-typed attribute on an `object` prop.** Agree with "no", once RF4 defines the test. Note
   that #92's test binds body content to `object+`, so body content has to keep counting for
   `object` if RF8 narrows it.
2. **Reusing a run.** Agree with "not in this change". Record RF13 with it, since reuse does not fix
   it.
3. **Each item of a `for` or `if` as its own formula.** Agree with "no".
4. **Elements in records and lists.** Agree with "no" for this change. It is the weakest point of
   the rule for users (RF9), and it is free in #92's engine, so record it in `specs/future.md`.
5. **Value stream.** Disagree with deciding it while implementing. The producer does send
   unrendered descriptors, so it needs a delta here (RF10).
6. **External components opting in.** Agree with "no".

## Questions
- Is the owner's decision "content written in the tags" (this change), or "markup reads where it
  ends up" in general? RF9 and RF2 turn on it, and #92 implements the second more cheaply than the
  first.
- Should a wrapper that iterates its children before handing them to another component theme them
  (RF1)? If the answer is no, the documentation has to say that only forwarding keeps content
  themable.
- Should state ever hold a content formula (RF3 item 3, RF7, RF8)?

## Summary
- The direction is sound and the spec is valid, with free numbers for the node and the feature. The
  basic `Box` and `Card` cases, element-typed props, plain forwarding through layers, and content
  written as a `for`, an `if` or a function call inside the tags all come out as intended.
- Two High findings. The static "delay only what reads the environment" test is unsound for an item
  that operates on forwarded content (RF1), which is the layered design-system case. Item 1 of the
  #92 list would break three of this change's own scenarios (RF2).
- Ten Medium findings: the #92 list is incomplete (RF3); "element-typed" is undefined and the
  checker's test accepts records (RF4); handler state (RF5) and `around` (RF6) lose today's handler
  rule in some cases; type checks, occurrence and defaults are contradictory (RF7); non-element
  content becomes lazy data (RF8); the rule has silent look-alikes (RF9); the value stream needs a
  delta (RF10); no scenario tests a handler made by a content run (RF11); operations on lists
  holding formulas and `==` are underspecified (RF12).
- Four Low findings: RF13 to RF16.
- 16 findings opened (2 High, 10 Medium, 4 Low). I recommend settling RF1, RF2, RF4, RF5 and RF7
  before implementation starts.

## Fix round (2026-12-04)
- The owner's rule was confirmed as general: markup reads the environment where it ends up placed,
  wherever written; data stays eager; handlers keep where-written. The change was rewritten to it.
- All 16 findings are marked Fixed; RF1, RF4, RF8 and RF9 are fixed by the general rule itself and
  carry a note saying so.

## New Findings Discovered During 2026-12-04 06:05 Verification

Verified against `ce3048e4`. `OPENSPEC_TELEMETRY=0 openspec validate place-scoped-environment
--strict` reports the change valid, and every requirement has `SHALL` on its first line. Value-stream
type kind `6` is free (kinds end at `5`). #92 was read at `014425fa`, read-only.

### ✅ Verified - RF17 A run's result is not stamped, so a component inside deferred markup loses the provide the markup was placed under
- **Severity:** High
- **Confidence:** High
- **Location:** design.md Decision 3 ("run in the environment of the output's place … with its
  stamps inside it … its result replaces it, and is placed in turn"); specs/nx-ir-format "A markup
  formula is captured, stamped and placed"; specs/environment-values "Values written to state…";
  design.md Decision 11 ("results unchanged")
- **Evidence:** today a `provide` stamps its overrides on every authored descriptor its result
  reaches, through plain elements. Under this change the walk stops at a markup formula and stamps
  the formula. When the formula runs, the stamps are layers of the run's environment. Nothing says
  they are then put on the authored descriptors, or on the nested formulas in authored descriptors'
  props, that the run's result holds. Those are rendered or run later, by the child, outside the
  run. Take `<Card><p class={env.surface}><Icon /></p></Card>`, where `Card` places its content
  under `provide env.surface=dark`. Today the `Icon` descriptor inside the `p` is stamped and reads
  `dark`. After this change the `p` is a formula, the run builds a fresh `Icon` descriptor with no
  `$env`, and `Icon` renders at `Card`'s place, which does not include a provide written inside
  `Card`'s body. `Icon` reads `light`. That contradicts the main-spec scenario "Content a caller
  builds sees the override where it is placed" one element deeper. The corpus shows the same: in
  `design-tokens-theme` `root()`, the inner `Box` is deferred under `env.colorMode=dark`, and the
  `Button` descriptor in its content carries `$env` today; in `environment-values-at-read`,
  `element()` returns a `Box` descriptor stamped with `space`. Both results change unless the run
  stamps its result, so "results unchanged" depends on it. Settling has the same gap and does not
  mention stamps at all.
- **Recommendation:** state in `nx-ir-format` that every run (placing, an operation, settling)
  evaluates the body as an `envProvide` of the formula's stamps would: the stamps are layers for
  reads, and are then added, in front, to every authored descriptor and markup formula the result
  reaches. Say that a handler or nested formula still does not capture them. Add the `Card`, `p`,
  `Icon` scenario and a corpus case.
- **Fix:** Every run (placing, an operation, settling) now evaluates the body as an `envProvide` of
  the formula's stamps: layers for its reads, then added in front to every authored descriptor and
  formula the result reaches; handlers and nested formulas still do not capture them (nx-ir-format
  "A markup formula is captured, stamped and placed", environment-values "Markup is computed…" and
  settling; design Decision 3 and 4). Scenarios: environment-values "A component inside themed
  markup sees the theme" (`Card`/`p`/`Icon`) and nx-ir-format "A run stamps the components it
  builds" (placing and settling); the corpus list names the case. Decision 11 now says results stay
  unchanged because of this, naming `design-tokens-theme` `root()` and `environment-values-at-read`
  `element()`.
- **Verification (2026-12-04 06:40):** Every run now evaluates its body as an `envProvide` of its stamps and stamps what the result reaches, for placing, operations and settling (nx-ir-format, scenario "A run stamps the components it builds"; environment-values, scenario "A component inside themed markup sees the theme"). The cost table charges it.

### ✅ Verified - RF18 The own read set leaves out the operations that run a formula, so markup that reads another piece of markup is computed where written
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decisions 1 and 2; specs/environment-values "Markup is computed where it
  is placed" (own read set) and "An operation that reads deferred markup…"
- **Evidence:** a member read, a field pattern, `==`, text, and an external function call that
  settles its argument each run a formula in the environment where they are evaluated. None of them
  is in the own read set, which follows `env.` reads, named functions and values, run-time callees
  and prop defaults. In

  ```nx
  component <Titled content body: Element /> = { <Frame><h2>{body.title}</h2>{body}</Frame> }
  ```

  the `h2` is not in output position (it is content of the authored `Frame`) and its own read set is
  empty, so it is built in `Titled`'s body. The member read runs the caller's markup there, and the
  `h2` shows the title as read outside `Frame`'s provide while the body below it is themed by
  `Frame`. `<div title={badge().title}>` in a helper function behaves the same way. This is what is
  left of RF1.
- **Recommendation:** add to the own read set a member read, a field pattern, `==` or `!=`, text
  conversion and an external call's argument whose operand's static type can hold markup (an element
  or component type, `Element`, `object`, or a sequence of those). Add the `Titled` scenario.
- **Fix:** Decision 1b (with the rejected alternative, for the owner): the own read set counts a
  member read, a field pattern, `==`/`!=`, text conversion and an external argument whose operand's
  static type can be or hold markup. Spec text in environment-values "Markup is computed where it is
  placed"; scenario "Markup that reads forwarded markup is deferred" (`Titled`/`Frame`); task 1.2.
- **Verification (2026-12-04 06:40):** Decision 1b adds the five operations to the own read set, with the `Titled` scenario. It is sound for markup formulas. It does not cover the operations that run an item formula; see RF25. It also defers more than it needs to; see RF28.

### ✅ Verified - RF19 An `if`, a `for` or a call written directly in a component's content still reads where it is written
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decision 1 ("Markup, not data"), Risks (text in content), Open Question 1;
  specs/environment-values scenario "Data in content is computed with the markup that holds it"
- **Evidence:** only `element` and `component` nodes are deferred. A content item that is an
  expression belongs to the read set of the component use that holds it, and that use is computed
  where it is written whenever it is in output position. So
  `<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>` picks the logo
  by the caller's surface, although `Card` places it under `dark`. The same holds for
  `<Card>{for x in env.items { <li>{x}</li> }}</Card>` and `<Card>{label(env.locale)}</Card>`. The
  first draft deferred these items (its `Maybe` scenario), and the proposal now says markup reads
  the place "wherever it was written". The risk list and Open Question 1 mention text only. React
  behaves the same way, so the rule is defensible, but it is the one remaining look-alike of RF9 and
  nothing documents it.
- **Recommendation:** extend Open Question 1 and the Risks entry to conditions, loops and calls in
  content, add a scenario that pins the `if` case, and have task 7.3 document the fix (move the
  choice into a component or an element). If the owner wants these to follow the place, defer a
  braced content item of an authored component use whose own reads are not empty.
- **Fix:** Decision 1c (with rejected alternatives, for the owner): a content item or property value
  of an authored component use that is not markup, whose static type can hold markup and whose own
  read set is not empty, is deferred as a unit (an item formula, `envContent` with a
  non-construction body). Item formulas yield zero or more values; sequence operations that count
  past them run them; a prop given one takes no default; occurrence is checked at the run. Text and
  data items stay with the use, with the reason in Decision 1c and Open Question 1 (widened).
  Scenarios "A choice written in content follows the place" and "A choice computed before is data";
  nx-ir-format "A deferred item is wrapped"; risks and task 7.3 cover the `let` case.
- **Verification (2026-12-04 06:40):** Decision 1c defers a choice written in an authored component's content, with scenarios for the choice in content and for one computed before. The reported case is fixed. Item formulas bring back three problems the single-element rule had removed; see RF25, RF26 and RF27.
- **Resolution update (2026-12-04, round 3):** Decision 1c (item formulas) was dropped on the coordinator's direction after RF25-RF27. RF19 is now resolved by the alternative it recommended: expressions in content stay with the component use and read where it is computed, as in React and SwiftUI view builders; design Decision 1c, Risks and Open Question 1 document it with the `<Card><Logo /></Card>` and `<span>` examples, the scenarios pin both sides, and task 7.3 documents the fix.

### ✅ Verified - RF20 "Changes #92 needs" misses record-rooted fragments, the force list, and goldens that move in #92
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md "Changes #92 needs", items 1, 7, 11 and 13; #92 `reactive-runtime` delta
  "A construction that yields a node is a fragment until it is placed" and its scenario "A record
  written with its element inline is a template node, not data"
- **Evidence:**
  1. In #92 a record that holds an element is a stream-template node, and one that roots a template
     is a fragment. Item 1 makes every fragment instance use the environment of its position. Here a
     record is data computed where it is written. For `let t = <Tab title={env.mode} body=<b /> />`
     placed under another component's provide, #92 would read `title` at the place and ordinary
     evaluation where written. Item 1's claim that the two agree covers markup only.
  2. #92 forces a fragment for "a member read, a comparison by `==` or a pattern, iteration, text
     conversion and passing it to an external function". This change does not run a formula for
     iteration or for a pattern that tests only the type. Item 7 aligns type checks only.
  3. An `envContent` node splits a template, so #92's session goldens (templates, `INSTANCE` ops,
     fuel) change for every program with deferred markup. No item says so.
  4. #92's mirrors and its `value-stream` and `sdk-wasm` deltas have to accept type kind `6`.
- **Recommendation:** add these four items. For the first, say that a fragment whose root is a
  record or union case keeps the environment it was made in for its own data holes, or is evaluated
  where written.
- **Fix:** Added #92 items 14-18: record-rooted fragments keep the environment they were made in for
  their own data holes; the force list (drop iteration and type-only patterns, run item formulas);
  item formulas as hole computations at the place; #92's session goldens that move (templates,
  INSTANCE ops, fuel for at least the three programs); mirrors and `value-stream`/`sdk-wasm` deltas
  accept kind 6, including in `$env` open records. Task 8.1 tracks 18 items.
- **Verification (2026-12-04 06:40):** Items 14 to 18 cover record-rooted fragments, the force list, item formulas, #92's goldens and kind `6`.

### ✅ Verified - RF21 A markup formula can reach a host in places the host form does not cover
- **Severity:** Low
- **Confidence:** High
- **Location:** specs/nx-ir-format "A markup formula in a descriptor has a host form" ("A host value
  SHALL hold a markup formula nowhere else"); design.md Decisions 5 and 8
- **Evidence:** `let g = <Glyph>{env.size}</Glyph>` followed by `provide env.icon={g} { <Box /> }`
  is a value override (the read set of `{g}` is empty), so the `Box` descriptor's `$env` entry holds
  a markup formula. A handler whose body reads `g` holds it in a captured slot, and a stored
  instance writes handler captures and captured overrides. None of these is an authored
  descriptor's prop. The value stream's `$env` field is of kind record, where a `$content` node is
  not accepted.
- **Recommendation:** allow the host form in `$env` entry values and in stored captures, and say so
  in `nx-ir-format`, `value-stream` and `rust-ir-runtime`; or settle an override's value when the
  override is evaluated, and say that.
- **Fix:** The host form now covers a formula in an `$env` entry's value and in a handler's captured
  slots and overrides, in outputs, results and stored instances (nx-ir-format host-form requirement,
  rust-ir-runtime stored instances, design Decision 8). The value stream allows `$content` nodes
  inside `$env` entry and `locals` open records, owned by the holding node (value-stream MODIFIED
  "Values are tagged cells…"). Scenarios for an override value in host form and in the stream.
- **Verification (2026-12-04 06:40):** The host form covers `$env` entry values and handler captures, in outputs, results and stored instances, and the value stream accepts a `$content` node there.

### ✅ Verified - RF22 The value-stream delta adds a kind that two existing requirements exclude
- **Severity:** Low
- **Confidence:** High
- **Location:** specs/value-stream; main `value-stream` spec, "The schema is sent before use and may
  be extended" ("Its kind SHALL be one of" `0` to `5`) and "Values are tagged cells…" (which values
  are nodes)
- **Evidence:** the delta is one ADDED requirement. After archiving, the main spec would say a type
  kind is one of six and also that there is a seventh, and the node rule would not name a markup
  formula.
- **Recommendation:** make these MODIFIED requirements with the full text, and keep the ADDED one
  for the `$content` type and its golden.
- **Fix:** The value-stream delta now MODIFIES "The schema is sent before use and may be extended"
  (kind `6` content added to the list) and "Values are tagged cells, and nodes and inline records
  follow a fixed rule" (formulas are nodes; the open-record exception), with full text and a
  scenario each; the ADDED requirement keeps only the `$content` type and its golden.
- **Verification (2026-12-04 06:40):** Both requirements are MODIFIED with their full text. I compared them with the main spec: only the kind `6` line, the node rule and one scenario each differ.

### ✅ Verified - RF23 The helper-function handler scenario is not valid NX, and the owner of a handler made by a top-level formula is undefined
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/component-action-handlers scenario "A handler made by a helper function the
  markup calls"; specs/component-instance-tree "A handler made by deferred markup runs against the
  instance that built it"
- **Evidence:** `let pinger() = <Button onTapped=<State.Update last={env.mode} /> />` is a
  module-level function. A handler body is checked with the enclosing component's state in scope,
  and a module-level function has none, so `State.Update` does not resolve there. Separately, the
  tree rule finds the owner as the farthest ancestor whose output holds the formula. A formula built
  by a top-level value or function and placed directly in a node's output is held by no output, and
  the main spec calls a handler bound outside any component inert. The text does not say which
  applies.
- **Recommendation:** use an emitted action in the scenario, as the corpus `pinger` does. State the
  owner of a handler made by a run whose formula no component body built.
- **Fix:** The helper-function scenario now uses an emitted action (`action Ping`, `<Ping
  mode={env.mode} />`), as the corpus `pinger` does, and expects the host effect `<Ping mode="page"
  />`. The owner rule is stated: a formula records the node whose render built it, and a run's
  handler runs against that node; a host-supplied formula falls back to the farthest holder; a
  handler whose node is in a module-level function or value has no owner and is inert in the tree,
  its results host effects (environment-values handler requirement, component-instance-tree, design
  Decision 7).
- **Verification (2026-12-04 06:40):** The scenario is now valid NX, and a formula records the node that built it, which settles the owner for handlers written in a component's body. The rule for a handler whose node is in a module-level function is still wrong in two ways. First, the `component-instance-tree` delta says it SHALL be inert, and the main spec's inert handler is stripped and has no token, while `environment-values` and the `component-action-handlers` scenario say dispatching it gives the host effect `<Ping mode="page" />`. Both cannot hold. Second, "as such a handler has today" is not today's rule: the main spec's inert rule is about a descriptor visited under no node, and a handler a helper function makes during a component's render is dispatched through that node today. A handler also needs a node for the environment it runs in ("its creator's current environment"). Say that such a handler runs against the node the formula records, for its environment, and that its results are routed by type, which gives host effects; drop "inert".
- **Fix (round 3):** One rule, stated as today's behaviour: a handler made by a run runs against the node the formula records, in that node's current environment with its captured overrides inside. A handler written in a component's body reads that node's state live; one written in a module-level function or value reads no state and its results are routed by type as for a handler bound outside any component body, so they are host effects, as for such a handler made directly during that node's render today. "Inert" is dropped (component-instance-tree, environment-values handler requirement, design Decision 7, task 2.11); the `Ping` scenario is consistent with it.
- **Verification (2026-12-04 07:05):** The rule is now one rule. A handler made by a run is dispatched against the node the formula records, in that node's environment, wherever the handler's node is declared. One whose node is in a module-level function reads no state and its results are host effects. "Inert" is gone from the tree delta, the design, the scenario and task 2.10, so the three texts agree.

### ✅ Verified - RF24 A `$content` record a host enters is never checked against the prop's type
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/nx-ir-format "A markup formula in a descriptor has a host form" ("Entering such
  a value SHALL check only its shape") and "A markup formula is captured…" ("The result SHALL NOT be
  checked against a type again")
- **Evidence:** a formula built by evaluation was checked by the type its node names when it was
  bound. One that a host supplies in a descriptor was not, and its run's result is not checked
  either. A host can put any element in a prop typed as one component. #92's RF34 was the same gap
  for plain values.
- **Recommendation:** when a formula entered from a host first runs, check the type its node names
  against the prop it was entered in, with the stale checks.
- **Fix:** When a formula a host supplied first runs, the type its node names (or its node's static
  type, for an item formula) is checked against the declared type of the prop or position it was
  entered in, refused with `nx-ir-boundary-type`, beside the stale checks (nx-ir-format host-form
  requirement, scenario "A host-supplied formula of the wrong type is refused"; design Decision 8;
  task 2.9).
- **Verification (2026-12-04 06:40):** A host-supplied formula is checked against the prop it was entered in when it first runs, with a scenario.

## Open questions in the revised design.md: my view
1. **Text and data in content.** Agree with "no", with RF19: the question has to cover `if`, `for`
   and calls in content, and the docs have to show the fix.
2. **Reusing a run.** Agree with "not in this change".
3. **Formulas in state.** Agree with "no". Settling matches what #92 forces. RF17 applies to
   settling too.
4. **External components opting in.** Agree with "no".

## Notes on the points the coordinator named
- **"Place is known" for a component body's output:** sound. The body runs in the instance's
  environment with its provides around the markup, which is what placing would give, and handlers
  there keep today's rule. It reaches output through `provide`, `if`, `for`, sequences, plain
  elements and external components, and correctly stops at an authored component's content.
- **Settling:** consistent with #92. Its stamps are unstated (RF17), and an external call's settle
  is a read the own read set misses (RF18).
- **`==`:** the split between running and comparing by computation is well defined and has a
  scenario for each side.
- **Golden-move list:** the three programs named do move, for the reasons given, and I found no
  other in the corpus by hand. I could not confirm the list is complete without the compiler: the
  own read set also defers markup for run-time callees and for prop defaults that read, and task 1.7
  re-checks. "Results unchanged" holds only with RF17 fixed. `specs/value-stream` has no program
  that reads the environment, so its goldens do not move.
- **Value-stream kind `6`:** the number is free and the type is well formed; RF21 and RF22 are the
  gaps.
- **The 13 items for #92:** items 2 to 13 are correct against #92 at `014425fa`. Item 1 is correct
  for markup and wrong for record-rooted fragments, and four items are missing (RF20).

## Summary (2026-12-04 06:05 verification)
- RF1 to RF16: all 16 verified. None reopened. What is left of RF1, RF3 and RF9 under the general
  rule is opened as RF18, RF20 and RF19.
- New: RF17 to RF24 (1 High, 3 Medium, 4 Low).
- The general rule is simpler than the first draft and fits #92's lazy fragments. RF17 has to be
  fixed before implementation: without it a component inside themed markup stops seeing the theme,
  which is a regression from today. RF18 and RF19 decide how far "wherever it was written" really
  goes.

## Fix round 2 (2026-12-04)
- RF17 to RF24 fixed. RF18 and RF19 are owner-level: each is recorded as a design decision (1b, 1c)
  with the rejected alternative, so the owner can overrule it.
- Golden-move list re-checked under the widened rule: unchanged (`environment`, `design-tokens-theme`,
  `environment-values-at-read`; images and counts only), with results unchanged because runs stamp
  their results.

## New Findings Discovered During 2026-12-04 06:40 Verification

Verified against `b25c0df9`. `OPENSPEC_TELEMETRY=0 openspec validate place-scoped-environment
--strict` reports the change valid, and every requirement has `SHALL` on its first line.

### ✅ Verified - RF25 A sequence operation runs an item formula, and Decision 1b does not count it, so a wrapper that maps its children runs the caller's choice in its own body
- **Severity:** High
- **Confidence:** High
- **Location:** design.md Decisions 1b, 1c and 2 ("Item formulas … a sequence operation that needs
  to count or index past one runs it"); specs/environment-values "Markup is computed where it is
  placed" (own read set) and "An operation that reads deferred markup…"
- **Evidence:** Decision 2 was sound because a markup formula is one element, so iteration, counting
  and presence never run it. An item formula yields zero or more values, so those operations do run
  it, in the environment of the operation. Decision 1b lists a member read, a field pattern, `==`,
  text and an external argument, and no sequence operation. Take

  ```nx
  component <List content items: Element+ /> = { <Frame>{for item in items { <li>{item}</li> }}</Frame> }
  ```

  used as `<List>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</List>`, where
  `Frame` places its content under `dark`. The `for` in `List` is a content item of `Frame` whose own
  read set is empty, so it is computed in `List`'s body. Its iteration runs the caller's item
  formula there and gives `LogoLight`. This is RF1 again, for item formulas, and it contradicts the
  scenario "A wrapper that maps its children keeps them themable" one step away. `body?` has the
  same problem and also a contradiction: a prop given an item formula "SHALL be present", yet the
  presence operator has to run it to count. A pattern that tests only the type is not specified for
  an item formula, whose type no node names.
- **Recommendation:** if item formulas stay, count iteration, counting, indexing, the presence
  operators and type patterns on an operand whose static type can hold markup in the own read set,
  and say what `?` gives for an item formula. Recount what is deferred afterwards: nearly every
  wrapper's `for item in items` in an authored component's content becomes an item formula. Update
  item 15 of the #92 list to match. See RF27 for the simpler option.
- **Fix (round 3):** Moot: Decision 1c (item formulas) is dropped and its rejected alternative adopted. Expressions in content stay with the component use; only `element` and `component` nodes are deferred, so every formula is exactly one element again: sequence operations, presence, occurrence and defaults follow Decision 2 with no exception, and the rule has no syntactic position. The inline-`if`, `let` and function-call forms all read where they are evaluated, documented with the `<Logo />` and `<span>` fix (design Decision 1c, environment-values scenarios "A choice written in content reads where it is written" and "A choice inside markup follows the place"). The nx-ir-format reader rule, ir-templates, value-stream and the #92 list (items 15, 16) no longer mention item formulas.
- **Verification (2026-12-04 07:05):** Item formulas are removed (Decision 1c now keeps expressions in content with the use). Every formula is one element again, so no sequence operation, presence operator or type-only pattern runs one; the operations requirement says so, and the reader refuses an `envContent` body that is not an `element` or `component` node. I found no item-formula text left outside the rejected alternative.

### ✅ Verified - RF26 Item formulas bring back undefined occurrence checks and defaults
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md Decision 1c; specs/environment-values "An operation that reads deferred
  markup…"; specs/nx-ir-format "A markup formula is captured, stamped and placed" ("the values an
  item formula's run gives SHALL be checked against the occurrence and item type of the position it
  was bound to")
- **Evidence:**
  - A `+` content prop bound to `{if env.a { <A /> }}<B />` holds one item formula and one element.
    The occurrence belongs to the whole list. Checking the formula's own run against `+` fails when
    it gives nothing, although the prop holds an item.
  - A formula that is forwarded (`<Frame>{body}</Frame>`) runs at another component's place. The
    text does not say whether it carries the occurrence of the position it was first bound to, or
    is checked against the position it is in when it runs.
  - `content body: Element* = <Placeholder />` with `<Card>{if show { <b /> }}</Card>` takes the
    default when `show` is a local and false. With `env.show` the item is a formula, the prop is
    present, and the default never applies. The result depends on whether the condition reads the
    environment.
  - A check in the body and the placement can disagree again (RF13), since `body?` or a count runs
    the formula in the body's environment.
- **Recommendation:** check occurrence on the list after splicing, at the placement or operation
  that splices it, against the position the list is in there. State the default rule and add a
  scenario for it. Add the disagreement to Risks.
- **Fix (round 3):** Moot: Decision 1c (item formulas) is dropped and its rejected alternative adopted. Expressions in content stay with the component use; only `element` and `component` nodes are deferred, so every formula is exactly one element again: sequence operations, presence, occurrence and defaults follow Decision 2 with no exception, and the rule has no syntactic position. The inline-`if`, `let` and function-call forms all read where they are evaluated, documented with the `<Logo />` and `<span>` fix (design Decision 1c, environment-values scenarios "A choice written in content reads where it is written" and "A choice inside markup follows the place"). The nx-ir-format reader rule, ir-templates, value-stream and the #92 list (items 15, 16) no longer mention item formulas.
- **Verification (2026-12-04 07:05):** Closed with item formulas. A markup formula counts as one item, is never empty and takes no default, and its result is not checked again; the occurrence and splice text for item formulas is gone from `environment-values` and `nx-ir-format`.

### ✅ Verified - RF27 Decision 1c brings back the look-alike forms of RF9 and makes the rule three-tiered
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** design.md Decision 1c and its rejected alternatives; specs/environment-values
  scenarios "A choice written in content follows the place" and "A choice computed before is data"
- **Evidence:** an item formula exists only for a content item or property value of an authored
  component use. The same choice reads where it is written when it is:
  - named first: `let logo = if env.surface is { … }` then `<Card>{logo}</Card>`, which the second
    scenario pins as `LogoLight` while the inline form gives `LogoDark`, so extracting a local
    changes the output again;
  - the content of an element-style function call, `<Bar>{if env.surface is { … }}</Bar>`, which
    looks the same as a component use;
  - a record field, a list item or a function argument.
  The rule a user has to learn is now: markup reads the place wherever it is written; a choice of
  markup reads the place only when written directly in a component's tags or attributes; data never
  does. The general rule of the last round had two tiers and no syntactic position in it. Item
  formulas also cost the soundness and the definitions in RF25 and RF26.
- **Recommendation:** my advice is the alternative Decision 1c rejects: leave expressions in content
  with the use, as React does, and document that a choice which must follow the place goes in a
  component or an element. Then every formula is one element again and RF25 and RF26 disappear. If
  the owner keeps 1c, document the three look-alikes with examples in task 7.3 and add a compiler
  warning for the `let` and function-call forms.
- **Fix (round 3):** Moot: Decision 1c (item formulas) is dropped and its rejected alternative adopted. Expressions in content stay with the component use; only `element` and `component` nodes are deferred, so every formula is exactly one element again: sequence operations, presence, occurrence and defaults follow Decision 2 with no exception, and the rule has no syntactic position. The inline-`if`, `let` and function-call forms all read where they are evaluated, documented with the `<Logo />` and `<span>` fix (design Decision 1c, environment-values scenarios "A choice written in content reads where it is written" and "A choice inside markup follows the place"). The nx-ir-format reader rule, ir-templates, value-stream and the #92 list (items 15, 16) no longer mention item formulas.
- **Verification (2026-12-04 07:05):** The rule has two tiers again and no syntactic position. The scenario "A choice written in content reads where it is written" pins the inline `if` and the `let` form to the same result, and "A choice inside markup follows the place" pins the `Logo` and `span` forms. Risks, Open Question 1 and task 7.3 document it, and #92 item 16 is rewritten.

### ✅ Verified - RF28 Decision 1b defers more than the operations require, and the tasks do not say where the static types come from
- **Severity:** Low
- **Confidence:** Medium
- **Location:** design.md Decision 1b ("can be or hold markup … a sequence, optional or record that
  can hold one"); tasks 1.1; `crates/nx-codegen/src/formulas.rs`
- **Evidence:** a member read runs a formula only when its operand is markup. A member read of a
  record that holds markup in a field (`tab.title`) runs nothing, yet by "or hold" it counts as a
  read, so `<li>{tab.title}</li>` outside a known place is deferred for no reason. Only `==`, text
  and settling walk into what a value holds. The result is the same but more images and counts
  move. The present analysis is syntactic and looks at no types; Decisions 1b and 1c need the static
  type of each operand and item.
- **Recommendation:** for a member read and a field pattern, count the operation only when the
  operand's type is or can be markup itself. Add to task 1.1 where the static type comes from in
  `nx-codegen`, and what an operand of unknown type counts as.
- **Fix (round 3):** Decision 1b narrowed: a member read or field pattern counts only when its operand's static type is or can be markup itself (a record holding markup, as in `tab.title`, is not counted); `==`, `!=`, text and an external argument count when the operand can be or hold markup. Static types come from the type checker's result on the codegen model (`CodegenExpression::ty`, filled from `nx-types` inference), and an operand with no type counts as one that can be markup (design Decision 1b, environment-values own read set, task 1.2).
- **Verification (2026-12-04 07:05):** A member read or field pattern counts only when its operand is or can be markup itself; `==`, text and an external argument count when the operand can hold markup. Task 1.2 names the source of the type, `CodegenExpression::ty`, which exists as `Option<Type>` in `crates/nx-codegen/src/model.rs`, and says an untyped operand counts as markup.

## Decisions 1b and 1c: explainable and sound?
- **1b** is sound for markup formulas and easy to say: markup that looks inside other markup is
  deferred with it. Keep it, with RF28.
- **1c** fixes the case RF19 named, at a price. It is not sound as written (RF25), it reopens
  occurrence and defaults (RF26), and it puts a syntactic position back into a rule that had none
  (RF27). I recommend the rejected alternative unless the owner wants the inline `if` case enough to
  pay for it.

## Summary (2026-12-04 06:40 verification)
- RF17 to RF24: 7 verified (RF17, RF18, RF19, RF20, RF21, RF22, RF24), 1 reopened (RF23: the owner
  rule for a handler from a module-level function says both inert and host effect).
- New: RF25 to RF28 (1 High, 2 Medium, 1 Low).
- Open now: RF23, RF25, RF26, RF27, RF28. Dropping Decision 1c closes RF25, RF26 and RF27 together.

## Fix round 3 (2026-12-04)
- Decision 1c (item formulas) dropped; expressions in content stay with the use. RF25-RF27 fixed as
  moot, RF19's resolution note updated, RF23 and RF28 fixed.
- Re-checked the #92 list and the golden list: the item-formula items (old 15 second half, 16) are
  replaced; the golden list is unchanged (`environment`, `design-tokens-theme`,
  `environment-values-at-read`; images and counts only), since 1c had added nothing to it.

## Verification round 3 (2026-12-04 07:05)

Verified against `6b92a9a4`. `OPENSPEC_TELEMETRY=0 openspec validate place-scoped-environment
--strict` reports the change valid, and every requirement has `SHALL` on its first line.

- RF23, RF25, RF26, RF27 and RF28: all five verified. None reopened.
- RF19 stays verified with a different outcome from the one my earlier note describes: the inline
  `if` now reads where the use is computed, by the owner-facing Decision 1c, and the scenarios and
  documentation tasks say so. That is the option RF19 called defensible.
- Fresh pass for leftovers of the removal: none found. The deltas, design, proposal and tasks hold no
  item-formula rule; "item formula" appears only in the rejected alternative of Decision 1c. The
  reader rule, the templates rule, the cost requirement's corpus list, the value-stream text and the
  #92 list (18 items, item 16 rewritten, item 15 trimmed) are consistent with a formula being one
  `element` or `component` node. Task 8.1 names 18 items.
- No new findings. RF29 is not used.
- One thing to watch while implementing, not a finding: an operand with no static type counts as
  markup under Decision 1b. If `CodegenExpression::ty` is often absent, more markup is deferred and
  more images move than Decision 11 lists. Task 1.8 would show it.

All 28 findings are verified. Nothing is open.

## New Findings Discovered During 2026-12-04 09:10 Review

Implementation review at `b5c3ffb5` against `origin/feature/template-runtime` (110 files): compiler
marking (`crates/nx-codegen/src/formulas.rs`, `ir.rs`), both IR runtimes
(`crates/nx-ir-runtime/src/content.rs`, `eval.rs`, `component.rs`, `tree.rs`, `normalize.rs`;
`runtime/typescript/src/index.ts`), generated JavaScript (`emit.rs`, `runtime/environment.ts`,
`runtime.rs`), the value stream (kind 6), corpus and goldens, and the website page. RF29 and RF30
were confirmed with temporary tests in `ir_instance_tree_tests.rs`, since reverted; the rest are
from reading the code.

Looked correct: node kind 33 and the `environment-v4` checks, stamping of run results, placement at
entrypoints and renders in both IR runtimes, settling of handler results, the `has_content` fast
path, the value-stream `$content` type and producer golden, the moved-golden list (the three
Decision 11 names), and the website page (short, led by the React/SwiftUI/Compose comparison).

### ✅ Verified - RF29 A handler in placed markup is routed by component type, not to the node that built the formula

- **Severity**: High
- **Confidence**: High (reproduced)
- **Location**: `crates/nx-ir-runtime/src/tree.rs` `builder()`; the TypeScript tree mirrors it
- **Evidence**: The spec says a handler made by a run runs against the node the formula records.
  `builder()` instead walks up from the placing node to the first ancestor whose component equals
  the handler's owner. With a component that nests itself
  (`Sec depth=1` renders `<Sec depth=0><Button onTapped=<State.Update n={n + 1} /> /></Sec>`, and
  the inner `Sec` passes `children` to `Box`), a tap on the button in `Box` left the outer `Sec`
  (the author) at `n = 0` and set the inner `Sec` to `n = 1`. Further: a handler with no owner
  (markup built in a module-level function) runs at the placing node; when no ancestor matches, the
  fallback is the placing node rather than `nx-ir-handler-token`; and nothing implements the
  farthest-holder rule for a host-supplied formula.
- **Recommendation**: Record the builder's node on the formula (or on the captured handler) and
  route by it; fail with `nx-ir-handler-token` when that node is gone. Add the nested-same-component
  case to `environment-placed-handlers`.
- **Earlier fix:** A handler records the formula whose run made it (`Handler.content`, kept in stored
  instances). The tree routes it to the farthest node above the placing node whose rendered output
  holds that formula, compared by module, declaration, node, fingerprint and locals, so the exact
  builder is found when a component nests itself; the handler runs there as a foreign handler. A
  holder whose own descriptor still holds the formula is stale, and the token then fails with
  `nx-ir-handler-token`, as it does when no node holds the formula. A host-supplied formula (held by
  the root's own descriptor) runs at the root. An unowned handler (markup built in a module-level
  function) runs at the node that built the markup, whose dispatch hands its action to the host. The
  TypeScript runtime has no instance tree, so only the Rust tree changed. Tests: the nested-builder,
  stale-builder, unowned and host-supplied cases in `ir_instance_tree_tests.rs`.
- **Verification:** Reopened. The original case is fixed: with `Sec depth=1` the tap now sets the
  outer `Sec` to `n = 1` and leaves the inner at 0 (reproduced at `9ddc0919`), and the unowned and
  host-supplied cases behave as the fix says. But the formula still records no node, as the spec
  requires ("A formula SHALL record the node whose render built it"); the builder is guessed as the
  farthest ancestor whose output holds an equal formula. With `Sec depth=2` and the same source, the
  outer `Sec` builds a button its child drops, the middle `Sec` builds an equal one (same node, same
  compared locals, `n` being handler-only) that reaches `Box`, and the tap set the outer `Sec` to `n
  = 1` and left the middle, the real builder, at 0 (reproduced with a temporary test, since
  reverted). Any component that nests itself and builds the same markup at each level is routed to
  the outermost. Record the building node on the formula or handler, as specified. See also RF39.
- **Fix:** The formula now records the node whose render built it, as specified. Each tree node
  has an identity (`Node.id`, kept while the node renders again, new when it is replaced) and each
  tree one of its own (`InstanceTree.id`, random). A formula captured during a node's render notes
  that node (`NodeRef { tree, id }`), a formula captured inside a run notes the run's builder, and a
  handler a run makes records the run's builder when that is not the node rendering
  (`Handler.builder`, replacing `Handler.content`). The note sits on the record beside RF35's
  refusal (`Record.note`), so equality, the host form and the value stream leave it out, and
  rebuilding a record keeps it; a stored instance writes and restores it. Because the host form
  drops it, each render keeps its output's noted formulas (`Render.formulas`), and a node entering
  its props finds each `$content` record there by exact equality and takes back its builder; one
  the host supplied is noted with the node it was handed to, the farthest holder. The tree routes a
  tap to the recorded node, looking first at the nodes above, and refuses with
  `nx-ir-handler-token` only when no node of the tree has that identity (removed, replaced, or an
  instance from another tree); `holds_formula` and the output search are gone. If one output holds
  two exactly equal formulas with different builders, the first found wins. Tests in
  `ir_instance_tree_tests.rs`: `a_placed_handler_runs_at_the_middle_builder_of_three` (the
  reviewer's `Sec depth=2` case: the middle `Sec` reaches `n = 1`, the outer and inner stay at 0),
  `a_placed_handler_runs_at_its_builder_after_the_builders_output_changes` (replaces
  `a_placed_handler_whose_builder_no_longer_holds_its_markup_is_refused`: two taps without a pass
  reach `n = 2`, a third after a pass `n = 3`),
  `a_host_supplied_placed_handler_handed_on_runs_at_the_farthest_holder`,
  `a_recorded_builder_stays_out_of_the_host_form_and_is_kept_when_stored`; in `tree.rs`,
  `a_handler_whose_builder_is_gone_or_of_another_tree_is_refused` and
  `a_formulas_builder_is_left_out_of_equality`. A removed or replaced builder cannot be reached from
  a holder in one tree, since its holders go with it, so that refusal is tested on the routing
  itself. The existing nested, unowned and host-supplied tests and RF34's handler-only test pass.
  design.md says how the node is recorded and carried. The TypeScript runtime has no instance tree.
- **Verification:** Verified at `5ebd9b93`. A formula now records its building node
  (`Record.note.builder`), a handler a run makes takes it, and `builder()` routes by node identity.
  `a_placed_handler_runs_at_the_middle_builder_of_three` is my `Sec depth=2` case and passes: the
  middle `Sec` reaches `n = 1`, the outer and inner stay at 0. The note stays out of equality and
  the host form, and a stored instance keeps it. The re-match after the host form is right when the
  formulas in the output above differ; when two are exactly equal with different builders the first
  match is wrong, which is RF40.

### ✅ Verified - RF30 A state default that holds markup is not settled

- **Severity**: Medium
- **Confidence**: High (reproduced)
- **Location**: `crates/nx-ir-runtime/src/component.rs` `normalize_fields` (about 1411-1428);
  `formulas.rs` marks state defaults with `output = false`; same in `runtime/typescript/src/index.ts`
- **Evidence**: `state { saved: Node = <Label Text={"s " + env.mode} /> }` leaves a `$content`
  record in state, and `provide env.mode="later" { saved }` then renders `"s later"`. The spec
  settles at state writes, the state default included, so state should hold the `Label` with
  `"s page"`. Host-supplied initial state is not settled either. `settle` is called only on handler
  results.
- **Recommendation**: Settle each state default and host-supplied state value in the component's
  environment, in both runtimes, and add a corpus case.
- **Fix:** `settle_state`/`settleState` settle every state default and host-supplied initial state
  value in the component's environment when the component starts, in both runtimes, and rebind the
  field's slot. Tests: `SETTLED_STATE_SOURCE` in `ir_runtime_tests.rs`, the TypeScript runtime test,
  and the `environment-placed-handlers` corpus `Page` state seed shown under a later provide.
- **Verification:** `settle_state` runs on state defaults and on host-supplied initial state in both
  runtimes; `SETTLED_STATE_SOURCE` and the corpus `Page` seed cover it and pass.

### ✅ Verified - RF31 A type-only pattern runs the formula

- **Severity**: Medium
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/eval.rs` about 929-931; `ifIs` in
  `runtime/typescript/src/index.ts`
- **Evidence**: `run_if_content` is applied to every `ifIs` scrutinee before any arm is looked at.
  The spec says a type check and a type-only pattern SHALL NOT run a formula, and the compiler's read
  set agrees (`Match` counts only with a record, union-case, descriptor or element pattern). So
  markup around such a match stays eager while the runtime runs the scrutinee's formula there: it
  reads where written, is charged, and its errors surface for markup that may never be placed.
- **Recommendation**: Run the scrutinee only when an arm that is reached needs its fields; answer a
  type-only pattern from the formula's node type.
- **Fix:** Both runtimes evaluate the scrutinee and run a formula only when the first pattern that
  tests fields (record, union case, descriptor or element) is reached; `{}`, literals and intervals
  answer from the formula as it is. The compiler's read set already counts only matches with such a
  pattern. Corpus: `typeOnly` in `environment-placed-content` matches `{}` against markup whose run
  would divide by zero, and gives `"some"` (it failed before).
- **Verification:** The scrutinee's formula runs only when the first record, component, union-case
  or element pattern is reached; the `typeOnly` corpus entrypoint gives `"some"` over markup whose
  run would fail.

### ✅ Resolved - RF32 The compiler's own read set leaves out text conversion and external-function arguments

- **Severity**: Medium
- **Confidence**: Medium
- **Location**: `crates/nx-codegen/src/formulas.rs` `node_reads`
- **Evidence**: Decision 1b counts member read, field pattern, `==`/`!=`, text and external-function
  argument on a possible-markup operand. `node_reads` handles the first three only. Both runtimes do
  run a formula for text, so `<Card><Label Text={"" + item} /></Card>` with `item` a formula is built
  eagerly and `item` is run where written, not under `Card`'s provide.
- **Recommendation**: Count `ToText`/`Concat` and external call arguments whose operand may be
  markup, with a compiler test per operation.
- **Status:** Not reachable, so `node_reads` is unchanged. Joining markup to a string is refused by
  the type checker (only a string, a number or a boolean has a text form; `ToText` takes a
  primitive), and an external function must be one the runtime registers, none of which takes
  markup. The finding's `"" + item` example does not compile. A compiler test
  (`markup_has_no_text_form_and_no_external_function_takes_it`) pins both, and the design's 1b
  implementation note now says so.
- **Verification:** Agreed, stays resolved. The checker refuses a text join of markup and no user-
  declared external function can be registered, so neither operation reaches a formula; the compiler
  test pins both and the design note says so. If either rule is relaxed, `node_reads` must count the
  operation.

### ✅ Verified - RF33 Generated JavaScript does not meet the parity requirement

- **Severity**: Medium
- **Confidence**: Medium
- **Location**: `crates/nx-codegen/src/emit.rs` (`emit_normal_component_render_function`, member
  read and `==` emission), `crates/nx-codegen/src/runtime/environment.ts`, `runtime.rs`
  `nxValuesEqual`
- **Evidence**: (a) Component render functions return the body unplaced; only entrypoints call
  `nxPlaceOutput`, so a component rendered by a host returns closures in its output. (b)
  `nxValuesEqual` compares functions with `===`, so two formulas inside descriptor props are never
  equal, where the spec's `one("a") == one("a")` is true. (c) A member read wraps its receiver in
  `nxPlaceOutput`, which deep-copies a record and runs every formula nested in it, not just the
  receiver. (d) Text and field patterns do not run a formula, and nothing settles at state writes or
  emitted actions. (e) `nxRunContent` does not carry `around` for handlers. The one test
  (`tests.rs`) does not render `Box` through its render function.
- **Recommendation**: Place in render functions, run only the receiver on a member read, compare
  formulas by computation, add the text/pattern/settle sites, and run the placed corpus cases against
  generated JavaScript.
- **Fix:** (a) Generated render functions return `nxPlaceOutput(...)` of their body. (b) A formula
  carries a `site` (its markup's expression id) beside `module`, and `nxValuesEqual` compares two
  formulas by `nxContentEqual` (module, site, locals, stamps) without running them. (c) A member
  read runs only the receiver (`nxRunIfContent`). (d) A match runs the scrutinee once, at the first
  pattern that tests fields; state defaults are settled in the initial-state function and host state
  is settled where the render reads it (`nxSettle`). Text cannot reach markup (RF32). (e) Generated
  code refuses action handlers (`action-handler codegen is not supported`), so there is no `around`
  to carry. Tests: `generated_render_functions_place_markup_and_state_is_settled` in `tests.rs`
  renders `Box` and `Keeper` through their schemas; the corpus entrypoints `sameBoxes`,
  `otherLocals` and `otherMarkup` run against generated JavaScript in
  `generated_javascript_agrees_with_the_recorded_results`.
- **Verification:** Render functions place their output, a member read runs only its receiver,
  formulas compare by `nxContentEqual`, state is settled, and the corpus equality entrypoints run
  against generated JavaScript. Point (e) is moot while generated code refuses action handlers. Read
  and covered by the Rust-side tests; the JavaScript was not run separately here.

### ✅ Verified - RF34 Formula comparison includes handler-only state locals and uses record cost

- **Severity**: Low
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/eval.rs` (`values_equal` after `place_output`), tree prop
  comparison, TypeScript equivalents
- **Evidence**: A formula nested in a descriptor's props is compared as a plain record, so every
  captured local counts, including state read only by handlers, which the spec leaves out of the
  comparison. A child holding such content re-renders on every such state write. The cost charged is
  the record-compare cost, not the specified one for the pair, then locals, stamps and `around`.
- **Recommendation**: Compare formulas by a dedicated rule that skips handler-only slots and charges
  as specified; the slot flag is already noted at capture.
- **Fix:** Formula equality is a rule of its own in both IR runtimes. A walk's `Meter` now carries
  the program, including a walk nobody pays for (`Meter::uncharged`), and
  `ProgramData::formulas_equal` (TypeScript `formulasEqual`) compares one markup node of one build,
  then the captured locals in ascending slot order, leaving out a state field only handler bodies
  beneath the markup read (`compared_locals`, from the cached slot walk), then `$env` and `around`
  as two lists, stopping at the first difference. It charges one for the pair and then what each
  part's comparison charges. The same rule is used by `==` (`values_equal`), by kept-result and
  state cutoffs (`kept::same_written`), and by the instance tree's prop comparisons (`same`,
  `Across::values`, `Props::values`) and builder lookup (`holds_formula`). Generated JavaScript does
  not apply: it refuses action handlers, so a formula there has no handler-only locals, and it
  counts no operations. Counts moved in `environment-placed-content` only: `sameBoxes` 29 to 26,
  `otherLocals` 29 to 24 and `otherMarkup` 25 to 19, because the record rule charged the `$content`
  type name, every field name and the five identity fields, where the formula rule charges only the
  pair, the locals, and the two lists (and stops at once when the nodes differ). Tests:
  `a_formula_that_differs_only_in_a_handler_only_field_does_not_render_its_holder_again` (the box
  keeps its render when its builder re-renders with another handler-only `taps`, and its handler
  still reads the current state). The RF29 stale-builder test now uses markup that shows `n`
  (`PLACED_STALE`), since markup that differs only in a handler-only field is now the same markup.
- **Verification:** `formulas_equal` is used by `==`, kept-result cutoffs and the tree's
  comparisons, skips handler-only state, and charges the pair, locals and the two lists. The handler
  still reads live state after its holder is not rendered again (`taps` reaches 2). The moved counts
  are confined to `environment-placed-content`.

### ✅ Verified - RF35 The host-formula type check covers only concrete component props, and marks by adding a field

- **Severity**: Low
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/normalize.rs` (component branch), `content.rs`
  `run_content` (`$mismatch`)
- **Evidence**: The check compares the built node's name with the declared name and is skipped for
  an abstract declared type, so a host formula of an unrelated type passes an abstract-typed prop,
  and a formula building a subtype may be refused. The result is kept as an extra `$mismatch` field
  on the record, which then takes part in equality and in the host form and value stream.
- **Recommendation**: Check assignability as other values are checked, for abstract types too, and
  keep the verdict out of the value.
- **Fix:** The verdict is now the runtime's own note, not a field. The Rust `Record` has a `refusal`
  slot, set only by entering and kept by every rebuild (stamping, placement walks, rebinding), and
  the TypeScript runtime keys it by a symbol, which spreads keep. Neither is a field, so equality,
  the host form and the value stream never see it; entering again re-derives it. The spec is kept:
  entering succeeds and the first run refuses. The abstract-type part is not applicable: only
  abstract components can be extended, so a concrete declared type admits exactly its own name, and
  the IR carries no component bases, so no value, formula or descriptor, can be checked against an
  abstract type at run time. Tests:
  `a_host_supplied_formula_of_the_wrong_type_is_refused_when_it_first_runs` (a `Relay` hands a
  wrong-type formula on unrun, its output holds the formula exactly as given, and a stored instance
  holding it has no trace of the verdict), and the TypeScript test with the new corpus component
  `Relay`.
- **Verification:** The verdict is `Record::refusal`, not a field, and `Value::rebuilt` keeps it.
  The abstract-type part is accepted as not applicable: a concrete type admits only its own name and
  the IR carries no bases, as for descriptors. One thing to know, not reopened: a stored instance
  drops the verdict, so it depends on the restore entering the formula again.

### ✅ Verified - RF36 Restoring a stored instance does not check its formulas

- **Severity**: Low
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/stored.rs`, `kept.rs` (unchanged by the diff)
- **Evidence**: The spec has a restore check formulas as captured overrides are checked. A stale
  fingerprint or unknown node is found only when the formula runs.
- **Recommendation**: Check module, declaration, node and fingerprint at restore, or amend the spec
  to say the refusal comes at the run.
- **Fix:** Restoring a stored instance checks every `$content` record as a handler is checked: its
  module is linked, its fingerprint is the module's, its declaration exists, its node is an
  `envContent` node, and the declaration reaches that node. A failure is `nx-ir-component` ("does
  not belong to this program"). The lookup is shared with `run_content` (`locate_content`). Test:
  `a_restored_instance_keeps_its_markup_and_refuses_a_stale_one_when_restored`.
- **Verification:** Restore checks each `$content` record through `locate_content` and that its
  declaration reaches the node; the test passes.

### ✅ Verified - RF37 The Rust runtime recomputes a formula's slots on every capture and run

- **Severity**: Low
- **Confidence**: High
- **Location**: `crates/nx-ir-runtime/src/content.rs` `content_slots`
- **Evidence**: The node subtree is walked with a fresh `HashSet` each time; the TypeScript runtime
  caches the result per node (`contentSlotsCache`). Cost in fuel is equal, wall time is not, and it
  grows with content size in lists.
- **Recommendation**: Cache per node on the program.
- **Fix:** `content_slots` is found once per (module, body) and kept by the program
  (`ProgramData::content_slots`, a shared `Arc<[ContentSlot]>`). Test:
  `a_formulas_slots_are_found_once_per_node` in `content.rs`.
- **Verification:** Slots are cached per (module, body) on the program.

### ✅ Verified - RF38 A type alias to an element type is treated as never markup

- **Severity**: Low
- **Confidence**: Low
- **Location**: `crates/nx-codegen/src/formulas.rs` `Declared`
- **Evidence**: An alias resolves to an empty set, so an operand typed by `type Row = Label` is not
  possible markup and a member read or `==` on it does not enter the read set.
- **Recommendation**: Resolve aliases to their target before the markup test; add a test.
- **Fix:** `Declared` keeps each alias's target and follows it in `name_may_be_markup` and
  `key_holds_markup`. The checker already resolves an alias at its use sites, so an alias-typed
  operand was counted before. The real gap was the same family: a record field typed `object`
  (`CodegenTypeRef::Primitive { name: "object" }`) was treated as never markup, so `==` on a record
  like `Slot` did not count. That is fixed too. Tests: `an_alias_of_a_markup_type_is_markup` and
  `a_record_with_an_object_field_may_hold_markup` in `ir_tests.rs`.
- **Verification:** Aliases are followed and an `object` field may hold markup; both tests pass.

## Summary (2026-12-04 09:10 implementation review)

- New: RF29 to RF38 (1 High, 4 Medium, 5 Low). RF1 to RF28 stay verified.
- Tasks: 40 of 41 ticked. 3.x (settling), 5.x (handler routing) and 6.x (generated JavaScript) are
  ticked but incomplete per RF29, RF30 and RF33.
- Website page: no finding.

## New Findings Discovered During 2026-12-04 10:30 Verification

Verified against `9ddc0919`. `cargo test -p nx-ir-runtime -p nx-codegen -p nx-value-stream` and the
`nx-api` `codegen_parity` target pass (431 tests there). The whole workspace and the TypeScript
package tests were not run: the volume was full.

### ✅ Verified - RF39 A placed handler is refused once its builder renders again, until a pass

- **Severity**: Medium
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/tree.rs` `builder()`; test
  `a_placed_handler_whose_builder_no_longer_holds_its_markup_is_refused`
- **Evidence**: Introduced by the RF29 fix. The builder is found by looking for the formula in
  ancestors' rendered output. When the markup shows a state field the handler writes
  (`<Button Text={"Tap " + n} onTapped=<State.Update n={n + 1} /> />` passed to a `Box`), the first
  tap makes the builder render a different formula, and a second tap dispatched before a pass fails
  with `nx-ir-handler-token`. The spec refuses only when the recorded node has been replaced; here
  the node is still there. Before the fix the second tap ran (`taps` reached 2 without a pass), and a
  handler the builder renders directly still takes two dispatches in a row. A counter button in
  content is the common case, and a host that queues two events now gets an error for the second.
- **Recommendation**: Route by a recorded node (RF29), so the dispatch does not depend on the
  builder's current output; refuse only when that node is gone.
- **Fix:** Closed by RF29's fix: the tap routes to the node the formula recorded, whatever that node
  renders now, and is refused only when the node is gone. Test
  `a_placed_counter_that_shows_its_count_takes_two_taps_without_a_pass`: a `Counter` passes
  `<Button Text={env.mode + " " + n} onTapped=<State.Update n={n + 1} /> />` to a `Box`; two taps on
  `"page 0"` without a pass reach `n = 2`, and after a pass the box shows `"page 2"` and a tap
  reaches `n = 3`. (The button reads the environment so that it is a placed formula; markup that
  reads none is an element whose handler is the builder's own, and is handed down as before.)
- **Verification:** Verified at `5ebd9b93`. Routing no longer reads the builder's output: two taps
  on `"page 0"` without a pass reach `n = 2`, and a tap after a pass reaches 3
  (`a_placed_counter_that_shows_its_count_takes_two_taps_without_a_pass`, and the `PLACED_STALE`
  test). Refusal is left for a node that is gone or of another tree.

## Summary (2026-12-04 10:30 verification)

- Verified: RF30, RF31, RF33, RF34, RF35, RF36, RF37, RF38 (8). RF32 stays resolved.
- Reopened: RF29 (a three-level self-nesting component is still routed to the wrong instance).
- New: RF39 (Medium).
- Open now: RF29, RF39. Recording the building node on the formula closes both.

## New Findings Discovered During 2026-12-04 12:40 Verification

Verified against `5ebd9b93`. `cargo test --workspace` passes with no failure. The TypeScript package
tests were not run; the fix does not touch them.

### ✅ Verified - RF40 Two equal formulas of different builders in one output are both routed to the first

- **Severity**: Medium
- **Confidence**: High
- **Location**: `crates/nx-ir-runtime/src/content.rs` `note_value()` (the loop over `known`)
- **Evidence**: A node entering its props finds each formula's builder by exact equality among the
  formulas the node above rendered, and the first equal one wins. Two formulas of one markup node
  with equal locals are exactly equal whoever built them, so the second takes the first's builder.
  Reproduced with a temporary test, since reverted: `PLACED_NESTED` with the nested branch written
  `<Sec depth={depth - 1}>{children}<Button Text={"Tap " + env.mode} onTapped=<State.Update n={n + 1} /> /></Sec>`
  and `<Sec depth=2 />`. The `Box` shows two buttons, the first built by the outer `Sec` and the
  second by the middle one. Tapping the first set the outer to `n = 1`; tapping the second set the
  outer to `n = 2` and left the middle at 0. The spec has the handler run against the node that
  built the formula. Any component that hands on its children beside the same markup of its own
  (a nested section that adds a button at each level) updates the wrong instance, with no error.
- **Recommendation**: Match by position, not by value: walk the descriptor being entered and the
  rendered output above in step, or keep `Render.formulas` in output order and take each entry at
  most once, in order. Add the case above as a test.
- **Fix:** Matched by place. Props cannot keep `Record.note` between tree nodes: the tree is
  visited with host descriptors (the host may copy or serialize them), so entering from host form
  stays. `Render.formulas` is now a `Built` list in host-form order (depth first, a record's fields
  by name, a formula before the formulas its locals hold), and a node entering its props walks
  them in the same order and takes each entry at most once: it looks from just after the last
  entry taken (`Built.next`, shared by the nodes below) and then from the start, so a node visited
  out of order still finds its formula. Two equal formulas of different builders in one output now
  go to the places that hold them. Equal formulas in two sibling descriptors are told apart only
  when the siblings are visited in output order, as a pass does. Test
  `two_equal_placed_formulas_of_different_builders_each_run_at_their_own` (the reviewer's case with
  `<Sec depth=2 />`: tapping the second button sets the middle `Sec` to `n = 1` and leaves the outer
  at 0; tapping the first then sets the outer to 1); it fails when the look always starts at the
  first entry. design.md says how the builder is taken back.
- **Verification:** Verified at `a82b6635` for the case reported: two equal formulas of different
  builders handed to one child.
  `two_equal_placed_formulas_of_different_builders_each_run_at_their_own` is my repro and passes
  (second button sets the middle `Sec`, first the outer). The limit the fix states, equal formulas
  in sibling descriptors, does misroute without error, in a host-ordered pass followed by an
  environment change and under a reversed visit order: see RF42.

### ✅ Verified - RF41 Re-matching entered formulas is quadratic and uncharged

- **Severity**: Low
- **Confidence**: Medium
- **Location**: `crates/nx-ir-runtime/src/content.rs` `note_value()`, `formulas_built()`
- **Evidence**: Each formula in a node's props is compared with `values_equal` under `Meter::free()`
  against every formula the node above rendered, until one matches. A list of N placed items (one
  markup node, differing locals) handed to a child costs about N*N/2 deep comparisons that no budget
  pays for, on every render of the child that enters its props. Not measured; read from the code.
- **Recommendation**: The positional match RF40 recommends is linear. Otherwise charge the walk.
- **Fix:** With RF40's fix, each formula entered is compared with the entry after the last one taken
  first, so a pass that visits nodes in output order compares each entry about once: linear in the
  formulas, plus sorting each record's field names. A formula no node above built (one a host
  supplied to the node, or an out-of-order visit) still looks through the list once; below the
  root every formula in props came from the output above and is found in step.
- **Verification:** Verified at `a82b6635`. A pass that visits in output order compares each entry
  about once. An out-of-order or host-supplied formula still scans the list once under
  `Meter::free()`; accepted at Low. RF42's recommendation removes the scan.

## Summary (2026-12-04 12:40 verification)

- Verified: RF29, RF39 (2).
- Reopened: none.
- New: RF40 (Medium), RF41 (Low).
- Open now: RF40, RF41.

## New Findings Discovered During 2026-12-04 14:20 Verification

Verified against `a82b6635`. `cargo test --workspace` passes (3932 passed, 0 failed). The TypeScript
package tests were not run; the fix does not touch them.

### ✅ Verified - RF42 Equal formulas in sibling descriptors are misrouted after an environment change or an out-of-order visit

- **Severity**: Medium
- **Confidence**: High
- **Location**: `crates/nx-ir-runtime/src/content.rs` `note_known()`, `take_known()`;
  `crates/nx-ir-runtime/src/component.rs` `Built.next`; `crates/nx-ir-runtime/src/tree.rs`
  `change_environment()` (the render at `known: node.through...formulas`)
- **Evidence**: The builder a child takes depends on a cursor (`Built.next`) shared by every node
  below one render and never reset, so it depends on which nodes entered their props before, not on
  where the child's descriptor is in the output. Reproduced with temporary tests, since reverted.
  `Sec` as in `PLACED_TWO_BUILDERS`, the nested branch written
  `<Stack><Sec depth={depth - 1}><Button Text={"Tap " + env.mode} onTapped=<State.Update n={n + 1} /> /></Sec><Box>{children}</Box></Stack>`,
  and `<Sec depth=2 />`: the middle `Sec` renders an inner `Sec` holding the button it built and,
  after it, a `Box` holding the equal button the outer `Sec` built.
  - Control, visited in output order: tapping the button in the middle `Sec`'s `Box` sets the outer
    `Sec` to `n = 1`, and the one in the inner `Sec`'s `Box` sets the middle. Correct.
  - Same pass, finished, then `set_environment(mode = "night")`: the two boxes read `env.mode` and
    render again; the inner `Sec` does not. The middle `Sec`'s `Box` enters its props alone with the
    cursor at the end, wraps to the first entry, and takes the middle `Sec` as builder. Tapping its
    "Tap night" button left the outer at 0 and set the middle to 1. No error. No unusual host
    behaviour is needed for this one.
  - Siblings visited in reverse order (the two written the other way round, `Box` first): both
    taps went to the wrong `Sec`. `visit` takes any order and nothing refuses this one.
  The same wrap happens on any render that enters one sibling's props without the earlier siblings
  entering theirs first on the same `Render`.
- **Recommendation**: Do not rely on visit history. Carry the formula's identity through the host
  form the way a handler already carries its token: an opaque per-render index on the `$content`
  record that the node below resolves in `Render.formulas` of the node above (left out of equality
  as the note is, and refused or treated as host-supplied when it does not resolve). That is exact
  for equal siblings, needs no comparison, and closes the remaining scan in RF41. If the host form
  must stay as it is, at least make the lookup stateless and say in the spec that equal formulas of
  different builders in sibling descriptors are not told apart. Add the environment-change case as
  a test.
- **Fix:** Done as recommended. A formula carries its identity through the host form as a handler
  carries its token, so the cursor and the matching by value are gone. When a tree render writes
  its output, each formula that has a recorded builder gets a `token` field, `c<generation>-<number>`,
  numbered like handler tokens. The render keeps the builders in that order (`Render.formulas:
  Vec<NodeRef>`). On entry, `from_host` takes the token off the formula and holds it in the
  record's note. Then, as `resolve_parent_handlers` already does for handler tokens, it looks the
  token up in the parent instance's render (`Render::formula`) and records that builder.
  - The lookup is exact and stateless, with no comparison and no scan, so RF41's remaining scan is
    gone too.
  - A token that names no formula in that render fails with `nx-ir-handler-token`, as a stale
    handler token does.
  - A token under no parent is ignored. A formula with no token is host-supplied and keeps the
    farthest-holder rule.
  - The token is not a field. Equality never sees it: the tree's host-form comparison
    (`same_formula`) reads only the named fields, and a fresh token is written each render. The
    value stream does carry handler tokens, so it carries this one too: the `$content` type gains
    `token` (string, `?`) as its last field. The two `environment-placed-content` producer goldens
    were regenerated for the type change. Stored instances do not keep the token.
  - Spec and docs updated: the component-instance-tree delta (with a new scenario), the nx-ir-format
    and value-stream deltas, `docs/nx-ir-format.md`, `docs/nx-value-stream.md` and design.md.
  - Tests in `ir_instance_tree_tests.rs`:
    - `equal_placed_formulas_in_sibling_descriptors_keep_their_builders_after_an_environment_change`:
      the reviewer's case with `set_environment(mode = "night")`.
    - `equal_placed_formulas_in_sibling_descriptors_keep_their_builders_whatever_the_visit_order`:
      the `Box` is written first and visited last.
    - `a_placed_formulas_token_that_names_no_formula_of_the_render_above_is_refused`.
  - Test in the value stream: `a_markup_formulas_token_is_sent_with_it`.
  - The RF29, RF39 and RF40 tests still pass.
- **Verification:** Verified at `7b825035`. A formula a tree render built is written with a per-
  render `token` (`c<generation>-<number>`) and the node below resolves it in the render its
  descriptor was read from; the cursor and the value matching are gone. Both of my cases are now
  tests and pass: `..._keep_their_builders_after_an_environment_change` and
  `..._whatever_the_visit_order`. Lifecycle, checked with a temporary test since reverted: a
  parent's re-render writes new tokens (`c2-1`) yet a child whose formula computes the same is not
  rendered again (generations unchanged after the pass), and an environment change with or without a
  pass after the re-render enters the kept descriptor against the render it came from, with taps
  reaching the builder each time. A token of another generation is refused with `nx-ir-handler-
  token`; under no node above it is ignored and the formula is the host's. The token is a note, not
  a field: equality, the stored form and the TypeScript runtime's formula comparison leave it out.
  The value stream's `$content` type gains an optional trailing `token` string, with a scenario
  test, updated fixtures and docs; the TypeScript value-stream package tests pass (15).

## Summary (2026-12-04 14:20 verification)

- Verified: RF40, RF41 (2).
- Reopened: none.
- New: RF42 (Medium).
- Open now: RF42.

## Summary (2026-12-04 16:00 verification)

Verified against `7b825035`. `cargo test --workspace` passes (3936 passed, 0 failed), as do the
TypeScript value-stream package tests. The TypeScript runtime tests ran without a failure in the
output read.

- Verified: RF42 (1).
- Reopened: none.
- New: none.
- Open now: none.
