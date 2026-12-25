# Review: suggest-plain-values-at-unions

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/value-suggestions, specs/source-tree, specs/viewer (each diffed against `openspec/specs`), and the archived `2026-12-25-add-implicit-union-cases` for background.  
**Reviewed code:** `crates/nx-language-service/src/suggestions.rs`, `suggestions_tests.rs`; `packages/viewer/src/{index,edit,named}.ts`, `test/named.test.ts`; `sites/playground/scripts/check-named-values-browser.mjs`, `visual-test-cases.nx`; the tokens tutorial, the viewer README, `specs/future.md`. Read against `crates/nx-types/src/{check.rs,infer.rs,infer/implicit.rs}`.  
**How:** `git diff origin/main...HEAD` (one commit), plus about 25 probe programs run through `nxlang run`, a throwaway language-service test that printed diagnostics, suggestions, `self` lists and previews, and a throwaway viewer test. Both throwaway tests are removed. The playground browser check and the whole-workspace suites were not run. `openspec` is not installed in this container, so `openspec validate --strict` was not run.

## What held up

The probes found no place where the language service offers a name the checker rejects, and no name wrongly left out, within the rules the spec states:

- The checker types local values in declaration order before any function or component, so only a value above an unannotated one sees it as unknown. `values_above` lists exactly those. A function or component above an unannotated value reads it without a diagnostic, including in a parameter default.
- An unannotated value of another file is `Error` to the checker and is reported at a `Paint`; it is dropped for such unions only, and kept for `Color`.
- A value whose own initializer is of unknown type (`let a = {b}` above `b`, `let c = {mk()}`) is reported at a union and is not suggested there.
- Accepted and offered: a field of an annotated record, a derived record at a field typed by its abstract base, an optional property (`maybe?: Paint`), an alias of the union (`type Fill = g.Paint`), aliased imports, and a parameter that shadows a top-level name.
- Two implicit cases: the checker rejects a `Color` at `Wrap = | implicit paint { p: Paint }`, and nothing is offered through the second case.
- Order is deterministic: the hash map of unions is read by key only, and each list of unions is sorted.
- The MODIFIED requirements differ from `openspec/specs` only by the intended additions.

## Findings

### 🟡 Fixed - RF1 An untyped `let` whose value is a union case is offered the implicit field's values, and choosing one changes the `let`'s type
- **Severity:** Low
- **Confidence:** High that it happens (reproduced); Medium that it should be closed in this change
- **Evidence:** An unannotated `let` gets its key from its inferred type (`crates/nx-language-service/src/suggestions.rs:1087-1096`), and `letPlace` (`packages/viewer/src/named.ts:144`) offers whatever has that key. With `let red: Color = #f00` and `let paint = <Paint.color color=#00f />`, the popover of `paint` now lists `red`, and choosing it fires the name edit, giving `let paint = {red}`. Nothing there expects a `Paint`, so no implicit case is read and `paint` becomes a `Color`. A later `if paint is { Paint.color => … }` then reports "Pattern 'Paint.color' is not a case of union '@nx/color/color.nx:Color'". Before this change the popover held only paints, so a swap kept the type. The proposal promises this only for "a property or a typed `let`" (`proposal.md:9`); the viewer spec's "A `let` value whose declaration carries a `suggestionKey` SHALL offer them the same way" covers untyped ones too. No test covers an untyped `let` at such a union.
- **Recommendation:** Offer the implicit field's values at a `let` only when it is annotated. One way: have the viewer filter them out when `declaration.type` is undefined; another: have the language service list the untyped `let` in `self` for entries that match through the implicit case. State the rule in the value-suggestions or viewer delta, and add a test.
- **Fix applied:** A value that matches a union only through its implicit case lists in `self` each `let` without a declared type that has that union's key (`Found.filled`, `untyped` in suggestions.rs). A named paint is still offered there. The rule and a scenario are in the value-suggestions delta, and the reason in design.md. Tests: `an_untyped_value_keeps_its_union`, and "offers colors to a typed paint…" in named.test.ts.

