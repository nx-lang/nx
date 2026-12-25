# Future Considerations

## Numeric Width Semantics

The type system supports `int`, `int32`, `int64`, `float32`, `float64` but there are
several open questions about how width should behave at runtime.

`int` is the default integer type and is specified as exact over ±(2^53−1) on every
backend — the widest range that C# `long`, JavaScript `number`, and Rust `i64` all
represent exactly. Enforcing that range is deferred; see "Bounds checks are specified
but not enforced" below.

### Bounds checks are specified but not enforced

`int` is specified as exact over ±(2^53−1) on every backend, and arithmetic is
specified as checked rather than wrapping. Neither is enforced yet:
`nx-ir-runtime` uses wrapping i64 arithmetic, so the specified range is
currently a documentation-level guarantee.

Enforcing it is deliberately deferred. It most likely wants to be implemented
together with user-declared integer range *types* (`type Rating = 1..=5`), since both
need the same `check_range(value, lo, hi)` primitive and the same runtime error — one
bounds-check mechanism, not two. Whether the two actually land as a single change is
undecided; the implementation notes below apply either way.

Note that `1..=5` is already an *expression*: it builds the built-in `Range` record, and
`for` counts over one. A range type is the separate feature of using that spelling in a
type position, where it would name a subrange of an integer type rather than a value.

### Range follow-ups

The `Range` record and its two operators landed without these, none of which is blocked
by the design:

- **Membership**: `x in r`, which needs `in` as an expression operator.
- **Clamping**: a way to bring a value into a range, which a float range needs to be
  useful beyond carrying bounds.
- **Step**: a third bound, `0..10 by 2`, and with it a descending form. `for` over a
  range deliberately has neither today rather than guessing.
- **Open-ended ranges**: `2..` and `..5`, which want a separate type or an optional bound.
- **Range patterns**: `if n is { 1..=5 => … }`, which is the pattern-position counterpart
  of the range type above.

Measured cost on Node v24 for the JavaScript backend: an unchecked add is ~0.74 ns/op
and a `Number.isSafeInteger`-guarded add is ~2.51 ns/op. `Number.isSafeInteger` is a
V8 intrinsic and beats a hand-written comparison (1.03 ns vs 1.35 ns).

The same question remains open for the narrow types: `let x: int32 = 3000000000`
should be a runtime error, wrapping, or a compile-time error.

