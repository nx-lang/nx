# Independent Codex spec review of D10

- Model: `gpt-6.3-astra` (GPT-6.3-Astra)
- Reasoning effort: high
- Codex version: codex-cli 0.177.4
- Wall time: 540 s (9 min 0 s)
- Commit reviewed: 016ec6ea74ea24e9bcb6abb0f911cb292db9cea6
- Run: `codex exec --ignore-user-config --sandbox read-only`; told not to read `review.md`

Below is Codex's final report, unedited.

---

## Findings

I found **three High-severity issues and seven Medium-severity issues**. The folding strategy is viable, but D10 needs another amendment before implementation. Several of its assumptions conflict with behavior already present in both runtimes.

References below use these directory abbreviations.

- **Change** — `openspec/changes/add-lean-live-tree/`
- **Spec** — `openspec/changes/add-lean-live-tree/specs/reactive-runtime/spec.md`
- **Rust** — `crates/nx-ir-runtime/src/session/`
- **TS** — `runtime/typescript/src/session/`

### 1. High — A held construction can have `listed = true`

**Confidence — Very high. Confirmed against the running TypeScript engine.**

**References** — Change `design.md:421–427,448–456`, Spec `170–178`, Rust `lean.rs:123–158,257–270`, `place.rs:690–720,1020–1028`, TS `lean.ts:76–91`, `place.ts:542–562`, `live.ts:1137–1147`.

D10's position table says a held level has `listed = false` because it holds one construction. Both engines normalize the value against its field or function result type before determining `listed`, and only then splice it into items. Normalization can produce a sequence containing exactly one fragment.

There is already a counterexample in `specs/ir-conformance/environment-placed-handlers/main.nx:7,25,30–36`. I inspected the unfolded `Framed` session and confirmed that the held `Box` has `listed = true`, while its own body instance has `listed = false`.

This distinction is observable. Composition uses `listed` to choose between a node and a list containing one node. I also confirmed that distinction with an in-memory typed function-result probe.

**Suggested fix** — Preserve the actual normalized `listed` flag of the outer held position, including on rerun. Restrict the constant-false rule to inner construction positions whose context guarantees it. Keep position metadata even when the computation record is shared and empty. Add a singleton sequence-returning root and a normalized field case to 5.9.

### 2. High — The proposed constant-time bound calculation uses an incorrect declaration invariant

**Confidence — Very high. Confirmed with existing corpus placements.**

**References** — Change `design.md:559–567,607–627,636–644`, `tasks.md:148–155`, Spec `89–99,132–135`, Rust `lean.rs:280–313`, `place.rs:1910–1951`, TS `lean.ts:201–244`, `place.ts:1320–1357`.

D10 proposes precomputing the number of prop entries of **every level**, including level zero, from the declaration. An alias consumes no entry, however, and alias eligibility depends on the incoming construction, its evaluation mode and the availability of a source cell.

The existing `Badge` declaration demonstrates this in `specs/ir-conformance/lean-live-tree/main.nx:112–129`.

| Placement | Alias count | Required prop entries |
|---|---:|---:|
| `Shown` | 1 | 1 |
| `Spread` | 0 | 2 |

The spread forces whole evaluation. Both placements use the same declaration.

With a lowered cell bound of one and no captures, these placements require different folding decisions. A single declaration total cannot produce both. Overcounting violates the mandatory folding rule and census. Undercounting risks overflowing the packed reference.

**Suggested fix** — Precompute the suffix contributions from the fixed body construction edges. Calculate level zero's actual non-alias prop count from its incoming construction and capture/creator context before reservation. Define how alias origins are determined before a slot exists. Add independent lowered-bound tests for cells and computations alongside the level-count test.

### 3. High — The prop-entry model omits a reactive computation used by both engines

**Confidence — Very high.**

**References** — Change `design.md:611–622,636–652,806–811,865–868`, `tasks.md:99–105,158–164`, Spec `132–135`, Rust `engine.rs:1682–1714`, `place.rs:2078–2110,2199–2206`, `flush.rs:452–503`, TS `engine.ts:2596–2628`, `place.ts:1327–1353,1389–1413,1475–1497`, `flush.ts:563–594`.

Both runtimes have a **fixed group computation** containing static construction entries and inline child nodes. The group can read reactive cells, records dependencies, stores multiple intermediate values and reruns when marked. It has no enclosing prop-hole charge of its own.

