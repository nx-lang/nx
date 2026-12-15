## 0. Owner's answers

- [ ] 0.1 Get the owner's answers to the open questions (at least 1, 2, 4 and 7) and write them into
      `design.md`.

## 1. Spike (design D13, part 0)

- [x] 1.1 On a draft branch, split the script time of create, replace, append, update and swap in
      Chromium by phase (handler and functions, engine build, op log, `DomSink` replay, the rest),
      on the readable bundle, with a CPU profile.
- [x] 1.2 Hand-write the compiled module for `app.nx` (`make`, `updated`, `swapped`, `without`, the
      six handlers, the row's hole bodies), with a minimal handler hook. Check the `rows` session
      scripts and the jfb page give the same batches. *(The jfb page and its scripts: identical. The
      `rows` session scripts pass through the spike bundles, but the module covers `app.nx` only.)*
- [ ] 1.3 Price level 4: a hand-written builder for the row template, inline and `RowView`.
      *(Inline only; it adds 0.16 ms on the Mac, so `RowView` was not written.)*
- [x] 1.4 Price direct DOM: the same builder writing DOM nodes, measured only.
- [x] 1.5 Price the fuel hooks with site constants (design D5) and weigh the bundle by module
      (esbuild metafile, design D9).
- [ ] 1.6 Run `steps.mjs` in the container and one jfb run on the owner's Mac. *(Container half done;
      the Mac command is in* As built.*)*
- [x] 1.7 Write the report into *As built*: each phase in ms, each variant's ratios, the projected
      gates. Put go or no-go to the owner (design D13). Stop until the owner answers.

## 2. Generator and loading (part 1)

- [ ] 2.1 `@nx-lang/ir-runtime/compiled`: the helper module, with its version.
- [ ] 2.2 `src/compile/`: the generator over the reader and derivation, for every `Body` kind and
      every node kind, with per-body fallback and the coverage record.
- [ ] 2.3 Compiled functions, and the evaluator's call path looking a compiled function up.
- [ ] 2.4 The `compiled` and `requireCompiled` options on `startSession`, `renderOnce` and `reload`;
      the image hash and version check, failing with `nx-ir-compiled`.
- [ ] 2.5 The `nx-ir-compile` command.
- [ ] 2.6 The fuel hooks at the evaluator's points (design D5); call depth, range length and the
      nesting fallback.
- [ ] 2.7 The session, render-once, stress and `ir-conformance` runners in compiled mode, in both
      builds. All green.
- [ ] 2.8 The metered shadow check (`$session.compiledCheck.on`), on for the stress replay in CI.
- [ ] 2.9 The hostile-names test and a test in a host without `eval` (design D6).
- [ ] 2.10 Coverage report over the corpus; the jfb apps leave nothing out.
- [ ] 2.11 Review loop; fix and verify findings.

## 3. Compiled handlers (part 2)

- [ ] 3.1 The handler hook in `session/dispatch.ts`; the generator compiles handler bodies.
- [ ] 3.2 Dispatch, emit, effect and update-record scripts green in compiled mode; the fuel test of a
      runaway handler loop.
- [ ] 3.3 `steps.mjs`: update, swap, remove and create, interpreted against compiled.
- [ ] 3.4 Review loop; fix and verify findings.

## 4. Bench wiring and first gate run (part 3)

- [ ] 4.1 `nx-sink-compiled` and `nx-sink-rowview-compiled` in the jfb harness; sizes for both.
- [ ] 4.2 `steps.mjs --bodies interpreted|compiled`.
- [ ] 4.3 The owner's Mac gate run (design D11); write the results into *As built*.

## 5. Conditional: compiled template instantiation (part 4)

- [ ] 5.1 Only if 1.3 showed at least 0.7 ms on create 1k over levels 1 to 3. Otherwise record it
      as not built, with the number.
- [ ] 5.2 Builders per stream template, writing the generic path's records and ops in its order.
- [ ] 5.3 The metered check of each builder against the generic path, on every script and the
      stress replay; the census and identity goldens unchanged.
- [ ] 5.4 Measure with `steps.mjs` and the heap without code.
- [ ] 5.5 Review loop; fix and verify findings.

## 6. Hot reload and docs (part 5)

- [ ] 6.1 `reload` with and without a module on the hot-reload scripts.
- [ ] 6.2 A dev-server plugin that rebuilds the module beside the image.
- [ ] 6.3 A docs page: what is compiled, the trust rule, the build command, reload.

## 7. Conditional: evaluator-free client entry (part 6)

- [ ] 7.1 Only if 1.5 showed the evaluator, reader and checks at least 40% of the gzipped runtime.
      Otherwise record it as not built, with the numbers.
- [ ] 7.2 An entry with no evaluator, reader or link checks; stream templates and schema in the
      module; `requireCompiled` on.
- [ ] 7.3 Bundle sizes before and after; the root entry and the Rust job's differential unchanged.

## 8. Final gate (part 7)

- [ ] 8.1 The owner's Mac gate run on the finished change; *As built* with each gate's result and
      what is left where a gate misses.
- [ ] 8.2 Sync the delta spec and archive with the owner's OK.
