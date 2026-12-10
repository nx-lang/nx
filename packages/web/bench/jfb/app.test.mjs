// The benchmark's NX app under jsdom, on `@nx-lang/sdk-wasm`'s session with `DomApplier` (task 3.2
// of add-typescript-session): which updates call a factory's `update`. It reads the SDK's build
// from `bindings/wasm/dist`, which `pnpm -r build` writes before the workspace's tests run. The
// package cannot declare it (`@nx-lang/sdk-wasm` depends on this package), so without that build
// the two tests that mount the app are skipped with a message, and in CI (`CI` set) the file fails.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

import { JSDOM } from "jsdom";

import { DomApplier } from "../../dist/src/index.js";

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
const { commandArgs, factories, reconcile } = await import("./nx/factories.js");
const { buildLabels } = await import("./nx/labels.js");

let host;
if (sdkBuilt) {
  const { createNxHost, loadNxModule } = await import(pathToFileURL(sdk).href);
  host = createNxHost(await loadNxModule());
}

/** The app mounted on a session, with every factory `update` call counted by type. */
function mount() {
  const artifact = host.buildProgramArtifact(fs.readFileSync(path.join(here, "app.nx"), "utf8"), {
    fileName: "app.nx"
  });
  const session = artifact.startSession({ root: "Main" });
  artifact.dispose();
  const updates = { Rows: 0, Command: 0 };
  const made = factories((id, context) => context.dispatch("onClicked", commandArgs(id, buildLabels)));
  const components = {};
  for (const [name, factory] of Object.entries(made)) {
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
  const container = window.document.createElement("div");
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
  const click = (selector) =>
    container.querySelector(selector).dispatchEvent(new window.MouseEvent("click", { bubbles: true }));
  const rows = () => Array.from(container.querySelectorAll("tbody>tr"));
  return { session, updates, click, rows, container };
}

test("update every 10th row calls no factory's update", { skip: noSdk }, () => {
  const app = mount();
  app.click("#run");
  assert.equal(app.rows().length, 1000);
  assert.equal(app.updates.Rows, 1);
  const before = app.rows();
  app.updates.Rows = 0;
  app.click("#update");
  assert.deepEqual(app.updates, { Rows: 0, Command: 0 });
  const after = app.rows();
  assert.ok(
    after.every((row, i) => row === before[i]),
    "every row keeps its tr"
  );
  assert.match(after[0].querySelector("a.lbl").textContent, / !!!$/);
  assert.doesNotMatch(after[1].querySelector("a.lbl").textContent, / !!!$/);
  app.session.dispose();
});

test("select changes no factory field, and the rows' content calls Rows' update once per batch", { skip: noSdk }, () => {
  const app = mount();
  app.click("#run");
  app.updates.Rows = 0;
  app.click("tbody>tr:nth-of-type(2)>td:nth-of-type(2)>a");
  assert.equal(app.rows()[1].className, "danger");
  assert.deepEqual(app.updates, { Rows: 0, Command: 0 });
  const [second, last] = [app.rows()[1], app.rows()[998]];
  app.click("#swaprows");
  assert.equal(app.updates.Rows, 1);
  assert.equal(app.rows()[1], last);
  assert.equal(app.rows()[998], second);
  app.click("tbody>tr:nth-of-type(4)>td:nth-of-type(3)>a>span");
  assert.equal(app.updates.Rows, 2);
  assert.equal(app.rows().length, 999);
  app.click("#add");
  assert.equal(app.rows().length, 1999);
  app.click("#clear");
  assert.equal(app.rows().length, 0);
  assert.equal(app.updates.Rows, 4);
  app.session.dispose();
});

test("reconcile moves only the nodes off the longest run in order", () => {
  const parent = window.document.createElement("tbody");
  const nodes = Array.from({ length: 10 }, (_, i) => {
    const tr = window.document.createElement("tr");
    tr.textContent = String(i);
    return tr;
  });
  reconcile(parent, nodes);
  const moved = [];
  const insertBefore = parent.insertBefore.bind(parent);
  parent.insertBefore = (node, anchor) => {
    moved.push(node.textContent);
    return insertBefore(node, anchor);
  };
  const swapped = [...nodes];
  [swapped[1], swapped[8]] = [swapped[8], swapped[1]];
  reconcile(parent, swapped);
  assert.deepEqual(Array.from(parent.childNodes), swapped);
  assert.deepEqual(moved, ["1", "8"]);
  reconcile(
    parent,
    swapped.filter((_, i) => i !== 4)
  );
  assert.equal(parent.childNodes.length, 9);
  reconcile(parent, []);
  assert.equal(parent.childNodes.length, 0);
});
