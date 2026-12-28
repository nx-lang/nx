# Review: add-positional-records (proposal)

Reviewed: proposal.md, design.md, tasks.md and the 15 delta specs, against the main specs in
`openspec/specs` and the code on `claude/project-thread-s3l6xs`. No implementation exists, so every
finding is about the documents. Claims about today were run with `target/release/nxlang run`.

Checked and found right: the three "today" claims in design Context (`(10, 20)` is a syntax error,
`Point(10, 20)` reports `record-construction-requires-element`, `Transform.rotate(45)` reports
"requires element-style payload construction"); a paren-style function takes `content` and a
default that reads an earlier parameter, and so does a record field today; `i * 25` widens at a
`float64` field; 204 `.nx` files lie outside `crates/nx-syntax`; every MODIFIED requirement keeps
all of its main-spec text and scenarios (compared sentence by sentence).

Counts: High 0, Medium 7, Low 13.

## Medium

### RF1. A record's name and a case's name in call position: two rules that disagree
- **Where:** `specs/positional-records` "A positional type is constructed by name" and
  `specs/discriminated-unions` "A positional case is constructed by its own name where its union is expected".
- **Problem:** the first says `Name(…)` in braces constructs the positional record `Name`
  "whatever the place expects", and only "a visible value or function" wins over it. The second
  says "A type, a component or an action of the name SHALL NOT win over a case of the expected
  union". With `type Circle = (r: float64)` visible and `type Shape = Circle(r: float64) | Square(s: float64)`
  expected, `shape={Circle(5)}` is the record by one rule and the case by the other. The main spec
  already decides the bare-name form for the case (`discriminated-unions`, scenario "A type of the
  same name": `shape={Circle}` is `Shape.Circle`). In code the record check runs first
  (`infer.rs`, `ast::Expr::Call`, before the callee is inferred), so an implementer following the
  code gets the record.
- **Fix:** pick one and say it in both requirements. Following the bare-name rule: "where a union
  is expected and has a positional case of the name, the case wins over a type; `Circle(5)` is the
  record everywhere else". Add the scenario.

### RF2. A visible value that can't be called hides the case, and the hint isn't required there
- **Where:** `specs/discriminated-unions` "A positional case is constructed by its own name…", second paragraph; design decision 3.
- **Problem:** "a visible value of the name SHALL win, whatever its type is", and the hint is owed
  "where the value that wins gives a result that doesn't fit the place". A value that is not a
  function gives no result. Today, with `let rotate: float64 = 3`, `t={rotate(45)}` reports only
  "Cannot call non-function type float64" (run). A component with a prop `scale`, `rotate` or
  `opacity` is common, so `transform={scale(2)}` in its body will hit this. The same holds for a
  function-typed value (`function-values`: a paren call on it is rejected showing the element
  form) and for the four intrinsics `apply`, `merge`, `diff`, `changed`, which `infer.rs`
  resolves before anything in scope, so a case of those names can never be written `merge(…)` in braces.
- **Fix:** require the hint on every error of a call whose callee has the name of a positional
  case of the expected union: not callable, a function-typed value, an intrinsic, wrong argument
  count, wrong result. Add a scenario with a prop. Consider whether, in call position, only a
  callable value should win; if not, say so in decision 3.

### RF3. `{at ?? (0, 0)}` is accepted in a scenario, but the rule it cites rejects it without a site
- **Where:** `specs/positional-records` "Where one record is expected…", scenario "A result, an argument, a default and a fallback".
- **Problem:** the requirement gives `(…)` its type "through every form by which it gives one to a
  suffixed literal". For `??` that is the site's type reaching both sides, not one side typing the
  other: today `let a = { d ?? 1s }` with `d: Duration?` reports "Nothing here says what `s`
  means", and `{ al ?? end }` with `al: Align?` reports "Undefined identifier 'end'" (both run).
  The scenario gives `{at ?? (0, 0)}` no site, so by the rule it is an error, and by the scenario it
  is accepted. An implementer either adds left-to-right typing for `??` (new, and then `1s` and
  `end` should get it too) or fails the scenario.
- **Fix:** give the scenario a site (`let q: Point = {at ?? (0, 0)}`) and add the error case
  without one; or decide that the left side of `??` types the right for all three pending kinds
  and modify `unit-literals` and `discriminated-unions` to match.

### RF4. `==` beside a union with an implicit case: the change and `implicit-union-cases` disagree
- **Where:** `specs/positional-records` "Where one record is expected…" (first two paragraphs); `specs/implicit-union-cases` delta.
- **Problem:** the values get their type from "the other side of `==` and `!=`", and "where the
  item type is a union with an implicit case, the values SHALL be read at that case's field". So
  `{place == (10, 20)}` with `Place = | implicit at(point: Point) | center` compares with
  `Place.at`. The main requirement "Operators and patterns don't read a plain value as a case"
  says an operand is never read as an implicit case because of the operand beside it
  (`{width == 120}` is an error that names `Length.px`), and it is not modified.
- **Fix:** say in the delta that beside `==`/`!=` the implicit case is not used, with the error
  naming the case as the main spec does for `120`, and add the scenario. Or modify the main
  requirement if the comparison is wanted.

### RF5. "The first property that the construction leaves out" can be a base's field
- **Where:** `specs/source-edits` "A construction by position is edited in place"; `specs/viewer` second paragraph; `specs/source-tree`.
- **Problem:** `source-tree` lists a record's properties "in declaration order, inherited ones
  first". For `type Tag extends Base = (label: string, size?: int)` with `note?` in `Base`,
  `Tag("New")` leaves out `note` first, so `addProperty note` is "the first one that the
  construction leaves out" and would be written as `Tag("New", "x")`, which sets `size`.
  `positional-records` says a base's fields are not positions, but neither edit spec repeats it,
  and the declaration table only says "whether it is positional". The main `addProperty` rule
  also refuses "a content property", while a positional `content` field is an ordinary position;
  the delta doesn't say which holds.
- **Fix:** word both specs by position: "the next position, that is the first of the type's own
  fields not written". Say that a base's field is refused (`invalidValue`) and listed but not
  offered in Visual, and that a content field is added like any other position. Have the
  declaration table mark which properties are positions, or say that they are the entry's own.

### RF6. A signed number inside braces contradicts a `source-edits` requirement that isn't modified
- **Where:** `specs/source-edits` delta, first paragraph ("except that a signed number SHALL be written in both").
- **Problem:** main "A value is set in the spelling its place takes" says "A signed number SHALL be
  written only where the grammar takes one, an unbraced attribute value or `let` value" and
  "Everywhere else in a sequence item or inside braces … SHALL refuse the value as
  `invalidValue`". The delta's scenario writes `at={(-5, 20)}`. The exception is sound (a value of
  `(…)` is not a list item), but it lives in an ADDED requirement while the sentence it overrides
  stays as it is.
