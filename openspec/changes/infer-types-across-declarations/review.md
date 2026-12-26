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

### 🟡 Fixed - RF1 Generated TypeScript spells an inferred type by its name in the current module, so the types this change starts to carry across files come out undeclared or wrong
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

### 🟡 Fixed - RF2 Task 5.3 can't be met: the IR of an unannotated program is not the IR of the annotated one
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

### 🟡 Fixed - RF3 A cycle of values that never evaluates in a loop runs today and becomes an error with no fix offered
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

### 🟡 Fixed - RF4 The silent change of a division is wider than the proposal says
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

### 🟡 Fixed - RF5 Whether the bodies on a cycle are still checked is not said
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

### 🟡 Fixed - RF6 Analyzing files together changes a contract that `source-analysis-pipeline` states, and no delta covers it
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

### 🟡 Fixed - RF7 The proposal understates where a function's result is lost today, and the scenarios miss those places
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
