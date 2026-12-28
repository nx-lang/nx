# Review: limit-percent-to-declared-types

## Scope
**Reviewed artifacts:** proposal.md, design.md, tasks.md, and the deltas for unit-literals, implicit-union-cases, color-library, design-tokens, graphics-library, math-library and viewer, each compared with its main spec  
**Reviewed code:** `git diff origin/main...HEAD` at d7f5508: crates/nx-types, nx-hir, nx-syntax, nx-language-service, nx-program/src/std, packages/viewer, the playground, website, nx-grammar.md and specs/future.md. The conformance corpus was skimmed.  
**How it was tried:** about 180 small programs through the built wasm SDK (compile, then evaluate with the TypeScript runtime), six two-file workspaces, the viewer's edit targets, the website's code block check, and `cargo test -p nx-types --test unit_literals --test implicit_cases`.

In the examples, `Length = | auto | implicit px { value: float64 } units { px } | percent { value: float64 } units { % }`, `Rate = float64 units { %=0.01 }`, `Channel = float64 units { %=2.55 }`, and `part` and `price` are `float64`.

## Findings

### ✅ Verified - RF1 In a sum at the number of a percentage case, the error offers the value that is wrong by 100
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `<Length.percent value={100% - 20%} />` reports "for the number 1, write `1`" and "for the number 0.2, write `0.2`". An author who follows it gets 0.8 percent. `{50% + 10}` and `{part + 50%}` there do the same. Design decision 1 says the message offers `50` inside such a case, "since `0.5` would be half a percent". Only the last branch of `read_suffix` looks at `in_percent_case` (crates/nx-types/src/infer/units.rs:661). A sum gets `UnitSite::Beside`, whose branch (units.rs:575) always offers the fraction.
- **Recommendation:** Use the `in_percent_case` wording in the `Beside` branch too, where the percentage belongs to the value itself. A condition inside it, `{if part > 50% { 1 } else { 2 }}`, does want `0.5` and gets it today. Extend `the_number_of_a_percentage_case_takes_no_percentage` with a sum.
- **Verification:** Fixed. `{100% - 20%}`, `{50% + 10}`, `{part + 50%}`, `{-(1 - 20%)}`, a sum with `s.plain ?? 20%` and a case's own default all offer the case's number (`100`, `20`, `50`). The condition `if part > 50%` inside it still offers `0.5`.

### ✅ Verified - RF2 A case whose `%` has a factor is told to drop the suffix, which stores a number 100 times too large
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** With `type Rel = | auto | relative { fraction: float64 } units { %=0.01 }`, `w=50%` stores 0.5. `<Rel.relative fraction=50% />` reports "the number of a percentage is written without its suffix, as `50`", and `fraction=50` then compiles and stores 50. The message takes the written digits (units.rs:661-665), and `percent_case_values` keeps no factor (infer.rs:5876, 8961).
- **Recommendation:** Keep the case's factor for `%` beside each value, and offer the number times that factor: `50` for `units { % }`, `0.5` for `units { %=0.01 }`. Add a test.
- **Verification:** Fixed. At `units { %=0.01 }`, `fraction=50%`, `{1 - 50%}`, `{part + 50%}` and a field default offer `0.5`; at `units { % }` they offer `50`.

### ✅ Verified - RF3 A default for a percentage, `discount ?? 20%`, isn't read by the units of the value it stands in for
- **Severity:** Medium
- **Confidence:** High for the behavior; what the product form should do is a design choice
- **Evidence:** Two results of one cause: a pending `??`, `if` or match is not searched for a typed part.
  - A sensible program is rejected. With `type Sale = { price: float64  discount?: Rate }`, `{ s.price * (1 - (s.discount ?? 20%)) }` reports "`20%` takes the units of the value beside it, and `int` lists no `%`". The value beside it is a `Rate`, which lists `%`. `{(s.discount ?? 20%) + 1}`, `{(s.discount ?? 20%) > 0.5}` and `{price * (1 - if member { half } else { 20% })}` fail the same way. By the old code these were 0.2. Design decision 2 says a sum with a value in it is an error "unless that value's type lists `%`".
  - A percentage gets a value its author didn't mean, silently. With `c?: Channel`, `{2.0 * (s.c ?? 20%)}` reads 20% as 0.2, beside a value where 20% is 51. `{(s.c ?? 20%) + ch}` reads it as 51, and so does `{2.0 * (ch + 20%)}`. `{2.0 * if yes { ch } else { 20% }}` is 0.2 too.
  - Causes: `first_operand` (units.rs:440) reads an operand's recorded type, which is `PendingUnits` for these forms, so `chain_units` and `chain_site` fall to the `1`. `resolve_units` hands `Scaling` to both sides of the form unchanged.
- **Recommendation:** When an operand is pending, look for the first type with units among the parts that make up its value (`valued_parts`, without going into products), and read the form's percentages by it. Do it for the operands of a sum, a comparison and a product, and add that to "Suffixes work beside operators", whose text today requires 0.2 in the product. At the least, name the right type in the message. Add tests for `??` and `if`.
- **Verification:** Fixed for every program listed, by evaluation: `s.price * (1 - (s.discount ?? 20%))` is 40, `(s.discount ?? 20%) + 1` is 1.2, `(s.discount ?? 20%) > 0.1` is true, the `if` form is 40 and `2.0 * (s.c ?? 20%)` is 102. A match, a call result (`2 * (get() ?? 20%)`), nested forms and types from another file work too. The way it was done breaks comparisons with a range (RF11), and the other side of a comparison doesn't get the same reading (RF12).

### ✅ Verified - RF4 A negated sum, `price * -(1 - 20%)`, is rejected
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `{price * (1 - 20%)}` and `{price * -20%}` work. `{price * -(1 - 20%)}` and `{-(1 - 20%) * price}` report "`int` lists no `%`". `Expr::UnaryOp` types its operand with `infer_expr`, a site with no type (infer.rs:1134), so the product never reaches the sum. `valued_parts` lists `Neg`, so `is_written_number` was meant to allow it.
- **Recommendation:** Let a pending operand pass through `Neg` to the site around it, in `infer_expr` and `resolve_units`. Add the form to the spec's list or a scenario.
- **Verification:** Fixed. `price * -(1 - 20%)` and `-(1 - 20%) * price` are -40, and a double negation is 40. At a site, `{-(1s + 50ms)}` is -1050, `{-(33.3%)}` at a `float32` rate equals `-0.333`, and `{-(50%)}` still breaks a 0 to 1 range at compile time. `!foo`, `-foo` and `-auto` report the unknown name once.

### ✅ Verified - RF5 Two messages give advice that is missing or doesn't work
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `let keep = {1 - 20%}` reports "`20%` takes the units of the value beside it, and `int` lists no `%`". It offers nothing, and the `int` is a literal the author didn't give a type. `{1.0 - 20%}` offers `0.2`.
  - At a `float32` field the message suggests `type Fraction = float64 units { %=0.01 }` (units.rs:671). A `Fraction` is then not accepted at that `float32` field: "float64 does not convert to float32 without loss".
