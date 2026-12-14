<!-- Independent Codex CLI implementation review, output unedited below this header. -->

- Model: gpt-6.3-astra, reasoning effort high, read-only sandbox
- codex-cli: 0.177.4
- Head reviewed: 62ee1cd1272b057d659c02727bf0c8da212956d1
- Run: 2026-12-13 14:18 EST, 10 min 58 s

---

# Independent review of D10 and RF68

**Verdict — changes requested.** I found two high-severity correctness issues, a regression in the fold-bound fallback, two additional correctness discrepancies, and gaps in the implementation and verification of D10.

The RF68 fix appears correct. Commit `967b87b3` also correctly fixes the original `Described` example, although a related handler-ownership problem remains.

I reviewed HEAD `62ee1cd1` against the requested bases, including D10, As built parts 8–11, the reactive-runtime delta spec, and tasks section 5. I did not read any of the three excluded review files.

## Findings at a glance

| # | Finding | Severity | Confidence | Scope |
|---|---|---|---|---|
| 1 | Carrying a fragment can corrupt the saved tree's capture readers | High | High | TypeScript, including folded levels |
| 2 | A descriptor constructed during dispatch loses its handler’s owner | High | High | Both runtimes, pre-existing |
| 3 | Unfolded slots lose computations at the level-index boundary | Medium | High | Both runtimes, D10 regression |
| 4 | Equal data containing fragments is unnecessarily replaced | Medium | High | Both runtimes, pre-existing |
| 5 | Later-level captures can exceed the checked cell bound | Medium | Medium | Both runtimes, especially TypeScript |
| 6 | Failed-flush fuel differs between runtimes | Low | High | Both runtimes, pre-existing |
| 7 | Rust immediately detaches shared empty held records | Low | High | Rust, D10 |
| 8 | Required depth and failure-event tests are missing | Low | High | Both runtimes |

## 1. Carrying a fragment can corrupt the saved tree's capture readers

**Severity — High**  
**Confidence — High**

TypeScript's `carry` can defeat copy-on-write when a fragment's captures remain equal but its stamps, environment, or around change.

**Evidence**

- `runtime/typescript/src/session/flush.ts:73–81,1040–1062`
- `runtime/typescript/src/session/live.ts:754–757,786–814,1315–1341,1898–1917`

An equal capture write returns without obtaining a writable cell. `carry` subsequently reads the original `Made` and constructs `now` by spreading it. Obtaining a writable level correctly clones that level's capture cells, but assigning `now` immediately replaces those clones with the original shared captures.

The same pattern occurs for instance and component own parts.

I reproduced this using the actual TypeScript `Live`, `carry`, and `record` implementations. A fork with a folded level captured `77` and had one computation reading that capture. After carrying a changed around and recording a computation that stopped reading the capture, the saved tree exhibited the following state.

| Saved-tree property | Before | After |
|---|---|---|
| Capture readers | `[1572864]` | `[]` |
| Computation still records the capture | Yes | Yes |
| Capture cell shared with modified fork | — | Yes |

The saved tree's forward and reverse dependency indexes now disagree. After rollback or undo, a subsequent capture change can leave the restored computation stale.

Rust updates the writable `Made` in place at `crates/nx-ir-runtime/src/session/flush.rs:986–995`, avoiding this problem.

The TypeScript own-part issue already existed at `d8f5444a:runtime/typescript/src/session/flush.ts:962–971`. D10 extends it to levels.

**Recommendation**

Obtain the writable part first and construct the replacement `Made` from its writable `made`, preserving the cloned capture cells. Retain the previous metadata separately for watcher comparisons.

Add failed-flush and `undoFlush` tests where a stamp change switches a prop computation between reading and ignoring an unchanged capture. After restoration, change the capture and verify the computation runs.

## 2. A descriptor constructed during dispatch loses its handler’s owner

**Severity — High**  
**Confidence — High**

Commit `967b87b3` preserves a descriptor's bound handlers when placing it. A handler constructed while another handler is running can still have no runtime owner.

**Evidence**

| Rust | TypeScript |
|---|---|
| `session/dispatch.rs:41,136–152` | `session/dispatch.ts:116–117,158–171` |
| `session/engine.rs:1666–1670,1702–1704` | `session/engine.ts:1506–1511,2476–2482` |
| `crates/nx-ir-runtime/src/eval.rs:2418` | `runtime/typescript/src/evaluate.ts:1418–1420` |

Both runtimes invoke handlers inside `outside`, which clears the current computation scope. A nested handler created during that evaluation obtains its scope from the cleared current scope.

Consider this variation of `Described`'s `Swap` command.