- **Fix:** MODIFY "A value is set in the spelling its place takes" to add "or a value of a
  construction by position" to the places that take a signed number, and drop the exception from
  the added requirement.

### RF7. Diagnostics for a positional case's bare name still have to show the element form
- **Where:** main `discriminated-unions` "Payloadless union cases support contextual construction" and "A bare name inside braces is a case…"; main `unbraced-literal-forms` scenario "Payload union case cannot be used as a bare name". None is modified.
- **Problem:** all three require that a bare name of a case with fields is rejected with the
  element constructor (`<LoadState.failed ... />`); today's messages do that (run:
  "the case 'Transform.rotate' has fields, so write `<Transform.rotate ... />`"). For a positional
  case the useful answer is `rotate(…)`, and for `translate`, whose fields all have defaults,
  `translate()`. The change's own error list covers only `(…)` at a union.
- **Fix:** modify those requirements: for a positional case the message shows `name(…)`, unbraced
  or in braces as the place is. Add `transform=rotate` and `transform={translate}` scenarios.

## Low

### RF8. An example declares a required field after one with a default
- **Where:** `specs/editor-syntax-highlighting`, scenario "A declaration".
- **Problem:** `export type Step = (state: State = idle, seconds: float64)` breaks the change's own
  rule ("A required field after an omissible one": `y` SHALL be rejected).
- **Fix:** `(state: State, seconds: float64 = 1)`, or move the default to the last field.

### RF9. The companions of a positional record are not placed on either side
- **Where:** `specs/positional-records` "The form of a construction leaves no trace"; `specs/source-analysis-pipeline` delta.
- **Problem:** `.Update`, `.Props` and `.Property` "SHALL be for a positional type what they are
  for one declared with braces", which says nothing about calling them. Today
  `{Point.Update(1)}` reports `record-construction-requires-element` (run). The modified rule
  covers "a named record declared with braces"; `Point.Update` is declared with neither. Same for
  `(1, 2)` at a `Point.Update` site.
- **Fix:** state that companions are never positional: `Point.Update(…)` keeps the diagnostic, and
  `(…)` at a companion's site gets the "record in braces" message.

### RF10. A positional record's name as a function value
- **Where:** `specs/positional-records`; `function-values` is not mentioned.
- **Problem:** `Point(1, 2)` looks like a call, so `make={Point}` at a
  `<function x: float64 y: float64 />: Point` site is the next thing an author tries. Today a
  record name is no value ("Declaration 'Point' cannot be used as a value", run). The change is silent.
- **Fix:** one sentence and a scenario: the name is not a value, and the message suggests a function.

### RF11. Unbraced `Name(…)`: the suggested fix is only right at that record's own site
- **Where:** `specs/unbraced-literal-forms`, scenarios "A record's name without braces" and "A function call without braces"; design decision 4.
- **Problem:** `at=Point(1, 2)` is to show `at=(1, 2)`, which is wrong where `at` is `object`, an
  abstract base, a type parameter or a union with an implicit case of another record; there the
  fix is `at={Point(1, 2)}`. Not said either: `t=Transform.rotate(45)` (the main scenario for
  `fit=Fit.cover` suggests `fit=cover` or braces), and `values=(1, 2)` at `float64+`, where
  "expects `float64`" hides the likely intent `{1 2}`.