Options:
- **Runtime error** (safest, matches Rust debug / C# checked)
- **Wrapping** (matches C / Rust release)
- **Compile-time rejection** (requires constant evaluation)

#### JavaScript runtime: the plumbing already exists

The TypeScript IR runtime is close to ready. Every IR expression already carries its
inferred type (`crates/nx-codegen/src/ir.rs` sets `ty` on each emitted expression),
and `evalDivision` and `evalModulo` in `runtime/typescript/src/evaluate.ts` already
consume it through `isIntegerSemanticType`. What is missing is that `add`, `sub`, and
`mul` in `evalBinary` ignore `expression.ty`, and `evalUnary` never receives it.

Work needed: a range table and a `checkRange` helper alongside the existing
`checkedInteger`, wired into the five arithmetic binary operators; `ty` threaded into
`evalUnary` for `neg` (one call site); and a runtime diagnostic code for overflow.

`int64` cannot be range-checked on this backend while it is carried as a `number` —
its specified range is not representable. See "`int64` is still a JavaScript
`number`" below.

### `int64` is still a JavaScript `number`

`int64` is specified as a full 64-bit signed integer, but the TypeScript backend
still emits it as `number`, which is exact only to 2^53−1. Carrying it as `bigint`
(with `BigInt64Array` for arrays, following Kotlin/JS 2.2.20) is the intended
direction and is deferred to its own change. Note that `JSON.stringify` throws on a
`bigint`, so the IR's existing string encoding for large integer literals stays
mandatory.

## Braced List Minus Ambiguity

Braced value lists currently require prefix-unary expressions to be
parenthesized, which avoids ambiguity between list items and subtraction. This
may be worth revisiting for negative numeric literals, since users may expect
forms like `{-2 3}` to work naturally.

If this is revisited in the future:
- Consider allowing signed numeric literals as list-safe atoms only under
  constrained conditions, rather than allowing all prefix-unary expressions as
  bare list items.
- Do not let whitespace alone change `3-2` or `3 - 2` from subtraction into a
  list split.
- Consider a targeted warning or error for suspicious forms like `{3  -2}` to
  reduce confusion, since users may read that as subtraction written with
  uneven spacing and a binary minus operator normally should not have a space
  before it and no space after it.

**What an author sees today.** Whatever is decided about the syntax, the diagnostics for the form
need fixing now. Found writing the playground's examples, `let readings:int+ = { -5 10 20 40 }`
reports three problems, and none of them names the rule:

```
error: Expected ? here                                                     (at `10`)
warning: A value of type int is always present, so the `?` test is always true   (at `-5`)
error: Initializer for value 'readings' expects int+, found object+
```

The parser tries to read the list as something with a `?` in it, and the type error that follows is
about a type the author never wrote. A targeted message at the first item — "a negative number in a
braced list is written in parentheses: `(-5)`" — would say what to do, and the two follow-on
diagnostics should not be reported once it is.

## Brace Recovery Reports A Closed Brace As Unclosed

Admitting the empty list (`empty-list-spelling`) made `{` immediately followed by `}` a valid parse.
That is correct for valid source, but it changed the path error recovery takes through *invalid*
source, and one of the new paths reports a brace that is closed as unclosed:

```
error src/vscode/samples/tally-survey.nx:31:22: Unclosed brace
   31 |         if allowBoth {
      |                      ^ unexpected syntax here
note: Add a closing '}' to match the opening brace
```

The brace on line 31 is closed on line 33. The real error is earlier and unrelated — the file uses
an unsupported positional attribute form, `<Option "Yes, borrowed"/>` — and the file failed to parse
both before and after the change. But recovery now cascades further from it: that one file went from
21 diagnostics to 35, which is the whole of the repository corpus's 225 → 239. No valid program is
affected, and every one of the repository's other 110 `.nx` files produces byte-identical output.

The diagnostic is wrong about the thing it points at, which is worse than reporting less. An author
whose file has one real error is told to close a brace that is already closed, and the true error is
buried in the cascade.

If this is revisited in the future:
- Treat it as an error-recovery problem, not a grammar problem. The grammar change is correct and
  the conflict sets are unchanged; what regressed is which recovery branch the parser reaches once
  `{}` is a legal shape.
- Measure with a whole-corpus before/after diagnostic diff rather than the test suite. The suite
  stayed green through this; only running every `.nx` file against a baseline binary surfaced it.
- Prefer suppressing cascaded diagnostics after the first hard parse error in a region over
  special-casing the brace rule. The count going 21 → 35 is the signal: recovery is re-entering and
  re-reporting, not finding 14 new distinct problems.
- Fix the sample. `src/vscode/samples/tally-survey.nx` uses positional element attributes that NX
  does not support, so it has never parsed. It is a fixture for the TextMate grammar, and the same
  file is called out under "TextMate Grammar: The Bare-Identifier Catch-All" for 6 invalid prose
  lines. Making it valid removes the only file in the corpus that exercises this path.


## Type Inference HIR Clone Cleanup

`nx-types::infer` currently clones some HIR nodes to satisfy borrow-checker
constraints during inference. The most visible case is element inference, where
the code clones an `nx_hir::Element` before calling the helper that needs
`&mut self`, but similar clone-through-lookup patterns also exist for function
and record definitions.

This is not currently a correctness issue, and the element clone is shallower
than it first appears because `Element.children` stores `ExprId`s rather than
recursive child AST nodes. That makes this more of a cleanup and allocation
reduction opportunity than an urgent performance problem.

If this is revisited in the future:
- Treat it as a broader "stop cloning HIR during inference" refactor rather
  than a one-off fix for element expressions.
- Consider reshaping element inference around `ElementId` or other short-lived
  module lookups so `InferenceContext` can borrow the module briefly without
  cloning full structs.
- Review nearby definition resolution helpers at the same time, since function
  and record inference currently clone their definitions for similar reasons.
- Prioritize this work if profiling or editor latency shows element-heavy files
  spending meaningful time in inference; otherwise keep it as low-priority
  cleanup.

## Multi-File And Incremental Source Analysis

The shared source-analysis pipeline for `nx-types` and `nx-api` is now in
place, including path-aware import resolution and analyze-then-execute runtime
gating. The main work left in this area is broader compilation architecture,
not the single-source pipeline itself.

If this is revisited in the future:
- Extend the analysis model beyond single-source entry points so multi-file
  diagnostics can be computed and surfaced as one coherent result.
- Add caching or incremental compilation so repeated source-driven API calls do
  not always reparse, relower, rebuild scopes, and re-run type inference from
  scratch.
- Decide whether the public analysis API should grow a reusable session or
  project-oriented abstraction, rather than remaining string/file helpers only.
- Keep the current analyze-then-execute contract intact while expanding the
  implementation, so runtime-only validation still happens only after static
  analysis succeeds.

## Manifest-Rooted Packages

NX currently has an asymmetric source organization model: libraries are
directory-rooted collections of modules, while programs are still built
primarily from a single source entry point. A future packaging design could
unify those concepts around an explicit package manifest. This is also the
underlying architecture gap behind RF2 in the
`update-declaration-visibility-keywords` review: non-library programs do not
yet have a first-class multi-module package model, so whole-program visibility
across peer modules has no clear implementation path.

If this is revisited in the future:
- Introduce a declarative `package.nx` file at the root of each package rather
  than relying on separate manifest conventions for libraries and executable
  packages.
- Use `kind: app` and `kind: library` in `package.nx` to distinguish
  executable and reusable packages while preserving one shared package model.
- Build multi-module analysis, dependency resolution, and runtime entrypoint
  selection around packages so app packages and library packages follow the
  same root-level metadata and module discovery rules.
- Resolve the RF2-style case by making peer-module visibility within an app
  package an explicit package-level behavior rather than an accidental
  extension of the current single-source program artifact model.

## TextMate Grammar: The Bare-Identifier Catch-All

`src/vscode/syntaxes/nx.tmLanguage.json` ends its `#qualifiers` rule with a catch-all
that matches any identifier or dotted name and scopes it `entity.name.qualifier.nx`.
That scope means "the module qualifier in `Foo.bar`", but the pattern claims far more
than that. A variable reference in an expression — `ready` in `if ready { … }`,
`total` in `total + 1`, `item` in `x={item}` — lands on it, so a variable is painted
as a qualifier. No default theme styles `entity.name.qualifier`, so all of it renders
as plain foreground and the mis-scoping is invisible rather than ugly.

The obvious fix — repoint the catch-all at `variable.other.readwrite.nx` — is wrong,
because the catch-all is load-bearing in four unrelated places at once. Across the
repository's 19 `.nx` files it claims 139 bare identifiers and 18 dotted names, and
the bare ones are not all variables:

- **Genuine variable references** (120 of the 139). These do want a variable scope.
- **Imported names** (2 tokens today, but every import in every future file). There is
  no import rule in the grammar at all. `import { UiCommon } from "../ui"`
  (`docs/drawnui-proposal/graphics/graphics.nx:17`) tokenizes by
  accident: `import`/`from`/`as` match `#keywords-core`, the braces become a
  `values-braced-expression`, and the imported names fall through to the catch-all.
  Repointing it would scope an imported type as a variable.
- **Markup prose** (17 tokens). A non-colon element's content falls through with no
  context of its own, so `Social media` in
  `<Option value="social">Social media</Option>` is scoped `entity.name.qualifier.nx`
  (`src/vscode/samples/survey.nx:20`). Note that this form
  is not valid NX — `nx-grammar.md:389-392` gives a non-colon element an
  `ElementsExpression` body, and bare text needs the `TextElement` colon form or a
  `TextChildElement` nested inside text content. It appears on 19 lines across
  `survey.nx` (13) and `tally-survey.nx` (6), and nowhere in
  `docs/drawnui-proposal/` or `examples/nx/`.
- **The `<:>` text fragment.** `<:>Yes, borrowed</>` is matched as a start tag with an
  empty `support.type.text.nx`, not as text, so its content falls through too
  (`src/vscode/samples/tally-survey.nx:318`).

So the catch-all is doing the work of four missing rules, and each has to exist before
it can be narrowed. This is the reason the `fix-component-signature-highlighting`
change fixed only the two pieces that are *positional* and therefore safe in isolation:
a `for` header (`for name[, name] in iterable`, matched from `\G`) and a reserved
literal used as a condition. Everything else in that area is still on the catch-all.

If this is revisited in the future:
- Add the missing rules first, then narrow the catch-all last. Narrowing it first is
  what makes the change look small and then regress imports and prose.
- Give `import` its own context covering the clause braces, the imported names, and
  `as`, rather than letting a `values-braced-expression` absorb it. Decide whether an
  imported name is a type reference or a binding, since NX imports carry both.
- Give a non-colon element's content its own context ending at the matching close tag,
  so an `ElementsExpression` body admits elements and control forms but does not treat
  stray words as expression tokens.
- Handle `<:>` … `</>` as a text fragment alongside the existing `<>` fragment rule.
- Only then repoint the bare-identifier catch-all at `variable.other.readwrite.nx`,
  keeping `entity.name.qualifier.nx` for the segments before a dot.
- Expect the corpus to change substantially — roughly 120 tokens go from unstyled to
  the variable colour, which is the point. Verify with a whole-repository token-stream
  diff rather than the test suite alone; the suite stayed green through a regression
  that only the corpus diff caught.
- Fix the 19 invalid lines in the two sample files to the colon form, or accept that
  invalid source renders as expressions. Sample files are the grammar's fixtures, so
  they are worth making valid either way.

## Nominal Value Identity: `$type` Is A Name, Not An Identity

A record value carries its type as a bare name — `$type: "User"`, or `"Shape.circle"` for a union
case — and the NX IR now carries each record's and union's base chain so a runtime can accept a
derived value where its base is expected (`crates/nx-codegen/src/ir.rs`, and `resolveSubtype` at
`runtime/typescript/src/evaluate.ts`). Fields reach the IR already flattened, so the chain answers
only what flattening cannot: whether a value stamped with one name is acceptable where another type
was asked for.

That resolution is by name, and a name is not an identity. Two modules may each declare
`type User extends Base`, and a value carrying `$type: "User"` at a `Base`-typed site does not say
which one it is. The runtime reports that ambiguity rather than choosing, because picking one would
normalize against the wrong field list and hand back a quietly wrong value. Note that the ambiguity
predates the base chain: two same-named records already serialize identically, so canonical output
has never distinguished them.

The obvious fix — qualify `$type` with the declaring module — is larger than it looks, because
`$type` is not an IR-runtime wire detail. It is the language's public value contract:

- `crates/nx-value/src/lib.rs:131` serializes every value's `type_name` as `$type`, so this is the
  canonical JSON form for the whole language, not just the IR path.
- `crates/nx-cli/src/typegen/languages/csharp.rs:348` emits
  `[JsonPolymorphic(TypeDiscriminatorPropertyName = "$type")]` with `[JsonDerivedType(..., "U.case")]`
  attributes whose discriminator strings are bare names baked into generated C#.
- `crates/nx-codegen/src/runtime.rs:148` stamps the same thing in the generated JavaScript runtime.

109 files in the repository reference `$type`. Qualifying it changes the serialization contract of
every NX value in every target at once, including generated C# attributes. It is also the design
that ecosystem experience argues against for a discriminator specifically: `System.Text.Json` uses
short author-chosen discriminators, and the fully-qualified alternative is JSON.NET's
assembly-qualified `$type`, which welds internal structure into the wire format and moves whenever
code moves. `$type` here is read by hand — hosts branch on it and the playground prints it.

If this is revisited in the future:
- Put identity *alongside* `$type`, never inside it. A separate field is ignorable by a host that
  does not care; a mangled `$type` is not.
- Start with an in-runtime tag rather than a wire field: a symbol key survives object spread, is
  invisible to `JSON.stringify`, and needs no IR or format change. It covers every value the program
  itself constructs, which is the case that matters, and degrades to name resolution when a host
  round-trips a value through JSON.
- Only add a wire field (`$decl` or similar) if host round-trips turn out to matter in practice —
  that is, if the ambiguity is actually reached by values that left the runtime and came back.
- Do not qualify only on collision. A discriminator whose shape depends on what else is in the
  program means adding an unrelated module silently rewrites the wire format of existing values.
- Whatever is chosen has to land in both IR runtimes. Parity between the Rust and TypeScript IR
  runtimes is asserted value-for-value by `runtime/typescript/test/emitted-ir.test.mjs`, so a change
  to the stamped form in one is a change in both.

## A Declaration Named After A Primitive Is Constructible But Unnameable

NX lets a module declare a type whose name is a primitive's. `type string = { id:int }` parses,
validates, and lowers with no diagnostic, and the record it declares is usable through inference —
`let v = <string id=1 />` then `{v.id}` type-checks clean. What the declaration cannot do is be
*named*: every type annotation spelled `string` resolves to the primitive instead, because
`resolve_type_ref_with_seen` (`crates/nx-types/src/semantics.rs:95`) consults `builtin_type` before
it ever reaches the declaration resolver. So `type Holder = { s:string }` gets the primitive, and

```nx
type string = { id:int }
let x:string = <string id=1 />
// Initializer for value 'x' expects string, found string
```

reports a mismatch that prints the same name on both sides. The annotation is the primitive, the
element is the record, and `Display` spells both `string`.

The split is the one behind RF1 in the `add-component-type-parameters` review: `object` is a
`Type::Named`, not a `Type::Primitive`, so `builtin_type` does not answer for it and a declaration
named `object` shadows normally — as do `Element` and `never`. Only the seven true primitives
(`string`, `int`, `int32`, `int64`, `float32`, `float64`, `boolean`) are affected. That makes the
language inconsistent across the eight names the reference calls primitives, in a way nothing
currently tells the author about.

Note that `primitive-type-names` already grants the general permission — "A user declaration MAY
take the name `never`, resolved by the same rules that govern any non-primitive name" — and that
rule does hold for `never`, `object`, and `Element`. It is the seven that do not follow it.

If this is revisited in the future:
- Decide which of the two directions is intended before touching anything. Either a declaration may
  take these names and must then win where it is spelled (extending the `never` rule to all eight),
  or it may not and the declaration should be rejected at validation with a diagnostic that names
  the primitive. The current state is neither, and it is the diagnostic that makes it visible.
- Rejecting is the smaller change and matches what `add-component-type-parameters` already did for
  type parameters: `crates/nx-syntax/src/validation.rs` refuses a type parameter named after a
  primitive or a built-in. Extending that to a module-level `type` declaration is the same check at
  a different node — but it removes a permission authors have today, so it wants a deprecation pass
  over the corpus first.
- Letting the declaration win is the larger change: `builtin_type` would have to be consulted only
  after declaration lookup fails, which reverses the precedence at every type annotation in the
  language and needs measuring against the whole corpus rather than the test suite.
- Either way, fix the same-name-twice diagnostic first. It is cheap and independent: when a mismatch
  reports two types that render identically, disambiguate them — by origin, or by marking the
  primitive — so the message is actionable whatever the resolution rule ends up being. The same
  rendering collision is reachable through two same-named records from different modules, which
  "Nominal Value Identity: `$type` Is A Name, Not An Identity" above describes from the value side.

## Reconsider `Element` As A Built-In Type Name

`Element` is a built-in type name that nothing declares. It is the type of any element value: an
expected type spelled `Element` is satisfied by a component instance, an element function, or an
HTML-style tag. The relation is one-way, so `div` satisfies `Element` but `Element` is not
satisfied by a string or a record. It is easy to miss because it is recognized by spelling rather
than by any declaration, and the `add-component-type-parameters` review (RF7) surfaced how many
places quietly depend on that. Whether NX wants a built-in with this name, or a built-in here at
all, is worth deciding on purpose rather than by inheritance from the first implementation.
Options range from keeping it as is, to renaming it to something that reads less like a user
record (`Node`, `Markup`, `View`, or a lowercase spelling beside the primitives), to removing it in
favour of a declared or structural type.

How it is used today:

- **The checker special-cases the name.** `type_satisfies_expected`
  (`crates/nx-types/src/infer.rs:4421`) accepts any element-like nominal type where the expected
  type's name is `Element`, and `named_type_is_element_like` (`crates/nx-types/src/infer.rs:4392`)
  answers true for the spelling `Element` itself and for any name that resolves in the element
  namespace. Its unit test `test_element_supertype_requires_exact_case` pins that `div` satisfies
  `Element` and not `element`.
- **It has no declaration.** The name resolves to an origin-less nominal type through
  `nominal_named_type`, on the same path as an undeclared name. Nothing marks it as reserved, and
  the resolver has no entry for it; the special cases above are the whole of its definition.
- **It is the standard type for content props.** `content body:Element` appears throughout the
  docs (`reference/syntax/functions.md`, `reference/syntax/elements.md`, `language-tour/elements.md`,
  `overview/design-goals.md`, both tutorials) and in the example library as `content:Element+`
  (`examples/nx/ui/components.nx`, `examples/nx/core/html.nx`). The `content-properties` spec is
  written in terms of it, and `reference/syntax/types.md` uses it as a function return type
  (`type ItemRenderer = (User) => Element`). Lowering keeps it as an element function's return
  type (`crates/nx-hir/src/lower.rs`, test at line 2837).
- **The language service treats it as a built-in.** It is offered as a completion in type position
  from `BUILTIN_TYPE_COMPLETIONS`, which now reads `nx_syntax::BUILTIN_TYPE_NAMES`
  (`crates/nx-syntax/src/lib.rs`), separately from the eight primitives, and hover renders it as
  `(built-in type) Element`; the `editor-syntax-highlighting` spec has a scenario for that hover
  line.
- **At the host boundary it erases to the top type.** The codegen builder maps an unresolved
  `Element` reference to `object` in the IR (`crates/nx-codegen/src/builder.rs:2406`), which is the
  same treatment a component type parameter gets.
- **Validation refuses it as a type parameter name.** `crates/nx-syntax/src/validation.rs` rejects
  `Element:type` on the same terms as a primitive-named parameter, with a scenario in the
  `add-component-type-parameters` change.
- **It is not reserved.** A module-level `type Element = { id:int }` is accepted and shadows the
  built-in for that module, exactly as `type object = ...` does, and as `primitive-type-names`
  grants explicitly for `never`. That is the asymmetry recorded under RF9 in the same review, and
  it overlaps with "A Declaration Named After A Primitive Is Constructible But Unnameable" above.

If this is revisited in the future:
- Decide the question for `Element`, `object`, and `never` together. All three are origin-less
  names the checker knows by spelling, and a rule that reserves or renames one and not the others
  leaves the same inconsistency the section above describes for the seven primitives.
- If it is renamed, the checker's two spelling tests, the codegen erasure, `BUILTIN_TYPE_NAMES`, the
  validation rule, the hover text and its highlighting scenario, and every `content body:Element`
  in the docs, examples, and the `content-properties` spec move together. Grep for the spelling
  rather than trusting the test suite: most of the sites above are string comparisons.
- If it is removed, the replacement has to answer what `content body:` is typed with. The
  candidates are a declared abstract record every element extends, which gives it an origin and
  a declaration site, or a structural "any element" type the checker expresses without a name.
  Either one changes what `named_type_is_element_like` means, and the second removes the only
  spelling an author has for "a list of elements".
- Whatever is chosen, give it a declaration site or reserve the name. The current state, where a
  built-in has neither, is what made RF7 and RF9 a question rather than a lookup.

## `never` Renders As A Name A User Declaration Can Take

`flat-sequences` retired the unit type, and with it the `void` rendering that let
`expects void, found void` name two different types. The `conditional-result-types` requirement
"No diagnostic names the unit type" closed that door with a general rule: an internal type with no
source spelling that must still be rendered in a message SHALL NOT render as a legal identifier.

The bottom type breaks that rule today. `Display` renders it as `never`
(`crates/nx-types/src/ty.rs:59`), and `primitive-type-names` ("The bottom type is
inference-internal and has no source spelling") both forbids writing it and explicitly grants
`type never = { value:int }` to user declarations. The same name can therefore stand for two
different types in one message, which is what the rule exists to prevent.

For now the collision is latent rather than reachable. With `type never = { value:int }` declared,
none of these attempts got a message to print the bottom type as `never`. An unannotated empty list
bound to a name, or returned from a function, is rejected with "Cannot determine the element type".
A `{}` the author wrote is spelled `{}`, and an unspecified type parameter is named with `Name=`. So
the rendering exists in `Display`, and each path that would reach a message is currently
intercepted first. The next inference change that lets a bottom type survive to a mismatch will
expose it, and nothing in the specs guards against that.

The same probe turned up a sibling: an unannotated function whose body is `{}`
(`let f(a:int) = {}`) reports `expects int, found T0` at a caller. That renders an inference
variable, and `T0` is a legal identifier, so a user `type T0` would produce the identical
ambiguity. That is a live violation of the same rule. It probably belongs to
`infer-unannotated-return-types`, which is the change that touches that path.

The two requirements were left contradicting each other when `flat-sequences` was archived,
because either fix is substantive.

The options:
- **Narrow the rule to the unit type.** Keeps everything as it is and accepts the collision for
  `never`. Cheapest, but it re-admits exactly the ambiguity the rule was written to exclude, and the
  only reason it would be tolerable is that a user type named `never` is rare.
- **Render the bottom type as a non-identifier** (`⊥`, `{}`'s element type, or similar). Satisfies
  the rule as written, but every message about an empty list would then name a type no author has
  seen, and the TypeScript targets (`crates/nx-codegen/src/emit.rs:2994`,
  `crates/nx-cli/src/typegen/languages/typescript.rs:513`) emit `never` regardless, so the
  diagnostic and the generated code would disagree about what the type is called.
- **Make `never` a predefined type name.** Reserve it the way the seven true primitives are
  reserved, and let it resolve to the bottom type where it is written.

Suggestion: make `never` predefined. The rendering already reads well and matches TypeScript,
which is where most authors will have met the concept and where the generated code already says
`never`. Reserving the name is what makes that rendering unambiguous: once no user declaration can
take it, `never` names one type everywhere, and the bottom type stops being "an internal type with
no source spelling", so the conditional-result-types rule no longer applies to it and needs no
exception. Being writable costs little. `never*` as an annotation means "only the empty value",
which is honest; a field typed `never` makes its record unconstructible, which TypeScript also
permits and which could be warned on later if it turns out to catch real mistakes.

If this is revisited in the future:
- Settle it alongside "Reconsider `Element` As A Built-In Type Name" and "A Declaration Named After
  A Primitive Is Constructible But Unnameable" above. Reserving `never` moves it from the group that
  shadows (`object`, `Element`) to the group that is reserved, and the second of those sections
  already says the precedence rule should be one rule for every built-in name.
- The spec changes are all in `primitive-type-names`: the bottom-type requirement drops "no source
  spelling", and its scenarios "The bottom type cannot be written in source" and "A user declaration
  may take the name `never`" invert. Decide whether `never` joins the primitive completions and
  highlighting or stays a separate built-in like `Element`; the requirement currently pins "the
  eight names above" as the whole primitive set.
- Reserving the name removes a permission, so check the corpus for `type never` first, and add the
  validation rule that already refuses primitive-named type parameters
  (`crates/nx-syntax/src/validation.rs`) for `never` as a module-level declaration name too.
- The unspecified-type-parameter scenario must keep its rule that the diagnostic names `TItem=`
  rather than `never*`. Making `never` writable does not make it the actionable spelling there.

## Built-In Element Content And Property Values Are Never Type-Checked

An element expression is type-checked only where its tag resolves to a declaration. For a tag that
matches no function, component, record, or union, `infer_element_expression`
(`crates/nx-types/src/infer.rs:1332`) falls through to `nominal_named_type` without ever reaching the
element's properties or its content — so nothing under a built-in tag is inferred. Body content has a
second, narrower gate on top of that: `check_element_bindings`
(`crates/nx-types/src/infer.rs:1874`) hands content to `check_content_binding` only where the tag
declares a content property, so even a declared component's body is inferred only when it takes one.

The effect is easiest to see through the editor, which reports a type only where the checker recorded
one. In a workspace where `<P m={x} />` reports `string` for `x`:

- `<div id={x} />` reports nothing — a property value under a built-in tag.
- `<div>{x}</div>` reports nothing — content under a built-in tag.
- `<div>hello</div>` reports nothing on the text, though the text run lowers as a string literal with
  a real span.
- `let <Panel width:int /> = <div>{width}</div>` reports nothing on `width`, while the same reference
  in a function body reports `int`.

Hover being conservative there is the visible symptom, not the problem. The problem is that these
expressions are never checked at all: a name that does not resolve, or a value of the wrong type,
passes through a built-in tag's properties and body without a diagnostic.

If this is revisited in the future:
- Treat it as "every lowered expression is visited exactly once" rather than as an editor fix. The
  language service reads whatever the checker recorded and needs no change of its own.
- Expect new diagnostics on code that reports none today, and budget for triaging them. That is the
  real cost of the change and the reason it did not ride along with an editor change.
- Watch for double-reporting where content is already checked against a declared content property —
  the new visit must not re-check what `check_content_binding` already checked.
- Note that this closes the second half of "Findings not fixed" in the `resolve-editor-positions`
  review; the first half, literal spans, was fixed in that change.

## Hyphenated Attribute Names On Elements

**Observed.** An element cannot take an attribute whose name has a hyphen: `<span aria-hidden="true" />`
and `<tr data-id={1} />` are syntax errors ("Invalid element syntax" in the editor), while
`<span ariaHidden="true" />` parses. The grammar's `markup_identifier`
(`crates/nx-syntax/grammar.js`) admits `-`, so the gap is in how an element's attribute name is
lexed or chosen there, not in the identifier rule itself. Any real web page needs these names:
`aria-*` for accessibility and `data-*` for the hooks scripts and tests read.

**Where it showed.** The js-framework-benchmark app of `add-typescript-session` (part H,
`packages/web/bench/jfb/app.nx`) cannot write upstream's `aria-hidden="true"` on the remove glyph or
a `data-id` on each row: its `Rows` factory reads the id from the row's first cell, and the
harness's keyed check excuses the NX apps from the `aria-hidden` rule it requires of React and
Solid. Task 13.1 of that change writes both once this lands, before its gate run if it can.

If this is taken up:
- Decide what a hyphenated name lowers to: the DOM attribute as written, or a property name
  (`ariaHidden`), and whether a declared component may declare one.
- Check the value stream and `DomApplier` set such a name as an attribute (`setAttribute`), not as
  a DOM property.

## String Literal Quotes And Escapes: The Semantics Are Unconfirmed

**Observed.** A string literal is one opaque token. The grammar accepts a backslash before any
character (`seq('\\', /./)` in `crates/nx-syntax/grammar.js`), and `unquote_string_literal`
(`crates/nx-hir/src/lower.rs`) strips the outer quotes and does nothing else. Nothing inside is
decoded: not backslash escapes, and not the character entities the scanner already recognizes
everywhere else. Measured today:

| written | value |
| --- | --- |
| `"a\nb"` | `a\nb` — six characters, a literal backslash |
| `"\""` | `\"` — a backslash and a quote |
| `"say &quot;hi&quot;"` | `say &quot;hi&quot;` — kept as written |
| `"a&#10;b"` | `a&#10;b` — kept as written |
| `"Tom & Jerry"` | `Tom & Jerry` — a bare `&` is fine |
| `'say "hi"'` | `L1: Syntax error` |
| `let p = "C:\"` | `L1: Syntax error` — the literal never terminates |
| a literal spanning two lines | a newline in the value |

**The decision to confirm.** Which mechanism an NX string uses for a character that would otherwise
be syntax has never been decided, and the current state is not a decision — it is a grammar that
lexes escapes and a lowering that ignores them. Nothing in the reference documents an escape set.
The four candidates are not exclusive:

- **Backslash escapes** (`\n`, `\t`, `\r`, `\\`, `\"`, possibly `\u{...}`). What the grammar's
  escape branch and the TextMate grammar already presume, and what the former DrawnUI playground's
  text example presumed *against*: it told authors that "a backslash in a string stays a
  backslash", which is true today.
- **Character entities**, which is the answer this language already gives for text content:
  `$.entity` is an external token admitted in `text_run` and `embed_text_run`, and
  `crates/nx-syntax/src/scanner.c` scans named, decimal `&#DDDD;` and hex `&#xHHHH;` forms with a
  bare `&` falling back to text, exactly HTML's rule. Extending it to string literals would make
  the two consistent and reuse the scanner. It is not backward compatible for a string that happens
  to contain a `&name;`-shaped run.
- **Single-quoted literals**, which is how XML and HTML answer this in the first instance: delimit
  with the quote the content does not use. This is purely additive — `'` has no token in the grammar
  and there is no `char_literal` rule — and authors already reach for it from the other side: the
  former DrawnUI playground's SVG example wrote its embedded SVG with single-quoted XML attributes
  precisely so the NX string could keep its double quotes.
- **No escapes at all**, making a backslash ordinary as it is in XML, which requires one of the two
  mechanisms above to exist first or a `"` stays unwritable.

These semantics want confirming deliberately before any of the bugs below are fixed, because each
fix presumes an answer, and because two of the candidates change what existing sources mean.

**Bugs in what is there today.** Each is a consequence of the above, and each should be fixed
whichever mechanism is chosen:

1. **A double quote cannot be written in a string at all.** `"\""` yields a backslash and a quote,
   and there is no other spelling, since `'...'` does not parse. Found from the DrawnUI fiddle,
   whose NX Welcome preset wants the `"Clicked 3 times!"` its C# and TSX twins put in a label and
   omits the quotation marks instead.
2. **A string cannot end with a backslash.** `let p = "C:\"` reports `L1: Syntax error`: the escape
   branch consumes the closing quote, so the literal runs on to the next quote in the file or to the
   end of it. A Windows path and a regex are both unwritable, and the diagnostic names neither the
   string nor the backslash — it points at the line and says nothing else.
3. **`"\n"` is not a line break.** A joined `string` body reads a line break in its text as one
   space (see `implicit-primitive-conversions`), and a braced string is how an exact line break is
   put back — but only a literal that really spans two lines does it, not `{"\n"}`.
4. **The editor grammar paints three things the language does not have.**
   `src/vscode/syntaxes/nx.tmLanguage.json` scopes `string.quoted.single.nx` for `'...'`, includes
   `#entities` inside both string patterns, and matches `\\[\\"nrt]` as
   `constant.character.escape.nx`. Single quotes are a syntax error and neither entities nor escapes
   are decoded, so the highlighter is describing an intended language rather than the real one.
   Whatever is chosen, that grammar and the formatter have to be brought into agreement with it.
5. **Nothing tells an author any of this.** No reference page states the escape set, so every item
   above is discovered by experiment. The former DrawnUI playground recorded it as F11 in its own
   findings file rather than in the language's own documentation.

**What would settle it.** Confirm the mechanism, then decode in exactly one place in lowering so
every backend sees the same value; decide whether an unknown escape or entity name is an error or
is kept; document it in the expressions reference; and add conformance corpus cases for each form,
beside the ones in `specs/ir-conformance/`. Search `examples/`, `specs/ir-conformance/` and
`src/vscode/samples/` before changing any decoding, since a literal backslash or a `&name;`-shaped
string changes meaning. If single-quoted literals are part of the answer they can land first and
alone: they are additive, they need no decoding decision, and they close bug 1 by themselves.

**Related.** "Entities in text content are kept as written" is this same question asked from the
text side and shares the scanner — decide the two together, since whether a string carries entities
and whether text decodes them is either one rule or two that have to be explained separately.
"Typed Text Bodies: What A Text Type Means" turns on the same answer for a body handed to a second
parser.

## Typed Text Bodies: What A Text Type Means

`implicit-primitive-conversions` made a typed body (`<Note:markdown>`) bind its text: lowering has
an arm for `EMBED_TEXT_RUN`, the escapes `\@`, `\{` and `\}` are decoded, the body keeps its line
breaks and loses the indentation its lines share, and `Element` records the `text_type` the tag
names. What a text type *means* is still open.

Today the text type is recorded and nothing reads it: every typed body binds as one string, exactly
as a plain body does, and a host that wants Markdown rendered has to know from the property which
processor to run.

If this is revisited in the future:
- Decide what a text type gives a host: the joined string as now, the text and its interpolated
  values separately (so a processor can escape a value it did not write), or a processor named in
  the type system rather than the tag.
- Decide whether an unknown text type is an error, and where the known ones are declared.
- Entities in a typed body are still kept as written, and decoding them for a Markdown processor
  would turn `&lt;script&gt;` into raw HTML. See "Entities in text content are kept as written".

## Editor Hover: The Positions Still Unanswered

`resolve-editor-positions` made hover answer at declarations, references, expressions, literals,
component tags, property names, and type annotations. The positions below still report nothing, each
for its own reason and none of them the same reason as the section above. Each was measured against
the tree that change left behind, on a fixture checked to produce no diagnostic first — hover
declines inside a syntax error by design, so a fixture that does not parse reports nothing for a
reason that has nothing to do with the position.

- **A field name in a record or action declaration.** `<Panel ti|tle="x" />` reports
  ``property `title` `` and its declared type, but `a|:int` inside `type R = { a:int }` reports
  nothing. The property-name context the resolver produces is scoped to an element's opening tag; the
  declaration side was never given one. The annotation next to it does hover, which makes the gap
  look arbitrary to a reader.
- **Declaration details that are the bare kind word.** `Declaration::detail` is `"union"` for a
  union, `"record"` for a record, `"action"` for an action, and `"value"` for a value with no
  annotation (`crates/nx-language-service/src/lib.rs`). Hover suppresses the second line rather than
  repeating the kind under itself, so `type Mode = light | dark` hovers as ``union `Mode` `` and
  nothing more. Enriching those details the way `markup_signature` enriched the component case —
  union cases, record fields, a value's inferred type — improves hover and completion detail
  together, because both read that one field.
- **Operator and punctuation positions.** Hover on the `+` in `count + 1` reports nothing. This one
  is deliberate: the lookup is bounded by the construct the position resolved to, which is what stops
  a cursor in an unrelated string from being answered with its enclosing element's type. Widening it
  for operators means resolving the operator to its binary expression in the position resolver, not
  relaxing the bound.
- **The offset between `{` and a sign.** `{|-42}` reports nothing, though `{-|42}` and `{-4|2}` both
  report `int`. The chain descent gives a boundary offset to the node that *ends* there before the
  one that starts there, so the brace claims it. That tie-break is what makes other positions work —
  an unbraced `|-42` answers only because whitespace is no node and nothing competes — so changing it
  is not local. Widening the literal rule to also accept a node the offset merely abuts would fix
  this one position and would need re-measuring against every boundary case the resolver tests.
- **`{}`.** The empty value has the type `never?`, which renders as `{}`. Hover prints that, and
  whether it should say more is recorded under "Removing `null`" below.
- **A unit literal.** `let value = {(|) 2}` reports nothing, where the `2` beside it reports `int`.
  `()` is valid only as an item of a list or value list (`grammar.js`), and it lowers to no literal
  expression, so unlike the cases above there is nothing recorded for a lookup to find.

## Editor Completion: Record Tags And Tags Still Being Typed

Property-name completion answers only a closed tag that names a component or a record. Measured
against the language service with `type Contact = { name:string email?:string }` and
`component <Card title:string />`:

| At the cursor | Offered |
| --- | --- |
| `<Card ⟨here⟩/>` | `title`, with its documentation |
| `<Contact ⟨here⟩/>` | `name` and `email`, with their documentation |
| `{ <Card ⟨here⟩ }` | keywords and names only |
| `let foo = <Contact ⟨here⟩` | keywords and names only |

- **Action tags.** `completions` in `crates/nx-language-service/src/lib.rs` offers properties through
  `DocumentScope::element`, as hover does, which accepts a component or a record; record tags were
  added by `add-agent-library`, whose agent types are all records. Neither path accepts an action,
  though `<Saved id=1 />` constructs one, so `element` should accept actions. The
  editor-language-service spec promises property completions only "for a known component", so the
  spec widens with it.
- **A tag still being typed.** Until a tag is closed it does not parse as an `element`, and the
  position resolver recognizes property slots only inside one. Tree-sitter recovers each unclosed
  tag differently: `let foo = <Contact ` loses the `<` and reads `Contact ` as embedded text,
  `{ <Card }` keeps a bare `<` and identifier in an `ERROR` node, and `{ <Card title="a" }` keeps
  `element_name` and a `property_list` inside the `ERROR`. The resolver already reads raw tokens
  inside a recovered region to find a type annotation after `:`; the same approach would scan back
  from the cursor for an unclosed `<Name`, skipping strings and braced values, and collect the
  `name=` pairs already written so they are not offered again. This is the case an author is in
  most of the time while typing, so it matters more than the record case.

## Editor Navigation: Go-To-Definition And Rename

Go-to-definition is proposed in the OpenSpec change `add-go-to-definition`; rename is not.

`resolve-editor-positions` built a position resolver that answers "what construct is the cursor on?"
for hover and completion. Go-to-definition and rename need the same question answered and one thing
more: a *definition identity* for every reference — which declaration this name binds to, not merely
that it is a reference. That was an explicit Non-Goal of that change, and nothing was added for it.

What exists to build on: `PositionContext` already distinguishes `Reference` from `Declaration`,
`ComponentTag`, `PropertyName`, and `TypeAnnotation`, and the resolver was deliberately shaped not to
preclude the richer result — it classifies the position without deciding what a consumer does with
it. What is missing is resolution from a reference back to the declaration that binds it, across
documents, which is a `nx-hir`/scope question rather than a language-service one.

Rename additionally needs the inverse direction — every reference to one declaration — which nothing
currently indexes, and it needs to know which occurrences are the same name by identity rather than
by spelling. Expect that to be the larger half of the work.

## Language Service Cost Per Request

Two costs were accepted by design in `resolve-editor-positions` and are worth revisiting together
if editor latency ever shows up in profiling, rather than separately on suspicion:

- **The workspace is analyzed once per snapshot**, and a snapshot is what a request is served from.
  Nothing is cached across snapshots. This is the same gap as "Multi-File And Incremental Source
  Analysis" above, reached from the editor side.
- **Each position request re-parses the queried document**, because analysis discards the syntax
  tree and `ModuleArtifact` deliberately does not retain it — every consumer of the compile pipeline
  would pay for a structure only the editor reads. Measured at 0.09 ms against a snapshot build that
  type checks the whole workspace.
- **`LoweredModule::innermost_expr_at` scans the arena linearly.** Modules hold hundreds of
  expressions and it runs once per position query, so an index is not yet worth its invalidation
  surface — and a genuinely sublinear interval query needs an interval tree, because lowered spans
  neither nest reliably nor are all present. The query lives in `nx-hir` precisely so that decision
  can be made there without touching a caller.


## Web Editor Packages: What `add-web-editor-packages` Left For Later

The change that added [`language-protocol`](../openspec/specs/language-protocol/spec.md),
[`language-http-service`](../openspec/specs/language-http-service/spec.md) and
[`monaco-language-integration`](../openspec/specs/monaco-language-integration/spec.md) shaped four
packages for publication and stopped short of publishing them. Each item below is a change of its
own; none blocks using the packages from the repository's workspace today.

### Publishing the packages

- **The release pipeline attaches one npm tarball per release** and publishes only
  `@nx-lang/language`. Extending it to `@nx-lang/language-protocol`, `@nx-lang/language-http`,
  `@nx-lang/language-client`, `@nx-lang/monaco`, `@nx-lang/ir-runtime` and `@nx-lang/sdk-node`
  means a release manifest that lists several tarballs, the one-tarball assertion in
  `package-publish.yml` relaxed to that list, and trusted-publishing registration for each new
  name. Every new package already passes `pnpm run verify:package` (pack, check the manifest,
  install the tarball into a scratch project, import every export), so the pipeline change is
  mechanical.
- **`@nx-lang/sdk-node` needs per-platform native prebuilds** before a registry consumer can
  install it: a napi build matrix (Linux x64/arm64, macOS, Windows) attached to the release and
  wired through `@napi-rs/cli`'s optional-dependency convention, plus a first release of
  `@nx-lang/language` itself, which has a pipeline but has never been published — the Monaco
  package declares it as a peer dependency and this repository's workspace links `src/vscode` in
  its place until then.

### Folding `src/vscode` into the root workspace

The extension keeps its own nested pnpm workspace. The end state is one workspace in which
`@nx-lang/language` is a real package directory under `packages/language` holding the grammar,
language configuration and snippets; the extension is a member that depends on it and copies the
assets into its tree at VSIX packaging time (grammar contributions must be file paths inside the
VSIX); `src/vscode/scripts/package-language.mjs`, which fabricates the package today, is deleted;
and `@nx-lang/monaco` depends on it as `workspace:*` rather than through a `file:` link. That fold
moves the lockfile and working directory four CI workflows reference (`build`, `release`,
`package-publish`, and the VSIX publishing job) and must verify `vsce` packaging under a root
workspace, which has a history of friction with pnpm's symlinked dependencies — the extension
already bundles, which is the standard remedy.

### ReachMe's migration

In the ReachMe repository, once the packages are consumable, first confirm its `monaco-editor`,
`shiki` and `@shikijs/monaco` versions satisfy `@nx-lang/monaco`'s peer ranges (Monaco 0.56 or
later, Shiki 4); the ranges record what the playground and the package's tests exercise, not a feature
the package needs, so an older Monaco there means testing the package against it and widening the
range rather than moving ReachMe. Then: add `external/nx/packages/*` to its
`pnpm-workspace.yaml` beside the two entries it has (or, once published, depend by version);
replace `apps/web-app`'s `monacoNxLanguage.ts` and the highlighting half of `NxCodeEditor.tsx`
with `registerNxLanguage` from `@nx-lang/monaco`, supplying its multi-file draft as the workspace
callback and its authorization header through `@nx-lang/language-client`; mount
`createNxLanguageHandler` in the Hono API under `/api/language/*` with the same registry-backed
build context it already validates with; rename the `nx-language` `file:` link to
`@nx-lang/language`; and remove the submodule once every package it consumed is on the registry.

## Playground: What `rebuild-language-playground` Left For Later

The playground at `nxlang.org/play` (`sites/playground`, spec `openspec/specs/playground`) is a
language playground: NX source on one side and what its `root` returns on the other, shown by the
`<nx-value>` element of `@nx-lang/value-view` (spec `openspec/specs/value-view`), with the source
carried in the address and 17 checked examples. It began as a DrawnUI gallery
(`add-playground-site`); `rebuild-language-playground` removed DrawnUI, which the fiddle now owns.
The items below are what it deliberately does not do yet.

### A table for a sequence of records

The output shows every value as NX text, which is the one view. A sequence of records of one type is
where that is weakest: every row repeats the property names, and values don't line up to compare.
A table toggle on such a sequence — the property names as columns, one row per record, as
`console.table` and notebook tools show them — would fix that without a second format elsewhere.
The node annotations `evaluateNx()` returns already say which nodes are a sequence of `Task`, so
this is `value-view` work alone.

### Evaluating on hover in the editor

Hovering a function in the language service shows its signature. When its arguments are known
from the source — a call with literal or constant arguments, or a function with no required
parameters such as `root` — hover could also show the value it returns, printed with the formatter
`nx-api` now owns (`format_nx_text`). NX is pure, so evaluating on hover has no side effects to
guard against, only cost: it needs a step budget, and an LSP hover is markdown, so it shows NX text
rather than the `<nx-value>` element. It touches `nx-language-service` and every editor host, which
is why it was left for a change of its own.

## The Visual View: What `add-visualizer-declarations` Left For Later

The playground's NX pane opens on Visual, the `<nx-viewer>` reading of the source
(`packages/viewer`, spec `openspec/specs/viewer`), with Source second. The viewer's own folding
rules are tested under jsdom (`packages/viewer/test/element.test.ts`), but the playground around it
is not.

### Playground tests for Visual and its folds

The playground's tests are `node --test` over its modules, with no React or DOM setup, so nothing
automated checks the following:

- Visual is the first mode and the one a document opens on.
- Collapse all and Expand all show only in Visual.
- Folds are kept while the reader switches to Source and back.
- Folds are forgotten when an example is chosen or Back or Forward opens another document.
- A fold that hides or clears the selection updates the playground's `selection`, so Source puts the
  cursor where Visual shows it.

The viewer has behavior that jsdom cannot check either, because it needs layout:

- Chevrons show only while the pointer is over the reading.
- Scroll anchoring keeps a unit in place when it folds or opens.

A Playwright check against the dev server, like the browser probes used while building the view,
would cover both lists (review finding RF33 in
`openspec/changes/archive/2026-10-16-add-visualizer-declarations/review.md`).

### One Shiki highlighter for the editor and the reading

A host that shows both the editor and the reading builds two Shiki highlighters for NX. The
editor's is built inside `registerNxLanguage` (`packages/monaco/src/index.ts`,
`prepareHighlighter`) and kept there; the reading's `colors` come from `colorize` over the one
`@nx-lang/value-view`'s `loadHighlighter` builds (`packages/value-view/src/highlight.ts`). The
playground's reading pane (`sites/playground/src/reading/ReadingView.tsx`) and the DrawnUI fiddle's
Visual view (`nx/src/visual.ts` there) both do this. Each highlighter instantiates its own copy of
Shiki's Oniguruma regex engine and compiles the NX grammar, so the first time the reading shows it
pays that again, in memory and in a short delay; nothing is downloaded twice, since a bundle holds
Shiki once. The two also take their themes separately, so a host could give them different ones by
mistake, though both hosts pass the same.

Sharing one would take a new `@nx-lang/monaco` export that hands out the highlighter
`registerNxLanguage` builds, or a way to pass it one, which hosts then give to `colorize`. It saves
the second engine and grammar and keeps the themes in one place; readers see no difference, since
the two already color alike. Left out of `add-visual-view-to-drawnui-fiddle` (design decision 3,
review finding RF7) because it adds to `@nx-lang/monaco`'s API for a one-time cost.

## The Visual View: What Is Left After 0.14.0

NX 0.14.0 made `<nx-viewer>` read less like code: element kinds in words on property lines, case
descriptions, elements that start open, and a list of unset properties. What follows is the rest of
that plan and what building it turned up. Most of it came from ReachMe's chat link editor, which
hosts the viewer as its Visual view.

Two closed proposals hold worked-out designs for much of this, written before 0.14.0, so check them
against the current viewer spec before using them: `polish-visual-values` (PR #106) and
`name-kinds-and-open-values` (PR #111).

### Reading improvements

- **Kind labels on list items.** An `ElementVisualizer`'s `label` reads only where a property holds
  the element (`writeNested` in `packages/viewer/src/source.ts`). An item of a list, drawn as a row
  (`writeRow`) or on a line (`lineParts`), reads by its type's name, so a ReachMe action labeled
  "Save contact" reads `SaveContactAction`. The label already reaches the viewer, so this is a viewer
  change only. To settle: whether an item with no label keeps its type's name, which leaves component
  code reading as it is typed, or reads in words as a kind on a property line does.
- **References without braces.** `{supportAgent}` and `{env.space.md}` would read as a chip with the
  name alone, with an arrow that goes to the name's declaration when it is in the document. Today the
  braces show and Go to is in the `⋯` menu only. Other braced expressions keep their braces.
  Designed in PR #106.
- **Summaries of folded values.** A folded element value with no title, text or id would read a quiet
  line of what it sets, or a count such as "6 questions". A folded item whose text is its content
  needs the same: ReachMe's `AgentStep` and `FollowUpStep` say nothing of their prompt. Designed in
  part in PR #106.
- **Values that hold elements.** A property whose element value holds another element value, as a
  question flow's `completion`, reads as one long line of tags. It would read as a folded group of
  rows. Designed in PR #106.
- **Fields for an element read as a group.** An element drawn as a group of rows, as ReachMe's
  `QuestionFlow`, shows its own properties by their source names, without the property labels and case
  descriptions an inspector shows (`presentation  stepped`).
- **Fewer type names in the unset-properties list.** A property with no default and no choices shows its
  type's name at the right, as `SchedulingConfig`, which is noise to someone who is not writing code
  once a description says what the property does. The type would show only for a property with no
  description. Defaults and choices stay as they are.
- **Unset properties on outlined items.** Items such as a survey's questions have no `+N`, since they
  have no inspector to add a property into.
- **Long comments start folded.** A comment block of more than three lines would fold to its first
  sentence, so a file's header does not push its content down. Designed in PR #106.
- **Labels in the UI font by default.** `--nx-viewer-prose-font-family` falls back to the code font,
  so labels do too unless the host sets it. Designed in PR #106.
- **Room for the "Out of date" badge.** It floats over the reading's top right corner and covers text
  there. It would take a row of its own while it shows. Designed in PR #106.
- **Labels and order for union cases.** A `CaseVisualizer` gives a case a description but no label, so
  `to_bottom_right` reads as written, and cases list in declaration order.
- **Diagnostics in the reading.** A host cannot hand the viewer diagnostics to mark on the rows that
  hold them, so ReachMe shows a problem only in its Problems tray while Visual is open.

### Structural edits

`sourceEdit` has no edit for these, so an author makes them in Source:

- **Replace an element's kind** with another of the property's declared type, such as a solid
  background with a gradient, keeping the properties both have.
- **Add an element-valued property.** `addProperty` takes no element. It would write a skeleton of the
  property's type, with its required properties to fill in. The unset-properties list sends these to
  Source today.
- **Insert an item in a list**, before or after another or in an empty list, with the same skeleton.

### Smaller gaps

- **An element added while the viewer is away starts open.** Once the reader has folded anything, a
  host that makes a new viewer hands it the folds alone, which do not say what is new. Keeping what
  the reader opened as well as what they folded would fix it. A host can avoid it by keeping the
  viewer mounted.
- **Folds shift when an item is added or removed above others in Source.** A source tree keys an item
  of a list by its position, so an item written before others takes the key of the one it pushes down,
  and each fold stays on the position rather than the item. The viewer carries folds along only for
  the moves and deletes it makes itself. Keys taken from an item's `id` where it has one, or matching
  the items of the old and new trees, would keep folds and the selection on their items.
- **A row that takes the selection as it folds** shows its inspector only at the second click.
- **A row of a collapsed kind that has children.** Selecting something hidden in its inspector, from
  Source, also opens the children the reader had closed; and Collapse all leaves the row open when it
  is selected and nothing around it folds.
- **Narrow panes.** Under about 360 pixels, a deeply nested row can push its buttons past the
  highlight, since its title keeps a minimum width.
- **Text after an element on its line**, as the `}` in `if show { <Badge /> }`, starts at the pane's
  edge and can be cut off.
- **Case descriptions.** A row that shows an unset default has none, the case list's filter does not
  search them, and one given to a case that holds properties gets the general
  `payload-union-case-requires-constructor` diagnostic.
- **The graphics browser check** timed out four times in a row during PR #116 and has passed since.
  The cause was not found.

### Language service

- **Completion after a type name in braces.** After `kind={ChatIdentityKind.`, completion offers
  keywords and every symbol instead of the union's cases. A bare value (`kind=`) already completes to
  them. Designed in PR #106, with `.` as a trigger character.
- **Host visualizer modules.** A host that supplies its own visualizers must pass them as a context
  document, which authored code can import and whose diagnostics reach every answer. ReachMe runs two
  language services to avoid that, and analyzes each edit twice. Proposed as
  `add-host-visualizer-modules` in PR #103, which is open.
- **A library registry for snapshots.** A language snapshot takes context documents, not a library
  registry, so `import "../question-flow"` does not resolve in it. ReachMe generates editor variants
  of its libraries to get around this.

## Value Constraints: What `add-value-constraints` Left For Later

`add-value-constraints` gave numeric types a `where` clause, `float32 where in 0.0..=1.0`, checked
when a program is compiled and, in the IR runtimes, when it runs (`openspec/specs/value-constraints`).
It left these for later:

- **Strings.** Length and pattern constraints, `string where length in 1..=80`, need a different
  term vocabulary and a JSON Schema mapping (`minLength`, `pattern`).
- **Sequence counts.** `int+ where count <= 10` is rejected today, since a constraint applies to one
  value; a count constraint would bound the sequence itself (`minItems`, `maxItems`).
- **Named bounds.** A bound is a literal. Allowing a named constant, `in 0..=MaxColumns`, needs
  constant evaluation across modules.
- **General predicates.** `||`, `!=` and calls are refused with `invalid-constraint`. A union of
  intervals or an arbitrary predicate would lose the one-interval shape the schema, the viewer and
  the IR entry rely on.
- **Integer overflow on the same node.** Overflow checking ("Bounds checks are specified but not
  enforced" above) could ride on the `check` node, `[28, operand, type, site]`, which is shaped so
  it can (design open question 2).
- **Executable source codegen.** Generated JavaScript and TypeScript check values bound inside the
  program (`nxCheckConstraint`), but their host types and schemas keep the base type, so a value a
  host passes in is not checked at the boundary, and a numeric match pattern is refused there as
  every match is.
- **Signature help.** The language service offers no signature help yet (it is a reserved query).
  When it does, a constrained parameter is to read as hover spells it, `amount: float32 where in
  0.0..=1.0`.
- **Typing a default against its sibling fields.** A record or union-case default is typed with
  its sibling fields as values of unknown type, so a constrained field's default whose type depends
  on a sibling's type is checked when it runs, whatever that type is:
  `{ a: int where >= 0  c: int where >= 0 = {a} }` checks `c` though `a` already satisfies it. (A
  default whose type does not depend on a sibling, such as a call with a constrained return type, is
  treated as anywhere else.) Typing a default with the fields' declared types would drop that check
  and would also report a default that does not fit its field, such as
  `{ n: int  label: string = {n} }`, at compile time rather than when it runs. That second effect
  changes what programs compile (some runtime tests rely on such a default), so it is its own
  change.
- **Naming the alias in `constraint-violation`.** The message spells the site's resolved type, so
  `type Low = Ratio where <= 0.5` with `let l: Low = 0.75` names `float32 where in 0.0..=0.5`, not
  `Low`. Naming the alias the site was written with, beside the resolved interval, would point the
  author at the declaration to read.

## The DrawnUI Fiddle: What `add-nx-to-drawnui-fiddle` Left For Later

NX is a language of the DrawnUI fiddle engine (`DrawnUi.FiddleEngine`, the engine behind
drawfiddle.com): the fiddle compiles NX in the visitor's browser with `@nx-lang/sdk-wasm` against a
DrawnUI catalog it generates from the `drawnui-react` package it ships, evaluates `root` with
`@nx-lang/ir-runtime`, and draws the result with DrawnUi.React. Its shares carry the compiled NX IR
and play without the compiler. Nothing DrawnUI-specific entered this repository for it; what did was
the host-context build in the wasm SDK, compact IR, the Monaco peer range, and the npm release
track for the workspace packages. The items below were deliberately left out.

### The catalog as a library artifact

The catalog is a second source module the visitor's document names as an implicit import, so every
compile reanalyzes the external component declarations, which never change. It is a source module
rather than a dependency because an imported external component loses its defaults and its
inherited properties (NXE12/NXE13). Once that is fixed, the catalog can be a library artifact
analyzed once and shared by every compile — the win is proportional to how much of each compile
is the catalog, which is most of it.

### The fiddle's compile in a Web Worker

The fiddle compiles on the main thread: a compile takes on the order of 100 ms and a trap is
recovered by rebuilding the host in under 2 ms, so the tab stays responsive and a crash costs one
run. The playground's worker adds a deadline and isolation that the fiddle does not have, so a
compiler hang — none is known; the compiler is a type checker and code generator with no
non-terminating paths — would freeze the tab. Blocked on nothing but a reason: the worker's
message protocol, the deadline and the crash handling are the playground's `src/worker`, and
moving them to the fiddle is a port that adds a thread hop to every compile and every hover.

### An old `T[]` property is reported twice

Found by `update-fiddle-to-nx-occurrences`, compiling a share saved under NX 0.3.0. The source
`type Plan = { colors: string[] }` gets two errors on one line:

```
L4: `[]` is not a type suffix; a sequence is written `*` or `+`
L4: Property 'colors' has type string*, which admits zero; a property admits zero only through the `?` mark on its name: write `colors?:string+`
```

The first comes from `removed-list-suffix` in `crates/nx-syntax/src/validation.rs`. Lowering then
reads `[]` as `*`, so `optional-in-type-slot` in `crates/nx-types/src/infer.rs`
(`check_property_slot`) reports the recovered type as well. The second message is the complete
fix-it, and the first only half of one. In a property slot, one diagnostic would be better: the
`name?:T+` fix-it at the `[]`. Outside a property slot, the first message alone is right.

Fixing it touches two crates, since the syntax check does not know it is in a property slot and the
type checker does not know the `*` was written `[]`. So it waits. No workaround is needed: the
second message already says what to write, and a migrated source compiles.

## Testing The DrawnUI Fiddle On 0.12: What PR #84 Left For Later

Testing the DrawnUI fiddle against NX 0.12 before its release found four NX issues, which PR #84
fixed. Its two review rounds (`/mnt/project-files/reviews/pr-84-review.md` and
`pr-84-review-2.md` in the project files) left these items for later.

### The unbraced `let` value hint misses some spellings

`let c: Color = env.color.accent` now reports "Qualified name in unbraced let value", with a note
to brace the value (`analyze_error_context` and `unbraced_qualified_let_value` in
`crates/nx-syntax/src/validation.rs`). The hint reads only the value's own line, from the error
node the parser left. These spellings still get the generic "Syntax error":

- a value on the line after the `=` (`let c =` followed by `env.color.accent` on the next line);
- a trailing `;` (`let c = palette.blue600;`);
- `export` or `private` followed by more than one space;
- a space before the dot (`let c = env .color.accent`);
- an `environment` default (`environment fit: Fit = env.color.accent`).

In each of these, lowering still drops the partial value, so the syntax error is the only error.

A more robust hint would come from the grammar: a recovery rule for a dotted name in a `let`
value, rather than text matching on the error node.

### The swatch's color input stays when its picker is dismissed

Clicking a color swatch in Visual adds a hidden `<input type="color">` over it and opens the
browser's picker (`#pickSwatch` in `packages/viewer/src/index.ts`). It is removed on `change`, but
a picker dismissed with no change fires none, so the input stays in the frame until the next pick,
and a screen reader still finds it as "…: pick a color". Browsers give no reliable "closed without
a change" event; removing it on `blur`, on re-render and in `finishEditing`, with `aria-hidden`,
would cover it (review R3-2, `/mnt/project-files/reviews/pr-84-review-3.md`).

### A library build drops library-selection diagnostics

`prepare_library_source_file` (`crates/nx-program/src/artifacts.rs`) now asks
`selected_program_libraries` for every library a module reads, so a sibling's contract typed by
one of their types is checked. The selection's diagnostics are discarded there, because the
module's own import diagnostics already cover the libraries it names. A transitive dependency that
is missing from the registry would then go unreported at that point, and a sibling's property typed
by one of its types would accept any value. This was found by reading the code and has not been
reproduced. Loading a library whose dependency is missing probably fails earlier; a test should
settle it.

### Every module carries every library module of the graph as a peer

To resolve a peer's contract written with a library type, `share_graph_namespaces` gives every
module of a workspace or library graph every module of every library the graph reads, as a peer
module and namespace. That is a map entry with a cloned `String` key per pair, on every
re-analysis. It is modest today, but it grows with the number of modules times the size of a large
design system. Sharing one map of library peers across a graph, behind an `Arc`, would remove the
per-pair cost.

### The sRGB channel fixture is regenerated by hand

`crates/nx-value/src/srgb-channel-cases.json` holds the screen channels that Rust's
`nx_value::color::srgb_channels` and TypeScript's `colorToSrgb` must return bit for bit. The
ignored test `print_srgb_channel_cases` prints them, and the output has to be pasted into the
file. Its list of colors also duplicates the fixture's. An update mode like `NX_UPDATE_CORPUS`
would write the file directly.

### List cells in the fiddle don't see the list's environment

Fixed by the fiddle part of `move-drawnui-player-to-session`. Cells that DrawnUI draws from an
`ItemTemplate` were evaluated without the environment where the list sits, so a list inside a dark
`provide` block showed light-mode tokens. The player now realizes each cell as an item of the
session, which builds it in the environment of the list's position.

## The Session: What `add-reactive-template-runtime` Left For Later

The Rust IR runtime keeps a root's output current with a `Session`
(`crates/nx-ir-runtime/src/session/`, specified by `reactive-runtime`). It replaced the instance
tree of `support-rust-hosts` and `add-tracked-reactivity`, and settled what that tree had left
open: the runtime walks its own output, so a host no longer finds and visits descriptors; rows are
kept by an author's key (`add-type-keys`); and the unit that runs again is a template hole, not a
component's whole body. The reactive model is the tree's, with finer computations: every hole,
block and derived result is a tracked computation with a record of what it read, a change marks
the computations that read it, and a result that comes back the same stops the change there. What
follows is still open.

### The TypeScript session: what stays open

`@nx-lang/ir-runtime` has the whole session of the Rust runtime: `renderOnce` (stage 1,
`add-typescript-render-once`), `startSession` with every member of `@nx-lang/sdk-wasm`'s `NxSession`
(stage 2, `add-typescript-session`), and `reload` with its undo (stage 3, `add-typescript-hot-reload`).
Every session script of `specs/value-stream/runtime/` runs to its end, and the Rust stress test's
runs, reloads included, are replayed in the pull request build and each night
(`specs/value-stream/README.md`, *The stress replay*).

Two differences from the Rust runtime stay open (`docs/nx-ir-format.md`, *TypeScript runtime*): no
stack bound of its own, and number keys that do not tell an `int` from a float. The first is the
one difference the stress replay expects.

What reload leaves open, in both runtimes alike:

- **A function type's result is not compared on reload.** The Rust runtime's type of a function
  holds its parameters and no result, so a state field retyped from `(x: int) => int` to
  `(x: int) => string` counts as unchanged. A function value never passes the value check, so only
  an optional field that holds nothing could keep its state across such an edit. Compare the
  result too once the runtime type holds one (add-typescript-hot-reload, open question 3).
- **New root arguments with a reload.** A reload keeps the root arguments and environment values
  the host last set, so an edit that changes the root's parameters fails the reload and the host
  starts a new session. A previewer that passes its conversation state as root arguments would
  rather give the new arguments with the reload. If it is needed, add it to both runtimes in one
  change (add-typescript-hot-reload, open question 4; `add-hot-reload`, open question 5).
- **Keeping the DOM across a reload.** A reload is a reset batch in a new epoch, so a `DomSink`
  rebuilds its container and the preview's scroll, focus and transitions start over. A same-epoch
  reload that keeps node ids needs a stream section that frees types and templates and a diff of
  the new build against the old tree, in both runtimes (add-typescript-hot-reload, open question 2).

### Hosts still to move

The DrawnUI fiddle's `nx-rust` language pins a released runtime with the instance tree, and its
spec (`fiddle-nx-rust-language`) still says so. It moves in `move-drawnui-player-to-session`. Measured there on 2026-10-09,
in a native release build, an event cost about 10 µs for each control of the component that
changed (709 µs for a template of 65 controls), nearly all of it one component rendering its whole
body again for one changed label. That is the cost a hole-level update removes, and the number to
compare the session with when the fiddle moves.

### Items a host instantiates lazily

A template called for one item at a time (a function-valued property) is covered: a host realizes
the items it shows with `Session::realize_item` and releases them (`move-drawnui-player-to-session`).
Two things are still open:

- **A range of a `for` block's rows.** A session builds every row of a loop. A host needs a way to
  ask for a range of a loop's rows, and to let rows go while the loop still has their place.
- **Work in proportion to the list on each change.** The items field of a templated list is data
  the stream writes whole once. After that, a change to a list of two or more items is written
  with list ops (an edit to one of 10,000 items writes 49 cells, where it wrote about 60,000). The
  session still runs the list expression again, compares every item and computes every key, which
  is about 10 ms for 10,000 items in `session_bench`, though only the realized items are built.
  Sending and diffing the list by range would remove that. The fiddle's 100,000-item template took
  about 120 ms to load with nothing in the collection visited.
- **A list of fewer than two items is written whole.** A value hole that holds one item is that
  item in the stream, not a list, so a change from or to one item writes the field with one `SET`.
- **One construction written at a field that takes many.** `ItemsSource={<Contact ... />}` is a
  child of the element's template, with no position. Ordinary evaluation gives the field a list of
  one record, and the stream template gives it the bare record, so a session's first value differs
  from `render_once` evaluated by the model there. The IR templates section refuses a position on
  a property's child today (`property N has a content position`), so the fix is a format change in
  every reader. Such a field is set by no expression, and `realize_item` refuses it.
- **A record's key is found by type name.** A record value carries its type's name and no module.
  When two modules declare a keyed record type of one name, the session takes the one in the module
  of the template function, else the first in module order. A value's type identity would settle
  it.

### A dispatch skip in the bare lifecycle APIs

`dispatch_component_actions` and the TypeScript runtime's dispatch still render the body after
every batch, so a host that drives the lifecycle without a session keeps that behavior and the
corpus's lifecycle results stay what they were. Skipping there needs the instance to carry what
its render read, which the stored form does not hold.

### Looking up a kept result by the variant last used

When the session keeps several variants of one derived result, a lookup tries them in the order
they were kept. A lookup could try first the variant the same computation last used, which is the
one it most often needs again. This is left out for simplicity: a result has few variants, and a
miss costs only the revision checks of the variant tried.

### Static values, constant holes and server components

A template's constant holes are still computed once for each instance, and a value the compiler
could build at compile time is built at run time. Both are phase 6. The design also leaves room
for a session whose components run on a server and whose stream crosses a socket
(`add-reactive-template-runtime` design, Decision 21); nothing implements it.

## Integers past 2^53: the Rust IR runtime computes, the TypeScript one refuses or rounds

**Observed.** `int` is specified as exact over ±(2^53−1) with checked arithmetic, and no engine
enforces it. Outside that range the two IR runtimes do different things with the same image:

| Expression | Rust (`nx-ir-runtime`) | TypeScript (`@nx-lang/ir-runtime`) |
| --- | --- | --- |
| `3037000500 * 3037000500` | `-9223372036709301616` (wrapped at 64 bits) | `9223372037000250000` (rounded) |
| `9007199254740991 * 9007199254740991` | `-18014398509481983` | `8.112963841460666e+31` |
| `9007199254740992 + 1` | `9007199254740993` | fails with `nx-ir-number` |
| `9007199254740993 > 1` | `true` | fails with `nx-ir-number` |

The Rust runtime carries every integer as an `i64` and uses wrapping `add`, `sub`, `mul` and `mod`
(`binary` in `crates/nx-ir-runtime/src/eval.rs`). The TypeScript runtime carries an integer as a
`number`, so a result past 2^53 silently loses precision, and it reads a constant outside the safe
range as an `nx.int` record that arithmetic and comparison refuse. Inside the safe range the two
agree, which is everything the conformance corpus computes.

This was a decision, not an oversight (`add-rust-ir-runtime` review, RF2): making the Rust runtime
fail or round as JavaScript does would give up exact 64-bit integers to match the other host's
limitation, for behavior that is specified to become an error anyway. The difference is written
into the `rust-ir-runtime` spec as its one exception to "the same value and the same code as the
TypeScript runtime", into `docs/nx-ir-format.md`, and pinned by
`integers_past_the_float_safe_range_compute_as_wrapping_int64` in
`crates/nx-api/tests/codegen/ir_runtime_tests.rs`.

**Why it might matter.** None of the three behaviors is the specified one, and two of them are
silent: a wrapped product and a rounded product are both wrong numbers that look like results. A
program that overflows gets a different wrong answer on each host, and only some overflows on one
host report anything. The Rust IR runtime is the engine behind
`nxlang run` and the corpus's recorded results, so wrapping becomes what NX does
natively by default rather than one runtime's detail.

**What would settle it.** The range-enforcement change described under "Bounds checks are specified
but not enforced" above, done in both IR runtimes at once so they agree again:

- Give overflow its own diagnostic code, shared by both runtimes, rather than reusing
  `nx-ir-number`.
- Rust: replace the wrapping operators with `checked_*` plus a range check, including negation and
  `MIN / -1`.
- TypeScript: check each integer result with `Number.isSafeInteger` (about 2.5 ns per add, measured
  above), which also catches the silent rounding.
- Decide what the range is per type. `int` is ±(2^53−1) on every backend; `int32` is its own range
  and needs the operator's checked type, since the IR erases the integer width (see the previous
  section); `int64` cannot be checked on the TypeScript side until it is carried as a `bigint` (see
  "`int64` is still a JavaScript `number`"). Until then the Rust runtime can either check `int64`
  at 64 bits, and so compute values the TypeScript runtime cannot, or hold it to the `int` range.
- Decide whether a constant outside the safe range is an error where it is written, as the checker
  could report, or only where it is computed with.
- Remove the exception from the `rust-ir-runtime` requirement, and add conformance corpus cases for
  overflow on each operator, which both runtimes then have to pass.

**Related.** Integer-width range enforcement is also deferred. `retire-hir-interpreter` lists
checked arithmetic as a non-goal and only removes the interpreter's 32-bit wrap.

## Entities in text content are kept as written

**Observed.** The grammar lexes `&amp;`, `&#10;` and `&#x0A;` in a text run as `entity` tokens, and
the language tour says `<Tag:raw>` exists "to prevent interpretation of braces or entities". No
backend decodes them, though. Lowering copies a run's source text (`text_run_value` in
`crates/nx-hir/src/lower.rs`), so `<Label>a &amp; b</Label>` binds `text` to `a &amp; b`. The
escapes `\@`, `\{` and `\}` are decoded there (`implicit-primitive-conversions` RF21). Entities
were left alone because decoding them is a design choice, not a bug fix.

**Why it might matter.** `implicit-primitive-conversions` made a text body a user-visible string
at a `string` content property, so the undecoded form now reaches hosts and output. Decoding raises
two questions:
- **Which names.** The scanner accepts any `&name;`. Candidates are XML's five (`amp`, `lt`, `gt`,
  `quot`, `apos`) plus numeric references, or HTML's full table. An unknown name could be kept, or
  it could be a diagnostic.
- **Where.** A typed body such as `<Note:markdown>` is handed to a host that parses it again.
  Decoding `&lt;script&gt;` before a Markdown renderer sees it turns escaped text into raw HTML. A
  plain body at a `string` site has no second parser, so decoding it is safe.

**What would settle it.** Choose the name set and whether typed bodies decode. A likely answer is to
decode XML's five and numeric references in plain text, reject an unknown name, and pass typed
text through unchanged for its host to interpret. Put the decoding in `text_run_value` and add
checker diagnostics and a conformance corpus case. Then make the tour's `raw` sentence true, or
reword it.

**Related.** The same function decodes the escapes. `\{` in a plain body does not parse today,
although the `text_run` grammar lists `escaped_lbrace`.

## A dependency's generic record can be named but not patched

**Observed.** An imported generic record can be applied; its derived update companion cannot. With a
`boxes` library exporting `export type Box = { T:type item:T }`, a consuming module that writes
`import { Box } from "../boxes"` may type a field `<Box T=int/>` — which generates
`global::Test.Boxes.Box<long>` in C# — but the same module writing `<Box.Update T=int/>` is refused
by the checker:

```
error: 'Box.Update' is not a generic record, so it cannot be applied
```

The block is in `applied_type` (`crates/nx-types/src/infer.rs`), which asks
`record_type_params_of` for the tag's parameters and reports `applied-type-not-generic` when the
list is empty. For an imported companion the list is empty: the companion is derived from its
target rather than declared, and `resolve_record_definition` reaches an imported record's
declaration but not the parameters of the companion derived from it. Aliasing does not get around
it — a dependency that exports `export type IntBoxPatch = <Box.Update T=int/>` (legal in the
library that declares `Box`) is refused at the *consumer's* use of `IntBoxPatch`, with the same
diagnostic. A *non-generic* record's companion crosses an import fine: `Thing.Update` over an
imported `Thing` generates `global::Test.Boxes.Thing_update`.

This is not new; it reproduces unchanged at `a3882f3`, the `record-type-parameters` commit that
added generic records.

**Why it might matter.** Patching is how NX changes a record, so a generic record a library exports
is one its consumers can hold and pass but never patch — the generic case is the only one with that
hole. It also decides a question the `add-range-type-and-operators` review left open (RF24): C#
typegen detects a generic update companion through the export graph or the prelude, and a
dependency's is in neither, so a member typed by one would get no closed formatter *and* no
warning. That branch is unreachable only because the checker refuses the shape first. Lifting this
limitation without giving typegen a dependency arm would turn it into silently uncompilable C#, the
failure RF6, RF22 and RF23 each closed for the other suppliers.

**What would settle it.** Make a derived companion carry its target's type parameters across an
import, so `record_type_params_of` answers for `Box.Update` wherever `Box` is nameable — the same
answer `ModuleTypes::record_type_params` already gives typegen for an imported record's own
parameters (`crates/nx-cli/src/typegen/model.rs`). Then add the dependency arm to
`generic_update_companion` and `closed_update_formatter_for`
(`crates/nx-cli/src/typegen/languages/csharp.rs`) and compile the result: a closed formatter over a
dependency's companion is the case the shared `_NxFormatters.g.cs` already collects dependency
`using`s for, which is untested today because nothing can reach it.

**Related.** RF24 in `openspec/changes/add-range-type-and-operators/review.md` records the typegen
half and why it was left. The `cli-code-generation` requirement says a closed formatter applies to
"a companion another assembly declares — the prelude's, or a dependency's"; only the prelude's half
is reachable.

## `typegen` emits C# for a type error `nxlang run` rejects

**Observed.** A field typed by a generic record's update companion *without* type arguments is
rejected by the checker but accepted by `nxlang typegen`, which then emits C# that does not
compile. For:

```nx
export type Box = { T:type item:T }
export type P = { patch:Box.Update }
```

`nxlang run` reports `Type parameter 'T' of record 'Box.Update' was not specified; write
<Box.Update T=.../>`, from `require_type_arguments` in `crates/nx-types/src/infer.rs`. `nxlang
typegen --language csharp` on the same file exits 0, prints nothing, and writes
`public Box_update Patch { get; set; }` beside the `Box_update<T>` it declares, which is
`error CS0305: Using the generic type 'Box_update<T>' requires 1 type arguments` — three times in
the one file, since the member, the update companion and the property table all name it. The
unapplied *record* is caught in both (`item:Box` reports `type-parameter-not-specified` from
typegen as well), so it is the companion spelling alone that slips through. An imported companion
behaves the same way.

Pre-existing: it reproduces unchanged at `a3882f3`.

**Why it might matter.** `typegen` does surface checker errors — the same command reports
`applied-type-not-generic` for a dependency's companion — so this is a gap in which diagnostics
reach it rather than a deliberate boundary. A contract author gets a clean run and a build failure
in the host language, which is the failure mode the C# emitter's companion warnings exist to
prevent.

**What would settle it.** Find why `type-parameter-not-specified` does not reach typegen's
diagnostic set for the companion spelling while `applied-type-not-generic` does, and close it. The
likely cause is that `require_type_arguments` runs where typegen's shallower type resolution does
not reach, in which case the fix is to have typegen fail on the checker's diagnostics rather than
re-derive them. A regression test belongs beside
`a_generic_update_companion_csharp_cannot_format_is_reported` in `crates/nx-cli/src/typegen.rs`:
generating this source should report, not produce a file.

**Related.** "A dependency's generic record can be named but not patched" above is the other half of
what a probe of generic companions across library boundaries turned up.

## Inference invents `object` where it should ask

**Observed.** The join has exactly one fallback. `common_supertype`
(`crates/nx-types/src/semantics.rs:36`) tries each side against the other and, when neither
satisfies the other, answers `Type::named("object")`. The inference context's own
`common_supertype` (`crates/nx-types/src/infer.rs`) recurses through records and sequences,
joins their occurrences, and then delegates to that same fallback. So a join that failed and a join that
genuinely landed on `object` are the same answer, and nothing downstream can tell them apart:

```nx
let v = { if c { 1 } else { names } }   // object
let xs = { 1 "two" }                    // object+
```

The value of this is that a declared `object` still works, because a declared type does not go
through the join at all. Each of these is accepted today, and would keep working under the stricter
rule below — the expected type is pushed to the items or the value, and each is checked against
`object` individually:

```nx
let xs:object+ = { 1 "two" }
<Box items={1 "two"} />                                    // items:object+
let pick(c:boolean, n:int, s:string): object = { if c { n } else { s } }
```

That matters because it means the stricter rule needs no cast expression to escape to, which is the
usual reason a rule like this is deferred. NX has no cast today and would not need one for this.

**Why it might matter.** An inferred `object` is a failure reported as a success, and the
diagnostic then surfaces at the *consumer* rather than at the line that wrote the mismatch. RF8 in
the `flat-sequences` review is the shape of it: an empty match arm joined with an element produced
`object`, and what the author saw was `expects A+, found object+` at the binding, several lines
from the conditional that caused it.

The rule worth adopting: **inference never invents `object`; a site may always ask for it.** Where
the join has nothing better than `object`, that is an error naming both types, and the author
answers it with an annotation — which is a thing they can already write.

**What would settle it.** Not a change to the fallback on its own. Today an `if` computes
`common_supertype(then, else)` and only then compares the result to the expected type, so making
the join error would reject the annotated `pick` above along with the unannotated cases. The
expected type has to be pushed down into the branches and each branch checked against it, with the
join used only where there is no expected type. That is bidirectional checking for conditionals,
and it touches every join site rather than the sequence-shaped ones.

Before flipping it, survey where an inferred `object` legitimately arises: `examples/`,
`sites/playground/src/examples/nx`, `docs/drawnui-proposal`, and the fiddle catalogue. Note that
`object` has three other sources that this rule does not touch and must not disturb — a declared
annotation, the host boundary, and codegen's erasure of `Element` and of component type parameters
(`crates/nx-codegen/src/builder.rs`).

**Related.** `flat-sequences` made the join lift an item to a sequence, so a failed join between an
item and a sequence now surfaces as `object+` where it used to surface as `object`. Both are the
same "the join gave up" answer and this rule would treat them alike. "A Declaration Named After A
Primitive Is Constructible But Unnameable" above covers `object` from the other side: it is a
`Type::Named` rather than a `Type::Primitive`, which is why a user declaration can shadow it.

## Removing `null`: what `occurrence-cardinality` settled and what it left open

**Done.** The `occurrence-cardinality` change (v0.4.0) removed `null` and `T[]`. A type reference is
a base type with at most one occurrence suffix — `T`, `T?`, `T+`, `T*` — `{}` is the one absent
value, a property admits zero only through `name?:T`, type arguments are exactly-one types, the
ternary is gone, and `x?`, `x?.m` and `x ?? y` are the presence test, the step and the fallback.
The three behaviours the `flat-sequences` review left for it — a null's type deciding its shape
beside a sequence, an absent sequence contributing one null item, and the lone content child with
no shared rule — all went with the null value: an absent `T?` is zero items, and a lone child binds
by the declared occurrence in the checker and all three engines, pinned by the `occurrences`
conformance program. `openspec/specs/occurrence-types`, `optional-properties`, `presence-operators`
and `sequence-model` are the record; `type-reference-suffixes` was deleted with it.

**Deliberately left open.**

- **Mapping `?.` over a sequence.** `xs?.name` on a `+` or `*` receiver is rejected naming `for`.
  XPath maps a step over every item; NX may want that, but it is a second meaning for `?.` and it
  was not needed by any corpus file.
- **`T*` in a property slot.** `items:T*` is rejected with the fix-it `items?:T+`, so that every
  way to admit zero is the mark on the name. A slot spelling `T*` would read the same and save a
  rewrite for hosts whose lists are naturally empty; it was kept out so the rule stays one rule.
- **Hover rendering of `{}`.** The type of `{}` renders as `{}` in diagnostics. Whether a hover over
  a `{}` expression, or over a binding whose type is `never?`, should say the same, `{}` with a
  note, or nothing, was not decided; the language service prints whatever `Type`'s `Display` prints.
- **The `object?` ambiguity.** `object` is exactly one value and admits a `+`/`*` value only at an
  `object*` site. A value typed `object?` therefore cannot hold a sequence, which is right for the
  lattice but means there is no single type that admits "anything at all"; whether one is wanted
  belongs with the `Element`/`object` naming questions.
- **`never` as a writable name.** `{}` has type `never?`, and `never` still renders as a name a
  user declaration could take ("`never` Renders As A Name A User Declaration Can Take" above).
  Making it a keyword, or hiding it behind `{}` everywhere, is unchanged by this work.
- **A space before a suffix.** In an unbraced type argument or property value, a suffix must touch
  the name (`T=int?`); `T=int ?` is a syntax error, so that `a=n + 1` and `a=c ? 1 : 2` are never
  read as suffixes. A type position still accepts the space: `x: int ?` is `x: int?`. Requiring
  the attached spelling there too would give one spelling everywhere, at the cost of breaking
  sources that use the space. No example or conformance program does.
- **A bare name with no checked contract.** An unbraced bare name is a contextual name, not a
  variable reference. An element with no declared contract (`<Div x=a />`) and an unbraced markup
  body (`let root() = a`) leave it unchecked. The checker reports nothing, and run time fails with
  "Undefined variable: a" even when a `let a` is in scope. A suffix there (`<Div x=a? />`) is
  ignored the same way. Reporting an unresolvable contextual name statically, with the fix-it
  `x={a}`, would cover both. Found by the `occurrence-cardinality` review (RF17).

## Function parameters: what the call rules leave for later

The `function-parameters` capability (added by `occurrence-cardinality`) settled how a `let`
function is called. A paren-style function is called by position or as an element, and an
element-style function only as an element. A paren-style signature lists the parameters a caller may
omit (`?` or defaulted) last. A positional call may stop before them, and an element call may skip
any of them. The function evaluates its own defaults, which may read the parameters before them and
its module's private declarations. These are not done yet:

- **A function with extra omissible parameters as a function value.** A function may be bound
  where a function type is expected only when every parameter it declares is one the type
  supplies. One that declares an extra optional or defaulted parameter is refused on purpose,
  although every runtime would fill that parameter. Parameters match by name and a function may
  ignore a supplied one, so accepting it would let a misspelled name on either side compile
  silently: `Idx:int = 0` against a type supplying `Index` would always read 0. The cost is that
  giving a function a new defaulted option breaks callers that pass it as a value. Dart,
  TypeScript and Kotlin accept the extra parameter for that reason; C#, Swift and Scala do not.
  Relax it if templates need to grow options without breaking such callers. The version to ship
  then accepts the extra parameter but rejects a match where an unsupplied omissible parameter's
  name is a near miss of an ignored supplied one (differing only in case, or within an edit
  distance of 2), with "did you mean `Index`?". `function-types` would need an amended requirement
  and scenarios, and a corpus program should call through the function value in all three
  engines. Decided in the `occurrence-cardinality` review (RF52).
- **The style guidelines are not checked.** The paren style is meant for small (about four
  parameters or fewer), general-purpose functions called in many places, returning a simple value
  rather than markup. Nothing enforces or warns about this. A lint could, if the guideline turns out
  to matter in practice.
- **Editor surfaces do not show defaults.** Hover and completion render a parameter as
  `name:T` / `name?:T` without its `= default`, as they do for record and component fields.
  Showing the default text needs the source of the default expression, which the language service
  no longer reads for functions.
- **Generated JavaScript fills a parameter only for `undefined`.** A JavaScript default parameter
  fires when the argument is `undefined`, so a host that calls a generated function directly and
  passes `null` for an optional parameter gets `null` in the body, not the empty value. NX callers
  never pass `null`, and the IR runtimes decode it at the boundary. Generated
  code has no such boundary for positional host calls.

### Language refinements to consider

**Named arguments in a paren call, instead of element-calling a paren function.** A paren-style
function is now called by position or as an element. The alternative gives each definition style
exactly one call form: an element-style function as an element, and a paren-style function by
position with trailing named arguments, `clamp(150, high: 120)`, as in Kotlin, Swift and C#.

- **What it would gain.** "Definition mirrors invocation" would hold strictly. Skipping a
  middle parameter of a value helper would no longer need markup; `<clamp value=150 high=120 />`
  returning an `int` reads oddly.
- **Why it was not done now.** It adds a second named-argument syntax. Function values still need
  an element call of a paren function, since a function type `<function Item:T />` is always
  called in element form. And skipping a middle parameter should be rare if paren functions stay
  small.
- **When to revisit.** If programs often call value helpers as elements just to skip a parameter,
  add trailing named arguments to paren calls then.

**A naming convention for the two styles.** PascalCase for element-style functions, camelCase for
paren-style ones. A lowercase tag such as `<label ... />` reads as a host element, so
element-calling a lowercase paren function blurs markup with a helper call. This could start as a
lint, alongside the unchecked style guidelines above.

**No `content` parameter on a paren-style function.** A `content` parameter means something only
in an element call. That is harmless today, but if paren functions stay value helpers, rejecting
`content` in a paren signature would make the split between the styles clearer. This one is
optional.

## A record default that reads a later field passes the checker and fails at run time

`type R = { b:int = { a + 1 } a:int }` type-checks, and `<R a=1 />` then fails at run time with
"Undefined variable: a". A union case's fields behave the same (`type U = | c { b:int = { a + 1 }
a:int }`). Every runtime builds a record's fields in declaration order, binding each field as it
goes, so a default can only read the fields declared before it. The checker does not enforce that
order for records.

Component props and state, and function parameters, already enforce it. The undefined-identifier
check (`crates/nx-hir/src/scope.rs`) defines them in order and checks each default before its own
name is defined, so `component <C b:int = { a + 1 } a:int />` and `let f(a:int = { b }, b:int = 1)`
report `Undefined identifier` at the default. The fix is to walk record and union-case fields the
same way. An inherited field counts as declared before the record's own fields, as it is in the
flattened order the runtimes use.

## A record default of the wrong type passes the checker when it reads another field

`type Req = { n:int label:string = { n } }` type-checks, and so does `label:string = { n + 1 }`.
Building a `Req` then fails at run time: the interpreter reports "Type mismatch in record field
'label': expected string, got int", and the IR runtimes report `nx-ir-boundary-type`, "Expected
req.label to be a string." A default that reads no field is checked (`label:string = { 1 }` is
"Default value for record property 'label' expects string, found int"), and so is a function
parameter's default that reads an earlier parameter (`let f(n:int, label:string = { n })`). So
the gap is a record field's default whose expression mentions another field. A union case's
fields were not tried.

It matters beyond the late error. The IR runtimes fill a record's defaults in while they check a
host's argument that holds the record, so the failure carries a boundary code although the host's
value fits. `@nx-lang/agent` reported that to the model as its own mistake
(`add-agent-host-package`, review finding RF16) until
`name-the-argument-in-boundary-diagnostics`: a failure a default raises now names no argument,
and the package reports it as `evaluation-failed`. The program is wrong either way.

Three tests compile `type Unfit = { n:int label:string = { n } }` (or `Req`) to show it: the
argument tests of `runtime/typescript/test/emitted-ir.test.mjs` and of
`crates/nx-api/tests/codegen/ir_runtime_tests.rs`, and one of `packages/agent/test/execute.test.ts`.
They stop compiling when the checker rejects the default. Drop those assertions then. The
runtimes do not depend on them: the `Stepper` cases of the same two test files and of the
conformance program `argument-diagnostics` (`fieldDefault`, `parameterDefault`) have a default
that fails with `nx-ir-arguments` by calling a function value the host supplied, which needs no
gap, and they are what fail when a runtime stops telling a default's failure from an argument's.
The package's test has no such replacement, since a tool's function cannot take a function from
a model; its rule is held by `packages/agent/test/classify.test.ts`.

The same review saw a second program of this kind fail differently and did not find out why: a
field `total:int = { for i in 0..n { for j in 0..n { i * j } } n }` compiles and then fails in the
TypeScript IR runtime with `nx-ir-number` on the multiplication. It was not run in the Rust
runtime. Worth reproducing when this is picked up, since it may be a second gap.

The fix is in the checker: type a record field's default with the earlier fields in scope, as a
parameter's default is typed with the earlier parameters in scope, and report the same
diagnostic. It belongs with "A record default that reads a later field passes the checker and
fails at run time" above, which is the same walk over a record's fields.

## Generated JavaScript does not give a record default its sibling fields

Code from `nxlang codegen --target javascript` fills a record or union-case field's
default without binding the record's other fields, so the default reads whatever the name
means at module level. `type Box = { a: int  c: int = {a} }` with a top-level `let a = 5` gives
`c = 5` for `<Box a=1 />`, where both IR runtimes give `1`; with no top-level
`a`, building a `Box` throws "a is not defined". It happens with or without constraints. The IR
runtimes bind each field as they build the record, and the checker types such a default with the
record's fields as unknown (see "Typing a default against its sibling fields" above), so only the
generated source code disagrees. The fix is to emit a record's defaults with the fields before
each one in scope, in the flattened order the runtimes use, and to add a corpus case where a
top-level value shares a field's name.

## HIR type references carry no span and no error form

HIR's `ast::TypeRef` has no source span and no way to say "this reference is malformed". Both
gaps show up as diagnostics that are harder to read than they need to be.

`report-unresolved-type-names` closed part of this without the rework: lowering records where each
type name was written in a side table on `LoweredModule` (`type_name_span_within`), which
`unresolved-type` and `unresolved-type-argument` use to underline the name itself, and a type node
that failed to parse lowers to `TypeRef::recovery()`, which the checker resolves to `Type::Error`
without a report. What follows is what is left.

**Diagnostics underline the whole declaration.** Every other diagnostic about a type reference
points at the declaration or slot that holds it rather than at the reference itself.
`let b:<Box T=int?/> = <Box T=int value=1 />` underlines the whole `let` for "A type argument must
be exactly one value", and `type Bad = <Box T=int+/>` underlines the whole alias declaration. The
checker reports at `type_ref_span`, which the caller sets to the enclosing declaration's span
(`crates/nx-types/src/infer.rs`: `resolve_local_alias_target`, `property_slot_type_in` and the
value-binding annotation).

**A malformed reference is lowered to a well-formed one.** `x:string??` is reported by post-parse
validation ("Type already carries an occurrence"). Lowering then keeps the first suffix, so the
checker sees `x:string?` and also reports the property-slot rule ("admits zero; write
`x?:string`"). Lowering such a reference to `TypeRef::recovery()` too, as a node that failed to
parse already is, would silence everything downstream of a reference that was already reported.

The fix for both is the same rework: give `TypeRef` (or each of its name and argument nodes) a
span and a real `Error` variant when lowering it, and report at that span, retiring the side table
and the reserved recovery name. Every crate that builds or
matches a `TypeRef` changes with it: the checker, codegen, typegen and the language service, about
a dozen files. Found by the `occurrence-cardinality` review (RF39, RF48).

## Built-in content conflicts need a checker diagnostic

IR emission rejects a built-in element with both `content=` and body content using
`intrinsic-content-conflict`. Source analysis still accepts it, so editor diagnostics and
`buildProgramArtifact` do not find the conflict until emission. Move this check into analysis,
where a declared component's duplicate content binding is already checked.

The website's Tooltip examples now use `tip=` for the tooltip value, leaving `content` for the
body. Website blocks followed by an `nx output` block execute emitted IR and therefore catch emission
failures as well as runtime errors; complete blocks without an output block are only analyzed.

## A misspelled component compiles as a plain element

**Observed.** An element whose tag matches no declaration is accepted as a host element, so a typo in
a component's name is not reported:

```nx
let <Card title:string /> = <article>{title}</article>