```nx
<Command label="Swap"
  onTapped=<State.Update held=<Btn label="Inner" onGo=<State.Update on={!on} /> /> /> />
```

I tested the equivalent operation by redirecting the existing `Swap` update in the prepared TypeScript IR to the existing bound `Btn` construction. After `Swap`, tapping the newly placed command produced the following result.

```json
{
  "effects": [
    {
      "component": null,
      "action": {
        "$type": "Described.State.Update",
        "on": false
      }
    }
  ],
  "stale": []
}
```

There was no subsequent flush batch. A second tap produced the same effect. I reproduced this with folding both enabled and disabled.

The placement fix successfully runs `onGo`. Its missing owner then causes the state update itself to escape to the host.

This violates the owner and live-state requirements in `openspec/changes/add-lean-live-tree/specs/reactive-runtime/spec.md:1145–1166`.

**Recommendation**

Separate the scope used to associate newly created handlers with their owner from the mechanism that tracks computation reads. During dispatch and settling, preserve the appropriate owning component or level while keeping reads untracked.

Add a regression test that constructs a bound descriptor in a state update, places it, then invokes it twice. Both invocations should observe live owner state and produce no host effect.

## 3. Unfolded slots lose computations at the level-index boundary

**Severity — Medium**  
**Confidence — High**

D10 reserves computation indices starting at `0x80000` for levels. It correctly refuses to fold declarations whose end could reach that boundary. The computation lookup implementation nevertheless assumes that every index at or above the boundary belongs to a level, even on a slot with no levels.

**Evidence**

- `design.md:278–286` expressly permits any index on a level-free slot.
- Delta `specs/reactive-runtime/spec.md:84–89` requires the fallback never to fail a program.
- Rust `session/engine.rs:412–455`, `session/live.rs:1471–1489,1531–1543`.
- TypeScript `session/engine.ts:905–935`, `session/live.ts:1542–1552,1573–1582`.

Rust's `comp_place` correctly falls back to the own part when no level is found. Both `comp` and `comp_mut` instead return `None` through `?`.

TypeScript's `compOf` and `#setComp` behave equivalently. The `#ownMarked` optimization also assumes every own computation has an index below `LEVEL` at `journal.ts:632–634,735–738`.

I verified this using a synthetic TypeScript instance slot with no levels and `0x80001` entries.

| Computation index | Lookup | Dependency recorded |
|---|---|---|
| `0x7ffff` | Found | Yes |
| `0x80000` | Missing | No |

Consequently, a sufficiently large unfolded template can initially render successfully and subsequently fail to update its higher-indexed entries.

**Recommendation**

Interpret the level index range only when the slot actually contains levels. Apply that rule consistently to lookup, mutation, marking, deferral, and journal restoration.

Add a test at the actual encoding boundary, or make the encoding boundary test-configurable. Lowering the fold-eligibility bounds alone cannot exercise this bug.

## 4. Equal data containing fragments is unnecessarily replaced

**Severity — Medium**  
**Confidence — High**

The delta spec requires equal data to retain all instances placed inside it. Nested fragments must participate in equality using template, creating scope, captures, stamped overrides, and around.

Both engines currently treat nested fragments as unequal, including identical fragments.

**Evidence**

- Delta `specs/reactive-runtime/spec.md:741–746,899–915`.
- Rust `crates/nx-ir-runtime/src/kept.rs:379–445`, `session/flush.rs:65–71,1124–1143`.
- TypeScript `session/engine.ts:2744–2774`, `session/flush.ts:998–1004,1152–1166`.

TypeScript explicitly returns `false` for `NxFragment`. Rust's `same_written` has no matching `Value::Fragment` case and reaches `_ => false`.

The special handling of top-level placed fragments does not protect fragments nested inside a descriptor or record.

I modified the prepared `Described` fixture in memory so the conditional at `main.nx:176` returned the same `<b>a</b>` construction on either branch. I verified that both fragments had template 70, the same creating scope and generation, empty captures, and equal environment, stamps, and around.

Each toggle nevertheless produced a 104-byte batch containing:

```text
INSTANCE
INSTANCE
LIST_SET
FREE
```

The same result occurred with folding disabled. Treating those identical nested fragments as equal eliminated the batch in the instrumented run.

Besides unnecessary batches and resource charges, replacing such data can discard enclosed component state and handler tokens. This behavior predates D10.

**Recommendation**

Implement the spec's recursive fragment equality for session data, preserving the existing numeric, handler, and origin semantics where applicable. Add a case with a stateful child and handler inside equal reconstructed data, asserting token retention, state retention, and an empty flush.

## 5. Later-level captures can exceed the checked cell bound