- **Recommendation:** Beside a written integer literal, offer the fraction or the "Nothing here says" message. Put the site's own base type in the suggested alias; `base` is at hand there.
- **Verification:** Fixed for the programs listed. `{1 - 20%}` and `{1.0 - 20%}` ask for a type and offer `0.2`, and the alias has the site's width at `float32` and at `float32 where in 0.0..=1.0`. The `int` wording is left in one form (RF13).

### ✅ Verified - RF6 A union whose `%` is hundredths still refuses a percentage that scales
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it should change
- **Evidence:** With `| auto | implicit relative { fraction: float64 } units { %=0.01 }`, both readings of `{part * 50%}` are the same: the implicit case, in hundredths. It is an error that asks for "the case". `<Rel.relative fraction={part * 50%} />` says "the value is itself a percentage", though the field stores fractions. The numeric check exempts the factor 0.01 (`own_percent`, units.rs:184), and `percent_at_union` (implicit.rs:579) and `percent_case_values` don't. The spec names every "union with a case that lists `%`", so the code follows it. The same union with `fraction: Rate` and no clause on the case accepts all of these.
- **Recommendation:** Exempt a case that lists `%=0.01` at its own field, and at the union when it is also the implicit case. Say so in both deltas. Otherwise, record the choice in the design.
- **Verification:** Fixed. `{part * 50%}` at that union is `Rel.relative` with 0.125, as it is at the field, also with `fraction: Rate` and with the union in another file. A union whose `%=0.01` case is not the implicit one still reports it. Both deltas and the design say so.

### ✅ Verified - RF7 A case's `%` can disagree with its own field's type, silently
- **Severity:** Low
- **Confidence:** High for the behavior
- **Evidence:** With `| relative { fraction: Rate } units { % }`, `w=50%` stores 50 and `<U.relative fraction=50% />` stores 0.5. This change makes a type such as `Rate` the way to say "fraction", so a clause without a factor on such a case is an easy slip. Decision 4 discusses the case only with a `float64` field, where nothing tells.
- **Recommendation:** In `validate_units_clauses`, report a unit that the case and its field's type both list with different factors.
- **Verification:** Fixed. `{ fraction: Rate } units { % }` is `invalid-units`, also through an alias of an alias, a narrowed type, an implicit case and an imported type. The same factor spelled another way (`s=1000.0` and `s=1000`) and units that only one of them lists are accepted.

### ✅ Verified - RF8 `rate + 10%` is stored as a fraction where `%` means something else
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it is unwanted
- **Evidence:** With `half: Rate`, `width={half + 10%}` is `Length.px` with 0.6, `<Length.percent value={half + 10%} />` is 0.6 percent, and `c.rgb(half + 10%, 0, 0)` has a red of 0.6 out of 255. `{half * 110%}` is an error at each. "Suffixes work beside operators" says that there "a percentage read as the fraction SHALL be an error", in the arithmetic written there. The `implicit-union-cases` delta allows a sum whose "units come from the other operand". The two can be read against each other.
- **Recommendation:** Decide which it is. Either also report a `%` read by an operand's `%=0.01` at such a site, or state in `unit-literals` that only a percentage beside `*` or `/` is meant.
- **Verification:** Fixed: it is now an error at a union, inside a percentage case, at a `Channel`, in a `with`, in an argument and at a range of `Channel`, once for each literal. `unit-literals`, `implicit-union-cases`, the design and the website agree.

### ✅ Verified - RF9 The language protocol still documents the old rule
- **Severity:** Low
- **Confidence:** High
- **Evidence:** packages/language-protocol/src/index.ts:520-521: "A floating-point type with none takes `%` as hundredths, which is not listed." It is the published type a viewer or editor author reads.
- **Recommendation:** Delete the sentence.
- **Verification:** Fixed. The sentence is gone, and no other source or page states the old rule.

### ✅ Verified - RF10 The graphics preview fixtures are not regenerated
- **Severity:** Medium
- **Confidence:** High that they are unchanged; the CI failure was not run here
- **Evidence:** Task 2.2 is open for this. `@nx/color` and `@nx/graphics` changed, and nothing under crates/nx-graphics-skia/fixtures/revisions did. Their manifests hold a program fingerprint that specs/env-future.md:247 says must follow such an edit, and scripts/check-graphics-preview.py:80 compares them. The conformance corpus half of the task is done.
- **Recommendation:** Regenerate both `manifest.json` files where Skia runs, or from the CI job's log, and tick 2.2.
- **Verification:** Still open, on purpose: the values come from a CI job. Nothing under crates/nx-graphics-skia changed, and task 2.2 is unticked.
- **Fix:** Both manifests have the values that the `linux-native` job of commit 7f1c3b7 printed. The library sources haven't changed since.
- **Verification:** Verified as far as it can be here (no Skia). Applying the 24 differences that the CI log lists for each fixture to the old manifests gives exactly the two new ones, every old value matched, and neither list reached the script's limit of 40. No library source has changed since that job's commit. Only a new CI run can show that the check passes.

## Questions
- RF3: in a product, should `channel ?? 20%` take the units of `channel`, or be an error? *It takes the units, as beside `+`.*
- RF8: is a sum of a fraction and a percentage meant to be allowed at a `Length`? *No, it is an error, as scaling is.*

## Summary
- The rule itself holds. A plain number, a place with no type and `object` refuse `%` everywhere it was tried, across files, inheritance, defaults, state, environment values, lists, ranges and type arguments, with one error at the literal.
- The open points are at the edges: advice that is wrong inside a percentage case (RF1, RF2), and `??` or `if` beside an operator (RF3).

## New Findings Discovered During 2026-12-28 04:58 Verification
Tried at 52ad4ff with about 210 programs through the wasm SDK built from it, and the same programs through the published 0.15.0 packages to see what changed. Here `Dur = float64 units { ms s=1000 }`, `Px = float64 units { px }`, `s` is a `Sale` with `discount?: Rate`, `c?: Channel` and `plain?: float64`, all empty, and `half: Rate` is 0.5.

### ✅ Verified - RF11 A comparison with a range is rejected when a bound has units
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** With `let d: Dur = 500` and `let r: <Range T=Dur/> = {0s..1.5s}`, `{r == (0s..d)}` and `{(0s..d) == r}` compile in 0.15.0. Now each is "Nothing here says what `s` means in `0s`; add a type annotation". `{r == (0%..half)}` fails the same way, while `{r == (0s..1.5s)}` works. `infer_operand` (crates/nx-types/src/infer/units.rs:430) finds `Dur` in the pending range and resolves the whole range at `UnitSite::Type(Dur)`. `resolve_units` finds no range type there and gives the bounds `Untyped`. The type of the other side, which `operand_site` used to give, is never used.
  The same order hides a union on the other side: with `w: Length` and `sp: Px`, `{w == if yes { auto } else { sp }}` now says "Undefined identifier 'auto'", and with `50%` in place of `auto`, that `float64` has no unit `%`. Both compiled before, though a comparison of a `Length` with a plain number alone is an error anyway.
  "Suffixes work beside operators" says that in a comparison a suffixed literal takes the type of the other side.
