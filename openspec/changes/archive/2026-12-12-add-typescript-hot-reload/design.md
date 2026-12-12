## Context

What exists:

- **Rust.** `Session::reload(program, ReloadOptions { reset_all })` (`crates/nx-ir-runtime/src/session/mod.rs:1103`)
  and its rule in `session/reload.rs`: `Compare` (declarations by structure across two programs),
  `Compare::value` (the value check before normalization; `names_program` beside it serves only the
  stress oracle, through `Session::reload_instances`), `Build` (the seeds by
  reload path, the ordinals of the new build, the report) and `Engine::reload_state` (the state one
  new instance starts with). The rule and its reasons are in the archived
  `openspec/changes/archive/2026-12-07-add-hot-reload/design.md` (decisions 2 to 8a and the
  deviations); `reactive-runtime` holds its requirements ("A session reloads a new program and writes
  a reset batch" through "A failed reload changes nothing", and the reload half of "A session undoes
  its last flush").
- **The corpus.** `specs/value-stream/runtime/hot-reload/` holds 21 scripts, 19 of them with a
  `reload` step (`Labeled.undo-flush` and `Labeled.undo-reset` have none), over the
  `hot-reload`/`hot-reload.v2` pair (one root per kind of edit: fields added, retyped, reordered,
  renamed components, wrapped instances, keyed and nested keyed rows, realized items, reset-all, a
  failing program, pending inputs, undone reloads, a stale dispatch). Each `reload` step's expected
  entry records the batch, fuel, live counts, the meter report and the reload report.
- **TypeScript, stage 2** (`runtime/typescript/src/session/`, PR #105, bbba4eb3). The session has
  every member but `reload`. What a reload needs is half there:
  - `identity.ts` has the reload path (`ReloadStep`, `Ordinals`, `writtenReloadPath`,
    `reloadStates`, `enclosingInstance`); the script runner already compares every instance's reload
    path and enclosing instance with Rust's (`test/session-runner.mjs:385`).
  - `place.ts:1444` seeds a component's state through `engine.seeded(id, state)`, a hook no caller
    sets yet.
  - `session.ts` keeps the program behind one field (`#program`) and the engine behind another
    (`#engine`), and its `Undo` (`session.ts:211`) covers a flush and a reset.
  - The runner cuts every script at its first `reload` step (`cut = ["reload"]`,
    `test/session-runner.mjs:20`), and the Rust stress runs are emitted with
    `NX_SESSION_STRESS_NO_RELOAD` (`build.yml:268`, `thorough.yml:165`), since the emitter already
    writes `reload` and `undoFlush` steps (`tests/session_stress.rs:646`).
- **`sdk-wasm`.** `NxSession.reload(program: NxProgramArtifact, options?: NxReloadOptions):
  NxSessionReloaded` and the report types (`bindings/wasm/src/types.ts:702-746`).
- **The user.** The enhanced ReachMe previewer (stage 4): a live session per preview, the survey
  advanced by real dispatches, hot reload on every source edit, host-supplied conversation state
  kept by the previewer and passed in as root arguments. It will most likely render through
  `DomSink`.

## Goals / Non-Goals

**Goals:**

- `reload` on the TypeScript session with Rust's rule and Rust's bytes: every `hot-reload` script
  passes whole, and the Rust stress runs replay with their reloads and undone reloads.
- A failed reload changes nothing; `undoFlush` takes a reload back.
- Reload works on a sink session, `DomSink` included, since that is what the previewer will use.
- The API and its types match `sdk-wasm`'s, but for the program argument.

**Non-Goals:**

- Any change to the rule, but for the one the port cannot avoid (D11). Where the port finds a Rust
  behavior that looks wrong, it is raised and fixed in Rust first, with its goldens, not worked
  around in TypeScript (D10).
- A same-epoch reload that keeps node ids, and so a sink's DOM: Rust's open question 1, still open
  for both runtimes (open question 2 below).
- New root arguments with a reload (Rust's open question 5).
- Keeping realized items across a reload.
- Moving the previewer or the playground onto the session (stage 4).

## Decisions

### D1. The API: `reload(program, options?)` with `sdk-wasm`'s types

```ts
// @nx-lang/ir-runtime/session (and /session/metered)
export interface NxReloadOptions { resetAll?: boolean }
export interface NxReloadEntry { component: string; module: string; path: string }
export interface NxReloadReport {
  all: boolean;
  changed: readonly NxReloadEntry[];
  below: readonly NxReloadEntry[];
  unmatched: readonly NxReloadEntry[];
}
export interface NxSessionReloaded<R = Uint8Array> { batch: R; report: NxReloadReport }

export interface NxSession<R = Uint8Array> {
  // ... every stage 2 member
  reload(program: NxPreparedProgram | NxPreparedModule, options?: NxReloadOptions): NxSessionReloaded<R>;
}
```

- **The program** takes the forms `startSession` takes, a linked program or a prepared entry module,
  and is checked as `startSession` checks it (an image without a templates section is refused before
  anything runs). The root keeps its name; an entry module that lacks it fails the reload.
- **The batch** is a reset batch on the byte path. With a sink it is what the sink's `end` returned
  for the reload's frame (D7).
- **Options** are read as `sdk-wasm` reads them (`bindings/wasm/src/host.ts:1074-1080`): only
  `resetAll === true` resets all, a key the session does not know is ignored, as `startSession`
  ignores one, and an `options` that is not an object is read as no options. Nothing about the
  options is refused.
- **Assignability.** A byte-path session stays assignable to `sdk-wasm`'s `NxSession` without
  `reload` and `itemFailures`, as stage 2 requires, since the two `reload`s take different program
  types; the `type-tests/` gain a check that the result and option types are assignable both ways
  with `sdk-wasm`'s.
- **No `reloadReport` member.** Rust has `reload_report()`, `sdk-wasm` has none: the report comes
  with the result. The session keeps it as Rust does, for an undone reload to put back, and the
  metered dump shows it.

### D2. The port is `reload.rs` file for file

A new `session/reload.ts` holds `Compare`, `Build`, `refusedByType` and the report's assembly, with
Rust's names in camelCase, so a reviewer reads the two side by side. `namesProgram` is not ported:
in Rust it serves only the stress oracle's holders, which TypeScript does not compute (it replays
the scripts Rust wrote). `session.ts` gains `reload`, and the `Undo` union a reload variant.
`engine.ts` gains the reload build's slot (`engine.reload: Build | undefined`, as Rust's
`engine.reload`), and `engine.seeded` becomes the call that asks the build for a new instance's
state (D5).

The TypeScript engine lives across calls, where Rust makes one per call, so the slot is the one
piece of reload state that could outlive the reload. It is taken in a `finally` around the build,
whether the build succeeds or not, and `engine.seeded` with no slot returns `initial`, so no later
flush seeds an instance from the old tree.

`#run` and `#write` today read the session's own program, tables and engine (`session.ts:540-565`,
`:625-627`). The reload cannot set those before the swap, so both take them as parameters (the
program, the `Journaled`, the engine and its schema), with the session's own as the default for
every other call. The reload passes the new ones and reads of the session only the root, the limits,
the held root arguments and environment, the sink, the epoch and, for step 2, the old engine and
tables.

