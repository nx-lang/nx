## js-framework-benchmark, keyed (1 full run)

headless Chromium 158.0.8127.88; Intel(R) Xeon(R) Processor @ 2.30GHz, 4 cores; commit 5cfa20b24e with uncommitted changes; js-framework-benchmark c821254606. Milliseconds from the click to the end of the paint: median (min to max) of each row's iterations.

| row | React 19 | Solid | NX TS DomSink | NX TS DomSink, RowView component | NX spike base | NX spike l13 | NX spike l13i | NX spike l13i, RowView |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| create 1k rows | 83.3 (59.3 to 130.5) | 65.9 (54.4 to 95.8) | 72.4 (64.2 to 109.9) | 91.7 (72.5 to 140.1) | 79.8 (62.6 to 110.1) | 96.8 (66.6 to 106.0) | 76.7 (62.4 to 124.6) | 113.6 (72.9 to 140.9) |
| replace all 1k rows | 103.9 (75.3 to 131.8) [15/15 fb] | 93.3 (62.9 to 123.2) | 102.1 (82.5 to 144.9) | 105.7 (87.7 to 134.5) | 107.3 (79.8 to 163.3) | 94.0 (78.7 to 145.8) | 117.9 (74.2 to 150.1) | 115.0 (97.4 to 177.8) |
| update every 10th of 1k (4x slowdown) | 84.7 (55.0 to 172.8) | 69.7 (47.2 to 107.4) | 89.1 (63.5 to 133.1) | 110.7 (63.6 to 143.6) | 81.2 (57.1 to 133.0) | 85.6 (64.6 to 131.0) | 95.2 (57.8 to 149.0) | 75.9 (65.1 to 112.6) |
| select a row (4x slowdown) | 18.6 (8.3 to 24.4) [15/15 fb] | 11.9 (9.1 to 20.2) | 23.5 (14.6 to 43.1) | 29.3 (15.1 to 50.6) | 24.9 (16.9 to 35.0) | 24.2 (14.1 to 32.5) | 24.6 (12.2 to 45.0) | 26.1 (18.4 to 54.3) |
| swap rows (4x slowdown) | 396.5 (278.8 to 615.5) | 78.3 (50.6 to 95.1) | 97.2 (64.2 to 135.5) | 80.0 (46.3 to 136.2) | 80.6 (65.6 to 116.7) | 74.4 (51.6 to 107.1) | 69.5 (55.1 to 103.3) | 61.4 (51.1 to 127.4) |
| remove a row (2x slowdown) | 45.7 (33.3 to 96.4) [15/15 fb] | 42.2 (32.9 to 65.6) | 44.2 (35.8 to 77.1) | 42.6 (39.1 to 71.5) | 45.0 (36.0 to 52.6) | 41.1 (36.3 to 73.6) | 45.2 (35.4 to 65.2) | 45.0 (33.6 to 76.9) |
| create 10k rows | 769.1 (755.4 to 823.8) | 597.5 (567.1 to 813.7) | 712.6 (677.1 to 971.9) | 894.9 (744.7 to 1048.2) | 786.0 (689.5 to 848.7) | 819.5 (716.3 to 1017.9) | 724.7 (639.5 to 795.3) | 1001.4 (915.6 to 1115.3) |
| append 1k to 1k | 85.9 (67.1 to 122.2) | 77.7 (65.4 to 120.1) | 94.9 (73.5 to 138.5) | 96.9 (80.5 to 144.0) | 91.5 (77.9 to 145.1) | 88.0 (78.1 to 135.3) | 87.8 (72.5 to 111.7) | 92.1 (75.9 to 134.5) |
| clear 1k rows (4x slowdown) | 52.9 (45.1 to 99.2) [15/15 fb] | 32.8 (30.4 to 48.9) | 60.8 (43.8 to 159.7) | 57.8 (45.3 to 106.3) | 53.1 (48.1 to 79.2) | 51.4 (37.7 to 77.7) | 52.4 (46.5 to 81.2) | 57.2 (43.0 to 104.4) |
| memory after 1k rows, JS heap (MB) | 4.68 (4.68 to 4.68) | 3.04 (3.04 to 3.04) | 5.78 (5.77 to 5.78) | 6.38 (6.37 to 6.38) | 5.88 (5.87 to 5.89) | 5.87 (5.87 to 5.87) | 5.85 (5.85 to 5.86) | 6.46 (6.46 to 6.47) |
| JS heap without compiled code (MB) | 3.18 (3.18 to 3.18) | 2.11 (2.11 to 2.11) | 3.14 (3.14 to 3.15) | 3.52 (3.52 to 3.52) | 3.15 (3.15 to 3.16) | 3.16 (3.16 to 3.16) | 3.17 (3.17 to 3.17) | 3.54 (3.54 to 3.55) |
| compiled code (MB) | 0.82 (0.82 to 0.82) | 0.41 (0.41 to 0.41) | 2.06 (2.05 to 2.07) | 2.29 (2.27 to 2.29) | 2.16 (2.15 to 2.16) | 2.14 (2.14 to 2.14) | 2.14 (2.14 to 2.14) | 2.36 (2.36 to 2.37) |
| WebAssembly memory (MB) |  |  |  |  |  |  |  |  |
| measureUserAgentSpecificMemory (MB) | 4.98 (4.89 to 5.02) | 3.21 (3.13 to 3.21) | 6.36 (6.30 to 6.39) | 6.87 (6.85 to 6.94) | 7.81 (7.76 to 7.89) | 7.85 (7.79 to 7.86) | 7.86 (7.85 to 7.87) | 8.39 (8.34 to 8.42) |
| startup, ms to the first button | 48.8 (42.0 to 54.8) | 31.1 (26.3 to 37.3) | 81.2 (57.3 to 84.0) | 64.1 (58.8 to 78.6) | 78.3 (64.6 to 99.7) | 77.5 (68.7 to 100.2) | 102.4 (98.8 to 132.6) | 85.0 (66.5 to 90.6) |

