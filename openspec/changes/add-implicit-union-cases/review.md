# Review: add-implicit-union-cases

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/implicit-union-cases, specs/discriminated-unions, specs/unit-literals, specs/graphics-library, specs/source-tree, specs/viewer, specs/editor-syntax-highlighting  
**Reviewed code:** none exists yet (spec review before implementation). Design claims were checked against `crates/nx-types/src/infer/units.rs`, `crates/nx-types/src/infer.rs` (`check_typed_binding_for`, `check_content_binding`, `type_if`/`type_array`/`type_coalesce`, join records), `crates/nx-types/src/check.rs` (rewrite order), `crates/nx-hir/src/components.rs` (rewrites), `crates/nx-codegen/src/builder.rs` (`ResolvedUnionCase`, `For`), `crates/nx-syntax/grammar.js`, and against main's behavior with probes on the built wasm (`/tmp/review5/p1.mjs` … `p6.mjs`).

## Findings

### 🟢 Verified - RF1 A value whose type the checker doesn't know is "kept", so it reaches the union as a bare number with no error
- **Severity:** High
- **Evidence:** The spec says a value that satisfies the union is kept and any other is read at the field. A value of unknown type satisfies every site today (`infer.rs:7306-7323`, `type_satisfies_expected` on `Type::Error`), so it is kept. Two everyday sources of such values, both probed on main with no diagnostic:
  - A value another module exports without an annotation: `b.nx` has `export let size = 12`, and `<Box width={size} />`, `width={size * 2}`, and even `width={label}` with `export let label = "x"` are all accepted at `width?: Length`.
  - A record or union-case default that reads a sibling field: `type R = { n: float64 = 3  w: Length = {n} }` and `w: Length = {n * 2}` are accepted (so is `n: string`).

  With an implicit case the author expects `Length.px` here; they get a raw number in a `Length` slot at run time, and `{if a { size } else { 50% }}` gives a raw number in one branch and a case in the other. It is the owner's main case (computed values), and it fails silently. The claim "no accepted program changes meaning" still holds, since these are accepted today and stay as they are.
- **Recommendation:** Add a requirement and scenarios for a value of unknown type at a union with an implicit case. Either report it and ask for an annotation (as `unit-literal-without-type` does for a suffix beside such a value, `check.rs:321-349`), or resolve sibling-field types before checking record and case defaults and report only the imported case. Add tasks and tests for both sources.
- **Fix applied:** Added the requirement "A value of unknown type is not passed through" and design decision 8: an unannotated imported value is an error that asks for the annotation, and a default knows its sibling fields' types (task 2.3a). The proposal names the one kind of program this newly rejects.
- **Verification (2026-12-25):** The new requirement and decision 8 close the silent pass-through: an imported value without an annotation, and whatever is computed from it (`size * 2`, `v.a`, a branch, a loop over it), is unknown today (probed) and is now reported; a default gets its siblings' types; task 2.3a covers both. Component, parameter, state and environment defaults already know their siblings (probed), and library values, environment values and parameters are always annotated. A call of a function with no declared result is a type variable, not unknown, and is an error at every typed site already. What the fix says it newly rejects is incomplete: RF10.


### 🟢 Verified - RF2 Element text at a union with an implicit string case is not specified, and the rules as written would accept it
- **Severity:** Medium
- **Evidence:** The proposal lists element text (`<Button>Save</Button>`) as a non-goal, but the spec applies the rule "at every site where numeric widening does", which includes a content property, "for any expression". A text run is a `string` expression at the content site: today `<B>Save</B>` at `content c: Lb` reports "expects Lb, found string" from `check_typed_binding_for` (`infer.rs:7111`), the same call the new rule extends. With `implicit text { value: string }` it would become `Lb.text`, and `<B>Save {n} now</B>` at `Lb+` would become three separate cases. No requirement or scenario says text runs are excluded, or that `<B>{"Save"}</B>` is accepted while `<B>Save</B>` is not.
- **Recommendation:** State in `implicit-union-cases` that a text run is not read as an implicit case (a braced string in content is), with a scenario for each and the diagnostic to show. Or decide the single-run case now and drop it from the non-goals.
- **Fix applied:** Text runs are excepted in "A plain value at a union is its implicit case", with the "Element text" scenario; a braced string is accepted.
- **Verification (2026-12-25):** The main requirement excepts a text run and accepts a braced value, the "Element text" scenario has both forms and the diagnostic, task 2.6 names it, and the non-goal and "Next" agree.


