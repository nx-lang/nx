# Review: add-reactive-template-runtime

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `tasks.md`, `specs/reactive-runtime/spec.md`,
`specs/value-stream/spec.md`, `specs/component-instance-tree/spec.md`, `specs/ir-templates/spec.md`,
`specs/nx-ir-format/spec.md`, `specs/reactivity/spec.md`, `specs/rust-ir-runtime/spec.md`,
`specs/sdk-wasm/spec.md`  
**Reviewed code:** spec-only review (no implementation exists). Claims were checked against
`crates/nx-ir-runtime` (`lib.rs`, `eval.rs`, `tree.rs`, `component.rs`, `module.rs`, `prelude.nxir`),
`crates/nx-value-stream` (`Cargo.toml`, `producer.rs`, `mirror.rs`), `crates/nx-codegen/src/ir_templates.rs`,
`crates/nx-ffi`, `bindings/wasm/native`, `scripts/runtime-crates.mjs`, `scripts/verify-crates.mjs`,
`.github/workflows/thorough.yml`, `specs/ir-conformance/*/program.json`, and the main specs
`value-stream`, `component-instance-tree`, `component-action-handlers`, `environment-values`,
`ir-templates`, `nx-ir-format`, `package-release-automation`, `reactivity`, `rust-crate-layering`,
`rust-ir-runtime` and `sdk-wasm`.  
**Validation:** `OPENSPEC_TELEMETRY=0 openspec validate add-reactive-template-runtime --strict` passes.
Every MODIFIED/REMOVED requirement name matches the main spec, and the MODIFIED bodies differ from
the main text only where the change intends. A trial `openspec archive` in a scratch copy fails,
though (RF2).

Confidence: **High** = checked against code, main specs or a command; **Medium** = follows from
reading the artifacts, not confirmed by running anything; **Low** = a judgment call.

## Findings

### ✅ Verified - RF1 The runtime would depend on an unpublishable crate, and stage A would break crate packaging
- **Severity:** High
- **Confidence:** High
- **Location:** design.md Decision 1; specs/rust-ir-runtime "The Rust IR runtime does not depend on
  the NX compiler"; tasks.md 8.4 (stage B), 10.4 (stage C); no `package-release-automation` delta
