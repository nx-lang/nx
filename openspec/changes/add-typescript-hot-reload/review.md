# Review: add-typescript-hot-reload

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `specs/typescript-ir-runtime/spec.md`, `specs/dom-applier/spec.md`, `tasks.md` (spec-only change: no implementation exists). `openspec validate add-typescript-hot-reload --strict` passes.  
**Reviewed code:** Rust `crates/nx-ir-runtime/src/session/{mod.rs,reload.rs,identity.rs,place.rs,reloading.rs}`, `crates/nx-ir-runtime/src/{module.rs,value.rs,program.rs}`, `crates/nx-ir-runtime/tests/{session_stress.rs,session_scripts.rs,common/scripts.rs}`; TS `runtime/typescript/src/session/{session.ts,identity.ts,place.ts,engine.ts,live.ts,options.ts}`, `runtime/typescript/src/{image.ts,host.ts}`, `runtime/typescript/test/{session-runner.mjs,session-api.test.mjs,session-stress.test.mjs}`; `packages/web/src/session/{mount.ts,dom-sink.ts}`, `packages/web/test/session.test.ts`; `bindings/wasm/src/{types.ts,host.ts}`; `.github/workflows/{build.yml,thorough.yml}`; corpus `specs/value-stream/runtime/hot-reload/*` and `specs/ir-conformance/hot-reload{,.v2}/main.nx`; main specs `openspec/specs/{typescript-ir-runtime,dom-applier,reactive-runtime}/spec.md`; `docs/nx-ir-format.md`, `specs/future.md`.

The file:line references in design.md all check out: `mod.rs:1103`, `session.ts:211`, `session-runner.mjs:20` and `:385`, `place.ts:1444`, `build.yml:268`, `thorough.yml:165`, `session_stress.rs:646`, `types.ts:702-746`, `image.ts:845-1070` and `session.test.ts:98`. So do the D3 step order, the Swapped/undo field list, the meter naming (D6) and most of the D4 table, when set against `reload.rs`. The findings below are where the plan goes wrong or leaves something out.

## Findings

### 🟡 Fixed - RF1 `Compare::value` cannot be ported as written: the TypeScript runtime has no union-case value, so a case held under `object` (or in an open record) passes the TS check but fails Rust's
- **Severity:** High
- **Evidence:** In Rust a constant case is `Value::Case { union, case }` (`crates/nx-ir-runtime/src/value.rs:38,146-149`). The value check sends it to `self.name(new, &case.union)` (`reload.rs:500`), which fails when the union's declaration changed or is gone. TS keeps a case as a bare string (`runtime/typescript/src/host.ts:42-48`; `openspec/specs/typescript-ir-runtime/spec.md:636-643`: "SHALL keep the value as that bare string"). A ported `Compare.value` therefore sees a string and returns `true`. Where the field's declared type names the union, `Compare.state` catches the edit through `nominal`. Where it does not (`any: object = Mode.a`, an open record, a seq under `object`), Rust lists the instance in `changed` and starts it over, and TS keeps the value. The report, the state and the batch then differ. D4 (design.md:139-158) and D5 step 3 (design.md:168-171) do not mention this. No corpus script covers it: `Boxed` holds a record (`Pin`), not a case. Stage 2's identity signature hides the same gap, because Rust writes a case as `{:?}` of its name (`identity.rs:120-121`) and TS's quoted string matches that.
- **Recommendation:** Decide under D10. Either (a) change Rust so that a case under a site whose type does not name its union is checked as a string (code, goldens and a `reactive-runtime` sentence), or (b) give the TS check the declared type at each position, so it can tell when a string at that site is a case of a known union. Then add a Rust corpus root (a case in an `object` state field, with its union edited in `.v2`) so both runtimes are pinned.
- **Fix:** D11 (new): Rust's `Compare::value` takes a case as a string; `reactive-runtime` MODIFIED (value check sentence + scenario); tasks 0.1–0.2 add the Rust change and a corpus root; open question 5.