<Crad title="Hi" />
```

This compiles with no diagnostic and evaluates to `<Crad title="Hi" />`. It is how several
documentation examples passed the code-block check while using undeclared tags such as `<Button>`,
`<Tooltip>` and `<User>`.

**Why it matters.** A misspelling, or a component that was renamed or never imported, fails
silently and surfaces only as wrong output. This is the tag-level counterpart of "Built-In Element
Content And Property Values Are Never Type-Checked" above, which covers what is inside such an
element. A fix has to decide what a host element is: an open set of lowercase HTML-style tags, a
declared set a host supplies, or anything not starting with an uppercase letter.

## An imported alias's target is resolved in the importing module

**Observed.** A type alias another module declared is registered in the importing module with its
target as written, and `resolve_named_type` walks that target with no declaring module
(`crates/nx-types/src/infer.rs`), so the target's names are looked up in the importer's namespace
rather than the one that wrote them. A bare target no longer reports anything there:
`report-unresolved-type-names` added `TypeAliasInfo.foreign` and `foreign_alias_depth` so a consumer
does not report a library's own reference. The resolution is still wrong in two ways:

- **An applied target fails in the consumer.** With `shared/types.nx` doing
  `import { Contact, Page } from "./base.nx"` and `export type Ps = <Page T=Contact/>`, a module
  that imports only `Ps` reports `'Page' is not a generic record, so it cannot be applied`: a
  library's reference, reported by its consumer, at the consumer's span.
- **A bare target loses its identity.** `export type Cs = Contact+` resolves in the consumer to an
  origin-less `Contact`, which is not the library's declaration, and a local type the consumer
  declares under the same name answers for it instead.

**Why it matters.** Neither case reaches ReachMe today: its built-in libraries declare no alias
whose target names another type (their `type X = a | b` declarations are constant unions, not
aliases). A library that does will see both problems, and in a host where local declarations
shadow implicit imports, a tenant's same-named type can silently stand in for the library's.

**Fix.** Carry the declaring module on `TypeAliasInfo` and walk the target through it, as
`foreign_nominal_type` already does for an alias reached through a peer entry
(`nominal_type_in_module`). That retires `foreign_alias_depth` and `TypeAliasInfo.foreign`. It
touches alias caching (`resolved_type_aliases` is keyed by the visible name), cycle detection
across modules, and the quiet-resolution rollback, so it wants its own change, with an `nx-api`
workspace test for each case above. Found as RF6 of the `report-unresolved-type-names` review.

## `examples/nx/types.nx` no longer compiles

**Observed.** `nxlang run examples/nx/types.nx` fails with `'UserCard' is declared more than once in
this module; top-level names must be unique` (line 45): the file declares a `type UserCard` record
and a `let <UserCard ... />` component. Nothing compiles the files under `examples/nx/` in CI, so it
wasn't noticed when duplicate top-level names became an error.

**Why it matters.** The examples are read as a reference for current syntax. Fix the file by
renaming one of the two, and consider compiling every file under `examples/nx/` in CI, the way the
website's code blocks are checked. Compiling is the right bar rather than running: `loops.nx` and
`simple.nx` have no root, and `function.nx` imports a library directory.

## Block comments don't nest, and two closers are missed

**Decided.** Block comments nest with openers of the same kind, as `nx-grammar.md` and
`nx-grammar-spec.md` already specify: `/* */` inside `/* */`, and `<!-- -->` inside `<!-- -->`. That
lets an author comment out a stretch of code that already contains block comments, as Rust, Swift,
Kotlin, Scala, and Haskell allow. The cost is the one those languages accept: an unmatched opener in
commented-out prose, such as the glob `src/**/*.nx`, leaves the comment open, and strings inside a
comment are not recognized. An unterminated block comment should be reported at its opener, so the
cause is where the error points.

**Observed.** The parser matches the specification in none of these cases. `block_comment` and
`html_block_comment` in `crates/nx-syntax/grammar.js` are regular-expression tokens, which cannot
count depth:

- `/* outer /* inner */ still outer */` ends at the first `*/`, and the rest of the line parses as
  an `ERROR`.
- `/* a **/` never closes: `\*[^/]` consumes the `**`, so the final `*/` is never seen and the rest
  of the file is an `ERROR`. `<!-- a --->` fails the same way on `--[^>]`.

The TextMate grammar (`src/vscode/syntaxes/nx.tmLanguage.json`, repository `comments`) does nest,
but differently from the specification. Each block rule includes all of `#comments`, so the two
kinds nest inside each other, and a `//` line comment is matched *inside* a block comment. The
line-comment match runs to the end of the line and swallows the closer: in `/* see http://x */`,
the `*/` is scoped `comment.line.double-slash.nx`, and every following line is highlighted as
comment.