- **Fix:** list the messages by site: the record's own site shows `(…)`; any other shows braces;
  a qualified case shows the bare case; a scalar list shows the braced list.

### RF12. One value in unbraced parentheses
- **Where:** `specs/positional-records` ("One value in parentheses SHALL stay that value") against `specs/unbraced-literal-forms` ("two or more values in parentheses").
- **Problem:** by the first, `width=(5)` is 5; by the second it is not an unbraced value at all.
- **Fix:** say that unbraced `(5)` is a syntax error whose message shows `width=5`, or admit it. Add it to task 1.1.

### RF13. The bare form's filling rules are only implied
- **Where:** `specs/positional-records` "Where one record is expected its name can be left out".
- **Problem:** order, required fields, trailing omission, the count message and the per-value
  check are stated only under "constructed by name". Design decision 2 says the bare form is the
  named one without the name; the requirement doesn't.
- **Fix:** add "The values fill the fields as in a construction by name" and a scenario with too
  many values.

### RF14. "IR and generated code SHALL be equal" can't hold as written
- **Where:** `specs/positional-records`, scenario "Three spellings".
- **Problem:** IR carries spans, retained source and a fingerprint. `unit-literals` says "equal
  apart from spans, retained source and fingerprint", `implicit-union-cases` "differ at most in
  source positions".
- **Fix:** use the same wording.

### RF15. `action` and `emits` with parentheses, and a one-case union without `|`
- **Where:** proposal Non-goals; `specs/positional-records` first requirement; tasks 1.1 and 1.2.
- **Problem:** `action Moved = (x: float64)` and `emits { Moved(x: float64) }` are non-goals, but no
  requirement gives them a message, so they stay bare parse errors (`action_definition` takes
  only `{`). `type Id = id(value: string)` parses as an alias followed by junk, since a single
  case needs its `|`. The pattern `(0, 0) =>` needs a message, and the grammar's `pattern` takes
  no `(`; no task says so.
- **Fix:** add the three diagnostics to the first requirement and to tasks 1.1 and 1.2.

### RF16. `(…)` at a site whose type already has an error
- **Where:** `specs/positional-records` "Values without a type are reported", last bullet ("any other type: that type").
- **Problem:** at an unresolved type this adds a second error. `units.rs` keeps quiet there
  (`UnitSite::Type(Type::Error)`), and `type-inference` requires "One mistake is reported once".
  "Errors in the values themselves SHALL be reported as well only where their fields are known"
  also leaves open whether `(nope, 2)` at no type reports `nope`.
- **Fix:** add "no report where the site's type has an error", and say that a value's own errors
  (an undefined name, a bad operand) are always reported, and only errors against a field wait
  for the field.

### RF17. A named case through an implicit case, and a site typed by one case
- **Where:** `specs/implicit-union-cases` delta; `specs/discriminated-unions` added requirement.
- **Problem:** with `Insets = | implicit all(value: Length)`, `padding=20px` reaches `Length`
  (main `unit-literals`), and `padding=(…)` reaches the field (this change). `padding=px(20)` is
  not mentioned; by "a bare name SHALL select only a case of the expected union" it is an error,
  which will surprise beside the other two. Also unstated: `(10, 5)` or `translate(10, 5)` at a
  site typed `Transform.translate`.
- **Fix:** state both, with a scenario each. For the first, the error should show `all(px(20))` or `20px`.

