// The keyed js-framework-benchmark harness of design D12 (add-typescript-session): React 19, Solid
// and NX in headless Chromium, on the benchmark's nine rows, with its keyed checks, CPU slowdowns,
// warm-ups and trace-based timing.
//
//   node scripts/bench-jfb.mjs [options]
//
//   --runs <n>         full runs; a row's value is the median of its runs' medians (default 1)
//   --gate             five full runs, D12's gate run
//   --iterations <n>   measured iterations of each row (default 15; create 10k takes a third)
//   --memory <n>       memory measurements per app and run (default 5)
//   --apps <a,b>       the apps to run (react, solid, nx-wasm, nx-ts, nx-sink)
//   --rows <a,b>       the rows to run, by id (01_run1k ... 09_clear1k_x8)
//   --check            build and run the keyed checks only
//   --out <file>       the JSON result (default bench/jfb/results/<date>.json; "-" writes none)
//   --markdown <file>  also appends the markdown report to this file (a CI job summary)
//
// CHROME names the browser (default: playwright-core's Chromium). The NX apps are built first:
// `app.nx` and the `rows` corpus program compiled with `@nx-lang/sdk-wasm`, and the pages bundled
// with esbuild in production mode, so `pnpm -r build` (or at least sdk-wasm, ir-runtime and this
// package) must have run.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import zlib from "node:zlib";

import { build } from "esbuild";

const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoDir = path.resolve(packageDir, "..", "..");
const jfbDir = path.join(packageDir, "bench", "jfb");
const vendorDir = path.join(jfbDir, "vendor");
const buildDir = path.join(jfbDir, "build");

// ------------------------------------------------------------------------------------------------
// Options
// ------------------------------------------------------------------------------------------------

const argv = process.argv.slice(2);
const option = (name, fallback) => {
  const at = argv.indexOf(name);
  return at === -1 ? fallback : argv[at + 1];
};
const gate = argv.includes("--gate");
const checkOnly = argv.includes("--check");
const runs = gate ? 5 : Number(option("--runs", 1));
const iterations = Number(option("--iterations", 15));
const memoryIterations = Number(option("--memory", 5));
const date = new Date().toISOString().slice(0, 10);
const outFile = option("--out", path.join(jfbDir, "results", `${date}.json`));
const markdownFile = option("--markdown", undefined);

// ------------------------------------------------------------------------------------------------
// The apps and the rows
// ------------------------------------------------------------------------------------------------

const ALL_ROWS = [
  "01_run1k",
  "02_replace1k",
  "03_update10th1k_x16",
  "04_select1k",
  "05_swap1k",
  "06_remove-one-1k",
  "07_create10k",
  "08_create1k-after1k_x2",
  "09_clear1k_x8"
];
const CREATE_ROWS = ["01_run1k", "07_create10k"];

const APPS = [
  { key: "react", name: "React 19", path: "/react-hooks/index.html", rows: ALL_ROWS, session: true },
  { key: "solid", name: "Solid", path: "/solid/index.html", rows: ALL_ROWS, session: true },
  { key: "nx-wasm", name: "NX sdk-wasm + DomApplier", path: "/nx-wasm/index.html", rows: ALL_ROWS, session: true },
  {
    key: "nx-ts",
    name: "NX TS first build, byte path + DomApplier",
    path: "/nx-ts/index.html",
    rows: CREATE_ROWS,
    session: false
  },
  {
    key: "nx-sink",
    name: "NX TS first build, DomSink spike",
    path: "/nx-sink/index.html",
    rows: CREATE_ROWS,
    session: false
  }
];
const appFilter = option("--apps", undefined)?.split(",");
const rowFilter = option("--rows", undefined)?.split(",");
const apps = APPS.filter((app) => appFilter === undefined || appFilter.includes(app.key));

