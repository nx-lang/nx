// (scratch, not committed) CPU profile of one create-1k click in the nx-sink page, after the benchmark's warm-ups.
import fs from "node:fs"; import http from "node:http"; import path from "node:path";
import { build } from "esbuild";
const repo = "/home/user/nx"; const jfb = path.join(repo, "packages/web/bench/jfb"); const vendor = path.join(jfb, "vendor");
const out = process.argv[2] ?? "/tmp/nxbench/page/click.cpuprofile"; const entry = process.argv[3] ?? "sink"; const minify = process.argv[4] === "min";
const alias = {
  "@nx-lang/ir-runtime/session": path.join(repo, "runtime/typescript/dist/src/session", minify ? "index.js" : "index.readable.js"),
  "@nx-lang/ir-runtime": path.join(repo, "runtime/typescript/dist/src/index.js"),
  "@nx-lang/web": path.join(repo, "packages/web/dist/src/index.js"),
};
await build({ entryPoints: [path.join(jfb, "nx", `${entry}.js`)], outfile: "/tmp/nxbench/page/app.js", bundle: true, minify, format: "esm", platform: "browser", target: "es2022", define: { "process.env.NODE_ENV": '"production"' }, alias, legalComments: "none", logLevel: "warning" });
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const server = http.createServer((req, res) => {
  const name = decodeURIComponent(req.url.split("?")[0]);
  if (name === "/index.html") { res.writeHead(200, { "content-type": "text/html" }); res.end('<!DOCTYPE html><html><head><meta charset="utf-8"/><link href="/css/currentStyle.css" rel="stylesheet"/></head><body><div id="main"></div><script type="module" src="/app.js"></script></body></html>'); return; }
  const file = name === "/app.js" ? "/tmp/nxbench/page/app.js" : path.join(name.startsWith("/build/") ? jfb : vendor, path.normalize(name));
  fs.readFile(file, (error, data) => { if (error) { res.writeHead(404); res.end(); return; } res.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" }); res.end(data); });
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const { chromium } = await import("playwright-core");
const browser = await chromium.launch({ executablePath: process.env.CHROME, headless: true, args: ["--js-flags=--expose-gc"] });
const page = await browser.newPage();
await page.goto(`http://127.0.0.1:${server.address().port}/index.html`, { waitUntil: "networkidle" });
await page.waitForSelector("#run");
const wait = (sel, text) => page.waitForFunction(([s, t]) => document.querySelector(s)?.textContent === t, [sel, text]);
for (let i = 0; i < 5; i++) {
  await page.click("#run"); await wait("tbody>tr:nth-of-type(1)>td:nth-of-type(1)", String(i * 1000 + 1));
  await page.click("#clear"); await page.waitForFunction(() => document.querySelector("tbody>tr") === null);
}
const cdp = await page.context().newCDPSession(page);
await cdp.send("Profiler.enable"); await cdp.send("Profiler.setSamplingInterval", { interval: 50 });
await cdp.send("HeapProfiler.collectGarbage");
await cdp.send("Profiler.start");
const t0 = Date.now();
await page.click("#run"); await wait("tbody>tr:nth-of-type(1000)>td:nth-of-type(1)", "6000");
const { profile } = await cdp.send("Profiler.stop");
fs.writeFileSync(out, JSON.stringify(profile));
console.log("wrote", out, Date.now() - t0, "ms wall");
await browser.close(); server.close();
