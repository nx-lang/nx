## 1. Language

- [ ] 1.1 Parse `optional` before the `units` clause of a numeric alias, keep it usable as a name (`| implicit optional { … }` needs its own alternative, as `implicit` has; `| implicit units { … }` doesn't parse today and is fixed with it), and report it on a union case with a message that suggests `implicit`. Highlight it in the tree-sitter queries and the TextMate grammar.
- [ ] 1.2 Carry whether units are optional through the lowered alias and the type's units, aliases of aliases and joined types included. It replaces the prelude's marker, `expects_percent`.

## 2. Type checker

- [ ] 2.1 Turn the `Percentage` warning into the general `missing-unit` error: the same places, for any type whose units aren't optional, with 0 accepted, and also the branches of `if` and match in an operand. `report_scaling` forgets every noted number today. It should forget only those whose percentage would be an error there, so that `128` at a type with `units { %=2.55 }` is still reported.
- [ ] 2.2 Say what to write, as design decision 2 lists: only choices that the site accepts, the usual unit first, and a union's implicit case written out where another case takes the unit.
- [ ] 2.3 Remove `percentage-without-unit`. `has_prelude_percentage` stays, for the messages that suggest `Percentage`. Move `crates/nx-api/tests/percentage.rs` to the new rule, and add a test for each scenario of the `unit-literals` delta.

## 3. Libraries and fixtures

- [ ] 3.1 Add `optional` in `@nx/design`, `@nx/color`, `@nx/graphics` and `@nx/math` as design decision 4 lists, and write the units in the libraries' own defaults and scales. Update the comments in `types.nx`, which says that `padding=12` stays valid, and in `prelude.nx`, which speaks of a warning.
- [ ] 3.2 Update the conformance programs, `examples/`, the playground's examples and the tests that write plain numbers at these types. Regenerate the corpus, the prelude's image, `packages/value-view/test/fixtures/values.json`, and the graphics preview revisions in `crates/nx-graphics-skia/fixtures/revisions/`, which only CI can check.

## 4. Editors

- [ ] 4.1 Source tree and protocol: say on a property and a declaration that lists units whether they are optional.
- [ ] 4.2 Viewer: the usual unit in the number editor, for an unset property, a name replaced with a value, a choice from the visualizer and a number that lacks its unit.
- [ ] 4.3 Hover: show `optional` on an alias.

## 5. Documentation

- [ ] 5.1 Website: "Units", "Percentages" and "Implicit cases" in the types page, then the design, graphics, color, math, visualizer and style guide pages and the design tokens tutorial. The style guide says when to use `optional`.
- [ ] 5.2 `specs/future.md`: remove the entry about a warning for other types, and add the numbers in calculations and the printed values. Correct the comments in `crates/nx-api/src/nx_text.rs` that promise text that reads back.

## 6. Review

- [ ] 6.1 Run the review loop until high-confidence findings are fixed and verified.
