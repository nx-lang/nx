# Review: add-property-spread

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the spec deltas under `specs/` (property-spread,
component-props-type, content-properties, property-list-fragments, executable-code-generation, source-edits,
source-tree, viewer, visualizer-declarations, editor-language-service, editor-syntax-highlighting).  
**Reviewed code:** `git diff origin/main..HEAD` on `claude/project-thread-s3l6xs`: `crates/nx-syntax` (grammar,
`spread.rs`), `crates/nx-types` (`infer.rs`, `infer/spread.rs`, `spread_rewrite.rs`, `check.rs`), `crates/nx-hir`
(scope, lowering), `crates/nx-codegen` (builder, emit, runtime), `crates/nx-language-service` (`spread.rs`,
`source_edit.rs`, `source_tree.rs`, `positions.rs`), `packages/viewer` (`edit.ts`, `tree.ts`, `index.ts`,
`named.ts`, `folds.ts`), the two conformance programs, and the website docs.  
**How:** reading, plus about 40 probe programs (kept in `/tmp/review-probes`) run with `target/release/nxlang`
(Rust IR runtime, and codegen to NX IR, JavaScript and TypeScript), the built TypeScript IR runtime (evaluate,
`renderOnce`, lifecycle dispatch and a session with `HostMirror`), `tsc --strict` on generated TypeScript with
the flags the repository's tests use, and one temporary language-service test (removed again). The workspace
test suites were not run. The Rust session was only started on a probe, not compared step by step.

## Findings

### ✅ Verified - RF1 A spread whose operand's type is not known sets nothing, with no diagnostic
- **Severity:** High
- **Confidence:** High (reproduced in the Rust and TypeScript IR runtimes and in generated JavaScript)
- **Evidence:** `crates/nx-types/src/infer/spread.rs:423` gives no fields for an operand of type `Error`, and
  `:435` reports "a spread needs a record" only when the type is *not* `Error`, on the assumption that an
  error was already reported. For three ordinary programs none was. `ResolvedSpreads::supplies` (`:150`) then
  counts the unknown spread as supplying every required property, and the rewrite drops a spread without
  fields (`crates/nx-types/src/spread_rewrite.rs:250`). The result is a program that compiles and silently
  loses the spread, which is what the proposal's "Nothing is dropped silently" rules out.
  1. **A `let` without a type annotation that is exported from another module** (a shared look in a library
     file, the main use the docs give for `T.Props.Update`):
     ```nx
     // ui.nx
     export external component <Box padding: int = 0 note?: string />
     export type Look = { padding: float64  note?: string }
     export let cardLook = <Box.Props.Update padding=16 note="card" />
     // main.nx
     import "./ui.nx"
     let root(): object = { <list><Box ...cardLook padding=1 /><Box note={cardLook.note} /><Look ...cardLook /></list> }
     ```
     Actual: no diagnostic. The first `Box` has no `note` (expected `"card"`); the written
     `note={cardLook.note}` beside it does give `"card"`. `<Look ...cardLook />` passes checking, then fails
     at run time in both IR runtimes with `Missing required Look field 'padding'`, while generated JavaScript
     returns a `Look` with no fields, so the engines also disagree. With `export let cardLook: Box.Props.Update
     = …` everything is right. The same happens through an alias (`...ui.cardLook`) and inside a component
     body.
  2. **A top-level `let` that spreads a `let` declared after it:**
     ```nx
     let card = <Box ...cardLook note="top" />   // padding stays 0
     let cardLook = <Look padding=5 />
     let c1 = <Card ...saved />                   // compiles; run time: [nx-ir-boundary-field] Missing required Card field 'title'
     let saved = <Card title="t" padding=4 />
     ```
  3. **A type's name as the operand** (a slip for a value of nearly the same name): `<Box ...Look />` compiles
     and sets nothing; `<Card ...Look />` compiles and fails at run time. The written form,
     `<Box note={Look} />`, is rejected (`Declaration 'Look' cannot be used as a value`).
