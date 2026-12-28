## 1. Syntax

- [x] 1.1 `crates/nx-syntax/grammar.js`: a parenthesized field list for a record and for a union case; `(a, b)` as a list item, an expression and an unbraced value; an unbraced `name(…)`; regenerate; parser tests, with `type A = (B)`, `{Point (1, 2)}` and `{(a + b) (1, 2)}` among them. Parse what validation reports by name: `action X = (…)`, `emits { X(…) }`, one case without `|`, `width=(5)` and `(0, 0)` as a pattern. Check that every `.nx` file in the repository parses as before.
- [x] 1.2 Validation: the declaration's rules, reusing those of a function's parameter list, and messages for `type P = (int, int)` and the forms that 1.1 parses for them.
- [x] 1.3 HIR: how a record or case is declared, the bare value, and both in interface metadata for imported types.

## 2. Type checker

- [x] 2.1 Check a declaration against its base's fields.
- [x] 2.2 `Point(…)` and `Transform.rotate(…)`, through imports, aliases and qualified names; keep `record-construction-requires-element` for `{ }`.
- [x] 2.3 `rotate(45)` where a union is expected, unbraced and in braces, with what wins as decision 3 says, and the bare names of positional cases in today's messages.
- [x] 2.4 `(…)` as a pending value: every place and form that a suffixed literal has, nested values, implicit cases, both sides of `==`.
- [x] 2.5 Rewrite to the record literal, moving what checking recorded for each value; values left pending are reported once.
- [x] 2.6 Diagnostics for each scenario, with the suggested form.
- [x] 2.6a In calls of functions, report an argument at its place by its parameter's name, and a repeated parameter name.
- [x] 2.7 Tests for each scenario; IR and generated code equal to element syntax; an `ir-conformance` program run on both runtimes.

## 3. Standard libraries

- [x] 3.1 Declare the types of the table with `( )`; update their visualizers if needed; shorten the libraries, examples and docs that construct them; regenerate the fixtures that hold library offsets, the graphics preview manifests included.

## 4. Editors

- [x] 4.1 Source tree and protocol types (Rust, wasm, Node, TypeScript); source edits, with add, remove and move.
- [x] 4.2 Hover, completion and diagnostics.
- [x] 4.3 Viewer: rows, inspector, menus and the list of unset properties; a playground "Visual test cases" entry checked in a browser.
- [x] 4.4 Tree-sitter queries and the TextMate grammar.

## 5. Documentation

- [x] 5.1 Website: types, expressions, elements, style guide and the pages of the four libraries; `nx-grammar.md` and `nx-grammar-spec.md`. The changelog is written with each release.
- [x] 5.2 Replace "Record construction" in `specs/future.md` with the design's "Next" list, and drop named tuples from `nx-planning-future.md`.

## 6. Review

- [ ] 6.1 Run the review loop until high-confidence findings are fixed and verified.