### D3. The call runs in Rust's order, and touches nothing of the session before the swap

1. `#open(true)`: a broken session may reload (D7). `callEntry()`, the planted-fault point. The
   session's `#fuel` is saved here and put back by every failure path below.
2. **The seeds.** With `resetAll`, none, and no update. Otherwise, when inputs are pending, bring
   the tree up to date under the *old* engine on a fork of `now`, through the flush's own update
   path (`#updated`, with its owed runs from the tables' deferred count and its retry), so it
   succeeds or fails exactly where a flush would; the table mark, the engine's caches
   (`noteCaches`) and the meter counts (`saveCounts`) are taken before and always put back after,
   whether it succeeds or not, so nothing of it stays. When the update fails
   with an `NxIrRuntimeError`, the seeds come from `now` as it stands (the old program may hold the
   fault the edit fixes); any other error (a planted fault) is rethrown after the restore. The seeds
   are `reloadStates(live, moduleOf)` of that tree.
3. **The build**, as the constructor's first build: a new `Live`, a new `Journaled`, a new `Engine`
   for the new program with the session's limits, `attach` and `attachPlace`, tracking and keeping
   on, all passed to `#run` (D2); `engine.reload` set to a `Build` of the seeds, or, with `resetAll`,
   left unset, the report then being `{ all: true }` with empty lists; and `buildRoot` with the held
   root arguments in the held root environment, which the new program checks as `startSession`
   checks them. They are not measured again for `maxInputSize`: Rust's reload does not measure
   (`start`, `set_arguments` and `set_environment` do, `mod.rs:432,524,545`), and the values were
   measured when the host gave them.
4. **The batch**: `#write` with the new program's tables and schema, as a reset in `epoch + 1`, on
   the byte path with `maxBatchCells`; the journal of the new tables is cleared, not settled, as
   after a start.
5. **The swap**, moves only: with `keepUndo`, the old program, engine, `now`, `flushed`, tables,
   inputs, item failures, epoch, inbound sequence and report go into `Undo { kind: "reload", ... }`;
   without it they are dropped. The new ones go in with `flushed` the new `now`, no inputs, no item
   failures, `epoch + 1`, inbound `0`, the new report, `#broken` cleared.
6. **The sink**: `#deliver` replays the ops as a reset frame (D7).

Steps 1 to 4 write only to the fork, to the new tables and to the new engine, and step 2 restores
what it touched, so a failure or a planted fault before step 5 leaves the session as it was. Fuel:
after a successful reload `fuelSpent` is the build's fuel, as Rust's reload step reports it; step
2's update is its own call, with its own fuel, and its counts are dropped with it. A failed reload
leaves `fuelSpent` as it was, as Rust's leaves `self.fuel` (`mod.rs:1186` sets it only on
success).

