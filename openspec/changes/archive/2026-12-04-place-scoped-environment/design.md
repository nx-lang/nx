## Context

Environment values (`environment-values`) are computed where they are read. A component's body runs
in the environment of the place its use ends up in: the overrides around the use where it is built
are carried in the descriptor's `$env`, and the overrides around the place where another body puts
it apply when the instance renders. So a *component* already reads the environment of its place,
wherever its use was written.

The rest of markup does not, because evaluation is eager. Today, in both IR runtimes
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

The owner decided on 2026-12-04 that `<b>` reads `"box"`, and, after the first review of this
change, that the rule is general: **markup reads the environment where it ends up placed in the UI
tree, wherever it was written**: in the tags of a component use, in a `let`, as a function's result,
in a list or a record field, forwarded or iterated. Data that is not markup is computed where it is
written. Handlers keep seeing the overrides where they are written. This matches SwiftUI's
environment, Compose's `CompositionLocal` and React context, and the lazy fragments of PR #92. It is
what lets a design-system component theme what is slotted into it:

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
child's provide scopes, but its stage A engine instantiates a fragment in the environment the
fragment was made in, which is what ordinary evaluation gives, and its build model checks against
ordinary evaluation (review finding RF36 there). This change sets the rule in ordinary evaluation,
so #92's engine, its model and its spec can agree on one rule: a fragment instance uses the
environment of its place.

## Goals / Non-Goals

**Goals:**

- Markup reads the environment of its place, in both IR runtimes and the JavaScript target, with the
  same results, and the same operation counts in the two IR runtimes.
- Data stays data: a value that is not markup is never deferred.
- Markup whose place is known to be where it is written (the output of a component body) is still
  computed there, so most programs keep their results and their counts.
- Handlers keep "see where written", and the reason is stated.
- A complete list of what #92 has to change.

**Non-Goals:**

