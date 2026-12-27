# Review: infer-types-across-declarations

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, specs/type-inference, specs/implicit-union-cases,
specs/unit-literals, specs/value-suggestions, specs/nominal-type-identity, specs/artifact-model  
**Reviewed code:** none exists yet; this is a review of the proposal against the code on the branch
(`crates/nx-types/src/{check.rs,infer.rs,ty.rs}`, `crates/nx-program/src/{artifacts.rs,schema.rs}`,
`crates/nx-hir/src/prepared.rs`, `crates/nx-language-service/src/suggestions.rs`, `crates/nx-codegen/src/emit.rs`)
and the main specs in `openspec/specs`  
**How:** every row of the proposal's two tables that I cite below was run with `target/debug/nxlang`
(single files and workspaces) or, for libraries, with a throwaway test in `crates/nx-program`, since removed.
`openspec validate infer-types-across-declarations --strict` passes.

The claims about today's behavior hold. All of these were reproduced: the seven rows of the first table, the
three library rows (the "wrong type" row needs `import { palette } from …`; with a wildcard import the right
`Color` is found), the inherited `pad` rows for components and for records, and the division. The design fits how the checker keeps
state: `fresh_var` has one caller (`infer.rs:8655`), origins already resolve through `PreparedModule::item_at`,
and a transitive library's types are already readable by an importer that doesn't import it. The findings are
about what the proposal leaves out.

## Findings

### ✅ Verified - RF1 Generated TypeScript spells an inferred type by its name in the current module, so the types this change starts to carry across files come out undeclared or wrong
- **Severity:** High
- **Confidence:** High on the mechanism (reproduced), medium on how often real programs hit it
- **Evidence:** `crates/nx-codegen/src/emit.rs:3604-3609` emits `Type::Named`, `Type::Union` and `Type::UnionCase`
  with `emit_named_type(current_module_id, name, …)`, ignoring the origin. It can be seen today with an annotated
  value: `a.nx` has `export type Palette = { red: int }` and `export let palette: Palette = …`; `main.nx` has
  `import { palette } from "./a.nx"`, its own `type Palette = { other: string }` and `let get() = { palette }`.
  The output is `export function get(): Palette` in `m1_main.ts`, which is main's `Palette`, and nothing imports
  a.nx's. Without the local type the signature names a type the module neither declares nor imports. Today this
  needs an annotated value read through a function without a result type. After the change every
  `let x = {imported}` and every function returning an imported untyped value has such a type. That breaks
  `executable-code-generation`, "Generated TypeScript declares every type its signatures name". The proposal's
  Impact section says code generation is untouched apart from IR conversions, and tasks.md has no codegen task.
- **Recommendation:** Add `nx-codegen` to Impact, and a task to emit an inferred type by its origin (import the
  type from the declaring module, aliased when a local type has the name). Add a scenario, as a delta to
  `executable-code-generation` or under `type-inference`, and a test that type-checks the generated TypeScript
  for the "A type the file does not import" case and the same-name case.
- **Fix applied:** Impact, design decision 6, task 4.4 and a delta to `executable-code-generation`, with both cases as scenarios.
- **Verification:** Design decision 6, Impact, task 4.4 and the new `executable-code-generation` requirement cover both cases, and the tasks ask for the output to be type-checked. It can be built: on the base build `m0_a.ts` exports a type even when NX doesn't (`type Palette` without `export` comes out as `export type Palette`), and the emitter already imports under an alias (`import { palette as m0_palette }`). The delta is an added requirement beside "Generated TypeScript declares every type its signatures name" and doesn't contradict it.

### ✅ Verified - RF2 Task 5.3 can't be met: the IR of an unannotated program is not the IR of the annotated one
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `nxlang ir explain` of `let n = 5  let f() = { n + 1 }` against `let n: int = 5  let f(): int = { n + 1 }`
  gives `value n` / `function f()` against `value n: int` / `function f(): int`. The IR carries the written
  type, the runtime checks against it (`let w: int = {title}` fails with `nx-ir-boundary-type`), and
  `nx-ir-format` spells the difference (`function inferred() (optional result) =`). Task 5.3 asks for equal IR
  "apart from source positions", and the first `type-inference` requirement says that what is accepted and
  found "SHALL be what they would be had the inferred type been written". Neither says what the IR holds.
  Some inferred types also can't be written at all (`{}`, an element such as `div`).
- **Recommendation:** Decide and say it in design decision 4 or 5. The cheaper choice, and the one that fits
  "the IR format doesn't change", is that the IR keeps no declared type for an unannotated declaration; then
  5.3 compares everything but the declared types and positions, and the requirement is worded as "the checker
  accepts and reports what it would …". The other choice is to emit the inferred type, which changes IR output
  and runtime checks for every existing unannotated declaration and belongs under BREAKING.
- **Fix applied:** The IR keeps no declared type for an unannotated declaration: design decision 7, the first `type-inference` requirement, Impact and task 5.3.
- **Verification:** Decision 7, the last sentence of the first `type-inference` requirement ("The IR SHALL NOT carry an inferred type as a declared one"), Impact and task 5.3 ("apart from declared types and source positions") now agree, and the requirement speaks of what the checker accepts and reports. Nothing else in the change asks for the inferred type in the IR.

