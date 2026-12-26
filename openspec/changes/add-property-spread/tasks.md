## 1. Fix

- [ ] 1.1 Emit the props record that a `T.Props.Update` refers to when nothing else in the module uses it; tests for a component, an external component and an imported one.

## 2. `props`

- [ ] 2.1 Bind `props` in component bodies, state defaults, handlers and element functions, with type `T.Props` or `F.Props`; `reserved-name` for a prop, state field or loop variable of that name; the error in a prop's default; generic components.
- [ ] 2.2 Lower `props.f` to the prop itself, and `props` elsewhere to a `T.Props`; tests under a loop variable and a state field with a prop's name, in IR and in generated JavaScript and TypeScript, and that a handler captures only the props it reads.

## 3. Syntax

- [ ] 3.1 Add the spread entry to `property_list` in `crates/nx-syntax/grammar.js`, with a bare dotted name or a braced expression; regenerate. Parser tests: alone, between properties, in each kind of fragment (a match arm after a bare path included), before `/>` and `>`, across lines, beside a comment, and `<function ... />` unchanged.
- [ ] 3.2 Report a bare operand that needs braces (`...f(x)`, `...<Look />`) and `...` with no operand with a message that shows the braces.
- [ ] 3.3 Lower it to a new `PropertyEntry`, keeping the element form for a record construction that has one; handle it in every walk over property entries, and refuse it in a visualizer's value.

## 4. Type checker

- [ ] 4.1 `...props`: match by name, skip what the element lacks, report a type mismatch, a spread that passes nothing, and `...{props}`.
- [ ] 4.2 Other operands: check each field as the property it sets, for every kind of target; unknown fields and handler names; a field that can be cleared; operands that are not records.
- [ ] 4.3 Required and overwritten properties and body content, on every path, with a spread kept as one entry. Two written properties stay an error.
- [ ] 4.4 Record the conversion that each field needs (widening, implicit case, string conversion, constraint check).
- [ ] 4.5 Rewrite spreads after checking, beside the `with` rewrite, by the rules of design decision 6; the passes that follow it (suffix rewriting runs earlier) must see the new entries.
- [ ] 4.6 The unused inherited props warning; fix the repository's own sources and tests that get it.
- [ ] 4.7 Bind operands and `changed(X)` through the holder. Settle the holder's type. Test, on both runtimes, in both sessions and in generated code, a braced operand in a fragment that is off; an empty optional one, braced and from `env`; an update record with 0, 1 and 2 changed keys; each on an element that is content, a property's value, a handler's update record and in a keyed loop.
- [ ] 4.8 Tests for each scenario in `property-spread`. IR equality with the long form.

## 5. Engines

- [ ] 5.1 An `ir-conformance` program with properties and spreads that set the same ones in every order, run on both runtimes, generated JavaScript and type-checked TypeScript. TypeScript rejects an object literal that sets a key twice (TS2783) and deleting a key that isn't optional (TS2790), which the emitted code would do today.
- [ ] 5.2 Session scripts for both runtimes: a spread's field changes, an update record gains and loses a field, an element-valued property is overridden and comes back, and a stateful component beside it keeps its state.

## 6. Editors

- [ ] 6.1 Tree-sitter queries and the TextMate grammar.
- [ ] 6.2 Completion after `...`, hover on the operand, go to its declaration, and property completion that still offers what a spread sets.
- [ ] 6.3 Source tree node, `addProperty`, `remove`, protocol types (Rust, wasm, Node, TypeScript).
- [ ] 6.4 Viewer: the row, the inspector and the unset list; a playground "Visual test cases" entry checked in a browser.

## 7. Documentation

- [ ] 7.1 Website: a section in the elements reference, `props` and inherited props in the functions reference, `T.Props.Update` as a shared look, and the style guide (spreads first). `nx-grammar.md` and `nx-grammar-spec.md`.
- [ ] 7.2 Add what is left for later to `specs/future.md`.

## 8. Performance

- [ ] 8.1 Time a list of 1,000 components with and without `...props` in both runtimes, and record the result in the design.

## 9. Review

- [ ] 9.1 Run the review loop until high-confidence findings are fixed and verified.
