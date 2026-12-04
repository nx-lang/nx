## Context

Environment values (`environment-values`) are computed where they are read. A component's body runs
in the environment of the place its use ends up in: the overrides around the use where it is built
are carried in the descriptor's `$env`, and the overrides around the place where another body puts
it apply when the instance renders. So a *component* in content already reads the place.

Everything else in content does not, because evaluation is eager. Today, in both IR runtimes
(`crates/nx-ir-runtime/src/eval.rs`, `runtime/typescript/src/index.ts`) and in generated JavaScript:

- `element` nodes (`eval_element`) evaluate their properties and content items at once and build a
  record.
- `component` nodes (`eval_component`) evaluate their properties and content items at once, bind the
  content to the content prop (`bind_content`), normalize the props (prop defaults included) and
  build a descriptor. The body does not run.
- `envProvide` (`environment.rs`, `eval_provide`) pushes layers while its body runs and then
  *stamps* its overrides on every component descriptor its result reaches. The walk goes through
  sequences, records, plain and external elements, and stops at each authored descriptor.
- A handler with the environment flag captures the `$env` entries of the provides being evaluated
  around it (`captured_overrides`).
- A formula override is a captured node with the locals it reads, `{module, declaration, node,
  fingerprint, locals}`, computed at each read. The compiler decides which overrides are formulas
  from a static read set (`crates/nx-codegen/src/formulas.rs`).

So in

```nx
environment mode: string = "light"

component <Leaf /> = { <i>{env.mode}</i> }
component <Box content body: Element+ /> = { <div>{provide env.mode="box" { body }}</div> }

let page() = { provide env.mode="page" { <Box><b>{env.mode}</b><Leaf /></Box> } }
```

`Leaf` reads `"box"` (its body runs at its place) but `<b>` reads `"page"` (its hole ran in `page`).
The owner decided on 2026-12-04 that `<b>` reads `"box"`. Content belongs to the tree it is placed
in, as in SwiftUI's environment, Compose's `CompositionLocal` and React context. That is what makes
a design-system component able to theme slotted content:

```nx
type Surface = light | dark

environment surface: Surface = light

component <Card content body: Element+ /> = {
  <section class="card">{provide env.surface=dark { body }}</section>
}

component <Note /> = {
  <Card><p class={if env.surface is { dark => "on-dark" light => "on-light" }}>Saved</p></Card>
}
```

The `p` reads `dark`.

PR #92 (`add-reactive-template-runtime`) is in flight. Its spec text already says content reads the
child's provide scopes ("Every position has an environment…", and Decision 8), but its stage A
engine runs a fragment's holes in the environment the fragment was made in, which is what ordinary
evaluation gives, and its build model checks against ordinary evaluation (review finding RF36). This
change decides the rule in ordinary evaluation, so the model, the engine and the spec agree.

## Goals / Non-Goals

**Goals:**

- Content placed by a component reads the environment of its place, in both IR runtimes and the
  JavaScript target, with the same results and operation counts.
- The narrowest rule that gives the theming behaviour: data stays data, functions stay eager.
- Programs that do not have placed content that reads the environment are unchanged: images,
  results, operation counts, goldens.
- Handlers keep "see where written", and the reason is stated.
- A list of what #92 has to change.

**Non-Goals:**

- Making values in general lazy. Records, lists, function arguments, `let` values and props of other
  types are evaluated where they are written.