### ✅ Verified - RF3 A cycle of values that never evaluates in a loop runs today and becomes an error with no fix offered
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `let a = { if false { b } else { 1 } }  let b = {a}  let root() = { b }` prints `1` today. Under
  "A cycle needs a written type" it is an `inferred-type-cycle`. Design decision 3 says of a values-only cycle
  that "a type wouldn't make it finish, so the message says that `a` reads itself and doesn't suggest one".
  That is true only when the read is evaluated: a branch not taken, an action handler's body and a function
  value are not. For those an annotation is the fix, and the non-goals say an annotated cycle of values is
  accepted. The author is told something false and isn't told the one thing that works. The BREAKING
  list also omits this kind: it names recursive functions only.
- **Recommendation:** Let the values-only message also say that a type on one of them lets the checker go on
  (for example "…`a` reads itself through `b`; if that is meant, give one of them a type"). Change the
  requirement's last sentence and the "Two values" scenario to match, and add "values that read each other" to
  the BREAKING list.
- **Fix applied:** The values-only message also says that a type allows it; the requirement, the "Two values" scenario, design decision 3 and the BREAKING list follow.
- **Verification:** The requirement, the "Two values" scenario, decision 3 and the BREAKING list say the same thing. Probed on the base build: `let a: int = { if false { b } else { 1 } }` with `let b = {a}` runs and gives 1, as the scenario's second half says.

### ✅ Verified - RF4 The silent change of a division is wider than the proposal says
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The proposal limits it to `x={n / 2}` "where `x` is a `float64`". It happens at every site:
  `let h = {n / 2}` above `let n = 5` evaluates to `2.5` (and `2` with `n` above it); so does `{n / m}` in
  element content; and `let h: int = {n / 2}` evaluates to `2.5` in a value declared `int`, with no error.
  All three become `2`. The scenario "A division" covers only the `float64` site, and design's Risks points at
  "the changelog", but the repository has no changelog and tasks.md only lists the kinds of change in the PR.
- **Recommendation:** Reword the BREAKING paragraph to "wherever the result isn't used as an integer already",
  add the untyped site to the scenario, and name where the note goes (release notes, or the types page) in
  task 5.4 or 7.1.
- **Fix applied:** The paragraph covers every site, with a scenario for an untyped `let`. Tasks 5.4 and 7.1 say where the note goes; "changelog" is now "release notes".
- **Verification:** The BREAKING paragraph covers every site, and the scenario adds the untyped `let`. Reproduced on the base build: `let h: int = {n / 2}` and `let h2 = {n / 2}` above `let n = 5` both give 2.5, and 2 with `n` above. "Changelog" is gone from design; tasks 5.4 and 7.1 name the release notes and the two doc pages.

### ✅ Verified - RF5 Whether the bodies on a cycle are still checked is not said
- **Severity:** Medium
- **Confidence:** Medium
- **Evidence:** Decision 3 and "A cycle needs a written type" say the group is reported once and "the other
  declarations of the group, and what reads them, are silent". If that means the members are not inferred,
  an unrelated mistake inside `fact`'s body (an undefined name, a wrong argument) stays hidden until the cycle
  is fixed, hover inside those bodies has no types, and `type_env` has no entry for their expressions, which
  the language service reads for every file. If it means they are inferred with the group's members read as
  unknown, none of that is lost. The scenarios allow either ("it SHALL be one error" for `fact` suggests the
  first).
- **Recommendation:** State that each member's value or body is still checked, reading the members of its
  group as unknown, so only errors that come from the missing type are withheld. Add a scenario: a cycle whose
  body also has an undefined name reports both.
- **Fix applied:** Members are still checked, with each other read as unknown: requirement, scenario, design decision 3 and task 2.2.
- **Verification:** The requirement, the scenario "Another mistake on the cycle", decision 3 and task 2.2 say that members are checked with each other read as unknown. That agrees with "A recursive function … one error" (`n * fact(n - 1)` is silent with `fact` unknown) and with "What reads a cycle". One loose end that doesn't block: the requirement says "unknown to the others", and a function that calls itself has no others; decision 3's wording ("the group's members read as unknown") is the one to follow, and readers outside the group should see the members as unknown too, which the scenario "What reads a cycle" implies.

### ✅ Verified - RF6 Analyzing files together changes a contract that `source-analysis-pipeline` states, and no delta covers it
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** `source-analysis-pipeline`, "Core type analysis operates on caller-prepared lowered modules",
  describes an entry point that takes one prepared module, which is what `analyze_prepared_module`
  (`check.rs:175`) is and what `finalize_module_artifact` (`artifacts.rs:3545`) calls per file. After decision 2
  a module's result depends on its peers' analysis, not only on their source, and a caller that analyzes one
  prepared module with peers attached would silently get unknown types for the peers' unannotated
  declarations (with the safety-net errors, or with none). Task 3.1 changes the function but no spec says that
  the files of a workspace or library are analyzed as one unit, or what the single-module entry point does
  with peers.
- **Recommendation:** Add a short MODIFIED requirement to `source-analysis-pipeline` (the files of one
  workspace or library are type-checked together; a module analyzed alone treats what it can't see as its
  only input), and say in task 3.1 whether the one-module function stays public.
- **Fix applied:** Added a requirement to `source-analysis-pipeline`; `analyze_prepared_module` stays as an analysis of one file (task 3.1).
- **Verification:** The added requirement states that a workspace's or a library's files are checked as one unit and what a module analyzed alone sees, and task 3.1 keeps `analyze_prepared_module`. It doesn't contradict "Core type analysis operates on caller-prepared lowered modules", which stays as it is. The scenario "An error in one file" matches the base build, where a syntax error in one file leaves the type errors of the others reported. What the one-module case reports at a site that needs the type is RF8.

