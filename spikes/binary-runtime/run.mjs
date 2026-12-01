// Serves web/ and runs the benchmark in headless Chromium.
//   node run.mjs <wasm> <rows.nxir> [reps]
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const [wasmPath, imagePath, repsArg] = process.argv.slice(2);
const reps = Number(repsArg ?? 7);
const web = path.join(path.dirname(new URL(import.meta.url).pathname), "web");
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = http.createServer((req, res) => {
  const name = req.url.split("?")[0].slice(1) || "index.html";
  const file = name === "nx_binary_runtime_spike.wasm" ? wasmPath : name === "rows.nxir" ? imagePath : path.join(web, name);
  fs.readFile(file, (err, data) => {
    if (err) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream", "cross-origin-opener-policy": "same-origin", "cross-origin-embedder-policy": "require-corp" });
    res.end(data);
  });
});
await new Promise((r) => server.listen(0, r));
const url = `http://127.0.0.1:${server.address().port}/`;
const browser = await chromium.launch();
const page = await browser.newPage();
page.on("console", (m) => console.error("console:", m.text()));
page.on("pageerror", (e) => console.error("pageerror:", e));
await page.goto(url);
await page.evaluate(() => window.ready);
const info = await page.evaluate(() => ({ compileMs: window.wasm.compileMs, loadMs: window.wasm.loadMs, wasmBytes: window.wasm.wasmBytes }));
console.log(JSON.stringify({ info }));
const kinds = (process.env.KINDS ?? "vanilla,codegen,interp,tmpl,ops,json").split(",");
const snaps = {};
for (const kind of kinds) snaps[kind] = await page.evaluate((k) => window.bench.snapshot(k, window.wasm), kind);
for (const kind of kinds) console.log(JSON.stringify({ same: kind, equal: snaps[kind] === snaps.vanilla, length: snaps[kind].length }));
if (process.env.DIFF) { fs.writeFileSync("/tmp/snap-vanilla.html", snaps.vanilla); for (const k of kinds) fs.writeFileSync(`/tmp/snap-${k}.html`, snaps[k]); }
const results = {};
for (const kind of kinds) {
  results[kind] = await page.evaluate(([k, r]) => window.bench.run(k, window.wasm, r), [kind, reps]);
  console.log(JSON.stringify({ kind, results: results[kind] }));
}
await browser.close();
server.close();
fs.writeFileSync(process.env.OUT ?? "results.json", JSON.stringify({ info, results }, null, 2));
