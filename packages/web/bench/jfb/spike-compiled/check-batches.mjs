// SPIKE (add-compiled-hole-bodies D13, task 1.2): the jfb app's batches, fuel and meter reports
// through each variant against the interpreter's, step by step, in the guarded and the metered
// build, on the byte path (`startSession` with no sink: the batch bytes the wire carries).
//
//   node check-batches.mjs [--variants l13,l13s,l13i] [--rows 1000]
//
// The handler tokens are learned once from a session with a sink (`driver.mjs`); a program's
// tokens are the same in every session of it. Run `node build.mjs` first.
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

import { startApp, seededLabels } from "./driver.mjs";
import { install } from "./variants.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({
  options: { variants: { type: "string", default: "l13,l13s,l13n,l13i" }, rows: { type: "string", default: "1000" } },
});
const runtimeDir = path.join(here, "out", "runtime");
const root = await import(pathToFileURL(path.join(runtimeDir, "index.js")).href);
const entries = {
  guarded: await import(pathToFileURL(path.join(runtimeDir, "session", "index.js")).href),
  metered: await import(pathToFileURL(path.join(runtimeDir, "session", "metered.js")).href),
};
const count = Number(options.rows);

/** The handler tokens and action types of `program`, from a session with a sink. */
function tokensOf(session, program) {
  const seen = [];
  const app = startApp(session, program, seededLabels(1), {
    sink: { begin: () => {} },
  });
  // startApp keeps them private: run its dispatches through a wrapper that records them.
  const original = app.session.dispatchActions.bind(app.session);
  app.session.dispatchActions = (actions) => {
    seen.push(actions[0]);
    return original(actions);
  };
  app.create();
  app.append();
  app.update();
  app.clear();
  app.swap();
  app.lots();
  app.select(1);
  app.remove(1);
  app.session.dispose();
  const [run, add, update, clear, swap, lots, select] = seen;
  return { run, add, update, clear, swap, lots, row: select };
}

const digest = (bytes) => (bytes === undefined ? "none" : `${bytes.length}:${createHash("sha256").update(bytes).digest("hex").slice(0, 16)}`);

/** Runs the script on the byte path and records each step. */
function script(session, program, tokens, metered) {
  const labels = seededLabels(3);
  const live = session.startSession(program, { root: "Main" });
  const steps = [];
  const record = (name, bytes) => {
    steps.push({
      step: name,
      batch: digest(bytes),
      fuel: live.fuelSpent,
      liveNodes: live.liveNodes,
      meter: metered ? JSON.stringify(live.takeMeterReport()) : undefined,
    });
  };
  record("start", live.firstBatch);
  let created = 0;
  const act = (name, token, n) => {
    const { first, labels: made } = n === 0 ? { first: 0, labels: [] } : labels(n);
    if (n > 0) {
      created = first;
    }
    const dispatched = live.dispatchActions([{ token: token.token, action: { $type: token.action.$type, first, labels: made } }]);
    const dispatchFuel = live.fuelSpent;
    const dispatchMeter = metered ? JSON.stringify(live.takeMeterReport()) : undefined;
    record(name, live.flush());
    Object.assign(steps.at(-1), { effects: JSON.stringify(dispatched.effects ?? null), dispatchFuel, dispatchMeter });
  };
  const row = (name, offset, remove) => {
    live.dispatchActions([{ token: tokens.row.token, action: { $type: tokens.row.action.$type, id: created + offset, remove } }]);
    const dispatchFuel = live.fuelSpent;
    const dispatchMeter = metered ? JSON.stringify(live.takeMeterReport()) : undefined;
    record(name, live.flush());
    Object.assign(steps.at(-1), { dispatchFuel, dispatchMeter });
  };
  act("create", tokens.run, count);
  act("replace", tokens.run, count);
  act("update", tokens.update, 0);
  act("swap", tokens.swap, 0);
  row("select", 5, false);
  row("select again", 9, false);
  row("remove", 7, true);
  act("append", tokens.add, count);
  act("update after append", tokens.update, 0);
  act("swap after append", tokens.swap, 0);
  row("remove after append", count + 3, true);
  act("clear", tokens.clear, 0);
  act("update empty", tokens.update, 0);
  act("swap empty", tokens.swap, 0);
  act("create 10k", tokens.lots, 10 * count);
  act("clear again", tokens.clear, 0);
  live.dispose();
  return steps;
}

let failures = 0;
const summary = [];
for (const file of ["app.nxir", "app-rowview.nxir"]) {
  for (const [build, session] of Object.entries(entries)) {
    const program = root.prepareNxIrProgram(new Uint8Array(fs.readFileSync(path.join(here, "..", "build", file))));
    install(session.$spike, "base", root.$internals, { metered: build === "metered" });
    const tokens = tokensOf(session, program);
    const base = script(session, program, tokens, build === "metered");
    for (const variant of options.variants.split(",")) {
      install(session.$spike, variant, root.$internals, { metered: build === "metered" });
      const compiled = script(session, program, tokens, build === "metered");
      if (session.$spike.table === undefined) {
        throw new Error(`${variant}: no compiled module matched ${file}`);
      }
      const differences = [];
      base.forEach((expected, index) => {
        const got = compiled[index];
        for (const key of ["batch", "fuel", "dispatchFuel", "liveNodes", "meter", "dispatchMeter", "effects"]) {
          if (expected[key] !== got[key]) {
            differences.push(`${expected.step}: ${key} ${String(expected[key]).slice(0, 80)} != ${String(got[key]).slice(0, 80)}`);
          }
        }
      });
      failures += differences.length > 0 ? 1 : 0;
      summary.push({ file, build, variant, steps: base.length, same: differences.length === 0, differences: differences.slice(0, 6) });
      console.log(`${file} ${build} ${variant}: ${differences.length === 0 ? "same batches, fuel, live nodes, meter and effects" : `${differences.length} differences`}`);
      for (const line of differences.slice(0, 6)) {
        console.log(`  ${line}`);
      }
    }
    install(session.$spike, "base", root.$internals);
  }
}
fs.mkdirSync(path.join(here, "results"), { recursive: true });
fs.writeFileSync(path.join(here, "results", "check-batches.json"), `${JSON.stringify(summary, null, 2)}\n`);
process.exit(failures === 0 ? 0 : 1);