### D4. Declarations are compared by structure, as `Compare` does, over prepared declarations

The comparison is keyed by `<module identity>::<name>`, holds a declaration as the same while it is
compared (so a cycle ends), forgets what it assumed when a question's answer is no (`ask`), and walks
every declaration that extends a declaration it compares, in any linked module, sorted by key. The
mapping to the prepared image (`src/image.ts:845-1070`):

| Rust | TypeScript | Compared |
| --- | --- | --- |
| `Type::Primitive`, `UnknownPrimitive` | `primitive` | by name |
| `Type::Constrained` | `constrained` | base and interval |
| `Type::Nominal` | `nominal` | the referenced declarations by key, then by structure |
| `Type::Seq` | `seq` | `mayBeEmpty`, `mayBeMany`, item |
| `Type::Function(Some(params))` | `function` | params: name, `isContent`, `isOptional`, type |
| `Type::Function(None)` | `anyFunction` | nothing more |
| record | `record` | `updateTarget`, `isAbstract`, `keyFields`, fields (name, `isContent`, `isRequired`, type, in order), bases |
| union | `union` | cases (name, `isConstant`, fields), bases |
| component | `component` | `isAbstract`, emits (name, action), props, state |
| any other kind | same `tag` | nothing more |

A function type's result is not compared, because Rust's runtime type holds none; that a state value
holding a function always fails the value check makes this moot for kept state, and it stays as Rust
has it (open question 3). A union's `propertyTarget` and a component's `stateRecord`, `isExternal` and
`body` are not compared, as Rust does not. `named(name)`, the declarations a value's `$type` may
name, is every record or case shape of that name and every component or union declared with it, as
`ProgramData::shapes` and `find` give them; the task ports it from the prepared program's lookup
tables. The value check's treatment of a union case is D11.

### D5. One new instance's state, as `Engine::reload_state` gives it

`place.ts` asks `engine.seeded(id, initial)` after the state's defaults run (they run for every
field, as today). Outside a reload it returns `undefined`, and `place.ts` keeps `initial`
(`?? state`). In one, it:

1. finds the instance's reload path: the enclosing instance's `Placed` entry and the keys between,
   from `enclosingInstance` on the new tree, and the next ordinal there (`Ordinals.step`);
2. takes the seed at that path, marking it taken;
3. when its component still exists in the old program, compares the two state declarations
   (`Compare.state`: the same names, each with the same type, in any order) and runs the value check
   on each kept value (`Compare.value`: no function, handler, fragment, markup or component
   descriptor; every record declared the same in both programs; a case as D11 gives it);
