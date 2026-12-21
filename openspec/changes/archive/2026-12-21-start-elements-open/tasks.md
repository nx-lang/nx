## 1. Language

- [x] 1.1 Add `collapsed` to `ElementVisualizer`, resolve it along inheritance and carry it in
      `SourceVisualizer.collapsed` and the protocol type; test inheriting and overriding it.

## 2. Viewer

- [x] 2.1 Compute what starts folded in `folds.ts`; keep element values' folds in `folded`.
- [x] 2.2 Start rows open that nothing holds, folding what they set with what they hold.
- [x] 2.3 Open the element of a collapsed kind the selection is in, keep one its chevron opened, and go
      through such a list with the arrows.
- [x] 2.4 Start a document of declarations alone open, and an element a newer tree adds as its kind does.
- [x] 2.5 Update the tests that expected closed rows and add tests for the rules above.

## 3. Docs and verify

- [x] 3.1 Update the visualizer library page and the viewer and protocol READMEs.
- [x] 3.2 `cargo test`, `cargo fmt`, `cargo clippy`; `pnpm test` in `packages/viewer`,
      `packages/language-protocol`, `bindings/node`, `bindings/wasm` and `sites/playground`; the inspector,
      named-values and graphics browser checks.
- [x] 3.3 Check person-link and hive5 from ReachMe in the playground.
