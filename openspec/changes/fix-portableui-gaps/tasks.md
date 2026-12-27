## 1. Bare cases in braces

- [ ] 1.1 `crates/nx-hir/src/scope.rs`: hand the names that nothing declares to the checker instead of reporting them; keep reporting them for callers that don't type check, and names that can't be a case.
- [ ] 1.2 `crates/nx-types/src/infer/units.rs` and `infer.rs`: give such a name the pending type, resolve it with the suffixes, record it for the rewrite in `crates/nx-hir/src/components.rs`, and report each name that no place took once.
- [ ] 1.3 The messages: a misspelled case, a case with a payload, and a value that wins but doesn't fit.
- [ ] 1.4 Tests for each scenario, with each form that the expected type goes through and each kind of place, across files, with an aliased and with no import of the union, and inside a component whose prop has the name. The IR equals that of the qualified form.

## 2. `else if`

- [ ] 2.1 Recognize it in `crates/nx-syntax/src/validation.rs`, one error for a chain; tests in a value, content, properties and a handler, and before a match.

## 3. Handlers that do nothing

- [ ] 3.1 Checker: accept a result that may be empty, reject one that is always empty; a branch that isn't an action is reported at the branch.
- [ ] 3.2 `crates/nx-ir-runtime/src/component.rs` and `runtime/typescript/src/lifecycle.ts`: accept an empty result. Session and bare dispatch tests in both, and a conformance program.

## 4. Templates as dotted tags

- [ ] 4.1 Checker: read a tag as the path it is, narrowing included, in the order of design decision 5; the errors for a value that is not a function and for one that can be empty, for tags of one name too.
- [ ] 4.2 Lower the tag to a call by name whose function is the path. Count it as a read for inference order, captures, environment reads and unused props.
- [ ] 4.3 Reject calls by position of any function-typed value; fix what in the repository uses them.
- [ ] 4.4 Tests for each scenario; a conformance program that runs in both runtimes and both sessions, with a field, an `env` value that is overridden, `...props` and body content.

## 5. Unused inherited props

- [ ] 5.1 `crates/nx-types/src/infer/spread.rs`: count a replaced prop as used, except content replaced by the body; tests.

## 6. Command line

- [ ] 6.1 `crates/nx-cli/src/main.rs`: print diagnostics with their severity in `run` and `codegen`, also when the program is fine; tests for output, stderr and exit codes.

## 7. Bundles and import aliases

- [ ] 7.1 Compare a bundle field's record with the update record by declaration; tests with an alias, a selective import, a nested field and a same-named type.

## 8. Editors

- [ ] 8.1 Completion and hover for bare cases in braces; hover and property completion for tags that are values.
- [ ] 8.2 `setValue` on a bare case inside braces; a test through the viewer that picks a case of a list item.

## 9. Documentation

- [ ] 9.1 Website: bare cases in the types and expressions reference (a value wins; compare Kotlin), handlers and templates in the functions reference, dotted tags in the elements reference, `env` templates, and the style guide (bare cases where nothing hides them, and `align=end` rather than `align={end}`).
- [ ] 9.2 `nx-grammar-spec.md` (names in braces, dotted tags), the runtimes' READMEs, `src/vscode/CHANGELOG.md` with the two breaking changes.
- [ ] 9.3 `specs/future.md`: remove "Bare names in lists"; add comparisons with a bare case.

## 10. Check against PortableUI

- [ ] 10.1 Rewrite a copy of PortableUI's NX with bare cases, handlers without `else`, and templates read from `env` and its themes, without the `Draw…` helpers. It compiles without warnings, and the demo page starts.

## 11. Review

- [ ] 11.1 Run the review loop until high-confidence findings are fixed and verified.