/** js-framework-benchmark's rows: label, warm-ups, CPU slowdown and its init and run steps. */
const ROWS = {
  "01_run1k": {
    label: "create 1k rows",
    warmups: 5,
    async init(page) {
      await exists(page, "#run");
      for (let i = 0; i < this.warmups; i++) {
        await click(page, "#run");
        await containsText(page, "tbody>tr:nth-of-type(1)>td:nth-of-type(1)", String(i * 1000 + 1));
        await click(page, "#clear");
        await notExists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
      }
    },
    async run(page) {
      await click(page, "#run");
      await containsText(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", String((this.warmups + 1) * 1000));
    }
  },
  "02_replace1k": {
    label: "replace all 1k rows",
    warmups: 5,
    async init(page) {
      await exists(page, "#run");
      for (let i = 0; i < this.warmups; i++) {
        await click(page, "#run");
        await containsText(page, "tbody>tr:nth-of-type(1)>td:nth-of-type(1)", String(i * 1000 + 1));
      }
    },
    async run(page) {
      await click(page, "#run");
      await containsText(page, "tbody>tr:nth-of-type(1)>td:nth-of-type(1)", String(this.warmups * 1000 + 1));
    }
  },
  "03_update10th1k_x16": {
    label: "update every 10th of 1k",
    warmups: 3,
    slowdown: 4,
    async init(page) {
      await exists(page, "#run");
      await click(page, "#run");
      await exists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
      for (let i = 0; i < this.warmups; i++) {
        await click(page, "#update");
        await containsText(page, "tbody>tr:nth-of-type(991)>td:nth-of-type(2)>a", " !!!".repeat(i + 1));
      }
    },
    async run(page) {
      await click(page, "#update");
      await containsText(page, "tbody>tr:nth-of-type(991)>td:nth-of-type(2)>a", " !!!".repeat(this.warmups + 1));
    }
  },
  "04_select1k": {
    label: "select a row",
    warmups: 5,
    slowdown: 4,
    async init(page) {
      await exists(page, "#run");
      await click(page, "#run");
      await containsText(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", "1000");
      await click(page, "tbody>tr:nth-of-type(5)>td:nth-of-type(2)>a");
      await hasClass(page, "tbody>tr:nth-of-type(5)", "danger");
      await countIs(page, "tbody>tr.danger", 1);
    },
    async run(page) {
      await click(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(2)>a");
      await hasClass(page, "tbody>tr:nth-of-type(2)", "danger");
    }
  },
  "05_swap1k": {
    label: "swap rows",
    warmups: 5,
    slowdown: 4,
    async init(page) {
      await exists(page, "#run");
      await click(page, "#run");
      await exists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
      for (let i = 0; i <= this.warmups; i++) {
        await click(page, "#swaprows");
        await containsText(page, "tbody>tr:nth-of-type(999)>td:nth-of-type(1)", i % 2 === 0 ? "2" : "999");
      }
    },
    async run(page) {
      await click(page, "#swaprows");
      const even = this.warmups % 2 === 0;
      await containsText(page, "tbody>tr:nth-of-type(999)>td:nth-of-type(1)", even ? "999" : "2");
      await containsText(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(1)", even ? "2" : "999");
    }
  },
  "06_remove-one-1k": {
    label: "remove a row",
    warmups: 5,
    slowdown: 2,
    skip: 4,
    async init(page) {
      const { warmups, skip } = this;
      await exists(page, "#run");
      await click(page, "#run");
      await exists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
      for (let i = 0; i < warmups; i++) {
        const row = warmups - i + skip;
        await containsText(page, `tbody>tr:nth-of-type(${row})>td:nth-of-type(1)`, String(row));
        await click(page, `tbody>tr:nth-of-type(${row})>td:nth-of-type(3)>a>span:nth-of-type(1)`);
        await containsText(page, `tbody>tr:nth-of-type(${row})>td:nth-of-type(1)`, String(skip + warmups + 1));
      }
      await containsText(page, `tbody>tr:nth-of-type(${skip + 1})>td:nth-of-type(1)`, String(skip + warmups + 1));
      await containsText(page, `tbody>tr:nth-of-type(${skip})>td:nth-of-type(1)`, String(skip));
      await containsText(page, `tbody>tr:nth-of-type(${skip + 2})>td:nth-of-type(1)`, String(skip + warmups + 2));
      await click(page, `tbody>tr:nth-of-type(${skip + 2})>td:nth-of-type(3)>a>span:nth-of-type(1)`);
      await containsText(page, `tbody>tr:nth-of-type(${skip + 2})>td:nth-of-type(1)`, String(skip + warmups + 3));
    },
    async run(page) {
      const { warmups, skip } = this;
      await click(page, `tbody>tr:nth-of-type(${skip})>td:nth-of-type(3)>a>span:nth-of-type(1)`);
      await containsText(page, `tbody>tr:nth-of-type(${skip})>td:nth-of-type(1)`, String(skip + warmups + 1));
    }
  },
  "07_create10k": {
    label: "create 10k rows",
    warmups: 5,
    async init(page) {
      await ROWS["01_run1k"].init.call(this, page);
    },
    async run(page) {
      await click(page, "#runlots");
      await exists(page, "tbody>tr:nth-of-type(10000)>td:nth-of-type(2)>a");
    }
  },
  "08_create1k-after1k_x2": {
    label: "append 1k to 1k",
    warmups: 5,
    async init(page) {
      await ROWS["01_run1k"].init.call(this, page);
      await click(page, "#run");
      await exists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
    },
    async run(page) {
      await click(page, "#add");
      await exists(page, "tbody>tr:nth-of-type(2000)>td:nth-of-type(1)");
    }
  },
  "09_clear1k_x8": {
    label: "clear 1k rows",
    warmups: 5,
    slowdown: 4,
    async init(page) {
      await ROWS["01_run1k"].init.call(this, page);
      await click(page, "#run");
      await containsText(page, "tbody>tr:nth-of-type(1)>td:nth-of-type(1)", String(this.warmups * 1000 + 1));
    },
    async run(page) {
      await click(page, "#clear");
      await notExists(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)");
    }
  }
};
const rows = ALL_ROWS.filter((id) => rowFilter === undefined || rowFilter.includes(id));

// ------------------------------------------------------------------------------------------------
// Page steps, as js-framework-benchmark's `playwrightAccess.ts` takes them
// ------------------------------------------------------------------------------------------------

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function retry(what, test) {
  for (let k = 0; k < 10; k++) {
    if (await test()) {
      return;
    }
    await sleep(k < 3 ? 10 : 1000);
  }
  throw new Error(`${what} failed`);
}

const exists = (page, selector) => retry(`exists ${selector}`, async () => (await page.$(selector)) !== null);
const notExists = (page, selector) => retry(`not exists ${selector}`, async () => (await page.$(selector)) === null);
const containsText = (page, selector, text) =>
  retry(`${selector} contains "${text}"`, async () => {
    const element = await page.$(selector);
    return element !== null && (await element.innerText()).includes(text);
  });
const hasClass = (page, selector, name) =>
  retry(`${selector} has class ${name}`, async () => {
    const element = await page.$(selector);
    return element !== null && (await element.evaluate((e, n) => e.classList.contains(n), name));
  });

async function countIs(page, selector, count) {
  const found = (await page.$$(selector)).length;
  if (found !== count) {
    throw new Error(`${selector}: expected ${count}, found ${found}`);
  }
}

async function click(page, selector) {
  const element = await page.$(selector);
  if (element === null) {
    throw new Error(`click ${selector}: not found`);
  }
  await element.click();
  await element.dispose();
}

// ------------------------------------------------------------------------------------------------
// Building the NX apps
// ------------------------------------------------------------------------------------------------

const gzipSize = (bytes) => zlib.gzipSync(bytes, { level: 9 }).length;

async function buildNx() {
  fs.rmSync(buildDir, { recursive: true, force: true });
  fs.mkdirSync(buildDir, { recursive: true });
  const sdkNode = path.join(repoDir, "bindings", "wasm", "dist", "src", "node.js");
  if (!fs.existsSync(sdkNode)) {
    throw new Error("bindings/wasm is not built: run `pnpm -r build` first");
  }
  const { createNxHost, loadNxModule } = await import(pathToFileURL(sdkNode).href);
  const host = createNxHost(await loadNxModule());
  const compile = (file, name) => {
    const artifact = host.buildProgramArtifact(fs.readFileSync(file, "utf8"), { fileName: name });
    try {
      const images = artifact.generateNxIr();
      if (images.length !== 1) {
        throw new Error(`${file}: expected one module, got ${images.length}`);
      }
      return images[0].bytes;
    } finally {
      artifact.dispose();
    }
  };
  fs.copyFileSync(path.join(jfbDir, "app.nx"), path.join(buildDir, "app.nx"));
  fs.writeFileSync(path.join(buildDir, "app.nxir"), compile(path.join(jfbDir, "app.nx"), "app.nx"));
  fs.writeFileSync(
    path.join(buildDir, "rows.nxir"),
    compile(path.join(repoDir, "specs", "ir-conformance", "rows", "main.nx"), "main.nx")
  );
  fs.copyFileSync(path.join(repoDir, "bindings", "wasm", "dist", "nx.wasm"), path.join(buildDir, "nx.wasm"));
  host.dispose?.();

  const alias = {
    "@nx-lang/sdk-wasm": path.join(repoDir, "bindings", "wasm", "dist", "src", "browser.js"),
    "@nx-lang/ir-runtime/session": path.join(repoDir, "runtime", "typescript", "dist", "src", "session", "index.js"),
    "@nx-lang/ir-runtime": path.join(repoDir, "runtime", "typescript", "dist", "src", "index.js"),
    "@nx-lang/web": path.join(packageDir, "dist", "src", "index.js")
  };
  const sizes = {};
  for (const entry of ["wasm", "ts", "sink", "probe"]) {
    const outfile = path.join(buildDir, `${entry}.js`);
    await build({
      entryPoints: [path.join(jfbDir, "nx", `${entry}.js`)],
      outfile,
      bundle: true,
      minify: true,
      format: "esm",
      platform: "browser",
      target: "es2022",
      define: { "process.env.NODE_ENV": '"production"' },
      alias,
      legalComments: "none",
      logLevel: "warning"
    });
    const bytes = fs.readFileSync(outfile);
    if (entry !== "probe") {
      sizes[`nx-${entry}`] = { minified: bytes.length, gzipped: gzipSize(bytes) };
    }
  }
  const wasm = fs.readFileSync(path.join(buildDir, "nx.wasm"));
  sizes["nx-wasm"].module = { bytes: wasm.length, gzipped: gzipSize(wasm) };
  for (const [key, dir] of [
    ["react", "react-hooks"],
    ["solid", "solid"]
  ]) {
    const bytes = fs.readFileSync(path.join(vendorDir, dir, "dist", "main.js"));
    sizes[key] = { minified: bytes.length, gzipped: gzipSize(bytes) };
  }
  return sizes;
}

// ------------------------------------------------------------------------------------------------
// The server
// ------------------------------------------------------------------------------------------------

const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".wasm": "application/wasm",
  ".nx": "text/plain",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".svg": "image/svg+xml",
  ".eot": "application/vnd.ms-fontobject"
};

const nxPage = (entry) =>
  '<!DOCTYPE html>\n<html lang="en">\n<head>\n<meta charset="utf-8" />\n<title>NX</title>\n' +
  '<link href="/css/currentStyle.css" rel="stylesheet"/>\n</head>\n<body>\n<div id="main"></div>\n' +
  `<script type="module" src="/build/${entry}.js"></script>\n</body>\n</html>\n`;

function serve() {
  const server = http.createServer((req, res) => {
    const name = decodeURIComponent(req.url.split("?")[0]);
    const page = /^\/nx-(wasm|ts|sink|probe)\/index\.html$/.exec(name);
    if (page !== null) {
      res.writeHead(200, { "content-type": "text/html" });
      res.end(nxPage(page[1]));
      return;
    }
    const root = name.startsWith("/build/") ? jfbDir : vendorDir;
    const file = path.join(root, path.normalize(name));
    if (!file.startsWith(root)) {
      res.writeHead(403);
      res.end();
      return;
    }
    fs.readFile(file, (error, data) => {
      if (error) {
        res.writeHead(404);
        res.end();
        return;
      }
      res.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" });
      res.end(data);
    });
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}

// ------------------------------------------------------------------------------------------------
// The keyed checks, as js-framework-benchmark's `isKeyed.ts` makes them
// ------------------------------------------------------------------------------------------------

const DETECTOR = `
window.nonKeyedDetector_reset = function() {
  window.nonKeyedDetector_tradded = [];
  window.nonKeyedDetector_trremoved = [];
};
function countDiff(list1, list2) {
  let s = new Set(list1);
  for (let o of list2) { s.delete(o); }
  return s.size;
}
window.nonKeyedDetector_instrument = function() {
  var target = document.querySelector('table.table');
  if (!target) return false;
  function filterTRInNodeList(nodeList) {
    let trs = [];
    nodeList.forEach(n => {
      if (n.tagName === 'TR') { trs.push(n); trs = trs.concat(filterTRInNodeList(n.childNodes)); }
    });
    return trs;
  }
  new MutationObserver(function(mutations) {
    mutations.forEach(function(mutation) {
      if (mutation.type === 'childList') {
        nonKeyedDetector_tradded = nonKeyedDetector_tradded.concat(filterTRInNodeList(mutation.addedNodes));
        nonKeyedDetector_trremoved = nonKeyedDetector_trremoved.concat(filterTRInNodeList(mutation.removedNodes));
      }
    });
  }).observe(target, { childList: true, attributes: true, subtree: true, characterData: true });
  return true;
};
window.nonKeyedDetector_result = function() {
  return { tradded: nonKeyedDetector_tradded.length, trremoved: nonKeyedDetector_trremoved.length,
    removedStoredTr: nonKeyedDetector_trremoved.indexOf(window.storedTr) > -1,
    newNodes: countDiff(window.nonKeyedDetector_tradded, window.nonKeyedDetector_trremoved) };
};
window.nonKeyedDetector_storeTr = function() {
  let index = document.querySelector('tr:nth-child(1)') ? 2 : 3;
  window.storedTr = document.querySelector('tr:nth-child(' + index + ')');
};
window.nonKeyedDetector_reset();
`;

/** The row markup the benchmark checks (`checkTRcorrect`); NX cannot yet write `aria-hidden`. */
async function rowMarkup(page) {
  return page.evaluate(() => {
    const tr = document.querySelector("tbody>tr:nth-of-type(1000)");
    const tags = Array.from(tr.querySelectorAll("*"), (e) => e.tagName.toLowerCase()).join(",");
    const cls = (selector, ...names) => {
      const e = tr.querySelector(selector);
      return e !== null && names.every((n) => e.classList.contains(n));
    };
    const span = tr.querySelector("td:nth-of-type(3)>a>span");
    return {
      tags: tags === "td,td,a,td,a,span,td",
      classes:
        cls("td:nth-of-type(1)", "col-md-1") &&
        cls("td:nth-of-type(2)", "col-md-4") &&
        cls("td:nth-of-type(3)", "col-md-1") &&
        cls("td:nth-of-type(3)>a>span", "glyphicon", "glyphicon-remove") &&
        cls("td:nth-of-type(4)", "col-md-6"),
      ariaHidden: span !== null && span.getAttribute("aria-hidden") === "true"
    };
  });
}

async function keyedCheck(browser, base, app) {
  const page = await browser.newPage();
  try {
    await page.goto(base + app.path, { waitUntil: "networkidle" });
    await exists(page, "#add");
    await click(page, "#add");
    await containsText(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", "1000");
    const markup = await rowMarkup(page);
    if (!app.session) {
      // A first-build column renders the page again on each click, so the detector's table goes
      // with it: the check is that a create makes every row anew, with the benchmark's markup.
      await page.evaluate(() => {
        window.firstRow = document.querySelector("tbody>tr");
      });
      await click(page, "#run");
      await containsText(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", "2000");
      const fresh = await page.evaluate(() => document.querySelector("tbody>tr") !== window.firstRow);
      return { keyed: fresh && markup.tags && markup.classes, scope: "create only", run: fresh, markup };
    }
    await page.evaluate(DETECTOR);
    await page.evaluate("window.nonKeyedDetector_instrument()");
    await page.evaluate("nonKeyedDetector_storeTr()");
    await click(page, "#swaprows");
    await containsText(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(1)", "999");
    let result = await page.evaluate("nonKeyedDetector_result()");
    const swap = result.tradded > 0 && result.trremoved > 0 && result.newNodes === 0;
    await page.evaluate("nonKeyedDetector_storeTr()");
    await page.evaluate("window.nonKeyedDetector_reset()");
    await click(page, "#run");
    await containsText(page, "tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", "2000");
    result = await page.evaluate("nonKeyedDetector_result()");
    const run = result.tradded >= 1000 && result.trremoved >= 1000;
    await page.evaluate("nonKeyedDetector_storeTr()");
    await page.evaluate("window.nonKeyedDetector_reset()");
    await containsText(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(1)", "1002");
    await click(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(3)>a>span:nth-of-type(1)");
    await containsText(page, "tbody>tr:nth-of-type(2)>td:nth-of-type(1)", "1003");
    result = await page.evaluate("nonKeyedDetector_result()");
    const remove = result.removedStoredTr;
    return { keyed: run && swap && remove && markup.tags && markup.classes, scope: "full", run, swap, remove, markup };
  } finally {
    await page.close();
  }
}

// ------------------------------------------------------------------------------------------------
// Timing from a trace, as js-framework-benchmark's `timeline.ts` reads it
// ------------------------------------------------------------------------------------------------

const JS_EVENTS = new Set([
  "EventDispatch",
  "EvaluateScript",
  "v8.evaluateModule",
  "FunctionCall",
  "TimerFire",
  "FireIdleCallback",
  "FireAnimationFrame",
  "RunMicrotasks",
  "V8.Execute"
]);

/**
 * The time from the click's event to the end of the paint that follows, in milliseconds, and the
 * script time within it: the upstream rule, which starts at the click's `EventDispatch` and ends at
 * the first `Commit` after the last click, animation frame, timer, layout or function call that
 * follows the click.
 */
function traceDuration(trace) {
  const events = JSON.parse(trace).traceEvents;
  const clicks = events.filter((e) => e.name === "EventDispatch" && e.args?.data?.type === "click");
  if (clicks.length !== 1) {
    throw new Error(`expected one click in the trace, found ${clicks.length}`);
  }
  const clickEvent = clicks[0];
  const pid = clickEvent.pid;
  const click = { ts: clickEvent.ts, end: clickEvent.ts + clickEvent.dur };
  const main = events.filter((e) => e.pid === pid && e.ph === "X" && typeof e.dur === "number");
  const kinds = new Set(["FireAnimationFrame", "TimerFire", "Layout", "FunctionCall"]);
  let startFrom = click;
  for (const e of main) {
    if (e.ts > click.end && kinds.has(e.name) && e.ts + e.dur > startFrom.end) {
      startFrom = { ts: e.ts, end: e.ts + e.dur };
    }
  }
  const commits = main.filter((e) => e.name === "Commit" && e.ts > click.end).sort((a, b) => a.ts - b.ts);
  const commit = commits.find((e) => e.ts > startFrom.end) ?? commits.at(-1);
  if (commit === undefined) {
    throw new Error("no commit after the click");
  }
  const end = commit.ts + commit.dur;
  // Script: the union of the JS events' intervals from the click to that commit.
  const intervals = main
    .filter((e) => JS_EVENTS.has(e.name) && e.ts + e.dur > click.ts && e.ts < end)
    .map((e) => [Math.max(e.ts, click.ts), Math.min(e.ts + e.dur, end)])
    .sort((a, b) => a[0] - b[0]);
  let script = 0;
  let open = null;
  for (const [from, to] of intervals) {
    if (open === null || from > open[1]) {
      if (open !== null) {
        script += open[1] - open[0];
      }
      open = [from, to];
    } else {
      open[1] = Math.max(open[1], to);
    }
  }
  if (open !== null) {
    script += open[1] - open[0];
  }
  return { total: (end - click.ts) / 1000, script: script / 1000 };
}

// ------------------------------------------------------------------------------------------------
// Measuring
// ------------------------------------------------------------------------------------------------

const CATEGORIES = ["blink.user_timing", "devtools.timeline", "disabled-by-default-devtools.timeline"];

async function measureRow(browser, base, app, id) {
  const row = ROWS[id];
  const page = await browser.newPage();
  try {
    const client = await page.context().newCDPSession(page);
    await page.goto(base + app.path, { waitUntil: "networkidle" });
    await row.init.call(row, page);
    await page.evaluate("window.gc({ type: 'major', execution: 'sync', flavor: 'last-resort' })");
    if (row.slowdown !== undefined) {
      await client.send("Emulation.setCPUThrottlingRate", { rate: row.slowdown });
    }
    await browser.startTracing(page, { screenshots: false, categories: CATEGORIES });
    await row.run.call(row, page);
    await sleep(40);
    const trace = await browser.stopTracing();
    if (row.slowdown !== undefined) {
      await client.send("Emulation.setCPUThrottlingRate", { rate: 1 });
    }
    return traceDuration(trace.toString("utf8"));
  } finally {
    await page.close();
  }
}

/** Memory after creating 1k rows: a forced collection, then `JSHeapUsedSize`, in MB. */
async function measureMemory(browser, base, app) {
  const page = await browser.newPage();
  try {
    await page.addInitScript(() => {
      new MutationObserver((_, observer) => {
        if (document.getElementById("run") !== null) {
          window.readyAt = performance.now();
          observer.disconnect();
        }
      }).observe(document, { childList: true, subtree: true });
    });
    const client = await page.context().newCDPSession(page);
    await client.send("Performance.enable");
    await page.goto(base + app.path, { waitUntil: "networkidle" });
    await exists(page, "#run");
    const ready = await page.evaluate(() => window.readyAt ?? null);
    await click(page, "#run");
    await exists(page, "tbody>tr:nth-of-type(1)>td:nth-of-type(2)>a");
    await client.send("HeapProfiler.enable");
    await client.send("HeapProfiler.collectGarbage");
    await sleep(40);
    const { metrics } = await client.send("Performance.getMetrics");
    const heap = metrics.find((m) => m.name === "JSHeapUsedSize").value / 1024 / 1024;
    const wasm = await page.evaluate(() => window.nx?.memoryBytes?.() ?? null);
    return { heap, wasm: wasm === null ? null : wasm / 1024 / 1024, ready };
  } finally {
    await page.close();
  }
}

/** Which DOM the NX app's factories built and which NX built, after creating 1k rows. */
async function factoryDom(browser, base, app) {
  const page = await browser.newPage();
  try {
    await page.goto(base + app.path, { waitUntil: "networkidle" });
    await click(page, "#run");
    await exists(page, "tbody>tr:nth-of-type(1000)");
    return await page.evaluate(() => {
      const all = Array.from(document.querySelectorAll("#main *"));
      const byFactory = all.filter((e) => e.__nxFactory !== undefined);
      const tbody = document.querySelector("tbody");
      return {
        factories: byFactory.map((e) => `${e.__nxFactory}: <${e.tagName.toLowerCase()}${e.id ? `#${e.id}` : ""}>`),
        nx: all.length - byFactory.length,
        rowElements: tbody.querySelectorAll("*").length
      };
    });
  } finally {
    await page.close();
  }
}

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};

function summary(values) {
  return { median: median(values), min: Math.min(...values), max: Math.max(...values), n: values.length };
}

// ------------------------------------------------------------------------------------------------
// The report
// ------------------------------------------------------------------------------------------------

const f = (x, digits = 1) => (x === undefined || x === null || Number.isNaN(x) ? "" : x.toFixed(digits));
const geomean = (values) => Math.exp(values.reduce((sum, v) => sum + Math.log(v), 0) / values.length);

function markdown(result) {
  const lines = [];
  const columns = Object.keys(result.apps);
  const runCount = result.protocol.runs;
  lines.push(`## js-framework-benchmark, keyed (${runCount} full run${runCount === 1 ? "" : "s"})`);
  lines.push("");
  lines.push(
    `${result.browser}; ${result.machine.cpu}, ${result.machine.cores} cores; commit ${result.commit.slice(0, 10)}; ` +
      `js-framework-benchmark ${result.vendor.commit.slice(0, 10)}. Milliseconds from the click to the end of the ` +
      "paint: median (min to max) of each row's iterations" +
      (runCount > 1 ? "; the median of the runs' medians, and the range of every iteration." : ".")
  );
  lines.push("");
  lines.push(`| row | ${columns.map((c) => result.apps[c].name).join(" | ")} |`);
  lines.push(`| --- | ${columns.map(() => "---").join(" | ")} |`);
  for (const id of result.rows) {
    const cells = columns.map((c) => {
      const r = result.apps[c].rows[id];
      return r === undefined ? "" : `${f(r.value)} (${f(r.min)} to ${f(r.max)})`;
    });
    lines.push(
      `| ${ROWS[id].label}${ROWS[id].slowdown ? ` (${ROWS[id].slowdown}x slowdown)` : ""} | ${cells.join(" | ")} |`
    );
  }
  const memoryCells = columns.map((c) => {
    const m = result.apps[c].memory;
    if (m === undefined) {
      return "";
    }
    return (
      `${f(m.heap.median, 2)} MB (${f(m.heap.min, 2)} to ${f(m.heap.max, 2)})` +
      (m.wasm !== null ? ` + ${f(m.wasm.median, 1)} MB wasm memory` : "")
    );
  });
  lines.push(`| memory after 1k rows (JS heap) | ${memoryCells.join(" | ")} |`);
  const startupCells = columns.map((c) => {
    const ready = result.apps[c].memory?.ready;
    return ready === undefined || ready === null ? "" : `${f(ready.median)} (${f(ready.min)} to ${f(ready.max)})`;
  });
  lines.push(`| startup, ms to the first button | ${startupCells.join(" | ")} |`);
  lines.push("");
  lines.push("Script time within each row's time (the trace's JavaScript events), median:");
  lines.push("");
  lines.push(`| row | ${columns.map((c) => result.apps[c].name).join(" | ")} |`);
  lines.push(`| --- | ${columns.map(() => "---").join(" | ")} |`);
  for (const id of result.rows) {
    lines.push(`| ${ROWS[id].label} | ${columns.map((c) => f(result.apps[c].rows[id]?.script.median)).join(" | ")} |`);
  }
  lines.push("");
  lines.push("Ratios of the medians:");
  lines.push("");
  const nx = columns.filter((c) => c.startsWith("nx-"));
  lines.push(`| row | ${nx.map((c) => `${result.apps[c].name} / React | / Solid`).join(" | ")} |`);
  lines.push(`| --- | ${nx.map(() => "--- | ---").join(" | ")} |`);
  for (const id of result.rows) {
    const cells = nx.map((c) => {
      const r = result.apps[c].rows[id];
      const react = result.apps.react?.rows[id];
      const solid = result.apps.solid?.rows[id];
      return r === undefined
        ? " | "
        : `${react ? f(r.value / react.value, 2) : ""} | ${solid ? f(r.value / solid.value, 2) : ""}`;
    });
    lines.push(`| ${ROWS[id].label} | ${cells.join(" | ")} |`);
  }
  lines.push("");
  if (result.gate !== undefined) {
    lines.push("Gate (D12), for the column it is judged on:");
    lines.push("");
    for (const [name, value] of Object.entries(result.gate)) {
      lines.push(`- ${name}: ${value}`);
    }
    lines.push("");
  }
  if (result.engine !== undefined) {
    const e = result.engine;
    lines.push(
      `Engine only (D13), \`rows\` \`Page\` with 1,000 rows in the page: build ${f(e.ops.median, 2)} ms ` +
        `(${f(e.ops.min, 2)} to ${f(e.ops.max, 2)}), build and batch ${f(e.batch.median, 2)} ms ` +
        `(${f(e.batch.min, 2)} to ${f(e.batch.max, 2)}); React 19's create-1k script ${f(e.reactScript, 2)} ms, ` +
        `the target half of it ${f(e.reactScript / 2, 2)} ms.`
    );
    lines.push("");
  }
  if (result.createParts !== undefined) {
    const p = result.createParts;
    const cell = (x) => `${f(x.median, 2)} (${f(x.min, 2)} to ${f(x.max, 2)})`;
    lines.push("Script of a create, by part, in the page into a detached container (ms, median (min to max)):");
    lines.push("");
    lines.push("| rows | build | build + batch | + DomApplier | build + DomSink spike |");
    lines.push("| --- | --- | --- | --- | --- |");
    for (const [rows, parts] of Object.entries(p)) {
      lines.push(
        `| ${rows} | ${cell(parts.build)} | ${cell(parts.batch)} | ${cell(parts.applier)} | ${cell(parts.sink)} |`
      );
    }
    lines.push("");
  }
  if (result.spikeEquivalence !== undefined) {
    lines.push(
      `The spike's DOM for 1k rows ${result.spikeEquivalence.same ? "equals" : "DIFFERS FROM"} DomApplier's ` +
        `(${result.spikeEquivalence.length} characters serialized).`
    );
    lines.push("");
  }
  lines.push("Sizes (minified / gzipped bytes):");
  lines.push("");
  for (const [key, size] of Object.entries(result.sizes)) {
    lines.push(
      `- ${key}: ${size.minified} / ${size.gzipped}` +
        (size.module ? `, plus nx.wasm ${size.module.bytes} / ${size.module.gzipped}` : "")
    );
  }
  lines.push("");
  if (result.factoryDom !== undefined) {
    lines.push(
      `Which DOM the NX app's factories built: ${result.factoryDom.factories.join(", ")}; NX built the other ` +
        `${result.factoryDom.nx} elements, every row's among them (${result.factoryDom.rowElements} under the tbody).`
    );
    lines.push("");
  }
  const checks = Object.entries(result.apps).map(
    ([key, app]) => `${key} ${app.keyedCheck.keyed ? "passed" : "FAILED"} (${app.keyedCheck.scope})`
  );
  lines.push(`Keyed checks: ${checks.join(", ")}.`);
  return lines.join("\n");
}

// ------------------------------------------------------------------------------------------------
// Main
// ------------------------------------------------------------------------------------------------

const sizes = await buildNx();
const server = await serve();
const base = `http://127.0.0.1:${server.address().port}`;
const { chromium } = await import("playwright-core");
const browser = await chromium.launch({
  ...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "chromium" }),
  args: ["--no-sandbox", "--window-size=1000,800", "--js-flags=--expose-gc", "--enable-benchmarking"]
});

const commit = (() => {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], { cwd: repoDir, encoding: "utf8" }).trim();
  } catch {
    return "unknown";
  }
})();
const result = {
  date,
  commit,
  browser: `headless Chromium ${browser.version()}`,
  machine: {
    cpu: os.cpus()[0]?.model ?? "unknown",
    cores: os.cpus().length,
    memoryGB: Math.round(os.totalmem() / 2 ** 30),
    platform: `${os.platform()} ${os.release()}`,
    node: process.version
  },
  vendor: JSON.parse(fs.readFileSync(path.join(vendorDir, "vendor.json"), "utf8")),
  protocol: {
    runs,
    iterations,
    create10kIterations: Math.max(1, Math.round(iterations / 3)),
    memoryIterations,
    slowdowns: Object.fromEntries(rows.filter((id) => ROWS[id].slowdown).map((id) => [id, ROWS[id].slowdown])),
    warmups: Object.fromEntries(rows.map((id) => [id, ROWS[id].warmups]))
  },
  rows,
  sizes,
  apps: {}
};

try {
  for (const app of apps) {
    const check = await keyedCheck(browser, base, app);
    console.log(`${app.key}: keyed check ${check.keyed ? "passed" : "FAILED"} (${check.scope})`, JSON.stringify(check));
    result.apps[app.key] = { name: app.name, keyedCheck: check, rows: {} };
  }
  if (!checkOnly) {
    // Runs interleave the apps, so drift on a noisy machine spreads over every column.
    const samples = {};
    for (let run = 0; run < runs; run++) {
      for (const id of rows) {
        const count = id === "07_create10k" ? result.protocol.create10kIterations : iterations;
        for (const app of apps) {
          if (!result.apps[app.key].keyedCheck.keyed || !app.rows.includes(id)) {
            continue;
          }
          const times = [];
          for (let i = 0; i < count; i++) {
            times.push(await measureRow(browser, base, app, id));
          }
          const entry = ((samples[app.key] ??= {})[id] ??= { runs: [], all: [], script: [] });
          entry.runs.push(median(times.map((t) => t.total)));
          entry.all.push(...times.map((t) => t.total));
          entry.script.push(...times.map((t) => t.script));
          console.log(`run ${run + 1} ${app.key} ${id}: median ${f(median(times.map((t) => t.total)))} ms`);
        }
      }
      for (const app of apps) {
        if (!result.apps[app.key].keyedCheck.keyed) {
          continue;
        }
        const memory = [];
        for (let i = 0; i < memoryIterations; i++) {
          memory.push(await measureMemory(browser, base, app));
        }
        const entry = ((samples[app.key] ??= {}).memory ??= { heap: [], wasm: [], ready: [] });
        entry.heap.push(...memory.map((m) => m.heap));
        entry.wasm.push(...memory.map((m) => m.wasm).filter((m) => m !== null));
        entry.ready.push(...memory.map((m) => m.ready).filter((m) => m !== null));
      }
    }
    for (const app of apps) {
      const target = result.apps[app.key];
      for (const [id, entry] of Object.entries(samples[app.key] ?? {})) {
        if (id === "memory") {
          target.memory = {
            heap: summary(entry.heap),
            wasm: entry.wasm.length === 0 ? null : summary(entry.wasm),
            ready: entry.ready.length === 0 ? null : summary(entry.ready)
          };
          continue;
        }
        const all = summary(entry.all);
        target.rows[id] = {
          value: median(entry.runs),
          runMedians: entry.runs,
          min: all.min,
          max: all.max,
          iterations: entry.all,
          script: summary(entry.script)
        };
      }
    }
    if (result.apps["nx-wasm"]?.keyedCheck.keyed) {
      result.factoryDom = await factoryDom(
        browser,
        base,
        APPS.find((a) => a.key === "nx-wasm")
      );
    }
    if (result.apps["nx-sink"] !== undefined || result.apps["nx-ts"] !== undefined) {
      const page = await browser.newPage();
      try {
        await page.goto(`${base}/nx-probe/index.html`, { waitUntil: "networkidle" });
        await page.waitForFunction(() => window.nx !== undefined);
        result.spikeEquivalence = await page.evaluate(() => window.nx.equivalence(1000));
        const engine = await page.evaluate(() => window.nx.engine(1000, 40));
        const react = result.apps.react?.rows["01_run1k"];
        result.engine = { ...engine, reactScript: react?.script.median };
        result.createParts = {
          "1k": await page.evaluate(() => window.nx.createParts(1000, 40)),
          "10k": await page.evaluate(() => window.nx.createParts(10000, 8))
        };
      } finally {
        await page.close();
      }
    }
    // The gate of D12, judged on the DomSink column: before part C2 only its create rows exist.
    const sink = result.apps["nx-sink"];
    const react = result.apps.react;
    const solid = result.apps.solid;
    if (sink !== undefined && react !== undefined && solid !== undefined) {
      const measured = rows.filter((id) => sink.rows[id] && react.rows[id] && solid.rows[id]);
      const complete = measured.length === ALL_ROWS.length;
      const perRow = measured.map((id) => `${ROWS[id].label} ${f(sink.rows[id].value / react.rows[id].value, 2)}x`);
      result.gate = {
        "1. geometric mean / Solid <= 1.35": complete
          ? f(geomean(measured.map((id) => sink.rows[id].value / solid.rows[id].value)), 2)
          : `not yet (the spike has ${measured.length} of 9 rows)`,
        "2. geometric mean / React 19 <= 1.0": complete
          ? f(geomean(measured.map((id) => sink.rows[id].value / react.rows[id].value)), 2)
          : `not yet (the spike has ${measured.length} of 9 rows)`,
        "3. no row above 1.10 x React 19": perRow.join(", "),
        "4. memory after 1k rows <= React 19's":
          sink.memory && react.memory
            ? `${f(sink.memory.heap.median, 2)} MB against ${f(react.memory.heap.median, 2)} MB ` +
              "(a first build keeps no session state)"
            : "not measured"
      };
    }
  }
} finally {
  await browser.close();
  server.close();
}

const report = markdown(result);
console.log("");
console.log(report);
if (markdownFile !== undefined) {
  fs.appendFileSync(markdownFile, `${report}\n`);
}
if (!checkOnly && outFile !== "-") {
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  fs.writeFileSync(outFile, `${JSON.stringify(result, null, 2)}\n`);
  console.log(`\nwrote ${path.relative(process.cwd(), outFile)}`);
}
const failed = Object.values(result.apps).filter((app) => !app.keyedCheck.keyed);
if (failed.length > 0) {
  console.log(`\nNot reported, keyed check failed: ${failed.map((a) => a.name).join(", ")}`);
}