- **Recommendation:** when the operand's type is `Error` (or otherwise not known) and the operand is not
  itself an expression that was reported, report at the spread, for example "The type of `...cardLook` is not
  known here; add a type annotation where it is declared" (the message the implicit-case site already uses),
  and do not let such a spread count as supplying required properties without that error. Add tests for the
  three cases. The proposal `infer-types-across-declarations` (PR 124) would make cases 1 and 2 type, but the
  spread must not depend on it to be safe.
- **Fix applied:** A spread whose operand's type isn't known when the module is checked is the error `spread-without-type`, at the operand and unless another error is reported, as `implicit-case-without-type` is. It asks for a type annotation (a result type for a call), and says so when the operand is a type's name. An operand of a type still being inferred gets it too, where it was called "not a record". Tests: `an_operand_of_unknown_type_is_reported` and `a_type_is_not_an_operand` in property_spread.rs, `an_untyped_value_of_another_module_is_reported` in spread_tests.rs; scenario "An operand whose type is not known" in the spec.
- **Verification:** Verified 2026-12-26. The three cases of the finding now stop at checking with `spread-without-type` (an untyped `export let` spread bare, in braces, through an alias and in a component body; a top-level `let` that spreads a later one, for an element and a record; `<Box ...Look />`, `<Card ...Look />`, a component's and an abstract component's name). Also reported: `...{made()}` of a function with no result type in another module, `...outer.look` off an untyped import, and `??` / `if` operands that mix an untyped import with a typed value. No false error on about 20 spreads that are right: narrowed optional fields (`if h.look? { <Box ...h.look /> }`), `??` and `if` operands, fields of a generic record, generic components with `...props`, function-typed parameters, loop variables, state fields (plain, optional, update record), a later `let` or function read inside a function or component body, a function with no result type declared before its use, recursion with and without a result type, and parameters named as a type (`Look: Look`). `property_spread` (25) and the `spread` tests of `codegen_parity` (12) pass. The wording for a qualified type name is RF8.

### ✅ Verified - RF2 Generated TypeScript does not type-check for a spread of an optional dotted path
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `crates/nx-types/src/spread_rewrite.rs:327` treats any dotted path as free to read again, so an
  optional one becomes `if h.look? { padding={h.look.padding} … }`. The TypeScript emitter does not narrow a
  member path under `nxExists(…)`, so the reads inside are typed as possibly empty.
  ```nx
  type Look = { padding: float64  note?: string }
  external component <Box padding: float64 = 0 note?: string opacity: float64 = 1 />
  type H = { look?: Look  u?: Box.Props.Update }
  let f(h: H): object = { <Box ...h.look /> }      // and <Box ...h.u />
  ```
  `nxlang codegen --target typescript`, then `tsc --noEmit --module NodeNext --moduleResolution NodeNext
  --target ES2020 --strict index.ts` (the flags of `assert_generated_typescript_artifact_type_checks`):
  `error TS7053: … '"padding"' can't be used to index type 'readonly never[] | Look'`, and for `...h.u` also
  `TS2532: Object is possibly 'undefined'`. Expected: it type-checks, as the same spread of an optional
  parameter (`...look`), a braced operand and `...env.patch` do (all three verified). The JavaScript target and
  both IR runtimes give the right values. The written long form `if h.look? { padding={h.look.padding} }`
  fails the same way, so the gap in the emitter is older than this change; with a spread the author has no way
  around it. The `property-spreads` corpus program has no optional dotted path, so task 5.1's TypeScript check
  misses it.
- **Recommendation:** bind an optional path operand through the holder as a braced operand is (the holder read
  already type-checks), or have the emitter narrow member paths under a presence test. Add such an operand
  (`Look?` and `T.Update?` as a field) to the corpus program that `generated_typescript_of_spreads_type_checks`
  compiles.
