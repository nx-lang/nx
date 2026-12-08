# Review: add-type-keys

## Scope

**Kind of review:** spec-only, on 2026-12-03. No implementation exists, so every finding is about the
artifacts and how they fit the code as it stands on `claude/add-type-keys` (5a3fd7dd).

**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, and the deltas for `type-keys`,
`nx-ir-format`, `source-tree`, `cli-code-generation`, `editor-language-service` and
`editor-syntax-highlighting`.

**Reviewed code:** `crates/nx-syntax/grammar.js`; `crates/nx-hir` (`lib.rs`, `lower.rs`, `prepared.rs`,
`records.rs`, `scope.rs`); `crates/nx-types/src/infer.rs`; `crates/nx-codegen` (`builder.rs`, `ir.rs`,
`ir_templates.rs`, `formulas.rs`); `crates/nx-ir` (`image.rs`, `model.rs`, `explain.rs`,
`templates.rs`); `crates/nx-ir-runtime` (`module.rs`, `eval.rs`, `environment.rs`, `stored.rs`);
`runtime/typescript/src/index.ts`; `crates/nx-language-service` (`hover.rs`, `source_tree.rs`,
`source_edit.rs`); `crates/nx-cli/src/typegen/model.rs`; `src/vscode/syntaxes/nx.tmLanguage.json`;
the main specs the deltas touch; and PR #92's change (`add-reactive-template-runtime`: design
Decision 6, the `reactive-runtime` keyed-rows requirement, its `nx-ir-format` delta and tasks).

**What was run:**

- `openspec validate add-type-keys --strict`: valid.
- A trial archive in a scratch copy of `openspec/` (see RF13).
- A prototype of task 1.1's grammar in a scratch copy of `crates/nx-syntax`, generated with
  tree-sitter-cli 0.25.10, parsed against about 55 hand-written cases and against all 255 `.nx`
  files in the repository, comparing trees with the unchanged grammar.
- `nxlang run` (built from this branch) on a few programs, to check what parses today.

**Confidence scale:** High means I checked it by running something or by reading the exact code or
text. Medium means I read the relevant code but did not run the case. Low means inference.

**What the prototype confirmed, so these need no finding:**

- The grammar generates with no new conflict.
- All 255 `.nx` files, the invalid fixtures included, give byte-identical trees with and without
  the change.
- `key` stays a name as a first field (`{ key: string }`), an optional field (`key?:`), a later
  field, a field after a `where` constraint, a field after a modifier (`content key: string`), a
  component prop, a function parameter, an attribute (`<Row key={…} />`), a member (`p.key`), a
  `let` name, a loop binding (`for key in keys key key { key }`), an iterable (`for k in key { k }`)
  and markup text.
- `key email`, `key { a b }`, a clause before type parameters, a clause after a field (parses, for
  lowering to report), two clauses, `key { }` (syntax error) and `key { team.id }` (syntax error at
  `.id`) behave as the `type-keys` scenarios say.
- The `source-tree` MODIFIED requirement matches the main spec's name and text exactly. The only
  differences are the added `key` bullet, the extended `loop` bullet and the two new scenarios.

## Findings

### ✅ Verified - RF1 A composite loop key, `for … key { a b }`, does not parse with the grammar the tasks describe

- **Severity:** High
- **Confidence:** High (prototyped)
- **Location:** tasks.md 1.1; design.md Decision 1 ("`key <expr>` is an optional field"); `type-keys`
  "A for loop may name its key"
- **Evidence:** A non-empty braced sequence is not a `value_expression` in this grammar.
  `value_list_item_expression` admits only the empty brace (`_empty_braced_expression`,
  `crates/nx-syntax/grammar.js:691-712`), and `values_braced_expression` is admitted by name at each
  place that takes one (`rhs_expression`, `with`, `if` branches, loop bodies). With the key written as
  `optional(seq('key', field('key', $.value_expression)))`, which is what task 1.1 and Decision 1
  describe, `for m in members key { m.workspace m.email } { m.name }` gives an `ERROR` node inside
  the key, in value and in element position. The same gap exists today for iterables: `nxlang run`
  on `let root() = { for label in { "a" "b" "c" } { label } }` reports "unexpected syntax" at the
  braced list.
- **Recommendation:** State the rule in task 1.1 and Decision 1: the key field is
  `choice($.value_expression, $.values_braced_expression)`. I prototyped that form. It generates
  with no conflict, parses `key { m.a m.b } { body }`, `key { m.a } { body }` and `key {} { body }`
  with the first brace as the key and the second as the body, and leaves all 255 `.nx` trees
  unchanged. Add parser tests for the braced key in both loop rules.
- **Fix:** Decision 1 and task 1.1 now give the loop key `choice($.value_expression, $.values_braced_expression)`; task 1.3 tests plain, one-item, composite and empty braced keys in both loop rules.
- **Verification:** Verified. Task 1.1 and Decision 1 give the `choice`. I rebuilt the prototype with the full task 1.1 grammar (record, action and union case clauses, and the `choice` key). It generates with no new conflict. Plain, one-item braced, composite braced and empty braced keys parse in both loop rules, with the first brace as the key and the second as the body. Of the 255 `.nx` files, 254 give identical trees. The one that differs is the invalid fixture `action-invalid-declaration.nx`: its `ERROR` node covers the same range and holds one more recovery chunk. Its test asserts only that an error is reported, so nothing regresses.

### ✅ Verified - RF2 The "No key means position" scenario uses source that is a syntax error today

- **Severity:** Medium
- **Confidence:** High (ran it)
- **Location:** `type-keys` "A for loop without a key takes the key of its item type", scenario "No
  key means position"
- **Evidence:** The scenario's source is `for label in { "a" "b" "c" } { <Tag text={label} /> }`.
  A braced list is not accepted as a `for` iterable (see RF1; `nxlang run` rejects it). The scenario
  cannot be turned into a passing test as written, and task 3.5 asks for a checker test for every
  scenario.
- **Recommendation:** Iterate a named sequence instead, for example `for label in labels { … }` with
  `labels: string*`. Check the other deltas for the same shape; I found no other use.
- **Fix:** The scenario now iterates `labels: string*`. No other delta uses a braced list as an iterable.
- **Verification:** Verified. The scenario iterates `labels: string*`, and no delta uses a braced list as an iterable.

### ✅ Verified - RF3 A one-item or empty braced loop key is unspecified, and disagrees with the clause

- **Severity:** Medium
- **Confidence:** High (text), High that both forms parse (prototyped)
- **Location:** `type-keys` "A for loop may name its key" against "A record body may begin with a key
  clause"; design.md Decision 2 (last paragraph)
- **Evidence:** The clause accepts `key { <field>… }` "for a key of one or more fields", so
  `key { email }` is a single key. The loop accepts "a braced sequence of two or more such
  expressions" and reports "anything else" as `invalid-for-key`. Read literally,
  `for m in ms key { m.email }` is an error, although `{ x }` is the value `x` everywhere else in NX
  (the grammar comment at `grammar.js:684` keeps `{value}` on the singleton path for that reason).
  `key {}` is also unstated. Both parse once RF1 is fixed, so the checker has to decide.
- **Recommendation:** Say that a one-item brace is that item, so `key { m.email }` equals
  `key m.email` and its key value is the field's value, not a one-item list. Say that `key {}` is
  `invalid-for-key`. Add a scenario for each. State the same for the default key of a type whose
  clause is `key { email }` (the delta already implies it; a scenario would pin it).
- **Fix:** `type-keys`: a one-item brace is that item, in the clause (`key { email }` = `key email`) and the loop (`key { m.email }` = `key m.email`, key value not a list); `key {}` is a syntax error in the clause and `invalid-for-key` in a loop. Scenarios added for each, and for the default key of a `key { email }` type. Decision 2 and the diagnostics table updated.
- **Verification:** Verified. Clause and loop agree: a one-item brace is its item, `key { }` is a syntax error in a clause, and `key {}` is `invalid-for-key` in a loop. Scenarios cover each, and the default key of a `key { email }` type. Both loop forms parse in the prototype.

### ✅ Verified - RF4 The TextMate loop rule takes the first `{` as the body, so a braced key ends the loop early

- **Severity:** Medium
- **Confidence:** Medium (read the rule; did not run the grammar tests)
- **Location:** design.md Risks ("The TextMate loop header grows another branch"); tasks.md 6.1;
  `editor-syntax-highlighting` "Key clauses and loop keys are scoped"
