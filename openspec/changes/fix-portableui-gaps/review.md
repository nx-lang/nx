# Review: fix-portableui-gaps

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the eleven spec deltas under `specs/`
(cli-code-generation, component-action-handlers, conditional-result-types, discriminated-unions,
editor-language-service, environment-values, function-values, property-spread, source-edits, source-tree,
unbraced-literal-forms).

**Reviewed code:** none is written yet, on purpose. The artifacts were checked against the main specs in
`openspec/specs`, against the code they name (`crates/nx-hir/src/scope.rs`, `crates/nx-types/src/infer.rs`,
`infer/{units,implicit,with}.rs`, `check.rs`, `crates/nx-codegen/src/builder.rs`,
`crates/nx-ir-runtime/src/component.rs`, `runtime/typescript/src/lifecycle.ts`, `crates/nx-cli/src/main.rs`),
and against a CLI built from main (`target/release/nxlang`, `c95a2edf`). Each "today" below was run with it.

**Not done:** `openspec validate --strict` (the CLI is not installed here), builds and test suites.

**MODIFIED requirements:** each was diffed against its main spec. Nothing was lost by accident. The only
removed sentences are the ones the change means to remove.

## Findings

### ✅ Verified - RF1 The reason for leaving out `size == small` is false, and the requirement contradicts its own scenario
- **Severity:** High
- **Confidence:** High
- **Evidence:** design.md decision 2 says "`size == small` is not included. Suffixes don't work there either
  (`delay > 1s`)". On main they do work. With `type Duration = float64 units { ms s=1000 }` and
  `type Track = auto | fr { value: float64 } units { fr }`, the bodies `{ delay > 1s }`, `{ delay == 1s }` and
  `{ t == 1fr }` all check and run (`true`, `true`, `true`). `units.rs` has `UnitSite::Beside` and
  `operand_site` for this. The delta in `discriminated-unions` then says two things that can't both hold:
  "Each place where a suffixed literal gets its type … SHALL give a name its type", and the scenario
  "No expected union", where `x == end` with `x: Align` is undefined. By the first sentence `x == end` is
  `Align.end`, because `x == 1fr` gets its type there.
- **Recommendation:** Pick one. (a) Include `==` and `!=` beside a union-typed operand. This is what decision
  2's own title asks for, the code path exists, and it removes an item from `specs/future.md`. (b) Keep it
  out, but say so in the requirement ("an operand of an operator is not such a place"), drop the false
  sentence, and make the undefined-name message at `x == end` point to `Align.end`. In both cases task 1.1
  must say which side reports a name that is an operand.
- **Fix:** Took (a): `==` and `!=` beside a union are such a place, in the requirement, a scenario, the design, the
  proposal and task 1.2. The false sentence is gone.
- **Verification:** The requirement, the scenario "A comparison", design decision 2 and task 1.2 agree, and
  the false sentence is gone. "No expected union" still holds, since neither side of `end == start` has a
  type. On main `t == 1fr` and `t != 1fr` run (`true`, `false`), so the place exists. The proposal's part of
  this fix is not there: see RF16.

### ✅ Verified - RF2 "One error for `else if` and no other" can't come from `validation.rs` alone
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The delta in `conditional-result-types` requires "one error for a chain … and no other
  error for the same text", and scenario 2 says each "SHALL give that error once". Today the broken parse
  also produces type-check errors after it:
  `<Box if a { width=1 } else if b { width=2 } />` gives "Invalid element syntax" and
  "Property 'width' on 'Box' can be supplied more than once on the same path". The content form gives a
  second error too ("passes body content, but 'Box' does not declare a content property"). Task 2.1 only
  recognizes the parse error, and the proposal says `crates/nx-syntax` changes "the error only". Also, in
  a function value the message today is "Invalid function definition", not "Invalid element syntax", so
  the recognizer can't key on one message.
- **Recommendation:** Let the grammar accept `else if` as its own node that validation always rejects.
  The tree is then well formed, the chain is one node, and nothing after it is confused. Otherwise specify
  that diagnostics inside the chain's span are dropped, and add that to tasks. Add tests for `else` and
  `if` on two lines, and for element text such as `<p>or else if you like</p>`, which must stay text.
- **Fix:** The grammar reads `else if` as a nested `if` and validation rejects it (design 3, task 2.1). The
  requirement says that the chain causes no other error, with a scenario for text.
- **Verification:** The delta, design decision 3 and task 2.1 agree. On main the braced form that the grammar
  is to read parses among properties: `<Box if a { width=1 } else { if b { width=2 } } />` gives `<Box width=2
  />`, and `<p>or else if you like</p>` is text.

### ✅ Verified - RF3 A name that is a type, a component or an action is not "a name that nothing declares"
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `build_scopes` (`scope.rs:239`) puts the Value, Element and Type bindings in one root scope,
  so `{Circle}` with a component or type `Circle` resolves there and is never reported as undefined. The
  type checker says nothing either, and the IR builder reports "[nx-ir-reference] Declaration 'Circle'
  cannot be used as a value". Tasks 1.1 and 1.2 and decision 2 ("hand the names that nothing declares to
  the checker", "a name that no value has gets the pending type") are written for undefined names only,
  yet the scenario "A type of the same name" needs `shape={Circle}` to be `Shape.Circle`.
- **Recommendation:** State the rule by what a name is, not by who reports it: a name whose only
  declarations are types, components or actions is pending like an undefined one. Say what it is where no
  union takes it (keep the "cannot be used as a value" error, ideally from the checker so editors show it).
  Add this to tasks 1.1, 1.2 and 1.4.
