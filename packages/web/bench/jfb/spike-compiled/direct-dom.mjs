// SPIKE (add-compiled-hole-bodies D13, task 1.4): prices direct DOM, measured only. The row
// builder's DOM half written by hand: the row template's static DOM made once and cloned per row,
// as DomSink does, and the three holes (the `tr` class, the id text, the label text) set from the
// row's values straight away, with no op, no commit and no replay. The engine's records stay what
// the level 4 builder makes; this prices only what replaces the op log and DomSink's replay.
//
//   CHROME=/opt/pw-browsers/chromium node direct-dom.mjs [--reps 25]
//
// In the jfb page (`base-inline`, for its CSS and table), in one task each: create 1k rows into the
// empty `tbody`, and append 1k to 1k. Prints the median and least ms of each.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { buildPages, serve } from "./pages.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({ options: { reps: { type: "string", default: "25" }, json: { type: "string" }, "no-build": { type: "boolean" } } });
if (!options["no-build"]) {
  await buildPages({ minify: true, variants: ["base"] });
}
const { chromium } = await import("playwright-core");
const browser = await chromium.launch({ executablePath: process.env.CHROME, args: ["--js-flags=--expose-gc", "--no-sandbox"] });
const server = await serve();
const base = `http://127.0.0.1:${server.address().port}`;
const out = {};
try {
  const page = await browser.newPage();
  await page.goto(`${base}/spike-base-inline/index.html`, { waitUntil: "networkidle" });
  await page.waitForSelector("#run");
  out.result = await page.evaluate((reps) => {
    const tbody = document.querySelector("tbody");
    // The row's static DOM, once, as DomSink builds a template's.
    const tr = document.createElement("tr");
    const td = (className) => {
      const cell = document.createElement("td");
      cell.className = className;
      tr.appendChild(cell);
      return cell;
    };
    td("col-md-1").appendChild(document.createTextNode(""));
    const a = document.createElement("a");
    a.className = "lbl";
    a.appendChild(document.createTextNode(""));
    td("col-md-4").appendChild(a);
    const remove = document.createElement("a");
    remove.className = "remove";
    const span = document.createElement("span");
    span.className = "glyphicon glyphicon-remove";
    remove.appendChild(span);
    td("col-md-1").appendChild(remove);
    td("col-md-6");
    const adjectives = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint"];
    const nouns = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger"];
    let id = 1;
    const rows = (count) => {
      const made = new Array(count);
      for (let i = 0; i < count; i++) {
        made[i] = { $type: "RowData", id: id++, label: `${adjectives[i % 10]} red ${nouns[(i * 7) % 10]}` };
      }
      return made;
    };
    const selected = 0;
    /** The direct builder: one clone per row and its three holes set, appended in one go. */
    const build = (data) => {
      const fragment = document.createDocumentFragment();
      for (let i = 0; i < data.length; i++) {
        const row = data[i];
        const node = tr.cloneNode(true);
        const cls = row.id === selected ? "danger" : "";
        if (cls !== "") {
          node.className = cls;
        }
        node.firstChild.firstChild.data = String(row.id);
        node.childNodes[1].firstChild.firstChild.data = row.label;
        fragment.appendChild(node);
      }
      tbody.appendChild(fragment);
    };
    const median = (v) => [...v].sort((x, y) => x - y)[v.length >> 1];
    const create = [];
    const append = [];
    for (let r = 0; r < reps + 5; r++) {
      tbody.textContent = "";
      window.gc?.();
      const data = rows(1000);
      let t = performance.now();
      build(data);
      const c = performance.now() - t;
      const more = rows(1000);
      t = performance.now();
      build(more);
      const p = performance.now() - t;
      if (r >= 5) {
        create.push(c);
        append.push(p);
      }
    }
    tbody.textContent = "";
    return {
      create: { median: median(create), least: Math.min(...create) },
      append: { median: median(append), least: Math.min(...append) },
    };
  }, Number(options.reps));
  await page.close();
} finally {
  await browser.close();
  server.close();
}
console.log(JSON.stringify(out.result));
if (options.json !== undefined) {
  fs.writeFileSync(options.json, `${JSON.stringify(out.result, null, 2)}\n`);
}
