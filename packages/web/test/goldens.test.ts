import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { JSDOM } from "jsdom";
import { TypeKind, decodeBatch, isItemOp, splitBatches } from "@nx-lang/value-stream";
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

/**
 * Applies a stream. A DOM host realizes no items, so the first batch that holds a realized-item op
 * is refused whole: the DOM stays as it was and the applier is broken. Returns whether one was.
 */
function applyStream(
  applier: DomApplier,
  container: Element,
  stream: Uint8Array,
  what: string,
  skipped: ReadonlySet<number> = new Set()
): boolean {
  for (const [index, batch] of splitBatches(stream).entries()) {
    if (skipped.has(index)) {
      continue;
    }
    if (decodeBatch(batch).ops.some(isItemOp)) {
      const before = container.innerHTML;
      assert.throws(() => applier.apply(batch), /realized-item ops \(ITEM_(REALIZE|INDEX|RELEASE)\)/, what);
      assert.equal(container.innerHTML, before, what);
      assert.match(applier.brokenReason ?? "", /realized-item ops \(ITEM_(REALIZE|INDEX|RELEASE)\)/, what);
      return true;
    }
    applier.apply(batch);
  }
  assert.equal(applier.brokenReason, null, what);
  return false;
}

test("the DOM applier applies every golden stream, and refuses a batch with a realized-item op", () => {
  const { document } = new JSDOM("<!doctype html><body></body>").window;
  const goldens = streamGoldens();
  assert.ok(goldens.length > 300, `only ${goldens.length} goldens`);
  let refused = 0;
  for (const golden of goldens) {
    const container = document.createElement("div");
    const applier = new DomApplier(container);
    if (applyStream(applier, container, read(golden), `${golden.dir.pathname}${golden.name}`)) {
      refused += 1;
    }
  }
  assert.ok(refused > 0, "no golden holds a realized-item op");
});

/**
 * The batches of a session script's stream that the session undid, by their position in the
 * stream: the expected file marks the step that wrote one. A host does not apply such a batch,
 * and an applier cannot be copied to try it on, so the suite leaves it out.
 */
function undoneBatches(expected: URL): Set<number> {
  const { start, steps } = readJson(expected) as {
    start: { batch?: boolean; undone?: boolean };
    steps: { batch?: boolean; undone?: boolean }[];
  };
  const undone = new Set<number>();
  let next = 0;
  for (const step of [start, ...steps]) {
    if (step.batch !== true) {
      continue;
    }
    if (step.undone === true) {
      undone.add(next);
    }
    next += 1;
  }
  return undone;
}

function definesContentType(stream: Uint8Array): boolean {
  return splitBatches(stream).some((batch) => decodeBatch(batch).types.some((type) => type.kind === TypeKind.content));
}

// A producer stream may hold a `$content` record, markup that waits for a place, and the applier
// reads past it. A session's stream holds none: the session places the markup itself.
test("the DOM applier applies a producer stream with a content type and every session stream, which has none", () => {
  const { document } = new JSDOM("<!doctype html><body></body>").window;
  const withContent = streamGoldens().filter(
    (golden) =>
      golden.dir.pathname.endsWith("/producer/environment-placed-content/") && definesContentType(read(golden))
  );
  assert.ok(withContent.length > 0, "no producer golden holds a content type");
  for (const golden of withContent) {
    const applier = new DomApplier(document.createElement("div"));
    for (const batch of splitBatches(read(golden))) {
      applier.apply(batch);
    }
    assert.equal(applier.brokenReason, null, golden.name);
  }

  const root = new URL("runtime/", goldensDir);
  let sessions = 0;
  let undone = 0;
  for (const program of readdirSync(root).sort()) {
    for (const file of readdirSync(new URL(`${program}/`, root)).sort()) {
      if (!file.endsWith(".nxcs")) {
        continue;
      }
      const stream = new Uint8Array(readFileSync(new URL(`${program}/${file}`, root)));
      assert.equal(definesContentType(stream), false, `${program}/${file}`);
      const container = document.createElement("div");
      const skipped = undoneBatches(new URL(`${program}/${file.replace(/\.nxcs$/, ".expected.json")}`, root));
      applyStream(new DomApplier(container), container, stream, `${program}/${file}`, skipped);
      undone += skipped.size;
      sessions += 1;
    }
  }
  assert.ok(sessions >= 15, `only ${sessions} session streams`);
  assert.ok(undone > 0, "no session script undoes a batch");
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