- **Fix:** The rule is stated by what a name is. Types, components and actions are pending too (design 2, task
  1.1), and stay the error they are where no union takes them.
- **Verification:** The requirement, the scenario "A type of the same name", design decisions 1 and 2 and task
  1.1 state the rule by what a name is. On main a component passed as `Row={Circle}` is still
  "[nx-ir-reference] … cannot be used as a value", which is the error that stays. One sentence to tidy when
  the text is next touched: "before a `.` … SHALL stay the error it is" reads as if `Align.end` were an error.
  It means that the name keeps today's meaning there.

### ✅ Verified - RF4 Two more changes break code and are not under BREAKING
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** Verified on main: `<theme.name />` and `<foo.bar />` evaluate to elements of those names,
  and `<template label="Save" />` with `template?: <function … />` evaluates to an element `template`.
  After the change the first and third are errors (decision 5 step 3, "A template that can be empty").
  An optional function-typed prop that shares its name with a declared component or an HTML tag
  (`label?: <function … />: Element` beside `<label>`) resolves to the declaration today and becomes an
  error. The proposal lists only positional calls and same-named update records.
- **Recommendation:** List both under BREAKING in the proposal and in task 9.2's changelog entry. Say
  what a single-name tag is when the value is an optional function and a declaration of that name exists.
- **Fix:** All four are under BREAKING and in task 9.2. An optional function-typed value takes the tag from a
  declaration of that name, as one that can't be empty does today.
- **Verification:** The rule for an optional function beside a declaration of the same name is in
  `function-values` and in design decision 5. The list of breaking changes is not anywhere: `proposal.md` is
  empty in `17421dc4` (RF16), and task 9.2 says "the four breaking changes" without naming them. Restore the
  proposal with all four.
- **Fix:** Restored in the proposal, which a rewrapping script had emptied. Task 9.2 points to its list.
- **Verification:** The proposal (`2e61c718`) lists four entries under BREAKING, and task 9.2 points to that
  list. Each "today" in the two new entries was run on main: `<theme.name />` gives the element
  `<theme.name />`; `<template label="Save" />` with `template?:` gives the element `<template … />`; and an
  optional function-typed parameter `label?` beside a declared `<label … />` draws the declared one. The
  entries agree with `function-values` ("This SHALL hold where a declaration has the same name too") and
  with design decision 5.

### ✅ Verified - RF5 The order for dotted tags leaves cases open
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** Decision 5 and the second paragraph of the `function-values` requirement test "its first
  name is a visible value or `env`".
  1. A value behind an import alias: in `<ui.theme.name />`, `ui` is an alias, not a value, so a field that
     is not a function falls to step 4 and silently becomes an element, which is the bug being fixed.
  2. `<env.Update … />` starts with `env` and names no declaration in the sense of step 2 (the list is
     "import alias, union case, update or state record"). As written it is an error. It is its own
     expression in the HIR, but the spec text should not depend on that.
  3. A parameter `ui` that hides the import alias `ui`: step 1 fails, step 2 then finds the alias's
     component, although "a tag SHALL have the type that the same words have as an expression".
  4. "With a message that gives the type of the value" has no answer when the path doesn't type at all,
     as in `<theme.nope />`.
- **Recommendation:** Say "the longest leading part of the path that names a value", name `env.Update` as
  kept, decide whether a local hides an alias in tags as it does in expressions, and say that an unknown
  member gets the member error. Add a scenario for each.
- **Fix:** The requirement speaks of a leading part that names a value, keeps `env.Update`, gives an unknown member
  its own error, and says that a declaration through an alias wins over a value that isn't a function, as
  for tags of one name. Two scenarios added.
- **Verification:** All four cases are in the requirement and in design decision 5: a leading part that names
  a value, `env.Update` kept, the alias's declaration before a value of the alias's name, and the expression's
  own error for an unknown member. The scenarios "A value behind an import alias" and "A value with the name
  of an alias" cover them.

### ✅ Verified - RF6 "A call on a function-typed value" also describes `double(4)` and `ui.sub(5, 2)`
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** The first requirement of `function-values` says a visible function name "SHALL evaluate to
  a value of that function's type". The modified text rejects "a paren-style call on a function-typed
  value, `Name(a, b)` or `theme.button(a, b)`", and task 4.3 says "reject calls by position of any
  function-typed value". The old text said "binding". A dotted callee is also how a declared function is
  called through an alias (`c.oklch(0.6, 0.2, 250)`, which `source-edits` relies on). The code tells the
  two apart (`function_value_callee` and `declared_function_callee`, `infer.rs:1163-1180`), but the
  requirement doesn't.
- **Recommendation:** Add "other than a call of a declared function by its name or its alias-qualified
  name", with a scenario that `ui.sub(5, 2)` stays accepted and one for a call with no arguments,
  `theme.make()`.
- **Fix:** Carve-out for declared functions called by name, with or without an alias, and a scenario with
  `ui.sub(5, 2)` and `theme.make()`.
- **Verification:** The carve-out and the scenario are there, and task 4.3 matches. On main `(b ?? a)(3)`
  parses and runs, so the `let` hint has a case to apply to.

### ✅ Verified - RF7 A default that names its own or a later field becomes a case, against `component-syntax`
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** `component-syntax` (main spec, lines 224-227) says a default "naming a field materialized
  after it, or naming itself, SHALL be reported as an undefined identifier rather than resolved", and
  `record-construction-validation` has the same for records. Today
  `component <A align: Align = {end} end: Align = start />` and `state { end: Align = {end} }` report
  "Undefined identifier 'end'". Under the new rule no value named `end` is visible in those defaults, so
  both silently become `Align.end`. Neither spec gets a delta.
