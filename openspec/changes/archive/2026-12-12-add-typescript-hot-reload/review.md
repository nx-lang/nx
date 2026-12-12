# Review: add-typescript-hot-reload

## Scope
**Reviewed artifacts:** `proposal.md`, `design.md`, `specs/typescript-ir-runtime/spec.md`, `specs/dom-applier/spec.md`, `tasks.md` (spec-only change: no implementation exists). `openspec validate add-typescript-hot-reload --strict` passes.  
**Reviewed code:** Rust `crates/nx-ir-runtime/src/session/{mod.rs,reload.rs,identity.rs,place.rs,reloading.rs}`, `crates/nx-ir-runtime/src/{module.rs,value.rs,program.rs}`, `crates/nx-ir-runtime/tests/{session_stress.rs,session_scripts.rs,common/scripts.rs}`; TS `runtime/typescript/src/session/{session.ts,identity.ts,place.ts,engine.ts,live.ts,options.ts}`, `runtime/typescript/src/{image.ts,host.ts}`, `runtime/typescript/test/{session-runner.mjs,session-api.test.mjs,session-stress.test.mjs}`; `packages/web/src/session/{mount.ts,dom-sink.ts}`, `packages/web/test/session.test.ts`; `bindings/wasm/src/{types.ts,host.ts}`; `.github/workflows/{build.yml,thorough.yml}`; corpus `specs/value-stream/runtime/hot-reload/*` and `specs/ir-conformance/hot-reload{,.v2}/main.nx`; main specs `openspec/specs/{typescript-ir-runtime,dom-applier,reactive-runtime}/spec.md`; `docs/nx-ir-format.md`, `specs/future.md`.

The file:line references in design.md all check out: `mod.rs:1103`, `session.ts:211`, `session-runner.mjs:20` and `:385`, `place.ts:1444`, `build.yml:268`, `thorough.yml:165`, `session_stress.rs:646`, `types.ts:702-746`, `image.ts:845-1070` and `session.test.ts:98`. So do the D3 step order, the Swapped/undo field list, the meter naming (D6) and most of the D4 table, when set against `reload.rs`. The findings below are where the plan goes wrong or leaves something out.

## Findings