### ✅ Verified - RF7 The proposal understates where a function's result is lost today, and the scenarios miss those places
- **Severity:** Low
- **Confidence:** High
- **Evidence:** The table and design's Context say a call is rejected "above" the function. A value's
  initializer and a record or union default never see the result, wherever the function is, because both are
  checked before any function body: `let f() = { 2 }  let v = { f() + 1 }` gives "Add cannot be applied to
  types T0 and int", and `type R = { a: int = { f() } }` gives "expects int, found T0" with `f` above or below.
  "A function above its declaration" tests only a value above the function. Names reached through an import
  alias (`q.red`, `q.f()`, `<q.Title/>`) and a function-typed value used as a tag (`<h x=1 />`) are also
  reads, and neither decision 1 nor the test list in task 2.1 mentions them.
- **Recommendation:** Add the value-below-function and the default cases to the scenario (or to task 5.1), and
  alias-qualified names and function-value tags to decision 1's definition of "reads" and to task 2.1's tests.
- **Fix applied:** The table and Context say it; scenarios "A value and a default below a function" and "Behind an import alias"; decision 1 and task 2.1 name aliases and function-value tags.
- **Verification:** The table row, design's Context, the scenarios "A value and a default below a function" and "Behind an import alias", decision 1 and task 2.1 cover it. Reproduced on the base build: `let v = { f() + 1 }` and the default `{ f() }` below `let f() = { 2 }` are rejected with `T0`; `q.red`, `q.size()`, `<q.Title/>` and a function value used as a tag all parse and check in a workspace, so the scenarios can be written as given.

## New Findings Discovered During 2026-12-26 06:33 Verification

### ✅ Verified - RF8 A module analyzed alone would report a peer's untyped value as an internal error
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** The `source-analysis-pipeline` delta (added for RF6) says that in an analysis of one prepared
  module, a peer's declaration without a type "SHALL have an unknown type there". Design decision 5 and task
  3.4 turn the check behind `implicit-case-without-type` and `unit-literal-without-type` into an internal error,
  raised when no file of the analysis has an error, on the ground that unknown then means "already reported".
  In the one-module case that ground doesn't hold: `fill={red}` or `{u > 1s}`, with `red` or `u` untyped in a
  peer, has an unknown type and no error anywhere, so the author-facing result is an internal error about a
  gap in the checker. The `implicit-union-cases` delta still says such a value "SHALL be reported there",
  without saying as what. After task 3.1 no caller in `nx-program` should take this path (`finalize_module_artifact`,
  `artifacts.rs:3545`, is its only caller outside `nx-types` today), so it reaches only tests and outside users
  of the public function.
- **Recommendation:** Say in decision 5 (one sentence) what this case reports: either the internal error is
  meant there too, because a module with workspace peers is never analyzed alone by the product, or the check
  keeps an author-facing message when the unknown value comes from a peer that wasn't analyzed. The first is
  enough; then add a test in task 3.1 that fixes it.
- **Fix applied:** The two diagnostics stay as they are for that path, instead of becoming an internal error: design decision 5 and task 3.4.
- **Verification:** Design decision 5, task 3.4, the `source-analysis-pipeline` delta and the code agree. `check.rs:543-595`
  keeps both diagnostics with their author-facing text and runs them when no module of the analysis has an error;
  `analyze_prepared_module` (`check.rs:195`) is an analysis of one module with an empty table, so a peer's untyped
  declaration is `Type::Error` there. Run with a scratch program that analyzes `main.nx` alone against a peer with
  `export let size = 12`, `export let d = 3` and `export let f() = { 1 }`: `width={size}` and `width={f()}` at a union with
  an implicit case each give one `implicit-case-without-type` ("add a type annotation where it is declared", "add a
  result type to the function"), `{d > 1s}` gives one `unit-literal-without-type`, a peer's annotated value gives
  nothing, and `let s: string = {size}` is silent. No test in the repository runs this path; that is RF12.

## Where it could be simpler
- **Order of diagnostics.** Design's Risks promises to put diagnostics "back in today's order within a file".
  Today's order is the checker's pass order (values, defaults, then bodies), which the change removes.
  Sorting by position, then code, is simpler, gives the same independence from the graph, and needs only test updates.
- **The safety net.** Once unknown means "already reported", `implicit-case-without-type` and
  `unit-literal-without-type` beside a value can only fire on a checker bug, and they are gated on "no file of
  the analysis has an error". An internal-error diagnostic (as `contextual-name-origin-missing` is,
  `check.rs:312`) says that more honestly than a message asking the author for an annotation.
- **Overlap with `nominal-type-identity`.** "A type from a library is the type the library means" restates, for
  written types, "A contract resolves in the namespace of the module that wrote it", whose last scenario
  already covers a library function's return type. The element-call bug (task 4.2) and the inherited
  property could be scenarios added to that requirement; `type-inference` then needs only the inferred half.

## Questions
- Should the IR of an unannotated declaration carry its inferred type (RF2)? I recommend not.
- A library declaration dropped from the interface today (`export let chained = {other}`) becomes visible to
  importers. With two wildcard imports that both export the name, that is a new ambiguity. Is a line under
  BREAKING enough?

