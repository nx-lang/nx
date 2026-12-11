## 1. The reload rule (`session/reload.ts`)

- [ ] 1.1 Port `Compare` from `crates/nx-ir-runtime/src/session/reload.rs` over prepared declarations
      (D4): `types`, `references`, `bases`, `fields`, `declared`, `extensions` with the derived
      lists of every linked module, `state`, `named`, `name`, `value`, and `ask`'s forgetting. Unit
      tests on pairs of prepared programs: a primitive retyped, a seq's occurrence changed, a
      function type's parameters changed, a constraint's bounds changed, a record gaining a field,
      a union case renamed, an abstract record's derived record changing in another module, a cycle
      of records, an alias whose target changes, fields reordered (same) and a renamed field (not).
- [ ] 1.2 Port `namesProgram` and `refusedByType` (D5): the codes and the limit test exactly as
      Rust's, not `evaluate.ts`'s wider predicate. Unit tests for a function, a handler, a fragment,
      a `$content` record, a component descriptor and an undeclared element held in `object`.
- [ ] 1.3 Port `Build` and the report (D5): seeds by reload path, `Placed` with the reset flag, the
      root's ordinals, `changed`, `below`, `unmatched` in the old tree's order, entries written with
      `writtenReloadPath` and qualified as Rust's `declared_twice` decides.

## 2. The session call (`session.ts`, `engine.ts`, `place.ts`)

- [ ] 2.1 `engine.reload` and `engine.seeded(id, slot, initial)` (D5), with the normalization in the
      instance's evaluation context and its path `<Name> state.<field>`; `place.ts:1444` passes the
      slot.
- [ ] 2.2 `Session.reload` in D3's order: `#open(true)`, `callEntry`, the update on a fork under the
      old engine with tables, caches and meter counts always restored, the fallback to `now` on a
      runtime error, the build into new tables and a new engine, `#write` as a reset in the next
      epoch, then the swap, then `#deliver`. The options check (D1).
- [ ] 2.3 Check the arguments and environment against the new program as the constructor does;
      confirm against Rust's `reload` whether the input is measured for `maxInputSize`, and match it.
- [ ] 2.4 `Undo` as a union (D6); `undoFlush` on a reload swaps everything back and leaves no slot;
      the report kept and put back; `dispose` drops a reload's slot.
- [ ] 2.5 The meter across a program swap (D6): named lines kept before each program change, given
      first by `takeMeterReport`; one flush entry for a reload; `fuelSpent` the build's fuel.
- [ ] 2.6 Export `NxReloadOptions`, `NxReloadEntry`, `NxReloadReport` and `NxSessionReloaded` from
      `session/index.ts` and `session/metered.ts`; the metered dump shows the report and a reload's
      undo slot.
- [ ] 2.7 `type-tests/`: the result and option types are assignable both ways with `sdk-wasm`'s, and a
      byte-path session stays assignable to `sdk-wasm`'s `NxSession` without `reload` and
      `itemFailures`.

## 3. Conformance, stress and tests

- [ ] 3.1 `test/session-runner.mjs`: `cut` empty; a `reload` step (program, `resetAll`), the fresh
      mirror, the report compared, `"epoch": "before"` dispatches, and the dump check after a failed
      reload. All 19 `hot-reload` scripts pass whole, and every other script still does.
- [ ] 3.2 `test/session-api.test.mjs`: `cutSteps` keeps only `undoFlush`, so the recording-sink run
      covers reload steps; the package tests of D8 (planted faults at entry, in the update, after the
      1st, 10th and last write; failed reloads keep inputs and the slot; an undone reload then an old
      token's dispatch; a broken sink mended by a reload; options refused; a disposed session).
- [ ] 3.3 `test/session-stress.test.mjs`: replay scripts with reload steps; remove the
      `NX_SESSION_STRESS_NO_RELOAD` note. `.github/workflows/build.yml` and `thorough.yml`: drop
      `NX_SESSION_STRESS_NO_RELOAD` and update their comments. Run the emit and replay locally over
      the CI seeds and over 200 more.
- [ ] 3.4 `packages/web/test/session.test.ts`: the DOM-equivalence run takes reload steps (cut only
      realized items and undo); a test of a reload on `mountSession` with a factory view (D7).
- [ ] 3.5 Any behavior of Rust's reload the port finds unspecified or wrong: fix in Rust first, with
      its goldens and requirement, on this pull request (D10), and record it under *As built*.

## 4. Cost and size

- [ ] 4.1 The harness's `reload` steps on `rows` at 1,000 and 10,000 rows and on the `hot-reload`
      `Page` root (D9), reported only; record the numbers under *As built*.
- [ ] 4.2 Measure the guarded `session` bundle gzipped before and after, and record it.
- [ ] 4.3 `bench/compare.mjs` against the merge base: no flush, start or dispatch step slower by more
      than 3% without a stated reason.

## 5. Documents

- [ ] 5.1 `runtime/typescript/README.md`: `reload` and its options, the report, a failed reload, undo
      of a reload, a reload on a sink and on a broken session, the "no `reload` yet" sentences
      removed, the file table (`reload.ts`).
- [ ] 5.2 `packages/web/README.md`: reloading a mounted session, and that the container is rebuilt.
- [ ] 5.3 `sites/website/src/content/docs/reference/concepts/sessions.md`: both runtimes reload, with
      the same rule and the same report.
- [ ] 5.4 `specs/future.md`: a function type's result is not compared on reload (open question 3),
      and new root arguments with a reload for both runtimes (open question 4), as the owner decides.
