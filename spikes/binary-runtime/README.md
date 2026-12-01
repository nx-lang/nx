# Binary runtime spike

A measurement spike for the "Design a binary-data NX runtime" discussion. Not part of the build.

- `rows.nx`: the benchmark page (a js-framework-benchmark style table).
- `core/`: a wasm module (its own Cargo workspace) holding today's `nx-ir-runtime`, the rows,
  a value differ that writes a binary mutation stream (`src/ops.rs`), and a hand-written
  template-with-holes core that writes the same stream.
- `web/bench.js`: the stream applier, a JSON differ, a plain-JS baseline and the harness.
- `run.mjs`: serves `web/` and runs the benchmark in headless Chromium.
- `results.json`: the run reported in the thread (medians of 9, ms).

```sh
nxlang codegen spikes/binary-runtime/rows.nx --target nx-ir -o /tmp/rows
cd spikes/binary-runtime/core && cargo build --release --lib --target wasm32-unknown-unknown
cd .. && node run.mjs core/target/wasm32-unknown-unknown/release/nx_binary_runtime_spike.wasm /tmp/rows/rows.nxir 9
```

The static-structure census is `crates/nx-ir-runtime/examples/census.rs`, built with the
runtime's spike-only `census` feature:

```sh
cargo run --release -p nx-ir-runtime --features census --example census -- <images-dir> <entry> component root [settings-script.json]
```