### 🟢 Verified - RF3 A suffix when the implicit case's field is itself a union is ambiguous, and the `%` exception contradicts "as if written at the field"
- **Severity:** Medium
- **Evidence:** The unit-literals delta reads a suffix at the implicit case's field "when … the field's type declares that unit". With `Insets = | implicit all { value: Length } | none`, a union doesn't declare units, its cases list them. So `padding=20px` and `padding=5%` could be read either way: by decision 2 they are `value=20px` at the field and work; by decision 6 the reader may take them as a second step. Today both are "`Insets` has no unit `px`" (probed). The only "Two steps" scenario covers `padding={w}` and `padding=20`. Separately, "equal in every respect to … written at the implicit case's field" is false for `50%` at `implicit px { value: float64 }`: at the field, `value=50%` is 0.5, and at the union it is an error. The exception is sound, but the main requirement doesn't mention it.
- **Recommendation:** Say whether a suffix that the field's union lists is accepted (recommended: yes, it is one implicit step, and `padding=20px` is what an author writes after `padding=20` fails), with scenarios for `20px`, `5%` and a unit neither declares. In "A plain value at a union is its implicit case", except suffixed literals and point to the unit-literals rule. Make the unknown-unit message list the units the implicit field accepts too.
- **Fix applied:** Decided the other way from the recommendation: a suffix also takes one step, so `padding=20px` is an error like `padding=20`. Accepting one and not the other would be harder to explain. The unit has to be declared by a numeric field type. Scenarios added; suffixed literals are excepted in the main requirement; the message lists the field's units.
- **Verification (2026-12-25):** Consistent and unambiguous as decided: the main requirement sends a suffixed literal to `unit-literals`, whose delta reads it at the implicit field only for a numeric type with that unit; design decisions 6 and 7 and the scenarios for `20px` at `Insets`, `1.5s` and `50%` agree, and the delta keeps the whole main requirement. Two wording points, neither reopening it: "declares that unit" should read "has that unit", since an alias of an alias has units it doesn't declare (`type D2 = Seconds`, probed); and for `padding=20px` the message this specifies is "`Insets` takes no units", which should point to `<Insets.all value=20px />`.
- **Later change (2026-12-25):** Both reviews found the decision wrong for authors, so it is reversed: `padding=20px` and `padding=5%` are read at the field, since the suffix says which `Length` it is and only one step is implicit. `padding=20` stays an error. The delta says "has that unit", and the message lists the field's suffixes.
- **Verification (2026-12-25, second pass):** The reversed rule is consistent. The `unit-literals` delta reads a suffix no case lists at the implicit field when the field is a numeric type that has the unit or a union with a case that lists it; the "field is a union" scenario (`20px`, `5%`, `20kg`), the `Hide` and `%` scenarios, design decisions 6 and 7, and the "Two steps" scenario (`padding=20` an error) all agree, and it is one implicit step: the suffix selects the inner case by its `units` list, never through the inner union's implicit case, so a suffix that only the inner union's own implicit field has stays an error. No normative text says the opposite. Wording left over, none of it changing the rule: the proposal's non-goal "going through two unions in one step" should say "two implicit cases", since `padding=20px` does pass two unions; task 2.4 and the proposal's `unit-literals` line still say the field "declares" the unit and don't name the union-typed field; design decision 7 says "a numeric type that declares it" where the delta says "has"; and no task names tests for the `unit-literals` delta's scenarios (2.7 names only `implicit-union-cases`). What editors do with such a literal is not covered: RF12.


### 🟢 Verified - RF4 Function values are a "site where numeric widening does" apply, and can't be converted
- **Severity:** Medium
- **Evidence:** Function results are covariant with widening today: `let <K n:int />: int = {n}` binds at `<function n:int />: float64` (probed, no diagnostic). By the spec's wording, a function returning `float64` would then bind at `<function … />: Length`; today it is "the result float64 is not Length". The checker's rewrite replaces an expression with a case and can't wrap a function value, and the design doesn't mention function types.
- **Recommendation:** State that function-type compatibility is unchanged: a result is read as an implicit case only where the function's own declared result is the union. Add a scenario that a function returning `float64` is still rejected at a function type returning `Length`, with a message that names the implicit case.
- **Fix applied:** Function values are excepted, with the "A function result" scenario.
- **Verification (2026-12-25):** Function values are excepted in the main requirement with the "A function result" scenario; a function's own declared result is still a site, as the "Defaults, results and arguments" scenario shows.