**Severity — Medium**  
**Confidence — Medium**

The chain preflight counts level 0's captures and every level's declared props. A later level that retains a non-derived `Made` can introduce additional capture cells after that check.

**Evidence**

- `design.md:2282–2285` acknowledges the counting gap.
- Rust `session/place.rs:2092–2120`.
- TypeScript `session/place.ts:1396–1409`.
- TypeScript `session/live.ts:125–131,649,1213–1225,1424–1438`.

Once the owner is reserved, both implementations accept subsequent levels without checking the actual accumulated capture count.

The TypeScript encoding makes an overflow particularly consequential.

```ts
return (id * 0x10000 + index) * 8 + kind;
```

Index `0x10000` therefore encodes the next slot's index zero. The decoder cannot distinguish them. Rust's separately represented level-cell index does not have that particular aliasing behavior.

I did not demonstrate a compiler-produced, ordinary session reaching this overflow. The normal body-fragment path eliminates many captures, and the real bound is large. The problem is conditional on a later level actually retaining enough captures.

**Recommendation**

Establish an enforceable invariant that later-level captures are absent, or incorporate a conservative bound for them into fold eligibility. Add an assertion on actual allocated level-cell indices and a lowered-bound test that exercises a later, non-derived `Made` containing captures.

## 6. Failed-flush fuel differs between runtimes

**Severity — Low**  
**Confidence — High**

The two public session APIs report different fuel after a failed flush.

**Evidence**

- Rust `session/mod.rs:920–927,972–1006,1372–1375`.
- TypeScript `session/session.ts:622–636`.
- `design.md:1998–2007`.

Rust transfers the completed call's fuel only along the success path. Its failure path restores the previous tree and tables while retaining the previous call's fuel.

TypeScript assigns `meter.spent` in `finally`, including on failure, before restoring the meter counts.

The documented abstract-component example consequently reports zero in Rust and two in TypeScript. The design confirms that this difference existed before folding.

This also conflicts with the Rust API description of `fuel_spent` as the fuel spent by the session's last call.

**Recommendation**

Specify one public failed-call fuel contract and implement it in both runtimes. Prefer reporting the work actually charged before failure, while independently restoring committed meter counts and session state.

## 7. Rust immediately detaches shared empty held records

**Severity — Low**  
**Confidence — High**

The Rust implementation appears to defeat the held-record sharing optimization described in As built part 10.

**Evidence**

- `design.md:2125–2128`.
- Rust `session/lean.rs:168–182,194–206`.
- Rust `session/engine.rs:1590–1619`.
- Rust `session/live.rs:1541,1571,1585,1803–1812`.
- Rust `session/place.rs:593–605`.

`share_held` retains a strong `Arc` reference in its cache. `Live::record` correctly returns early when the computation record is unchanged.

Immediately afterwards, `Engine::record` unconditionally calls `comp_mut` to assign `verified = revision`. For a held computation this calls `Arc::make_mut`, detaching the record even when `verified` and `revision` are both zero.

TypeScript avoids the equivalent write at `session/live.ts:1936–1943`.

This is a memory and allocation regression. I found no resulting batch or value difference.

**Recommendation**

Skip the mutable access when the verification revision is already correct. Add a Rust test using `Arc::ptr_eq` across identical held positions, followed by a mutation that verifies only the affected position detaches.

## 8. Required depth and failure-event tests are missing

**Severity — Low**  
**Confidence — High**

Two verification requirements in section 5 remain incompletely covered despite the completed task entries.

### Instance-depth boundary

`tasks.md:308–310` and delta `specs/reactive-runtime/spec.md:347–356` require a folded two-level chain at the exact `maxInstanceDepth` boundary, one below it, and a further template inside the end instance.

The shared limit probes cover `maxFuel`, `maxLiveNodes`, and `maxLiveItems` at `crates/nx-ir-runtime/tests/session_scripts.rs:200–209`. The general TypeScript recursion test at `runtime/typescript/test/session.test.mjs:153` does not exercise the required folded-chain boundary. I found no corresponding shared session script setting `maxInstanceDepth`.

### Failure-event parity

`tasks.md:302–307` and delta `specs/reactive-runtime/spec.md:358–365` require the abstract-component fixture to establish the fuel and meter events charged before failure.

The existing checks verify successful-start fuel, the failure diagnostic, and the restored tree. See:

- `crates/nx-codegen/src/ir_templates_tests.rs:2832–2839,2886–2917`
- `runtime/typescript/test/templates.test.mjs:193–204`
- `specs/ir-templates/run/run.json:1–20`
- `design.md:1998–2007`

