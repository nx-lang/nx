## 1. Syntax

- [ ] 1.1 Add the `suffixed_literal` token to values and `signed_numeric_literal`, and the `units` clause to `type_definition` and to a union case, in `crates/nx-syntax/grammar.js`; regenerate; parser tests for every lexing case in design decision 7, element text, `units` as a name, and unit names that are keywords elsewhere (`in`).
- [ ] 1.2 Validation: `10%3`, `1e3`, suffixes on hex, in patterns and in `where` bounds, and malformed `units` clauses.
- [ ] 1.3 Lower to an HIR literal that keeps the decimal text and suffix, with `-` folded in, and the units on aliases and union cases, including interface metadata for imported ones.

## 2. Type checker

- [ ] 2.1 Carry units on resolved numeric types through aliases and occurrences, outside equality and satisfaction.
- [ ] 2.1a Check `units` clauses: the target type, a case's one numeric field, repeated units in a clause or a union.
- [ ] 2.2 Resolve suffixed literals at every site that converts integer literals, and through branches and `??`: union cases, units, fractions; exact decimal conversion; range checks on the result.
- [ ] 2.3 Operands: `%` as a fraction, other suffixes from the other operand, string concatenation, constant folding.
- [ ] 2.4 Rewrite resolved literals into plain literals and case records after analysis; diagnostics that list a type's suffixes.
- [ ] 2.5 Tests for each scenario in `unit-literals`, and IR equality with the plain spelling, in generated JS too.

## 3. Standard library

- [ ] 3.1 Units on `Duration`, `Spacing`, `Radius`, `BorderWidth`, `FontSize`, `Hue` and the `rgb`/`rgba` channels; regenerate fixtures that hold library offsets; an `ir-conformance` program run on both runtimes.

## 4. Editors

- [ ] 4.1 Hover, source tree, source edits and the protocol types (Rust, wasm, Node, TypeScript).
- [ ] 4.2 Viewer number editor; playground "Visual test cases" entry checked in a browser.
- [ ] 4.3 Tree-sitter queries and the TextMate grammar.

## 5. Documentation

- [ ] 5.1 Website: types, expressions, design, color, visualizer and style guide; `nx-grammar.md`, `nx-grammar-spec.md`, changelog.
- [ ] 5.2 Update the percentage note in `specs/env-future.md`; add the design's "Next" list to `specs/future.md`.

## 6. Review

- [ ] 6.1 Run the review loop until high-confidence findings are fixed and verified.
