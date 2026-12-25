# Review: add-implicit-union-cases

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/implicit-union-cases, specs/discriminated-unions, specs/unit-literals, specs/graphics-library, specs/source-tree, specs/viewer, specs/editor-syntax-highlighting  
**Reviewed code:** none exists yet (spec review before implementation). Design claims were checked against `crates/nx-types/src/infer/units.rs`, `crates/nx-types/src/infer.rs` (`check_typed_binding_for`, `check_content_binding`, `type_if`/`type_array`/`type_coalesce`, join records), `crates/nx-types/src/check.rs` (rewrite order), `crates/nx-hir/src/components.rs` (rewrites), `crates/nx-codegen/src/builder.rs` (`ResolvedUnionCase`, `For`), `crates/nx-syntax/grammar.js`, and against main's behavior with probes on the built wasm (`/tmp/review5/p1.mjs` … `p6.mjs`).

## Findings

### 🟡 Fixed - RF1 A value whose type the checker doesn't know is "kept", so it reaches the union as a bare number with no error
- **Severity:** High
- **Evidence:** The spec says a value that satisfies the union is kept and any other is read at the field. A value of unknown type satisfies every site today (`infer.rs:7306-7323`, `type_satisfies_expected` on `Type::Error`), so it is kept. Two everyday sources of such values, both probed on main with no diagnostic:
  - A value another module exports without an annotation: `b.nx` has `export let size = 12`, and `<Box width={size} />`, `width={size * 2}`, and even `width={label}` with `export let label = "x"` are all accepted at `width?: Length`.
  - A record or union-case default that reads a sibling field: `type R = { n: float64 = 3  w: Length = {n} }` and `w: Length = {n * 2}` are accepted (so is `n: string`).

  With an implicit case the author expects `Length.px` here; they get a raw number in a `Length` slot at run time, and `{if a { size } else { 50% }}` gives a raw number in one branch and a case in the other. It is the owner's main case (computed values), and it fails silently. The claim "no accepted program changes meaning" still holds, since these are accepted today and stay as they are.
- **Recommendation:** Add a requirement and scenarios for a value of unknown type at a union with an implicit case. Either report it and ask for an annotation (as `unit-literal-without-type` does for a suffix beside such a value, `check.rs:321-349`), or resolve sibling-field types before checking record and case defaults and report only the imported case. Add tasks and tests for both sources.
- **Fix applied:** Added the requirement "A value of unknown type is not passed through" and design decision 8: an unannotated imported value is an error that asks for the annotation, and a default knows its sibling fields' types (task 2.3a). The proposal names the one kind of program this newly rejects.


### 🟡 Fixed - RF2 Element text at a union with an implicit string case is not specified, and the rules as written would accept it
- **Severity:** Medium
- **Evidence:** The proposal lists element text (`<Button>Save</Button>`) as a non-goal, but the spec applies the rule "at every site where numeric widening does", which includes a content property, "for any expression". A text run is a `string` expression at the content site: today `<B>Save</B>` at `content c: Lb` reports "expects Lb, found string" from `check_typed_binding_for` (`infer.rs:7111`), the same call the new rule extends. With `implicit text { value: string }` it would become `Lb.text`, and `<B>Save {n} now</B>` at `Lb+` would become three separate cases. No requirement or scenario says text runs are excluded, or that `<B>{"Save"}</B>` is accepted while `<B>Save</B>` is not.
- **Recommendation:** State in `implicit-union-cases` that a text run is not read as an implicit case (a braced string in content is), with a scenario for each and the diagnostic to show. Or decide the single-run case now and drop it from the non-goals.
- **Fix applied:** Text runs are excepted in "A plain value at a union is its implicit case", with the "Element text" scenario; a braced string is accepted.


