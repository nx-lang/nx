/**
 * The session engine's steps on the keyed js-framework-benchmark app (`packages/web/bench/jfb`),
 * in Node with a sink that does nothing, so the time is the engine's alone: no op log replay, no
 * DOM. Each app is timed in a warm tier and a cold one (`--no-opt --no-maglev`, the tier a page's
 * first clicks run near), each in a child process of its own, and its retained heap and live-tree
 * census are read once.
 *
 *   node bench/steps.mjs [--repository <dir>] [--runtime <dir>] [--app <name=file>]...
 *                        [--rounds <n>] [--cold-rounds <n>] [--heap-runs <n>] [--json <path>]
 *
 * The apps are `inline`, `app.nx`, whose row is the `tr` written in the `for` body, `rowview`,
 * `app-rowview.nx`, whose row is a stateless `RowView` component, and `rowprop`,
 * `bench/steps-rowprop.nx`, whose `RowView` is given the selection itself, so that a selection
 * changes every row's prop computation and two rows' class; `--app name=file` replaces them
 * (`bench/steps-noclass.nx` is `app.nx` with a static row class, which prices the class hole, and
 * `bench/steps-rowchain.nx` gives the selection through two levels of each row). Each
 * is compiled with `cargo run -p nx-cli` in `--repository`, this checkout by default, and run on
 * the built runtime in `--runtime`, `<repository>/runtime/typescript/dist/src` by default: naming
 * another checkout measures that revision's compiler and runtime with this script. A round starts
 * a session, then creates 1k rows, replaces them, updates every tenth, appends 1k and clears; every
 * fourth round also creates 10k. The report gives the least and the median of each step over
 * `--rounds` (40) warm rounds and `--cold-rounds` (15) cold ones, in ms.
 *
 * The heap is what a started session holds once it has 1k rows, over an empty one, after two
 * collections, read once after the warm rounds. One reading is two-moded on the owner's Mac (about
 * 1.63 or 2.15 MB for `rowview`; speed-up-lean-rows, As built part 7), so the heap is read in
 * `--heap-runs` (5) warm child processes of their own, the timed one and others that run the same
 * warm rounds untimed, and the report gives the median of the readings, with each one in the JSON
 * (`heap.samples`). The census is the live tree after one create (1,000 rows), from `$session.census`
 * where the metered build has it, and otherwise by slot kind from `$session.dump`; with it, the
 * meter totals of that create. The JSON goes to `--json`, `bench/out/steps.json` by default, or is
 * printed in place of the table with `--json -`.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const here = fileURLToPath(new URL(".", import.meta.url));
const checkout = resolve(here, "../../..");
const { values: options } = parseArgs({
  options: {
    repository: { type: "string", default: checkout },
    runtime: { type: "string" },
    app: { type: "string", multiple: true },
    rounds: { type: "string", default: "40" },
    "cold-rounds": { type: "string", default: "15" },
    "heap-runs": { type: "string", default: "5" },
    json: { type: "string", default: join(here, "out/steps.json") },
    child: { type: "string" },
  },
});
options.repository = resolve(options.repository);
if (!(Number.isInteger(Number(options["heap-runs"])) && Number(options["heap-runs"]) >= 1)) {
  throw new Error(`--heap-runs takes a whole count of 1 or more, not ${options["heap-runs"]}`);
}
options.runtime = resolve(options.runtime ?? join(options.repository, "runtime/typescript/dist/src"));

/** The members of a meter site that name it rather than count its events. */
const SITE_KEYS = new Set(["template", "hole", "node"]);

if (options.child !== undefined) {
  await child(JSON.parse(options.child));
} else {
  await parent();
}