- **Fix applied:** The emitter tests a member with `nxExists(h["look"])`, without the `?? nxEmpty` that kept TypeScript from narrowing the reads under it, so the written form type-checks too. `held` in the `property-spreads` program spreads a `Look?` and a `Pad.Update?` that are fields.
- **Verification:** Verified 2026-12-26. The finding's program, and one with `...h.look`, `...h.u`, `...h.must.look`, the written `if h.look? { padding={h.look.padding} note={h.look.note} }`, two levels (`if h.inner? { if h.inner.look? { … } }`), and presence tests of optional `int`, `string` and `int+` members used as values, type-checks under `tsc --strict` with the repository's flags; Rust IR, TypeScript IR and generated JavaScript agree on it with every optional member absent and present. The emitted test is `nxExists(h["look"])`.

### ✅ Verified - RF3 Generated TypeScript does not type-check when `props` as a value, or `T.Props.Update`, is used for a component that extends a base
- **Severity:** Medium
- **Confidence:** High for the failure; medium that it should be fixed in this change (the root cause is older)
- **Evidence:** the emitter writes a derived component's props record as `interface Text_Props extends
  UIElement_Props` with its own `$type` literal (`crates/nx-codegen/src/emit.rs:1784`), which TypeScript
  rejects: `error TS2430: Interface 'Text_Props' incorrectly extends interface 'UIElement_Props'. Types of
  property '$type' are incompatible`. On main this needed an explicit `Text.Props` in a module. This change
  makes two of its own headline uses reach it:
  ```nx
  abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
  external component <Text extends UIElement text: string size: float64 = 14 />
  let quiet = <Text.Props.Update size=3 />                       // task 1.1's fix now emits Text.Props
  component <T5 extends UIElement /> = { <Text text={if props == props { "a" } else { "b" }} /> }   // `props` as a value
  ```
  Either line alone gives TS2430 under the repository's `tsc` flags. That is the language tour's own example
  (`let quiet = <Text.Props.Update size=12 opacity=0.6 />`, `Text extends UIElement`) and the functions
  reference's `summary(props)` in `Card extends UIElement`. A bare `...props` does not trigger it. The corpus
  program uses `props` as a value only in element functions and update records only of plain records, so CI
  does not see it.
- **Recommendation:** emit the props record of a derived component without `extends` (it already lists every
  inherited field), or omit `$type` from the base interface it extends. Add a component with a base that uses
  `props` as a value, and a `T.Props.Update` of such a component, to the program the TypeScript check compiles.
- **Fix applied:** A record that another extends, such as the props of an abstract component, is emitted with `$type: string`, as an abstract record already was, so a derived one narrows it and stays assignable to it. `quiet` and `Named` in the `property-spreads` program cover both cases.
- **Verification:** Verified 2026-12-26. `let quiet = <Text.Props.Update size=3 />`, `props == props` in a component with a base, and a three-level chain (`UIElement` ← abstract `Mid` ← `Leaf`) with `Leaf.Props`, `Mid.Props` and `UIElement.Props` as parameter types, `apply`, `changed` and `==` on them type-check, and the three engines agree. `UIElement_Props` and `Mid_Props` are emitted with `$type: string`, the derived ones with their own literal. Only an abstract component can be extended and a match on a record type is not emitted (`match expressions on patterns other than union cases are not supported`), so nothing narrows on the widened `$type`.

### ✅ Verified - RF4 Generated JavaScript loses a cleared field of an update record that is read from the environment, so `...env.x` disagrees with the IR runtimes
- **Severity:** Low (older than this change, and reached without a spread), listed because the spec names
  `env` operands and "the same in every engine"
- **Confidence:** High
- **Evidence:**
  ```nx
  external component <Box padding: float64 = 0 note?: string level: int = 1 />
  environment patch: Box.Props.Update = <Box.Props.Update />
  let f(u: Box.Props.Update): object = {
    <list><Box note="a" ...env.patch /><Box note="a" ...u /><r a={changed(env.patch)} b={changed(u)} /></list>
  }
  let root(): object = { <g env.patch=<Box.Props.Update note={} level=2 />>{f(<Box.Props.Update note={} level=2 />)}</g> }
  ```
  Rust IR and TypeScript IR: both boxes have no `note`, and `a` and `b` are `level, note`. Generated
  JavaScript: the first box keeps `note="a"` and `a` is `level` only; `...u` is right. The same shows for
  `...{env.patch}`, an optional `env` value, and a `Box.Props.Update` target. The `changed(env.patch)` line
  shows it needs no spread: the value that `nxEnvRead` returns has lost the cleared field (`nxCleared` is
  `null` in `crates/nx-codegen/src/runtime.rs`; where it is dropped was not isolated).
- **Recommendation:** fix in the JavaScript runtime's environment path, or record it in `specs/env-future.md`
  and add an update record with a cleared field as an `env` operand to `property-spreads` once it is fixed
  (task 4.7 tests an empty optional `env` operand, not one that clears).
- **Fix applied:** The generated runtime dropped an empty optional field when it normalized a record; for an update record it now keeps the key as cleared. That covers `env` values and records from the host. `patched` in the `property-spreads` program compares `env.patch` with a parameter in every engine.
- **Verification:** Verified 2026-12-26. The finding's program now agrees in all three engines, also for an optional environment value that clears a `string+` field, a `Outer.Update` that clears a record and holds a list of records, and `apply` with them. Host input through `evaluateJson` matches the TypeScript IR runtime for `note: null`, `tags: null`, `tags: []` and no keys, and both refuse `null` for a field the target does not declare optional. The rule is in both runtime texts. It goes by the name's ending, which a union case can have too: RF5.

## Questions
- RF3 and RF4 have older root causes. Should they be fixed here (in line with fixing small known gaps in the
  current PR) or tracked in `specs/future.md`?
- A union case's payload can't be spread (`if mode is { Mode.wide => <Box ...mode /> }` gives "A spread needs a
  record … is `Mode.wide`"). That matches the spec's wording ("a record"); is it meant?

Answers: RF3 and RF4 are fixed here. A union case is meant to be left out; `specs/future.md` lists it.

## Summary
- Four findings: one High (RF1, a silently dropped spread that also lets a required property go missing until
  run time), two Medium on the TypeScript target (RF2, RF3), one Low engine difference that is older (RF4).
- What was probed and held: every row of the "later wins" table and the corpus's orders, with update records
  holding 0, 1 and 2 keys and cleared fields, optional operands, `env` and braced operands under `if`,
  condition lists and matches, two holders on one element, nested elements as values with their own spreads,
  keyed loops, body content over a spread, spreads into records, update records, union cases, functions and
  undeclared elements, generic components and records, records with a base, defaults of props, record fields,
  state and `environment`, and aliased imports: Rust IR and TypeScript IR agreed on all of them, generated
  JavaScript too apart from RF4. A TypeScript session driven through 60 random sequences of state changes
  (update records gaining, losing and clearing fields, an optional look toggling, a fragment flipping, rows
  added) matched a fresh session with the same state every time.
- Diagnostics checked and right: required properties with update, optional and fragment-held spreads;
  duplicates; `replaced-property` across fragments; unknown fields and handler names; not-a-record operands;
  `...{props}`; `spread-passes-nothing`; `reserved-name` for a prop, state field and loop variable; `props` in
  a prop's default; a module's own `props`; a visualizer's value; `unused-inherited-prop` with state fields and
  loop variables that hide a prop, `props.x`, `props` as a whole, and props a spread skips; narrowing under
  `if text?` and `if props.text?`; about 25 malformed spreads (messages show the braces; no panic).
- Language service: `addProperty` (one line, a line each, after a fragment, a match, a multi-line braced
  operand, nested elements each way), `remove` of a spread (alone on a line, with a comment, braced over lines,
  inside `if` and condition-list fragments), and the tree's `sets` / `maySet` / `overridden` and keys were all
  right. Hover, completion, the viewer and the VS Code grammar were read, not run.

## New Findings Discovered During 2026-12-26 22:30 Verification

Probes are in `/tmp/review-probes2`. Hover and completion were run through a temporary test in
`crates/nx-language-service` (23 hovers, 29 completions, two modules), and the viewer through a temporary test
in `packages/viewer/test` (12 elements: lines, menus, the `+N` list and the tree's spread nodes); both are
removed again, and their text is kept beside the probes.

### ✅ Verified - RF5 Generated JavaScript takes a union case named `Update` for an update record
- **Severity:** Low
- **Confidence:** High
- **Evidence:** RF4's fix asks `schema.record?.endsWith(".Update")` in `nxNormalizeRecordInput`
  (`crates/nx-codegen/src/runtime.rs:604` and `:1238`). A union case may be named `Update` (an action may not),
  and its schema's name is `Change.Update`:
  ```nx
  type Change = | Update { note?: string  n: int = 1 } | other
  component <Comp c: Change  d: Change /> = { <r a={c} same={c == d} /> }
  ```
  `CompSchema.evaluateJson({ c: { $type: "Change.Update", note: null, n: 3 }, d: { $type: "Change.Update", n: 3 } })`
  gives `a` with `"note": null` and `same: false`. The TypeScript IR runtime gives `a` without `note` and
  `same: true`, and so does generated JavaScript when the case is named `Edit`.
- **Recommendation:** mark an update record's schema when it is emitted (a flag on the record schema) and test
  that, not the name.
- **Fix applied:** The emitter marks an update record's schema, `nxNamedRecordSchema(name, fields, true)`, and the runtime tests that. Test: `generated_schemas_keep_what_an_update_record_clears`.
- **Verification:** Verified 2026-12-26. Only derived update records carry the flag in the emitted schemas (`Look.Update`, an imported one, `Box.Props.Update`, one nested in `Outer.Update` and in a list); a case named `Change.Update` does not. `evaluateJson` now matches the TypeScript IR runtime for the finding's input (`same: true`, no `note`) and for cleared fields in each of those update records.

### ✅ Verified - RF6 Completion after `...` offers values whose spread is the new error
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `candidates` in `crates/nx-language-service/src/spread.rs` reads the type of a `let` without an
  annotation from the artifact of the module that declares it, so `<Box ...⟨cursor⟩ />` offers `cardLook`
  (`export let cardLook = <Box.Props.Update … />` in another module), and in `let top = <Box ...⟨cursor⟩ />`
  it offers `later`, declared below. Since RF1's fix each is `spread-without-type` once chosen. Also, in
  `let f(l: Look) = <Box>{for l in 1..=3 { <Box ...⟨cursor⟩ /> }}</Box>` it offers `l`, which there is the loop's
  `int`.
- **Recommendation:** offer only what checking accepts at that place: leave out a value of another module, or
  a later one at a top-level `let`, that has no annotation, and a name that a loop variable hides. A test
  beside `completion_after_the_dots_offers_what_the_element_can_take`.
- **Fix applied:** Completion leaves out an unannotated value of another module, or one at or after the top-level `let` being written, and a loop's variable hides the outer name whatever it holds; so does a list. A loop over a range is over numbers. Test: `completion_offers_only_values_of_a_known_type`.
- **Verification:** Verified 2026-12-26 with a temporary test (16 completions, two modules). An unannotated value of another module is left out, as is a later one at a top-level `let`; an earlier one, a later annotated one, and a later one inside a function or component stay, and the checker accepts each of those spreads. A loop's item hides the outer name over a range (`..` and `..=`), over strings and in a nested loop, and only inside the loop; a list parameter hides a top-level value. Not covered and left: a loop's index variable does not hide.

### ✅ Verified - RF7 Hover on a spread shows `<error>` and a module's identity
- **Severity:** Low
- **Confidence:** High
- **Evidence:** hover on `...cardLook` (untyped, from another module), on `...later` in a top-level `let`, and
  on `...Look` reads `(spread) ...cardLook: <error>`, with no fields. Hover on a spread of
  `export let typedLook: Box.Props.Update` from `ui.nx` reads `(spread) ...typedLook: tenant/ui.nx:Box.Props.Update`,
  where an imported `Look` reads `Look`. `spread_content` prints `site.ty` as it is.
- **Recommendation:** for an operand of unknown type say what the diagnostic says, or show no spread hover;
  print the type's name as the source spells it.
- **Fix applied:** A spread of unknown type has no hover of its own, so the name's answers. The types are shown without the module that a derived record's name carries. Test: `a_spread_of_another_modules_value_is_shown_as_written`.
- **Verification:** Verified 2026-12-26. Hover on `...cardLook` (untyped, imported), `...later` and `...Look` is the name's own hover, with no `<error>`. Typed, optional, dotted and parameter operands read `Box.Props.Update`, and field lines read `patch: Box.Props.Update?`, `looks: Look.Update*`.

### ✅ Verified - RF8 `spread-without-type`: wording for a qualified type, and the spec and docs around it
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `note_unknown_spread` calls an operand a type only when it is one bare name. `<Box ...ui.Look />`,
  `...ui.Look.Update`, `...ui.Box.Props`, and `...State.look` in a component give "the type of its value is not
  known here; add a type annotation where it is declared", which sends the author to a declaration that is a
  type. The spec states the rule only as a scenario: the requirement's text still has "An operand of any other
  type SHALL be …" and nothing on an unknown type or on "unless another error is reported". `elements.md` says
  "A shared look that another file spreads needs a type annotation", and the same holds in one file for a
  top-level `let` that spreads a later one. The line added to `specs/ir-conformance/README.md` runs past the
  file's wrap.
- **Recommendation:** treat a path that resolves to a type as a type; add a sentence to the requirement; widen
  the docs line by a clause; rewrap the README.
- **Fix applied:** A path that names a type, or starts with one, is reported as that type (`type_named_by`). The requirement states the rule, the elements page names both cases, and the README is wrapped.
- **Verification:** Verified 2026-12-26. `ui.Look`, `ui.Look.Update`, `ui.Box.Props`, `ui.Box.Props.Update`, `ui.Mode`, `Local.Update.Property`, `{ui.Look}`, `State.look` and `Tag.State` are each reported as a type; `...ui.cardLook` keeps the annotation advice and `...ui.Mode.wide` the not-a-record message. The requirement, the elements page and the README read as described.

### ✅ Verified - RF9 Spread completion answers `...` in a comment, a string and text, and nothing after `...env.`
- **Severity:** Low
- **Confidence:** High for what is returned; medium that it matters, since completion elsewhere is coarse too
- **Evidence:** `spread_completions` goes by the text before the cursor ending in `...`. With the cursor after
  `// todo...` on a line that follows an element, completion returns the spread's candidates (`cardLook`, `plain`,
  `typedLook`), where after `// todo.` it returns nothing. In `note="wait..."` and in `<box>Loading...</box>` it
  returns the candidates in place of the usual list. `<Box ...env.⟨cursor⟩ />` and `...env.lo⟨cursor⟩` return
  an empty list, where `note={env.⟨cursor⟩}` returns `look`, though the spec names `env` operands.
