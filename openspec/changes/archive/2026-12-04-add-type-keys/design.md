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
- A key type. There is no `T.Key`: the clause names fields, and nothing in the language, the IR,
  generated host types or declaration schemas names a key as a whole (Decision 4).
- Keys in generated host types, declaration schemas and the IR declaration table.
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

### 2. Key types: exact, single, compared by value

A key field is required and single-valued, and its type, after aliases and constraints are
resolved at every depth, is a *key type*: `string`, `int`, `int32`, `int64`, `boolean`, a constant
union, or a concrete, non-generic record with at least one field, whose every field is required,
single-valued and of a key type, and which does not contain itself. Derived records such as
`T.State` qualify on the same terms. The reasons:

- **Required and single.** A row needs exactly one key. An empty value would make every keyless row
  collide. A sequence would also make a composite key ambiguous, because `{ a b }` flattens. SQL keys
  are `NOT NULL` for the same reason.
- **No floats.** `NaN` is never equal to itself, and `2 == 2.0` is `true` while the two are written
  differently. PR #92 compares keys "as values are written", so a float key would give different
  answers to `==` and to the runtime.
- **Records of key types, by value.** The owner allows a record field built only from key types, so
  an author can name a key with a wrapper of their own: `type MemberRef = { workspace: string email:
  string }` and `key ref`. It compares by value, field by field, which is what `==` does for records
  ("a record to a record of the same declared type whose every field is equal") and what writing
  the value gives. The record must be concrete (an abstract record admits shapes the declaring site
  can't see), non-generic, free of floats, optional fields, sequences and unions with fields at
  every depth, and not recursive (a record that reaches itself through its fields is refused,
  because its comparison has no bound). A record with no fields is refused too: its value is the
  same for every item, so any list of two would be a duplicate. The diagnostic names the path to
  the field that fails, such as `ref.score`, the field through which the record reaches itself, or
  that the record has no fields.
- **A keyed record is compared whole.** When a key field's type is a record that has its own key
  clause, that clause plays no part: the field compares by all of the record's fields. So with
  `workspace: Workspace` in a key, renaming a workspace changes every member's row key. This keeps
  one comparison rule (the one `==` uses). An author who wants the foreign-key behaviour names the
  id field instead (`workspaceId: string`).
- **No unions with fields, `object`, function types or type parameters.** Their shape, and so whether
  they compare cheaply or at all, is unknown where the key is declared.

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

### 4. The clause is a hint, not a type

The key clause declares which fields form the type's default key. `for` uses it as its default, and
tools may read it later. It is not a type: there is no `T.Key`, nothing constructs a key, and no
host sees a key type. This follows SQL, where a table has one primary key and may have other unique
keys, each naming its columns, and no key object exists. A function that needs to name a member by
its key takes the fields (`find(workspace: string, email: string)`), or a record the author declares
for the purpose (`MemberRef`), which Decision 2 allows as a key field.

An earlier draft derived a `T.Key` record, like `T.State`. The owner dropped it on 2026-12-03:
it added a derived declaration kind, IR declarations, a schema mapping and a `typegen` rejection,
and none of the planned users needed it yet.

### 5. A loop's key value is the field, or the list of fields

For a key of one field, the loop's key value is that field's value, which is a record value when the
field's type is a record. For several fields, it is the list of their values in clause order.
Nothing is wrapped. A type's key therefore compiles to exactly what an author could write as
`for … key m.email` or `for … key { m.workspace m.email }`, and costs one `member` node per field
per row. Lists and records compare structurally, and every item is exactly one value (Decision 2),
so two keys are equal exactly when their fields are.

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
- **No key in declarations.** The declaration table gets no key, and a type's key is resolved into
  each loop's operand at compile time. A runtime never needs to know which records have keys.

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
- **Declaration schemas and codegen.** Neither changes: a key clause is not in a schema or a
  generated type, and with no `T.Key` there is nothing new to map. The later users will decide
  whether hosts see which fields are a key.

### 9. Diagnostics

| Code | Where | When |
| --- | --- | --- |
| `misplaced-key-clause` | lowering | A key clause that is not the first entry of a record body, a second one, or one in an `action` or union case body |
| `unknown-key-field` | checker | A key names a field the record neither declares nor inherits |
| `duplicate-key-field` | checker | A key names a field twice |
| `invalid-key-field-type` | checker | A key field is optional, a sequence, or not of a key type; for a record, names the nested field that fails or the field through which the record contains itself |
| `redeclared-key` | checker | A record declares a key below a base that has one |
| `invalid-for-key` | checker | A `for … key` expression is not one key-typed value or a non-empty braced sequence of them; for a record, names the nested field that fails |

The names follow the existing kebab-case codes (`unknown-state-record`, `duplicate-union-case`,
`invalid-constraint`). Example messages for a record-typed field:

- `` `ref` can't be a key field: its type `MemberRef` has the field `score: float64`, and every field
  of a key record must be a string, an integer, a boolean, an enum or a record of these ``
- `` `ref` can't be a key field: `MemberRef` has the optional field `note?: string` ``
- `` `ref` can't be a key field: `Node` contains itself through `parent` ``

### 10. Alignment with PR #92

What #92 assumes (Decision 6 and `reactive-runtime` "A for block keeps its rows by key") and what
this change defines:

| #92 assumes | Here |
| --- | --- |
| `for` and `forRange` gain one optional key operand | Yes: a trailing node, left out when absent |
| a node evaluated in the row's scope after the item is bound | A node evaluated in the loop's frame with the item and index slots bound. See the first mismatch below |
| filled from `for … key …` or the item type's `key` clause | Yes, and from a union's or subtype's inherited key |
| absent means position | Yes |
| the key's value is compared as values are written | Yes. Key types, records of key types included, are chosen so that this agrees with `==` |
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
4. **Key values can be lists and records.** A composite key's value is a list, and a key field whose
   type is a record has a record value, so `nx-ir-duplicate-key` names something like
   `["w1", "a@x.dev"]` or `MemberRef { workspace="w1" email="a@x.dev" }`. #92's scenarios use single
   scalar keys (`7`, `id`) and don't conflict, but its diagnostic text should allow both.
5. **Feature.** #92 must accept `keys-v1` (it will, by building on this change) and refuse a keyed
   image that doesn't list it, as specified here.
6. **Parsers.** #92 Decision 6 counts "three parsers and two highlighters". There is one parser
   (tree-sitter, shared by Rust, WASM and the language service) and two highlighters. Only the count
   is wrong.
7. **Generated C# and TypeScript types and `T.Key`.** #92 Decision 6 lists "`T.Key` derivation" and
   generated types as part of this change's surface. The owner removed `T.Key` (Decision 4), and no
   generated type changes. #92 doesn't depend on either.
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
   its nodes like any others, in the `nx-ir-format` cost rules and `operations.json`. Also define
   what matching keys costs, in the terms the comparison rule already uses ("every pair it lines
   up"), for scalar, list and record keys, so a loop over wide record keys does no uncounted work
   and the two runtimes count it alike.
4. Let `nx-ir-duplicate-key` print any key value: a scalar, a list (a composite key) or a record (a
   key field whose type is a record of key types), in its written form.
5. Refuse a keyed image without `keys-v1` (the reader already does, so this is a test, not code).
6. Decision 6: "three parsers" is one parser (tree-sitter) and two highlighters.
7. Drop `T.Key` and generated C# and TypeScript key types in both places #92 names them: Decision
   6's list of this change's surface ("`T.Key` derivation", generated types), and the non-goals
   ("The `key` grammar, type rule, `T.Key` and IR operand (Decision 6)", design.md line 34). The
   owner removed `T.Key`, so there is no key type anywhere.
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
- [A record-valued key costs a whole record comparison] → Allowed by the owner, so authors can wrap a
  key. The record is bounded (non-recursive, only key types), so a comparison is as cheap as its
  fields, and the docs recommend scalar keys where one field identifies an item.
- [No key type for the later users] → Update records on lists or Visual identity may want to name a
  key as one value. They can use the field values (Decision 5) or a record the author declares, and
  a key type can be added then if one is needed.
- [The TextMate loop header grows another branch] → A `key {` begin/end keeps a braced key from
  being read as the body (Decision 8). Only a key on the `in` line is guaranteed to be scoped. Grammar
  tests cover a braced key, a key on a continuation line (body still scoped), prose containing "key",
  and `key` as an iterable and as a binding.

## Migration Plan

Additive. No source, image or host changes for programs without keys. Land this before PR #92's
section 7 (keyed rows). #92 then reads the operand this change defines.

## Open Questions

All four were decided on 2026-12-04, when the owner approved the spec, as recommended.

1. **May a subtype redeclare its base's key?** Decided: no (`redeclared-key`). The rejected
   alternative was a subtype's key overriding the base's for loops over the subtype, which makes a
   loop over the base and one over the subtype disagree about the same items.
2. **Does the clause go before or after type parameters?** Decided: before, as the owner's "first
   line" says. The rejected alternative was after the type parameters and before the fields.
3. **Should a key expression be allowed to read the loop index?** Decided: yes, as the explicit
   opt-out (`key i`). The rejected alternative was to forbid it, so a key never depends on position,
   which leaves no way to turn a type's key off for one loop.
4. **Feature name.** Decided: `keys-v1`, short and plural like `ranges-v1`. The rejected alternative
   was `keyed-for-v1`.

## Implementation notes

Readings taken where the spec left room, during implementation:

- **Properties in the spec's scenarios.** NX accepts no `*` or `?` suffix on a property's type
  (`optional-in-type-slot`): a property admits zero only through the `?` mark on its name. So the
  "Unsuitable key fields" scenario's `tags: string*` is tested as `tags: string+` (a sequence), the
  "No key means position" scenario's `labels: string*` as `labels: string+`, and a loop over an
  optional keyed item (`name(m: Member?)` in the `nx-ir-format` delta) as `name(m?: Member)`. Each
  tests the rule the scenario states.
- **A field default in a key record.** Decision 2 requires every field of a key record to be
  required and single-valued. A field with a default is still required (it is never empty), so it
  is accepted; only a `?` field, a sequence or a non-key type is refused.
- **`misplaced-key-clause` is a lowering diagnostic.** Lowering reports through messages, so the
  message starts `misplaced-key-clause:` and the code is read from that prefix, as for the other
  lowering codes that carry one.
- **Field hover in a clause names the declaring record.** For an inherited key field, hover reports
  the field as its base declares it (`Entity.id: string`), which is what hover on that field's own
  declaration reports.
- **Completion of `key` after an iterable** reads the text before the cursor, because a loop header
  being typed rarely parses: it offers `key` after a `for name[, index] in` header whose iterable
  ends in a complete operand and whitespace, and nowhere else. Markup text and strings are ruled
  out from the syntax tree first, so prose that reads like a loop header is not offered `key`. An
  iterable that holds `<`, `>`, `=`, `{`, `}` or `;` (an `if` expression, a comparison, an element
  argument) is not offered `key` either: the text test can't tell where such an iterable ends, and
  missing the offer is the conservative failure.
- **Completion in a clause being typed.** A bare `key ` takes the next field's name, even on a later
  line, as the clause's own, so in an unbraced clause only a name at or before the cursor counts as
  named, and the field the clause took is still offered. A braced clause with no `}` yet does not
  parse as a clause; it is recognized from the body's text (`key {` and names up to the cursor), and
  the fields after the cursor are read from the text, since recovery may swallow one.
- **A record whose body holds a syntax error has no key.** The parser reports the error, and a
  clause it recovered would add a key error for a name it invented or a field it read as the key's.
  `unknown-key-field` lists the record's fields only when it has some. A hint for `key name:`
  (writing the clause and the field as one) is left out: the syntax error already points at the
  `:`, and lowering has no reliable way to tell that slip from other recoveries.
- **Hover on a record or union that inherits its key** (the review's question, decided here): yes.
  Its signature can't declare a key, so hover adds `Keyed by `Base`:` and the base's clause as
  written below it. The base is followed where its name resolves among the module's own bindings;
  where it does not, no line is added rather than a guessed one.
- **A key clause in an `action` or a union case.** The source tree gives it a `keyClause` node like
  a record's, so the tree stays lossless while lowering reports the clause as misplaced.
- **Corpus iterables are named values.** A braced list is not a `for` iterable in the grammar, so the
  `keys` program iterates named values and function results.