### 🟡 Fixed - RF2 D3 says steps 3–4 touch nothing of the session, but the helpers it names (`#run`, `#write`) are wired to the session's program, tables and engine
- **Severity:** High
- **Evidence:** `#run` always lends `this.#tables` (`engine.tables = this.#tables`), takes its undo mark from `this.#tables.position`, and calls `beginEnvironment(this.#program, evaluation)` (`session.ts:540-565`). `#write` commits with `this.#engine.schema` into `this.#tables` (`session.ts:625-627`). D3 step 3 says to build "as the constructor's first build", but the constructor sets `this.#program` and `this.#tables` before it calls `#run` (`session.ts:473-494`), and a reload cannot do that before the swap. D3 step 4 literally writes `#write(live, ops, true, epoch + 1)` (design.md:119). As specified, that commits the new program's ops into the old tables with the old schema, and checks the environment against the old program. The atomicity argument at design.md:127-128 does not hold for these helpers.
- **Recommendation:** In D2 or D3, say that `#run` and `#write` take the program, the tables and the engine as parameters, or that the reload has its own build path. Spell out what the reload passes (the new program, the new `Journaled`, the new engine) and that `this.#*` is read only for the root, the limits, `#now.arguments`/`environment` and the sink. Add it to task 2.2.
- **Fix:** D2: `#run`/`#write` take program, tables and engine as parameters; D3 steps 3–4 say what is passed; task 2.2.

### 🟡 Fixed - RF3 The long-lived TS engine keeps `engine.reload` after the build unless it is cleared, so later flushes would seed new instances from stale seeds
- **Severity:** High
- **Evidence:** Rust builds a new `Engine` for every call (`mod.rs:64-75`), and the build's `reload` slot is taken from the finished engine (`finished.reload.take()`, `mod.rs:1171`). It cannot outlive the reload. The TS engine lives across calls (`session.ts:404`), and `place.ts:1444` calls `engine.seeded` for every new instance in any later flush. D2 (design.md:100-102) and D5 (design.md:162-164) put `engine.reload: Build | undefined` on that engine, but neither says it is cleared once the reload ends. If it stays set, an instance a later flush places at the path of an untaken seed (`Gate`- or `Inserted`-like toggles) silently gets old state, and the `Build` with its seeds and `placed` map is kept alive. No corpus script places a new instance after a reload, so the conformance would not catch it.
- **Recommendation:** State in D5 that the build's slot is taken in a `finally` around `buildRoot`, whether it succeeds or not, and that `seeded` outside a reload always returns `initial`. Add a package test: reload, then a dispatch that places a new instance at a path with an untaken seed; the new instance starts from its defaults.
- **Fix:** D2: the slot is taken in a `finally` around the build and `seeded` without it returns `initial`; new requirement sentence and scenario "A flush after a reload seeds nothing"; task 3.2 test.

### 🟡 Fixed - RF4 D3 says reload measures its input for `maxInputSize`, which Rust's reload does not do
- **Severity:** Medium
- **Evidence:** Design.md:117-118 says "The arguments and environment are checked and measured as `startSession` checks them". Rust's `start` (`mod.rs:432`), `set_arguments` (`:524`) and `set_environment` (`:545`) call `measure(...)`; `reload` (`mod.rs:1103-1209`) does not. Task 2.3 hedges ("confirm ... and match it"), so the decision and the task disagree. `reactive-runtime` ("checked against the new program as `start` checks them") does not settle it either.
- **Recommendation:** Settle it now. Either TS does not measure on reload (to match Rust), or this is a D10 Rust fix with its requirement sentence. Make D3 and task 2.3 say the same thing.
- **Fix:** D3 step 3: no `maxInputSize` measure, as Rust; task 2.3 says the same.

