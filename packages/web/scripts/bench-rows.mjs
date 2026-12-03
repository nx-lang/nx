// Runs the rows benchmark (rows-bench.js) and prints the medians next to the spike's numbers.
//
//   node scripts/bench-rows.mjs [reps]            headless Chrome through playwright-core
//   node scripts/bench-rows.mjs [reps] --jsdom    jsdom, when no browser is installed
//
// CHROME names the browser binary (default /usr/bin/google-chrome). OUT writes the results as JSON.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const reps = Number(args.find((a) => /^\d+$/.test(a)) ?? 7);
const useJsdom = args.includes("--jsdom");
const kinds = ["vanilla", "stream"];

// The spike's medians in headless Chromium (spikes/binary-runtime/results.json): its vanilla
// floor, and its Rust/wasm template core writing a binary stream that JS applied.
const spike = {
  "create 1k rows": { vanilla: [3.395, 43.955], tmpl: [3.75, 32.505] },
  "update every 10th of 1k": { vanilla: [0.155, 9.84], tmpl: [0.16, 8.715] },
  "select a row (1k)": { vanilla: [0.02, 0.02], tmpl: [0.045, 0.05] },
  "swap two rows (1k)": { vanilla: [0.065, 2.665], tmpl: [0.055, 2.825] },
  "append 1k to 1k": { vanilla: [2.925, 37.425], tmpl: [3.42, 42.005] },
  "clear 2k rows": { vanilla: [8.005, 8.08], tmpl: [8.58, 8.725] },
  "create 10k rows": { vanilla: [32.925, 390.795], tmpl: [36.35, 451.79] },
  "update every 10th of 10k": { vanilla: [1.245, 99.26], tmpl: [1.59, 98.045] },
  "select a row (10k)": { vanilla: [0.015, 0.025], tmpl: [0.14, 0.145] },
  "clear 10k rows": { vanilla: [46.385, 46.53], tmpl: [45.85, 45.965] }
};

async function inBrowser() {
  const { chromium } = await import("playwright-core");
  const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript" };
  const server = http.createServer((req, res) => {
    const name = decodeURIComponent(req.url.split("?")[0]);
    if (name === "/") {
      res.writeHead(200, { "content-type": "text/html" });
      res.end(
        '<!doctype html><meta charset="utf-8"><title>rows</title>' +
          '<script type="importmap">{"imports":{"@nx-lang/change-stream":' +
          '"/node_modules/@nx-lang/change-stream/dist/src/index.js"}}</script>' +
          '<div id="host"></div>'
      );
      return;
    }
    const file = path.join(packageDir, path.normalize(name));
    if (!file.startsWith(packageDir)) {
      res.writeHead(403);
      res.end();
      return;
    }
    fs.readFile(file, (err, data) => {
      if (err) {
        res.writeHead(404);
        res.end();
        return;
      }
      res.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
      res.end(data);
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const url = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({
    executablePath: process.env.CHROME ?? "/usr/bin/google-chrome",
    args: ["--no-sandbox"]
  });
  try {
    const page = await browser.newPage();
    page.on("pageerror", (e) => console.error("pageerror:", e));
    await page.goto(url);
    await page.evaluate(async () => {
      window.bench = await import("/scripts/rows-bench.js");
    });
    const version = browser.version();
    const snaps = {};
    for (const kind of kinds) {
      snaps[kind] = await page.evaluate((k) => window.bench.snapshot(document, k), kind);
    }
    const results = {};
    for (const kind of kinds) {
      results[kind] = await page.evaluate(([k, r]) => window.bench.run(document, k, r), [kind, reps]);
    }
    return { environment: `headless ${version}`, snaps, results };
  } finally {
    await browser.close();
    server.close();
  }
}

async function inJsdom() {
  const { JSDOM } = await import("jsdom");
  const { window } = new JSDOM('<!doctype html><div id="host"></div>', { pretendToBeVisual: true });
  const bench = await import("./rows-bench.js");
  const snaps = {};
  const results = {};
  for (const kind of kinds) {
    snaps[kind] = bench.snapshot(window.document, kind);
  }
  for (const kind of kinds) {
    results[kind] = await bench.run(window.document, kind, reps);
  }
  return { environment: `jsdom, Node ${process.version}`, snaps, results };
}

const { environment, snaps, results } = useJsdom ? await inJsdom() : await inBrowser();
const same = snaps.stream.html === snaps.vanilla.html;
console.log(
  `${environment}, median of ${reps}. Same table as vanilla: ${same}. Mirror accepted every batch (${snaps.stream.mirrorNodes} live nodes).`
);
if (!same) {
  process.exitCode = 1;
}
const f = (x) => (x === undefined ? "" : x.toFixed(3));
console.log("");
console.log(
  "| scenario | vanilla script / total | stream script / total | stream produce / decode / apply / bytes | spike vanilla | spike tmpl |"
);
console.log("| --- | --- | --- | --- | --- | --- |");
for (const name of Object.keys(results.vanilla)) {
  const v = results.vanilla[name];
  const s = results.stream[name];
  const p = s.parts ?? {};
  const k = spike[name];
  console.log(
    `| ${name} | ${f(v.script)} / ${f(v.total)} | ${f(s.script)} / ${f(s.total)} | ${f(p.produce)} / ${f(p.decode)} / ${f(p.apply)} / ${p.bytes ?? ""} | ${k.vanilla.map(f).join(" / ")} | ${k.tmpl.map(f).join(" / ")} |`
  );
}
if (process.env.OUT) {
  fs.writeFileSync(process.env.OUT, JSON.stringify({ environment, reps, results, spike }, null, 2));
}