### ✅ Verified - RF1 `Compare::value` cannot be ported as written: the TypeScript runtime has no union-case value, so a case held under `object` (or in an open record) passes the TS check but fails Rust's
- **Severity:** High
- **Evidence:** In Rust a constant case is `Value::Case { union, case }` (`crates/nx-ir-runtime/src/value.rs:38,146-149`). The value check sends it to `self.name(new, &case.union)` (`reload.rs:500`), which fails when the union's declaration changed or is gone. TS keeps a case as a bare string (`runtime/typescript/src/host.ts:42-48`; `openspec/specs/typescript-ir-runtime/spec.md:636-643`: "SHALL keep the value as that bare string"). A ported `Compare.value` therefore sees a string and returns `true`. Where the field's declared type names the union, `Compare.state` catches the edit through `nominal`. Where it does not (`any: object = Mode.a`, an open record, a seq under `object`), Rust lists the instance in `changed` and starts it over, and TS keeps the value. The report, the state and the batch then differ. D4 (design.md:139-158) and D5 step 3 (design.md:168-171) do not mention this. No corpus script covers it: `Boxed` holds a record (`Pin`), not a case. Stage 2's identity signature hides the same gap, because Rust writes a case as `{:?}` of its name (`identity.rs:120-121`) and TS's quoted string matches that.
- **Recommendation:** Decide under D10. Either (a) change Rust so that a case under a site whose type does not name its union is checked as a string (code, goldens and a `reactive-runtime` sentence), or (b) give the TS check the declared type at each position, so it can tell when a string at that site is a case of a known union. Then add a Rust corpus root (a case in an `object` state field, with its union edited in `.v2`) so both runtimes are pinned.
- **Fix:** D11 (new): Rust's `Compare::value` takes a case as a string; `reactive-runtime` MODIFIED (value check sentence + scenario); tasks 0.1–0.2 add the Rust change and a corpus root; open question 5.
- **Verification:** D11, the proposal, task 0.1-0.2 and the `reactive-runtime` MODIFIED requirement agree; the MODIFIED text reproduces the main spec with only "and union case" removed, the case sentence and the new scenario added. `names_program` needs no change (a case's union is always declared in a same-program reload). Residual coverage gap filed as RF19.

### ✅ Verified - RF2 D3 says steps 3–4 touch nothing of the session, but the helpers it names (`#run`, `#write`) are wired to the session's program, tables and engine
- **Severity:** High
- **Evidence:** `#run` always lends `this.#tables` (`engine.tables = this.#tables`), takes its undo mark from `this.#tables.position`, and calls `beginEnvironment(this.#program, evaluation)` (`session.ts:540-565`). `#write` commits with `this.#engine.schema` into `this.#tables` (`session.ts:625-627`). D3 step 3 says to build "as the constructor's first build", but the constructor sets `this.#program` and `this.#tables` before it calls `#run` (`session.ts:473-494`), and a reload cannot do that before the swap. D3 step 4 literally writes `#write(live, ops, true, epoch + 1)` (design.md:119). As specified, that commits the new program's ops into the old tables with the old schema, and checks the environment against the old program. The atomicity argument at design.md:127-128 does not hold for these helpers.
- **Recommendation:** In D2 or D3, say that `#run` and `#write` take the program, the tables and the engine as parameters, or that the reload has its own build path. Spell out what the reload passes (the new program, the new `Journaled`, the new engine) and that `this.#*` is read only for the root, the limits, `#now.arguments`/`environment` and the sink. Add it to task 2.2.
- **Fix:** D2: `#run`/`#write` take program, tables and engine as parameters; D3 steps 3–4 say what is passed; task 2.2.
- **Verification:** D2 says `#run`/`#write` take the program, `Journaled`, engine and schema with the session's own as default, and what the reload reads of `this`; D3 steps 3-4 pass the new ones; task 2.2. Step 2 rightly keeps the old engine and tables through `#updated` (`session.ts:600-618`).

### ✅ Verified - RF3 The long-lived TS engine keeps `engine.reload` after the build unless it is cleared, so later flushes would seed new instances from stale seeds
- **Severity:** High
- **Evidence:** Rust builds a new `Engine` for every call (`mod.rs:64-75`), and the build's `reload` slot is taken from the finished engine (`finished.reload.take()`, `mod.rs:1171`). It cannot outlive the reload. The TS engine lives across calls (`session.ts:404`), and `place.ts:1444` calls `engine.seeded` for every new instance in any later flush. D2 (design.md:100-102) and D5 (design.md:162-164) put `engine.reload: Build | undefined` on that engine, but neither says it is cleared once the reload ends. If it stays set, an instance a later flush places at the path of an untaken seed (`Gate`- or `Inserted`-like toggles) silently gets old state, and the `Build` with its seeds and `placed` map is kept alive. No corpus script places a new instance after a reload, so the conformance would not catch it.
- **Recommendation:** State in D5 that the build's slot is taken in a `finally` around `buildRoot`, whether it succeeds or not, and that `seeded` outside a reload always returns `initial`. Add a package test: reload, then a dispatch that places a new instance at a path with an untaken seed; the new instance starts from its defaults.
- **Fix:** D2: the slot is taken in a `finally` around the build and `seeded` without it returns `initial`; new requirement sentence and scenario "A flush after a reload seeds nothing"; task 3.2 test.
- **Verification:** D2 paragraph (slot taken in a `finally`, `seeded` without it returns `initial`), the ADDED requirement sentence and scenario "A flush after a reload seeds nothing", task 2.1 and the D8/3.2 test.

### ✅ Verified - RF4 D3 says reload measures its input for `maxInputSize`, which Rust's reload does not do
- **Severity:** Medium
- **Evidence:** Design.md:117-118 says "The arguments and environment are checked and measured as `startSession` checks them". Rust's `start` (`mod.rs:432`), `set_arguments` (`:524`) and `set_environment` (`:545`) call `measure(...)`; `reload` (`mod.rs:1103-1209`) does not. Task 2.3 hedges ("confirm ... and match it"), so the decision and the task disagree. `reactive-runtime` ("checked against the new program as `start` checks them") does not settle it either.
- **Recommendation:** Settle it now. Either TS does not measure on reload (to match Rust), or this is a D10 Rust fix with its requirement sentence. Make D3 and task 2.3 say the same thing.
- **Fix:** D3 step 3: no `maxInputSize` measure, as Rust; task 2.3 says the same.
- **Verification:** Confirmed: `mod.rs:432,524,545` call `measure`, `reload` (`mod.rs:1103-1209`) does not. D3 step 3 and task 2.3 both say no re-measure.

### ✅ Verified - RF5 D1's option check rests on a false premise and works against the "swap runtimes freely" goal
- **Severity:** Medium
- **Evidence:** D1 (design.md:86-87) says options other than `resetAll` are refused "as `startSession` refuses an option it does not have". `startSession` checks only the options it knows and ignores the others (`session.ts:452-472`, `options.ts:84-103`); no unknown-key check exists. `sdk-wasm`'s `reload` ignores unknown options and reads `resetAll === true` loosely (`bindings/wasm/src/host.ts:1075-1081`). The new scenario "A reload option the session does not have" (`specs/typescript-ir-runtime/spec.md:113-115`) would make TS refuse a call `sdk-wasm` accepts. That contradicts proposal.md:24-26: "the program argument as the only difference".
- **Recommendation:** Either drop the unknown-option refusal and keep the boolean check (consistent with `startSession`), or keep it and fix the claim, and state the divergence from `sdk-wasm` in D1 and the README.
- **Fix:** D1: options read as `sdk-wasm` reads them (unknown keys ignored, non-object refused); scenario rewritten.
- **Verification:** D1 and the scenario now ignore unknown keys and read `resetAll === true`, as `bindings/wasm/src/host.ts:1080` does. The new non-object refusal is a small residual divergence, filed as RF20.

### ✅ Verified - RF6 D5 does not say that the comparison, the value check and the normalization run even under an instance that already started over
- **Severity:** Medium
- **Evidence:** In `reload_state` the candidate and the normalization are computed whatever `above` is (`reload.rs:735-783`, with the comment "This is asked under an instance that started over too"). This decides `changed` over `below` (`own = was_matched && kept.is_none()`, `:788-795`). It also spends fuel on defaults during normalization, and a limit reached there fails the reload even though the value would be thrown away. D5 steps 3–5 (design.md:168-178) read as if an implementer could skip the work when `above` is set, which would change fuel, failures and the report. The corpus does not pin this: in `Shells` and `Wizards` the child under the changed parent is itself unchanged.
- **Recommendation:** Add the sentence to D5. Add a unit test for an instance whose own declaration changed under a changed parent (it is listed in `changed`, not `below`), and one where normalization under a reset parent reaches a limit (the reload fails).
- **Fix:** D5: paragraph that steps 3–4 run under a reset ancestor; task 1.3; tests in D8/3.2.
- **Verification:** D5 paragraph after step 6 (citing `reload.rs:735-783`), task 1.3, and the two tests in D8 and task 3.2.

### ✅ Verified - RF7 The conformance runner's undo and settled bookkeeping is not designed for reload, and its current undo check would fail on `Labeled.undo-reload`
- **Severity:** Medium
- **Evidence:** After an undo the runner expects `undoable` (the state settled before the last flush or reset) and asserts `tables.journal` is `[0, 0]` (`session-runner.mjs:614-626`). It sets `undoable`/`settled` only after reset, undo or a flush with input (`:628-632`), and sets `lastWrote` for the mirror rollback in the flush and reset branches (`:340`, `:552`). An undone reload puts back the state from just before the reload, with its pending inputs and its journal's first segment (`mod.rs:1271-1278`; `reloading.rs:718-783`), not the settled state and not an empty journal. A successful reload also has to become the new `settled` (a failed flush after it goes back to it) and has to set `lastWrote` with the pre-reload batches, so the mirror check at `:522-527` passes. D8 (design.md:221-227) and task 3.1 cover only the dump check after a failed reload. The recording-sink run in `session-api.test.mjs` also needs its mirror reset for a reload frame.
- **Recommendation:** Add the runner's reload rules to D8 and task 3.1. After a successful reload: `settled = after`; `undoable = before` (the dump before the reload step), marked as a reload undo; `lastWrote = { step, applied: held }` with the mirror replaced. After an undone reload: the dump equals `before` of the reload step, `undo: null`, with no `[0,0]` journal assertion.
- **Fix:** D8: the runner's bookkeeping for reload (settled, undoable, lastWrote, undone reload, sink mirror); task 3.1.
- **Verification:** D8 lists the runner rules (settled, undoable marked as a reload's, lastWrote with the replaced mirror, undone reload against `before` with `undo: null` and no `[0,0]` assertion, the sink mirror); task 3.1 matches. Consistent with `mod.rs:1271-1278` and `session-runner.mjs:614-632`.

### ✅ Verified - RF8 The metered internals (dump, copy, meter) are not covered for a program swap
- **Severity:** Medium
- **Evidence:** (a) The dump writes the program's objects by number from `#opaque`, which is computed once, from the first program (`session.ts:1179`, `opaqueOf` at `:296-316`). After a reload, every object of the new program reachable from the dump is written out in full, and nothing in the dump says which program the session holds, so "dump equals before" cannot see a wrong program. Neither does the dump include the report, the old engine or the named meter lines. Task 2.6 adds only "the report and a reload's undo slot". (b) The `Copy` constructor (`session.ts:424-451`) shares `#undo` by reference. A reload undo slot would hold a mutable `Engine` shared between clones, whereas Rust's `Clone` deep-copies `Swapped`. No task covers `Copy`, `#report` or the named lines. (c) D6 (design.md:194-198) says counts are "named and kept as lines" but not that the old engine's meter is cleared. Because the old engine comes back on undo (unlike Rust's `mem::take(&mut self.counted)`, `mod.rs:1076`), uncleared counts would be reported twice.
- **Recommendation:** In D6 and task 2.6: key `#opaque` over every program the session has held (or reset it on the swap and put it back on undo), add a program marker and the report to the dump, and clear the old engine's counts once they are named. In task 2.4: make `Copy` copy `#report`, the named lines and a reload undo's engine (`copyCaches`).
- **Fix:** D6: meter counts cleared once named; metered internals (`#opaque` over every program, dump fields, `Copy`); task 2.6.
- **Verification:** D6 covers clearing the naming engine's counts, `#opaque` over every program held, the dump's entry identity, report and named lines, and `Copy` copying the report, lines and a reload slot's engine; tasks 2.5-2.6 match.

### ✅ Verified - RF9 The modified sink requirement contradicts itself about which calls a broken session takes
- **Severity:** Medium
- **Evidence:** `specs/typescript-ir-runtime/spec.md:161-163` keeps "every later call except `reset` and `dispose` SHALL throw with `nx-session-sink`", and lines 164-166 then add "a reload SHALL be taken by a broken session". Read literally, the first sentence forbids the second. `docs/nx-ir-format.md:2097-2098` and the `nx-session-sink` messages (`session.ts:671`, `:688`, "Call reset()") say the same.
- **Recommendation:** Change the sentence to "every later call except `reset`, `reload` and `dispose`". Update the diagnostic messages ("Call reset() or reload()") and the doc in the tasks.
- **Fix:** Sink requirement now says "except `reset`, `reload` and `dispose`"; D7 updates the messages and the doc; task 2.4a.
- **Verification:** Sink requirement reads "except `reset`, `reload` and `dispose`"; D7 updates the messages (`session.ts:672,688`) and the doc; tasks 2.4a and 5.3a.

### ✅ Verified - RF10 Some scenarios and the cost plan need programs that do not exist
- **Severity:** Medium
- **Evidence:** "A survey keeps its answers across a question edit" (`specs/typescript-ir-runtime/spec.md:16-20`) needs a wizard program and a copy that changes only a question's text. Neither `hot-reload`/`.v2` nor `question-flow` has such a pair (`specs/ir-conformance/` holds no `question-flow.v2`), the TS tests cannot compile NX source, and no task creates one. D9 (design.md:247-249) asks for `rows` "same program, label edit", which contradicts itself, and there is no `rows.v2`. The dom-applier scenario's "the next click SHALL dispatch with a token of the new epoch" (`specs/dom-applier/spec.md:47`) cannot be observed: an in-process `dispatchActions` carries no epoch, and tokens start again from `0`.
- **Recommendation:** Bind the survey scenario to an existing script (`Labeled`: "a label edit keeps the count") or add a task for a Rust corpus pair with goldens. Make D9 either a same-program reload on `rows` or name the new corpus program. Reword the DOM scenario: the click runs the new build's handler, and the flush that follows succeeds.
- **Fix:** Survey scenario bound to the `Labeled` script; D9 same-program `rows` reload and the `Page` pair; DOM scenario reworded.
- **Verification:** The ADDED scenario is bound to `main.nx--Labeled.json` (tap, flush, tap, reload `hot-reload.v2`), which matches the script; D9 and task 4.1 use a same-program `rows` reload and the existing `Page` root; the DOM scenario no longer claims an observable epoch.

### ✅ Verified - RF11 The package tests are much thinner than Rust's `reloading.rs` on the risky paths
- **Severity:** Medium
- **Evidence:** Rust plants a panic after every 3rd write of the update and the build, plus the last write of each, for both `keep_undo` values (`reloading.rs:660-716`). It fails reloads on a division, a refused argument, `maxFuel`, `maxLiveNodes` and `maxBatchCells`, also for both `keep_undo` values (`:483-546`), and runs a stack sweep plus a kept value too deep to check, which must fail the reload rather than start `Nested` over (`:548-643`). D8 (design.md:234-239) samples three write points of the build only, and the failure cases leave out the argument, fuel and live-nodes ones. The new requirement says "after any table write" (`spec.md:9-11`). TS has no byte stack bound (`docs/nx-ir-format.md:2104-2106`). A `RangeError` in the new recursive `Compare.value` and normalization must come out as the `engine` limit inside `evaluate`, not as a type refusal, and nothing tests that. `specs/future.md:1106-1108` lists "the 24 tests of Rust's `session/reloading.rs`, the reload cases of `undo.rs`" as stage 3's to port.
- **Recommendation:** In D8 and task 3.2, port `reloading.rs` and the reload cases of `undo.rs` test for test. Sweep planted faults over every k-th write of both the update and the build, for both `keepUndo` values. Add a deep-chain `Nested` test: a JS stack overflow fails the reload naming the `engine` limit, changes nothing, and `Nested` is not in `changed`.
- **Fix:** D8 and task 3.2: port `reloading.rs` and undo.rs reload cases test for test, fault sweeps for both `keepUndo` values, the failure list, the deep-chain stack overflow.
- **Verification:** D8 and task 3.2 port `reloading.rs` (24 tests) and the reload cases of `undo.rs` test for test, sweep both the update and the build for both `keepUndo` values as `reloading.rs:660-716` does, list the argument/fuel/live-node failures, and add the deep-chain `engine` test.

### ✅ Verified - RF12 `names_program` is a Rust test hook, not part of the value check; porting it adds dead code to the guarded bundle
- **Severity:** Low
- **Evidence:** `names_program` (`reload.rs:525-541`) is used only by `reload::instances` (`:546-571`), behind `Session::reload_instances` (`mod.rs:907`). That serves the stress oracle's holders and the identity record, which drops the flag (`tests/session_scripts.rs:470-475`); the TS identity compares pairs only (`session-runner.mjs:385`). Design.md:7 calls it part of the value check, and D2 (design.md:98) and task 1.2 port it into `session/reload.ts`.
- **Recommendation:** Drop `namesProgram` from D2 and task 1.2, or keep it metered-only if a test needs it. Correct the Context sentence.
- **Fix:** D2 and task 1.2: `namesProgram` not ported; Context corrected.
- **Verification:** D2 and task 1.2 drop `namesProgram`; the Context sentence says it serves only the stress oracle through `reload_instances`.

### ✅ Verified - RF13 `fuelSpent` after a failed reload is not specified, and TS's `#run` would change it where Rust does not
- **Severity:** Low
- **Evidence:** Rust sets `self.fuel` only when the reload succeeds (`mod.rs:1186`); the update's and a failed build's fuel never reach it. TS's `#run` writes `#fuel` in a `finally` (`session.ts:572-574`), so step 2's update and a failed build would both overwrite it. The new requirement says the fuel is the Rust session's (`spec.md:7-8`), but the runner compares fuel only on success, and the dump does not hold it, so the conformance would not notice.
- **Recommendation:** In D3, say that a failed reload leaves `fuelSpent` as it was (save and restore `#fuel` around steps 2–4), and test it.
- **Fix:** D3: failed reload leaves `fuelSpent`; requirement sentence; runner check.
- **Verification:** D3 step 1 saves `#fuel` and every failure path restores it (needed since `#run` writes `#fuel` in a `finally`, `session.ts:572-574`); ADDED requirement sentence; D8 runner check; task 2.5. Matches `mod.rs:1186`.

### ✅ Verified - RF14 Step 2's update should run as a flush's does (`#updated`, with owed runs), or its outcome may differ from Rust's
- **Severity:** Low
- **Evidence:** TS's flush and reset run their update through `#updated`, which sets `engine.owedRuns` from `this.#tables.deferredCount` and retries with owed runs made after a failure (`session.ts:600-618`). D3 step 2 (design.md:108) says "`update(engine)` inside `#run`". Whether the update succeeds decides which tree the seeds come from (`mod.rs:1121-1136`), so a path that charges deferred runs differently can turn a fuel failure into a success, or the reverse.
- **Recommendation:** In D3, say step 2 uses the flush's update path (`#updated` on a fork, the same owed-run handling) and then restores the tables, caches and counts.
- **Fix:** D3 step 2: the update runs through `#updated` with owed runs.
- **Verification:** D3 step 2 and task 2.3 run the update through `#updated` with owed runs from `deferredCount` and its retry.

### ✅ Verified - RF15 Under `resetAll` the build should get no `Build` at all; the design's wording reads as an empty one
- **Severity:** Low
- **Evidence:** Design.md:116 reads "`engine.reload` set to a `Build` of the seeds (none with `resetAll`)". Rust sets no `Build` with `reset_all` and makes the report `{ all: true }` (`mod.rs:1157-1177`). An empty `Build` would give `{ all: false }` and run the comparison for nothing. `Labeled.reset-all` would catch it, but the decision text is ambiguous.
- **Recommendation:** Reword: "with `resetAll`, `engine.reload` stays unset and the report is `{ all: true }` with empty lists".
- **Fix:** D3 step 3: with `resetAll` no `Build`, report `{ all: true }`.
- **Verification:** D3 step 3 and task 2.3: with `resetAll` no `Build`, report `{ all: true }` with empty lists (matches `mod.rs:1113,1173`).

### ✅ Verified - RF16 `unmatched` counts only state declared in the old program, while `reactive-runtime` says "old or new"; the design does not say which it follows
- **Severity:** Low
- **Evidence:** `Build::report` filters untaken seeds by `!component.state.is_empty()` on the old declaration only (`reload.rs:670-682`). `reactive-runtime` defines "holds state" as declaring state "in the old program or in the new one" (`openspec/specs/reactive-runtime/spec.md:2013-2015`). D5 (design.md:180) says "components with state". By D10 this is exactly the kind of unstated Rust behavior the port should write down.
- **Recommendation:** In D5, say "state declared in the old program". Record the gap under *As built* and either reword the `reactive-runtime` sentence for `unmatched` or change Rust.
- **Fix:** D5 says old program; `reactive-runtime` MODIFIED reports requirement reworded for `unmatched`.
- **Verification:** D5 says old program; the `reactive-runtime` MODIFIED reports requirement changes only the `unmatched` clause and "A matched instance holds state", the rest reproduced verbatim; proposal and task 1.3 agree.

### ✅ Verified - RF17 Counts and leftover `NX_SESSION_STRESS_NO_RELOAD` / "no reload" text outside the tasks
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
- **Verification:** Counts corrected (21 scripts, 19 with reload; checked on disk). Tasks 3.3, 3.4a, 5.1 and 5.3a list every `NX_SESSION_STRESS_NO_RELOAD` and "no reload" occurrence a repo grep finds, and say the Rust variable stays. Two small leftovers filed as RF21.

### ✅ Verified - RF18 The previewer-facing docs should warn that unkeyed repeated components hand state to the wrong instance after an insert
- **Severity:** Low
- **Evidence:** Matching is by ordinal among siblings of the same component (`reactive-runtime` "reload path"; corpus `Inserted`: "the new one is now the first counter of its parent and takes the state", `specs/ir-conformance/hot-reload/main.nx:151-153`). A survey whose questions are an unkeyed list of the same component will, after a question is inserted above, show each answer under the wrong question, with an empty report, since nothing "changed". This is the target user's most common edit, and D7 and tasks 5.1–5.2 do not mention it.
- **Recommendation:** Add a sentence to tasks 5.1 and 5.2 (and the website page): key repeated stateful components (keyed `for`) so that their state follows them across inserts and moves; ordinals are matched only within a key.
- **Fix:** D7 paragraph on keying; tasks 5.1–5.3.
- **Verification:** D7 paragraph on ordinal matching and keyed `for`; tasks 5.1-5.3 carry the keying advice.

## New Findings Discovered During 2026-12-11 23:29 Verification

### ✅ Verified - RF19 D11's corpus root pins only a union that gains a case; the paths where a Rust `Value::Case` still behaves unlike a TS string are not pinned
- **Severity:** Low
- **Evidence:** After D11, Rust keeps a `Value::Case { union, case }` under `object` while TS keeps a bare string. The Rust case still takes paths of its own after the reload: placement resolves it against the new stream schema (`session/place.rs:847`, `resolve_case(&case.case, hint)`), kept results compare it by union and case (`kept.rs:397`), and the identity signature writes it (`identity.rs:126`). D11, task 0.2 and the new `reactive-runtime` scenario cover only "a `Tone` that adds a case". If `.v2` removes the held case or the union, or renames the union, Rust holds a case whose union the new program does not declare, and nothing checks that its bytes and later updates match the TS string's.
- **Recommendation:** In task 0.2, give the new root (or a second script) the edits that leave the kept case's union or case gone in `.v2`, and a case inside a `seq` of `object` or an open record, so the goldens bind both runtimes there too. If Rust's placement then refuses or encodes it differently, settle it under D10.
- **Fix:** D11 and task 0.2: one root per case-edit kind (gained, held case removed, union removed, in a seq of object, in an open record), each followed by a dispatch and flush.
- **Verification:** D11 and task 0.2 list all five edits, each reloaded then dispatched and flushed so later batches use the kept case; placement treats a `Value::Case` as a string of its case name (`place.rs:847-850` resolves both through `resolve_case`), so the goldens will show any remaining difference, and task 3.5/D10 covers settling one. The `reactive-runtime` scenario keeps only the gained-case example, which is fine as an example. The proposal's and design's singular "a new root" wording is filed as RF22.

### ✅ Verified - RF20 D1 says options are "read as `sdk-wasm` reads them", but refuses a non-object `options` that `sdk-wasm` accepts
- **Severity:** Low
- **Evidence:** `sdk-wasm`'s `reload` reads `options.resetAll === true` with no type check (`bindings/wasm/src/host.ts:1074-1080`), so `reload(program, 5)` resets nothing and succeeds there. D1 and the scenario "Reload options are read as the wasm SDK reads them" (`specs/typescript-ir-runtime/spec.md:120-123`) make the same call fail with `nx-ir-options`. The refusal matches `startSession` (`session.ts:458-459`), but the text claims `sdk-wasm`'s reading and does not state the difference.
- **Recommendation:** Keep the refusal and reword D1 and the requirement ("read as `sdk-wasm` reads an object; a non-object is refused, as `startSession` refuses one"), or drop it. Only an untyped caller can reach it.
- **Fix:** D1, scenario, D8 and task 3.2: a non-object options value is read as no options, as sdk-wasm does; nothing about options is refused.
- **Verification:** D1 ("Nothing about the options is refused"), the requirement ("read as `sdk-wasm` reads them"), the scenario (`{ keepState: true }` and `5` both read as no options), D8 and tasks 2.3/3.2 agree; no remaining text refuses an option other than `keepUndo` with a sink, which is unrelated. Matches `host.ts:1074-1080` (`options.resetAll === true`). Only nit: `sdk-wasm` throws a `TypeError` on `reload(program, null)`, where TS reads it as no options; harmless for an untyped caller.

### ✅ Verified - RF21 Two small leftovers in the doc tasks
- **Severity:** Low
- **Evidence:** (a) `packages/web/src/session/mount.ts:133` also says "a call the host made on `session` (a flush, a reset)"; task 3.4a lists only `:62-65`. (b) Task 5.1 lists `runtime/typescript/README.md:404` among "the 'no `reload` yet' sentences removed", but `:404` is the assignability sentence ("assignable to `sdk-wasm`'s `NxSession` without `reload` and `itemFailures`"), which D1 keeps true. Only `:413` and `:1093` should go.
- **Recommendation:** Add `mount.ts:133` to task 3.4a; in task 5.1 keep `:404` (perhaps adding why `reload` is excluded: the program types differ) and remove only `:413` and `:1093`.
- **Fix:** Task 3.4a adds `mount.ts:133`; task 5.1 keeps the assignability sentence at `README.md:404`.
- **Verification:** Task 3.4a names `mount.ts:62-65` and `:133` (the comment at `:133` reads "a flush, a reset"); task 5.1 removes only `README.md:413` ("It has no `reload` yet.") and `:1093`, and keeps `:404`, which D1's assignability bullet keeps true with the reason (the two `reload`s take different program types).

## New Findings Discovered During 2026-12-11 23:31 Verification

### ✅ Verified - RF22 The proposal and D11 still speak of "a new root" and "only the new root's" goldens, while D11 and task 0.2 now plan five roots
- **Severity:** Low
- **Evidence:** D11 (design.md:353-354) reads "A new root in the `hot-reload` pair pins it, with one root for each way the held case can meet the edit", which contradicts itself. Proposal.md:29 ("A new corpus root pins it") and :88-89 ("a new root in the `hot-reload`/`hot-reload.v2` corpus pair ... only the new root's are expected") and task 0.2 ("New roots ... (only the new root's expected)") keep the singular. The review instruction is the part that can mislead: a reviewer told to expect only one root's changed goldens would flag the other four.
- **Recommendation:** Say "new roots" (or "five new roots") in proposal.md:29 and :88-89 and D11, and "only the new roots' expected" in proposal.md:89 and task 0.2.
- **Fix:** "new roots" / "five new roots" / "the new roots'" in design.md D11, proposal.md and tasks 0.2 and 3.1.
- **Verification:** grep shows no singular "new root" left for the corpus roots (checked by the fixer; wording only).

## New Findings Discovered During 2026-12-12 03:48 Review

Implementation pass over `d06c9df..HEAD` (`d8f6ffc`..`57b0090`): `runtime/typescript/src/session/{reload.ts,session.ts,engine.ts}`,
`runtime/typescript/test/{session-runner.mjs,session-api.test.mjs,session-stress.test.mjs}`, `type-tests/session-assignable.ts`,
`packages/web/{src/session/mount.ts,test/session.test.ts,README.md}`, `.github/workflows/{build.yml,thorough.yml}`,
`crates/nx-ir-runtime/src/session/{reload.rs,reloading.rs}` against `mod.rs` `reload`/`undo_flush`, the new `Cases` and `Layers`
corpus roots and scripts, and the docs. `node build.mjs`, `test/session-scripts.test.mjs` (112 of 112), `test/session-api.test.mjs`
(90 checks) and `openspec validate --strict` pass. I compared the order of the reload steps, the failure paths, fuel, the undo slot,
the report and meter naming with Rust, and found no behavioral divergence. The findings below are coverage and doc gaps. I checked
the coverage gaps by mutating a scratch copy of the built `dist/src/session/metered.js` (outside the repo) and rerunning both test
files.

### ✅ Verified - RF23 No test fails if the reload's `Build` is left on the engine after the build
- **Severity:** Medium
- **Evidence:** RF3's risk is guarded only by the `finally` at `session.ts:1255-1260` (`built.reload = undefined`). With that
  line removed from the metered bundle, all 90 API checks and all 112 session scripts still pass. The test meant to pin it,
  "a reload's slot is gone after its build" (`session-api.test.mjs:2721`), cannot fail. `Gate`'s first counter is removed by a
  *pending* tap, so `#reloadStates` takes the seeds from the updated tree, and that tree holds no seed for it. With a stale
  `Build`, the reopened counter gets the next ordinal under `Gate` (`Counter#1`), and no seed exists there either. So it
  starts from its defaults either way. The stress replay only does same-program reloads, where every seed is taken.
- **Recommendation:** Add a case where an untaken seed sits at exactly the path a later placement takes. For example, a
  *flushed* old tree with two stateful instances of one component under a parent, reloaded into a program that places only
  the first. Then a dispatch places a second one, at the `#1` the stale ordinals would give. It must start from its initial
  state, and `report.unmatched` should list the old `#1`. Check the test against the mutation above.
- **Fix:** The engine's dump gains `reloading` (whether a build sits in `engine.reload`); a new check, "a reload leaves no build in its engine's slot, after a success or a failure (RF23)", asserts it false on the new engine, on the old one in the undo slot, and after a failed build. Removing `built.reload = undefined` now fails it.
- **Verification:** `engine.ts`'s dump gives `reloading`, and the new check reads it on the new engine, on the old engine in the undo slot and after a failed build. With `built.reload = undefined` (`session.ts:1259`) removed and the bundle rebuilt, that check fails and the other 91 pass. It reads the slot directly instead of through a later placement at the stale ordinal, but it catches the mutation the finding names.

### ✅ Verified - RF24 The D11 `Cases` root never reads the kept union cases after the reload, so the later flushes do not compare how a Rust `Value::Case` and a TypeScript string render
- **Severity:** Medium
- **Evidence:** D11 says each held case "is kept in both runtimes, and its later flushes show both runtimes render and compare
  it alike", since "Rust still holds a `Value::Case` where TypeScript holds a string and the two take different paths after
  the check (placement, kept-result comparison, the identity signature)" (RF19). In both programs, `Toned`, `Shaded`,
  `Moody`, `Tones` and `Kept` render only `seen` (`specs/ir-conformance/hot-reload/main.nx:247` and the four after it, and the same
  in `.v2`). The `any`/`all`/`box` fields are never read by a body, and no handler writes them. So
  `main.nx--Cases.json`'s flushes after the reload only bump `seen`. The riskiest values are never placed, written to a
  batch or compared as kept results: `dark` kept after `Shade` dropped it, and `busy` kept after `Mood` was removed. Only
  the identity records see them. The design and proposal also say "five new roots", but the build has one root (`Cases`)
  with five components. That is fine, but it is not what the text says.
- **Recommendation:** Make each component render its held value (for example `title={"toned " + seen + " " + any}`, and a
  `for` over `all`, and `box.held`), and add a handler that writes the field again, so a kept-result comparison runs on it.
  Regenerate the goldens and check that both runtimes agree. Then change "five new roots" to "a root with five
  components" in proposal.md, D11 and task 0.2.
- **Fix:** `Show extends Node value?:object+` is placed in each `Cases` component with the kept value (`any`, `all`, `box`), in both programs, so the reload batch places `warm`, `dark` (after `Shade` dropped it), `busy` (after `Mood` went), the sequence and the record; goldens regenerated, both runtimes match. The proposal and design say one root, `Cases`, with one component for each way.
- **Verification:** `Show` is declared in both programs and placed with `any`/`all`/`box` in all five components. `main.nx--Cases.expected.json` now holds `warm`, `dark` and `busy` in its batches, including the reload batch and the flushes after it, where the parent re-renders and `Show`'s kept prop is compared. 112 of 112 scripts and the identity records match Rust. No handler writes the field again, but the re-rendering after the reload already compares the kept value. The proposal, D11 and the proposal's Rust bullet now say one root, `Cases`, with one component for each way.

### ✅ Verified - RF25 What `#reloadStates` restores to the old engine's caches is not covered
- **Severity:** Low
- **Evidence:** `#reloadStates` puts back the old engine's schema and derivations after the update on a fork
  (`session.ts:1227`, `engine.restoreCaches(caches)`). Removing that call passes every test. The `undoTo` and `restoreCounts`
  beside it are covered: removing either fails `Broken`, `Labeled.undo-reload` and `Gate`. No test has a pending input
  whose update extends the schema or makes a derivation before a reload that then fails, or is undone. Those are the two
  cases where the old engine's caches stay with the session.
- **Recommendation:** Add a package test, or a corpus script, with a pending dispatch whose update places content of a
  type or template the tree has not used yet. Have the reload fail (a division in the new root), and compare the dump's
  `caches` with the dump from before the step. Do the same for an undone reload.
- **Fix:** New check "a reload's update under the old program puts back the schema it extended (RF25)": a pending `setArguments` on `environment-placed-content` extends the schema (asserted on a flushed copy); after the reload the undo slot's engine caches equal those before, and the undone reload equals the session before. Removing `engine.restoreCaches(caches)` now fails it.
- **Verification:** The new check fails when `engine.restoreCaches(caches)` (`session.ts:1227`) is removed and the bundle rebuilt; the other 91 pass. It covers the undo slot and an undone reload. A failed reload runs the same line, so it has no separate case.

### ✅ Verified - RF26 The tasks mark as done two items that were built differently or not at all
- **Severity:** Low
- **Evidence:** Task 3.2 is checked and lists "a limit in a child's normalization", but *As built* says it is "Not ported"
  (no corpus program spends fuel in a normalization that the build does not). Task 2.1 and D5 say
  `engine.seeded(id, slot, initial)`, that "`place.ts:1444` passes the slot", and that it "returns `initial`" outside a
  reload. `place.ts` is not in the diff. What was built is `seeded(id, state)` (`engine.ts:1384`), which returns `undefined`
  outside a reload, and `place.ts` falls back with `?? state`. Both behave the same, but the checked tasks describe something
  else.
- **Recommendation:** Reword task 3.2 to say the normalization-limit case is not ported, and point to *As built*, or leave
  that part unchecked. Change D5 and task 2.1 to the signature as built.
- **Fix:** Task 2.1 and D5 now say `seeded(id, initial)` and that `place.ts` is unchanged; task 3.2 notes the case not ported and points to *As built*.
- **Verification:** Task 2.1 and task 3.2 are fixed. D5 (`design.md:190-191`) now names `seeded(id, initial)`, but it still says "Outside a reload it returns `initial`". (Step 6 is right: in a reload, `reload.ts:424` returns `initial`.) What was built (`engine.ts:1385`) returns `undefined` outside a reload, and `place.ts:1444` falls back with `?? state`. The finding names that sentence. Reword it, for example "Outside a reload it returns `undefined`, and `place.ts` keeps `initial`".
- **Fix 2:** D5 now says `seeded` returns `undefined` outside a reload and `place.ts` keeps `initial` (`?? state`), as built; the reviewer's only open point, a one-sentence doc fix, checked against `engine.ts:1385` and `place.ts:1444`.

### ✅ Verified - RF27 A few docs and comments still describe the runtime before this change
- **Severity:** Low
- **Evidence:**
  - `runtime/typescript/README.md:1136` (the file table's `test/session-stress.test.mjs` row) still says the scripts are written with "`NX_SESSION_STRESS_EMIT` with `NX_SESSION_STRESS_NO_RELOAD` on the Rust side". Task 3.3 and the rest of the README say CI no longer sets it.
  - The doc comment of `names_program` (`crates/nx-ir-runtime/src/session/reload.rs:525-528`) says an instance holding "a union case whose type the program does not declare ... starts over on a reload". Under D11 the reload's value check takes every case as data. Only the stress oracle still applies that rule, and in a same-program reload it never fires.
  - proposal.md ("the 19 `hot-reload` scripts with reload steps"), D8 and task 3.1 still say 19. 21 scripts now reload, as *As built* records.
- **Recommendation:** Drop the `NX_SESSION_STRESS_NO_RELOAD` clause from the README row. Reword the `names_program` comment to
  say it is the stress oracle's guess of what a same-program reload resets, and that the value check itself takes cases as
  data. Change the counts to 21, or add "(21 with `Cases` and `Layers`)".
- **Fix:** README file table says the replay takes reloads; Rust's `names_program` now treats a case as data, matching `Compare::value` (comment and code; the full `nx-ir-runtime` suite, the stress test included, passes); the proposal, D8, Risks and task 3.1 say 21 scripts.
- **Verification:** The README row drops `NX_SESSION_STRESS_NO_RELOAD`. The proposal, D8, Risks and task 3.1 say 21, and 21 of the 23 `hot-reload` scripts do have a `reload` step. The remaining "19" at proposal.md:9 is about Rust before this change. design.md:15 describes the corpus as it stood before this change, so I leave it. `names_program` now takes a case as data, in code and comment. Its only caller is `reload_instances` (the stress oracle), so the change matches `Compare::value` and does not touch the reload itself. `cargo test -p nx-ir-runtime --lib reloading` passes (25).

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
- Final state: RF1-RF22 are ✅ Verified against the current proposal, design, tasks and specs; `openspec validate add-typescript-hot-reload --strict` passes. RF22 (a wording leftover) was fixed and checked by grep. The three Questions are settled by D11/open question 5 (RF1), D3 step 3 (RF4) and D1 (RF5).
- Implementation pass (2026-12-12): I found no behavioral divergence from Rust's reload in step order, failure atomicity,
  fuel, the undo slot, the report or meter naming. Five findings are open (RF23-RF27): two Medium test gaps, one where the
  RF3 guard is untested (RF23) and one where the D11 root never reads the kept cases (RF24), plus three Low coverage, task
  and doc mismatches.
- Verification of RF23-RF27 (2026-12-12): RF23, RF24, RF25 and RF27 are ✅ Verified; the RF23 and RF25 checks each fail
  under their mutation of `session.ts` (restored and rebuilt afterwards). RF26 is reopened because D5 still says `seeded` returns `initial` outside a reload.
