## Context

The TypeScript session (`runtime/typescript/src/session/`, about 19,500 lines) is the plan's
stages 1 to 3, plus the lean live tree and the lean-rows speed pass. Its engine decides what runs,
in which scope and environment, and what it is charged. Each computation that evaluates an IR node
goes through one internal interface, `HoleBodies.run(body, context, engine)` (`session/bodies.ts`).
Its one implementation, `irBodies`, wraps the IR evaluator (`src/evaluate.ts`, about 3,200 lines).
Stage 1 built the interface so that stage 5 could implement it with generated functions
(`add-typescript-render-once`, D5). The plan's stage 5 is that step: "codegen holes".

The plan's notes for it, from the project's plan document:

- One TypeScript session runtime with pluggable hole bodies: the IR evaluator, or generated
  JavaScript functions that read through the context (`c.prop`, `c.state`, `c.env`).
- Generate from the IR and its templates section, not from the HIR-based emitter.
- The sink interface stays; bytes are one sink.
- The runtime counts coarse fuel only.
- Untrusted code stays interpreted or on wasm.

What exists today:

- **`HoleBodies`.** A `Body` is a discriminated union (`condition`, `items`, `block`, `override`,
  `leaf`, `content`, `entry`, `default`, `group`, `prop`, `fixed`, `props`, `state`, `arguments`,
  `parameters`), each naming its module, its node and the sites the engine charged. The engine
  calls `bodies.run` from about a dozen places (`engine.ts`, `place.ts`, `lean.ts`, `items.ts`).
- **Exact reads.** `session/static-reads.ts` already turns a hole that only reads its scope's slots
  (`row.id`, `row.label`) into a closure over the frame. So the jfb row's holes are already cheap.
- **Handlers.** An action handler runs at dispatch in `session/dispatch.ts` (`runHandler`), through
  the evaluator. Hole bodies build the handler value; its body is not a hole body.
- **Functions.** A call evaluates the callee's IR node in the evaluator.
- **The HIR emitter.** `nxlang codegen --target javascript` (`crates/nx-codegen`, `emit.rs` and
  `builder.rs`) writes standalone JavaScript from the HIR. It refuses action handlers and some
  contextual names (`codegen-unsupported-construct`), and its semantics are its own, not the IR
  evaluator's.
- **DomSink** (`packages/web/src/session/dom-sink.ts`) already builds a template's static DOM once
  and clones it per instance.
- **Fuel.** The guarded and metered builds come from one source (`METERED`, stage 1 D6). Fuel is
  charged per coarse event: instantiation, hole run, derived run, component, call, iteration, key
  and handler run (`session/meter.ts`). The calls and iterations inside a body are charged too.

The baseline (owner's Mac, 2026-12-15, `results/2026-12-15-mac-speed.json`, medians of five gate
runs, forced GC on):

| row | Solid | `nx-sink` | ratio | ms over 1.10x Solid |
| --- | --- | --- | --- | --- |
| create 1k | 17.41 | 20.66 | 1.19x | 1.50 |
| replace 1k | 17.59 | 22.04 | 1.25x | 2.68 |
| append 1k | 19.48 | 22.30 | 1.14x | 0.87 |
| create 10k | 170.14 | 196.77 | 1.16x | 9.62 |
| remove | 14.39 | 16.34 | 1.14x | 0.51 |
| select | 9.68 | 10.15 | 1.05x | |
| clear 1k | 9.14 | 12.09 | 1.32x | 2.04 |
| update every 10th | 22.22 | 14.96 | 0.67x | |
| swap | 20.78 | 16.11 | 0.78x | |
| JS heap, 1k rows | 3.02 MB | 5.72 MB | 1.89x | |
| bundle, gzipped | 4.8 KB | 132.3 KB | | |

The geometric mean of the seven rows without update and swap is 1.18x Solid; over all nine it is
1.05x, because NX is faster on update and swap. `RowView` is 1.09x `nx-sink` on create and about
1.12x on the heap. Create 1k spends about 5.7 ms in script against Solid's 2.1 ms; style and layout
are equal. In Node with a null sink (`bench/steps.mjs`, warm least) the engine's create 1k is
2.18 ms, including the dispatch that runs `make` in the evaluator. The split of the browser's
5.7 ms between the handler, the engine, the op log and `DomSink` is not measured yet. The spike
measures it (D13).