### 🟡 Fixed - RF5 D1's option check rests on a false premise and works against the "swap runtimes freely" goal
- **Severity:** Medium
- **Evidence:** D1 (design.md:86-87) says options other than `resetAll` are refused "as `startSession` refuses an option it does not have". `startSession` checks only the options it knows and ignores the others (`session.ts:452-472`, `options.ts:84-103`); no unknown-key check exists. `sdk-wasm`'s `reload` ignores unknown options and reads `resetAll === true` loosely (`bindings/wasm/src/host.ts:1075-1081`). The new scenario "A reload option the session does not have" (`specs/typescript-ir-runtime/spec.md:113-115`) would make TS refuse a call `sdk-wasm` accepts. That contradicts proposal.md:24-26: "the program argument as the only difference".
- **Recommendation:** Either drop the unknown-option refusal and keep the boolean check (consistent with `startSession`), or keep it and fix the claim, and state the divergence from `sdk-wasm` in D1 and the README.
- **Fix:** D1: options read as `sdk-wasm` reads them (unknown keys ignored, non-object refused); scenario rewritten.

### 🟡 Fixed - RF6 D5 does not say that the comparison, the value check and the normalization run even under an instance that already started over
- **Severity:** Medium
- **Evidence:** In `reload_state` the candidate and the normalization are computed whatever `above` is (`reload.rs:735-783`, with the comment "This is asked under an instance that started over too"). This decides `changed` over `below` (`own = was_matched && kept.is_none()`, `:788-795`). It also spends fuel on defaults during normalization, and a limit reached there fails the reload even though the value would be thrown away. D5 steps 3–5 (design.md:168-178) read as if an implementer could skip the work when `above` is set, which would change fuel, failures and the report. The corpus does not pin this: in `Shells` and `Wizards` the child under the changed parent is itself unchanged.
- **Recommendation:** Add the sentence to D5. Add a unit test for an instance whose own declaration changed under a changed parent (it is listed in `changed`, not `below`), and one where normalization under a reset parent reaches a limit (the reload fails).
- **Fix:** D5: paragraph that steps 3–4 run under a reset ancestor; task 1.3; tests in D8/3.2.

### 🟡 Fixed - RF7 The conformance runner's undo and settled bookkeeping is not designed for reload, and its current undo check would fail on `Labeled.undo-reload`
- **Severity:** Medium
- **Evidence:** After an undo the runner expects `undoable` (the state settled before the last flush or reset) and asserts `tables.journal` is `[0, 0]` (`session-runner.mjs:614-626`). It sets `undoable`/`settled` only after reset, undo or a flush with input (`:628-632`), and sets `lastWrote` for the mirror rollback in the flush and reset branches (`:340`, `:552`). An undone reload puts back the state from just before the reload, with its pending inputs and its journal's first segment (`mod.rs:1271-1278`; `reloading.rs:718-783`), not the settled state and not an empty journal. A successful reload also has to become the new `settled` (a failed flush after it goes back to it) and has to set `lastWrote` with the pre-reload batches, so the mirror check at `:522-527` passes. D8 (design.md:221-227) and task 3.1 cover only the dump check after a failed reload. The recording-sink run in `session-api.test.mjs` also needs its mirror reset for a reload frame.
- **Recommendation:** Add the runner's reload rules to D8 and task 3.1. After a successful reload: `settled = after`; `undoable = before` (the dump before the reload step), marked as a reload undo; `lastWrote = { step, applied: held }` with the mirror replaced. After an undone reload: the dump equals `before` of the reload step, `undo: null`, with no `[0,0]` journal assertion.
- **Fix:** D8: the runner's bookkeeping for reload (settled, undoable, lastWrote, undone reload, sink mirror); task 3.1.

