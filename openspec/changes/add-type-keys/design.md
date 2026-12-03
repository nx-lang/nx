## Context

How the pieces this change touches work today:

- **`for`.** `crates/nx-syntax/grammar.js` has two loop rules, `value_for_expression` and
  `elements_for_expression`, both `for item[, index] in iterable body`. Lowering makes one
  `Expr::For { item, index, iterable, body }` (`crates/nx-hir`). The checker types the iterable as a
  sequence, an optional or an integer range, and records range loops (`crates/nx-types/src/infer.rs`).
  `crates/nx-codegen` writes a `for` (kind 13) or a `forRange` (kind 22) node,
  `[kind, slot, str, slot?, str?, iterable, body]`. The `with` rewrite also writes a kind-13 node, as
  a binding over one value (`CodegenExpressionKind::Let`), so not every `for` node is a loop.
- **Trailing operands already exist.** `crates/nx-ir/src/image.rs` validates node layouts from a table
  of operand shapes. `Op::Trailing(NODE)` is the optional base of `envUpdate`, and `Op::Trailing(FLAG)`
  is the `environment-v3` flag on `actionHandler`. Both are left out when absent, so images without
  them are unchanged. That is the pattern for the key.
- **Derived records.** `T.Update`, `T.State` and `T.Props` are `RecordDef`s with a `RecordKind` that
  names their source (`crates/nx-hir/src/lib.rs`). Lowering synthesizes them. The checker reports a
  derived name that doesn't exist (`unknown-state-record`, `unknown-props-record`). IR declares a
  derived record only when the program references it. `typegen` rejects `T.Props` in an exported
  contract.
- **`emits`.** An `emits_group` is `emits { entry… }`, a braced, whitespace-separated list with at
  least one entry (`repeat1`). It is scoped by `highlights.scm` and the TextMate grammar, printed by
  hover's `component_signature`, and walked by the source tree. The key clause copies this shape.
- **Record bodies.** A record body is a list of `property_definition`s. A generic record's type
  parameters are entries of that list too (`TKey:type`), and validation requires them to come before
  every field. `key` is already a field name in the corpus:
  `type Pair = { TKey:type TValue:type key:TKey value:TValue }` (`generic-records`). `where` is the
  precedent for a contextual keyword that is also a valid field name (`_property_name` aliases it).
- **One parser, two highlighters.** Every Rust crate, the WASM SDK and the language service parse with
  the tree-sitter grammar. Highlighting is `queries/highlights.scm` and the TextMate grammar
  `src/vscode/syntaxes/nx.tmLanguage.json`, which VS Code, Monaco (through Shiki) and the website
  share.
- **No source formatter.** NX has no source formatter: no LSP formatting provider, and nothing in
  `crates/` reprints source. The only printer of declarations is hover (`hover.rs`). This change has
  no formatter work. The style guide states the layout instead.

## Goals / Non-Goals

**Goals:**

- A type says once which fields identify it, and every `for` over it uses that unless the loop says
  otherwise.
- The IR carries exactly what PR #92 needs: one optional key node on `for` and `forRange`, and no
  other change to the IR.
- Nothing changes for a program without keys: the same images, values, operation counts and
  generated types.

**Non-Goals:**