- **Evidence:** `crates/nx-value-stream/Cargo.toml:14` is `publish = false`. `nx-ir-runtime` is
  published: `scripts/runtime-crates.mjs:15` lists `["nx-value", "nx-ir", "nx-ir-runtime"]`, and
  `internalDependencies` pins only those. The main spec `package-release-automation` ("Rust runtime
  crates ship on the package release track") requires exactly these three crates "and no other
  crate", and requires packaging to fail when one of them "depend[s] on a crate that is not
  published". The first task that adds the `nx-value-stream` dependency is in stage A: 3.8 writes
  the first batch with the value-stream encoder. From then on, PR packaging and
  `verify-crates.mjs` fail. But the script update is task 8.4 (stage B), and the wasm-target CI
  message in `.github/workflows/build.yml:260` is task 10.4 (stage C). That breaks Decision 22's
  "each leaves the workspace green".
- **Recommendation:** Add a MODIFIED delta for `package-release-automation` ("Rust runtime crates ship
  on the package release track") that names four crates, `nx-value-stream` included. Add a stage A
  task to make `nx-value-stream` publishable: remove `publish = false`, add it to `runtimeCrates`
  and `internalDependencies` in dependency order, update the release/publish workflows and the CI
  error text, and check that its path-only dev-dependencies (`nx-program`, `nx-codegen`) are stripped
  when it is packaged. Move the `verify-crates.mjs` change from 8.4 into that task. The alternative
  is to keep the session out of the published crate, which would contradict Decision 1.
- **Fix:** `nx-value-stream` becomes the fourth published runtime crate. Added a MODIFIED `package-release-automation` delta (four crates, publish order, a scenario that the packaged crate leaves out its compiler dev-dependencies), tasks section 0 in stage A (unpublish flag, `runtime-crates.mjs`, workflows, `verify-crates.mjs`, deployment docs, and only then the dependency), design Decision 1 and Open Question 11. The `verify-crates.mjs` crate-list change moved out of 8.4, and 10.4 was folded into 0.3.
- **Verification:** Verified. `package-release-automation` delta names four crates, publish order `nx-ir`/`nx-value`, then `nx-value-stream`, then `nx-ir-runtime`, and a packaging scenario for the dev-dependencies; its body differs from the main text only in the crate list. Tasks 0.1-0.5 are in stage A and add the dependency last, so stage A stays packageable. The trial archive applies the delta (5 mentions of `nx-value-stream` in the rebuilt spec).

### ✅ Verified - RF2 Archiving fails because `component-instance-tree` is left with no requirements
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
- **Verification:** Verified. `openspec validate --strict` passes, and a trial `openspec archive --yes` in a scratch copy now archives: `component-instance-tree` +1 -18, every other delta applies, and `openspec validate --specs --strict` on the result fails only the 19 specs that already fail on the branch. The rebuilt spec keeps its old Purpose until task 11.5.

### ✅ Verified - RF3 "No `NxValue` on the reactive path" conflicts with reusing the reference producer's data code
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
- **Verification:** Verified. The batches requirement encodes data from the runtime's `Value`, replaces it whole and forbids `SET_NAMED` and in-place ops on created data nodes; the field-index requirement says the session never calls the reference producer; design Decision 12 and task 3.8 agree. No text still says the session reuses the producer's diff. The whole-replacement rule does raise a new question for fragments and component instances inside data (RF26).

### ✅ Verified - RF4 The test model cannot reproduce the session's component identity, so model parity is underspecified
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
- **Verification:** Not complete. The two models and the identity tests address most of the
  finding, but the identity path cannot reproduce the session's keep rule. The path is
  "hole index, tnode index, branch or arm, row key or position, sequence element, leaf item position",
  and it names no component, template or creating scope. The session keeps an instance only for
  "the same template of the same module in the same creating scope" (leaf rule), and "A fragment of
  another component at that place SHALL start from the initial state". The model's path for a leaf item
  at position 0 is the same whether the item is `<A />` or `<B />`, so the rebuild model as written
  hands `B` the state of `A`, which the session does not. The same applies to a leaf whose item
  changes template at one position, such as `if x { <Counter /> } else { <div><Counter /></div> }`
  evaluated inside a leaf, or to two creating scopes. Fix: end the path with the component's
  declaration, and make each leaf-item step carry the template (module and index) and the creating
  scope's own path. State that the model reuses a state only when every step matches. Add a model test
  where a leaf position switches from one component to another.
- **Fix:** The identity path is now a list of steps in the validation requirement. It ends with the component's declaration (module identity and name). A fragment item of a leaf carries its position, its template (module identity and template index) and the path of its creating scope, which is the path of the component, row, block or root whose scope it is. The model reuses a state only when every step equals a path of its previous build, step for step. Added the model test (a leaf position that goes from one component to another, or to an element that holds the component) and the scenario "The model does not hand one component's state to another". Design Decision 20 and task 4.9 updated.

- **Verification (round 2):** Verified (round 2). The identity path now ends with the component's declaration, and a leaf item's step carries the fragment's template (module identity and index) and the path of its creating scope; a state is reused only when every step matches. The `Counter`/`Timer` scenario follows from it, and task 4.9 adds the leaf-changes-component test. Design Decision 20 says the rebuild model shares the engine's instantiation code, so it has the fragments it needs to compute these steps.
### ✅ Verified - RF5 A dispatch of a token the session never sent is "refused" here but "stale" in `value-stream`
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "A component's boundary carries only values…" (spec.md:838-839:
  "SHALL refuse a dispatch whose token it did not send"); main spec value-stream "Hosts send
  actions back in dispatch batches" ("A dispatch naming a token the producer no longer holds SHALL be
  ignored and reported … as stale")
- **Evidence:** A token that was never sent is also a token the producer does not hold. Under
  `value-stream` the dispatch is skipped and reported as stale, and the rest of the batch still
  applies. "Refuse" normally means rejecting the whole batch, as the value-stream spec uses the word
  for a dispatch batch whose value is malformed. The two engines would diverge on batches that mix
  valid and unknown tokens.
- **Recommendation:** Pick one outcome and state it in both specs. Stale is the simpler choice,
  because the session cannot tell a forged token from a retired one after a reset (tokens restart at
  `0`). If refusal is wanted, add it to the value-stream delta as a refused dispatch golden, with
  its kind.
- **Fix:** Stale. The dispatch requirement says a token the session does not hold, retired or never sent, runs nothing and is reported stale while the rest of the batch runs, with a scenario. The "refuse" wording is removed from the boundary requirement. This matches `value-stream` as it stands, so that spec needs no change.
- **Verification:** Verified. The dispatch requirement treats retired and never-sent tokens alike as stale, the batch continues, with a scenario; "refuse" is gone from the boundary requirement. Consistent with `value-stream` as it stands.

### ✅ Verified - RF6 A failed-flush rollback does not say what happens to dispatch sequence numbers and effects already returned
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "A failed call changes nothing" (spec.md:649-657); design.md
  Decision 10; tasks.md 5.4
- **Evidence:** A failed flush restores "the stream tables … and the source cells, so that every input
  since that flush is discarded". The dispatches since then have already advanced the producer's
  expected dispatch sequence (`value-stream`: sequence numbers are counted per direction). The host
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
- **Verification:** Verified. The rollback list now says outbound stream tables; the inbound dispatch sequence and epoch are not restored; effects stay returned; discarded inputs are listed by sequence. Both new scenarios follow from the text, and task 5.4 asserts the list.

### ✅ Verified - RF7 `render_once` "keeps nothing" but must make the same meter counts as `start`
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
- **Verification:** Verified. `render_once` keeps derived results by the session rule for the call and drops them on return; task 3.10 compares value, meter counts and fuel. (Proposal line 16 still says "keeps nothing" without "after the call"; harmless.)

### ✅ Verified - RF8 Which list ops a block writes is underspecified for byte parity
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
- **Verification:** Verified. Each case now has one rule and a scenario: if-block switch is one splice at the block's first position (scenario with a static item checks the offset), data replaced whole by `LIST_SET`, for-block creates first in new order then removes/moves/inserts, multi-item move order, value hole and root written whole with kept nodes placed again. I checked that both mirrors detach before placing in `SET` and `ROOT` (`mirror.rs:808-881`, `mirror.ts:484-495`), so re-placing kept nodes in the replacing op is valid.

### ✅ Verified - RF9 Meter sites are undefined for computations that are not IR holes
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
- **Verification:** Verified. `node` site kind added; the rule assigns `hole` to computations an IR hole stands for and `node` to everything else, including bodies, nested blocks, row bodies, inline records and overrides; `iteration` has a three-way rule; the `Gate` scenario follows.

### ✅ Verified - RF10 How IR holes map to computations is undefined where several IR holes feed one stream hole
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "Every hole is a tracked computation…" (spec.md:143-155); main
  spec value-stream "Stream templates are derived from IR templates by a fixed rule"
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
- **Verification:** Verified. Inline-record tnodes (and records the schema lacks) are one computation over the whole record; a multi-source field keeps one computation per IR hole with a stated precedence; the `Range` scenario follows.

### ✅ Verified - RF11 The allocator scenario contradicts the chosen data structure and cannot be tested as written
- **Severity:** Medium
- **Confidence:** High
- **Location:** value-stream delta, scenario "Allocation does not scan the free ids" (spec.md:37-40);
  design.md Decision 13 ("a per-length min-heap, `O(log n)`"); tasks.md 6.1
- **Evidence:** The scenario requires that "each allocation SHALL take time that does not grow with
  the number of free runs". A min-heap costs `O(log r)`, which does grow with the number of free runs.
  A timing property like this cannot be checked reliably in a unit test anyway.
- **Recommendation:** Rephrase as "SHALL NOT examine each free run: an allocation is at most
  logarithmic in the free runs of its length". Test it with an operation counter, such as heap
  comparisons below a bound, rather than wall-clock time.
- **Fix:** The scenario now says no allocation examines each free run: counted in a test build, comparisons are at most logarithmic in the free runs of its own length and none of another length. Design Decision 13 and task 6.1 say the test counts comparisons and times nothing.
- **Verification:** Verified. The scenario now counts comparisons (logarithmic in runs of its own length, none of another length), which matches a per-length min-heap; design Decision 13 and task 6.1 agree.

### ✅ Verified - RF12 A handler's environment between a dispatch and the next flush is ambiguous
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
- **Verification:** Verified for the session: flush-computed cells as last left, sources live, formulas/defaults/provides computed at the read keeping nothing; both scenarios follow. How the rebuild model reproduces this is not stated (RF27).

### ✅ Verified - RF13 Whether host inputs have an equality cutoff is inconsistent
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
- **Verification:** Verified. Every input has the cutoff, including a clear of an unset root value; the revision sentence in the environment requirement now says "to another value"; the equal-input scenario follows.

### ✅ Verified - RF14 The session corpus "script" format is undefined, though phase 4 must reproduce its goldens byte for byte
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime "The session is validated…" (spec.md:796-798); value-stream delta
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
  lifecycle converts to a script, and put the format in `specs/value-stream/README.md` and
  `docs/nx-value-stream.md`.
- **Fix:** Added the requirement "Session scripts and runtime goldens have one runtime-neutral form": file layout under `specs/value-stream/runtime/`, the step kinds, handlers named by number in document order of the mirror's value (never a token or id), the recorded `.nxcs` and `.expected.json`, and how a corpus lifecycle converts (`h<gen>-<n>` replaced by the handler's number). Value-stream's golden list refers to it. Tasks 3.11 and 6.3 updated.
- **Verification:** Verified. The new requirement fixes the path, step kinds, handler numbering by document order of the mirror's value, recorded files and lifecycle conversion; it forbids tokens and ids in scripts; the value-stream golden list points to it; tasks 3.11 and 6.3 match.

### ✅ Verified - RF15 The "rows page" program does not exist, and the scenarios assume two incompatible shapes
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
- **Verification:** Verified. `rows` (authored `RowView`) is the program for the hole-run and metered scenarios; the function shape is now `rows-function` with its own counts; task 3.12 writes both.

### ✅ Verified - RF16 Keyed `for` requirements depend on an IR operand that no spec in this change defines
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
- **Verification:** Verified. `add-type-keys` is an archive prerequisite in the tasks heading, proposal and design; task 7.5 is the fallback; the stress test is positional until section 7.

### ✅ Verified - RF17 The template extractor does not read image cells, so the "one resolver over image cells" plan needs more design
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
- **Verification:** Verified. The resolver is specified over an interface with image-cell and codegen-model implementations, which matches `crates/nx-codegen/src/ir_templates.rs:47-60`; the scenario is now a concrete table-driven test plus a search for other copies.

### ✅ Verified - RF18 One-pass pre-order relies on no fragment flowing upward, but whether state patches force fragments is ambiguous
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
- **Verification:** Verified. Every handler result is forced at every depth before use; the frozen-scope text and the Decision 3 example are gone (design.md:121-126 now argues the opposite); the snapshot scenario follows. Remaining upward channels checked: props, content, captures and stamps all flow down, and kept results hold no scope. The "descriptor in forced data places an instance" rule this adds feeds RF26.

### ✅ Verified - RF19 The native stack budget is applied per computation, while instantiation nests computations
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
- **Verification:** Verified. The stack budget is measured from the start of the session call; the scenario allows `maxStackBytes` and requires it on a small wasm stack; task 3.13 tests it.

### ✅ Verified - RF20 Marking does not say it follows kept-result edges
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
- **Verification:** Verified. Marking now follows kept-result edges transitively; task 4.3 matches.

### ✅ Verified - RF21 The list of string holders leaves out function values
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
- **Verification:** Verified. Holders now cover string values, function-value module and name, and open-record entry names at any depth, each occurrence once.

### ✅ Verified - RF22 What `Session::reset` does with unflushed inputs is unspecified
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
- **Verification:** Verified. `reset` brings the tree up to date without a batch, keeps instances and state, and fails as a failed flush does; the new scenario follows; task 5.5 matches.

### ✅ Verified - RF23 Several main-spec texts still describe the old model and have no delta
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
- **Verification:** Verified. The `component-action-handlers` delta matches the main requirement except for the added session sentence and scenario; the trial archive applies it. Task 11.5 covers the Purpose text and 8.1 the `eval.rs` docs; leaving `fiddle-nx-rust-language` is a stated decision.

### ✅ Verified - RF24 Running a session in `@nx-lang/sdk-wasm` sits awkwardly with "leaves execution to an IR runtime"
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
- **Verification:** Verified. The MODIFIED requirement says a session is the SDK's only execution and it evaluates no function or persisted IR; the documentation scenario names both paths; both bodies otherwise match the main spec.

### ✅ Verified - RF25 Some requirements have no task that verifies them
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
- **Verification:** Verified. Tasks 3.9/8.1 (`Send`), 4.9 (state hook and rebuild test) and 5.4 (discarded list) cover the gaps. Task 4.9 is listed before 4.7 and 4.8; a numbering slip only.

## New Findings Discovered During 2026-12-03 06:15 Verification

### ✅ Verified - RF26 Data is replaced whole, but nothing says what happens to fragments and component instances inside it
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime: leaf rule (spec.md:232-239), batches requirement ("data SHALL be
  … replaced whole", spec.md:617-622), fragment requirement ("Data that holds an authored component's
  descriptor, when it is placed, SHALL place a component instance there", spec.md:132-134), the rebuild
  model's identity path (spec.md:918-922); design Decision 12
- **Evidence:** The fixes for RF3, RF8 and RF18 combine as follows.
  - Data may hold placed fragments ("a fragment inside data is placed at its position in the data")
    and, after forcing, authored descriptors that each place a component instance.
  - When a leaf runs again, two data items are kept only when they are "the same as a host would see
    them written"; any other pair is replaced whole. "As a host would see them written" is not
    defined for data holding a fragment, because the host sees node ids that an unplaced fragment does
    not have yet.
  - If such data counts as unequal, every run of the leaf drops and rebuilds every instance inside the
    data, including component state and handler tokens, even when nothing changed. If it counts as
    equal only when it is entirely unchanged, a change to one scalar field of the record still
    drops the component instances it holds, so their state resets.
  - The rebuild model's identity path has no step inside data. The model therefore keeps state for a
    component under a changed record that the session drops, or the other way round.

  No scenario covers a record holding an element or a component, although `value-stream` makes any
  such record a node, as in a `Tab { title, body: Element }` list.
- **Recommendation:** State data equality when fragments are inside: compare them as *the same
  fragment*, and forced descriptors by value. Then choose one of two rules: (a) a data item that
  holds a fragment or descriptor keeps the instances inside it by position within the data, with
  matching identity-path steps (field index, list position); or (b) replacing such data drops what it
  holds, also stated in the identity path. Add a scenario and a model test for a record holding a
  stateful component whose sibling scalar field changes.
- **Fix:** Chose (b), and listed the choice for the owner as Open Question 14. The block requirement now defines *equal as data*: the same as a host would see it written, with a fragment inside compared as the same fragment, a fragment never equal to data, and a forced descriptor compared by value. Equal data items are kept with every instance inside them. Any other pair is replaced whole, which drops every instance and component instance inside with state and tokens, and the batches requirement says no kept node is placed inside new data. The identity path has a step for a data item (position plus the item itself, compared as data, so a changed item matches no earlier path) and steps inside data (field index, list position). Added two scenarios (a sibling field changes and state is dropped; the record stays equal as data and state is kept), the model tests, records that hold components in the stress program, design Decision 12 with the reason, and task 4.10.

- **Verification (round 2):** Verified (round 2) for the rule. Option (b) is consistent with the rest of the spec. The leaf rule keeps equal-as-data items with everything inside them. The batches requirement re-creates every node inside replaced data and places no kept node in new data, which agrees with "Nodes that stay SHALL be placed again" for whole-value writes, because a kept data item is itself a node that stays. The identity path gains a data-item step compared as data, and steps inside data, so the model drops state exactly where the session does. String counting needs no change: a replaced record's unchanged strings leave and return within the batch and are not freed. Both new scenarios, however, use a construction the session treats as a fragment, not data (RF29), and Decision 12 overstates when state survives (RF30).
### ✅ Verified - RF27 The rebuild model does not say when it rebuilds, so it cannot reproduce the RF12 rule between flushes
- **Severity:** Medium
- **Confidence:** Medium
- **Location:** specs/reactive-runtime "The session is validated against ordinary evaluation" (rebuild
  model: "after every step SHALL build the whole output again … It SHALL run each tap against the
  handler at the same place of its own build"), dispatch requirement (spec.md:519-526) and its scenario
  "A handler between flushes reads the override the last flush computed"
- **Evidence:** In the session, a handler run between flushes sees override cells, stamps, prop cells
  and captures as the *last flush* left them, while state and root values are live. Take the RF12
  scenario: a dispatch sets `label`, then a second dispatch runs `Child`'s handler with no flush
  between. If the model "build[s] the whole output again" after every step, including a `dispatch`
  step, its rebuilt `provide env.mode={label}` gives `"b"` where the session gives `"a"`. The same
  holds for captured props and rows. Whether a step means a flush is not stated, and the stress test
  sends random sequences of taps and environment changes.
- **Recommendation:** Say the rebuild model rebuilds only at `flush` (and `reset`) steps. Between them
  it runs taps against the handlers of its last build, with state and root values live. Make the
  stress generator include taps and environment changes with no flush between them, so the rule is
  exercised.
- **Fix:** The rebuild model now builds at the start, at each `flush` step and at each `reset` step, and at no other step. `setArguments` and `setEnvironment` steps only write source cells. A `dispatch` step runs each tap against the handler at the same place of the model's last build, with the override values, stamps, props and captures that build computed and with state and root values live. Comparisons use the value of the model's last build. The stress generator includes flushes as steps and runs of two or more taps and environment changes with no flush between them. Added the scenario "The model rebuilds only at a flush" and a model test; Decision 20 and task 8.3 updated.

- **Verification (round 2):** Verified (round 2). The rebuild model builds only at start, `flush` and `reset`. `setArguments` and `setEnvironment` steps only write source cells, and taps run against the last build's handlers with state and root values live, matching the dispatch requirement and the session's reset, which first applies pending inputs. Decision 20 (design.md:487-490) says the same, and task 8.3 and the stress requirement include runs of taps and environment changes with no flush between them. The "rebuilds only at a flush" scenario follows.
### ✅ Verified - RF28 Small leftovers from the fixes
- **Severity:** Low
- **Confidence:** High
- **Location:** proposal.md:16; tasks.md section 4; design.md Open Question 13
- **Evidence:**
  - proposal.md still says `render_once` "keeps nothing", without "after the call" (RF7).
  - Task 4.9 is listed before 4.7 and 4.8.
  - Task 11.5 edits the `component-instance-tree` Purpose by hand after archive, but the tombstone
    requirement already carries the pointer, so the old Purpose ("The Rust IR runtime implements the
    tree") contradicts the spec's own requirement until then.
- **Recommendation:** Add "after the call" to the proposal, renumber the section 4 tasks, and make the
  Purpose edit part of the archive step (task 11.5) so the two are never out of step.
- **Fix:** The proposal says "keeps nothing after the call". Section 4 tasks are in order (4.7, 4.8, 4.9, and a new 4.10 for RF26). OpenSpec 1.2.0 cannot change a Purpose from a delta: `specs-apply.js` writes a Purpose only in the skeleton of a new spec. Task 11.5 therefore makes both Purpose edits part of the archive step, in the same commit, and Open Question 13 says so.

- **Verification (round 2):** Verified (round 2). proposal.md:16 now says "after the call". Section 4 runs 4.1-4.10 in order. Task 11.5 makes both Purpose edits part of the archive commit.
## New Findings Discovered During 2026-12-03 06:40 Verification

### ✅ Verified - RF29 The two "record holds a component" scenarios use a construction that is a fragment, not data
- **Severity:** Medium
- **Confidence:** High
- **Location:** specs/reactive-runtime, scenarios "A record that changes drops the component it holds"
  and "A record that is equal as data keeps the component it holds" (the block requirement); task 4.10
- **Evidence:** Both scenarios write `tab=<Tab title={…} body=<Counter /> />` and say that, "`Tab` is a
  record type, so the construction is data". But `body=<Counter />` is a construction node inside
  `Tab`'s, so it is a child tnode of the same IR template. The stream-template derivation then
  treats the root as a node record and gives the template a stream template.
  `crates/nx-value-stream/src/templates.rs:418-422` (`is_node`: a record is a node when a child
  tnode is an element or component) and `:581-586` (only a template whose root is not a node is
  `Derivation::Inline`). The spec's own fragment rule says a construction "SHALL yield a fragment …
  when it is the root of an IR template whose derivation … is a stream template", and only "a
  construction whose derivation is inline" is data. So the session places a `Tab` instance:
  - a new `title` runs the `title` hole and writes one `SET` on the `Tab` node;
  - the `Counter` (an authored tnode, so a hole of that template) is kept with `count` still `5`.

  The first scenario's required ops (a new record, a new counter, `count` reset) contradict the
  fragment, template and leaf rules. The second scenario's premise, "the two records SHALL be equal
  as data", never arises. Goldens written from these scenarios (task 4.10) would pin behaviour the
  rest of the spec forbids.
- **Recommendation:** Rewrite both scenarios around data that receives its fragment through a hole, so
  the record's template is inline. For example, `let tab(title: string, body: Element) = <Tab
  title={title} body={body} />` and the hole `tab={tab(title, <Counter />)}`: here `Tab`'s template has
  no node child tnode and derives `Inline`, and the `Counter` fragment comes in through the `body`
  value hole. Also add a scenario for the template case that the current text gets wrong: with
  `body=<Counter />` written inline, a new `title` writes one `SET` and keeps the counter's state.
  Restate in Decision 12 when a record is data (inline derivation) and when it is a stream node.
- **Fix:** Agreed after checking `templates.rs` (`is_node` and the `Derivation::Inline` rule). Both scenarios now build the record with `let tab(title: string, body: Element) = <Tab title={title} body={body} />` and the hole `tab={tab(…, <Counter />)}`, so the `Tab` template is inline and the `Counter` fragment arrives through the `body` hole. Added the scenario "A record written with its element inline is an instance, not data": a new `title` is one `SET` and the counter keeps `count`. Decision 12 states when a record is data and when it is a stream node, Open Question 14 is narrowed to data records placed whole, and task 4.10 and the model tests list the three cases.

- **Verification (round 3):** Verified (round 3), with one wording error filed as RF31. Both record scenarios now use `let tab(title: string, body: Element) = <Tab title={title} body={body} />`. Its template is a single record tnode with no child tnode, so `is_node` is false and the derivation is `Derivation::Inline` (`templates.rs:418-422`, `581-586`); the value is data. The `<Counter />` argument is the root of its own template (a call argument is not a property value of a construction), so it arrives as a fragment through the `body` hole. Data replaced on a `title` change (scenario 1) and kept when `size(n)` gives the same string, with `body` the same fragment (same template, creating scope and captures; scenario 2), follow from the leaf rule and "equal as data". `Element` is a real type (`content-properties`). The added inline scenario reaches the right outcome (one `SET` of `title`, state kept) but describes the construction wrongly (RF31).
### ✅ Verified - RF30 Decision 12 says a record placed by a component's body keeps its state, which the leaf rule does not give
- **Severity:** Low
- **Confidence:** Medium
- **Location:** design.md:330-332 ("A record passed to an authored component and placed by its body is
  matched by the leaf rule and keeps its state"); Open Question 14
- **Evidence:** If the body places the record itself (`{tab}`), the leaf's item is that data value. When
  a sibling field changes, the prop cell changes, the leaf runs again, and the old and new items are
  not equal as data. The spec then requires the item to be replaced whole, dropping the component
  inside it. State survives only if the body places the record's field (`{tab.body}`), whose item is
  then the fragment itself, matched as the same fragment. The sentence as written suggests no state
  is lost when a record goes through a prop, which the normative text contradicts for the `{tab}` case.
- **Recommendation:** Narrow the sentence: "a body that places a record's element field (`{tab.body}`)
  keeps its state through the leaf rule; a body that places the whole record replaces it whole". Add
  that as a model test next to task 4.10's.
- **Fix:** Decision 12 now says a body that places a record's element field (`{tab.body}`) keeps its state through the leaf rule, and a body that places the whole record (`{tab}`), or a hole that sends it to the host, replaces it whole. Open Question 14 says the same. The pair is a model test in the validation requirement and in task 4.10.

- **Verification (round 3):** Verified (round 3). Decision 12 now says a record is data only when its template's derivation is inline, and gives `{tab.body}` (the item is the fragment itself and is kept by the leaf rule) and `{tab}` (the whole record is replaced and state dropped). I checked `{tab.body}`: a member read of *data* returns the fragment unforced, since forcing applies to a member read of a fragment, so the leaf compares it as the same fragment. Open Question 14 is narrowed to data records placed whole and agrees with the block rule, Decision 12 and the new model tests in the validation requirement and task 4.10.
## New Findings Discovered During 2026-12-03 07:05 Verification

### ✅ Verified - RF31 The new inline-record scenario calls a child template node a hole whose value is a fragment
- **Severity:** Low
- **Confidence:** High
- **Location:** specs/reactive-runtime, scenario "A record written with its element inline is an
  instance, not data" (spec.md:285); design.md Decision 12 ("it is a fragment, its instance is kept")
- **Evidence:** The scenario says "the hole is `tab=<Tab title={title} body=<Counter /> />` … the
  hole's value SHALL be a fragment of the `Tab` template". The `Tab` construction is a property value
  of the external component's construction, so by `ir-templates` ("A template is a tree of
  constructions…": each property entry that is a construction node is "a child template node"), it
  is a child tnode of the enclosing template, not a hole and not the root of a template of its own.
  The reader even refuses a value hole whose node is a local construction node. The derivation then
  makes `Tab` a stream tnode of the external component's stream template (`templates.rs:600`:
  included when the parent is included and `is_node`), with `title` a hole on it and `Counter` an
  authored hole. The outcome the scenario requires (one `SET` of `title`, `count` stays `5`) is
  right, but no `Tab` template, fragment or leaf exists. A golden or metered test written from the
  wording would look for computations and sites that do not exist. Decision 12's "it is a fragment"
  holds only where the inline record is the root of a template, for example a branch or a function
  body.
- **Recommendation:** Reword the WHEN as "an external component's property is written
  `tab=<Tab title={title} body=<Counter /> />`, so `Tab` is a child tnode of that template, with
  `title` a value hole and the `Counter` an authored hole". Make the THEN "the `title` hole SHALL run
  and write one `SET` of the `Tab` node's `title`, and the counter's `count` SHALL stay `5`". In
  Decision 12, say "it is a stream tnode, or a fragment where it is a template's root".
- **Fix:** The scenario is renamed "A record written with its element inline is a template node, not data" and reworded as recommended: `Tab` is a child tnode of the external component's template, with `title` a value hole and the `Counter` an authored hole; the `title` hole runs and writes one `SET`, and `count` stays `5`. Decision 12 says the inline record is a stream tnode of the template around it, or a fragment where it is a template's root. Open Question 14 uses the same wording.

- **Verification (round 4):** Verified (round 4). The scenario now names `Tab` as a child tnode of the external component's template, with `title` a value hole and the `Counter` an authored hole, and requires only that the `title` hole run and write one `SET` while `count` stays `5`. This matches `ir-templates` (a construction written as a property value is a child template node) and the derivation (`templates.rs:418-422`, `600`: `Tab` holds an authored child, so it is a node and is included as a stream tnode, not folded as an inline record). The `title` hole is therefore its own computation; the RF10 whole-record rule covers only inline-record tnodes and does not apply. Decision 12 now says "a stream tnode of the template around it, or a fragment where it is a template's root (a branch or a function body)", and Open Question 14 says "a node of a template". Both agree with the scenario and the fragment rule.
## Questions
- Is `add-type-keys` required before this change is archived, or may keyed rows move to a later
  change (RF16)?
- Should `nx-value-stream` become a published crate (RF1), or should the session live in a crate
  that is not published?
- For RF12: should handlers between flushes see the environment the last flush computed, or a fresh
  one?

Answers (author, 2026-12-03): each is written into the spec and listed as an open question for Bret
in `design.md`.
- `add-type-keys` is a prerequisite of archiving this change. If it will be late, the keyed text moves
  into it before archive (RF16, Open Question 1).
- `nx-value-stream` becomes the fourth published runtime crate, in stage A (RF1, Open Question 11).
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

## Verification Summary (2026-12-03 06:15)
- Checked against commit `e64945c4`. `OPENSPEC_TELEMETRY=0 openspec validate add-reactive-template-runtime --strict`
  passes. A trial `openspec archive --yes` in a scratch copy archives: +32, ~15, -20 across nine
  specs. `openspec validate --specs --strict` on the result fails only the 19 specs that already
  fail on the branch.
- Verified: RF1-RF3 and RF5-RF25 (24 findings).
- Reopened: RF4. The identity path names no component, template or creating scope, so the rebuild
  model would carry one component's state to another at the same position.
- New: RF26, RF27 (Medium) and RF28 (Low). RF26 is about fragments and component instances inside
  data now that data is replaced whole; RF27 is about when the rebuild model rebuilds, given RF12's
  rule between flushes.
- The new `package-release-automation`, `component-action-handlers`, `sdk-wasm` and tombstone deltas
  match their main requirements outside the intended changes, and introduce no contradiction I
  found. Deep forcing of handler results removes the upward flow of live fragments and leaves no other
  upward channel.

## Verification Summary (2026-12-03 06:40, round 2)
- Checked against commit `0170aa0b`. `openspec validate add-reactive-template-runtime --strict` passes.
  A trial `openspec archive --yes` in a scratch copy archives (+32, ~15, -20), and
  `openspec validate --specs --strict` on the result shows only the 19 failures the branch already has.
- Verified: RF4, RF26 (the rule), RF27, RF28.
- New: RF29 (Medium, High confidence): the two record scenarios use a construction that the
  derivation and the fragment rule make a fragment, not data. RF30 (Low, Medium confidence): a
  sentence in Decision 12 overstates when state survives.

## Verification Summary (2026-12-03 07:05, round 3)
- Checked against commit `d3b831e8`. `openspec validate add-reactive-template-runtime --strict` passes.
  A trial `openspec archive --yes` in a scratch copy archives (+32, ~15, -20), and the archived specs
  show only the 19 failures the branch already has.
- Verified: RF29, RF30.
- New: RF31 (Low, High confidence): the inline scenario's wording treats a child tnode as a hole whose
  value is a fragment. The required outcome is correct.

## Verification Summary (2026-12-03 07:20, round 4)
- Checked against commit `b100b677`. `openspec validate add-reactive-template-runtime --strict` passes.
  A trial `openspec archive --yes` in a scratch copy archives (+32, ~15, -20), and the archived specs
  show only the 19 failures the branch already has.
- Verified: RF31. No new findings.
- Status: all 31 findings (RF1-RF31) are verified; none is open.

## New Findings Discovered During 2026-12-04 05:05 Review (stage A implementation)

**Scope:** the stage A implementation, `git diff 0507bad3..35e86a30`: tasks 0–3 as now written
(`nx-value-stream` published; the construction resolver and link checks; the Meter and guards; the
build path, `render_once`, the first batch, the build goldens and the build model), and the moves of
3.1, fragment equality and the wasm run of 3.13. Read: `crates/nx-ir-runtime/src/session/*`,
`eval.rs`, `environment.rs`, `normalize.rs`, `value.rs`, `stored.rs`, `program.rs`,
`crates/nx-ir/src/construct.rs` and `templates.rs` (resolver caching, link checks),
`crates/nx-value-stream/src/producer.rs` (for duplication), `tests/session_scripts.rs`,
`crates/nx-api/tests/codegen/ir_session_tests.rs`, the packaging scripts and workflows. Stages B and C
are out of scope.  
**Runs:** `cargo test -p nx-ir-runtime --features metered --lib session` passes (5 tests, including
`every_corpus_root_builds_what_the_model_builds`). Four throwaway probe tests (not committed) in
`ir_session_tests.rs` compared `render_once`/`start` with `evaluate_function` and
`initialize_component`; their results are quoted below.  
**Moves:** moving 3.1 (arena, cells, owners, prop cells, emit table) and fragment equality to stage B is
sound: nothing in a build reads a cell or compares two fragments. Moving the `wasm32-wasip1` run to
10.2a is sound too: no wasm host can start a session before 10.2, and the native small-stack test
covers the budget's measurement. RF35 asks for one task that the moves leave out.

### ✅ Verified - RF32 A top-level value that is a fragment is reused across environments, so it renders the wrong environment
- **Severity:** High
- **Confidence:** High (reproduced)
- **Location:** `crates/nx-ir-runtime/src/eval.rs:1343` (`DeclarationKind::Value` goes through
  `self.derived(...)`), `session/engine.rs` `fragment()` (captures `machine.captured_overrides()`)
- **Evidence:** in the engine, `let label = <span>{env.mode}</span>` evaluates to a fragment that reads
  nothing, so the kept result of `label` records no environment read and is reused under every
  provide. The fragment's captured `environment` is the one of the first read. Probe:
  `let page() = <div>{provide env.mode="a" { label }}{provide env.mode="b" { label }}</div>`.
  `evaluate_function` gives spans `a`, `b`. `render_once` and `start` agree with each other and give
  `a`, `a`. With `{label}{provide env.mode="b" { label }}` the engine gives `light`, `light`. The
  corpus has no top-level element value read under two environments, so the model test cannot see
  this.
- **Recommendation:** a derived result that is, or holds, a fragment must not be reused where the
  environment it captured differs. Either do not keep it, or count the captured environment as a read
  of every layer it holds. Add the probe as a build test, and add a top-level element read under two
  provides to a corpus program so the model checks it.
- **Fix:** A kept derived result that is, or holds, a fragment is no longer kept under the engine (`reuse.rs` `derived`, `value.rs` `holds_fragment`), so each use evaluates the value in its own environment. Regression test `a_top_level_element_reads_the_environment_of_each_place_it_is_read_in` runs both probes against `evaluate_function`. No corpus program was changed: the existing goldens must stay, so the model does not cover this case and the source test does.
- **Verification:** Checked at 21304ca6. Under the engine, `reuse.rs` `derived` no longer keeps a result for which `holds_fragment` is true, so each use is evaluated again (and is a derived run). `a_top_level_element_reads_the_environment_of_each_place_it_is_read_in` passes and holds both of my probes against `evaluate_function`. The same path covers environment defaults, entry-module provides and formulas. `holds_fragment` recurses with no stack check, but it walks only values the program built itself, which the evaluator's budget already bounds.

### ✅ Verified - RF33 `==` forces only its two operands, so lists or records that hold fragments compare unequal
- **Severity:** High
- **Confidence:** High (reproduced)
- **Location:** `eval.rs` `eval_equality` (forces `left` and `right` only); `value.rs` `values_equal`
  (no `Fragment` arm, so it falls through to `false`); `update.rs:107`
- **Evidence:** `let pair() = { <b /> <i /> }` and `let eqSeq() = <p>{pair() == pair()}</p>`:
  `evaluate_function` gives `true`, and the engine gives `false`. The same holds for a record
  field or list item that holds a fragment, including the data of a forced fragment that captured a
  fragment-valued slot. The spec says that a comparison by `==` or a pattern forces what it needs, and
  that the build model equals every first batch. Equality is wrong here, and nothing reports a
  failure.
- **Recommendation:** force fragments as `values_equal` and `records_equal` meet them (at any depth),
  or deep-force both operands before comparing. Apply the same rule wherever `values_equal` is reached
  (patterns, `update.rs`). Add a build test for a list and a record that hold elements.
- **Fix:** `==`, `!=`, a pattern compared by equality and the record intrinsics now force every fragment their operands hold, at any depth (`eval.rs` `force_deep`). Regression test `equality_reads_the_elements_a_list_or_a_record_holds` covers a list and a record, equal and unequal, against `evaluate_function`.
- **Verification:** Checked. `force_deep` forces fragments at any depth of lists and records, for `==` and `!=`, for patterns compared by equality (a typed record pattern still matches by its type alone) and for the record intrinsics. `equality_reads_the_elements_a_list_or_a_record_holds` passes. A handler's capture is compared as it stands, which matches the spec's deep-forcing of handler results being stage B's.

### ✅ Verified - RF34 A host-supplied component descriptor is rendered without normalizing its props
- **Severity:** Medium
- **Confidence:** High (reproduced)
- **Location:** `session/engine.rs:1230-1270` `descriptor()` (props read by name, missing ones become
  `empty`, nothing checked)
- **Evidence:** `component <Card title:string = "dflt" />` with
  `let host(x: object) = <section>{x}</section>`. With root argument `{ "$type": "Card" }` the engine
  renders `<div/>` with no content, where `initialize_component` gives `"dflt"`. With
  `{ "$type": "Card", "title": 5 }` the engine renders `5`, where the lifecycle refuses with
  `nx-ir-boundary-type`. Descriptors the program builds are already normalized by construction. Root
  arguments, and later dispatch values and host effects, are untrusted, so they skip the boundary
  checks and default evaluation. They also disagree with the build model, which runs the lifecycle.
- **Recommendation:** in `descriptor()`, normalize the props the way `normalize_props` does (checks,
  defaults, handler props split off) whenever the descriptor did not come from a construction the
  engine evaluated, or always. Check `$env` entries as `check_captured_overrides` does. Add the two
  probes as build tests.
- **Fix:** `descriptor()` normalizes the props of every descriptor the engine did not just build from its construction: unknown fields refused, props checked, defaults evaluated in the instance's environment, handler properties split off, and `$env` entries checked with `check_captured_overrides`. Regression test `a_descriptor_a_host_supplies_is_normalized_as_props_are` holds both probes, an unknown field and a foreign `$env` entry.
- **Verification:** Incomplete. The props are now checked with `normalize_fields`, `split_handler_properties` and `check_captured_overrides`, and the two original probes are tests. But the boundary (`normalize_props`) also runs `resolve_parent_handlers`, and `descriptor()` does not. That step refuses an `ActionHandler` record under no parent instance with `nx-ir-boundary-field`. Probe (not committed): `component <Card x:object />`, where a root function places a host-supplied `{ "$type": "Card", "x": { "$type": "ActionHandler", "action": "Card", "token": "h1-1" } }`. The engine renders the handler record as data, an open record typed `ActionHandler`, so a host-shaped fake handler reaches the output. With the same props, `initialize_component` and a `Card` root session both refuse. The fix should run `resolve_parent_handlers` with no parent on the supplied fields (or an equivalent check), and add this probe to `a_descriptor_a_host_supplies_is_normalized_as_props_are`. A smaller point: a descriptor from forced data, which ordinary construction already normalized, is now normalized a second time. That is harmless, but the doc comment says otherwise.
- **Fix (round 2):** `descriptor()` now runs the boundary's `resolve_parent_handlers` with no parent on the supplied fields (`without_handler_records`), before the handler properties are split off, so an `ActionHandler` record at any depth is refused with `nx-ir-boundary-field`. The reviewer's probe is in `a_descriptor_a_host_supplies_is_normalized_as_props_are`, with the same props given to a component root. The doc comment and the implementation note now say a descriptor from forced data is normalized a second time.
- **Verification (round 2):** Checked at 8042372b. `without_handler_records` runs the boundary's own `resolve_parent_handlers` with no parent on the supplied props before handler properties are split off, so the descriptor path now applies every rule of `normalize_props`, the parent lookup included. My probe is in `a_descriptor_a_host_supplies_is_normalized_as_props_are` and fails with `nx-ir-boundary-field`, as the component root does. I also confirmed that an `ActionHandler` record passed directly as a function root's argument and placed as data renders the same in `evaluate_function` and in the engine, so no rule differs there. The doc comment now names the second normalization of forced data.

### ✅ Verified - RF35 The build reads hole values by field name from a stream node built as a record, against "The reactive path addresses fields by index", and no stage B task replaces it
- **Severity:** Medium
- **Confidence:** High
- **Location:** `session/engine.rs:1046-1135` `instance()` (`eval_plain` of each stream node's
  construction, then `get_field(&record.fields, &shape.name)`); `TypeTable::index` (linear name
  search per data field); `element()` (`schema.element_field(key, field)` by name); design.md
  "Implementation notes" ("A stream node's holes are run by evaluating its construction one level
  deep")
- **Evidence:** the requirement says that a stream node SHALL NOT be built as a record value, that no
  field is looked up by name or hashed by name on the path from a hole to an op, and that a data
  record's fields map through a table built once. The implementation note admits the interim design
  and says that stage B replaces it with one computation per hole. But no task in sections 4–6
  names that replacement. 4.1 records reads, and 3.1 adds cells. The scenario test (9.4) is in stage
  C, so the gap can survive to archive unnoticed. The one-level evaluation also runs every hole of a
  node before any is placed, which per-hole computations will not do. For example, a failing hole
  after a placed one fails the whole node first, where the per-hole engine fails it later, so the
  bytes and the op order of stage B are not yet constrained by anything stage A tests.
- **Recommendation:** add an explicit stage B task: "instantiate by one computation per hole, holes
  addressed by stream field index; delete the one-level construction evaluation and the by-name
  reads". State in the implementation note that "The reactive path addresses fields by index" is not
  met in stage A. Keep `TypeTable` as an index table keyed by the name's interned id, or note it as
  deferred under Decision 16.
- **Fix:** Added stage B task 4.0 (one computation per hole by stream field index; delete the one-level evaluation, the by-name reads and `TypeTable::index`). The implementation note now says the requirement is not met in stage A and names the one visible difference. The build was not reworked.
- **Verification:** Checked. Task 4.0 names the replacement (one computation per hole, by stream field index; delete the one-level evaluation, the by-name reads and `TypeTable::index`). The implementation note says the requirement is not met in stage A, and names the one difference that is visible before stage B. That is the agreed outcome, since stage A was not to be reworked.

### ✅ Verified - RF36 The environment rule in the implementation notes contradicts the spec for content a parent builds and a child places
- **Severity:** Medium
- **Confidence:** High
- **Location:** design.md "Implementation notes", "Environment by position" (a fragment's holes run in
  the environment it was made in); `engine.rs` `instance()` (`in_environment(fragment.environment)`);
  test `content_reads_the_environment_it_was_written_in_and_a_component_the_one_of_its_place`;
  specs/reactive-runtime "Every position has an environment…" (layers 2–4, and line 481: "Content a
  parent built and a child placed SHALL therefore read the child's provide scopes around the
  place"); design Decision 8 (layers 2–4)
- **Evidence:** in `<Box><b>{env.mode}</b></Box>`, where `Box` places its content under
  `provide env.mode="box"`, the test asserts that `b` reads `"page"`, the environment it was made in.
  The requirement's layer list makes a template instance's environment its position's: provide
  scopes around it, the stamps on its fragment, then the place. The quoted sentence says content
  reads the child's provide scopes. The implementation follows ordinary evaluation, which is what the
  build model checks. So the spec and its own build model disagree, and the note resolves this
  silently in the model's favour. Stage B's override cells and reader marking are defined by the
  spec's rule, so this has to be settled before 4.7.
- **Recommendation:** decide which rule holds. If it is made-in for template instances and place for
  component bodies (the implementation), rewrite the layer list, line 481 and Decision 8, and add a
  scenario with a plain element in content. Otherwise change the engine, the test and the model's
  expectation.
- **Decision (2026-12-04):** the owner decided it in `place-scoped-environment` (#95, merged into `feature/template-runtime` as `a6498942`): markup reads the environment where it is placed, in ordinary evaluation too. So the spec's rule holds, and the engine, the test and the model's expectation change, which is the finding's second recommendation.
- **Fix:** The branch merges #95, and the engine follows it. `instance()` and `component_fragment()` run a fragment's holes in the environment of its place (the placing instance's, with the fragment's stamps inside) and no longer in the one it was made in; the fragment keeps `around`, the overrides written around it, for the handlers its holes make. A fragment whose root is a record or a union case is data and keeps the environment it was made in. Forced markup is evaluated in the environment of the operation, a state default is settled when its component starts, an `envContent` node yields its body's fragment, and a markup formula a host supplies is placed as a fragment. The test is now `markup_reads_the_environment_of_its_place` and expects `"box"` in the `b`, with a top-level value, a helper function's result and a record's field placed under `Box`'s provide; `a_handler_in_placed_markup_captures_the_overrides_where_it_was_written` pins the handler's side. The build model needed no rule of its own: ordinary evaluation now places markup, and 424 of 455 corpus roots build what the model builds, with 29 failing alike and the same two it cannot express. The implementation note "Environment by position" is rewritten, Decision 8 and the spec's "Every position has an environment…" state the rule with scenarios for a plain element in content and a piece held by a top-level value, and design.md, "Changes from `place-scoped-environment`", records all eighteen items of #95's list. What stage B owes for it is in tasks 4.2, 4.7, 4.9, 5.1 and 5.2.
- **Verification (2026-12-04 20:01):** Checked at `17e97c62`. `instance()` and `component_fragment()` run a markup fragment's holes in `environment_at(stamps)`, the placing instance's environment with the fragment's stamps inside, and pass `around` as what handlers capture. A record- or union-rooted fragment uses `environment_of()`, which is the environment it was made in (`made_in()`). `markup_reads_the_environment_of_its_place` expects `"box"` for the plain `b`, the top-level `let`, the helper result and the record field, and pins the `text` and `choice` cases of Decision 1c. The model test over the corpus passes: 424 build alike, 29 fail alike, and the same 2 roots cannot be expressed. The note "Environment by position", Decision 8 and the spec's position rule with its new scenarios agree with the engine. The handler side is pinned only for an empty capture (RF48). Equality-compared patterns and record intrinsics still force markup outside the force list (RF45), but that is a separate defect, not part of this rule. `ir_session_tests` (26) and `nx-ir-runtime --features metered` pass.

### ✅ Verified - RF37 Fuel leaves out events the Meter table defines, and the goldens pin the incomplete count
- **Severity:** Medium
- **Confidence:** High
- **Location:** `session/meter.rs` (`derived_run` is never called anywhere); `engine.rs`
  `component()` (no hole run for the body); `engine.rs` `root()` (no hole run for the root
  entrypoint's body); `Class` table (no override computations); `specs/value-stream/runtime/**/*.expected.json`
  (`"fuel"`)
- **Evidence:** the requirement's table charges a derived run for every top-level value, default and
  entry-module provide evaluated, and a hole run at the `node` site for a component's body and the
  root entrypoint's body (scenario "A component body that is an `if` has a node site"). It also says
  that fuel "SHALL be a function of the images, the inputs and what the session holds, so two
  runtimes stop at the same event". The build charges none of these, and loop iterations in a body
  fall to the component's site instead of the body's node site. The implementation note lists only
  instantiation, component, call and iteration. The goldens record `fuel` (for example 78 for
  `design-tokens-theme root`), so stage B will rewrite every golden, and a second runtime reading the
  spec would disagree now.
- **Recommendation:** call `derived_run` from `evaluate_derived` and the provide and default paths
  when metered, and charge the body hole run in `component()` and `root()` at the body's node site
  (entering that site for iterations). Add a corpus fuel test that counts each event kind. Otherwise,
  drop `fuel` from the goldens until stage C and say so in the implementation note.
- **Fix:** The build now charges a derived run for each top-level value, default and entry-module provide evaluated (`evaluate_derived`), a hole run at the `node` site of a component's body and of the root entrypoint's body, and a hole run at the `node` site of an override's value and of a formula. Loops in a component body are charged to the body's node site. The goldens were regenerated: only `fuel` changed in the 19 `.expected.json` files, and no `.nxcs` byte. Test `fuel_counts_derived_runs_bodies_and_overrides` counts each kind; the implementation note lists them.
- **Verification:** Checked for what the finding named. `derived_run` is charged in `evaluate_derived` for values, environment defaults and entry-module provides, and a kept result that is reused is no event. The component body and the root body are one hole run each at their node site, and loops in a component body take the body's site. `fuel_counts_derived_runs_bodies_and_overrides` passes. The regenerated goldens change only `fuel` in 19 `.expected.json` files, no `.nxcs` changed, and `session_scripts` passes. The override part of the fix does not follow the spec's table, though: see RF43.

### ✅ Verified - RF38 Placed holes at call depth 0 make the engine succeed where the build model fails, which the spec's comparison rule does not allow
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Location:** `engine.rs` `placed_cx`; design.md "Implementation notes" ("A placed fragment's holes
  run at call depth 0"); specs/reactive-runtime "The session is validated against ordinary
  evaluation" (the build model "SHALL be compared with every first batch")
- **Evidence:** `let deep(n: int) = { if n > 0 { <div>{deep(n - 1)}</div> } else { <i /> } }` with
  `n = 150`: `evaluate_function` fails with `maxCallDepth` 100, and `Session::start` succeeds. The
  reading agrees with the guard text ("to each computation's run"). But `compare()` reports "only the
  model fails" for any such root, and the spec has no exception. The corpus has no such root, so the
  test passes.
- **Recommendation:** state in the requirement that the model's call-depth failures are not compared
  where the engine runs holes as separate computations. Teach `compare()` that rule, and add the
  probe as a test.
- **Fix:** The requirement now says a build model that fails naming `maxCallDepth` is not compared. `compare()` accepts that failure from the model alone (`Compared::ModelNestsCalls`) and nothing else. Test `output_nested_through_calls_is_bounded_by_the_instance_depth_and_not_the_call_depth` holds the probe (110 levels, since `serde_json` reads at most 128).
- **Verification:** Checked. The requirement now excepts a build model that fails naming `maxCallDepth`. `compare()` accepts that failure only when the session builds (`ModelNestsCalls`). When both fail, the codes are still compared, so the code is stricter than the sentence. The exception is principled: the model is one evaluation, while the engine runs holes as computations of their own, bounded by the instance depth. It could be worded "…SHALL NOT be compared when the session builds" to match the test exactly. Optional.

### ✅ Verified - RF39 The engine's encoder copies the reference producer's value rules instead of sharing them
- **Severity:** Low
- **Confidence:** High
- **Location:** `session/encode.rs` `resolve_type`, `resolve_case`, `type_static`, `Encoder::ty`,
  `Encoder::template`; `crates/nx-value-stream/src/producer.rs:375` `resolve_type`, `type_record`,
  `meet_type`, `type_entry`
- **Evidence:** `resolve_type` is identical to the producer's, and the type-numbering walk (union and
  action types first, the "names itself" cycle error) is repeated. The requirement says the session
  "shares the wire encoder and the value rules with" the reference producer. The two copies must
  agree byte for byte, and only the mirror's read-back is compared, not the numbering.
- **Recommendation:** move `resolve_type`, `resolve_case`, static typing and the type-entry walk into
  `nx-value-stream` as functions over `Schema`, and use them from both. Alternatively, add a test that
  the session's first batch equals the reference producer's bytes for the corpus roots where the
  order of first use is the same.
- **Fix:** `resolve_type`, `resolve_case`, the type-numbering walk and the type entry moved to `nx-value-stream` as `Schema::resolve_type`, `Schema::resolve_case`, `Schema::send_type` and `Schema::type_entry` over a small `TypeIds` trait. The session's encoder and the reference producer both call them and neither keeps a copy. All goldens are byte-identical.
- **Verification:** Checked. `Schema::resolve_type`, `resolve_case`, `send_type` and `type_entry` in `nx-value-stream` are used by both the session's encoder and the reference producer, and neither keeps a copy. `type_static` (static entries from the derivation) is still the engine's own, which is acceptable because the producer has no counterpart. `nx-value-stream` tests and `session_scripts` pass, and no `.nxcs` byte changed.

### ✅ Verified - RF40 The two roots the model "cannot express" are checked only against the engine itself, by matching error text
- **Severity:** Low
- **Confidence:** High
- **Location:** `session/model.rs:80-88` (`inexpressible` matches `contains(UNPARENTED_HANDLER)`),
  `:433` (`<= 2`)
- **Evidence:** both classifications are justified. The bare lifecycle resolves handler records only
  through a parent instance, and it renders only an entry module's components. I checked
  `design-tokens-theme root` by hand against `results.json` (`accent`, `accent#rootDark`,
  `buttonText#rootDark`), and the engine's colors are right, so nothing is masked today. But for
  these roots the only check is `render_once` against `start`, which is the same code. Linked-module
  components (`component_named` picks the first module that declares the bare name) have no oracle
  at all. The classification keys on an English message substring.
- **Recommendation:** match on a diagnostic code rather than message text. Give the model a way to
  express both roots: drop handler records under no parent (a root's handlers are effects) and
  render a linked component with the entry's root environment. Alternatively, pin both roots'
  values in a hand-checked test.
- **Fix:** The model now finds both cases itself before it calls the lifecycle and reports each with a code of its own (`model-unparented-handler`, `model-linked-component`); no message text is read. The corpus test names exactly the two roots, and `the_roots_the_model_cannot_express_build_these_values` pins each root's value against the source (`handlers`) and the corpus's recorded results (`design-tokens-theme`). The model was not extended to express them.
- **Verification:** Checked. The model raises its own codes (`model-unparented-handler`, `model-linked-component`) before it calls the lifecycle, and no message text is read. The corpus test asserts exactly the two roots. `the_roots_the_model_cannot_express_build_these_values` pins `handlers root` from the source, and `design-tokens-theme root` from `results.json` entries that ordinary evaluation produced. It passes under `metered`.

### ✅ Verified - RF41 Root environment values are not measured against `max_input_size`
- **Severity:** Low
- **Confidence:** Medium
- **Location:** `session/mod.rs:39-43` (measures `arguments` only); `SessionOptions::max_input_size`
  docs ("root arguments, root environment values and dispatch values")
- **Evidence:** the guard requirement lists root environment values as input, and the option's
  doc says so too, but `build()` measures only the arguments. The value-evaluation APIs do not
  measure the environment either, so this may be inherited.
- **Recommendation:** measure the environment's host values in `build()` (and later in
  `set_environment`), or narrow the requirement and the doc. Add `maxInputSize` to the script option
  names.
- **Fix:** `build()` measures the root environment's host values with the arguments, as one input. `maxInputSize` is a script option name (runner and README). Test `root_environment_values_count_against_the_input_limit`.
- **Verification:** Checked. `build()` measures the root environment with the arguments as one input. `maxInputSize` is a script option and is documented in the README. `root_environment_values_count_against_the_input_limit` passes for `render_once` and `start`.

### ✅ Verified - RF42 Every call re-derives its templates and clones the program's schema
- **Severity:** Low
- **Confidence:** High
- **Location:** `engine.rs` `Engine::new` (`statics.schema.clone()`, empty `streams`, `tables`,
  `captures`); `Statics::build` (derives every template of every module in HTML up front, and keeps
  `to_artifact()` copies of all images)
- **Evidence:** task 3.3 and Decision 16 say templates are derived, and field indexes resolved, once
  at first use. Here `Statics` derives everything once per program (to classify nodes), and then each
  `render_once` or `start` derives each template it uses again, rebuilds type tables, and copies the
  whole schema. That is harmless for one session, but `render_once` is meant as a cheap call.
- **Recommendation:** keep the HTML derivations and `StreamInfo`s from `Statics` and share them
  (`Arc`). Derive only element types added per call into an overlay, or note the per-call cost in the
  implementation notes.
- **Fix:** `Statics` now holds every template's HTML derivation and `StreamInfo` (`Arc`), shared by every call; a call derives only what it meets in another namespace. The per-call schema copy and type tables remain and are noted in the implementation notes.
- **Verification:** Checked. `Statics` holds every HTML derivation as an `Arc<Stream>`, shared by every call, and a call derives only for SVG and MathML. The schema copy per call and the type tables per call remain, and the implementation notes say so. That is what the finding allowed.

## Questions (2026-12-04 review)
- RF36: which environment does a plain element in content read when another component places it, the
  one it was made in or the one of its place? The spec says the place, and the engine and model say
  made-in.
  - **Answer (2026-12-04):** the place. The owner decided it in `place-scoped-environment` (#95),
    for ordinary evaluation as well, so the engine and the model now say the place too. See RF36.
- Element field indexes come from the order in which the engine first types an element's fields (see
  `element()`). Is that order specified anywhere a second runtime can follow, since the goldens pin
  it?
  - **Answer:** yes for everything the goldens pin. An element type starts with the tag's merged
    shape, which `value-stream` specifies from the images (modules in link order, each module's
    shape as its templates section lists it). `element()` appends only a property outside that
    shape, in the order the record holds its properties, as the reference producer does. See
    design.md, Implementation notes.
  - **Verification (2026-12-04 06:00):** I accept the answer. A program-built element record carries only properties that some module writes for its tag, so every field index comes from the merged shapes, which a second runtime reads from the images. Only a host-supplied element record can append, and no golden holds one. The append order for such records has no test; a golden with one would pin it.

## Summary (2026-12-04 review)
- Stage A is substantial and mostly sound: packaging for four crates, the cached resolver (linear
  over image cells), link checks with a test per assumption, the guards with defaults and limit
  names, the first batch, both mirrors over the goldens, and a model comparison over 418 roots that
  passes under `metered`.
- Two High findings are wrong output with no failure: a kept top-level fragment is reused across
  environments (RF32), and `==` on lists or records of elements is `false` (RF33). The corpus does
  not exercise either case, which is why the model test passes.
- The Medium findings: untrusted descriptors skip prop normalization (RF34); the interim by-name
  instantiation has no stage B task to replace it (RF35); the environment rule for content is decided
  against the spec text without a spec change (RF36); and fuel omits several event kinds that the
  goldens now pin (RF37).
- New: RF32–RF42 (2 High, 4 Medium, 5 Low).

## New Findings Discovered During 2026-12-04 06:00 Verification

### ✅ Verified - RF43 Fuel charges every override value and every formula evaluation, which the Meter table does not define, and the goldens now pin it
- **Severity:** Low
- **Confidence:** High
- **Location:** `environment.rs` `eval_overrides` (`node_run` around every value and bundle override
  of every `envProvide` and `envUpdate`), `eval_formula` (`node_run` each time a formula is computed);
  design.md "Implementation notes" (hole-run bullet); specs/reactive-runtime "The engine is specialized
  at build time over one Meter" and "Every position has an environment…"
- **Evidence:** the spec makes an override a computation only for a provide *scope*, an `envProvide` at
  a block position. An `envProvide` that is not at a block position "SHALL be evaluated inside its
  computation as ordinary evaluation evaluates it", which is no event of its own. The same holds for
  `envUpdate`. A formula override's computation is the one that captures the formula. The formula
  itself "is computed inside the computation that makes the read", and its reads are that
  computation's, so computing it is no event. The fix charges the opposite way: one hole run per
  override value or bundle of any provide or update, none for capturing a formula, and one per
  formula evaluation. `fuel_counts_derived_runs_bodies_and_overrides` covers only a provide at the
  root body, where the two rules agree. The regenerated `fuel` values in the goldens bake in the
  difference wherever a provide inside an expression, an `envUpdate` or a formula is evaluated.
- **Recommendation:** charge a hole run at the value's node site only where the `envProvide` is a
  provide scope (its node is classed as a block position, or it is a body). Charge a formula override's
  capture there too, and stop charging formula evaluation. Alternatively, amend the Meter table and the
  implementation note to the rule as implemented. Add `fuel` tests for a provide inside an expression,
  for `envUpdate` and for a formula read twice, then regenerate the goldens.
- **Fix (round 2):** Overrides are charged only for a provide scope: an `envProvide` classed as a hole expression or a block position, or one that is the body of a component or of the root entrypoint, outside any forced fragment (`Engine::provide_scope`). There each override is one hole run at its value's node, including the capture of a formula. Any other `envProvide`, every `envUpdate` and every formula evaluation is no event. `fuel_counts_derived_runs_bodies_and_overrides` now covers a provide that is a hole's expression, one inside an expression, a bundle provide inside an expression and a formula read twice. Four goldens changed, in `fuel` only; no `.nxcs` byte changed. The implementation note states the rule.
- **Verification (round 2):** Checked at 8042372b for what the finding named. Formula evaluation is no event, and a formula's capture is charged in a provide scope. `envUpdate` and a provide inside an expression charge nothing, and forced fragments never count as scopes. The new `fuel` cases pass, and four goldens change in `fuel` only. `session_scripts` and the corpus model test under `metered` pass. One part of the new scope test is too broad: see RF44.

## Verification Summary (2026-12-04 06:00, stage A fixes)
- Checked against commit `21304ca6`. Targeted runs pass: `cargo test -p nx-ir-runtime --features
  metered --lib session` (6 tests, including the corpus model test and the inexpressible-roots
  pins), `--test session_scripts`, `cargo test -p nx-value-stream`, and the 21 `ir_session_tests` in
  `nx-api`. No `.nxcs` golden changed.
- Verified: RF32, RF33, RF35, RF37, RF38, RF39, RF40, RF41, RF42 (9). I accept the answer on the
  order of element field indexes.
- Reopened: RF34. The descriptor path skips the boundary's refusal of `ActionHandler` records
  under no parent instance (reproduced).
- Still open by decision: RF36.
- New: RF43 (Low). The new override and formula fuel charges do not follow the spec's Meter table.

## New Findings Discovered During 2026-12-04 06:30 Verification

### ✅ Verified - RF44 A recursive call of the root function treats the provide at its body as a provide scope, so fuel is overcharged per level
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Location:** `session/engine.rs` `provide_scope` (`root_body == Some((cx.module, node))`), and
  `root()` (`root_body` set once for the whole build)
- **Evidence:** `provide_scope` treats an `envProvide` as a scope when its node is the root function's
  body node. It checks the node only, not whether this evaluation is the root call. When the root
  function calls itself from a hole, the nested call's body is part of that hole's computation and is
  no event under the Meter table, but it is still charged. Probe (not committed):
  `let page(n: int) = { provide env.mode="d" { <div>{if n > 0 { page(n - 1) }}</div> } }` spends fuel
  4, 9 and 14 for `n` = 0, 1 and 2. Each level costs the call, the branch, the instantiation and the
  hole, which is 4, and the extra unit is the nested provide's override. A component's body has no
  such problem, because a component body is only ever evaluated as an instance's body.
- **Recommendation:** treat the root body as a scope only for the root invocation, for example by
  clearing `root_body` once `invoke_by_name` has entered the body, or by matching on the call depth
  (`cx.depth == 0`) as well as the node. Add the probe to `fuel_counts_derived_runs_bodies_and_overrides`.
- **Fix:** `provide_scope` treats the root function's body as a scope only at call depth 0, which is the root's own invocation; a call of the root function from a hole runs at depth 1 or more. The probe is in `fuel_counts_derived_runs_bodies_and_overrides`: `page(0)`, `page(1)` and `page(2)` spend 4, 8 and 12. No golden moved.
- **Verification:** Checked at 014425fa. `provide_scope` now also requires `cx.depth == 0`. Only the root's own invocation runs its body at depth 0, since a call made from a hole runs at depth 1 or more, and forced fragments are never scopes. My probe is in `fuel_counts_derived_runs_bodies_and_overrides` and now gives 4, 8 and 12, which is the Meter table's count. `session_scripts` passes, and no golden changed.

## Verification Summary (2026-12-04 06:30, round 2)
- Checked against commit `8042372b`. Targeted runs pass: `cargo test -p nx-ir-runtime --features
  metered --lib session`, `--test session_scripts`, and the 21 `ir_session_tests` in `nx-api`.
- Verified: RF34, RF43.
- Still open by decision: RF36.
- New: RF44 (Low). A recursive root call's body is charged as a provide scope.

## Verification Summary (2026-12-04 06:45, round 3)
- Checked against commit `014425fa`: RF44 verified. No new findings. RF36 stays open by decision; every
  other stage A finding (RF32-RF35, RF37-RF44) is verified.

## Fix Summary (2026-12-04, after `place-scoped-environment`)
- RF36 is Fixed and waits for verification. The owner's decision came with #95: markup reads the
  environment where it is placed. The branch merges `feature/template-runtime` at `a6498942`, the
  engine runs a fragment's holes in the environment of its place, and the test, the model, the
  implementation note, Decision 8 and the spec text agree on that rule.
- The same commits apply the eighteen items of #95's "Changes #92 needs". design.md, "Changes from
  `place-scoped-environment`", says where each landed: spec deltas, stage A code and tests, or a
  task of stage B or C.
- Runtime goldens: `design-tokens-theme` `root` moved in `fuel` only (101 to 104), and no `.nxcs`
  byte of an existing golden changed. New goldens: `environment-placed-handlers` `Page` and five
  roots of `environment-placed-content`.
- For the verifier: the model comparison now takes a content field that reads back empty and a
  missing one as one value (`session/model.rs`, `without_empty`). An instance's items hole always
  has a value, and the reference producer leaves an unset field out. The implementation notes say
  so. If that should be a rule of the stream format and not of the test, it is a finding.

## New Findings Discovered During 2026-12-04 20:01 Review

Scope: `b859e459` (the merge of `feature/template-runtime` at `a6498942`), `7f285b7c`, `074e8dbf` and `17e97c62`. Reviewed the merge resolution in `eval.rs`, `environment.rs` and `program.rs` with `git show --remerge-diff`, the engine changes in `session/engine.rs`, `session/model.rs` and `session/mod.rs`, the new tests, the design table "Changes from `place-scoped-environment`", and the spec deltas for items 1-18. `openspec validate --strict` passes. The merge keeps both sides correctly: `in_environment` and `with_run_environment`, the engine fields beside `running`/`building`, statics beside `has_content`/`content_slots`, and `EnvContent` is routed to `Engine::content` only when an engine is attached. The three judgment calls are sound. Item 6 (the `token` is ignored) and item 18 (a session sends no `$content`) need no change: no path sends a formula, because `place()` turns a `$content` record into a fragment and external descriptors carry no `$env`. For item 13 (the capture is a hole run), the count is right where the node is a hole's expression, but see RF46.

### ✅ Verified - RF45 Record intrinsics and patterns compared by equality force deferred markup that ordinary evaluation leaves as a formula
- **Severity:** Medium
- **Confidence:** High (reproduced)
- **Location:** `eval.rs` `eval_intrinsic` (`self.force_deep(&mut value)` for every argument of `apply`, `merge`, `diff` and `changed`); `eval.rs` `taken_arm` (`force_deep(&mut scrutinee)` when the pattern is a literal or a constant case and the scrutinee is not itself a fragment); design.md Implementation notes, "Equality forces every fragment its operands hold"
- **Evidence:** the spec's force list is a member read, a pattern that tests fields, `==`/`!=`, text and an external argument, and it "SHALL stay the same" as the list of operations that run a markup formula. In `a6498942` ordinary evaluation runs no formula for a record intrinsic or for a literal/constant pattern, because `values_equal` compares the formula as it stands. `force_deep` in the engine evaluates every fragment the value holds. That includes the fragment an `envContent` node yields, which ordinary evaluation keeps as a formula. As a result:
  - The markup is computed in the environment of the operation and not of its place. Probe (not committed): with `let piece(): object = <b>{env.mode}</b>`, `let tab(): Tab = <Tab title="t" body={piece()} />` and `let renamed(t: Tab): Tab = { apply(t, <Tab.Update title="u" />) }`, take `<ViaApply />` = `<Inner piece={renamed(tab()).body} />` and `<Plain />` = `<Inner piece={tab().body} />`. `Inner` places `piece` under `provide env.mode="inner"`, and both are placed under `provide env.mode="outer"`. The session gives `b` = `"inner"` for `Plain`, as the place rule says, but `"outer"` for `ViaApply`. Without the engine, `apply` copies the formula, which then runs at `Inner`'s place.
  - A failure that ordinary evaluation never raises is raised. Probe: `let failing(n: int) = <b tone={env.mode} size={10 / n} />`, `let check(items: object+) = { if items is { "a" => "a" else => "other" } }`, `let page() = <p>{check({ failing(0) failing(1) })}</p>`. `evaluate_function("page")` gives `"other"`; `render_once` and `Session::start` fail with `nx-ir-division-by-zero`.

  The corpus has neither shape, so the model test does not catch it. Where the operation sits under a provide, the result is stamped, which hides the first difference (`provide env.mode="page" { apply(...).body }` agrees with ordinary evaluation).
- **Recommendation:** do not force markup fragments for operations outside the force list. For a record intrinsic, force data fragments and keep each markup fragment as it is, or convert one that came from an `envContent` node into the formula ordinary evaluation captures. For a pattern compared by equality, skip forcing markup fragments at any depth, as the top-level case already does: a markup fragment never equals a literal or a constant case. Keep `force_deep` for `==`/`!=`, where `place_output` runs the formulas anyway. Add both probes as tests that compare against `evaluated()` or the model, and fix the implementation note.
- **Fix:** A fragment an `envContent` node yields is now marked (`Fragment::deferred`, set in `Engine::content`). The record intrinsics and a pattern compared by equality call `force_written`, which forces the fragments ordinary evaluation evaluates where they are written and leaves a deferred one as it is; `force_deep` stays for `==`/`!=` and for settling state defaults. `apply` and `merge` copy a deferred fragment, and `diff` and a literal pattern compare two by computation (`fragments_equal` in `value.rs`: the same construction, equal captures, stamps and around). Both probes are tests in `ir_session_tests.rs`, each compared with `evaluated()`: `a_record_intrinsic_copies_and_compares_deferred_markup_without_running_it` (it also covers `diff` over a piece whose hole would fail) and `a_pattern_compared_by_equality_runs_no_deferred_markup`. The spec's force paragraph says what these operations do and has two scenarios, and the implementation note is rewritten. One difference from formula equality remains and is recorded in the note: a fragment compares every slot it captured, where a formula leaves out locals only a handler body reads.

- **Verification (2026-12-04 21:10):** Checked at `93a801cd`. Both of my probes are now tests that compare with `evaluated()` and pass: the `apply` probe gives `"inner"` like `plain`, and the literal-pattern probe gives `"other"` with no division. `force_written` leaves a fragment marked `deferred` (set only in `Engine::content`) unforced at any depth, so `apply` and `merge` copy it and `diff` and an equality pattern compare it with `fragments_equal`. `force_deep` stays for `==` and for state defaults. The spec paragraph and its two scenarios match. One case the fix does not cover is RF49: a deferred fragment compared with the formula that forcing a data fragment captures. On the noted difference, a fragment compares every captured slot while formula equality leaves out state fields that only a handler reads: I judge it unreachable in stage A, so it is not a finding. Two fragments of one `envContent` node with different handler-only state would have to come from two instances of one component and meet in one comparison. A build gives every instance its defaults, and a value cannot reach a comparison next to a fragment the receiving instance makes at the same node: a state default is settled, so no fragment stays in state. Stage B's narrower captures (handler-only state is referenced live, not copied) remove the difference from the same-fragment test; task 4.1 should say so when it narrows the capture.

### ✅ Verified - RF46 An `envContent` node at a block position is charged as a block and again as a capture, and design.md explains the 101→104 fuel move with three `envContent` nodes where there are two
- **Severity:** Low
- **Confidence:** Medium (counts measured; which reading of the spec holds is a judgment)
- **Location:** `session/engine.rs` `blocks()` and `intercept()` (`Class::Block`) together with `Engine::content`; `specs/value-stream/runtime/design-tokens-theme/main.nx--root.expected.json` (`"fuel": 104`); design.md item 17 row and the merge commit message ("one for each of three `envContent` nodes")
- **Evidence:** the `design-tokens-theme` `main.nx` image has two `envContent` nodes: the root body (node 19) and the body of the `provide env.colorMode=dark` that is items hole 1 of the outer `Box` (node 16). The metered site counts at `6c9a207f` and at `17e97c62` (temporary probe, removed) differ only at those nodes: before, node 17 (the old root body) had 1 hole run; now nodes 19 and 16 have 2 each. That is +3, made of two captures and one block hole run at node 16. Before #95 the provide body was the `Box` construction. It was `Class::Lazy`, which `set_class` does not overwrite with `Block`, so it cost nothing. Now the body is an `envContent` node, which is `Plain` and becomes a `Block`, so it costs a block run and then a capture at the same site. The spec says an `envContent` node "SHALL NOT be a computation ... it is evaluated inside the computation that reaches it". So the provide body's computation is the hole `@17`'s, and the extra unit has no basis: the count should be 103. Even if 104 is intended, the explanation in design.md and the commit is wrong.
- **Recommendation:** decide which is right. Either classify an `envContent` node at a block position as its body would be (no block run, only the capture), so the count becomes 103; or say in the Meter section that an `envContent` node at a block position is also a block, with a scenario. In either case, correct the item 17 row and the "Changes from" text.
- **Fix:** Took the spec's reading. `blocks()` no longer classes an `envContent` node at a block position as a block, so it costs its capture alone, as the construction it wraps cost nothing there before #95. `design-tokens-theme` `root` now spends 103 fuel (golden regenerated; no stream byte moved, and no other runtime golden moved). The spec says an `envContent` node at such a position is no block, and the implementation note on hole runs says the same. The item 17 row now reads 101 to 103, one capture at each of the two `envContent` nodes. The wrong "three" in the message of `b859e459` stays, since the branch is not rewritten.

- **Verification (2026-12-04 21:10):** Checked. `blocks()` skips an `envContent` child, so the node costs only its capture. The `design-tokens-theme` `root` golden is 103 and `session_scripts` passes. That matches my site counts: 101 at `6c9a207f`, plus one capture at each of nodes 19 and 16. The `provided` scenario in `fuel_counts_derived_runs_bodies_and_overrides` still gives 5. The spec sentence and the item 17 row agree. Skipping the push of the child has no side effect, because an `envContent` body is always a single markup construction, which `blocks()` does not descend into.

### ✅ Verified - RF47 The model comparison drops every field that reads back empty, at any depth, which hides differences the stream format distinguishes
- **Severity:** Low
- **Confidence:** High
- **Location:** `session/model.rs` `without_empty` and `compare()`; design.md Implementation notes, "The model comparison takes an empty content field and a missing one as one value"
- **Evidence:** the note justifies this with one case: an external component's items-hole content field (`<Panel>{kept}</Panel>` with `kept` unset). The filter removes every `{"empty": true}` field of every record, on both sides. `value-stream` distinguishes the two in at least one place: "On an update-record type, a field set to `empty` SHALL read back as present and empty, not as absent". The read-back rule that equates them ("none as an absent field") covers only an element's `content`. Also, `records_equal` treats `{f: empty}` and `{}` as different values, so the note's claim that "the two are one NX value" does not hold for the runtime's own equality. The difference is a format rule (how an external component's empty content field is sent or read back), but it is settled in test code.
- **Recommendation:** limit the filter to content fields of component and element types, or better, state the rule in `value-stream`: a component's content field with no items reads back absent, like an element's `content`. Then make the session or the mirror follow it and remove `without_empty`.
- **Fix:** Narrowed. `without_empty_content` drops a field only when it is the content field of a non-element record type, by the content flag of the mirror's type, and reads back empty. Every other field that is empty on one side and absent on the other is a difference again. The model test passes unchanged over the corpus (456 roots: 425 build alike, 29 fail alike, 2 cannot be expressed). The note no longer claims the two are one NX value. Moving the rule into `value-stream`, and then removing the filter, is recorded on task 6.3 for stage B.

- **Verification (2026-12-04 21:10):** Checked. `content_fields` reads `FIELD_FLAG_CONTENT` from the session mirror's types and skips element kinds. `without_empty_content` keys on the tagged read-back's `record` name, the key `HostMirror::read_tagged` writes (`mirror.rs`), and drops only `{"empty": true}` in those fields. Any other empty-versus-absent difference now fails the comparison. The model test passes over 456 roots. Moving the rule into `value-stream` is recorded on task 6.3.

### ✅ Verified - RF48 The handler half of item 2 is pinned only by a test whose capture is empty, so keeping `around` is not shown
- **Severity:** Low
- **Confidence:** High
- **Location:** `session/mod.rs` `a_handler_in_placed_markup_captures_the_overrides_where_it_was_written`; design.md item 2 row
- **Evidence:** the test asserts that both handlers of `environment-placed-handlers` `Page` capture an empty list. In that program, the markup with a handler is written under no provide, so `around` is empty, and so is "capture nothing". A regression that drops `around` (passing `Value::empty()` in `instance()`) would still pass. #95's item 2 asks for the case where the builder writes the markup under `provide env.mode="page"` and a handler in it still reads `"page"` after `Box` places it under `"box"`. That is a non-empty `around`.
- **Recommendation:** add a case where the markup with a handler is written inside a provide in the builder and placed under another body's provide. Assert that the handler's captured list is exactly the builder's override entry, without the placing body's.
- **Fix:** The corpus program `environment-placed-handlers` gains `Box` and a root `Framed`, which writes a `Button` with a handler under `provide env.surface="page"` and gives it to `Box`, which places it under `"box"`. `a_handler_keeps_the_override_it_was_written_under_when_another_body_places_it` (`session/mod.rs`) asserts the handler captures exactly one entry, holding `"page"` and no `"box"`. Passing `Value::empty()` for `around` in `instance()` and `component_fragment()` fails it (checked, then restored). A session script and golden for `Framed` pin the label as `"box"`, and a lifecycle with no batches puts the root in the corpus and the model test. The dispatched read of `"page"` is still task 5.2.

- **Verification (2026-12-04 21:10):** Checked. `Framed` writes the `Button` under `provide env.surface="page"` and `Box` places it under `"box"`. The test asserts exactly one captured entry, holding `"page"` and not `"box"`. As a mutation test, I passed `Value::empty()` for `around` in `instance()` and `component_fragment()` (`engine.rs` lines 1254 and 1400): the test fails, and it passes again once the mutation is reverted. The `Framed` script golden pins the label as `"box"`.

## Verification Summary (2026-12-04 20:01, round 4)
- Checked against `17e97c62`. Passing: `cargo test -p nx-api --test codegen_parity ir_session` (26), `cargo test -p nx-ir-runtime --features metered` (lib with the model test, `session_scripts`, damage and the others). Not run: the wasm recursion-stack test and the Skia tests.
- Verified: RF36.
- New: RF45 (Medium), RF46 (Low), RF47 (Low), RF48 (Low). The probes for RF45 and RF46 were temporary and have been removed.

## Fix Summary (2026-12-04, RF45-RF48)
- Fixed: RF45, RF46, RF47, RF48. None left open.
- Goldens: `design-tokens-theme` `root` fuel 104 to 103. `environment-placed-handlers` gains the `Framed` root, so its image, explained text, operations, origins and results were regenerated, and a `Framed` session script and golden were added. The `Page` golden did not move.
- Passing: `cargo test -p nx-ir-runtime` with and without `--features metered`, `-p nx-value-stream`, `-p nx-codegen`, `-p nx-api --test codegen_parity`, and the TypeScript runtime tests over the regenerated corpus. `cargo fmt --all --check`, clippy on the touched crates and `openspec validate --strict` are clean.

## New Findings Discovered During 2026-12-04 21:10 Verification

### ✅ Verified - RF49 `diff` and an equality pattern take a deferred fragment and the formula forcing captures for the same markup as unequal
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Location:** `value.rs` `values_equal` and `fragments_equal` (a `Fragment` against a `$content` record falls through to unequal); `eval.rs` `force_held` (a data fragment is forced, so every `envContent` node in it captures a formula)
- **Evidence:** after RF45's fix, the same deferred markup can reach `diff` in two forms. A deferred fragment comes straight from `envContent`. A `$content` formula is what forcing a record-rooted fragment captures, for a member read or `force_written`. Ordinary evaluation has formulas in both places and compares them by computation. Probe (temporary, removed): `type Tab = { title:string body:object icon:object }`, `let piece(): object = <b>{env.mode}</b>`, `let tab(): Tab = <Tab title="t" body={piece()} icon=<i /> />` (a template root, so a data fragment), and `mixed() = <p>{changed(diff(<Holder body={tab().body} />, <Holder body={piece()} />))}</p>`. `evaluate_function` gives `<p/>` (no change). The session gives `<p>body</p>`. Its control, `diff` of two `piece()` holders, agrees (`<p/>`). The spec's new sentence says "`diff` and such a pattern compare it as markup formulas compare", which a mixed pair does not.
- **Recommendation:** make the two forms one. Either compare a deferred fragment with a formula by computation (same module, declaration and body node; the fragment's captures against the formula's compared locals; stamps and around), or have forcing inside the engine yield deferred fragments in place of formulas, so every deferred piece of markup in the engine is a fragment. Add the probe as a test against `evaluated()`.
- **Fix:** Took the second option, since a host's root argument can also hold a `$content` record, so yielding fragments from forcing would still leave two forms. A fragment now records the `envContent` node that yielded it (`Fragment::deferred: Option<u32>`), and `values_equal` compares such a fragment as the markup formula ordinary evaluation captures there (`ProgramData::formula_of` in `content.rs`: identity, the locals `content_slots` names as the fragment captured them, stamps as `$env`, around), through the existing formula equality. This covers fragment against fragment and fragment against formula with one rule, and `fragments_equal` is gone. It also removes the difference noted under RF45: formula equality leaves out a state field only a handler body reads, so the fragment comparison does too. The probe is `deferred_markup_compares_alike_whether_or_not_forcing_captured_it` in `ir_session_tests.rs`, with its control and an unequal pair, each compared with `evaluated()`. The spec sentence and a scenario say the same, the implementation note is updated, and task 4.1 carries the note on narrowed captures.
- **Verification (2026-12-04 21:40):** Checked at `03b89ef5`. My probe (`mixed`) is now `deferred_markup_compares_alike_whether_or_not_forcing_captured_it`, and it agrees with `evaluated()`. A temporary probe also agreed in two stamped variants: a stamped piece against an unstamped one is a change in both, and two pieces stamped alike are no change in both. `formula_of` builds what `capture_content` builds: the same `module` identity, `declaration` name, `envContent` `node` and `fingerprint`, and `locals` taken from `content_slots` over the body node in ascending slot order with the first name kept. It adds `around` only when non-empty, as the capture does, and `$env` from the stamps, which is where `stamp()` puts a formula's stamps. The handler-only skip is not in `formula_of`: it applies in `formulas_equal` through `compared_locals`, the same path a captured formula takes. The fragment's frame is indexed by slot, so `frame.get(slot)` reads what the capture would. No regressions: `ir_session` (29), `nx-ir-runtime` with and without `metered` (the damage test was run in round 5 and this change touches no image) all pass. One gap remains, in the locals themselves: RF50.

## Verification Summary (2026-12-04 21:10, round 5)
- Checked against `93a801cd`. Passing: `cargo test -p nx-api --test codegen_parity ir_session` (28), `cargo test -p nx-ir-runtime --features metered` (every target, the 310 s damage test included), `cargo test -p nx-value-stream`. Not run: the wasm recursion-stack test, the Skia tests and the TypeScript runtime tests.
- Verified: RF45, RF46, RF47, RF48.
- Not a finding: a fragment compares handler-only state slots that formula equality skips. This is unreachable in a stage A build (see RF45's verification), and stage B's narrowed captures remove it.
- New: RF49 (Low).
- No regressions found. The `Page` golden of `environment-placed-handlers` and every other runtime golden except `design-tokens-theme` `root` are unchanged.

## Fix Summary (2026-12-04, RF49)
- Fixed: RF49. None left open.
- No golden moved.
- Passing: `cargo test -p nx-ir-runtime` with and without `--features metered`, `-p nx-value-stream`, `-p nx-api --test codegen_parity`. `cargo fmt --all --check`, clippy on the touched crates and `openspec validate --strict` are clean.

## New Findings Discovered During 2026-12-04 21:40 Verification

### ✅ Verified - RF50 A deferred fragment whose captured local holds markup written in place compares unequal to an identical one
- **Severity:** Low
- **Confidence:** High (reproduced)
- **Location:** `content.rs` `ProgramData::formula_of` (locals copied from `fragment.frame` as they stand); `value.rs` `values_equal` (a fragment that is not deferred has no formula, so any pair with one is unequal); `eval.rs` `force_held` (`force_written` does not reach into a deferred fragment's captured frame)
- **Evidence:** in the engine, every construction that roots a template is a fragment, an argument too. Ordinary evaluation evaluates markup that does not read the environment where it is written, so a formula's local holds the element. A deferred fragment's frame holds a fragment that is not deferred, and `formula_of` copies it into `locals` unforced. `formulas_equal` then compares that local with `values_equal`. A fragment that is not deferred has no formula, so the pair is unequal. Probe (temporary, removed): `let piece(x: object): object = <b class={env.mode}>{x}</b>`, `local() = <p>{changed(diff(<Holder body={piece(<i />)} />, <Holder body={piece(<i />)} />))}</p>`. `evaluate_function` gives `<p/>`; the session gives `<p>body</p>`. Its control, the same with `piece("a")`, agrees in both. The same applies to a mix: a formula forcing captured holds the element, and the fragment holds a fragment. It was already wrong before RF49's fix, through the frame comparison in `fragments_equal`.
- **Recommendation:** compare a captured local as ordinary evaluation holds it. Either force the fragments in a deferred fragment's captures that are not deferred when `force_written` meets the deferred fragment (copying the fragment with forced captures, which runs only markup ordinary evaluation ran where it was written), or have `values_equal` force such a fragment when it has a machine. Add the probe as a test against `evaluated()`.
- **Fix:** Took the first option. When `force_written` meets a deferred fragment, `force_held` now forces the fragments in its captured frame that are not deferred and leaves the deferred ones, and replaces the value with a copy holding the forced captures. Only markup ordinary evaluation ran where it was written is run. The probe is asserted in `comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup` (`ir_session_tests.rs`), a table-driven test added to close the class: it runs `changed(diff(...))` and `==` over every pair of 24 shapes, and a literal pattern over each shape alone and in a list, in the session and in ordinary evaluation, and requires the same outcome (value or failure code) for each, about 1300 comparisons in all. The shapes are text, plain markup, deferred markup, deferred markup that captures text, markup, deferred markup, a record or a list, stamped markup, a record or list holding deferred markup, a member read of a forced record, the result of `apply`, and a `$content` formula a host supplies (taken from a descriptor ordinary evaluation returns) against each of the others. With the capture forcing switched off the test reports 13 differences, all of this finding's kind; with it on there are none, so the table found no further mismatch. The spec sentence, a scenario and the implementation note are updated.
- **Verification (2026-12-04 22:05):** Checked at `9b4908f9`. My probe (`diff` of two `piece(<i />)` holders) now gives `<p/>` in the session as in ordinary evaluation, and the table pins it as `diff_capturesMarkup_capturesMarkup`. When `force_held` meets a deferred fragment, it keeps the fragment and forces only the captured values that are not deferred, recursing with `deferred = false`, so a deferred piece nested in a capture stays deferred. **The noted behaviour:** after `apply`, `merge` or `diff`, the copy carries forced captures. That cannot change what placed markup reads compared with ordinary evaluation. A fragment that is not deferred holds markup that ordinary evaluation computed where it was written. Such markup reads no environment, or sits in a component's own output, and that is never a slot a deferred piece captures. So forcing it in the operation's environment gives the value ordinary evaluation holds in the formula's locals. Markup it holds that is deferred is captured as a formula with the fragment's `around` and is placed later at its place, as ordinary evaluation's nested formula is. A captured component use becomes a descriptor, which renders at the place either way. Probes (temporary, removed) agree with ordinary evaluation:
  - `apply` over a record whose deferred body captured `<Leaf />` (an authored component that reads `env.mode`), placed under `"inner"` from inside `"outer"`, gives the same value as without `apply`.
  - A component whose prop default holds markup that reads `env.mode`, passed through `apply` under `provide "z"`, renders exactly as it does without `apply`.
  - `diff` over captures of an authored component, an external component, a handler, a union case holding markup, a union case whose field is deferred, and `merge`/`apply` of update records all agree.
  What does change is the cost and the ops: the copy places the captured value as data, where the uncopied fragment instantiates a template. That is fuel and stream shape, not a value. **Table coverage:** the 24 shapes cover what matters for comparisons: text, plain and deferred markup, captures of each kind, records, lists, stamps, member reads, `apply`, and a host formula, through `diff`, `==` and literal patterns alone and in lists. It has no shapes for component descriptors, handlers or union cases, and no placement after a copy. My probes above found no mismatch there, so this is a gap, not a finding. If the table grows, `around(<Leaf />)`, a handler and `<Shape.some view={piece()} />` are the cheapest additions. No regressions: `ir_session` (30) and every `nx-ir-runtime --features metered` target except the damage test (no image changed) pass.

## Verification Summary (2026-12-04 21:40, round 6)
- Checked against `03b89ef5`. Passing: `cargo test -p nx-api --test codegen_parity ir_session` (29), `cargo test -p nx-ir-runtime --features metered` (every target but the damage test, which this change does not affect), `cargo test -p nx-ir-runtime --lib` without `metered`.
- Verified: RF49.
- New: RF50 (Low).

## Fix Summary (2026-12-04, RF50)
- Fixed: RF50. None left open.
- Added the table-driven agreement test over `diff`, `==` and literal patterns. It found no mismatch beyond RF50.
- No golden moved.
- Passing: `cargo test -p nx-ir-runtime` with and without `--features metered`, `-p nx-value-stream`, `-p nx-api --test codegen_parity`. `cargo fmt --all --check`, clippy on the touched crates and `openspec validate --strict` are clean.

## Verification Summary (2026-12-04 22:05, round 7)
- Checked against `9b4908f9`. Passing: `cargo test -p nx-api --test codegen_parity ir_session` (30), `cargo test -p nx-ir-runtime --features metered` (every target but the damage test; no image changed).
- Verified: RF50.
- New: none. Copying a deferred fragment with forced captures does not change what placed markup reads. The table misses component, handler and union-case shapes and placement after a copy, but probes of those agree with ordinary evaluation.

## Coverage Added (2026-12-04, after RF50's verification)
- `comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup` gains the shapes the verification named: a component descriptor alone and captured (`<Leaf />`, `around(<Leaf />)`), and a union case holding deferred, plain and capturing markup (`<Shape.some view={piece()} />`). They join every pair through `diff` and `==`, the literal patterns and the host-formula rows.
- Markup that holds a handler (plain, deferred, with a handler that reads the environment, and captured by deferred markup) is compared in component roots, each pair through `diff` and `==` and each kind through a literal pattern, against `initialize_component`'s first render.
- Six placed copies (`apply` over deferred markup, over a captured piece, with a merged update, with an update that brings the markup, the `body` of a `diff`, and `apply` over a holder) are placed under `provide env.mode="inner"`, and the rendered output is compared with ordinary evaluation.
- About 1,900 comparisons in all. None differs, so no code changed. Not covered: two handlers of one construction, which no single body can write twice.

## New Findings Discovered During 2026-12-05 01:10 Review (stage B)

**Scope:** stage B only: tasks.md sections 4 to 8, with the items carried over from
`place-scoped-environment`. Diff: `git diff origin/feature/template-runtime...HEAD` at `d9c1a210`.
Stages A and C and section 11 are out of scope.  
**Reviewed artifacts:** tasks.md sections 4 to 8, design.md *Stage B* and *Left by stage B*, the
stage B deltas to `reactive-runtime` and `value-stream`.  
**Reviewed code:** `crates/nx-ir-runtime/src/session/{flush,live,identity,dispatch,mod,engine}.rs`
and the parts of `place.rs`, `environment.rs`, `eval.rs`, `reuse.rs` and `component.rs` that the
diff touches; `tests/session_stress.rs`, `tests/session_scripts.rs`,
`nx-api/tests/codegen/ir_session_update_tests.rs`; the `session-updates`, `rows` and `handlers`
goldens.  
**Method:** read the code. Probed with temporary tests in `ir_session_update_tests.rs` and
temporary `eprintln!` counters in `flush.rs`. All of them were reverted. These held up, with the
mirror equal to the rebuild after every flush: keyed rows of 1 and 3 items mixed under
reverse/rotate/swap/append; content becoming empty and coming back, on an external component and
on an authored component's content prop; a branch and rows emptied inside a component placed in
a record; a value hole (`one?`) switching between a component and a label; rows in a list prop
emptied to zero; Box-style placed markup under a changing provide; a stamped fragment from a
function whose stamps change; `set_environment`, then `reset`, then further taps. Per-hole props
(4.0) and the keyed move rule (7.2) read correctly against the spec text. The 8.1 removal is
complete: no tree-only name is left, and the build has no warnings. What remains is under RF58.

### ✅ Verified - RF51 A handler or fragment made under a provide scope keeps the old override after the override changes, and the `Themed` golden records the wrong value
- **Severity:** High
- **Evidence:** A construction at a leaf records no read (`place.rs:540`). Nothing therefore
  marks the leaf that made a fragment when a provide around it changes. The fragment's instance
  keeps the `made.around` it was placed with. `around_of` (`engine.rs:1733-1781`) stops at
  `instance.made.around`, so every handler hole of that instance captures the stale override. The
  repair path, `carry`'s `!same_around` branch (`flush.rs:791-837`), runs only from a leaf's
  reconcile. A counter added to it got **0 hits** over `session_scripts`, `session_stress` and
  `codegen_parity ir_session`, and so did the `!same_stamps` branch. Task 4.2 asks for the
  fragment's `around` to be "among its recorded reads", and the task note admits nothing tests it.
  Probe 1, `Themed` reduced: a `Read` button inside
  `provide env.mode={if dark {"dark"} else {"light"}}` stores `seen={env.mode}`. Tap `Dark`,
  flush, tap `Read`, flush: `seen` is `"light"`. The same component started with `dark = true` and
  given one `Read` tap stores `"dark"`. The committed golden records the bug:
  `specs/value-stream/runtime/session-updates/main.nx--Themed.expected.json:192` (the fourth step)
  shows `seen` = `"light"` after the flush that showed `"dark en"`. Yet `main.nx:66` says "a
  handler between two flushes reads what the last flush computed". Probe 2, `PLACED` with
  `Page`'s override taken from state (`provide env.mode={tone} { <Box>… Save …</Box> }`): change
  `tone` to `"a!"`, flush, tap `Save`. It stores `"a"` again, so the flush writes no batch at all.
  The rebuild model cannot see either case (RF54).
- **Recommendation:** Make the `around` a fragment or handler captures a recorded input of the
  computation that made it. Do this for the leaf or hole whose value is a construction, and for
  every hole of an instance that makes a handler or a nested fragment. Then a provide change marks
  that computation, and reconcile reaches `carry`. Alternatively, when a provide's entry changes,
  mark `Run` on every computation under its body that captured an `around`. Regenerate the
  `Themed` golden, then add both probes as tests: the direct case and the placed case where the
  builder's override changes.
- **Fix:** A computation that makes a fragment or a handler now records that it captured the overrides
  around it (`Machine::captured`, set by `captured_overrides`; `Comp::captured`). It is a watcher of
  the provide scopes and instances its `around` comes from (`Live::record`, `sources_of`). A provide
  entry that changes runs the capturers under it (`mark_watchers`), the leaf's reconcile reaches
  `carry`, and a new `around` runs the capturers inside the instance. A kept top-level result had the
  same fault across places, so a result whose evaluation captured is no longer kept by the session
  (`reuse.rs`, design.md *Stage B*, a departure from 4.2's "keep again"). The `Themed` golden is
  regenerated: `seen` is `dark`, and the two override flushes spend 3 fuel where they spent 2. Tests
  `a_handler_under_an_override_that_changes_reads_the_new_value`,
  `a_handler_in_placed_markup_follows_the_override_around_where_it_was_written` and
  `a_kept_fragment_is_made_again_when_the_override_around_it_changes`; each fails with the marking
  turned off. Cost: a fragment is made again when an override written around it changes, whether or
  not something in it captures (`an_override_around_where_markup_was_written…` spends 5 fuel, was 2).
- **Verification (2026-12-05):** Checked at `66512f21`. My review probes now pass. In reduced `Themed` (tap `Dark`, flush, tap `Read`) `seen` is `"dark"`. In `PLACED` with `Page`'s override taken from state, `Save` stores `"a!"` after `tone` becomes `"a!"`. The `Themed` golden is regenerated. I disabled the capture marking (`captures = false` in `Live::mark_watchers`). Then all three new tests and both probes fail, so the tests pin the fix. Not keeping a top-level result whose evaluation captured (`reuse.rs`) is correct, and it is recorded as a departure from 4.2 in *Left by stage B*. I accept it for stage B. Note one consequence: `Machine::captured` is set by **every** fragment (`engine.rs:1045`, `content.rs:135`), so no top-level value that holds markup is kept across flushes any more. The spec's "a top-level value SHALL be a kept derived result" therefore has to be met or amended before archive. The cost of the second departure, a fragment made again whenever an override around it changes, goes against normative spec scenarios; see RF60.

### ✅ Verified - RF52 A root parameter or root-component prop default that reads the environment does not follow `set_environment`
- **Severity:** High
- **Evidence:** design.md says "A root function's parameter defaults are computed when its
  arguments are bound, at `start` and at `set_arguments`, not as computations of the tree." The
  argument cells (`flush.rs:1635-1672`) are written only by `set_arguments`. `set_environment`
  (`mod.rs:330-372`) only marks the environment readers. A default such as
  `let page(label:string = {env.locale}) = <Label text={label} />` is evaluated into a plain cell
  with no record. Probe: start `page` (text `"en"`), call `set_environment(locale = "fr")`, flush.
  The mirror still reads `"en"` and `rebuild()` gives `"fr"`, so `Run::check` fails. A root
  component (`component <Root label:string = {env.locale} />`) fails the same way through
  `normalize_props`. The same goes for a default that reads a top-level value derived from the
  environment. Defaults of non-root components are computations and do follow; I checked this.
- **Recommendation:** Make the root's defaulted argument cells computations whose records hold
  what the default read, as a component template node's `DEFAULT` holes already are. A cheaper
  option: in `set_environment`, bind the held arguments again and write the cells, so the equality
  cutoff keeps the cost down. Add a `session-updates` root whose default reads `env.locale`, with a
  `setEnvironment` step.
- **Fix:** `set_environment` binds the held arguments again and writes the root's cells
  (`Engine::set_arguments`), so a default that reads the environment, directly or through a top-level
  value, follows; a cell written the value it holds marks nothing, and a binding that fails refuses
  the call and changes nothing. Test `a_root_default_that_reads_the_environment_follows_set_environment`
  (function and component root; fails without the binding). `session-updates` has the root
  `localized` with `setEnvironment` and `setArguments` steps.
- **Verification (2026-12-05):** Checked. All three of my probes follow `set_environment` and come back: a function root, a component root, and a default that reads a top-level value derived from `env.locale`. I suppressed the write of the rebound cells (`Ok((true, _)) => {}`). Then `a_root_default_that_reads_the_environment_follows_set_environment`, my probe and the `localized` script all fail. The stress test catches it too at 30 seeds (seed 5, `localized`), but not at the default 4. If rebinding fails, the call is refused and `before` is restored. That is correct.

### ✅ Verified - RF53 The stress test's argument and environment changes are no-ops, so 8.3 and the README overstate what it covers
- **Severity:** Medium
- **Evidence:** `tests/session_stress.rs:157-162` calls `session.set_arguments(&arguments)` and
  `session.set_environment(environment.clone())` with the script's own start values. The first
  writes cells to the values they hold, and the second returns at once on `same_written`
  (`mod.rs:332`). The random walk therefore never changes an argument or an environment value.
  Task 8.3 asks for "runs of taps and environment changes with no flush between them", and
  `crates/nx-ir-runtime/README.md:787` says the test drives "argument changes and environment
  changes". RF52 slipped through for this reason. Random failures are also absent, which the task
  note admits.
- **Recommendation:** Draw environment values from a small pool per declared environment value
  (strings `"a"`, `"b"`, `""`, ints `0` to `4`, a value cleared), and draw arguments from the
  values the script's `setArguments` steps use. Also inject failures, for example by lowering
  `maxLiveNodes` or `maxFuel` for one flush, so that restore is exercised. Fix the README sentence
  until then.
- **Fix:** The stress test draws environment values for the program's declared environment values
  (new `Program::environment_names`), by the kind of each default, and clears others; arguments come
  from the values the root's script gives, changed or left out. One seed in three runs with
  `maxLiveNodes` a few nodes above the first build, so flushes fail and restore. The test counts
  environment changes, argument changes and failed flushes and fails if a default run has none of
  one. README and task 8.3's note are corrected.
- **Verification (2026-12-05):** Checked. The default run reports 140 runs: 671 environment changes, 323 argument changes and 9 failed flushes, and the test fails if any of those counts is zero. With RF52's fix suppressed, `NX_SESSION_STRESS_SEEDS=30` fails on `session-updates/localized`. The README and task 8.3 are corrected.

### ✅ Verified - RF54 The rebuild model cannot see a stale handler or wrongly kept state, so "flush matches rebuild" proves less than the tests and design.md say
- **Severity:** Medium
- **Evidence:** `Session::rebuild` (`mod.rs:501-519`) seeds each component's state from the
  session's own `states()` (`identity.rs:214-229`). The comparison (`Run::check`,
  `session_stress.rs` `rebuilt`) reads back with handler tokens left out. A handler that captured
  the wrong environment or owner therefore compares equal, as RF51 shows. So does state the flush
  kept where it should have dropped it, whenever the kept instance's path in the session matches
  the path a fresh build gives it. The model only checks that the values agree given the session's
  state. The identity paths (`identity.rs:137-211`) also leave out the creating scope of a leaf
  item, which task 4.9 lists ("a leaf item's template and creating scope"). Nothing tests the paths
  themselves, as the task note admits.
- **Recommendation:** After each flush, tap every handler in a clone of the session and in a
  session started from the rebuild (or compare the handler's owner, captured environment and
  action) and require the same effects and state patches. Add the creating scope to `Step::Item`.
  Alternatively, state in design.md that identity and handler capture are checked only by the
  goldens, and add goldens that do check them (RF51's probes).
- **Fix:** `Session::rebuilt` gives the model as a session, `Session::states` the component state by
  identity path, and `Session` is `Clone`. After every flush and reset the tests compare the mirror,
  the state by path, and what each handler does (effects, then state) in a clone of the session and
  in a clone of the model (`tests/common/model.rs`, `Run::check`): every handler in
  `ir_session_update_tests.rs`, up to six in the script runner, two at random in the stress test.
  With RF51's fix turned off the script runner fails on `Themed` at "handler 0 leaves other state".
  `Step::Item` holds the path of the scope that made the item's fragment. The model still shares the
  engine's build and its kept results, so it did not see the kept-fragment fault of RF51; the test
  there asserts the effects directly.
- **Verification (2026-12-05):** Checked. `Run::check` and the script and stress runners now compare three things against the model: the mirror, `states()` by path, and what each handler does in clones of the session and of the model. With RF51's marking disabled, the script runner fails on `Themed` as the fix note says. `Step::Item` now carries the creating scope's path. The remaining blind spot is stated in the fix note: the model shares the engine's build and kept results, so a fault in both is invisible. That is acceptable as written. The new public hooks are discussed under RF61.

### ✅ Verified - RF55 A flush can make up to four passes, and a computation already visited can be marked and run again, against "one pass" and "no computation SHALL run more than once"
- **Severity:** Medium
- **Evidence:** `Engine::update` (`flush.rs:105-118`) repeats the pre-order visit while the root is
  marked, up to four times, then fails with `internal`. The spec requires that "No computation SHALL
  run more than once in a flush … so one pass SHALL be enough" (`reactive-runtime` *A flush runs
  each stale computation once*). design.md's Stage B section does not record the departure. Three
  things mark slots that the pass has already visited:
  1. A changed provide entry calls `mark_environment()` (`flush.rs:520-522`), and so does
     `carry`'s stamps branch (`flush.rs:788-790`). Each marks every environment reader of the whole
     tree, including those earlier in pre-order. A reader marked `overridden` is marked `Run`
     (`live.rs:691-692`), so it runs in pass 1 for another reason and again in pass 2.
  2. A reading default is marked by its own component's prop write (`flush.rs:336`). That sets
     `slot.marked` on a slot already visited, so every such flush costs a second traversal down
     to it.
  3. A mark taken from a comp whose slot was left unvisited would be lost. `Live::mark` returns
     early when `comp.mark >= mark` (`live.rs:610`). Some paths never take some marks, such as an
     `Instance` with `Stream::Component` (`flush.rs:260-262`). A comp left marked like that would
     swallow every later mark. I found no live case, but nothing asserts the invariant.
  Over the test suites a counter on the pass loop logged 991 passes in all. I did not count how
  many flushes needed more than one.
- **Recommendation:** Limit a provide change to the readers under that provide's body. They lie
  ahead in pre-order, so one pass is enough again. That gives the precise rule of 4.7, or at least
  its subtree. Take a default's mark in the same rerun without marking the slot. Then drop the
  loop, or `debug_assert!` that one pass leaves nothing marked. Record any remaining departure in
  design.md.
- **Fix:** `update` makes one pass and no loop. A changed provide entry, stamp or carried layer marks
  only the watchers of that slot, which are under it. A mark on the slot being run (a default marked
  by its own component's prop write) sets no slot flag and is taken later in the same run
  (`Live::running`). `visit` fails with an internal error if a slot it ran still holds a marked
  computation, or if a slot it has passed is marked again; no test or stress run reaches either.
  design.md *Stage B* records the rule.
- **Verification (2026-12-05):** Checked. `update` makes one pass. A mark on the slot being run is held through `Live::running` and must be taken before the slot is left. Marking a slot that has already been passed is an internal error. No test, script, stress run (including 30 seeds) or probe reaches either error. My probes were: the battery of branches, rows, value holes, placed content, nested defaults that read the environment, a component in a record, `set_environment` and `reset`; and formula and bundle overrides under an outer override from state. design.md records the rule.

### ✅ Verified - RF56 Coarse environment marking (4.7) costs a check of every environment reader in the output for each override that changes, and the design's "nothing runs that the precise rule would not run" is not true of `overridden` readers
- **Severity:** Medium
- **Evidence:** `Live::mark_environment` (`live.rs:688-694`) walks all of `environment_readers`.
  It is called once for each changed provide entry in a flush (`flush.rs:520-522`), so a `rows`
  program whose N rows each hold a provide computed from the row costs O(N × readers) in marking
  and record checks for one update of every row. Every reader is visited even in rows that did not
  change. That goes against the intent of *Unmarked subtrees are not visited* and of task 4.7's
  precise rule (#95 items 1 and 12). design.md claims that a marked computation "runs only when its
  record no longer holds … so nothing runs that the precise rule would not run". But a reader with
  `overridden` set is marked `Run` unconditionally (`live.rs:691-692`), whichever override changed,
  in any subtree. The task 4.7 tests assert fuel 2, which shows that checks charge nothing. So once
  stage C meters, the coarse rule is free in fuel but not in time.
- **Recommendation:** Implement the precise rule from the override cells, or at least confine the
  marking to the changed provide's subtree (RF55). Until then, correct the design.md sentence, and
  record the cost in *Left by stage B*.
- **Fix:** `mark_environment` and `environment_readers` are gone. Marking goes through the watchers
  of the slot that changed, and by key: a watcher is checked only if its record names a value the
  old or the new entry sets, or holds an edge to a kept result. One that read under its own
  `envProvide` or made data runs, as before, but only when a slot it watches changes.
  `set_environment` marks the root's watchers by the root values that changed. The design.md
  sentence is replaced.
- **Verification (2026-12-05):** Checked. `environment_readers` and `mark_environment` are gone. Watchers hang on the slots their environment comes from. A provide entry marks only its own watchers, and only those whose record names a key the old or new entry sets, or holds an edge. I probed `provide env.space={n} { provide env.gap={env.space * 2} {...} }`, the bundle `dense` (`gap={env.space * 3}`) under `env.space={n}`, and the reverse nesting, plus `set_environment(space)`. Every flush matched the rebuild and the handler comparison. For readers the precise rule holds. Capturers, which now run on any change of an override around them whatever its key, are the subject of RF60.

### ✅ Verified - RF57 The "data replaced whole" update path is never reached by any test, and if it is reachable it would write FREE ops that the mirror refuses
- **Severity:** Low
- **Evidence:** `Sink::Data` (`flush.rs:1040-1043`) leads to `replace_item` (`flush.rs:1421-1464`).
  A temporary `eprintln!` in `replace_item` got **0 hits** over `session_scripts`,
  `session_stress` and `codegen_parity ir_session`. That includes `Tabs` and my probes of a
  component in a record whose branch and rows change, which all go to the component's own template
  node instead. The path needs a component in data whose body leaf replaces its item, and a body's
  root is a fixed construction that `kept_instance` keeps, so it looks unreachable. If it can be
  reached, the inner reconcile that triggers it still drops the old items with `top = true`
  (`flush.rs:948-950`, and `723-725` for rows). That queues FREE ops for nodes inside the data item
  that `replace_item` also frees by its root. The mirror refuses a FREE of a node that is gone or
  still placed (`nx-value-stream/src/mirror.rs:1040-1047`). Task 4.6's "data replaced whole" case
  has no golden.
- **Recommendation:** Either show the path is unreachable and remove `Sink::Data`/`replace_item`,
  or build a case that reaches it, add it as a golden, and drop with `top = false` when the sink is
  data.
- **Fix:** Unreachable, so removed: `Sink::Data` and `replace_item`. A component's body is one fixed
  construction (the grammar allows nothing else), which `kept_instance` always keeps, and a template
  instance writes to its own nodes, so no change reaches the list of a data field from inside it.
  `sink_of` now fails with an internal error there. With the non-reset caller gone, `again_placed`,
  `again_block` and `again_instance` lost their `reset` and `top` parameters. design.md and task
  4.6's note say so.
- **Verification (2026-12-05):** Checked. `Sink::Data` and `replace_item` are removed, and `sink_of` now fails internally there. The argument is right: a component body is one fixed construction, which `kept_instance` keeps, and a template instance writes to its own nodes. No probe, including components in records whose branches and rows change, reaches the new internal error.

### ✅ Verified - RF58 Dead code left by stage B
- **Severity:** Low
- **Evidence:**
  - `override_run`'s `scope` parameter is `false` at all three call sites (`environment.rs:1516`,
    `1533`, `1588`). Stage B removed the `provide_scope` test that set it. Its branch is dead
    (`environment.rs:1437-1449`), and with it `Machine::node_run` (`eval.rs:478-494`), whose only
    caller is that branch.
  - `Environment::with_roots` (`environment.rs:164-170`, public) lost its only caller with
    `tree.rs`.
  - `let _ = whole;` (`flush.rs:1143`): `Change`'s `whole` flag means nothing for a list sink, so
    it should not reach `changed` for one.
  - `reuse.rs:148` has a stray doc line ("The direct inputs the track recorded…") above
    `met_own_layer`, left from deleting `Track::inputs`.
- **Recommendation:** Remove the `scope` parameter, `node_run` and `with_roots`. Narrow `changed`'s
  signature, or let the value and root sinks compute `whole` themselves. Delete the stray line.
- **Fix:** Removed `override_run` with its `scope` parameter, `Machine::node_run`,
  `Environment::with_roots`, the `whole` parameter of `changed` (no sink read it) and the stray doc
  line in `reuse.rs`.
- **Verification (2026-12-05):** Checked. `override_run`, `node_run`, `with_roots`, `changed`'s `whole` and the stray doc line are gone. `cargo build -p nx-ir-runtime` gives no warnings. A scan of public and crate functions with no other reference finds only the existing public `Session::next_node`.

### ✅ Verified - RF59 Several tests are weaker than the tasks they close
- **Severity:** Low
- **Evidence:**
  - Task 5.4 says "the failure lists discarded inputs, and the tests assert the list". The tests
    assert only its length (`ir_session_update_tests.rs:332`, `:471`), not that it is
    `Dispatch(n)` or which sequence numbers.
  - Task 5.2's "a tap in placed markup patches the builder and leaves `Box`'s state alone" is
    checked only for the builder's side. The test
    `a_handler_in_placed_markup_reads_where_it_was_written_and_runs_against_its_builder` never
    asserts that `Box`'s `dark` is unchanged.
  - 4.2 and 4.10 have no tests, as the task notes say. These are the kept fragment's `around` as a
    read (RF51) and the record built by a function from its arguments.
- **Recommendation:** Assert the `discarded` entries. Assert `"reads dark"` after the `Save` taps.
  Add the 4.2 test with RF51's fix and the 4.10 function-built record scenario.
- **Fix:** The two failure tests assert the `discarded` entries (`Dispatch(0)`, and `Dispatch(0)`,
  `Dispatch(1)`). The placed-handler test asserts `reads dark` after the `Save` taps. 4.2:
  `a_kept_fragment_is_made_again_when_the_override_around_it_changes`. 4.10:
  `a_record_built_from_values_is_replaced_whole_and_one_written_inline_is_not`, and `Tabs` in
  `session-updates` gained a record built from values. That showed the corpus comment was wrong: a
  record written with its element inline keeps its counter when placed whole, as design.md says, and
  only the one built from values drops it.
- **Verification (2026-12-05):** Checked. Both failure tests assert the `discarded` entries (`ir_session_update_tests.rs:362`, `:506`). The placed-handler test asserts `reads dark` after the `Save` taps (`:486`). The 4.2 and 4.10 tests exist, and `Tabs` gained the record built from values.

## Questions
- `Environment::enter` lets a host give overrides (`entries`) along with the root values. If
  `set_environment` changes only the entries, `keys` comes out empty (`mod.rs:353-366`), so
  `change_roots` invalidates nothing and only the coarse check runs. Is a session meant to accept
  an environment with entries? If yes, which test covers a change to entries only?
  - **Answer (fix round):** Yes, entered overrides are a supported input. A `set_environment` that
    changes them marks every watcher of the root to be checked and carries no kept result over as
    valid (`Store::change_roots` with `entered`). Test
    `overrides_a_host_enters_reach_their_readers_when_only_they_change`.

## Summary
- Stage B is mostly sound. The arena is copied on write and restores correctly. Keyed and
  positional reconcile follow the spec's op order and move rule, including rows of several or no
  items. Content that becomes empty matches a rebuild, and the per-hole props are correct.
- Two High findings break "a flush matches a rebuild". RF51: a handler or fragment under a
  provide whose override changes keeps the old override, and a committed golden encodes this.
  RF52: a root default that reads the environment does not follow `set_environment`.
- Both slipped through because of how stage B is tested. The stress test never changes the
  environment (RF53), and the rebuild model is blind to handler capture and kept state (RF54).
- The coarse environment marking breaks the one-pass rule and costs more than design.md says
  (RF55, RF56). The rest is cleanup and test gaps (RF57 to RF59).
- New: RF51 and RF52 (High); RF53, RF54, RF55 and RF56 (Medium); RF57, RF58 and RF59 (Low).

## New Findings Discovered During 2026-12-05 02:30 Verification

### ✅ Verified - RF60 A fragment is made again whenever any override around it changes, which runs the provide scope's body and content computations that the spec says SHALL NOT run
- **Severity:** Medium
- **Evidence:** Every fragment marks its computation as captured (`Machine::captured`, set by
  `captured_overrides`, which `Engine::fragment` calls unconditionally, `engine.rs:1045`). In
  `Live::mark_watchers` (`live.rs`, the `captures` test) a captured watcher runs when any entry in
  its `around` range changes, whatever key that entry sets and whether or not anything in the
  fragment reads it. The leaf that makes the fragment then runs, `carry` writes the new `around`,
  and every computation inside that made a fragment runs in turn. This chain covers all markup
  written lexically under the provide, including content handed to components. design.md accepts
  this ("the engine does not know that before the holes run"). It goes against these normative
  `reactive-runtime` scenarios:
  - *An override that changes runs only its readers*: "the provide scope's body … SHALL NOT run"
    and "The scope's body SHALL NOT be evaluated again because an override changed" (spec lines
    569-575, 588-593). The leaves of `<Header /> <Body />` now run on every change of `mode`.
  - The precise rule of task 4.7 (#95 item 12). In
    `an_override_around_where_markup_was_written_does_not_run_its_placed_hole`, `Box`'s prop, its
    capture and its hole now run when only `Page`'s override changes: 5 fuel where 2 was right.
  - *An unflagged handler ignores the provide scope around it*. That handler's own computation
    still does not run, but the construction that holds it does.
  Fuel is observable once stage C meters it, so a conforming runtime and this one would report
  different costs for the same flush. The engine could in fact know beforehand. Whether a
  fragment's `around` can matter is a static property of its template: it holds a handler node
  with the environment flag, a deferred piece (`envContent`), or a construction in a hole that
  does either.
- **Recommendation:** Compute that property once per template node, as `Props`/`StreamInfo` are,
  and set `captured` only for a fragment whose template has it. Better still, record the keys
  that the flagged handlers and deferred pieces inside can capture, and pass them through
  `mark_watchers` as readers' keys are passed. That restores fuel 2 in the `Box` test and keeps
  the body of *An override that changes runs only its readers* from running. The same flag would
  let a top-level value that holds markup with no such content be kept again (RF51's verification
  note). If this is deferred, record the scenarios this breaks in *Left by stage B* and amend the
  spec, rather than leaving a test name that still says "does not run".
- **Fix:** Whether a fragment can capture is found once per template node (`Statics::captures`,
  `engine.rs`): the subtree holds a handler with the environment flag, an `envContent`, or a call
  or top-level value reference whose body does (followed through names; a callee that is not a
  name counts). `Engine::fragment` sets `captured` only then. The `Box` test spends 2 fuel again,
  and `an_override_that_changes_runs_only_its_readers` pins the spec scenario at 2 fuel (the
  override and the header's hole; the body, `<Body />` and the box's content do not run).
  `a_handler_a_function_makes_in_placed_markup_follows_the_override_around_the_markup` covers a
  handler reached through a call. Capturing computations are not filtered by key: a handler's
  reads are not known until it is tapped, and environment values are found through defaults and
  formulas that read other values, so a key filter would leave stale handlers (design.md, Stage
  B, "A capture is not marked by key"). Departure 1 of the verification summary is resolved with
  it: a kept result records the overrides it captured (`Input::Around`) and the environment its
  data was made in (`Input::Place`) as inputs of its record, so a top-level value that holds
  markup or a handler is kept again and a use under other overrides keeps its own
  (`a_top_level_value_that_holds_markup_is_kept_across_flushes`, and the fuel assertion in
  `a_kept_fragment_is_made_again_when_the_override_around_it_changes`). Both *Left by stage B*
  entries are removed.
- **Verification (2026-12-05, round 2):** Reopened, and now **High**: the fix introduces stale handlers. Checked at
  `c9f065aa`.
  - **What holds.** The fuel and spec-scenario part works. `an_override_that_changes_runs_only_its_readers`
    and the `Box` test (2 fuel) pass. Both fail when `Statics::captures` is forced to `true`, so
    they pin the precise behaviour.
  - **The no-key-filter reasoning is sound.** A handler's reads are decided when it is tapped, and
    a value can be reached through defaults and formulas. A capturer is bounded by the template
    property and by its watcher set instead.
  - **The template search is incomplete.** It descends only into the construction's own nodes and
    the bodies of the named functions and top-level values they reference (`engine.rs`,
    `fn captures`). Two declarations whose evaluation is reached from a fragment and can make a
    capturing handler are not followed:
    1. **A component's prop defaults.** Take
       `component <Saver body:object = <Button onTapped=<Saver.Saved mode={env.mode} /> /> emits { Saved { mode:string } } />`,
       used as `provide env.mode={tone} { <Saver /> }`. Change `tone` from `"a"` to `"a!"`, flush,
       and tap the button. The session emits `mode: "a"` and the model emits `"a!"`, so
       `Run::check` fails with "handler 1 leaves other effects than the model's".
    2. **An environment value's default.** Take
       `environment saver: object = <Button onTapped=<Saved mode={env.mode} /> />`, placed as
       `provide env.mode={tone} { <Panel>{env.saver}</Panel> }`. It fails the same way: `"a"`
       against `"a!"`.
  - **Both are regressions.** Each probe passes with `captures` forced to `true`, which is
    the behaviour of `66512f21`. The same gap is likely through an entry-module provide or bundle
    whose formula holds such markup, and through a component construction's spread.
  - **Recommendation.** Follow component declarations' prop defaults when the construction is a
    `Node::Component`, and treat a read of an environment value as capturing when its default, an
    entry-module provide or a bundle entry can capture. The simplest conservative rule is that any
    environment read captures. Add both probes as tests.
- **Fix (round 2):** The search now follows every declaration a use evaluates where the use is
  (`fn captures`, `engine.rs`): a function's body and parameter defaults, a top-level value,
  record and union-case field defaults with their bases, and a component's prop defaults. A read
  of an environment value captures unless its declared type can hold nothing that does (text, a
  number, a boolean, an enumeration, or a list of those), which covers its default, a formula
  and a bundle entry at once and keeps the `Box` test at 2 fuel, since its label reads a string.
  Anything the search cannot resolve captures. The two probes are tests:
  `a_handler_a_prop_default_makes_follows_the_override_around_the_use` and
  `a_handler_an_environment_default_makes_follows_the_override_around_the_read`; both fail with
  the new arms taken out, and the precise tests fail with `captures` forced to `true`.
- **Verification (2026-12-05, round 3):** Checked at `dfb75d2b`. My two round-2 probes (the prop
  default and the environment default, each tapped after the override changes) pass, and so do the
  round-1 probes (default markup, owner across two components, a top-level value under two
  overrides with `set_environment`). The search now follows function bodies and parameter
  defaults, top-level values, record and case field defaults with their bases, and prop defaults.
  An unresolved reference captures. `holds_no_capture` is sound: only primitives other than
  `object`, constrained primitives, lists of those, and unions whose cases are all constant count
  as safe. It is conservative. A record type, an alias or `object` always counts as capturing, so
  an environment read of a record type loses keeping. That costs time, never correctness. The
  `Box` test still passes at 2 fuel. A wider battery with rows, a toggle, a record prop, a root
  change and `reset` agrees with the model. It found one gap in the propagation of the overrides
  around a component's props, which predates this fix: RF64.

### ✅ Verified - RF61 The rebuild model's hooks are public API with an unstable, internal format, and `Clone` on `Session` is undocumented for hosts
- **Severity:** Low
- **Evidence:** `Session::states()` (`mod.rs:576`) returns `BTreeMap<String, Vec<String>>`. Its
  keys are `Debug` renderings of internal identity paths (arena node, module, template and tnode
  indices, `Step::Item { index, data, ordinal, … }`), and its values are state rendered as text.
  The comment says it is "for the tests to compare two sessions by". It exposes the runtime's
  internals as a string format with no stability, and every component's state to anyone holding
  the session. `Session::rebuilt` (`mod.rs:531`) is public so that `nx-api`'s tests can use it.
  It rebuilds with fresh caches and gives a second `Session` at epoch 0. A host that drives that
  session as a real one gets a session whose token and sequence space overlaps the original's.
  `#[derive(Clone)]` on `Session` is documented only as a test aid. A clone continues the same
  epoch, batch sequence and token numbering. Two clones feeding one mirror would corrupt it, and
  nothing says so. `Program::environment_names` is a reasonable read-only addition and is fine
  public.
- **Recommendation:** Put `states` and `rebuilt` (and `rebuild`, which design.md already lists as
  a test hook) behind `#[doc(hidden)]`, or better behind a `testing` cargo feature that `nx-api`'s
  dev-dependency and the crate's own tests enable. If `Clone` stays public, document that a clone
  is an independent producer: only one of the two may feed a given mirror, and a host that wants
  to fork must `reset` the clone (new epoch) before applying its batches elsewhere.
- **Fix:** `Session::states`, `Session::rebuilt` and `Session::rebuild` are `#[doc(hidden)]`, with
  a line each saying they are public only for the test crates; a `testing` feature would have to
  be enabled by `nx-api`'s dev-dependency and by the crate's own integration tests, which
  `#[doc(hidden)]` avoids. The doc of `Session` says a clone continues the same epoch, sequences
  and tokens, that one mirror applies the batches of one of the two only, and that the other's
  mirror starts from a `reset` batch.
- **Verification (2026-12-05, round 2):** Checked. `rebuild`, `rebuilt` and `states` are `#[doc(hidden)]`, each with a line
  saying it is public only for the test crates. That is an acceptable alternative to a feature.
  The `Session` doc now says a clone continues the same epoch, sequences and tokens, and that a
  second mirror must start from a `reset` batch. `Program::environment_names` stays public, which
  is fine. One leftover is filed as RF63.

## Verification Summary (2026-12-05 02:30, stage B round 1)
- Checked against `66512f21`. Passing: `cargo test -p nx-ir-runtime` (all targets;
  `session_stress` at the default 4 seeds and, with RF52's fix suppressed, failing at 30 seeds as
  expected), and `cargo test -p nx-api --test codegen_parity ir_session` (55). My review probes
  were re-run as temporary tests and removed: RF51's two, RF52's three roots, the battery, keyed
  rows of mixed lengths, and new formula and bundle override probes. All pass, with the mirror,
  state and handler comparison after every flush.
- Each regression test was confirmed to fail with its fix suppressed: the RF51 marking (three
  tests, `Themed` in the script runner, my probes) and the RF52 rebinding (the new test, the
  `localized` script, the stress test at 30 seeds).
- Verified: RF51, RF52, RF53, RF54, RF55, RF56, RF57, RF58, RF59.
- Departures: (1) not keeping a top-level result that made a fragment or handler is sound for
  stage B and recorded. But because every fragment counts as capturing, no markup-holding
  top-level value is kept, which the spec's kept-result requirement must eventually meet. (2)
  Making a fragment again on any change of an override around it is correct in value but goes
  against normative spec scenarios; opened as RF60.
- New: RF60 (Medium), RF61 (Low).

## New Findings Discovered During 2026-12-05 03:20 Verification

### ✅ Verified - RF62 A kept top-level result that holds a handler is shared between components, so the handler runs as the first user's, and one re-evaluated during a record check loses its owner
- **Severity:** High
- **Evidence:** `c9f065aa` keeps a result that captured (`reuse.rs`, `None if placed => keep`),
  with `Input::Around` (the overrides captured) and `Input::Place` (the data's place) as its only
  place-specific inputs (`kept.rs`, `held_alike`). But a handler, and a fragment, made by the
  result also holds the *scope* it was made in (`fragment.scope`, the handler's owner). No input
  records that scope, so any use with equal overrides takes the variant another scope made.
  Probes (temporary, removed):
  - **Two components.**
    `let save = <Button onTapped=<Saved mode={env.mode} /> />`,
    `component <A emits { Saved {...} } /> = { <Panel>{save}</Panel> }` and the same for `B`,
    rendered as `<Panel><A /><B /></Panel>`. Tapping `B`'s button gives
    `Effect { component: Some("A") }` straight after `start`. With the old rule (no keeping when
    `captured || data`) it gives `Some("B")`. The rebuild model makes the same mistake, so
    `Run::check` cannot see it.
  - **A record check after `set_environment`.**
    `let card = <Tab title={env.mode} body=<Button onTapped=<Saved mode={env.mode} /> /> />` is
    placed under `provide env.mode="a"`, under `provide env.mode={"b" + n}` and with no override,
    in `Page`. After three taps, `set_environment(mode = "dk")` and a flush, the handler of the
    uncovered use emits with `component: None`, where the model has `Some("Page")`.
    `Run::check` fails: "handler 3 leaves other effects than the model's". The likely cause is
    that the variant is evaluated again during `take_mark`'s record check, which runs
    `outside(...)` any computation's scope, and the leaf then takes that ownerless variant.
  - **Both are regressions.** With the keep condition restored, both probes pass.
- **Recommendation:** Make the scope part of what the variant holds: an `Input` (or a key of the
  variant) for the creating scope or the owner, whenever the result captured or made a fragment
  or handler. Or keep such a result per owner. Never evaluate a capturing result outside a
  computation's scope for a check: treat it as `Other` there, so the reading computation
  evaluates it in its own scope. Add both probes as tests, the first comparing effects with a
  session that does not keep, because the model shares the fault.
- **Fix:** A variant holds the scope of the computation that evaluated it whenever the
  evaluation made a fragment or a handler (`Variant::scope`, set from `Machine::made_scoped`).
  `take_kept` takes such a variant only in that scope, the call's own reuse does not take it,
  and `keep` replaces a stale variant only for its own scope. `edge_holds` never evaluates a
  scoped variant: it leaves the edge stale, so the user runs and evaluates in its own scope; and
  a result a check evaluates outside every scope that turns out scoped is not kept. The rebuild
  model no longer shares the fault: its build evaluates a top-level value at every use and keeps
  and reuses nothing (`Engine::fresh`), and the handler comparison already compares
  `Effect::component`. Tests: `a_top_level_handler_two_components_use_belongs_to_each` (fails
  with the scope switched off) and
  `a_kept_record_that_holds_a_handler_keeps_its_owner_when_a_root_value_changes`. The second
  probe did not reproduce for me at `aca5ce3e` in four shapes of the three uses (the record
  handed to a host component, in either order, with its title read beside it, and its `body`
  placed), so that test passes with and without the fix; it pins the owner and the value all
  the same.
- **Verification (2026-12-05, round 3):** Checked at `dfb75d2b`. The first probe (two components)
  passes and gives `Some("B")`. The implementer's test did not match my second probe. Its
  `Cards` declares no `emits`, its action is `Seen`, and only the title reads `env.mode`; the
  button label is static. My probe's root component declares `emits { Saved { mode:string } }`,
  and both the title and the label read `env.mode`. I added my probe source as written
  (`OWNED_PAGE`) to the end of
  `a_kept_record_that_holds_a_handler_keeps_its_owner_when_a_root_value_changes` (test code only).
  It taps `More` three times, sets `mode = "dk"`, flushes, and asserts the uncovered use's handler
  emits `"dk"` as `Page`'s. With `crates/nx-ir-runtime/src` from `aca5ce3e`, it fails:
  "handler 3 leaves other effects than the model's", `component: None` against `Some("Page")`.
  At `dfb75d2b` it passes. On the mechanisms:
  - **`Variant::scope`.** `take_kept` skips another scope's variant and tries the next. `keep`
    replaces only its own scope's stale variant. A variant whose scope is dropped loses its users
    and is swept. Two uses in one scope under different overrides are still told apart by
    `Input::Around`.
  - **`edge_holds` returns `Stale` for a scoped variant without evaluating it.** This is what
    fixes the record-check path.
  - **`Engine::fresh`** keeps and reuses nothing in the model, so the model no longer shares a
    keeping fault. It still shares the evaluator and the build code, but that is inherent to a
    rebuild oracle. It caught RF64.
  - **The equality cutoff** is lost only for scoped results: a reader marked `Check` through
    such an edge always runs. A reader is marked only when a key it read changed, and a result
    that made a handler or fragment would usually be re-placed anyway, since each new one has a
    fresh token. That is acceptable for now. A reader of a large markup constant that reads one
    environment value is the costly case. It is worth a fuel test later, not a finding.

### ✅ Verified - RF63 A doc line of the removed `whole` field is left above `Engine::captures`
- **Severity:** Low
- **Evidence:** `engine.rs:944-946`: "Whether the computation running made data, which holds the
  environment it was made in." now sits above `/// The slots each lazy node reads…` on the
  `captures` field. The field it described moved to `Machine::made_data`.
- **Recommendation:** Delete the line.
- **Fix:** Deleted.
- **Verification (2026-12-05, round 3):** Checked. The `Statics::captures` and `Engine::captures`
  doc lines describe their own fields. The stale line is gone.

## Verification Summary (2026-12-05 03:20, stage B round 2)
- Checked against `c9f065aa`. Passing: `cargo test -p nx-ir-runtime` (all targets) and
  `cargo test -p nx-api --test codegen_parity ir_session` (61 besides my probes).
- RF51's four tests and `Themed` in the script runner still fail with the capture marking
  switched off. The new RF60 tests fail with `Statics::captures` forced to `true`.
- On the coordinator's points:
  1. **No key filter.** The reason is sound. The template search is not complete, so RF60 is
     reopened (prop defaults, environment defaults).
  2. **`Input::Around` and `Input::Place`.** A result is reused only under equal overrides and
     place, and it is evaluated again when they change: a top-level handler under two overrides
     and a root override, compared by effects, passes. The inputs leave out the creating scope,
     which is RF62.
  3. **No keeping under a provide the expression evaluates itself.** Acceptable: it costs time,
     never correctness.
  4. **The fuel cap in `a_loop_that_does_not_end_stops_at_the_fuel`** (10,000,000 to 200,000).
     Acceptable: the default is still asserted in `the_session_guards_default_as_the_capability_states`
     (`mod.rs:948`), and the test still proves a loop stops at `maxFuel`.
  5. **RF51's regression tests** still fail without the fix.
- Verified: RF61. Reopened: RF60. New: RF62 (High), RF63 (Low).

## New Findings Discovered During 2026-12-05 03:40 Verification

### ✅ Verified - RF64 A handler in a component's content keeps the old overrides when a provide above the component's parent element changes
- **Severity:** High
- **Evidence:** This fails at `dfb75d2b` and already at `aca5ce3e`, so the RF60 and RF62 fixes did not
  introduce it. Probe (temporary, removed):
  ```nx
  let save = <Button label="s" onTapped=<Saved mode={env.mode} /> />
  component <Host content body?:object+ /> = { <Panel>{body}</Panel> }
  component <Page emits { Saved { mode:string } } /> = {
    state { tone:string = "a" }
    <Panel>
      <Button label="tone" onTapped=<State.Update tone={tone + "?"} /> />
      {provide env.mode={tone} { <Panel><Host>{save}</Host></Panel> }}
    </Panel>
  }
  ```
  Tap `tone`, flush and run `Run::check`. It fails with "handler 1 leaves other effects than the
  model's": the session emits `mode: "a"` and the model emits `"a?"`. These shapes fail the same way:
  - the button written inline in `<Host>` (with `Page.Saved`), so no kept result is involved;
  - a function result instead of `save`;
  - the value passed as a named prop (`<Host body={save} />`);
  - a label that reads `env.mode`. The mirror then matches, because the label updates, but the
    handler stays stale.

  These shapes pass: `<Host>{save}</Host>` placed directly as the provide's body, with no `Panel`
  between them; and `{save}` placed under the `Panel` with no component.
- **Likely cause:** `Live::sources_of` (`live.rs`) starts a component's prop computation at the
  component slot itself. It sets `around = 1` there and closes the around. So the prop hole that
  makes the handler counts only the component as giving its overrides. When the provide's value
  changes, `mark_watchers(provide, …, around = true)` reaches the hole only through its
  `environment`/`overridden` arms, not the capture arm. The `Panel` instance's `made.around` is
  updated (`flush.rs` around line 806), but nothing updates the `Host` slot's around, or marks the
  computations whose around is that slot's. When the provide's body *is* the component, the body's
  around update marks the hole, which is why the direct shape passes.
- **Recommendation:** When an instance's around changes, carry the change to the component slots
  directly in its content, and mark their captured computations. Alternatively, have
  `sources_of` give a component's prop computations the caller's around: the sources up to the
  nearest enclosing instance or provide, not the component alone. Add the probe and the inline
  shape as tests, using `Run::check`.
- **Fix:** A component used in an instance's template is placed once, at the build, from a
  fragment the instance makes of its own around (`fill_hole`, `Src::Component`); it is no
  computation, so nothing watched the instance for it. `carry` now calls `carry_around`
  (`flush.rs`) when a kept instance's around changes: each component hole's item takes a
  fragment with the new around and is carried as a leaf carries an item it keeps, which updates
  the component's `made.around`, marks its computations that captured, and recurses through
  nested uses. Looking for the same class: every other position under an instance (holes,
  blocks, rows, provides, plain defaults) is a computation whose watched slots reach the
  instance, so `mark_watchers` on the instance already reaches it; the component hole was the
  one position filled without a computation. Tests:
  `a_handler_in_content_of_a_component_under_an_element_follows_the_override_above` (the probe,
  its four failing shapes, the passing one, and six more: two elements deep, a component in a
  component, a component whose body nests one, under a branch, a loop and an inner provide);
  the script root `Nested` in `session-updates`, which the runtime's script runner and stress
  test now drive; and `handlers_under_random_nestings_follow_the_overrides_around_them`, a
  seeded generator of nested provide, element, component, content, branch and loop shapes with
  random taps and the model check after each flush (24 seeds by default,
  `NX_SESSION_SHAPE_SEEDS` and `NX_SESSION_SHAPE_BASE_SEED` for more; it lives in `nx-api`'s
  tests because it compiles NX source). All three fail with `carry_around` switched off.
- **Verification (2026-12-05, round 4):** Checked at `f0f1cf31`. My RF64 probe and all its
  shapes pass. These failed at `dfb75d2b`: the top-level value, the labelled value, a function
  result, a named prop, and the inline button.
  - **`carry_around` is complete for the class.** It covers every component hole of a kept
    template instance, and `carry` recurses through nested uses. Every other position under an
    instance is a computation that watches the instance, as the fix says. Eight deeper probes
    (temporary, removed) pass. They mix `tone`, `rev`, `flag` and `other` taps, the `Keep`
    counters, and the model check after every flush. Seven of them fail at `dfb75d2b`, so they
    exercise the bug:
    - keyed rows of `<Panel><Keep><Panel><Host>…` under the provide, reordered (`for x in
      order(rev) key x`) between override changes, with each row's state kept;
    - keyed rows whose item is the stateful component itself;
    - unkeyed rows that shrink from three to two;
    - nine levels of elements and components alternating around the button;
    - an `if`/`else` swapping two element and component nestings;
    - an inner provide of another value under an element, with both values changing;
    - a provide inside a stateful component's content;
    - a component whose own body nests elements and a `Host` (`Wrap`), which also passed before.
  - **The random-nesting generator exercises what it claims.** I printed the 24 default seeds.
    They cover provides of both values, elements, `Host`, `Host body=`, `Outer`, `Provider`
    (a component that provides its own state), branches and loops, at depth 1 to 5. Several put
    an element between the page's provide and a component (seeds 1, 4, 6, 13, 19 and 20). Seed 1
    fails at `dfb75d2b`, and 600 more seeds (25 to 624) pass at `f0f1cf31`. It has gaps, which
    the probes above cover:
    - loops are unkeyed, and their body ignores the index, so rows never reorder;
    - branches have no `else`;
    - `set_environment` and `reset` are not drawn.

    Adding keyed loops with a reorder tap would make it a stronger guard. That is not a finding.

## Verification Summary (2026-12-05 03:40, stage B round 3)
- Checked against `dfb75d2b`. The exact RF60 and RF62 probes were re-run and pass.
- The implementer's RF62 test did not match my second probe. I added the probe source to it
  (test code only). It fails with the runtime of `aca5ce3e` and passes at `dfb75d2b`.
- On the coordinator's points:
  1. **The broadened capture search** is complete for the declarations a use evaluates. It is
     conservative for record, alias and `object` environment types. No hole found.
  2. **Scoped kept variants** hold up in a battery of rows, toggles, a record prop, two override
     levels, a root change and `reset`. No hole found.
  3. **A record check never evaluates a scoped result.** This is correct, and it is what fixes
     the ownerless handler.
  4. **The independent rebuild model** (`Engine::fresh`) no longer shares the keeping fault, and
     it exposed RF64.
  5. **The lost equality cutoff** for scoped results is acceptable. It costs reruns only for
     readers already marked by a key they read.
- Verified: RF60, RF62, RF63. Reopened: none. New: RF64 (High, predates the round-3 fix).

## Verification Summary (2026-12-05 04:30, stage B round 4)
- Checked against `f0f1cf31`. Passing: `cargo test -p nx-ir-runtime` (all targets, including the
  `Nested` script root and the stress test) and `cargo test -p nx-api --test codegen_parity`
  (372 tests).
- RF64 is verified. `carry_around` held up under deeper nesting, reordered kept instances, and
  keyed rows of stateful components under elements. The random-nesting generator covers its
  stated shapes and catches RF64 when the fix is reverted.
- Final sweep: every finding RF1 to RF64 is `✅ Verified` or `✅ Resolved`, and tasks 4 to 8 are
  all checked. No new findings.
- **Stage B is clean.**

## New Findings Discovered During 2026-12-05 07:30 Review (stage C)

### Scope
**Reviewed:** stage C only, tasks 9.1–9.4, 10.1–10.4 and 11.1–11.4. That is the diff
`origin/feature/template-runtime...a5e552c3`: four commits, `e0d6cf95` to `a5e552c3`.  
**Reviewed code:** `session/meter.rs`, `session/probe.rs`, `session/mod.rs`, `session/engine.rs`
(`Caches`), `session/model.rs` (`render_once` records), `module.rs` (`Ref::found`) and the probe
call sites. Also `nx-api/src/session.rs`, `nx-ffi/src/lib.rs`, `ffi_smoke.rs`, `bindings/c/nx.h`,
`bindings/wasm/native/src/lib.rs` and `build.rs`, `bindings/wasm/src/{host,types,abi}.ts`,
`session.test.ts`, the three content-type golden tests, `ir_session_meter_tests.rs`,
`session_bench.rs`, the CI jobs, both spec amendments, and the docs touched by section 11.  
**Validation:**
- `cargo test -p nx-ir-runtime --features metered` passes.
- `cargo run --release -p nx-api --example session_bench -- --quick` runs.
- `cbindgen` 0.29.4 regenerates `bindings/c/nx.h` byte for byte.
- The header compiles cleanly with gcc 13 (`-std=c99/c11/c2x`), clang 18 (`-std=c11/c23`, with
  `_Static_assert(sizeof(NxEvalStatus) == 4)`) and clang++ (`-std=c++20 -Wundef`).
- Probe tests, added temporarily and then reverted, back RF65 and RF67.

**Checked and found sound:**
- **The C23 enum spelling.** Its underlying type is still `uint32_t`, so the ABI does not change.
- **The ABI bumps.** FFI 14 → 15 and .NET 15; wasm 12 → 13, with the loader test using
  `abiVersion ± 1`.
- **FFI ownership and nulls.** Out-parameters are cleared first. Null handles and null-with-length
  are rejected. `nx_session_free(NULL)` is a no-op. The artifact may be freed before the session.
- **`Caches` invalidation.** Props are keyed by (module, template, node) and captures by (module,
  node). Both depend only on the linked program, so nothing in `set_*` or `reset` can make them
  stale. A failed call keeps the earlier caches.
- **`Ref::found`.** It is keyed by a process-unique `ModuleData::uid`. A different target module
  falls back to the hash lookup and is still correct.
- **Report determinism.** `BTreeMap` counts plus a sort on (module index, kind, index, hole, name,
  event). `time` is excluded from both the comparison and the JSON.
- **The `metered` feature.** It changes only what is counted, never fuel or control flow.
- **The amended scenario "Selecting a row is counted in template terms".** The amendment is
  justified. A pick runs `RowView`'s handler, which emits `Picked`, and then `Page`'s bound
  `State.Update`: two handler runs. Each `class` block's branch leaf is "a block or leaf nested in
  a branch", which the spec's own site rule places at a `node` site. The original wording
  contradicted those rules.
- **The 10.3 and 10.4 SDK tests.** They drive real `DomApplier` and `HostMirror` instances and
  check that no session stream holds a kind-6 type in Rust, the TS mirror and the DOM applier.

### ✅ Verified - RF65 A flush or reset that fails at `maxBatchCells` (or in encoding) still adds its site counts to the meter report
- **Severity:** Medium
- **Evidence:** `Session::call` adds `finished.counts` as soon as the engine's work succeeds
  (`session/mod.rs:336`). `flush` and `reset` then run `batch(...)`, which can still fail at the
  batch cap (`mod.rs:127`) or in `encode`. When that happens the call fails, but its counts are
  already in `self.counted`. This contradicts the doc comment on `MeterReport`, design.md ("A
  failed call reports nothing") and `specs/value-stream/README.md:184`.

  Probe (temporary, reverted):
  1. Start the rows page with 5 rows and `max_batch_cells` set to the first batch's cells.
  2. `set_arguments(count = 500)`, flush, then tap *Append* and flush again.
  3. The second flush fails with "The batch holds 5518 cells, more than the 490 maxBatchCells
     allows".
  4. `take_meter_report()` then holds **13 site lines** and 0 flushes.

  `fuel_spent()` also reports the failed call's fuel, which is acceptable. No test covers a failed
  call's report.
- **Recommendation:** Add the counts in `flush` and `reset` only after `batch` succeeds, next to
  `counted.wrote`, rather than in `Session::call`. Keep the add in `call` for
  `dispatch`/`set_*`. Add a metered test: a flush that fails at `maxFuel` and one that fails at
  `maxBatchCells`, each followed by an empty report.
- **Fix:** `Session::call` no longer adds counts. Each caller takes them once its whole call has
  succeeded (`Session::took`): `flush` and `reset` only after `batch` returns, so a batch refused at
  `maxBatchCells` or in encoding leaves no site count and no flush entry. `dispatch` and the `set`
  calls still add theirs on success. Test `a_failed_flush_or_reset_reports_nothing` (metered) fails
  a flush at `maxFuel`, a flush at `maxBatchCells` and a reset at `maxBatchCells`, and checks an
  empty report after each. The README and design.md statements are now true.
- **Verification:** Verified at `c39b21bd`. `Session::call` no longer counts. `took` adds the counts only after `batch` succeeds in `flush` and `reset`, and on success in `dispatch` and `set_*`. A handler failure in `dispatch` returns before `took`. `a_failed_flush_or_reset_reports_nothing` covers `maxFuel`, `maxBatchCells` and a reset at `maxBatchCells`. `cargo test -p nx-ir-runtime --features metered --lib` passes (53 tests).

### ✅ Verified - RF66 The 9.4 probe counts only hashed lookups, so linear by-name field lookups on the flush path are invisible
- **Severity:** Low
- **Evidence:** `probe::name_hash` is called only at `HashMap` lookups (`by_identity`, `by_name`,
  the environment index and `shapes`). The spec's requirement says the reactive path "SHALL NOT
  look a field up by name, hash a name or build a name-keyed map". Yet the flush path still
  matches fields by name with linear scans that nothing counts:
  - `get_field` (`value.rs:280`) in `place.rs:1711`, a default prop read from the whole
    construction;
  - `place.rs:2249` and `:2263`, `Props::Whole` writing each prop and emit by name;
  - `place.rs:1642`, a spread bag matched to props by `position(|f| f.name == name)`.

  So a regression that moves a hot path to `get_field` keeps the 9.4 test green. Design.md's line
  "zero name lookups" overstates what the counter measures.
- **Recommendation:** Either count `get_field`/`set_field` and the by-name `position` scans as
  name lookups and assert zero for the two scenarios, or narrow the design/test wording to "name
  hashes". Also add a third 9.4 flush in which a component takes a spread or a whole descriptor,
  so the `Props::Whole` path is covered.
- **Fix:** The probe now counts linear by-name lookups too: `name_scans` in `get_field`, `set_field`
  and the spread bag's `position` scan, with the evaluator's member reads (`row.id`) counted apart
  as `member_reads`. Counting them found one real lookup on the flush path, in the held-record
  scenario: `normalize_fields` looked each declared field up by name. It now matches a record whose
  fields are in declared order by position, in one pass, and falls back to names for input in
  another order. The 9.4 test asserts zero hashes, scans, maps and conversions for both flushes, and
  exactly 50 member reads for the selection (one per row's `selected` hole). The test's doc comment,
  design.md and the delta spec (requirement text and scenario) now say what is outside the claim:
  member reads in a hole's own expression, and the `Props::Whole` path for a node with a spread or a
  conditional property. Not done: a third flush over `Props::Whole`. No corpus program a session
  script runs has such a node, the probe is private to the runtime crate's tests, which cannot
  compile NX source, and that path matches by name by design, so it would assert a non-zero count.
- **Verification:** Verified. The positional match in `normalize_fields` is equivalent to the old by-name match. The fast path accepts only when every input field was consumed in strictly increasing declared order, so each input names a distinct declared field (no unknown field, no duplicate), and the field that `get_field` would find is the one matched. Any other input falls back to the old unknown-field check and by-name lookup: host records in another order, extra fields, duplicates, or a field out of place. Fields left out (optional, or with defaults) get `None` in both paths, so default and `require_explicit` handling is unchanged. The new `name_scans` and `member_reads` counters cover the linear lookups. The test pins 50 member reads and zero of everything else. The delta spec now names the two exemptions. Leaving out a `Props::Whole` flush is acceptable, because that path matches by name by design and the spec now says so.

### ✅ Verified - RF67 `dispatch` and `set_arguments` drop the caches their engine call filled, so each dispatch hashes names again
- **Severity:** Low
- **Evidence:** `dispatch` (`mod.rs:540`) and `set_arguments`/`set_environment` (`mod.rs:352`,
  `:412`) keep `finished.live` and discard `finished.caches`. Only `start`, `flush` and `reset`
  store them. Design.md says the stage C fix moved the prop and capture tables into `Caches`
  because "each call derived them again by name". That still holds for dispatch.

  Probe (temporary, reverted): on the rows page, three rounds of tap-then-flush count
  `name_hashes` 12, 9 and 9 per dispatch, against 0 for each flush. `set_arguments` counts 2.

  The spec's zero-count requirement covers only the flush, so this is a gap in the fix rather than
  a spec violation.
- **Recommendation:** Store `finished.caches` in `dispatch` and `set_*` as well. Caches hold only
  program-derived data, so keeping them after a later failure is safe. Optionally extend the 9.4
  test to assert a bound for a second dispatch.
- **Fix:** `dispatch`, `set_arguments` and `set_environment` now keep the caches their call filled
  (`Session::took`). Measured afterwards, a later dispatch still hashes 9 names: they are not the
  caches but the handler itself, whose value names its module, declaration and action so that it
  serializes, and running it finds each by name. That is left as it is and recorded in design.md.
  Test `a_dispatch_hashes_a_fixed_number_of_names` asserts that the second and third dispatch hash
  the same number of names, at most 9, on a page of 20 rows and of 80, build no name-keyed map and
  convert once; the delta spec gains the scenario. A second `set_arguments` is not asserted: binding
  root arguments resolves parameters by name by design.
- **Verification:** Verified. `dispatch` and `set_*` keep their caches through `took`. The remaining 9 hashes per dispatch are fixed regardless of page size (20 vs 80 rows) and come from resolving the handler value's module, declaration and action by name. The spec constrains only the flush path, and design.md and the new scenario document the residue, so this is acceptable. Caching the resolution per held token would remove it later.

### ✅ Verified - RF68 The wasm session's 512 KiB default rests on a wrong stack size, and 10.2a does not run on a small stack
- **Severity:** Medium
- **Evidence:** `bindings/wasm/native/build.rs:15` links the module with
  `-zstack-size=16 MiB`. Yet `lib.rs:815` ("a mebibyte as the toolchain links it"), design.md
  (*Exposure*, "Its stack is a mebibyte of linear memory") and `bindings/wasm/README.md:461` all
  say the module's stack is 1 MiB and halve the budget on that basis.

  So the stated hazard, that the default budget "could not stop a build before a trap", does not
  exist for the linear-memory stack. The limit that can actually trap is the engine's native stack,
  which holds the wasm frames. `build.rs:10` says a module cannot raise it, and `Stack` (address of
  a shadow-stack local) cannot measure it.

  The 10.2a test (`session.test.ts:202`) passes only because it lowers `maxStackBytes` to 64 KiB
  on a 16 MiB stack. It never runs "on a WebAssembly target whose stack is smaller than the default
  budget" (spec scenario), and it shows nothing about the native-stack limit.

  Failure scenario: a host raises `maxInstanceDepth` (as the test does) and keeps the default
  512 KiB budget. A self-rendering root could exhaust V8's native stack before 512 KiB of shadow
  stack is used. The SDK then reports `NxHostCrashedError`, not a `maxStackBytes` diagnostic, and
  no test probes this.
- **Recommendation:**
  - Correct the rationale in `lib.rs`, design.md and the README.
  - Choose the default from a measurement of native-stack use per NX nesting level in Node/Chromium
    (as `build.rs` did for `MAX_RECURSION_DEPTH`), or say plainly that `maxInstanceDepth` is the
    bound that protects the native stack.
  - Make 10.2a run with a module or host that really has a small stack, or reword the task. One
    option is a test-only build linked with `-zstack-size` below 512 KiB, so the default budget is
    larger than the stack.
- **Fix:** The stack facts are corrected in `lib.rs`, design.md and the wasm README: the
  linear-memory stack is 16 MiB and never the limit; the engine's native stack is what traps. The
  default was chosen from a measurement in Node 22 over a function and a component that render
  themselves with the nesting limits raised: the engine traps when the linear-memory stack has used
  about 1.17 times the native stack's size (about 1,150 KiB on V8's default 984 KB, 580 KiB on
  `--stack-size=492`, 300 KiB on `--stack-size=246`). So the runtime's 1 MiB default sits just under
  the trap, and 512 KiB, which stays the module's default, is under half of it and still stops a run
  on half the native stack. Tests: the reviewer's failure scenario (raised `maxInstanceDepth`,
  default budget) now ends naming `maxStackBytes (524288)` with `host.crashed` false; and a child
  Node process with `--stack-size=246`, a native stack smaller than the default budget, shows the
  default budget trapping there (`NxHostCrashedError`) and a budget fitted to the stack, 128 KiB,
  ending the run naming `maxStackBytes` (`test/fixtures/session-small-stack.mjs`).
- **Verification:** Verified. The rationale is corrected in `lib.rs`, design.md and the README. I built the module and ran `vitest run test/session.test.ts` (8 passed). I also ran the fixture under `--stack-size` 200, 246, 300, 400 and 492. With the default budget, every size up to 400 traps and 492 ends at `maxStackBytes`. With the 128 KiB budget, every size ends at `maxStackBytes`. This matches the measured ratio of about 1.17. At 246 the trap happens near 290 KiB of linear stack, about 43% below the 512 KiB default, so the test's `NxHostCrashedError` assertion would break only if V8's frames shrank sharply. It is acceptable, though it asserts a crash as the expected outcome. The new nx-ffi default is a separate problem (RF74).

### ✅ Verified - RF69 Malformed session input from a JS host is reported as a module-internal error, not `NxEvaluationError`
- **Severity:** Low
- **Evidence:** `SessionError::Request` covers request JSON that does not parse, an unknown limit
  (`deny_unknown_fields`), and arguments or environment values that are not canonical `NxValue`.
  The wasm export maps it to `STATUS_INTERNAL_ERROR` (`lib.rs:832`). The TS host turns that into
  `NxWasmError`, documented as the module failing to load or answering "in an unexpected shape".

  Failure scenario: from plain JS, `artifact.startSession({ root: "Counter", limits: { maxfuel: 1 }
  })` or `session.setArguments({ when: { $type: 5 } })`. Each throws `NxWasmError`, while the
  `NxSession` docs say "A call that fails throws `NxEvaluationError`". The C ABI maps the same
  errors to `NxEvalStatus_Error` with an `ffi-error` diagnostic, so the two transports disagree.
- **Recommendation:** Map `SessionError::Request` to `evaluation_error` with one diagnostic (code
  e.g. `nx-session-request`) in both transports. Alternatively, document the `NxWasmError` case on
  `startSession`/`setArguments`/`setEnvironment`. Add a test either way.
- **Fix:** A request a host wrote that cannot be read is now one diagnostic with the code
  `nx-session-request` (`nx_api::SESSION_REQUEST_CODE`) in both transports: JSON that does not
  parse, an unknown member or limit, a value that is no canonical value. `SessionError::Request`
  became `SessionError::Transport`, used only for what the transport cannot carry (bytes that are
  not UTF-8, a result that does not serialize). Tests: `ffi_smoke.rs` (bad JSON, `maxfuel`, `{
  "$type": 5 }`, session usable after) and `session.test.ts` (the same through `startSession`,
  `setArguments` and `setEnvironment`, each an `NxEvaluationError`). Both READMEs name the code.
- **Verification:** Verified. Unreadable request JSON, unknown members and non-canonical values become one `nx-session-request` diagnostic in both transports, through `SessionError::Diagnostics`. `Transport` is kept for non-UTF-8 bytes and serialization failures. The wasm `session.test.ts` case and the `ffi_smoke.rs` cases pass.

### ✅ Verified - RF70 `with_session` claims a panic leaves the session at its last state, but `set_environment` and `dispatch` mutate before the engine call
- **Severity:** Low
- **Evidence:** The comment at `nx-ffi/src/lib.rs:1025` says a panic part way through leaves the
  session at its last state, and the handle stays usable after `NxEvalStatus_Panic`. That is not
  true for these two calls:
  - `Session::set_environment` assigns `self.now.environment`, calls `change_roots` and marks
    watchers (`mod.rs:400–403`) before `self.call`. A panic inside the call unwinds past the
    `before` restore and leaves the new environment in place with no `Environment` input recorded.
  - `dispatch` advances `inbound` (`mod.rs:516`) before its call.

  The next flush then runs on a half-applied state, which a host cannot see.
- **Recommendation:** Poison the handle after a caught panic, so that later calls return
  `NxEvalStatus_Panic` or `InvalidArgument` until it is freed. Or make the comment true by moving
  the mutations after the call. A test-only panic hook in `ffi_smoke.rs` can pin the behaviour.
- **Fix:** Made the comment true instead of poisoning the handle. `set_environment` now marks a copy
  of the live tree and assigns the environment and the tree only after the engine call returns, and
  `dispatch` takes its sequence number after the call (still taken when a handler fails).
  `Session::call` runs over copies and changes nothing but the reported fuel. Test
  `a_call_that_panics_leaves_the_session_as_it_was` arms a test-only panic point at the start of the
  engine call, panics a `set_environment` and a `dispatch`, and checks the environment, the dispatch
  sequence, an idle flush and the rebuild are what they were, then that the same calls go through.
  The comment in `with_session` says this and points to the test; the C README says the handle is
  usable after `NxEvalStatus_Panic`. The pin is in the runtime crate, since the FFI has no way to
  make the engine panic.
- **Verification:** Verified. `set_environment` now marks a copy and assigns the environment and tree only after the call. `dispatch` advances `inbound` only after its call returns, success or failure, and not on a panic. `a_call_that_panics_leaves_the_session_as_it_was` pins both. Semantics are otherwise unchanged. Copy cost is unchanged for `flush`, `reset`, `dispatch` and `set_arguments`, each still one clone of the live tree. `set_environment` now clones it twice (RF75).

### ✅ Verified - RF71 Section 11 docs miss two items 11.2 names and contradict the code in three places
- **Severity:** Low
- **Evidence:**
  - **Two 11.2 items are missing from `docs/nx-ir-format.md`.** Task 11.2 asks it to say "that a
    session reads the environment by place as ordinary evaluation does" and "what an `envContent`
    node costs in fuel". The doc does neither. Its *Rust runtime* paragraph lists the fuel events
    without `envContent`, and *Markup formulas* gives only the operation cost (line 1149). The
    rules exist only in `specs/value-stream/README.md` and the crate README.
  - **`specs/value-stream/README.md:183`** says "`flushes` has one entry for each batch the call
    wrote". The code records an entry for every successful `start`/`flush`/`reset`, including a
    flush that wrote nothing (`{ops: 0, cells: 0}`). Line 184's "A call that fails reports nothing"
    is false until RF65 is fixed.
  - **`docs/nx-value-stream.md:313`** says `NX_UPDATE_CORPUS=1 cargo test -p nx-value-stream`
    "regenerates the goldens", straight after introducing the `runtime/` and `render-once/`
    goldens. Those are regenerated by `cargo test -p nx-ir-runtime --features metered`, as
    `specs/value-stream/README.md:147` says.
  - **The crate README's metering example (`README.md:325`)** promises output of the form
    `main.nx hole (template 3, hole 0): holeRun 2`, but its `println!` prints `main.nx Hole 3:
    holeRun 2`. Its prose also puts iterations and key matches at expression-node sites, while a
    for block that is a hole's node counts them at the `hole` site.
  - **The crate README's *Sessions* section doesn't use the framing Bret prefers.** The wasm
    README's version is good: "the model is React's and SwiftUI's", then three differences. The
    crate README's section instead re-describes each call at length and could open with the same
    framing.
- **Recommendation:** Add the two sentences to `nx-ir-format.md`. Fix the three inaccuracies. Give
  the crate README's *Sessions* the wasm README's "same as React/SwiftUI, except …" opening.
- **Fix:** `docs/nx-ir-format.md` (*Rust runtime*) now says a session reads the environment by place
  as ordinary evaluation does, and what an `envContent` node costs in fuel (one unit where it is
  evaluated; placing costs nothing of its own). `specs/value-stream/README.md` says `flushes` has an
  entry for each successful `start`, `flush` and `reset`, with zeros for a flush that wrote nothing,
  and that a failed call reports nothing, which RF65 made true. `docs/nx-value-stream.md` says which
  goldens each update command regenerates. The crate README's metering example prints what its
  comment shows (`main.nx hole 3.0: holeRun 2`) and its prose puts iterations and key matches where
  the loop is. Its *Sessions* section opens with the React/SwiftUI framing and four differences,
  replacing the call-by-call description.
- **Verification:** Verified. `nx-ir-format.md` now states the by-place environment rule and the `envContent` fuel. The `flushes` entry semantics, the regenerate commands and the README example are corrected, and the crate README's *Sessions* section opens with the React/SwiftUI framing. `openspec validate --strict` passes.

### ✅ Verified - RF72 The session-performance CI job can never fail, so a broken harness goes unnoticed
- **Severity:** Low
- **Evidence:** `build.yml` gives the `session-performance` job `continue-on-error: true`. The
  harness asserts behaviour, for example `fuel_spent() == 1` and "a flush with nothing to do
  writes nothing" in `one_cell`, and it `expect`s every start, dispatch and flush. If a change
  breaks the harness or those invariants, the job turns grey-yellow and the PR stays green.

  Nothing else builds the example: `cargo test --workspace` compiles examples, but none of the
  metered or clippy steps run it. Also, `corpus_build` silently skips roots that fail to start,
  reported only as "n of m". Timings rightly compare nothing.
- **Recommendation:** Keep the timings non-gating, but run `--quick` as a gating step (in this job
  without `continue-on-error`, or in the Rust test job) so a crash or a failed assertion fails CI.
  Make `corpus_build` fail when a root that the goldens record as starting fails.
- **Fix:** The Rust test job now runs `cargo run --locked -p nx-api --example session_bench --
  --quick` as a gating step, so a crash or a failed assertion in the harness fails CI. The
  `session-performance` job keeps `continue-on-error` and only reports timings. `corpus_build` reads
  each script's expectations, times only the roots the goldens record as starting, and panics when
  one of those does not start.
- **Verification:** Verified. The Rust test job runs `session_bench -- --quick` as a gating step. `corpus_build` panics when a root the goldens record as starting does not start. The timing job alone stays non-gating.

### ✅ Verified - RF73 A flush with no inputs still copies the whole live tree
- **Severity:** Low
- **Evidence:** `flush` always runs `self.call(true, …)`, which clones `self.now.live` and
  `self.caches`, even when `self.inputs` is empty and nothing can be dirty. The harness and
  `specs/future.md` measure this idle flush at 99 µs at 1,000 rows and 36.7 ms at 100,000, which is
  the full per-call copy.

  A `DomApplier` host typically calls `flush` after every `send`. A tap whose handler takes no
  action, or a stale token, therefore pays the full copy for nothing. `future.md` attributes the
  whole cost to copy-on-write and proposes chunked structures, but this case needs no copy at all.
- **Recommendation:** Return `Ok(None)` early when `inputs` is empty and no watcher is dirty. Check
  that `set_arguments` with unchanged values, which records no input, cannot leave dirty state.
  Then re-measure and update the `future.md` table and its "nothing changed" column.
- **Fix:** `flush` returns `Ok(None)` at once when no input was recorded since the last flush,
  without cloning the tree or the caches (the metered build still records the flush, with no ops).
  Nothing can be dirty then: `dispatch` and `set_environment` record an input whenever they change
  the session, `set_arguments` takes the changed tree only when it records one, and a failed flush
  restores the flushed state and clears the inputs. Test `a_flush_with_no_input_runs_nothing` covers
  a fresh session and a stale token. Re-measured (release, median of 21): the idle flush is 0.1, 0.4
  and 0.9 µs at 1,000, 10,000 and 100,000 rows, down from 99 µs, 1.24 ms and 36.7 ms; the one-cell
  flush is 102 µs, 1.28 ms and 38.6 ms. `specs/future.md` has the new table and no longer attributes
  the idle flush to copy-on-write.
- **Verification:** Verified. The early return relies on `inputs` being empty, and that implies nothing is dirty:
  - `dispatch` and `set_environment` always record an input when they take a changed tree, including a dispatch whose handler changes nothing. That case just runs an empty update.
  - `set_arguments` with equal values takes no tree and records nothing.
  - A failed flush restores the flushed state and clears the inputs.
  - `reset` does not take the shortcut.
  - A stale-token dispatch records an input, so its flush runs the engine (fuel 0, no batch) rather than the shortcut. This is harmless, and the test passes either way.

  The metered build still records an idle flush as `{0,0}`, which matches the corrected README.

### Questions
- Should the native transports (`nx-ffi`) also lower the session's default `max_stack_bytes`? A .NET
  thread-pool or macOS secondary thread can have 512 KiB–1 MiB of stack in total, with part of it
  already used when the call arrives. The README's small-stack guidance applies, but the FFI
  docs don't mention `maxStackBytes`.
  - **Answer:** Yes. `nx-ffi` now starts a session with a default `maxStackBytes` of 256 KiB, a
    quarter of the runtime's, so a thread with half a mebibyte of stack ends a runaway build in a
    diagnostic. A host with more sets `maxStackBytes` in the request. The header comment on
    `nx_session_start`, the C README and design.md (*Exposure*) say so, and
    `a_self_rendering_root_ends_at_a_limit_on_the_default_stack_budget` in `ffi_smoke.rs` pins the
    default.

### Summary (stage C)
- Stage C is in good shape where it matters most:
  - The meter is deterministic.
  - `Caches` and `Ref::found` are correct, with no invalidation hazard.
  - The FFI ownership, null handling, ABI bumps and regenerated header are sound.
  - The SDK tests exercise real batches through `DomApplier`.
  - The amended spec scenario is justified.
- New findings: RF65 (Medium, a failed flush leaks its counts into the report), RF68 (Medium, the
  wasm stack default rests on a wrong stack size and 10.2a doesn't test a small stack), and RF66,
  RF67, RF69–RF73 (Low).

## New Findings Discovered During 2026-12-05 08:15 Verification

### ✅ Verified - RF74 The nx-ffi default stack budget of 256 KiB fails legitimate pages past about 33 nested components in release, and 7 in debug
- **Severity:** Medium
- **Evidence:** The fix for the RF68 question makes `nx_session_start` default to `maxStackBytes`
  256 KiB (`crates/nx-ffi/src/lib.rs:1040`). That cuts off ordinary,
  terminating trees.

  Probe (temporary, reverted): start
  `component <C n:int /> = { <div>{if n > 0 { <C n={n - 1} /> }}</div> }` through `nx_session_start`
  with no options, raising `n` until the start fails.

  | Build | Budget | Deepest `n` that starts |
  | --- | --- | --- |
  | Release | default 256 KiB | 33 |
  | Release | 1 MiB | ≥ 99 |
  | Debug | default 256 KiB | 7 |
  | Debug | 1 MiB | 31 |

  Every failure is `nx-ir-resource-limit` naming `maxStackBytes (262144)`. So an FFI host fails a
  page about 34 components deep (wrapper, layout and list components add up quickly), far below
  `max_component_depth` (100), which the docs present as the nesting limit. A host or test built
  in debug fails at 8.

  The trade-off (safety on a 512 KiB thread) is not stated in terms a host can act on. The header
  says "raise it on a thread with a large stack that renders deeply nested output" but gives no
  depth figure. The new test pins only the runaway case.
- **Recommendation:** Pick the default from a measurement of bytes per nested component in a
  release build, as the wasm default was. Either default to 512 KiB, as the wasm module does, which
  still leaves a 1 MiB thread room, or keep 256 KiB and state the resulting depth in the header
  and the C README ("about 30 nested components; raise `maxStackBytes` for deeper output"). Add an
  `ffi_smoke` test that a 30-deep component chain starts on the default.
- **Fix:** Measured as the wasm default was. In a release build a component nested in itself uses
  about 8 KiB of native stack for each level and a template instance about 4 KiB: 256 KiB renders 30
  components (62 template instances), 512 KiB 62 (125) and 1 MiB 125 (253); a debug build renders a
  quarter of that. Reaching `maxComponentDepth` 100 needs about 820 KiB, and a thread given 512 KiB
  can spare about 256 KiB, so no one value does both. The default is now 512 KiB, and the
  thread-stack requirement is documented: the header comment on `nx_session_start` and the C README
  state the depth (about 60 nested components), say the calling thread needs a mebibyte of stack or
  must set `maxStackBytes` to what it has free (about 256 KiB and 30 components on a 512 KiB
  thread), and give 820 KiB for depth 100. design.md has the table.
  `a_deep_page_starts_on_the_default_stack_budget` starts a chain of 50 components on the default in
  release and 12 in debug, and the runaway test now expects `maxStackBytes (524288)`. The answer
  under *Questions* above still names 256 KiB; this note supersedes it.
- **Verification:** Verified at `3de40cbf`. Re-probed through `nx_session_start` (temporary, reverted):

  | Shape and budget | Release | Debug |
  | --- | --- | --- |
  | Self-nesting component, default 512 KiB | 67 deep | 15 deep |
  | Self-nesting component, 256 KiB | 33 | 7 |
  | Self-nesting component, 820 KiB | stops at `maxComponentDepth (100)` | — |
  | Self-nesting template function, 512 KiB | 131 | 26 |

  Every other stop names `maxStackBytes`. These numbers match the documented figures: "about 60
  components / 125 template instances", "about 30 at 256 KiB", "820 KiB reaches 100", and debug
  "about a quarter" (measured 22%). The header and C README carry the same figures and the
  thread-stack requirement, and the regenerated `nx.h` matches cbindgen 0.29.4 byte for byte.

  `a_deep_page_starts_on_the_default_stack_budget` is meaningful in both builds, because each
  depth fails on the old 256 KiB default (12 > 7 in debug, 50 > 33 in release) and passes on
  512 KiB. Debug has only 3 levels of headroom (12 vs 15), which is acceptable for a regression
  guard. One nit: the design.md table's "1 MiB → 125 components" row is an extrapolation that
  `maxComponentDepth` (100) caps.

### ✅ Verified - RF75 `set_environment` now copies the live tree twice
- **Severity:** Low
- **Evidence:** The RF70 fix copies the slot vector twice, and each copy is O(tree size):
  - `let mut live = self.now.live.clone();` (`session/mod.rs:418`) marks a copy;
  - `self.call(Some((environment.clone(), live.clone())), …)` (`:426`) copies it again for the engine.

  The second copy is kept only for the `bound == false` branch. There the engine left the tree
  unchanged, so `finished.live` would serve as well. Before the fix there was one copy. At 100,000
  rows a copy costs about 18 ms (the `set_arguments` column of `specs/future.md`), so an
  environment change pays about twice that before its flush. The one-cell timing in the RF70 fix
  note measures `set_arguments` and `flush`, not this call.
- **Recommendation:** Move `live` into the call (`Some((environment.clone(), live))`) and take
  `finished.live` in both branches. Or have the `bound == false` path return the tree the engine
  was given.
- **Fix:** `set_environment` moves the marked copy into the engine call and takes the tree the call
  finished with in both cases, so the tree is copied once. Checked with the session scripts and the
  stress test, which changes environments against the rebuild model, in both builds.
- **Verification:** Verified. `set_environment` now moves the marked copy into the call and takes
  `finished.live`, so the tree is copied once. When binding changes nothing, the engine leaves the
  given tree as it was, and that tree is the one taken. `cargo test -p nx-ir-runtime` (all targets,
  including session scripts and the stress test), `--features metered --lib` and
  `nx-api --features metered --test codegen_parity ir_session` (70 tests) pass.

## Verification Summary (2026-12-05 08:15, stage C round 1)
- Checked at `c39b21bd`. Passing:
  - `cargo test -p nx-ir-runtime --lib`, with and without `--features metered`;
  - `cargo test -p nx-ffi`;
  - `vitest run test/session.test.ts` on a freshly built module;
  - the small-stack fixture under five native stack sizes;
  - `openspec validate --strict`.
- Verified: RF65 to RF73 (nine). Reopened: none. New: RF74 (Medium), RF75 (Low).

## Verification Summary (2026-12-05 08:50, stage C round 2)
- Checked at `3de40cbf`. Passing:
  - `cargo test -p nx-ffi`, plus the deep-page test in release;
  - `cargo test -p nx-ir-runtime` (all targets) and `--features metered --lib`;
  - `cargo test -p nx-api --features metered --test codegen_parity ir_session`;
  - the header regeneration check.
- Verified: RF74, RF75. Reopened: none.
- Final sweep: every stage C finding, RF65 to RF75, is `✅ Verified`. The fix rounds introduced
  no new issue: the all-or-nothing `Session::call`, `took`, the idle-flush shortcut, positional
  field matching, `nx-session-request` and both stack defaults hold. Tasks 9.1 to 11.4 are done,
  and 11.5 belongs to the archive step.
- **Stage C is clean.**
