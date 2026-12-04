## Why

Environment values are meant to describe the part of the UI a value sits in, and a component's body
already reads them where its use is placed. Other markup does not: expressions run eagerly where
they are written, so in `<Box><b>{env.mode}</b></Box>`, where `Box` places its content under
`provide env.mode="box"`, the `<b>` reads the caller's `mode`. A design-system component cannot
theme what is slotted into it: a dark `Card` that does `provide env.surface=dark` around its content
changes the components in that content but not the elements the caller wrote there, nor a header the
caller built in a `let`, a helper function or a record. SwiftUI's environment, Compose's
`CompositionLocal` and React context all resolve where the UI is placed. The owner decided (Bret,
2026-12-04) that NX does the same, and, after the first review, that the rule is general: markup
reads the environment where it ends up placed, wherever it was written.

It has to land now because the reactive template runtime (`add-reactive-template-runtime`, PR #92)
builds every construction as a lazy fragment and defines its override cells and reader marking by the
environment of a position. Its spec text already says markup reads the place's scopes, while its
stage A engine instantiates a fragment in the environment it was made in (its review finding RF36).
Settling the rule here, in the value semantics both IR runtimes share, lets #92's stage B use one
rule: a fragment instance uses the environment of its place.

## What Changes

- **Markup is computed where it is placed.** An element or component use whose own evaluation can
  read the environment is *deferred*, unless its place is known to be where it is written (the output
  of a component body). A deferred node is a *markup formula*: built where it is written, capturing
  the locals it reads, run in the environment of the place where its value ends up in the output. It
  does not matter how it got there: in a component's tags, through a `let`, a function's result, a
  list or a record field, forwarded or iterated. Placed twice, it runs twice; never placed, it never
  runs. **BREAKING**: such markup now reads the place's overrides.
- **Inspecting markup counts too.** Markup that reads another piece of markup (a member, a field
  pattern, `==`, text) is deferred like markup that reads `env.` directly.
- **Expressions in content stay with the use**, as in React and SwiftUI view builders: an `if`,
  `for` or call written in a component's content runs where the use is computed, and only the markup
  it yields is deferred. A choice that must follow the place goes in a component or an element
  (`<Card><Logo /></Card>`, where `Logo` reads `env.surface`). Both rules are recorded as decisions
  with the rejected alternative, for the owner to overrule.
- **A run is a `provide` of its stamps.** The overrides a formula gathered on its way to the place
  are read by its run and also reach the components it builds, so a component inside themed markup
  still sees the theme.
- **Data stays data.** Records, union cases, strings, numbers and lists are computed where they are
  written, as today. A markup formula is always one element, so sequence operations and type checks
  never run it.
- **Markup that reads no environment, or sits in a component's own output, is computed where it is
  written.** It gives the value placing it would. The compiler decides statically, as it decides that
  an override is a formula, so component bodies keep their images and counts.
- **Operations that read the element run it where they run** (member reads, field patterns, `==`,
  text). Values written to state, emitted actions, host effects and external function arguments are
  *settled*: their formulas run in the environment of the write.
- **Handlers keep their rule.** A handler made inside deferred markup sees the overrides written
  around it, never the place's, and runs against the instance that built the markup, reading its
  state live.
- **Errors move.** An error raised by a markup formula is raised where it runs, naming the node in the
  body that wrote it, and not at all when it never runs.
- **IR.** A new node kind, `envContent` (`33`), wraps deferred markup, behind a new required feature
  `environment-v4`. A markup formula carries `$env` stamps as a component descriptor does, and has a
  host form, `{"$type": "$content", …}`, inside authored descriptors, which the bare lifecycle passes
  to the child and the value stream sends as a node of a new reserved type.
- **Reactivity.** Running a formula is part of the render that places it; captures are reads of the
  render that built it (except state only a handler beneath reads); the tree compares two formulas by
  computation.
- **Both IR runtimes and generated JavaScript** give the same results, the two IR runtimes the same
  operation counts, and the conformance corpus gets a program for the rule.
- **Docs.** The website environment reference describes the rule, why handlers differ, and what
  stays where written.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `environment-values`: markup reads the environment of its place; what is deferred; operations that
  read it; settling; handlers in it keep the overrides where written.
- `nx-ir-format`: the `envContent` node and `environment-v4`; capture, stamps and placement; host
  form; cost.
- `ir-templates`: an `envContent` node is a hole whose body roots a template.
- `reactivity`: a run belongs to the placing render; captures are reads of the building render; the
  tree compares formulas by computation.
- `component-instance-tree`: a render places its output, and a handler made by a run runs against the
  instance that built the markup.
- `component-action-handlers`: a handler made by a run captures the overrides where the markup was
  written.
- `value-equality`: `==` compares deferred markup by what placing it gives, and by computation inside
  an authored descriptor's props.
- `value-stream`: the reserved `$content` type.
- `rust-ir-runtime`, `typescript-ir-runtime`: evaluate `envContent` and place markup formulas.
- `executable-code-generation`: generated code places markup formulas alike.

## Impact

- `crates/nx-codegen` (own read set, output position, lowering to `envContent`, `environment-v4`,
  explain, templates), `crates/nx-ir` (node kind, reader validation), `crates/nx-ir-runtime`
  (`eval.rs`, `environment.rs`, `value.rs`, `normalize.rs`, `component.rs`, `tree.rs`, `stored.rs`,
  `kept.rs`, `reuse.rs`), `runtime/typescript/src/index.ts`, the JavaScript emitter (`emit.rs`,
  `runtime.rs`), `crates/nx-value-stream` (the content type, producer, mirrors).
- Conformance corpus: a new `environment-placed-content` program. The images and operation counts of
  `environment`, `design-tokens-theme` and `environment-values-at-read` move (a capture per deferred
  node in a function or top-level value); their results do not. Other programs are unchanged
  (design, Decision 11).
- `sites/website/src/content/docs/reference/syntax/environment.md`, playground examples,
  `specs/future.md`, the corpus README.
- `add-reactive-template-runtime` (PR #92): its engine's instance environment, one test, its build
  model, an implementation note and several rules, listed in design.md, "Changes #92 needs". This
  change lands before #92 stage B.