### 🟢 Verified - RF5 Item-by-item conversion written as a `for` leaves its key and its binding unspecified
- **Severity:** Medium
- **Evidence:** Design decision 5 rewrites `{xs}` to `for x in xs { <Length.px value={x} /> }` and says nothing else is needed. But `type-keys` ("A for loop without a key takes the key of its item type") gives a hand-written `for` over a keyed record or union a key, recorded during inference in `loop_keys` by the `for`'s expression id (`infer/keys.rs:419`, read in `nx-codegen/src/builder.rs:2232`). A `for` the rewrite makes after inference has no entry, so for `implicit one { row: Row }` with a keyed `Row`, `items={rows}` and the long form give different IR, against "An implicit case leaves no trace". The loop also needs a binding name that can't capture or be captured (the builder resolves by name, `builder.rs:2215`), and the field's runtime constraint check has to be made by the rewrite, since `constraint_checks` are applied by id before it. The spec only says "item by item, as widening is", and widening uses an element-wise `Widen` wrapper, not a loop.
- **Recommendation:** Specify the long form the sequence case equals (a `for` with no key, or with the item type's key) and add the IR-equality test for a keyed field type and for a constrained field. In the design, say how the loop's name is chosen and where its check and key come from. Consider an element-wise wrapper node instead if keys make the loop awkward.
- **Fix applied:** The sequence case is defined as equal to a written `for`, with the item type's key; IR scenario for keyed and constrained fields; the loop's name and key are in design decision 5 and task 2.3.
- **Verification (2026-12-25):** The sequence case is defined as a written `for` over the leaf, whose default key is its item type's (`type-keys`, "A for loop without a key takes the key of its item type"), and a `for` keeps `?` and `+` (probed), so the optional scenarios hold. The IR scenario covers a keyed and a constrained field; design decision 5 and task 2.3 give the name and the key. The design doesn't say that the rewrite makes the field's runtime check on the loop variable; the IR scenario forces it. The key has a consequence nobody states: RF11.


### 🟢 Verified - RF6 Design decision 8's "run after the others" is not enough to implement from, and task 2.2 misses sites that bypass the walk
- **Severity:** Low
- **Evidence:** Checked against `check.rs:356-480`:
  - `apply_constraint_checks` is documented as last and swaps by id (`components.rs:941-971`). The implicit swap has to follow it so the field's check ends up inside the case, and it must re-key what that pass re-keys (`range_for_expressions`, `loop_keys`) plus `unit_literals` for editors.
  - Join lifts and widenings repoint the parent and keep the child's id (`components.rs:886`), so a lifted leaf correctly becomes `[case(value)]` only if the case takes the leaf's id. This works with the design, but should be said.
  - A leaf needs two types during checking: its own (for the moved node) and the case (for re-typing the join; `type_if` reads `recorded_type` of the branch, `infer.rs:1368`). `resolve_units` returns at once when the recorded type isn't pending (`units.rs:64-67`) and `settled_at` only calls it for pending types, so the walk's entry condition changes for every caller.
  - Content with several items doesn't go through `check_typed_binding_for`: it calls `settled_at` per item and then `convert_literals_in` and `type_satisfies_expected` (`infer.rs:7126-7160`).
  - After the swap two expressions share one span, which `expr_at(span)` lookups in the language service meet (`source_tree.rs:2175`).
- **Recommendation:** In design decision 8, give the order (after constraint checks, re-keying the same maps), the side table for the leaf's converted type, and the span rule. In task 2.2, name the sites that don't use `check_typed_binding_for`. Add IR-equality tests for a lifted leaf (`{if a { n } else { xs }}` at `Length+`) and for multi-item content.
- **Fix applied:** Design decision 9 and tasks 2.2 and 2.5 spell out the order, the entries to move, the two types of a leaf, the shared span and the two paths that skip the walk.
- **Verification (2026-12-25):** Checked against `check.rs:356-480`, `components.rs:941-971` and `units.rs:59-142`: design decision 9 gives the order (after `apply_constraint_checks`), the entries to move, the leaf's two types and the span rule, and names the two paths that skip the walk; tasks 2.2, 2.5 and 2.7 follow.


### 🟢 Verified - RF7 Visual gets no suggestions for the plain value, and can't reach it from another case
- **Severity:** Low
- **Evidence:** `value-suggestions` keys a property by its declared type ("a record, union or action type … SHALL have that type as its key"), so at `fill: Paint` only `Paint` values are suggested. Once `fill={env.colors.accent}` is valid, color tokens are what an author wants there, and no delta covers it. The viewer delta covers only a literal that already is the implicit case; nothing says how the reader gets from `fill=none` or `width=auto` to a color or a number.
- **Recommendation:** Add a `value-suggestions` delta (a site with an implicit case also offers values that match the field's key), or list it under "Next". Add a viewer scenario for changing another case to a plain value, or state that it is left to Source.
- **Fix applied:** Suggestions, and going from another case to a plain value, are listed as non-goals and under "Next"; a viewer scenario says the choices are unchanged.
- **Verification (2026-12-25):** Suggestions are a non-goal and under "Next"; going from another case to a plain value is under "Next" and in the viewer scenario "Another case keeps its editor".


### 🟢 Verified - RF8 Diagnostics for near misses are underspecified
- **Severity:** Low
- **Evidence:**
  - Today `width="wide"` adds "a quoted string is never a member of Length?, so write the bare form, one of: auto, px, percent" (probed). The new message is specified without saying what happens to this hint; with an implicit string case the hint is false.
  - `n: float64?` at a required `Length`, or `xs: float64+` at `Length?`, is converted item by item and then fails on occurrence. The spec doesn't say which message appears, and "expects Length, or a float64 for `Length.px`, found float64?" would mislead.
  - `place=center`, where the implicit field is an enum union, is rejected by "a bare name SHALL select only a case of the expected union". No hint to write `{Align.center}` is required.
- **Recommendation:** Add a scenario for each with the wording the diagnostic must have.
- **Fix applied:** "A mismatch names the implicit case" covers the string hint and a value that may be empty; `place=center` is under "Next".
- **Verification (2026-12-25):** The mismatch requirement keeps the bare-name hint only where it is true, the "may be empty" scenario names `??`, and `place=center` is under "Next". A sequence at a single site (`xs: float64+` at `Length?`) has no scenario; the same rule covers it.


### 🟢 Verified - RF9 Scenarios are missing for several sites and forms the requirements name
- **Severity:** Low
- **Evidence:** The requirements cover content, match arms, the body of `for`, a block's result, unions the file doesn't import, and "every site where numeric widening does". The scenarios test properties, record defaults, `let`, results, arguments, `if`, lists and `??` only. Sites that today reject a number and are not covered: `b with { width=12 }` ("Field 'width' of 'B2.Update' expects Length", probed), an environment default and `provide env.gap=12`, component state, an applied type parameter (`<Pair T=Length a={l} b=120 />`, probed as rejected today), and content (`<W>{n}{2fr}</W>`, "found object+" today). The reach list also omits `let … in` and `provide` bodies, which the existing walk passes through (`units.rs:137-139`).
- **Recommendation:** Add one scenario per site and form, including an imported union used in a file that doesn't import it, and align the reach list with the walk.
- **Fix applied:** Scenarios added for content, updates, state, environment values, type arguments, an unimported union, match and `for`; the list of forms includes `let … in` and `provide`.
- **Verification (2026-12-25):** A scenario exists for each site and form listed, and each is valid NX: on main the plain forms parse and fail only on the type, and the suffixed forms are accepted (probed for the type argument, `with`, state, environment default and override, match, `for` and content). "`let … in`" is not an NX term; the form meant is a `let` inside braces, `{let m = n * 2  m}`.


### 🟢 Verified - RF10 The new requirement rejects more programs than the proposal and design decision 8 name
- **Severity:** Medium
- **Evidence:** Design decision 8 says the type is unknown for another module's unannotated export, and that a default reading a sibling "is the other place". There is a third, in one file, probed on main with no diagnostic: a top-level value or an environment default that reads an unannotated value declared later in the file.
  - `let a: Box = <Box flag={v} />` followed by `let v = 12` is accepted at `flag?: boolean`; with `let v` first it is "expects boolean?, found int". `unit-literals` already says so ("read … in the initializer of a value declared before it").
  - So `let card: Box = <Box fill={brand} />` followed by `let brand = <Paint.color … />`, or a gradient, is accepted today with a value of the right type, and becomes an error (not run here). The annotation does fix it (`let brand: Paint = …` is known in either order, probed). Reads inside a function or component body are not affected.

  The proposal says "One kind of program becomes an error: … that another module exports". A second kind follows from "A default … SHALL know that field's declared type", which is not limited to marked unions: `type R = { n: string = "a"  flag: boolean = {n} }` and `{ n?: float64  w: float64 = {n} }` are accepted today and become type errors.
- **Recommendation:** Name both in the proposal and in design decision 8, and add a scenario and a test for the same-file case (the unannotated value below its reader, at `fill` with a `Paint`). Or type top-level values in dependency order in this change, which leaves only the imported case. Say whether a wrongly typed sibling default becoming an error is intended (it should be) and list it under what changes.
- **Fix applied:** The proposal and design decision 8 name both: a value declared later in the file, with a scenario, and a sibling default of the wrong type.
- **Verification (2026-12-25):** The proposal lists both kinds of newly rejected program, design decision 8 names the three places a type is unknown, the "A value declared later in the file" scenario covers the same-file case with its fix, and tasks 2.3a and 2.7 cover the report and the test. The scenario uses a number at `width`; the `Paint` case that is accepted today is named in the proposal only, and the wrongly typed sibling default has no scenario, though the requirement's last sentence covers it. Not rechecked by a probe (no builds in this pass).


### 🟢 Verified - RF11 The loop made for a sequence takes the item type's key, so repeated items fail at run time in a loop nobody wrote
- **Severity:** Low
- **Evidence:** "`{xs}` SHALL be equal to `{for x in xs { <Case field={x} /> }}`, whose key is the item type's own". A keyed `for` fails on a repeated key: `reactive-runtime`, "An item whose key equals the key of an earlier item of the same run SHALL fail the computation with `nx-ir-duplicate-key`", with a message that names the type and suggests writing `for m, i in members key i`. So with `implicit one { row: Row }` and a keyed `Row`, `items={rows}` fails in a session when `rows` holds the same row twice. The same list given to a `Row+` property is passed as it is, and a list of data may repeat. The author has no loop to add `key i` to, and each key costs fuel that the plain form doesn't show. The items are case values, not component instances, so the key keeps no state.
- **Recommendation:** Make the loop positional, as `for x, i in xs key i` is, and say so in the requirement, design decision 5 and task 2.3; the IR scenario then compares with that form. Or keep the key, add a scenario for a repeated item, and require a message that tells the author to write the loop out.
- **Fix applied:** The loop has no key and matches by position; requirement, design decision 5, task 2.3 and the "A repeated item with a key" scenario say so. The IR scenario now uses unkeyed items.
- **Verification (2026-12-25):** The requirement says the items match by position whatever `key` clause their type has, design decision 5 and task 2.3 say the loop has no key and that the field's check is on its variable, and the repeated-item scenario is there. A `for` with no key is an existing IR form (`type-keys`, "No key means position"), and a loop made after inference has no `loop_keys` entry, so this is also the simpler thing to build. "An implicit case leaves no trace" carries the matching exception, and its sequence scenario compares unkeyed items, where the written loop has no key either. No text still gives the loop the item type's key; `loop_keys` in design decision 9 is about entries of written loops.


### 🟢 Verified - RF12 Editors are not specified for a suffixed literal that is read through the implicit case's field
- **Severity:** Low
- **Evidence:** `hide=1.5s` at `Hide` and, since the later change to RF3, `padding=20px` and `padding=5%` at `Insets` are suffixed literals that become the implicit case. Three editor rules meet there and disagree or say nothing:
  - The viewer delta says "a literal read as that case … SHALL be written back without a suffix", with bounds from "the case's field". Read literally, stepping `hide=1.5s` writes `hide=2.5` (milliseconds), and editing `padding=20px` writes `padding=20`, which is an error. The main `viewer` spec ("The number editor keeps a suffix") says the opposite for any suffixed literal. Only the requirement's title ("A plain value") says which wins. The bounds should be those of the field the suffix selects (`Length.px`'s `value`), not `Insets.all`'s `value: Length`, which has none.
  - `source-tree` says a union site's suffixed literal carries "the case it selects" (`Length.px`, a case of another union than the site's), and the delta says a literal read as an implicit case carries "the case it became" (`Insets.all`). The node has one of each here, and the protocol types of task 4.1 need to know.
  - The number editor accepts "another suffix the type accepts, as the source tree lists them", and the declaration table lists units for "a property whose type has units". Nothing says a property typed `Insets` or `Hide` lists the suffixes of its implicit field, so typing `5%` over `20px` would be refused in Visual though the checker accepts it.
