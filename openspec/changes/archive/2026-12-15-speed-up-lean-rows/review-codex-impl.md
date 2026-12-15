# Independent review — `speed-up-lean-rows`

## 1. High — A planner mismatch can be silently swallowed during reload

**`runtime/typescript/src/session/flush.ts:1058`**, `runtime/typescript/src/session/session.ts:1226`

`checkAppended` reports differences through `internal()`, which throws an `NxIrRuntimeError`. The speculative update in `#reloadStates` catches that exception and falls back to the original tree. Consequently, a failed shortcut assertion can become a successful reload.

I reproduced this by injecting an incorrect splice offset into the metered bundle in memory, dispatching Add on `session-updates/Listing`, and reloading before flushing. The planner detected the mismatch, but reload succeeded with a byte-identical batch and identical report to the unmodified runtime.

This violates the delta spec's explicit requirement that a shortcut difference fail the test.

**Suggested fix:** Throw a dedicated assertion error outside the recoverable runtime-error hierarchy. Have the session runner annotate it with the script and step. Apply the same treatment to the other metered shortcut assertions.

## 2. Medium — The failed-append tests compare the wrong fuel and meter counts

**`runtime/typescript/test/session-append.test.mjs:181–191`**

The test records `session.fuelSpent` and `$session.takeMeterReport(session)` after a failed flush. The session deliberately restores the meter counts and retains the preceding successful call's fuel. The failed run's charges are available separately through `$session.takeFailedCall(session)`.

I instrumented the focused tests and observed these differences:

| Failure | Fuel compared by the test | Actual failed-run fuel |
|---|---:|---:|
| Duplicate old key | 4 | 3 |
| Duplicate new key | 5 | 4 |
| Division by zero building a row | 3 | 8 |

A regression that charges an additional iteration before the division-by-zero failure would escape this comparison. `failureOf()` also discards the diagnostic message and location.

**Suggested fix:** Capture and compare `takeFailedCall(session)` for each failed step, along with the complete diagnostics. Assert the expected division-by-zero code explicitly. Follow the existing failed-run comparison in `session-runner.mjs:443–455`.

## 3. Medium — The direct-record checker repairs incorrect marks before inspecting them

**`runtime/typescript/src/session/place.ts:1619–1627`**

`checkExactRecord` calls `engine.record(at)` before checking `markOf(at)`. That call clears the mark itself. It also snapshots `engine.links.length` after the direct implementation has already run, so it cannot detect an unwanted link added by that implementation.

I verified the mark problem by replacing the direct path's `clearMark` with `mark(..., Mark.check)` in memory. All 208 session scripts and all 3,402 direct-record comparisons still passed.

The check therefore provides less protection against drift than task 4.4 and the design claim.

**Suggested fix:** Capture the link count before the direct write. Inspect the direct result's mark and reader membership before invoking the reference implementation. Ideally, run the reference write against the original state and compare both results independently.

## 4. Medium — The reload test never exercises an append during reload

**`runtime/typescript/test/session-append.test.mjs:241–245`**

Both `tap(APPEND)` calls immediately flush. When `reload(edited)` runs, there are no pending inputs, so `#reloadStates` returns without updating the old tree. The subsequent fresh build uses `fill` in `place.ts:332–343`, which constructs rows directly.

I measured zero appended reruns during this test's reload. The two surrounding taps account for all six required reruns. By contrast, reloading `session-updates/Listing` with an unflushed Add dispatch exercised three appended reruns.

This leaves the speculative update, rollback and state-transfer path uncovered by the focused test.

**Suggested fix:** Separate dispatch from flush, dispatch an append immediately before reload, and require a positive counter delta during reload itself. Compare the reload report as well as the batch and resulting state. Include `undoFlush()` of that reload.

## 5. Medium — Shared-program fold-cache isolation lacks a regression test

**`runtime/typescript/src/session/place.ts:1423–1437`**, `runtime/typescript/test/session-runner.mjs:373–378`

The cache correctly bypasses lowered bounds, but the existing `foldBounds` scripts relink their program for each run. `statics()` uses a `WeakMap` keyed by prepared program identity, so those runs do not exercise the same cache across different bounds.

A future change that inadvertently reused a default-bound decision under lowered bounds could escape these scripts.

I exercised `Chained` on one prepared program with default bounds, zero levels, one cell, five computations, then default bounds again. The current implementation correctly produced folded counts of `2, 0, 1, 1, 2`.