- **Recommendation:** Decide and write it down. The safer reading: a field of the same declaration counts
  as a value of that name even where it can't be read yet, so the error stays. Otherwise add deltas to
  both specs and a scenario.
- **Fix:** Kept the error: a default's own and later fields count as values. Requirement, scenario, design and task
  1.1.
- **Verification:** The requirement, the scenario, design decision 1 and task 1.1 agree with
  `component-syntax`. On main `component <Bar align: Align = {end} end: Align = start />` reports "Undefined
  identifier 'end'".

### ✅ Verified - RF8 The hint for a value that wins shows a form the file may not be able to write
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `discriminated-unions` delta: "the type error … SHALL show the qualified form of the case",
  and the scenario shows `Align.end` for `align={end}`. Bare cases work "with or without an import of the
  union", so the file may have no name for `Align`. The `editor-language-service` delta already allows for
  that ("where the file can name the union, and otherwise not at all"). For `align={end}` the shorter fix
  is `align=end`, which is always the case.
- **Recommendation:** When the name is the whole braced value, suggest the unbraced form. Otherwise show
  the qualified form only where the file can name the union, and say that an import is needed where it can't.
- **Fix:** Shows `align=end` for a whole value, and the qualified form only where the file can name the union.
- **Verification:** The requirement, the scenario "A variable that doesn't fit" and the message in design
  decision 1 show `align=end` for a whole value and the qualified form only where the file can name the union.

### ✅ Verified - RF9 Editor and viewer rules stop at completion and hover
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** (1) `source-tree` says a `case` node is "a union case, written bare or qualified", and a
  name is another kind. Whether `auto` in `{auto 1fr}` is a case now depends on the checker's result, and
  the viewer's popover and `setValue` both go by the node kind. There is no `source-tree` delta and no
  task but the viewer test in 8.2. (2) The `source-edits` requirement still classifies its target by
  syntax ("a name is a reference…"), and its brace rules differ for names and cases, so `align={end}` set
  to a number keeps or drops its braces depending on a classification the text doesn't give.
  (3) Definition and references on a bare case in braces are not required, though
  `editor-language-service` requires them for the unbraced form. (4) `setValue` refuses a case whose name
  a value has, where writing `Track.min` would work when the file can name the union.
- **Recommendation:** Add a `source-tree` delta (an identifier that the checker read as a case is a `case`
  node), one sentence in `source-edits` that the target's kind comes from it, definition and references
  to the language-service requirement, and tasks for each. Consider the qualified form in place of the refusal.
- **Fix:** `source-tree` delta added; `source-edits` goes by it and writes the qualified form in place of refusing
  where it can; definition and references are required. Tasks 8.1 and 8.2.
- **Verification:** The `source-tree` delta fits the main spec's `case` and `reference` kinds. `source-edits`
  takes the kind from the tree and writes the qualified form in place of refusing. Definition and references
  are required, and tasks 8.1 and 8.2 cover each.

### ✅ Verified - RF10 The handler rule doesn't say which forms are split into results
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `collect_handler_result_items` (`infer.rs:2646`) splits a non-empty list, an `if` with
  `else` and a match, and judges everything else by its type. On main
  `{ <State.Update count=0 /> if count > 9 { <Saved /> } }` fails with "found 'Saved?'", and a `for` body
  is judged as `Saved*`. The delta accepts "an `if` with no `else`, an optional value, a `for`, a branch
  that is `{}`" and wants `if c { count + 1 }` reported "at `count + 1`". It doesn't list `??`, a block, a
  `let` or `provide` body, a list item that may be empty, or a `for` whose body has branches of unrelated
  records.
- **Recommendation:** List the forms the check goes into (the same list as the bare-case walk would be
  easiest to remember) and add scenarios for a `for` and a `??`. Say whether `handler-result-empty` keeps
  its code for the "does nothing" error.
- **Fix:** The requirement lists the forms, those of the bare-case walk plus the bodies already named, with a `for`
  scenario, and keeps the code `handler-result-empty`.
- **Verification:** The forms are listed and match the bare-case walk, the `for` scenario is there, and the
  code is kept. There is no scenario for `??`, but the requirement names it. The runtime scenario can be true:
  `component-action-handlers` says a handler sees the changes made earlier in the same batch, so the second
  tap is empty.

### ✅ Verified - RF11 A program with a handler that may be empty fails on an older runtime only when it is empty
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The proposal says "No change to the IR format". The 0.14 runtimes fail a dispatch whose
  handler returns nothing (`component.rs:574`, `lifecycle.ts:884`). An image from the new compiler loads
  there and fails later, depending on data. `nx-ir-format` has a required-feature list for this kind of
  thing (`function-values-v1`).
- **Recommendation:** Either add a feature name that the builder lists when a handler's type admits zero,
  or state in the design that the mismatch is accepted (AGENTS.md: no backward compatibility yet).
- **Fix:** The design and the proposal say that the mismatch is accepted.
- **Verification:** Design decision 4 states that the mismatch is accepted. The proposal's sentence is not
  there: see RF16.

### ✅ Verified - RF12 Tasks for bare cases name the wrong set of files and reporters
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** (1) `width={if wide { 120 } else { auto }}` is resolved by the walk in
  `infer/implicit.rs` (`read_at_union`), which runs before `resolve_units` when the union has an implicit
  case. Task 1.2 names only `units.rs` and `infer.rs`. (2) `check.rs` infers untyped declarations in a
  loop that can run more than once, and then checks every module again, so "report each name once" needs a
  key (the expression) and not a list that is drained. (3) All callers of the scope check type check
  (`check.rs:312`; `order.rs` only reads `uses`), so "keep reporting them for callers that don't type
  check" in task 1.1 describes nobody.