- **Recommendation:** In the viewer delta, limit "written back without a suffix" to a literal written without one, and say that a suffixed literal there follows "The number editor keeps a suffix", with bounds from the field the suffix selects. In the source-tree delta, say what the node of `padding=20px` carries (both cases, outer then inner) and that a site's suffix list includes those read at its implicit case's field. Add a scenario for each, and to hover if it should show both cases.
- **Introduced by:** the `Hide` rule in part; widened by the later change to RF3.
- **Fix applied:** The viewer delta keeps a written suffix, with the bounds of the field it selects; the source-tree delta says which cases the node carries and that the site lists those suffixes. A scenario for each. The wording leftovers noted under RF3 are fixed too.
- **Verification (2026-12-25, third pass):** All three points are closed, and the deltas agree with each other and with the main specs. The viewer delta writes back without a suffix only what was written without one, and sends a suffixed literal to "The number editor keeps a suffix"; the `hide=1.5s` scenario gives `hide=2s`. "A suffix the site accepts" is the list the source-tree delta now defines (the site's suffixes include those read at its implicit case's field, with `px` and `%` at `padding`), which matches what the `unit-literals` delta accepts. The node carries the implicit case and what the suffix gives at the field, a factor or the inner case, so the main `source-tree` sentence "the case it selects" and the delta's "the case it became" no longer compete. The leftovers under RF3 are fixed (proposal, design decision 7, tasks 2.4 and 2.7). Small things left, none blocking: "the field its suffix selects" has nothing to select when the field is numeric (`1.5s` at a `Duration`); it then means the implicit case's field, with bounds divided by the factor as the main requirement says. Hover has no text or scenario and is left to task 4.1, as is the shape and order of the two cases in the protocol. No viewer scenario types `5%` over `padding=20px`; the requirement's text covers it.


