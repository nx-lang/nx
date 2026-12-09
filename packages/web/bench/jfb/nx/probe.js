// The probe page, which no column times: D13's engine-only first build of the `rows` corpus
// program's `Page`, timed in the page, and the spike's equivalence check against `DomApplier`.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { $session } from "@nx-lang/ir-runtime/session";
import { DomApplier } from "@nx-lang/web";

import { DomSinkSpike } from "./dom-sink-spike.js";
import { factories } from "./factories.js";
import { buildRows } from "./labels.js";

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

const fetchProgram = async (name) =>
  prepareNxIrProgram(new Uint8Array(await (await fetch(`/build/${name}`)).arrayBuffer()));

/** Times each step in turn, `runs` times after five warm-ups, so that drift spreads over all of them. */
function timeEach(steps, runs) {
  for (let i = 0; i < 5; i++) {
    for (const step of Object.values(steps)) {
      step();
    }
  }
  const times = Object.fromEntries(Object.keys(steps).map((name) => [name, []]));
  for (let i = 0; i < runs; i++) {
    for (const [name, step] of Object.entries(steps)) {
      const begin = performance.now();
      step();
      times[name].push(performance.now() - begin);
    }
  }
  return Object.fromEntries(
    Object.entries(times).map(([name, list]) => [
      name,
      { median: median(list), min: Math.min(...list), max: Math.max(...list), runs }
    ])
  );
}

window.nx = {
  /** D13: the first build of `rows`' `Page` with `count` rows, alone and with the batch written. */
  async engine(count, runs) {
    const program = await fetchProgram("rows.nxir");
    return timeEach(
      {
        ops: () => $session.start(program, "Page", { count }, {}, "ops"),
        batch: () => $session.start(program, "Page", { count }, {}, "batch")
      },
      runs
    );
  },
  /**
   * The script of a create of the app's `Main` with `count` rows, by part, into a detached
   * container: the build, the build and the batch, the batch applied by `DomApplier`, and the
   * spike's sink in place of the batch.
   */
  async createParts(count, runs) {
    const program = await fetchProgram("app.nxir");
    const rows = buildRows(count);
    const components = factories(() => {});
    return timeEach(
      {
        build: () => $session.start(program, "Main", { rows }, {}, "ops"),
        batch: () => $session.start(program, "Main", { rows }, {}, "batch"),
        applier: () => {
          const { batch } = $session.start(program, "Main", { rows }, {}, "batch");
          new DomApplier(document.createElement("div"), { components }).apply(batch);
        },
        sink: () =>
          $session.start(program, "Main", { rows }, {}, new DomSinkSpike(document.createElement("div"), { components }))
      },
      runs
    );
  },
  /** Whether the spike builds the DOM `DomApplier` builds from one build of `Main` with `count` rows. */
  async equivalence(count) {
    const program = await fetchProgram("app.nxir");
    const rows = buildRows(count);
    const components = factories(() => {});
    const viaApplier = document.createElement("div");
    new DomApplier(viaApplier, { components }).apply($session.start(program, "Main", { rows }, {}, "batch").batch);
    const viaSink = document.createElement("div");
    $session.start(program, "Main", { rows }, {}, new DomSinkSpike(viaSink, { components }));
    return { same: viaApplier.innerHTML === viaSink.innerHTML, length: viaApplier.innerHTML.length };
  }
};
