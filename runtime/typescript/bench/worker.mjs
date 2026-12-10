/**
 * One isolate of the harness: loads the runtime module, builds the steps, and does the one task
 * it was started for, which `inFreshIsolate` of `sample.mjs` describes. A step is made ready
 * before its first call is timed: a host's first request also prepares and links before it
 * evaluates.
 */
import { parentPort, workerData } from "node:worker_threads";

import { buildSteps } from "./core.mjs";
import { loadRuntime } from "./runtime.mjs";
import { sampleWarm } from "./sample.mjs";

const { task, runtimeUrl, corpus, stored } = workerData;

// The load time is the root entry's, which is what every host loads; the session entry is loaded
// after it and outside it.
const loading = performance.now();
await import(runtimeUrl);
const load = performance.now() - loading;
const { runtime } = await loadRuntime(runtimeUrl);
const steps = buildSteps(runtime, corpus, stored);

if (task.kind === "cold") {
  const step = steps[task.index];
  step.ready();
  const starting = performance.now();
  (step.first ?? step.run)();
  parentPort.postMessage({ load, first: performance.now() - starting });
} else {
  const picked = task.indices.map((index) => steps[index]);
  // The first call of the first step is this isolate's cold sample, taken before anything warms.
  picked[0].ready();
  const starting = performance.now();
  (picked[0].first ?? picked[0].run)();
  const first = performance.now() - starting;
  const timings = sampleWarm(picked, task.samples, task.together === true);
  parentPort.postMessage({ load, first, timings, usages: picked.map((step) => step.run()) });
}
