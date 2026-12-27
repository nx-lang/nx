# Review: fix-portableui-gaps

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the ten spec deltas under `specs/`
(cli-code-generation, component-action-handlers, conditional-result-types, discriminated-unions,
editor-language-service, environment-values, function-values, property-spread, source-edits,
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

### 🟡 Fixed - RF1 The reason for leaving out `size == small` is false, and the requirement contradicts its own scenario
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

### 🟡 Fixed - RF2 "One error for `else if` and no other" can't come from `validation.rs` alone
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

### 🟡 Fixed - RF3 A name that is a type, a component or an action is not "a name that nothing declares"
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

### 🟡 Fixed - RF4 Two more changes break code and are not under BREAKING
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

### 🟡 Fixed - RF5 The order for dotted tags leaves cases open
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

### 🟡 Fixed - RF6 "A call on a function-typed value" also describes `double(4)` and `ui.sub(5, 2)`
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

### 🟡 Fixed - RF7 A default that names its own or a later field becomes a case, against `component-syntax`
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

### 🟡 Fixed - RF8 The hint for a value that wins shows a form the file may not be able to write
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

### 🟡 Fixed - RF9 Editor and viewer rules stop at completion and hover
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

### 🟡 Fixed - RF10 The handler rule doesn't say which forms are split into results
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

### 🟡 Fixed - RF11 A program with a handler that may be empty fails on an older runtime only when it is empty
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The proposal says "No change to the IR format". The 0.14 runtimes fail a dispatch whose
  handler returns nothing (`component.rs:574`, `lifecycle.ts:884`). An image from the new compiler loads
  there and fails later, depending on data. `nx-ir-format` has a required-feature list for this kind of
  thing (`function-values-v1`).
- **Recommendation:** Either add a feature name that the builder lists when a handler's type admits zero,
  or state in the design that the mismatch is accepted (AGENTS.md: no backward compatibility yet).
- **Fix:** The design and the proposal say that the mismatch is accepted.

### 🟡 Fixed - RF12 Tasks for bare cases name the wrong set of files and reporters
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

### 🟡 Fixed - RF13 Statements about today that are not exact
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

### 🟡 Fixed - RF14 The command-line requirement leaves three things open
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

### 🟡 Fixed - RF15 Task 7.1 doesn't name the inline bundle
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `provide env with { radius=<design.RadiusScale.Update md=8 /> }` reads its field list as
  the fields of an `env.Update` (`infer/with.rs:158`). The requirement and task 7.1 speak of
  `<env.Update … />` only. `update_patches_record` (`infer.rs:5113`) already compares an update record
  with a record by declaration and can be reused.
- **Recommendation:** Add the inline form and a `with` step to the scenarios and to 7.1, and point 7.1 at
  the existing helper.
- **Fix:** Added to the scenario and to task 7.1, with the helper.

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

## Summary
- 15 findings: 1 High, 7 Medium, 7 Low. None asks to reverse a settled decision.
- The claims about main were run and hold, except those in RF1 and RF13. Positional calls through a field do
  swap arguments (`-3`), an optional template does become an element even inside `if template? { … }`, the
  alias form of a bundle field is refused, and a same-named update record is accepted.
- Most important before implementation: RF1 (the rule and its scenario disagree), RF2 and RF3 (the tasks
  as written can't meet the scenarios), and RF4 to RF7 (rules an implementer would have to guess).