NX's row clicks: `DataTable` takes every row's click with one delegated `listen` on the table, and its `args` reads the row's id from the row's first cell and the kind of click from the link's class, in the app's factory, where React's and Solid's apps bind each row's id through the framework. Upstream marks that as manual event delegation in an implementation's notes; NX elements cannot carry a handler or a `data-id` yet.

`[k/n fb]`: in k of the cell's n iterations no commit followed the trace's last frame, timer, layout or function call, and the time ends at the last commit after the click, as upstream then takes it.

Script time within each row's time (the trace's JavaScript events), median:

| row | React 19 | Solid | NX TS DomSink | NX TS DomSink, RowView component | NX spike base | NX spike l13 | NX spike l13i | NX spike l13i, RowView |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| create 1k rows | 18.7 | 8.7 | 18.6 | 35.4 | 21.8 | 24.1 | 20.0 | 35.2 |
| replace all 1k rows | 35.2 | 18.1 | 38.0 | 41.6 | 35.6 | 35.2 | 37.1 | 51.6 |
| update every 10th of 1k | 16.7 | 4.5 | 29.9 | 38.7 | 28.3 | 24.3 | 27.3 | 20.1 |
| select a row | 7.1 | 1.7 | 11.6 | 17.1 | 14.2 | 12.4 | 13.3 | 15.1 |
| swap rows | 59.3 | 3.3 | 33.5 | 21.6 | 27.3 | 15.5 | 11.2 | 12.5 |
| remove a row | 4.0 | 1.1 | 8.3 | 8.6 | 8.1 | 7.5 | 7.8 | 7.4 |
| create 10k rows | 207.6 | 53.6 | 171.5 | 262.4 | 174.3 | 161.4 | 155.1 | 261.6 |
| append 1k to 1k | 18.9 | 8.2 | 26.5 | 31.7 | 25.2 | 22.7 | 21.7 | 26.2 |
| clear 1k rows | 46.6 | 26.6 | 53.8 | 50.2 | 46.7 | 45.0 | 45.4 | 50.0 |

Ratios of the medians:

| row | NX TS DomSink / React | / Solid | NX TS DomSink, RowView component / React | / Solid | NX spike base / React | / Solid | NX spike l13 / React | / Solid | NX spike l13i / React | / Solid | NX spike l13i, RowView / React | / Solid |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| create 1k rows | 0.87 | 1.10 | 1.10 | 1.39 | 0.96 | 1.21 | 1.16 | 1.47 | 0.92 | 1.16 | 1.36 | 1.72 |
| replace all 1k rows | 0.98 | 1.09 | 1.02 | 1.13 | 1.03 | 1.15 | 0.90 | 1.01 | 1.13 | 1.26 | 1.11 | 1.23 |
| update every 10th of 1k | 1.05 | 1.28 | 1.31 | 1.59 | 0.96 | 1.17 | 1.01 | 1.23 | 1.12 | 1.37 | 0.90 | 1.09 |
| select a row | 1.26 | 1.97 | 1.57 | 2.46 | 1.34 | 2.09 | 1.30 | 2.02 | 1.32 | 2.06 | 1.40 | 2.19 |
| swap rows | 0.25 | 1.24 | 0.20 | 1.02 | 0.20 | 1.03 | 0.19 | 0.95 | 0.18 | 0.89 | 0.15 | 0.78 |
| remove a row | 0.97 | 1.05 | 0.93 | 1.01 | 0.99 | 1.07 | 0.90 | 0.97 | 0.99 | 1.07 | 0.98 | 1.07 |
| create 10k rows | 0.93 | 1.19 | 1.16 | 1.50 | 1.02 | 1.32 | 1.07 | 1.37 | 0.94 | 1.21 | 1.30 | 1.68 |
| append 1k to 1k | 1.10 | 1.22 | 1.13 | 1.25 | 1.06 | 1.18 | 1.02 | 1.13 | 1.02 | 1.13 | 1.07 | 1.18 |
| clear 1k rows | 1.15 | 1.85 | 1.09 | 1.76 | 1.00 | 1.62 | 0.97 | 1.56 | 0.99 | 1.60 | 1.08 | 1.74 |