- Deferring data: records, union cases, strings, numbers and lists are computed where written.
- Reusing a deferred markup's run across placements or calls (Open Question 2).
- A new syntax. Authors write markup as today.
- The reactive engine itself (#92).

## Decisions

### 1. The rule: markup is computed where it is placed

*Markup* is an `element` node (a plain element) or a `component` node (an authored or external
component use). A `record` or `unionCase` node is data, even when written in markup syntax, so
`<Tab title="a" body=<b /> />` is a record holding markup in a field.

A markup node is *deferred* when both hold:

1. its **own read set** is not empty: the static read set of its property values and content items
   (`env.` reads, the functions and values they name, the defaults of the values they read, calls
   whose callee is known only at run time, the prop defaults of the component it constructs that
   construction evaluates, and the operations that run a formula, Decision 1b), at any depth,
   leaving out:
   - the bodies of action handlers, which run later under their own rule;
   - override values and bundle entries that are formulas, which are captured, not evaluated;
   - nested markup nodes that are deferred themselves, which are captured;

   and the same exclusions apply transitively inside the functions and values it names;
2. its **place is not known** to be where it is written. A place is known for markup in the
   *output position* of a component body: the body's result, reached through `provide` bodies,
   `if` and `if … is` branches, `for` bodies and braced sequences, and through the property values
   and content items of an output-position plain element or external component. The property values
   and content items of an authored component use are not in output position, since that component
   places them. Nothing else is in output position: not a `let` initializer, a function's body, a
   top-level value, a call argument, a record field or an operand.

A deferred markup node is a *markup formula*: built where it is written, capturing the locals it
reads, and run in the environment of the place where its value ends up in the output.

*Why each part.*
- Every markup node, not only content: a piece named with `let`, built by a helper function, kept
  in a list or a record, forwarded or iterated reads where it lands. One rule; no look-alike forms
  with different meaning. This was the main finding of the review (RF1, RF4, RF8, RF9).
- Markup, not data: a string or a record is a value a component computes with; only markup becomes
  UI at a place. A `string` content prop such as `<Label>{env.locale}</Label>` gets a string,
  computed with the `Label` markup that holds it, at `Label`'s place.
- Own read set: markup that reads no environment gives one value at any place, so deferring it is
  not observable in its value. Taking only its *own* reads, with deferred nested markup left out,
  makes the innermost markup that reads the environment the unit, so an outer element that only
  holds such markup is built where written, with its handlers.
- Output position: markup in a component's own output is placed where it is written, so computing
  it there gives the value placing gives. Component bodies, where most markup is, keep their cost
  and their images.

*Alternatives.*
- **Content written between the tags only** (this change's first draft). A wrapper that iterated or
  tested its children before handing them on ran them early (review RF1); `let`, helper functions
  and records each looked like content and read where written (RF9); and it needed an
  "element-typed prop" test the type checker cannot give (RF4). Rejected by the owner.
- **Defer every markup node**, whether or not it reads the environment. No result changes, every
  count and image moves, and every handler in markup is made at the place. Rejected.
- **Defer only by place, not by reads**: no static analysis, but the same churn. Rejected.

### 1b. Operations that run a formula count as reads (review RF18, RF28)

A member read, a pattern that tests fields, `==` and `!=`, text conversion and an argument of an
external function run a markup formula in the environment where they are evaluated (Decision 2,
Decision 4). So they are environment reads of whatever holds them, and the own read set counts:

- a member read or a field pattern whose operand's static type is or can be markup itself (an
  element or component type, `Element`, `object`, or a union with such a member). A member read of a
  record that merely holds markup in a field (`tab.title`, `tab.body`) runs nothing and is not
  counted;
- `==`, `!=`, text conversion and an external argument whose operand's static type can be or hold
  markup at any depth, since they walk into what a value holds.

*Implementation note:* the type checker refuses a member read on a markup type (on `object` and
on component types), so the member-read case cannot arise in a checked program today. The
compiler and both runtimes still handle it (a member read runs a formula it reads), but no test
reaches it; equality is tested. Text conversion cannot arise either: joining markup to a string is
refused, since only a string, a number or a boolean has a text form. An external function is one
the runtime registers, and none of those takes markup, so the external-argument case has nothing to
apply to. A pattern can test a markup value only with `{}`, which tests no fields (review RF32).

The static type is the one the type checker gives each expression (`CodegenExpression::ty`); an
expression with no type counts as one that can be markup. In

```nx
component <Titled content body: Heading /> = { <Frame><h2>{body.title}</h2>{body}</Frame> }
```

the `h2` reads `body.title`, so it is deferred, and `Frame` runs it under its provide, as it runs the
`Heading` below it. Without this the `h2` would be built in `Titled`'s body and show the title as
read outside `Frame`, beside a body that `Frame` themes.

*Rejected alternative.* Leave the operations out, so markup that inspects forwarded markup is built
where written. Simpler analysis, but "markup reads where it ends up" would then hold only until
something reads the markup; the owner can choose it if the wider read set costs too much.

### 1c. Expressions in content stay with the component use (review RF19, RF25–RF27)

An expression written in a component use's content or attributes (an `if`, an `if … is`, a `for`, a
call, a read) is not markup. It is evaluated with the use that holds it, where the use is computed:
where it is written, or at the use's own place when the use is itself deferred. Only the markup it
yields is deferred, by Decision 1. This is how React and SwiftUI view builders behave: the parent's
code picks the children, and the children read the environment where they are placed.

So a choice that must follow the place goes inside an element or a component that reads the
environment itself:

```nx
// Picks the logo by the caller's surface: the `if` runs where it is written.
<Card>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</Card>

// Picks it by the surface `Card` places it under: the choice is inside the markup.
component <Logo /> = { if env.surface is { dark => <LogoDark /> light => <LogoLight /> } }
<Card><Logo /></Card>

// The same without a component: the element holding the choice is deferred.
<Card><span>{if env.surface is { dark => <LogoDark /> light => <LogoLight /> }}</span></Card>
```

Every formula is therefore exactly one element, so the sequence rules of Decision 2 hold without
exception, and the rule has two tiers with no syntactic position in it: markup reads where it is
placed, and everything else reads where it is evaluated. Text in content is data of the use for the
same reason.