**Fix.** Lex both block comment kinds in the external scanner (`crates/nx-syntax/src/scanner.c`) with
a depth counter, which fixes the `**/` and `--->` closers at the same time. In the TextMate grammar,
have each block rule include only itself, not `#comments`. Add parser and grammar tests for:

- nesting of each kind, including mixed kinds (which must not nest);
- `**/` and `--->` closers;
- `//` inside a block comment;
- an unterminated nested comment.

## A function-typed binding named after a record does not shadow it at a tag

**Observed.** At an element tag, a parameter or prop of function type takes precedence over a
same-named function or component declaration, but not over a same-named record. With a parameter
named `Card` in scope and `<Card title="x" />` in the body:

| same-named declaration | parameter's type | what `<Card title="x" />` does |
| --- | --- | --- |
| element function | function type | calls the parameter |
| external component | function type | calls the parameter |
| record | function type | constructs the record |
| record | `string` | constructs the record |
| element function | `string` | calls the declared function |

```nx
type Card = { title:string }
let <Mk title:string />: string = {"called " + title}
let b(Card: <function title:string />: string): object = <Card title="x" />
let root() = {b(Mk)}
// { "$type": "Card", "title": "x" }, not "called x"
```

So the rule in practice is that a tag names a callable value when one is in scope and otherwise
names a declaration, and records are the one exception. Lowering turns a tag that names a record
into a record construction before the checker sees a tag at all, so `function_typed_value` in
`crates/nx-types/src/infer.rs`, which is where a binding wins over a function or a component, is
never asked.