- **Recommendation:** In a comparison, let the other side's type come first where it declares units or isn't a number, and use a value inside the form only when it doesn't. Don't read a range by the type of its bound. State the order for comparisons in the requirement. Add tests with a range on each side.
- **Fix:** In a comparison the other side's type comes first where it is a range or a union, and a range isn't searched for a typed bound. Tests for a range on each side are in nx-api's `unit_literal_tests`, where the prelude exists.
- **Verification:** Fixed. `r == (0s..d)`, `(0s..d) == r`, `!=`, a sum as a bound, `rr == (0%..half)`, a range inside `if` or `??` beside a range, and both comparisons with a union give what 0.15.0 gave. The requirement states the order.

### ✅ Verified - RF12 `(discount ?? 20%) > 10%` is rejected, and the number it offers can be wrong
- **Severity:** Medium
- **Confidence:** High for the behavior; Medium that the spec already requires more
- **Evidence:** `{(s.discount ?? 20%) > 10%}`, `{(s.discount ?? 10%) == 10%}`, `{if (s.discount ?? 0%) > 0% { … }}` and `{(s.discount ?? 10%) % 5%}` report that the value beside the literal is a `float64` that "lists no `%`". The left literal was just read as a `Rate`, `{(s.discount ?? 20%) + 10%}` works, and `{(s.discount ?? half) > 10%}` does too. All four were right in 0.15.0. A user of the library meets it as `(o ?? 100%) < 50%` with `o?: design.Opacity`.
  With `c?: Channel`, `{(s.c ?? 20%) >= 50%}` says "for the number 0.5, write `0.5`", next to a value where 50% is 127.5. Following it compares with 0.5 out of 255. `s` is hit too: `{(o ?? 1s) > 2s}` is an error at `2s`.
  Cause: the resolved form's type joins `Rate` with the literal's bare `float64`, so its units are gone when `operand_site` looks at it. The website says that beside a comparison "a suffix takes the units of the other operand", and that a default takes those of the value it stands in for.
- **Recommendation:** Let `operand_site` use the units found in the other operand's form (`chain_units`) when its joined type has none. The same change could cover a sum, `{(half + 10%) > 50%}`, which is an error now and was right in 0.15.0; if that stays, say so in the spec, since `{d + 1s > 2s}` has always been one.
- **Fix:** `operand_site` also gets the units found in the other operand's sum or form, so all the listed forms and `(half + 10%) > 50%` are accepted. The spec says so.
- **Verification:** Fixed for every program listed, by evaluation, `s` and `ms` too: `(o ?? 1s) > 2s` is false, `(s.c ?? 20%) >= 50%` compares 51 with 127.5, `(half + 10%) > 50%` is true, and `(o ?? 100%) < 50%` works with `design.Opacity`. A default that is a plain number, `discount ?? 0`, still loses the units (RF15), and a default for a union or a range isn't covered (RF16).

### ✅ Verified - RF13 Three messages still describe another place than the one written
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `{price * (1 - (s.plain ?? 20%))}` says "the value beside it, and `int` lists no `%`" and offers no number. The value that matters is `s.plain`, a `float64`, and the `int` is the written `1`. RF5 was about the same wording. `{price * (s.plain ?? 20%)}` scales, so an author can well write this.
  - `let label(): string = {1 - 20%}` says "Nothing here says what `%` means" and "add a type annotation". There is one, and "The site's type gives a suffix its meaning" says that such an error names the site's type, as it does for `{20%}` there. The same happens at a union with no implicit case.
  - `{-if yes { 12px } else { 5px }}` at a `Length` says the number "cannot be part of a sum here". There is no sum.
- **Recommendation:** In `chain_site`, skip written literals when looking for the number to name, also inside a form. Keep a non-numeric site's type for the message when a sum has only written numbers. Word the `Summand` message for arithmetic in general.
- **Fix:** The number a message names is never a written literal, a type that is there is named, and the message says "calculation".
- **Verification:** Fixed. The sum in a product names `float64` and offers `0.2`, `string` and the union are named, and `-if …` says "calculation". Two other messages are in RF18.

### ✅ Verified - RF14 Two texts don't match what happens
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - The website's types page says without limits that "A default takes the units of the value it stands in for". `let off(x: Sale) = { x.discount ?? 20% }` and `let d = {s.discount ?? 20%}` are errors that say nothing gives `%` a meaning. In 0.15.0 they were 0.2, and `{(x.discount ?? 20%) + 0}` is accepted now. The spec requires the error, since the site has no type, and the design limits the rule to "in a calculation".
  - Design decision 1 quotes "`x` takes no percentage, because its type `float64` lists no `%`. For 0.5, write `0.5`…". The checker says "`float64` has no unit `%`, so it does not take `50%`; for the number 0.5, write `0.5`; …". Decision 3's quote was brought up to date in this commit.
- **Recommendation:** Say "in a calculation" on the website and that alone it needs a type, or read such a default by its value everywhere. Quote the real message in decision 1.
- **Fix:** The website limits the rule to calculations and comparisons, and decision 1 quotes the real message.
- **Verification:** Fixed. The website says "In a calculation or comparison" and that a default alone needs a type, which is what happens. Decision 1 quotes the message word for word.

## New Findings Discovered During 2026-12-28 05:12 Verification
Tried at 5b4b9a2 with about 190 programs through the wasm SDK built from it and through the published 0.15.0 packages, and with 55,000 random expressions, about a third of them not valid syntax, for crashes and two errors about one literal (none). The names are those of the last round, with `r` a `<Range T=Dur/>` and `s.l`, `s.r` and `s.rel` an empty `Length?`, range and `Rel?`.