## Summary
- The proposal is sound and its account of today's behavior is accurate; the design can be built on the
  checker as it is. Seven findings: one High (generated TypeScript names types by spelling, RF1), four Medium
  (IR equality in task 5.3, lazy value cycles, the wider division change, bodies on a cycle), two Low.
- None reopens the rule that a function on a cycle needs a result type.

## Verification 2026-12-26
- RF1–RF7 verified against the text of the change, the main specs and the code at `HEAD`, with probes on
  the base build (no implementation exists yet). One new Low finding, RF8.
- `openspec validate infer-types-across-declarations --strict` passes.

## Implementation Review 2026-12-26

**Reviewed code:** `git diff 88cd1319..HEAD`: `crates/nx-types/src/{order,inferred,check,infer,ty}.rs`,
`crates/nx-hir/src/{scope,prepared}.rs`, `crates/nx-program/src/{artifacts,schema}.rs`,
`crates/nx-codegen/src/emit.rs`, `crates/nx-language-service/src/suggestions.rs`, the new tests, the two doc
pages and `specs/future.md`  
**How:** about 60 probe programs under `/tmp/review`, each run on the build before the change and on this one:
single files with `nxlang run`, workspaces and libraries through the API (diagnostics, generated TypeScript, IR text
and the value of `root()`), with generated TypeScript type-checked by `tsc --strict` and generated JavaScript run in
Node. `cargo test -p nx-types --lib order::` (9 pass) and `cargo test -p nx-api --test codegen_parity inferred_types`
(21 pass) were run; the whole suite was not.

### ✅ Verified - RF9 Generated JavaScript and TypeScript fail when a value reads a value declared below it, which the change now documents as working
- **Severity:** Medium
- **Confidence:** High
- **Kind:** A gap in the new behavior. The emitter did this before for annotated values; the change makes reading
  a later value the documented way to write NX, and its own doc example is such a program.
- **Evidence:** The example added to `sites/website/src/content/docs/reference/syntax/types.md:34`:
  ```nx
  type Card = { width: int  title: string }
  let card = <Card width={size} title={heading()} />
  let size = 12
  let heading() = { "Size " + size }
  let root() = { card.title }
  ```
  `nxlang run` gives `Size 12`. `nxlang codegen --target javascript` emits `export const card = ({ $type: "Card",
  width: size, title: heading() });` above `export const size = 12;`, and importing the module throws
  `ReferenceError: Cannot access 'size' before initialization`. The TypeScript target fails `tsc` with TS2448
  ("Block-scoped variable 'size' used before its declaration"). Across files it is the same: `main.nx` with
  `export let a = { b + 1 }` and `export let c = 1`, `b.nx` with `export let b = { c + 1 }`, each importing the other:
  the IR runtime gives 3, the generated `m0_b.js` throws at `export const b = (m1_c + 1);`. On the base build the
  first program is rejected (`found T1`), and with `size: int` and `heading(): string` written it emits the same
  failing JavaScript, so the emitter is unchanged; what changed is that such programs are now accepted without
  annotations and shown in the docs. No test catches it: the `inferred-types` corpus program is skipped by
  `generated_javascript_agrees_with_the_recorded_results` because it uses a match on a literal and a call of a
  function value, which the source emitter doesn't support.
- **Recommendation:** Emit top-level values so that order doesn't matter, as was done for values that read the
  environment (`const tv = () => (…)`, or values sorted by what they read within a module plus lazy reads across
  modules that import each other). Add a corpus program that the JavaScript test can emit, with a value read above
  its declaration and across two files that import each other. If this is left for later, say so in
  `specs/future.md` and on the types page, and don't show a forward read of a value in the example.
- **Fix applied:** A generated module emits what a value reads before the value (`crates/nx-codegen/src/load_order.rs`), and in files that import each other a value that reads the other file is generated as the existing value thunk. Two requirements, design decision 6 and task 4.5 say it; `a_generated_value_can_read_what_is_declared_below_it` and `generated_files_that_import_each_other_load_in_either_order` run the JavaScript, as files and as one module, and type-check the TypeScript.
- **Verification:** The reported programs work. The types-page example gives `Size 12` from generated JavaScript as
  files and as one program module, and its TypeScript passes `tsc --strict`; the two-file program gives 3 whichever
  file loads first. About 30 more programs were run the same way against the IR runtime: reads through functions,
  record, component, external-component and environment defaults, constant unions and `provide` targets declared
  below the reader, the entry module's `provide env with`, an alias import, `@nx/design` and `@nx/color`, a
  three-file import cycle, a cycle entered from a file outside it, defaults that read a thunk, chains of 3,000
  values and of 1,500 functions. All agree, and no library module gained a thunk. The move itself breaks one kind of
  program that loaded before; that is RF13.

### ✅ Verified - RF10 A value named like the raw element another value wraps is reported as a cycle
- **Severity:** Medium
- **Confidence:** High
- **Kind:** Regression: the programs ran before.
- **Evidence:**
  ```nx
  let footer = { siteFooter }
  let siteFooter = <footer><p>x</p></footer>
  let root() = { footer }
  ```
  Base: prints the element. New: "`footer` reads itself through `siteFooter`, so it has no value to take a type
  from". Nothing reads itself: `<footer>` is the raw element, since the value `footer` is no function. The same with
  `let footer = { if true { siteFooter } else { <div /> } }`. The cause is `may_produce_function`
  (`crates/nx-types/src/order.rs:247-300`): an identifier, a member read or a call falls to `_ => true`, so the tag
  `footer` in `siteFooter` counts as a call of the value `footer`, and the edge closes a cycle. `let footer =
  <footer />` is handled (the unit test has it); one step of indirection is not. `let section = { layout.part }`
  with `let layout = <Layout part=<section /> />` goes the same way (run: base prints `<section />`).
