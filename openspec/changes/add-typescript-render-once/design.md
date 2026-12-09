## Context

The reactive template runtime is specified by `reactive-runtime` and implemented in Rust
(`crates/nx-ir-runtime/src/session/`, about 18,100 lines, over `nx-value-stream`'s schema,
stream-template derivation, allocator and encoder). The TypeScript runtime
(`runtime/typescript/src/index.ts`, 7,773 lines) evaluates values, runs the whole-value component
lifecycle, keeps derived results within one call (#78), validates and skips `keys-v1` and
`record-keys-v1`, and skips the templates section without validating it.

The plan builds the session in TypeScript in stages that mirror the Rust change's:

| Stage | Change | Content |
| --- | --- | --- |
| 1 | `add-typescript-render-once` (this) | templates reader and link checks; the build, encoded and read back |
| 2 | `add-typescript-session` | cells, revisions, blocks that update, dispatch, flush, frees, rollback, stress |
| 3 | `add-typescript-hot-reload` | `reload` with the per-component state rule |
| 4 | `move-previewer-to-session` | the enhanced previewer on the TS session |
| 5 | codegen holes | generated JavaScript supplies hole bodies |

Rust's `render_once` (`session/mod.rs:1360-1395`) is `Session::start`'s build followed by the
encoder and a `HostMirror` read of the batch: there is no separate path for evaluate once. The build
writes `Root`, `Create` and `Instance` ops. The render-once records
(`specs/value-stream/render-once/<program>.json`) hold, for every function entrypoint, the fuel and
the meter report, whose flush entry counts the batch's ops and cells (`mod.rs:169-181`), or a
failure as its code, with `:` and the limit's name when the diagnostic names a limit. A session
script's `start` (`specs/value-stream/runtime/`) holds the first batch's bytes in the `.nxcs` file
and the mirror value, fuel, live nodes and meter report in `expected.json`.

## Goals / Non-Goals

**Goals:**

- `renderOnce` returns what Rust's `render_once` returns, for every corpus function entrypoint.
- The first batch is byte-identical to a Rust session's `start` for every session script.
- Fuel and meter reports are equal, so the two runtimes stop at the same event.
- The engine's structure is the one stage 2 extends.

**Non-Goals:**

- Anything after the first build (stage 2).
- A public sink, session or hole-body API. They are designed with stage 2's ops and published then,
  shaped like `@nx-lang/sdk-wasm`'s `NxSession` so hosts can move between the two.
- Changing the value-evaluation APIs, the whole-value lifecycle or their operation counts.
- Speed beyond the measured cost below: `renderOnce` within about 3x of `evaluateFunction` on the
  harness programs larger than a toy (1.3x `large-catalog`, 2.7x `question-flow`; 6x on the tiny
  `components` root, where fixed per-render cost dominates). The gap is the encode and mirror read
  that D3 requires; stage 2's direct sink removes it. Decided by Bret, 2026-12-09 (RF30).

## Decisions

### D1. Split `index.ts` first, as a pure move

One commit moves code into modules (`image.ts` reader, `link.ts`, `evaluate.ts`, `environment.ts`,
`host.ts` boundary values and input measure, `lifecycle.ts`, `limits.ts`, with `color.ts` and
`math.ts` as now), with `index.ts` re-exporting the same names. No behavior or name change, so the
diff reviews as a move. The engine lives in `src/session/`, named after Rust's files so they can be
read side by side: `options.ts`, `meter.ts`, `tables.ts` (node ids, string table, handler tokens),
`live.ts` (the live tree), `place.ts`, `engine.ts`, `bodies.ts` (D5), `encode.ts`, and
`schema.ts` and `derive.ts` for what `nx-value-stream`'s `schema.rs` and `templates.rs` do. Rust's
`model.rs` is the test-only build and rebuild model; stage 1 does not port it (D8).

*Alternative:* add the engine to `index.ts`. Rejected: the file is already past what one reader
holds, and the session would roughly triple it.

### D2. The templates reader ports Rust's checks, and linking ports the link checks

`NxIrImage` validates the templates section with the other sections, before answering anything,
with every check of `ir-templates` ("A reader validates the templates section"), failing with
`nx-ir-templates`. The section is read in place through the image's `Uint32Array` views, so nothing
is decoded up front. Linking runs the shared construction resolver's checks and fails with
`nx-ir-templates-link`, as `Program::link` does (`program.rs:93`). An image with no templates
section links and evaluates as today; `renderOnce` refuses it with `nx-ir-templates`.

The refusals the Rust tests make today are mutations in memory (`crates/nx-codegen/src/
ir_templates_tests.rs`). Part A adds a Rust test that writes each mutation as an image file under
`specs/ir-templates/refused/` with a `refused.json` naming the expected code, regenerated with
`NX_UPDATE_CORPUS=1` and checked unchanged otherwise, and both readers run every file. The corpus
damage sweep that `runtime/typescript/test/corpus.test.mjs` runs over the templates section changes
from "skipped, same outcome" to "refused with `nx-ir-templates` or read as valid, never another
error".

The link refusals get files too: pairs of images under `specs/ir-templates/refused/link/`, a module
compiled against one revision of a library and the other revision it is linked with, each named in
`refused.json` with `nx-ir-templates-link`.

Validation costs every host that prepares an image, including those that never call `renderOnce`.
Part A measures the prepare phase with the harness before and after; a slowdown over 10% on the
harness's prepare workloads needs a stated reason in the PR before it merges.

*Accepted bound (Bret, 2026-12-09, RF29).* The templates checks are the stated reason, and the
measured cost is the bound: prepare up to about 2x the pre-change runtime on the harness workloads
(0.3 to 0.5 ms more warm, 5 to 7 ms more cold), and a first link of a module pair up to about
0.7 ms warm and 5 ms cold; repeated links unchanged. These are paid once per loaded program. A later
option may let a host whose images come from a trusted build skip the checks.

*As measured.* Prepare is over the bound, and the first link of a pair of modules costs more than
prepare's share. Against the merge base's build (`0e8d4fb`), on a shared container whose rounds
disagree by a factor of two, `bench/compare.mjs` gives a warm prepare 1.0 to 1.35 times the base's
for `large-catalog` and 1.55 to 1.95 times for `question-flow`, and a cold one 1.25 to 1.9 times.
Timed in one process in alternating blocks, taking the fastest block, prepare is 457 µs at the base
and 756 µs now for `question-flow` (1.65 times) and 930 µs and 1.42 ms for `large-catalog` (1.53
times). The reason is the one above: the section's checks are 28% of a prepare, and they run for
every image. Their profile is flat, with no line over 1.1% of the prepare.

The link checks run the reader's checks again for each template that holds a node of a linked
declaration, and describe each linked declaration they name (62 declarations and 2,847 fields for
`large-catalog`, 41 and 235 for `question-flow`). A pair of modules that was not linked before
links in 0.2 ms (`question-flow`) and 0.6 ms (`large-catalog`) in a warm isolate, where the base
took 5 µs, and in 2.1 to 2.7 ms and 4.6 to 5.3 ms in a fresh one, 5.6 to 7.4 and 12.9 to 13.5
times the base's cold link. A module that passed against the same modules is not checked again,
so linking the same modules a second time costs what it did. `initializeComponent` is 4 to 6%
slower than the base in alternating blocks (17.6 µs to 18.4 to 18.6 µs), which is the evaluator's
hooks for the engine (D4). Whether these costs are accepted is the owner's decision (review RF29).

### D3. One build, encoded and read back, as Rust does it

`renderOnce` runs the build `start` will run in stage 2: it instantiates templates into the live
tree (template instances, scopes, component instances, provide scopes, in arrays by index),
evaluates holes keeping derived results for the call, as `start` does (Rust passes the same
`keeping` flag to both), writes `Root`, `Create` and `Instance` ops through the encoder, applies the
batch to a `HostMirror` and returns what the mirror reads, converted to host values. It keeps
derived results by the within-call rule and drops everything when it returns. Encoding always
happens, because the meter's flush entry counts the batch's ops and cells and `maxBatchCells` is
checked on them. The output path is therefore the same in both modes, and a direct sink for
in-process hosts is a stage 2 decision. Stage 2 keeps `renderOnce` equal to `start`'s first batch,
as `reactive-runtime` requires of Rust.

The first batch needs:

- the **stream schema** (types, fields by index, unions, namespaces) and **stream-template
  derivation** from the IR templates section, ported from `nx-value-stream`'s `schema.rs` and
  `templates.rs`;
- the **node-id allocator** in runs (`nx_value_stream::NodeRuns`, held in Rust's `live.rs`), and
  the **string table** in first-use order;
- **handler tokens**: most session scripts' first values hold handlers, so the build constructs
  handlers and numbers their tokens as Rust's tables do, even though nothing dispatches them until
  stage 2;
- **keys** for `for` blocks, evaluated and checked for duplicates (`nx-ir-duplicate-key`), with the
  key event's fuel.

The engine numbers modules in the order the Rust runtime links them: the entry, then each module
the first time a module table names it, module by module in the order they were added. The
TypeScript linker visits them depth first, so the session computes Rust's order itself
(`linkOrder` in `session/schema.ts`): the schema's type order, the merged element shapes and a
meter site's module all follow it.

*As measured.* `renderOnce` is slower than `evaluateFunction` on the same program, which the
non-goal above names as the floor. Each call timed in blocks after warm-up, taking the fastest
block, with the guarded entry:

| Program / root | `evaluateFunction` | `renderOnce` as reviewed | `renderOnce` now |
| --- | --- | --- | --- |
| `components` / `root` | 2.6 to 3.0 µs | 26 to 28 µs, 9.6 to 10.6 times | 16 to 17 µs, 5.7 to 6.1 times |
| `question-flow` / `definition` | 120 to 126 µs | 439 to 447 µs, 3.65 times | 341 to 346 µs, 2.7 times |
| `large-catalog` / `root` | 795 to 836 µs | 1.16 to 1.19 ms, 1.4 times | 1.00 to 1.11 ms, 1.25 to 1.4 times |

A render builds the tree, encodes the batch, applies it to a mirror and reads the mirror back,
where an evaluation returns the value it built. In the profile of `question-flow` the build is a
third of a render, the encoder a quarter, decoding the batch and applying it to the mirror a
quarter and the read under a tenth, and no function is over 5.2% of it. The ratio is largest where
the program is smallest, because a render defines its types and templates in every batch. The
floor is not reachable while a render is encoded and read back; a direct sink is a stage 2
decision. Whether the non-goal is restated is the owner's decision (review RF30).

The value returned is the mirror's read converted to the TypeScript runtime's canonical host form,
with a handler as the `ActionHandler` record the value-evaluation APIs return, its `token` the
mirror's numeric token as a string. The conversion is lossy by design (one JavaScript number for an
int and a float); what conformance compares is the mirror's tagged read, which keeps them apart
(D8). The host form is stated in the README and tested by hand-written cases.

### D4. A second entry for the engine

The engine and `renderOnce` are exported from `@nx-lang/ir-runtime/session`, which imports
`@nx-lang/value-stream` (no dependencies of its own; `encodeBatch` already writes producer batches,
and its `CellWriter` writes dispatch batches byte for byte with Rust). The root entry,
`dist/src/index.js`, keeps only relative imports, because the Rust job runs the cost differential
over the committed TypeScript `dist` before the workspace is built (`build.yml:249`, `:282`) and
`bench/compare.mjs` extracts only `runtime/typescript/dist/src` (`:130-136`). A host that only
evaluates values pays nothing for the session. The package build writes the root entry as one
esbuild bundle with no imports, unminified, in place of the module that re-exports the others, so
a fresh isolate reads one file as it did before the split of D1; the other modules stay in
`dist/src` as `tsc` wrote them.

The `renderOnce` bench workload does need the dependency. Part B builds `@nx-lang/value-stream`
before the TypeScript runtime in the `runtime-performance` job, gives `compare.mjs` a temporary
`node_modules` holding value-stream's built `dist` for both revisions, and skips the workload on a
base revision that has no `session` entry. The Rust job's verify step (`build.yml:292`) prints
build instructions, which are changed to name the dependency's build first, and the `runtime-performance` job's
comment that it needs Node only (`build.yml:359`) is updated.

*Alternative:* copy the writer into `ir-runtime`. Rejected: two TypeScript writers of one format.

*As built.* The two session bundles do not hold the evaluator. The root entry exports
`$internals` (`src/internals.ts`: the modules a session module imports, as namespaces), and the
build resolves a session module's import of `../evaluate.js` and its like to those names in
`../index.js`, so a page that loads both entries has one `NxIrImage` class and one evaluator, and a
program the root entry prepared is a program to `renderOnce`. `$internals` is marked internal and
is not an API. The cost is in the root entry: the engine reaches the evaluator through hooks the
evaluator now has (the environment of a position, kept results, calls and iterations reported to
the meter), and those and the export table are in the root bundle whether or not a host loads the
session.

*Sizes.* Each is the committed file minified with esbuild (`minify`, `es2022`) and gzipped at
level 9, in bytes:

| Revision | Root entry | What changed |
| --- | --- | --- |
| Merge base (`0e8d4fb`) | 29,960 | `index.js` alone. It imported `color.js`, `math.js` and `prelude-image.js`, three more files; the four as one bundle are 37,060. |
| Part A (`3fd3e7d`) | 47,294 | One bundle, with the templates reader, the construction resolver and the link checks: 10,234 over the 37,060. |
| Part B as reviewed (`e94a8b7`) | 51,246 | The evaluator's hooks for the engine and `$internals`: 3,952 more. |
| After the review fixes | 51,445 | The checks keep their buffers from one image to the next. |

File against file the root entry grew 72% over the change, because it also took in the three
modules it used to import. Like for like a host that only evaluates values loads 14,385 bytes more
than before the change (39%): 10.4 KB for the validation every prepare and link now runs (D2),
which is part A's 10,234 bytes and the 199 the review fixes added for the checks' kept buffers,
and 4.0 KB (3,952 bytes) for hooks it never calls. The guarded session bundle is 22,928 bytes and
the metered one 23,823, each beside `@nx-lang/value-stream`.

### D5. Hole bodies behind an internal interface

Every computation the engine runs that evaluates an IR node goes through one internal
`HoleBodies.run(site, context)`: a value, items or spread hole, a default hole, a block's condition
or items, a block body of any kind `specs/value-stream/README.md` lists for `node` sites (a branch, a
loop body, a sequence element, a provide body, a component's or the root's body, an `envContent`
node), a key, a leaf, an override's value, a derived value, a component's
state default, a parameter default, a handler's construction and the captures it takes, and props
taken as one descriptor. The context is how a body reads props, state, environment values, arguments and
locals, and how it reports calls and iterations. Stage 1's only implementation wraps the TypeScript
IR evaluator. The engine's own events (instantiation, component) are not hole bodies.

The interface is internal and not normative in stage 1: its shape is settled with stage 2, which
records reads through it, and stage 5, which implements it with generated functions. Stage 1 keeps
every IR evaluation behind it so that nothing has to be moved later, and a test that wraps the
default implementation checks that every `hole` site, and every `node` site of a computation this
list names, in the meter report was asked for.

*As built.* `run` takes a `body`, a discriminated union with one kind for each computation above
(`condition`, `items`, `block`, `override`, `leaf`, `content`, `default`, `group`, `prop`,
`fixed`, `props`, `state`, `arguments`), each naming its module, its node and the sites the engine
charges before it asks. The items of a range are asked for by position (`count` and `item(i)`), so
a loop over a range the fuel will stop is not built as a list first.

### D6. Fuel, guards and the meter

The engine is specialized at build time over the meter, as Rust's is over its `Meter` trait and as
the cost-model decision of 2026-12-02 asked for JavaScript ("a stripped constant"). The engine's
source calls each meter hook behind one constant, `METERED`. The package build bundles the
`session` entry twice with that constant defined (esbuild `define`, minified so dead branches go):

- `@nx-lang/ir-runtime/session`, the *guarded* build, for hosts: each hook is the fuel subtraction
  and its check and nothing else. It holds no per-site table and no attribution code, and it takes no
  `meter` option. This is what a client ships.
- `@nx-lang/ir-runtime/session/metered`, the *metered* build, for tests, tooling and CI: the same
  engine, which also counts events by site and fills `meter` when the options carry one.

Both builds run the same engine code, and a test checks that they write identical batches for the
corpus, as `reactive-runtime` requires of Rust's two builds. Fuel stays on in the guarded build:
guards are always on (`reactive-runtime`, "Guards are always on"), and fuel is charged per coarse
event (an instantiation, a hole run, an iteration), not per operation, so it costs one subtraction
and one comparison where the engine already does far more work. It is also what stops an operator's
runaway loop from freezing the page. The value-evaluation APIs are unchanged: with `maxOperations`
unset they count nothing, as today. The events, sites and charges are `reactive-runtime`'s. The options and defaults are
Rust's `SessionOptions` and names: `maxFuel` (10,000,000), `maxInstanceDepth` (500),
`maxComponentDepth`, `maxLiveNodes` (1,000,000), `maxBatchCells` (16,777,216), `maxCallDepth`,
`maxRangeLength` and `maxInputSize`, with the fixed expression-nesting bound. A value that is not a
non-negative safe integer is `nx-ir-options`. `renderOnce` ignores `maxOperations` and `origins`,
so options can be shared with the value-evaluation APIs: a render takes fuel and reports no origins,
as in Rust.
`maxValueNesting` stays Rust-only, as it is for the value-evaluation APIs.

*As built.* esbuild does not fold a top-level constant of a module that has imports, so `define`
on `METERED` alone left the branches in. Each session module declares
`const metered = typeof METERED === "undefined" ? true : METERED`, which is what the unbundled
modules the tests import run with; the build strips that one line from each module and defines
`metered` itself, and fails if a module still reads `METERED` after it. The attribution code is
top-level functions of `meter.ts`, not class members, so the guarded bundle drops them; a test
looks for the event names and the report's members in the guarded bundle and finds none.

The meter report and `usage.fuel` are set only for a call that returns, matching Rust, which
returns no report for a failed call; a failed call removes them. The failure itself is reported as
any diagnostic, and the runner compares it in the records' form: the code, followed by `:` and the
limit's name when the diagnostic names a limit.

### D7. No stack budget in TypeScript

Rust's `maxStackBytes` measures native stack use; JavaScript cannot measure its stack. The
TypeScript engine has no such option. An exhausted JavaScript stack is the existing engine limit
(`nx-ir-resource-limit` naming `engine`). Where Rust fails with `maxStackBytes`, TypeScript may fail
with `maxInstanceDepth`, `maxComponentDepth`, `maxFuel` or `engine`; where Rust succeeds,
TypeScript may fail with `engine` only on a stack Node gives less room than Rust's default budget
covers. The first is allowed by the deltas' MAY; the second is a limit of the JavaScript engine that the
runtime already reports as `engine`, and is not a conformance case; no corpus entrypoint or script reaches
either today. A hand-written test renders an unbounded recursion of fragments and checks that
TypeScript fails with `nx-ir-resource-limit` and returns no value.

### D8. Conformance

The Rust render-once runner adds each entry's rendered value, read with a `HostMirror`'s tagged
read from the first batch of `Session::start` for the entry (equal to `render_once`'s by
`reactive-runtime`), in the tagged form the goldens use, to
`specs/value-stream/render-once/<program>.json`. Handler tokens there are numbered by first
appearance, as in every golden, so they compare without depending on token values.
`runtime/typescript/test/render-once.test.mjs`:

- for every entry, prepares the program from `specs/ir-conformance/<program>/expected/*.nxir`,
  takes the entry module, the entrypoint, its arguments and its root `environment` from
  `program.json` (positional arguments matched to the parameters by name, as the Rust runner does),
  renders it with a meter, and compares the mirror's tagged read of the TypeScript batch with the
  recorded value, then the fuel and the report, or the failure in the records' form;
- for every session script, applies the script's options, arguments and environment, builds the
  start, and compares the batch bytes with the first batch of the `.nxcs` file, and the value
  (`readTagged`), fuel, live nodes and meter with `expected.json`'s `start`;
- names the program, the entrypoint or script, and the first differing byte, site or path.

Expected differences are a short list in the runner, each tied to a divergence
`docs/nx-ir-format.md` already documents (integers beyond 2^53, as in the render-once entry
`main.nx::held#wideInteger` of `specs/value-stream/render-once/host-values.json`; see open question
3). Stage 1 adds no other entry. The build model is not ported: the recorded values come from Rust,
whose build model already checks them against ordinary evaluation.

### D9. Process: TypeScript leads, Rust follows in the same change

For this and every later stage: a behavior change is specified once, the corpus records are written
by the Rust runner, and both runtimes pass before a change is archived. When the TypeScript side
finds Rust wrong, the fix and a corpus entry land in the same change. Stage 1 changes no runtime
behavior except the one open question 3 decides: Rust's encoder writes an integral float within
±2^53 at an untyped position as an int.

### D10. Two pull requests

| Part | Content | Green because |
| --- | --- | --- |
| A | the split; the templates reader and link checks; refused images; the corpus sweep | no new API |
| B | the `session` entry, `renderOnce`, records with values, the runner | the runner passes |

Part A is useful on its own: the TypeScript runtime stops accepting damaged images.

## Risks / Trade-offs

- **Byte parity is strict.** Op order, node-id runs, string-table order, handler tokens and the
  schema's order must match exactly. → The rules are procedural in `value-stream` and
  `reactive-runtime`, the goldens pin them, and the runner reports the first differing byte.
- **Numbers at untyped positions.** At an element property or an `object` field, Rust writes an int
  or a float by the value's variant (`session/place.rs:802-803`); a JavaScript number has no
  variant, so `1.0` there is a float in Rust and indistinguishable from `1` in TypeScript. No golden
  covers it today. → Open question 3, decided as (a): the written tag depends on the number alone;
  part B adds goldens for it.
- **Size.** Part B ports the schema, derivation, tables, build and encoder, a few thousand lines of
  TypeScript. → Measured per entry. The root entry is not unaffected. Over the whole change it is
  14.4 KB larger gzipped for a host that never renders, 39% over the same modules before it:
  10.4 KB for part A's templates reader, resolver and link checks, with the buffers the checks
  keep, and 4.0 KB for part B's evaluator hooks and the `$internals` export (D4, *Sizes*).
- **Two engines to keep in step from now on.** → One spec, runtime-neutral records and scripts, and
  D9. Stage 2 adds a seeded differential stress run against the Rust session.
- **Refusing malformed templates sections** could break a host holding a damaged image. → The
  compiler never writes one; the change log says so.

## Migration Plan

Nothing moves. `renderOnce` is new; every existing API behaves as before except the refusal in D2.

## Open Questions

1. Should a sink be public in this change? Recommended: no; design it with stage 2's ops (D3).
2. `@nx-lang/value-stream` as a dependency or a copied writer? Recommended: dependency, from the
   `session` entry only (D4).
3. Numbers at untyped positions: (a) at an untyped position, Rust writes a float whose value is
   integral and within ±2^53 as an int (an int stays an int, beyond 2^53 too, and `-0.0`, NaN and
   infinities stay floats), so the written tag depends on the number and TypeScript can match it;
   or (b) keep Rust's rule and have the TypeScript evaluator carry floatness to untyped positions.
   **Decided: (a)**, since a host reading JSON cannot tell `1.0` from `1` either. Rust's encoder
   changes to that rule in part B (task 4.2), and its `value-stream` and `reactive-runtime` deltas
   are added before part B's implementation starts. Part A does not touch the encoder.