### 🟡 Fixed - RF13 The design gives Zig a reason that its language reference doesn't give
- **Severity:** Low
- **Evidence:** "How others do it" in `design.md` says "Zig doesn't convert plain values to its tagged unions, partly because a later change to the union could quietly change which case a value becomes." The first half is right: Zig coerces a payload to an optional or an error union, and a tag to a union case that holds nothing, but not a payload to a tagged union. The reason is not Zig's own. It is what users answer on the Ziggit forum ("Why can't values be casted to unions?"); neither the language reference nor a core-team decision was found that states it. A reader, and the owner has asked what precedents exist, would take it as the language's stated rationale. The other new rows hold up: Swift promotes any value to `Optional` only; `thiserror`'s `#[from]` makes a `From` impl used by `?` and allows no other field but a backtrace; C# 15's union conversion exists from each case type and is an error when overload resolution finds no single best creation member (checked against the C# unions proposal on Microsoft Learn); Haxe's manual says implicit casts are not transitive.
- **Recommendation:** Reword to something like "Zig doesn't convert plain values to its tagged unions. The reason its users give is that a later change to the union could quietly change which case a value becomes." Design text only; no requirement changes.
- **Introduced by:** commit 21a270e8.
- **Fix applied:** Reworded as the reviewer suggests: "One reason its users give is …".



## Questions
- `specs/future.md` lists `padding=20` among the wanted forms. With `Insets.all { value: Length }` this change rejects it (one step). Is that acceptable for PortableUI, or will its `Insets` hold `float64`?
- Should a bare name reach the implicit field's enum (`place=center`)? "As if written at the field" would allow it; the spec forbids it.
- For RF1, is an error asking for an annotation acceptable for imported values, or should exported unannotated values get their types across modules first?
- Should `Paint.color` being implicit also make color tokens appear as suggestions at `fill` in Visual in this change (RF7)?

## Summary
- The design is sound and fits the checker: the site walk, per-leaf conversion and the `ResolvedUnionCase` rewrite are all implementable, and the join records are re-recorded on a second visit so re-typing on the way up works.
- "No program accepted today changes meaning" held in every probe: a number, a string or a color at a union site, a mixed `if`, list or `??`, a suffix no case lists, `l == 120` and a number pattern are all errors today, and type arguments are never inferred from values. Values of unknown type are the one class accepted today; they keep their meaning, which is the problem in RF1.
- `implicit` before the case name is a good choice: it sits where `abstract`, `external` and `content` do, matches C# and Scala, and matches NX's own use of "implicit" for conversions and imports. `default` would be confused with default values. Contextual lexing should keep `implicit` usable as a name, as `units` is today.
- Fix RF1 to RF5 in the spec before implementing; RF6 to RF9 are clarifications.
- Verification, 2026-12-25: RF1 to RF9 are verified. RF10 and RF11 are new, from the text the fixes added. On RF3, the decision reads consistently; see the note there.
- Second verification, 2026-12-25: RF3 (as reversed), RF10 and RF11 are verified. RF12 is new and Low: editors for a suffixed literal read through the implicit field. A few wording leftovers are listed under RF3.
- Third verification, 2026-12-25: RF12 is verified. RF13 is new and Low: the precedents section states a reason for Zig that comes from its users, not from the language. The other precedents added were checked and hold.