- **Recommendation:** Cheap: where the source is a name that reaches an untyped value, judge that value
  (`may_be_function(node, visiting)`) instead of answering `true`; `visiting` already ends the walk. Complete: keep
  tag-to-value reads apart from the others, and when a group is a cycle only through them, infer it in the order of
  the other reads and report the cycle only if the tag's value turns out to be a function. Add the two programs
  above to the `order.rs` tests.
- **Fix applied:** The complete fix, which replaces the heuristic (`may_be_function` and what it called are gone): a tag that names a value counts for the order but not for a cycle; if a value on such a circle turns out to be a function, the cycle is reported after its component is inferred, and the component's types are withdrawn. Design decision 1; `a_tag_that_names_a_value_closes_a_cycle_when_it_is_called`.
- **Verification:** The three reported programs print their element again, across files too, and `let footer = { make }`
  with `let make() = <footer />` is reported as the cycle it is. A cycle across two files is reported once, at the
  declaration that sorts first by file and position, whatever the files are called; a component with an undefined
  name or a sure cycle beside the tag reports each once. `cargo test -p nx-types --lib order::` passes (10). What
  the new order still gets wrong, a tag that does call a function value inside such a circle, is RF14.

### ✅ Verified - RF11 A function value whose result has an error shows `<error>` in a message
- **Severity:** Low
- **Confidence:** High
- **Kind:** A gap against "A diagnostic SHALL NOT show a placeholder in place of a type". Base showed `T0` here.
- **Evidence:** `a.nx`: `export let f() = { nope2 }`; `main.nx`: `let fv: string = { f }` gives, besides the undefined
  name, "Initializer for value 'fv' expects string, found <function />: <error>". With `let inc(x: int) = { inc2(x) }`
  and `inc2` calling `inc`, `export let h = { inc }` and `export let hs = { inc inc2 }`, another file's
  `let s: string = { h }` gives "found <function x:int />: <error>" and `{ hs }` gives "(<function x:int />:
  <error>)+". `check.rs:353` keeps a type out of the table only when the whole type is the error, so `h` is published
  with an error inside it, and `Type::Error` prints as `<error>` (`ty.rs:1307`).
- **Recommendation:** Treat a type that contains the error type as unknown where it is recorded (`check.rs:353`) and
  where a function without a result is bound (`bind_inferred_name`), so that readers are silent, as they are for
  `<h x=1 />`. A helper such as `Type::contains_error` next to `mentions_never` would do.
- **Fix applied:** A type with the error type anywhere in it is not published (`Type::contains_error`), so readers of `h` and `hs` are silent. A function read directly keeps its signature, so its arguments are still checked, and a message shows it without the result.
- **Verification:** With the reported files, `{ h }` and `{ hs }` at a `string` are silent, `{ f }` and `{ inc }` give
  "found <function />" and "found <function x:int />", `inc("x")` is still checked, and no message of the run
  holds `<error>` or a `T0`.

### ✅ Verified - RF12 Nothing tests a module analyzed alone beside a peer with untyped declarations
- **Severity:** Low
- **Confidence:** High
- **Evidence:** RF8 settled what this path reports, and the code does it (see RF8's verification), but the only
  callers of `analyze_prepared_module` are `analyze_str` and `check_str`, which have no peers. A later change to the
  gate on `has_errors` (`check.rs:543`) or to how a missing table entry is bound could turn these two diagnostics
  off, or on for every file, without a failing test.
- **Recommendation:** One test in `crates/nx-types`, built like `order.rs`'s `order` helper: a module with a peer
  bound by name, analyzed with `analyze_prepared_module`, asserting `implicit-case-without-type` for `width={size}`,
  `unit-literal-without-type` for `{d > 1s}`, and nothing for an annotated peer value.
- **Fix applied:** `a_module_analyzed_alone_asks_for_the_types_its_peers_leave_out` in `crates/nx-types/src/check.rs`.
- **Verification:** The test is there, runs `analyze_prepared_module` with a peer bound by name, asserts both codes, the
  annotated peer value and the case where an error of the module's own hides them, and passes.

### Probed and found right
- **Order and files.** A chain through values and functions declared in reverse; every expression kind as the
  reader of a value declared below it (`for … key`, `provide`, `with`, ranges, unary, concat, `if`, literal match,
  call, element call, content, `??`, sequences): all typed, none silent. Three libraries in a chain and a workspace
  file between them. Files that import each other, with a type declared in the reading file and inferred in the other.
- **Types the reading file can't name, with a type of the same name declared there.** Field reads, `?.`, `??`,
  matches with narrowing and exhaustiveness, wrong case names, `with` (bare case names, plain values at an implicit
  case, suffixed numbers), `for` with the item type's key, ranges, generic records and their arguments (also a
  record that refers to itself), `T.Property`, `T.Update`, `Counter.State`, an emitted action, a union with an
  abstract base, function values called as tags and bound to function-typed properties, element functions with
  content, units and implicit cases through a library alias, a standard-library `Color` in a file that doesn't
  import `@nx/color`. Values evaluated on the IR runtime were right in each.