## Goals / Non-Goals

**Goals:**

- Generated JavaScript for a trusted program's hole bodies, functions and handlers, made from its IR
  at build time and loaded into a TypeScript session.
- No output moves: batches, values, failures, fuel, meter counts, census, identity paths, reload
  reports and render-once records stay what the interpreter writes, so no golden changes.
- The gates of D11 on the owner's Mac, after a spike that confirms the gain (D13).
- A rough scope, part by part, with what each part delivers (D12).

**Non-Goals:**

- Compiling untrusted programs, or compiling at run time.
- A public authoring API for hole bodies. `HoleBodies` stays internal. The module format is
  versioned and internal.
- Changing the Rust engine, the IR format, the value stream or any golden.
- Replacing `nxlang codegen --target javascript`. It stays as it is, for its own users.
- The direct DOM build, merged prop entries, an unguarded build and per-instance dirty bitmasks
  (D10 lists each with a reason).

## Decisions

### D1. What is compiled

Four levels, in the order of their expected gain per line of code:

1. **Hole bodies.** Every `Body` kind `HoleBodies` takes. One generated function per body, keyed by
   module and node (and the extra index a kind carries).
2. **Functions.** Every NX function a compiled body or handler can reach, as one JavaScript
   function each. The evaluator's call path also looks a compiled function up, so an interpreted
   caller reaches compiled code too.
3. **Handlers.** The body of every action handler, run at dispatch. This needs a second hook beside
   `HoleBodies`, in `dispatch.ts`. The jfb create, replace and append run `make` from a handler,
   and update, swap and remove run `updated`, `swapped` and `without`.
4. **Template instantiation (conditional).** One builder per stream template that makes an
   instance's records and writes its ops in one function, in place of the engine's generic walk
   (`place.ts`, `lean.ts`). It is built only if the spike shows at least 0.7 ms on create 1k over
   levels 1 to 3 (D13). It repeats engine logic and could drift from it, so it gets the same kind
   of metered check as the append shortcut of `speed-up-lean-rows`: the builder's records and ops
   against the generic path's, on every script.

Levels 1 to 3 change only what computes a value. The engine, its live tree and its records stay as
they are. Level 4 changes how records are made but not which.