### ✅ Verified - RF15 A value with units loses them behind a plain default or a minus: `(discount ?? 0) > 10%`
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** `??`, `if` and match are searched for a typed value only while they hold a suffixed literal. With a plain number in its place, the joined type is a bare `float64`:
  - `{(s.discount ?? 0) > 10%}`, `{(s.discount ?? 0) + 10%}`, `{price * (1 - (s.discount ?? 0) - 10%)}` and `{if yes { half } else { 0 } > 10%}` say that the value beside the literal is a `float64` that lists no `%`. All were right in 0.15.0, and `{(s.discount ?? 0%) > 10%}` works. `?? 0` and `?? 1` are the usual defaults: `(o ?? 1) < 50%` fails with `o?: design.Opacity`.
  - `{(s.c ?? 0) >= 50%}` offers `0.5` where 50% is 127.5. `{(s.o ?? 0) > 1s}` is an error too, as it was.
  - At a type with other units it is silent. `let x: Channel = {(s.discount ?? 0) + 10%}` adds 25.5 to a fraction, though `{(s.discount ?? half) + 10%}` there is the error of RF8. `let x: Rate = {(s.c ?? 0) + 10%}` adds 0.1 to a channel, and with `?? ch` it adds 25.5.
  - A negation does the same: `{-half + 10%}`, `{-half < 10%}` and `{-(half + 10%) < 10%}` are errors, while `{-(s.discount ?? 20%) < 10%}` works.

  Cause: `first_operand` (crates/nx-types/src/infer/units.rs:482) goes into a form only when its type is `PendingUnits`. "Suffixes work beside operators" says that an operand that is `if`, match, `??` or another of the forms "counts by the values in it", and a negation is one of the forms.
- **Recommendation:** In `first_operand`, when an operand's own type has no units, search the parts of every form and of a negation, pending or not. Don't go into products or ranges. Add tests with `?? 0`, `else { 0 }` and `-half`, also at a `Channel`.
- **Fix:** Forms, negations and sums are searched for a value with units whether or not they hold a suffixed literal.
- **Verification:** Fixed. Every program listed gives the value or the error it should, by evaluation: `(discount ?? 0) > 10%`, `if yes { half } else { 0 } > 10%`, `price * (1 - (discount ?? 0) - 10%)` (45), `-half + 10%` (-0.4), `-(half + 10%) < 10%`, and `s` with `?? 0`. `(s.c ?? 0) >= 50%` compares with 127.5. At a `Channel`, `(s.discount ?? 0) + 10%` and `-half + 10%` are the error of RF8, and `(s.c ?? 0) + 10%` at a `Rate` is 25.5, as `ch + 10%` is.

### ✅ Verified - RF16 A default for a union or a range isn't read by it beside another literal: `(width ?? 12px) == 12px`
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it should change here
- **Evidence:** `{(s.l ?? 12px) == 12px}` and `{(s.r ?? (0s..d)) == (0s..1.5s)}` report every literal in them with "Nothing here says what … means", though the left side is a `Length` or a range of `Dur`. These failed in 0.15.0 as well. `{(s.rel ?? 50%) == 50%}` and `{(0%..half) == (0%..half)}` were right there and are errors now. It is RF12 for unions and ranges: both sides are pending, and `chain_units` finds only types with units of their own. The requirement now says that the literal takes the type of the other side, "which for equality MAY be a union or a range", with no exception for this.
- **Recommendation:** When both sides of `==` or `!=` are pending, look in each form for a value that is a union or a range too, and read both sides by it. Or state the limit in the requirement.
- **Fix:** Where both sides of `==` or `!=` are pending, a union or a range among their values gives both their type. Two ranges that are both written in place stay an error, and the requirement says so.
- **Verification:** Fixed for every program listed, by evaluation, also with a value present: with `l=50%`, `(l ?? 12px) == 50%` is true. `!=`, `if` and match in place of `??`, `auto` beside a default, and unions without units work too. `(0%..half) == (0%..half)` is an error, as the requirement says. One sentence of the requirement claims more than the code does (RF19).

### ✅ Verified - RF17 An unknown name or field in a comparison brings errors about the percentages beside it
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `{(s.discont ?? 20%) > 10%}`, a misspelled field, gives the right error and then "Nothing here says what `%` means" at `20%` and at `10%`. `{undefinedx > 10%}` and `{undefinedx + 20%}` give one extra error. In 0.15.0 each had one error. `{s.discont > 10%}` still has one. `chain_site` keeps quiet beside an operand of unknown type in a sum, but `operand_site` returns `Untyped` for a pending operand without looking for one, and a name that isn't resolved yet is pending, not an error.
- **Recommendation:** Treat an operand whose form holds an error or an unresolvable name as `Type::Error` in `operand_site`, as `chain_site` does for a sum, and count an unresolvable name as one there.
- **Fix:** An operand that is an error or an unresolvable name silences the literals beside it, in a comparison as in a sum.
- **Verification:** Fixed. All four programs give one error each. No silenced literal can go unreported: when a program has no other error, `check.rs` reports each suffixed literal that was left without a value, for example in `(Rate ?? 20%) > 10%`, where `Rate` is a type.

### ✅ Verified - RF18 Two messages are wrong or lost their advice
- **Severity:** Low
- **Confidence:** High
- **Evidence:**
  - `{("" + half) == 10%}` says only "Cannot compare types string and float64". It used to say that a `string` is expected and to suggest `"10%"`, as `{("" + n) == 10%}` still does. In `operand_site`, the arm for the other side's units (units.rs:459) isn't limited to numbers, so it takes `half`'s type out of a string. The requirement says the literal takes the type of the other side.
  - At `type Theme = | light | dark`, `let t: Theme = {1 - 20%}` says "only on its own can a number with a unit be a `Theme`". It can't on its own either. The new `Summand` without a field is used for every union, also one with no units.
- **Recommendation:** Use the other side's units only where it is a number or pending. For a union with no units, keep the site, so that the message is the one for `{20%}` there.
- **Fix:** The other side's units are used only where it is a number, and a union with no units keeps the message it has for a single literal.
- **Verification:** Fixed. `("" + half) == 10%` expects a `string` and suggests `"10%"`, on either side. At `Theme`, `{1 - 20%}` says that `Theme` has no unit `%`, as `{20%}` does.

## New Findings Discovered During 2026-12-28 05:28 Verification
Tried at 937f888 with about 300 programs, and with about 140,000 random expressions, through the wasm SDK built from it, through one built from 5b4b9a2, and through the published 0.15.0 packages. The names are those of the last rounds.

### ✅ Verified - RF19 The operator requirement says more than the code does in two places
- **Severity:** Low
- **Confidence:** High for the behavior
- **Evidence:** Both are in "Suffixes work beside operators".
  - "Where both sides of an equality hold suffixed literals, a union or a range among their values SHALL give both their type." `operand_site` (crates/nx-types/src/infer/units.rs:454 and 472) looks for a number with units first, on both sides, so a union beside one doesn't decide. `{(s.l ?? 12px) == (s.discount ?? 50%)}` says that `float64` has no unit `px`. With `l` a `Length` of 12px and `sp` a `Px`, `{(if yes { l ?? 12px } else { sp }) == 12px}` reads both literals as plain numbers and is false. 5b4b9a2 did the same; the sentence is new.
  - "a product and a range don't count". A remainder doesn't either: `{(half % 10%) > 5%}` and `{5% + (half % 10%)}` are errors, and so is `{d % 1s > 400ms}`. The first two were right in 0.15.0. The same requirement lists the remainder with `+` and `-` for how a literal takes its units, so a reader would expect it to count like a sum.
