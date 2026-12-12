## Why

The enhanced ReachMe previewer needs hot reload on the TypeScript session: a person steps through a
survey, edits a question's text, and sees the edit with the answers kept. Stage 2
(`add-typescript-session`, archived 2026-12-11) ported the live session to `@nx-lang/ir-runtime/session`
with everything but `reload`: its conformance stops each session script at its first `reload` step,
and the Rust stress runs it replays are written with their reloads left out. Rust has had
`Session::reload` since `add-hot-reload` (archived 2026-12-07), with a per-component rule modeled on
React Fast Refresh and 19 corpus scripts with reload steps that pin its batches and reports.

This change is stage 3 of the plan: `reload` on the TypeScript session, byte for byte the Rust
session's, with one change to the rule in both runtimes that the port cannot avoid. It is a spec
for review; no code is written until the owner accepts it.

## What Changes

- **`NxSession.reload(program, options?)`** on the `session` and `session/metered` entries. It swaps a
  new prepared program into a live session and returns `{ batch, report }`: a reset batch in the
  next epoch (or, with a sink, what the sink's `end` gave) and the report of the component instances
  that started over. `options.resetAll` starts every instance over. The rule is Rust's, ported, not
  redesigned: the tree is first brought up to date under the old program on a copy, each instance is
  matched by its reload path, keeps its whole state when its state declaration is unchanged by
  structure across the two programs and every kept value passes the value check, and otherwise
  starts over with every instance below it. Realized items are released, as by `reset`.
- **One change to the rule, in Rust too:** a constant union case held where no declared type names
  its union (an `object` state field, an open record) is checked as data, as a string is. The
  TypeScript runtime holds a case as its bare string and cannot tell it from one there; where a
  declared type names the union, the state declaration's comparison still covers it in both
  runtimes. A new corpus root, `Cases`, with one component for each way a held case can meet the edit, pins it, and `reactive-runtime`'s value-check sentence changes. The
  report's `unmatched` is reworded to say what Rust does: old instances whose component declares
  state in the old program.
- **Types with `sdk-wasm`'s names:** `NxReloadOptions`, `NxReloadEntry`, `NxReloadReport` and
  `NxSessionReloaded`, so a host moves between the two runtimes with the program argument as the
  only difference (a prepared program here, an `NxProgramArtifact` there).
- **A failed reload changes nothing**, its pending inputs, undo slot, epoch and report included, and
  discards no input. A planted fault at the call's entry or after any table write of the reload
  leaves the session as it was.
- **`undoFlush` takes back a reload** in a session started with `keepUndo`: the old program, engine,
  tree, tables, pending inputs, epoch and report come back whole, and the inputs taken since the
  reload are discarded.
- **Sinks.** A reload replays to a sink as a reset frame. It is allowed on a session a throwing sink
  broke, and mends it, as `reset` does. `DomSink` rebuilds the container from the reload's frame, and
  `mountSession` queues a dispatch made during a reload's replay as it does for a reset.
- **The meter.** Counts not yet taken are named under the program they were counted under before
  the program changes, and the next `takeMeterReport` gives them first, as Rust's does. A reload adds
  one flush entry.
- **Conformance.** Every session script runs to its end, the 21 `hot-reload` scripts with reload
  steps included, with
  the report and the state after a failed reload compared. The Rust stress runs CI and the nightly
  write for the TypeScript replay keep their reloads and undone reloads
  (`NX_SESSION_STRESS_NO_RELOAD` is dropped from both workflows). The DOM-equivalence test runs the
  reload steps too.
- **Docs:** the runtime's README (reload, the report, sinks), `@nx-lang/web`'s README (a reload on a
  mounted session) and the website's sessions page (both runtimes reload).

Not in this change: moving the previewer onto the session (stage 4, `move-previewer-to-session`); a
same-epoch reload that keeps node ids, and so keeps a sink's DOM (Rust's open question 1, still open
for both runtimes); new root arguments with a reload (Rust's open question 5); keeping realized items
across a reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `typescript-ir-runtime`: the live session gains `reload`; the commit, the sink and the undo cover a
  reload; the session conformance and the differential stress run reload steps; a new requirement
  for the reload itself, bound to `reactive-runtime`'s reload requirements.
- `reactive-runtime`: the value check treats a union case as data where no type names its union,
  and `unmatched` names old instances whose component declares state in the old program.
- `dom-applier`: `DomSink` applies a reload's frame as a reset's, and the two DOM paths agree across
  reload steps.

## Impact

- **Package:** `@nx-lang/ir-runtime` (`session/reload.ts` new; `session.ts`, `engine.ts`, `place.ts`,
  `meter.ts`, `index.ts`, `metered.ts`); the guarded `session` bundle grows by an estimated 4 to 7 KB
  gzipped, measured in the tasks.
- **`@nx-lang/web`:** `session/mount.ts` and `session/dom-sink.ts` (comments and a test; the reset
  path already handles the frame).
- **Tests:** `runtime/typescript/test/session-runner.mjs` (no cut), `session-api.test.mjs`,
  `session-stress.test.mjs`, `type-tests/`; `packages/web` DOM-equivalence test.
- **CI:** `.github/workflows/build.yml` and `thorough.yml` drop `NX_SESSION_STRESS_NO_RELOAD`.
- **Rust:** `crates/nx-ir-runtime/src/session/reload.rs` (`Compare::value` takes a case as a string)
  and the new roots `Cases` and `Layers` in the `hot-reload`/`hot-reload.v2` corpus pair with its scripts and goldens; the
  goldens are regenerated and every changed file reviewed (only the new roots' are expected). Any
  other TypeScript difference is fixed in TypeScript, unless it shows a Rust bug, which is then fixed
  in Rust with its goldens.
- **Docs:** `runtime/typescript/README.md`, `packages/web/README.md`,
  `sites/website/src/content/docs/reference/concepts/sessions.md`.
