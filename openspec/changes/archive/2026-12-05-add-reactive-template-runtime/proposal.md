## Why

Phases 1 and 2 of the template-runtime plan gave NX a templates section in the IR (`ir-templates`) and a
binary value stream with a DOM host (`value-stream`, `dom-applier`). Nothing produces that stream
from a running program yet. The Rust runtime still re-renders whole component bodies, and a host
still walks the output, picks keys, visits descriptors through `InstanceTree` and diffs what
`take_changes` names.

This change is phase 3. It makes the Rust runtime the real producer: templates are instantiated into a
live tree, each hole is a tracked computation, and a change to a prop, a state field or an environment
value runs only the holes that read it and writes only the ops that follow. It is a spec for review.
No code is written until the owner accepts it.

## What Changes

- **One engine, two modes.** `Program::render_once` evaluates a root once and keeps nothing after the call.
  `Session::start` returns the first batch and then one batch per flush. Both run the same
  instantiation code.
- **A live tree in an arena.** Template instances, scopes, cells, blocks, component instances and
  provide scopes, addressed by index. A construction that yields a node is a lazy *fragment* until it
  is placed.
- **Holes as tracked computations**, built on the tracked reads, revisions and equality cutoff of
  `add-tracked-reactivity` (#78).
- **Blocks.** An `if`, a `for`, a `provide` and a sequence at a block position are structural. A `for`
  block evaluates each item's key, with the item and index bound, before matching it to a row, keeps
  rows by key and writes removes, the fewest moves a stated rule gives, and inserts. With no key it
  works by position. A key is charged in fuel, and a repeated key fails with `nx-ir-duplicate-key`.
- **Components as instances** with prop cells and state cells. State lives with the instance and is
  never sent.
- **Precise rules for holes that run alone**: the environment of a position, `provide` blocks as
  scopes of override cells, formulas computed by the hole that reads them, and handlers made by a
  computation that reads exactly what the handler captures. Markup reads the environment where it
  is placed, as `place-scoped-environment` (#95) decided for ordinary evaluation: a fragment's
  instance uses the environment of its position, a record is data computed where it is written,
  and a handler sees the overrides where it is written.
- **Dispatch, then flush, then stream.** Inputs change source cells only. A flush is one pre-order
  pass and one batch, in a fixed op order, so phase 4 can require byte-identical streams.
- **A cost model.** One `Meter` trait specializes the engine at build time. Guards are always on:
  fuel, depths and output caps. The `metered` feature reports deterministic counts by source site,
  recorded in the corpus.
- **Exposure** through `nx-ffi` (C ABI) and `@nx-lang/sdk-wasm`.
- **BREAKING:** `InstanceTree`, `TreeChanges`, `take_changes`, `is_settled` and the tree's passes are
  removed with no shim. The instance-tree stress test and the nightly thorough workflow are
  retargeted to the session.
- **Stream rules this change tightens:** node ids are allocated in runs without scanning free ids, and
  a session frees strings no live value holds.
- **Kept as it is:** the value-evaluation API (`evaluate_function`, `call_function`, the bare
  component lifecycle) with its operation counts, which evaluate no key, and the TypeScript runtime.

Not in this change: the `key` language feature and how a key is emitted (a small prerequisite change,
`add-type-keys`, see design Decision 6), the TypeScript port (phase 4), moving hosts over (phase 5), server components,
constant folding and precomputed static values (phase 6).

## Capabilities

### New Capabilities

- `reactive-runtime`: the session and evaluate-once engine: the live tree, fragments, holes and
  blocks, components, environments, handlers, dispatch, flush, the batches it writes, kept results,
  failure, the Meter, guards, the metered report, its validation and its C ABI.

### Modified Capabilities

- `component-instance-tree`: all 19 requirements are removed, the one `place-scoped-environment`
  added among them, and one is added that says the tree is
  retired and points to `reactive-runtime`. OpenSpec cannot archive a spec with no requirements, so
  the capability stays as that pointer.
- `reactivity`: a tracked computation is a hole, block, leaf or override, not a node's render; the
  per-node record and dispatch rules are replaced by per-computation ones; deferred markup is a
  fragment whose holes are computations under the scopes around its place.
- `rust-ir-runtime`: exports the session and no instance tree; new limit names; the value-stream
  crate joins the dependency closure and the WebAssembly builds; a session places markup as
  ordinary evaluation does.
- `nx-ir-format`: operation counts apply to the value-evaluation APIs only; the `token` on a markup
  formula's host form is ignored once the tree is gone.
- `ir-templates`: linked-declaration checks move into linking (`nx-ir-templates-link`), and one shared
  resolver says what a node constructs, with an `envContent` node as a hole.
- `value-stream`: run-based node id allocation, runtime goldens, and the session's batch grouping;
  a session sends no `$content` node, and the mirrors still accept the type kind.
- `sdk-wasm`: runs a reactive session over a built program, which is the only execution it offers.
- `component-action-handlers`: what a flagged handler captures in a session.
- `package-release-automation`: `nx-value-stream` becomes the fourth published runtime crate.

## Impact

- **Crates:** `nx-ir-runtime` (new `session` modules; `tree.rs` deleted; `kept.rs` and `reuse.rs`
  reused), `nx-ir` (construction resolver), `nx-value-stream` (now published; allocator rule, shared
  resolver, the wire encoder the session drives), `nx-codegen` (extractor uses the resolver), `nx-ffi`, `nx-api` (tests),
  `bindings/wasm`.
- **Release:** `scripts/runtime-crates.mjs`, the release and publish workflows and the deployment
  docs gain the fourth crate.
- **Prerequisites:** `add-type-keys` (#94) and `place-scoped-environment` (#95), both merged.
- **Tests:** `ir_instance_tree_tests.rs` and `ir_instance_tree_stress_tests.rs` are rewritten as
  session scripts and `ir_session_stress`; `.github/workflows/thorough.yml` follows. New runtime
  goldens under `specs/value-stream/runtime/`.
- **Docs:** `docs/nx-ir-format.md`, `docs/nx-value-stream.md`, the runtime crate's README,
  `specs/future.md`, `scripts/verify-crates.mjs`.
- **Hosts:** no host in this repository uses `InstanceTree`. The DrawnUI fiddle's Rust player pins a
  released runtime and moves in phase 5; its spec (`fiddle-nx-rust-language`) is left as it is until
  then.
- **Size:** too large for one pull request. Design Decision 22 splits it into three that each leave
  the branch green.
