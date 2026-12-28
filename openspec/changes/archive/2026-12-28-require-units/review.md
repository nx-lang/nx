# Review: require-units

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/{unit-literals, language-prelude, design-tokens, color-library, graphics-library, math-library, source-tree, source-edits, value-suggestions, viewer, editor-syntax-highlighting}/spec.md (a proposal; nothing is implemented)
**Reviewed code:** crates/nx-types/src/infer/{units,implicit}.rs, crates/nx-types/src/{units,semantics,ty}.rs, crates/nx-hir/src/units.rs, crates/nx-syntax/{grammar.js, src/validation.rs}, crates/nx-language-service/src/source_tree.rs, crates/nx-program/src/{prelude.nx, std/**}, crates/nx-api/{src/nx_text.rs, tests/percentage.rs}, packages/viewer/src/{edit,editors}.ts, packages/language-protocol/src/index.ts, specs/ir-conformance/design-tokens-theme, /home/user/portableui/spec

**How it was checked:** each MODIFIED requirement diffed against `openspec/specs`; `openspec validate --strict` (passes); about 40 small programs run through a current `nxlang`, using `Percentage`'s warning as a stand-in for the new error; the grammar change tried in a copy of `grammar.js` with tree-sitter 0.25.10.

## Findings

### ✅ Verified - RF1 A number is accepted silently when there is nothing to suggest, although no other error is reported
- **Severity:** High
- **Confidence:** High on the text; the existing code does the same
- **Evidence:** specs/unit-literals/spec.md:19-23 says that a choice outside the constraint is left out "and where none is left the constraint's error SHALL stand alone". That assumes a constraint error exists. It always does for `Percentage` and for a type with a factor-1 unit, but not for a type without one, because its "same value" choice needs an exact division:
  - `type Turn = float64 where >= 0.0 && < 360.0 units { turn=360 }` with `100`: 100/360 can't be written exactly, and `100turn` is out of range. No choice is left, and 100 satisfies the constraint, so nothing is reported.
  - `type Wait = float64 units { min=60 h=3600 }` with `0.5`: 0.5/60 isn't exact, and "the same digits" are offered only from 1 up. No choice, and there is no constraint at all.

  The current code has this shape: `message()` returns `None` when `advice` is empty, and nothing is reported (crates/nx-types/src/infer/units.rs:71-73, 358). For a warning that was right. For a rule that "everyone reading NX can rely on" (design decision 2) it is a hole. The same silence occurs at a union where another case takes the unit: with `Len` from the delta, `{-(r.p ?? 0.2)}` reports nothing, while the same expression at a `Percentage` site does.
- **Recommendation:** Tie the silence to the constraint, not to the advice: "The error SHALL be reported unless the number is itself outside the constraint and no choice is left." With no choice left, the message lists the type's units. Add the `Turn` and `Wait` scenarios.
- **Fix:** The number is reported unless it is itself outside the constraint and no choice is left; with no choice the error names the units. Scenario "Nothing to suggest" has `Turn` and `Wait`.
- **Verification:** The requirement now reports every such number and ties the silence to a number that is itself outside the constraint. The `Turn` and `Wait` scenarios follow from it, and design decision 2 says the same. The third example, `{-(r.p ?? 0.2)}` at `Len`, is now covered by the text too, which raises RF13.

### ✅ Verified - RF2 The viewer delta contradicts a requirement that it doesn't modify, and picks the wrong case at some unions
- **Severity:** High
- **Confidence:** High
- **Evidence:**
  1. The delta makes the editor add the usual unit at "a union whose implicit case's field has such a type" (specs/viewer/spec.md:164-168). The current "A plain value at a union is edited as written" (openspec/specs/viewer/spec.md:1499-1503) still says that a number "written without a suffix SHALL be written back without one". For `hide=250` at `Hide` both apply. There is no delta for it.
  2. Where another case lists the usual unit, writing that unit changes the case. At `type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }`, `0.2` would open as `20` beside `%`, and typing `30` would write `30%`, which is `Len.percent` 30. In the viewer the case that lists a suffix wins (packages/viewer/src/edit.ts:185-203). The checker's text handles this union; the viewer's doesn't.
- **Recommendation:** Modify "A plain value at a union is edited as written" to except these unions. In "The number editor keeps a suffix", use the usual unit at a union only if no other case lists it; otherwise leave the number as written and let the checker report it, or don't offer the editor. Add a scenario for each.
- **Fix:** "A plain value at a union is edited as written" is modified, and the usual unit is not used where another case lists it. A scenario for each.
- **Verification:** The delta to "A plain value at a union is edited as written" excepts fields that need a unit, with `hide=250` to `300ms`. A union where another case lists the usual unit is edited as written, with the `Len` scenario, and design decision 5 agrees.

### ✅ Verified - RF3 `optional` stops working as the name of an implicit case
- **Severity:** Medium
- **Confidence:** High (tried)
- **Evidence:** The delta says that `optional` stays usable as a name, and that it parses on a union case so that the error can suggest `implicit`. With `optional` allowed before `units_clause` in the obvious way, tree-sitter reads `| implicit optional { value: float64 }` as a case named `implicit` with a stray `optional`: an ERROR node, also for `| implicit optional(value: float64)` and `| implicit optional | b`. `units` has this bug today: `| implicit units { value: float64 }` is "Invalid discriminated union definition", while `| implicit where { … }` works.
  All other uses parsed without a conflict: `type optional = float64`, `type Rate = optional optional units { … }`, `{ optional: boolean }`, a parameter and a `let` with the name, `| optional | b`, `optional | b`, `| optional optional units { px }`, and `optional` after a `where` clause or before a line break.
- **Recommendation:** Add `type A = | implicit optional { value: float64 } | none` to the scenario "A value named optional", and say in task 1.1 that the case name needs its own alternative, as `implicit` has in `_union_case_name_and_body`. Fix `units` in the same place. The error on a case that is already `implicit` should say to remove `optional`, not to add `implicit`.
- **Fix:** In the scenario "A value named optional", with `units`, and in task 1.1. The error on an implicit case suggests leaving `optional` out.
- **Verification:** The scenario covers `optional` and `units` as implicit case names, and task 1.1 says that they need their own alternative. `| implicit units { … }` still fails today, as the task says, and the message for an implicit case is in the requirement.

### ✅ Verified - RF4 Scenarios that become false have no delta
- **Severity:** Medium
- **Confidence:** High
- **Evidence:**
  - viewer, "Back to a plain number" (delta specs/viewer/spec.md:138-141): a Card with `padding={env.space.md}`, and typing `14` sets the number `14`. The next scenario, "A spacing token at a union", was changed to `14px`; this one was missed.
  - design-tokens, "A theme tunes one library" (openspec/specs/design-tokens/spec.md:122): `<ButtonTokens.Update radius=9999 />`. In the conformance program that shows it, `ButtonTokens.radius` is a `Radius` (specs/ir-conformance/design-tokens-theme/ui.nx:21, brand.nx:27), so this is now an error.
  - viewer, "A narrow pane keeps the structure" and "Text content names the row" (openspec/specs/viewer/spec.md:832, 882): `<Text x=250 y=165 fontSize=18>` from `@nx/graphics` is now an error.
  - source-edits, "A literal replaces a name" (openspec/specs/source-edits/spec.md:119) and the sentence at line 64: `padding={env.space.md}` set to `12`. Still true, since the text is written as given, but it now shows a program that doesn't check. The delta changed its `let` counterpart.
- **Recommendation:** Add the units in these, with a delta for the design-tokens requirement and the two viewer requirements that have none.
- **Fix:** Units added in all of them, with deltas for the three requirements that had none.
- **Verification:** All the places listed have their units, with deltas for the design-tokens requirement and the two viewer requirements. Diffed against `openspec/specs`, nothing else in them changed. One more scenario of this kind is RF14.

### ✅ Verified - RF5 The impact on PortableUI is understated
- **Severity:** Medium
- **Confidence:** High on the source; its files weren't compiled against the change
- **Evidence:** proposal.md:74-75 names only durations. Both PortableUI themes also set `@nx/design`'s radii and font sizes: `radius.sm=6 radius.md=10 radius.lg=14 radius.xl=18`, `text.label.size=16 … text.caption.size=13`, `text.title.size=20` (components/nx/themes/portable.nx:98-100, shadcn.nx:49-51). That is 14 numbers, and components/README.md:65 and 113 show `radius.md=4` and `radius.md=8`. Durations are on about 19 lines, the defaults `Duration = 400` and `= 200` in foundation.nx included. Line heights and opacities there stay valid.
- **Recommendation:** Name radii and text sizes in the impact. They also bear on RF6.
- **Fix:** The impact names radii and text sizes.
- **Verification:** The impact names about 20 lines with durations and 14 radii and text sizes. The two themes in `/home/user/portableui/spec` have 14.

### ✅ Verified - RF6 The question about one-unit lengths is asked only for graphics, and one argument for the answer is doubtful
- **Severity:** Medium (a decision for the owner, not a defect)
- **Confidence:** Medium
- **Evidence:** The motivation is misreading: `250` as ms or s, `20` as 20% or 2000%. Decision 4 admits that with one unit "`12` can't be misread". Yet `Spacing`, `Radius`, `BorderWidth` and `FontSize` cause most of the edits, and only `@nx/graphics` is an open question.
  - It splits plain and suffixed lengths within one file. PortableUI's own `Length` has no units, so its themes would write `radius.md=10px` beside `height=44 paddingHorizontal=14` and `padding=6`. In a drawing it is `width=100 rx=8px`.
  - "SVG has the same mix: `stroke-width` and `font-size` are usually written with `px`" (design.md:97) holds for CSS. In SVG attributes, the form that NX graphics resembles, `stroke-width="2"` is the usual one, as in packages/viewer/src/index.ts:375. I couldn't reach MDN from here to cite it.

  In favor of the proposal: the owner gave readability as a reason of its own, and `optional` can be added later without breaking anything, but not removed.
- **Recommendation:** Keep the language default. Widen open question 2 to "Should types whose only unit is `px` need it?", for `@nx/design` and `@nx/graphics` together, with the PortableUI example. Drop or correct the SVG sentence.
- **Fix:** Open question 1 now covers `@nx/design` and `@nx/graphics` together, with PortableUI as the example against. The SVG sentence is gone.
- **Verification:** Open question 1 covers `Spacing`, `Radius`, `BorderWidth` and `FontSize` in both libraries, with the argument against. Decision 4 has the PortableUI example, and the SVG sentence is gone.

### ✅ Verified - RF7 A fallback in a calculation is checked under `??` but not under `if`
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** specs/unit-literals/spec.md:12 covers only the right side of `??`. `{2 * if slow { 250 } else { delay }}` is the same case: 250 stands in for the duration, and a suffix there is read by `delay`'s units. With `Percentage`, `{2 * (if true { r.q } else { 20% })}` is accepted as 0.2 today, and the same with `20` reports nothing.
- **Recommendation:** Cover the branches of `if` and match beside a value whose type has units, or list this in design decision 3 as not checked.
- **Fix:** Branches of `if` and match are covered, in the requirement, a scenario and the design's table.
- **Verification:** The third bullet of the requirement, the scenario "A stand-in in a calculation", the design's table and task 2.1 all cover branches of `if` and match.

### ✅ Verified - RF8 A type whose `%` isn't a hundredth would lose its errors if the code is generalized as it stands
- **Severity:** Low
- **Confidence:** High on the code; the future implementation is an inference
- **Evidence:** `settled_at` notes the unsuffixed numbers and then, for a type with its own percentage such as `units { %=2.55 }`, calls `report_scaling` (infer/units.rs:238-250). That starts with `forget_missing_percents(expr)` (units.rs:439), which drops every noted number. `note_missing_percent_in_fallbacks` also returns early unless `%` is 0.01 (units.rs:289-293). So `128` at `type RgbChannel = float64 units { %=2.55 }` would report nothing. No scenario in the delta would catch it, and the old one that mentions `%=2.55` was removed.
- **Recommendation:** Add a scenario: at that `RgbChannel`, `128` and `{(channel ?? 128) * 2}` are `missing-unit` errors.
- **Fix:** Scenario "A percentage that isn't a hundredth", and a note in task 2.1.
- **Verification:** The scenario has both forms of `128`, and task 2.1 names `report_scaling`. The task's wording is too broad for a stand-in read as hundredths; see RF13.

### ✅ Verified - RF9 `250s` is offered without saying that it is another value
- **Severity:** Low
- **Confidence:** High
- **Evidence:** design.md:50 says that what the error offers "doesn't change the meaning without saying so". Four lines on, `250` offers `250ms` or `250s`, and the second is 1000 times the stored value. For a file that worked until now, `250ms` is the one that keeps it working, which matters most to an AI or a person fixing old files from the message.
- **Recommendation:** Say which one keeps the value, as in "write `250ms`, the value it has now, or `250s`", or narrow the sentence in the design.
- **Fix:** The message says which choice is the same value.
- **Verification:** The requirement says that the error names the choice that keeps the value. The proposal, design decision 2 and the scenarios use "the same value" consistently.

### ✅ Verified - RF10 The viewer text conflicts with itself in three places
- **Severity:** Low
- **Confidence:** High
- **Evidence:** specs/viewer/spec.md:164-168.
  - "a name replaced with a value SHALL show it beside the empty field": that field isn't empty. It holds the token's preview (line 107 of the same delta).
  - "SHALL open as the same value in the usual unit" can't hold where the value can't be written exactly, such as `100` at `units { turn=360 }`.
  - A visualizer's choice is in task 4.2 but not in the requirement. At a `Percentage`, the choice `0.5` must be converted to `50%`, not get `%` appended.
- **Recommendation:** Fix the first, limit the second to values that can be written exactly, and add a scenario for the third.
- **Fix:** The field isn't called empty, the same value is limited to what can be written exactly, and choices are converted, with a scenario.
- **Verification:** The field is no longer called empty, the same value is limited to what can be written exactly, and a choice is converted, with a scenario. The new sentences leave two smaller gaps; see RF15.

### ✅ Verified - RF11 The printer states a guarantee that decision 6 gives up
- **Severity:** Low
- **Confidence:** High
- **Evidence:** crates/nx-api/src/nx_text.rs:1281-1283 says that "rendered output has to read back wherever it is pasted", and the doc of the formatter says that it fails "rather than emitting output that does not read back". Output with a `Duration`, a `Radius` or a `Percentage` would no longer check. The decision itself is reasonable, and the claim that the printer knows only the entry module's declarations is right.
- **Recommendation:** Say in decision 6 that the guarantee is narrowed, and add the two comments to task 2.3 or 5.2.
- **Fix:** Decision 6 says so, and task 5.2 corrects the comments.
- **Verification:** Decision 6 says that the printer's promise no longer holds for these types, and task 5.2 corrects the comments. No requirement in `openspec/specs` makes that promise for numbers.

### ✅ Verified - RF12 Small corrections to the impact and the tasks
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - "five standard library modules and the prelude" (proposal.md:70): six modules change: design/types.nx, design/tokens.nx, color/color.nx, color/operations.nx, graphics.nx, math.nx.
  - The comment on `Percentage` in crates/nx-program/src/prelude.nx:18-19 says that a number without `%` "is a warning". Task 3.1 mentions only the comment in `types.nx`.
  - Task 2.3 removes "the code that ties it to the prelude". `has_prelude_percentage` has to stay: the errors for `50%` at a type without units use it to suggest `Percentage` (infer/units.rs:896, 1023).
  - Decision 3's table doesn't mention visualizer hints. `<ValueChoice value=250 />` for a `Duration` stays a plain number, and `250ms` there is an error, since `value` is an `object`.
- **Recommendation:** Correct these. One table row covers the last.
- **Fix:** All four corrected.
- **Verification:** The proposal counts the prelude and four libraries, task 3.1 names the comment in `prelude.nx`, task 2.3 keeps `has_prelude_percentage`, and the table has a row for `ValueChoice`.

## Questions
- Should every type whose only unit is `px` need it, or only those with an ambiguous plain number? See RF6.

## Checked and found fine
- Every MODIFIED requirement holds the full current text; the diffs show only intended edits.
- `Percentage`'s warning already reaches: properties, defaults, arguments, results, `let`s, state, `T.State`, actions, `.Update`, `with { }`, environment defaults, `provide env.x=`, `provide env with { }`, `env.Update` with a nested path, lists, content, match arms, `for`, ranges, positional records (in a comparison too), type arguments, and implicit cases. `0`, computed values, names, match patterns and `where` bounds behave as decision 3 says; patterns and bounds refuse a suffix.
- Aliases of aliases keep units and intersect constraints, so `Progress` and `Delay` can work as described.
- Joined types: units compare by name and factor, so "optional when they are on any side" needs only a rule for the flag.
- Visual offers tokens by the alias's name (value-suggestions, "A named value matches a key by its type"), so a separate graphics type would lose `env.radius.md`, as decision 4 says.
- The IR carries no units. The palette has 55 `c.oklch(…)` calls. ReachMe uses 0.14.0, from before units.
- `optional` before `units` after a type or a `where` clause has no ambiguity except RF3.
- An error rather than a warning, `optional` as the opt-out and needed by default all fit the owner's request. I would keep them.

## Summary
- The rule is sound, and the existing walk for `Percentage` covers nearly all the places it needs. Fix RF1 and RF2 before implementation: RF1 lets some numbers through without any report, and RF2 leaves two viewer requirements in contradiction. RF3 to RF5 are short edits, and RF6 is a decision for the owner.

## New Findings Discovered During 2026-12-28 09:40 Verification

### ✅ Verified - RF13 At a site where `%` has another meaning, a stand-in for a percentage can't be written at all
- **Severity:** Medium
- **Confidence:** High on today's behavior (tried); the rest follows from the text
- **Evidence:** With `discount` an optional `Percentage`, take `{(discount ?? 20) * 2}` at `type RgbChannel = float64 units { %=2.55 }`, or at the union `Len` of the delta.
  - The delta makes `20` and `0.2` there a `missing-unit` error: each stands in for a `Percentage` in an operand, and `Percentage`'s units would read the suffix (specs/unit-literals/spec.md, third bullet). The error says to write a unit.
  - `20%` there is already an error, by the untouched "Suffixes work beside operators": "each such percentage … SHALL be an error that says how to write the number". Today it reads "`20%` would be the number 0.2 here … for the number, write `0.2`".

  So each error asks for what the other refuses. `{-(discount ?? 0.2)}` at `Len` has the same problem, through the first bullet. Today the plain number is accepted silently in all of these, because `report_scaling` calls `forget_missing_percents` first, "for the same reason" (crates/nx-types/src/infer/units.rs). Task 2.1 now says to "keep the error where `report_scaling` runs", which removes that exception with the bug of RF8.
- **Recommendation:** Add to what the error SHALL NOT cover: "a number where a percentage would be an error because `%` has another meaning at the site". Add a scenario: `{(discount ?? 0.2) * 2}` at `RgbChannel` and at `Len` reports nothing, while `{(channel ?? 128) * 2}` stays an error. In task 2.1, say that only numbers whose `%` would be read as hundredths are forgotten there.
- **Fix:** The requirement covers a stand-in only where its suffix would be accepted, with a scenario for both examples. Task 2.1 is narrowed.
- **Verification:** Read against the finding and the specs by the author of the fix, not by a separate reviewer.

### ✅ Verified - RF14 One more scenario in the current specs becomes an error
- **Severity:** Low
- **Confidence:** High
- **Evidence:** environment-values, "The record is imported under an alias" (openspec/specs/environment-values/spec.md:247), writes `<env.Update radius=<design.RadiusScale.Update md=8 /> />` with `@nx/design` and expects a value. `RadiusScale.md` is a `Radius` (crates/nx-program/src/std/design/tokens.nx:120), so `md=8` would be a `missing-unit` error. The change has no delta for that capability. The other numbers in that spec are at types of its own.
- **Recommendation:** Add a delta for that requirement with `md=8px`, and list `environment-values` in the proposal as an example-only change.
- **Fix:** Added the delta, with `md=8px`.
- **Verification:** Read against the finding and the specs by the author of the fix, not by a separate reviewer.

### ✅ Verified - RF15 The usual unit is stated without its condition in three sentences
- **Severity:** Low
- **Confidence:** High on the text
- **Evidence:** specs/viewer/spec.md, "The number editor keeps a suffix". The first sentence limits the usual unit to a value that has none, but the next ones don't repeat the limit:
  - "A property that isn't set … SHALL show it beside the field". An unset property's editor opens on its default (`defaultValue` in packages/viewer/src/editors.ts). With the default `1.5s`, that would show `1.5` beside `ms`. Today it shows `s`.
  - "A visualizer's choice SHALL be converted to it". Where the value is `1.5s`, a choice is converted to `s` today (`choicesOf`), and the requirement's first paragraph keeps the suffix. The sentence also doesn't say what happens to a choice that can't be written exactly, such as `100` at `units { turn=360 }`, which the editor may not commit without a unit.
  - "an added item" has nothing behind it: neither the viewer nor `source-edits` adds items to a list. Task 4.2 names it too.
- **Recommendation:** Say "in the unit of the value or default, or the usual unit where that has none" for the first two. Leave out a choice that can't be written exactly, or show it with the field's note. Drop the added item from the requirement and from task 4.2.
- **Fix:** The default's own suffix and the value's own suffix come first, an inexact choice isn't offered, and "an added item" is gone from both places.
- **Verification:** Read against the finding and the specs by the author of the fix, not by a separate reviewer.

## Verification Summary
- RF1 to RF12 are verified, and `openspec validate --strict` passes. Three new findings are open. RF13 should be fixed before implementation, since the spec then contradicts "Suffixes work beside operators". RF14 and RF15 are short edits. Open question 1 (RF6) is still the owner's to answer.

## New Findings Discovered During 2026-12-28 Implementation Review

**Reviewed code:** `git diff origin/main...HEAD` (94c3a6b..006d8b7) without the regenerated corpus, parser and runtime image: crates/nx-syntax, nx-hir, nx-types, nx-program/src/std, nx-language-service/src/source_tree.rs, packages/language-protocol, packages/viewer, examples, sites/website docs, specs/future.md.

**How it was checked:** about 90 small programs through `nxlang run` and `nxlang codegen`, the viewer driven in jsdom from its own test build, the tests of nx-types and nx-syntax for units, implicit cases and queries, the viewer's editing tests, and the website's code block check.

### ✅ Verified - RF16 Visual can't edit a number with its unit at an environment override or in `with { … }`
- **Severity:** High
- **Confidence:** High (tried)
- **Evidence:** The unit is now required at `env.radius.md=8px`, but the viewer doesn't know the type of that place, so it refuses the unit. Opening the value and typing `12`:

  | Written | Result |
  | --- | --- |
  | `<Card pad=5px />` | `12px` |
  | `<RadiusScale.Update md=8px />` | `12px` |
  | `<C env.radius.md=8px />`, `provide env.radius.md=7px { … }` | nothing committed, "Not a number" |
  | `<env.Update radius.md=8px font.size.md=9px />` | nothing committed, "Not a number" |
  | `<Card.Update inner.pad=7px />`, `{ base with { pad = 9px } }` | nothing committed, "Not a number" |
  | `<C env.space.md=6 />` | commits `12`, which is a `missing-unit` error |

  The field shows `8` beside `px`, so `12` becomes `12px`, and `numberProblem` rejects it because `target.units` is undefined (packages/viewer/src/editors.ts, first check). `placeOf` and `declaredType` look for the attribute's name, `env.radius.md` or `radius.md`, among the element's own properties (packages/viewer/src/edit.ts), and an update block is no element. Stepping and scrubbing fail the same way.

  The lookup is older than this change, but until now these places were written as plain numbers, which Visual could edit. Overriding spacing, radii, font sizes and durations is the main use of `@nx/design`, and after this change every valid one other than 0 is read-only in Visual. The last row also breaks "The editor SHALL NOT commit a number other than 0 without a unit there".
- **Recommendation:** Give these places their type: the source tree could carry the property's type, `units`, `unitsOptional` and bounds on the attribute node of such an override, for `placeOf` and `declaredType` to use. Its literal already has the `suffix`, the `factor` and a `type` without the alias's name. If that is too much for this change, accept the suffix that the value already has where nothing is known about the place, so that `8px` can become `12px`, and track the rest in `specs/future.md`. Add a test for an `env.` attribute, a dotted `env.Update` property and a `with` block.
- **Fix:** The checker keeps the type expected of each value where one with units is, and the source tree puts it, with its bounds and units, on the value (`place`) where no declaration in the table lists the property. The viewer reads the place from there. Tests in `source_tree_tests.rs` (`a_value_with_units_says_what_an_unlisted_place_expects`) and `editing.test.ts` ("a unit at a place its element doesn't declare") cover `env.` attributes, `provide`, dotted and undotted `env.Update` properties, `with` blocks with dotted properties and lists, plain numbers and 0. `<Card.Update inner.pad=7px />` is not among them: the checker rejects it ("Record 'Card.Update' has no field 'inner.pad'"). The source-tree and viewer deltas say it.
- **Verification:** Verified by trying it. About 60 values in jsdom, each opened, typed over, stepped or both, then written back with the service's own edit and checked again: `env.x=`, dotted and nested records, top-level and in elements inside components and conditions; `provide env.x=` and `provide env with { … }`; `<env.Update …/>`; `with` blocks, dotted, nested, chained, in lists and on an imported value; braced values, lists, optional properties, optional units, several units with factors (`5s`, `2KB`, `2h`), `float32`, `int` and negative ranges, and unions with an implicit case. Every edit kept or added the unit, kept to the type's bounds and was accepted. The one exception is a plain number at a union whose other case takes the unit, which stays as written, as the delta says. `place` was only on values that no declaration lists. At a union the node carries none, and the viewer finds the units through the case, so nothing is missing there. A name such as `env.radius.md={env.space.md}` offers no Replace with value, as before, since that needs a listed property. RF21 is what is left of the difference from a listed property.

### ✅ Verified - RF17 A number with a huge exponent makes the whole Visual view throw
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** `exactlyInUnit` writes the number out in full with `"0".repeat(exponent)` and `padStart(1 - exponent)` (packages/viewer/src/edit.ts). For `let r: R = 1.0e999999999` with `type R = float64 units { %=0.01 }`, `editTargets` throws `RangeError: Invalid string length`. The same happens for `1.0e-999999999`. `editTargets` runs over the whole tree, so one such number stops the view from drawing, not only its editor. The number is an error in the program anyway, but the view is meant to draw while the source has errors. An exponent of 50000000 doesn't throw and builds a string of 50 MB.
- **Recommendation:** Return `undefined` where the exponent is outside what a `float64` holds, for example beyond ±400, so that the number stays as written. Add it to the tests, which don't cover `exactlyInUnit` with an exponent or hex.
- **Fix:** `exactlyInUnit` returns nothing where the exponent is beyond ±400. Tested with exponents, hex and the numbers above.
- **Verification:** Verified. `editTargets` answers for `1.0e999999999`, `1.0e-999999999` and 0 with such an exponent, as a `let`, a property and an override, with and without a suffix. `1.0e400` gives 403 characters, `1.0e-7` and `1.0e21` still convert, and typing and stepping don't throw. That such a number "is an error in the program anyway", here and in the new comment, is wrong: see RF20.

### ✅ Verified - RF18 The case that the error offers isn't in scope when the union comes through an import alias
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** With `import "./lib.nx" as lib`, where `lib` has `type Len = | implicit part { value: Rate } | percent { value: float64 } units { % }` and `type Fade = { … len?: Len }`, `<lib.Fade len=0.3 />` reports "write `<Len.part value=30% />` (the same value)". Written so, it is two errors: `Len.part` isn't known, and "Nothing here says what `%` means in `30%`". `<lib.Len.part value=30% />` is accepted. At `let b: lib.Len = 0.2` the message is right, since the annotation has the alias. `ImplicitSite::case_name` spells the union as the property's declaration does (crates/nx-types/src/infer/implicit.rs). The delta says "The error SHALL offer only what is accepted there".
- **Recommendation:** Spell the union as this module can name it, with its import alias. Where the module can't name it, name the units instead of offering the element.
- **Fix:** The element has the name that the module knows the union by, `lib.Len.part` or a selective import's `S.Len.part`. Where it has none, the error says so and names the units, and doesn't offer `250s` alone, which is another value. `the_advice_names_the_case_as_the_module_can` in `percentage.rs` also checks that the offered element is accepted.
- **Verification:** Verified. I followed every choice offered under a plain import, `import … as lib`, `S.Len`, `F.Len`, two libraries that both have a `Len`, lists, `with` and `let w: lib.Len`, for `0.3` and `20`, and beside a component, a value or a parameter called `Len`: all are accepted. Where the module can't name the union, or its own type is called `Len`, the error offers nothing. One case is left, RF19.

## Implementation Review Summary
- Three findings. The checker held up: no number slipped through at any site that the delta covers, no correct program was rejected, and no number was reported twice. RF16 should be fixed before merging or accepted by the owner, since it takes away editing that works today. RF17 and RF18 are small.

### Checked and found fine
- **Sites:** properties, defaults of records, components, functions and state, arguments by position and by name in an element call, positional records and cases, lists, content, ranges at `<Range T=Duration/>`, branches, match arms, `for` bodies, `??`, function results, `with`, dotted updates, `T.Update`, `T.State`, `T.Props`, actions, `env.` attributes, `provide`, `env.Update`, conditional attributes, type arguments, aliases of aliases, imported aliases and optional types.
- **Stand-ins:** arithmetic, comparisons, `%`, nested fallbacks, a value without an annotation and a call of a function without a declared result in another module. Optional units win in a join.
- **Numbers:** hex, negated and doubly negated, exponents, `int`, `int32` and `float32`, every spelling of 0. A number that the type can't hold, or that is outside the constraint with nothing to offer, has its one error.
- **Suggestions:** apart from RF18, those I wrote back were accepted with the value the message says, among them a union's written-out case, also one declared with `( )`, in a list and beside `??`. A case that gives a unit another factor than its field's type is already an error.
- **`optional` and `units` as names:** type, field, parameter, element property, `let`, and union case, implicit or not. Half-typed clauses give one error and leave the next declaration alone.
- **Viewer** (by the code, its tests and a dump of the edit targets): converted opening, no edit without a change, cancelling a live edit back to the source's text, lists' items, a union's implicit field, a unit that another case takes, choices and Replace with value.
- **Docs and examples:** the website's 321 code blocks pass, and no example in the repository has a `missing-unit` error.

## New Findings Discovered During 2026-12-28 12:54 Verification

**Scope:** commit 9ce977e, the fix of RF16 to RF18.

### ✅ Verified - RF19 The error says the module has no name for a union that it knows by an alias
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** `lib.nx` has `type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }`, `type Part = Len` and `type W = { p?: Part }`, all exported. After `import { W, Part } from "./lib.nx"`, `<W p=0.3 />` reports "`Len.part` takes `%`, but this module has no name for `Len`". `<W p=<Part.part value=30% /> />` is accepted there, so the module does have a name. The same goes for `let w: Part = 0.3`, where the reader wrote the name. `case_element` looks only among the unions (`union_defs` in crates/nx-types/src/infer/implicit.rs), which hold no aliases. The delta says "by the name that the module knows the union by. Where it has no name for it, the error SHALL say so".
- **Recommendation:** Where no union entry is found, look for an alias in scope that leads to the union, and offer the case by it. Otherwise narrow the delta to the union's own name and drop "has no name for", for example "`Len.part` takes `%`; import `Len` to write it".
- **Fix:** Where the module has no name of its own or from an import for the union, the error uses the shortest alias in scope that leads to it, `<Part.part value=30% />`. `the_advice_names_the_case_as_the_module_can` has the case, and follows the advice. The delta says "an alias included".
- **Verification:** Verified by trying it, against the commit before. The alias is offered as `Part2.part` (an alias of an alias), `S.Part.part`, `lib.Pub.part` and `Pub.part` (where the union itself isn't exported), `Again.part` (an alias of an imported union) and as the type of a `let`, and each such element is accepted when written. The union's own name wins over an alias, and the shortest of several is used. `Len*` and `Len?` under a name aren't offered, and `<Po.part …/>` for such a name is indeed an error. A local type of the alias's name gets "no name", and a value or a parameter of that name doesn't stop the element from working. Cyclic and broken aliases of the module itself keep their errors, once each. The messages for a case written by position or by a bare name are as before, but for the shortest name where a file has two. How the aliases are resolved has a side effect, RF22.

### ✅ Verified - RF20 A large number without a unit is accepted silently
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** Found while checking RF17, whose finding and whose new comment in `exactlyInUnit` ("Past any float's range the number is an error") assume that the checker rejects such a number. The cause is older than the fix, in the change's own `accepts` and `holds` (crates/nx-types/src/infer/units.rs). At `type R = float64 units { px }`, `1.0e23`, `1.0e30` and `1.0e999` give no error at all, and the last evaluates to `inf`. At a `float32` with units, so do `16777217.0` and `1.0e11`. `holds` refuses a whole number that isn't exact at the type, so `message` finds nothing to offer, takes the number to have an error of its own, and stays silent. A real literal has no such error: only integers and numbers with a suffix have to be exact. The requirement exempts "a number that is an error because the type can't hold it", which these are not. It is RF1's silence, for numbers that hardly anyone writes with a unit.
- **Recommendation:** In `message`, stay silent only where the number does have an error of its own, that is an inexact integer or one outside the constraint. For a real number, name the type's units, since `1.0e23px` is an error too. Correct the comment. If it isn't worth fixing, say so in the delta.
- **Fix:** The error is left out only where the number is outside the constraint, or is an integer that the type can't hold, which has its own error. Any other number with nothing to offer gets the type's units: "`16777217` needs a unit here; the type takes `px`". One past the range of `float64`, whose digits are gone by then, is "this number". Test `a_number_past_exact_ones_needs_a_unit_too`. The comment in `exactlyInUnit` is corrected.
- **Verification:** Reopened: the numbers of the finding are reported, once each, also in lists, `if`, `??`, stand-ins, at a union, at types whose units have no factor 1, and beside `where finite`. Two kinds of number are left.
  1. **`-1.0e999` loses its sign.** Lowering folds the minus into the literal, so it reaches `unsuffixed_numbers_in` as `Literal::Float(-inf)` with an empty `sign`, and `format!("{sign}1e400")` makes it positive. The constraint is then checked for +∞:
     - At `type Neg = float64 where <= 0.0 units { px }`, `let x: Neg = -1.0e999` has no error and evaluates to `-inf`. So do `{b ?? -1.0e999}`, `{(-1.0e999) 0}` at `Neg*`, `float32 where <= 0.0`, and a union whose implicit field is a `Neg`. `-1.0e23` there is reported.
     - At `type Pos = float64 where >= 0.0 units { px }`, `let x: Pos = -1.0e999` has two errors at the same place, `constraint-violation` ("`-inf` is outside the constraint") and `missing-unit` ("this number needs a unit here"). The commit before gave only the first, and the delta says "that error SHALL stand alone".

     The new test has `-1.0e999` only at a type without a constraint. Take the sign from the value, for example `-1e400` where `value.0` is negative (no literal below a minus is negative itself), and add both types to the test.
  2. **An integer that the type can't hold doesn't always have its own error**, as the fix says it does. At `type Size = float64 units { px }`, `{if true { 9007199254740993 } else { 1px }}` has no error and evaluates to `9007199254740992.0`. `{b ?? 9007199254740993}`, `f({if … })` and the stand-in `{2 * (b ?? 9007199254740993)}` are silent too, as are `16777217` and `3000000000` in such a stand-in for a `float32` or an `int32`. On its own or in a list the number has its error. The commit didn't change this, and the cause isn't units: `let x: float64 = {if true { 9007199254740993 } else { 1.0 }}` is silent as well. If it isn't worth fixing here, track the exactness check for branches in `specs/future.md` and correct the text of the fix.
- **Fix:** (2) An infinite number keeps its sign, so it is checked against the constraint as it is; `a_number_past_exact_ones_needs_a_unit_too` has both types. An integer that the type can't hold is silent in a branch and after `??` at any `float64`, with units or without, so the missing exactness check is tracked in `specs/future.md` and not fixed here. That corrects the first fix's text: such an integer has its own error where it is the whole value or an item of a list.
- **Verification:** Verified by trying it, against the commit before.
  1. `-1.0e999` and `-(1.0e999)` at `float64 where <= 0.0 units { px }`, at a `float32` one and at a union whose implicit field is one now have the `missing-unit` error, once, on their own, in lists, `if`, match, `??` and below a minus. At `where >= 0.0`, `where > 10.0` and such a union they no longer have it beside the constraint's error. `-(-1.0e999)` counts as positive, and `1.0e999`, `-1.0e23` and `-(-5.0)` are as before. In a branch, a number outside the constraint has only the constraint's error at run time, `-1.0e999` now like `-5.0`.
  2. "Integers A Type Can't Hold, In A Branch" in `specs/future.md` matches what happens: both of its examples evaluate to `9007199254740992.0`, with units or without, and the same integer on its own is an error.

### ✅ Verified - RF21 An override doesn't edit with the hints that its type's alias has
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** With `type Time = float64 where finite && >= 0.0 units { ms s=1000 }` and `visualizer Time = <ValueVisualizer step=50 max=500 />`, the target of `<T t=5ms />` and of `<T.Update t=5ms />` has the step 50 and the maximum 500. That of `<Box env.slow=5ms />` and of `{base with { t=5ms }}` has neither, so it steps by 1 with no maximum. `place.type` is the type written out, `float64 where finite && >= 0.0`, without the alias, so `hintsOf` finds no visualizer. Nothing invalid is written, and these places had no hints before this change either. The deltas don't say that they lack them. `@nx/design` has no such hints, so only a document's own aliases are affected.
- **Recommendation:** Track it in `specs/future.md`, or let `place` carry the editor hints of the property's declared type.
- **Fix:** Tracked in `specs/future.md`, as recommended: the checker's types don't have the alias's name.
- **Verification:** Verified. "Editor Hints At Overrides" in `specs/future.md` says what is missing, where and why, and matches the finding.

## Verification Summary
- RF16, RF17 and RF18 are verified by trying them. The tests for them pass: `unlisted_place`, all of `percentage` and the viewer's `editing.test.js` (153). `openspec validate` wasn't run again, since the command isn't installed here.
- Three new findings are open, all Low. None writes an invalid number from Visual or rejects a correct program, and none has to hold up the merge.

## New Findings Discovered During 2026-12-28 13:15 Verification

**Scope:** commit 4f09c44, the fix of RF19 to RF21. Compared with a build of the commit before it.

### ✅ Verified - RF22 A plain value at a union resolves every alias in scope, which drops errors and costs time
- **Severity:** Low
- **Confidence:** High (tried)
- **Evidence:** `read_value_at_union` builds `case_element` for each plain value at a union with an implicit case, before `note_missing_unit` decides whether anything needs a unit (crates/nx-types/src/infer/implicit.rs). So this runs for correct values too, and at unions that have no units at all.
  - **Lost errors.** Where the module has no name for the union, `visible_union_alias` resolves every alias in scope, drops what that reports and keeps the results in the cache. `type_from_type_ref_in_quietly` rolls the cache back for this reason: "A quiet resolution has to leave no trace". With `export type Pa = Len*`, `export type Many = Pa*` and `Fade` in `lib.nx`, take

    ```nx
    import { Fade, Many } from "./lib.nx"
    let g = <Fade len=0 />
    type R = { q?: Many }
    ```

    The commit before reports `second-occurrence-suffix` at `main.nx:3:12`. Now `main.nx` has no error, though nothing is wrong with `len=0`. The same goes for a union case's field, an action's field, a component's property and `<Range T=Many …/>`. `lib.nx` still has its own error, so no broken program passes. Aliases declared in the module aren't affected, since they are resolved first.
  - **Time.** `visible_union_name` now goes through all of the module's type bindings and resolves each one that it passes, for each value, where a map of the unions was searched before. In a release build, a file of 4000 plain values and a plain import takes 1.08 s to check instead of 0.22 s with 800 other types in the library, and 0.35 s instead of 0.19 s with 100. None of its values needs a unit. 3000 `<g.Rectangle … fill=#0000ff/>` take 0.71 s instead of 0.57 s.
- **Recommendation:** Work the name out only for a number that is noted as lacking its unit, or in `report_missing_units`, once per union. There every other resolution is done, so nothing is lost. Otherwise restore `resolved_type_aliases` in `visible_union_alias`, as `type_from_type_ref_in_quietly` does, and keep the name per union. Add the example above as a test.
- **Fix:** The case is written out in `report_missing_units`, only for a number that lacks its unit in it, and the alias cache is rolled back as in `type_from_type_ref_in_quietly`. `the_advice_names_the_case_as_the_module_can` checks that `Many` keeps its error beside `len=0` and beside `len=0.3`.
- **Verification:** Verified by trying it, against builds of the two commits before.
  - **Lost errors.** `Many` keeps its `second-occurrence-suffix` beside `len=0`, `len=0.3` and a plain value at a union without units, before or after them in the file, and also at a union case's field, an action's field, a component's property and `<Range T=Many …/>`. In 1248 generated programs, all errors but `missing-unit` are those from before aliases were looked up. The lookup now runs in `finish`, after every other resolution.
  - **Time.** `read_value_at_union` only copies the case's name, and `report_missing_units` looks up a name only where a unit has to be written in the case. 4000 correct values take 0.25 s with 800 other types in the library, where they took 1.84 s, and 0.24 s with 100, where they took 0.41 s. That is what they took before the lookup. A file with 4000 numbers that lack their unit is about as slow as it was (2.2 s with 800 types, or 1.7 s instead of 1.25 s with 800 aliases, which are now resolved for each number). That is under half a millisecond for each error, so it isn't a finding.
  - **Messages.** They are the same as in the commit before in 1908 generated programs: a union known by its name, an alias, a namespace or not at all, and numbers on their own, negated, in nested `??`, `if`, match, `for` and lists, at properties, defaults, parameters, positional records, content, state and `with`. The units and the case of a number are always replaced together, so one that is reached twice can't mix two unions. No program was found that reaches a number through two unions.

## Verification Summary
- RF19 and RF21 are verified. RF20 is reopened: a negative number past the range of `float64` is taken for a positive one, and an integer that the type can't hold is still silent in a branch or after `??`.
- One new finding, RF22, Low. Neither RF20 nor RF22 rejects a correct program.
- `unit_literals` (38) and `percentage` (15) pass. `openspec validate` wasn't run, and neither were the viewer's tests: in the viewer only a comment changed.

## Verification Summary (2026-12-28, commit 1945f2b)
- RF20 and RF22 are verified. The second part of RF20 is tracked in `specs/future.md`.
- No new findings, and none is open.
- `unit_literals` (38) and `percentage` (15) pass. `openspec validate` wasn't run, since the command isn't installed here.