- Reusing a content formula's result across placements or calls (Open Question 2).
- A new syntax. Authors write content as today.
- The reactive engine itself (#92).

## Decisions

### 1. What counts as placed content

*Placed content* is:

1. the content of a use of an **authored component** (a component declared with a body): the items
   written between its tags, whichever prop they bind to; and
2. the value of an **attribute of such a use bound to an element-typed prop**: a prop whose declared
   type, with its occurrence (`?`, `+`, `*`, `[]`) removed, is `Element`, an element tag, a
   component, or a union or abstract type the type checker accepts where `Element` is expected.

Each *item* is decided on its own: each child written between the tags (an element, a text run, a
braced expression, a `for`, an `if`), and each such attribute value.

Not placed content, each computed where it is written as today:

- content and attributes of **external components** and plain (intrinsic) elements. Their content is
  placed where the element is placed, and NX code places nothing inside them, so the environment
  there is the one where they are written. Inside placed content they are part of the item that holds
  them;
- **arguments of functions**, element-style function calls included (`<Bar>…</Bar>` where `Bar` is a
  function). A function has no place, and `environment-values` already says it runs in its caller's
  environment;
- **data props**: records and lists, even when they hold elements (`tabs={[<Tab body=<b/> />]}`), and
  props of other types (`label={env.mode}`). A prop is a value the parent computes, as in React and
  SwiftUI; only content is a view;
- a **value computed earlier** and passed in (`let x = <b>{env.mode}</b>` then `<Box>{x}</Box>`). The
  item `{x}` reads a local, not the environment, so `x` keeps the value it was computed to;
- fields set in a `with` step, and values in state, actions and `env.Update` bundles.

*Why this rule.* The goal is that what a caller writes into a slot of a component is themed by that
component. Content and element-typed slots are those slots. Everything else is data, and making data
lazy would change `==`, printing and host values for programs that never meant to defer anything.
The type of a slot is known at lowering, where the compiler already binds content to the content
prop, so the rule costs no runtime type test.

*Alternatives.*
- **Body content only.** Simplest, but a `Card` with `header` and `footer` props could theme its body
  and not its header, which reads as a bug. Rejected.
- **Every element expression.** `let x = <b>{env.mode}</b>` would read where `x` is placed. That
  turns every element value into a computation, changes `==` and host values everywhere, and makes
  data lists of elements lazy. Rejected as too broad.
- **Element-typed values anywhere, records and lists included.** A `Tab` record with a `body` field
  passed in a `tabs` list would be themed, but the rule would have to follow types through data
  structures and `with`. Rejected; a component that wants this takes the tab bodies as content or
  element-typed props (Open Question 4).
- **Content of external components too.** The host places it, and a host cannot run an NX
  computation. Rejected.

### 2. Only content whose construction can read the environment is deferred

A placed-content item is a *content formula* when its **construction read set** is not empty, and
is computed where it is written otherwise. The construction read set is the static read set the
formula rule uses (`env.` reads, the functions and values they name, the defaults of the values they
read, calls whose callee is known only at run time, and component uses whose prop defaults can read)
with what construction does not evaluate left out, at any depth:

- the bodies of action handlers (they run later, under their own rule);
- override values and bundle entries that are formulas (they are captured, not evaluated);
- nested placed-content items that are themselves content formulas (they are captured).

A value or function whose only reads are in those places reads nothing at construction. So a
`provide env.mode={env.mode + "!"} { … }` in content, a handler that reads `env.mode`, and
`provide env with dense`, where `dense` holds a formula entry, do not make content a formula.

Content that reads no environment gives the same value at any place, so computing it where it is
written is not observable in its value. It keeps its cost, its error timing, its handlers' tokens in
the builder's output and its `==`. Deciding statically, in the compiler, keeps the two runtimes and
the JavaScript target in agreement, the same way the formula flag and the handler flag do.

*Alternative.* **Defer every placed-content item**, as the owner first described it. Every program
with a component that takes content would change: its descriptors would hold `$content` values in
place of elements, every lifecycle golden that renders a parent of such a component would lose the
content's tokens from the parent's output, and every count would move. It would gain nothing a
reader can see, since content that reads no environment gives one value everywhere. Rejected; the
difference is only in errors and costs, which the decision states (Decision 6).

### 3. A content formula is a captured computation, placed like a component

A content formula holds:

- the module, the declaration, the `envContent` node, the module fingerprint;
- the locals the node reads, captured by value, found from the image as a handler's slots are;
- `$env` stamps: the overrides of the `envProvide` nodes its value passes through, outermost first,
  added in front as on a component descriptor (Decision 5);
- `around`: the `$env` entries of the provides being evaluated around the node where it was built,
  captured only when the node holds a flagged handler, for those handlers (Decision 7).

It is *placed* when the output that holds it is placed: when a component's render produces output,
and when an entrypoint call returns its result. Placing walks the output as the `$env` stamping walk
does: through sequences, records, plain and external elements, and stops at each authored component
descriptor, whose props belong to the child and are placed by the child's render. Each content
formula the walk reaches is run in the environment of the output's place (the instance's environment,
or the call's root environment), with its stamps inside it, nearest last, and its result is placed
in turn and spliced where the formula stood, as a braced item's sequence is spliced. The result is
checked against the declared type of the position it was bound to, as normalization would have
checked it.

So the environment of a content formula's run is, nearest first: the provides inside the content;
the stamps from the placing body (the provide scopes around the place); the placing instance's
environment, which is the stamps on its own descriptor and its place, up to the root. This is the
layer list of #92's "Every position has an environment" with the place in place of the build site.

*Why a stamp and not "run where the local is read".* In `let b = body` followed by
`provide env.mode="x" { b }`, the place is inside the provide although the read of `body` is not.
Stamping follows the value, as it does for descriptors, so both forms mean the same.

*Alternative.* **An anonymous component instance per content formula** (an instance-tree node with
the captures as its props). Finer reactivity, but every runtime would need a new node kind in its
tree, the bare lifecycle would need a host step for it, and #92 replaces the tree's units anyway.
Rejected for this change.

### 4. Operations compute the value where they run

To every operation that needs its value, a content formula is the value its run gives in the
environment of that operation: member reads, `is` and `if … is`, `?`, `??` and `!`, iteration,
text and concatenation, arithmetic, `==` and `!=`, a host conversion outside a descriptor (Decision
8), and a type check at a boundary. The run happens at the operation, each time. Binding it to a
local, passing it as an argument or prop, returning it, putting it in a list or record and placing a
`provide` around it do not run it.

A component that wraps each child therefore gives the children the environment at the `for`:

```nx
component <List content items: Element+ /> = {
  <ul>{provide env.surface=dark { for item in items { <li>{item}</li> } }}</ul>
}
```

The provide is around the `for`, so items read `dark`. A provide written on the `li` alone would not
reach an item already computed by the `for`; the documentation says so.

*Alternatives.*
- **Opaque content** that only placing may use. Breaks iteration over children and presence checks,
  which components do all the time. Rejected.
- **`==` compares the computation** (node, captures, stamps), as for handlers. Then
  `body == <b>dark</b>` would be `false` even when the content gives exactly that, and two equal
  contents written in two places would differ. Content is a view, not code a component holds, so
  `==` compares what it gives. Rejected for the language; the instance tree's equality cutoff does
  compare the computation (Decision 9), which is sound because the same computation in the same
  environment gives the same value.
- **Run once per item at a `for`** (items as separate formulas). The number of items a `for` or `if`
  item yields is known only by running it. Rejected (Open Question 3).

### 5. `with`, bundles, `$env` formulas and stamps

- **Stamps.** The `envProvide` walk stops at content formulas as at authored descriptors and adds
  its overrides in front of any they hold. Adding them costs what adding them to a descriptor costs.
- **`$env` formulas** in stamps, in the placing instance's descriptor chain or in a bundle are
  computed at each read inside the content run, in that read's environment, as every formula is. So
  `<Box env.gap={env.space * 2}><b>{env.gap}</b></Box>` gives `b` the gap computed from the `space`
  at `Box`'s place, with `Box`'s own overrides of `space` around the content nearer.
- **`provide env with bundle`** inside content is evaluated when the content runs, at the place; one
  around the use is evaluated where it is written and reaches the content through the instance
  environment of the component it stamped.
- **`with` on records** copies a content formula held in a field unchanged; a field set in a `with`
  step is data, not placed content.
- **A content formula as an override value**, `provide env.icon=<Glyph>{env.size}</Glyph>`, is not
  placed content: it is an override value, a formula by the override rule, computed at the read.

### 6. Cost, errors, and what corpus goldens move

Cost, counted alike by both runtimes and stated in the format's documentation:

| Event | Charge |
| --- | --- |
| an `envContent` node evaluated where written (the capture) | 1; finding its locals and `around` is free |
| adding an `envProvide`'s overrides to one content formula | 1, as for one descriptor |
| placing a content formula | its nodes, at the placing render, each time; the type check as normalization charges it |
| an operation that needs its value | the run's nodes, at the operation, each time, then the operation |
| the tree comparing two content formulas | 1 for the pair, then captured locals in ascending slot index, then stamps and `around` as two lists, stopping at the first difference (as handlers) |
| writing a content formula's host form | 1, then its locals and entries as values are written |

Errors raised by a content formula are raised when it is run: at the place, or at the operation,
with the diagnostic pointing at the node in the declaration that wrote it. A content formula that is
never placed or used raises nothing, and costs one operation. This is the cost of the rule; the
specs state it.

Goldens. A scan of the conformance corpus finds two programs with authored components that take
content and read the environment: `environment` (whose `Stack` is external, so its content is not
placed content) and `environment-handlers` (whose `Page` content reads the environment only in
handler bodies, formula overrides and the formula entry of `dense`, none of which is in the
construction read set). No other corpus program, no `specs/value-stream` program and no DOM host
fixture has placed content that reads the environment. So **no existing image, result, operation
count or lifecycle golden moves**. A new corpus program, `environment-placed-content`, pins the
rule (tasks). Tests that assert today's rule, notably in `crates/nx-api/tests/codegen`, are found
and changed (tasks).

### 7. Handlers keep "where written", and why that is consistent

A handler is code that runs later, on an event, against the component that bound it; it belongs to
its author. Content is UI: it becomes part of the tree it is placed in and reads that tree's
environment, as the components in it already do. A handler inside content is still the parent's
code reacting to the parent's state, so it sees the overrides the parent wrote around it, which is
the archived `handlers-keep-local-provides` rule.

So a content formula whose node holds a flagged handler captures `around` when it is built: the
overrides of the provides being evaluated around it in the building body. A handler made while the
content runs captures `around` followed by the overrides of the provides inside the content that are
around it, and never the placing body's stamps or the place. A handler the content makes belongs to
the instance that built the content: the instance tree runs it against the farthest ancestor whose
output holds the content formula it was made from, as it runs a handed-down handler against the
farthest holder today. In the bare lifecycle, a host dispatching it against the placing instance
gets the parent's state update back as an effect, as for any content child's handler today
(`typescript-ir-runtime`, "A handler in a content child is unowned by the child").

### 8. Host form, printing and stored values

- **Inside an authored descriptor**, a content formula is not placed by the render that holds the
  descriptor; the child's render places it. Its host form is
  `{"$type": "$content", "module", "declaration", "node", "fingerprint", "locals", "$env"?, "around"?}`,
  with `fingerprint` in the lossless form and `$env`/`around` in `$env` entry form. Handlers in
  `locals` are written as tokens, as in any host value, and resolved through the parent's instance
  when the host initializes the child. A host that composes instances itself passes it back
  unchanged. A stale formula (module missing, fingerprint different, node not `envContent`) is
  refused with `nx-ir-boundary-type` when it is run, not when it is entered, as `$env` formulas are.
- **Anywhere else** in an output or a call result, it has been placed, so a host never sees one
  there. `nxlang run` and the canonical output print rendered values as before.
- **Value printing** inside NX (text of a value) is an operation: it runs the formula.
- **Stored instances** write content formulas held in props and state in host form and check them
  on restore as captured overrides are checked. Rebinding a kept instance replaces a handler held in
  a content formula's locals as it replaces one in a handler's captured slots.
- **Generated JavaScript** holds a content formula as an object with a function of no arguments
  that closes over the captured locals, plus `module` and `locals`, as it holds a generated `$env`
  formula; `JSON.stringify` of one throws naming the component prop.

### 9. Reactivity: whose computation the run is

- Running placed content is part of the render whose output places it (the *placing render*): its
  reads are that render's reads, recorded as its direct inputs, and enter the tree's reader index
  for that node. A content formula is not a tracked computation of its own, and its result is not
  kept across calls.
- Building a content formula counts, for the *building render*, as reading the state fields and
  props it captures, as a formula override's captures do. A change to one renders the builder again,
  which builds a formula with new captures, which changes the child's prop.
- The tree's prop comparison and equality cutoff compare two content formulas by computation: same
  module, declaration and node, equal captured locals, equal stamps and equal `around`. Equal
  computations give equal values in equal environments, and a change of the environment is caught by
  the placing render's record.
- A top-level value, default or provide that holds a content formula does not read what the formula
  reads, so it stays a constant or a kept result as before.

### 10. IR: a node, not a flag

Placed content that is a formula is wrapped in a new node, `envContent`, kind `33`:
`[33, body]`, where `body` is the item's node. Evaluating it captures a content formula. A module
that holds one lists the required feature `environment-v4`, and a runtime refuses an `envContent`
node in a module that does not list it as malformed. A module without one emits the IR it emits
today. `explain` prints it as `content { … }`. The IR schema version does not change. In the
templates section, an `envContent` node is never a construction, so it is an items hole (or a value
hole at a single-valued field), and the constructions under it root their own templates.

*Alternatives.*
- **A flag cell on construction content lists and property entries** (as the handler flag). Every
  reader of element, component and record lists would change, and the templates section would need
  a third kind of entry. A wrapper node is one new case in the evaluator and is a hole by the
  existing template rule. Rejected.
- **No IR change; the runtime decides.** The runtimes would need the static read set at run time and
  the prop types at each use, and would have to agree on both. Rejected; the compiler already makes
  the same decision for formulas and handlers.

## Changes #92 needs

`add-reactive-template-runtime` (branch `claude/add-reactive-template-runtime`) has to change the
following once this lands, before its stage B (task group 4, override cells and reader marking):

1. **Engine instance environment.** In `engine.rs` `instance()`, a fragment no longer runs its holes
   `in_environment(fragment.environment)` (the environment it was made in). An `envContent` hole
   yields a *content fragment*: its template, the builder's scope for its slots, its stamps and
   `around`. Placing it instantiates it in the environment of its position: the provide scopes around
   the position in the placing instance, its stamps, then the placing instance's place, up to the
   root. Its holes read slots from the builder's scope (cells), so a builder's state change still
   marks only those holes. Other fragments read no environment at construction, so any of the
   rules gives them the same values; #92 should use the place for all of them and drop the
   made-in environment, keeping only `around` for handler holes.
2. **The test** `content_reads_the_environment_it_was_written_in_and_a_component_the_one_of_its_place`
   (`crates/nx-api/tests/codegen/ir_session_tests.rs`) becomes
   `content_reads_the_environment_of_its_place`, and its expected `b` content changes from `"page"`
   to `"box"`. Add a case with a handler in that content that still reads `"page"`.
3. **Model expectation.** The build model compares against ordinary evaluation followed by the
   lifecycle. Once both IR runtimes place content formulas, the model's expected values come out
   placed without any special case; the model must place content formulas in rendered output
   (it renders through the lifecycle, which does). No model code that assumed made-in should remain.
4. **Implementation note** "Environment by position" (design.md, Implementation notes, stage A)
   is rewritten: a fragment made by an `envContent` node runs its holes in the environment of its
   place with its stamps nearer; a fragment's handler holes capture `around`; a component instance's
   body runs at its place as before. Close RF36 as decided by this change.
5. **Spec text.** The reactive-runtime delta's "Every position has an environment…" already states
   the place, and line ~481 ("Content a parent built and a child placed SHALL therefore read the
   child's provide scopes around the place") holds. Decision 8's layer list holds. Add a sentence
   that a content fragment's environment is its place's even though its slots are the builder's, a
   scenario with a plain element in content (`<Box><b>{env.mode}</b></Box>`), and a reference to
   `environment-values` as amended here.
6. **Reader marking (stage B).** A hole of a placed content fragment that reads an override cell is
   a reader under the scope around its place, so an override change in the placing component marks
   it, not the builder.
7. **Cost.** The meter table adds the `envContent` capture (one event at the hole) and charges a
   content fragment's holes when they run at the place.
8. **Images.** #92's template reader and link checks accept node kind `33` behind `environment-v4`
   as a hole.

## Risks / Trade-offs

- [An error in content moves from the builder to the place, or disappears when the content is never
  placed] → stated in the spec; only content that reads the environment is affected, and a test pins
  both cases.
- [Content used twice (inspected, then placed) runs twice] → the cost is charged and counted alike;
  reuse is Open Question 2.
- [A provide on a per-item wrapper inside a `for` does not reach items the `for` already computed]
  → documented with the fix (put the provide around the `for`); Open Question 3.
- [The construction read set has to leave out formula overrides, handler bodies and formula bundle
  entries transitively; a conservative implementation that does not would flag `environment-handlers`
  and move its goldens] → a task checks that the corpus images do not change.
- [Two runtimes and the JavaScript target can disagree on placing order or splicing] → one corpus
  program with counts, run by all three.
- [Hosts that compose instances by hand now see `$content` values in props] → they pass them back
  unchanged; the bare lifecycle resolves tokens in them as in any host value.
- [#92 stage A has shipped tests and notes under the other rule] → "Changes #92 needs" lists them;
  this change lands first.

## Migration Plan

No compatibility is kept (AGENTS.md). Land this change on `feature/template-runtime`, then update
#92 as listed above before its stage B. Modules emitted before this change stay valid; a module with
placed content that reads the environment needs a runtime that knows `environment-v4`, and an older
runtime refuses it by name.

## Open Questions

1. **Should an element-typed attribute count when it is bound to an `object` prop?** `object` admits
   data. *Recommendation:* no; only types the checker accepts where `Element` is expected. Body
   content counts whatever its prop's type, since it is the slot.
2. **Should a run be reused when the same content formula is placed or used again in an environment
   whose reads are unchanged?** It would make "inspect, then place" cost one run. *Recommendation:*
   not in this change. Handlers made by a run have identity, and #92's engine gives per-hole reuse
   anyway; revisit if a corpus case shows the cost.
3. **Should each item a `for` or `if` in content yields be a formula of its own, so a provide on a
   per-item wrapper reaches it?** *Recommendation:* no. It needs the item count before running, and
   "the environment where the item is computed" is simple to teach.
4. **Should elements in records and lists passed as props (a `Tab` record's `body`) be placed
   content?** *Recommendation:* no; data stays data. A component that wants it takes the bodies as
   content or element-typed props.
5. **How does the value stream send a content formula held in an authored descriptor's props?**
   *Recommendation:* as an open record of its host form, value kind any, since a stream host never
   runs it and only hands it back; confirm against the reference producer while implementing, and
   add a `value-stream` delta if the producer sends such props at all.
6. **Should external components be able to opt in**, so a host-side container can theme NX content?
   *Recommendation:* no, not until a host can run a content formula through the runtime; record it in
   `specs/future.md`.