### RF18. Capabilities that the change restricts but doesn't list
- **Where:** proposal "Modified Capabilities".
- **Problem:** the first requirement adds rules to `record-type-inheritance` (`abstract` rejected,
  a base may have no required field, the same for a union with a positional case),
  `record-type-parameters` ("A plain `type` record declaration SHALL accept" a type parameter;
  a positional one doesn't) and `type-keys` (no key clause). A reader of those specs won't find them.
- **Fix:** add a short MODIFIED or ADDED delta to each, or a cross-reference sentence.

### RF19. No key for a positional record
- **Where:** `specs/positional-records` first requirement ("SHALL NOT hold … a key clause"); design "Next".
- **Problem:** the types this is for are list items (`GradientStop`, `HttpParam`, the spec's own
  `Option(value, label, …)`), and they lose `key`, so their lists match by position for good.
  "Next" lists type parameters but not keys.
- **Fix:** add it to "Next" with a candidate spelling (`type Option = (value: string, label: string) key value`), or allow it now.

### RF20. The union half ships without a library type that uses it
- **Where:** design decision 10; proposal "Standard libraries".
- **Problem:** the proposal's examples for cases are `translate`, `rotate`, `scale`.
  `@nx/graphics` declares exactly these cases with braces (`graphics.nx`, lines 129 to 139), and
  the table neither converts nor excludes `Transform`. All six converted types are records, so
  `name(…)` at a union, the hiding rule and the unbraced case form get no first-party use and no
  library corpus.
- **Fix:** add `Transform` to the table with a yes or a reasoned no (`scale`'s "omitted y uses x"
  fits trailing omission), and name the test program that covers cases in task 2.7.

## Verification

Verified 2026-12-28 against `ddbc783a` (`git diff HEAD~1 HEAD -- openspec sites`), reading every delta spec,
proposal, design and tasks in full. Each MODIFIED requirement was compared word by word with its main-spec
text by script: all 13 keep every sentence and scenario, and no ADDED requirement reuses a main-spec name.
`openspec validate --strict` was not run (no CLI in this container).

- RF1: verified. Both requirements now say the case wins where its union is expected; scenario "A record and a case with one name".
- RF2: verified, settled differently: in call position only a declared function hides the case, and the hint is owed on every error of that call. Sound for a value that is not a function; see RF21 for one that is.
- RF3: verified. The scenario has a site, the error case without one is added, design 6 says `??` follows `50%`.
- RF4: verified. `implicit-union-cases` delta: no implicit case beside `==`/`!=`, the error names it, scenario with `at((10, 20))`.
- RF5: verified. Edits and Visual are worded by "next position"; a base's property has no position and is refused; a content field is a position. See RF23 for the main requirement this leaves as it is.
- RF6: verified. "A value is set in the spelling its place takes" is MODIFIED with the exception; the added requirement no longer carries it.
- RF7: verified. All three requirements are MODIFIED, with `rotate(...)`, `translate()` and `failed(...)` scenarios.
- RF8: verified. `(seconds: float64, state: State = idle)`.
- RF9: verified. Companions are never positional; `(…)` at a companion gets the element form.
- RF10: verified. `{Point}` stays an error and suggests a function at a function-typed site.
- RF11: verified. Messages by site: own site, other site, qualified case, scalar list.
- RF12: verified. Unbraced `(5)` is a syntax error showing `width=5`; in braces it groups; task 1.1 names it.
- RF13: verified. "fill the fields, and be checked, as they are in a construction by name", with "Too many values".
- RF14: verified. "equal apart from spans, retained source and fingerprint".
- RF15: verified. `action`, `emits`, the one-case union and the pattern each have a message and a scenario; tasks 1.1 and 1.2 name them.
- RF16: verified for the site with an error. The sentence added for the values' own errors contradicts its scenario: RF22.
- RF17: verified. `padding=px(20)` is an error showing `all(px(20))`; a site typed by one case takes the case's name and not bare values (stated, no scenario).
- RF18: verified. Deltas for `record-type-inheritance`, `record-type-parameters` and `type-keys`, listed in the proposal.
- RF19: verified. A key is in design "Next" with a candidate spelling.
- RF20: verified. Five `Transform` cases are positional (design table, `graphics-library` requirement, proposal); their order and defaults match `graphics.nx`. Task 2.7 still names no test program, but the library conversion in 3.1 now gives the case forms a corpus.

No finding is left unfixed. New findings from the fixes: Medium 1, Low 3.

### RF21. A function-typed value of a case's name is silently not called (Medium)
- **Where:** `specs/discriminated-unions` "A positional case is constructed by its own name where its union is expected", second paragraph; design decision 3, last paragraph. Against main `function-values` "A function-typed value is invocable as an element".
- **Evidence:** the fix lets only "a declared function" win, and puts every other value, "which no call by position can be about", behind the case. That holds for `scale: float64`. It doesn't for `component <Card rotate: <function degrees: float64 />: Transform />`, whose body writes `transform={rotate(45)}`: the author is calling the prop. Main `function-values`, not modified, says a paren-style call on "a parameter, a component prop, or a `let`" of a function type "SHALL be rejected with a diagnostic that shows the element form" (scenario `f(n)` → `<f n=... />`). By the change the same text is now accepted as `Transform.rotate` and never calls the prop. Design 3's "can only mean the case" is true of the result today (an error either way), not of what the author meant, and for records the change keeps the other rule (`positional-records`: "a visible value or function with the name SHALL win").
- **Fix:** keep the choice for values that are not functions, and let a value of a function type win like a declared function: "a visible function of the name, or a value whose type is a function type, SHALL win". Its error is the `function-values` one with the element form, plus the hint that the union has a case of the name. Reword design 3 ("calling a value that isn't a function…") and add the scenario above next to "A prop of the name".

### RF22. `nope` is reported and `idle` is not, and nothing tells them apart (Low)
- **Where:** `specs/positional-records` "Values without a type are reported", last paragraph and scenario "One mistake" (both added by the RF16 fix).
- **Evidence:** "a value that waits for its field, such as `idle`, SHALL NOT be reported besides", but in `let p = (nope, 2)` "`nope` … SHALL be reported". With no record there is no field, so `nope` and `idle` are the same thing: an unbraced name, which `unbraced-literal-forms` reads as a case of the type its place expects. In braces, `{(idle, 2)}` at no type falls under `discriminated-unions` "Where no union is expected, the name SHALL stay undefined", which reports both. An implementer can satisfy the sentence or the scenario, not both.
- **Fix:** keep the sentence (one error, at the whole expression, covers a name that may be a case) and say it holds in braces too, as an exception to "the name SHALL stay undefined". Change the scenario to an error that is the value's own: `let p = ({nope.x}, 2)` reports `nope` and the missing type.

### RF23. `addProperty` for a content field contradicts the main requirement, which isn't modified (Low)
- **Where:** `specs/source-edits` added requirement ("when the property has the next position, a content property included"); main `source-edits` "A property is added in its element's layout".
- **Evidence:** the main requirement says the target "SHALL be an element", that the service "SHALL write the attribute `name=value` … after the element's last attribute", and that it "SHALL refuse as `invalidValue` … a content property". `source-tree` makes a construction by position an `element` node, so all three apply to it as written. This is RF6's pattern again, for the sentence the RF5 fix added.
- **Fix:** MODIFY "A property is added in its element's layout": add "An element written by position SHALL be extended as 'A construction by position is edited in place' says, where a content property is a position like any other."

### RF24. Completion still hides a case behind any visible value (Low)
- **Where:** `specs/editor-language-service`, second paragraph ("by the rule for a payloadless case whose name a visible value has").
- **Evidence:** that main rule offers a case qualified "instead" when a visible value has its name. After the RF2 fix a prop `scale` no longer hides `scale(…)` in braces, and design 3 says such a component "shouldn't have to write its name in full", yet completion there would offer only `Transform.scale(…)`. Unbraced, nothing hides the case at all.
- **Fix:** "…with parentheses; inside braces, a case whose name a visible function has SHALL be offered qualified instead, where the file can name the union."

## Fixes to the new findings

- RF21: a value of a function type wins like a declared function, with the `function-values` error and the hint; two scenarios added, one of them for a site typed by one case (RF17).
- RF22: a name that may be a case is not reported besides the missing type, in braces or without; the scenario uses `nope.x`.
- RF23: "A property is added in its element's layout" is MODIFIED to defer to the positional rule.
- RF24: completion hides a case only behind a visible function.

## New Findings Discovered During 2026-12-28 05:40 Review (implementation)

### Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, the 19 delta specs.
**Reviewed code:** `git diff origin/main...HEAD` on `claude/project-thread-s3l6xs` (head afde0c79), without
`crates/nx-graphics-skia/fixtures`: grammar and validation (`crates/nx-syntax`), HIR rewrite (`crates/nx-hir`),
checker (`crates/nx-types/src/infer/positional.rs`, `infer.rs`, `units.rs`, `implicit.rs`, `check.rs`), language
service (`positional.rs`, `source_tree.rs`, `source_edit.rs`, `hover.rs`, `bare_names.rs`), viewer
(`packages/viewer/src`), the four standard libraries and the website pages.

**How:** about 250 small NX programs run with `target/debug/nxlang run` and `codegen`; a build of `origin/main`
in a scratch copy to compare old programs and old messages; the Node binding for source tree, edits, hover and
completion; the viewer's built test harness for rendering; two fuzz runs (1,900 mutated sources through the
language service with edits on every positional node, 2,200 through the CLI).

