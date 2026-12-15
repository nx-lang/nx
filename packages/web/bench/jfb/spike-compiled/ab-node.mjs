// SPIKE (add-compiled-hole-bodies D13, tasks 1.2 to 1.6): the jfb steps of each variant in one Node
// process, interleaved round by round, null sink, so that the differences between variants are not
// the drift of a noisy machine. All variants share one session bundle (`out/runtime`): a variant is
// what is installed in its `$spike`, switched between rounds.
//
//   node --expose-gc ab-node.mjs [--variants base,l13,l13i,l4] [--app inline|rowview] [--rounds 60]
//
// Prints, per step, the median and least ms of each variant and the median's ratio to `base`.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

import { startApp, seededLabels } from "./driver.mjs";
import { median } from "./phases.mjs";
import { install } from "./variants.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({
  options: {
    variants: { type: "string", default: "base,l13,l13s,l13n,l13i" },
    app: { type: "string", default: "inline" },
    rounds: { type: "string", default: "60" },
    warmup: { type: "string", default: "10" },
    json: { type: "string" },
  },
});
const runtimeDir = path.join(here, "out", "runtime");
const root = await import(pathToFileURL(path.join(runtimeDir, "index.js")).href);
const session = await import(pathToFileURL(path.join(runtimeDir, "session", "index.js")).href);
const file = options.app === "inline" ? "app.nxir" : "app-rowview.nxir";
const program = root.prepareNxIrProgram(new Uint8Array(fs.readFileSync(path.join(here, "..", "build", file))));
const variants = options.variants.split(",");
const STEPS = ["create", "replace", "update", "swap", "select", "remove", "append", "clear"];
const samples = Object.fromEntries(variants.map((v) => [v, Object.fromEntries(STEPS.map((s) => [s, []]))]));
const labels = seededLabels(11);

function round(variant, keep) {
  install(session.$spike, variant, root.$internals);
  const app = startApp(session, program, labels);
  const time = (step, fn) => {
    const t = performance.now();
    fn();
    const ms = performance.now() - t;
    if (keep) {
      samples[variant][step].push(ms);
    }
  };
  time("create", app.create);
  time("replace", app.create);
  time("update", app.update);
  time("swap", app.swap);
  app.select(4);
  time("select", () => app.select(9));
  time("remove", () => app.remove(7));
  time("append", app.append);
  time("clear", app.clear);
  if (variant !== "base" && session.$spike.table === undefined) {
    throw new Error(`${variant}: nothing matched ${file}`);
  }
  app.session.dispose();
}

const rounds = Number(options.rounds);
for (let r = 0; r < Number(options.warmup) + rounds; r++) {
  // A different order each round, so no variant always runs after the same one.
  const order = variants.map((v, i) => variants[(i + r) % variants.length]);
  for (const variant of order) {
    if (process.env.SPIKE_GC) {
      globalThis.gc?.();
    }
    round(variant, r >= Number(options.warmup));
  }
}
const report = { app: options.app, rounds, node: process.version, steps: {} };
for (const step of STEPS) {
  report.steps[step] = {};
  const base = median(samples.base?.[step] ?? [NaN]);
  for (const variant of variants) {
    const list = samples[variant][step];
    const med = median(list);
    report.steps[step][variant] = { median: +med.toFixed(3), least: +Math.min(...list).toFixed(3), toBase: +(med / base).toFixed(3) };
  }
}
console.log(`| step | ${variants.map((v) => `${v} median (least) / base`).join(" | ")} |`);
for (const step of STEPS) {
  console.log(`| ${step} | ${variants.map((v) => {
    const s = report.steps[step][v];
    return `${s.median.toFixed(2)} (${s.least.toFixed(2)}) ${s.toBase.toFixed(2)}x`;
  }).join(" | ")} |`);
}
if (options.json !== undefined) {
  fs.writeFileSync(options.json, `${JSON.stringify(report, null, 2)}\n`);
}
