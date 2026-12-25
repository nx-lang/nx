# Review: add-unit-literals (spec, before implementation)

Reviewed 2026-12-25 at 5ca42939. Scope: proposal.md, design.md, tasks.md and the eight spec deltas,
read against `openspec/specs/` and the code named below. Nothing was built or run; `openspec
validate` is not installed in this container, so strict validation was not checked. The settled
points (suffixes exist, union cases opt in with a clause, plain values at a union come later) are
not reopened.

Checked and found sound: no tracked `.nx` file (279) has a digit glued to a letter or `%` in code,
so the new token and the units on std aliases break no existing source; `1.0e100`-style literals
keep lexing; a numeric suffixed literal survives to schema defaults, value suggestions and the
visualizer reader as a plain `Expr::Literal` after the rewrite; interface metadata is already
planned in task 1.3 (`InterfaceItemKind::TypeAlias` and `InterfaceUnionCase` hold no units today,
`crates/nx-hir/src/prepared.rs:101,146`).

All 14 findings were addressed in the artifacts on 2026-12-25, and each fix was verified against the
artifacts on 2026-12-25 (see "Verification of RF1–RF14" below).

## Findings

### ✅ Verified - RF1: A union-case literal has nothing to be rewritten into
- Severity: High. Confidence: High.
- Claim: design.md:124-126 says the rewrite "puts a plain literal or a case record in the module,
  as it does for ... bare names", and proposal.md:61-64 lists no change to `nx-codegen`.
- Evidence:
  - A bare name is rewritten to `Expr::ResolvedUnionCase`, which has no fields
    (`crates/nx-hir/src/ast/expr.rs:286-292`), and the IR builder builds it with
    `properties: Vec::new()` (`crates/nx-codegen/src/builder.rs:1598-1625`). The checker only
    records a bare name for a fieldless case (`crates/nx-types/src/infer.rs:6860-6889`).
  - The two forms that do carry fields resolve their type by a name visible in the using module:
    `Expr::Element` by its tag, and `Expr::RecordLiteral`, whose `declared_in` origin accepts only
    `Item::Record` (`builder.rs:2408-2449`, `builder.rs:4162-4176`). The hex color literal had to
    add a hidden `$nxColor` import for this reason (`crates/nx-hir/src/lower.rs:1597-1640`).
  - So "No import is needed" (unit-literals/spec.md:39-41) cannot hold with today's nodes.
- Fix: say in design decision 8 that the rewrite needs a new HIR shape: `ResolvedUnionCase` with
  properties (or a sibling node) addressed by origin, plus one new literal expression for the
  payload with a recorded type, as `apply_range_constructions` does. Add `nx-codegen` (builder) to
  Impact, and a task for every consumer that matches these nodes: `nx-hir/src/scope.rs:567`,
  `nx-hir/src/components.rs:1530-1540`, `nx-program/src/schema.rs:1229`,
  `nx-program/src/program_visualizers.rs:519`, `nx-language-service/src/{suggestions,source_tree,hover}.rs`.
  The IR format and runtimes can still stay unchanged; add a test that `12px` and
  `<Length.px value=12 />` give equal IR when `Length` is not imported.

### ✅ Verified - RF2: "Through `if`, match and `??`" is new machinery the artifacts do not design
- Severity: High. Confidence: High.
- Claim: unit-literals/spec.md:34-36 and the "A branch" scenario (47-49); tasks.md:11.
- Evidence: the checker infers bottom-up. An `if` joins its branch types with `common_supertype`
  and records lifts and widenings before any site is known (`infer.rs:993-1036`). The site is only
  applied afterwards in `check_typed_binding_for` (`infer.rs:7112-7176`), and `convert_literals`
  walks only `Literal`, `BinaryOp`/`UnaryOp`, `Range` and `Array` (`infer.rs:7280-7386`). Today
  neither an integer literal nor a bare name is resolved through a branch; `{if c {1} else {2}}` at
  a float site works by widening, which a suffixed literal has no equivalent of.
- Missing rules an implementer will hit:
  - what a pending suffixed literal is in a join (`if c { 50% } else { w }`, both branches pending,
    a branch missing its `else`), and that lifts and widenings are redone after resolution;
  - which positions are transparent. The spec lists list items, `if`, match and `??`. It does not
    say for `for` bodies (`columns={for c in cols { 1fr }}`), parentheses, block results, function
    bodies under a declared return type, or range operands (`{0s..1.5s}` at `Range T=Duration`),
    which `convert_literals` already walks for integers.
- Fix: add a design decision: a suffixed literal infers as a pending type (like
  `Type::ContextualName`), a join of pending and typed is the typed side, and the site walk
  descends through a named list of expression forms and then recomputes the join. Put the full
  list of transparent positions in the requirement, with a scenario for `for` and for a range.

### ✅ Verified - RF3: Where units live on a type is not designed, and the type is structural
- Severity: Medium. Confidence: High.
- Claim: design.md:82-83 and unit-literals/spec.md:117; tasks.md:9.
- Evidence:
  - `Type` derives `PartialEq, Eq, Hash` (`crates/nx-types/src/ty.rs:208`). An alias leaves no
    trace: `type Spacing = float64 units { px }` with no constraint resolves to
    `Type::Primitive(Float64)`, a `Copy` enum matched or built at 92 places, and
    `Type::constrained` collapses to it (`ty.rs:759-772`).
  - Units cannot stay on the site's type reference only: call arguments are checked against the
    parameter types inside `Type::Function` (`infer.rs:3544-3554`), and an operand's units are
    read from an inferred type that has first been through `.unconstrained()`
    (`infer.rs:3183-3184`) and must be a `Type::Primitive` (`infer.rs:3367`).
- Missing rules: which units a value has after a join of two equal types with different units
  (`if c { spacing } else { duration }`), after `??`, after widening (`Hue` is `float32`), through
  a type argument (`T=Duration`), and in an inferred `let`.
- Fix: decide the representation in the design (units as a field ignored by hand-written
  `Eq`/`Hash`, kept by `unconstrained()`), and add to the requirement: units survive occurrence,
  `??`, type arguments and unannotated bindings; a join keeps units only when both sides have the
  same ones; an operator result has none (today only design.md:98-99 says so).

### ✅ Verified - RF4: `a + 1s + 50ms` is an error, and the fix the design offers does not work
- Severity: Medium. Confidence: High.
- Claim: design.md:98-99: the result "has the base type, so `a + 1s + 50ms` is reported at `50ms`;
  parentheses or a plain number fix it".