The same gap reaches the function reference type. `function-reference-type` says a tag that names a
binding of that type is rejected with `function-reference-not-callable` and does not fall through.
That holds beside a function or a component, and beside a record the element silently constructs
the record instead. Found as RF3 of the `add-function-reference-type` review and left there, because
it is a rule for every binding rather than for that type.

**Suggestion.** Make the record case match the other two: a binding of function type, with stated
or unspecified parameters, wins at the tag, and any other binding does not affect it.

Full lexical shadowing, where any binding of the name wins and a non-callable one is an error, is
the cleaner rule on paper and is what JSX does. It fits NX badly, because component props are
PascalCase and a data prop that shares an element's name is ordinary: `Text:string` beside
`<Text>`, or `Icon:string` beside `<Icon name={Icon} />`. The last row of the table shows the
language already declines to shadow there.

The cost of the suggested rule is the one it already has for functions and components: what a tag
means depends on the binding's type, so retyping a parameter can change `<Card />` from a call to a
construction with no diagnostic.

If this is revisited in the future:
- Fix it in lowering. Lowering knows scopes and not types, so it would keep the tag an element
  whenever a lexical binding of that name is in scope and leave the choice between a call, the
  not-callable diagnostic and a record construction to the checker.
- Check first whether the checker's element path can construct a record from an element, and how
  much the interpreter, the IR emitter and generated JavaScript rely on receiving a record literal
  there. That is the uncertain part of the cost.
