## 1. Fix

- [ ] 1.1 Emit the props or state record that a `T.Props.Update` or `T.State.Update` refers to when nothing else in the module uses it; tests for a component, an external component and an imported one.

## 2. Syntax

- [ ] 2.1 Add the spread entry to `property_list` in `crates/nx-syntax/grammar.js`, with a bare dotted name or a braced expression; regenerate. Parser tests: alone, between properties, in each kind of fragment (a match arm after a bare path included), before `/>` and `>`, across lines, beside a comment, and `<function ... />` unchanged.
- [ ] 2.2 Report a bare operand that needs braces (`...f(x)`, `...<Look />`) and `...` with no operand with a message that shows the braces.
- [ ] 2.3 Lower it to a new `PropertyEntry`, keeping the element form for a record construction that has one; handle it in every walk over property entries.

## 3. Type checker

- [ ] 3.1 Resolve the operand: a base of the enclosing component, or a value; the name clash; a base outside a component or one that it doesn't extend.
- [ ] 3.2 Check each field as the property it sets, for every kind of target; unknown fields; operands that are not records.
- [ ] 3.3 Required and overwritten properties and body content, on every path, with a spread kept as one entry.
- [ ] 3.4 Rewrite spreads after checking (design decision 6), before the implicit-case and suffix rewrites are applied to the values they move.
- [ ] 3.5 The unused inherited props warning; fix the repository's own sources that get it.
- [ ] 3.6 Tests for each scenario in `property-spread`. IR and generated-code equality with the long form, an `ir-conformance` program run on both runtimes, and a session test in which one field of a spread record changes.

## 4. Editors

- [ ] 4.1 Tree-sitter queries and the TextMate grammar.
- [ ] 4.2 Completion after `...`, hover on the operand, go to its declaration, and property completion that still offers what a spread sets.
- [ ] 4.3 Source tree node, `addProperty`, protocol types (Rust, wasm, Node, TypeScript).
- [ ] 4.4 Viewer: the row, the inspector and the unset list; a playground "Visual test cases" entry checked in a browser.

## 5. Documentation

- [ ] 5.1 Website: a section in the elements reference, inherited props in the functions reference, `T.Props.Update` as a shared look, and the style guide (spreads first). `nx-grammar.md` and `nx-grammar-spec.md`.
- [ ] 5.2 Add what is left for later to `specs/future.md`.

## 6. Performance

- [ ] 6.1 Time a list of 1,000 components with and without `...UIElement` in both runtimes, and record the result in the design.

## 7. Review

- [ ] 7.1 Run the review loop until high-confidence findings are fixed and verified.