- Keyed rows at run time: matching, the move rule, `nx-ir-duplicate-key`, the cost of evaluating a
  key (PR #92).
- Other users of keys: component state identity, Update records on lists, Visual identity. They will
  read the same clause later.
- Host types for keys (`<Name>_key` in C# and TypeScript), key clauses in declaration schemas (a
  `T.Key` maps as a plain record, but no schema says which fields are a record's key), and keys in
  the IR declaration table.
- Keys on actions, union cases declared inline, component state or props.

## Decisions

### 1. The clause is a contextual keyword, parsed anywhere in a record body and accepted only first

The grammar accepts a `key_clause` as any entry of a `record_definition` body, not only the first
one. Lowering then reports `misplaced-key-clause` for a clause that
is not the first entry, or a second clause. This gives a clear message where a first-only grammar
would give a bare parse error, because `key email` after a field would lex as a modifier and a name.

`key_clause` is `'key' field_name` or `'key' '{' repeat1(field_name) '}'`. `key` becomes a keyword
token, so `_property_name` gains `alias('key', $.markup_identifier)`, as it has for `where`. That
keeps `key: string` and `key?: string` as fields wherever they are written. Tree-sitter offers a
keyword only in states where it is valid, so `key` stays an identifier in attributes, members,
bindings and expressions. In a loop, `key` is an optional field between `iterable` and `body`
in both loop rules, `optional(seq('key', field('key', choice($.value_expression,
$.values_braced_expression))))`. A non-empty braced sequence is not a `value_expression` in this
grammar (only `{}` is), so without the `choice` a composite key `key { m.a m.b }` would not parse;
the same gap is why a braced list can't be a `for` iterable today. With it, the first brace after
`key` is the key and the next one is the body. A one-item brace is that item, as everywhere in NX,
and `key {}` parses and is rejected by the checker.

`action_definition` and union case bodies accept a key clause too, so lowering can report
`misplaced-key-clause` ("only a `type` record may declare a key") instead of a parse error whose
recovery reads `key id id: string` as a field with a modifier. Emitted actions, `state` groups and
component signatures don't, because no author expects identity there.

The clause comes before type parameters. The owner placed it on the first line, and a type parameter
is not a field, so "type parameters come before every field" still holds.

*Alternatives.* A first-only grammar is smaller but gives worse errors. An attribute-like form
(`@key(email)`) or a field modifier (`key email: string`) would not support composite keys in written
order, and the owner chose the clause.

### 2. Key types: exact, single, cheap to compare

A key field is required, single-valued and one of `string`, `int`, `int32`, `int64`, `boolean`, a
constant union, or an alias or constrained type of these. The reasons:

- **Required and single.** A row needs exactly one key. An empty value would make every keyless row
  collide. A sequence would also make a composite key ambiguous, because `{ a b }` flattens. SQL keys
  are `NOT NULL` for the same reason.
- **No floats.** `NaN` is never equal to itself, and `2 == 2.0` is `true` while the two are written
  differently. PR #92 compares keys "as values are written", so a float key would give different
  answers to `==` and to the runtime.
- **No records or unions with fields.** Comparing a whole record costs as much as the record, and a
  record's identity should not change when one of its fields changes. Name the id field instead.
  The open-question list has the alternative.
- **No `object`, function types or type parameters.** Their shape, and so whether they compare
  cheaply or at all, is unknown where the key is declared.

A written `for … key` expression follows the same rule, or is a braced sequence of such expressions,
which matches the clause's composite form. A one-item brace is that item, and an empty one is
`invalid-for-key`.

### 3. One key per inheritance chain

A record inherits its base's key and cannot declare another (`redeclared-key`). A union that extends
a keyed abstract record has that key. So a `for` over `Entity*` and a `for` over `Member*` agree on
what identifies an item, and a list that mixes subtypes has one key. The key may name inherited
fields, so a subtype of a keyless base can declare one over fields it inherits.

The key travels with the record across modules. The module interface (`InterfaceItemKind::Record`)
carries the key field names, so a record that extends a base from another module, and a loop over
items of that base, see it. Field existence and field types are checked against the *effective*
shape (`crates/nx-hir/src/records.rs`), where inherited fields are resolved. Lowering can't do this
check, because a base can be in another module.

### 4. `T.Key` is a record, only on the record that declares the clause

`T.Key` is a derived record (`RecordKind::Key { target }`) with the key fields in clause order and no
defaults. This follows `T.State`: one shape rule, whatever the number of fields. It exists only on the
record whose clause declares the key. A subtype that writes `Member.Key` gets `unknown-key-record`,
with a message that names the declaring record and suggests its `Key`. So a hierarchy has one key
type, not one nominal key type per subtype that can't be assigned to the others.

It has no `.Update`, `.Property` or `.Key` of its own. A key is replaced whole, not patched, and
leaving these out keeps the synthesized surface small. Because inherited key fields get their types
from the effective shape, `T.Key`'s fields are resolved where effective shapes are, not in lowering
the way `T.State` is.

### 5. A loop's key value is the field, or the list of fields, not a `T.Key`

For a key of one field, the loop's key value is that field's value. For several fields, it is the
list of their values in clause order. A type's key therefore compiles to exactly what an author
could write as `for … key m.email` or `for … key { m.workspace m.email }`. It costs one `member` node
per field per row, and it needs no `T.Key` declaration in the image. Lists compare structurally, and
every item is exactly one value (Decision 2), so two keys are equal exactly when their fields are.

*Alternative.* Construct a `T.Key` record per row. Then the row key equals the typed key record,
which the later users (Update records on lists) might want. But it costs a record construction and
type check per row, makes the IR declare `T.Key` for every keyed loop, and gives a `for … key m.email`
override a different shape from the type's default. See Open Question 1.

### 6. The IR operand: a trailing node behind `keys-v1`

`for` and `forRange` become `[kind, slot, str, slot?, str?, node, node, node?]`. The last node is the
key, and it is left out when there is none (`Op::Trailing(NODE)` in the layout table). A key cannot go
earlier in the node, because that would shift the iterable and body operands that every runtime
already reads by position.

- **Scope.** The key node is evaluated in the loop's frame, with the item slot (and the index slot,
  when the loop has one) bound to one item and its position. It is built after the frame allocates
  those slots, so it reads them with ordinary `slot` nodes.
- **Order and spans.** The emitter builds the iterable, then the body, then the key, so the key's
  nodes follow the body's and precede the `for` node. A type's default key is `[14, [4, slot, name],
  field]` per field (an `array` of them for several), and its nodes take the span of the whole loop,
  since they have no source text of their own and the loop's span is the one `Expr::For` already
  records (it holds no span for the item binding). A written key keeps its own spans. Two
  emitters therefore write the same bytes.
- **Feature.** A module with any key lists `keys-v1`. A runtime that predates the feature refuses the
  module by name. A module that holds a key without the feature is refused as malformed by the
  reader (`crates/nx-ir/src/image.rs`), beside the `standardMath`/`standard-math-v1` check, so both
  runtimes and `ir explain` share one check. The schema version and the ABI are unchanged, because
  adding an optional operand behind a feature changes how no old image is read.
- **A child for everything but evaluation.** The key is a child of its node for required-feature
  detection, the module table and referenced declarations, formula and handler captures, the
  templates section, debug spans and every runtime walk over a node's children (`Node::children`,
  stored-value reachability). Only evaluation skips it until PR #92. Otherwise #92 would evaluate a
  key whose module was never linked or whose captured slots were never bound, and keyed images would
  change a second time when that was fixed.