- Evidence: under unit-literals/spec.md:161-165 a suffix reads the other operand's type. In
  `a + (1s + 50ms)` both operands of the inner `+` are suffixed literals and neither has a type,
  so it is still an error. No arrangement of two unit literals with `a` type-checks.
- Fix: let `+` and `-` keep the units of a unit-typed operand for the purpose of resolving
  literals (the value's type is still the base), or resolve every suffixed leaf of an additive
  chain against the units of any typed leaf. Add the chain as a scenario. Otherwise correct the
  design text and add a scenario that states the error.

### ✅ Verified - RF5: `%` beside `+`, `-` and comparisons undoes decision 4
- Severity: Medium. Confidence: High.
- Claim: unit-literals/spec.md:161-162: `n%` is the fraction as an operand "whatever units the
  other operand's type declares"; design.md:89-90 says `fontSize=50%` must be an error, "not a
  silent half-pixel font".
- Evidence: by the operand rule `{env.fontSize.m + 50%}` adds half a pixel, and with
  `RgbChannel units { % = 2.55 }` (spec.md:127-129) `{channel > 50%}` compares against 0.5 while
  `channel=50%` is 127.5. The same literal has two values at one type. Equality is also missing:
  the rule names "arithmetic or ordering", so `{opacity == 50%}` has no stated meaning.
- Fix: make `%` the fraction only beside `*` and `/`. Beside `+`, `-`, remainder, ordering and
  equality treat `%` like any other suffix: the other operand's units if it declares any (an error
  when `%` is not among them), else the fraction at a floating-point type.

### ✅ Verified - RF6: The source-edits delta contradicts the existing setValue rule
- Severity: Medium. Confidence: High.
- Claim: source-edits/spec.md (delta) 4-5: a suffix the type does not accept "SHALL be refused".
- Evidence: `openspec/specs/source-edits/spec.md:76-78`: "The service SHALL NOT check the value
  against the place's type ... a value of the wrong type ... SHALL be written and then reported by
  the type checker". The same requirement defines a number as "the text the request gives, when
  that text is an NX numeric literal" (line 42), enforced by `is_numeric_literal`
  (`crates/nx-language-service/src/source_edit.rs:498`) and by the viewer's `isNumericLiteral`
  (`packages/viewer/src/edit.ts:187-188`), and it limits a signed number to unbraced places
  (lines 52-55), which `-90deg` must follow too.
- Fix: replace the ADDED requirement with a MODIFIED "A value is set in the spelling its place
  takes": a number's text may be a suffixed literal, the sign rule applies to it, and it is written
  without a type check like any other number. Drop the refusal (the viewer can offer only the
  suffixes the source tree lists). State what setting a plain number on a suffixed literal at a
  union site does, since `width=20` is a type error until the later change.

### ✅ Verified - RF7: The step of a suffixed number contradicts the existing step rule
- Severity: Medium. Confidence: High.
- Claim: viewer/spec.md (delta) 5-6 "Steps SHALL be in the written unit"; design.md:130-132 says
  `opacity=50%` "steps by 1".
- Evidence: `openspec/specs/viewer/spec.md:776-779` derives a float's step as the largest power of
  ten not above a tenth of the offered range (`derivedStep`, `packages/viewer/src/edit.ts:140,157`).
  For `0.0..=1.0` that is 0.1, which is 10 in `%`, not 1. The delta does not say whether a `step`,
  `min` or `max` hint (given in stored units) is converted, nor what the step is for `1.5s` at
  `Duration`, which has no upper end. Its only scenario (99% twice to 100%) passes with a step of
  1 or of 10.
- Fix: make it a MODIFIED "A number's editor keeps within its constraint" (or reference it) and
  state one rule, for example: hints and bounds are divided by the factor, a `step` hint is
  converted too, and with no hint the derived step is computed on the converted range. Then fix
  the design sentence or the rule so they agree, and add a scenario whose answer depends on it.

### ✅ Verified - RF8: `deg` and `turn` do not reach the places hues are written
- Severity: Medium. Confidence: High.
- Claim: color-library/spec.md (delta) 6: "`Hue` SHALL declare `units { deg turn = 360 }`".
- Evidence:
  - Only the `h` field of `Color.oklch` has type `Hue` (`crates/nx-program/src/std/color/color.nx:36`).
    Every function takes `float64`: `hsl`, `hsv`, `hwb`, `oklch` and `rotateHue`
    (`std/color/operations.nx:24-43,126`). So `c.oklch(70%, 0.1, 0.5turn)`, `c.hsl(120deg, …)` and
    `c.rotateHue(x, 90deg)` are all "float64 declares no units", while the element form works.
  - `Hue` is `float32 where >= 0.0 && < 360.0` (`color.nx:4`), so `1turn` and `-90deg` are
    constraint violations at the one site that accepts them, though the functions wrap hue.
  - The existing requirement pins the declaration text (`openspec/specs/color-library/spec.md:226`)
    and is not modified by the delta.
- Fix: add an unconstrained alias (for example `Degrees = float64 units { deg turn = 360 }`) and
  type the hue and `degrees` parameters with it; add scenarios for `c.oklch(…, 0.5turn)` and for
  `1turn` at `Hue`; change line 226 with a MODIFIED requirement instead of adding beside it.

### ✅ Verified - RF9: A percentage of chroma or of Oklab `a`/`b` is not CSS's
- Severity: Low. Confidence: Medium (CSS Color 4 values from memory: 100% is 0.4 for these).
- Claim: color-library/spec.md (delta) 4-5 and proposal.md:5 ("written where CSS takes `50%`").
- Evidence: `c: float32 where >= 0.0` and Oklab `a`, `b: float32` declare no units
  (`color.nx:27-28,35`), and the functions take `float64`, so `c=50%` is 0.5 where CSS
  `oklch(70% 50% 180)` is chroma 0.2. `h=50%` at a `float64` hue parameter is 0.5 degrees.
- Fix: give chroma and `a`/`b` an alias with `units { % = 0.004 }`, or one with units that omit
  `%` so it is an error; the hue alias of RF8 already rejects `%`.

### ✅ Verified - RF10: Color tooling is not in the change, and percent channels become read-only
- Severity: Medium. Confidence: High.
- Evidence: the picker edit reads each written channel with `source[start..end].parse::<f64>()`
  and refuses `NotEditable` on failure (`crates/nx-language-service/src/source_edit.rs:1081-1084`,
  `1158-1159`), then writes plain decimals. `openspec/specs/color-tooling/spec.md:44-48` requires
  "literal numeric arguments of rgb/rgba/srgb, or literal numeric fields" to be editable. With
  `<c.Color.srgb r=100% g=50% b=0% />` or `c.rgb(100%, 50%, 0%)`, the forms this change is written
  to allow, the picker stops working.