### 🟡 Fixed - RF8 The metered internals (dump, copy, meter) are not covered for a program swap
- **Severity:** Medium
- **Evidence:** (a) The dump writes the program's objects by number from `#opaque`, which is computed once, from the first program (`session.ts:1179`, `opaqueOf` at `:296-316`). After a reload, every object of the new program reachable from the dump is written out in full, and nothing in the dump says which program the session holds, so "dump equals before" cannot see a wrong program. Neither does the dump include the report, the old engine or the named meter lines. Task 2.6 adds only "the report and a reload's undo slot". (b) The `Copy` constructor (`session.ts:424-451`) shares `#undo` by reference. A reload undo slot would hold a mutable `Engine` shared between clones, whereas Rust's `Clone` deep-copies `Swapped`. No task covers `Copy`, `#report` or the named lines. (c) D6 (design.md:194-198) says counts are "named and kept as lines" but not that the old engine's meter is cleared. Because the old engine comes back on undo (unlike Rust's `mem::take(&mut self.counted)`, `mod.rs:1076`), uncleared counts would be reported twice.
- **Recommendation:** In D6 and task 2.6: key `#opaque` over every program the session has held (or reset it on the swap and put it back on undo), add a program marker and the report to the dump, and clear the old engine's counts once they are named. In task 2.4: make `Copy` copy `#report`, the named lines and a reload undo's engine (`copyCaches`).
- **Fix:** D6: meter counts cleared once named; metered internals (`#opaque` over every program, dump fields, `Copy`); task 2.6.

### 🟡 Fixed - RF9 The modified sink requirement contradicts itself about which calls a broken session takes
- **Severity:** Medium
- **Evidence:** `specs/typescript-ir-runtime/spec.md:161-163` keeps "every later call except `reset` and `dispose` SHALL throw with `nx-session-sink`", and lines 164-166 then add "a reload SHALL be taken by a broken session". Read literally, the first sentence forbids the second. `docs/nx-ir-format.md:2097-2098` and the `nx-session-sink` messages (`session.ts:671`, `:688`, "Call reset()") say the same.
- **Recommendation:** Change the sentence to "every later call except `reset`, `reload` and `dispose`". Update the diagnostic messages ("Call reset() or reload()") and the doc in the tasks.
- **Fix:** Sink requirement now says "except `reset`, `reload` and `dispose`"; D7 updates the messages and the doc; task 2.4a.

### 🟡 Fixed - RF10 Some scenarios and the cost plan need programs that do not exist
- **Severity:** Medium
- **Evidence:** "A survey keeps its answers across a question edit" (`specs/typescript-ir-runtime/spec.md:16-20`) needs a wizard program and a copy that changes only a question's text. Neither `hot-reload`/`.v2` nor `question-flow` has such a pair (`specs/ir-conformance/` holds no `question-flow.v2`), the TS tests cannot compile NX source, and no task creates one. D9 (design.md:247-249) asks for `rows` "same program, label edit", which contradicts itself, and there is no `rows.v2`. The dom-applier scenario's "the next click SHALL dispatch with a token of the new epoch" (`specs/dom-applier/spec.md:47`) cannot be observed: an in-process `dispatchActions` carries no epoch, and tokens start again from `0`.
- **Recommendation:** Bind the survey scenario to an existing script (`Labeled`: "a label edit keeps the count") or add a task for a Rust corpus pair with goldens. Make D9 either a same-program reload on `rows` or name the new corpus program. Reword the DOM scenario: the click runs the new build's handler, and the flush that follows succeeds.
- **Fix:** Survey scenario bound to the `Labeled` script; D9 same-program `rows` reload and the `Page` pair; DOM scenario reworded.

### 🟡 Fixed - RF11 The package tests are much thinner than Rust's `reloading.rs` on the risky paths
- **Severity:** Medium
- **Evidence:** Rust plants a panic after every 3rd write of the update and the build, plus the last write of each, for both `keep_undo` values (`reloading.rs:660-716`). It fails reloads on a division, a refused argument, `maxFuel`, `maxLiveNodes` and `maxBatchCells`, also for both `keep_undo` values (`:483-546`), and runs a stack sweep plus a kept value too deep to check, which must fail the reload rather than start `Nested` over (`:548-643`). D8 (design.md:234-239) samples three write points of the build only, and the failure cases leave out the argument, fuel and live-nodes ones. The new requirement says "after any table write" (`spec.md:9-11`). TS has no byte stack bound (`docs/nx-ir-format.md:2104-2106`). A `RangeError` in the new recursive `Compare.value` and normalization must come out as the `engine` limit inside `evaluate`, not as a type refusal, and nothing tests that. `specs/future.md:1106-1108` lists "the 24 tests of Rust's `session/reloading.rs`, the reload cases of `undo.rs`" as stage 3's to port.
- **Recommendation:** In D8 and task 3.2, port `reloading.rs` and the reload cases of `undo.rs` test for test. Sweep planted faults over every k-th write of both the update and the build, for both `keepUndo` values. Add a deep-chain `Nested` test: a JS stack overflow fails the reload naming the `engine` limit, changes nothing, and `Nested` is not in `changed`.
- **Fix:** D8 and task 3.2: port `reloading.rs` and undo.rs reload cases test for test, fault sweeps for both `keepUndo` values, the failure list, the deep-chain stack overflow.