- Decide whether a top-level `let` of function type that shares a record's name is the same case
  or a duplicate declaration.
- Add the case to the `function-values` scenarios about a lexical binding shadowing a function,
  and a scenario to `function-reference-type` for a prop that shares a record's name.
- Hold all three engines to it with a conformance corpus program.

## JavaScript Codegen Nests Sequences Containing Imported Constants

**Observed.** During the independent `add-color-support` review, emitted JavaScript returned
`[0, [1, 2]]` where the Rust IR runtime returned the expected flat sequence `[0, 1, 2]`:

```nx
// model.nx
export let one = 1
```

```nx
// main.nx
import "./model.nx" as m

let xs: int* = { m.one 2 }

let root() = { 0 xs }
```

Using a local `one` instead flattens correctly on both paths. The issue predates color support
and reproduces without colors; it was recorded as an out-of-scope note in the
[color review](../openspec/changes/archive/2026-10-30-add-color-support/review.md).

**Follow-up.** Make emitted JavaScript preserve NX sequence splicing when a sequence contains
references to imported constants. Add a regression comparing emitted JavaScript with Rust IR
evaluation, covering both local and imported constants and sequences referenced from another
sequence.

## Generated TypeScript: an omitted optional field beside a defaulted one fails `tsc`

**Observed.** `nxlang codegen --target typescript` emits a record construction that does not
type-check when the record declares a field with a default and the construction leaves an optional
field out:

```nx
type Tool = { name?:string label:string = "x" }
let root() = <Tool />
```

```ts
export type Tool = {
  readonly $type: "Tool";
  readonly name?: string;
  readonly label?: string;
};

export function root(): Tool {
  return (() => { const __nx_field_0 = nxEmpty; const __nx_field_1 = "x"; return { $type: "Tool" as const, ...nxOptional("name", __nx_field_0), label: __nx_field_1 }; })();
}
```

```
error TS2322: Type '{ label: string; name?: readonly never[] | undefined; $type: "Tool"; }' is not assignable to type 'Tool'.
  Types of property 'name' are incompatible.
    Type 'readonly never[]' is not assignable to type 'string'.
```

A default sends the construction down the path that binds every field to a local first, and an
omitted optional field is bound to `nxEmpty`, whose type is `readonly never[]`. `nxOptional` then
carries that type into the object, where the field is declared `string`. Supplying the optional
field (`<Tool name="n" />`) type-checks, and so does the same record without a default, which is
emitted as a plain object literal that leaves the field out. The JavaScript target is unaffected:
only the types are wrong, and the value is right.

Found while fixing RF1 of the `add-function-reference-type` review, whose test could not use the
`function-references` corpus program because that program has a record of this shape. It
reproduces on the tree before that change, with no function type involved.

**Fix.** Type the omitted case so it cannot reach the field's type: have `nxOptional` return an
empty object type when its value is `nxEmpty`, or do not emit the spread at all for a field the
construction is known to leave out. The emitter is `crates/nx-codegen/src/emit.rs` and the helper
is in `crates/nx-codegen/src/runtime.rs`.

**What would settle it.** A `tests.rs` case that runs `tsc --strict` over this record, with the
optional field omitted and supplied, beside the existing
`assert_generated_typescript_artifact_type_checks` cases. Better, run `tsc --strict` over the
generated TypeScript of every conformance corpus program that source codegen accepts, as the
JavaScript target is already run over them: this bug sat behind a corpus program nothing compiled
as TypeScript.

## Generated TypeScript: a function bound at a function type with stated parameters fails `tsc`

**Observed.** A function type with stated parameters is emitted as a function of one object of
named arguments, and a function declaration is emitted with positional parameters, so no generated
function is assignable to a function-typed site:

```nx
type Tool = { fn: <function n:int />: int }
let double(n:int): int = {n * 2}
let root() = <Tool fn={double} />
```

```ts
export type Tool = {
  readonly $type: "Tool";
  readonly fn: (args: { n: number }) => number;
};

export function double(n: number): number {
  return (n * 2);
}
```

```
error TS2322: Type '(n: number) => number' is not assignable to type '(args: { n: number; }) => number'.
  Types of parameters 'n' and 'args' are incompatible.
```

An element-style function fails the same way, since it is emitted positionally too, and with two
parameters the message becomes "Target signature provides too few arguments. Expected 2 or more,
but got 1." The JavaScript target is unaffected.

This is a mismatch between two decisions rather than a slip in one. The argument-object shape
comes from `add-function-types` (its D6: NX arguments bind by name), and `typegen` emits the same
shape for a host's contract types. A function declaration's positional shape is what a paren call
compiles to. Executable source codegen also refuses a call of a function-typed value (`namedCall`),
so generated code never calls through the type, and the two shapes have never had to meet at a
call.

The function reference type, `<function ... />: R`, does not have the problem: it is emitted as
`(...args: never[]) => unknown`, which every function is assignable to.

Found as part of RF1 of the `add-function-reference-type` review, and noted there as existing
before that change.

**Options.**
- Emit the function type as what a generated function is: positional parameters in the type's
  order. This is wrong for the subset rule. A function may declare fewer parameters than the type
  and in another order, so a positional type describes the wrong function.
- Emit a function value as an adapter, `(args) => double(args.n)`, wherever a function name is
  used as a value. It matches the declared type and is what a call by name needs, but it gives
  each use a new JavaScript function, so `==` on two function values, which NX defines by
  declaration, would need the adapter cached per declaration.
- Emit the type as something every function is assignable to, as the function reference type is,
  and keep the precise shape for `typegen` only. Cheapest, and honest while generated code cannot
  call the value anyway.

**What would settle it.** Decide it together with whether executable source codegen should support
`namedCall`: the adapter is the natural answer if it should, and the loose type if it should not.
Either way, add a `tsc --strict` case for an element-style and a paren-style function bound at a
function-typed field, with one and with two parameters, and for a function that declares fewer
parameters than the type.

## Generated TypeScript: single-file `typegen` imports nothing from a library

**Observed.** `nxlang typegen <file> --language typescript` writes the types a file references from
an imported library by name, with no `import type` for them and no warning, so the output does not
compile on its own:

```nx
import "@nx/agent"
import "./ui"
export type Config = { agent?:Agent theme?:Theme }
```

```ts
export interface Config extends NxRecord<"Config"> {
  agent?: Agent;
  theme?: Theme;
}
```