- Fix: add `color-tooling` to Modified Capabilities: a channel written with `%` is read through its
  factor and an edit writes the channel back in the written suffix (or state that such colors are
  read-only for now). Add a task under 4.1.

### ✅ Verified - RF11: Sites that are neither numeric nor a union have no rule
- Severity: Low. Confidence: High.
- Evidence: unit-literals/spec.md:140-142 covers floating-point and integer types, 77-81 unions,
  36-37 "a site that expects no type". Not covered: `string` (`<Label text=50% />`, and text
  content `<p>{50%}</p>`, which today becomes a string conversion; only `+` beside a string is
  covered at line 165), `object` and an undecided type variable (`numeric_literal_target` declines
  both, `infer.rs:7162-7165`), a case type such as `w: Length.px`, and a boolean or record type.
- Fix: one sentence: `object` and an unbound type variable count as "no type"; every other
  non-numeric, non-union site is an error naming the type; a case-type site accepts that case's
  units only (or none).

### ✅ Verified - RF12: Only `10%3` gets the remainder error; `10%n` and `10%(n)` become lists silently
- Severity: Low. Confidence: High.
- Evidence: design.md:113-117 and unit-literals/spec.md:21-23 name a digit after `%` only. By the
  token rule `{10%n}` lexes as `10%` then `n`, a two-item list (`grammar.js:710-713`), where it is
  a remainder today (`grammar.js:778`). An unannotated `let r = {100%n}` changes meaning with no
  diagnostic.
- Fix: report a suffixed `%` literal followed with no space by a digit, an identifier start or
  `(`, with the same "write `10 % n`" message, and add both to the scenario and to task 1.2.

### ✅ Verified - RF13: Out-of-range and inexact results conflict with the existing no-rounding rule
- Severity: Low. Confidence: Medium.
- Evidence: unit-literals/spec.md:153-154 rounds once and says the result "SHALL equal the plain
  literal that spells that result". `openspec/specs/contextual-numeric-literals/spec.md:108-116`
  rejects a plain integer that is not exact in the float type ("SHALL NOT silently round"), so
  `9007199254740993ms` at `Duration`, or `16777217px` at a `float32`, has two answers. An integer
  type's overflow (`9999999999KB` at an `int32` alias) and the diagnostic code for `0.3KB`
  (line 138) are not named.
- Fix: state that a whole-number result follows the integer rules (exactness at a float site,
  range at an integer site, with their existing codes) and that only a fractional result is
  rounded; name the code for a non-whole result at an integer type.

### ✅ Verified - RF14: Hover cannot show `Duration` from the type alone
- Severity: Low. Confidence: High.
- Claim: unit-literals/spec.md:190-192: hovering `1.5s` "SHALL show `1500` and `Duration`".
- Evidence: an expression's hover prints `ty.to_string()`
  (`crates/nx-language-service/src/hover.rs:27-29`), and the type of a `Duration` site is the
  structural `float64 where finite && >= 0.0` (`ty.rs:296-307`); the alias name is gone.
- Fix: either have the units carried on a type remember the alias that declared them (fits RF3),
  or change the scenario to show the value, the unit's factor and the type as hover spells it today.

## Verification of RF1–RF14

Verified 2026-12-25 at 1b80866f, by reading the artifacts and, where a rule can be run, by probing
the implementation through the wasm build of this branch.

- RF1: design decision 9, Impact (`nx-codegen`) and task 2.4 describe the case node with properties;
  `<Box width=1.5in />` type-checks in a module that imports `Box` but not its non-exported
  `Length` (two documents; checked, not evaluated).
- RF2: design decision 8; the requirement lists the transparent forms, with loop, range and branch
  scenarios. Probed: parentheses, `if`, match arms, `for`, `??`, lists, a declared result.
- RF3: design decision 3 (units on the constrained type, `Eq`/`Hash` skip them) and the "Units SHALL
  NOT affect…" paragraph with the join rule.
- RF4: design decision 5 and the "A chain" scenarios; `{d + 1s + 50ms}` and `{d + (1s + 50ms)}` run.
- RF5: `%` is a fraction only beside `*` and `/`; `{fontSize + 50%}` is an error that lists `px`,
  `{opacity == 50%}` is true; `{channel > 50%}` against 127.5 is asserted by
  `crates/nx-types/tests/unit_literals.rs` (read, not run).
- RF6: the delta is now a MODIFIED "A value is set in the spelling its place takes", with no refusal
  by type and the two new scenarios.
- RF7: viewer delta states the conversion and the derived step; design says 10; the 85% scenario
  depends on it.
- RF8: hue parameters declare `units { deg turn=360 }` without a range; `Hue` keeps its range; the
  requirement is MODIFIED; scenarios for `0.5turn` and `1turn`.
- RF9: chroma and Oklab `a`/`b` declare `units { %=0.004 }`.
- RF10: `color-tooling` delta and task 4.1a.
- RF11: the paragraph on `object`, type variables, one-case sites and other types; `label=50%`
  suggests quotes, a `boolean` site names its type.
- RF12: `10%3`, `10%n` and `10%(n)` each report `invalid-number-suffix` with the spaced spelling.
- RF13: "Conversion is exact and rounded at most once" names the integer rules and
  `unit-literal-not-whole`; `9007199254740993ms` is `float-literal-not-exact`, `9999999999KB` at an
  `int32` alias is `integer-literal-out-of-range`.
- RF14: the hover scenario shows the value and the type as hover spells it.

## New Findings Discovered During 2026-12-25 Implementation Review

Reviewed at 1b80866f: the diff from `origin/main`, generated files skipped. Probes ran through
`@nx-lang/sdk-wasm` built from this branch (`buildProgramArtifact` plus the TypeScript IR runtime for
values; `createLanguageSnapshot` for several documents, hover, the source tree and `setValue`).
Not covered for lack of time: the viewer's number editor (`packages/viewer/src/{edit,editors,index}.ts`)
beyond its service calls, the TextMate grammar, the color picker edit, generated JS, and a
line-by-line read of `crates/nx-types/src/infer/units.rs`.

### ✅ Verified - RF15: A value imported from another module loses its units
- Severity: High. Confidence: High (reproduced; root cause not traced).
- Claim: unit-literals/spec.md, "A numeric alias declares units": "Reading a declared name, field,
  environment value or call result SHALL keep its type's units".