- **Recommendation:** answer only where the syntax node at the cursor is a property list, and let the
  environment's completion answer after `...env.`.
- **Fix applied:** Completion answers `...` only outside comments, strings and text (`in_prose`), and the environment's completion reads the path after a spread's dots. Test: `completion_leaves_prose_alone_and_reads_the_environment`.
- **Verification:** Verified 2026-12-26. No spread candidates after `...` in a line comment (after an element and at the top of the file), a block comment in a tag, a string and text. They are still given in a tag after a string that ends in dots, after a comment line, inside text and inside braces in text, in a fragment and with a name half typed. `...env.`, `...env.lo`, `...{env.` and `if c { ...env.` list the environment's values; `see...env.` in text lists nothing.

### ✅ Verified - RF10 The viewer's spread tests draw a program that has two errors
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `TAGS` in `packages/viewer/test/spreads.test.ts`, compiled with `nxlang run`, gives
  `Property 'children' has type object*, which admits zero…` and `Property 'radius' on 'Box' never counts,
  since ...look comes later and always sets it` (`<Box radius=1 ...look color="red" padding=24>`). The first test
  asserts the line `Radius 1` of that element, so the suite pins how a rejected property list reads and not a
  valid one.
- **Recommendation:** make the fixture valid (`content children?: object+`, and `look` without `radius`, or
  `radius` after the spread), and keep one case with the error only if that reading is meant.