4. normalizes each kept value against the new field's type, as a prop is at a component's boundary,
   in the instance's evaluation context, with the path `<Name> state.<field>`. A refusal by type
   (`refusedByType`: no limit and a code starting `nx-ir-boundary-`, or `nx-ir-function-value`) makes
   the instance start over; any other error fails the reload;
5. records `changed` or `below` as Rust does (an instance that held state, matched, starting over by
   itself, or only for an instance above), and its `Placed` entry with its reset flag;
6. returns the kept values in the new declaration's order, or `initial`.

Steps 3 and 4 run under an instance that already started over too, as Rust's do
(`reload.rs:735-783`, "This is asked under an instance that started over too"): they decide whether
the instance is in `changed` (its own declaration or values fail) or in `below`, they spend fuel on
the defaults a normalization evaluates, and a limit they reach fails the reload although the values
would be thrown away. An implementation must not skip them when an instance above has reset.

`unmatched` is assembled at the end from the untaken seeds whose component declares state *in the
old program*, in the old tree's order, as `Build::report` filters them (`reload.rs:670-682`).
`reactive-runtime` defined "holds state" as old or new for all three lists; for `unmatched` there is
no new instance to ask, so its sentence is made to say the old program (MODIFIED in this change). Entries are written with `writtenReloadPath`, qualified where two linked modules
declare a component of the name.

### D6. Undo, the report and the meter across a program swap

- **Undo.** `Undo` becomes `{ kind: "flush", ... }` (today's) or `{ kind: "reload", program, engine,
  now, flushed, tables, inputs, itemFailures, epoch, inbound, report }`. `undoFlush` on a reload
  swaps every part back (naming the meter's counts first), returns the inputs taken since the reload
  as discarded, and leaves no slot: the put-back session keeps its journal with its first segment,
  but the flush before the reload cannot be undone after it, as in Rust (deviation 7 of
  `add-hot-reload`). A failed reload leaves the slot as it was.
- **The report** is session state: a reload sets it, an undone reload puts back the one before (none
  before any reload).
- **The meter** (metered build). The engine's counts are named by the program at take time
  (`Session.internals.takeMeterReport`). So before the program changes, by a reload or an undone
  reload, the counts not yet taken are named under the engine they were counted by, kept as lines,
  and that engine's counts are cleared: the old engine comes back on an undo, unlike Rust's per-call
  counts (`mem::take(&mut self.counted)`, `mod.rs:1076`), and uncleared counts would be reported
  twice. The next `takeMeterReport` gives the named lines first and the current program's after,
  each in its own order, not merged, as Rust's does (deviation 3). A reload adds one flush entry with
  its ops and cells.
- **The metered internals.** The dump names the objects of every program the session has held
  (`#opaque` is extended at each swap, not computed once from the first program), and gains the
  program's entry identity, the report and the named meter lines, so "the dump equals the one
  before" sees a wrong program. The test copy (`Copy`, `session.ts:424-451`) copies the report and
  the named lines, and a reload's undo slot gets its own engine with the caches and counts copied
  (`copyCaches`), as Rust's `Clone` copies `Swapped`; the trees and the program stay shared.

### D7. Sinks: a reload is a reset frame, and it mends a broken session

A reload replays to the sink as a reset: `begin` with `epoch + 1`, sequence `0` and the reset flag,
every type and template before its first use, then the ops. Every sink already handles that frame:
`DomSink` disposes its factory views and builds the container again from it, as for `reset`. A
reload that fails writes nothing to the sink. A sink that throws during the replay breaks the
session, as during any call; the session is then the new one, and a `reset` mends it.

A reload is allowed on a broken session and mends it, as `reset` does: the session's state is whole
(a sink throws only after the call has committed), and the reload writes the whole output in a new
epoch. The `nx-session-sink` messages (`session.ts:671`, `:688`) say "Call reset() or reload()",
and `docs/nx-ir-format.md`'s sink section names both. `keepUndo` stays refused with a sink, so a sink session cannot undo a reload.
`mountSession` needs no new member: the host calls `reload` on the mount's session, and a dispatch a
factory makes during the reload's replay is flushed after the call returns, as for a reset.

