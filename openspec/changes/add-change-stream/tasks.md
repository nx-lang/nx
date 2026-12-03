## 1. Rust crate `nx-change-stream`

> Note: `add-template-ir` (#90) merged after 1.2 and 1.5 were written. They first computed element
> shapes and modelled IR templates in the crate; 5.6 switched both to the `nx-ir` templates section.

- [x] 1.1 Create `crates/nx-change-stream`: the batch model (header, strings, types, templates, ops,
  frees, dispatch) with an encoder and a decoder that validates structure.
- [x] 1.2 Schema building from linked IR modules: types by kind with module and namespace, fields
  with value kind, occurrence, content flag and action type, element types merged in link order,
  and type extension.
- [x] 1.3 `HostMirror`: semantic validation (liveness, single ownership, end-of-batch rule), atomic
  refusal, reset, and tagged read-back with the occurrence and element content rules.
- [x] 1.4 Reference producer `diff_values(schema, old, new)`: positional diff into `CREATE`, `SET`,
  `SET_NAMED`, `LIST_SPLICE`, `LIST_SET` and `FREE`, with the node and inline rule, deterministic
  ids, tokens, strings and pre-order op order.
- [x] 1.5 The stream-template derivation from IR templates (authored components as holes, spreads as
  per-field holes, defaults as holes, one template per namespace context), tested on hand-built
  templates. It is used by phase 3.
- [x] 1.6 Dispatch batches: encoding, decoding, batch-local strings and stale-token reporting.
- [x] 1.7 Tests for every scenario of the `change-stream` delta.

## 2. Golden streams

- [x] 2.1 `specs/change-stream/` with three kinds: producer goldens (every corpus function result
  build, and positional diffs), hand-built streams (`INSTANCE`, `LIST_MOVE`, open records, string
  frees, type extension, reset, U+FEFF and astral strings, i64 edges, NaN, `-0.0`, widened
  `float32`), and dispatch batches. Store bytes plus tagged-JSON expected values, with a regeneration
  flag like the IR corpus's.
- [x] 2.2 A Rust test that applies every golden to the mirror and checks determinism by re-encoding.

## 3. JavaScript package `@nx-lang/change-stream`

- [x] 3.1 Create `packages/change-stream`: `decodeBatch` (structural validation, one
  `TextDecoder("utf-8", { ignoreBOM: true, fatal: true })` call per batch with an offset check, a
  copy for unaligned input), `HostMirror` (semantic validation, tagged read-back keeping int and
  float apart) and `encodeDispatch`.
- [x] 3.2 `DomApplier`: mounting into a container, namespaces, the setter table, one DOM node per
  content item, deferred `select` values, template cloning with addressable nodes, and external
  component factories with dispatch.
- [x] 3.3 Tests: every golden through `HostMirror`, dispatch goldens through `encodeDispatch`, and
  DOM tests (happy-dom or jsdom) for every `dom-applier` scenario.
- [x] 3.4 Port the spike's rows benchmark to the package as a script, and record create, select,
  swap, update and clear numbers in the PR next to the spike's.

## 4. Docs

- [x] 4.1 `docs/nx-change-stream.md`: the wire format from the spec with a worked example from the
  rows page, and the rationale for node versus inline, ids and validation levels.
- [x] 4.2 The package README, including how a web host provides external components for events.

## 5. Packed cells and the nx-ir templates section

- [x] 5.1 Measure the packed op word and tag cell layout on the producer and dispatch goldens and
  the rows benchmark's batches, against the gate of 20% on either.
- [x] 5.2 Specify the packed cells byte-exactly in the `change-stream` delta, with scenarios for the
  op word, the field escape and small, large and negative ints, and record the measurement in
  design.md.
- [x] 5.3 Pack the op words and tag cells in the Rust encoder and decoder, and in the JavaScript
  decoder, `encodeBatch` and `encodeDispatch`.
- [x] 5.4 Regenerate the goldens, with hand-built goldens for small-int edges and escaped ids, and
  refused goldens for an unknown op code, reserved bits, a needless escape, an escaped `none`, a bool
  operand and an int that should be small.
- [x] 5.5 Re-run the rows benchmark and compare it with the numbers before the change.
- [x] 5.6 Merge `feature/template-runtime` with #90 and replace the temporary IR-template model and
  element shapes (`TODO(add-template-ir)`) with the `nx-ir` templates section.
- [x] 5.7 Split `DomApplier`, its types, the DOM tests, the golden-driven DOM tests and the rows
  benchmark into a new package `@nx-lang/web` (`packages/web`) that depends on
  `@nx-lang/change-stream`, and build and test the core without the DOM library or jsdom.

## 6. Review

- [x] 6.1 Run the independent review loop (`/openspecex-review` in a subagent, then
  `/openspecex-review-fix` and `/openspecex-review-verify`) until the high-confidence findings are
  fixed and verified.