They do not establish the failing call's charged event sequence. A fold that changes the point of failure could therefore pass these tests.

**Recommendation**

Add the three depth-boundary cases and capture a test-only pre-rollback event trace for the abstract-component fixture. Compare each against the unfolded baseline in both engines, including the diagnostic, fuel, event order, and restored tree.

---

## Assessment of `967b87b3` and `Described`

### Was the old behavior incorrect?

**Yes.** The original `Btn.Go` host effect violated handler-routing semantics.

`specs/ir-conformance/lean-live-tree-cases/main.nx:167–180` binds `onGo` to `Described.State.Update`. The compiled representation explicitly identifies `Described` as the handler's owner at `specs/ir-conformance/lean-live-tree-cases/expected/main.nx.nxir.txt:507–520`.

The dispatch requirements at delta `specs/reactive-runtime/spec.md:1157–1166,1196–1203` require the bound handler to run against its owner. Only an unbound emit should reach the host.

Holding the component descriptor in another component's data does not remove that binding.

### Did it predate the fold?

**Yes, in both runtimes.**

At the fold baseline:

- `d8f5444a:crates/nx-ir-runtime/src/session/place.rs:2512` discards the handlers with `let (props, _)`.
- `d8f5444a:runtime/typescript/src/session/place.ts:1673` retains only `fields` from `splitHandlerProperties`.

I also reproduced the incorrect host effect directly using the TypeScript implementation immediately before `967b87b3`.

### Is the fix correct and complete?

**Correct for the reported case in both runtimes. Incomplete for the broader lifecycle of bound descriptors.**

Rust now retains the validated handler bindings and installs them in declaration emit order at `session/place.rs:2687–2699,2726`. TypeScript validates the supplied properties and installs the corresponding handler objects at `session/place.ts:1823–1837`.

Both preserve the original handler and its captured owner. I found no meaningful discrepancy between the two implementations for this placement path.

The Rust regression test at `session/mod.rs:1691–1721` exercises both `Inner` and `Deeper` and checks the alternating rendered state. My TypeScript execution confirmed the same behavior.

| Tap | Before `967b87b3` | HEAD |
|---|---|---|
| `Inner` | `Btn.Go` effect, no update | State toggles, no effect |
| `Deeper` | `Btn.Go` effect, no update | State toggles, no effect |
| `Inner` again | `Btn.Go` effect, no update | State toggles, no effect |

Finding 2 concerns the remaining case in which the handler itself is created without a runtime owner during dispatch. Preserving that handler during placement cannot recover the missing owner.

## Assessment of RF68

**The fix is correct for the reviewed reconciliation path.**

Against `3ee80333`, both implementations now flatten the replacement's stream references before deciding between `LIST_SET` and `LIST_SPLICE`.

- Rust `crates/nx-ir-runtime/src/session/flush.rs:1140–1160`.
- TypeScript `runtime/typescript/src/session/flush.ts:1164–1178`.

This preserves the distinction between the number of logical leaf items and the number of items those placements contribute to the stream.

| Removed stream items | Inserted stream items | Correct operation |
|---:|---:|---|
| 1 | 1 | `LIST_SET` with the individual stream value |
| 1 | 0 | `LIST_SPLICE` |
| 1 | 2 | `LIST_SPLICE` |
| 2 | 1 | `LIST_SPLICE` |

The Rust regression at `session/mod.rs:1723–1774` checks the decoded operations. The TypeScript shared session scripts passed, including the listed-body cases.

I found no remaining RF68 defect in this path.

## Verification and limitations

I ran the committed TypeScript runtime and its test suites using an in-memory module loader for the workspace's value-stream dependency.

| Verification | Result |
|---|---|
| Shared session scripts | 182 passed |
| Session steps across runs | 4,767 |
| Identity comparisons | 3,528 |
| Limit probes | 739 |
| Session API checks | 93 passed |
| Held-fragment shortcut comparisons | 9,179 |
| Exact-prop shortcut comparisons | 3,402 |

I also ran targeted TypeScript probes for handler routing, capture-cell copy-on-write, the computation-index boundary, and nested-fragment equality. The additional descriptor examples used in-memory modifications of prepared IR. They were not separately compiled from new NX source.

I found no further confirmed observable regression in the reviewed identity and reload paths, realized-item handling, ordinary slot reuse, live-item accounting, or level deferral.

**Rust execution remains unverified.** Automatic approval review rejected my request to run `cargo test --offline -p nx-ir-runtime --features metered --lib --test session_scripts`, reporting that the approval request failed. The Rust findings therefore rely on source inspection and comparison with the exercised TypeScript paths.

No repository files were changed.