- **`ir explain`** prints `for m in members key m.email yield`, putting the key where the source
  writes it.
- **Templates section.** No layout change. A `for` is an items hole whose node is the `for` node, so
  the key rides along inside it. Because the templates builder walks `node_operands`, a construction
  inside a key (`key label(<Tag />)`) becomes a template root like any other.
- **Not a `T.Key`.** The declaration table gets no key, and a type's key is resolved into each
  loop's operand at compile time. A runtime never needs to know which records have keys.

### 7. Today's runtimes validate the key and don't evaluate it

Both runtimes evaluate a `for` only for its value, and the key does not change the value. So the Rust
and TypeScript runtimes learn `keys-v1`, validate the operand and skip it. Values and operation counts
stay exactly what they were, the corpus `operations.json` files don't move, and a key that would fail
can't fail a value. The JS emitter (`emit.rs`) also ignores it. PR #92 starts evaluating the key and
defines its cost.

*Alternative.* Evaluate and discard the key now, so counts already include it. That changes counts
twice (now and when #92 defines when a key is evaluated) for no behaviour.

### 8. Tooling and codegen stay small

- **Source tree.** A new `keyClause` role for the clause (not `key`, because every source node
  already has a `key` property), keyed `$key` so it can't collide with a field named `key`, with a
  `reference` child per field keyed by position. The loop's key expression is a child of the `loop`
  node in the slot `$key`, which no binding name can spell. `packages/language-protocol` adds the role,
  and `packages/viewer` renders it as it renders other declaration members.
- **Hover** prints the clause as the first body line in `record_signature`. Field hover inside the
  clause reuses field hover. **Completion** inside a clause offers the effective fields it doesn't
  name yet, like the `with` field list does.
- **Highlighting.** `keyword.declaration.key.nx` in a record body, `keyword.control.key.nx` in a loop
  header. In the TextMate loop rules, the header gets a begin/end for a braced key before the body
  rule, so a braced key is not taken for the body. It matches only *the keyword* `key`: one that
  follows a complete operand (a name, a literal, `)` or `}`) and whitespace, not one directly after
  `in`, `.` or an operator, so `for k in key {`, `for m in pair.key {` and `for m in xs ?? key {`
  open the body. A bare `key <expr>` is matched up to the body's
  `{`. Only a key on the same line as `in` is guaranteed to be scoped: TextMate reads line by line,
  and a continuation line `  key m.email` looks the same as two items of a braced list. Such a line
  must not break the body's scoping, and tests pin that.
- **Source edits.** `key` does not join `KEYWORDS` in `source_edit.rs`. That list holds `where`,
  which is just as contextual, so the reason is not that `key` is unreserved. The reason is that a
  source edit only spells names in expression and attribute positions, and `key` is never a keyword
  there: only as the first token of a record body entry or directly after a loop's iterable. A test
  pins that an edit can spell a value named `key`.
- **Declaration schemas.** A `T.Key` maps as the plain record it is, through the existing record
  mapping. A key clause changes no schema.
- **Codegen.** Generated types don't change. `typegen` rejects `T.Key` in an exported contract,
  reusing the `T.Props` check. No host API takes a key yet, and the later users will decide its wire
  form.

### 9. Diagnostics

| Code | Where | When |
| --- | --- | --- |
| `misplaced-key-clause` | lowering | A key clause that is not the first entry of a record body, a second one, or one in an `action` or union case body |
| `unknown-key-field` | checker | A key names a field the record neither declares nor inherits |
| `duplicate-key-field` | checker | A key names a field twice |
| `invalid-key-field-type` | checker | A key field is optional, a sequence, or not of a key type |
| `redeclared-key` | checker | A record declares a key below a base that has one |
| `unknown-key-record` | checker | `T.Key` for a record whose own clause declares no key |
| `invalid-for-key` | checker | A `for … key` expression is not one key-typed value or a non-empty braced sequence of them |

The names follow the existing kebab-case codes (`unknown-state-record`, `duplicate-union-case`,
`invalid-constraint`).

### 10. Alignment with PR #92

What #92 assumes (Decision 6 and `reactive-runtime` "A for block keeps its rows by key") and what
this change defines:

| #92 assumes | Here |
| --- | --- |
| `for` and `forRange` gain one optional key operand | Yes: a trailing node, left out when absent |
| a node evaluated in the row's scope after the item is bound | A node evaluated in the loop's frame with the item and index slots bound. See the first mismatch below |
| filled from `for … key …` or the item type's `key` clause | Yes, and from a union's or subtype's inherited key |
| absent means position | Yes |
| the key's value is compared as values are written | Yes. Key types are chosen so that this agrees with `==` |
| a required IR feature (Decision 6 list) | `keys-v1` |

Mismatches and gaps to fix in #92:

1. **The key can't be evaluated in "the row's scope".** To match a new item to an old row, a runtime
   needs the item's key *before* it chooses a row. So the key is evaluated with the item and index
   bound to the new item, not in a kept row's cells. We recommend #92 say "evaluated with the item
   and its index bound, before the item is matched to a row".
2. **The key can read the index.** `for m, i in ms key i` is legal, and its key is the position,
   which is the same as having no key. #92's rules work for it, but a key that reads the index makes
   every row after an insertion look new. We keep this, as the explicit way to opt out of a type's
   key, and #92 should not assume a key is independent of position.
3. **Cost.** #92's `nx-ir-format` delta charges the `for`/`forRange` node and its body, but says
   nothing about evaluating the key. Here the key costs nothing because it isn't evaluated. #92 needs
   to state when the key is evaluated (once per item per run of the iterable, we expect) and charge
   its nodes like any others, so the two runtimes and phase 4 agree.
4. **Composite key values are lists.** A composite key's value is a list, so `nx-ir-duplicate-key`
   names something like `["w1", "a@x.dev"]`. #92's scenarios use single keys (`7`, `id`) and don't
   conflict, but its diagnostic text should allow a list.
5. **Feature.** #92 must accept `keys-v1` (it will, by building on this change) and refuse a keyed
   image that doesn't list it, as specified here.
6. **Parsers.** #92 Decision 6 counts "three parsers and two highlighters". There is one parser
   (tree-sitter, shared by Rust, WASM and the language service) and two highlighters. Only the count
   is wrong.
7. **Generated C# and TypeScript types.** #92 Decision 6 lists them as part of this change's surface.
   This change deliberately generates none (Decision 8). #92 doesn't depend on them.
8. **Formatter.** #92 Decision 6 lists "the formatter". NX has no source formatter (Context), so there
   is none to change.
9. **Duplicate keys from a default key.** Every loop over a keyed type now has a key without writing
   one, so a list that repeats an item fails a flush under #92's `nx-ir-duplicate-key`, at a loop
   that never wrote `key`. See the risk below.
10. **The key subtree is analysed now.** The key is a child for every static analysis already
    (Decision 6), so #92 can evaluate it as it stands: its modules are linked, its captures bound,
    its features listed.

### Changes #92 needs

To apply to `add-reactive-template-runtime` once both specs are approved:

1. Replace "evaluated in the row's scope" with "evaluated with the item and its index bound, before
   the item is matched to a row".
2. Don't assume a key is independent of position: `key i` is legal and behaves as position does.
3. Define when the key is evaluated (once per item per run of the iterable, we expect) and charge
   its nodes like any others, in the `nx-ir-format` cost rules and `operations.json`.
4. Let `nx-ir-duplicate-key` name a list, the value of a composite key.
5. Refuse a keyed image without `keys-v1` (the reader already does, so this is a test, not code).
6. Decision 6: "three parsers" is one parser (tree-sitter) and two highlighters.
7. Decision 6: drop generated C# and TypeScript key types from this change's listed surface.
8. Decision 6: drop "the formatter"; NX has none.
9. Duplicate keys from a default key: `nx-ir-duplicate-key` should name the type whose clause
   supplied the key (or say the loop wrote it) and suggest `key i` on the loop, and the keyed-loop
   docs should say a list of keyed items must not repeat a key.
10. Rely on the key being linked, captured and feature-listed already (Decision 6). #92 should
    evaluate it, not change how it is emitted.

## Risks / Trade-offs

- [`key` as a keyword breaks an existing name] → It is contextual, and `_property_name` aliases it.
  Tests cover `Pair.key`, `<Row key={…} />` (in `crates/nx-ir-runtime/examples/profile-programs/list.nx`),
  a first field named `key`, and the corpus coverage test over every `.nx` file.
- [A type's key silently changes loop images] → Every loop over a keyed type gains an operand and its
  module gains `keys-v1`. That is intended. No corpus program declares a key today, so no existing
  golden changes, and the new `keys` program pins the shapes.
- [A default key turns repeated items into a run-time failure under #92] → A loop over a keyed type
  gets a key it never wrote, so a list that shows the same member twice (a list joined with itself,
  a "recent" list with repeats, a composite key that isn't unique in a filtered view) renders today
  and will fail a flush under #92's `nx-ir-duplicate-key`. The default is the owner's decision. We
  mitigate it with the docs (task 7.3 says a keyed list must not repeat a key and shows `key i` as
  the opt-out) and with #92's diagnostic naming the type and suggesting `key i` (Changes #92 needs,
  item 9). The opt-out needs the index binding (`for m, i in ms key i`).
- [Row key and `T.Key` differ in shape] → Decision 5. Kept as Open Question 1, so the later users can
  revisit it before anything persists keys.
- [The TextMate loop header grows another branch] → A `key {` begin/end keeps a braced key from
  being read as the body (Decision 8). Only a key on the `in` line is guaranteed to be scoped. Grammar
  tests cover a braced key, a key on a continuation line (body still scoped), prose containing "key",
  and `key` as an iterable and as a binding.

## Migration Plan

Additive. No source, image or host changes for programs without keys. Land this before PR #92's
section 7 (keyed rows). #92 then reads the operand this change defines.

## Open Questions

1. **What is a composite key's row value?** Recommended: the list of field values (Decision 5).
   Alternatives: a `T.Key` record per row, which unifies the row key with the typed key but costs a
   construction per row and makes overrides a different shape; or a `T.Key` only for composite keys.
2. **Is `T.Key` of a single-field key a record or the field's type?** Recommended: always a record,
   following `T.State` and `T.Props`. Alternative: `Member.Key` = `string` for `key email`, as EF
   Core and Prisma treat single keys. That matches the row value of a single key but gives two shape
   rules and a derived alias, which the language has none of today.
3. **May a subtype redeclare its base's key?** Recommended: no (`redeclared-key`). Alternative: a
   subtype's key overrides the base's for loops over the subtype. That makes a loop over the base
   and one over the subtype disagree about the same items.
4. **Does the clause go before or after type parameters?** Recommended: before, as the owner's "first
   line" says. Alternative: after the type parameters and before the fields, which reads as
   "parameters, then identity, then fields".
5. **Should `typegen` emit `<Name>_key`?** Recommended: no, reject `T.Key` like `T.Props` until a host
   API takes a key. Alternative: emit a `<Name>_key` companion with the key fields and the
   `$type` `<Name>.Key`. This is cheap but fixes a wire form before any user needs one. Note that C#
   generation already uses "keys" for typed property keys (`UserProperties`), so a `_key` companion
   would also need clear naming.
6. **Should a key field be allowed to be a keyed record?** Recommended: no. Name the id field. The
   alternative compares a record field by that record's own key (`key { workspace email }` with
   `workspace: Workspace`), which is like a foreign key. It is natural, but recursive, and it is
   easy to add later.
7. **Should a key expression be allowed to read the loop index?** Recommended: yes, as the explicit
   opt-out (`key i`). Alternative: forbid it, so a key never depends on position. Then a type's key
   can't be turned off for one loop.
8. **Feature name.** Recommended: `keys-v1`, short and plural like `ranges-v1`. Alternative:
   `keyed-for-v1`, which is narrower and leaves room for separate features for the later users.