- **Libraries.** Two libraries and the workspace each with a `Color`; a private and an internal value (not
  visible); a function value passed through two libraries; `{u + 50%}` rejected as for an annotated `Duration`.
- **Cycles.** Self-read, two and three members, through a parameter default, through a function value, across
  files (one error, in the file that sorts first), two groups in one file, a reader of a cycle (silent), an
  undefined name on a cycle (both reported), `let a: int = …` breaking a cycle. A function named like the tag in its
  body (`let button(label: string) = <button>…`) is reported as calling itself; the base build also reads that
  tag as a call, so it is right.
- **Generated TypeScript.** Types from files that aren't imported come in under an alias (`m1_Opt`,
  `m1_Pair<string, number>`, `m1_Tree<number>`, `Extract<m1_Shape, …>` for a case, `m1_Row_Update`,
  `m1_Counter_State`) and `tsc --strict` passes apart from RF9 and the older problems below.
- **Other tools.** `nxlang typegen` on a library directory with untyped exports; the schema code reads inferred
  results by origin (`schema.rs:897-930`).
- **Documentation.** The examples on the types and functions pages check and run on the IR runtime (but see RF9);
  no page still asks for annotations on exports.

### Seen, and there before the change
- Generated TypeScript names a raw element's type by its tag (`root(): r`, `span`), types a function value as
  `(args: {…}) => …` and assigns the plain function to it, and gives `readonly never[]` for an omitted optional
  field of the record's own type. Each fails `tsc` on the base build too, with every type written.
- Messages spell some types with their module (`Record 'types.nx:Opt.Update' has no field`, `found main.nx:T` for a
  type of the file itself), and `unknown-unit` says `float64` where the alias is `Duration`.
- Two workspace files that export the same name: the first import wins, with no ambiguity error.
- After `let e = {}` is reported, `let s: string = { e }` is reported too ("found {}").

### Summary
- The checker side holds up: no wrong type, lost type, panic or order dependence was found in about 60 probes, and
  the lookups by origin held in every construct tried, also beside same-named types.
- Four findings: RF9 (Medium; generated JavaScript and TypeScript break on the forward reads the change
  documents), RF10 (Medium; a false cycle from the tag heuristic, a regression), RF11 and RF12 (Low).
- RF8 is verified. Task 8.1 stays open until RF9 and RF10 are fixed or deferred on purpose.

## New Findings Discovered During 2026-12-26 08:01 Verification

### ✅ Verified - RF13 The new load order moves a value above one it only names, so generated modules that loaded before now throw
- **Severity:** Medium
- **Confidence:** High
- **Kind:** Regression from the RF9 fix. Every type is written, so the base build accepts the program too.
- **Evidence:**
  ```nx
  type Menu = { count: int  pick: <function i:int />: int }
  let menu = <Menu count=2 pick={select} />
  let select(i: int): int = { total + i }
  let total: int = { menu.count + 1 }
  let root() = { total }
  ```
  The IR runtime gives 3 on both builds. Generated JavaScript from the base build keeps source order and gives 3.
  This build emits `export const total = (menu["count"] + 1);` above `export const menu = …`, and loading the module
  throws `ReferenceError: Cannot access 'menu' before initialization`, as files and as one program module; `tsc`
  gives TS2448. The same with a call that never runs: `let a: int = { if true { 1 } else { f() } }`,
  `let f(): int = { b }`, `let b: int = { a + 1 }` (base JavaScript: 3; now `export const b = (a + 1);` comes first
  and throws). `declaration_reads` lists every function a value names, also one it passes on without calling, and
  `place_after_reads` (`crates/nx-codegen/src/load_order.rs:39`) walks through it: `menu` → `select` → `total` →
  `menu`. The walk drops the last step because `menu` is already on it, and places `total` first. A value that holds
  a handler or a template function and is read by what that function reads is ordinary NX.
- **Recommendation:** When the walk meets a value that is still on it, the reads make a circle that no order can
  satisfy from names alone. Generate the values on such a circle as value thunks, as is done for files that import
  each other, or at least leave them in source order as before. Add both programs to
  `a_generated_value_can_read_what_is_declared_below_it`, and say in the "Generated values are ready when they are
  read" requirement what happens there.
- **Fix applied:** Values on a circle of reads are generated as value thunks (`values_without_load_order` in `crates/nx-codegen/src/load_order.rs`). Both programs are in `a_generated_value_that_names_a_function_reading_it_back_is_computed_when_it_is_read`, run as files and as one module and type-checked; the requirement and design decision 6 say it.
- **Verification:** Both programs give 3 as files (each module loaded first) and as one program module, like the IR runtime; `total` and `menu` are `nxValueThunk`s and `after` a constant placed below them. Also right against the IR runtime: a constant declared above the circle that calls into it at load, a circle that reads constants declared below it, a circle in an imported file read by alias and at load from the importer, a circle across two files that import each other with a third importing both, a three-file import cycle, a circle value read by a component default, an `environment` default and a main-module `provide`, a circle value that reads the environment, a value that reads itself in a branch not taken, and a doubling chain of 40 values on a circle (no blow-up: the thunk keeps its result). A constant can't meet an unset thunk: whatever it reaches that is still on the walk reaches it back, so it is on the circle and a thunk itself. A 300-value circle costs 0.3 µs a call of `root` against 0.05 µs before. The three `codegen_parity` load-order tests pass.

