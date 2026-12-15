// SPIKE (add-compiled-hole-bodies D13, task 1.1): the phase split of the jfb steps in Chromium, on
// unminified pages built from source (`pages.mjs`), with a CDP CPU profile per measured step.
//
//   CHROME=/opt/pw-browsers/chromium node profile-browser.mjs [--variants base,l13] [--apps inline]
//                        [--iterations n] [--interval us] [--json file]
//
// Steps as bench-jfb.mjs takes them (its warm-ups; no CPU slowdown, so update and swap are at 1x):
// create 1k, replace 1k, append 1k to 1k, update every 10th, swap. Each phase is its share of the
// profiled script time summed over the iterations, times the median unprofiled script time of the
// same step from a trace (`traceScript`: the click's `EventDispatch`), so the profiler's own cost
// does not inflate the ms. Samples outside the page's bundle (Playwright's injected scripts) are
// left out.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { buildPages, pagesDir, serve } from "./pages.mjs";
import { PHASES, median, moduleMap, splitProfile } from "./phases.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({
  options: {
    variants: { type: "string", default: "base" },
    apps: { type: "string", default: "inline" },
    steps: { type: "string", default: "create,replace,append,update,swap" },
    iterations: { type: "string", default: "10" },
    interval: { type: "string", default: "50" },
    json: { type: "string" },
    "no-build": { type: "boolean", default: false },
  },
});
const variants = options.variants.split(",");
const apps = options.apps.split(",");
if (!options["no-build"]) {
  await buildPages({ minify: false, variants });
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function waitFor(page, fn, arg) {
  await page.waitForFunction(fn, arg, { polling: 5, timeout: 20000 });
}
const cell = (row, col) => `tbody>tr:nth-of-type(${row})>td:nth-of-type(${col})`;
const text = (selector, value) => [
  ([s, v]) => {
    const e = document.querySelector(s);
    return e !== null && e.textContent.includes(v);
  },
  [selector, value],
];
const click = async (page, selector) => {
  await page.click(selector);
};

/** The steps: warm-ups as bench-jfb.mjs, then the measured click and its done test. */
const STEPS = {
  create: {
    async init(page) {
      for (let i = 0; i < 5; i++) {
        await click(page, "#run");
        await waitFor(page, ...text(cell(1, 1), String(i * 1000 + 1)));
        await click(page, "#clear");
        await waitFor(page, () => document.querySelector("tbody>tr") === null);
      }
    },
    run: "#run",
    done: text(cell(1000, 1), "6000"),
  },
  replace: {
    async init(page) {
      for (let i = 0; i < 5; i++) {
        await click(page, "#run");
        await waitFor(page, ...text(cell(1, 1), String(i * 1000 + 1)));
      }
    },
    run: "#run",
    done: text(cell(1, 1), "5001"),
  },
  append: {
    async init(page) {
      await STEPS.create.init(page);
      await click(page, "#run");
      await waitFor(page, ...text(cell(1000, 1), "6000"));
    },
    run: "#add",
    done: [() => document.querySelector("tbody>tr:nth-of-type(2000)") !== null, null],
  },
  update: {
    async init(page) {
      await click(page, "#run");
      await waitFor(page, () => document.querySelector("tbody>tr:nth-of-type(1000)") !== null);
      for (let i = 0; i < 3; i++) {
        await click(page, "#update");
        await waitFor(page, ...text(`${cell(991, 2)}>a`, " !!!".repeat(i + 1)));
      }
    },
    run: "#update",
    done: text(`${cell(991, 2)}>a`, " !!!".repeat(4)),
  },
  swap: {
    async init(page) {
      await click(page, "#run");
      await waitFor(page, () => document.querySelector("tbody>tr:nth-of-type(1000)") !== null);
      for (let i = 0; i <= 5; i++) {
        await click(page, "#swaprows");
        await waitFor(page, ...text(cell(999, 1), i % 2 === 0 ? "2" : "999"));
      }
    },
    run: "#swaprows",
    done: text(cell(999, 1), "2"),
  },
};


/**
 * The script time of one traced click: the click's `EventDispatch`, in which the app's listener
 * dispatches and flushes synchronously (`flush: "sync"`), so the whole step's script is in it.
 */
function traceScript(trace) {
  const events = JSON.parse(trace).traceEvents;
  const clicks = events.filter((e) => e.name === "EventDispatch" && e.args?.data?.type === "click" && e.ph === "X");
  if (clicks.length !== 1) {
    throw new Error(`expected one click, found ${clicks.length}`);
  }
  return clicks[0].dur / 1000;
}

const { chromium } = await import("playwright-core");
const browser = await chromium.launch({
  executablePath: process.env.CHROME,
  args: ["--js-flags=--expose-gc", "--no-sandbox"],
});
const server = await serve();
const base = `http://127.0.0.1:${server.address().port}`;
const debug = process.env.SPIKE_DEBUG ? { phase: process.env.SPIKE_DEBUG, depth: Number(process.env.SPIKE_DEPTH ?? 3), top: new Map() } : undefined;
const report = { date: new Date().toISOString(), interval: Number(options.interval), results: {} };
/** One measured click of `step` on the page of `name`: a CPU profile's split, or a trace's script time. */
async function measure(name, step, profiling, maps) {
  const page = await browser.newPage();
  try {
    const client = await page.context().newCDPSession(page);
    await page.goto(`${base}/spike-${name}/index.html`, { waitUntil: "networkidle" });
    await page.waitForSelector("#run");
    await STEPS[step].init(page);
    await page.evaluate(() => window.gc?.());
    if (profiling) {
      await client.send("Profiler.enable");
      await client.send("Profiler.setSamplingInterval", { interval: Number(options.interval) });
      await client.send("Profiler.start");
    } else {
      await browser.startTracing(page, { categories: ["devtools.timeline", "disabled-by-default-devtools.timeline"] });
    }
    await click(page, STEPS[step].run);
    await waitFor(page, ...STEPS[step].done);
    await sleep(50);
    if (profiling) {
      const { profile } = await client.send("Profiler.stop");
      return splitProfile(profile, maps, { debug, app: `${base}/spike/${name}.js` });
    }
    return traceScript((await browser.stopTracing()).toString("utf8"));
  } finally {
    await page.close();
  }
}

try {
  for (const app of apps) {
    const names = variants.map((variant) => `${variant}-${app}`);
    const maps = Object.fromEntries(names.map((name) => [name, moduleMap([[`${base}/spike/${name}.js`, fs.readFileSync(path.join(pagesDir, `${name}.js`), "utf8")]])]));
    for (const step of options.steps.split(",")) {
      const splits = Object.fromEntries(names.map((n) => [n, []]));
      const scripts = Object.fromEntries(names.map((n) => [n, []]));
      // The variants interleaved iteration by iteration, so drift spreads over all of them.
      for (let i = 0; i < 2 * Number(options.iterations); i++) {
        for (let k = 0; k < names.length; k++) {
          const name = names[(k + i) % names.length];
          const profiling = i % 2 === 0;
          const got = await measure(name, step, profiling, maps[name]);
          (profiling ? splits : scripts)[name].push(got);
        }
      }
      for (const name of names) {
        const sum = Object.fromEntries([...PHASES, "script"].map((p) => [p, splits[name].reduce((s, x) => s + x[p], 0)]));
        const wall = median(scripts[name]);
        const out = { script: +wall.toFixed(2) };
        for (const p of PHASES) {
          out[p] = +((sum[p] / sum.script) * wall).toFixed(2);
        }
        out.profiled = +(sum.script / splits[name].length).toFixed(2);
        (report.results[name] ??= {})[step] = out;
        console.error(name, step, JSON.stringify(out));
      }
      if (debug !== undefined) {
        console.error([...debug.top].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${v.toFixed(2)} ${k}`).join("\n"));
        debug.top.clear();
      }
    }
  }
} finally {
  await browser.close();
  server.close();
}
const json = JSON.stringify(report, null, 2);
if (options.json !== undefined) {
  fs.writeFileSync(options.json, `${json}\n`);
}
console.log(json);
