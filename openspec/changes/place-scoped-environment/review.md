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

### 🟡 Fixed - RF1 An item that operates on forwarded content has an empty read set, so it runs the content where the wrapper writes it and ignores the place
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
- **Fix:** Moot under the general rule the owner chose (markup reads where it is placed, wherever written). A markup formula is always one element, so iteration, counting and presence never run it (environment-values "An operation that reads deferred markup…"); the `li` in `Card` is built where written holding the formula, and `Frame` runs it under its provide. Scenario "A wrapper that maps its children keeps them themable" pins the `Card`/`Frame` case. The corpus was recounted under the new rule (design Decision 11).

### 🟡 Fixed - RF2 "Changes #92 needs" item 1 is wrong: fragments that are not placed content can read the environment and must keep the environment they were made in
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
- **Fix:** Rewrote "Changes #92 needs" item 1 for the general rule: #92's fragments are already lazy everywhere, and every fragment instance now uses the environment of its place, which is what ordinary evaluation gives for every markup node (deferred, or computed where written only when that gives the same value). The three scenarios that contradicted it (let, function argument, record) now read the place, so #92 keeps one rule.

### 🟡 Fixed - RF3 The "Changes #92 needs" list leaves out what #92 removes and several rules that disagree with this change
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
- **Fix:** Added items 6-13 to "Changes #92 needs": the retired tree (rehome the tree requirements, owner and fragment comparison in the session), type checks do not force (now the same rule here), forcing handler results (this change settles the same values, Decision 4), `$content` in host descriptors and #92's normalization (item 3), identity paths, kept top-level results, node 33 in the construction helper, reader marking and cost. Tree work (task 2.10) is limited to what keeps its tests and specs passing until #92 retires it.

### 🟡 Fixed - RF4 "Element-typed prop" is not defined precisely, and the type checker's test it points at accepts record types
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
- **Fix:** Moot: the general rule defers markup by node kind (element or component), not by prop type, so no element-typed test is needed. Records and union cases are data even in markup syntax; markup in their fields is deferred as markup anywhere is (scenario "Markup in a record field reads where it is placed").

### 🟡 Fixed - RF5 Capturing the state a handler reads contradicts "a handler reads state live" and makes every tap render the builder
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
- **Fix:** A state field a formula captures only because a handler body beneath it reads it is not a read of the builder and takes no part in comparing formulas (reactivity delta, scenario "A state field only a handler in the markup reads does not render the builder"); the handler reads its owner's state live (environment-values and component-action-handlers deltas, scenario "Two taps … compound"). The bare lifecycle behaves as for any content child today: the effect is computed from the state captured at build, as stated in design Decision 7.

### 🟡 Fixed - RF6 `around` is captured only when the node holds a flagged handler, which misses handlers made by functions the content calls and nested content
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
- **Fix:** `around` is captured always (free). While a formula runs, the capture list starts from its `around`, so a handler made by a helper function the markup calls, and a nested `envContent` built during the run, see the builder's overrides and not the place's (nx-ir-format "A markup formula is captured…", scenarios for a helper function and a nested formula).

### 🟡 Fixed - RF7 Type checks of content formulas are contradictory and leave occurrence, absence and defaults undefined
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
- **Fix:** Type checks never run a formula: it is one element of the type its node names, counts as one item, is never empty and never takes a default (environment-values; design Decision 2). Design Decision 4 lists each boundary: locals, arguments, props, typed lets, lists and fields pass unrun; placement replaces; state, actions, effects and external function arguments are settled at every depth. This matches #92's "a check of a fragment … SHALL NOT force it".

### 🟡 Fixed - RF8 Body content counts "whichever prop it binds to", so strings, numbers and records become lazy values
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
- **Fix:** Moot: only markup is deferred; data is never a formula. `<Label>{env.locale}</Label>` binds a string computed with the `Label` markup at its place (scenario "Data in content is computed with the markup that holds it"); text in content is Open Question 1 with a recommendation.

### 🟡 Fixed - RF9 The rule themes only markup written directly in the use, and three look-alike forms silently read where written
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
- **Fix:** Fixed by the general rule: a `let` piece, a helper function's result and an element in a record field read the place like content in the tags (three scenarios). Element-style function calls likewise: the markup they return is deferred.

### 🟡 Fixed - RF10 The value stream and printed results do see `$content`, so Open Question 5 has to be answered in this change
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
- **Fix:** Added a `value-stream` delta: a reserved type kind `6` content, type `$content`, sent as a node wherever a field's kind is node or any, read back as the host form, with a producer golden. Design Decision 8 corrected: an entrypoint result is placed before conversion, and a `$content` in an authored descriptor's props keeps its fingerprint, as `$env` formula entries in goldens already do.

### 🟡 Fixed - RF11 No scenario exercises a handler made while a content formula runs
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
- **Fix:** Every handler scenario now puts the handler inside the markup that reads the environment (`<div class={env.mode}><Button …/></div>`), in environment-values, component-action-handlers, component-instance-tree, reactivity and typescript-ir-runtime, with two taps and placing twice; the corpus list names a handler made by a run, tapped twice and placed twice.

### 🟡 Fixed - RF12 Operations on a sequence or record that holds content formulas, and `==` in particular, are underspecified and inconsistent with how handlers and formulas compare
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
- **Fix:** Sequence operations never run formulas (one element each). `==` runs what placing an operand would run, in the comparison's environment, and compares formulas inside authored descriptors' props by computation, like their `$env` formulas and handlers (value-equality delta, scenarios for markup and for two descriptors; design Decision 6). The tree uses the same computation rule, so the two agree on descriptors.

### 🟡 Fixed - RF13 A check in the body and the placement can run the same content in two environments and disagree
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
- **Fix:** Presence checks no longer run markup, so the reported case no longer disagrees. The remaining case (a member read or `==` in the body and placement under another provide) is in Risks with the fix (put the provide around the read), and noted as not removed by reuse.

### 🟡 Fixed - RF14 The malformed-image rule needs the callee's prop types, which the design says the runtime never needs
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
- **Fix:** The reader now refuses `envContent` only without `environment-v4` or when its body is not an `element` or `component` node; no prop types are needed.

### 🟡 Fixed - RF15 The parity and cost claims say more than the targets can do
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
- **Fix:** Count claims are limited to the two IR runtimes (proposal, goals, cost requirement; executable-code-generation says generated code counts no operations). The `JSON.stringify` wording is "the component and the prop that hold it" in both places. The cost table adds failed runs (charged up to the failing node), the free walk and the free `around`. Task 6.4 scans playground, website, fiddle and `examples/`; design Decision 11 lists the playground files found.

### 🟡 Fixed - RF16 tasks.md leaves out work the specs require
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
- **Fix:** tasks.md rewritten: Rust tests per scenario group (2.14), `normalize.rs`, `kept.rs`, `reuse.rs` (2.4, 2.11), generated equality and operations (4.3), value stream (5.x), format documentation (7.1), image check against the moved list (1.7), and 8.1 tracks the 13 #92 items.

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