### ✅ Verified - RF14 A tag that calls a function value is typed, and run, as an element when its circle is closed by another tag
- **Severity:** Low
- **Confidence:** High
- **Kind:** A gap in the RF10 fix. The base build decides by position too, so nothing that worked is broken, but the
  change says position doesn't matter.
- **Evidence:**
  ```nx
  let a = <f />
  let f = { helper }
  let helper() = { size(<footer />) }
  let size(e: object): int = { 42 }
  let footer = { a }
  let root() = { a }
  ```
  `root()` gives `{ "$type": "f" }` on the IR runtime and in generated JavaScript, generated TypeScript says
  `root(): f`, and `let s: string = { a }` says "found f". With `let a = <f />` moved to the line above `root`, the
  result is 42 and the message says "found int". Nothing is reported in either order. The four declarations are one
  `Component` because of the tags `<f />` and `<footer />`; inside it only the sure reads give the order, so `a` is
  inferred before `f` and its tag is taken for an element. Afterwards `tag_cycle` follows `<f />`, since `f` is a
  function now, finds no cycle, since `footer` isn't one, and `check_modules` (`crates/nx-types/src/check.rs:370`)
  keeps the types as they are. It takes two such tags in one circle, so it is rare.
- **Recommendation:** After a component with no cycle is inferred, if a tag in it names a value that turned out to
  be a function and its reader was inferred first, infer the component again with those reads counted as sure
  (they can't close a cycle, `tag_cycle` has just said so), until none is left; each round fixes at least one tag.
  Add the program to `a_tag_that_names_a_value_closes_a_cycle_when_it_is_called` in both orders.
- **Fix applied:** When a tag was inferred before a value that turned out to be a function, all types are inferred again from the start with that value known to be one, until none is found (`Order::missed_functions`, the loop in `check_modules`). A real cycle then comes out as any other, which replaces `tag_cycle` and the withdrawn types. The program is in the `order.rs` test in both orders.
- **Verification:** The program reports "found int" in all 720 orders of its six declarations (the base build gives four different results), and the same split over two files in either file-name order and behind an import alias. Without `s` all 120 orders give 43 for `a + 1`. A program that needs three rounds (`footer = { twice(<a n=1 />) }` beside the first circle) gives 5 in all 120 orders, and with two unrelated errors added reports exactly those two in every order, so nothing of a discarded round is left. A circle that a called tag really closes (`a = <f />`, `f = { h }`, `h() = { a }`) is reported once in all 24 orders, from its first declaration. The loop ends: a value is only missed when it has a type, so it is on no cycle, and once it is in `functions` the tag's read is sure and puts it before the reader; each round therefore adds a value. The 12 `order::`, `graph::` and analyzed-alone tests pass.

### ✅ Verified - RF15 Finding the order allocates three tables of every declaration's size for each component
- **Severity:** Low
- **Confidence:** Medium
- **Kind:** Cost that grows with the square of the number of declarations without a type; from the RF10 fix.
- **Evidence:** `Order::components` (`crates/nx-types/src/order.rs:67`) calls `Graph::components` once for each
  component, and that function starts with `vec![UNSEEN; self.nodes.len()]` and two more tables of that length. With
  one file of independent `let vN = { N + 1 }`, `validate_workspace` (release build, median of 3) takes 0.51 s on
  the base build and 0.68 s on this one at 20,000 values, and 1.27 s against 1.77 s at 40,000: the extra time triples
  when the count doubles. `tag_cycle` is also one search for each member of a component (a circle of 8,000 values
  closed by one tag: 0.14 s on base, 0.95 s now), which only a contrived program reaches.
- **Recommendation:** Give the inner call tables of the component's own size (index the members locally), or reuse
  one set of tables across calls and reset only the entries of the component.
- **Fix applied:** The groups within a component are found in a graph of the component alone, by a shared `connected_groups` (`crates/nx-types/src/graph.rs`), and `tag_cycle` is gone.
- **Verification:** `validate_workspace`, release builds, median of 3, base against this build, run twice: 20,000 independent values 0.73–0.79 s against 0.64–0.70 s; 40,000: 1.21–1.40 s against 1.27–1.29 s; the 8,000-value circle closed by a tag 0.11–0.12 s against 0.13–0.15 s (was 0.95 s). The 20,000 values with a three-round circle added: 0.54–0.61 s against 0.61–0.63 s, so the extra rounds cost little.

## Verification 2026-12-26 08:01
- RF9–RF12 verified at `d56be66` with the CLI and API builds of that commit against the build before the change:
  about 55 programs under `/tmp/rv2`, generated JavaScript run in Node with each module loaded first and as one
  program module, generated TypeScript under `tsc --strict`, results compared with the IR runtime. Tests run:
  `cargo test -p nx-types --lib -- order:: a_module_analyzed_alone` (11 pass) and the two new `codegen_parity`
  tests (2 pass); the whole suite was not run, and `openspec validate` was not (no `openspec` in this container).
- Three new findings: RF13 (Medium, a regression in generated code from the RF9 fix), RF14 and RF15 (Low).
  Task 8.1 stays open for RF13.
- Seen and not filed: a chain of 2,000 values that alternates between two files importing each other
  overflows the JavaScript stack when read, since each thunk calls the next (1,000 work; the IR runtime has no such
  limit). Only the first cycle of a component is reported, the next after it is fixed. Generated TypeScript for a
  component with a prop default fails `tsc` (TS2322), on the base build as well.

## Verification 2026-12-26 08:13
- RF13–RF15 verified at `4a9f3ff` (`git diff d56be66..HEAD`) with the CLI and API builds of that commit against the
  build before the change. About 25 new programs under `/tmp/rv3` and the programs of the last round again:
  generated JavaScript run in Node with each module loaded first and as one program module, results compared with
  the IR runtime; declaration orders permuted for the inference loop. No generated program was found that the IR
  runtime evaluates and that throws or gives another result because of load order. Tests run from the built test
  binaries: 12 in `nx-types` (`order::`, `graph::`, analyzed alone) and 3 in `codegen_parity`; the whole suite was
  not run, and `openspec validate` was not (no `openspec` in this container).
- No new findings. Task 8.1 no longer waits on a finding.
- Seen and not filed: generated JavaScript refuses a tag that calls a function-typed value ("not supported by
  executable source codegen yet"), on the base build as well, so the RF14 programs run on the IR runtime only.
  Generated TypeScript for a record field of a function type fails `tsc` (TS2322), on the base build as well.

## Review of what came after the implementation review, 2026-12-27

By Fable, in two parts:

- `fafe74f` (main's #122 merged in), `2785b69` and `e5fd2b8` (package tests that relied on what is now an
  error): no findings.
- `44289c9` (main's #125, property spreads, merged in) and `0406da7` (a spread of a value or function without
  a type): the conflict resolution lost nothing of either side; two findings.

### ✅ Verified - RF16 Generated TypeScript fails `tsc` where a value computed at each read is tested, then read
- **Severity**: Medium
- **Evidence**: `<Box ...look />` with `look: Look?` in a file that imports `main.nx` back emits
  `nxExists(look()) ? … look()["padding"]`. TypeScript does not narrow the result of a call. A written
  `if look? { look.padding }` and a tested field, `theme.look`, fail the same way. On main it happens only for
  values that read the environment, since only those were computed at each read.
- **Fix**: The emitter types the read as what the test found. The spread rewrite reads an optional operand as
  the record it holds, so its type says so. Test:
  `a_generated_value_computed_at_each_read_type_checks_once_tested`. It also showed that a JavaScript program
  module that declares a `T?` imported the runtime's type `NxEmpty`, on main too; that is fixed.
- **Reopened in part**: Two more forms failed. An arm of a match on such a value emitted
  `const shape() = …`, since the arm declares the value again with the case's type. A tested field of an
  update record, `if held.padding? { held.padding }`, was not typed as tested, since only a field written with
  `?` counted as one that may be missing.
- **Fix of those**: The arm declares a function that returns the matched value, so its reads stay calls. A match
  on another file's value under an import alias, `other.shape`, gets the same declaration. Every field of an
  update record counts as one that may be missing. The same test covers them.
- **A side effect of that fix (Low), fixed too**: An arm that reads the value in another environment,
  `circle => provide env.flag=false { shape }`, got the matched value in TypeScript, where JavaScript and the IR
  compute it again. The arm's function now is the value's own, typed as the case that matched. Test:
  `an_arm_reads_a_value_computed_at_each_read_again`.

### ✅ Verified - RF17 Completion after `...` leaves out values that can now be spread
- **Severity**: Low
- **Evidence**: `crates/nx-language-service/src/spread.rs` offered an unannotated value only in its own file,
  and to a top-level value only when declared above it.
- **Fix**: It offers every value whose type is a record, except in the value itself. Tests:
  `completion_offers_values_without_a_type`, `a_spread_of_another_modules_value_is_shown_as_written`.

### ✅ Verified - RF18 Completion after `...` offers values that read the one being written
- **Severity**: Low
- **Evidence**: Found while verifying RF17. In `let button = <Pressable.Props.Update ...| />`, a value that
  reads `button`, directly or through a function, was offered, and picking it is an `inferred-type-cycle`. A
  value with a written type was offered in itself.
- **Fix**: `readers` in `spread.rs` finds every value that is or reads the value or function around the cursor,
  and completion leaves those out. Test: `completion_offers_values_without_a_type`.
- **Reopened in part**: The first fix missed readers while the element is not closed, since the file does not
  parse then and the analysis lists no names for it. It also walked the reads again for each candidate, 3.9 s for
  a chain of 800 values in a debug build. The names now come from the lowered source, the name of a declaration
  that does not parse from the text, and one walk answers for all candidates. The same test covers the unclosed
  forms.
- **Reopened in part once more**: In a type's field default, the `let` above the type was taken as the one being
  written, so its readers were left out. While the element is not closed, a reader in another file that imports
  this one was still offered. The text's nearest declaration now has to be a `let`, and an unbound use of its name
  in another file counts too, except through an import alias. Checking that found the same for an unclosed root
  element below a `let`; the text's nearest declaration can now be the root element too (checked by the test, not by another review
  round). Test:
  `completion_in_an_unfinished_file_leaves_out_only_the_readers`.

### ✅ Verified - RF19 Completion shows the module in the type of another file's untyped value
- **Severity**: Low
- **Evidence**: Found while verifying RF17. The detail read `tenant/ui.nx:Box.Props`, where hover says
  `Box.Props`.
- **Fix**: The detail is written as hover writes it. Test:
  `a_spread_of_another_modules_value_is_shown_as_written`.
