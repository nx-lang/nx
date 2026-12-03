import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { JSDOM } from "jsdom";
import { splitBatches } from "@nx-lang/change-stream";
import { DomApplier } from "../src/dom.js";
import { goldenFile, goldensDir, readJson } from "./support.js";

function streamGoldens(): { dir: URL; name: string }[] {
  const dirs = [new URL("hand/", goldensDir), new URL("diffs/", goldensDir)];
  for (const program of readdirSync(new URL("producer/", goldensDir)).sort()) {
    dirs.push(new URL(`producer/${program}/`, goldensDir));
  }
  return dirs.flatMap((dir) => Object.keys(readJson(new URL("expected.json", dir))).map((name) => ({ dir, name })));
}

function read(golden: { dir: URL; name: string }): Uint8Array {
  return new Uint8Array(readFileSync(new URL(encodeURIComponent(goldenFile(golden.name)), golden.dir)));
}

test("the DOM applier applies every golden stream", () => {
  const { document } = new JSDOM("<!doctype html><body></body>").window;
  const goldens = streamGoldens();
  assert.ok(goldens.length > 300, `only ${goldens.length} goldens`);
  for (const golden of goldens) {
    const container = document.createElement("div");
    const applier = new DomApplier(container);
    for (const batch of splitBatches(read(golden))) {
      applier.apply(batch);
    }
    assert.equal(applier.brokenReason, null, `${golden.dir.pathname}${golden.name}`);
  }
});

test("the DOM applier refuses detaching a template node without an id", () => {
  const { document } = new JSDOM("<!doctype html><body></body>").window;
  const dir = new URL("refused/", goldensDir);
  const entry = readJson(new URL("expected.json", dir))["detach-template-node"] as { refusedAt: number };
  const bytes = read({ dir, name: "detach-template-node" });
  const applier = new DomApplier(document.createElement("div"));
  for (const batch of splitBatches(bytes.subarray(0, entry.refusedAt))) {
    applier.apply(batch);
  }
  assert.throws(() => applier.apply(bytes.slice(entry.refusedAt)), /template node without an id/);
  assert.match(applier.brokenReason!, /template node without an id/);
});
