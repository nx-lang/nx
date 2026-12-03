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

### 🟡 Fixed - RF1 The runtime would depend on an unpublishable crate, and stage A would break crate packaging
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
- **Fix:** `nx-change-stream` becomes the fourth published runtime crate. Added a MODIFIED `package-release-automation` delta (four crates, publish order, a scenario that the packaged crate leaves out its compiler dev-dependencies), tasks section 0 in stage A (unpublish flag, `runtime-crates.mjs`, workflows, `verify-crates.mjs`, deployment docs, and only then the dependency), design Decision 1 and Open Question 11. The `verify-crates.mjs` crate-list change moved out of 8.4, and 10.4 was folded into 0.3.

### 🟡 Fixed - RF2 Archiving fails because `component-instance-tree` is left with no requirements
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
- **Fix:** Kept the capability as a tombstone: the delta removes the 18 requirements and adds one, "The instance tree is retired", pointing to `reactive-runtime`. A trial `OPENSPEC_TELEMETRY=0 openspec archive add-reactive-template-runtime --yes` in a scratch copy of `openspec/` now applies every delta (`component-instance-tree`: +1, -18) and archives. Proposal updated; Open Question 13 offers deleting the folder by hand later; task 11.5 covers the Purpose text.

### 🟡 Fixed - RF3 "No `NxValue` on the reactive path" conflicts with reusing the reference producer's data code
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
- **Fix:** Option (a). The batches requirement now says data is encoded from the runtime's own value form and replaced whole, never diffed in place, so there is no data diff to share. The field-index requirement says the session does not call the reference producer, and its scenario also covers replacing an inline `RowData` record. Design Decision 12 and Risks, and task 3.8, match: the reference producer is a test oracle only.

### 🟡 Fixed - RF4 The test model cannot reproduce the session's component identity, so model parity is underspecified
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
- **Fix:** Agreed after checking: an evaluated value cannot show block identity. The validation requirement now defines two models. The build model (value evaluation plus the bare lifecycle at initial state) needs no identity and checks every first batch. The rebuild model holds source cells and one state per identity path, rebuilds the whole output each step with nothing else carried over, and the identity path is stated normatively (hole index, tnode index, branch or arm, row key or position, sequence element, leaf item position). Added identity tests (branch switch drops state, keyed reorder keeps it, positional shift) and a scenario. Design Decision 20, Risks and tasks 3.10, 4.9, 8.3 updated.

### 🟡 Fixed - RF5 A dispatch of a token the session never sent is "refused" here but "stale" in `change-stream`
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
- **Fix:** Stale. The dispatch requirement says a token the session does not hold, retired or never sent, runs nothing and is reported stale while the rest of the batch runs, with a scenario. The "refuse" wording is removed from the boundary requirement. This matches `change-stream` as it stands, so that spec needs no change.

### 🟡 Fixed - RF6 A failed-flush rollback does not say what happens to dispatch sequence numbers and effects already returned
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
- **Fix:** "A failed call changes nothing" now says the inbound dispatch sequence and epoch are not restored, effects of discarded dispatches are not undone, and the failure lists discarded inputs in order with dispatch batches by sequence number. Two scenarios added (next dispatch accepted; effect stays returned). Design Decision 10 and task 5.4 updated.

### 🟡 Fixed - RF7 `render_once` "keeps nothing" but must make the same meter counts as `start`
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
- **Fix:** `render_once` "keeps nothing after the call": for the length of the call it keeps derived results by the session's rule and drops them on return, so meter counts and fuel equal `start`'s. Task 3.10 compares value, counts and fuel.

### 🟡 Fixed - RF8 Which list ops a block writes is underspecified for byte parity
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
- **Fix:** One rule per case, each with a scenario or golden task: an if block that switches writes one `LIST_SPLICE` replacing all old items with all new; data items are replaced whole (`LIST_SET`), never changed in place; a for block writes all creates for new rows first, then removes, moves, inserts; a multi-item row moves first item first, each next after the one before; a value hole and the root are written whole (`SET`, `ROOT`) with kept nodes placed again; content of a block position is defined as a run of adjacent items or a whole value. Task 4.6 asks for a golden per case.

