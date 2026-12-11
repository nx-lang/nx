// Slot census and meter totals for create, replace and append: node census.mjs <app.nx>...
import fs from "node:fs";
import { pathToFileURL } from "node:url";
const nx = "/home/user/nx";
const { prepareNxIrProgram } = await import(pathToFileURL(`${nx}/runtime/typescript/dist/src/index.js`).href);
const S = await import(pathToFileURL(`${nx}/runtime/typescript/dist/src/session/metered.js`).href);
const { createNxHost, loadNxModule } = await import(pathToFileURL(`${nx}/bindings/wasm/dist/src/node.js`).href);
const { buildLabels } = await import(pathToFileURL(`${nx}/packages/web/bench/jfb/nx/labels.js`).href);
const host = createNxHost(await loadNxModule());
for (const file of process.argv.slice(2)) {
  const artifact = host.buildProgramArtifact(fs.readFileSync(file, "utf8"), { fileName: "app.nx" });
  const program = prepareNxIrProgram(artifact.generateNxIr()[0].bytes);
  const handlers = []; let frame; const types = new Map();
  const scan = (v) => { if (!v) return; if (v.tag === "handler") handlers.push({ token: frame.token(v.handle), action: types.get(frame.typeId(v.action)) }); else if (v.tag === "list") v.items.forEach(scan); else if (v.tag === "record") v.fields.forEach(([, f]) => scan(f)); };
  const n = () => {};
  const sink = { takesItems: true, begin: (f) => (frame = f), type: (id, t) => types.set(id, t.name), template: (id, t) => t.tnodes.forEach((tn) => tn.statics.forEach((s) => scan(s.value))), root: scan, create: (a, b, f) => f.forEach(([, x]) => scan(x)), createOpen: n, instance: (a, b, v) => v.forEach(scan), set: n, listSplice: n, listSet: n, listMove: n, itemRealize: n, itemIndex: n, itemRelease: n, free: n, end: n };
  const session = S.startSession(program, { root: "Main", sink });
  const [run, , add] = handlers.filter((h) => String(h.action).includes("Clicked"));
  session.takeMeterReport();
  const go = (h) => { const { first, labels } = buildLabels(1000); session.dispatchActions([{ token: h.token, action: { $type: h.action, first, labels } }]); session.flush(); };
  const report = (r) => { const tot = {}; for (const s of r.sites ?? []) for (const [k, v] of Object.entries(s)) if (typeof v === "number") tot[k] = (tot[k] ?? 0) + v; return { tot, flushes: r.flushes }; };
  go(run); const createRep = report(session.takeMeterReport());
  go(run); const replaceRep = report(session.takeMeterReport());
  go(add); const appendRep = report(session.takeMeterReport());
  // census over the live tree after create(2k rows now)
  const dump = S.$session.dump(session);
  const kinds = {};
  for (const s of dump.now.live.slots) { const k = s.kind ?? Object.keys(s)[0]; kinds[k] = (kinds[k] ?? 0) + 1; }
  console.log(file, JSON.stringify({ create: createRep.tot, replace: replaceRep.tot, append: appendRep.tot, flushes: createRep.flushes, slotsWith2kRows: kinds }, null, 0));
  
  artifact.dispose();
}