- **Recommendation:** Add `implicit.rs` to 1.2. Consider the simpler split: the scope walk reports no
  undefined name at all and hands every one to the checker, which reports what is left, so there is one
  reporter and no list of positions to keep in step between two crates.
- **Fix:** `implicit.rs` added, one reporter in the checker, and names kept by expression.
- **Verification:** Task 1.2 names `implicit.rs`, the checker is the only reporter, and names are kept by
  expression. `build_scopes` is called from `check.rs` and `order.rs` only, so no caller loses its errors.

### ✅ Verified - RF13 Statements about today that are not exact
- **Severity:** Low
- **Confidence:** High
- **Evidence:** (1) Proposal item 4: `<env.buttonTemplate … />` does not silently become an element in
  `run` or `codegen`. It fails with "[nx-ir-reference] Declaration 'env.buttonTemplate' cannot be used as
  a value". Only type checking is silent. (2) Proposal item 6: single-file `codegen` labels a warning
  "warning". Only workspace `codegen` prints "error:" for it. Both hide warnings when there is no error.
  (3) Proposal item 2: see RF2 for the message. (4) design.md "Not included … the first item of a list"
  reads as the opposite of the scenario "A list", whose first item is `auto`. It seems to mean the
  negative-number note in `specs/future.md`.
- **Recommendation:** Correct the three sentences and reword or drop the fourth.
- **Fix:** All four sentences corrected.
- **Verification:** The fourth sentence, in the design, is fixed. The other three were in the proposal, which
  is empty in `17421dc4` (RF16), so their corrections can't be seen. Restore the proposal with them.
- **Fix:** Restored in the proposal, with RF16.
- **Verification:** The three sentences are in the proposal, and each was run on main. Item 2: `else if` in a
  function body gives "Invalid function definition", and among properties "Invalid element syntax" plus the
  "supplied more than once" error. Item 4: `<theme.button label="Save" />` evaluates to an element of that
  name, as `<template … />` does with `template?:`, and `<env.buttonTemplate … />` fails in `run` with
  "[nx-ir-reference] … cannot be used as a value". "Fails late" is the exact word: `codegen --target nx-ir`
  writes the tag into the image as an element without a message, for a file and for a directory, so the
  error comes only when the image runs. (The first evidence above said that `codegen` fails too. That holds
  for the TypeScript target only, with its own message.) Item 6: with a warning alone, `run`, `codegen FILE`
  and `codegen DIR` print nothing and exit 0. With an error beside it the first two label it "warning", and
  the directory form labels it "error:".

### ✅ Verified - RF14 The command-line requirement leaves three things open
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** "Each diagnostic of the program they analyze" includes warnings in imported libraries,
  which the author of the file can't fix (PortableUI's `unused-inherited-prop` warnings would show in
  every app that imports it). Workspace `codegen` prints in a second format (`error: …` then `--> file`),
  and source codegen has its own `Warning:` lines (`main.rs:670`). The requirement about `run` sits in
  `cli-code-generation`.
- **Recommendation:** Say whether library warnings are shown, and that both commands use one format.
  A test for workspace `codegen` with a warning only belongs in task 6.1.
- **Fix:** Warnings of imported libraries are left out, and both commands use one format; task 6.1 has the
  workspace test. One requirement for both commands stays in `cli-code-generation`, rather than the same
  text in two specs.
- **Verification:** The requirement and design decision 7 leave out warnings of imported libraries and ask for
  one format, and task 6.1 has the workspace test.

### ✅ Verified - RF15 Task 7.1 doesn't name the inline bundle
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `provide env with { radius=<design.RadiusScale.Update md=8 /> }` reads its field list as
  the fields of an `env.Update` (`infer/with.rs:158`). The requirement and task 7.1 speak of
  `<env.Update … />` only. `update_patches_record` (`infer.rs:5113`) already compares an update record
  with a record by declaration and can be reused.
- **Recommendation:** Add the inline form and a `with` step to the scenarios and to 7.1, and point 7.1 at
  the existing helper.
- **Fix:** Added to the scenario and to task 7.1, with the helper.
- **Verification:** The scenario names `provide env with { … }` and `brand with { … }`, and task 7.1 names
  both and `update_patches_record`.

## New Findings Discovered During 2026-12-27 05:53 Verification

### ✅ Verified - RF16 The fix commit emptied `proposal.md`
- **Severity:** High
- **Confidence:** High
- **Evidence:** `proposal.md` is one byte, a line break, in the working tree and in `17421dc4`
  ("Fix the spec review's findings RF1 to RF15"), which removed all 56 lines. `e55cd54d` has the full text
  (3,377 bytes). The Fix notes of RF1, RF4, RF11 and RF13 name edits to the proposal, and none of them exists.
  Nothing else in the change holds what the proposal held: why the change is made, the seven items, the list
  of breaking changes that task 9.2 points to ("the four breaking changes"), the capability list, which now
  also needs `source-tree`, and the impact. A change without a proposal should also fail `openspec validate`
  (not run: the CLI is not installed here).