What a sink's host loses on a reload is its node identity: `DomSink` rebuilds the container, so
focus, selection and scroll inside the previewed page start over. In the previewer the person types
in the editor, not in the preview, so focus is not lost; the preview's scroll is. Keeping the DOM is
open question 2.

What a host also needs to know: instances are matched by their ordinal among instances of the same
component under the same parent, unless keyed (`Inserted` in the corpus). A survey whose questions
are an unkeyed list of one stateful component hands each answer to the question that now stands at
its old position after a question is inserted above, with an empty report, since no declaration
changed. The READMEs and the website page say to key repeated stateful components (a keyed `for`),
so their state follows them across inserts and moves.

### D8. Conformance and stress

- **Scripts.** `cut` becomes empty: every script runs to its end. A `reload` step loads the named
  corpus program with `loadProgram` and `link`, calls `reload` with `resetAll` when the step asks,
  applies the batch to a fresh mirror, and compares the batch bytes, fuel, live nodes and items, the
  meter report and the report with the expected entry. A `dispatch` step with `"epoch": "before"`
  encodes against the epoch before the last reload. The 21 `hot-reload` scripts with a reload step,
  `main.nx--Labeled.undo-reload` among them, are the reload's conformance.
- **The runner's bookkeeping** (`session-runner.mjs:340,522-527,552,614-632`), which today knows
  flushes, resets and their undos:
  - after a failed reload, the dump equals the dump before the step, and `fuelSpent` is unchanged;
  - after a successful reload, `settled` is the dump after it (a failed flush later goes back to
    it), `undoable` is the dump before the step, marked as a reload's, and `lastWrote` is the reload
    step with the mirror the step replaced, so an undo puts that mirror back;
  - after an undo of a reload, the dump equals the reload step's `before` with `undo: null`, and the
    journal is not asserted empty: an undone reload puts back the journal with its first segment
    (`mod.rs:1271-1278`);
  - the recording-sink run in `session-api.test.mjs` replaces its mirror at a reload's reset frame.
- **The sink runs.** `session-api.test.mjs` runs every script on a recording sink and compares its
  calls with the decoded batches; `cutSteps` keeps only `undoFlush`, so reload steps run there too.
- **Stress.** `build.yml` and `thorough.yml` drop `NX_SESSION_STRESS_NO_RELOAD`: the emitted runs
  keep their same-program reloads, their reloads with inputs pending and their undone reloads, and
  the TypeScript replay compares them as every other step. The TypeScript replay's own
  `NX_SESSION_STRESS_NO_RELOAD` note goes.
- **Package tests** (`session-api.test.mjs`) port Rust's `session/reloading.rs` test for test, and
  the reload cases of `session/undo.rs`, as `specs/future.md` lists them for stage 3. Each is checked
  against the dump, for both `keepUndo` values where Rust runs both:
  - planted faults at the call's entry and after every 3rd table write of step 2's update and of the
    build, and after the last write of each, leave the session as it was, and a later flush matches;
  - failed reloads (a root the new program lacks, a division in the new root, a refused root
    argument, `maxFuel`, `maxLiveNodes`, `maxBatchCells`) keep the pending inputs, the undo slot and
    `fuelSpent`;
  - a kept value too deep to check: a JavaScript stack overflow in the comparison or the
    normalization fails the reload naming the `engine` limit, changes nothing, and does not put the
    instance in `changed`;
  - under a changed parent, a child whose own declaration changed is in `changed`, not `below`, and
    a limit reached normalizing a child's values fails the reload (D5);
  - after a reload, a dispatch that places a new instance at the path of an untaken seed starts it
    from its defaults (the slot is gone, D2);
  - an undone reload then a dispatch of an old token runs; a reload mends a broken sink session; an
    unknown option key and an options value that is not an object are read as no options; a
    disposed session refuses.
- **The DOM paths.** The DOM-equivalence test (`packages/web/test/session.test.ts:98`) runs reload
  steps (still no realized item or undo):
  after a reload the `DomSink`'s container equals a `DomApplier`'s fed the reload batch on an empty
  tree.

### D9. Cost: measured, not gated

A reload costs one full build, a walk of the old tree for the seeds, and the declaration comparison,
which is cached per declaration for the call. The performance harness gains a same-program `reload`
step on the `rows` program at 1,000 and 10,000 rows, and the `hot-reload` to `hot-reload.v2` reload
of the `Page` root, reported beside `renderOnce` and `startSession`, with no threshold. The guarded bundle's size
is measured before and after and recorded in *As built*; the estimate is 4 to 7 KB gzipped.

