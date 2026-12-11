# Lean session spike: what a stateless row component costs

A measurement spike for the lean session of `add-typescript-session` (D10 *Later*, open question 16):
stateless authored components keep no instance, and their holes become computations owned by the
nearest stateful component or loop row. Not merge-ready; nothing in the engine changed.

## The premise did not hold for the gate's app

`app.nx` already writes the row inline: the `for` body is the `tr` itself, with no `RowView`
component. So the rows in `results/2026-12-11-2.json` hold no component instance per row, and a
lean session that only expands stateless components would not move them. To measure what it would
remove, the spike measures the other way round: `app-rowview.nx` is `app.nx` with the row as a
stateless component, `<RowView row={row} selected={row.id == selected} />`, which passes the keyed
checks. Inline is what the lean session would make of it.

## Numbers (development container, x86-64 Linux, noisy and only indicative)

Engine steps in Node with a sink that does nothing (`spike/steps.mjs`), ms, least of 40 rounds warm
and of 15 rounds with `--no-opt --no-maglev` (the tier the page runs near):

| Step | Inline warm | RowView warm | Inline cold-tier | RowView cold-tier |
| --- | --- | --- | --- | --- |
| create 1k | 7.0 | 14.8 | 42.4 | 74.4 |
| replace 1k | 9.3 | 18.4 | 54.9 | 91.8 |
| append 1k | 7.7 | 16.9 | 45.6 | 75.2 |
| create 10k | 98.7 | 196.0 | 472.7 | 832.0 |
| retained heap, 1k rows | 3.69 MB | 5.73 MB | | |

The jfb harness in headless Chromium 156 (`results/2026-12-11-cloud-rowview-spike.json`, 10
iterations, one run), median ms from click to paint, script ms in brackets, and the ratio to React:

| Row | React 19 | DomSink, inline | DomSink, RowView |
| --- | --- | --- | --- |
| create 1k | 62.5 (13.8) | 69.2 (22.1) 1.11x | 78.1 (31.2) 1.25x |
| replace 1k | 69.6 (22.7) | 77.6 (29.2) 1.12x | 89.9 (38.5) 1.29x |
| append 1k | 70.5 (14.8) | 80.7 (25.1) 1.14x | 94.7 (34.7) 1.34x |
| create 10k | 823.8 (249.8) | 707.9 (189.3) 0.86x | 817.8 (309.8) 0.99x |
| JS heap after 1k | 4.68 MB | 6.57 MB | 7.85 MB |

## Where it goes

Slot census after two creates (2,000 rows, `spike/census.mjs`): inline holds 7 slots per row (the
row, the row body's leaf block, the `tr` instance, the class `if` block and its branch's body block,
and the id and label leaf blocks). RowView adds 2 more (the component and its body block) plus two
prop cells and their reader lists.

Meter totals of one create: inline `holeRun` 4,001, RowView 7,001 and `component` 1,000; the other
counts are the same. A lean session would remove the 1,000 component events and 3,000 hole runs, so
fuel and meter counts change, as D10 says: a spec change in both runtimes with the goldens written
again.

The inline row's block slots are the larger lever for the gate itself. `spike/app-noclass.nx` (a
static row class: one `if` hole, two block slots, fewer per row) retains 2.68 MB against 3.69 and
creates in 5.5 ms against 7.0 warm, about 0.5 KB per block slot.