Counts: High 0, Medium 1, Low 6. No crash, no wrong value, no wrong IR, and no regression of a program or
message that `origin/main` accepts was found.

### ✅ Verified - RF25 Completion of the first value of `(…)` without a name offers the general list
- **Severity:** Medium
- **Confidence:** High (run)
- **Evidence:** `specs/editor-language-service`: "Completion in a value's place SHALL offer what it offers at an
  attribute of that field". With `type Step = (state: State, align: Align = start, at?: Point)` and
  `<Box step?: Step />`, the cursor in `step=(⟨⟩)` and in `step=(id⟨⟩)` gets keywords and every type name
  (`import`, `from`, …, `Box.Props`, …) and not `idle`, `busy`. `step=(⟨⟩, start)` and `step=(idle, ⟨⟩)` are right.
  The same holds one level down, `step=(idle, start, (⟨⟩))`. Cause: `place_at`
  (`crates/nx-language-service/src/positional.rs:173`) finds a place only through `artifact().constructions`,
  and one value in unbraced parentheses is a syntax error that the checker builds nothing for. This is the state
  every author is in after typing `(`, since editors close the parenthesis. Without the closing one,
  `step=(idle, ⟨⟩ />` offers the attributes of `Box`.
- **Recommendation:** when the cursor is in a `contextual_construction` without a name that has no construction,
  take the record from the type expected at its place (the attribute's or the enclosing field's) and complete
  the value by its index. Add tests for `(⟨⟩)`, `(id⟨⟩)` and the nested form.
- **Fix:** `positional_value_completions` asks for the first of two values when the cursor's is the only one in unnamed, unbraced parentheses, so the checker sees a construction. Tests for `(⟨⟩)`, `(id⟨⟩)`, a `let` and the nested form.
- **Verification:** `step=(⟨⟩)`, `step=(id⟨⟩)`, `let s: Step = (⟨⟩)`, `w=((⟨⟩), 1)`, with a comment beside the cursor, after multi-byte text and with CRLF all offer `idle busy` (Node binding on a fresh build); `(idle, ⟨⟩)` and `move(⟨⟩)` as before; `n=(⟨⟩)` at a number, text and strings keep the general list. Left over: both levels empty, `w=((⟨⟩))`, see RF33.

