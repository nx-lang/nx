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

All 14 findings were addressed in the artifacts on 2026-12-25; the fixes are not yet verified.

## Findings

### RF1: A union-case literal has nothing to be rewritten into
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

### RF2: "Through `if`, match and `??`" is new machinery the artifacts do not design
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

### RF3: Where units live on a type is not designed, and the type is structural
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

### RF4: `a + 1s + 50ms` is an error, and the fix the design offers does not work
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

### RF5: `%` beside `+`, `-` and comparisons undoes decision 4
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

### RF6: The source-edits delta contradicts the existing setValue rule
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

### RF7: The step of a suffixed number contradicts the existing step rule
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

### RF8: `deg` and `turn` do not reach the places hues are written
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

### RF9: A percentage of chroma or of Oklab `a`/`b` is not CSS's
- Severity: Low. Confidence: Medium (CSS Color 4 values from memory: 100% is 0.4 for these).
- Claim: color-library/spec.md (delta) 4-5 and proposal.md:5 ("written where CSS takes `50%`").
- Evidence: `c: float32 where >= 0.0` and Oklab `a`, `b: float32` declare no units
  (`color.nx:27-28,35`), and the functions take `float64`, so `c=50%` is 0.5 where CSS
  `oklch(70% 50% 180)` is chroma 0.2. `h=50%` at a `float64` hue parameter is 0.5 degrees.
- Fix: give chroma and `a`/`b` an alias with `units { % = 0.004 }`, or one with units that omit
  `%` so it is an error; the hue alias of RF8 already rejects `%`.

### RF10: Color tooling is not in the change, and percent channels become read-only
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

### RF11: Sites that are neither numeric nor a union have no rule
- Severity: Low. Confidence: High.
- Evidence: unit-literals/spec.md:140-142 covers floating-point and integer types, 77-81 unions,
  36-37 "a site that expects no type". Not covered: `string` (`<Label text=50% />`, and text
  content `<p>{50%}</p>`, which today becomes a string conversion; only `+` beside a string is
  covered at line 165), `object` and an undecided type variable (`numeric_literal_target` declines
  both, `infer.rs:7162-7165`), a case type such as `w: Length.px`, and a boolean or record type.
- Fix: one sentence: `object` and an unbound type variable count as "no type"; every other
  non-numeric, non-union site is an error naming the type; a case-type site accepts that case's
  units only (or none).

### RF12: Only `10%3` gets the remainder error; `10%n` and `10%(n)` become lists silently
- Severity: Low. Confidence: High.
- Evidence: design.md:113-117 and unit-literals/spec.md:21-23 name a digit after `%` only. By the
  token rule `{10%n}` lexes as `10%` then `n`, a two-item list (`grammar.js:710-713`), where it is
  a remainder today (`grammar.js:778`). An unannotated `let r = {100%n}` changes meaning with no
  diagnostic.
- Fix: report a suffixed `%` literal followed with no space by a digit, an identifier start or
  `(`, with the same "write `10 % n`" message, and add both to the scenario and to task 1.2.

### RF13: Out-of-range and inexact results conflict with the existing no-rounding rule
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

### RF14: Hover cannot show `Duration` from the type alone
- Severity: Low. Confidence: High.
- Claim: unit-literals/spec.md:190-192: hovering `1.5s` "SHALL show `1500` and `Duration`".
- Evidence: an expression's hover prints `ty.to_string()`
  (`crates/nx-language-service/src/hover.rs:27-29`), and the type of a `Duration` site is the
  structural `float64 where finite && >= 0.0` (`ty.rs:296-307`); the alias name is gone.
- Fix: either have the units carried on a type remember the alias that declared them (fits RF3),
  or change the scenario to show the value, the unit's factor and the type as hover spells it today.
