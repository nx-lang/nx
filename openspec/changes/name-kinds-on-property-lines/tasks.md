## 1. Language

- [x] 1.1 Add `label?: string` to `ElementVisualizer` in the visualizer library.
- [x] 1.2 Resolve `label` only from visualizer declarations of the kind itself, merged across modules
      and host modules, and carry it in `SourceVisualizer` and the protocol types; test that a kind
      keeps its own label, does not take its base's, and still inherits its base's icon.

## 2. Viewer

- [x] 2.1 Put an element value's fold left of its property's label and its icon, kind and menu in
      the value column; start its unfolded fields under the label, a step in.
- [x] 2.2 Show the kind only where the property's type, an alias followed, leaves it open, folded
      or unfolded.
- [x] 2.3 Read a kind by its visualizer's label or in words, keeping short names and names with two
      capitals in a row as written.
- [x] 2.4 Show an icon on every folded element value, none on an unfolded one whose kind the type
      names, and set a title as close to its icon as inline properties.
- [x] 2.5 Update the inspector tests and add one for the kind rule, labels and words.

## 3. Verify

- [x] 3.1 `cargo test -p nx-program -p nx-language-service`; `pnpm test` in `packages/viewer`,
      `packages/language-protocol`, `packages/language-core`, `bindings/wasm` and `bindings/node`.
- [x] 3.2 Check person-link and hive5 from ReachMe in the playground.
