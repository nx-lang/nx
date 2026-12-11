// Engine steps in Node for the jfb app, inline row vs a stateless RowView component.
//   node --expose-gc steps.mjs <app.nx> [rounds]   (app.nx, app-rowview.nx or spike/app-noclass.nx)
import fs from "node:fs";
import v8 from "node:v8";
import { pathToFileURL } from "node:url";

const nx = "/home/user/nx";
const file = process.argv[2];
const rounds = Number(process.argv[3] ?? 40);
const metered = process.argv.includes("--metered");
const { prepareNxIrProgram } = await import(pathToFileURL(`${nx}/runtime/typescript/dist/src/index.js`).href);
const { startSession } = await import(
  pathToFileURL(`${nx}/runtime/typescript/dist/src/session/${metered ? "metered" : "index"}.js`).href
);
const { createNxHost, loadNxModule } = await import(pathToFileURL(`${nx}/bindings/wasm/dist/src/node.js`).href);
const { buildLabels } = await import(pathToFileURL(`${nx}/packages/web/bench/jfb/nx/labels.js`).href);

const host = createNxHost(await loadNxModule());
const artifact = host.buildProgramArtifact(fs.readFileSync(file, "utf8"), { fileName: "app.nx" });
const images = artifact.generateNxIr();
const program = prepareNxIrProgram(images[0].bytes);
artifact.dispose();

/** A sink that does nothing but learn the Command handlers' tokens and count instance ops. */
function tokenSink() {
  const types = new Map();
  const handlers = [];
  const stats = { instance: 0, create: 0, set: 0, splice: 0, ops: 0 };
  let frame;
  const scan = (v) => {
    if (v === undefined) return;
    if (v.tag === "handler") handlers.push({ token: frame.token(v.handle), action: types.get(frame.typeId(v.action)) ?? frame.typeId(v.action) });
    else if (v.tag === "list") v.items.forEach(scan);
    else if (v.tag === "record") v.fields.forEach(([, f]) => scan(f));
  };
  const n = () => {};
  return {
    handlers,
    stats,
    sink: {
      takesItems: true,
      begin: (f) => {
        frame = f;
      },
      type: (id, t) => types.set(id, t.name),
      template: (id, t) => t.tnodes.forEach((tn) => tn.statics.forEach((s) => scan(s.value))),
      root: (v) => scan(v),
      create: (node, type, fields) => {
        stats.create++;
        stats.ops++;
        fields.forEach(([, f]) => scan(f));
      },
      createOpen: n,
      instance: (base, template, values) => {
        stats.instance++;
        stats.ops++;
        values.forEach(scan);
      },
      set: () => {
        stats.set++;
        stats.ops++;
      },
      listSplice: () => {
        stats.splice++;
        stats.ops++;
      },
      listSet: n,
      listMove: n,
      itemRealize: n,
      itemIndex: n,
      itemRelease: n,
      free: n,
      end: n
    }
  };
}

function start(extra = {}) {
  const t = tokenSink();
  const session = startSession(program, { root: "Main", sink: t.sink, ...extra });
  const clicked = t.handlers.filter((h) => String(h.action).includes("Clicked"));
  // Source order: run, runlots, add, update, clear, swaprows.
  const [run, runlots, add, update, clear] = clicked;
  const act = (h, args) => {
    session.dispatchActions([{ token: h.token, action: { $type: h.action, ...args } }]);
    session.flush();
  };
  const make = (count) => {
    const { first, labels } = buildLabels(count);
    return { first, labels };
  };
  const none = { first: 0, labels: [] };
  return {
    session,
    stats: t.stats,
    create: () => act(run, make(1000)),
    append: () => act(add, make(1000)),
    update: () => act(update, none),
    clear: () => act(clear, none),
    lots: () => act(runlots, make(10000))
  };
}

const now = () => performance.now();
const steps = { create: [], replace: [], append: [], update: [], clear: [], create10k: [] };
for (let r = 0; r < rounds; r++) {
  const app = start();
  let t = now();
  app.create();
  steps.create.push(now() - t);
  t = now();
  app.create();
  steps.replace.push(now() - t);
  t = now();
  app.update();
  steps.update.push(now() - t);
  t = now();
  app.append();
  steps.append.push(now() - t);
  t = now();
  app.clear();
  steps.clear.push(now() - t);
  if (r % 4 === 0) {
    t = now();
    app.lots();
    steps.create10k.push(now() - t);
  }
  app.session.dispose();
}
const med = (a) => {
  const s = [...a].sort((x, y) => x - y);
  return s[s.length >> 1];
};
const out = {};
for (const [k, v] of Object.entries(steps)) out[k] = { min: +Math.min(...v).toFixed(2), median: +med(v).toFixed(2) };

// Retained heap of a live session of 1,000 rows, against an empty one.
function heap() {
  global.gc();
  global.gc();
  return process.memoryUsage().heapUsed;
}
const keep = [];
const base = heap();
const empty = start();
keep.push(empty);
const afterEmpty = heap();
const full = start();
full.create();
keep.push(full);
const afterFull = heap();
const opsOf = { ...full.stats };
out.heap = { emptySessionKB: Math.round((afterEmpty - base) / 1024), session1kKB: Math.round((afterFull - afterEmpty) / 1024) };
out.opsAtStartPlusCreate = opsOf;
if (metered) {
  const m = start({ meter: true });
  m.create();
  out.meter = m.session.meter?.() ?? Object.keys(m.session);
}
if (process.argv.includes("--snapshot")) {
  v8.writeHeapSnapshot(process.argv[process.argv.indexOf("--snapshot") + 1]);
}
console.log(JSON.stringify({ file, rounds, ...out }, null, 1));
