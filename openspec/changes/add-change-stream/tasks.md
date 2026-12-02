## 1. Rust crate `nx-change-stream`

- [ ] 1.1 Create `crates/nx-change-stream`: the batch model (header, types, templates, strings,
  freed ranges, ops, dispatch) with an encoder and a validating decoder.
- [ ] 1.2 Schema building from linked IR modules: host types for records, unions, external components
  and merged element tags, and the mapping from module field references (`ir-templates`) to host
  field indices.
- [ ] 1.3 `HostMirror`: apply batches to an arena with ownership and `FREE`, refuse bad batches
  atomically, and read back an `NxValue` with the one-item content rule.
- [ ] 1.4 Reference producer `diff_values(old, new)`: positional diff into `CREATE`, `SET`,
  `SET_NAMED`, list ops and `FREE`, with deterministic ids and string interning and freeing.
- [ ] 1.5 Tests for every scenario of the `change-stream` delta, including refusal cases and a
  long-session string-table bound.

## 2. Golden streams

- [ ] 2.1 `specs/change-stream/`: a build stream for every corpus function entrypoint result, and
  value-pair diffs covering every op, every value tag, `INSTANCE` with a hand-built template, string
  freeing and dispatch batches. Store bytes plus expected values, with a regeneration flag like the
  IR corpus's.
- [ ] 2.2 A Rust test that applies every golden stream to the mirror and checks determinism by
  re-encoding.

## 3. JavaScript package `@nx-lang/change-stream`

- [ ] 3.1 Create `packages/change-stream`: `decodeBatch` (validating, one `TextDecoder` call per
  batch), `HostMirror` matching the Rust mirror, and safe-integer and `BigInt` handling.
- [ ] 3.2 `DomApplier`: setters precomputed per `(type, field)`, listeners for handler fields
  calling a host dispatch, properties for `value`, `checked` and `selected`, attributes otherwise,
  children for content, `template` cloning for `INSTANCE`, and factories or placeholders for
  non-element types.
- [ ] 3.3 Tests: every golden stream through `HostMirror`, and DOM tests (jsdom or happy-dom) for
  every `dom-applier` scenario.
- [ ] 3.4 Port the spike's rows benchmark to the package as a script, and record create, select,
  swap and update numbers in the PR next to the spike's.

## 4. Docs

- [ ] 4.1 `docs/nx-change-stream.md`: the batch layout, schema, values, ops, strings, actions,
  determinism, versioning, and a worked example from the rows page.
- [ ] 4.2 The package README.

## 5. Review

- [ ] 5.1 Run the independent review loop (`/openspecex-review` in a subagent, then
  `/openspecex-review-fix` and `/openspecex-review-verify`) until the high-confidence findings are
  fixed and verified.