async function parent() {
  const jfb = join(checkout, "packages/web/bench/jfb");
  const apps = (options.app ?? [`inline=${join(jfb, "app.nx")}`, `rowview=${join(jfb, "app-rowview.nx")}`, `rowprop=${join(here, "steps-rowprop.nx")}`]).map((entry) => {
    const at = entry.indexOf("=");
    if (at < 1) {
      throw new Error(`--app takes name=file, not ${entry}`);
    }
    return { name: entry.slice(0, at), file: resolve(entry.slice(at + 1)) };
  });
  const dir = mkdtempSync(join(tmpdir(), "nx-steps-"));
  const report = { repository: options.repository, runtime: options.runtime, node: process.version, apps: {} };
  try {
    for (const app of apps) {
      const image = compile(app.file, dir, app.name);
      const run = (flags, rounds, extra) =>
        JSON.parse(
          execFileSync(
            process.execPath,
            ["--expose-gc", ...flags, fileURLToPath(import.meta.url), "--runtime", options.runtime, "--child",
              JSON.stringify({ image, rounds, ...extra })],
            { encoding: "utf8", maxBuffer: 1 << 26 },
          ),
        );
      const warm = run([], Number(options.rounds), { heap: true, census: true });
      const cold = run(["--no-opt", "--no-maglev"], Number(options["cold-rounds"]), {});
      // The heap's other readings, each after the same warm rounds in a process of its own.
      const samples = [warm.heap];
      for (let reading = 1; reading < Number(options["heap-runs"]); reading++) {
        samples.push(run([], Number(options.rounds), { heap: true }).heap);
      }
      report.apps[app.name] = { file: app.file, warm: warm.steps, cold: cold.steps, heap: heapOf(samples), census: warm.census, meter: warm.meter };
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (options.json === "-") {
    console.log(JSON.stringify(report, null, 2));
    return;
  }
  mkdirSync(dirname(options.json), { recursive: true });
  writeFileSync(options.json, `${JSON.stringify(report, null, 2)}\n`);
  const names = Object.keys(report.apps);
  const head = ["step", ...names.flatMap((name) => [`${name} warm`, `${name} cold`])];
  const rows = [["create 1k", "create"], ["replace 1k", "replace"], ["update", "update"], ["select", "select"], ["append 1k", "append"], ["clear", "clear"], ["create 10k", "create10k"]].map(
    ([label, key]) => [label, ...names.flatMap((name) => [report.apps[name].warm[key], report.apps[name].cold[key]].map((s) => (s === undefined ? "" : `${s.min} (${s.median})`)))],
  );
  rows.push(["heap, 1k rows", ...names.flatMap((name) => [`${(report.apps[name].heap.session1kKB / 1024).toFixed(2)} MB`, ""])]);
  console.log(
    `ms, least (median); ${options.rounds} warm rounds, ${options["cold-rounds"]} cold (--no-opt --no-maglev); `
      + `the heap the median of ${options["heap-runs"]} readings, each in a warm process of its own`,
  );
  for (const row of [head, ...rows]) {
    console.log(`| ${row.join(" | ")} |`);
  }
  for (const name of names) {
    console.log(`${name} census with 1,000 rows: ${JSON.stringify(report.apps[name].census)}`);
  }
  console.log(`JSON: ${options.json}`);
}

/** The median of an odd or even list of numbers. */
function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[middle] : Math.round((sorted[middle - 1] + sorted[middle]) / 2);
}

/** The heap of an app from its separate readings: the median of each figure, and the readings. */
function heapOf(samples) {
  return {
    emptySessionKB: median(samples.map((sample) => sample.emptySessionKB)),
    session1kKB: median(samples.map((sample) => sample.session1kKB)),
    samples,
  };
}

/** The image `cargo run -p nx-cli` in `--repository` builds of `file`. */
function compile(file, dir, name) {
  const out = join(dir, name);
  mkdirSync(out, { recursive: true });
  const source = join(out, "main.nx");
  writeFileSync(source, readFileSync(file));
  execFileSync("cargo", ["run", "-q", "-p", "nx-cli", "--", "codegen", source, "--target", "nx-ir", "--output", join(out, "ir")], {
    cwd: options.repository,
    stdio: ["ignore", "ignore", "inherit"],
  });
  return join(out, "ir", "main.nxir");
}

async function child({ image, rounds, heap, census }) {
  const { prepareNxIrProgram } = await import(pathToFileURL(join(options.runtime, "index.js")).href);
  const guarded = await import(pathToFileURL(join(options.runtime, "session/index.js")).href);
  const metered = await import(pathToFileURL(join(options.runtime, "session/metered.js")).href);
  const { buildLabels } = await import(pathToFileURL(join(checkout, "packages/web/bench/jfb/nx/labels.js")).href);
  const program = prepareNxIrProgram(new Uint8Array(readFileSync(image)));

  /** A session over a sink that does nothing but learn the `Command` buttons' handler tokens. */
  function start(session = guarded) {
    const types = new Map();
    const handlers = [];
    let frame;
    const scan = (v) => {
      if (v === undefined || v === null) {
        return;
      }
      if (v.tag === "handler") {
        handlers.push({ token: frame.token(v.handle), action: types.get(frame.typeId(v.action)) });
      } else if (v.tag === "list") {
        v.items.forEach(scan);
      } else if (v.tag === "record") {
        v.fields.forEach(([, f]) => scan(f));
      }
    };
    const none = () => {};
    const sink = {
      takesItems: true,
      begin: (f) => {
        frame = f;
      },
      type: (id, t) => types.set(id, t.name),
      template: (id, t) => t.tnodes.forEach((tn) => tn.statics.forEach((s) => scan(s.value))),
      root: scan,
      create: (node, type, fields) => fields.forEach(([, f]) => scan(f)),
      createOpen: none,
      instance: (base, template, values) => values.forEach(scan),
      set: none,
      listSplice: none,
      listSet: none,
      listMove: none,
      itemRealize: none,
      itemIndex: none,
      itemRelease: none,
      free: none,
      end: none,
    };
    const live = session.startSession(program, { root: "Main", sink });
    // The `Command` buttons in source order: run, runlots, add, update, clear, swaprows.
    const [run, runlots, add, update, clear] = handlers.filter((h) => String(h.action).includes("Clicked") && !String(h.action).includes("RowClicked"));
    // The `DataTable`'s row click, which selects a row when `remove` is false.
    const rowClicked = handlers.find((h) => String(h.action).includes("RowClicked"));
    let created = 0;
    const act = (h, count) => {
      const { first, labels } = count === 0 ? { first: 0, labels: [] } : buildLabels(count);
      if (count > 0) {
        created = first;
      }
      live.dispatchActions([{ token: h.token, action: { $type: h.action, first, labels } }]);
      live.flush();
    };
    // Selects the row `offset` rows from the first one the last create made.
    const select = (offset) => {
      live.dispatchActions([{ token: rowClicked.token, action: { $type: rowClicked.action, id: created + offset, remove: false } }]);
      live.flush();
    };
    return {
      session: live,
      create: () => act(run, 1000),
      append: () => act(add, 1000),
      update: () => act(update, 0),
      clear: () => act(clear, 0),
      lots: () => act(runlots, 10000),
      select: rowClicked === undefined ? undefined : select,
    };
  }

  const steps = { create: [], replace: [], update: [], select: [], append: [], clear: [], create10k: [] };
  const time = (key, fn) => {
    const t = performance.now();
    fn();
    steps[key].push(performance.now() - t);
  };
  for (let r = 0; r < rounds; r++) {
    const app = start();
    time("create", app.create);
    time("replace", app.create);
    time("update", app.update);
    if (app.select !== undefined) {
      // Two selections, so that the second moves the selection from one row to another.
      app.select(4);
      time("select", () => app.select(9));
    }
    time("append", app.append);
    time("clear", app.clear);
    if (r % 4 === 0) {
      time("create10k", app.lots);
    }
    app.session.dispose();
  }
  const out = { steps: {} };
  for (const [key, samples] of Object.entries(steps)) {
    if (samples.length === 0) {
      continue;
    }
    const sorted = [...samples].sort((a, b) => a - b);
    out.steps[key] = { min: +sorted[0].toFixed(2), median: +sorted[sorted.length >> 1].toFixed(2) };
  }

  if (heap) {
    const used = () => {
      globalThis.gc();
      globalThis.gc();
      return process.memoryUsage().heapUsed;
    };
    const keep = [];
    const base = used();
    keep.push(start());
    const empty = used();
    const full = start();
    full.create();
    keep.push(full);
    const filled = used();
    out.heap = { emptySessionKB: Math.round((empty - base) / 1024), session1kKB: Math.round((filled - empty) / 1024) };
    keep.forEach((app) => app.session.dispose());
  }

  if (census) {
    const app = start(metered);
    app.session.takeMeterReport();
    app.create();
    const totals = {};
    for (const site of app.session.takeMeterReport().sites ?? []) {
      for (const [key, value] of Object.entries(site)) {
        if (typeof value === "number" && !SITE_KEYS.has(key)) {
          totals[key] = (totals[key] ?? 0) + value;
        }
      }
    }
    out.meter = totals;
    if (metered.$session.census !== undefined) {
      out.census = metered.$session.census(app.session);
    } else {
      // A runtime from before the census: count the dump's slots by kind.
      const kinds = {};
      for (const slot of metered.$session.dump(app.session).now.live.slots) {
        const kind = slot.kind ?? Object.keys(slot)[0];
        kinds[kind] = (kinds[kind] ?? 0) + 1;
      }
      out.census = { slotsByKind: kinds };
    }
    app.session.dispose();
  }
  console.log(JSON.stringify(out));
}
