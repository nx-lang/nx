/**
 * The harness's Node driver: times every step of `core.mjs` against a build of the runtime and
 * prints the report, as a table and as JSON.
 *
 *   node bench/run.mjs [--runtime <dir>] [--corpus <dir>] [--samples <n>] [--isolates <n>] [--cold <n>]
 *                      [--json <path>]
 *   node bench/run.mjs --interleave [--runtime <dir>] [--corpus <dir>] [--samples <n>] [--isolates <n>]
 *                      [--json <path>]
 *
 * `--runtime` is the directory of a built runtime, `dist/src` of this package by default, and
 * `--corpus` a checkout of `specs/ir-conformance`, this repository's by default. `--samples` is
 * how many warm samples a step gets (200), `--isolates` how many isolates a step is warmed and
 * sampled in, of which the middle one is reported (3), and `--cold` how many cold samples it gets
 * (15; 0 takes none).
 * The JSON goes to `--json`, `bench/out/bench.json` by default; `--json -` prints it in place of
 * the table. `sample.mjs` says what cold and warm mean; every call is timed in an isolate of its
 * own.
 *
 * `--interleave` measures only what `renderOnce` costs over `evaluateFunction` (the session
 * design's D13): each root that has both an `evaluate` and a `render` step, the two warmed in turn and
 * sampled in turn in one isolate, in each of `--isolates` isolates (5 there), and the ratio of
 * their medians reported as the median of the isolates' ratios with the least and the largest.
 * The table above times each step alone in an isolate of its own, where `evaluateFunction` runs
 * faster than it does in an isolate that also runs the session engine; a host that renders has
 * loaded both. Its JSON goes to `bench/out/render-ratio.json` by default.
 *
 * A step whose program the corpus lacks is not in the report, and one that calls a function the
 * runtime does not export is reported as unavailable, which is how a build from an earlier
 * revision is measured. A build whose `session` entry is there and cannot be loaded is not
 * measured at all: the command exits with 2 and says why.
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { cpus } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { corpusRoot } from "./corpus.mjs";
import { loadSide, measureCold, measureInterleaved, measureWarm, renderPairs } from "./measure.mjs";
import { formatTime, textTable } from "./report.mjs";
import { median } from "./sample.mjs";

const here = fileURLToPath(new URL(".", import.meta.url));
const { values: options } = parseArgs({
  options: {
    runtime: { type: "string", default: join(here, "../dist/src") },
    corpus: { type: "string", default: corpusRoot },
    samples: { type: "string", default: "200" },
    isolates: { type: "string" },
    cold: { type: "string", default: "15" },
    json: { type: "string" },
    interleave: { type: "boolean", default: false },
  },
});
options.isolates ??= options.interleave ? "5" : "3";
options.json ??= join(here, options.interleave ? "out/render-ratio.json" : "out/bench.json");
const count = (name, least) => {
  const value = Number(options[name]);
  if (!Number.isSafeInteger(value) || value < least) {
    throw new Error(`--${name} takes a count of at least ${least}, not ${options[name]}`);
  }
  return value;
};
const samples = count("samples", 1);
const isolates = count("isolates", 1);
const coldSamples = count("cold", 0);

const side = await loadSide(options.runtime, options.corpus);
if (side.problem !== undefined) {
  // A build with a `session` entry is timed with it: a report without its `renderOnce` rows
  // would read as a full one.
  console.error(side.problem);
  process.exit(2);
}
if (options.interleave) {
  await interleave();
  process.exit(0);
}
const loads = [];
const rows = [];
for (const { variants, name, ...row } of side.rows) {
  rows.push(row);
  if (row.unavailable !== undefined) {
    continue;
  }
  // The one cold sample of the isolate the warm times came from is for the comparison; this
  // report takes its cold times from isolates of their own, below.
  const { load, first, ...warm } = await measureWarm(side, { ...row, variants }, samples, isolates);
  Object.assign(row, warm);
  if (coldSamples > 0) {
    const { loads: loaded, ...cold } = await measureCold(side, { variants }, coldSamples);
    loads.push(...loaded);
    row.cold = cold;
  }
}

const report = {
  node: process.version,
  platform: `${process.platform} ${process.arch}`,
  cpu: cpus()[0]?.model ?? "unknown",
  runtime: side.runtimeDir,
  samples,
  isolates,
  coldSamples,
  ...(loads.length === 0 ? {} : { load: { median: median(loads), max: Math.max(...loads), samples: loads.length } }),
  steps: rows,
};

const json = `${JSON.stringify(report, undefined, 2)}\n`;
if (options.json === "-") {
  process.stdout.write(json);
} else {
  const headings = ["workload", "phase", "subject", "cold", "cold max", "warm", "p95", "limited", "p95 ", "operations", "input", "ns/op"];
  const table = textTable(
    headings,
    report.steps.map((row) => [
      row.workload,
      row.phase,
      row.calls === 1 ? row.subject : `${row.subject}, each of ${row.calls}`,
      ...(row.unavailable !== undefined
        ? [row.unavailable, "", "", "", "", "", "", "", ""]
        : [
            formatTime(row.cold?.median),
            formatTime(row.cold?.max),
            formatTime(row.unlimited.median),
            formatTime(row.unlimited.p95),
            formatTime(row.limited?.median),
            formatTime(row.limited?.p95),
            row.operations === undefined
              ? ""
              : `${row.operations}${row.recorded !== undefined && row.recorded !== row.operations ? ` (recorded ${row.recorded})` : ""}`,
            row.inputSize === undefined ? "" : String(row.inputSize),
            row.nsPerOperation === undefined ? "" : row.nsPerOperation.toFixed(1),
          ]),
    ]),
    headings.slice(3),
  );
  console.log(`@nx-lang/ir-runtime, ${report.node} on ${report.platform}, ${report.cpu}`);
  console.log(`runtime ${side.runtimeDir}`);
  if (report.load !== undefined) {
    console.log(`load, cold: median ${formatTime(report.load.median)}, largest ${formatTime(report.load.max)} of ${report.load.samples}`);
  }
  console.log(
    `warm: ${samples} samples a step, the middle of ${isolates} isolates; cold: ${coldSamples}; times are for one call, operations and input for a whole run\n`,
  );
  console.log(table);
  mkdirSync(dirname(resolve(options.json)), { recursive: true });
  writeFileSync(resolve(options.json), json);
  console.log(`\nwritten to ${resolve(options.json)}`);
}

/** The `--interleave` mode: the render and the evaluation of each root, sampled in turn in one isolate. */
async function interleave() {
  const pairs = [];
  for (const pair of renderPairs(side)) {
    pairs.push({ workload: pair.workload, subject: pair.subject, ...(await measureInterleaved(side, pair, samples, isolates)) });
  }
  const report = {
    node: process.version,
    platform: `${process.platform} ${process.arch}`,
    cpu: cpus()[0]?.model ?? "unknown",
    runtime: side.runtimeDir,
    samples,
    isolates,
    pairs,
  };
  const json = `${JSON.stringify(report, undefined, 2)}\n`;
  if (options.json === "-") {
    process.stdout.write(json);
    return;
  }
  const ratio = (value) => `${value.toFixed(2)}x`;
  const headings = ["workload", "subject", "evaluateFunction", "renderOnce", "ratio", "least", "most"];
  console.log(`@nx-lang/ir-runtime, ${report.node} on ${report.platform}, ${report.cpu}`);
  console.log(`runtime ${side.runtimeDir}`);
  console.log(
    `renderOnce over evaluateFunction, the two sampled in turn in one isolate: ${samples} samples of each, the ratio of their ` +
      `medians in each of ${isolates} isolates; the times are those of the isolate with the median ratio\n`,
  );
  console.log(
    textTable(
      headings,
      pairs.map((pair) => [
        pair.workload,
        pair.subject,
        formatTime(pair.evaluate.median),
        formatTime(pair.render.median),
        ratio(pair.ratio),
        ratio(pair.least),
        ratio(pair.most),
      ]),
      headings.slice(2),
    ),
  );
  mkdirSync(dirname(resolve(options.json)), { recursive: true });
  writeFileSync(resolve(options.json), json);
  console.log(`\nwritten to ${resolve(options.json)}`);
}
