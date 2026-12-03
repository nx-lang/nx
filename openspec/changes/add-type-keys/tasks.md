## 1. Syntax

- [ ] 1.1 `crates/nx-syntax/grammar.js`: add `key_clause` (`key name` or `key { name… }`, at least
  one name) as an entry of a `record_definition`, `action_definition` and union case body, add
  `alias('key', $.markup_identifier)` to `_property_name`, and add
  `optional(seq('key', field('key', choice($.value_expression, $.values_braced_expression))))`
  between `iterable` and `body` in `value_for_expression` and `elements_for_expression`. Regenerate `parser.c`, `grammar.json` and
  `node-types.json`, and add the new kinds to `syntax_kind.rs`.
- [ ] 1.2 `queries/highlights.scm`: scope `key` in both positions.
- [ ] 1.3 Parser tests (`crates/nx-syntax/tests/parser_tests.rs`): both clause forms, a clause before
  type parameters, a clause after a field (parses, for lowering to report), `key { }` and a path as
  syntax errors, `for … key …` in value and element position with a plain, a one-item braced, a
  composite braced and an empty braced key, a multi-line loop header, a key clause in an action and
  in a union case body, and `key` as a first field, a later field (`Pair`), an attribute, a member,
  an iterable and a binding. Any change to an existing parser snapshot, or to the parse of NX source
  embedded in Rust or TypeScript tests, is a regression.

## 2. Lowering and HIR

- [ ] 2.1 `crates/nx-hir`: add the key clause (field names with spans) to `RecordDef`, and an optional
  `key: ExprId` to `Expr::For`. Lower both, and report `misplaced-key-clause`.
- [ ] 2.2 Carry the key in the module interface (`InterfaceItemKind::Record`) so another module's
  records and loops see it.
- [ ] 2.3 Add `RecordKind::Key { target }`, `KEY_RECORD_SUFFIX`, `key_record_name` and
  `is_key_record_name`. Synthesize `T.Key` from the effective shape (`records.rs`) for a record whose
  own clause declares a key, with no update record, property union or key of its own. A union has
  no `.Key`: `U.Key` resolves to a case named `Key` or reports `unknown-key-record`.
- [ ] 2.4 Make scope resolution (`scope.rs`) bind the item and index for the key expression as for
  the body. Update the other `Expr::For` walkers (`components.rs`, `lower.rs`) to visit the key.
- [ ] 2.5 HIR tests: the clause in the HIR, `misplaced-key-clause`, a key record's fields in clause
  order, and no `T.Key.Update`.

## 3. Type rules

- [ ] 3.1 `crates/nx-types`: check key fields against the effective shape (`unknown-key-field`,
  `duplicate-key-field`, `invalid-key-field-type` with the key-type rule), and `redeclared-key`.
- [ ] 3.2 Compute a record's and a union's effective key, across modules.
- [ ] 3.3 Report `unknown-key-record`, naming the declaring record when the key is inherited.
- [ ] 3.4 Type `for … key` with the item and index in scope (`invalid-for-key`; a one-item brace is
  its item, an empty brace is an error). Take the default key from the item type after aliases are
  resolved, ignoring type arguments. Record each loop's
  resolved key, written or taken from the item type, in the module analysis, as range loops are
  recorded today.
- [ ] 3.5 Checker tests for every scenario in `specs/type-keys`.

## 4. IR format and emission

- [ ] 4.1 `crates/nx-ir`: add `NX_IR_REQUIRED_FEATURE_KEYS_V1`, give `for`/`forRange` a trailing
  `Op::Trailing(NODE)` key, refuse a key without `keys-v1` in the reader beside the
  `standard-math-v1` check (`image.rs`), and print `key <expr>` in `explain.rs`.
- [ ] 4.2 `crates/nx-codegen`: add `key` to `CodegenExpressionKind::For` (`builder.rs`). Emit the key
  node inside the loop frame after the item and index slots, as a `member` read, an `array` of reads
  or the written expression, after the body's nodes, with a default key's nodes on the loop's
  span. List `keys-v1`. Never key the `with` rewrite's binding `for`. Make every static
  walk visit the key: feature detection (`declaration_contains`), the module table and referenced
  declarations, formula captures (`formulas.rs`), the templates builder and debug spans. The JS
  emitter walks it for analysis and doesn't evaluate it.