### 🟡 Fixed - RF2 Replace with value resolves the implicit field's type by name in the document, so a same-named local type hides it
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Evidence:** `#replacementOf` picks the editor from `field.type` (`packages/viewer/src/index.ts:5886-5889`), which is spelled as the union's own module writes it, and `editorOfType`/`resolveType` (`packages/viewer/src/edit.ts:603-626`) look that spelling up among the document's declarations, own names first. With `types.nx` declaring `export type Step = float64`, `export type Gap = | none | implicit step { value: Step }` and `export let small: Step = 4`, a document that writes `<Box gap={t.small} />` offers "Replace with value 4". Add `type Step = string` to the document and the item is gone: `Step` resolves to the document's alias, the editor is a text field, and the number preview is refused. Because the preview's kind must match the editor's kind, the result is a missing menu item, never a wrong edit. `implicitField(index, place.type)` (`edit.ts:642`) resolves the union the same way, as the existing case editor does.
- **Recommendation:** Pick the editor from the preview's kind when the name is listed under the field's `suggestionKey` (the key already identifies the declaration, as `fillsField` uses it), and keep the name lookup only for bounds and hints. Or note it as a known limit beside the other name-resolution limits.
- **Fix applied:** At a union with an implicit case, a plain value can only fill the case's field, so the preview's kind picks the editor and the field's type is no longer looked up by name.

### 🟡 Fixed - RF3 The tests assert `self` lists and absences, but never check them against the checker
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `what_a_paint_offers_is_accepted_there` (`crates/nx-language-service/src/suggestions_tests.rs:884`) writes every offered name only in new untyped `let`s at the end of one file with no component and no second file. `a_union_with_an_implicit_case_takes_values_of_known_type_only` (`:845`) asserts which declarations are in `self` and that `theirs` is absent, but all its sites write `fill=none`, so it never shows that the checker reports `red` in `above` and accepts it in `below`, `Dot` and a function above it, nor that it reports `theirs`. The rule the change rests on (values typed in declaration order, functions and components after; another file's unannotated value unknown) lives in `nx-types` (`infer.rs:8728-8838`). If that order changes, both tests still pass while Visual offers names that fail, or hides names that work. Smaller gaps: no test for a typed `let` as the place, for an optional property, or in the viewer for a string or boolean preview at a union (`packages/viewer/test/named.test.ts:617-634` cover a number and a case only), though the spec names all three.
- **Recommendation:** Extend the acceptance test: for each top-level declaration of a fixture that has a value above, a value below, a component, a function above the untyped value and an import, write each name that `self` and `scope` allow there and expect no diagnostic; write one that `self` excludes and one dropped import and expect `implicit-case-without-type`. Add a typed-`let` place and a string or boolean Replace with value case.
- **Fix applied:** `a_paint_offers_what_the_checker_accepts` replaces the acceptance test: it writes five names, and the dropped import, at six places (an environment value, a value above, a function above, a value below, a typed `let` and a component) and compares the checker's answer with what is offered, then writes everything offered in the component at once. The viewer tests cover a typed `let`, a string and a boolean.

### 🟡 Fixed - RF4 The tutorial doesn't say when an untyped color is left out at a `fill`
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `sites/website/src/content/docs/tutorials/working-with-design-tokens.md:157-158` says a `fill` "is a `Paint`, and offers colors", right after the bullet on declaring tokens' types. A reader with `let brandRed = #e11d48` sees it at a `Color` property everywhere, but at a `fill` only below its declaration, and not at all from another file. Nothing in the tutorial or `packages/viewer/README.md:432-433` says why, though the proposal and the new requirement do.
- **Recommendation:** Add a clause to that bullet, such as: "there, a value needs its type written (`let brandRed: Color = …`) to be offered from another file or above where it is declared".
- **Fix applied:** The tutorial's bullet says to declare the color's type for that.

## Questions
- Should the value-suggestions requirement "A value is not suggested inside itself" (`openspec/specs/value-suggestions/spec.md:136`) also be MODIFIED to mention the second reason a declaration is listed in `self`? It is not contradicted today, since it doesn't say "only", but a reader of that requirement alone would not expect values above to be listed.

## Summary
- Four Low findings, none blocking. The language-service matching and the known-type rule agree with the checker in every probe, and the specs, tasks and code are consistent with each other.
- RF1 is the only behavior a reader could hit by accident; RF2 is a missing menu item under a name collision; RF3 and RF4 are test and doc gaps.
- Task 3.4 (this review) is the only one open.
