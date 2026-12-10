/**
 * Measuring one build of the runtime against one checkout of the corpus, in Node: what `run.mjs`
 * does for one side and `compare.mjs` for two.
 */
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { buildSteps, stepName, storedStates } from "./core.mjs";
import { loadCorpus } from "./corpus.mjs";
import { loadRuntime } from "./runtime.mjs";
import { inFreshIsolate, median } from "./sample.mjs";

/**
 * The pairs the interleaved measurement takes: for each workload and subject of `side` that has
 * both an `evaluate` row and a `render` row, `{ workload, subject, evaluate, render }`, the two
 * being the indices of the steps with no limits. A pair one of whose rows this build cannot run is
 * left out.
 */
export function renderPairs(side) {
  const unlimited = (row) => row.variants.find(({ variant }) => variant === "unlimited")?.index;
  const pairs = [];
  for (const render of side.rows.filter((row) => row.phase === "render")) {
    const evaluate = side.rows.find(
      (row) => row.phase === "evaluate" && row.workload === render.workload && row.subject === render.subject,
    );
    if (evaluate === undefined || evaluate.unavailable !== undefined || render.unavailable !== undefined) {
      continue;
    }
    pairs.push({ workload: render.workload, subject: render.subject, evaluate: unlimited(evaluate), render: unlimited(render) });
  }
  return pairs;
}

/**
 * One pair of {@link renderPairs} measured interleaved: in each of `isolates` fresh isolates the
 * evaluation and the render are warmed in turn, a window of each, and then sampled in turn, one
 * sample of each, so each is optimized and timed in an isolate that runs the other, as a host's
 * does, and whatever drifts falls on both.
 * Resolves to `{ ratio, least, most, ratios, evaluate, render }`: the median, the least and the
 * largest of the isolates' ratios of the render's median to the evaluation's, every ratio in the
 * order taken, and the two timings of the isolate whose ratio is the median one.
 */
export async function measureInterleaved(side, pair, samples, isolates) {
  const runs = [];
  for (let isolate = 0; isolate < isolates; isolate += 1) {
    const { timings } = await inFreshIsolate({ kind: "warm", indices: [pair.evaluate, pair.render], samples, together: true }, side.isolate);
    runs.push({ evaluate: timings[0], render: timings[1], ratio: timings[1].median / timings[0].median });
  }
  const ratios = runs.map(({ ratio }) => ratio);
  const middle = [...runs].sort((left, right) => left.ratio - right.ratio)[(runs.length - 1) >> 1];
  return {
    ratio: median(ratios),
    least: Math.min(...ratios),
    most: Math.max(...ratios),
    ratios,
    evaluate: middle.evaluate,
    render: middle.render,
  };
}

/**
 * A side to measure: the build in `runtimeDir` and the corpus in `corpusDir`, with the calls it
 * can make as `rows`. A row is one call, `{ name, workload, phase, subject, programs, calls }`,
 * whose variants are the steps of that name; it has `unavailable`, a reason, when this build does
 * not export a function the call needs. A program the corpus lacks has no rows. `problem` is set
 * when the build has a `session` entry that could not be loaded: its `renderOnce` rows are then
 * unavailable, and the caller decides whether that is a failure. A build with no `session` entry
 * has no `problem`.
 */
export async function loadSide(runtimeDir, corpusDir) {
  const runtimeUrl = pathToFileURL(join(resolve(runtimeDir), "index.js")).href;
  const { runtime, problem } = await loadRuntime(runtimeUrl);
  const corpus = loadCorpus(resolve(corpusDir));
  // The stored states are made once, here, and passed to every isolate: a host that resumes a
  // component read its state from storage and did not dispatch to make it.
  const resumes = ["initializeComponent", "dispatchComponentActions"].every((name) => typeof runtime[name] === "function");
  const stored = resumes ? storedStates(runtime, corpus) : undefined;
  const rows = new Map();
  for (const [index, step] of buildSteps(runtime, corpus, stored).entries()) {
    const name = stepName(step);
    if (!rows.has(name)) {
      rows.set(name, {
        name,
        workload: step.workload,
        phase: step.phase,
        subject: step.subject,
        programs: step.programs,
        calls: step.divisor,
        variants: [],
      });
    }
    const row = rows.get(name);
    row.variants.push({ index, variant: step.variant, recorded: step.recorded });
    const lacks = step.requires.find((required) => typeof runtime[required] !== "function");
    if (lacks !== undefined) {
      row.unavailable = `the runtime has no ${lacks}`;
    }
  }
  return {
    runtimeDir: resolve(runtimeDir),
    isolate: { runtimeUrl, corpus, stored },
    rows: [...rows.values()],
    ...(problem === undefined
      ? {}
      : { problem: `The session entry of ${resolve(runtimeDir)} could not be loaded: ${problem}. Build @nx-lang/value-stream where the build resolves it.` }),
  };
}

/**
 * The warm times of one row, its variants sampled together in an isolate of their own:
 * `{ unlimited, limited, operations, inputSize, recorded, nsPerOperation, load, first }`. The
 * four after `limited` are from the variant with limits, where the row has one and the corpus
 * records a count; `load` and `first` are that isolate's cold times, of loading the runtime module
 * and of the first call of the variant with no limits. With `isolates` above 1 the row is timed
 * in that many isolates, one after another, and the times are those of the isolate whose median
 * for the first variant is the middle one.
 */
export async function measureWarm(side, row, samples, isolates = 1) {
  const task = { kind: "warm", indices: row.variants.map(({ index }) => index), samples };
  const runs = [];
  for (let isolate = 0; isolate < isolates; isolate += 1) {
    runs.push(await inFreshIsolate(task, side.isolate));
  }
  runs.sort((left, right) => left.timings[0].median - right.timings[0].median);
  const { load, first, timings, usages } = runs[(runs.length - 1) >> 1];
  const measured = { load, first };
  for (const [position, { variant, recorded }] of row.variants.entries()) {
    measured[variant] = timings[position];
    if (variant === "limited") {
      const { operations, inputSize } = usages[position];
      Object.assign(measured, { operations, inputSize }, recorded === undefined ? {} : { recorded });
      if (operations > 0) {
        measured.nsPerOperation = (measured.unlimited.median * row.calls * 1e6) / operations;
      }
    }
  }
  return measured;
}

/**
 * The cold time of one row, the first call of its variant with no limits in each of `samples`
 * fresh isolates: `{ median, max, samples, loads }`, where `loads` are the times the runtime
 * module took to load in those isolates.
 */
export async function measureCold(side, row, samples) {
  const { index } = row.variants.find(({ variant }) => variant === "unlimited");
  const firsts = [];
  const loads = [];
  for (let sample = 0; sample < samples; sample += 1) {
    const { load, first } = await inFreshIsolate({ kind: "cold", index }, side.isolate);
    loads.push(load);
    firsts.push(first);
  }
  return { median: median(firsts), max: Math.max(...firsts), samples, loads };
}