- [ ] 4.3 Declare a referenced `T.Key` as a plain record. Emit none for loops alone.
- [ ] 4.4 Emitter tests (`ir_tests.rs`): every scenario in `specs/nx-ir-format`, an unkeyed loop's
  bytes unchanged, two compilations byte-identical, a key that calls another module's function
  (its module is in the table), a keyed loop inside a formula (the key's slots are captured), a key
  with `??` (lists `occurrence-v1`), and a construction inside a key (a template root).

## 5. Runtimes

- [ ] 5.1 `crates/nx-ir-runtime/src/module.rs`: know `keys-v1`, read the key operand, add it to
  `Node::children` (and so to stored-value reachability and the environment capture walk in
  `environment.rs`), and don't evaluate it. Test that a keyed and an unkeyed loop give the same value and count, and that a
  key without the feature is refused.
- [ ] 5.2 `runtime/typescript/src/index.ts`: add `NX_IR_REQUIRED_FEATURE_KEYS_V1` to
  `knownFeatures`, validate the trailing operand and the feature, include it in every child walk,
  and skip it in evaluation. List `keys-v1` in `runtime/typescript/README.md`. Same tests, and
  rebuild `dist`.

## 6. Tooling

- [ ] 6.1 TextMate grammar (`src/vscode/syntaxes/nx.tmLanguage.json`): the key clause in a record
  body, and the keyword `key` in a loop header (after a complete operand, not after `in`, `.` or an
  operator) with a braced-key begin/end ahead of the body rule.
  Grammar tests in `src/vscode/test/grammar` for every scenario in
  `specs/editor-syntax-highlighting`, a key on a continuation line (the body still scoped), and the
  corpus test.
- [ ] 6.2 Hover (`crates/nx-language-service/src/hover.rs`): print the clause in `record_signature`,
  field hover inside the clause, and hover on `T.Key`. Completion: the effective fields not yet
  named inside a clause, and `key` after a loop's iterable. Tests for each scenario.
- [ ] 6.3 Source tree: the `keyClause` role keyed `$key` with references keyed by position, and the
  loop's key child in the slot `$key`. Add the role to `packages/language-protocol` and render it in
  `packages/viewer`. Coverage test over every `.nx` file, and a key-uniqueness test with a record
  keyed by its own field named `key`.
- [ ] 6.4 `crates/nx-cli` typegen: reject `T.Key` in an exported contract with the `T.Props` check.
  Test that a key clause changes no generated file.
- [ ] 6.5 Source edits: a test that an edit can spell a value named `key` (`source_edit.rs`), which
  stays out of `KEYWORDS`.
- [ ] 6.6 Declaration schemas: map `T.Key` as a plain record. Test a function parameter typed
  `Member.Key`, and that a key clause changes no schema.

## 7. Corpus and docs

- [ ] 7.1 Add `specs/ir-conformance/keys` (`program.json`, sources and `expected/`) with the
  entrypoints the `nx-ir-format` delta lists (a base in another module of the program, a written
  composite key, a key reading the index, a keyed loop in element position in a component, and a
  `T.Key` returned to the host), register it in `manifest.json`, describe it in the
  corpus `README.md`, and confirm every other program's images are unchanged.
- [ ] 7.2 `docs/nx-ir-format.md`: the `for` and `forRange` rows of the node table, *Required features*,
  and a note under *Evaluation cost* that the key is not evaluated yet.
- [ ] 7.3 Website reference: a *Keys* section in `reference/syntax/types.md` (clause, key types,
  inheritance, `T.Key`, the precedent) and a *Keyed loops* section in `reference/syntax/for.md`
  (default key, `key` override, one-item and empty braces, position). Say that a list of keyed items
  must not repeat a key, and show `for m, i in ms key i` as the opt-out. Replace the line that says
  to use the index form for stable keys. Add the clause and the loop key to `nx-grammar.md` and
  `nx-grammar-spec.md`.
- [ ] 7.4 Style guide (`reference/style-guide.md`): the key clause on its own first line of the body,
  `key email` for one field and `key { a b }` for several, with no commas, and `for … key` on the
  loop header line.
- [ ] 7.5 Run `cargo test`, the TypeScript runtime tests, the VS Code grammar tests and the website
  build.
