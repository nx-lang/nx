/**
 * The limits a render runs under and the meter that charges its fuel: the defaults and names of
 * the Rust runtime's session options, and the meter report in the form the render-once records
 * hold (`specs/value-stream/README.md`, *Meter reports*).
 */
import { NxIrRuntimeError } from "../dist/src/image.js";
import { Meter, SiteKind, compareCodePoints, holeSite, site } from "../dist/src/session/meter.js";
import { readSessionLimits } from "../dist/src/session/options.js";

let failures = 0;
function check(label, run) {
  try {
    run();
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").join("\n  ")}`);
  }
}

function equal(found, expected, what) {
  const [left, right] = [JSON.stringify(found), JSON.stringify(expected)];
  if (left !== right) {
    throw new Error(`${what}: found ${left}, expected ${right}`);
  }
}

/** The first diagnostic of the failure `run` throws. */
function diagnosticOf(run) {
  try {
    run();
  } catch (error) {
    if (error instanceof NxIrRuntimeError) {
      return error.diagnostics[0];
    }
    throw error;
  }
  throw new Error("the call did not fail");
}

check("the limits default as the Rust session options do", () => {
  equal(readSessionLimits({}), {
    maxFuel: 10_000_000, maxInstanceDepth: 500, maxComponentDepth: 100, maxLiveNodes: 1_000_000, maxLiveItems: 4_000_000,
    maxBatchCells: 16_777_216, maxCallDepth: 100, maxRangeLength: 1_000_000,
  }, "the defaults");
  equal(readSessionLimits({ maxFuel: 50, maxInputSize: 0, maxOperations: 3, origins: {} }).maxFuel, 50, "a limit the host set");
  equal(readSessionLimits({ maxInputSize: 7 }).maxInputSize, 7, "the input limit");
});

for (const name of ["maxFuel", "maxInstanceDepth", "maxComponentDepth", "maxLiveNodes", "maxLiveItems", "maxBatchCells", "maxCallDepth", "maxRangeLength", "maxInputSize"]) {
  check(`${name} that is not a non-negative safe integer is refused with nx-ir-options`, () => {
    for (const value of [-1, 1.5, NaN, Infinity, 2 ** 53, "5", null]) {
      const diagnostic = diagnosticOf(() => readSessionLimits({ [name]: value }));
      equal(diagnostic.code, "nx-ir-options", `the code for ${String(value)}`);
      if (!diagnostic.message.includes(name)) {
        throw new Error(`the message does not name ${name}: ${diagnostic.message}`);
      }
    }
  });
}

const names = {
  identity: (module) => ["main.nx", "lib.nx"][module],
  declaration: (module, index) => [["Page", "label", "palette"], ["zeta", "Alpha"]][module][index],
};

check("each event costs one unit, a key the units of its match, and the report is the records' form", () => {
  const meter = new Meter(100);
  meter.derivedRun(site(0, SiteKind.value, 2));
  meter.call(site(1, SiteKind.function, 0));
  meter.call(site(1, SiteKind.function, 1));
  meter.component(site(0, SiteKind.component, 0));
  meter.handlerRun(site(0, SiteKind.component, 0));
  for (let row = 0; row < 4; row += 1) {
    meter.instantiation(site(0, SiteKind.template, 3));
    meter.holeRun(holeSite(0, 3, 0));
    meter.iteration(site(0, SiteKind.node, 41));
    meter.key(site(0, SiteKind.node, 41), 3);
    meter.call(site(0, SiteKind.function, 1));
  }
  meter.holeRun(site(0, SiteKind.node, 41));
  meter.holeRun(holeSite(0, 2, 5));
  equal(meter.spent, 5 + 4 * 7 + 2, "the fuel");
  equal(meter.report(names, 6, 479), {
    sites: [
      { module: "main.nx", kind: "template", template: 3, instantiation: 4 },
      { module: "main.nx", kind: "hole", template: 2, hole: 5, holeRun: 1 },
      { module: "main.nx", kind: "hole", template: 3, hole: 0, holeRun: 4 },
      { module: "main.nx", kind: "node", node: 41, holeRun: 1, iteration: 4, key: 4 },
      { module: "main.nx", kind: "component", name: "Page", component: 1, handlerRun: 1 },
      { module: "main.nx", kind: "function", name: "label", call: 4 },
      { module: "main.nx", kind: "value", name: "palette", derivedRun: 1 },
      { module: "lib.nx", kind: "function", name: "Alpha", call: 1 },
      { module: "lib.nx", kind: "function", name: "zeta", call: 1 },
    ],
    flushes: [{ ops: 6, cells: 479 }],
  }, "the report");
});

check("fuel is charged before the work, and running out names maxFuel", () => {
  const meter = new Meter(2);
  meter.holeRun(holeSite(0, 0, 0));
  const diagnostic = diagnosticOf(() => meter.key(site(0, SiteKind.node, 1), 2));
  equal([diagnostic.code, diagnostic.limit], ["nx-ir-resource-limit", { name: "maxFuel", value: 2 }], "the diagnostic");
  equal(diagnosticOf(() => meter.call(site(0, SiteKind.function, 0))).limit, { name: "maxFuel", value: 2 }, "a later charge");
  const none = new Meter(0);
  equal(diagnosticOf(() => none.instantiation(site(0, SiteKind.template, 0))).limit, { name: "maxFuel", value: 0 }, "no fuel at all");
});

check("names sort by code point, as their UTF-8 bytes do", () => {
  const sorted = ["b", "a", "\u{1F600}", "～", "ab", ""].sort(compareCodePoints);
  equal(sorted, ["", "a", "ab", "b", "～", "\u{1F600}"], "the order");
});

if (failures > 0) {
  console.error(`${failures} check(s) failed`);
  process.exit(1);
}