### 🟡 Fixed - RF3 A suffix when the implicit case's field is itself a union is ambiguous, and the `%` exception contradicts "as if written at the field"
- **Severity:** Medium
- **Evidence:** The unit-literals delta reads a suffix at the implicit case's field "when … the field's type declares that unit". With `Insets = | implicit all { value: Length } | none`, a union doesn't declare units, its cases list them. So `padding=20px` and `padding=5%` could be read either way: by decision 2 they are `value=20px` at the field and work; by decision 6 the reader may take them as a second step. Today both are "`Insets` has no unit `px`" (probed). The only "Two steps" scenario covers `padding={w}` and `padding=20`. Separately, "equal in every respect to … written at the implicit case's field" is false for `50%` at `implicit px { value: float64 }`: at the field, `value=50%` is 0.5, and at the union it is an error. The exception is sound, but the main requirement doesn't mention it.
- **Recommendation:** Say whether a suffix that the field's union lists is accepted (recommended: yes, it is one implicit step, and `padding=20px` is what an author writes after `padding=20` fails), with scenarios for `20px`, `5%` and a unit neither declares. In "A plain value at a union is its implicit case", except suffixed literals and point to the unit-literals rule. Make the unknown-unit message list the units the implicit field accepts too.
- **Fix applied:** Decided the other way from the recommendation: a suffix also takes one step, so `padding=20px` is an error like `padding=20`. Accepting one and not the other would be harder to explain. The unit has to be declared by a numeric field type. Scenarios added; suffixed literals are excepted in the main requirement; the message lists the field's units.


### 🟡 Fixed - RF4 Function values are a "site where numeric widening does" apply, and can't be converted
- **Severity:** Medium
- **Evidence:** Function results are covariant with widening today: `let <K n:int />: int = {n}` binds at `<function n:int />: float64` (probed, no diagnostic). By the spec's wording, a function returning `float64` would then bind at `<function … />: Length`; today it is "the result float64 is not Length". The checker's rewrite replaces an expression with a case and can't wrap a function value, and the design doesn't mention function types.
- **Recommendation:** State that function-type compatibility is unchanged: a result is read as an implicit case only where the function's own declared result is the union. Add a scenario that a function returning `float64` is still rejected at a function type returning `Length`, with a message that names the implicit case.
- **Fix applied:** Function values are excepted, with the "A function result" scenario.


