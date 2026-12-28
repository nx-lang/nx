# Review: limit-percent-to-declared-types

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the deltas for unit-literals, implicit-union-cases, color-library, design-tokens, graphics-library, math-library and viewer, each compared with its main spec  
**Reviewed code:** `git diff origin/main...HEAD` at d7f5508: crates/nx-types, nx-hir, nx-syntax, nx-language-service, nx-program/src/std, packages/viewer, the playground, website, nx-grammar.md and specs/future.md. The conformance corpus was skimmed.  
**How it was tried:** about 180 small programs through the built wasm SDK (compile, then evaluate with the TypeScript runtime), six two-file workspaces, the viewer's edit targets, the website's code block check, and `cargo test -p nx-types --test unit_literals --test implicit_cases`.

In the examples, `Length = | auto | implicit px { value: float64 } units { px } | percent { value: float64 } units { % }`, `Rate = float64 units { %=0.01 }`, `Channel = float64 units { %=2.55 }`, and `part` and `price` are `float64`.

## Findings

### 🔴 Open - RF1 In a sum at the number of a percentage case, the error offers the value that is wrong by 100
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `<Length.percent value={100% - 20%} />` reports "for the number 1, write `1`" and "for the number 0.2, write `0.2`". An author who follows it gets 0.8 percent. `{50% + 10}` and `{part + 50%}` there do the same. Design decision 1 says the message offers `50` inside such a case, "since `0.5` would be half a percent". Only the last branch of `read_suffix` looks at `in_percent_case` (crates/nx-types/src/infer/units.rs:661). A sum gets `UnitSite::Beside`, whose branch (units.rs:575) always offers the fraction.
- **Recommendation:** Use the `in_percent_case` wording in the `Beside` branch too, where the percentage belongs to the value itself. A condition inside it, `{if part > 50% { 1 } else { 2 }}`, does want `0.5` and gets it today. Extend `the_number_of_a_percentage_case_takes_no_percentage` with a sum.

### 🔴 Open - RF2 A case whose `%` has a factor is told to drop the suffix, which stores a number 100 times too large
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** With `type Rel = | auto | relative { fraction: float64 } units { %=0.01 }`, `w=50%` stores 0.5. `<Rel.relative fraction=50% />` reports "the number of a percentage is written without its suffix, as `50`", and `fraction=50` then compiles and stores 50. The message takes the written digits (units.rs:661-665), and `percent_case_values` keeps no factor (infer.rs:5876, 8961).
- **Recommendation:** Keep the case's factor for `%` beside each value, and offer the number times that factor: `50` for `units { % }`, `0.5` for `units { %=0.01 }`. Add a test.

### 🔴 Open - RF3 A default for a percentage, `discount ?? 20%`, isn't read by the units of the value it stands in for
- **Severity:** Medium
- **Confidence:** High for the behavior; what the product form should do is a design choice
- **Evidence:** Two results of one cause: a pending `??`, `if` or match is not searched for a typed part.
  - A sensible program is rejected. With `type Sale = { price: float64  discount?: Rate }`, `{ s.price * (1 - (s.discount ?? 20%)) }` reports "`20%` takes the units of the value beside it, and `int` lists no `%`". The value beside it is a `Rate`, which lists `%`. `{(s.discount ?? 20%) + 1}`, `{(s.discount ?? 20%) > 0.5}` and `{price * (1 - if member { half } else { 20% })}` fail the same way. By the old code these were 0.2. Design decision 2 says a sum with a value in it is an error "unless that value's type lists `%`".
  - A percentage gets a value its author didn't mean, silently. With `c?: Channel`, `{2.0 * (s.c ?? 20%)}` reads 20% as 0.2, beside a value where 20% is 51. `{(s.c ?? 20%) + ch}` reads it as 51, and so does `{2.0 * (ch + 20%)}`. `{2.0 * if yes { ch } else { 20% }}` is 0.2 too.
  - Causes: `first_operand` (units.rs:440) reads an operand's recorded type, which is `PendingUnits` for these forms, so `chain_units` and `chain_site` fall to the `1`. `resolve_units` hands `Scaling` to both sides of the form unchanged.
- **Recommendation:** When an operand is pending, look for the first type with units among the parts that make up its value (`valued_parts`, without going into products), and read the form's percentages by it. Do it for the operands of a sum, a comparison and a product, and add that to "Suffixes work beside operators", whose text today requires 0.2 in the product. At the least, name the right type in the message. Add tests for `??` and `if`.

