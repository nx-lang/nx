// SPIKE (add-compiled-hole-bodies D13, task 1.1): the phase split of the jfb steps in Node, null
// sink (so no DomSink), on the readable session bundle, with a CPU profile per measured step.
//
//   node --expose-gc profile-node.mjs [--variant base|l13|l4] [--app inline|rowview] [--rounds n]
//
// Run `node build.mjs` first. Prints a JSON line per step: the median ms of each phase.
import fs from "node:fs";
import { Session } from "node:inspector/promises";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

import { startApp, seededLabels } from "./driver.mjs";
import { median, moduleMap, shareSplit, splitProfile } from "./phases.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({
  options: {
    variant: { type: "string", default: "base" },
    app: { type: "string", default: "inline" },
    rounds: { type: "string", default: "15" },
    warmup: { type: "string", default: "10" },
  },
});
const runtimeDir = path.join(here, "out", "runtime");
const sessionFile = path.join(runtimeDir, "session", "index.readable.js");
const rootFile = path.join(runtimeDir, "index.js");
const { prepareNxIrProgram, $internals } = await import(pathToFileURL(rootFile).href);
const session = await import(pathToFileURL(sessionFile).href);
const { install } = await import(pathToFileURL(path.join(here, "variants.mjs")).href);
install(session.$spike, options.variant, $internals);
const image = path.join(here, "..", "build", options.app === "inline" ? "app.nxir" : "app-rowview.nxir");
const program = prepareNxIrProgram(new Uint8Array(fs.readFileSync(image)));
const labels = seededLabels(7);

const maps = moduleMap([
  [pathToFileURL(sessionFile).href, fs.readFileSync(sessionFile, "utf8")],
  [pathToFileURL(rootFile).href, fs.readFileSync(rootFile, "utf8")],
]);
const inspector = new Session();
inspector.connect();
await inspector.post("Profiler.enable");
await inspector.post("Profiler.setSamplingInterval", { interval: Number(process.env.SPIKE_INTERVAL ?? 100) });

const debug = process.env.SPIKE_DEBUG
  ? { phase: process.env.SPIKE_DEBUG, step: process.env.SPIKE_STEP ?? "create", depth: Number(process.env.SPIKE_DEPTH ?? 1), top: new Map() }
  : undefined;
const splits = { create: [], replace: [], update: [], swap: [], append: [] };
const profiled = async (key, fn) => {
  globalThis.gc?.();
  await inspector.post("Profiler.start");
  fn();
  const { profile } = await inspector.post("Profiler.stop");
  splits[key].push(splitProfile(profile, maps, { debug: debug?.step === key ? debug : undefined }));
};
const rounds = 2 * Number(options.rounds);
const wall = { create: [], replace: [], update: [], swap: [], append: [] };
const timed = async (key, fn) => {
  globalThis.gc?.();
  const t = performance.now();
  fn();
  wall[key].push(performance.now() - t);
};
for (let r = 0; r < Number(options.warmup) + rounds; r++) {
  const measure = r >= Number(options.warmup);
  const app = startApp(session, program, labels);
  const step = measure ? (r % 2 === 0 ? profiled : timed) : async (key, fn) => fn();
  await step("create", app.create);
  await step("replace", app.create);
  await step("update", app.update);
  await step("swap", app.swap);
  app.clear();
  app.create();
  await step("append", app.append);
  app.session.dispose();
}
const out = {};
for (const [key, list] of Object.entries(splits)) {
  out[key] = shareSplit(list, median(wall[key]));
}
console.log(JSON.stringify({ variant: options.variant, app: options.app, rounds, phases: out }));
if (debug !== undefined) {
  const total = [...debug.top.values()].reduce((a, b) => a + b, 0);
  console.error([...debug.top].sort((a, b) => b[1] - a[1]).slice(0, Number(process.env.SPIKE_TOP ?? 40)).map(([k, v]) => `${(v / total * 100).toFixed(1)}% ${k}`).join("\n"));
}