### 🟡 Fixed - RF5 Item-by-item conversion written as a `for` leaves its key and its binding unspecified
- **Severity:** Medium
- **Evidence:** Design decision 5 rewrites `{xs}` to `for x in xs { <Length.px value={x} /> }` and says nothing else is needed. But `type-keys` ("A for loop without a key takes the key of its item type") gives a hand-written `for` over a keyed record or union a key, recorded during inference in `loop_keys` by the `for`'s expression id (`infer/keys.rs:419`, read in `nx-codegen/src/builder.rs:2232`). A `for` the rewrite makes after inference has no entry, so for `implicit one { row: Row }` with a keyed `Row`, `items={rows}` and the long form give different IR, against "An implicit case leaves no trace". The loop also needs a binding name that can't capture or be captured (the builder resolves by name, `builder.rs:2215`), and the field's runtime constraint check has to be made by the rewrite, since `constraint_checks` are applied by id before it. The spec only says "item by item, as widening is", and widening uses an element-wise `Widen` wrapper, not a loop.
- **Recommendation:** Specify the long form the sequence case equals (a `for` with no key, or with the item type's key) and add the IR-equality test for a keyed field type and for a constrained field. In the design, say how the loop's name is chosen and where its check and key come from. Consider an element-wise wrapper node instead if keys make the loop awkward.
- **Fix applied:** The sequence case is defined as equal to a written `for`, with the item type's key; IR scenario for keyed and constrained fields; the loop's name and key are in design decision 5 and task 2.3.


### 🟡 Fixed - RF6 Design decision 8's "run after the others" is not enough to implement from, and task 2.2 misses sites that bypass the walk
- **Severity:** Low
- **Evidence:** Checked against `check.rs:356-480`:
  - `apply_constraint_checks` is documented as last and swaps by id (`components.rs:941-971`). The implicit swap has to follow it so the field's check ends up inside the case, and it must re-key what that pass re-keys (`range_for_expressions`, `loop_keys`) plus `unit_literals` for editors.
  - Join lifts and widenings repoint the parent and keep the child's id (`components.rs:886`), so a lifted leaf correctly becomes `[case(value)]` only if the case takes the leaf's id. This works with the design, but should be said.
  - A leaf needs two types during checking: its own (for the moved node) and the case (for re-typing the join; `type_if` reads `recorded_type` of the branch, `infer.rs:1368`). `resolve_units` returns at once when the recorded type isn't pending (`units.rs:64-67`) and `settled_at` only calls it for pending types, so the walk's entry condition changes for every caller.
  - Content with several items doesn't go through `check_typed_binding_for`: it calls `settled_at` per item and then `convert_literals_in` and `type_satisfies_expected` (`infer.rs:7126-7160`).
  - After the swap two expressions share one span, which `expr_at(span)` lookups in the language service meet (`source_tree.rs:2175`).
- **Recommendation:** In design decision 8, give the order (after constraint checks, re-keying the same maps), the side table for the leaf's converted type, and the span rule. In task 2.2, name the sites that don't use `check_typed_binding_for`. Add IR-equality tests for a lifted leaf (`{if a { n } else { xs }}` at `Length+`) and for multi-item content.
- **Fix applied:** Design decision 9 and tasks 2.2 and 2.5 spell out the order, the entries to move, the two types of a leaf, the shared span and the two paths that skip the walk.


### 🟡 Fixed - RF7 Visual gets no suggestions for the plain value, and can't reach it from another case
- **Severity:** Low
- **Evidence:** `value-suggestions` keys a property by its declared type ("a record, union or action type … SHALL have that type as its key"), so at `fill: Paint` only `Paint` values are suggested. Once `fill={env.colors.accent}` is valid, color tokens are what an author wants there, and no delta covers it. The viewer delta covers only a literal that already is the implicit case; nothing says how the reader gets from `fill=none` or `width=auto` to a color or a number.
- **Recommendation:** Add a `value-suggestions` delta (a site with an implicit case also offers values that match the field's key), or list it under "Next". Add a viewer scenario for changing another case to a plain value, or state that it is left to Source.
- **Fix applied:** Suggestions, and going from another case to a plain value, are listed as non-goals and under "Next"; a viewer scenario says the choices are unchanged.


### 🟡 Fixed - RF8 Diagnostics for near misses are underspecified
- **Severity:** Low
- **Evidence:**
  - Today `width="wide"` adds "a quoted string is never a member of Length?, so write the bare form, one of: auto, px, percent" (probed). The new message is specified without saying what happens to this hint; with an implicit string case the hint is false.
  - `n: float64?` at a required `Length`, or `xs: float64+` at `Length?`, is converted item by item and then fails on occurrence. The spec doesn't say which message appears, and "expects Length, or a float64 for `Length.px`, found float64?" would mislead.
  - `place=center`, where the implicit field is an enum union, is rejected by "a bare name SHALL select only a case of the expected union". No hint to write `{Align.center}` is required.
- **Recommendation:** Add a scenario for each with the wording the diagnostic must have.
- **Fix applied:** "A mismatch names the implicit case" covers the string hint and a value that may be empty; `place=center` is under "Next".


### 🟡 Fixed - RF9 Scenarios are missing for several sites and forms the requirements name
- **Severity:** Low
- **Evidence:** The requirements cover content, match arms, the body of `for`, a block's result, unions the file doesn't import, and "every site where numeric widening does". The scenarios test properties, record defaults, `let`, results, arguments, `if`, lists and `??` only. Sites that today reject a number and are not covered: `b with { width=12 }` ("Field 'width' of 'B2.Update' expects Length", probed), an environment default and `provide env.gap=12`, component state, an applied type parameter (`<Pair T=Length a={l} b=120 />`, probed as rejected today), and content (`<W>{n}{2fr}</W>`, "found object+" today). The reach list also omits `let … in` and `provide` bodies, which the existing walk passes through (`units.rs:137-139`).
- **Recommendation:** Add one scenario per site and form, including an imported union used in a file that doesn't import it, and align the reach list with the walk.
- **Fix applied:** Scenarios added for content, updates, state, environment values, type arguments, an unimported union, match and `for`; the list of forms includes `let … in` and `provide`.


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