- **Evidence:** `value-for` and `elements-for` in `src/vscode/syntaxes/nx.tmLanguage.json` are
  `begin: for` … `end: \}` rules whose first nested `{` rule is the body, and whose own `end` then
  consumes the body's closing brace. In `for m in ms key { m.a m.b } { <li/> }` the key's braces are
  the first `{`, so the loop scope ends at the key's `}` and the real body is tokenized outside the
  loop. The delta's only loop scenario uses `key m.email`, so nothing would catch this. A second
  case: the design promises a test for "a multi-line header", but a continuation line `  key m.email`
  is, line by line, the same text as two items of a braced list, and TextMate cannot look back
  across lines without a begin/end state for the header.
- **Recommendation:** Add a scenario for the braced key: `key` scoped `keyword.control.key.nx`, the
  names inside the key braces scoped as expression names, and the body after it still inside
  `meta.control.loop.*`. Say in the design how the header branch tells the key brace from the body
  brace (for example a `key\s*\{ … \}` begin/end inside the header). Either drop the multi-line
  promise or say which multi-line shapes are scoped and which are not. Also list the `key` cases the
  loop branch must not colour: `for m in key {` (the iterable), `for key in keys`, `pair.key`.
- **Fix:** Highlighting delta: a `{` right after `key` opens the key, the body is the next brace; a braced-key scenario checks the body stays in `meta.control.loop.*`; non-keyword cases added (`for k in key`, `for key in keys`). Multi-line promise narrowed: only a key on the `in` line is guaranteed, a continuation-line key must not break the body. Decision 8, Risks and task 6.1 describe the `key\s*\{` begin/end.
- **Verification:** Verified against the text; no TextMate grammar exists yet to run. The delta has the braced-key scenario with the body inside `meta.control.loop.*`, the narrowed multi-line promise, and the `for k in key` and `for key in keys` cases. One caveat is RF16: the requirement's sentence about `{` after `key` and task 6.1's `key\s*\{` rule both need to exclude `key` as an operand.

### ✅ Verified - RF5 "Validated and not evaluated" does not say whether the key is a child for static analysis

- **Severity:** Medium
- **Confidence:** Medium (read the walkers; no implementation to run)
- **Location:** `nx-ir-format` "NX IR encodes a loop's key as a trailing operand behind `keys-v1`" and
  "A runtime that does not match rows by key does not evaluate the key"; design.md Decisions 6 and 7;
  tasks.md 4.2, 5.1, 5.2
- **Evidence:** The delta says a reader validates the operand "like any node operand", and task 4.2
  says the codegen visitors walk the key. Nothing says what the rest of the pipeline does with a
  subtree that is in the image and never run. The places that walk a `for`'s children today:
  - feature detection (`declaration_contains`, `nx-codegen/src/ir.rs:438`): a key that uses `??`, a
    function value or a constraint check needs its feature listed;
  - the module table and reachable declarations: `key lib.hash(m)` references another module;
  - formula capture analysis (`nx-codegen/src/formulas.rs:204`) and its runtime twin
    (`nx-ir-runtime/src/environment.rs:940`), which collect the slots a formula reads;
  - the Rust runtime's `Node::children` (`nx-ir-runtime/src/module.rs:561-616`), also used for
    stored-value reachability (`stored.rs:443`);
  - the templates builder, whose `children()` is `nx_ir::node_operands` (`ir_templates.rs:173`), so
    a key operand becomes a child automatically. A construction inside a key (`key label(<Tag/>)`,
    or a written union case) then becomes a template root. Decision 6 says the templates section is
    "unchanged", which holds only when the key holds no construction.

  If any of these skips the key now, PR #92 will evaluate a key whose references were never linked,
  whose captured slots were never bound, or whose feature was never listed. If #92 fixes that later,
  images of keyed programs change a second time.
- **Recommendation:** Add one sentence to the first `nx-ir-format` requirement: the key is a child of
  its node for every analysis except evaluation (required features, the module table, reachable
  declarations, formula and handler captures, the templates section, debug spans). Make tasks 5.1
  and 5.2 add the key to the runtimes' child walks. Correct Decision 6's templates bullet to "a
  construction inside a key is a template like any other". Add tests: a key that calls a function
  of another module lists that module; a keyed loop inside a formula captures what the key reads;
  a key with `??` lists `occurrence-v1`.
- **Fix:** `nx-ir-format`: the key is a child for every analysis but evaluation (features, module table, referenced declarations, formula and handler captures, templates, debug, runtime child walks), and a construction in a key is a template root; scenario added. Decision 6 (new bullet, corrected templates bullet) and tasks 4.2, 4.4, 5.1, 5.2 updated.
- **Verification:** Verified. The requirement lists every analysis the key is a child for, a scenario covers features, the module table and formula captures, Decision 6's templates bullet is corrected, and tasks 4.2, 4.4, 5.1 and 5.2 name the walks I cited.

### ✅ Verified - RF6 A type's default key makes duplicate items a runtime failure under #92, and the design does not list the risk

