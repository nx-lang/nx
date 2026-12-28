## 1. Type checker

- [x] 1.1 Report `%` at a numeric type that doesn't list it, at a site with no type or `object`, and beside `+`, `-`, the remainder and comparisons; the messages of design decision 1.
- [x] 1.2 In an operand of `*` or `/`, read `%` as hundredths in a sum of literals only, through the forms a site's type reaches; report it beside a value without units.
- [x] 1.3 Report a percentage used to scale where the site's type gives `%` another meaning: a union that lists it, a numeric type with another factor, and the field of a case that lists it.
- [x] 1.4 Require a factor for `%` in the `units` clause of a numeric alias.
- [x] 1.5 Update the tests that assert the old rule, and add one for each new scenario, with the design's "today" table among them.

## 2. Standard library

- [x] 2.1 Declare `%=0.01` in `@nx/design`, `@nx/color`, `@nx/graphics` and `@nx/math` as the design's table lists.
- [x] 2.2 Update `specs/ir-conformance/unit-literals`, and regenerate the corpus and the graphics preview manifests in `crates/nx-graphics-skia/fixtures/revisions/`, which hold library hashes and offsets.

## 3. Editors

- [x] 3.1 Remove the viewer's `%` for floats without units (`numberUnits` in `packages/viewer/src/edit.ts`); remove its fallback for `let half = 50%` too, which no longer compiles; update its tests and `fixtures/sources.json`, and declare the unit of `fade` in the playground's "Visual test cases".
- [x] 3.2 Update the language service's hover and source edit tests.

## 4. Documentation

- [x] 4.1 Website: "Percentages" and "Units in expressions" in the types page, and the expressions, design, color, math and style guide pages. The changelog is written with each release.
- [x] 4.2 Put the design's "Next" under "Numbers With Units" in `specs/future.md`.

## 5. `Percentage`

- [x] 5.1 Declare `Percentage` in the prelude, warn of a number written without `%`, and name the type in the errors about `%`.
- [x] 5.2 Refresh the prelude's image in both runtimes, the shape snapshot and the corpus; generate the alias as a number in C#.
- [x] 5.3 Document it: the types, modules, language tour and style guide pages, the IR format's note on the prelude's version, and `specs/future.md`.

## 6. Review

- [x] 6.1 Run the review loop until high-confidence findings are fixed and verified.
- [x] 6.2 Run it for `Percentage`.
