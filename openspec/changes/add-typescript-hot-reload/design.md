## Context

What exists:

- **Rust.** `Session::reload(program, ReloadOptions { reset_all })` (`crates/nx-ir-runtime/src/session/mod.rs:1103`)
  and its rule in `session/reload.rs`: `Compare` (declarations by structure across two programs),
  `names_program` and `Compare::value` (the value check before normalization), `Build` (the seeds by
  reload path, the ordinals of the new build, the report) and `Engine::reload_state` (the state one
  new instance starts with). The rule and its reasons are in the archived
  `openspec/changes/archive/2026-12-07-add-hot-reload/design.md` (decisions 2 to 8a and the
  deviations); `reactive-runtime` holds its requirements ("A session reloads a new program and writes
  a reset batch" through "A failed reload changes nothing", and the reload half of "A session undoes
  its last flush").
- **The corpus.** `specs/value-stream/runtime/hot-reload/` holds 19 scripts over the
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

- Any change to the rule. Where the port finds a Rust behavior that looks wrong, it is raised and
  fixed in Rust first, with its goldens, not worked around in TypeScript (D10).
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
- **Options** other than `resetAll` are refused with `nx-ir-options`, as `startSession` refuses an
  option it does not have; `resetAll` must be a boolean when given.
- **Assignability.** A byte-path session stays assignable to `sdk-wasm`'s `NxSession` without
  `reload` and `itemFailures`, as stage 2 requires, since the two `reload`s take different program
  types; the `type-tests/` gain a check that the result and option types are assignable both ways
  with `sdk-wasm`'s.
- **No `reloadReport` member.** Rust has `reload_report()`, `sdk-wasm` has none: the report comes
  with the result. The session keeps it as Rust does, for an undone reload to put back, and the
  metered dump shows it.

### D2. The port is `reload.rs` file for file

A new `session/reload.ts` holds `Compare`, `namesProgram`, `Build`, `refusedByType` and the report's
assembly, with Rust's names in camelCase, so a reviewer reads the two side by side. `session.ts`
gains `reload`, and the `Undo` union a reload variant. `engine.ts` gains the reload build's slot
(`engine.reload: Build | undefined`, as Rust's `engine.reload`), and `engine.seeded` becomes the call
that asks the build for a new instance's state (D5).

### D3. The call runs in Rust's order, and touches nothing of the session before the swap

1. `#open(true)`: a broken session may reload (D7). `callEntry()`, the planted-fault point.
2. **The seeds.** With `resetAll`, none. Otherwise, when inputs are pending, bring the tree up to
   date under the *old* engine on a fork of `now`: `update(engine)` inside `#run`, with the table
   mark, the engine's caches (`noteCaches`) and the meter counts (`saveCounts`) taken before and
   always put back after, whether it succeeds or not, so nothing of it stays. When the update fails
   with an `NxIrRuntimeError`, the seeds come from `now` as it stands (the old program may hold the
   fault the edit fixes); any other error (a planted fault) is rethrown after the restore. The seeds
   are `reloadStates(live, moduleOf)` of that tree.
3. **The build**, as the constructor's first build: a new `Live`, a new `Journaled`, a new `Engine`
   for the new program with the session's limits, `attach` and `attachPlace`, tracking and keeping
   on; `engine.reload` set to a `Build` of the seeds (none with `resetAll`), and `buildRoot` with the
   held root arguments in the held root environment. The arguments and environment are checked and
   measured as `startSession` checks them.
4. **The batch**: `#write(live, ops, true, epoch + 1)` on the byte path, with `maxBatchCells`; the
   journal of the new tables is cleared, not settled, as after a start.
5. **The swap**, moves only: with `keepUndo`, the old program, engine, `now`, `flushed`, tables,
   inputs, item failures, epoch, inbound sequence and report go into `Undo { kind: "reload", ... }`;
   without it they are dropped. The new ones go in with `flushed` the new `now`, no inputs, no item
   failures, `epoch + 1`, inbound `0`, the new report, `#broken` cleared.
6. **The sink**: `#deliver` replays the ops as a reset frame (D7).

Steps 1 to 4 write only to the fork, to the new tables and to the new engine, and step 2 restores
what it touched, so a failure or a planted fault before step 5 leaves the session as it was. Fuel:
`fuelSpent` is the build's fuel, as Rust's reload step reports it; step 2's update is its own call,
with its own fuel, and its counts are dropped with it.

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
tables.

### D5. One new instance's state, as `Engine::reload_state` gives it

`place.ts` asks `engine.seeded(id, slot, initial)` after the state's defaults run (they run for every
field, as today). Outside a reload it returns `initial`. In one, it:

1. finds the instance's reload path: the enclosing instance's `Placed` entry and the keys between,
   from `enclosingInstance` on the new tree, and the next ordinal there (`Ordinals.step`);
2. takes the seed at that path, marking it taken;
3. when its component still exists in the old program, compares the two state declarations
   (`Compare.state`: the same names, each with the same type, in any order) and runs the value check
   on each kept value (`Compare.value`: no function, handler, fragment, markup or component
   descriptor; every record and case declared the same in both programs);
4. normalizes each kept value against the new field's type, as a prop is at a component's boundary,
   in the instance's evaluation context, with the path `<Name> state.<field>`. A refusal by type
   (`refusedByType`: no limit and a code starting `nx-ir-boundary-`, or `nx-ir-function-value`) makes
   the instance start over; any other error fails the reload;
5. records `changed` or `below` as Rust does (an instance that held state, matched, starting over by
   itself, or only for an instance above), and its `Placed` entry with its reset flag;
6. returns the kept values in the new declaration's order, or `initial`.

`unmatched` is assembled at the end from the untaken seeds of components with state, in the old
tree's order. Entries are written with `writtenReloadPath`, qualified where two linked modules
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
  reload, the counts not yet taken are named under the old engine and kept as lines; the next
  `takeMeterReport` gives those lines first and the current program's after, each in its own order,
  not merged, as Rust's does (deviation 3). A reload adds one flush entry with its ops and cells.

### D7. Sinks: a reload is a reset frame, and it mends a broken session

A reload replays to the sink as a reset: `begin` with `epoch + 1`, sequence `0` and the reset flag,
every type and template before its first use, then the ops. Every sink already handles that frame:
`DomSink` disposes its factory views and builds the container again from it, as for `reset`. A
reload that fails writes nothing to the sink. A sink that throws during the replay breaks the
session, as during any call; the session is then the new one, and a `reset` mends it.

A reload is allowed on a broken session and mends it, as `reset` does: the session's state is whole
(a sink throws only after the call has committed), and the reload writes the whole output in a new
epoch. `keepUndo` stays refused with a sink, so a sink session cannot undo a reload.
`mountSession` needs no new member: the host calls `reload` on the mount's session, and a dispatch a
factory makes during the reload's replay is flushed after the call returns, as for a reset.

What a sink's host loses on a reload is its node identity: `DomSink` rebuilds the container, so
focus, selection and scroll inside the previewed page start over. In the previewer the person types
in the editor, not in the preview, so focus is not lost; the preview's scroll is. Keeping the DOM is
open question 2.

### D8. Conformance and stress

- **Scripts.** `cut` becomes empty: every script runs to its end. A `reload` step loads the named
  corpus program with `loadProgram` and `link`, calls `reload` with `resetAll` when the step asks,
  applies the batch to a fresh mirror, and compares the batch bytes, fuel, live nodes and items, the
  meter report and the report with the expected entry. After a failed reload the runner checks the
  dump equals the dump before the step. A `dispatch` step with `"epoch": "before"` encodes against
  the epoch before the last reload. The 19 `hot-reload` scripts, `main.nx--Labeled.undo-reload`
  among them, are the reload's conformance.
- **The sink runs.** `session-api.test.mjs` runs every script on a recording sink and compares its
  calls with the decoded batches; `cutSteps` keeps only `undoFlush`, so reload steps run there too.
- **Stress.** `build.yml` and `thorough.yml` drop `NX_SESSION_STRESS_NO_RELOAD`: the emitted runs
  keep their same-program reloads, their reloads with inputs pending and their undone reloads, and
  the TypeScript replay compares them as every other step. The TypeScript replay's own
  `NX_SESSION_STRESS_NO_RELOAD` note goes.
- **Package tests** (`session-api.test.mjs`), each against the dump: a planted fault at the call's
  entry, during step 2's update, and after the 1st, 10th and last table write of the build leaves
  the session as it was, and a later flush matches the script's next batch; a failed reload (a root
  the new program lacks, a division in the new root, `maxBatchCells`) keeps the pending inputs and
  the undo slot; an undone reload then a dispatch of an old token runs; a reload of a broken sink
  session mends it; options are checked.