- **Recommendation:** Restore the text of `e55cd54d` and apply the edits that the Fix notes describe: `==`
  and `!=` in item 1 (RF1); four entries under BREAKING (RF4); the accepted runtime mismatch (RF11); the
  corrected sentences of items 2, 4 and 6 (RF13), with "`crates/nx-syntax` (the error only)" changed, since
  the grammar now changes too (RF2); and `source-tree` under Modified Capabilities (RF9).
- **Fix:** Restored from `e55cd54d` with the edits listed here. The question about libraries is answered in design 7 and task 10.1.
- **Verification:** `proposal.md` is back in `2e61c718` (61 lines). Against `e55cd54d` it differs only by the
  edits asked for: `size == small` in item 1, the second message in item 2, the corrected items 4 and 6, four
  entries under BREAKING, `source-tree` under Modified Capabilities, the grammar under Impact, and the older
  runtime. Its capability list names all eleven delta folders, and nothing in it contradicts the design, the
  deltas or the tasks. The same commit also fixes the sentence noted under RF3 (a name before a `.` keeps its
  meaning) and makes design decision 7 and task 10.1 say that a library's warnings show when its own
  directory is compiled. Item 1 writes `GridLength.auto` where the deltas' example union is `Track`. That is
  only an example name.

## Questions
- Consequences of "a visible value wins" that the design doesn't spell out, for the owner to know (not a
  request to change it):
  - Inherited props and every export of a plain import are visible values. Adding a prop to a base
    component such as `UIElement`, or an export to a library, turns `{thatName}` into a type error in every
    derived component and importing file, or into the value without a message where its type fits the
    place.
  - In `if a is { end => end }` the first `end` is the case (a binding there is an error today) and the
    second is the binding. Unbraced values and patterns prefer the case, braces prefer the value.
- Decision 6: a caller's `<MyPopup transition=slide />` now has no effect and no warning anywhere. Is that
  the intent, or should the component be able to say that it fixes the prop?
- `let a = { end }` and an untyped function result stay "undefined". A suffix in the same place asks for
  a type annotation. Should the name's message do the same when a union with that case is visible?
- From the verification (not tried on the CLI): does a directory that a file imports by path, `import "./ui"`,
  count as "a library that the program imports" for `run FILE` and `codegen FILE`? If it does, its warnings
  are never printed, and task 10.1's "compiles without warnings" only means something when PortableUI's NX
  is compiled as the workspace. **Answered** in `2e61c718`: design decision 7 says that `codegen` on the
  library's own directory shows them, and task 10.1 compiles PortableUI as a workspace.

## Summary
- 16 findings: 2 High, 7 Medium, 7 Low, all fixed and verified. None asks to reverse a settled decision.
- The claims about main were run and hold, except those in RF1 and RF13. Positional calls through a field do
  swap arguments (`-3`), an optional template does become an element even inside `if template? { … }`, the
  alias form of a bundle field is refused, and a same-named update record is accepted.
- Most important before implementation were: RF1 (the rule and its scenario disagree), RF2 and RF3 (the tasks
  as written can't meet the scenarios), and RF4 to RF7 (rules an implementer would have to guess).

## Verification 2026-12-27 05:53
- Verified: 13 (RF1, RF2, RF3, RF5, RF6, RF7, RF8, RF9, RF10, RF11, RF12, RF14, RF15).
- Reopened: 2 (RF4, RF13). Both wait only for the proposal's text.
- New: 1 (RF16, High). The deltas, the design and the tasks agree with each other and with `openspec/specs`.
  The one thing in the way of implementation is the empty proposal.
- Not done: `openspec validate --strict` (the CLI is not installed here), builds and test suites.

## Verification 2026-12-27 05:56
- Verified: 3 (RF4, RF13, RF16). All 16 findings are now verified. None is open, and there is no new one.
- The restored proposal was read in full against the design, the eleven deltas and the tasks, and its
  statements about today were run with `target/release/nxlang` (main, `c95a2edf`).
- Not done: `openspec validate --strict` (the CLI is not installed here), builds and test suites.

## New Findings Discovered During 2026-12-27 07:20 Review of the Implementation

**Reviewed code:** `git diff c95a2edf...HEAD` (head `242091f5`), without the generated files: the grammar and
`validation.rs` in `crates/nx-syntax`, `scope.rs`, `lower.rs` and `components.rs` in `crates/nx-hir`,
`infer.rs`, `infer/{bare_cases,implicit,spread,units}.rs`, `check.rs` and `ty.rs` in `crates/nx-types`,
`crates/nx-codegen/src/builder.rs`, `crates/nx-program/src/artifacts.rs`, both runtimes' handler code,
`crates/nx-cli/src/main.rs`, `bare_names.rs`, `value_tags.rs`, `source_edit.rs` and `source_tree.rs` in
`crates/nx-language-service`, the new tests, the conformance programs `handlers` and `template-tags`, and the
docs.

**How it was checked:**
- Over 100 small programs, valid and invalid, run with `target/release/nxlang` (`run`, and `codegen` to
  JavaScript, TypeScript and NX IR, for a file and for a workspace), and the same ones with a CLI built from
  `c95a2edf` in a temporary worktree, to tell what is new.
- All 288 `.nx` files of the repository at `c95a2edf`, run with both CLIs. The output differs for 8 files, and
  only in the order of the errors, which is now by position.
- The language service through a scratch program outside the repository: diagnostics, completion and hover for
  bare cases and for tags that are values.
- Tests run and passing: `nx-types` (`bare_cases`, `value_tags`, `property_spread`, `update_records`,
  `component_type_parameters`, `type_checker_tests`), `nx-syntax` (`else_if`), `nx-language-service`
  (`bare_names`, `value_tags`), and the TypeScript runtime's `corpus.test.mjs` and `session-scripts.test.mjs`
  (212 of 212 scripts).

**Not done:** `openspec validate --strict` (the CLI is not installed here), the whole workspace's tests, the
Rust conformance and parity tests, the .NET and wasm bindings, the viewer's tests, and task 10.1 (PortableUI is
not in this checkout).