*Options considered:* hole bodies only (the plan's first reading). Rejected: the jfb holes are
already exact reads, so most of the evaluator time left is in functions and handlers.

**Recommendation:** levels 1 to 3 committed, level 4 conditional on the spike.

### D2. The input is the IR image, read by the runtime's own reader

The generator reads a prepared and linked program: the IR nodes, the templates section, and what
the engine derives from them (stream templates, exact reads, value entries, levels, fold bounds).
It calls the same reader and the same derivation functions the session calls. So a body is
compiled from exactly the node the interpreter would evaluate, with the same sites.

*Options considered:*

- **Extend the HIR emitter** (`crates/nx-codegen`). Rejected. Its semantics are not the evaluator's,
  it refuses handlers, and it knows nothing of sites, fuel or reads.
- **A new Rust emitter from the IR.** It would run in `nxlang` and in `sdk-wasm`. Rejected for now:
  the generated code calls the TypeScript runtime's helpers, so the generator would live in another
  language from the code it targets, and the derivation would be ported a second time.
- **TypeScript, in the runtime package.** Chosen. The generator sits beside the evaluator, so one
  review sees both. It runs wherever Node runs: a build script, a bundler plugin, a server that
  builds trusted code.

### D3. Where it runs and how the session loads it

**At build time.** `compileProgram(program)` in `@nx-lang/ir-runtime/compile` returns one ES module
as text. A bin, `nx-ir-compile <image.nxir>... --out <file.js>`, writes it. A bundler plugin can call
the same function later. The generated module:

- imports only `@nx-lang/ir-runtime/compiled`, a small helper module (the *compiled ABI*);
- exports one object: the ABI version, a hash of the image bytes it was made from, the tables of
  compiled bodies, functions and handlers, and a coverage record (what fell back and why);
- holds no name taken from source as an identifier: bodies are indexed by number, and every literal
  is written with `JSON.stringify`.

**Loading.** `startSession`, `renderOnce` and `reload` take an optional `compiled` option, the
module's export. The session wraps it as a `HoleBodies`: a compiled body runs its function, and a
body with no compiled function runs `irBodies`. A program whose image hash or ABI version does not
match fails the call with `nx-ir-compiled` and starts nothing.

**Fallback per body.** The generator may leave out any body (a construct it does not handle yet, a
node over the nesting bound). The coverage record lists each one. A strict option,
`requireCompiled`, fails the start when any body would fall back; the evaluator-free entry of D9
needs it.

**Server side.** A Node server may compile a trusted program and import the module (for example a
server that renders pages). A Cloudflare Worker or Durable Object cannot compile at request time,
because Workers refuse `eval` and `new Function`. It imports modules bundled at deploy time.

*Options considered:* generating at run time with `new Function`. Rejected: it fails in Workers and
under a strict CSP, and it would tempt hosts to compile what they did not ship.

### D4. Equivalence: no output moves

Compiled code keeps every output of "TypeScript session optimizations change no output": batches,
mirror values, failures (code and limit name), fuel, meter counts by site, census, identity paths,
reload reports and render-once records. How:

- **Values through the runtime's helpers.** Generated code builds records, union cases, sequences,
  text forms and normalized props only through the helpers the evaluator uses, exported in the
  compiled ABI. It inlines only operations whose result the helper would give in every case: a
  slot read, a member of a known record shape, an integer add with the safe-range check.
- **Failures through `fail`.** A failure throws the evaluator's diagnostic, with the same code and
  the same node, so its span and message match.
- **Reads.** An exact body records no reads, as today: the engine takes its read set from the image.
  Any other body notes each slot and environment read through the context at the point the
  evaluator would, so its run-time record is the same set.
- **Order.** Every effect the engine can see (a read, a call, an iteration, a charge, a failure)
  happens in the evaluator's order. Effects it cannot see may be reordered or dropped.

**How it is checked.** The test runners gain a compiled mode. Each corpus program is compiled at
test time, written to a temporary directory and imported. Then:

1. every session script in `specs/value-stream/runtime/`, step by step, in the guarded and the
   metered build;
2. every render-once record in `specs/value-stream/render-once/`;
3. the replay of the Rust stress scripts;
4. the function entrypoints of `specs/ir-conformance/` through compiled functions (values and
   failures only; those records count operations, which the session does not use).

Each must match its golden exactly. The metered build also gains a shadow check,
`$session.compiledCheck.on`: each compiled body also runs `irBodies` on the same context, and the
run fails on a different value, failure or read set. It is for finding a bug, not for the gate.

### D5. Fuel, guards and the meter

The runtime counts coarse fuel only: events, not operations. A compiled body charges the same
events as the interpreted one, at the same points: a `call` before each call, an `iteration` per
loop item, a `key` per key. The engine still charges its own events (instantiation, hole run,
component, handler run). Generated code calls the runtime's meter hooks with each site as a constant.

*Options considered:*

- **A. The same events at the same points.** Fuel and the metered report stay equal, and the
  conformance checks them. The cost is one subtraction and one compare per call or iteration.
  A runaway loop in a handler is still stopped, which a Durable Object needs.
- **B. Engine events only.** Compiled code charges nothing inside a body. Fuel moves, conformance
  can no longer check fuel in compiled mode, and a runaway loop inside a body runs until the page
  freezes. It breaks "Guards are always on".
- **C. An unguarded build** (no fuel, no journal). That is a separate variant (D10).

**Recommendation:** A. The spike prices it; if the site constants cost more than 2% of a step in
the guarded build, the generator writes a guarded variant without them, and both are tested.

The other guards: `maxCallDepth` is counted at each compiled call; `maxRangeLength` is checked
before a range is iterated; `maxLiveNodes`, `maxBatchCells` and the depth limits stay in the
engine. Expression nesting is static: a body over `MAX_EXPRESSION_NESTING` is not compiled and falls
back. A JavaScript stack overflow is still the `engine` limit, as stage 1 D7 allows.

### D6. Trust

Compiled code runs with the host's authority. A bug in the generator could become a hole in the
host. So:

- Only programs the host builds and ships as its own code are compiled. In ReachMe that would be
  the NX it ships in its own packages. A customer's chat link, a previewer edit or AI output
  arriving at run time stays on the evaluator or the wasm engine.
- The runtime never compiles at run time and never calls `eval` or `new Function`.
- The generator writes no identifier from source and every literal through `JSON.stringify`. A test
  compiles a program whose strings and names are hostile and checks that each appears only inside
  a string literal.
- A session refuses a module made from another image (D3), so a stale module never runs against
  new IR.

### D7. Hot reload and the previewer

- **Reload.** `reload(program, { compiled })` takes the module for the new image, or none. With
  none, the reloaded program runs on the evaluator. The state rule is per component and does not
  depend on how bodies run. Kept results are values, not code, so they carry over. A dev server's
  plugin rebuilds the module beside the image and passes both.
- **Undo and `keepUndo`.** Unchanged: compiled bodies change no record the journal keeps.
- **The previewer** stays interpreted. It reloads on every edit, its programs are being written,
  and compiling them per keystroke buys nothing a person can see.

### D8. Template cloning and merged prop entries

- **Template cloning in `DomSink`** is already built: a template's static DOM is made once and
  cloned per instance. Nothing to do here.
- **Merged prop entries** (fold a simple prop into its reader, `add-lean-live-tree` D10) renumber
  cells and computations in both runtimes and move the Rust goldens. That breaks D4. Level 4 could
  compute a prop inside its reader's builder without changing the numbering, and the spike prices
  it. Folding it in the numbering is a separate change in both runtimes.

### D9. The client bundle

The compiled app's bundle is the runtime (132 KB gzipped today) plus the module. Levels 1 to 3 keep
the evaluator, because any body may fall back and the engine imports its helpers. Dropping it needs
an entry that imports no evaluator, no image reader and no link checks, with the stream templates
and schema written into the module as constants, and `requireCompiled` on.

**Recommendation:** a conditional part (part 6 of D12). The spike reports what the evaluator, the
reader and the checks weigh (esbuild metafile). The part is built only if they are at least 40% of
the gzipped runtime.

### D10. Deferred, with reasons

- **Direct DOM, no stream** (`add-lean-live-tree` D9). Compiled builders write the DOM with no op
  log. It only works for client-only components and needs its own test against `DomApplier`. It is
  the likely next lever if the gates still miss; the spike prices it by hand so the owner can
  choose.
- **Unguarded build.** No fork, journal or fuel. It cannot offer undo or a clean failed dispatch,
  so it suits only production clients. A separate change, after this one is measured.
- **Per-instance dirty bitmasks.** Still undefined for reads that cross rows (the jfb selection).
- **Compiled code for the Rust engine.** Not planned.

### D11. Gates and how they are measured

**Protocol.** On the owner's Mac, one session, as for `speed-up-lean-rows`:
`bench-jfb.mjs --gate --apps react,solid,nx-sink,nx-sink-compiled,nx-sink-rowview-compiled`, five
runs, forced GC kept, on the base (`main` before this change) and then on the change. Then
`steps.mjs` with `--bodies interpreted` and `--bodies compiled`. Ratios are of the medians of the
five run medians.

**Heap.** `JSHeapUsedSize` after 1k rows is what NX against React or Solid reads. NX against NX
reads the heap without compiled code (`heapNoCode`), because compiled bodies add code that the
interpreted app does not have. `heapCode` is reported beside both.

**Gates** (proposals for the owner, open question 4):

1. `nx-sink-compiled` create, replace and append 1k each at or under 1.10x Solid.
2. The geometric mean over create, replace, append, create 10k, remove, select and clear at or
   under 1.12x Solid (1.18x today). 1.05x is a target, reported, not a gate. Clear (1.32x) is mostly
   freeing and DOM removal, which compiled bodies do not touch.
3. No row above 1.10x React (the existing gate 3).
4. `heapNoCode` of the compiled app at most 3% above the interpreted app's. The JS heap against
   React's 4.65 MB is reported.
5. The interpreted apps no more than 3% slower than the base on any row or the heap (gate 4 of
   earlier changes). The evaluator's call path gains one lookup (D1, level 2).
6. Bundle: reported for both apps, minified and gzipped. Part 6, if built, has its own target.

A gate that misses goes to the owner in writing in *As built*, with what the profile shows is left,
and the change is not widened without the owner's go-ahead.

### D12. Staging and rough scope

Sizes count code and tests together. Agent days are calendar days of one agent with the usual
review loop, not including the owner's Mac runs.

| part | content | size | lines | agent days | delivers |
| --- | --- | --- | --- | --- | --- |
| 0 | Spike (D13): split script time; hand-written compiled `app.nx`; priced level 4 and direct DOM | S | 500 to 900, throwaway | 1 to 2 | A report with projected gates; the owner's go or no-go |
| 1 | Generator, compiled ABI, levels 1 and 2, the `compiled` option, fallback, coverage, CLI; conformance in compiled mode | L | 3,000 to 4,500 | 5 to 7 | Every script, record and stress replay identical through compiled bodies; jfb apps fully compiled; steps numbers |
| 2 | Level 3: compiled handlers, the dispatch hook | M | 1,000 to 1,500 | 2 to 3 | Dispatch scripts identical; update, swap, remove and create steps faster |
| 3 | Bench wiring: compiled jfb apps, `--bodies`, sizes; first Mac gate run | S to M | 400 to 800 | 1 to 2 | Gate table against Solid and React |
| 4 | Level 4, conditional: compiled template instantiation with its metered check | L | 2,000 to 3,000 | 4 to 6 | Create, replace and append faster by the spike's number |
| 5 | Hot reload with modules, dev plugin, docs | S to M | 500 to 900 | 1 to 2 | Reload with and without a module on the reload scripts; a docs page |
| 6 | Evaluator-free client entry, conditional (D9) | L | 1,500 to 2,500, mostly moved | 4 to 5 | A smaller bundle for fully compiled apps |
| 7 | Final Mac gate and *As built* | S | | 1 | The gate report |

Committed parts (0 to 3, 5, 7): about 5,500 to 8,000 lines and 11 to 17 agent days. The conditional
parts add 3,500 to 5,500 lines and 8 to 11 days. Each part is one pull request into `main`, behind
the `compiled` option, so the interpreted path is never at risk between parts.

**Expected gain** (to be replaced by the spike's numbers): levels 1 to 3 take most of the evaluator
out of create, replace and append (the `make` call per row and the handler) and out of update, swap
and remove. Whether that is the 1.5 ms create needs is the spike's question. Level 4 targets the
engine's per-row build, which is most of what is left.

**Risks by part:**

- Part 1: the evaluator has 33 node kinds and many helpers; small semantic drifts (normalization,
  numbers, text forms, failure order). The conformance suites and the shadow check find them.
- Part 2: handlers touch update records, emits and effects; the dispatch scripts cover them.
- Part 4: duplicates engine logic, the largest drift risk; the metered check is required.
- Part 6: moves code between entries; risk to the root entry's size and the Rust job's
  differential over the built `dist`.

### D13. The spike, and the owner's go or no-go

On a draft branch, not merged. In the container first, then one Mac run.

1. **Split the script time** of create, replace, append, update and swap in Chromium, by phase: the
   handler and its functions, the engine's build, the op log, `DomSink`'s replay, and the rest.
   Use the readable bundle and a CPU profile.
2. **Hand-write the compiled module** for `app.nx`: `make`, `updated`, `swapped`, `without`, the
   six handlers, and the row's hole bodies, loaded through `HoleBodies` and a minimal handler hook.
   Check that the jfb page and the `rows` session scripts give the same batches.
3. **Price level 4**: a hand-written builder for the row template, inline and `RowView`.
4. **Price direct DOM**: the same builder writing DOM nodes directly, measured only, to inform a
   later change.
5. **Price the fuel hooks** (D5) and **weigh the bundle** (D9).

**The report** gives each phase in ms, each variant's ratios to Solid and React, and the projected
gates. **Go** if items 1 and 2 project create 1k at least 1.0 ms faster, or the seven-row geomean at
or under 1.12x Solid. Level 4 is built if item 3 adds at least 0.7 ms on create 1k. **No-go** goes
to the owner with the numbers and three choices: stop here; build levels 1 to 3 for real-world
programs anyway (ReachMe's flows call functions far more than jfb's rows do); or start the direct
DOM change.

## Risks / Trade-offs

- **Two ways to run a body.** Every evaluator fix must reach the generator. → Both live in one
  package, conformance runs both modes in CI, and the shadow check runs on the stress replay.
- **The gain may be small on jfb.** Its holes are already exact reads. → The spike checks before
  the build; handlers and functions are where jfb's evaluator time is.
- **Bundle grows.** Each compiled app adds its module and keeps the evaluator. → Reported; part 6
  is the lever if the owner wants it.
- **Stale modules.** A module for an old image. → The hash check refuses it.
- **Generator bugs become host bugs.** → The trust rule; no run-time compilation; literals only as
  JSON strings.
- **Fuel hooks cost something.** → Priced in the spike; a guarded variant without site constants if
  needed.

## Migration Plan

Nothing migrates. The option is new and off by default. A host that passes no `compiled` runs as
today. No golden, ABI or format changes. Rollback is removing the option from a host.

## Open Questions

1. **Generator language.** TypeScript in the runtime package, or Rust in `nx-codegen`?
   *Recommended: TypeScript (D2).* It shares the reader and derivation with the interpreter.
2. **Fuel in compiled mode.** The same events at the same points (A), engine events only (B), or an
   unguarded build (C)? *Recommended: A (D5).* It keeps fuel conformance and the runaway-loop guard.
3. **Level 4.** Build compiled template instantiation? *Recommended: only if the spike shows at
   least 0.7 ms on create 1k over levels 1 to 3 (D13).*
4. **Gate numbers.** Create, replace and append at or under 1.10x Solid, and the seven-row geomean
   at or under 1.12x Solid with 1.05x as a target? *Recommended: yes (D11).* A geomean of 1.05x is
   unlikely without direct DOM, because clear (1.32x) is outside what this change touches.
5. **Heap and bundle gates.** No-growth for `heapNoCode`, and bundle reported only? *Recommended:
   yes.* Part 6 gets its own target if built.
6. **Public surface.** A public `compiled` option with an internal, versioned module format?
   *Recommended: yes.* `HoleBodies` stays internal.
7. **Which ReachMe programs are trusted.** *Recommended:* the NX ReachMe ships in its own packages,
   compiled in its build; customers' chat links stay interpreted. The owner confirms.
8. **Previewer.** Stays interpreted? *Recommended: yes (D7).*
9. **Direct DOM and merged prop entries.** Separate later changes? *Recommended: yes (D8, D10),*
   with the spike's numbers to choose between them.
10. **Part 6.** Build the evaluator-free client entry in this change? *Recommended: only if the
    spike shows the evaluator, reader and checks are at least 40% of the gzipped runtime (D9).*

## As built

### Part 0: the spike (2026-12-15, container only)

Code: `packages/web/bench/jfb/spike-compiled/` (throwaway, not for `main`; see its `build.mjs` header).
It bundles the runtime from TypeScript source with text hooks (`irBodies` dispatches to a
hand-written module when its program matches, `runHandler` looks a compiled handler up, `buildRow`
can be replaced), so no file under `runtime/typescript` changed. `bench-jfb.mjs` gains test-only
columns `nx-spike-<variant>` and `nx-spike-<variant>-rowview`. Variants: `base` (hooks, nothing
installed), `l13` (levels 1 to 3: the six handlers, `make`, `updated`, `swapped`, `without`, `at`
and the row loop's body, fuel through the engine's hooks), `l13s` (the same with D5's site
constants), `l13n` (no fuel), `l13i` (`l13s` with records built inline), `l4` (`l13i` plus a
hand-written row builder, inline layout, guarded build only). Raw results are in `results/`. All
container numbers are cloud and noisy (about 10%); ratios are what carry over.

**Equality.** `check-batches.mjs` runs a 16-step script (create, replace, update, swap, select,
remove, append, clear, create 10k, ...) on `app.nx` and `app-rowview.nx`, guarded and metered
builds. `l13`, `l13s`, `l13i` and `l4` give byte-identical batches, the same fuel after dispatch and
after flush, the same live nodes, meter reports and effects. `l13n` gives the same batches and
differs only in fuel and meter, as expected. The keyed check of `bench-jfb.mjs` passes for every
spike column. The runtime's session scripts (208 of 208, 5,466 steps) pass through the `base`,
`l13`, `l13i` and `l4` bundles, but the hand-written module covers `app.nx` only, so that proves the
hooks inert, not compiled `rows` code.

**Phase split** (Chromium, CPU profile at 50 us, readable bundle, `base`, inline, ms of the click
task; Mac column scales the create shares to the Mac's 5.52 ms):

| step | script | handler + functions | hole bodies | engine build | op log | DomSink | GC |
| --- | --- | --- | --- | --- | --- | --- | --- |
| create 1k | 14.92 | 1.13 | 0.16 | 7.02 | 1.18 | 5.31 | 0.10 |
| create 1k, Mac | 5.52 | 0.42 | 0.06 | 2.60 | 0.44 | 1.96 | |
| replace 1k | 30.04 | 1.54 | 0.29 | 12.80 | 2.01 | 13.22 | 0.16 |
| append 1k | 20.79 | 3.16 | 0.28 | 9.69 | 1.55 | 6.03 | 0.08 |
| update 10th | 4.72 | 1.20 | 0.04 | 2.96 | 0.09 | 0.39 | 0.02 |
| swap | 3.29 | 1.30 | 0.07 | 1.64 | 0.06 | 0.17 | 0.01 |
| create 1k, RowView | 29.82 | 1.34 | 0.60 | 15.57 | 1.64 | 6.26 | 4.39 |

In Node (`steps.mjs` and `ab-node.mjs`, null sink) the engine is 66% of create and the handler 11%.
The evaluator's share of create is under 10%; the engine (`buildRow`, records, place, emit) and
`DomSink` are 80%. That bounds what compiled bodies can win on the gate rows.

**Variants in Node** (`ab-node.mjs`, interleaved, 80 rounds, warm least ms, inline):

| step | base | l13 | l13s | l13n | l13i | l4 |
| --- | --- | --- | --- | --- | --- | --- |
| create 1k | 4.91 | 4.61 | 4.68 | 4.72 | 4.32 | 3.96 |
| replace 1k | 6.35 | 6.16 | 6.54 | 6.24 | 5.87 | 5.61 |
| append 1k | 5.23 | 4.92 | 4.96 | 4.99 | 4.53 | 4.29 |
| update 10th | 1.47 | 1.11 | 1.11 | 1.12 | 1.14 | 1.09 |
| swap | 1.65 | 0.84 | 0.81 | 0.81 | 0.78 | 0.76 |
| remove | 1.22 | 0.90 | 0.90 | 0.91 | 0.92 | 0.85 |

`RowView` (60 rounds): create 6.30, 6.54, 5.80 for base, `l13`, `l13i`; update 1.79, 1.29, 1.35;
swap 1.81, 0.91, 0.85. Cold first runs gain more (`steps.mjs` cold create 32.9 ms base, 27.5 ms
`l4`). The cloud jfb run (`results/jfb-cloud-1.*`, one run) shows the same shape in script time:
swap 27.3, 15.5 and 11.2 ms for base, `l13`, `l13i`; create within noise.

**Fuel (D5).** Hooks, site constants and no fuel are within noise of each other (create 4.61, 4.68,
4.72; update 1.11 each). Option A costs nothing measurable here; site constants are not needed for
speed.

**Direct DOM** (`direct-dom.mjs`, page, 25 reps): cloning the row template and setting its three
holes for 1k rows is 2.72 ms (append 2.73) against 6.49 ms of op log and `DomSink` replay in the
interpreted create, about 1.4 ms saved on the Mac (create and append), 1.2 ms on replace.

**Bundle** (spike base page, 412.6 KB minified, 134.4 KB gzipped; by module of the minified
bundle): session engine 53.0%, evaluator group (evaluate, environment, lifecycle, construct, math,
color) 22.9%, image reader (image, templates, prelude) 13.6%, `DomSink` 4.6%, value stream 3.5%,
linker and checks 2.0%, app 0.5%. Evaluator, reader and checks are 38.5%, under D9's 40%, and less
in practice because environment, math and color stay. The hand-written module is 7.9 KB minified
for `app.nx` and 4.2 KB for the row builder; spike pages are 2.0 KB gzipped above `nx-sink` because
the hooks import all internals.

**Projection to the owner's Mac** (from the 2026-12-15 baseline). Create, replace and append save
the Node warm-least delta times 0.44 (Mac over cloud for `steps.mjs` create); create 10k ten times
create's; update, swap, remove and select apply the Node ratio to the Mac script; clear saves
nothing. Ratios are total to Solid / to React:

| variant | create | replace | append | update | swap | create 10k | 7-row geomean / Solid | 9-row / Solid |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| base (`nx-sink`) | 1.19 / 1.06 | 1.25 / 1.01 | 1.14 / 1.05 | 0.67 / 1.20 | 0.78 / 0.24 | 1.16 / 0.75 | 1.175 | 1.055 |
| levels 1-3 (`l13`) | 1.18 / 1.05 | 1.25 / 1.00 | 1.14 / 1.04 | 0.60 / 1.07 | 0.63 / 0.19 | 1.15 / 0.75 | 1.164 | 1.010 |
| levels 1-3, inline records (`l13i`) | 1.17 / 1.05 | 1.24 / 1.00 | 1.13 / 1.04 | 0.61 / 1.08 | 0.61 / 0.19 | 1.14 / 0.74 | 1.159 | 1.005 |
| + level 4 (`l4`) | 1.16 / 1.04 | 1.23 / 0.99 | 1.12 / 1.03 | 0.60 / 1.06 | 0.61 / 0.19 | 1.13 / 0.74 | 1.153 | 0.999 |
| + direct DOM | 1.08 / 0.97 | 1.17 / 0.94 | 1.05 / 0.96 | 0.60 / 1.06 | 0.61 / 0.19 | 1.05 / 0.68 | 1.110 | 0.969 |

Create 1k saves 0.13 ms (`l13`), 0.26 ms (`l13i`), 0.42 ms (`l4`) and 1.81 ms (direct DOM).

**Go or no-go (D13).** No-go for levels 1 to 3 on jfb: they project create 1k 0.26 ms faster at
best (go needs 1.0 ms) and the seven-row geomean at 1.16x (go needs 1.12x). Level 4 adds 0.16 ms
(it needs 0.7 ms): not built. Gate 1 (1.10x on create, replace and append) misses for every
variant but direct DOM, which still misses replace (1.17x). The gain is real on handler-heavy rows
(update 0.78x, swap 0.46x, remove 0.75x of base script), which is the ReachMe argument of D13's
second choice, but jfb's gate rows are engine and `DomSink` work.

**Where this ends up.** Best case to Solid: about 1.16x on create and 1.15x geomean with every
compiled level; about 1.08x create, 1.17x replace, 1.05x append and 1.11x geomean with direct DOM
on top. What remains after that is the engine's own build (about 2.6 ms of create's 5.52 ms on the
Mac: row records, place, emit, adopt), replace's removal half, and clear (1.32x), which no variant
touches.

**The Mac run.** One session, nothing else running, from the repository root on this branch:

```bash
pnpm install && pnpm -r build
node packages/web/bench/jfb/spike-compiled/build.mjs
cd packages/web
node scripts/bench-jfb.mjs --runs 3 \
  --apps react,solid,nx-sink,nx-spike-base,nx-spike-l13,nx-spike-l13i,nx-spike-l4,nx-sink-rowview,nx-spike-l13i-rowview \
  --out bench/jfb/spike-compiled/results/mac-2026-12-15.json \
  --markdown bench/jfb/spike-compiled/results/mac-2026-12-15.md
node --expose-gc bench/jfb/spike-compiled/ab-node.mjs --variants base,l13,l13i,l4 --app inline \
  --rounds 80 --json bench/jfb/spike-compiled/results/mac-ab-node-inline.json
```

Read the spike columns' totals against `nx-spike-base` (the hooks' own cost) and Solid.