Heap, NX against NX (speed-up-lean-rows' gate 2): NX TS DomSink, RowView component / NX TS DomSink 1.119x without compiled code (3.52 against 3.14 MB), 1.105x by `JSHeapUsedSize`.

Gate (D12), for the column it is judged on:

- 1. geometric mean / Solid <= 1.35: 1.30
- 2. geometric mean / React 19 <= 1.0: 0.88
- 3. no row above 1.10 x React 19: create 1k rows 0.87x, replace all 1k rows 0.98x, update every 10th of 1k 1.05x, select a row 1.26x, swap rows 0.25x, remove a row 0.97x, create 10k rows 0.93x, append 1k to 1k 1.10x, clear 1k rows 1.15x
- 4. memory after 1k rows <= React 19's: JS heap 5.78 MB against 4.68 MB (the page's live session)

Engine only (D13), `rows` `Page` with 1,000 rows in the page: build 16.94 ms (9.70 to 33.81), build and batch 13.81 ms (10.07 to 29.90); React 19's create-1k script 18.71 ms, the target half of it 9.36 ms.

Script of a create, by part, in the page into a detached container (ms, median (min to max)):

| rows | build | build + batch | + DomApplier | build + part H's spike | build + DomSink |
| --- | --- | --- | --- | --- | --- |
| 1k | 6.84 (4.49 to 18.74) | 6.52 (4.80 to 23.46) | 16.33 (11.00 to 33.55) | 12.81 (10.05 to 30.35) | 12.85 (8.24 to 29.39) |
| 10k | 87.30 (64.93 to 120.94) | 91.54 (61.38 to 174.05) | 165.61 (135.09 to 267.20) | 151.15 (130.17 to 185.73) | 140.60 (117.34 to 170.91) |

A sink's own time is its column less the build's: 1k spike 5.97 ms, DomSink 6.01 ms; 10k spike 63.86 ms, DomSink 53.31 ms.

The first build's DOM for 1k rows: part H's spike's equals DomApplier's, and DomSink's equals it (232990 characters serialized).

Sizes (minified / gzipped bytes):

- nx-wasm: 69487 / 20540, plus nx.wasm 6667955 / 2265509
- nx-ts: 412238 / 133767
- nx-sink: 405859 / 132310
- nx-sink-rowview: 405894 / 132329
- nx-spike-base: 412597 / 134352
- nx-spike-base-rowview: 412632 / 134371
- nx-spike-l13: 412596 / 134354
- nx-spike-l13-rowview: 412631 / 134373
- nx-spike-l13i: 412597 / 134353
- nx-spike-l13i-rowview: 412632 / 134373
- react: 194643 / 61195
- solid: 11563 / 4812
- vanilla: 9486 / 2523
- effect-ui: 184657 / 63175

Memory, after a forced collection: the JS heap is `JSHeapUsedSize`, which leaves out DOM and WebAssembly memory; `measureUserAgentSpecificMemory()` is js-framework-benchmark's measure at the pinned commit (empty where it did not settle), and does not count the WebAssembly memory reported beside it. With several runs each value is the median of the runs' medians. The heap without compiled code is the sum of the self sizes of a heap snapshot taken at once after `JSHeapUsedSize` is read, less its `code` nodes (bytecode and machine code, which move with what V8 chose to optimize) and its `native` ones (Blink's, outside the JS heap): NX against NX compares it (speed-up-lean-rows' gates 2 and 4), and NX against React compares `JSHeapUsedSize`.

The NX app's `tbody` and rows are intrinsic elements: NX's own list operations (DomApplier's, or DomSink's) insert, move and remove the `tr`s, and no factory places a row. The `DataTable` factory makes the `table` around the `tbody` and takes the rows' clicks with one `listen`, and each `Command` factory makes a top-bar button that listens for its click; both are delegated to one capture-phase listener per event type at the container. Each NX column holds one session for the whole page and flushes after each dispatch.

Keyed checks: react passed (full), solid passed (full), nx-sink passed (full), nx-sink-rowview passed (full), nx-spike-base passed (full), nx-spike-l13 passed (full), nx-spike-l13i passed (full), nx-spike-l13i-rowview passed (full). Upstream's `aria-hidden="true"` on the remove glyph is not required of nx-sink, nx-sink-rowview, nx-spike-base, nx-spike-l13, nx-spike-l13i, nx-spike-l13i-rowview: NX's parser does not yet take a hyphenated attribute name.
