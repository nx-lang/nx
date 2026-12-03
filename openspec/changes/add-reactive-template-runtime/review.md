# Review: add-reactive-template-runtime

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/reactive-runtime/spec.md`,
`specs/change-stream/spec.md`, `specs/component-instance-tree/spec.md`, `specs/ir-templates/spec.md`,
`specs/nx-ir-format/spec.md`, `specs/reactivity/spec.md`, `specs/rust-ir-runtime/spec.md`,
`specs/sdk-wasm/spec.md`  
**Reviewed code:** spec-only review (no implementation exists). Claims were checked against
`crates/nx-ir-runtime` (`lib.rs`, `eval.rs`, `tree.rs`, `component.rs`, `module.rs`, `prelude.nxir`),
`crates/nx-change-stream` (`Cargo.toml`, `producer.rs`, `mirror.rs`), `crates/nx-codegen/src/ir_templates.rs`,
`crates/nx-ffi`, `bindings/wasm/native`, `scripts/runtime-crates.mjs`, `scripts/verify-crates.mjs`,
`.github/workflows/thorough.yml`, `specs/ir-conformance/*/program.json`, and the main specs
`change-stream`, `component-instance-tree`, `component-action-handlers`, `environment-values`,
`ir-templates`, `nx-ir-format`, `package-release-automation`, `reactivity`, `rust-crate-layering`,
`rust-ir-runtime` and `sdk-wasm`.  
**Validation:** `OPENSPEC_TELEMETRY=0 openspec validate add-reactive-template-runtime --strict` passes.
Every MODIFIED/REMOVED requirement name matches the main spec, and the MODIFIED bodies differ from
the main text only where the change intends. A trial `openspec archive` in a scratch copy fails,
though (RF2).

Confidence: **High** = checked against code, main specs or a command; **Medium** = follows from
reading the artifacts, not confirmed by running anything; **Low** = a judgment call.

## Findings

### 🔴 Open - RF1 The runtime would depend on an unpublishable crate, and stage A would break crate packaging
- **Severity:** High
- **Confidence:** High
- **Location:** design.md Decision 1; specs/rust-ir-runtime "The Rust IR runtime does not depend on
  the NX compiler"; tasks.md 8.4 (stage B), 10.4 (stage C); no `package-release-automation` delta
- **Evidence:** `crates/nx-change-stream/Cargo.toml:14` is `publish = false`. `nx-ir-runtime` is
  published: `scripts/runtime-crates.mjs:15` lists `["nx-value", "nx-ir", "nx-ir-runtime"]`, and
  `internalDependencies` pins only those. The main spec `package-release-automation` ("Rust runtime
  crates ship on the package release track") requires exactly these three crates "and no other
  crate", and requires packaging to fail when one of them "depend[s] on a crate that is not
  published". The first task that adds the `nx-change-stream` dependency is in stage A: 3.8 writes
  the first batch with the change-stream encoder. From then on, PR packaging and
  `verify-crates.mjs` fail. But the script update is task 8.4 (stage B), and the wasm-target CI
  message in `.github/workflows/build.yml:260` is task 10.4 (stage C). That breaks Decision 22's
  "each leaves the workspace green".
- **Recommendation:** Add a MODIFIED delta for `package-release-automation` ("Rust runtime crates ship
  on the package release track") that names four crates, `nx-change-stream` included. Add a stage A
  task to make `nx-change-stream` publishable: remove `publish = false`, add it to `runtimeCrates`
  and `internalDependencies` in dependency order, update the release/publish workflows and the CI
  error text, and check that its path-only dev-dependencies (`nx-program`, `nx-codegen`) are stripped
  when it is packaged. Move the `verify-crates.mjs` change from 8.4 into that task. The alternative
  is to keep the session out of the published crate, which would contradict Decision 1.

### 🔴 Open - RF2 Archiving fails because `component-instance-tree` is left with no requirements
- **Severity:** High
- **Confidence:** High
- **Location:** specs/component-instance-tree/spec.md (removes all 18 requirements); proposal.md
  "Modified Capabilities"
- **Evidence:** In a scratch copy of `openspec/`, `openspec archive add-reactive-template-runtime --yes`
  stops with `Validation errors in rebuilt spec for component-instance-tree (will not write changes):
  ✗ Spec must have at least one requirement … Aborted. No files were changed.` With that delta
  removed, the archive applies every other delta cleanly. OpenSpec cannot retire a capability by
  removing all of its requirements.
- **Recommendation:** Delete the `component-instance-tree` delta. Add a task that removes
  `openspec/specs/component-instance-tree/` when the change is archived, and say so in the proposal
  under "Modified Capabilities", where it is currently "every requirement is removed". The Reasons
  and Migrations currently in the delta can move into the proposal or design so they are kept. If a
  tombstone spec is preferred instead, keep one requirement ("The instance tree is retired; hosts use
  `reactive-runtime`") and remove the other 17.

### 🔴 Open - RF3 "No `NxValue` on the reactive path" conflicts with reusing the reference producer's data code
- **Severity:** High
- **Confidence:** High
- **Location:** specs/reactive-runtime "The reactive path addresses fields by index"
  (spec.md:766-778) vs "A session's batches are valid…" (spec.md:546-548: data "as the reference
  producer does it"); design.md Decision 12 ("The session reuses that code"), Risks ("The reference
  producer becomes the data path's diff"); tasks.md 3.8 ("the data path through the reference
  producer's code")
- **Evidence:** The reference producer works entirely on `NxValue`. Its methods are
  `ReferenceProducer::update(&mut self, value: &NxValue)` (`producer.rs:287`) and `type_value(&NxValue…)`
  (`producer.rs:333`), and record fields come from `properties: &BTreeMap<String, NxValue>`
  (`producer.rs:392,463,488`). `diff_values` takes `&NxValue` (`producer.rs:1316`). Reusing that code
  means converting the runtime `Value` to `NxValue` and building name-keyed `BTreeMap`s. The same
  spec forbids exactly that, and the "flush builds no name-keyed map" scenario expects both
  counters to be `0`. A row whose hole value is an inline `RowData` record hits this on every flush.
- **Recommendation:** Decide which rule wins and write it down. (a) Specify a data encoder and diff
  over the runtime's `Value` with per-type field-index tables. Share only the *rule* and the wire
  encoder with the reference producer, and keep the reference producer as the test oracle only.
  Change Decision 12, Risks and task 3.8 to match. Or (b) allow `NxValue` for data and narrow the
  zero-conversion scenario to stream nodes. Option (a) matches the stated goal (Decision 16).

### 🔴 Open - RF4 The test model cannot reproduce the session's component identity, so model parity is underspecified
- **Severity:** High
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "The session is validated against ordinary evaluation"
  (spec.md:780-800); design.md Decision 20; tasks.md 3.10, 8.2, 8.3
- **Evidence:** The model "evaluate[s] the root through the value-evaluation APIs" and "replace[s] every
  authored component by what the bare component lifecycle renders for its props, the state the model
  holds for it". To hold state across steps, the model has to decide which descriptor in the new
  output is the same instance as one in the old output. The session decides this by block structure:
  - a keyed row keeps its state across a reorder;
  - `if a { <Counter/> } else { <Counter/> }` drops state when the branch changes, even though the
    output position is the same;
  - a leaf keeps an instance only for "the same template … in the same creating scope".

  None of that structure survives in an evaluated value, which is a flat list of descriptors. The
  stress test is required to mix "keyed and positional `for`, branches that come and go". Without a
  stated identity rule, the model either cannot express these cases or will disagree with the
  session on state retention, which is exactly what the parity check compares. The old tree tests
  avoided this because the host chose the keys.
- **Recommendation:** Specify the model's identity rule. For example, the model walks the IR's block
  structure: it evaluates block nodes itself, keys rows by the key operand, and identifies a place
  by its path of block positions and selected branch or arm. It uses the value-evaluation APIs only
  for leaves and holes. Alternatively, restrict the corpus and stress programs to shapes where
  output position equals session identity, and say which shapes those are. Add a model test that
  shows a branch switch drops state and a keyed reorder keeps it.

### 🔴 Open - RF5 A dispatch of a token the session never sent is "refused" here but "stale" in `change-stream`
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "A component's boundary carries only values…" (spec.md:838-839:
  "SHALL refuse a dispatch whose token it did not send"); main spec change-stream "Hosts send
  actions back in dispatch batches" ("A dispatch naming a token the producer no longer holds SHALL be
  ignored and reported … as stale")
- **Evidence:** A token that was never sent is also a token the producer does not hold. Under
  `change-stream` the dispatch is skipped and reported as stale, and the rest of the batch still
  applies. "Refuse" normally means rejecting the whole batch, as the change-stream spec uses the word
  for a dispatch batch whose value is malformed. The two engines would diverge on batches that mix
  valid and unknown tokens.
- **Recommendation:** Pick one outcome and state it in both specs. Stale is the simpler choice,
  because the session cannot tell a forged token from a retired one after a reset (tokens restart at
  `0`). If refusal is wanted, add it to the change-stream delta as a refused dispatch golden, with
  its kind.

### 🔴 Open - RF6 A failed-flush rollback does not say what happens to dispatch sequence numbers and effects already returned
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "A failed call changes nothing" (spec.md:649-657); design.md
  Decision 10; tasks.md 5.4
- **Evidence:** A failed flush restores "the stream tables … and the source cells, so that every input
  since that flush is discarded". The dispatches since then have already advanced the producer's
  expected dispatch sequence (`change-stream`: sequence numbers are counted per direction). The host
  has also already advanced its own counter. If "stream tables" includes that counter, the next
  dispatch is refused for a sequence mismatch. Separately, those `dispatch` calls already returned
  host effects (for example `DoSearch`), which the host may have executed. After the rollback, the
  state shows no trace of the action that produced them. The spec does not say whether either case
  is intended.
- **Recommendation:** State that the inbound dispatch sequence and epoch are never rolled back. State
  that effects returned by discarded dispatches are not undone, and that the failure reports which
  dispatches were discarded (by sequence, not only "by count"). Add a scenario: dispatch, then a
  failed flush, then a next dispatch batch with the next sequence is accepted.

### 🔴 Open - RF7 `render_once` "keeps nothing" but must make the same meter counts as `start`
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime spec.md:5-12 and the scenario "Evaluate once is measurable"
  (spec.md:758-760); "The session keeps derived results across flushes" (spec.md:611-613); reactivity
  delta "A runtime reuses derived results within one call" ("in a session one run of one computation
  SHALL count as one call")
- **Evidence:** During `start`, the session keeps top-level values, defaults and provides, and "offer[s]
  them to every computation". So a default that 1,000 holes read is one `derived run`. If
  `render_once` truly keeps nothing, and reuse is per call (one run of one computation), the same
  default is evaluated per hole. `derived run` and fuel counts then differ, and the required report
  equality fails.
- **Recommendation:** Say that `render_once` keeps derived results for the duration of the call, by
  the session's rule, and drops them at the end. Make "keeps nothing" refer to what survives the
  call. Do the same for fuel.

### 🔴 Open - RF8 Which list ops a block writes is underspecified for byte parity
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A session's batches are valid…" (spec.md:542-558), "A for block
  keeps its rows…" (spec.md:228-247), "`if`, `for`, `provide` and sequences…" (spec.md:189-197)
- **Evidence:** The leaf rule is stated: one `LIST_SET` per replaced position, then one tail
  `LIST_SPLICE`. The following are not stated:
  - when an `if` block switches branches with old and new content of different lengths, whether it
    writes one splice, or `LIST_SET`s plus a splice (the scenario only says "splice the counter's
    output out");
  - when a leaf item that is *data* counts as "replaced" (`LIST_SET`) and when it is "diffed by
    position as the reference producer does" (`SET` on the data node's fields);
  - for a for block in a value hole ("written whole"), whether kept rows' existing nodes are placed
    again in the new list or created anew;
  - in which order a multi-item row's `LIST_MOVE`s are written;
  - whether a for block's `INSTANCE` ops for new rows come before its removes (the general rule
    "first create, then place") or between moves and inserts (step 3, "after the ops that create
    their nodes");
  - how a root position that holds several items changes, since list ops cannot target the root.

  Phase 4 must match bytes, so each of these needs one answer.
- **Recommendation:** Add a procedural rule for each of these cases. A simple choice: "a block whose
  content changes writes its creates, then one `LIST_SPLICE` replacing the old items with the new
  ones, except a for block (keyed rule) and a leaf (positional rule)". Back each case with a runtime
  golden.

### 🔴 Open - RF9 Meter sites are undefined for computations that are not IR holes
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "The engine is specialized at build time over one Meter"
  (spec.md:678-691)
- **Evidence:** A `hole run`'s site is "the hole", given as the template's index plus the hole's index.
  But several computations have no IR hole:
  - the root block or leaf of a component body, and of the root entrypoint's body (a body is a block
    position, not a hole of any template);
  - a nested `if`/`for` block inside a branch or row body;
  - a provide scope's override computations;
  - a row body's leaf.

  `iteration`'s site is likewise "the hole or function it is in", and is undefined for a `for` block
  directly in a component body. The site kinds (`template`, `hole`, `component`, `function`,
  `value`) have nothing for these. Metered goldens must match byte for byte across runtimes.
- **Recommendation:** Add a site kind for block positions, keyed by the IR node index of the block's
  node within its declaration (or by declaration and node). Say which site each computation kind
  uses. Add a metered scenario for a component body that is an `if`.

### 🔴 Open - RF10 How IR holes map to computations is undefined where several IR holes feed one stream hole
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "Every hole is a tracked computation…" (spec.md:143-155); main
  spec change-stream "Stream templates are derived from IR templates by a fixed rule"
- **Evidence:** The derivation turns an inline-record tnode that has holes, or a record of a type the
  schema does not hold, into *one* stream hole, "whose value is the whole record". That record's IR
  tnode can carry several IR value, spread and default holes. The mapping says each IR value hole is
  "one computation, at a block position when its tnode is a stream tnode", which does not cover a
  hole whose tnode is an inline record. This leaves open whether there is one computation per IR
  hole, with the stream hole re-encoded when any of them changes, or one computation for the whole
  record. The choice changes hole-run counts, fuel and op counts. The same question arises for "a
  field with several sources" (a spread plus a conditional default), which the derivation also turns
  into one stream hole.
- **Recommendation:** Add mapping rules for inline-record tnodes and for multi-source fields, for
  example: "the IR holes of an inline-record tnode inside a stream template are one computation that
  builds the record". Add a golden for each.

### 🔴 Open - RF11 The allocator scenario contradicts the chosen data structure and cannot be tested as written
- **Severity:** Medium
- **Confidence:** High
- **Location:** change-stream delta, scenario "Allocation does not scan the free ids" (spec.md:37-40);
  design.md Decision 13 ("a per-length min-heap, `O(log n)`"); tasks.md 6.1
- **Evidence:** The scenario requires that "each allocation SHALL take time that does not grow with
  the number of free runs". A min-heap costs `O(log r)`, which does grow with the number of free runs.
  A timing property like this cannot be checked reliably in a unit test anyway.
- **Recommendation:** Rephrase as "SHALL NOT examine each free run: an allocation is at most
  logarithmic in the free runs of its length". Test it with an operation counter, such as heap
  comparisons below a bound, rather than wall-clock time.

### 🔴 Open - RF12 A handler's environment between a dispatch and the next flush is ambiguous
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A dispatch runs each handler against its owner…" (spec.md:471-475)
- **Evidence:** A handler runs "in the environment its owner holds at that moment, with its captured
  overrides". Suppose dispatch 1 changes `Page`'s `label`, and in the same batch, or before any flush,
  a handler owned by a child reads `env.mode`, where `Page` has `provide env.mode={label}` above the
  child. The override cell is only recomputed at the next flush. So "at that moment" could mean the
  stale cell or a fresh evaluation. The same question applies after `set_environment` without a flush,
  and to formulas in captured overrides. Both runtimes must agree.
- **Recommendation:** State the rule explicitly. One rule: "a handler reads override cells and kept
  results as the last flush left them, and root values and state live". The other: "evaluates the
  place's overrides afresh, untracked". Add a scenario with two dispatches and no flush between
  them.

### 🔴 Open - RF13 Whether host inputs have an equality cutoff is inconsistent
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime spec.md:82-84 (a cell write of the same value does not change
  it), spec.md:391-392 ("A root value set by the host … SHALL take a new revision"), spec.md:618-619
- **Evidence:** State patches and argument cells use the equality cutoff. A root environment value
  that is set to the value it already holds still takes a new revision, so every reader is checked
  and possibly runs. That changes hole-run counts, fuel and the metered goldens. The spec does not say
  whether this is intended or whether `set_environment` compares values. `set_arguments` is also not
  stated explicitly.
- **Recommendation:** State the cutoff for every input. The likely intent is "a root value set to the
  same value as a host would see it written takes no revision". Add scenarios for an equal
  `set_environment` and an equal `set_arguments`, each followed by a flush that writes no batch.

### 🔴 Open - RF14 The session corpus "script" format is undefined, though phase 4 must reproduce its goldens byte for byte
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "The session is validated…" (spec.md:796-798); change-stream delta
  "runtime goldens: for each script of the session corpus"; tasks.md 3.11, 6.3, 9.2
- **Evidence:** Several things a second runtime needs to replay the goldens are unspecified:
  - where scripts live and what format they use;
  - how a script names the handler to tap (tokens are assigned at runtime);
  - how flushes are placed;
  - how existing corpus lifecycles map to scripts. Today they use string tokens such as `"h1-1"` in
    `specs/ir-conformance/handlers/program.json`, while the session uses u32 tokens.
- **Recommendation:** Add a requirement for the script format. It should cover the root, arguments and
  environment, and steps of `setArguments`, `setEnvironment`, `dispatch` and `flush`. Dispatch steps
  should name a handler by an id that does not depend on the runtime, such as "the k-th token in
  order of first appearance" or the node and field it was sent in. Define how each existing
  lifecycle converts to a script, and put the format in `specs/change-stream/README.md` and
  `docs/nx-change-stream.md`.

### 🔴 Open - RF15 The "rows page" program does not exist, and the scenarios assume two incompatible shapes
- **Severity:** Low
- **Confidence:** High
- **Location:** specs/reactive-runtime spec.md:157-162 (`RowView` as an authored component with a
  `selected` prop), spec.md:212-218 and design Decision 12 (`RowView(row, selected)` as a function),
  spec.md:752-756 (metered counts), spec.md:799-800; tasks.md 6.3, 9.3
- **Evidence:** No NX source for the rows page exists in the repository. `packages/web/scripts/bench-rows.mjs`
  drives the JS producer, and `hand/instance-rows.nxcs` is hand-built. The scenarios give exact hole
  counts and bytes for two different programs. Which one the golden pins decides whether a selection
  is 1,000 prop-hole runs or 1,000 leaf runs.
- **Recommendation:** Add a task to write the rows page as an NX corpus program at a named path, and
  choose one shape. Make the other scenario's program explicitly separate, or drop it.

### 🔴 Open - RF16 Keyed `for` requirements depend on an IR operand that no spec in this change defines
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A for block keeps its rows by key…" (spec.md:220-273); design.md
  Decision 6; tasks.md 7.x and 8.3 (the stress test must include "keyed … `for`")
- **Evidence:** The requirement reads "the `for` node's key … as the `add-type-keys` change defines
  them". The `for` and `forRange` layouts in `nx-ir-format` have no key operand, and this change does
  not add one. If `add-type-keys` is late, which the design explicitly allows, then archiving this
  change puts normative keyed requirements and scenarios into main specs (two moves for a swap,
  duplicate-key failure) that nothing can satisfy. Stage B's stress test also has to cover keyed
  rows.
- **Recommendation:** Make `add-type-keys` an explicit archive prerequisite in tasks.md. Alternatively,
  move the keyed text and scenarios into a follow-up delta, keep the positional rule here, and make
  keyed coverage in 8.3 conditional on the operand existing.

### 🔴 Open - RF17 The template extractor does not read image cells, so the "one resolver over image cells" plan needs more design
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/ir-templates "One helper says what a node constructs" (spec.md:284-293); design.md
  Decision 18; tasks.md 1.1-1.2
- **Evidence:** `crates/nx-codegen/src/ir_templates.rs:47-60` builds the section from an in-memory
  `NxIrArtifact` (`IrItem` lists). It resolves linked declarations through the compiler's
  `CodegenProgram`/`CodegenModule`, not through linked images. For the extractor to use a resolver
  over image cells, it would need encoded images of the module and of every linked module at compile
  time. The spec requires all six consumers to use it "over the image's cells".
- **Recommendation:** Either specify that codegen first encodes the module (and has the linked modules'
  images) before extraction, or define the resolver over a small trait that both image cells and the
  codegen model implement. Keep the rules in one place either way. Rewrite the scenario "A rule
  changed in one place changes every consumer" as a concrete test, for example one table-driven
  conformance test that runs each consumer over the same fixtures.

### 🔴 Open - RF18 One-pass pre-order relies on no fragment flowing upward, but whether state patches force fragments is ambiguous
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A construction that yields a node is a fragment…" (spec.md:107-110),
  "A flush runs each stale computation once…" (spec.md:522-524); design.md Decision 3 (lines 110-111)
- **Evidence:** Forcing covers "writing it into a dispatch result or a host effect". It is not explicit
  that a `State.Update` patch, or an emitted action's field, is a "dispatch result". Design Decision 3
  even describes a fragment that "outlives its builder … through an action that carries an element
  to a parent", that is, an unforced fragment that still references its creating row's live scope.
  If such a fragment is stored in a parent's state and placed before that row in pre-order, then a
  row-cell write later in the same flush leaves it stale. That breaks "Every cell a computation can
  write SHALL belong to content below it, so one pass SHALL be enough".
- **Recommendation:** Say that every value written to a state cell or carried in an action is forced
  deeply. Remove or reword the Decision 3 example, and keep "frozen scope" only for cases that cannot
  violate pre-order, or prove that none exist. Add a scenario: a row emits an element to its parent,
  the parent stores it in state and places it above the list, and the row's item then changes.

### 🔴 Open - RF19 The native stack budget is applied per computation, while instantiation nests computations
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "Guards are always on" (spec.md:709-712) and the scenario "A function
  that renders itself through fragments…" (spec.md:732-735)
- **Evidence:** Depth guards apply "as the value-evaluation APIs apply them to each computation's run".
  `RuntimeOptions::max_stack_bytes` is measured "from where the call began" (`eval.rs`). If
  instantiation is recursive (place, then run hole, then place), each nested computation would start
  a fresh 1 MiB budget, and 500 instance levels could overrun a WebAssembly stack before
  `maxInstanceDepth` triggers. The scenario's "SHALL NOT exhaust the native stack" then has nothing
  that enforces it.
- **Recommendation:** Measure the stack budget from the start of the session call, not from each
  computation's run, or require instantiation to use an explicit work stack. Add a test of the
  scenario on a wasm target with a small stack.

### 🔴 Open - RF20 Marking does not say it follows kept-result edges
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A flush runs each stale computation once…" (spec.md:515-516)
- **Evidence:** A flush marks "the computations whose records hold" the changed cells and root values. A
  hole that reads `env.direction` through a kept default holds an *edge*, not the root read of
  `locale`. Yet the scenario "A reader through a default that comes back equal does not run" needs
  that hole to be marked and checked. Task 4.1's reverse indexes imply transitive marking; the
  requirement does not say it.
- **Recommendation:** Add a sentence: marking follows reverse edges from changed sources through kept
  results to every record that holds an edge to them.

### 🔴 Open - RF21 The list of string holders leaves out function values
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "A session frees a string when no live value holds it"
  (spec.md:588-594)
- **Evidence:** A function value (tag 12) carries a module string id and a name string id. The holders
  listed are fields, list items, inline values and open-record names. Read literally, a string that
  only a function value holds is either never counted (freed while in use) or counted inside "a
  field". Byte parity needs one reading.
- **Recommendation:** List every value form that names a string: string values, function-value module
  and name, open-record names, and nested inside inline records and lists. Say that each occurrence
  counts once.

### 🔴 Open - RF22 What `Session::reset` does with unflushed inputs is unspecified
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime spec.md:40-42; "A failed call changes nothing"
- **Evidence:** Reset "builds the current output again from the current cells and state". After a
  dispatch or `set_arguments` with no flush, the source cells are newer than the live tree. The spec
  does not say whether reset first flushes those inputs (and runs their computations), discards them,
  or rebuilds from scratch. It also does not say what a reset that fails, for example for fuel, leaves
  behind.
- **Recommendation:** Specify it. A natural choice: reset applies pending inputs, rebuilds from scratch
  from the source cells, and on failure leaves the session as a failed flush would. Add a scenario:
  dispatch, then reset with no flush, then check what the mirror reads.

### 🔴 Open - RF23 Several main-spec texts still describe the old model and have no delta
- **Severity:** Low
- **Confidence:** High
- **Location:** `openspec/specs/reactivity/spec.md:4-7` (Purpose: "the records the instance tree keeps");
  `component-action-handlers` "A handler that can read the environment captures the overrides around
  it" ("the `envProvide` nodes being evaluated around the node"); `RuntimeOptions::max_component_depth`
  docs in `eval.rs`; `fiddle-nx-rust-language:136`
- **Evidence:** Design Decision 9 says "written overrides" *replaces* "the `envProvide` nodes being
  evaluated around the node", but `component-action-handlers` is not modified. Deltas cannot change
  Purpose sections, so the reactivity Purpose will be stale after archive.
- **Recommendation:** Add a MODIFIED delta to `component-action-handlers` that says what the capture set
  is in a session. Use the phrasing from reactive-runtime or refer to it. Add a task to edit the
  reactivity Purpose by hand after archive. List the `eval.rs` doc update in 8.1.

### 🔴 Open - RF24 Running a session in `@nx-lang/sdk-wasm` sits awkwardly with "leaves execution to an IR runtime"
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/sdk-wasm delta; main sdk-wasm "WASM compiler SDK leaves execution to an IR runtime",
  and the documentation scenario that "direct[s] evaluation of persisted NX IR to the TypeScript IR
  runtime"
- **Evidence:** After this change the SDK module executes IR, through the Rust runtime inside it. The
  unmodified requirement and the modified documentation scenario still point readers elsewhere for
  evaluation.
- **Recommendation:** Modify "WASM compiler SDK leaves execution to an IR runtime" to say that
  execution goes through the embedded Rust IR runtime's session only, and that `evaluateNx()` stays
  absent. Adjust the documentation scenario to name both paths.

### 🔴 Open - RF25 Some requirements have no task that verifies them
- **Severity:** Low
- **Confidence:** Medium
- **Location:** specs/rust-ir-runtime "Rust runtime exports the session…" (`Session` is `Send`);
  specs/reactive-runtime "The engine mutates only caches it can rebuild" (needs a harness that sets
  component state); "A failed flush leaves the stream in step"; the failure "SHALL name the inputs it
  discarded by count"
- **Evidence:** No task covers a compile-time `Send` assertion (the current `lib.rs` test asserts
  `Send + Sync` for `InstanceTree`), a test-only API that injects state for the rebuild scenario, or
  the discarded-input count.
- **Recommendation:** Extend tasks 3.9, 5.4 and 8.1: replace the `shareable::<InstanceTree>()`
  assertion with `Session`, add a `#[cfg(test)]` state-injection hook and the rebuild test, and
  assert the discarded count in the rollback tests.

## Questions
- Is `add-type-keys` required before this change is archived, or may keyed rows move to a later
  change (RF16)?
- Should `nx-change-stream` become a published crate (RF1), or should the session live in a crate
  that is not published?
- For RF12: should handlers between flushes see the environment the last flush computed, or a fresh
  one?

## Summary
- The design is coherent and unusually precise. Most deltas match the main specs, and
  `openspec validate --strict` passes.
- Two blockers that can be fixed mechanically: the archive fails on the emptied
  `component-instance-tree` spec (RF2), and the new runtime dependency breaks crate publishing from
  stage A (RF1).
- One real contradiction: the `NxValue`-free reactive path vs reusing the reference producer (RF3).
- The main risk for phase 4: the model's identity rule (RF4) and several op-order, metering and
  rollback details that two runtimes must agree on byte for byte (RF5-RF14, RF22). Each needs a
  stated rule and a golden.