This holds for any library, a directory library (`./ui`) as much as a standard library
(`@nx/agent`), so it predates standard libraries. Library generation (`typegen <directory>`) does
write the imports, from `@nx-lang/agent` for a standard library's types and from a package named
after the directory otherwise. Single-file C# is already right: it qualifies `Agent` as
`global::NxLang.Agent.Agent` and `Theme` with an assumed namespace, warning about the assumption.

Found as a question in the `add-agent-library` review (`openspec/changes/add-agent-library/review.md`).
It was left out of that change because fixing it for standard libraries alone would make
single-file output import some libraries and not others.

**What would settle it.** Give single-file TypeScript output the cross-library imports library
generation already writes, through the same `ImportedTypeCollector`, with the fixed
`@nx-lang/agent` target for a standard library and the assumed-package warning for any other. Add a
`tsc` check of single-file output that references a directory library's type and an `@nx/agent`
type.

## IR Runtime Evaluation Budget: What `add-ir-runtime-evaluation-budget` Left For Later

### TODO: set the agent package's default operation budget from measured tools

**Observed.** `add-agent-host-package` gives every tool call a default budget of 100,000
operations (`NX_AGENT_DEFAULT_MAX_OPERATIONS`) when the host sets none. The number was chosen by
reasoning, not measured: "a realistic tool costs hundreds to a few thousand operations". Since it
was chosen the cost model grew to charge every walk over a value (type checks, equality, values
written for the host), so the same tool costs more operations than it did when the estimate was
made, and no real tool has been counted. ReachMe passes 200,000 of its own.

**Why it might matter.** A default that is too low fails tools that are doing nothing wrong; one
that is too high is a weaker bound on code the host did not write. Raising a default later is
easy, since a tool that outgrows it fails with a `limit` that says so, and lowering one that tools
have come to rely on breaks them, so the first number should be near right.

**Measured so far.** The performance harness (`runtime/typescript/bench`) reports the operations
of each call it times, and they are exact. The two tools of `agent-tool-context` it calls are toys:
`seatCount`, two integers in and one out, is 5 operations, and `whoAmI`, which reads one field of
a context record, is 8. For scale, on the corpus's large programs: evaluating a flow's definition
of 34 questions is 1,285; rendering a screen of 92 elements against a catalog of 45 components is
2,263; initializing a flow component is 267, and one answer dispatched to it with the render that
follows is 303 to 707 as its state grows; and checking 10,000 records of a declared type passed as
an argument is 30,004, three a record. So 100,000 is far above a tool that computes from a few
arguments and about what a tool given 33,000 records costs before it does anything with them. No
tool of a real host has been counted yet.

A budget bounds operations and not time, and a small tool's time is mostly not its operations: the
5-operation call above takes about 0.4 µs with no limits, of which reading its arguments is about
0.15, and about 0.8 µs with a budget and an input limit set (*Reading a host value costs up to 30 ns a record, and about 100 on the slow path*,
below).

