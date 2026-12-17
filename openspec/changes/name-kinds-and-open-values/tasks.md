## 0. Order

- [ ] 0.1 Start after `polish-visual-values` is implemented on this branch's base (case words, summaries, deep groups, selection opening values); rebase onto it and run its tests green first

## 1. Library and declarations

- [ ] 1.1 `crates/nx-program/src/std/visualizer/visualizer.nx`: `label:string?` and `open:boolean?` on `ElementVisualizer`, `open:boolean?` on `PropertyVisualizer`; docs page (`sites/website` visualizer reference) with an example of each. Test: the "Naming a kind and opening it", "A property that starts folded", "A property that starts open" and "Neither changes what a document means" scenarios analyze clean
- [ ] 1.2 `crates/nx-language-service/src/visualizers.rs` (`ResolvedVisualizer::apply`): resolve `open` like `icon`; resolve `label` on its own path over the declaration's own visualizer declarations only (own module, other modules, host modules), an empty label as none; property `open` merges with its property visualizer. Tests: one per scenario of "A kind's label names that kind alone" and "Property visualizers merge by property"

## 2. Source tree and bindings

- [ ] 2.1 `source_tree.rs` and the Rust tree types: carry `label` and `open` on a record/action/component `visualizer` value and `open` on each property; nothing on element functions and aliases. Tests: the three scenarios of "A resolved visualizer carries kind labels and starting folds", JSON round trip
- [ ] 2.2 `packages/language-protocol` types, and the node and wasm bindings that pass the tree through (check their snapshot tests)

## 3. Viewer: kinds

- [ ] 3.1 `labels.ts`: `kindWords(name)` by the case-words rule (two capitals in a row or three characters or fewer kept), a case-qualified kind as its case. Tests: "Kinds in words", "A labelled kind"
- [ ] 3.2 `source.ts`: one `kindShown(property, element)` replacing `impliedKind`: strip `?`, follow aliases, last-segment comparison, union case, unknown type shows the kind. Tests: every scenario of "A kind reads only what the property's type leaves open"
- [ ] 3.3 Use the label or words for kinds on rows, group headers, chips, field lines, folded values and summaries, with `aria-label`; hover card keeps the written name; Source and tag readings unchanged. Update the viewer tests that assert `.sheet-kind` / `.nested-kind` text and `playground` browser scripts that find rows by kind text (`check-inspector-browser.mjs`)
- [ ] 3.4 Modified polish scenarios: "Unfolding a paint", "A folded value named by its one setting", "The type names the kind", "A case of the property's union", "An element value's kind reads its case in words", the summary scenarios, "A survey's completion reads folded", "Unfolding a deep value", "A short element value on its field's line" (`Color`), "A visualizer keeps a value off its line", "Unfolding a deep value" (`go`)

## 4. Viewer: header line

- [ ] 4.1 `writtenField` / `writeNested`: header line for values not read on their lines (a line-read value keeps its line, its properties their own nodes) (chevron left of the label, label column, icon, chip, folded name or summary, menu); nested fields under the label, a step in; the value column as the element value's node with its key drawn once; drop the line that read only the kind
- [ ] 4.2 Layout pass in `index.ts`: nested fields align under the label instead of the kind; shared label column unchanged
- [ ] 4.3 Hover: kind card on icon and chip; the label's card adds the kind's written name when neither shows
- [ ] 4.4 Tests: "The type names the kind", "The type leaves the kind open", "Nothing visible in the value column", "A label's card names the kind", "An element value under its label"; coverage test still finds every key once with every inspector open
- [ ] 4.5 Split inspector requirements keep their behavior: tests for "Reaching the line by Tab", "An unset description", "A label's hover card"

## 5. Viewer: folds

- [ ] 5.1 `index.ts`: replace `#valuesOpen` for values not read on their lines with fold units in `folded` keyed by the element; one key for a value drawn as a group and as a field; short values keep a private open set cleared when their inspector closes
- [ ] 5.2 Units are found from the tree (every property's element value an inspector reads as a field, per `nestable`, and not on its line), not from drawn fold controls, so closed inspectors count. Defaults: inspector units start folded; property `open`, else kind `open`, else the viewer's rule, for inspector units and deep groups; the snapshot at the first fold includes them; `folded=undefined` restores them
- [ ] 5.3 `collapseAll` gathers keys from the tree, not `#foldKeys`' drawn controls; `collapseAll` / `expandAll` include inspector units and skip short values; keys follow moved items (`#chosenFolded` remapping) and drop with their values, firing `nx-fold` as for groups
- [ ] 5.4 Selection: values opened by a host selection leave `folded` and fire `nx-fold` with the selection, as groups do; "A redraw selects the shut value…" unchanged
- [ ] 5.5 Tests, one per scenario: "A property that starts open", "A property's choice wins over its kind's", "A deep value that starts open", "A short value keeps its line", "The host's folds win", "Keeping an opened value across views", "Expanding everything", "Collapsing everything", "Values in closed inspectors", "The host sets the folds", "Nothing folded", "Back to the defaults", the three "Selecting opens…" scenarios, "A deep value in an inspector", "A deep value that cannot be a group"
- [ ] 5.6 README: header line, kind words and labels, `open`, inspector values in `folded`, and that a `folded` saved by an earlier release opens inspector values once

## 6. Checks

- [ ] 6.1 Rust tests for `nx-program`, `nx-language-service`; TypeScript tests and typecheck for `language-protocol`, `viewer`, bindings
- [ ] 6.2 Playground browser scripts, plus a browser check with ReachMe's personal-card chat link and a large link (a fixture copied into the playground) before and after setting labels and `open`