## Implementation review (2026-12-25)

**Reviewed code:** `git diff e2ea02ba..HEAD` (commits 40d5f632 to 9adff99c): `crates/nx-types/src/infer/implicit.rs`, `infer/units.rs`, `infer.rs`, `check.rs`; `apply_implicit_cases` and `implied_exprs` in `crates/nx-hir`; `crates/nx-language-service`; `packages/language-protocol`, `packages/viewer/src/edit.ts`; the grammars; the website pages; `specs/future.md`; and the spec text changed during implementation.  
**Method:** probe programs run with `nxlang run`, `nxlang codegen --target nx-ir|javascript|typescript` and `nxlang ir explain`, each short form compared with its long form; the same programs on a build of `e2ea02ba` for regressions; hover and the source tree through the Node binding. Every program below was run, and its output is what the build printed.

### 🟡 Fixed - RF14 A default is typed with fields declared after it, and with its own field, though the runtimes read a top-level value of that name
- **Severity:** High
- **Confidence:** High (run on both builds)
- **Evidence:** `bind_sibling_fields` is called with every field of the record or case before any default is checked (`crates/nx-types/src/infer.rs:8459-8468` for records, `:8589-8597` for union cases). The runtimes bind a field only once it is built, so in a default a name that is both a top-level value and a later field (or the default's own field) is the top-level value. Before this change every field was bound as unknown, which was harmless. Now the checker and the runtimes disagree on the type, in three ways.
  - A plain value reaches the union unconverted:
    ```nx
    type Length = | auto | implicit px { value: float64 } units { px } | percent { value: float64 } units { % }
    let size: float64 = 5
    type O = { w: Length = {size}  size: Length = auto }
    let root() = { <O /> }
    ```
    The checker reads `size` as the field, a `Length`, and keeps it. Output: `error m.nx::root: [nx-ir-boundary-type] Expected O.w to be an object.` The same happens in a union case (`| implicit one { w: Length = {size}  req: int  size: Length = auto }` gives `Expected U.one.w to be an object.`).
  - A value of the union is converted a second time. With `let size: Length = 50%` and `type O = { w: Length = {size}  size: float64 = 2 }`: `[nx-ir-boundary-type] Expected Length.px.value to be a number.`
  - A correct program with no `implicit` in it is refused:
    ```nx
    let size: string = "top"
    type O = { label: string = {size}  size: int = 3 }
    let root() = { <O /> }
    ```
    `e2ea02ba` prints `<O label="top" size=3 />`. HEAD: `Default value for record property 'label' expects string, found int`. Likewise `let b: int = 5` with `type U = | one { a: float64 = {b / 2}  b: string = "x" } | two` ran before and is now `Binary operator Div cannot be applied to types string and int`.
  - The reverse is still accepted and fails when it runs: `let a: string = "top"` with `type O = { a: int = {a} }` type-checks and gives `[nx-ir-boundary-type] Expected O.a to be a number.` This is the kind of default the change set out to report.

  Component props and function parameters are right already: `component <C half: float64 = {count / 2}  count: string = "x" />` with a top-level `count: int` is accepted on both builds, because those defaults see only what is declared before them. The website says the same of record fields ("A field's default may read the fields before it", `sites/website/src/content/docs/reference/syntax/types.md:458`), while the `value-constraints` delta added during implementation says "each of the record's or case's fields SHALL have its declared type, also where a top-level value shares the field's name", which is the behaviour that is wrong for later fields.
- **Recommendation:** Bind inherited fields, then each own field only after its own default has been checked, in the flattened order the runtimes use, so that a later name falls through to the module scope. Reword the `value-constraints` sentence to "each field declared before it". Add tests for a top-level value that shares the name of a later field and of the default's own field, with and without an implicit union, and one that runs them. A default that reads a later field with no top-level value of that name is the separate, older item in `specs/future.md`.
- **Fix applied (2026-12-25):** Inherited fields are in scope first, and each own field only after its default is checked, for records and for each union case. The undefined-identifier check (`crates/nx-hir/src/scope.rs`) now walks these defaults in the same order, so a later field's name with no top-level value is reported as `Undefined identifier`, and the item about it in `specs/future.md` is gone. The rule is its own requirement in a new `record-construction-validation` delta, and `value-constraints` says "declared before it". Tests: `a_default_sees_only_the_fields_before_it`, `a_default_knows_the_fields_it_reads`, and the corpus entrypoint `implicit-cases::sized`, which runs in every runtime.

### 🟡 Fixed - RF15 Generated JavaScript and TypeScript call the implied loop's variable `value`, so a case default that reads a top-level `value` gets the item
- **Severity:** Medium
- **Confidence:** High (generated code run in Node, compared with `nxlang run`)
- **Evidence:** The loop is made with the name `$value` (`crates/nx-hir/src/components.rs:1055`), and `safe_identifier` drops the `$` (`crates/nx-codegen/src/emit.rs:6258`), so the emitted parameter is the ordinary identifier `value`. Generated code fills a case's other defaults inline at the construction, inside that arrow function.
  ```nx
  type Person = { key id  id: string  w: float64 = 1 }
  let two: Person+ = { <Person id="a" /> <Person id="a" /> }
  let ada = <Person id="a" />
  let value: string = "top"
  type A2 = | implicit person { who: Person  role: string = {value} } | nobody
  let ps(q: Person+): A2+ = { q }
  let one(q: Person): A2 = { q }
  let root() = { ps(two) one(ada) }
  ```
  `nxlang run` gives `role="top"` for all three. The JavaScript target emits `nxItems(q).flatMap((value, _index) => (() => { const __nx_prop_0 = value; const __nx_field_0 = __nx_prop_0; const __nx_field_1 = value; return { $type: "A2.person", who: __nx_field_0, role: __nx_field_1 }; })())`, and running `root()` gives `"role":{"$type":"Person","id":"a","w":1}` for the two items of `ps(two)` and `"role":"top"` for `one(ada)`. The TypeScript target emits the same line. Design decision 5 says the variable "neither hides nor captures another", and "An implicit case leaves no trace" requires the same generated code as the long form; here the author wrote no loop and no name. `the_generated_code_is_the_long_forms` cannot see this, since it compares with a long form whose own loop variable is `value` after `code.replace("$value", "value")` (`crates/nx-api/tests/codegen/implicit_case_tests.rs:170-185`).
- **Recommendation:** Emit a name no NX identifier can produce and no other generated name uses, through `unique_identifier` or a reserved prefix such as `__nx_item_0`, and compare generated code with the name normalised on both sides. Add a parity case in which a default of the implicit case reads a top-level value named `value`. A loop the author writes with a variable that a default also names has the same capture; that one is older and belongs with "Generated JavaScript does not give a record default its sibling fields" in `specs/future.md`.
- **Fix applied (2026-12-25):** `safe_identifier` gives a name the compiler made, one that starts with `$`, the reserved prefix: `$value` becomes `__nx_value`. The names of a `with` rewrite (`$with0`) go the same way. `a_sequence_is_read_item_by_item` normalises to `item`, and the corpus entrypoint `implicit-cases::staffed` has a default that reads a top-level `value`; it runs in both IR runtimes and as generated JavaScript.

### 🟡 Fixed - RF16 Typing defaults by their sibling fields changes the result of programs that compile, which the proposal says cannot happen, and refuses more than it names
- **Severity:** Medium
- **Confidence:** High for the behaviour; the fix is a matter of what the owner was told
- **Evidence:** `proposal.md:34` says "No program that is accepted today changes its meaning", and lists two kinds of program that become errors. Neither statement holds for the sibling-field part of the change, with no `implicit` anywhere:
  - `type O = { a: int = 3  b: float64 = {a / 2} }` with `<O />`: `e2ea02ba` prints `b=1.5`, HEAD prints `b=1.0`. The same for an `action` (`<A />` went from `b=1.5` to `b=1.0`), and `h: float64 = {a / 4}` with `a: int = 2` went from `0.5` to `0.0`. One sentence about this was added to design decision 8 during implementation; the proposal, the requirement and the website were not changed, and no test or scenario holds the new result.
  - Newly refused, beyond "a sibling field of the wrong type": a default that reads an optional sibling (`{ a?: int  b: int = {a} }`, "expects int, found int?"; before, `<O a=1 />` gave `b=1`), one that reads a sequence (`{ a: int+  b: int = {a} }`, and `first: int = {for x in xs { x }}`), and one that reads a field typed by a type parameter (`{ T:type  v: T  w: int = {v} }`; before, `<G T=int v=3 />` gave `w=3`).
  - Newly working, which is good and also unlisted: `d: string = {"x" + c}` with `c: int` failed before with `[nx-ir-number] Operator 'add' requires numeric operands` and now gives `"x6"`.

  Each of these is the consistent result, and the same expressions already behave this way in component props and parameters. The point is that a release with this change alters output silently for the first kind.
- **Recommendation:** Say it in the proposal ("What Changes" and the sentence at line 34) and in the `value-constraints` requirement, with a scenario for the division and one for an optional sibling; add tests for both; and note it for the release's changelog as a behaviour change. Fix RF14 first, since it changes which fields a default sees.
- **Fix applied (2026-12-25):** The proposal lists the change under "What Changes" and says which programs without an implicit case give another result or an error. The new requirement has scenarios for the division and the optional field. Tests: `a_default_reads_a_field_at_its_declared_type`. The PR description and the note to the owner say it too.

### 🟡 Fixed - RF17 An undefined name in a default at a union with an implicit case is reported as a value that lacks a type annotation
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Scope checking does not report an undefined name in a record or case default, so its type is unknown and `read_value_at_union` records it in `unknown_implicit_values` (`crates/nx-types/src/infer/implicit.rs:419-424`).
  ```nx
  type R = { w: Length = {zzz} }
  ```
  Output: `Nothing says whether this is a `Length` or a plain value: its type is not known here; add a type annotation where it is declared`, pointing at `zzz`, which is declared nowhere. `w: Length = {auto}` gets the same message for a case name in braces. At a site with no implicit case both builds say `[codegen-unresolved-name] Name 'zzz' reaches no binding and no declaration`, which is at least true; in a function body the same mistake is `Undefined identifier 'zzz'`.
- **Recommendation:** Report the new diagnostic only for a name that resolves to a declaration; leave an unresolved one to the existing error, or report `Undefined identifier` for defaults as for bodies.
- **Fix applied (2026-12-25):** Fixed with RF14: an undefined name in a default is `Undefined identifier`, and the new diagnostic is not added on top.

### 🟡 Fixed - RF18 A call to a function declared later in the file without a result type is refused at such a union, which neither the proposal nor the website mentions
- **Severity:** Low
- **Confidence:** High for the behaviour; it follows from the requirement as written
- **Evidence:**
  ```nx
  let root() = { <Box width={raw(3)} height={rawL(4)} /> }
  let raw(q: float64) = { q }
  let rawL(q: float64) = { <Length.px value={q} /> }
  ```
  Both values get `Nothing says whether this is a `Length` or a plain value…`. With the two functions above `root` it compiles. The second value is a `Length` and was accepted before the case was marked, so a program that passes a `Paint` from a helper written below its use now fails. A value, as opposed to a function, read from a function body does not have this problem (`let root(): Length = { later }` with `let later = 12` below gives `<Length.px value=12.0 />`), so the rule an author meets is uneven. The proposal and design decision 8 speak of values, exports and top-level readers; `types.md` says only "annotate values you export".
- **Recommendation:** Either infer the result types of all functions before checking bodies, so that order in a file does not matter here, or say in the proposal, design decision 8 and `types.md` that a function used before its declaration needs a result type at such a union, and say so in the message ("add a result type to `rawL`").
- **Fix applied (2026-12-25):** Said in the proposal, design decision 8, the requirement with a scenario, and `types.md`. At a call, the message asks to "add a result type to the function". Inferring declarations in the order they need each other would lift it for suffixes too, so design decision 8 leaves it to a change of its own.

### 🟡 Fixed - RF19 Two diagnostics mislead
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - Content shows the converted type, a property the written one. `<Row>{o}</Row>` with `o: float64?` at `content sizes: Track+`: `expects Track+, found Track.fixed?, which may be empty`. `<Box width={maybe} />` says `found float64?`. `bind_content_at_union` passes the converted type as the written one (`check_union_occurrence(&ty, &ty, …)`, `crates/nx-types/src/infer/implicit.rs:295`).
  - The operator hint is given for ordering too. `{w < 5}` with `w: Length`: `Cannot compare types Length and int; an operator does not read a plain value as `Length.px`, so write `<Length.px value=… />``. Following it, `{w < <Length.px value=5 />}` type-checks (as it did before this change) and fails when it runs with `[nx-ir-number] Operator 'lt' requires numeric operands.` The requirement asks for the hint on a comparison of a union with a plain value; for `<`, `<=`, `>`, `>=` no way of writing the case helps.
- **Recommendation:** Keep each content item's written type for the message. Give the hint only for `==` and `!=`. Also drop the stale sentence in `bind_value` that a sibling default "is inferred before that field is in scope" (`crates/nx-types/src/infer.rs`, in the comment above `require_constraint_check`'s first use).
- **Fix applied (2026-12-25):** Content is typed before it is converted, and the message shows that type. The hint is given for `==` and `!=` only. The stale sentence is gone.

