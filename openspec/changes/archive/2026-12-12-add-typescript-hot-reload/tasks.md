## 0. Rust first: a union case under `object` is data (D11)

- [x] 0.1 `crates/nx-ir-runtime/src/session/reload.rs`: `Compare::value` takes a `Value::Case` as it
      takes a string; the comment says why. A unit test in `reloading.rs`.
- [x] 0.2 New roots in `specs/ir-conformance/hot-reload` and `hot-reload.v2` (D11): an `object` state
      field holding a case whose union `.v2` gains a case in, loses the held case from, or removes;
      a case in a sequence of `object`; a case in an open record. Each script reloads, then
      dispatches and flushes so later batches use the kept case; regenerate with
      `NX_UPDATE_CORPUS=1` and review every changed file (only the new roots' expected).

## 1. The reload rule (`session/reload.ts`)

- [x] 1.1 Port `Compare` from `crates/nx-ir-runtime/src/session/reload.rs` over prepared declarations
      (D4): `types`, `references`, `bases`, `fields`, `declared`, `extensions` with the derived
      lists of every linked module, `state`, `named`, `name`, `value`, and `ask`'s forgetting. Unit
      tests on pairs of prepared programs: a primitive retyped, a seq's occurrence changed, a
      function type's parameters changed, a constraint's bounds changed, a record gaining a field,
      a union case renamed, an abstract record's derived record changing in another module, a cycle
      of records, an alias whose target changes, fields reordered (same) and a renamed field (not).
- [x] 1.2 Port `refusedByType` (D5): the codes and the limit test exactly as Rust's, not
      `evaluate.ts`'s wider predicate. `namesProgram` is not ported (D2). Unit tests of the value
      check for a function, a handler, a fragment, a `$content` record, a component descriptor, an
      undeclared element held in `object`, and a union case held in `object` (kept, D11).
- [x] 1.3 Port `Build` and the report (D5): seeds by reload path, `Placed` with the reset flag, the
      root's ordinals, `changed`, `below`, `unmatched` (state declared in the old program) in the old
      tree's order, entries written with `writtenReloadPath` and qualified as Rust's
      `declared_twice` decides. The comparison, value check and normalization run under a reset
      ancestor too (D5).

## 2. The session call (`session.ts`, `engine.ts`, `place.ts`)

- [x] 2.1 `engine.reload` and `engine.seeded(id, initial)` (D5), with the normalization in the
      instance's evaluation context and its path `<Name> state.<field>`; `place.ts:1444` is unchanged
      (the build reads the instance's slot from the live tree itself). The slot is taken in a `finally` around the build (D2).
- [x] 2.2 `#run` and `#write` take the program, tables and engine as parameters, the session's own
      by default (D2).
- [x] 2.3 `Session.reload` in D3's order: `#open(true)`, `callEntry`, `#fuel` saved, the update on a
      fork under the old engine through `#updated` with tables, caches and meter counts always
      restored, the fallback to `now` on a runtime error, the build into new tables and a new engine
      (no `Build` with `resetAll`), `#write` as a reset in the next epoch, then the swap, then
      `#deliver`. The arguments and environment are checked by the new program and not measured
      again. Options read as `sdk-wasm` reads them (D1).
- [x] 2.4 `Undo` as a union (D6); `undoFlush` on a reload swaps everything back and leaves no slot;
      the report kept and put back; `dispose` drops a reload's slot.
- [x] 2.4a The broken session (D7): `#open(true)` for `reload`; the `nx-session-sink` messages say
      "Call reset() or reload()".
- [x] 2.5 The meter across a program swap (D6): named lines kept before each program change and the
      naming engine's counts cleared, given first by `takeMeterReport`; one flush entry for a reload;
      `fuelSpent` the build's fuel, unchanged by a failed reload.
- [x] 2.6 Export `NxReloadOptions`, `NxReloadEntry`, `NxReloadReport` and `NxSessionReloaded` from
      `session/index.ts` and `session/metered.ts`. The metered internals (D6): `#opaque` covers every
      program held; the dump gains the program's entry identity, the report, the named meter lines
      and a reload's undo slot; `Copy` copies the report, the named lines and a reload slot's engine
      (`copyCaches`).
- [x] 2.7 `type-tests/`: the result and option types are assignable both ways with `sdk-wasm`'s, and a
      byte-path session stays assignable to `sdk-wasm`'s `NxSession` without `reload` and
      `itemFailures`.

## 3. Conformance, stress and tests

- [x] 3.1 `test/session-runner.mjs`: `cut` empty; a `reload` step (program, `resetAll`), the fresh
      mirror, the report compared, `"epoch": "before"` dispatches, and the bookkeeping of D8
      (`settled`, `undoable` and `lastWrote` after a reload; the dump and `fuelSpent` after a failed
      one; an undone reload compared with the step's `before`, no empty-journal assertion). All 21
      `hot-reload` scripts with reload steps (and the new roots') pass whole, and every other script
      still does.
- [x] 3.2 `test/session-api.test.mjs`: `cutSteps` keeps only `undoFlush`, and the recording-sink run
      replaces its mirror at a reload's frame; port `session/reloading.rs` and the reload cases of
      `session/undo.rs` test for test, as D8 lists them (fault sweeps over every 3rd write of the
      update and the build for both `keepUndo` values; failed reloads for a missing root, a
      division, a refused argument, `maxFuel`, `maxLiveNodes`, `maxBatchCells`; the deep-chain
      stack overflow naming the `engine` limit; a changed child under a changed parent; a limit in a
      child's normalization; no seeding after a reload; an undone reload then an old token's
      dispatch; a broken sink mended; options read as `sdk-wasm` reads them; a disposed session).
      As built: every case but "a limit in a child's normalization" is ported; that one has no
      corpus program to drive it (design, *As built*).
- [x] 3.3 `test/session-stress.test.mjs`: replay scripts with reload steps; remove the
      `NX_SESSION_STRESS_NO_RELOAD` note. `.github/workflows/build.yml` and `thorough.yml`: drop
      `NX_SESSION_STRESS_NO_RELOAD` from the steps, the comments, the local repro command and the
      failure summary's repro (`thorough.yml:26-34,165,241`). The Rust variable stays for local use;
      its comment in `tests/session_stress.rs:39` says it is no longer set in CI. Run the emit and
      replay locally over the CI seeds and over 200 more.
- [x] 3.4 `packages/web/test/session.test.ts`: the DOM-equivalence run takes reload steps (cut only
      realized items and undo); a test of a reload on `mountSession` with a factory view (D7).
- [x] 3.4a `packages/web/src/session/mount.ts:62-65` and `:133`: the comments say "a flush, reset or
      reload".
- [x] 3.5 Any behavior of Rust's reload the port finds unspecified or wrong: fix in Rust first, with
      its goldens and requirement, on this pull request (D10), and record it under *As built*.

## 4. Cost and size

- [x] 4.1 The harness's same-program `reload` on `rows` at 1,000 and 10,000 rows and the
      `hot-reload` to `hot-reload.v2` reload of `Page` (D9), reported only; record the numbers under
      *As built*.
- [x] 4.2 Measure the guarded `session` bundle gzipped before and after, and record it.
- [x] 4.3 `bench/compare.mjs` against the merge base: no flush, start or dispatch step slower by more
      than 3% without a stated reason.

## 5. Documents

- [x] 5.1 `runtime/typescript/README.md`: `reload` and its options, the report, a failed reload, undo
      of a reload, a reload on a sink and on a broken session, the "no `reload` yet" sentences
      removed (`README.md:413,1093`; the assignability sentence at `:404` stays), the file table (`reload.ts`), and keying repeated stateful
      components so their state follows them across inserts (D7).
- [x] 5.2 `packages/web/README.md`: reloading a mounted session, that the container is rebuilt, and
      the keying advice.
- [x] 5.3 `sites/website/src/content/docs/reference/concepts/sessions.md`: both runtimes reload, with
      the same rule and the same report; the union-case rule (D11); the keying advice.
- [x] 5.3a `docs/nx-ir-format.md` (`:2076`, `:2097-2106`: the TypeScript session reloads, and a broken
      session takes `reset` or `reload`), `specs/value-stream/README.md:260,270` (no runtime cuts
      reload steps), and the stage-3 entry of `specs/future.md:1100-1110` removed.
- [x] 5.4 `specs/future.md`: a function type's result is not compared on reload (open question 3),
      and new root arguments with a reload for both runtimes (open question 4), as the owner decides.