### 🟡 Fixed - RF12 `names_program` is a Rust test hook, not part of the value check; porting it adds dead code to the guarded bundle
- **Severity:** Low
- **Evidence:** `names_program` (`reload.rs:525-541`) is used only by `reload::instances` (`:546-571`), behind `Session::reload_instances` (`mod.rs:907`). That serves the stress oracle's holders and the identity record, which drops the flag (`tests/session_scripts.rs:470-475`); the TS identity compares pairs only (`session-runner.mjs:385`). Design.md:7 calls it part of the value check, and D2 (design.md:98) and task 1.2 port it into `session/reload.ts`.
- **Recommendation:** Drop `namesProgram` from D2 and task 1.2, or keep it metered-only if a test needs it. Correct the Context sentence.
- **Fix:** D2 and task 1.2: `namesProgram` not ported; Context corrected.

### 🟡 Fixed - RF13 `fuelSpent` after a failed reload is not specified, and TS's `#run` would change it where Rust does not
- **Severity:** Low
- **Evidence:** Rust sets `self.fuel` only when the reload succeeds (`mod.rs:1186`); the update's and a failed build's fuel never reach it. TS's `#run` writes `#fuel` in a `finally` (`session.ts:572-574`), so step 2's update and a failed build would both overwrite it. The new requirement says the fuel is the Rust session's (`spec.md:7-8`), but the runner compares fuel only on success, and the dump does not hold it, so the conformance would not notice.
- **Recommendation:** In D3, say that a failed reload leaves `fuelSpent` as it was (save and restore `#fuel` around steps 2–4), and test it.
- **Fix:** D3: failed reload leaves `fuelSpent`; requirement sentence; runner check.

### 🟡 Fixed - RF14 Step 2's update should run as a flush's does (`#updated`, with owed runs), or its outcome may differ from Rust's
- **Severity:** Low
- **Evidence:** TS's flush and reset run their update through `#updated`, which sets `engine.owedRuns` from `this.#tables.deferredCount` and retries with owed runs made after a failure (`session.ts:600-618`). D3 step 2 (design.md:108) says "`update(engine)` inside `#run`". Whether the update succeeds decides which tree the seeds come from (`mod.rs:1121-1136`), so a path that charges deferred runs differently can turn a fuel failure into a success, or the reverse.
- **Recommendation:** In D3, say step 2 uses the flush's update path (`#updated` on a fork, the same owed-run handling) and then restores the tables, caches and counts.
- **Fix:** D3 step 2: the update runs through `#updated` with owed runs.

### 🟡 Fixed - RF15 Under `resetAll` the build should get no `Build` at all; the design's wording reads as an empty one
- **Severity:** Low
- **Evidence:** Design.md:116 reads "`engine.reload` set to a `Build` of the seeds (none with `resetAll`)". Rust sets no `Build` with `reset_all` and makes the report `{ all: true }` (`mod.rs:1157-1177`). An empty `Build` would give `{ all: false }` and run the comparison for nothing. `Labeled.reset-all` would catch it, but the decision text is ambiguous.
- **Recommendation:** Reword: "with `resetAll`, `engine.reload` stays unset and the report is `{ all: true }` with empty lists".
- **Fix:** D3 step 3: with `resetAll` no `Build`, report `{ all: true }`.

