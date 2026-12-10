// The probe page, which no column times: D13's first build with no output (the build and its
// commit, given to a sink that does nothing) of the `rows` corpus program's `Page`, timed in the
// page; the script of a create by part, with part H's spike and part C2's `DomSink`; and the check
// that both build what `DomApplier` builds.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";
import { DomApplier } from "@nx-lang/web";
import { DomSink } from "@nx-lang/web/session";

import { DomSinkSpike } from "./dom-sink-spike.js";
import { factories } from "./factories.js";
import { buildRows } from "./labels.js";

/** A sink that takes a call's ops and does nothing: the build and its commit, with no output. */
const nothing = () => {};
const noSink = {
  takesItems: true,
  begin: nothing,
  type: nothing,
  template: nothing,
  root: nothing,
  create: nothing,
  createOpen: nothing,
  instance: nothing,
  set: nothing,
  listSplice: nothing,
  listSet: nothing,
  listMove: nothing,
  itemRealize: nothing,
  itemIndex: nothing,
  itemRelease: nothing,
  free: nothing,
  end: nothing
};

/** The first build of `root`: with a sink, given to it; without, the first batch. */
function build(program, root, args, sink) {
  const session = startSession(program, sink === undefined ? { root, arguments: args } : { root, arguments: args, sink });
  const batch = sink === undefined ? session.firstBatch : undefined;
  session.dispose();
  return batch;
}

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
        ops: () => build(program, "Page", { count }, noSink),
        batch: () => build(program, "Page", { count })
      },
      runs
    );
  },
  /**
   * The script of a create of the app's `Main` with `count` rows, by part, into a detached
   * container: the build, the build and the batch, the batch applied by `DomApplier`, the spike's
   * sink in place of the batch, and `DomSink`'s. A sink's own time is its row less `build`.
   */
  async createParts(count, runs) {
    const program = await fetchProgram("app.nxir");
    const rows = buildRows(count);
    const components = factories(() => ({ first: 0, labels: [] }));
    return timeEach(
      {
        build: () => build(program, "Main", { rows }, noSink),
        batch: () => build(program, "Main", { rows }),
        applier: () => {
          new DomApplier(document.createElement("div"), { components }).apply(build(program, "Main", { rows }));
        },
        sink: () => build(program, "Main", { rows }, new DomSinkSpike(document.createElement("div"), { components })),
        domSink: () => build(program, "Main", { rows }, new DomSink(document.createElement("div"), { components }))
      },
      runs
    );
  },
  /** The build alone and with `DomSink`, for a profile of the sink. */
  async sinkParts(count, runs) {
    const program = await fetchProgram("app.nxir");
    const rows = buildRows(count);
    const components = factories(() => ({ first: 0, labels: [] }));
    return timeEach(
      {
        build: () => build(program, "Main", { rows }, noSink),
        domSink: () => build(program, "Main", { rows }, new DomSink(document.createElement("div"), { components }))
      },
      runs
    );
  },
  /** Whether the spike and `DomSink` build the DOM `DomApplier` builds from one build of `Main` with `count` rows. */
  async equivalence(count) {
    const program = await fetchProgram("app.nxir");
    const rows = buildRows(count);
    const components = factories(() => ({ first: 0, labels: [] }));
    const viaApplier = document.createElement("div");
    new DomApplier(viaApplier, { components }).apply(build(program, "Main", { rows }));
    const viaSpike = document.createElement("div");
    build(program, "Main", { rows }, new DomSinkSpike(viaSpike, { components }));
    const viaSink = document.createElement("div");
    build(program, "Main", { rows }, new DomSink(viaSink, { components }));
    return {
      same: viaApplier.innerHTML === viaSpike.innerHTML && viaApplier.innerHTML === viaSink.innerHTML,
      spike: viaApplier.innerHTML === viaSpike.innerHTML,
      domSink: viaApplier.innerHTML === viaSink.innerHTML,
      length: viaApplier.innerHTML.length
    };
  }
};
