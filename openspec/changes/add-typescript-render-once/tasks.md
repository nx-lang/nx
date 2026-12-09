## 1. Split the runtime into modules

- [ ] 1.1 Move `runtime/typescript/src/index.ts` into `image.ts`, `link.ts`, `evaluate.ts`,
      `environment.ts`, `host.ts`, `lifecycle.ts` and `limits.ts` (D1), with `index.ts` re-exporting
      the same names. No other change in the commit; `pnpm --filter @nx-lang/ir-runtime test` and
      the bench pass unchanged, and the published `.d.ts` exports the same names.

## 2. Templates section

- [ ] 2.1 Read the templates section in place in `NxIrImage` and validate it with every check of
      `ir-templates` (D2), failing with `nx-ir-templates`; linear time, or `n log n` where entries are
      matched.
- [ ] 2.2 Port the shared construction resolver and the link checks, failing linking with
      `nx-ir-templates-link` naming the module, the template and the declaration.
- [ ] 2.3 Run the Rust reader's refused-section fixtures and the corpus damage sweep through the
      TypeScript reader: each is refused with `nx-ir-templates` or read as valid, never another error.

## 3. Engine for one build

- [ ] 3.1 `session/options.ts`: `maxFuel`, `maxInstanceDepth`, `maxLiveNodes`, `maxBatchCells`,
      `meter`, with Rust's defaults and `nx-ir-options` for bad values.
- [ ] 3.2 `session/meter.ts`: fuel and the meter report in the corpus form (D6).
- [ ] 3.3 `session/bodies.ts`: the hole-body interface and the read context; the implementation over
      the TypeScript IR evaluator (D5).
- [ ] 3.4 `session/model.ts` and `session/place.ts`: the live tree in arrays by index, template
      instances, fragments, scopes, component instances rendered in place, provide scopes and the
      environment of each position, keys for `for` blocks, kept results for the call (D3).
- [ ] 3.5 `session/encode.ts`: the sink interface, the value sink, and the encoder sink over
      `@nx-lang/value-stream`'s writer, extended to producer batches (D4). Node ids in runs and the
      string table in Rust's order.
- [ ] 3.6 `renderOnce` in `index.ts`, with the README section and the `usage.fuel` member.

## 4. Conformance

- [ ] 4.1 `test/render-once.test.mjs` over the render-once records, the session scripts' starts and
      the build model (D8), added to the package's `test` script.
- [ ] 4.2 A test that a substitute hole-body implementation gives the same batch, fuel and meter.
- [ ] 4.3 Tests for every scenario of the spec deltas.
- [ ] 4.4 Any Rust bug parity finds: fix, corpus entry and a line in the change's design (D9).

## 5. Measure and document

- [ ] 5.1 Record the package size before and after (minified, gzipped) in the PR, and add a
      `renderOnce` workload to `runtime/typescript/bench`, compared with `evaluateFunction` on the same
      program.
- [ ] 5.2 `docs/nx-ir-format.md` (*TypeScript runtime*), `runtime/typescript/README.md`,
      `specs/future.md` (*The TypeScript runtime has no session* now names what stage 2 adds).
- [ ] 5.3 `openspec validate add-typescript-render-once --strict`.