### 🟡 Fixed - RF16 `unmatched` counts only state declared in the old program, while `reactive-runtime` says "old or new"; the design does not say which it follows
- **Severity:** Low
- **Evidence:** `Build::report` filters untaken seeds by `!component.state.is_empty()` on the old declaration only (`reload.rs:670-682`). `reactive-runtime` defines "holds state" as declaring state "in the old program or in the new one" (`openspec/specs/reactive-runtime/spec.md:2013-2015`). D5 (design.md:180) says "components with state". By D10 this is exactly the kind of unstated Rust behavior the port should write down.
- **Recommendation:** In D5, say "state declared in the old program". Record the gap under *As built* and either reword the `reactive-runtime` sentence for `unmatched` or change Rust.
- **Fix:** D5 says old program; `reactive-runtime` MODIFIED reports requirement reworded for `unmatched`.

### 🟡 Fixed - RF17 Counts and leftover `NX_SESSION_STRESS_NO_RELOAD` / "no reload" text outside the tasks
- **Severity:** Low
- **Evidence:** `specs/value-stream/runtime/hot-reload/` holds 21 scripts; 19 have a `reload` step (`Labeled.undo-flush` and `Labeled.undo-reset` have none). Proposal.md:9 and design.md:14 say the folder "holds 19". Text the tasks do not touch:
  - `docs/nx-ir-format.md:2076` ("but `reload`") and `:2102-2103` ("This runtime has no `reload`").
  - `thorough.yml:26-27`, `:34` and `:241` (the comment, the local repro command, the failure-summary repro).
  - `specs/value-stream/README.md:260,270`.
  - `runtime/typescript/README.md:1093`.
  - `crates/nx-ir-runtime/tests/session_stress.rs:39`.
  - The stage-3 entry of `specs/future.md:1100-1110`, which should go when this lands.
  - `packages/web/src/session/mount.ts:62-65` (the "flush or reset" comments).
- **Recommendation:** Fix the count wording and add these files to tasks 3.3 and 5.x. Say whether the Rust env var itself stays for local use.
- **Fix:** Counts fixed (21 scripts, 19 with reload); tasks 3.3, 3.4a and 5.3a list the leftover files.

### 🟡 Fixed - RF18 The previewer-facing docs should warn that unkeyed repeated components hand state to the wrong instance after an insert
- **Severity:** Low
- **Evidence:** Matching is by ordinal among siblings of the same component (`reactive-runtime` "reload path"; corpus `Inserted`: "the new one is now the first counter of its parent and takes the state", `specs/ir-conformance/hot-reload/main.nx:151-153`). A survey whose questions are an unkeyed list of the same component will, after a question is inserted above, show each answer under the wrong question, with an empty report, since nothing "changed". This is the target user's most common edit, and D7 and tasks 5.1–5.2 do not mention it.
- **Recommendation:** Add a sentence to tasks 5.1 and 5.2 (and the website page): key repeated stateful components (keyed `for`) so that their state follows them across inserts and moves; ordinals are matched only within a key.
- **Fix:** D7 paragraph on keying; tasks 5.1–5.3.

## Questions
- RF1: should the case-under-`object` gap be closed in Rust (D10) or by giving the TS check declared types? It decides whether this change touches Rust goldens.
- RF4: does a reload measure `maxInputSize`? If yes, the Rust fix and its requirement sentence go on this PR.
- RF5: refuse unknown reload options (TS-only behavior) or ignore them as `sdk-wasm` does?

## Summary
- The plan follows Rust's reload closely in order, undo shape, meter naming and the declaration table, and its references are accurate. Three design-level issues would break conformance or atomicity if implemented as written:
  - union cases have no TS value form, so the value check cannot match Rust's (RF1);
  - `#run`/`#write` are bound to the session's own program and tables (RF2);
  - the persistent TS engine keeps the reload `Build` after the build (RF3).
- Several decisions rest on claims the code contradicts (RF4, RF5). The runner, the dump and the copy need explicit reload rules (RF7, RF8), and the test plan should port Rust's `reloading.rs` rather than sample it (RF11).
- The remaining findings are wording, doc and coverage gaps.