**What held:** every scenario of the eleven deltas that I ran behaves as written. No panic, no lost or doubled
"undefined identifier" (compared with `c95a2edf` in some 40 kinds of place), no name that changed its meaning,
and no difference between the two runtimes in the corpus. The findings below are at the edges.

### ✅ Verified - RF17 A call whose callee is neither a name nor a path is a fifth breaking change, and the message's advice can't be followed
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** This runs on `c95a2edf` and prints `8`:
  ```nx
  type Fn = <function n: int />: int
  let double(n: int): int = { n * 2 }
  let pick(flag: boolean): Fn = { double }
  let root() = { pick(true)(4) }
  ```
  On this branch it is `positional-call-of-function-value`: "This is a function-typed value, so its
  arguments bind by name; name it with a `let` and call that as an element, as in <draw n=... />". So is
  `(if yes { double } else { triple })(4)`. The `function-values` delta asks for this ("or on any other
  function-typed value"), but the proposal's BREAKING list and `src/vscode/CHANGELOG.md` name only a function
  "read from a field or from `env`", so this one is not announced.

  The advice is the second problem. NX has no local `let` (`let f(a: int) = { let b = a b }` is a syntax
  error), and a top-level `let` can't see `flag`. The same holds for `tag-may-be-empty`
  (`infer.rs:4702`): "give it a fallback with `??` in a `let`" is shown for a prop, `template?: ButtonTemplate`,
  which no `let` can read. What does work is a function with a function-typed parameter,
  `let call(f: Fn, n: int): int = <f n={n} />` and `call(pick(true), 4)` (prints `8`), and for the prop a
  default, as design decision 5 says.
- **Recommendation:** Add the case to the BREAKING list and the changelog ("a call on the result of an
  expression, `pick(true)(4)`"). Change both messages, and the two sentences of the delta that ask for "a
  `let`", to advice that works where the value depends on a parameter or a prop: pass it to a function-typed
  parameter and call that as a tag, and for a prop that may be empty a test or a default.
- **Fix:** The proposal's BREAKING list and the changelog name a call on the result of an expression. The message now says to pass the function to a function that has a parameter of its type and to call that as a tag; the one for a tag that may be empty suggests only the test. The `function-values` delta says the same, and the functions page explains it.
- **Verification:** Both messages now give advice that works: for `pick(true)(4)` and `(if yes { double } else { triple })(4)` the message says to pass the value to a function with a parameter of its type, and `let call(draw: Fn, n: int): int = <draw n={n} />` with `call(pick(true), 4)` prints `8`; `tag-may-be-empty` suggests only the test, and `if template? { <template … /> }` is accepted for a prop. The proposal's BREAKING list, the changelog, the `function-values` delta and the functions page say the same, and the page's example checks. No "a `let`" advice is left in the code, the deltas or the docs.

### ✅ Verified - RF18 Four scenarios with an import alias, and the rule about libraries' warnings, have no test
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `crates/nx-types/tests/value_tags.rs` checks one file at a time, and no test in the repository
  holds `<ui.theme.name />` or a tag behind an alias. So nothing tests the `function-values` scenarios "A
  value behind an import alias", "A value with the name of an alias" and "An import alias", nor that
  `ui.sub(5, 2)` stays a call by position ("A field called by position", second part). Run by hand as a
  workspace (`import "./ui.nx" as ui`), all four behave as written.

  `ProgramArtifact::source_diagnostics` (`crates/nx-program/src/artifacts.rs:204`) has no test either, and the
  two CLI tests have no library. So "Warnings in a library that the program imports … SHALL NOT be printed"
  is untested. I could not try it by hand: the CLI loads only the standard libraries, which have no warnings.
- **Recommendation:** Add the alias cases to the two-module tests in `crates/nx-api/tests/codegen`, beside
  `bare_case_tests.rs`. Add a unit test of `source_diagnostics` with a loaded library that has a warning and
  an error: the warning is left out and the error is kept.
- **Fix:** `crates/nx-api/tests/codegen/value_tag_alias_tests.rs` tests the alias scenarios and `ui.sub(5, 2)` in two modules. `a_librarys_warnings_are_not_for_the_author_of_the_program` in `nx-program` tests `source_diagnostics` with a loaded library that has a warning. A library with an error is never retained, so there is none for an error.
- **Verification:** `value_tag_alias_tests.rs` covers the four alias scenarios in two modules, and `a_librarys_warnings_are_not_for_the_author_of_the_program` covers `source_diagnostics` (2 diagnostics in all, 1 shown, the program's own). Both run and pass (`cargo test -p nx-api --test codegen_parity value_tag_alias`, `cargo test -p nx-program a_librarys_warnings`). That a library with an error can't be loaded, so only the warning half can be tested, is accepted.

### ✅ Verified - RF19 A `}` in a string or a comment earlier in the file turns off the completion of cases
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `bare_names.rs:43` decides that the cursor is inside braces by counting every `{` and `}`
  before it in the source text. With
  ```nx
  type Align = start | end
  external component <Box align?: Align />
  let s = "}"
  let a(on: boolean) = <Box align={⟨cursor⟩} />
  ```
  completion offers no `start`, no `end` and no `on`, only the general items. Without the `let s` line it
  offers all three. A `}` in a comment or in an element's text does the same, and a `{` there does the
  opposite.
- **Recommendation:** Ask the syntax tree whether the position is inside a braced expression, as
  `positions::in_prose` is asked two lines below, instead of counting characters.
- **Fix:** `positions::in_braces` counts the brace tokens of the syntax tree, so those in strings, comments and text no longer count. Test: `braces_in_strings_comments_and_text_open_and_close_nothing`.
- **Verification:** Tried through the language service with 36 cursor places, each also against the code before the fix. A `}` in a string (with non-ASCII text too), in a line or block comment, in raw text and in an element's text no longer turns the cases off, and a `{` in a comment doesn't turn them on at an unbraced place. No place got worse. `cargo test -p nx-language-service bare_names` passes (5 tests).

### ✅ Verified - RF20 Texts that still say a handler's list must not be empty
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `onTapped={ if yes { count + 1 } }` is reported as "Action handler must return an action, an
  update record, or a non-empty list of those; found 'int'" (`infer.rs:2761`), in a handler whose list may
  now be empty. The doc comments of the two functions that the change edits say the same: "The result is
  one record or a non-empty list of them" (`runtime/typescript/src/lifecycle.ts:845`,
  `crates/nx-ir-runtime/src/component.rs:493`).
- **Recommendation:** Drop "non-empty" in the three places.
- **Fix:** "non-empty" is gone from the message and both comments.
- **Verification:** "non-empty" is gone from the message in `infer.rs` and from both doc comments, and no test or doc holds the old text.

### ✅ Verified - RF21 The closing tag of a dotted tag is compared by its first name only
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Not new: `c95a2edf` does the same. It matters more now that `<theme.frame>…</theme.frame>` is
  a documented form with content.
  ```nx
  type Element = { text: string }
  type T = { frame: <function content kids?: object+ />: Element }
  let <F content kids?: object+ />: Element = <Element text="f" />
  let a(t: T) = <t.frame>x</t.other>
  let root() = { a(<T frame={F} />) }
  ```
  is accepted and runs. `</u.frame>` is reported, as "closing tag 'u' does not match opening tag 't'", with
  the note "Expected closing tag '</t>>'": only the first name is compared (`extract_tag_name`, used by
  `validate_element_tags`, `crates/nx-syntax/src/validation.rs:1816`), and the note has a `>` too many.
- **Recommendation:** Compare the whole dotted names and fix the note. It can be its own small change if this
  one should stay as it is.
- **Fix:** The whole dotted names are compared, and the note is `</t>`. This is announced in the changelog as breaking. Test: `a_closing_tag_repeats_the_whole_dotted_name`.
- **Verification:** `<t.frame>x</t.other>`, `</t>`, `</u.frame>`, `<ui.Text:>…</ui.Txt>`, a raw text element and `<User.Update>…</User>` are all reported with both whole names, and the note reads `</t.frame>`. Matching tags, also with spaces around the dot, are accepted. Of the repository's 289 `.nx` files, only the fixture for mismatched tags and `src/vscode/samples/survey.nx`, which did not parse before either, report a mismatch. `a_closing_tag_repeats_the_whole_dotted_name` passes. Two things are left: RF23 and RF24.

### ✅ Verified - RF22 The warning for content that the body replaces tells the author to add the `...props` that is there
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:**
  ```nx
  abstract external component <UI opacity?: float64 content child?: object />
  external component <Popup extends UI />
  external component <Header />
  component <B extends UI /> = { <Popup ...props><Header /></Popup> }
  ```
  gives "'B' accepts `child` from 'UI', but the value goes nowhere: pass it on with `...props` on an
  element that takes it, or read it". The body does have `...props` on such an element. The reason, that the
  element's own content replaces `child`, is not said, so the author has nothing to act on. The delta asks
  for a warning that "suggests `...props`", which fits the other cases and not this one.
- **Recommendation:** When each named prop is a content prop that a body replaces, say so: "…but the content
  of `<Popup>` replaces it; put `{child}` in that content, or don't take content".
- **Fix:** Where the only unused prop is one that a body replaces after `...props`, the warning says that the content of `<Popup>` replaces it and to put `{child}` in it. The delta says so too, and the test checks it.
- **Verification:** The example now gets "…the content of `<Popup>` replaces it; put `{child}` in that content", also for text content and through an import alias (`<ui.Popup>`), and `<Popup ...props>{child}</Popup>` gives no warning. No warning appears where another `...props` without content passes `child` on. The delta and the test say the same; `cargo test -p nx-types --test property_spread` passes (26 tests). One case next to it is RF25.

### Questions from this review
- `r.o ?? end`, with `o?: Align`, is "Undefined identifier 'end'" where the place expects no type, as in an
  untyped `let` or an item of a list of results. Only the place's type reaches the name, never the other
  operand, and the same holds for `if c { end } else { side() }`. `==` does use the other side. Is that the
  line you want? The delta says so ("both sides of `??`" get the expected type), so this is not a finding.
- A completion in braces checks the workspace a second time, with a made-up name at the cursor, whenever the
  word being typed is not already a name that failed as a case (`bare_names.rs`, `with_source`). On
  `settings-screen.nx` that was no slower than other completions in a debug build. It may be worth a
  measurement on PortableUI's workspace.

### Summary of this review
- 6 findings: 0 High, 1 Medium, 5 Low. All are open.
- RF17 is the one to settle before the release: one more kind of call breaks than the changelog says, and
  the two new messages point to a `let` that NX can't write there.
- RF21 is older than this change. RF18 to RF20 and RF22 are small and local.

## Verification 2026-12-27 07:25

- RF17 to RF22: all six are verified against `99e8b5d8`, by reading the commit and by running the cases in each
  finding's note with `target/release/nxlang`, the language service (a scratch program outside the repository,
  also built against the code before the fix) and the tests that the commit adds or changes.
- Not done: `openspec validate --strict`, the whole workspace's tests, the viewer's tests.

## New Findings Discovered During 2026-12-27 07:25 Verification

### ✅ Verified - RF23 A comment inside a dotted tag name makes matching tags a mismatch
- **Severity:** Low
- **Confidence:** High
- **Evidence:** From the fix for RF21. `extract_tag_name` (`crates/nx-syntax/src/validation.rs:1872`) splits
  the name's source text at the dots, so a comment between the parts becomes part of the name:
  ```nx
  let a(t: T) = <t /* c */ .frame>x</t.frame>
  ```
  is "Element closing tag 't.frame' does not match opening tag 't /* c */.frame'", with the note "Expected
  closing tag '</t /* c */.frame>'". A `//` comment after the dot in the closing tag does the same. Both were
  accepted before the fix, which compared the first name only.
- **Recommendation:** Join the texts of the name's identifier children instead of splitting its text, and add
  the case to `a_closing_tag_repeats_the_whole_dotted_name`.
- **Fix:** The name is joined from its identifiers, so comments and spaces between them don't count. The test has such a tag.
- **Verification:** `extract_tag_name` now joins the name's children, which leave comments out. In a scratch
  program built against `391205e4`, `<t /* c */ .frame>x</t.frame>`, `</t. // c⏎ frame>`, `<ui . Card>` and
  `</a /* 1 */ . /* 2 */ b . c>` give no `tag-mismatch`, and `</t /* frame */ .other>`, `</ui.card>`, `</ui.my>`
  for `<ui.my-card>`, `</a.b>` for `<a.b.c>` and `</Box>` for `<Card>` still do, each with the whole names.
  `a_closing_tag_repeats_the_whole_dotted_name` has the comment case and passes.

### ✅ Verified - RF24 The stricter closing tag is in the changelog only
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `src/vscode/CHANGELOG.md` announces "A closing tag has to repeat the whole dotted name" as
  breaking. The proposal's BREAKING list still has four entries without it, no delta holds the rule, and the
  only requirement on the subject, "A closing tag is still matched against its opening tag" in
  `openspec/specs/content-properties/spec.md`, does not say what is compared. So after the archive no spec
  says that `<ui.Card>…</ui.Box>` is an error, and whatever is written from the proposal (the PR's text, the
  release notes) will miss this break.
- **Recommendation:** Add the entry to the proposal's BREAKING list, and a sentence with a scenario
  (`<theme.frame>…</theme.other>` is rejected, and the message names both whole names) to a delta, such as
  `function-values`, where dotted tags with content are specified.
- **Fix:** The proposal's BREAKING list has it, and a new `content-properties` delta requires it.
- **Verification:** The proposal's BREAKING list has the entry and lists `content-properties` among the changed
  capabilities. The new delta's requirement and its three scenarios match the code: the scratch program gives
  the mismatch with "Expected closing tag '</theme.frame>'" for `</theme.other>`, the mismatch for `</ui>`, and
  nothing for the same name. Main `content-properties` has no requirement of that name, so ADDED is right.
  The delta's form was read by eye; the `openspec` CLI is not installed here.

### ✅ Verified - RF25 With a second unused prop, the warning still says to add the `...props` that is there
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The new wording of RF22 is used only when the replaced content prop is the one unused prop.
  ```nx
  abstract external component <UI opacity?: float64 tip?: string content child?: object />
  external component <Plain opacity?: float64 content child?: object />
  external component <Header />
  component <B extends UI /> = { <Plain ...props><Header /></Plain> }
  ```
  gives "'B' accepts `tip` and `child` from 'UI', but the values go nowhere: pass them on with `...props` on
  an element that takes them, or read them". That is right for `tip` and, as in RF22, wrong for `child`. The
  delta allows it ("where the only one is a content prop"), so this is the delta's line as much as the code's.
- **Recommendation:** Say it per prop: keep the general sentence for the props that no element takes, and add
  "the content of `<Plain>` replaces `child`; put `{child}` in that content" for each replaced one. Or accept
  it: the author gets the right message after fixing `tip`.
- **Fix:** The warning for several props ends with "; the content of `<Plain>` replaces `child`". The delta says so and the test checks it.
- **Verification:** The finding's program now gives "'B' accepts `tip` and `child` from 'UI', but the values go
  nowhere: pass them on with `...props` on an element that takes them, or read them; the content of `<Plain>`
  replaces `child`". Also tried: four unused props (one clause, for `child` only), `{child}` in the content (no
  clause), a second element that takes `child` from `...props` (no `child` in the warning), a component with
  no `...props` (no clause), and the single-prop wording of RF22 (unchanged). The delta's new sentence says
  the same, and the added assertion passes. The general sentence still covers `child` before the clause
  corrects it, which is good enough.

## Verification 2026-12-27 07:30

- RF23 to RF25: all three are verified against `391205e4`, by reading the commit, by running the two tests it
  changes (`a_closing_tag_repeats_the_whole_dotted_name` in nx-syntax, `an_inherited_content_prop_that_the_body_replaces_is_a_warning`
  in nx-types) and by running the cases in each note with a scratch program outside the repository, built
  against the current code.
- No new findings.
- Not done: `openspec validate --strict` (the CLI is not installed here), the whole workspace's tests.
