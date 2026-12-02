## 1. Format crate

- [x] 1.1 Add `NxIrTemplates` (element shapes, templates with frame, fixed-width template nodes,
  static entries, holes, spread field lists) to `crates/nx-ir/src/model.rs` as an optional field of
  `NxIrArtifact`, and section kind `7` to the section constants.
- [x] 1.2 Write and read the section (`crates/nx-ir/src/templates.rs`, called from `image.rs`), with
  the shape table followed by the template table, and every open-time check of the `ir-templates`
  delta, in place over the image's cells, refusing with `nx-ir-templates`.
- [x] 1.3 Print the templates block and `--stats` in `crates/nx-ir/src/explain.rs`.
- [x] 1.4 Reader tests: a valid section, each validation failure with its diagnostic, and an image
  without the section still opening.

## 2. Compiler

- [x] 2.1 Extract templates (`crates/nx-codegen/src/ir_templates.rs`, called from `ir.rs`) after the
  node table is built: find roots, walk property and content lists, classify each entry, and resolve
  field references from the flattened declarations, prop lists, emit lists (with the runtime's
  `on<Emit>` rule) and element shapes in first-use order, including names that binding bags set.
- [x] 2.2 Static entries only for literals whose value at the field type is the literal itself
  (`+`/`*` fields, `{}` at optional fields and content positions, update records, floats at integer
  fields and checked literals are value holes). Constant union cases are literals, including those
  of linked unions.
- [x] 2.3 Spread holes with the target field references their bags can set. Conditional default
  holes for defaulted fields a spread can set.
- [x] 2.4 Defaults: local literal defaults as static entries, other local defaults as default holes
  naming the default node, linked declarations' defaults as default holes with node `none`.
- [x] 2.5 Content: single-valued content bodies as one value hole or static entry, items holes only
  on many-valued content fields and elements.
- [x] 2.6 Append strings only the section names after all other strings.
- [x] 2.7 Emitter tests for every scenario of the `ir-templates` delta, and byte-identical output
  across two compilations.

## 3. Rust IR runtime

- [x] 3.1 Add the template expander under `#[cfg(test)]`. It builds constructions from static
  entries used as stored, child template nodes and holes with the existing evaluator, binds content
  by today's rules, resolves defaults (conditional ones only when no spread set the field), and
  checks field references into linked declarations, the constness of linked union cases and each
  template's frame. Seeded-fault tests show it reports a wrong static or a wrong hole.
- [x] 3.2 Corpus test: for every corpus entrypoint and component lifecycle, the expander's value
  equals ordinary evaluation's, including `$type`, field order, the content rules and `$env`.
- [x] 3.3 Extend the corpus damage sweep to the templates section of the swept images.

## 4. TypeScript runtime

- [x] 4.1 A test that an image with the templates section prepares and evaluates exactly as before.
  No runtime code changes.

## 5. CLI, corpus and docs

- [x] 5.1 `nxlang ir explain --stats` in `crates/nx-cli`.
- [x] 5.2 Regenerate the corpus images. Confirm every recorded value and operation count is
  unchanged.
- [x] 5.3 Measure image growth on large-catalog, settings-screen and the corpus total, and record it
  in the PR.
- [x] 5.4 Record `--stats` for settings-screen and large-catalog in the PR, next to the spike's
  census numbers.
- [x] 5.5 Document the section in `docs/nx-ir-format.md`: the section table row and the "required
  kinds" sentence, a *Templates* section with the layout, the split rules, field addressing, static
  entries, spreads, content, defaults and validation, the `nx-ir-templates` diagnostic, and a worked
  example from `RowView`.

## 6. Float32 statics and color coverage

- [x] 6.1 Make a number literal at a `float32` field a static entry, a constrained field counting as
  its base type, in the compiler's extraction and its literal defaults; keep an integral value that
  is not exactly a `float32` a hole, since normalization refuses it. Emitter tests for a decimal at
  constrained and plain `float32` fields and a `float32` default.
- [x] 6.2 Have the reader refuse a static `number` a local `float32` field refuses, with reader
  tests; round `float32` statics in the template expander, with seeded-fault tests that a static
  holding the unrounded decimal agrees when rounded and disagrees when not.
- [x] 6.3 Add `swatch` and `ramp` to the `templates` corpus program, and to `color-library` the
  `named` and `operations` cases, which read every named color and call most `@nx/color`
  conversions and adjustments; confirm the TypeScript runtime agrees and the expander reaches
  `color.nx`'s templates.
- [x] 6.4 Update the `ir-templates` delta, the design (Decision 5, Implementation Notes 3 and 4),
  the proposal, `docs/nx-ir-format.md` and the corpus README with the rule, its scenarios and the
  new counts and sizes; regenerate the corpus.
- [x] 6.5 Check each constant item of a many-valued content list against the item type's
  constraint at compile time, as a braced list at a property is, so a positioned static at a
  constrained item type is proven (review RF32); record the `toHsl` and `toOklch` parity difference
  in `specs/future.md` (review RF33).

## 7. Review

- [x] 7.1 Run the independent review loop (`/openspecex-review` in a subagent, then
  `/openspecex-review-fix` and `/openspecex-review-verify`) until the high-confidence findings are
  fixed and verified.