D10 describes static entries without computations and computed entries whose runs each charge a hole. Neither description covers this group.

An existing example is `Forwarded` in `specs/ir-conformance/lean-live-tree/main.nx:161–169`. Its `Wrap` receives an inline `RowData` construction that depends on `n`. The TypeScript fixed group tracks that dependency. Losing it can leave the displayed record and subsequent emitted action payload stale. Treating it as an ordinary prop hole adds fuel.

Multipart content props also require intermediate results so one changed part can be recombined with unchanged parts.

**Suggested fix** — Specify the fixed group explicitly, including its contribution to computation bounds, cached results, dependency recording, rerun order, recombination and charging. Preserve the separate whole-evaluation rule that charges each actual IR hole, as Rust `place.rs:2279–2286` and TS `place.ts:1517–1525` do. Exercise both cases with updates, dispatches and meter comparisons.

### 4. Medium — TypeScript's identity reporter still requires a distinct key for each logical component

**Confidence — High.**

**References** — Change `design.md:403–404,846–855`, `tasks.md:175–186,208–217`, Spec `180–182,393–398`, TS `identity.ts:353–359,369–391`, `session.ts:1464–1481`.

D10 covers component enumeration and several identity helpers, but misses a second dependency on unique slot IDs in the TypeScript identity reporter.

`session.ts` builds a `Map` from `ReloadState.id` to the written reload path. Both `instances` and `enclosing` subsequently consult that map. Returning one reload entry per level while retaining the physical slot ID causes later paths to overwrite earlier ones.

For `Frame` folded onto `Counter`, the reporter could retain both entries while writing the `Counter` path for both.

**Suggested fix** — Make the reload entry and enclosing-instance keys identify the logical component by slot and level, including the own part. Alternatively, write each entry's path directly and use a qualified key for the enclosing lookup. Include `session.ts` in 5.8 and assert all three identity outputs for a multi-level chain ending in a stateful component.

### 5. Medium — D10 permits aliases on a stateful component end

**Confidence — Very high.**

**References** — Change `design.md:654–657`, Spec `272–282`, Rust `lean.rs:277–291`, TS `lean.ts:196–205`.

D10 says an alias of a component instance end may name a level's prop entry. A component instance end declares state, and both existing alias implementations explicitly exclude components that declare state.

The distinction matters for the `Frame` → `Counter` scenario. Even when `step={step}` is a direct read, `Counter` retains its own prop cell and prop computation. Turning that read into an alias would remove a run, its normalization and its hole charge.

**Suggested fix** — Allow an inner stateless level's alias to name a level cell. Require a stateful end's prop computation to read that cell and write its own independent prop cell. Pin the run and fuel count in the existing `Counter` scenario.

### 6. Medium — TypeScript deferral needs logical component and hole-site resolution

**Confidence — High.**

**References** — Change `design.md:645–649,806–818`, `tasks.md:227–231`, TS `flush.ts:79–92,117–133,282–324`, `journal.ts:598–604`.

Task 5.8 covers extending `runsToSame` to level entries, but the current deferral mechanism has two additional assumptions.

- `live.running === id` excludes the entire running slot. A write from one level to a later level now satisfies that guard even though those computations previously belonged to separate slots.
- `deferredSite` recovers the charged site from the physical slot kind and computation index. A level on a block could receive the block's site. A level on a template instance could index beyond its entries.

The first issue can eliminate an existing optimization. The second can produce incorrect meter attribution or an internal error.

**Suggested fix** — Specify the logical running position for deferral eligibility, independently of the physical-slot scheduling guard. Require deferred charges to resolve the original construction and IR hole index through the level record. Test an outer prop change that leaves an inner exact comparison unchanged, with deferral enabled and disabled.

### 7. Medium — The stack exception does not cover TypeScript's actual stack failures

**Confidence — High.**

**References** — Change `proposal.md:74–77`, `design.md:857–861,885–895`, `tasks.md:204–207`, Spec `184–187,483–491`, TS `session.ts:60–61,266–275`, `../evaluate.ts:402–411,495–496`, `items.ts:679–690`.

The sole exception to observable equivalence is an outcome decided by `maxStackBytes`. TypeScript validates that option and ignores it. JavaScript stack exhaustion instead surfaces through a `RangeError` translated to `nx-ir-resource-limit` with limit name `engine`.