- **Recommendation:** Limit the first sentence to values where no number has units, and add the remainder to the second.
- **Fix:** Both sentences say so now.
- **Verification:** The requirement's text matches the behavior that the finding describes. No code changed.

## New Findings Discovered During 2026-12-28 07:17 Review of Percentage
Reviewed commit eb4732d alone. Tried with about 200 programs through `validate_workspace`, `nxlang run`, `typegen` and `codegen` built from it, and the same `typegen` and link checks through a build of its parent, 121b4c2, to see what changed.

### ✅ Verified - RF20 C# typegen turns a dependency's or a file's own `Percentage` into `double`
- **Severity:** High
- **Confidence:** High
- **Evidence:** The prelude's alias is found by name alone, where the name may belong to another module.
  - Library `dep` has `export type Percentage = { v:float64 }`, `export type X = Percentage` and `export type Xs = Percentage+`. Library `app` has `import { X, Xs } from "../dep"` and `export type B = { a:X b:Xs }`. C# for `app` is now `public double A` and `public double[] B`. The parent gave `global::Nx.Dep.Percentage` and `global::Nx.Dep.Percentage[]`, which are right. The same happens when `dep` doesn't export its `Percentage`. With `export type Percentage = string` in `dep`, `b:Xs` becomes `double[]`. Importing `Percentage` by name beside `X` gives the right type.
  - One file with `type Percentage = { v:float64 }`, not exported, and `export type Bill = { tax:Percentage }` now gives `public double Tax` in C#, and in TypeScript `export type Percentage = number` with `tax: Percentage`. The parent named an undeclared `Percentage`, which at least doesn't compile.
- **Verification:** Fixed. With `Percentage` a record in `dep`, exported or not, `a:X`, `b:Xs` and an alias of `Xs` have `dep`'s type, and `own:Percentage` beside them is `double`. A `private` one in a peer file hides nothing, so the prelude's `double` is right there. A file's own unexported `Percentage` is no longer `double` or `number` in either language. With `export type Percentage = string` in `dep`, `b:Xs` is `global::Nx.Dep.Percentage[]`, which C# doesn't generate; any other alias name gives the same, from before this change.

  The output compiles and has the wrong type, with no warning. The spec says that a module's own type under a prelude name is rendered as its own. The places are `csharp_imported_alias_target_name` (crates/nx-cli/src/typegen/languages/csharp.rs:2147), which asks the importing module what the name means, `imported_alias_target_uses_dependency_namespace` (csharp.rs:2227), and `prelude_declaration` (crates/nx-cli/src/typegen/model.rs:1103), which knows only exported declarations. `Range` has the same flaw from before (`NxRange` for a dependency's own `Range`), but `Percentage` is a likelier name to have, and this is a regression for it.
- **Recommendation:** Decide by where the name resolves in the module that wrote it. The dependency's namespace has that (`PreparedNamespace`, as `resolve_inherited_type_name` uses it), so an imported alias's target can be marked as the prelude's or not when it is collected. Count unexported declarations as hiding a prelude name. Add tests for a dependency with its own `Percentage`, exported and not.
- **Fix:** What a name in an imported alias means is now read from the names of the module that wrote it: an alias of the prelude's is replaced by what it stands for, and a record of the prelude's is marked (`CachedAliasTarget`). Each generated module also knows which prelude names something else holds there, exported or not. `Range` had the same two flaws and is fixed with it. Test `an_imported_alias_means_what_its_own_library_says`, and an unexported `Percentage` in `a_library_s_own_percentage_hides_the_prelude_s`.

### ✅ Verified - RF21 C# typegen names a type that doesn't exist when the importing library has its own `Percentage`
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** The reverse of RF20. Library `dep` has `export type X = Percentage` and `export type Xs = Percentage+`, over the prelude's. Library `app` imports both and declares `export type Percentage = { v:float64 }`. C# for `export type B = { a:X b:Xs }` in `app` is `public global::Nx.Dep.Percentage A` and `global::Nx.Dep.Percentage[] B`, and `dep` generates no such type. `prelude_declaration` returns nothing because `app` hides the name, though `X` was written in `dep`. "Through a dependency's alias of it too" in the `cli-code-generation` requirement asks for `double`.
  An inherited field has the same problem: with `export abstract type Base = { rate:Percentage }` in `dep` and `export type D extends Base = { n:int }` in that `app`, `D_update.Rate` is typed with `app`'s own `Percentage` record in both languages.
- **Recommendation:** The fix for RF20 covers the alias. For an inherited field, replace a name that resolves to a prelude alias with the alias's target when the module's own name hides it.
- **Fix:** The alias is covered by RF20. An inherited `Percentage` becomes `float64` where the module has another one. An inherited `Range` can't be replaced that way, so it gives a warning that says what hides it. Also, a dependency's own `Percentage`, reached through an inherited field, no longer takes the plain name from fields that mean the prelude's.
- **Verification:** Fixed. `X`, `Xs`, an alias of `X`, `Percentage where …` and `<Range T=Percentage/>` from `dep` are `double` and `NxRange<double>`, with and without a `Percentage` in `app`. An inherited `Percentage` becomes `double` and `number` where a declaration or an import hides the name, also for a base in the same library, and an inherited `Range` gives the new warning. The companions of `Range` are not covered (RF30).

### ✅ Verified - RF22 A `Percentage` field inherited from another module gives a false warning in typegen
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** One library with `export abstract type Base = { rate:Percentage }` in `a.nx` and `export type B extends Base = { n:int }` in `b.nx`. `nxlang typegen`, in both languages, prints "Update companion 'B_update' inherits field 'rate' typed 'Percentage' from a base declared in another module, and it resolves to a declaration in '@nx/prelude.nx', which belongs to no loaded library; the generated code will not resolve it". The generated code is right: `NxOptional<double> Rate`, and `rate?: Percentage` with the import. There is one warning for each such field, and for a base in a dependency too. `Range` did this before, but an alias of the library's own doesn't, and a shared base with a percentage is ordinary.
- **Recommendation:** In `resolve_inherited_type_name` (crates/nx-cli/src/typegen/model.rs, about line 1790), accept a name whose origin is the prelude as it is. That fixes `Range` too. Add a test that no warning is given.
- **Fix:** A name that is the prelude's stays as it is, with no warning. Test `an_inherited_prelude_type_is_generated_without_a_warning`.
- **Verification:** Fixed. No warning for `Percentage`, `Percentage+`, `<Range T=Percentage/>`, `Range.Update` and `Range.Property` inherited from a dependency, nor for the first two and `<Range T=int/>` from a peer.

