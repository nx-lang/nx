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