- **The DOM paths.** The DOM-equivalence test (`packages/web/test/session.test.ts:98`) runs reload
  steps (still no realized item or undo):
  after a reload the `DomSink`'s container equals a `DomApplier`'s fed the reload batch on an empty
  tree.

### D9. Cost: measured, not gated

A reload costs one full build, a walk of the old tree for the seeds, and the declaration comparison,
which is cached per declaration for the call. The performance harness gains a `reload` step on the
`rows` program at 1,000 and 10,000 rows (same program, label edit) and on the `hot-reload` `Page`
root, reported beside `renderOnce` and `startSession`, with no threshold. The guarded bundle's size
is measured before and after and recorded in *As built*; the estimate is 4 to 7 KB gzipped.

### D10. A difference from Rust is Rust's first

The port may find a behavior of Rust's reload that the archived design or `reactive-runtime` does
not say, or that looks wrong. Such a finding is written here under *As built*, and it is fixed in
Rust first (code, goldens, requirement) on the same pull request, then matched in TypeScript, never
kept as a TypeScript-only divergence. A divergence the runner's expected-differences list may hold
must be one `docs/nx-ir-format.md` documents, as stage 2 requires; none is expected.

## Risks / Trade-offs

- **Two copies of a subtle rule.** The comparison and the value check are the parts a byte test
  covers least, since a wrong "same" only shows when a script edits that kind of declaration. The
  19 scripts cover the cases the archived design lists; the stress run covers same-program reloads.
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