### ✅ Verified - RF26 A standard function that hides a case gives no hint of the case
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** `specs/discriminated-unions`, "A positional case is constructed by its own name…": a visible
  function wins, "a standard function such as `merge` … included", and "where the function that wins makes the
  call an error … the error SHALL also say that the union has a case of that name". With
  `type Transform = … | merge(a: int)` and `t?: Transform`, `<Box t={merge(1)} />` reports only
  "Intrinsic 'merge' expects 2 arguments, got 1", and `{merge(1, 2)}` only "Argument 1 to intrinsic 'merge' must
  be an update record". `t=merge(2)` is the case, as it should be. `infer.rs:1149` goes to
  `infer_intrinsic_call` before anything records the call's error, so `hint_at_hidden_cases` has nothing to add to.
- **Recommendation:** call `record_call_error` around `infer_intrinsic_call` as `infer_function_call` does, and
  add the scenario to `crates/nx-types/tests/positional_records.rs`.
- **Fix:** The error of a standard function's call is recorded like that of any other call, so the hint is added. New test `a_standard_function_wins_in_braces`.
- **Verification:** `{merge(1)}`, `{merge(1, 2)}` and `{apply(1)}` at a union with such a case carry the hint; `t=merge(2)` is the case; `{merge(1)}` where no case has the name gets no hint. Test `a_standard_function_wins_in_braces` passes.

### ✅ Verified - RF27 Visual shows values that the checker gave no record as an element without labels or parentheses
- **Severity:** Low
- **Confidence:** High (DOM of the built viewer)
- **Evidence:** `specs/viewer`: "In code that reads as written, it SHALL keep its parentheses"; `specs/source-tree`:
  such a node "SHALL refer to nothing". For `<Shape at=(1, 2, 3) turn=(1, 2) n=(1, 2) />` (`at: Point`,
  `turn: Turn`, `n: float64`, each an error), the inspector draws each as `.nested-head.inline-head` with an empty
  `.kind-chip`, and one `.inline-prop` per value with an empty label and an editable number: the row reads
  "N 1 2", "Turn 1 2", "At 1 2 3". `standsAsValue` (`packages/viewer/src/compact.ts:48`) checks
  `node.declaration !== undefined` for the row, but the inspector's inline path doesn't. A reader sees this
  whenever the values don't fit yet, for instance while a third value is typed.
- **Recommendation:** where a positional element has no `declaration`, write it as source (`"written"`, as
  `shapeOf` does for one that is no row) in the inspector too, and add the case to `test/positional.test.ts`.
- **Fix:** Values in parentheses whose record isn't known are no nested group in the inspector and read as written, in their parentheses. New viewer test.
- **Verification:** Built viewer, read-only and editable: `at=(1, 2, 3)`, `turn=(1, 2)`, `n=(1, 2)`, `o=(1, 2)` at an `object`, and a wrong value nested in a right one (`seg=((0, 0, 0), (10, 20))`, `rotate(45, (1, 2, 3))`) read as written with no `.inline-prop` and no input; right values still show their fields.

### ✅ Verified - RF28 "One value takes no parentheses here" fires on broken source with a fix that is wrong
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** `crates/nx-syntax/src/positional.rs:127` reports any nameless `contextual_construction` with one
  `rhs_expression` child, also where error recovery dropped the others:
  - `at=(x + 1, {x})`: "write `at={x}`", beside the right error about `x + 1`;
  - `at=(1 2)`: "write `at=2`";
  - `ps=()`: "write `ps=`"; `ps=(1,)`: "write `ps=1`";
  - `n=(f(1))`: "write `n=f(1)`", which is the next error ("A function is called in braces").
  In the same family, `at=(-x, 1)` reports the right error and also "'Point' takes 2 values, `x` and `y`, and 3
  are given".
- **Recommendation:** skip the diagnostic when the construction or its parent has a syntax error or a missing
  node, and when it has no value; for a value that is no literal suggest the braced form.
- **Fix:** The message needs parentheses that parsed whole, and shows a named construction in braces, `n={f(1)}`, which is right for a function and a case. A construction in which the parser skipped something lowers to an error, so its values aren't counted. New test over the five sources.
- **Verification:** None of `(x + 1, {x})`, `(1 2)`, `()`, `(1,)`, `(-x, 1)`, `(1, 2 3)`, `(, 1)` gets "One value" or a second count message beside its error; `(5)`, `(-5)`, `("a")`, `( 5 /* c */ )` still get it with the right fix, and `(f(1))`, `(rot(1))`, `((1, 2))` show braces, which run. Each of 2,400 mutated sources that the language service accepted without an error was read and is valid, so the error expression in `lower.rs` lets nothing through. Cosmetic leftover, not reopened: `at=(1, 2,)` also says "3 are given", since the parser makes up a value there and skips none.