- Evidence: two documents in one language snapshot.
  ```nx
  // ui.nx
  export type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }
  export type Tok = { fast: Duration = 100ms }
  export let d0: Duration = 5
  export let e0: Duration = {5}
  export let tok: Tok = <Tok />
  // main.nx
  import { d0, tok, e0, Tok } from "./ui.nx"
  let c: float64 = {d0 + 1s}
  let c2: float64 = {tok.fast + 1s}
  let c3: float64 = {e0 + 1s}
  let c4(t: Tok): float64 = {t.fast + 1s}
  ```
  `c`, `c2` and `c3` each report ``unknown-unit: `1s` takes the units of the value beside it, and
  `float64` declares no units``; `{d0 > 1s}` fails the same way. `c4` is accepted, as are a call of
  an imported function (`{wait(2s) + 1s}`), `{env.motion.duration.fast + 50ms}` from `@nx/design`,
  and `{d0 + 1s}` written inside `ui.nx`. Hover on `d0` in `main.nx` still shows `let d0: Duration`.
  So the type an imported `let` is bound with (`crates/nx-types/src/infer.rs:8640-8741`, both the
  workspace-peer and the interface branch) does not carry the units that the same reference
  resolves to for a parameter, a field or a function result. No test imports a value:
  `specs/ir-conformance/unit-literals/main.nx` imports `wait` but only multiplies it.
- Fix: find where the binding of an imported value drops the units (the message prints a bare
  `float64`, so check whether the constraint is dropped with them) and bind the type the declaring
  module resolves. Add a checker test and a line in the conformance program for `{imported + 1s}`,
  `{imported > 1s}` and a field read through an imported value.
- Fix applied: imported values were bound after the module's own values were inferred, so in a `let`
  initializer an imported name had no type at all (an error type that also hid real mistakes, such as
  `let text: string = {d0}`). `register_value_bindings` now binds imports first. Test:
  `an_imported_value_has_its_types_units_in_a_values_initializer` (nx-api, IR, generated code and
  values).
- **Verification:** Fixed. In a two-document snapshot `{d0 + 1s}`, `{d0 > 1s}`, `{tok.fast + 1s}` and
  `{e0 + 1s}` in a `let` initializer are clean, as is `{ui.d0 + 1s}` through `import "./ui.nx" as ui`,
  and `let text: string = {d0}` is now reported (the 0.14.0 release accepts it). The new order is
  safe: every binding that is not local takes its type from an annotation or an interface and infers
  nothing, a stable sort keeps their order, and local values are still inferred in declaration order,
  so their diagnostics keep theirs. A local value that reads an import now sees its type where it saw
  an error type; that can only add true reports. Not covered by the fix, and filed as RF17: an
  imported value whose `export let` has no annotation still has no type in the importing module.

### ✅ Verified - RF16: `units` on an inline type is a bare "Syntax error"
- Severity: Low. Confidence: High.
- Claim: design decision 3 puts the clause on an alias only; task 1.2 lists "malformed `units`
  clauses" among the dedicated diagnostics.
- Evidence: `export let d1: float64 units { s=1000 } = 5` reports `syntax-error: Syntax error` twice
  (line start and column 15), with nothing about where a `units` clause may go. An author who has
  just read `type X = float64 units { … }` will try this next.
- Fix: recognize `units {` after an inline type in validation (`crates/nx-syntax/src/unit_literals.rs`)
  and report `invalid-units` asking for a type alias; add a parser test.
- Fix applied: `inline_units_clause` in `crates/nx-syntax/src/validation.rs` reports `invalid-units`
  on the clause, once, for a `let`, a field, a parameter and a component property. Test:
  `units_on_a_type_written_in_place_ask_for_an_alias`.
- **Verification:** Fixed. A `let`, a record field, a parameter and a function result each report
  `invalid-units` once, at the clause, with no bare syntax error; a field, a `let` and a function
  named `units` still parse. Two limits of the text match, neither worth reopening: inside
  parentheses, `xs: (float64 units { s })*`, the error stays generic, and prose shaped like an
  annotation in a region that has another syntax error takes the message
  (`<p>a: 5 units {1} <b></p>` reports `invalid-units` where it reported `syntax-error`, beside the
  `tag-mismatch` that names the real mistake).

## New Findings Discovered During 2026-12-25 02:30 Verification

Second pass at 0faacbaf. Read: `crates/nx-types/src/infer/units.rs` whole, the two fix commits, the
diffs of `packages/viewer/src/{edit,editors,index,styles}.ts`, of the language service, of
`grammar.js`, `highlights.scm`, `nx-syntax/src/unit_literals.rs`, the TextMate grammar, `nx-codegen`,
the `.nx` sources of `@nx/color` and `@nx/design`, and the website pages. Probed through the wasm
build of this commit (about 150 programs on the TypeScript IR runtime, language snapshots of one
and two documents), the viewer's built `edit.js` and `editors.js` on real source trees, the
TextMate grammar through `vscode-textmate`, and `nxlang run`, `codegen` and `typegen`.

Commit 0faacbaf (a constrained number matches plain literals) is sound: the comparison uses the
scrutinee without its constraint, optional scrutinees included, a `float32` or `int32` one behaves
as its unconstrained type does, a string or boolean pattern is still `Cannot compare`, and the
message still names the constrained type.

Checked and found sound, beyond the findings:

- Units alone change nothing else. Thirty programs over `float64`, `float32` and `int` aliases
  (arithmetic, widening, `??`, `if`, lists, indexes, loops, matches, `with`, `object`, string
  concatenation, records, union fields) give the same values and diagnostics with their `units`
  clauses and without.
- Generated JavaScript and TypeScript (`nxlang codegen`) for a program with units on aliases, union
  cases, defaults, component props and state, operators and `@nx/color` calls are byte for byte those
  of the same program spelled with plain numbers and cases; `typegen` for TypeScript and C# likewise.
- The color picker edits `c.rgb(100%, 50%, 0%)`, `<c.Color.srgb r=100% … />` and a `50%` alpha in
  `rgba` in percentages that keep the picked bytes (`#fe8001` writes `99.6%` and `0.4%`), and both
  forms show their swatch. The color page's examples evaluate to what CSS gives.
- The TextMate grammar scopes every case tried as the spec asks. In element text it now scopes `px`
  after a number as a unit, where main already scoped the number and `%`.
- Lexing: element text (`3rd place, 100px wide, 50%off, 1e3`), `w=50%/>`, `50%..100%`, `0x1F`,
  `1.5e3`, `units` as a field, value and function name, unit names that are keywords.

