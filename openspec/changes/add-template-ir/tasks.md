## 1. Format crate

- [ ] 1.1 Add `NxIrTemplates` (element shapes, templates, template nodes, static entries, holes) to
  `crates/nx-ir/src/model.rs` as an optional field of `NxIrArtifact`, and section kind `7` to the
  section constants.
- [ ] 1.2 Write and read the section in `crates/nx-ir/src/image.rs`, with every validation rule of
  the `ir-templates` delta: indices, parent order, one template node per construction node, each
  property entry and content item accounted for once, dense positions, sorted unique literal static
  entries, and element and local-declaration field references in range.
- [ ] 1.3 Print the templates block and `--stats` in `crates/nx-ir/src/explain.rs`.
- [ ] 1.4 Reader tests: a valid section, each validation failure with its diagnostic, and an image
  without the section still opening.

## 2. Compiler

- [ ] 2.1 Extract templates in `crates/nx-codegen/src/ir.rs` after the node table is built: find
  roots, walk property and content lists, classify each entry (child, static, value, items, default,
  spread hole), and resolve field references from the flattened declarations, prop lists, emit lists
  and per-module element shapes.
- [ ] 2.2 Fill in fields left out: a literal default as a static entry, any other default as a
  default hole.
- [ ] 2.3 Treat a literal under a constrained field as static only when no `check` node was
  emitted for it, and a constant union case as a literal.
- [ ] 2.4 Emitter tests for every scenario of the `ir-templates` delta: `RowView` and `page`, a
  conditional branch, constant and field-bearing union cases, inherited record fields, element
  shapes, a handler property, literal and environment-reading defaults, mixed content, spread
  bags, and byte-identical output across two compilations.

## 3. Rust IR runtime

- [ ] 3.1 Read the section through `nx-ir` in `crates/nx-ir-runtime/src/module.rs`, and check field
  references into linked declarations at link time.
- [ ] 3.2 Add the test-only template expander (`#[cfg(test)]`, or a `template-check` feature for the
  corpus harness). It builds constructions from static entries, child template nodes and holes, using
  the existing evaluator and default path.
- [ ] 3.3 Corpus test: for every corpus entrypoint and component lifecycle, the expander's value
  equals ordinary evaluation's, including `$type`, field order, the one-item content rule and `$env`.
- [ ] 3.4 Extend the corpus damage sweep so it covers the templates section of the swept images.

## 4. TypeScript runtime

- [ ] 4.1 A test that an image with the templates section prepares and evaluates exactly as before.
  No runtime code changes.

## 5. CLI, corpus and docs

- [ ] 5.1 `nxlang ir explain --stats` in `crates/nx-cli`.
- [ ] 5.2 Regenerate the corpus images. Confirm every recorded value and operation count is
  unchanged.
- [ ] 5.3 Measure image growth on large-catalog, settings-screen and the corpus total, record it in
  the PR, and decide with Bret whether the SDKs keep the section by default.
- [ ] 5.4 Record `--stats` for settings-screen and large-catalog in the PR, next to the spike's
  census numbers.
- [ ] 5.5 Document the section in `docs/nx-ir-format.md`: the section-kind row, a *Templates*
  section with the layout, the split rules, field addressing, defaults and validation, and a worked
  example from `RowView`.

## 6. Review

- [ ] 6.1 Run the independent review loop (`/openspecex-review` in a subagent, then
  `/openspecex-review-fix` and `/openspecex-review-verify`) until the high-confidence findings are
  fixed and verified.