- **Severity:** Medium
- **Confidence:** Medium (the #92 text is verified; the size of the effect is a judgement)
- **Location:** design.md Risks and Decision 10; `type-keys` "A for loop without a key takes the key
  of its item type"; tasks.md 7.3
- **Evidence:** #92's `reactive-runtime` requirement says "Two rows of one run of the iterable with
  equal keys SHALL fail the computation with `nx-ir-duplicate-key`". With this change, every `for`
  over a keyed type gets a key without the loop saying so. A loop that shows the same member twice
  (a list joined with itself, a "recent" list with repeats, a composite key that is not unique in a
  filtered view) renders today and will fail a flush once #92 lands, at a loop that never wrote
  `key`. The default itself is the owner's decision and I am not questioning it. The gap is that
  the consequence is in neither change's risks, docs tasks or mismatch list, and that the only
  opt-out is `for m, i in ms key i`, which needs the index binding.
- **Recommendation:** Add the risk to design.md. Add it to Decision 10 as an item for #92: its
  duplicate-key diagnostic should name the type whose clause supplied the key and suggest
  `key <index>` on the loop. Make task 7.3's *Keyed loops* section say that a list of keyed items
  must not repeat a key and show the opt-out.
- **Fix:** Added as a risk in design.md, as item 9 in Decision 10 and in "Changes #92 needs" (diagnostic names the supplying type and suggests `key i`), and task 7.3 now documents no repeated keys and the opt-out.
- **Verification:** Verified. The risk is in design.md, in Decision 10 (item 9) and in "Changes #92 needs" (item 9), and task 7.3 documents it with the opt-out.

### ✅ Verified - RF7 The source tree's `key` node has no stated path segment, and the obvious one collides with a field named `key`

- **Severity:** Medium
- **Confidence:** Medium (read the key rule and the segment code; did not confirm the field segment
  by running)
- **Location:** `source-tree` delta, scenarios "A key clause" and "A loop's written key"; main spec
  `source-tree` "A node's key is stable under edits elsewhere"
- **Evidence:** Every source node carries a path `key`, and "two nodes of one tree SHALL NOT share a
  key". Members are keyed by name under their declaration. The delta gives the clause node and the
  loop's key child no segment. If the clause takes the segment `key`, then
  `type Pair = { key key key: string value: int }`, a record keyed by its own field named `key`,
  has two nodes at `Pair.key`. The reference children need positions (`[0]`, `[1]`), and the loop's
  key child needs a slot name that differs from the iterable's and the body's. Separately, a role
  named `key` on a node whose own identifying property is called `key`
  (`packages/language-protocol/src/index.ts:435`) will read badly in the protocol and the viewer.
- **Recommendation:** State the segments in the delta: a reserved segment for the clause that no
  field can spell (the anonymous-node form `…:key[0]` that `source_tree.rs:770` already uses, or
  `$key`), positions for its references, and a `key` slot for the loop child. Add the `Pair`-style
  record to the scenario. Consider naming the role `keyClause`.
- **Fix:** Role renamed `keyClause`, keyed `$key` (no name can spell it), references keyed `$key[0]`…, loop key child in slot `$key` (so a binding named `key` can't collide). Scenario with `type Pair = { key key key: string … }` added; design Decision 8 and task 6.3 updated.
- **Verification:** Verified. Identifiers match `[a-zA-Z_][a-zA-Z0-9_\-]*`, so no field, binding or slot can spell `$key`. `Member.$key`, `Member.$key[0]` and a loop's `$key` slot fit how `finish` joins segments (`source_tree.rs:776-785`; the loop's other slots are `in` and the bindings' names). A second, misplaced clause in one record would get the `#2` suffix `finish` already gives duplicate keys, so the tree stays unique. That same suffix means my original collision would have produced `Pair.key#2`, not two equal keys; the reserved segment is still the better answer because it is stable.

### ✅ Verified - RF8 The IR operand leaves a few things an emitter or a second reader must guess

- **Severity:** Medium
- **Confidence:** Medium
- **Location:** `nx-ir-format` "NX IR encodes a loop's key as a trailing operand behind `keys-v1`";
  design.md Decision 6; tasks.md 4.1, 5.1, 5.2
- **Evidence:**
  1. *Where the check lives.* Task 4.1 puts "refuse a key without `keys-v1`" in `crates/nx-ir`, the
     scenario says "a runtime prepares", and Decision 6 says "as `environment-v3` is". The
     `environment-v3` check is in each runtime (`nx-ir-runtime/src/module.rs:1808`,
     `runtime/typescript/src/index.ts:1829`). The reader holds a different precedent
     (`standardMath requires standard-math-v1`, `nx-ir/src/image.rs:825`). The two choices differ in
     whether `ir explain` can print a keyed image that lacks the feature.
  2. *Node order.* The delta says the key precedes the `for` node. It does not say whether the key's
     nodes come before or after the body's, which fixes the bytes of every keyed image.
  3. *Debug spans.* `push_node` takes a span for every node (`nx-codegen/src/ir.rs:1395`). A default
     key's `slot`, `member` and `array` nodes have no source text. The debug section needs a rule,
     or two emitters will differ.
  4. *The default key's exact nodes.* "a `member` read of that field from the item slot" should say
     kind `member` (not `optionalMember`) over `[slot, item slot, item name]`, since the `slot`
     node carries a name cell.
  5. *A `for` over one value.* A `for` over `Member?` yields its body's value and is not a list
     (`eval.rs:1606-1614`). The delta says only the `with` binding is left unkeyed, so this loop
     gets a key by default. That is harmless, but say so.
  6. *The existing requirement.* Main spec "NX IR encodes iteration over a range as its own node
     behind a required feature" lists the `forRange` layout as "item slot and name, optional index
     slot and name, iterable, body". After archive it sits beside the new requirement and reads as
     the whole layout.
- **Recommendation:** Pick the reader or the runtimes for the feature check and make the task, the
  scenario and the design agree (I would put it in the reader, beside `standard-math-v1`, so both
  runtimes and `explain` share it). State the node order (iterable, body, key is the natural one,
  since the key is built last). Give default-key nodes the span of the loop's item binding. Spell
  the default key's nodes. Add a scenario for a keyed type iterated as an optional. Add a MODIFIED
  delta for the `forRange` requirement, or one clause there that points at the key.
- **Fix:** (1) Reader, beside `standard-math-v1` (coordinator's answer); scenario, Decision 6 and task 4.1 agree. (2) Key nodes follow the body's. (3) Default-key nodes take the item binding's span. (4) Nodes spelled as `[14, [4, slot, name], field]`, never `optionalMember`. (5) A loop over an optional carries its key; scenario added. (6) MODIFIED delta for the `forRange` requirement names the trailing key.
- **Verification:** Verified, with one new gap (RF14). (1) Reader, in the task, the scenario and Decision 6. Note that Decision 6 says both runtimes "share one check": the TypeScript runtime has its own reader in `index.ts`, so it needs its own copy, which task 5.2 does ask for. (2) Key nodes follow the body's. (3) The span rule is stated, but HIR cannot supply it yet: RF14. (4) The kinds are right: `member` is 14 and `slot` is 4 with a slot and a name cell (`nx-ir/src/model.rs:75,85`, `image.rs:228`). (5) Stated, with a scenario. (6) The MODIFIED `forRange` requirement matches the main spec's name, keeps all three scenarios and differs only by the key clause.

### ✅ Verified - RF9 Which item types supply a default key is not stated for applied generics and aliases, nor is `T.Key` of a union

- **Severity:** Low
- **Confidence:** Medium
- **Location:** `type-keys` "A for loop without a key takes the key of its item type" and "A record
  that declares a key has a derived key record"
- **Evidence:** The requirement says "when the item type is a record or union that has one". The
  delta allows a keyed generic record (`type Entry = { key id TItem: type … }`), but no scenario
  iterates `<Entry TItem=int/>*`. An alias of a keyed record (`type Staff = Member`) and an imported
  record reached through a namespace are also unstated. For `T.Key`, the text covers "a record with
  no key clause of its own"; `Shape.Key` on a union that extends a keyed base is not a record at
  all, and a union may legitimately have a case named `Key`, which `Shape.Key` already names.
- **Recommendation:** Say the item type is taken after aliases are resolved and with type arguments
  ignored, and add a scenario for an applied generic record and one for an alias. Say that a union
  has no `.Key`, that `Union.Key` resolves as a case when there is one, and otherwise reports
  `unknown-key-record` pointing at the base's `Key`.
- **Fix:** Default key taken after aliases resolve, type arguments ignored (alias, applied generic, namespace import); scenario added. A union has no `.Key`: `U.Key` names a case `Key` if there is one, otherwise `unknown-key-record` suggesting the base's `Key`; scenario added.
- **Verification:** Verified. Aliases, applied generics and namespace imports are stated with a scenario, and a union's `.Key` resolves to a case or reports `unknown-key-record`.

### ✅ Verified - RF10 A key clause in an `action` or a union case body is a bare parse error with misleading recovery

- **Severity:** Low
- **Confidence:** High (prototyped)
- **Location:** `type-keys` "A record body may begin with a key clause" (last sentence); design.md
  Decision 1
- **Evidence:** The requirement says these bodies "SHALL NOT accept a key clause" and names no
  diagnostic. With task 1.1's grammar, `action A = { key id id: string }` and
  `type U = a { key: string } | b { key id id: string }` give an `ERROR` at `key`, and recovery then
  reads `id id: string` as a field `id` with a modifier `id`. Decision 1 argues for parsing the
  clause anywhere in a record body so the message can be clear; the same argument applies here,
  where an author is at least as likely to try it.
- **Recommendation:** Either accept `key_clause` in `action_definition` and union case bodies and
  report a named diagnostic from lowering (`misplaced-key-clause` with "only a `type` record may
  declare a key"), or state in the requirement that it is a syntax error and add a parser test that
  pins the recovery.
- **Fix:** Chose the named diagnostic: action and union case bodies parse a key clause and report `misplaced-key-clause` ("only a `type` record may declare a key"); scenario, Decision 1, diagnostics table and tasks 1.1/1.3 updated. Emitted actions, `state` and signatures stay syntax errors, as the requirement now says.
- **Verification:** Verified by prototype. With `key_clause` admitted in `action_definition` and union case bodies, `action Joined = { key id id: string }` and `type Event = a { n: int } | b { key id id: string }` parse with a `key_clause` and an ordinary `id: string` field, and no modifier. A case named `key`, a case field named `key` and an action field named `key` still parse as names. An emitted action and a `state` group give a syntax error, as the requirement now says.

### ✅ Verified - RF11 Tasks and the corpus program miss several things the proposal claims

- **Severity:** Low
- **Confidence:** Medium
- **Location:** tasks.md sections 1, 6 and 7; `nx-ir-format` "The conformance corpus holds keyed loops"
- **Evidence and recommendation:** Add these, or say they are deliberately out.
  - *Corpus.* The `keys` program lists no entrypoint for a keyed base in another module (the
    proposal's cross-module claim, and the one place the module interface is exercised end to end),
    a written composite key, a `for` in element position, a key that reads the index, a keyed loop
    inside a component (so the templates section holds a keyed items hole), or a constructed
    `T.Key` crossing the host boundary with `$type` `Member.Key`.
  - *Inline NX in Rust tests.* The 255 `.nx` files are unchanged by the grammar, but NX source
    embedded in Rust and TypeScript tests was not covered by my check. Task 7.5 runs them; say in
    1.3 that any change to an existing snapshot is a regression.
  - *Docs.* `nx-grammar-spec.md` sits beside `nx-grammar.md` and is not in 7.3.
    `runtime/typescript/README.md` lists the required features and is not in 5.2 or 7.2.
  - *Declaration schemas.* The design's non-goals exclude "keys in declaration schemas", but a
    function may take a `Member.Key` parameter, and `declaration-schema-export` enumerates the
    kinds a schema type may be. Say whether a `T.Key` maps as a plain record or is refused, and
    test it.
  - *Specs.* `typescript-ir-runtime` has a requirement per feature (`ranges-v1`, `occurrence-v1`).
    This change puts the runtime rule only in `nx-ir-format`. That is workable, but then say so in
    the proposal's capability list, since tasks 5.1 and 5.2 change both runtimes.
- **Fix:** Corpus requirement and task 7.1 add a cross-module base, written composite key, key reading the index, keyed loop in element position in a component, and a `T.Key` returned to the host. Task 1.3 treats any change to embedded-source parses as a regression. `nx-grammar-spec.md` (7.3) and `runtime/typescript/README.md` (5.2) added. New `declaration-schema-export` delta: `T.Key` maps as a plain record, a key clause changes no schema (task 6.6). Proposal says the runtime rule lives in `nx-ir-format` for both runtimes.
- **Verification:** Verified for the corpus list, tasks 1.3, 5.2, 6.6 and 7.3, and the proposal's note on the runtime specs. The new `declaration-schema-export` delta has a defect of its own: RF15.

### ✅ Verified - RF12 Design says `key` stays out of `KEYWORDS` "because it is not reserved", but `where` is in that list

- **Severity:** Low
- **Confidence:** Medium
- **Location:** design.md Decision 8 (Highlighting bullet); `crates/nx-language-service/src/source_edit.rs:384-413`
- **Evidence:** `KEYWORDS` is "the words NX reserves, which no part of a name may be", and it holds
  `where`, which is contextual in exactly the way `key` will be. So the stated reason does not match
  the list. The conclusion is probably still right: a source edit spells names in expression and
  attribute positions, where `key` is never a keyword, and never as the first token of a record
  body or directly after a loop's iterable.
- **Recommendation:** Replace the reason with the real one (no source edit writes a name where
  `key` is a keyword), and add a source-edit test that spells a value named `key`.
- **Fix:** Decision 8 now gives the real reason (no source edit spells a name where `key` is a keyword) and task 6.5 adds the source-edit test.
- **Verification:** Verified. Decision 8 gives the real reason and task 6.5 adds the test.

### ✅ Verified - RF13 `openspec archive` aborts on this change because of a failure that is already in the main specs

- **Severity:** Low
- **Confidence:** High (ran it)
- **Location:** `openspec/specs/cli-code-generation/spec.md` (not this change's text)
- **Evidence:** In a scratch copy, `openspec archive add-type-keys -y` stops with "Validation errors
  in rebuilt spec for cli-code-generation … Requirement must contain SHALL or MUST keyword" (four
  requirements, indexes 20, 21, 24 and 26), and writes nothing. Those four are in the main spec
  today: `openspec validate --specs --strict` already fails 19 specs, this one among them. The
  delta's own requirement is fine. With `--no-validate` the archive applies cleanly: 14 added, 1
  modified, `type-keys` created, and the `source-tree` requirement is replaced as intended.
- **Recommendation:** No change to the artifacts. Archive with `--no-validate`, as earlier changes
  to this spec must have, or fix the four requirements first in a separate commit.
- **Fix:** Fixed in the main spec, as the coordinator asked: the four requirements' opening sentences were reordered so SHALL is in their first line, with no change in meaning. `openspec validate cli-code-generation --type spec --strict` passes, and the trial archive now runs without `--no-validate`.
- **Verification:** Verified. I compared the four reworded requirements with the previous text: each keeps the same subject, condition and obligation, and only the sentence order changed. `openspec validate cli-code-generation --type spec --strict` passes. A trial archive in a scratch copy now runs with validation on: 15 added, 2 modified, `type-keys` created, and all seven touched specs validate strictly afterwards.

## New Findings Discovered During 2026-12-03 18:00 Verification

Checked against commit 6ea9708a. `openspec validate add-type-keys --strict` passes, and the trial
archive runs with validation on.

### ✅ Verified - RF14 A default key's nodes take "the span of the loop's item binding", which HIR does not record

- **Severity:** Low
- **Confidence:** High (read the types)
- **Location:** `nx-ir-format` "NX IR encodes a loop's key as a trailing operand behind `keys-v1`"
  (order and spans paragraph); design.md Decision 6; tasks.md 2.1 and 4.2
- **Evidence:** `Expr::For` holds `item: Name`, `index: Option<Name>` and one `span` for the whole
  loop (`crates/nx-hir/src/ast/expr.rs:609-619`). `CodegenExpressionKind::For` holds the names as
  strings (`crates/nx-codegen/src/model.rs:433`). Neither has the item binding's span, and no task
  adds it. Task 4.2 says only "with a default key's nodes on the item binding's span".
- **Recommendation:** Add the item binding's span to `Expr::For` in task 2.1 and carry it through
  `CodegenExpressionKind::For` in 4.2. Or change the rule to the loop's own span, which exists today.
- **Fix:** Default-key nodes now take the whole loop's span, which `Expr::For` already records, as the coordinator chose; `nx-ir-format`, Decision 6 and task 4.2 agree, and no HIR span is added.
- **Verification:** Verified. The delta, Decision 6 and task 4.2 all say the whole loop's span, which `Expr::For` records today. No mention of the item binding's span remains.

### ✅ Verified - RF15 The new schema scenario gives a `Member.Key` parameter a `$type`, which the direction rule forbids

- **Severity:** Medium
- **Confidence:** High (text against the main spec)
- **Location:** `declaration-schema-export` delta, "A key record maps as the record it is" and its
  scenario "A parameter typed by a key record"
- **Evidence:** The scenario says the `key` parameter of `let find(key: Member.Key): string` is "an
  object with the properties `$type`, `workspace` and `email`, all required". A parameter is the
  input direction. Main spec "Schemas are written for a direction" says that in the input direction
  "a concrete record at a site typed by that record SHALL have no `$type` property", with the
  scenario "An argument record needs no discriminator". `Member.Key` is concrete and the site is
  typed by it, so the scenario contradicts the rule it claims to follow. The requirement text has
  the same gap: it says "a closed object schema whose `$type` is `<Target>.Key`" with no "written as
  the direction requires", which the update-record requirement does say. Two smaller points: the
  sentence "The type of a declared type's schema MAY be a key record" is hard to read, and the main
  requirement "A built program exports the schema of a declared type" still enumerates the kinds a
  type may be without `<Target>.Key`.
- **Recommendation:** Write `$type` "as the direction requires". Change the scenario to a result,
  `let keyOf(m: Member): Member.Key`, where `$type` is required, and add the input case with no
  `$type`. Reword the MAY sentence as "A host MAY ask for the schema of `<Target>.Key` by name", and
  either add `<Target>.Key` to the main requirement's list with a MODIFIED delta or say here that
  this requirement extends that list.
- **Fix:** `$type` is now "written as the direction requires". The scenario is a result (`keyOf(m: Member): Member.Key`) with `$type` required, plus an input case (`find(key: Member.Key)`) with no `$type` and a by-name case. The MAY sentence now reads "A host MAY ask for the schema of `<Target>.Key` by name" and says it extends the main requirement's list of kinds.
- **Verification:** Verified. `$type` is written as the direction requires. The result scenario requires it, the argument scenario has none, which matches "An argument record needs no discriminator" in the main spec, and the by-name scenario follows the default output direction. The requirement says it extends the main list of kinds.

### ✅ Verified - RF16 "A `{` directly after `key` opens the key" also matches `key` as the iterable's last operand

- **Severity:** Low
- **Confidence:** Medium (no TextMate rule exists to run)
- **Location:** `editor-syntax-highlighting` delta (requirement text and "`key` as a name"); design.md
  Decision 8; tasks.md 6.1
- **Evidence:** The requirement says "In a loop header, a `{` directly after `key` SHALL open the
  key, not the body". In `for k in key { k }`, which the same delta lists as a name, the `{` after
  `key` is the body. Task 6.1's rule, "a `key\s*\{` … `\}` begin/end ahead of the body rule",
  matches it as written. The name scenario catches the bare iterable, but not an iterable that ends
  in `key` after a `.` or an operator: `for m in pair.key { m }`, `for m in xs ?? key { m }`.
- **Recommendation:** Say "after the keyword `key`", and define it for the highlighter: `key`
  preceded on its line by the end of an operand (a name, `)`, `}`, a literal) and whitespace, and
  not directly after `in`, `.` or an operator. Add `for m in pair.key { m }` and
  `for m in xs ?? key { m }` to the name scenario.
- **Fix:** The requirement now says "the keyword `key`" and defines it for a loop header: a `key` after a complete operand (a name, a literal, `)` or `}`) and whitespace, not directly after `in`, `.` or an operator. A `{` after a `key` that is a name is the body. `for m in pair.key { m }` and `for m in xs ?? key { m }` join the name scenario, with the body brace checked. Decision 8 and task 6.1 match.
- **Verification:** Verified against the text; no TextMate rule exists yet to run. The requirement defines the keyword `key` in a loop header, says a `{` after a `key` that is a name is the body, and the name scenario adds `pair.key` and `xs ?? key` with the body brace checked. Decision 8 and task 6.1 match, and the bare `key\s*\{` rule is gone.

## Assessment of the mismatches listed against PR #92 (design.md Decision 10)

I checked each against #92's design Decision 6, its `reactive-runtime` requirement "A for block keeps
its rows by key…", its `nx-ir-format` delta and its tasks 7.1 to 7.5.

1. **Row scope.** Right. #92 says the key is "evaluated in the row's scope", and a row is found by
   its key, so the key has to be evaluated with the new item and index bound before a row is
   chosen. The proposed wording is good.
2. **The key can read the index.** Right. #92's rules hold for it, and `key i` behaves as position
   does. See RF6 for the cost of making it the only opt-out.
3. **Cost.** Right. #92's cost requirement charges the node and the body and never mentions the
   key. It needs to.
4. **Composite keys are lists.** Right, and small. #92's scenarios use single keys.
5. **Feature.** Right, and it follows from #92 building on this change.
6. **Parsers.** Right. There is one parser (tree-sitter) and two highlighters. I found no other.
7. **Generated types.** Right. Also missing from the list: #92's Decision 6 names "the formatter",
   and there is none (design.md's Context says so, but Decision 10 does not pass it on).

Two more for the list: the duplicate-key consequence of a default key (RF6), and whether a key
subtree is linked and captured before #92 starts evaluating it (RF5).

## Questions

- RF8.1: should a keyed image without `keys-v1` be refused by the reader or by each runtime?
- RF3: is `for … key { m.email }` the single key `m.email`? I assumed yes.
- RF7: is `keyClause` acceptable as the role name, given every node already has a `key` property?

## Summary

- 13 findings: 1 High, 7 Medium, 5 Low.
- The owner's design holds up against the code. `key` works as a contextual keyword: the prototype
  grammar has no new conflict and changes no existing tree. The trailing-operand layout, the
  feature, byte identity for unkeyed images and the derived-record plan all match existing
  precedent (`Op::Trailing`, `environment-v3`, `T.Update`'s late inherited fields,
  `range_for_expressions`).
- The one blocking gap is RF1: the composite loop key the proposal shows cannot be parsed by the
  grammar the tasks describe. The fix is one `choice` and is verified.
- The rest are precision gaps: an unparseable scenario (RF2), the one-item brace (RF3), the
  TextMate body brace (RF4), what "not evaluated" means for static analysis (RF5), the
  duplicate-key consequence (RF6), source-tree path keys (RF7) and IR details (RF8).
- All seven mismatches listed against #92 are right.
- **Verification, 2026-12-03:** RF1 to RF13 are verified against commit 6ea9708a. Three new findings
  are open: RF15 (Medium), RF14 and RF16 (Low).
- **Verification, 2026-12-03 (second pass):** RF14 to RF16 are verified against commit 868aff0e. All 16
  findings are verified and none is open.

## Owner design change 2026-12-03 (drop T.Key)

Bret changed the design after the reviews above. These edits are the owner's decision, not review
findings, and are recorded here so a later reader can see why findings that mention `T.Key` (RF9's
union `.Key`, RF11's `T.Key` corpus entrypoint, RF15's schema scenarios) no longer match the text.

- **`T.Key` is gone.** Removed: the derived record and its requirement, `unknown-key-record`, the
  `typegen` rejection of `T.Key` (the `cli-code-generation` delta now only says a key clause changes
  no generated code), the `declaration-schema-export` delta (deleted: with no `T.Key`, nothing was
  left in it), the `nx-ir-format` requirement that declared a referenced `T.Key`, the corpus
  entrypoint returning one, hover on `T.Key`, the `T.Key` tasks (old 2.3, 3.3, 4.3, 6.6) and docs,
  and every scenario that named it.
- **The clause is a hint.** It declares which fields form the type's default key, which `for` uses
  and tools may read later. It is not a type. The proposal and design Decision 4 say so, citing SQL:
  one primary key plus other unique keys, key columns named one by one, no key object.
- **Row key values are unchanged:** the field's value for one field, the list of field values in
  clause order for several. Nothing is wrapped, and hosts never see a key type.
- **Record-typed key fields are allowed** when the record is concrete, non-generic and not recursive,
  and every field at every depth is required, single-valued and of a key type. They compare by value,
  field by field. `invalid-key-field-type` names the path to the nested field that fails (`ref.score`,
  `ref.note`) or the field through which a record contains itself. Scenarios cover a wrapper record,
  nested records, an unsuitable nested field, a recursive record and a loop keyed by a record value.
  The corpus gains a record-valued key.
- **Open questions trimmed** from 8 to 4: the ones on a composite key's row value, `T.Key`'s shape,
  `typegen` `<Name>_key` and keyed records as key fields are answered or moot. The rest are
  renumbered.
- **"Changes #92 needs"** item 4 now asks `nx-ir-duplicate-key` to print a list or a record, and
  item 7 drops `T.Key` from #92's listed surface.

## New Findings Discovered During 2026-12-03 19:00 Review

A review of the owner's design change, commit e8f43fb8: `T.Key` dropped, record-typed key fields
allowed. Both are the owner's decisions and are not questioned here.

**What was checked:**

- *`T.Key` leftovers.* None in the proposal, design, tasks or deltas. The remaining mentions say
  that it does not exist (proposal, Decision 4, Decision 10 item 7) and are correct. The
  `declaration-schema-export` delta is deleted, the `T.Key` requirement is gone from `nx-ir-format`
  and `type-keys`, `unknown-key-record` is gone from the diagnostics table, and tasks are renumbered
  with no stale task or decision reference.
- *Nothing depends on a removed piece.* The default key, the IR operand and the corpus never used
  `T.Key`. The `cli-code-generation` delta is now one requirement, "Generated code is unchanged by a
  key clause", and it is correct: it no longer refers to a rejection, and its scenario stands alone.
- *Record keys are sound where it matters.* A record-typed field always holds exactly the declared
  record, because only abstract records may be bases (`record-type-inheritance` "Only abstract
  records may act as base records") and abstract records are refused. Equality is the language's
  own: `value-equality` compares "a record to a record of the same declared type whose every field
  is equal, recursively". That agrees with #92's "the same as a host would see them written",
  since floats, optional fields and sequences are excluded at every depth. The rule is the same in
  the clause check, in `for … key` (a written key of record type is accepted on the same terms, and
  the old "`key m` with `m` a record" error now needs a `float64` field), in Decision 2, in the
  diagnostics table and in the corpus list. The IR needs no change: a `member` read yields the
  record.
- *Validation.* `openspec validate add-type-keys --strict` passes. A trial archive with validation
  on applies 12 added and 2 modified requirements, and the six touched specs validate strictly
  afterwards.

### ✅ Verified - RF17 An alias of a key record is not a key type as the sentence is written

- **Severity:** Low
- **Confidence:** High (text)
- **Location:** `type-keys` "A key names fields of the record that are single values of a key type";
  design.md Decision 2
- **Evidence:** The list reads "…a constant union, an alias or constrained type whose base is one of
  these, or a concrete, non-generic record…". "These" comes before the record, so
  `type Ref = MemberRef` with `key ref ref: Ref` is, read literally, not a key type. The default-key
  rule already resolves aliases ("after aliases are resolved"), so the two rules disagree.
- **Recommendation:** Move the alias clause to the end, or say the key-type test is applied after
  aliases and constraints are resolved. Add `type Ref = MemberRef` to the "Records nest" scenario.
- **Fix:** The key-type test is now applied after aliases and constraints are resolved, at every depth (`type-keys` and Decision 2). The "Records nest" scenario now goes through `type Ref = MemberRef`.
- **Verification:** Verified. The key-type test is applied after aliases and constraints are resolved, at every depth, in the requirement and in Decision 2, and the "Records nest, through aliases" scenario goes through `type Ref = MemberRef`.

### ✅ Verified - RF18 A record with no fields passes the key-type rule, and every such key is equal

- **Severity:** Low
- **Confidence:** High (text)
- **Location:** `type-keys`, the same requirement
- **Evidence:** "A concrete, non-generic record whose every effective field is required,
  single-valued and of a key type" is true of `type Marker = { }`. A key of that type is the same
  value for every item, so any list of two or more fails under #92's `nx-ir-duplicate-key`. A
  record of one constant union with one case is the same in practice, but that is the author's data;
  the empty record can never work.
- **Recommendation:** Require at least one effective field, and report `invalid-key-field-type`
  saying the record has no fields. Add it to the "A record with an unsuitable field" scenario.
- **Fix:** A key record needs at least one effective field; `invalid-key-field-type` says the record has no fields. `type Marker = { }` is added to the "A record with an unsuitable field" scenario, and Decision 2 gives the reason.
- **Verification:** Verified. A key record needs at least one effective field, the error list and the reason text name the no-fields case, and Decision 2 gives the reason. The `Marker` case sits in the "A derived record as a key field" scenario, not the one the fix note names; the coverage is the same.

### ✅ Verified - RF19 A key field whose record type has its own key clause is compared whole, and no scenario says so

- **Severity:** Low
- **Confidence:** Medium
- **Location:** `type-keys`, the same requirement; design.md Decision 2 and Open Questions
- **Evidence:** The earlier open question 6 asked whether a key field of a keyed record should
  compare by that record's own key, like a foreign key. The design-change note calls it "answered
  or moot". The text does answer it, by "SHALL be compared by value, field by field", but only by
  implication, and the consequence is easy to miss: `key { workspace email }` with
  `workspace: Workspace`, where `Workspace` is `{ key id id: string name: string members: Member* }`,
  is refused because of `members`, and with only key-typed fields it compares `name` too, so
  renaming a workspace changes every member's row key. Derived records are in the same position:
  `Counter.State` is a concrete, non-generic record and qualifies when its fields do.
- **Recommendation:** Add one sentence: a record's own key clause plays no part when the record is
  a key field; it is compared by all of its fields. Add a scenario with a keyed record as a key
  field, one accepted and one refused through a non-key field. Say whether derived records
  (`T.State`, `T.Props`) may be key fields; I would allow them, since they are plain records.
- **Fix:** Explicit sentence: a record's own key clause plays no part when it is a key field, and it is compared by all its fields. New scenario with `Workspace` (accepted, compares `id` and `name`; refused through `members`, naming `workspace.members`). Derived records such as `T.State` and `T.Props` qualify when they meet the rules, with a `Picker.State` scenario. Decision 2 has a bullet on comparing a keyed record whole.
- **Verification:** Verified. The requirement says a record's own key clause plays no part, the `Workspace` scenario shows the accepted and the refused case with the path `workspace.members`, derived records qualify on the same terms with a `Picker.State` scenario, and Decision 2 has the matching bullet.

### ✅ Verified - RF20 Two items for #92's list are incomplete now that a key can be a record

- **Severity:** Low
- **Confidence:** Medium
- **Location:** design.md Decision 10 and "Changes #92 needs", items 3 and 7
- **Evidence:**
  1. Item 3 asks #92 to say when the key is evaluated and to charge its nodes. It does not ask for
     the cost of matching keys. With a record or a list as the key value, matching two rows is a
     structural comparison, and `nx-ir-format` already charges a comparison for "every pair it
     lines up". If #92 leaves key matching free, a keyed loop over wide record keys does unbounded
     uncounted work; if the two runtimes charge it differently, operation counts diverge.
  2. Item 7 points at #92's Decision 6. #92's design also lists "The `key` grammar, type rule,
     `T.Key` and IR operand (Decision 6)" among its non-goals (design.md line 34), which the item
     does not mention.
- **Recommendation:** Extend item 3: #92 defines what matching a key costs, in the terms the
  comparison rule uses, for scalar, list and record keys. Extend item 7 to name both places in #92
  that mention `T.Key`.
- **Fix:** Item 3 now also asks #92 to define what matching keys costs, in the comparison rule's terms, for scalar, list and record keys. Item 7 names both places #92 mentions `T.Key`: Decision 6 and the non-goals line (design.md line 34).
- **Verification:** Verified. Item 3 asks #92 for the cost of matching keys in the comparison rule's terms, and item 7 names both places in #92 that mention `T.Key`.

## Summary of the 2026-12-03 19:00 review

- 4 new findings, all Low: RF17 to RF20. RF1 to RF16 stay verified, apart from the parts the owner's
  change removed (RF9's union `.Key`, RF11's `T.Key` entrypoint and RF15's schema scenarios), which
  are moot.
- No `T.Key` leftover, nothing depends on a removed piece, and the record-key rule is consistent
  across the checker rule, `for … key`, equality, the IR and the #92 list.
- **Verification, 2026-12-03 (third pass):** RF17 to RF20 are verified against commit 00aecaa6. All 20
  findings are verified and none is open.

## New Findings Discovered During 2026-12-04 01:30 Review

An implementation review of `git diff origin/feature/template-runtime...HEAD` at 2a3beca2 against the
proposal, design, deltas and tasks. Nothing was changed but this file.

**Reviewed code:** `crates/nx-syntax` (`grammar.js`, `highlights.scm`, `syntax_kind.rs`, tests),
`crates/nx-hir` (`lower.rs`, `records.rs`, `prepared.rs`, `scope.rs`, `components.rs`),
`crates/nx-types` (`infer.rs`, `infer/keys.rs`, `check.rs`, `tests/type_keys.rs`),
`crates/nx-codegen` (`builder.rs`, `ir.rs`, `emit.rs`, `formulas.rs`, `ir_tests.rs`), `crates/nx-ir`
(`image.rs`, `explain.rs`), `crates/nx-ir-runtime/src/module.rs`, `runtime/typescript/src/index.ts`,
`crates/nx-language-service` (`lib.rs`, `positions.rs`, `hover.rs`, `source_tree.rs`, tests),
`src/vscode/syntaxes/nx.tmLanguage.json` and its tests, `packages/language-protocol`,
`packages/viewer` tests, `specs/ir-conformance/keys`, and the docs.

**What was checked, and holds:**

- *Grammar.* `key` stays a name as a first, later, optional and defaulted field, a union case and
  constant case name, a parameter, a `let`, an attribute, a `with` field, a loop binding and an
  iterable (compiled with the CLI, no diagnostics). The clause forms, the misplaced forms and the
  syntax errors the delta lists parse as it says. `cargo test -p nx-syntax` passes.
- *Type rules.* Every diagnostic in Decision 9 was produced with the CLI, with the path for a nested
  failure and for mutual recursion (`B` contains itself through `a.b`). A constrained float, a
  generic record, `object` and a union with fields are refused. The default key was confirmed for an
  alias, an applied generic, a union of a keyed base, and all of these imported through a namespace
  from another module, where `redeclared-key` also names the imported base.
- *IR.* Only `specs/ir-conformance/keys`, the manifest and the README change under `specs/`, so every
  other image is byte-identical. The operand is `Op::Trailing(NODE)` in both readers, both refuse a
  key without `keys-v1`, and both walk children from the layout (`Node::children`, `nodeChildren`),
  so captures (`slots_read`), stored-value reachability and the templates builder see the key.
  Nested keyed loops that reuse the item name read the right slot. `visit_expression` and
  `visit_expression_mut` visit the key, so feature detection, the module table and `free_locals`
  do too. The `with` rewrite's `for` is never keyed.
- *TextMate.* Beyond the scenarios: a multi-line braced clause, a key after a string, a range or a
  call, a nested keyed loop inside a keyed loop's body, `m.key` inside a key, a default value named
  `key` in a record body, `{ a key b }` and `else key {` all scope correctly, and the full grammar
  suite passes.
- *Docs.* `types.md`, `for.md`, the style guide, both grammar files, `docs/nx-ir-format.md` and the
  corpus README match the implementation, apart from RF28.

### ✅ Verified - RF21 Completion right after a bare `key ` drops the next field and offers an empty item

- **Severity:** Medium
- **Confidence:** High (reproduced with a temporary test)
- **Evidence:** With the cursor after `key ` and fields below it, the parser reads the next field's
  name as the clause's field, and `key_clause_context` (`crates/nx-language-service/src/positions.rs:617`)
  puts every name the clause holds into `named`, wherever it starts. So
  `type Member = { key ⟨cursor⟩ email: string workspace: string }`, and the same on separate lines as
  the style guide lays it out, offers `["", "workspace"]`: `email` is missing, and an item with an
  empty label comes from the recovered `: string`. This is the first thing an author types, and the
  delta says completion "SHALL offer the record's effective fields that the clause does not already
  name". An unclosed brace, `key { ⟨cursor⟩` followed by fields, falls through to the general
  keyword list. The tests cover only a closed brace (`key_tests.rs:103`, `:116`).
- **Recommendation:** In an unbraced clause, don't count as named a name that starts after the
  cursor (or on a later line than `key`). Drop properties with an empty name. Handle a clause the
  parser recovered from (`key {` with no `}`), and add tests for `key ⟨cursor⟩` on one line and on
  its own line.
- **Fix:** `key_clause_context` counts as named, in an unbraced clause, only names at or before the cursor, and still offers the field a bare `key ` took (`displaced`); properties with an empty name are dropped; a braced clause with no `}` is recognized from the body's text (`recovered_key_clause_context`). Tests: `completion_after_a_bare_key_offers_every_field` (one line, own line, unclosed brace on one line and on its own line, unclosed brace after a named field).
- **Verification:** Verified at d3384e27. A temporary test gave `[workspace, email]` for `key ⟨cursor⟩` on one line, and `[workspace, id, email]` with an inherited `id` for `key ⟨cursor⟩` and for an unclosed `key { ⟨cursor⟩` on their own lines; no empty item is offered. `key em⟨cursor⟩` still offers both fields, and a type annotation after a field named `key` still gets type completions. `completion_after_a_bare_key_offers_every_field` passes.

### ✅ Verified - RF22 A syntax error in a key clause also yields a false key diagnostic

- **Severity:** Low
- **Confidence:** High (reproduced with the CLI)
- **Evidence:** `lower_key_clauses` (`crates/nx-hir/src/lower.rs:2774`) keeps a name the parser
  invented, and `validate_local_record_keys` runs on records whose tree has errors. So
  `type M = { key { } email: string }` reports the syntax error and then
  `'' can't be a key field: record 'M' has no field ''; it has: email`. The likely slip
  `type M = { key email: string }` (reading `key` as a modifier) reports `Expected markup_identifier
  here` at the `:` and then `'email' can't be a key field: record 'M' has no field 'email'; it has: `
  with an empty list, though the author wrote that field. `key team.id` does the same.
- **Recommendation:** Skip empty (missing) names when lowering a clause, and don't check the key of a
  record whose body holds a parse error. Leave out `; it has:` when the record has no fields.
  Consider a hint for `key name:` that says the clause is `key name` on its own, followed by the
  field.
- **Fix:** Lowering skips empty names and gives a record whose body holds a parse error no key, so only the syntax error is reported; `unknown-key-field` leaves out `; it has:` when the record has no fields. The `key name:` hint is left out and noted in design.md. Tests: `a_syntax_error_in_a_key_clause_adds_no_key_error`, `an_unknown_key_field_of_a_record_with_no_fields_lists_none`.
- **Verification:** Verified. The CLI now reports only the syntax error for `key { }` and `key email: string`, and `type Marker = { key id }` reports `has no field 'id'` with no `; it has:`. Both new tests pass. A record whose body holds a parse error has no key, which design.md records; leaving out the `key name:` hint is accepted.

### ✅ Verified - RF23 `key` is offered as a keyword in markup prose, and not after some iterables

- **Severity:** Low
- **Confidence:** High for the false offer (reproduced), medium for the misses (read from the code)
- **Evidence:** `follows_loop_iterable` (`crates/nx-language-service/src/lib.rs:3252`) reads only the
  text before the cursor. `let <P /> = <p>wait for me in here ⟨cursor⟩</p>` offers `key` first in
  the list. It also returns false for any iterable containing `<`, `>`, `=`, `{` or `}`, so
  `for m in if c { a } else { b } ⟨cursor⟩` and an iterable with a comparison or an element argument
  get no `key`. `completion_offers_key_nowhere_else` has no text case.
- **Recommendation:** Use the position context to rule out markup text (and strings) before the text
  test, and add a prose case to the test. The misses are acceptable if noted in the implementation
  notes.
- **Fix:** Completion rules out markup text and strings from the syntax tree (`positions::in_text`) before the text test; prose and string cases added to `completion_offers_key_nowhere_else`, and an embedded `@{ for … }` case to the offer test. The iterable misses are noted in design.md.
- **Verification:** Verified. Prose and string cases no longer offer `key` (`completion_offers_key_nowhere_else` passes). A temporary test confirmed `key` is still offered for a loop written directly in element content, on one line, on its own line, with a body after it and inside a component body, so `in_text` does not swallow element-position loops. The misses are noted in design.md.

### ✅ Verified - RF24 Nothing tests that a key's slots are captured, though the task and a comment say so

- **Severity:** Low
- **Confidence:** High that the test is missing; the behaviour itself reads correct
- **Evidence:** The delta's scenario "The key is a child for static analysis" ends "the formula SHALL
  capture the slots the key reads", and task 4.3 lists "a keyed loop inside a formula (the key's
  slots are captured)". `a_key_is_a_child_for_static_analysis` (`crates/nx-codegen/src/ir_tests.rs:3405`)
  asserts the features, the module table and the explained text, and says in a comment that the
  runtime captures `weight`. No test in either runtime checks it. Since no runtime evaluates a key,
  dropping the key from `Node::children` (`crates/nx-ir-runtime/src/module.rs:618`) or from
  `nodeChildren` would fail no test, and #92 would meet an unbound slot.
- **Recommendation:** Add one test per runtime in which only the key reads an outer local inside a
  formula override (or an action handler) and assert the local is among the captured slots, or
  assert directly that a keyed `for` node's children are its iterable, body and key.
- **Fix:** `a_handler_captures_the_slots_a_key_reads` (Rust runtime) and the corpus entrypoint `keys::capturedByKey` (both runtimes) compare two handlers whose only read of `w` is a loop key; they differ only if the key's slots are captured. Checked: removing the key from `Node::children`, or from `nodeChildren` in TypeScript, fails them.
- **Verification:** Verified. `a_handler_captures_the_slots_a_key_reads` passes, and fails when the key is removed from `Node::children` (checked by mutation, then reverted). The corpus entrypoint `capturedByKey` passes in the Rust corpus test and in `runtime/typescript/test/corpus.test.mjs`. The corpus README does not describe the new entrypoint: RF30.

### ✅ Verified - RF25 `ir explain` prints a multi-line key at the body's indentation

- **Severity:** Low
- **Confidence:** High (reproduced with the CLI)
- **Evidence:** `explain.rs:1125` appends the key's first line to the header and adds its other
  lines unindented, then ` yield` to the last of them. `for s, i in items key if c { s } else { "x" } { s }`
  prints `for s, i in items key if c then` / `    s` / `  else` / `    "x" yield` / `    s`: the
  key's branches and the body sit at the same depth, and `yield` hangs off a branch. The corpus has
  only one-line keys, so no golden shows it.
- **Recommendation:** Indent a key's continuation lines one level deeper than the body, or print a
  multi-line key on its own indented `key` block before `yield`. Add an explain test with an `if`
  key.
- **Fix:** A key of several lines is explained below the header (`for … key`), two levels deeper than the header, with `yield` back at the header's depth and the body one level in; one-line keys are unchanged. Test: `a_multi_line_key_is_explained_below_the_header`.
- **Verification:** Verified. The CLI prints `for s, i in items key`, the key two levels in, `yield` at the header's depth and the body one level in; one-line keys print as before, and the `keys` goldens' existing loops are unchanged. `a_multi_line_key_is_explained_below_the_header` passes.

### ✅ Verified - RF26 Some `type-keys` scenarios have no checker test, against task 3.4

- **Severity:** Low
- **Confidence:** High
- **Evidence:** Task 3.4 says "Checker tests for every scenario in `specs/type-keys`".
  `crates/nx-types/tests/type_keys.rs` analyzes single modules only. "A base in another module" is
  covered by the corpus golden alone (`imported`, `key a.slug`), "A key over a range" by the corpus
  alone, and the requirement's "a record imported through a namespace ... supply their key" by
  nothing. All three behave correctly when compiled by hand (a namespace-imported record, alias,
  applied generic, keyed base and union all supply their key, and `redeclared-key` fires across
  modules).
- **Recommendation:** Add a workspace test (the `artifact_from_workspace` helper in `ir_tests.rs`
  already builds one) for a namespace-imported keyed record and base, including `redeclared-key`
  across modules, and a checker case for `for i in 0..n key i`.
- **Fix:** `keys_cross_modules_and_ranges_take_a_written_key` (nx-codegen, a workspace build): a base in another module and a record imported through a namespace supply their key, a range loop takes `key i`, and `redeclared-key` fires across modules.
- **Verification:** Verified. `keys_cross_modules_and_ranges_take_a_written_key` covers a base in another module, a namespace-imported record, a range key and `redeclared-key` across modules, and passes. It sits in nx-codegen and not in the checker tests, which is fine: it runs the checker over a workspace.

### ✅ Verified - RF27 The viewer's `keys` fixture does not compile

- **Severity:** Low
- **Confidence:** High (compiled with the CLI)
- **Evidence:** `packages/viewer/test/fixtures/sources.json` `keys` declares
  `type Entity = { id: string }` and `type Member extends Entity`, and `Entity` is not abstract. The
  compiler reports `only abstract records may be extended`, then `Member has no member 'email'` and
  `'workspace'`. So the tree the coverage test renders has unresolved types and references in the
  loop key it asserts on, and `Member` shows no key clause at all.
- **Recommendation:** Make `Entity` abstract, and give it or `Member` a key clause so the fixture
  shows an inherited key field.
- **Fix:** `Entity` is now abstract and keyed (`key id`), so the fixture compiles and `Member` shows an inherited key; checked with the code-block checker, and the viewer suite passes against a rebuilt sdk-wasm.
- **Verification:** Verified. The fixture source compiles with the CLI with no diagnostics, lists `keys-v1`, and `Member` inherits `key id` from the abstract `Entity`. The viewer suite was not rerun here.

### ✅ Verified - RF28 The reference describes keyed loops as if a runtime used the key today

- **Severity:** Low
- **Confidence:** Medium (a wording judgement)
- **Evidence:** `sites/website/src/content/docs/reference/syntax/for.md` *Keyed loops* says "A loop
  has a key that tells its items apart" and "A list of keyed items must not repeat a key", and
  `types.md` says a loop "uses the key to tell items apart". Until PR #92 no runtime evaluates a
  key, nothing matches rows by it, and a repeated key is not an error. Only
  `docs/nx-ir-format.md` and the runtime README say so. Task 7.3 asked for the "must not repeat"
  sentence, so the text is as planned, but a reader of the reference alone will expect behaviour
  that does not exist yet.
- **Recommendation:** Add one sentence to *Keyed loops* saying that the key is recorded in the
  compiled program for a runtime that keeps rows by key, that it changes no value, and that
  repeated keys are not checked yet.
- **Fix:** `for.md` *Keyed loops* now says the key is recorded for a runtime that keeps rows by key, that none does yet, that it changes no value and costs nothing, and that a repeated key is not reported; `types.md` no longer says a loop uses the key to tell items apart.
- **Verification:** Verified. `for.md` says no runtime keeps rows by key yet, that the key changes no value and costs nothing, and that a repeated key is not reported; `types.md` no longer claims the loop uses the key today.

## Questions

- (Answered: yes. Hover on a record or union that inherits its key adds `Keyed by `Entity`:` and the
  base's clause below the signature; recorded in design.md's implementation notes.) Should hover on a
  record that inherits its key show that key? Today hover on
  `type Member extends Entity = { name: string }` lists `id` under "Inherited from `Entity`" but
  shows no key, so the hover does not say `Member` is keyed. The delta asks only for "its key
  clause", so this is not a finding.

## Summary of the 2026-12-04 01:30 review

- 8 new findings: RF21 is Medium, RF22 to RF28 are Low. None is in the compiler, the IR format or
  either runtime: those match the deltas, including byte-identical unkeyed images, the `keys-v1`
  refusal in both readers, and the key as a child of every static walk.
- The findings are in the language service (RF21, RF23), in diagnostics after a syntax error
  (RF22), in `ir explain` formatting (RF25), in tests and fixtures (RF24, RF26, RF27) and in the
  reference wording (RF28).
- Targeted runs: `cargo test -p nx-syntax`, `-p nx-types --test type_keys`, `-p nx-codegen key` and
  the VS Code grammar suite pass. The full workspace suites were not run.

## New Findings Discovered During 2026-12-04 02:30 Verification

A verification of commit d3384e27 against RF21 to RF28. The hover answer recorded in design.md
(hover on a record or union that inherits its key adds `Keyed by `Base`:` and the base's clause) is
implemented and tested (`hover_on_a_record_that_inherits_its_key_shows_the_key`), and works through
two levels of bases. It has the formatting defect in RF29.

### ✅ Verified - RF29 The inherited-key hover opens its code fence on the same line as its label

- **Severity:** Low
- **Confidence:** High (hover text printed by a temporary test)
- **Evidence:** `crates/nx-language-service/src/lib.rs:867` formats
  `"\n\nKeyed by `{base}`: {}"` with `hover::fenced(...)`, so the hover ends
  ``Keyed by `E`: ```nx`` / `key id` / ```` ``` ````. A fenced block must start on its own line; here
  the fence follows text, so Markdown renders it as inline code or literal backticks. The section
  above it does this correctly: ``Inherited from `E`:``, a blank line, then the fence. The test only
  checks that the hover contains `Keyed by `Entity`` and `key id`.
- **Recommendation:** Write `"\n\nKeyed by `{base}`:\n\n{}"`, as the inherited-fields section
  does, and assert the exact text in the test.
- **Fix:** The label is now followed by a blank line before the fence (`"\n\nKeyed by `{base}`:\n\n{}"`), as the inherited-fields section does, and `hover_on_a_record_that_inherits_its_key_shows_the_key` asserts the exact ending ``Keyed by `Entity`:``, a blank line, then the `nx` fence holding `key id`.
- **Verification:** Verified at b92e00cf. The label is followed by a blank line and then the fence, as the inherited-fields section does, and `hover_on_a_record_that_inherits_its_key_shows_the_key` now asserts the exact ending for a record and a union; the `nx-language-service key` tests pass (29).

### ✅ Verified - RF30 The corpus README does not describe the `capturedByKey` entrypoint

- **Severity:** Low
- **Confidence:** High
- **Evidence:** The RF24 fix adds `Button`, `Ping`, `size`, `pinger` and the entrypoint
  `capturedByKey` to `specs/ir-conformance/keys`, and the module now lists `action-handlers-v1`.
  `specs/ir-conformance/README.md` still lists the program's contents without them, and its last
  sentence, "each value and count is what the same loop gives without one", is no longer the whole
  story: `capturedByKey` is `false` only because the key is a child for capture.
- **Recommendation:** Add a clause to the `keys` paragraph: a handler whose only read of a local is
  a loop's key, which captures it, so two such handlers differ.
- **Fix:** The `keys` paragraph now names `capturedByKey` (two handlers whose only read of a local is a loop's key), says every other value and count is what the loop gives without a key, and explains why `capturedByKey` is `false`: the key is a child for capture, so each handler captures the local its key reads.
- **Verification:** Verified. The `keys` paragraph of the corpus README describes `capturedByKey`, says why it is `false`, and narrows the "same value and count" sentence to every other entrypoint, which matches `expected/results.json`.

## Summary of the 2026-12-04 02:30 verification

- RF21 to RF28 are verified against d3384e27. None was reopened.
- 2 new findings, both Low: RF29 (hover Markdown) and RF30 (corpus README).
- Targeted runs: `nx-types --test type_keys`, `nx-codegen key`, `nx-language-service key`,
  `nx-hir key`, `nx-api a_handler_captures` and `corpus`, `nx-ir-runtime --test corpus`, and the
  TypeScript `corpus.test.mjs` pass. The full suites, the viewer suite and the website build were
  not run.
- **Verification, 2026-12-04 (second pass):** RF29 and RF30 are verified against b92e00cf. All 30
  findings are verified and none is open.