### 🟡 Fixed - RF9 Meter sites are undefined for computations that are not IR holes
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
- **Fix:** Added the site kind `node` (the node's index in the module's node table). A computation an IR hole stands for uses the `hole` site; every other one (nested blocks and leaves, component and root bodies, inline records built whole, overrides) uses the `node` site of its node. `iteration`'s site is stated for the three cases. Added the scenario for a component body that is an `if`.

### 🟡 Fixed - RF10 How IR holes map to computations is undefined where several IR holes feed one stream hole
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
- **Fix:** Added two mapping rules: the IR holes of an inline-record tnode inside a stream template (and of a record the schema does not hold) are one computation that evaluates the whole record; a field with several sources keeps one computation per IR hole and the stream hole takes the spread's value, else the conditional default's or the static. Scenario added for the inline record.

### 🟡 Fixed - RF11 The allocator scenario contradicts the chosen data structure and cannot be tested as written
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
- **Fix:** The scenario now says no allocation examines each free run: counted in a test build, comparisons are at most logarithmic in the free runs of its own length and none of another length. Design Decision 13 and task 6.1 say the test counts comparisons and times nothing.

### 🟡 Fixed - RF12 A handler's environment between a dispatch and the next flush is ambiguous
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
- **Fix:** Chosen rule, written into the dispatch requirement: what a flush computes (override cells, stamps, prop cells, captures) is as the last flush left it; sources (state, root values) are live; formulas, defaults and provides are computed at the read from those, using a kept result only when valid and keeping nothing. Two scenarios (two dispatches with no flush; a root change with no flush). Design Decision 10 gives the reason; Open Question 12 asks Bret.

### 🟡 Fixed - RF13 Whether host inputs have an equality cutoff is inconsistent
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
- **Fix:** Every input has the cutoff: an argument or root value set to what it holds, and a clear of a value that was not set, changes no cell and takes no revision. The sentence on root revisions was reworded to match, and a scenario covers an equal `set_environment` and `set_arguments` followed by an empty flush.

### 🟡 Fixed - RF14 The session corpus "script" format is undefined, though phase 4 must reproduce its goldens byte for byte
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
- **Fix:** Added the requirement "Session scripts and runtime goldens have one runtime-neutral form": file layout under `specs/change-stream/runtime/`, the step kinds, handlers named by number in document order of the mirror's value (never a token or id), the recorded `.nxcs` and `.expected.json`, and how a corpus lifecycle converts (`h<gen>-<n>` replaced by the handler's number). Change-stream's golden list refers to it. Tasks 3.11 and 6.3 updated.

### 🟡 Fixed - RF15 The "rows page" program does not exist, and the scenarios assume two incompatible shapes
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
- **Fix:** One shape pinned: the `rows` corpus program has `RowView` as an authored component with a `selected` prop, which the hole-run and metered scenarios use. The function-shaped scenario now names a separate program, `rows-function`, and states its own counts. Task 3.12 writes both under `specs/ir-conformance/`.

### 🟡 Fixed - RF16 Keyed `for` requirements depend on an IR operand that no spec in this change defines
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
- **Fix:** `add-type-keys` is an explicit archive prerequisite (tasks section 7 heading, proposal Impact, design Decision 6). Task 7.5 moves the keyed text into that change if it will not land in time; the stress test is positional until section 7 (tasks 7.4, 8.3). Open Question 1 asks Bret.

### 🟡 Fixed - RF17 The template extractor does not read image cells, so the "one resolver over image cells" plan needs more design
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
- **Fix:** Checked `ir_templates.rs`: the extractor does run on the in-memory artifact and the compiler's program. The resolver is now specified over a small module interface with two implementations, image cells and the codegen model. The scenario is a table-driven test that runs the same fixtures through both and expects equal answers. Design Decision 18 and tasks 1.1, 1.2 updated.