### D10. A difference from Rust is Rust's first

The port may find a behavior of Rust's reload that the archived design or `reactive-runtime` does
not say, or that looks wrong. Such a finding is written here under *As built*, and it is fixed in
Rust first (code, goldens, requirement) on the same pull request, then matched in TypeScript, never
kept as a TypeScript-only divergence. A divergence the runner's expected-differences list may hold
must be one `docs/nx-ir-format.md` documents, as stage 2 requires; none is expected.

### D11. A union case held where no type names its union is data, in both runtimes

The one change to the rule. Rust's runtime keeps a constant union case as `Value::Case { union,
case }` (`crates/nx-ir-runtime/src/value.rs:146-149`), and `Compare::value` sends it to
`self.name(new, &case.union)` (`reload.rs:500`), which fails when the union's declaration changed.
The TypeScript runtime keeps a case as its bare string (`runtime/typescript/src/host.ts:42-48`;
`typescript-ir-runtime`, "normalizes property union values as constant cases"), so its value check
cannot see a case where no declared type says the string is one.

Where a declared type names the union (a state field `mode: Mode`, a record field reached from one),
`Compare.state` already compares the union's declaration, so a changed union resets the instance in
both runtimes. The two differ only for a case held where no type names its union: an `object` field,
a sequence of `object`, an open record. There, Rust resets the instance and TypeScript would keep it.

*Decision (recommended, open question 5):* Rust's `Compare::value` treats a case as it treats a
string, so a case held where no type names its union is data in both runtimes. Its kept value is
then normalized against the new field's type as any value is, so a case whose new type refuses it
still resets the instance. `reactive-runtime`'s value-check sentence changes from "every record and
union case the value holds" to "every record the value holds" (MODIFIED in this change). A new root
in the `hot-reload` pair, `Cases`, pins it, with one component for each way the held case can meet the edit, since
Rust still holds a `Value::Case` where TypeScript holds a string and the two take different paths
after the check (placement, kept-result comparison, the identity signature): the union gains a case;
the held case is removed from its union; the union is removed; a case held in a sequence of
`object`; a case held in an open record. Each is kept in both runtimes, and its later flushes show
both runtimes render and compare it alike. No existing golden is expected to change, since no script holds a case under
`object`; the regeneration on this pull request shows it.

*The other way:* give the TypeScript check the declared type at each position, so it treats a string
as a case where a type names a union. It cannot help under `object`, where no type names one, so the
runtimes would still differ there.

## As built

- **The call.** `Session.reload` (`session.ts`) runs D3's steps in order: `#reloadStates` runs the
  update on a fork through `#updated` and always puts back the tables (`undoTo`), the caches and the
  meter counts, falling back to `now` on an `NxIrRuntimeError`; `#rebuild` builds into a new
  `Journaled` under a new `Engine` through `#run` and `#write`, which take the program and the tables
  (and `#write` the engine) as parameters with the session's own as the defaults; `#swap` moves
  every part named by `Swapped`, Rust's struct of the same name. The `Build` sits in
  `engine.reload` only inside the build's work, taken in a `finally`.
- **The dump** gains `program` (the entry identity), `report`, `named` (the meter lines named before
  a program swap) and, for a reload's slot, the replaced session's points, tables, caches, inputs,
  epoch, inbound sequence and report. Objects of the programs are numbered per session, the current
  program first and a reload slot's after, again whenever that list changes: numbering in the order
  programs were first seen made a session and its copy name one object differently after an undone
  reload.
- **The runner's bookkeeping** after an undone reload goes back to the state settled before the
  reload, not to the dump after the undo: the put-back session may hold pending inputs, so its own
  settled state, which a later failed or undone flush returns to, is the one before the reload. The
  stress replay found this (one script of 444).
- **One more corpus root, `Layers`**, in both programs of the `hot-reload` pair, with a Rust test
  (`a_changed_child_under_a_changed_parent_is_changed`) and its TypeScript port: under a parent whose
  declaration changed, a child whose own changed too is in `changed`, and an unchanged one in
  `below`. D8 asked for it and no script pinned it. 21 `hot-reload` scripts now reload.
