## Why

Environment values are meant to describe the part of the output a value sits in, and a component's
body already reads them where its use is placed. Content a parent writes and a component places does
not: the parent's expressions run eagerly, in the parent's body, so in
`<Box><b>{env.mode}</b></Box>`, where `Box` places its content under `provide env.mode="box"`, the
`<b>` reads the parent's `mode`. A design-system component cannot theme what is slotted into it: a
dark `Card` that does `provide env.surface=dark` around its content changes the components in that
content but not the text and elements the caller wrote there. SwiftUI's environment, Compose's
`CompositionLocal` and React context all resolve where the content is placed. The owner decided
(Bret, 2026-12-04) that NX does the same.

It has to land now because the reactive template runtime (`add-reactive-template-runtime`, PR #92)
defines its override cells and reader marking by the environment of a position. Its spec text
already says content reads the place's scopes, while its stage A engine follows today's rule (its
review finding RF36). Settling the rule here, in the value semantics both IR runtimes share, lets
#92's stage B build on one rule.

## What Changes

- **Content is computed where it is placed.** The content of an authored component use (the items
  written between its tags) and the value of an attribute bound to an element-typed prop of it are
  *placed content*. A placed-content item whose construction can read the environment becomes a
  *content formula*: built where it is written, capturing the locals it reads, and run in the
  environment of the place where it ends up in the output. Placed twice, it runs twice; never placed
  or used, it never runs. **BREAKING**: such content now reads the place's overrides.
- **Placed content that reads no environment is computed where it is written**, as today. It gives
  the same value at any place, so the compiler decides statically, as it decides that an override is
  a formula. Programs without such content keep their images, results and operation counts.
- **Narrow scope.** Arguments of functions, data props (records and lists, even when they hold
  elements), values computed earlier and passed in, and content of external components and plain
  elements are not placed content. They are computed where they are written, as today.
- **Operations compute it where they run.** Every operation that needs the content's value (a
  member read, `is`, the presence operators, iteration, text, `==`) runs the formula in the
  environment of that operation. Binding, passing and returning it does not run it.
- **Handlers keep their rule.** A handler inside placed content still sees the overrides written
  around it, never the place's. The content captures the overrides around it where it is built and
  the handlers it makes capture those. A handler it makes runs against the instance that built the
  content.
- **Errors move.** An error raised by a content formula is raised where the content is placed or
  used, naming the node in the body that wrote it, and not at all when the content is never placed.
- **IR.** A new node kind, `envContent` (`33`), wraps a content item whose construction can read the
  environment, behind a new required feature `environment-v4`. A content formula carries `$env`
  stamps as a component descriptor does, and has a host form, `{"$type": "$content", …}`, that the
  bare lifecycle passes back to the child.
- **Reactivity.** Running placed content is part of the render whose output places it. A
  captured state field or prop counts as read by the render that built it. The tree compares two
  content formulas by their computation, not by running them.
- **Both IR runtimes and generated JavaScript** implement the rule alike, with the same results and
  operation counts, and the conformance corpus gets a program for it.
- **Docs.** The website environment reference describes the rule, why handlers differ, and what is
  not placed content.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `environment-values`: content a component use carries reads the environment of its place; what
  counts as placed content; operations compute it where they run; handlers in it keep the overrides
  where written.
- `nx-ir-format`: the `envContent` node and `environment-v4`; stamps on content formulas; their host
  form; their cost.
- `ir-templates`: an `envContent` node is a hole, and the constructions under it root templates.
- `reactivity`: running placed content belongs to the placing render; captures count as reads of the
  building render; the tree compares content formulas by computation.
- `component-instance-tree`: a render places the content formulas its output holds, and a handler
  made by placed content runs against the instance that built it.
- `component-action-handlers`: a handler made by placed content captures the overrides around the
  content where it was built.
- `value-equality`: `==` compares a content formula by the value it gives where `==` runs.
- `rust-ir-runtime`: evaluates `envContent` and places content formulas.
- `typescript-ir-runtime`: evaluates `envContent` and places content formulas.
- `executable-code-generation`: generated JavaScript places content formulas alike.

## Impact

- `crates/nx-codegen` (static construction read set, lowering of placed content to `envContent`,
  `environment-v4`, explain), `crates/nx-ir` (node kind, reader validation), `crates/nx-ir-runtime`
  (`eval.rs`, `environment.rs`, `value.rs`, `component.rs`, `tree.rs`, `stored.rs`, `kept.rs`,
  `reuse.rs`), `runtime/typescript/src/index.ts`, the JavaScript emitter (`emit.rs`, `runtime.rs`).
- Conformance corpus: a new `environment-placed-content` program. Existing images, results and
  operation counts are unchanged, since no existing program has placed content that reads the
  environment (design, "Cost and goldens").
- `sites/website/src/content/docs/reference/syntax/environment.md`, `specs/future.md`, the corpus
  README.
- `add-reactive-template-runtime` (PR #92): its engine, one test, its build model and an implementation
  note change, listed in design.md, "Changes #92 needs". This change lands before #92 stage B.