### ✅ Verified - RF29 Only the first expression in unbraced parentheses is reported
- **Severity:** Low
- **Confidence:** High (run, CLI and language service)
- **Evidence:** a file with `let a = <Bx at=(1, x + 1) />`, `let b = <Bx n=(x + 1) />` and
  `let c = <Bx at=(x + 2, 1) />` on three lines gets one diagnostic, for line 1. Lines 2 and 3 get none of any
  kind until line 1 is fixed, so an editor underlines one of three mistakes. Each alone is reported.
  `validate_unbraced_constructions` (`crates/nx-syntax/src/positional.rs:215`) scans the text and skips what
  `prose_spans` covers; after the first error the parser's recovery most likely leaves the rest of the file in
  a node that counts as prose.
- **Recommendation:** pass `prose_spans_outside_errors`, or skip only comments and strings found by the scan
  itself; add a test with two such values in one file.
- **Fix:** The parser reads the rest of the file as text after such a value. Each reported construction is now taken out of a copy, which is parsed again for the text of what follows, up to 20 times in a file. New test with comments, text and strings between.
- **Verification:** Three, five and nine mistakes in one file are each reported at the right place: across lines, with CRLF, after multi-byte text, in a field's and a parameter's default, in nested elements and for `T.rot(45)`. Nothing is reported in comments, strings, attribute strings or element text, also with another syntax error before them. 20,000 mistakes in a file give 21 reports in 10.5 s on the debug build, against 7.8 s for the same file with one mistake.

### ✅ Verified - RF30 Removing the last value deletes a comment that belongs to the value before it
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** `remove` of `enabled` in
  `(` / `  "s",` / `  "Small", // c` / `  false` / `)` leaves `"Small"` and drops `// c`. `remove_positional`
  (`crates/nx-language-service/src/source_edit.rs:683`) deletes from the comma to the end of the value; its
  own comment says "A comment that stands before the comma is about the value that stays", and so is one after
  the comma on that value's line. `("s", "Small" /* x */, false)` keeps its comment.
- **Recommendation:** delete the comma, and then from the end of the last comment that starts on the previous
  value's line (or from the end of that line) to the end of the removed value. Add the case to
  `source_edit_tests.rs`.
- **Fix:** A comment after the comma on a line that the removed value isn't on stays, with the line break where something follows the value. Three cases added.
- **Verification:** 24 layouts of comments around the comma, each with LF and CRLF, through `sourceEdit`: every result has no diagnostic, the source tree is the old one less the removed value, no bare LF appears in a CRLF file, and a comment is dropped only where it stands on the removed value's own lines.

### ✅ Verified - RF31 The example type in "Nothing here says what the values … are" may not take the values
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** with `Point` and `type GradientStop = (offset: float64 where in 0.0..=1.0, color: string)` both
  visible, `let p = (10, 20)` says "add a type annotation, as in `let p: GradientStop = (10, 20)`, or the type's
  name, as in `GradientStop(10, 20)`"; following it gives two new errors. `positional_record_of`
  (`crates/nx-types/src/infer/positional.rs:838`) takes the first visible positional record of that many fields
  by alphabet. The same text says `let p: …` at a property (`o=(1, 2)` at an `object`) and inside an operator.
- **Recommendation:** prefer a record whose fields accept the values' own types (literal kinds are enough), and
  name none when no visible one fits: "add a type annotation or the type's name".
- **Fix:** The example is the first record whose fields take the literals among the values, constraints included. Where none does, the message shows no example. New test. `let p: …` stays as the example of an annotation at a property too: it shows the form, and a property's own annotation is in another declaration.
- **Verification:** `(10, 20)` shows `Point`, `(0.5, "red")` `GradientStop`, `(true, false)` a record of booleans; `("a", "b")`, `(-1, "red")` against `0.0..=1.0` and `(2, "red")` show no example. A name among the values counts as fitting, as the fix says.

### Questions
- None.

### Probed and found right
- **Declarations:** every scenario of "A type opts in…" (required after omissible, aliases in parentheses,
  implicit case with units, type parameter, key clause, `action`, `emits`, one case without `|`, base with and
  without a required field, `abstract`, `(int, int)`, no field, repeated field, two `content` fields), and fields
  named `key`, `content`, `implicit`, `type`.
- **By name:** imports, `as` aliases, selective imports with a qualified alias, type aliases, a record that
  another module can't name, cases through an alias of the union; omitted fields, defaults that read an earlier
  field, a `content` field, constraints checked statically and at run time, widening, unit suffixes, a record
  and a case with one name, a shadowing parameter, `Point.Update(1)`, `{Point}`, `{Point (1, 2)}`.
- **Without a name:** lists, `if`, match arms, `for`, results, arguments, defaults of parameters, props, fields,
  state and environment values, `provide` (overrides and bundles), `with`, spreads, `apply`, `==`/`!=` on both
  sides, nested values, type-parameter sites, optional and list sites, two types of one shape, and each message
  of "Values without a type are reported".
- **Cases:** unbraced and braced, in lists and branches, a function, a prop and a function-typed prop of the
  name, forward references and recursion, a site narrowed to one case, implicit cases (one step, not two, not
  beside `==`, the case's other fields, a case of the field's union).