**What would settle it.** A call reports the operations it used (`usage` in the runtime options,
and on a tool's result in the agent package). Run ReachMe's function tools and HTTP arguments functions, and the tools of the
`agent-library` and `agent-tool-context` corpus programs, with typical and with large arguments,
record the operations each uses, and set the default to a round number several times the largest.
Write the measurement beside the number in the agent package's design.

### The Rust runtime's splice path is slower with no budget, and it is not known why

**Observed.** With no budget set, a loop of 200,000 iterations that each splice a five-item list
runs 6 to 12 percent slower in the Rust IR runtime than before the budget was added. Every other
case measured with no budget is within the 5 percent the change allowed itself. It is not the cost of counting: a
build with every charge compiled out is still 4 to 5 percent slower on that case. Restoring the
old `push_item`, a flag that skips the counter, forced inlining and moving the failure paths out
of line were each tried and did not explain it (`add-ir-runtime-evaluation-budget`, `design.md`,
decision 10). It was accepted as measured, for now.

**What would settle it.** Profile the splice case in an optimized build before and after the
change (`perf`, or `cargo asm` on `Machine::place` and its callers) and look at code layout and at
what the optimizer no longer inlines or vectorizes.

The performance harness (`runtime/typescript/bench`) does not make this case repeatable: it times
the TypeScript runtime only. Its workloads are conformance corpus programs, which the Rust runtime
already loads, so a Rust run needs a driver that makes the same calls and compares two builds, and
this splice loop added as a step. Neither exists.

### An `int` literal outside ±(2^53−1) compiles, and the two IR runtimes then disagree

**Observed.** `int` is specified as exact over ±(2^53−1) on every backend, but the compiler
accepts `let big() = { 9007199254740993 }` with no annotation, where the literal is an `int`
outside that range. The emitter writes it as a `bigint` constant. The Rust IR runtime evaluates
it as a 64-bit integer and computes with it; the TypeScript IR runtime, since
`add-ir-runtime-evaluation-budget`, refuses it where it reads it, with `nx-ir-number`, because a
JavaScript number cannot hold it and carrying it as anything else cost more than it was worth
(that change's review, RF24 to RF31). So the same program runs in one runtime and fails in the
other, and the `expressions` corpus program keeps `big` as a declaration and not as an entrypoint.

**Why it might matter.** It is the one place a valid program's result depends on the runtime for a
reason the source does not show. It is rare: the literal has to exceed nine quadrillion.

**What would settle it.** For `int`, a compile-time diagnostic on a literal outside ±(2^53−1), so
the program never reaches a runtime; that is a small part of "Bounds checks are specified but not
enforced" above and could land before the rest. For `int64`, where such a value is legitimate,
"`int64` is still a JavaScript `number`" above: carrying it as a `bigint` in the TypeScript
runtime would let that runtime hold it properly, and the refusal would go.

## Agent Host Package: What `add-agent-host-package` Left For Later

### A function with an optional context parameter cannot run in a host that supplies no context

**Observed.** `@nx-lang/agent` fills every context parameter at every call. A host names its
context type when it normalizes (`toolContextType`); a host that names none is refused any tool
whose function declares a context parameter, with `nx-agent-context-parameter`, even when the
parameter is written `context?: ChatToolContext`. And a host that does name one gets
`invalid-context` for a call it passes no record to, whether or not the parameter is optional.

**Why it might matter.** The second half is right and should stay: a host that has a context has
one for every call, so a missing record is a host bug, and failing is better than quietly running
the function's no-context path. The first half is the gap. A function in a shared library that
works with or without a context cannot be used as a tool by a host that has none to give. No host
is in that position today; ReachMe supplies a context.

**What would settle it.** Decide it when an agent is normalized, not at each call. With no
`toolContextType`, a required context parameter stays an error and an optional one is recorded as
left unfilled. It has to be recorded, not dropped: the parameter is out of the input schema, and a
key of the model's input with its name must still be discarded, or a model could forge the
context. That is a member on the definition's `contextParameters` entries (or a second list), a
few lines in `normalizeAgent`, and a few in `prepareFunctionCalls`. `normalizeAgent` would begin
to read a parameter's `required`, which the schema export answers and the package does not read
today (`AgentParameterSchema` would gain the member). The definition format version need not change while the package is
unstable.

### No provider has been given the schemas the package stores

**Observed.** A tool's `inputSchema` is JSON Schema draft 2020-12 as the declaration schema export
writes it: `$ref` into `$defs` for every declared type, `anyOf` where a union or an abstract
record is described, `const` for a `$type`, and `not` for `never`. The AI
SDK adapter passes it to the provider unchanged, and the package's tests run it through the SDK
against a mock model only. No real provider has been sent one.

**Why it might matter.** Providers accept subsets of JSON Schema for tool input, and the subset
differs by provider and by mode (a strict mode narrows it further). A provider that refuses
`$ref`, or a keyword a constrained type will add, refuses the tool, and the first host to find out
would find out in production.

**What would settle it.** Send the tools of the `agent-library` corpus program, and ReachMe's, to
each provider ReachMe uses and record what is refused. If something is, the fix is an option on
the adapter (or a function beside it) that rewrites a stored schema for a provider: inlining
`$ref` is mechanical for schemas with no recursion, and the export could mark the recursive ones.
The package deliberately rewrites nothing today (`add-agent-host-package`, `design.md`, decision
14).

### An `invalid-request` the model caused is reported to it in general terms

**Observed.** The AI SDK adapter gives the model a failure's own message only for `invalid-input`
and for a code a host function chose. Every other code of the package's gets a fixed sentence, because the reason can hold what a model
should not see (`add-agent-host-package`, `design.md`, decision 10). `invalid-request` is among
them, and two of its causes are the model's: an argument that fills a path placeholder with an
empty string, and one that comes out as `.` or `..`. For those the model is told only that the
tool "could not make a request from these arguments".

**Why it might matter.** The model may repeat the call instead of correcting it. The other causes
of `invalid-request` are the author's or a damaged definition's, and one of their messages holds
the connection's base URL, so the code as a whole cannot be shown.

**What would settle it.** Put the builder's `rule` on the failed result, and let the adapter show
the message for `empty-path-parameter` and `dot-segment`, whose text names only the parameter and
the segment. The builder has a rule for each of its own refusals. Two `invalid-request` failures
are found before it runs and have none (an arguments function that did not return an
`HttpArguments`, and a tool that is not the shape the package wrote); they would carry no rule and
stay general. A host that needs it sooner can throw its own error from `onResult`.

### What a constrained-types change has to hold for the agent package

**Observed.** `@nx-lang/agent` never interprets a type: schemas pass through, the runtime's
boundary is the validator, and the compiler finds context types. `add-agent-host-package`,
`design.md`, decision 14 lists the three conditions that design places on the change that adds
constrained types (the export writes a constraint into the schemas; both runtimes check it at the
boundary and report it with a code beginning `nx-ir-boundary-`; a constrained form of a context
type is still host-supplied). That design is archived with its change, so the list is kept
reachable from here.

`name-the-argument-in-boundary-diagnostics` added a fourth. `@nx-lang/agent` now reports a
boundary failure as `invalid-input`, the one failure the model is told about and asked to correct,
only when the diagnostic names the argument it is in (`argument`, in both runtimes), and as
`invalid-context` when that argument is a context parameter. So a constraint checked on a value
the host passed has to be reported with the argument named, like every other boundary failure.
One reported with a boundary code and no argument is `evaluation-failed`, and the model is not
told what to correct. A default computed from another field that misses its own field's
constraint is the case that should name none: the host's value fits.

**What would settle it.** Read that decision when the constrained-types change is designed, and
check its design against the three conditions and the fourth above.

## Host Values: What `define-host-values` Left For Later

### Reading a host value costs up to 30 ns a record, and about 100 on the slow path

**Observed.** The TypeScript IR runtime reads every value a host passes, once in a call, before
anything is checked (`readHostValue`, `runtime/typescript/src/host.ts`). When the reading was
written (`define-host-values`, task 2.2), its first form, one walk with its own stack, a set of
the objects it is inside and a list of names for every object, added about 1.6 ms to a call that
takes 10,000 records of three fields, and the form it has now 0.13 to 0.2 ms. The calls timed
then, `evaluateComponent` over a state and `callFunction`, took 2.7 to 3.5 ms, so those were 60%
and about 5%.

The performance harness (`runtime/typescript/bench`) measures the same thing on more calls. The
runtime's build differs between `50fc3ea` and the commit after it, `4f78c69`, by the reading
alone, so comparing the two builds is the reading's cost:
`node runtime/typescript/bench/compare.mjs --base 50fc3ea`, or, to run today's corpus programs
under both, `--base-runtime <dist/src of 50fc3ea>`. Six runs of seven rounds on one desktop with
Node 24 (2026-10-06); times are with no limits set, before and after, and a range is over the runs:

- **The calls a host makes on a program show no cost.** Rendering the catalog snippet, evaluating
  the flow's definition, and initializing, resuming, evaluating with a state and dispatching to
  the flow are each within 5% either way, which is the noise: 48 µs a dispatch before and after.
- **A call that is nothing but input shows it, and plain data only just.** 10,000 records of three
  fields passed at `object` and returned, plain data, which the fast check settles: 0.98 to 1.18
  times, about 1.6 ms either way, and 1.07 to 1.16 times with limits set. That is from nothing to
  0.3 ms, up to about 30 ns a record; the two builds timed in pairs in one isolate gave 3 to 18.
  Task 2.2 measured 0.13 to 0.2 ms. The step's own time moves by a tenth between one comparison
  and the next, which is as large as the effect, so this is the edge of what the harness
  resolves.
- **The slow path is several times that.** The same data with one member `undefined` in the last
  record: 1.5 to 1.8 times, about 1.6 to 2.7 ms, 80 to 125 ns a record. Inside 33 objects: 1.4 to
  1.5 times, 70 to 90 ns a record.
- **Where the records are checked against a type the reading is lost in the check.** 10,000
  records of a declared type: 5.63 to 5.77 ms, 1.02 times. Checking a record against its type is
  about 0.6 µs a record, twenty times and more what reading it costs.
- **A call pays about 0.15 µs however little it does.** A function of two integers called by
  name: about 0.2 to 0.36 µs, 1.8 to 2.1 times. One that takes a context record of four fields:
  about 0.6 to 0.75 µs, 1.2 times.

So the reading costs about what it was measured to cost when it was written, and it is a large
share only of a call that does almost nothing else: one that passes a large value through at
`object`, on the slow path above all, or one that takes a microsecond. With the fast check
disabled, plain data takes 1.45 times as long: the first form of the reading again, seeded to
check that the comparison names it.

**The trade-off, and what it was based on.** The 60% is why the reading is in two parts. A check
written for the usual case, `isReadAsPassed`, answers whether a value has nothing to refuse and
nothing to leave out, with no stack, no set and no list, by a recursion that stops at 32 levels.
Whatever it does not settle goes to the full walk, which is the first version unchanged and still
costs what it cost. So:

- A value with an `undefined` member, a value nested more than 32 deep, an object of another
  realm and a value that is refused all pay the full walk. Only plain data with nothing to leave
  out is cheap. A host that sets optional fields to `undefined` as a habit is on the slow path for
  every call.
- The change's design set a bound of 5% and named a fallback, folding the reading into the walk of
  the input measure. The bound was met on the calls it was measured on and is not on a call that
  only passes its input through. The fallback was not taken: it helps only a call with `maxInputSize`, which already pays about 0.5 ms (18%) for the
  measure, and leaves a call with no limit where it is.
- The same 60% is why a value that shares one object in many places is not read once (the next
  entry): remembering the objects seen is the set the fast check exists to avoid.

Each of these was decided against one number from one machine and one shape of input. The three
shapes and two small calls are now steps of the harness, and `bench:compare` names one when a
change makes it slower than the revision it is based on by more than 7% over its rounds. It names
the reading as it was merged on those steps, the slow path and both small calls in every run and
plain data in some, and on no step of the two programs.

**Why it might matter.** A component host passes its whole state on every call, so input the size
of the state is the ordinary case and not a stress test. The check that follows the reading
allocates a record for every record and the result writer copies everything it writes, so 5% of
this call is small beside them; if they are made cheaper, as a same-language host could expect,
the reading becomes a larger share of what is left.

**What would settle it.** If the slow path matters, the full walk can lose its set when the input
was measured first (a value within the limit holds nothing that holds itself) and its list of
names by reading members as the fast check does. If the fast path matters, the measure can report
that it met nothing but plain data with no `undefined` member, which lets a call with a limit skip
the reading altogether.

### A value that shares one object in many places is read as the tree it spells

**Observed.** The reading takes every reference as a new value, as the input measure does, so an
object held in two places is read twice. Fifty-three objects that each hold the next one twice,
passed to `let keep(extra:object): string` under `maxOperations: 1000` and no input limit, take
1.5 s and are charged 4 operations; each two more levels take four times as long
(`define-host-values`, review, RF2). Before that change the same call returned in under a
millisecond, since nothing read a value at `object` that the function did not return. With
`maxInputSize: 1000` the value is refused by the limit in 1 ms.

This is documented: `runtime/typescript/README.md` (*Host values*) and `docs/nx-ir-format.md`
(*Host values*, *What the limit bounds*) say a shared object is read and measured once for each
place it is held and that `maxInputSize`, not `maxOperations`, bounds it. It is not bounded.

**Why it might matter.** A host that sets an operation budget and no input limit has a call whose
time the budget does not bound. A value read from JSON holds nothing twice, so nothing a model or
a wire sends has this shape; a host's own code does, when it builds a value from parts it reuses,
which is an ordinary thing to do in JavaScript and costs nothing until the parts nest.

**What would settle it.** Either make the reading linear in distinct objects, or decide that the
input limit is required for a call whose time has to be bounded and say so where the budget is
described. The first was not done because of the cost in the entry above: the full walk can
remember an object it read with nothing left out and pass over it when it meets it again, but the
fast check would need the same set, or a count of values after which it gives the value to the
full walk, and either is paid by every call. The input size would still count the value as a
tree, by its definition in the `nx-ir-format` spec, so the limit and the reading would then
disagree about how large such a value is; that has to be decided with it.

### A value typed by a generated TypeScript interface cannot be passed without a spread

**Observed.** `nxlang typegen` declares a record as an `interface` that extends `NxRecord`
(`crates/nx-cli/src/typegen/languages/typescript.rs`). The evaluation functions of
`@nx-lang/ir-runtime` take `NxHostValue` and `NxHostRecord`, whose object form is an index
signature, and TypeScript gives an interface no implicit index signature. So a value of a
generated type is refused by the compiler where a host value is expected:

```ts
interface NxRecord<TType extends string = string> { $type: TType }
interface Person extends NxRecord<"Person"> { name: string; nickname?: string } // as typegen writes it
declare const person: Person;
evaluateFunction(program, "greet", [person]);
// TS2322: Index signature for type 'string' is missing in type 'Person'.
evaluateFunction(program, "greet", [{ ...person }]);    // compiles
```

The same value typed by a type alias (`type Person = { ... }`) or written as a literal compiles.
This predates `define-host-values`: `NxCanonicalValue` had the same index signature. That change
made it more visible, because it says a host passes the value it built as it holds it, and the
value a host is led to build is one of the generated types. The runtime accepts the value either
way; only the types disagree.

**Why it might matter.** Every TypeScript host that uses the generated types meets it at its first
call, and the fix it finds, a spread or a cast at each call, is the copy or the loss of checking
the model says a host does not need. `@nx-lang/agent` does not have the problem for its tool
context record, whose type accepts any object with a `$type`, which shows one way out.

**What would settle it.** Decide where the two meet. `typegen` can declare records as type
aliases, which are assignable to an index signature; that changes declaration merging and how the
types read in an editor, and is a change to every generated file. Or the runtime's input types can
stop using an index signature for the top of a value (a mapped or generic parameter that accepts
any object whose members are host values), which keeps the generated files and loses nothing a
host relies on. Either way, add a compiled sample that passes a generated type to each entry
point, so the two cannot drift apart again; the runtime's README samples are not compiled by any
test today.

## IR Runtime Performance: What `add-ir-runtime-performance-harness` Found And Left For Later

The harness in `runtime/typescript/bench` times each call a host makes on two programs of
realistic size and on calls that take a large input. The entries below are what its first runs
showed and nobody has looked into; the cost of reading a host value is under *Host Values* above.
The figures are warm medians with no limits set, on one desktop with Node 24 (2026-10-06).
`pnpm --filter @nx-lang/ir-runtime bench` gives them for another machine, and the operation counts
beside them are exact everywhere.

### Checking a record against its type costs about 0.6 µs a record

**Observed.** The `input` phase passes 10,000 records to two functions. `held` takes them at
`object`, where a value is one thing to check, and returns them: 1.76 ms, 40,004 operations, 44 ns
an operation, the writing of 10,000 records back included. `received` takes them as `Answer+`,
where each is a `ChoiceAnswer` of two fields checked against its declared type, and returns a
boolean: 6.06 ms, 30,004 operations, 202 ns an operation. So the check is about 0.6 µs a record,
some twenty times what reading the record costs and four times what an operation costs anywhere
else in the report. `Answer` is abstract and each record names its own subtype, so the check
includes finding the type a `$type` names; the check also builds a record for every record it is
given.

**Why it might matter.** A component host passes its state on every call and the state is checked
field by field against the component's declaration, so this is the cost of state as it grows. The
flow's state after 15 answers is a list of 15 such records, and resuming with it takes 23 µs where
initializing with none takes 13.

**What would settle it.** Profile `calls / input / received, plain` (`node --cpu-prof` on a
script that runs that step of `bench/core.mjs`) and see how the time divides between resolving the
subtype, checking the fields and building the checked record. Time the same records at a
parameter typed with the concrete record, to see what the subtype costs.

### Setting limits costs half a microsecond a call and about 110 ns a record of input

**Observed.** Every phase that evaluates is timed twice, with no limits and with `maxOperations`,
`maxInputSize` and `usage` set to values the call does not reach. With limits:

- a tool call of 5 operations takes 0.88 µs where it took 0.37, and one of 8 takes 1.23 where it
  took 0.75: about 0.5 µs a call, more than the call itself;
- the flow's component calls take 6 to 19% longer: initialize 12.6 to 13.3 µs, evaluate with a
  state 23.4 to 25.6, one answer dispatched 49.5 to 53.7, and resume, which is given a state of
  74 values, 23.4 to 27.9;
- evaluating with no input is hardly touched: the catalog screen 608 to 616 µs, the flow's
  definition 93 to 98;
- a call given 10,000 records at `object` takes 2.89 ms where it took 1.76, 64% longer and about
  110 ns a record; given the same number of typed records, 6.80 where it took 6.06.

The harness sets the three together, so it does not say how much is counting operations, how
much is measuring the input, and how much is the usage report. `define-host-values` measured the
input measure alone at about 0.5 ms for 10,000 records, which would be nearly half of the 1.1 ms.

**Why it might matter.** A host that evaluates code it did not write is told to set these, and
`@nx-lang/agent` sets them on every tool call. So the cost with limits is the cost such a host
pays, and for a small tool the limits are most of it.

**What would settle it.** Add variants to the harness that set one option at a time, which says
which of the three to look at. For the input measure, `specs/future.md` (*Reading a host value
costs up to 30 ns a record, and about 100 on the slow path*) already notes that the measure and
the reading walk the same value one after the other and could be one walk.

### Evaluating against a large catalog costs three times as much an operation as a flow does

**Observed.** `root` of `large-catalog`, a screen of 92 elements against a catalog of 45 external
components, takes 608 µs for 2,263 operations: 269 ns an operation. The definition of
`question-flow`, 67 elements and records against a library of 31 question kinds, takes 93 µs for
1,285: 73 ns. A dispatch to the flow is 102 ns an operation and an initialization 47. An element
of the catalog screen costs about 25 operations and 6.6 µs; one of the flow's definition about 19
and 1.4 µs. The first time in a fresh isolate, the screen takes 6.6 ms and the definition 3.8.

What differs most between the two is the size of a declaration. A component of the catalog has
its bases' properties as well as its own, 60 to 100 in all, of which an element sets a handful; a
question kind has about ten. If constructing an element does work for every property its
component declares, set or not, that work is not counted as operations and grows with the
declaration, which would explain a cost per operation that follows the catalog and not the
program. That is a guess from the two totals; nothing here shows it.

**Why it might matter.** A catalog of this shape is what a UI host has, and it is not the
program's author who chose its size. The cost model's claim is that a step which is not charged
does not grow with the size of a value; a step that grows with the size of a declaration is
beside that claim and nothing checks it.

**What would settle it.** Profile `large-catalog / evaluate / root`. Or change a table of
`specs/ir-conformance/large-catalog/generate-catalog.mjs` so that the base component declares
half as many properties, regenerate the program, and see whether the time follows while the
operations stay where they are.

### What the performance comparison does not see

- **A slowdown under 7% on a pull request.** It is named only when it has added up past 7% since
  the last release, by the comparison CI runs on a push to `main`. A step whose program changed
  since the release is not compared there, so the two large programs are covered from the release
  after 0.6.0.
- **A cold time less than about 25% slower.** A cold time is one sample a round and is named
  beyond 20%; a step 30% slower is named nine times in ten.
- **Any engine but Node's.** A deployed Cloudflare Worker has another build of V8, other limits
  and a clock that stands still while code runs. `bench/core.mjs` runs there, handed the host's
  own build; nothing in this repository does it, and no host has yet.
- **The Rust runtime.** Under *IR Runtime Evaluation Budget* above.
- **How a failed comparison looks on a pull request.** The job is `continue-on-error` and the
  seeded slowdowns were named in runs with no pull request, so the mark a named step leaves in a
  pull request's list of checks has not been looked at.

## `packages/language-http`: The 413 Test Fails About One Run In Four

**Observed.** `the Node listener answers identically to the handler`
(`packages/language-http/test/handler.test.ts`) failed in two of seven runs on 2026-10-04, each
time with `TypeError: fetch failed`, cause `write ECONNRESET`. Nothing in that package had
changed. The test's last request posts a 2 MB body and expects status 413.

**Why it might matter.** It fails `pnpm -r test`, which stops at the first failing package, so the
packages after it are not tested in that run, and a release build can fail for no reason.

**What would settle it.** The likely cause, not confirmed: the listener answers 413 and the
connection is reset while the client is still writing the body, so the client sees the reset and
not the answer. Confirm by logging the order of events on the server side. If so, the listener
should read and discard the rest of an oversized body before it answers, or answer with
`Connection: close` and end the socket only after the response is flushed, and the test should
then pass a few hundred times in a row.

## Running NX IR Files From The CLI

`retire-hir-interpreter` keeps `nxlang run <file.nx>` and leaves out running an `.nxir` file
directly. That needs its own design: how the input format is chosen (an `--input-format ir` flag or
the file's header), and how the images an entry imports are found. A caller-supplied catalog
(`--ir-module <identity>=<path>`) avoids searching the filesystem by an untrusted identity; a
missing module is then a link diagnostic. The corpus tests and hosts prepare images through the
runtime API, so nothing needs this yet.

## Record construction

Named records require element syntax (`<User name="Bob" />`). Implicit positional record
constructors are intentionally unsupported; explicitly declared factories can provide that
interface. Conditional property fragments execute through the IR runtimes. Broader rules for
function call styles and first-class calling conventions remain a separate design topic.

## `@nx/color`'s `toHsl` and `toOklch` differ in the last digit between the IR runtimes

**Observed.** The Rust and TypeScript IR runtimes give different last digits for some channels of
`toHsl` and `toOklch`. Over the 14 named colors that the `color-library` corpus program's
`operations()` converts, 11 fields differ. For example, `toHsl(cornflowerBlue).h` is
`218.54014384752267` in Rust and `218.5401438475227` in TypeScript, `toHsl(tomato).h` is
`9.130434405502271` and `9.130434405502285`, and `toOklch(darkOrange).h` is `154.949139974142`
and `154.9491399741421` (`add-template-ir` review, RF33).

**Why it matters.** The two IR runtimes are meant to agree value for value, and the corpus checks
that they do. `toHsl` uses only `+ - * /`, `min` and `max`, so the cause is not a math library:
the runtimes evaluate the same expression in a different order, or round an intermediate value,
such as a channel at `float32`, in one runtime only. Until it is fixed, `operations()` leaves both
functions out, so the corpus does not cover them.

**What would settle it.** Its own change: find where the runtimes' `toHsl` differ, starting with
the order of operations and any intermediate `float32` rounding of a channel, make them agree,
then do the same for `toOklch`. Then add both functions back to `operations()`.

## The Session's Copy-On-Write Rollback: The Whole Copies A Call Still Makes

`add-reactive-template-runtime` (stage B) makes a failed flush, dispatch or `set_*` go back to the
state before it by copying on write. The live tree (`crates/nx-ir-runtime/src/session/live.rs`) was
a flat `Vec<Option<Arc<Slot>>>`: each call first copied that vector, one pointer per slot, and a
slot is duplicated only when the call first writes it. `move-drawnui-player-to-session` made the
slots, the generations and the node and item indexes paged (256 entries a page), so a call copies
one pointer for each page and then the pages it writes.

`speed-up-session-calls` took the id tables and the marks out of that scheme. The stream tables
(strings, types, templates), the handler table and the marks of the next flush are owned by the
session, written in place and undone from a journal (`session/tables.rs`): no call copies one, a
batch frees strings from a list of the ones counted out instead of walking the string table, and
setting or taking a mark copies no slot page. A one-hole dispatch and flush on a page of 20,000
rows went from 119 µs and 2,770 µs to 114 µs and 73 µs.

What a call still copies whole, with what the counted test of that change reports for one
dispatch and one flush that change one hole
(`a_one_hole_dispatch_and_flush_copy_no_table`, `session/mod.rs`):

- **The engine's caches**, on every call (`Parts::run`, `session/mod.rs`): the four maps `streams`,
  `derived`, `props` and `captures` are cloned into the call and taken back from it. Five entries
  in each of the two calls of the test. Their size follows the program, not the session; lending
  them to the call instead of cloning them is a small change.
- **The kept-results store**, by every call that keeps results (each flush, each `realize_item`)
  and by `set_environment`: the call holds a second `Arc` to the store and then writes it, and the
  state after the last flush shares it too. One whole copy in the flush of the test. It grows with
  the session and is the largest copy left. It needs its own design: the same journal, or a store
  split into pages.
- **The slot free list and the free item ids**, by a call's first slot inserted or removed and
  first item held or let go (`Live::free_mut`, `Live::items_free_mut`). None in the test, which
  adds and drops no slot.
- **The node id runs**, by a call's first allocation and by a batch that releases runs
  (`Live::runs_mut`). None in the test.

The numbers below are from before the paging and the journal; they show what copying the slot
vector cost, and the per-page copy that is left follows the same shape at 1/256 of the size.

**The cost.** A journal pays only for what a call changes. Copying on write pays for the size of
the tree on every call, plus the whole of each table the call writes. For trees of hundreds of
slots that is a few microseconds, near the cost of one hole run. For a very large
tree with a small update, such as 100,000 rows where one label changes, the call costs time in
proportion to the tree; the kept-results store, copied whole on its first write, is the likelier
hot spot. The upside is that a copy cannot miss an undo the way a journal that forgets one write
can.

**Measured.** The performance harness (`cargo run --release -p nx-api --example session_bench`,
task 9.3 of `add-reactive-template-runtime`) builds a page of `n` rows with a title above them,
then changes the title: one `set_arguments` and one flush that runs one hole and writes one `SET`.
On 2026-12-05, in a native release build on a cloud x86-64 machine, median of 21:

| Rows | `set_arguments` | Flush, one cell changed | Flush per row | Flush with no input |
| --- | --- | --- | --- | --- |
| 1,000 | 53 µs | 102 µs | 102 ns | 0.1 µs |
| 10,000 | 661 µs | 1.28 ms | 128 ns | 0.4 µs |
| 100,000 | 18.6 ms | 38.6 ms | 386 ns | 0.9 µs |

The flush runs one hole, so nearly all of its time is the per-call copy: about 0.1 µs a row for
each call up to 10,000 rows, and three to four times that at 100,000, where the copy no longer fits
the cache. `set_arguments` pays about half as much. So a keystroke on a page of 1,000 rows pays
about 0.15 ms for copying, which is small beside a 16.7 ms frame, and on a page of 100,000 rows it
pays about 57 ms, which is not. The per-row figure is well above one pointer copy: copying the slot
vector also counts every slot's `Arc` up, and dropping the copy counts it down again.

A flush with no input since the last one copies nothing: it returns at once, so a host that
flushes after every event pays nothing for an event that changed nothing, such as a stale token.
Before that early return it cost what the one-cell flush costs (99 µs, 1.24 ms and 36.7 ms), which
is how the copy was first measured apart from the update. A dispatch that runs a handler still
pays the copy, and so does its flush.

**What would settle it.** The slots are paged and the id tables journaled, so what is left is the
list above. Take the kept-results store first: journal its writes as the tables' are, or split it
into pages. Then lend the caches to the call, and page or journal the two free lists and the node
runs. Behaviour and the API stay as they are. It becomes pressing when a host shows a page of tens
of thousands of rows without virtualizing it (*Items a host instantiates lazily* above is the other
way out).

## Environment Values, Design Tokens, Color And Named Values

These follow-ups live in [`env-future.md`](env-future.md): what `add-environment-values`,
`add-design-tokens`, `add-visual-value-suggestions` and `place-scoped-environment` left for later,
wide-gamut color, and the playground and Visual tools around them.

## Numbers With Units

`add-unit-literals` gave numbers a suffix, `50%`, `12px`, `1.5s`, that the type of the site gives a
meaning to. Left for later:

- **Bare names in lists.** `columns={auto 1fr 2fr}` needs `Track.auto` today, because a bare name
  inside braces is a variable.
- Suffixes in `where` bounds and match patterns, `where in 0%..=100%`.
- Printing evaluated values with suffixes, and completing suffixes in the editor.
- Textual JSON forms such as `"50%"` (NXE18 in `docs/drawn-ui-proposal-nx-enhancements.md`).
- A constrained type as a type argument, so that a range can be `<Range T=Duration/>`. Units alone are
  already accepted there.

## Plain Values At A Union

`add-implicit-union-cases` lets a union mark one case `implicit`, so that `width=120` and `fill=#f00`
are read as it. Left for later:

- **Suggestions in Visual.** A color token is a valid `fill`, but Visual suggests only values of the
  declared type, `Paint`. Going from `auto` or `none` to a plain value is also left to Source.
- **A bare name for the implicit case's field**, such as `place=center` when the field is an alignment.
- **Element text.** `<Button>Save</Button>` with `| implicit text { value: string } | rich { … }`. Text
  has its own rules for joining runs and braces, so it needs its own look.
- **Two steps**, such as `padding=20` through `Insets` and `Length`, if a real library needs it.
- **Several implicit cases** whose field types can't overlap, such as a string and a list.
- **Plain values in host data**, with the textual JSON forms above.

## Runtime Errors: A Log Hosts And Tools Can Show

A runtime error in a session is easy to miss today. Each kind is reported in its own way, to the
caller of one call, and nothing keeps it:

- A realized item that fails in a flush is listed by `Session::item_failures` (`itemFailures()` in
  the wasm SDK, `nx_session_item_failures` in C), until the next successful flush replaces the list.
- A failed flush, dispatch or `set_*` returns its diagnostics once, with the inputs the session
  discarded (`DiscardedInput`).
- The fiddle's console says a failure once for each source, so a second failure of the same kind
  shows nothing.

**What is wanted.** A bounded log of runtime errors that a host can read at any time, to find out
whether an error points to a bug: failed realized items, failed handlers and dispatches, failed
flushes, and limits that were hit. Each entry needs enough context to investigate: the diagnostic
code and message, the source span, and where in the output it happened (the realized item, the
component's identity path). Tooling would show it as it shows the message log: the playground, the
previewer, the VS Code extension and the fiddle's console.

**Open.**

- The format of an entry, and whether it is the diagnostic JSON the library already writes.
- Retention: how many entries, whether repeats are counted or listed, and what a reset clears.
- Which errors are logged. A refused `realize_item` is a host's mistake, a division by zero in a
  template is the program's, and a limit may be either.
- Privacy of values. A message can quote a value of the program's data, which a log that leaves
  the device must not carry without the host's say.

## A Steps Bench For The Rust Session Engine

`add-lean-live-tree` (task 5.11a) asked for a selection, an update of every row's prop and a flush
that rewrites many leaf blocks to be timed in Rust's own engine-steps benches, and for the bytes a
slot's shell takes and the heap per row, before and after the fold. `nx-ir-runtime` has no such
bench: its tests count fuel and meter events, which no fold moves, and the TypeScript session's
`runtime/typescript/bench/steps.mjs` is the only steps bench. A Rust counterpart would start
`Session`s over the same jfb apps (`inline`, `rowview`, `rowprop`), time each step with
`criterion` or a plain loop, and read the heap from a counting allocator, so that a change to the
live tree in Rust is measured as one in TypeScript is.

## A Handler With No Live Owner

A handler made while another handler runs (for example `<State.Update held=<Btn … onGo=<State.Update n={n + 10} /> /> />`)
has no owner scope, and a handler whose owner slot was replaced finds none. With no owner, every value it returns,
a `State.Update` included, reaches the host as an effect with no component, and the state does not change. Both
session runtimes behave the same, and so did the builds before `add-lean-live-tree`. The `reactive-runtime` spec has no
rule for it. Proposed (review RF80 of `add-lean-live-tree`, which has the probes): a handler made during a handler's
run takes the running handler's owner, and a dispatch to a handler whose owner is gone is reported as stale (or
fails) rather than emitting an update record; then fix Rust's rebuild model (`tests/common/model.rs`) so session
scripts can pin the cases. The owner chose to do this as its own change (2026-12-13).