*Rejected alternative.* **Defer an expression of markup type written in a component's content or
attributes as a unit** (an "item formula"; this change's previous round). It made the inline `if`
above follow the place, but an item formula yields zero or more values, so iteration, counting and
presence had to run it (a wrapper that maps its children ran the caller's choice in its own body,
review RF25); occurrence checks and defaults became undefined or depended on whether a condition
read the environment (RF26); and the same choice written in a `let`, an element-style function call,
a record field or an argument still read where written, so the rule gained a syntactic position and
three look-alikes (RF27). The owner can bring it back, with those costs.

### 2. A markup formula is one element, so sequences need not run it

A markup node always yields exactly one value: an element record or a component descriptor. So a
markup formula stands for one element of a type the node names statically (its tag, or its
component). This makes most operations on it free of running:

- **Sequences:** a list that holds markup formulas has a known length. Iteration, counting,
  indexing, splicing, the presence operators `?`, `??` and `!` on the list, and passing items on do
  not run them; each item is still a formula. So a wrapper that maps its children
  (`for item in items { <li>{item}</li> }`) produces `li` elements that hold the formulas, and the
  component that finally places them runs them under its own overrides.
- **Type checks:** a check against a declared type (a function parameter, a component prop, a typed
  `let`, a content prop's occurrence) uses the type the node names and does not run it. A formula
  is never empty, so it never takes a prop's default, and a `+` or exactly-one content prop counts
  it as one item.
- **Operations that read the element** run it, in the environment of the operation, with the
  overrides that reached it on the way nearer: a member read (`body.title`), an `is` pattern that
  tests fields, `==` (Decision 6), and text. Each such operation runs it again.

### 3. Capture, stamps and placement

A markup formula holds:

- the module, the declaration, the `envContent` node, the module fingerprint;
- the locals the node reads, captured by value, found from the image as a handler's slots are;
- `$env` stamps: the overrides of the `envProvide` nodes its value passes through, outermost first,
  added in front as on a component descriptor;
- `around`: the `$env` entries of the provides being evaluated around the node where it was built,
  always captured (it is a shared list and costs nothing). It is what handlers made by the run
  capture (Decision 7).

It is *placed* when the output that holds it is placed: when a component's render produces its
output, and when an entrypoint call returns its result. Placing walks the value as the stamping walk
does: through sequences, records, and the fields and content of plain and external elements, and
stops at each authored component descriptor, whose props belong to the child and are placed by the
child's render. Each markup formula the walk reaches is run in the environment of the output's place
(the instance's environment, or the call's root environment); its result replaces it, and is placed in turn.

**Every run applies its stamps as a `provide` would (review RF17).** A run, whether to place the
formula, for an operation or to settle it, evaluates the body as an `envProvide` of its stamps: the
stamps are layers for the run's reads, last nearest, and are then added in front to every authored
descriptor and formula the run's result reaches, by the `envProvide` walk. Without the second half,
`<Card><p class={env.surface}><Icon /></p></Card>` would theme the `p` and lose the theme for
`Icon`: today the `Icon` descriptor inside the `p` is stamped by `Card`'s provide; after deferral
the run builds a fresh `Icon` descriptor, which renders outside the run. The stamps are not part of
what handlers and nested formulas capture (Decision 7).

The environment of a run is therefore, nearest first: the provides inside the markup; its stamps
(the provide scopes around the place, in the placing body and in every body it passed through); the
placing instance's environment, which is the stamps on its own descriptor and its place, up to the
root. That is the layer list of #92's "Every position has an environment", with the place.

*Why a stamp and not "run where the local is read".* In `let b = body` followed by
`provide env.mode="x" { b }`, the place is inside the provide although the read of `body` is not.
Stamping follows the value, as it does for descriptors.

*Alternative.* An anonymous instance per markup formula in the instance tree, with the captures as
props. Finer reactivity, but a new kind of node in every runtime's tree and the bare lifecycle; #92
replaces those units anyway. Rejected.

### 4. Boundaries: where a formula passes, and where it is settled

| Boundary | What happens to a markup formula |
| --- | --- |
| a local, an argument, a return value, a list item, a record or element field, a component prop | passes unrun, checked by the type its node names |
| placing an output (a render, an entrypoint's result) | run at the place, replaced |
| a value written to state (a state default, a patch), an emitted action, a host effect, an argument of an external function | *settled*: every formula it holds, at any depth, authored descriptors' props included, is run in the environment of the write, with its stamps applied as in Decision 3, and replaced by its result |
| a host value: an authored descriptor's props, an `$env` entry's value, a handler's captured slots or overrides, in a render's output, a call's result or a stored instance | written in host form, `$content` (Decision 8) |

State, actions and effects are data that outlive the render, and a host or a later render cannot
know where they were meant to be placed; #92 forces every value a handler returns for the same
reason. A component that wants slotted markup to follow its place keeps it in props, not state.

### 5. `with`, bundles, `$env` formulas and stamps

- **Stamps.** The `envProvide` walk stops at markup formulas as at authored descriptors and adds its
  overrides in front of any they hold.
- **`$env` formulas** in stamps, in the placing instance's descriptor chain or in a bundle are
  computed at each read inside the run, in that read's environment. So
  `<Box env.gap={env.space * 2}><b>{env.gap}</b></Box>` gives `b` the gap computed from the `space`
  at `b`'s place, `Box`'s own overrides of `space` included.
- **`provide env with bundle`** inside deferred markup is evaluated when it runs; one around it is
  evaluated where written and reaches it as a stamp or through the instance's environment.
- **`with` on records** copies a markup formula held in a field unchanged.
- **An override value that is markup**, `provide env.icon=<Glyph>{env.size}</Glyph>`, is an override
  value: a formula by the override rule, computed at each read, and that read's result is placed
  where the read's value ends up.

### 6. Equality, printing and host conversion

- **`==` and `!=`** compare what placing would give: every markup formula the placement walk reaches
  in an operand (the operand itself, sequence items, fields and content of plain and external
  elements, at any depth) is run in the environment of the comparison, then the values are compared.
  A formula that sits in an authored descriptor's props is the child's to place, so it is compared
  by computation: same module, declaration and node, equal captured locals, equal stamps and equal
  `around`, as that descriptor's `$env` formulas and handlers compare.
- **Text** of a formula (interpolation, `nxlang` text output) runs it.
- **An entrypoint's result** is placed before conversion, so a host sees a formula only inside an
  authored descriptor's props, in host form.
- **The instance tree** compares two formulas by computation, the same rule, for prop skips and the
  equality cutoff.

### 7. Handlers keep "where written", and why that is consistent

A handler is code that runs later, on an event, against the component that bound it; it belongs to
its author. Markup is UI: it becomes part of the tree it is placed in and reads that tree's
environment, as the components in it already do. A handler inside markup is still its author's code
reacting to its author's state, so it sees the overrides its author wrote around it: the archived
`handlers-keep-local-provides` rule.

So running a markup formula starts the run's capture list from the formula's `around`, not from the
place: a handler made during the run captures `around`, then the provides inside the markup that are
around it, and never the stamps or the place. A deferred node nested in the markup and built during
the run captures the same list as its `around`, so nesting keeps the rule. The handler takes its
captured slots from the formula's captured locals. A state field the formula captures only because a
handler body beneath it reads it is not a read of the building render and takes no part in comparing
two formulas, as a handler's state slots are not reads; the handler reads that state live when it
runs against its owner.

A handler made by a run belongs to the instance whose render built the formula. The formula records
that node when it is built, and the instance tree runs the handler against it (the node named or an
ancestor), failing as for a retired token when that node has been removed or replaced. The node's
output may have changed since: a counter whose placed button shows the count takes a second tap
before a pass. The recorded node is the runtime's own note, like the wrong-type verdict: it is not a
field, so equality, the host form and the value stream leave it out, and a stored instance keeps it.
The host form carries the formula's identity instead, as it carries a handler's: a formula a tree
render built is written with a `token`, `c<generation>-<number>`, numbering the output's formulas as
handler tokens number its handlers, and the render keeps the builder under each number. A node
entering its props resolves each token against the render of the node above, exactly and without
comparing anything, so two equal formulas of different builders go to their own whatever the order
of the visits or which nodes render again. A token that names no formula of that render, as one
from an earlier render does, is refused with `nx-ir-handler-token`, as a retired handler token is.
The token is not a field: entering takes it off, equality never sees it, and it is written again
with each render's numbering; the value stream sends it, as it sends handler tokens. A formula a
host supplied records no node and carries no token (one under no node above is ignored), and
its handlers run against the farthest ancestor whose output holds it, as a handed-down handler does
today: the tree notes the node the host handed it to, the farthest one that can hold it, as it is
entered. A handler whose node is in a module-level function or top-level
value runs against the recorded node in the same way, in that node's current environment with its
captured overrides inside; it reads no state, and its results are routed by type as for a handler
bound outside any component body, so they are host effects. That is what happens today to a handler
a helper function makes during a component's render, which is dispatched through that node (review
RF23). In the bare lifecycle, a host dispatching it against the placing
instance gets the owner's state update back as an effect, computed from the state captured when the
formula was built, as for any content child's handler today (`typescript-ir-runtime`, "A handler in
a content child is unowned by the child").

### 8. Host form and the value stream

- **Host form.** A formula in an authored descriptor's props, in an `$env` entry's value (a value
  override such as `provide env.icon={g}`, where `g` holds a formula), or in a handler's captured
  slots or overrides (review RF21) is written
  `{"$type": "$content", "module", "declaration", "node", "fingerprint", "locals", "$env"?, "around"?}`,
  with `fingerprint` in the lossless form the program fingerprints use, `locals` in canonical form
  (handlers among them as tokens, resolved through the parent's instance when a host initializes the
  child), and `$env` and `around` as `$env` entry lists, each left out when empty. Entering checks
  only the shape. A stale formula (module missing, fingerprint different, node not `envContent`) is
  refused with `nx-ir-boundary-type` when it runs, as `$env` formulas are. When a formula a host
  supplied first runs, the type its node names (or its node's static type) is checked against the
  prop or position it was entered in, so a host cannot put a `Logo` in a prop typed `Heading`
  (review RF24). A result golden that holds
  one changes when the module's fingerprint changes, as goldens holding `$env` formulas already do.
- **Value stream.** The reference producer sends authored descriptors unrendered, so a formula in a
  prop is sent. It is a value of an element type, so it is a node: of a reserved schema type of a new
  kind, `6` content, named `$content`, whose fields are `module`, `declaration`, `node`,
  `fingerprint`, `locals` (an open record), `$env` and `around`, in that order. Such a node is
  accepted wherever the field's kind is node, record or any, and as a value inside the open records
  of `$env` entries and `locals`, owned by the node that holds them. The mirror reads it back as the
  host form. The two `value-stream` requirements that list the type kinds and say which values are
  nodes are MODIFIED with the full text (review RF22).
- **Stored instances** write formulas held in props, `$env` entries and handler captures in host
  form and check them on restore as
  captured overrides are checked. State holds no formulas (Decision 4). Rebinding a kept instance
  replaces a handler held in a formula's locals as it replaces one in a handler's captured slots.
- **Generated JavaScript** holds a formula as an object with a function of no arguments that closes
  over the captured locals, plus `module` and `locals`; `JSON.stringify` of one throws an error
  naming the component and the prop that hold it.

### 9. Reactivity: whose computation the run is

- Running a markup formula where it is placed is part of the render whose output places it (the
  *placing render*): its reads are that render's direct inputs and enter the reader index for that
  node. A formula is not a tracked computation of its own, and its run is not kept.
- Building a formula counts, for the building render, as reading the state fields and props it
  captures, except those captured only for handler bodies beneath it (Decision 7).
- A top-level value, default or provide that holds a formula does not read what the formula reads.
  So `let header = <h1>{env.tone}</h1>` is a constant holding a formula, and each placement of
  `header` runs it at that place.

### 10. IR: a wrapper node

A deferred markup node is wrapped in a new node, `envContent`, kind `33`: `[33, body]`, whose body is
the `element` or `component` node. Evaluating it captures a markup formula. A module that holds one
lists the required feature `environment-v4`. A reader refuses, as malformed, an `envContent` node in
a module that does not list it, and one whose body is not an `element` or `component` node; it needs
nothing else (review RF14). `explain` prints it as `content { … }`. The IR schema version does not
change. In the templates section an `envContent` node is a hole whose body is the root of a template
of its own.

*Alternatives.*
- **A flag cell on `element` and `component` nodes** (as the handler flag). Both node shapes, and the
  template rules for them, would change. Rejected.
- **No IR change; the runtime decides.** The runtimes would need the read set and output position
  at run time and would have to agree. Rejected; the compiler already makes the same kind of decision
  for formulas and handlers.

### 11. Cost, errors, and what corpus goldens move

Cost, counted alike by both IR runtimes and stated in the format's documentation (generated
JavaScript counts no operations, so only its results are compared):

| Event | Charge |
| --- | --- |
| an `envContent` node evaluated where written (the capture) | 1; finding its locals and capturing `around` are free |
| adding an `envProvide`'s overrides, or a run's stamps, to one descriptor or formula | 1, as for one descriptor |
| placing a formula, running it for an operation, settling it | its body's nodes each time; a run that fails is charged up to the failing node, as any evaluation |
| the placement walk itself | free, as the stamping walk is |
| comparing two formulas by computation | 1 for the pair, then captured locals in ascending slot index, then stamps and `around` as two lists, stopping at the first difference |
| writing a formula's host form | 1, then its locals and entries as values are written |

Errors raised by a formula are raised when it runs: at the place, at the operation or at the
settling write, with the diagnostic at the node in the declaration that wrote it. A formula that is
never placed, read or settled raises nothing and costs one operation.

Goldens, checked by hand against the corpus under this rule, with Decision 1b (a task
re-checks with the compiler). No corpus program has markup that reads a member, field, text or `==` of
markup in a place that is not known, so Decision 1b moves nothing more, and Decision 1c defers
nothing beyond markup. The results
stay as they are only because runs stamp their results (Decision 3): `design-tokens-theme` `root()`'s
inner `Box` carries `env.colorMode=dark` to the `Button` descriptor in its content, and
`environment-values-at-read` `element()` returns a `Box` descriptor stamped with `space`.

- **Move (images and operation counts; results unchanged):**
  - `environment`: `markup()` (the `span` reads `env.colorMode` inside a function) and
    `inContent()` (the `span` in the external `Stack`'s content), one capture each;
  - `design-tokens-theme`: `root()` is a function whose `Box` reads `env.color.background`;
  - `environment-values-at-read`: `box` is a top-level value whose `Box` has a prop default that reads
    `env.space`;
  - `environment-inline-provide` and `environment-formulas` only if the compiler finds a read in a
    function-level markup node that this hand check missed (`shown()`'s `Branded` reads nothing).
- **Do not move:** component bodies' own output (`design-tokens` and `design-tokens-theme` `Button`,
  `environment-formulas` `Card`, `environment-inline-provide` `Section` and `Branded`), the
  `environment-handlers` `Page`, whose `Stack` content reads only in handler bodies, formula
  overrides and `dense`'s formula entry, records such as `insets` and `ContrastCheck`, and every
  program that reads no environment.
- **Value-stream producer goldens** do not move: no existing entrypoint result holds an authored
  descriptor with a formula in its props.
- **Playground examples** (`sites/playground/src/examples/nx/settings-screen.nx`,
  `visual-test-cases.nx`) have markup in authored components' content and a top-level `tiles` that
  read the environment; their rendered output can change where a component places content under an
  override (the point of this change). A task checks them.

A new corpus program, `environment-placed-content`, pins the rule.

## Changes #92 needs

`add-reactive-template-runtime` (branch `claude/add-reactive-template-runtime`) builds every
construction that roots a stream template as a lazy fragment, whoever wrote it. Under this rule that
is already the right shape: what changes is the environment a fragment instance uses. Once this
lands, before #92's stage B (task group 4, override cells and reader marking):

1. **Engine instance environment.** In `engine.rs` `instance()`, a fragment no longer runs its holes
   `in_environment(fragment.environment)`, the environment it was made in. Every fragment instance
   uses the environment of its position: the provide scopes around the position in the placing
   instance, the stamps on the fragment, then the placing instance's place, up to the root. This is
   one rule for every fragment; markup that ordinary evaluation computes where written (no reads, or
   in output position) gives the same values under it. The fragment keeps `around` (the `$env`
   entries of the provides around it where it was made) for its handler holes, and its slots still
   read the builder's scope, so a builder's state change still marks only those holes.
2. **The test** `content_reads_the_environment_it_was_written_in_and_a_component_the_one_of_its_place`
   (`crates/nx-api/tests/codegen/ir_session_tests.rs`) becomes
   `markup_reads_the_environment_of_its_place`, with `b` expected to hold `"box"`. Add cases for a
   `let`-bound piece, a helper function's result and an element in a record field, all placed under
   `Box`'s provide, and a handler in that markup that still reads `"page"`.
3. **Build model.** It compares against ordinary evaluation followed by the lifecycle. Once both IR
   runtimes place markup formulas, its expected values come out placed with no special case. The
   model renders children through the bare lifecycle, which now hands `$content` records in
   descriptors; the model and #92's descriptor normalization (its RF34, commit `8042372b`) must
   accept them there.
4. **Implementation note** "Environment by position" (design.md, Implementation notes, stage A) is
   rewritten to item 1's rule. Close RF36 as decided by this change.
5. **Spec text.** The reactive-runtime delta's "Every position has an environment…", its line ~481
   and Decision 8's layer list hold. Add that a fragment instance's environment is its position's even
   when its slots are another scope's, a scenario with a plain element in content
   (`<Box><b>{env.mode}</b></Box>`) and one with a `let`-bound piece, and a reference to
   `environment-values` as amended here.
6. **The instance tree is retired in #92** (`component-instance-tree` "The instance tree is retired",
   Decision 20). The requirements this change adds to `component-instance-tree` and the tree
   sentences it adds to `reactivity` must be removed or rehomed by #92's deltas. The session needs its
   own rules for them: a handler made by a fragment's handler hole runs against the builder's scope's
   owner, not the placing instance; two fragments in a prop cell compare by template, captures,
   stamps and `around`.
7. **Type checks.** #92 says a check of a fragment against a declared type does not force it. This
   change says the same (Decision 2), so nothing changes; keep the two texts in step.
8. **Forcing what handlers return.** #92 forces every value a handler returns, at every depth,
   before writing it to state or emitting it. This change settles the same values the same way
   (Decision 4), so the build and rebuild models agree; #92 cites this change's rule.
9. **Identity paths.** A fragment item's path names its template and creating scope. A fragment
   created in the builder's scope and instantiated under another instance needs a sentence saying
   which scope its instance's identity hangs from (the placing instance, since that is where it lives
   in the output).
10. **Kept top-level results** (#92's RF32). A kept top-level value that holds a fragment must not
    keep the fragment's instance across environments; each place instantiates it.
11. **Images.** #92's "One helper says what a node constructs", template reader and link checks
    accept node kind `33` behind `environment-v4`. #92 treats a hole whose node is `envContent` as
    yielding a fragment of its body's template, with no computation of its own.
12. **Reader marking (stage B).** A hole of a fragment placed by another instance that reads an
    override cell is a reader under the scope around its place, so an override change in the placing
    component marks it, not the builder.
13. **Cost.** #92's meter table adds the `envContent` capture as one event and charges a fragment's
    holes at its place.
14. **Record-rooted fragments (review RF20).** In #92 a record that holds an element is a template
    node, and one that roots a template is a fragment. Here a record is data computed where it is
    written. A fragment whose root is a record or union case keeps the environment it was made in
    for its own data holes (or is evaluated where written); only its element children, which are
    fragments or deferred markup of their own, use the place. Item 1's single rule covers fragments
    rooted at markup.
15. **The force list.** #92 forces a fragment for a member read, `==` or a pattern, iteration, text
    conversion and passing it to an external function. This change runs a markup formula for a
    member read, a pattern that tests fields, `==`, text and an external argument, and not for
    iteration, counting, presence or a pattern that tests only the type (Decision 2). #92 removes
    iteration and type-only patterns from its list.
16. **Expressions in content.** An `if`, `for` or call in a component use's content stays a hole of
    the builder's scope, evaluated where the use is (Decision 1c); only the fragments it yields use
    the environment of their place. #92 needs no new kind of hole for it.
17. **#92's goldens move.** An `envContent` node splits a template, so #92's session goldens
    (templates, `INSTANCE` ops, fuel) change for every program with deferred markup: at least
    `environment`, `design-tokens-theme` and `environment-values-at-read`.
18. **Kind `6`.** #92's mirrors and its `value-stream` and `sdk-wasm` deltas accept the content type
    kind `6` and `$content` nodes, in prop fields and in `$env` open records.

## Risks / Trade-offs

- [An error in deferred markup moves to where it is placed, read or settled, or disappears when it
  never is] → stated in the spec; only markup that reads the environment outside a component's own
  output is affected; tests pin the cases.
- [Markup read and then placed runs twice, and the two runs can differ when the read and the place
  have different overrides: `if body.title == "x"` in the body, placement under a provide] → stated;
  sequences and type checks do not run a formula, which covers the common checks (`?`, counting,
  iteration); put a provide around a read that must see it. Reuse (Open Question 2) would not remove
  the difference.
- [Text and expressions written directly in a component use's content
  (`<Card>Saved {env.surface}</Card>`, `<Card>{if env.surface is { … }}</Card>`) read where the use
  is computed, not inside `Card`] → documented with the `Logo` example: a choice that must follow the
  place goes in a component or an element. Decision 1c, Open Question 1.
- [The own read set grows with the operations of Decision 1b, so more markup is deferred and more
  counts move than the minimum] → only markup that inspects markup outside a known place; the
  owner can choose the rejected alternative.
- [The own read set has to leave out formula overrides, handler bodies and formula bundle entries
  transitively; a conservative implementation would wrap more and move more goldens] → a task checks
  which images change against the list in Decision 11.
- [Settling state means markup built into state reads the environment of the write, not of a later
  place] → stated; keep slotted markup in props.
- [Hosts that compose instances by hand now see `$content` values in props, and value-stream hosts
  see a new type kind] → they pass them back unchanged; the delta and goldens cover it.
- [#92 stage A has tests and notes under the other rule] → "Changes #92 needs" lists them; this
  change lands first.

## Migration Plan

No compatibility is kept (AGENTS.md). Land this change on `feature/template-runtime`, then update
#92 as listed above before its stage B. A module with deferred markup needs a runtime that knows
`environment-v4`; an older runtime refuses it by name.

## Open Questions

All four are decided with their recommendations (owner approval, 2026-12-04).

1. **Should text, or a choice of markup, written directly in a component use's content follow the
   place?** *Decided:* no (Decision 1c). Text is data the component computes with, and a
   choice deferred as a unit yields an unknown number of items, which breaks the one-element rule
   that keeps sequences, occurrence and defaults simple. Put the choice in a component or an element.
2. **Should a run be reused when the same formula is placed or read again in an environment whose
   reads are unchanged?** *Decided:* not in this change. Handlers made by a run have identity,
   and #92 gives per-hole reuse anyway.
3. **Should state be able to hold a formula**, so markup a component keeps in state follows a later
   place? *Decided:* no; state is data, and #92 forces handler results already.
4. **Should external components be able to opt in to running formulas host-side?** *Decided:*
   no; a host cannot run NX code. Record it in `specs/future.md`.