Changing recursive stack consumption can therefore change a TypeScript diagnostic, the event where execution stops, or which realized item fails in isolation. None is covered by the stated exception.

**Suggested fix** — Define the exception in terms of native stack exhaustion in each runtime, explicitly distinguishing JavaScript stack exhaustion from unrelated engine limits. Alternatively, require traversal that preserves deterministic logical depth failures independently of native stack usage. Update the proposal, requirement and acceptance tests together.

### 8. Medium — The abstract-component scenario cannot be added to the proposed source corpus

**Confidence — Very high.**

**References** — Change `design.md:293–298`, `tasks.md:88–92,232–249,281–288`, Spec `318–322`, `crates/nx-types/src/infer.rs:4176–4180`, `crates/nx-codegen/src/builder.rs:3242–3252`.

Task 5.9 requires recording unfolded goldens for a `Shell` whose body constructs an abstract component. The compiler rejects that construction before executable IR is produced. The prescribed ordinary session-script workflow cannot establish this baseline.

There is also an important classification ambiguity at `design.md:275–285,332`. A bodyless external component can produce a stream template instance with computations. The blanket statement that a bodyless target has no own part conflicts with that case.

**Suggested fix** — Use a dedicated synthetic or mutated IR runtime fixture for the abstract authored target. Verify the preceding charges, failure and rollback in both engines. Explicitly distinguish invalid authored targets from external stream-template targets when computing the fold and own-part bound.

### 9. Medium — The `LIST_SET` scenario does not establish the required output operation

**Confidence — Very high.**

**References** — Spec `357–368`, Change `tasks.md:265–272`, Rust `flush.rs:1106–1112,1332–1340,1380–1406`, TS `flush.ts:1244–1293`.

Replacing one item with another produces an internal set change. The eventual stream operation depends on its destination.

A list sink emits `LIST_SET`. A value sink containing one item recomposes the whole field and emits `SET`. A root sink emits `ROOT`. In the value case, the runtime only emits list operations when both the old and new lengths are at least two.

The scenario establishes the replacement but leaves the destination insufficiently constrained. A plausible implementation of the proposed test would fail against the unfolded engine or miss the intended distinction between the incoming node and a singleton list.

**Suggested fix** — Require a list sink or a stable sibling that keeps both lengths at least two in a value sink. Assert the decoded operation and payload for all three variants against the unfolded baseline.

### 10. Medium — The realized-item scenario conflates a leaf-retained fragment with a reconstructed held fragment

**Confidence — High.**

**References** — Change `design.md:392–393,423–424`, `tasks.md:262–264`, Spec `350–355`, Rust `items.rs:707–735`, `place.rs:297–301,780–785`, TS `items.ts:525–530`, `place.ts:118–127,378–382`.

The scenario requires the fragment of a folded component directly forming a realized item's body to be rebuilt from level zero.

Both runtimes explicitly create a block for the realized function body and fill it. A direct construction there becomes a leaf item that retains its fragment. D10 itself correctly describes that representation elsewhere. A construction held directly inside a nested branch or row follows a different path.

Reconstructing the leaf's fragment could discard information such as its deferred node or call depth. The proposed test also risks leaving the actual reconstruction path untested.

**Suggested fix** — Separate the realized function body's leaf-retention case from a held construction read through a realized list. Assert the representation through the census and compare the resulting values, batches and counts independently.

## Overall verdict

**Request changes before implementation.**

The declaration walk is finite and decidable. The cycle rule, separation of levels from the own part, and preservation of component-depth steps are reasonable foundations. The principal implementation problems are the incorrect bound calculation and the incomplete accounting of the work a placement performs.

I would retain the proposed architecture and require the first three findings to be resolved before starting engine changes. The remaining findings should be incorporated into the design and acceptance tests at the same time.

The claim of unchanged observable behavior is **not yet established**. In particular, the current text permits changes to value shape, emitted batches, reactive updates, dispatch payloads, identity output, diagnostics, fuel and meter attribution. I found no independent counterexample requiring handler tokens or logical live-item counts to change inherently as a consequence of folding.

**Verification performed** — I read the relevant implementation paths in both runtimes, ran the existing TypeScript session-script suite successfully across all 131 tests, and inspected unfolded runtime behavior with targeted in-memory probes. There is no folded implementation to compare yet. I made no repository changes and did not read `review.md`.