### ✅ Verified - RF17: A unit beside a value the checker has no type for yet ends in "Internal error"
- Severity: Medium. Confidence: High (reproduced).
- Claim: design decision 8 ("A pending type that reaches no site is a fraction for `%` and an error
  otherwise") and unit-literals/spec.md, "Reading a declared name … SHALL keep its type's units, as
  SHALL … a `let` without an annotation".
- Evidence:
  - A value declared later in the same module. `{later > 1500}` type-checks and evaluates to `true`;
    with a unit it does not:
    ```nx
    type Duration = float64 units { ms  s=1000 }
    let c: boolean = {later > 1s}
    let later: Duration = 2s
    ```
    reports only ``unit-literal-unresolved: Internal error: `1s` was checked without being given a
    value``. `{later == 10px}` against a union does the same.
  - An imported value whose declaration has no annotation, two documents:
    ```nx
    // other.nx
    export type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }
    export let d0: Duration = 5
    export let u0 = {d0}
    export let u1 = 5
    // main.nx
    import { u0, u1 } from "./other.nx"
    let a(): boolean = { u1 > 1bogus }
    let b(): boolean = { u0 > 1s }
    let c(): float64 = { u0 + 1s }
    ```
    The language snapshot reports nothing for `a` and `b`, and `nxlang codegen` then fails with the
    same internal error for both. `c` reports `` `1s` takes the units of the value beside it, and
    `float64` declares no units``, though hover on `u0` shows `float64 where finite && >= 0.0` and
    `{u0 + 1s}` written in `other.nx` is accepted.
  - Path: both names are bound as `Type::Error` with no diagnostic: a local value is bound only when
    its turn comes, and an unannotated value of another workspace module is
    `.unwrap_or(Type::Error)` (`crates/nx-types/src/infer.rs:8733`). `operand_site` hands a literal
    beside an error type `UnitSite::Type(Error)` (`infer/units.rs:283`), which `read_suffix` drops in
    silence as "Reported where the type was written" (`infer/units.rs:450`). Nothing was reported, so
    the only message is the guard in `crates/nx-types/src/check.rs:345`.
  - Both error types exist on main. What is new is that a number beside them can no longer be typed
    without them.
- Fix: bind every annotated local value's declared type before any initializer is inferred, as
  imports now are, and bind an unannotated value of another module with the type its own module
  inferred, as the interface branch a few lines below does. Whatever is left with an error type and no
  diagnostic should get a real message at the literal (the units of `later` are not known here; add
  an annotation, or declare it first), never the internal one. Tests for both programs above.
- Fix applied: every annotated local value's type is bound before any initializer is inferred, so
  `{later > 1s}` resolves. An unannotated value of another module has no type here on main either, so
  a literal beside one is now reported as `unit-literal-without-type`, asking for an annotation
  where that value is declared, in a comparison and in a sum alike; the internal error is gone.
  Tests: `a_value_declared_later_has_its_annotations_units`,
  `a_unit_beside_a_value_of_unknown_type_asks_for_an_annotation`.
- **Verification:** Verified at 57318874. `{later > 1s}`, `{later == 10px}` and an unannotated value
  that reads a later annotated one all resolve and evaluate; both tests pass. Both programs of the
  finding now give one `unit-literal-without-type` per literal, in the snapshot and from the build,
  and no internal error. Binding annotated values first changes plain programs too, each time to
  what the other declaration order already gave: against 0.14.0, `let a: string = {later}` before
  `let later: int = 1` is now a `value-type-mismatch` (it failed at run time), `{"n=" + later}`
  works (it failed at run time), `if later is { light => … }` builds (it was a codegen error),
  `{later / 2}` over an `int` is 1 and not 1.5, and a pattern that names a later value reports
  `contextual-name-displaces-binding`. No annotation error is reported twice, bare names
  (`let m: Mode = dark` before `let dark: Mode = light`) still mean the case, self and mutual
  references check as before, and the 71 example programs of the repository have the diagnostics
  they have on the release. The error in place of the inferred type is acceptable here: such a
  value has no type across modules on main, plain arithmetic with it is unchanged, and the message
  says what to do. What it leaves is RF21. With any other error in the module the message waits
  until that error is fixed, as the internal one did.

### ✅ Verified - RF18: `10%-n` changes from a remainder to a subtraction with no diagnostic
- Severity: Low. Confidence: High (reproduced against `@nx-lang/sdk-wasm` 0.14.0).
- Claim: unit-literals/spec.md, "A remainder glued to its operands is reported … none SHALL be read
  as a list"; RF12 extended the report from a digit to an identifier and `(`.
- Evidence: `let f(n: float64): float64 = { 10%-n }` and `let f(n: int) = { 10%-n }` are clean on
  the release, where they are `10 % (-n)`, and clean here, where they are `0.1 - n` (`f(1)` is
  `-0.9`). Only an `int` result site happens to catch it, as a `return-type-mismatch`.
  `glued_operand` (`crates/nx-syntax/src/unit_literals.rs:169`) accepts a letter, a digit, `_` or
  `(` after the `%`, and not `-`.
- Fix: report `%` followed directly by `-` and an operand too, suggesting both `10 % -n` and
  `10% - n`, since a percentage minus a value is also plausible. Add it to the parser test and to the
  scenario.
- Fix applied: `negated_operand` reports it with both spellings; `50%-10%` and `100%-2px`, which were
  never a remainder, stay subtractions. Test: `a_minus_glued_to_a_percent_sign_asks_which_operator_is_meant`.
- **Verification:** Verified at 57318874. `10%-n`, `10%-3`, `10%-2.5`, `10%-n.x` and `10%-(n + 1) * 2`
  are reported with both spellings, `50%-2.5%` is 0.475, element text is untouched, and the test
  passes. A hexadecimal operand or one with an exponent is still missed: RF20.

### ✅ Verified - RF19: The Visual number editor rejects a percentage where no type is declared
- Severity: Low. Confidence: High (reproduced on the built viewer modules).
- Claim: viewer/spec.md (delta): a number written with a suffix is edited with its suffix kept;
  unit-literals/spec.md: `let half = 50%` is the `float64` 0.5.
- Evidence: for `let half = 50%` and `let quarter = {25%}`, `editTargets` gives a number target with
  no `units`, so `numberProblem(target, "50%")` is `"Not a number"` and `stepTarget` returns nothing.
  The field opens on `50` with `%` beside it, every entry is completed to `N%`
  (`#draftOf`, `packages/viewer/src/index.ts:2703`) and refused, so the value cannot be changed in
  Visual; `sourceEdit` itself accepts `60%` there. `numberUnits`
  (`packages/viewer/src/edit.ts:157-183`) offers `%` only when the declared base is a floating-point
  type, and `targetOf` (`edit.ts:461`) makes a number editor for an undeclared base all the same. The
  literal's node already carries `suffix: "%"` and `factor: 0.01`.
- Fix: where the place declares no type, take `%` at 0.01 (or build the one unit from the node's own
  `suffix` and `factor`). Add `let half = 50%` to the `units` fixture.
- Fix applied: `targetOf` takes the unit from the literal's own `suffix` and `factor` where no type is
  declared. Test: "edits a percentage where no type is declared".
- **Verification:** Verified at 57318874 on the built modules. `let half = 50%`, `{25%}`, `-5%`,
  `0.5%`, `250%` and the items of `{50% 25%}` get a number target with `%` at 0.01: the written
  value is accepted, steps are `51%`, `49%` and `50.1%`, `60%` and `60` are accepted and `60px` is
  refused with "Takes %". A typed value, a plain `let n = 3` and an unresolved `12zz` are as
  before. The fifteen tests of "numbers with a unit" pass.

## New Findings Discovered During 2026-12-25 02:38 Verification

Third pass at 57318874, through the wasm build and the viewer modules of that commit, with
`@nx-lang/sdk-wasm` 0.14.0 beside them for what main does. About 100 programs: values read before
their declaration (annotated or not, plain and with units), unannotated values of a second
document, sums and comparisons beside twenty kinds of operand, and spellings of `%-`. Ran
`a_minus_glued_to_a_percent_sign_asks_which_operator_is_meant`, the six `unit_literal_tests::a_*`
tests of `nx-api` and the viewer's "numbers with a unit" suite; all pass.

### ✅ Verified - RF20: `10%-0x1F` and `10%-1.0e1` are still a silent change from remainder to subtraction
- Severity: Low. Confidence: High (reproduced against `@nx-lang/sdk-wasm` 0.14.0).
- Claim: unit-literals/spec.md, "A remainder glued to its operands is reported", with the line RF18
  added for `{10%-n}`.
- Evidence: `let t() = { 10%-0x1F }` is 10 on the release (`10 % -31`) and -30.9 here;
  `{ 10%-1.0e1 }` is 0 on the release and -9.9 here; neither has a diagnostic. `negated_operand`
  (`crates/nx-syntax/src/unit_literals.rs:180-187`) takes any operand that starts with a digit and
  holds a letter to be a number with a unit, which the `x` and hexadecimal digits of `0x1F` and the
  `e` of `1.0e1` make true.
- Fix: decide "has a unit" from the number's own shape: skip a `0x` literal and a fraction's
  exponent before looking for a suffix (or reuse `split_suffixed_literal` on the operand). Add both
  spellings to the test.
- Fix applied: `negated_operand` tells a hex literal and an exponent from a unit, and quotes the whole
  number, `1.0e-1` included. Cases added to the same test.
- **Verification:** Verified at 3e88b704 with the Rust tests and a scratch test of 44 spellings.
  `10%-0x1F`, `10%-0X1f`, `10%-1.0e1`, `10%-1.0E1`, `10%-1.0e-1`, `10%-1.0e+1` and `10%-2.5` each
  get the one "can be read two ways" error, quoting the whole number; `50%-10%`, `50%-2.5%`,
  `100%-2px`, `100%-2.5em`, `50%-1.5e3ms` and `10% - n` have none. The eleven tests of
  `unit_literals` pass. The fix refuses three spellings it accepted before: RF22.

### ✅ Verified - RF21: The artifacts do not say that an unannotated value read from elsewhere has no units
- Severity: Low. Confidence: High.
- Claim: unit-literals/spec.md, "A numeric alias declares units": "Reading a declared name … SHALL
  keep its type's units, as SHALL … a `let` without an annotation"; design decision 8: "A pending
  type that reaches no site is a fraction for `%` and an error otherwise".
- Evidence: RF17's fix makes three cases an error that neither sentence allows for, and no artifact
  or website page mentions them (`unit-literal-without-type` with "add a type annotation where that
  value is declared" appears only in `check.rs:344`):
  - `export let u0 = {d0}` with `d0: Duration`, imported: `{u0 > 1s}` and `{u0 + 1s}` are errors,
    while the same expressions in the declaring module are accepted.
  - A local value without an annotation read before its declaration:
    `let c: boolean = {later > 1s}` before `let later = 2000`.
  - `%` beside either: `let later = {early + 50%}` before `let early = 1.0`, and `{u1 + 50%}` at a
    `float64` site with `u1` imported from `export let u1 = 5`, are errors, not the fraction.
  The behavior is a fair limit for this change. The requirement as written says otherwise.
- Fix: one sentence in the requirement and in decision 8 (a value whose type is not known where it
  is read, as an unannotated value of another module or one declared later, gives a literal beside
  it no units, and the literal is an error asking for an annotation), a scenario for it, and a line
  on the units page of the website. If imported unannotated values are to get their inferred type
  later, note that in `specs/future.md`.
- Fix applied: stated in unit-literals/spec.md with a scenario, in design decision 8 and on the
  website's units page. The test covers `%` too.
- **Verification:** Reopened at 3e88b704: the scenario holds, the sentence around it says more than
  the code does. Holding (scratch test, two modules): with `export let u = {d}`, `{u > 1s}`,
  `{u + 1s}` and `{u + 50%}` at a `boolean` or `float64` site are `unit-literal-without-type`, and
  none is an error once `u` is annotated with a `Duration` that lists `s` and `%`; the same for a
  local value read by another value before its declaration. Not holding for "a suffixed literal
  beside it, `%` included, SHALL be an error" (spec.md:140-142; design.md:151-152 says the same):
  - A site that has the units resolves the literal: `let root(): Duration = {u + 1s}` is 1200 and
    `{u + 50%}` there is 700 (with `%=10`), both without an error.
  - `%` beside `*` is the fraction as everywhere: `let root(): float64 = {u * 50%}` is 100 and
    `{n * 50%}` with `export let n = 5` is 2.5.
  - "only after its declaration in its own module": a function body reads a value declared below
    it with its units, `let root(): boolean = {later > 1s}` before `let later = {d}` is accepted.
    Only a value's initializer that reads a later value is refused.
  Fix: narrow the sentence to a literal that would take its units from that value (`+`, `-` or a
  comparison, at a site that gives no units), and "before its declaration" to another value's
  initializer. The website's lines are right as they stand.
- Fix applied (second): the requirement and design decision 8 now cover only a literal that would
  take its units from such a value, name where a value or call has no known type, and say a site with
  units and `*` or `/` are unaffected. The test covers both of those.
- **Verification (second):** Verified at 36b87bea for values, with a scratch test of 50 two-module
  programs (removed again). `derived` (imported, no annotation) beside `> 1s`, `== 1s`, `+ 1s`,
  `+ 50%`, `1s +` and `2 + … + 1s` at a `boolean` or `float64` site is `unit-literal-without-type`;
  `{derived + 1s}` at a `Duration` site, `{derived * 50%}` and `{derived / 50%}` have no error. A
  value's initializer that reads a later unannotated value is refused the same way and accepted at
  a `Duration` site or beside `*`; a function body that reads a later value, and anything that
  reads an earlier one, is accepted. Spec, scenario and decision 8 say this. What the same sentence
  says of a function's call is RF23.

## New Findings Discovered During 2026-12-25 02:48 Verification

At 3e88b704, with the Rust tests named in RF20 and RF21 and two scratch tests (removed again): 44
spellings after `%-` through `parse_str`, and 33 two-module programs through
`build_workspace_program_artifact`. The wasm build and the viewer were not used.

### ✅ Verified - RF22: `50%-1.0e1%` and `50%-1.5e-3ms` are refused as a possible remainder
- Severity: Low. Confidence: High (reproduced; a regression of RF20's fix).
- Claim: `crates/nx-syntax/tests/unit_literals.rs:142`, "A number with a unit was never a
  remainder's operand"; `negated_operand`'s own comment.
- Evidence: `let r = {50%-1.0e1%}`, `{50%-1.0e-1%}` and `{50%-1.5e-3ms}` now report "`50%-1.0e1`
  can be read two ways; write `50 % -1.0e1` …", though the operand has a unit, as `50%-10%` and
  `50%-1.5e3ms` do, which are accepted. Before 3e88b704 all three were accepted.
  `negated_operand` (`crates/nx-syntax/src/unit_literals.rs:188-190`) returns as soon as the
  operand has an exponent, without looking at what follows the exponent: a `%` in `following`
  after `e1`, or `%` or letters after the digits of `e-1`. The same early return makes `100%-0x`
  and `100%-0xy` (zero with a unit `x` or `xy`, line 184) an error; before, they were not.
- Fix: after the exponent, return the operand only when no `%` and no letter follows it; treat
  `0x` as hexadecimal only when a hexadecimal digit follows, as `validate_suffix` does. Add
  `50%-1.0e1%`, `50%-1.0e-1%` and `50%-1.5e-3ms` to the accepted cases of the test.
- Fix applied: the operand's number is measured on its own (`number_length`), and it is only reported
  when no unit follows it. The three spellings are in the test.
- **Verification:** Verified at 36b87bea with a scratch test of 54 spellings (removed again).
  Accepted as two literals: `50%-1.0e1%`, `50%-1.0e-1%`, `50%-1.5e-3ms`, `50%-1.5E+3ms`, `100%-0x`,
  `100%-0xy`, `50%-10%`, `100%-2.5em`. Still the "two ways" error, quoting the whole number:
  `10%-3`, `10%-2.5`, `10%-0x1F`, `10%-0X1f`, `10%-1.0e1`, `10%-1.0e-1`, `10%-1.0e+1`, `10%-1.5e3`,
  `10%-1.0e1-2`, `10%-n`, `10%-(n)`, and `50%-10%-3` for its second `%`. The eleven tests of
  `unit_literals` pass.

### ✅ Verified - RF23: A unit beside a call of an unannotated function declared later names `T0`
- Severity: Low. Confidence: High (reproduced; not checked whether it predates 3e88b704).
- Claim: the sentence RF21 added, and the message of `unit-literal-without-type`
  (`crates/nx-types/src/check.rs:344-349`).
- Evidence: `let root(): boolean = {f() > 1s}` before `let f() = {d}` (`d: Duration`) reports
  "`1s` takes the units of the value beside it, and `T0` declares no units". With `f` declared
  first, or with `let f(): Duration`, it is accepted. `T0` is the checker's own placeholder for a
  result type nothing has decided, and the message does not say that an annotation on `f` is what
  is missing. The spec's new sentence covers values, not a function's result.
- Fix: treat an undecided result type like the unknown type of RF17, so the literal gets the
  "add a type annotation" message, and name a function's result in the spec sentence. Add the case
  to `a_unit_beside_a_value_of_unknown_type_asks_for_an_annotation`.
- Fix applied: an undecided result type counts as unknown in `operand_site` and `chain_site`
  (`is_undecided`), so the literal asks for the annotation. Added to the RF17 test.
- **Verification:** Reopened at 36b87bea. A comparison is fixed: `{f() > 1s}`, `{1s < f()}` and
  `{f() == 1s}` before `let f() = {delay}` get the "add a type annotation" message, and none once
  `f` is declared first or has a declared result. Two things are left (scratch test, removed):
  - A sum is not covered. `is_undecided` is used in `operand_site` only
    (`crates/nx-types/src/infer/units.rs:289`); `chain_site` still asks `Type::is_error`
    (`units.rs:331`), which a `Type::Variable` is not. With `import { delay }` and `let f() = {delay}`
    declared below: `let r(): float64 = {f() + 1s}` and `{1s + f()}` report "`1s` takes the units of
    the value beside it, and `float64` declares no units", which is untrue of `f` and asks for no
    annotation, and `let r(): float64 = {f() + 50%}` reports only "Binary operator Add cannot be
    applied to types T0 and float64". The spec (unit-literals/spec.md:140-143) says each SHALL be
    an error that asks for an annotation. Fix: `first_operand(expr, &Self::is_undecided)` in
    `chain_site`, and add `{f() + 1s}` and `{f() + 50%}` at a `float64` site to the test.
  - "read before the function" (spec.md:142) is narrower than the code. A value's initializer has
    no type for a call of any function without a declared result, one declared above it too:
    `let f() = {delay}` then `let c: boolean = {f() > 1s}` is `unit-literal-without-type`, while
    `let r(): boolean = {f() > 1s}` in the same place is accepted. Decision 8's "a function that is
    inferred later" fits; the spec sentence should say "read before the function or in a value's
    initializer".
- Fix applied (second): `chain_site` uses `is_undecided` too, so both sums ask for the annotation; they
  are in the test. The spec names a value's initializer as well.
- **Verification (second):** Verified at 3597c4b4 with a scratch test of 64 programs (removed
  again). With `let f() = {delay}` declared below, `{f() + 1s}`, `{1s + f()}`, `{f() - 1s}`,
  `{f() + 50%}`, `{50% + f()}`, `{2 + 1s + f()}` and `{(f() + 1s) * 2}` at a `float64` site, and
  `{f() + 1s}` at an `int`, a `string` and an unannotated site, each report only the "add a type
  annotation" message; so does `let c: float64 = {f() + 1s}` (and `+ 50%`) below `let f() = {delay}`,
  as the spec sentence now says. None is reported once `f` has a declared result, and
  `let r(): float64 = {f() + 1s}` below `f` is accepted. Sums without an uninferred call are as
  before: `delay + 1s + 50ms`, `1s + delay`, `d + 1s` (a `Duration` parameter), `n + 50%` and
  `1 + 50%` at `float64`, `1s + 2s` at `Duration`, `(d ?? delay) + 1s` and a `Length` site are
  accepted; `n + 1s` with `n: float64` or `int` and `wait(1s) + 1s` say the type "declares no
  units"; `delay + 50%` and `delay + 1px` list `ms` and `s`; a literal joined to a string, on
  either side or after `s + "x"`, gets the "not text" message. What still names `T0`
  (`{f() + 1s}` at a `Duration` site, `{f() * 50%}`, `{f() + 2 + 1s}`, `{delay + f() + 1s}`) does
  so with plain numbers too (`{f() + 1000.0}`, `{f() * 0.5}`, `{f() + 2}`, `{delay + f()}`): the
  operator on an uninferred call is refused whatever is beside it, which is the spec's "read as
  beside any other value" and not part of this change.

## Questions

These hold as the spec is written; they are listed because each surprised in a probe.

- `let g(d?: Duration): float64 = { d ?? 1s }` is `unknown-unit`: `??` hands both sides the site's
  type (`float64`), not the units of its other side, unlike `+` and comparisons. Intended?
- A comparison whose other side is a sum has no units to read: `{d + 1s > 2s}` reports `2s`, and
  `{1s > 50ms}` reports both. `{d / 1s}` is an error too, though a ratio of two durations is a
  common thing to write.
- proposal.md and design.md write `env.space.m` and `env.duration.fast`; the library's names are
  `env.space.md` and `env.motion.duration.fast`. The website pages don't repeat the mistake.
- Second pass: at a `float32` or `int32` site, a literal in a branch, after `??` or in a `for` body
  is resolved at that type and then typed `float64` or `int`, so
  `opacity={if on { 100% } else { 33.3% }}` at `float32 where in 0.0..=1.0` is a type mismatch. The
  plain spelling `{if on { 1.0 } else { 0.333 }}` fails the same way on main, so this follows the
  requirement's last sentence, but every channel of `Color` is a `float32`. Lists and ranges do work.
- Second pass: the bounds of a `for` range have no site and are not operands of each other, so
  `for x in 0B..n` with `n: FileSize` reports `0B`. As with `??`, `(d ?? 2s) + 1s` at a `float64`
  site reports both literals, because the first operand of the chain is itself pending.

## Summary

- RF1–RF14 are verified. The implementation matched the spec in every single-module probe: about
  120 cases over lexing, diagnostics, site propagation, operators, decimal conversion, aliases,
  defaults, components, state, `with`, hover, the source tree and `setValue`.
- First pass: one High finding, units lost on values imported from another module (RF15), and one
  Low (RF16). Both are fixed and verified.
- Second pass: three new findings: RF17 (Medium), RF18 and RF19 (Low). All three are fixed and
  verified.
- Third pass: two new findings, both Low: RF20 (a hexadecimal or exponent operand after `%-`) and
  RF21 (the artifacts do not state the limit RF17's fix chose).
- Fourth pass, at 3e88b704: RF20 is verified. RF21 is reopened: its scenario holds, but the
  sentence added to the spec and to design decision 8 promises an error in cases the code accepts.
  Two new findings, both Low and open: RF22 (an operand with an exponent and a unit after `%-` is
  refused, a regression of RF20's fix) and RF23 (a message that names `T0`).
- Fifth pass, at 36b87bea: RF21 and RF22 are verified. RF23 is reopened: a comparison beside an
  uninferred call now asks for the annotation, a sum (`{f() + 1s}`, `{f() + 50%}` at a `float64`
  site) does not, and the spec's "read before the function" leaves out a value's initializer that
  calls a function declared above it. No new finding. Open now: RF23 (Low); everything else is
  verified.
- Sixth pass, at 3597c4b4: RF23 is verified, for sums as well as comparisons, and the spec sentence
  now names a value's initializer. No new finding. Nothing is open: RF1–RF23 are all verified.
- Not checked in the sixth pass: anything through the wasm build, the viewer or a browser; the
  website page; the full test suites; `nx-syntax`'s tests (the commit does not touch that crate);
  design.md's decision 8 against the reworded spec sentence. Run:
  `cargo test -p nx-api --test codegen_parity unit_literal` (8 tests), all pass.
- Not checked in the fifth pass: anything through the wasm build, the viewer or a browser; the
  website page; the full test suites; whether the two messages left in RF23 were the same before
  36b87bea; the scenario's "once `u` is declared with `Duration`" clause again (checked at
  3e88b704, and the commit does not touch that path). Run: `cargo test -p nx-syntax --test
  unit_literals` (11 tests) and `cargo test -p nx-api --test codegen_parity unit_literal` (8
  tests), all pass.
- Not checked in the fourth pass: anything through the wasm build, the viewer or a browser (the
  local wasm is older than 3e88b704); the website page as rendered; the changed
  `fixtures/revisions/7/manifest.json`; the full test suites. Only
  `cargo test -p nx-syntax --test unit_literals` and
  `cargo test -p nx-api --test codegen_parity unit_literal` were run (11 and 8 tests, all pass).
- Not checked in the third pass: the viewer in a browser, the Node, FFI and C# bindings, a
  published library's interface, the full test suites, and why
  `crates/nx-graphics-skia/fixtures/revisions/5/manifest.json` changed in 57318874 (only its
  program and scene revisions did; Skia tests do not run here).
- Not checked in the second pass: the viewer in a browser (the number editor was driven through its
  modules, not the DOM), the Node and FFI bindings, the tree-sitter highlight queries beyond reading
  them, C# and Skia consumers, a published library's interface (only workspace modules and the
  built-in libraries were imported), and the full test suites (the run that finished at 0faacbaf
  reported no failure in the `nx-*` crates).
- Seen and not part of this change: `if d is { 1000 => … }` with `d` of a constrained float type
  reports "Cannot compare types … and int" at line 1, column 1, with or without units.