- **The stack tests.** This runtime has no stack budget, so Rust's two stack tests are ported as
  sweeps: the reload runs on copies with from 0 to 3,000 frames of a small recursion left on the
  engine's stack, and each either gives the report a reload with stack to spare gives or fails and
  changes nothing, naming the `engine` limit inside the evaluation or as the engine's own
  `RangeError` past it. Neither ever starts an instance over. Where on the stack the reload runs out
  depends on the JIT, so the tests do not require a failure inside the comparison itself. Component
  state is bounded at 256 levels of nesting (`maxValueNesting`), so a kept value cannot be too deep
  for the comparison on a stack with room for the rest of the reload.
- **Not ported:** "a limit reached normalizing a child's values fails the reload" has no corpus
  program whose normalization spends fuel the build does not; `Build.stateOf` rethrows every error
  but a type's refusal, as Rust's does, and the limit sweeps of the stress replay cover limits in
  reloads.
- **Cost** (this container, Node 22, `bench/run.mjs`, reported only): a same-program reload of the
  `rows` page is 27 ms at 1,000 rows (its first build 20 ms) and 307 ms at 10,000; the `hot-reload`
  `Page` reload to `.v2` and back, 124 µs. `bench/compare.mjs` against `bbba4eb` (5 rounds): no step
  named slower; selecting a row is faster (0.92x); the first build is 1.03x on the byte path and
  1.06x on a sink, each with rounds from 0.88x/0.92x to 1.06x/1.07x and cold times at 1.00x and
  0.95x. The session's code on those paths changed only in `engine.seeded`, now a method that reads
  an empty slot, so these are taken as noise.
- **Bundle size** of the guarded `session` entry: 162,917 to 173,257 bytes, 52,475 to 55,624 gzipped
  (+3.1 KB, under the 4 to 7 KB estimate); the metered entry 58,166 to 61,098 gzipped.
- **No divergence from Rust** was found by the scripts, the stress replay or the ported tests, so
  nothing went to the runner's expected-differences list (D10).

## Risks / Trade-offs

- **Two copies of a subtle rule.** The comparison and the value check are the parts a byte test
  covers least, since a wrong "same" only shows when a script edits that kind of declaration. The
  21 scripts cover the cases the archived design lists; the stress run covers same-program reloads.
  A new kind of edit needs a Rust script, which then binds both runtimes.
- **Memory with `keepUndo`.** After a reload the old program, engine and tree stay until the next
  successful flush, reset or reload, as in Rust. Byte-path only; the previewer on `DomSink` cannot
  set `keepUndo`.
- **The previewer loses the preview's DOM state on every edit** (D7).

## Open Questions

1. **Reload on a broken sink session?** *Recommendation:* allow it and mend the session, as `reset`
   does (D7). The alternative, refusing it until a `reset`, makes a previewer whose sink threw on a
   bad edit call two methods to recover with the next edit.
2. **Keep the DOM across a reload?** A same-epoch reload that keeps node ids would let `DomSink`
   keep the preview's scroll, focus and transitions. It needs Rust's open question 1 answered for
   both runtimes (a stream section that frees types and templates, and a diff of the new build
   against the old tree). *Recommendation:* not in this change; decide in stage 4 once the previewer
   shows whether the rebuilt preview is a problem.
3. **A function type's result in the comparison.** Rust's runtime type keeps no result, so a state
   field retyped from `(x: int) => int` to `(x: int) => string` counts as unchanged. A function
   value always fails the value check, so only an optional, empty field could keep across such an
   edit. *Recommendation:* leave it in both runtimes; note it in `specs/future.md`.
4. **New root arguments with a reload.** The previewer passes the conversation state as root
   arguments; an edit that changes the root's parameters fails the reload, and the previewer starts
   a new session. *Recommendation:* leave it to stage 4, and if it is needed add it to both runtimes
   in one change (Rust's open question 5).
5. **A union case under `object` (D11).** *Recommendation:* make it data in Rust too, as D11 says,
   on this pull request. The alternative leaves the two runtimes different for a case held under
   `object`, which the conformance runner would then have to list as an expected difference.
