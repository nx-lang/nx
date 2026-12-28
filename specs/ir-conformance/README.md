# NX IR conformance corpus

NX programs with the images the compiler emits for them, the explained text of each image, the
values a runtime evaluates them to, and what a runtime renders and emits when a host drives their
component lifecycles. The emitter's tests pin the images byte for byte and keep the text in step;
the TypeScript runtime's tests and the Rust runtime's tests each evaluate them, dispatch them, and
refuse every truncation of them and every cell overwrite of the small ones; another runtime starts
here. Together the programs cover every node, type,
constant and declaration kind of the schema, every binary operator and intrinsic, a program
spanning two images (one template of which places a component of the other with an alias prop
linking confirms), derived declarations, a snippet compiled against an implicitly imported
catalog, a document that is a single trailing element, components that bind action handlers,
`held-records`, a component that holds records it built in its state and renders one, whose origins
must survive every dispatch and which takes a record from the host in an action (the program
also holds function values in state, which the runtimes' own tests pass back), two
programs that import the standard library `@nx/agent` and emit its image beside their own (the
library's worked example, and tool functions that take a host context by its subtype or its base),
a program that declares a function type, passes functions as values and calls them by name, one
that declares function reference types (`<function ... />: R`), binds functions of unlike
signatures to them and passes, returns and compares such values, and
one whose calls leave parameters out for the function to fill, including a default that reads a
value private to the called function's module, `evaluation-cost`, which has one entrypoint per
rule of the evaluation cost model: what is evaluated, placed and concatenated, and what is checked
against a type, compared and written for the host, `host-values`, whose entrypoints are
evaluated with arguments: the values a host passes, which no entrypoint without arguments can
supply, with the input size of each, and `argument-diagnostics`, whose cases are calls every
runtime fails alike, each with the code of its diagnostic and the argument it names.

`with-expressions` patches records and update records with `with`: field lists, paths through fields
(one of them through a record its module does not import), chains, operands and `??`, beside the
`apply` program it means. `environment-formulas` holds overrides that read the environment, which
are formulas computed where the value is read: bundles in `provide` blocks, inline, named and passed
as an argument, a `with` step after a bundle, an override read under a nearer one, captured locals,
and a descriptor whose `$env` carries a formula. `environment-inline-provide` holds a main-module
`provide env with { … }` whose entries are computed only by reads of the values they set, and
bundles passed as component props: a default one read twice in the body, once in a section set to
dark mode, and one the host passes. `environment-values-at-read` reads top-level values that read
the environment (one in another module, one through another value, a record) under overrides, and
names one in an override. `environment-reuse` pins the derived results one call reuses: a default
and a top-level value read twice, a top-level value under a new override of what it reads, a
default under a new override of a value it read, of a value it did not read and of a value it read
to the value it had, a default that read a value only on a branch it did not take, a field override
applied to a reused default, an entry-module bundle that reads a value it sets read for both
values, a formula read twice and again under a new override of what it reads, and a default reused
at a call depth where evaluating it fails, with the case that evaluates it there, and `toned`, an
element with a hole for each of two defaults, which a session's scripts drive to pin what a kept
default costs when a root value it read changes. Each result is
what evaluating every source afresh gives, and each count shows what was evaluated once.
`environment-handlers` dispatches a `Page` whose handlers read the environment where they are
written: inside a `provide` block, on an element with `env.` attributes, through a function call,
under two formulas, in content a `Box` places inside an override of its own (which the handler does
not see), for a `Card` emit dispatched by the parent's token, and under a bundle with a formula
entry. One more handler reads nothing inside a provide, so it captures nothing and its count is what
it was before handlers captured overrides. `equalHandlers` and `unequalHandlers` compare two handlers
of one node made under equal and under different overrides.
`positional-records` writes records and cases by position, by name and without one: in lists, branches and
loops, inside one another, through implicit cases, with fields left out, and in state and handlers.
`property-spreads` writes a property, a spread of an optional record and one of an update record that set
the same ones, in every order, on an external and an authored component, a record, a union case, an
update record and an element with no declaration, for updates that hold nothing, one field, cleared
fields and all of them. It also has operands in braces and from the environment in each kind of fragment,
one of which would fail if it were evaluated where its fragment is off, optional records that are fields
of another, and `props` under a state field and a loop variable that have a prop's name.
`spread-sessions` changes the records that its elements spread, so that a session's scripts pin that a
spread gives back what it no longer sets, an element among them, and that the counters beside it keep
their state. It is a program of its own because generated code has no handlers.
`template-tags` calls functions held in fields, in the environment and in optional props by tags such as
`<theme.button />`, with an override in a scene, `...props` and body content.
`rows` and `rows-function` are the rows page a session is driven over: a table of rows that a
host creates, appends to and clears, with a selection. In `rows` each row is an authored component,
`RowView`, which takes the selection as a prop and emits a pick, and the page also updates every
tenth row and swaps two; in `rows-function` `RowView` is a function the loop body calls, which
returns a `tr`.

`session-updates` holds bodies whose output changes shape when a session's host taps a handler or
sets a root input: a branch that switches and drops what it held (`Toggle`), rows added, dropped
and moved by the key of their type, by `key i` and as two items each (`Listing`), an override
computed from state (`Themed`), records that hold a component, written inline and built from
values (`Tabs`), an emit a parent binds (`Tally`), intrinsic content between static children
(`Mixed`), a root function with arguments (`sized`), and one whose default reads the environment
(`localized`). Its session scripts and the session stress test drive it.

`session-audit` holds the programs of the `nx-api` session tests that no other program holds, so
that a render-once record or a session script pins each for every runtime. Its function roots
render once: markup that reads its place however it was written, records and lists that hold
markup, `apply` and `diff` over deferred markup, equality and patterns over markup, a host
descriptor, and one root for each rule of what fuel counts. Its components are driven by scripts:
keyed rows that are appended to, swapped, rotated, reversed and given a repeated key (`Rows`,
`PairRows`), markup and handlers placed under overrides computed from state (`PlacedPage`,
`Written`, `Carded`, `Saving`, `Called`, `Readers`), top-level values that hold markup or a
handler and are kept across flushes (`Badges`, `KeptPlain`, `Kept`, `Both`, `Bodies`, `Cards`,
`Owner`), handlers a default makes (`Defaulted`, `FromEnvironment`), props that run hole by hole
(`Props`), records built from values and written inline (`Records`), roots whose defaults read
the environment (`greeted`, `Root`), a body that is an `if` (`Gated`), handlers under
elements, components, branches and loops below an override that follows state (`Shapes`), state
that a tap nests one level deeper, a record with a scalar field at every level, whose script
(`Linked.nesting`, with `maxStackBytes` raised so that the stack is not what ends it) taps until
`maxValueNesting` refuses the tap, and twenty branches that read one state field, visited by a
flush before a branch that fails with a repeated key (`Owed`): its `fuel-<n>` scripts pin, each
side of both edges, the `maxFuel` under which the flush fails for the fuel those branches' runs
cost and the one from which it reaches the repeated key.
`openspec/changes/archive/2026-12-11-add-typescript-session/session-test-audit.md` maps each test to what covers it.

`hot-reload` and `hot-reload.v2` are one program before and after an edit, for a session's reload:
each root holds one kind of edit. A label changes beside a counter (`Labeled`); a state field is
added (`Forms`); a stateless component gains state (`Wizards`); a field is removed, renamed and
retyped, the fields are reordered, and a record, an alias, a record derived of an abstract one and
the record of an `object` field change under an unchanged declaration (`Fields`); a parent changes
above unchanged children (`Shells`); a component is renamed (`Renames`), wrapped in an element
(`Wrapped`), given an unkeyed sibling before it (`Inserted`); keyed rows move (`Keyed`), also
nested in keyed rows (`Grid`); a pending input removes an instance (`Gate`); a list holds stateful
realized rows (`Listed`); and a new program fails to render (`Broken`) or refuses the root's
argument (`Sized`), an old program whose pending input fails (`Fixed`), and state of a type that
names itself, which grows as deep as a test needs (`Nested`). Their session scripts and the
runtime's reload tests drive them.

`leaf-listed-body` holds a leaf whose one item is replaced by `Items`, a placement whose body is a
`for` block, with one row and with two: the content comes in as a prop, so the hole is a leaf, beside
a static sibling (`Picked`), as an element's only child and among an external component's children,
with an `if` block beside a static sibling for contrast (`Shapes`). Its session scripts drive it.

`lean-live-tree-cases` holds the cases the fold of stateless placements is most exposed in (one
root each, see `specs/value-stream/README.md`): chains of levels in keyed rows, deferral within a
slot, failures inside a level, one declaration folded in two namespaces and at several places, a
leaf in a list sink whose item changes kind, descriptors in data, and chains that
`lean-live-tree-cases.v2` splits and joins by giving a middle level state and taking a stateful
end's away. Their session scripts drive them.

`environment-placed-content` holds markup that reads the environment where its place is not known
where it is written, so it is a markup formula run where its value is placed: passed as an argument,
returned by a function, held by a top-level value, in a record field and in a list, each placed
under a `provide` around an external `Panel`; markup that reads forwarded markup; a wrapper that
maps its children before handing them on; data (a string) computed where it is written; a run that
builds an `Icon` inside a `p` and stamps it; markup placed twice and never placed; an equality that
runs the markup where the comparison is; a choice written in an argument, evaluated where it is
written, beside the same choice inside `Logo`, which follows the place; and an authored `Box` whose
content stays a `$content` formula in the result, since a result does not render authored
components; markup in an override's value, whose `$env` entry holds the formula for the child
that reads it; and a `Card` whose content is typed `Heading`, which refuses `Box`'s formula when a
host enters it there and the formula first runs. `environment-placed-handlers` dispatches a `Page` whose placed markup holds a handler,
which reads the environment where it was written while the markup reads its place, and a handler
that writes markup to state, which is settled in the handler's environment. Its `Framed` writes
a button with a handler under one provide and gives it to a `Box` that places it under another,
for the session test that the handler keeps the override it was written under.
`templates` holds constructions whose templates are easy to get wrong: element and record content
with `{}` items, which yield no item and so are items holes, one item on a many-valued content
field, literals that normalization would change, and numbers at `float32` fields and in a `float32`
content list, which are static entries a consumer reads rounded to the nearest `float32`. Its
element entrypoints are cases, so generated JavaScript does not run them: it keeps a `{}` content item of an element as an item
(`[true, [], 3]` where both IR runtimes give `[true, 3]`), a codegen difference outside the IR.
`keys` iterates keyed items, so its `for` and `forRange` nodes carry the trailing key operand behind
`keys-v1`: a record keyed by one field and one keyed by two, records that inherit their key from a
base in the same module and from a base in `shared/model.nx`, a union that extends a keyed abstract
record, written keys of one item and of two that override the type's, a key that reads the index, a
range with a key, a loop over an optional keyed item, a keyed loop in a component's element content
(the templates section's `items` hole), a key field whose type is a record, a record with no key,
whose loop carries none, and, in `capturedByKey`, two handlers whose only read of a local is a
loop's key. No runtime evaluates a key yet, so every other value and count is what the same loop
gives without one. The key is still a child for every walk but evaluation, so each handler captures
the local its key reads, and two made with different values of it are not equal: `capturedByKey` is
`false`. Its keyed records carry their key fields behind `record-keys-v1`: a key of one field and
of two, a key whose written order is not the fields' order (`Tenant`), inherited keys, which a
record carries in its base's order, and a record with no key, which carries no list.
`shared/model.nx` iterates nothing, so it lists `record-keys-v1` and not `keys-v1`.
`color-library` reads every named color of `@nx/color`, each a construction whose channels are
`float32` literals, and calls most of the library's conversions and adjustments, so the template
expander reaches every template of its `color.nx`. Its entrypoints are cases, like its first.
`environment-cycle` holds a case that fails with `nx-ir-environment-cycle`
through a function the static check cannot follow; it is kept apart because generated JavaScript
refuses a call of a function-typed value, and would skip the other program's entrypoints with it.

Two programs are of the size a host runs, where the others are as small as what they cover allows.
`large-catalog` is a library of 45 external components, 11 of them abstract bases three levels
deep, with 37 types and 399 properties, and a screen compiled against it as an implicit import: 61
elements in its source, 92 once its loops have run. Its catalog is written by `large-catalog/generate-catalog.mjs`, which takes no
input and writes the same bytes every time; change the script's tables, not `catalog.nx`, which
the TypeScript runtime's tests hold to the script's output.
`question-flow` is a library of 31 question kinds in three modules, a flow as data, and a flow as
a component with state whose lifecycle answers one question per batch, 30 in all; six of its steps
are shown only for some earlier answers. They are what `runtime/typescript/bench` times, and they
are held to their recorded results, counts and input sizes as every program is.

Overwriting a cell of an image links and runs its whole program again, so that sweep grows with
the square of a program's size. A program with an image above 20,480 bytes is left out of it, and
the test names the programs it leaves out: the two large ones, `session-updates`, `session-audit`, `realized-items`,
`hot-reload` and `hot-reload.v2`, and the three that emit
`@nx/color`'s `color.nx` image, and in the design programs also `@nx/design`'s `tokens.nx` and
`palette.nx`, which are above the limit (`color-library`, `design-tokens` and
`design-tokens-theme`). Another program that grows past the limit fails the test until it is added
to that list or made smaller. Every image of every program is still cut at every four-byte
boundary.

Each program is a directory:

| Path | What it holds |
| --- | --- |
| `*.nx` | The workspace's modules; a module's identity is its path within the directory. |
| `program.json` | The entry, the implicit imports, the version each module is built with, which modules to emit, the entrypoints to evaluate, each with the arguments to pass it if it is a case and whether the case is one that fails, and the lifecycles to drive. |
| `expected/<identity>.nxir` | The module's image with its debug section. `/` in an identity is written `__`. |
| `expected/<identity>.stripped.nxir` | The same image without the debug section. |
| `expected/<identity>.nxir.txt`, `.stripped.nxir.txt` | Each image as `nxlang ir explain` renders it, so a review reads text and a diff names what changed. The emitter's tests fail when a text is not the explanation of its image. |
| `expected/results.json` | The canonical value of each entrypoint, keyed `identity::function`, as the Rust IR runtime evaluates it; of each case, keyed `identity::function#case`, as the Rust IR runtime evaluates it; and each lifecycle's record, keyed `identity::Component`. |
| `expected/diagnostics.json` | For each case marked as one that fails, keyed as `results.json` keys a case, the `code` of the diagnostic the call fails with and the `argument` it names, as the Rust IR runtime reports them; `argument` is left out when the diagnostic names none. A program with no such case has no such file. |
| `expected/operations.json` | What each evaluation costs in operations, as `docs/nx-ir-format.md` (*Evaluation cost*) defines them, and, for a program that asks, where smaller budgets stop it and how large the input of each case and lifecycle step is. |
| `expected/origins.json` | What the origins report gives for each evaluation from the images with their debug sections, as `docs/nx-ir-format.md` (*Where records came from*) defines it, as the Rust IR runtime reports it. |

An entrypoint names a module and a function. It may also name `arguments`, a list of canonical
values to pass by position, written as a host that read them from JSON holds them, together with
`case`, a name: the two go together, and an entrypoint with one and not the other fails the tests.
Such an entrypoint is a *case*. One function may have several cases, and a case's result, count,
failures and input size are kept under `identity::function#case`; an entrypoint that is not a case
keeps the key `identity::function`. The interpreter's source evaluation takes no arguments, so a
case's expected result is recorded from the Rust IR runtime, as the operation counts are, and
checked in the TypeScript runtime: that comparison is what a case is for. A case uses only
arguments that every runtime treats alike, spelled alike: each accepts them and gives one result,
or, for a case marked as one that fails, each fails the call with one diagnostic. So a `null`
inside a value at `object`, which the two runtimes return differently, is not in the corpus.

A case with `"fails": true` is one every runtime fails; `fails` is a boolean, leaving it out is
`false`, and only a case may set it to `true`. Such a case has no entry in `results.json` and none
in `operations.json`, which say what a call that succeeds gives and costs; `diagnostics.json`
holds the code of its diagnostic and the argument the diagnostic names, the parameter whose value
the failure is in, or no `argument` when the failure is not in a value the host passed. Each
runtime evaluates the case from both images and must fail with that code and name that argument,
or none. A case fails only where its program says so: one that fails without the mark, and one
with the mark that succeeds, fail the emitter's tests, regeneration included, so a result never
turns into a recorded failure unasked. `argument-diagnostics` holds these cases: a value of the
wrong type, a wrong field three levels down, a missing required argument and a `Function` record
that names no function, each with its argument; and, each with none, a record whose field default
divides by zero, a division by zero in the body, and two defaults that fail with
`nx-ir-arguments`, a code a failure in an argument also has: a record's field default, and the
default of a parameter the call leaves out. Those two are what hold a runtime to telling a
default's failure from an argument's by where it was raised and not by its code.

A lifecycle names the module and component to initialize, optional `props`, and `batches`: an
ordered list of dispatch batches, each a list of entries written as a host would send them, either
an action record the component emits or an `ActionHandlerInvocation` naming a handler by its
`token`. Tokens are literal (`h1-1`): the runtime assigns them deterministically, generation
first and then position in a walk that visits lists in order and record fields by name, and a
runtime is checked against the very same strings. The record holds `initial`, the rendered output
of initialization, and one entry per batch with its `rendered` output and its ordered `effects`.
State is asserted by lifecycle scenario tests; the corpus records rendered output and effects,
which expose its transitions.

`operations.json` holds `counts`, keyed as `results.json` is: an entrypoint's count, or a
lifecycle's `{ "initial", "batches" }`, the count of initialization and of each batch in order, a
batch's count covering every handler it runs and the render after it. A program whose
`program.json` sets `recordFailures` also gets `failures`: for each entrypoint, the budgets half its
count and one less than its count, each with the `declaration` and, from the image with its debug
section, the `source` span of the diagnostic that budget produces. A failure with no `source` is a
charge that belongs to no node: a check against a type, or a result written for the host. The counts come from the Rust
runtime, read from its usage report in one evaluation each. A runtime that offers a budget checks
every count `n` by evaluating under a budget of `n`, which must give the recorded result, and of
`n - 1`, which must fail with `nx-ir-resource-limit` naming `maxOperations`, which is what says
that the recorded number is the least that works; it checks that its own usage report gives `n`;
and it checks every failure by evaluating the debug image under its budget, which must stop at the
recorded declaration and span. Equal counts show that two runtimes charge the same total; the
failures show that they charge in the same order. A diagnostic for a limit names no argument,
wherever the limit is reached, and each of these checks requires that too: the `fifty` case of
`argument-diagnostics` has a recorded budget that runs out while its argument is checked.

`origins.json` is keyed as `results.json` is: an entrypoint's entries, or a lifecycle's
`{ "initial", "batches" }`, the entries of initialization and of each batch in order. Each entry
is the record's JSON pointer within the value, the module identity and the start and end byte
offsets of the node that constructed it, one entry to a line so that a diff names the record that
moved. The entries come from the Rust runtime, read from its origins report over the images with
their debug sections, and are what makes the two runtimes' reports comparable: each runtime
evaluates every entrypoint and lifecycle with a report and without one, and must give the same
value and the same operation count both ways, the recorded entries from the debug images, no entries from the stripped ones, and
an empty report for a case that fails.

A program whose `program.json` sets `recordInputSizes` also gets `inputSizes`, keyed as `counts`
is: the input size of each case, as `docs/nx-ir-format.md` (*Input size*) defines it, and a
lifecycle's `{ "initial", "batches" }`, the input size of its initialization, which is its props,
and of each batch. A runtime that offers an input limit checks every size `n` as it checks a
count: under a limit of `n` the call must proceed and give the recorded result, and under `n - 1`
it must fail with `nx-ir-resource-limit` naming `maxInputSize` and no argument; and its usage
report must give `n`. Only `host-values` records them. The kinds of input the corpus cannot express, arguments by
name, content, a state passed in and a state patch, are checked in each runtime's own tests against
the sizes the format document works out.

`manifest.json` at the root lists the programs and which kinds each covers; the emitter's tests
fail when a kind is covered by none.

Generated JavaScript is the third engine held to `results.json`: the emitter's tests generate each
program as JavaScript and run every entrypoint of its entry module, whose value must equal the
recorded one. A case is not run there: its result comes from one IR runtime and is checked in the
other. A program executable source codegen refuses (a match on patterns other than union cases, a
call of a function-typed value, an action handler) is skipped, and so is an entrypoint that reaches
such a construct at run time. No other entrypoint is skipped. A top-level value that reads the
environment is a function there, computed at each read, so `environment-values-at-read` agrees in
all three engines, and `design-tokens-theme`'s
`darkAccent`, which reads the main module's bundle under a local mode, agrees because a bundle entry
that reads the environment is a formula computed at each read, even in a bundle generated code
evaluates when it loads. A formula in generated JavaScript is a closure holding its `module` and
`locals`, so it is compared with a recorded formula by those, not by `node` or `fingerprint`. A
function value in generated JavaScript is the JavaScript function, which knows its name and not its
module, so a recorded `Function` record is compared with it by name. `occurrences` and
`occurrence-lifting` avoid all of them so that the occurrence rules are checked in all three
engines, which is why the `{}` pattern has a program of
its own, `occurrence-patterns`. `constraints` holds value constraints' checks that pass and fail at
inclusive and exclusive ends, `NaN`, a host value outside its interval, nested fields, sequences and
interval patterns, with their operation counts; its interval match arms keep it out of generated
JavaScript, whose checks the emitter's own tests cover.
`unit-literals` writes numbers with units: cases of a union, one of which its module cannot name,
scaled and `float32` numbers, a range, defaults, branches, a loop and operators. No image holds a
suffix, so what it pins is that every reader sees the plain numbers and cases.
`implicit-cases` writes plain values where a union with an implicit case is expected: literals,
computed values, branches, items one by one and from a sequence, a value that may be empty,
defaults and environment values. An image holds the case as if it had been written out.

The size budget lives here too: every image emitted without its debug and templates sections is at
most six times the UTF-8 length of its module's compiler input: source plus canonical typed runtime-function descriptors when present. Math counts its descriptors alongside its source constants; it is not exempt from the size budget. The templates section, which describes the node table's
constructions, has no bound yet: it grows the stripped corpus by more than a quarter (455,368 to
583,384 bytes), and a library module of one-node constructions, such as `@nx/color`'s `color.nx`,
by two-thirds of the rest of its image (26,740 to 44,648 bytes). The images are marked binary in
`.gitattributes`;
read one with `nxlang ir explain`, or read its `.txt` sibling.

To regenerate the expected files after an intended change to the emitter or a program:

```bash
NX_UPDATE_CORPUS=1 cargo test -p nx-api --test codegen_parity ir_corpus
```

then review the diff of the `.txt` files before committing it. A count that changed shows in the
diff of `operations.json` as a number beside its entrypoint, and an origin that moved shows in the
diff of `origins.json` as a span beside its record's pointer.

## Generated cases

The corpus pins the host values it names. The cost model's claim, that a step which is not charged
does not grow with the size of a value, is also checked against host values nobody chose:
`crates/nx-codegen/tests/cost/` holds a library of probes, one small NX function or component for
each operation a runtime performs on a host value, and a seeded generator of values biased toward
the shapes that have broken the claim before (wide objects, long names, long and non-ASCII
strings, nested and empty lists, `null`s, lengths just under and over 64 code units, and the names
a runtime gives a meaning to). Every generated case is run in both runtimes at two scales, the
second with its value eight times the size and its step repeated eight times as often, and:

- both runtimes must give the same result, operation count, input size and failures under smaller
  budgets, and name the same argument, or none, in every diagnostic
  (`cargo test -p nx-codegen --test cost_differential`);
- the bytes the Rust runtime allocates must stay within a multiple of the count and at most double
  for each unit between the scales (`cargo test -p nx-codegen --test cost_allocation`);
- a case whose time grows more than twice as fast as its count is reported, in a nightly run
  (`cargo test --release -p nx-codegen --test cost_differential -- --ignored --nocapture time_report`).

A failure names its seed and its case and prints the command that reproduces it, of the form
`NX_COST_SEED=<seed> NX_COST_CASES=<count> cargo test -p nx-codegen --test cost_differential the_runtimes_agree`.
A step the tests find is listed as a known finding in `tests/cost/mod.rs` with a concrete case
until a change to the cost model fixes it, and an entry whose case stops reproducing fails the
run. `docs/nx-ir-format.md`, under *Validation against generated host values*, has the details.

Float64 joins selecting an integer arm may retain the IR integer carrier (`1`, formerly `1.0`
in HIR-generated results). Conversion and occurrence-lifting goldens document this spelling-only
difference; see `docs/hir-interpreter-retirement.md`.