### ✅ Verified - RF23 The warning's advice is an error at a type with a range
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** With the documented `type Progress = Percentage where in 0.0..=1.0`, `let p: Progress = 20` reports two things at `20`: the warning "`20` is 2000% here; write `2000%`, or `20%` if that is what you mean", and the error that `20.0` is outside the constraint. The first advice, `2000%`, is a `constraint-violation` as well. `-0.5` says only "write `-50%`", which is one too. It is the most likely mistake at the most likely type built on `Percentage`.
- **Recommendation:** Offer only spellings whose value the constraint accepts: at `Progress`, "`20` is 2000% here; write `20%` if that is what you mean". Where none fits, give the constraint's error alone. The tests try only 0.5 at such a type.
- **Fix:** The warning offers only percentages that every type expected of the number accepts, and gives way to the constraint's error where there is none.
- **Verification:** Fixed. At `Progress`, `20` offers only `20%`, `1` offers both, and `-0.5` and `200` have the constraint's error alone. The same at a narrower type built on `Progress`, at `Percentage where >= 1.0`, in a fallback, an argument, a value by position and an implicit case with a constraint.

### ✅ Verified - RF24 At a union where another case lists `%`, following the warning changes the case
- **Severity:** Low
- **Confidence:** High
- **Evidence:** With
  ```nx
  type Len =
    | implicit part { value: Percentage }
    | percent { value: float64 } units { % }
  ```
  `let a: Len = 0.2` is `<Len.part value=0.2 />` and warns "`0.2` is 20% here; write `20%`". `20%` there is `<Len.percent value=20.0 />`, another case with another number, and nothing is reported. `read_value_at_union` (crates/nx-types/src/infer/implicit.rs:441) warns from the field's type without asking what `%` means at the union.
- **Recommendation:** Where a case other than the implicit one lists `%`, offer the case written out, `<Len.part value=20% />`, or don't warn. `percent_at_union` already finds this for `report_scaling`.
- **Fix:** The warning offers `<Len.part value=20% />` there.
- **Verification:** Fixed. The case is written out for a plain value, a list, a property, a negative number, a fallback and an implicit case declared as `part(value: Percentage)`, and what it offers is accepted with the same value. A union without another `%` case still offers `20%`.

### ✅ Verified - RF25 A default inside a calculation escapes: `price * (1 - (discount ?? 20))`
- **Severity:** Low
- **Confidence:** High for the behavior; Medium that it should warn
- **Evidence:** With `discount?: Percentage` left out and a price of 100, this is -1900, and nothing is reported. `(discount ?? 20) > 10%` is silent too. The spec leaves out "a number in arithmetic or in a comparison", but this 20 is the value that stands in for `discount`, not an operand. The types page says exactly that for the same expression: "a default takes the units of the value it stands in for", so `20%` there is 0.2. It also says that only 0 needs no `%`. `let d: Percentage = {discount ?? 20}` does warn.
- **Recommendation:** Warn of a number on the right of `??` whose left side is a `Percentage`, wherever it stands. If not, say so in the requirement and on the page.
- **Fix:** It warns: the right side of a `??` with a `Percentage` on its left counts wherever the result goes. The requirement and the design say so.
- **Verification:** Fixed for a calculation and a comparison: it warns once in products, sums, `x ?? y ?? 20`, `p?.at ?? 20`, and in the branches of `if` and match on the right. The warning also comes where the `??` is itself the value of another type, and its advice is wrong there (RF29).

### ✅ Verified - RF26 The warning misquotes whole numbers past 2^53, and what it offers can be an error
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `unsuffixed_numbers_in` (crates/nx-types/src/infer/units.rs) turns an integer into an `f64` before it is printed. `let p: Percentage = 9223372036854775807` says "`9223372036854776000` is 922337203685477600000% here; write `922337203685477600000%`". That is not the number written, and writing the advice is a `float-literal-not-exact` error. `9007199254740993` is quoted as `9007199254740992`. Both also have the right error, that the number isn't exact in a `float64`, so the warning only adds a wrong text. Other odd numbers read well: 0.07, 33.3, 1.0e300, -0.
- **Recommendation:** Build the `Decimal` from the integer itself, and don't warn when the number is already an error.
- **Fix:** The number is read from the integer itself, and one that a `float64` can't hold gets no warning.
- **Verification:** Fixed. 9007199254740992 is quoted as written, and 9007199254740993, its negative and 9223372036854775807 have only their own error. One corner is left, not worth a change: `1.0e23` offers a percentage that is a `float-literal-not-exact` error.

### ✅ Verified - RF27 The types page calls `done / all` a fraction, and for its own `int`s it is 0
- **Severity:** Low
- **Confidence:** High
- **Evidence:** sites/website/src/content/docs/reference/syntax/types.md:565 says "A calculated value such as `done / all` gets no warning, so it has to be a fraction already", below an example where `done` and `all` are `int`. `let used(done: int, all: int): Percentage = { done / all }` compiles with nothing reported, and `used(1, 4)` is 0.0, since `/` on whole numbers drops the rest. The example itself is right: it writes `1.0 * done / all`, without saying why.
- **Recommendation:** Name the example's expression in the sentence, and say that `done / all` alone would be 0 for whole numbers.
- **Fix:** The sentence names `1.0 * done / all` and says what `done / all` alone would give.
- **Verification:** Fixed. The sentence names `1.0 * done / all`, and what it says of `done / all` is right.

## Questions
- RF25: is a default in a calculation meant to be left out of the warning? **Answer:** No, it warns now.
- A type built on `Percentage`, such as `Progress`, can't have a visualizer: "it is an alias of a type that is not a primitive type". `type Progress = float64 where … units { %=0.01 }` can. Every alias of an alias has this limit, from before this commit. Should it be lifted now that the docs recommend building on `Percentage`? **Answer:** Later. It is in `specs/future.md` now.

## Summary
- The warning itself holds. It came once, at the right number, in every site and form tried: properties, defaults, arguments, returns, content, lists, ranges, `for`, `if`, match, `??`, `with`, `apply`, update records, spreads, environment values and `provide`, state, handlers, implicit cases, type parameters, and aliases across files. Own, imported and namespaced types called `Percentage` are left alone. Nothing crashed.
- Leaving the prelude's version at 1 is safe as far as tried. Images refer to prelude declarations by name, and none refers to `Percentage`, with or without debug data, in exports, unions, function types or a visualizer of `Percentage`. Images from this commit and its parent ran with the same results on both commits' TypeScript runtimes, with the built-in prelude and with the one emitted beside them. The Rust runtime of the parent wasn't tried. In the corpus's readable images only the prelude's fingerprint changed.
- Generated JavaScript and TypeScript ran and type-checked, apart from an older mismatch about function values. Hover and completion are right, and the pages' examples do what they say, except RF27.
- The open points are mostly in C# typegen, where the prelude's alias is found by name (RF20, RF21, RF22), and in the advice of the warning (RF23, RF24).

## New Findings Discovered During 2026-12-28 07:48 Verification
RF20 to RF27, and the merge of main with records and cases constructed by position (86d30db).