- **Parsing:** text content with parentheses, `{(a + b) (a) f(3)}`, `{f (1)}`, `type A = (B)`, `(B)+`, comments
  and line breaks inside values, patterns, incomplete source (no crash in 4,100 fuzzed inputs).
- **One form:** IR (`ir explain`) and generated JavaScript equal for `at=(10, 20)`, `at={Point(10, 20)}`,
  `at={(10, 20)}` and the element; a mixed program gives equal JSON on the Rust runtime and from generated
  JavaScript; TypeScript and C# typegen equal to the braces form.
- **Regressions:** all 287 `.nx` files of `origin/main` give the same output on both builds except two notes
  that now list the new form; 35 old error programs differ only in the messages this change means to change.
- **Editors:** source tree (keys equal to the element form, signed literals, nested values, declaration table),
  30 source edits (set, add, remove, move; braced and not; names, cases with a shadowing value, negative
  numbers, comments), hover on values, parentheses, names and declarations, completion of cases and later values.
- **Docs:** every NX example added to the website runs.
- **Seen and not from this change:** generated JavaScript fails on a field default that reads an earlier field
  (`y: float64 = {x * 2}`: "x is not defined"), for braces on `origin/main` too; `{()}` reaches code generation
  as "malformed expressions cannot be emitted" on `origin/main` too.

### Summary
- The language part holds up: no behavior was found that differs from a scenario in `positional-records`,
  `discriminated-unions`, `implicit-union-cases`, `unbraced-literal-forms`, `function-parameters` or
  `source-edits`. The findings are in editor support (RF25), one missing hint (RF26), the Visual view of values
  in error (RF27), and messages or edits around broken or commented source (RF28–RF31).

## New Findings Discovered During 2026-12-28 06:01 Verification

RF25–RF31 are verified, on a build of 34ab96fe: CLI runs, the Node binding for completion and edits, the built
viewer, and a fuzz run of 2,400 mutated sources through the language service (no crash in diagnostics, source
tree, edits, or hover and completion at every column of 60 of them).

### ✅ Verified - RF32 "'Step' is left out" shows parentheses around one value or none, which is an error
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** design decision 5: "Parentheses around one value only group it … A record of one field can be
  declared, and is written `Id("a")`". With `type Step = (state: State, n: int = 1)` and `step?: Step`,
  `<Box step=Step(idle) />` reports "The type is known here, so 'Step' is left out: write `step=(idle)`".
  `step=(idle)` then reports "One value takes no parentheses here; write `step=idle`" and a second error, and
  `step=idle` isn't a `Step`. With every field omissible, `id=Id()` is told "write `id=()`", a syntax error.
  What runs is `step={Step(idle)}`. `crates/nx-types/src/infer/positional.rs:331` shows the values whatever
  their number.
- **Recommendation:** with fewer than two values written, show the braced form, `step={Step(idle)}`, as the
  other branch of the same message does. Add both cases to `crates/nx-types/tests/positional_records.rs`.
- **Fix:** With fewer than two values the message shows the braced form with the name, `step={Step(idle)}`. New test for none, one and two values.
- **Verification:** On a build of c85c6264 (CLI): `step=Step(idle)`, `id=Id()`, `Step(/* c */ idle)`, `Step(/* only */)` and `let s: Step = Step(idle)` show the braced form; two values, also with comments between, show `(idle, 2)`; the same at a union with an implicit case (`sh=Step(idle)`, `iu=Id()`). Every form shown runs.

### ✅ Verified - RF33 Completion of the first value of a nested record that is itself the first value
- **Severity:** Low
- **Confidence:** High (run)
- **Evidence:** the rest of RF25. With `type Wrap = (step: Step, n: int)` and `w?: Wrap`, the cursor in
  `<Box w=((⟨⟩)) />` gets the general list (keywords, type names) and not `idle`, `busy`; `w=((⟨⟩), 1)` is right.
  An editor that closes parentheses leaves this text after `w=((`. `positional_value_completions`
  (`crates/nx-language-service/src/bare_names.rs:101`) adds a second value to the innermost parentheses only,
  so the outer ones still hold one value and the checker builds nothing.
- **Recommendation:** add the second value to every enclosing nameless `contextual_construction` that holds one
  value, from the innermost out. Add `w=((⟨⟩))` to the test.
- **Fix:** Every enclosing pair of unbraced parentheses that holds one value gets a second one before the checker is asked. New test for `((⟨⟩))`.
- **Verification:** On a build of c85c6264 (Node binding): `w=((⟨⟩))`, `((id⟨⟩))`, three and four levels, `let s: Wrap = ((⟨⟩))`, a comment before, after or between, CRLF, multi-byte text, in a child element, in an element inside parentheses, in the second place, under a case (`hold(((⟨⟩)))`) and at an implicit case all offer `idle busy`. `(⟨⟩)`, `((⟨⟩), 1)` and `(idle, ⟨⟩)` as before. A level short (`d=((⟨⟩))`, a record's place), a number's place, braces between, text and strings keep the general list.
