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

### 🟡 Fixed - RF1 A spread whose operand's type is not known sets nothing, with no diagnostic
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

### 🟡 Fixed - RF2 Generated TypeScript does not type-check for a spread of an optional dotted path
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

### 🟡 Fixed - RF3 Generated TypeScript does not type-check when `props` as a value, or `T.Props.Update`, is used for a component that extends a base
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

### 🟡 Fixed - RF4 Generated JavaScript loses a cleared field of an update record that is read from the environment, so `...env.x` disagrees with the IR runtimes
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
