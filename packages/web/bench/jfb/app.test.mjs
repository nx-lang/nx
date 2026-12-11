// The benchmark's NX app under jsdom (task 3.2 and part C2 of add-typescript-session) on its three
// NX paths: `@nx-lang/sdk-wasm`'s session with `DomApplier`, the TypeScript session's byte path with
// `DomApplier`, and `DomSink` under `mountSession`. Every button and row click of the benchmark
// leaves the same DOM on all three, NX's own list ops place the rows, and no row update calls a
// factory. It reads the SDK's build from `bindings/wasm/dist`, which `pnpm -r build` writes before
// the workspace's tests run. The package cannot declare it (`@nx-lang/sdk-wasm` depends on this
// package), so without that build the tests are skipped with a message, and in CI (`CI` set) the
// file fails.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

import { JSDOM } from "jsdom";
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";

import { DomApplier } from "../../dist/src/index.js";
import { mountSession } from "../../dist/src/session/index.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const sdk = path.resolve(here, "..", "..", "..", "..", "bindings", "wasm", "dist", "src", "node.js");
const sdkBuilt = fs.existsSync(sdk);
const noSdk = sdkBuilt
  ? false
  : 'bindings/wasm is not built: run `pnpm --filter "@nx-lang/sdk-wasm..." build` (or `pnpm -r build`)';
if (!sdkBuilt && process.env.CI) {
  throw new Error(noSdk);
}
const { window } = new JSDOM('<!doctype html><div id="main"></div>');
globalThis.document = window.document;
const { factories } = await import("./nx/factories.js");

let host;
let program;
if (sdkBuilt) {
  const { createNxHost, loadNxModule } = await import(pathToFileURL(sdk).href);
  host = createNxHost(await loadNxModule());
  const artifact = host.buildProgramArtifact(appSource(), { fileName: "app.nx" });
  program = prepareNxIrProgram(artifact.generateNxIr()[0].bytes);
  artifact.dispose();
}

function appSource() {
  return fs.readFileSync(path.join(here, "app.nx"), "utf8");
}

/** Labels made in the same order on every path, so the three DOMs compare. */
function labelsFrom() {
  let next = 1;
  return (count) => {
    const first = next;
    next += count;
    return { first, labels: Array.from({ length: count }, (_, i) => `label ${first + i}`) };
  };
}

/** The factories with every `update` call counted by type. */
function counted(updates) {
  const made = factories(labelsFrom());
  const components = {};
  for (const [name, factory] of Object.entries(made)) {
    updates[name] = 0;
    components[name] = (context) => {
      const result = factory(context);
      const view = "nodeType" in result ? { node: result } : result;
      return {
        node: view.node,
        update(fields) {
          updates[name]++;
          view.update?.(fields);
        }
      };
    };
  }
  return components;
}

/** An applier whose dispatches a byte session runs and flushes at once. */
function applierOn(session, container, components) {
  const applier = new DomApplier(container, {
    send(bytes) {
      session.dispatch(bytes);
      const batch = session.flush();
      if (batch !== undefined) {
        applier.apply(batch);
      }
    },
    components
  });
  applier.apply(session.firstBatch);
}

/** The app on one path, with its factory updates counted. */
function mount(kind) {
  const container = window.document.createElement("div");
  window.document.body.append(container);
  const updates = {};
  const components = counted(updates);
  let session;
  if (kind === "wasm") {
    const artifact = host.buildProgramArtifact(appSource(), { fileName: "app.nx" });
    session = artifact.startSession({ root: "Main" });
    artifact.dispose();
    applierOn(session, container, components);
  } else if (kind === "ts") {
    session = startSession(program, { root: "Main" });
    applierOn(session, container, components);
  } else {
    ({ session } = mountSession(program, { root: "Main" }, container, {
      components,
      flush: "sync",
      onError: (error) => {
        throw error;
      }
    }));
  }
  const click = (selector) =>
    container.querySelector(selector).dispatchEvent(new window.MouseEvent("click", { bubbles: true }));
  const rows = () => Array.from(container.querySelectorAll("tbody>tr"));
  return { session, updates, click, rows, container };
}

const KINDS = ["wasm", "ts", "sink"];

test("the three NX paths build the same DOM for every benchmark step", { skip: noSdk }, () => {
  const apps = KINDS.map(mount);
  const steps = [
    "#run",
    "#update",
    "tbody>tr:nth-of-type(2)>td:nth-of-type(2)>a",
    "#swaprows",
    "tbody>tr:nth-of-type(4)>td:nth-of-type(3)>a>span",
    "#add",
    "#run",
    "#clear",
    "#add",
    "#runlots",
    "#clear"
  ];
  for (const step of steps) {
    for (const app of apps) {
      app.click(step);
    }
    const [wasm, ts, sink] = apps.map((app) => app.container.innerHTML);
    assert.equal(ts, wasm, `${step}: the byte path differs from sdk-wasm`);
    assert.equal(sink, wasm, `${step}: DomSink differs from sdk-wasm`);
  }
  for (const app of apps) {
    assert.deepEqual(app.updates, { DataTable: 0, Command: 0 }, "no factory's update was called");
    app.session.dispose();
  }
});

for (const kind of KINDS) {
  test(`${kind}: NX's list ops place the rows, keyed, and a row update calls no factory`, { skip: noSdk }, () => {
    const app = mount(kind);
    app.click("#run");
    assert.equal(app.rows().length, 1000);
    const before = app.rows();
    app.click("#update");
    const after = app.rows();
    assert.ok(
      after.every((row, i) => row === before[i]),
      "every row keeps its tr"
    );
    assert.match(after[0].querySelector("a.lbl").textContent, / !!!$/);
    assert.doesNotMatch(after[1].querySelector("a.lbl").textContent, / !!!$/);
    app.click("tbody>tr:nth-of-type(2)>td:nth-of-type(2)>a");
    assert.equal(app.rows()[1].className, "danger");
    const [second, last] = [app.rows()[1], app.rows()[998]];
    app.click("#swaprows");
    assert.equal(app.rows()[1], last);
    assert.equal(app.rows()[998], second);
    const fourth = app.rows()[3];
    app.click("tbody>tr:nth-of-type(4)>td:nth-of-type(3)>a>span");
    assert.equal(app.rows().length, 999);
    assert.ok(!app.rows().includes(fourth));
    // A click on a row that is not on a link dispatches nothing.
    app.click("tbody>tr:nth-of-type(3)>td:nth-of-type(4)");
    assert.equal(app.rows()[2].className, "");
    app.click("#add");
    assert.equal(app.rows().length, 1999);
    app.click("#clear");
    assert.equal(app.rows().length, 0);
    assert.deepEqual(app.updates, { DataTable: 0, Command: 0 });
    app.session.dispose();
  });
}
