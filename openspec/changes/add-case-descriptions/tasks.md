## 1. Language

- [x] 1.1 Add `UnionVisualizer` and `CaseVisualizer` to the visualizer library and drop `segmented`
      from `ValueEditor`.
- [x] 1.2 Let a union take a `UnionVisualizer`, accept `CaseVisualizer` only in one, and read its
      cases; test a clean union visualizer, the wrong record, an unknown case and a misplaced
      `CaseVisualizer`.
- [x] 1.3 Resolve descriptions by case, a later one winning and an empty one giving none, and carry them in
      `SourceVisualizer.cases` and the protocol types; test the case order and a union with no descriptions.

## 2. Viewer

- [x] 2.1 Read a case value as its bare name, in the prose font, with its description after it on a
      property's line.
- [x] 2.2 List every case in one picker, each name over its description or doc, the filter out of sight
      for five cases or fewer; drop the row of buttons.
- [x] 2.3 Update the editing tests and add one for descriptions.

## 3. Docs and verify

- [x] 3.1 Document unions in the visualizer library and concept pages, the viewer and protocol
      READMEs; drop `segmented` from them and the playground example.
- [x] 3.2 `cargo test`, `cargo fmt`, `cargo clippy`; `pnpm test` in `packages/viewer`,
      `packages/language-protocol` and `bindings/wasm`.
- [x] 3.3 Check person-link and hive5 from ReachMe in the playground.