### ✅ Verified - RF28 A value by position in a `%` case is read as a plain number: `percent({part * 100%})` is 1
- **Severity:** High
- **Confidence:** High
- **Evidence:** With `type W = | implicit px(value: float64) units { px } | percent(value: float64) units { % }` and `part` 0.5:
  - `let w: W = percent({part * 100%})` is `<W.percent value=0.5 />`, half a percent, with nothing reported. So are `{W.percent(part * 100%)}` and `w == percent(part * 100%)`. `<W.percent value={part * 100%} />` is the error that the requirement "Suffixes work beside operators" asks for.
  - `percent(50%)` says "for the number 0.5, write `0.5`; if its values are percentages, use the type `Percentage`". `percent(0.5)` is half a percent. The element form says to write `50`. `percent(100% - 20%)` offers `1` and `0.2`, as in RF1.

  It comes from the merge. `percent_case_values` is filled for an element's properties (crates/nx-types/src/infer.rs:5908) and a case's defaults (infer.rs:9046), but not in `construct_case` and `construct` (crates/nx-types/src/infer/positional.rs), which came from main.
- **Recommendation:** In `construct_case`, record each argument in `percent_case_values` when the case lists `%`, before the arguments are checked. Repeat the tests for the number of a percentage case with the case written by position.
- **Fix:** A case constructed by position marks its values as its element does, so both forms give the same errors and the same advice. Test `a_case_by_position_reads_a_percentage_as_its_element_does`.
- **Verification:** Every form in the evidence is now the error its element gives, with the same advice: `percent({part * 100%})`, `W.percent(part * 100%)`, `w == percent(part * 100%)`, `percent(50%)` (offers `50`) and `percent(100% - 20%)` (offers `100` and `20`). It holds in a default, a list, an argument of a record or of another case by position, an `if` and a `??`. A case with `%=0.01` still scales, a field typed `Percentage` still takes `50%`, and in `three(a: float64, b: Channel, c: W)` each value is read by its own field.

### ✅ Verified - RF29 Where a fallback is itself the value of another type, the warning's advice is an error or another number
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** All with `x?: Percentage`. Each warns of `20` and says to write `2000%` or `20%`. There the suffix is read by the type of the place, as design decision 2 says, and not by `x`:
  - `let a(x?: Percentage): float64 = { x ?? 20 }`: `20%` is an error, `float64` has no unit `%`. The same at `float64 where in 0.0..=1.0`, at a type with `units { px }`, and in `let b(x?: Percentage) = { x ?? 20 }`, where nothing says what `%` means.
  - At `type Channel = float64 units { %=2.55 }`, `x ?? 20%` is 51, with nothing reported.
  - At the `W` of RF28, `x ?? 20` is `<W.px value=20 />` and `x ?? 20%` is `<W.percent value=20 />`, with nothing reported.
  - In `"a" + (x ?? 20)`, `20%` is an error.

  This is new with the fix for RF25, which warns for every `??` with a `Percentage` on its left. The requirement says that the warning offers only what is accepted there, and design decision 6 that it means the same.
- **Recommendation:** Warn of a fallback only where its suffix would be read as hundredths: in arithmetic, in a comparison, and at a type that expects or lists `%=0.01`. Or read the right side of `??` by its left side everywhere, which also makes `20%` work at a `float64` result; that changes the rule in `unit-literals`. Say the same in the requirement, whose last bullet covers every `??` now.
- **Fix:** The warning covers a fallback only as an operand of arithmetic or a comparison, and only where `%` is a hundredth there. Where the `??` is itself a value, the type expected of it decides, so there is none at `float64`, `Channel`, `W` or a place that expects nothing. The requirement and the design say so.
- **Verification:** None of the evidence warns any more: `x ?? 20` as the value of a `float64`, a constrained one, `Px`, `Channel`, `W`, nothing expected, or beside a string. In products, sums, remainders, comparisons, negations, nested `??` and `if` branches the warning comes once for each number, and `20%` is accepted there as 0.2. Two gaps remain in the rule for calculations, RF33 and RF34.

### ✅ Verified - RF30 An inherited `Range.Property` or `Range.Update` silently becomes another `Range`'s companion
- **Severity:** Low
- **Confidence:** High
- **Evidence:** Library `dep` has `export abstract type Base = { u:<Range.Update T=int/> p:Range.Property }`, over the prelude's `Range`. Library `app` has `export type Range = { lo:int }` and `export type D extends Base = { n:int }`. `D_update` is typed with `app`'s own companions, in C# `NxOptional<Range_property> P` and `NxOptional<Range_update<long>> U`, with no warning. `Range_property` there is `"lo"`, and `Range_update` takes no type argument. `resolve_inherited_type_name` compares the name `Range.Property` with `hidden_prelude_names` and the declared names, and neither holds it, since they hold `Range` and `Range_property`. Before the fix, `Range.Property` had the old warning. `Range.Update` never had one, as `resolve_inherited_field_types` skips it.
  The reverse is silent too: with a generic `Range` of its own in `dep` and none in `app`, an inherited `<Range.Update T=int/>` is `NxRange_update<long>`, the prelude's.
- **Recommendation:** Look up a companion's target (`Range`) in the hidden names, and give the warning for a built-in type that is hidden. For the reverse, don't let the companion rewrite take the prelude's when the name was `dep`'s.
- **Fix:** Both directions give a warning: a companion of the built-in `Range` where another one hides it, and a companion of the dependency's own `Range` where the name means the built-in one. Generating the dependency's companion for an inherited field isn't supported for any type yet, so the warning says that the generated type is wrong.
- **Verification:** Inherited `Range.Property` and `Range.Update` warn in C# and TypeScript in both directions, also where the hiding type isn't exported and where `dep` is imported under a name. With no other `Range` there is no warning and the SDK's types are used.

### ✅ Verified - RF31 An undefined function in a comparison or a sum brings errors about the percentages beside it
- **Severity:** Low
- **Confidence:** High
- **Evidence:** `{nope(1) == 20%}` reports the undefined `nope`, and "Nothing here says what `%` means in `20%`". `{nope(1) > 20%}` does the same, `{(nope(1) ?? 20%) > 10%}` has two such errors, and `{n - nope(1) - 20%}` says that `float64` lists no `%`. `{nope == 20%}` reports only the name. This is RF17 again, for a call. Since the merge a call of an unknown name stays pending, and `has_unknown_operand` (crates/nx-types/src/infer/units.rs) counts only a pending `Ident`.
- **Recommendation:** Count a pending `Call` there too, where it can't become a construction or a case.
- **Fix:** A call that nothing gives a type counts as an unknown operand, as an undefined name does. Test `an_undefined_function_silences_the_percentages_beside_it`.
- **Verification:** `nope(…)` beside a percentage is the only error, on either side of `==`, `>`, `+`, `-` and `*`, under a minus, in `??` and `if`, and at `W`, `Channel` and `float64`. No program lost its last error: a case by position in a sum or beside `%`, as in `percent(20) + 20%` at `W`, is still reported by name, and so are calls of a value, an alias or a type.