- **Fix applied:** The fixture's `Look` has a `color` in place of `radius`, and `children` is `object+` and optional. Both errors are gone.
- **Verification:** Verified 2026-12-26. The fixture compiles and runs with no diagnostic, and the suite's 7 tests pass.

### ✅ Verified - RF11 Generated JavaScript and TypeScript miss two imports for a union case that leaves out an optional field
- **Severity:** Low for this change (no spread is needed, and it was not compared with main), though the
  program can't run
- **Confidence:** High for the failure; medium that it is older than this change
- **Evidence:**
  ```nx
  type Change = | edit { note?: string  n: int = 1 } | other
  let root(): object = { <r a=<Change.edit /> /> }
  ```
  Generated JavaScript: `ReferenceError: nxEmpty is not defined` (and `nxOptional`); generated TypeScript:
  `TS2304: Cannot find name 'nxEmpty'`, `'nxOptional'`. Both IR runtimes give `<Change.edit n=1 />`. The module
  uses the two helpers and its import list lacks them (`collect_expression_runtime_helpers` in
  `crates/nx-codegen/src/emit.rs`). It was met while probing RF5.
- **Recommendation:** collect the helpers for a union case as for a record; fix here if small, or list it in
  `specs/future.md`.
- **Fix applied:** The helpers are collected for a union case as for a record. A field that is left out and has no default is no longer written at all, since TypeScript rejected its empty value. The test for RF5 builds such a case.
- **Verification:** Verified 2026-12-26. The finding's program runs in generated JavaScript, gives `<Change.edit n=1 />` as both IR runtimes do, and its TypeScript passes `tsc`. Leaving the absent field out holds for records and union cases with a base, content, a fragment, a spread of a record, an update record and an optional record, and for an empty value passed in a variable: all three engines agree and `tsc` passes. The whole `codegen_parity` binary passes (410). What is left is older: RF12.