### 🔴 Open - RF4 A negated sum, `price * -(1 - 20%)`, is rejected
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `{price * (1 - 20%)}` and `{price * -20%}` work. `{price * -(1 - 20%)}` and `{-(1 - 20%) * price}` report "`int` lists no `%`". `Expr::UnaryOp` types its operand with `infer_expr`, a site with no type (infer.rs:1134), so the product never reaches the sum. `valued_parts` lists `Neg`, so `is_written_number` was meant to allow it.
- **Recommendation:** Let a pending operand pass through `Neg` to the site around it, in `infer_expr` and `resolve_units`. Add the form to the spec's list or a scenario.

### 🔴 Open - RF5 Two messages give advice that is missing or doesn't work
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `let keep = {1 - 20%}` reports "`20%` takes the units of the value beside it, and `int` lists no `%`". It offers nothing, and the `int` is a literal the author didn't give a type. `{1.0 - 20%}` offers `0.2`.
  - At a `float32` field the message suggests `type Fraction = float64 units { %=0.01 }` (units.rs:671). A `Fraction` is then not accepted at that `float32` field: "float64 does not convert to float32 without loss".
- **Recommendation:** Beside a written integer literal, offer the fraction or the "Nothing here says" message. Put the site's own base type in the suggested alias; `base` is at hand there.

### 🔴 Open - RF6 A union whose `%` is hundredths still refuses a percentage that scales
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it should change
- **Evidence:** With `| auto | implicit relative { fraction: float64 } units { %=0.01 }`, both readings of `{part * 50%}` are the same: the implicit case, in hundredths. It is an error that asks for "the case". `<Rel.relative fraction={part * 50%} />` says "the value is itself a percentage", though the field stores fractions. The numeric check exempts the factor 0.01 (`own_percent`, units.rs:184), and `percent_at_union` (implicit.rs:579) and `percent_case_values` don't. The spec names every "union with a case that lists `%`", so the code follows it. The same union with `fraction: Rate` and no clause on the case accepts all of these.
- **Recommendation:** Exempt a case that lists `%=0.01` at its own field, and at the union when it is also the implicit case. Say so in both deltas. Otherwise, record the choice in the design.

### 🔴 Open - RF7 A case's `%` can disagree with its own field's type, silently
- **Severity:** Low
- **Confidence:** High for the behavior
- **Evidence:** With `| relative { fraction: Rate } units { % }`, `w=50%` stores 50 and `<U.relative fraction=50% />` stores 0.5. This change makes a type such as `Rate` the way to say "fraction", so a clause without a factor on such a case is an easy slip. Decision 4 discusses the case only with a `float64` field, where nothing tells.
- **Recommendation:** In `validate_units_clauses`, report a unit that the case and its field's type both list with different factors.

### 🔴 Open - RF8 `rate + 10%` is stored as a fraction where `%` means something else
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it is unwanted
- **Evidence:** With `half: Rate`, `width={half + 10%}` is `Length.px` with 0.6, `<Length.percent value={half + 10%} />` is 0.6 percent, and `c.rgb(half + 10%, 0, 0)` has a red of 0.6 out of 255. `{half * 110%}` is an error at each. "Suffixes work beside operators" says that there "a percentage read as the fraction SHALL be an error", in the arithmetic written there. The `implicit-union-cases` delta allows a sum whose "units come from the other operand". The two can be read against each other.
- **Recommendation:** Decide which it is. Either also report a `%` read by an operand's `%=0.01` at such a site, or state in `unit-literals` that only a percentage beside `*` or `/` is meant.

### 🔴 Open - RF9 The language protocol still documents the old rule
- **Severity:** Low
- **Confidence:** High
- **Evidence:** packages/language-protocol/src/index.ts:520-521: "A floating-point type with none takes `%` as hundredths, which is not listed." It is the published type a viewer or editor author reads.
- **Recommendation:** Delete the sentence.

### 🔴 Open - RF10 The graphics preview fixtures are not regenerated
- **Severity:** Medium
- **Confidence:** High that they are unchanged; the CI failure was not run here
- **Evidence:** Task 2.2 is open for this. `@nx/color` and `@nx/graphics` changed, and nothing under crates/nx-graphics-skia/fixtures/revisions did. Their manifests hold a program fingerprint that specs/env-future.md:247 says must follow such an edit, and scripts/check-graphics-preview.py:80 compares them. The conformance corpus half of the task is done.
- **Recommendation:** Regenerate both `manifest.json` files where Skia runs, or from the CI job's log, and tick 2.2.

## Questions
- RF3: in a product, should `channel ?? 20%` take the units of `channel`, or be an error?
- RF8: is a sum of a fraction and a percentage meant to be allowed at a `Length`?

## Summary
- The rule itself holds. A plain number, a place with no type and `object` refuse `%` everywhere it was tried, across files, inheritance, defaults, state, environment values, lists, ranges and type arguments, with one error at the literal.
- The open points are at the edges: advice that is wrong inside a percentage case (RF1, RF2), and `??` or `if` beside an operator (RF3).
