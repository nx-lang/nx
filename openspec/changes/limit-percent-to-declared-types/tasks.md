## 1. Type checker

- [ ] 1.1 Report `%` at a numeric type that doesn't list it, at a site with no type or `object`, and beside `+`, `-`, the remainder and comparisons; the messages of design decision 1.
- [ ] 1.2 Read `%` as hundredths in a sum that is an operand of `*` or `/`, unless an operand of the sum has units.
- [ ] 1.3 Report a product with a percentage where the implicit case of a union that lists `%` would take it, through every form the implicit-case walk covers.
- [ ] 1.4 Require a factor for `%` in the `units` clause of a numeric alias.
- [ ] 1.5 Update the tests that assert the old rule, and add one for each new scenario, with the design's "today" table among them.

## 2. Standard library

- [ ] 2.1 Declare `%=0.01` in `@nx/design`, `@nx/color` and `@nx/graphics` as the design's table lists.
- [ ] 2.2 Update `specs/ir-conformance/unit-literals`, and regenerate the corpus and the graphics preview manifests in `crates/nx-graphics-skia/fixtures/revisions/`, which hold library hashes and offsets.

## 3. Editors

- [ ] 3.1 Remove the viewer's `%` for floats without units (`numberUnits` in `packages/viewer/src/edit.ts`); update its tests and the playground's "Visual test cases".

## 4. Documentation

- [ ] 4.1 Website: "Percentages" and "Units in expressions" in the types page, and the expressions, design and style guide pages.

## 5. Review

- [ ] 5.1 Run the review loop until high-confidence findings are fixed and verified.