**Suggested fix:** Add that sequence as a permanent test using one prepared program. Assert census, batch bytes and fuel, and repeat with the lowered-bound session created first.

## 6. Low — Several claimed append-path cases can pass without exercising their intended path

**`runtime/typescript/test/session-append.test.mjs:248–260`**

The append counter excludes reruns starting from zero rows. Consequently, `Flat`'s first growth has no observable shortcut assertion. I disabled the shortcut specifically for zero held rows in memory, and all ten focused tests still passed.

The record-key and negative-zero cases similarly assert only that the shortcut counter stayed zero. If both executions failed identically before reconciliation, those assertions would still succeed.

The comment at lines 257–258 is also incorrect. A held `0` and incoming `-0` occupy separate lookup tables under `plainKey`, so the general path replaces that row.

**Suggested fix:** Count zero-row shortcut executions separately. Require successful steps in both fallback cases and assert the expected row replacement for `0` to `-0`.

## 7. Low — The full stress replay does not enable the append planner check

**`runtime/typescript/test/session-shortcuts.test.mjs:33–36`**, `runtime/typescript/test/session-stress.test.mjs:25–37`

The full stress replay runs with shortcut checking disabled. The subsequent shortcut test defaults to shard `0/4`. An append occurring exclusively in another shard receives the golden comparison but no explicit `planRows` comparison.

This matches task 5.2's quarter-replay instruction, but leaves a coverage discrepancy with the delta spec's requirement to check the shortcut on the Rust stress replay.

**Suggested fix:** Enable the append planner check throughout the metered stress replay, independently of the more expensive fragment and prop checks. Alternatively, explicitly specify sampled stress coverage in the delta spec.

## 8. Low — The final-shape claim is broader than the implementation

**`openspec/changes/speed-up-lean-rows/design.md:576–579`**, `runtime/typescript/src/session/place.ts:80–84`

The design says no slot gains a member after construction. `newBlock` still constructs a block literal without `levels`, and `Live.buildInto` assigns `slot.levels` when the block replaces a reserved shell.

A folded stateless component whose body is a `for` block reaches this case. Instrumenting the session scripts showed 292 additions of `levels` to block literals.

**Suggested fix:** Narrow the claim to reserved slots. If final shapes for block slots are also intended, initialize `levels` in their literals and measure the resulting cost before retaining that change.

## 9. Low — The design attributes the wrong create measurement to `insertReserved` alone

**`openspec/changes/speed-up-lean-rows/design.md:603–605`**

Part 3 says the larger sample of 3.1 alone yielded a median create time of 26.1 ms against 26.2 ms for the base. Part 6's table at lines 819–822 reports **30.5 ms** for 3.1 alone. The 26.1 ms measurement belongs to the combined implementation without 3.5, including section 4's optimizations.

The distinction matters when judging whether the reserved-slot change independently recovered create performance.

**Suggested fix:** Attribute 30.5 ms to 3.1 alone and 26.1 ms to the combined build. Qualify the causal conclusion accordingly.

## 10. Nit — The gate report describes the heap aggregation incorrectly

**`packages/web/bench/jfb/results/2026-12-15-mac-steps.md:20`**

The report describes the heap statistic as the median of 25 measurements. `bench-jfb.mjs:1161–1175` computes five per-run medians and then their median. Those statistics can differ when individual runs have different distributions.

**Suggested fix:** Describe the heap as the median of five run medians, each based on five measurements.

## Summary

I found **no demonstrated production-output divergence** in the implemented append shortcut, reserved-slot initialization, fold and alias cache keys, or direct-record construction. The principal issues concern the reliability and coverage of their verification.

The append implementation preserves old-row writes, copies the row array, retains duplicate-key validation, and correctly suppresses `changedAt` for empty insertions. The cache scoping and lowered-bound bypass look sound. The benchmark correctly rejects `--gate --no-forced-gc` with exit code 2 and preserves the memory sample's collection.

Verification included all 208 session scripts with the shortcut enabled and disabled, 4,046 identity comparisons, 941 render-once checks, 96 API checks, and all ten focused append cases using the existing WebAssembly compiler in memory. I also exercised a 1,000-to-2,000-row append successfully.

The Rust stress emit was unavailable locally, so I reviewed its replay code without rerunning it. No repository files were modified.

---

_Codex (gpt-6.3-astra, reasoning effort high, read-only sandbox), run on 2026-12-15 against d3230f81; diff `c83fd616..HEAD -- runtime/typescript packages/web`. review.md was not read._