### ✅ Verified - RF32 A fallback for a record isn't read by it in `(p ?? (10, 20)) == (10, 20)`
- **Severity:** Low
- **Confidence:** Medium
- **Evidence:** With `p?: Point` and `type Point = (x: float64, y: float64)`, both pairs of values are errors, "Nothing here says what the values in `(10, 20)` are". `{p == (10, 20)}` and `{(p ?? Point(10, 20)) == (10, 20)}` work. For a union, `(w ?? percent(20)) == percent(20)` works by the rule RF16 added, which looks for a union or a range among the values and not for a record declared with `( )`. The `positional-records` requirement says that a place gives values in parentheses their type through every form by which it gives one to a suffixed literal. The error is clear and its advice works. main alone behaves the same.
- **Recommendation:** Accept such a record in `has_cases_or_bounds` (`operand_site` in crates/nx-types/src/infer/units.rs), with `positional_site`.
- **Fix:** A record declared with `( )` among the values gives both sides their type, as a union does.
- **Verification:** `(p ?? (10, 20)) == (10, 20)` is `true` on either side and with `!=`, in nested `??` and `if`, and for a record with `W` and `Percentage` fields, whose values are read and warned of by their own fields. Two different records are still a type error, and two unnamed ones still ask for a type.

### Checked in the merge
The four files that both sides changed kept both changes. `GradientStop` by position takes `50%` and `0.5`, and refuses `150%` as before. A `Percentage` in a record or case by position warns once at the right number, in arguments, lists, ranges, branches, `==`, `??`, `with`, state and defaults, across files too. Generated JavaScript for constructions with `%` gives the same values as `nxlang run`. No tests were run for this verification: a full run was in progress.

## New Findings Discovered During 2026-12-28 08:06 Verification

### ✅ Verified - RF33 In a calculation at a type with its own `%`, the warning for a fallback asks for an error
- **Severity:** Medium
- **Confidence:** High
- **Evidence:** With `b?: Percentage` and `type Channel = float64 units { %=2.55 }`, `let f(b?: Percentage): Channel = { 1 - (b ?? 20) }` warns, "write `2000%`, or `20%`". `20%` there is an error, "would be the number 0.2 here, and since 100% is 255, it could be meant as either; for the number, write `0.2`". `0.2` then warns "write `20%`", so neither form is quiet. The same happens in:
  - `{price * (b ?? 20)}` at a union where a case lists `%`, such as the `W` of RF28, also where that case has `%=0.01`;
  - `<W.percent value={(b ?? 20) * 100} />` and `percent((b ?? 20) * 100)`;
  - an argument, `g(1 - (b ?? 20))` with `g(v: Channel)`.

  `note_missing_percent_in_fallbacks` (crates/nx-types/src/infer/units.rs) looks at what the operand's own site reads `%` by. `settled_at` calls `report_scaling` later, for the place the whole calculation is written at, and that rejects the percentage. The requirement in `language-prelude` says that the warning offers only what is accepted there, and `unit-literals` that no percentage is read as hundredths at such a place.
- **Recommendation:** Where `settled_at` finds that `%` has another meaning, drop the notes for the numbers in the same walk as `report_scaling`. Test that `20` and `0.2` are quiet at `Channel`, at `W` and in `percent(…)`, and still warn at `float64`.
- **Fix:** Where the place gives `%` another meaning, the numbers in the calculation are no longer noted, by the same walk that rejects the percentages in it.
- **Verification:** Fixed. All the evidence is quiet with `20` and with `0.2`: at `Channel`, at `W`, at a union whose other case has `%=0.01`, in `percent(…)` and its element, and in arguments, properties, defaults, component state, lists, `for`, `if` and range bounds. In about 160 expressions, most of them at some 20 result types, the warning came for a fallback just where the percentage is accepted, and with the value it states. None is lost: a condition or an argument for a `Percentage` inside such a calculation still warns, and so do `0.2` and `{b ?? 20}` at a union with an implicit `Percentage` case beside one that lists `%`, where the case written out is accepted. A negated fallback at such a union is left (RF35).

### ✅ Verified - RF34 A fallback in a sum in parentheses beside a string is no longer warned of
- **Severity:** Low
- **Confidence:** High
- **Evidence:** With `b?: Percentage` and `s: string`, `{s + ((b ?? 20) + 1)}`, `{s + (1 + (b ?? 20))}` and `{1 + (b ?? 20) + s}` report nothing. In each, `20%` is accepted and is 0.2: the first is "x1.2" with it and "x21" without. The requirement covers a fallback as an operand of arithmetic where `%` would be hundredths. `{s + 2 * (b ?? 20)}` does warn. `note_missing_percent_in_fallbacks` skips the whole operand beside a string, while `resolve_additive` reads a nested sum by the units of the chain first and only a direct operand as text. This is new with the fix for RF29.
- **Recommendation:** Skip an operand beside a string only when it isn't itself a sum, as `resolve_additive` does. `{s + (b ?? 20)}` and `{s + 1 + (b ?? 20)}` stay without a warning.
- **Fix:** Only an operand that is itself no sum is skipped beside a string.
- **Verification:** Fixed. The three forms of the evidence warn once, and `20%` is accepted there with the value of `0.2`. So do sums nested deeper, in an `if`, under a minus, on either side of the string, beside two strings, and beside an alias of `string`. `{s + (b ?? 20)}`, `{s + 1 + (b ?? 20)}`, `{(b ?? 20) + s}` and `{s + -(b ?? 20)}` stay without a warning, and `20%` is an error in them.

## New Findings Discovered During 2026-12-28 08:11 Verification

### ✅ Verified - RF35 For a negated fallback at a union where another case lists `%`, the advice is an error
- **Severity:** Low
- **Confidence:** High
- **Evidence:** With the `Len` of RF24 and `b?: Percentage`, `let f(b?: Percentage): Len = { -(b ?? 0.2) }` warns "`0.2` is 20% here; write `<Len.part value=20% />`". Written there, that is "Negation requires a numeric type, found object". `20%` is an error too, as `%` is a `Len.percent`. The same happens in a branch of an `if` and in a property, `<C l={-(b ?? 0.2)} />`. `-0.2` alone is right, since the number is quoted with its sign. The warning at such a union is new with this change, and the advice with the fix for RF24. `unsuffixed_numbers_in` (crates/nx-types/src/infer/units.rs) goes through the minus to the fallback, where no case can stand.
- **Recommendation:** Don't note a number below a minus when the advice is the case written out, unless the minus is the number's own. As with a calculation at such a union, nothing written at that place is both a percentage and accepted.
- **Fix:** Where the advice is the case written out, a number below a minus is not noted, unless the minus is the number's own.
- **Verification:** Checked by the tests added to `the_advice_keeps_the_union_s_case`, not by a separate reviewer.