### Verification summary (2026-12-26)
- RF1 to RF4 are verified. Seven new findings, all Low: RF5 comes from RF4's fix, RF6 from RF1's fix meeting
  completion, RF7 to RF10 from running what the first review only read, and RF11 is beside the change.
- Hover held for dotted, optional, update-record, `env`, braced, `props`, fragment and record-target spreads,
  with the right "Sets nothing when the value is empty", "Sets only the ones that the update record holds",
  "Overridden later" and "Not passed" lines; hover inside a braced operand is the expression's. Completion held
  for parameters (optional ones too, lists left out), state fields, props, loop items, a parameter that hides a
  top-level value, record and update-record targets, undeclared elements and fragments.
- Viewer held: a spread's line in its place for bare, `env`, dotted, braced and `props` operands; `from`, `or
  from` and `maybe from` in the `+N` list with one, two and three spreads; `Reset to ...{pick(1)}` after a
  spread and not before one; `Remove` withheld only where a required property would be left without a value
  (kept when a second spread still sets it); record and undeclared targets.
- Not run: the VS Code grammar, the Rust session step by step, and the workspace test suites.

## New Findings Discovered During 2026-12-26 22:51 Verification

Probes are in `/tmp/review-probes3`; the temporary language-service test is removed and its text is kept there.

### ✅ Verified - RF12 `specs/future.md` still lists the TypeScript gap that RF11's fix closed, and not the part that is left
- **Severity:** Low
- **Confidence:** High
- **Evidence:** "Generated TypeScript: an omitted optional field beside a defaulted one fails `tsc`" in
  `specs/future.md` gives `type Tool = { name?:string label:string = "x" }` with `let root() = <Tool />`. Since
  the absent field is no longer written, that program passes `tsc`. What still fails is the field written
  empty, `<Tool name={} />`: `const __nx_prop_0 = [];` gives TS7034 and TS2322 (`any[]` is not `string`). The
  value is right in JavaScript and in both IR runtimes (`<Tool label="x" />`), an empty value from a variable
  (`name={s}`) type-checks, and so does `name={}` on a record without a default. That path is older than this
  change.
- **Recommendation:** rewrite the entry for the case that is left, or fix it by not binding a literal empty
  value. It need not hold this change.
- **Fix applied:** The case that was left is fixed too: a field written `{}` is bound with a type, and `nxOptional` leaves the empty value out of the type it gives. The entry in `specs/future.md` is removed. `cleared` in `generated_schemas_keep_what_an_update_record_clears` covers it.
- **Verification:** Verified 2026-12-26. `<Tool name={} />` is bound as `[] as readonly never[]` and passes `tsc --strict`; so do `{}` at an optional list, record and union field, on a union case, a record with a base and a component, and an empty value from a parameter. `nxlang run` still gives `<Tool label="x" />`. The entry is gone from `specs/future.md`.

### Verification summary (2026-12-26 22:51)
- RF5 to RF11 are verified. One new finding, Low, on a notes file (RF12); nothing new in the code of the last
  commit. The change is ready to archive.
- Also checked in the last commit: a later default that reads an absent field still fails in generated
  JavaScript and TypeScript (`note is not defined`), which is the entry "Generated JavaScript does not give a
  record default its sibling fields" in `specs/future.md` and is the same before the commit; both IR runtimes
  give the right value.
- Run: `nx-types` `property_spread` (25), the language service's spread tests (14), `codegen_parity` (410),
  the viewer's spread suite (7). Not run: the workspace suites.

## New Findings Discovered During 2026-12-26 23:40 Verification

Probes are in `/tmp/review-probes4`.

### 🟡 Fixed - RF13 A lineage test now passes on the "value goes nowhere" warning alone
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `a_same_named_local_component_lineage_does_not_satisfy_a_foreign_one` in
  `crates/nx-program/src/artifacts.rs` asserts only that there is some diagnostic. Its source still has
  `component <Fancy extends Card /> = { <div /> }`, which now gets "'Fancy' accepts `label` from 'Card', but
  the value goes nowhere" by itself. The last commit gave `...props` to `Plain` in the same workspace and not
  to `Fancy`, so the test would pass even if "Property 's' on 'Draw' expects Card, found Fancy" were lost.
  Today both are reported, and with `<div ...props />` only the lineage one is.
- **Recommendation:** write `<div ...props />` in `Fancy`, or assert on the "expects Card, found Fancy" message.
  It need not hold this change.
- **Fix applied:** `Fancy` passes its props on, so the only diagnostic left is the one the test is for.

### Verification summary (2026-12-26 23:40)
- RF12 is verified. One new finding, Low, on a test (RF13). The change is ready to archive.
- Also checked in the last commit: the expander's `replaced` set only keeps a static entry from being put back
  over a later spread's value, and a plain property after the spread clears it; the corpus has every order of
  static and spread (`property-spreads` lines 53 to 67), all compared with ordinary evaluation, and the
  expander test passes. `nxOptional`'s `Exclude<T, NxEmpty>` and the typed `[]` pass `tsc --strict` on the
  cases above. The loop index in completion hides an outer name of a known type and is not offered. The other
  changed test sources keep their own assertions.
- Run: the expander's corpus test (1). Not run: the workspace suites.