### 🟡 Fixed - RF18 One-pass pre-order relies on no fragment flowing upward, but whether state patches force fragments is ambiguous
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
- **Fix:** Every value a handler returns is forced at every depth before use (state patch, emitted action, host effect), so a fragment only travels down and never outlives its scope. The frozen-scope rule and the Decision 3 example are removed. A forced value is a snapshot, and data holding an authored descriptor still places a component instance. Added the reviewer's scenario (a row emits an element, the parent stores and places it, the row's item changes).

### 🟡 Fixed - RF19 The native stack budget is applied per computation, while instantiation nests computations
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
- **Fix:** The stack budget is measured from where the session call began, not from each computation's run. The self-rendering scenario may now also end at `maxStackBytes`, and must on a WebAssembly target with a small stack. Task 3.13 adds the wasm test.

### 🟡 Fixed - RF20 Marking does not say it follows kept-result edges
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
- **Fix:** The flush requirement now says marking follows edges: a kept result whose record holds a changed source is marked possibly stale, and so is everything whose record holds an edge to a marked kept result. Task 4.3 updated.

### 🟡 Fixed - RF21 The list of string holders leaves out function values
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
- **Fix:** The string-holder rule lists every value form that names a string (string values, a function value's module and name, open-record entry names) at any depth of inline records, open records and lists, each occurrence counted once.

### 🟡 Fixed - RF22 What `Session::reset` does with unflushed inputs is unspecified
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
- **Fix:** `reset` first brings the live tree up to date as `flush` does, writing no batch for it, then writes the reset batch; component instances and state are kept; a failed reset leaves the session as a failed flush does. Scenario added (dispatch, reset with no flush, mirror reads the new count). Task 5.5 updated.

### 🟡 Fixed - RF23 Several main-spec texts still describe the old model and have no delta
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
- **Fix:** Added a MODIFIED `component-action-handlers` delta: in a session the overrides around a flagged handler are its position's written overrides, with a scenario that a session and the bare lifecycle capture alike. Task 11.5 edits the `reactivity` Purpose by hand after archive, and task 8.1 lists the `eval.rs` doc. `fiddle-nx-rust-language` is deliberately left: it describes an external player that pins a released runtime (Open Question 10).

### 🟡 Fixed - RF24 Running a session in `@nx-lang/sdk-wasm` sits awkwardly with "leaves execution to an IR runtime"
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
- **Fix:** Added a MODIFIED delta for "WASM compiler SDK leaves execution to an IR runtime": a session is the only execution the SDK offers; it evaluates no function and no persisted IR, and `evaluateNx()` stays absent. The documentation scenario names both paths.

### 🟡 Fixed - RF25 Some requirements have no task that verifies them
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
- **Fix:** Tasks extended: 3.9 and 8.1 add the compile-time `Send` assertion for `Session`; 4.9 adds the test-only state hook and the rebuilt-session test; 5.4 asserts the discarded-input list; the "stream in step" scenario is covered by 5.4's rollback tests.

## Questions
- Is `add-type-keys` required before this change is archived, or may keyed rows move to a later
  change (RF16)?
- Should `nx-change-stream` become a published crate (RF1), or should the session live in a crate
  that is not published?
- For RF12: should handlers between flushes see the environment the last flush computed, or a fresh
  one?

Answers (author, 2026-12-03): each is written into the spec and listed as an open question for Bret
in `design.md`.
- `add-type-keys` is a prerequisite of archiving this change. If it will be late, the keyed text moves
  into it before archive (RF16, Open Question 1).
- `nx-change-stream` becomes the fourth published runtime crate, in stage A (RF1, Open Question 11).
- A handler between flushes sees what the last flush computed for override cells, props and captures,
  with state and root values live (RF12, Open Question 12).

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
