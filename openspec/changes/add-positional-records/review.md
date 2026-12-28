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
