## 1. Syntax

- [x] 1.1 Add the `suffixed_literal` token to values and `signed_numeric_literal`, and the `units` clause to `type_definition` and to a union case, in `crates/nx-syntax/grammar.js`; regenerate; parser tests for every lexing case in design decision 7, element text, `units` as a name, and unit names that are keywords elsewhere (`in`).
- [x] 1.2 Validation: `%` glued on both sides (`10%3`, `10%n`, `10%(n)`), `1e3`, suffixes on hex, in patterns and in `where` bounds, and malformed `units` clauses.
- [x] 1.3 Lower to an HIR literal that keeps the decimal text and suffix, with `-` folded in, and the units on aliases and union cases, including interface metadata for imported ones.

## 2. Type checker

- [x] 2.1 Carry units on constrained types (design decision 3), with `Eq` and `Hash` that skip them; audit direct `Type::Primitive` matches; the join, widening and `unconstrained` rules in the spec.
- [x] 2.1a Check `units` clauses: the target type, a case's one numeric field, repeated units in a clause or a union.
- [x] 2.2 The pending type and the walk from the site (design decision 8), for every form the spec lists; union cases, units, fractions; exact decimal conversion; range checks on the result.
- [x] 2.3 Operators: scaling, additive chains, comparisons, string concatenation, constant folding.
- [x] 2.4 Rewrite numeric literals to plain literals. Give the resolved union case node properties, build it in `nx-codegen`, and update every consumer: `nx-hir` scope and components, `nx-program` schema and visualizers, language service; test with a union the module doesn't import. Diagnostics that list a type's suffixes.
- [x] 2.5 Tests for each scenario in `unit-literals`, and IR equality with the plain spelling, in generated JS too.

## 3. Standard library

- [x] 3.1 Units on `Duration`, `Spacing`, `Radius`, `BorderWidth`, `FontSize` and `Hue`; aliases with units for hue parameters, `rgb`/`rgba` channels, chroma and Oklab axes; regenerate fixtures that hold library offsets; an `ir-conformance` program run on both runtimes.

## 4. Editors

- [x] 4.1 Hover, source tree, source edits and the protocol types (Rust, wasm, Node, TypeScript).
- [x] 4.1a Color picker edits of percentage channels.
- [x] 4.2 Viewer number editor; playground "Visual test cases" entry checked in a browser.
- [x] 4.3 Tree-sitter queries and the TextMate grammar.

## 5. Documentation

- [x] 5.1 Website: types, expressions, design, color, visualizer and style guide (`s=1000`, no spaces); `nx-grammar.md`, `nx-grammar-spec.md`. The changelog is written with each release.
- [x] 5.2 Update the percentage note in `specs/env-future.md`; add the design's "Next" list to `specs/future.md`.

## 6. Review

- [ ] 6.1 Run the review loop until high-confidence findings are fixed and verified.