### What held up

- **Same IR and generated code as the long form** (apart from positions, the loop's name, and RF15): literals, computed values, `if`, match, `??`, lists, `for` with and without a key, sequences with a constrained and an unconstrained field, optional values at optional sites, conditional properties (`if a { width=3 }`, `if { … }`, `if s is { … }`), `with { … }` and nested paths, `.Update` records, component state defaults, handlers (`State.Update`, emitted actions, `on…` at the use), `provide env.x=`, `provide env with` bundles and `env.Update` values, environment defaults that read other values, content with several items, arguments of paren calls, element-style functions and function-typed values, parameter defaults, type arguments of generic records and components, a record or function as the field's value, an alias of the union, a union with a base, and a union the file does not import.
- **Checks:** a constant is checked at compile time and a computed value once at run time, per item for a sequence; no value was checked twice. Two steps are refused; a suffix reaches the field's own units or union; `%` is not a fraction there.
- **Unknown types:** an unannotated export, a computed value over one, a branch that holds one, and a value declared later are all reported; an annotated one converts.
- **Declarations:** every invalid form in the requirement is reported; `implicit` works as a case name in each position tried, in both grammars.
- **Editors:** hover names the case for a literal, a reference, each item of a sequence, a suffixed literal through the field, and with a constrained field (where a check node shares the span); the source tree carries `implicitCase` on literals only, both cases for `padding=2in`, and the field's bounds and units, also for a union in another module that the file cannot name.
- **Docs:** the examples in `types.md`, `graphics.md` and the style guide compile and mean what the pages say.

### Summary of the implementation review
- The rewrite itself is sound: no probe produced IR that differs from the long form, a wrong side-table entry, or a panic.
- The defects are at the edges the change touched on the way: which sibling fields a default sees (RF14, the only one that lets a value reach a runtime in the wrong shape, and a regression for programs without `implicit`), the loop variable's name in generated code (RF15), and what the owner was told about defaults (RF16).
- Fix RF14 and RF15 before merging. RF16 needs text and tests. RF17 to RF19 are small.
