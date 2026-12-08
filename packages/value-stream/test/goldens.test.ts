import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { encodeDispatch, type DispatchValue } from "../src/dispatch.js";
import { encodeBatch } from "../src/encode.js";
import { HostMirror } from "../src/mirror.js";
import { StreamError, TypeKind, decodeBatch, decodeDispatch, floatFromHex, splitBatches } from "../src/wire.js";
import { goldenFile, goldensDir, readJson } from "./support.js";

interface Golden {
  readonly dir: URL;
  readonly name: string;
  readonly values: readonly unknown[];
  /** The realized items after each batch, recorded only when some batch holds one. */
  readonly items: readonly unknown[] | undefined;
}

function streamGoldens(): Golden[] {
  const dirs = [new URL("hand/", goldensDir), new URL("diffs/", goldensDir)];
  for (const program of readdirSync(new URL("producer/", goldensDir)).sort()) {
    dirs.push(new URL(`producer/${program}/`, goldensDir));
  }
  const goldens: Golden[] = [];
  for (const dir of dirs) {
    const expected = readJson(new URL("expected.json", dir));
    for (const [name, entry] of Object.entries(expected)) {
      const { values, items } = entry as { values: unknown[]; items?: unknown[] };
      goldens.push({ dir, name, values, items });
    }
  }
  return goldens;
}

function read(golden: { dir: URL; name: string }): Uint8Array {
  return new Uint8Array(readFileSync(new URL(encodeURIComponent(goldenFile(golden.name)), golden.dir)));
}

test("the mirror reads back every golden stream's recorded values", () => {
  const goldens = streamGoldens();
  assert.ok(goldens.length > 300, `only ${goldens.length} goldens`);
  for (const golden of goldens) {
    const mirror = new HostMirror();
    const items: unknown[] = [];
    const values = splitBatches(read(golden)).map((batch) => {
      mirror.apply(batch);
      items.push(mirror.readItemsTagged());
      return mirror.readTagged();
    });
    assert.deepStrictEqual(values, golden.values, `${golden.dir.pathname}${golden.name}`);
    if (golden.items !== undefined) {
      assert.deepStrictEqual(items, golden.items, `${golden.dir.pathname}${golden.name}`);
    } else {
      assert.ok(
        items.every((held) => (held as unknown[]).length === 0),
        `${golden.name} realizes items it does not record`
      );
    }
  }
});

test("every golden batch decodes and encodes back to its bytes", () => {
  for (const golden of streamGoldens()) {
    for (const batch of splitBatches(read(golden))) {
      assert.deepStrictEqual(encodeBatch(decodeBatch(batch)), batch, `${golden.dir.pathname}${golden.name}`);
    }
  }
});

interface RuntimeStep {
  readonly batch?: boolean;
  /** The session undid the step's batch: a host tries it and does not keep it. */
  readonly undone?: boolean;
  readonly value?: unknown;
  readonly items?: readonly unknown[] | undefined;
}

/** Every session script's recorded batches and expectations, by path. */
function runtimeGoldens(): { path: string; stream: Uint8Array; steps: RuntimeStep[] }[] {
  const root = new URL("runtime/", goldensDir);
  const goldens = [];
  for (const program of readdirSync(root).sort()) {
    const dir = new URL(`${program}/`, root);
    for (const file of readdirSync(dir).sort()) {
      if (!file.endsWith(".expected.json")) {
        continue;
      }
      const expected = readJson(new URL(file, dir)) as { start: RuntimeStep; steps: RuntimeStep[] };
      const stream = new Uint8Array(readFileSync(new URL(file.replace(/\.expected\.json$/, ".nxcs"), dir)));
      goldens.push({ path: `${program}/${file}`, stream, steps: [expected.start, ...expected.steps] });
    }
  }
  return goldens;
}

test("the mirror reads back what every session script recorded", () => {
  const goldens = runtimeGoldens();
  assert.ok(goldens.length >= 15, `only ${goldens.length} session scripts`);
  let undone = 0;
  for (const golden of goldens) {
    const mirror = new HostMirror();
    // The batches the mirror holds, so that a copy of it can try a batch the session undid.
    let applied: Uint8Array[] = [];
    const batches = splitBatches(golden.stream);
    let next = 0;
    for (const step of golden.steps) {
      if (step.batch !== true) {
        continue;
      }
      const batch = batches[next++];
      assert.ok(batch !== undefined, `${golden.path}: a step has no batch`);
      assert.deepStrictEqual(encodeBatch(decodeBatch(batch)), batch, golden.path);
      let reader = mirror;
      if (step.undone === true) {
        // An undone batch is applied to a copy, which is dropped: the mirror goes on without it.
        reader = new HostMirror();
        for (const earlier of applied) {
          reader.apply(earlier);
        }
        undone += 1;
      } else if (decodeBatch(batch).header.reset) {
        // A reset batch builds from nothing: a copy needs no batch before it.
        applied = [];
      }
      reader.apply(batch);
      if (step.undone !== true) {
        applied.push(batch);
      }
      assert.deepStrictEqual(reader.readTagged(), step.value, golden.path);
      assert.deepStrictEqual(reader.readItemsTagged(), step.items ?? [], golden.path);
    }
    assert.equal(next, batches.length, `${golden.path}: a batch belongs to no step`);
  }
  assert.ok(undone > 0, "no session script undoes a batch");
});

function definesContentType(stream: Uint8Array): boolean {
  return splitBatches(stream).some((batch) => decodeBatch(batch).types.some((type) => type.kind === TypeKind.content));
}

// The reference producer writes a `$content` record where a value holds markup that waits for a
// place. A session places every such formula itself, so no session stream defines the type.
test("the mirror reads a content type from a producer stream, and no session stream holds one", () => {
  const withContent = streamGoldens().filter(
    (golden) =>
      golden.dir.pathname.endsWith("/producer/environment-placed-content/") && definesContentType(read(golden))
  );
  assert.ok(withContent.length > 0, "no producer golden holds a content type");
  for (const golden of withContent) {
    const mirror = new HostMirror();
    for (const batch of splitBatches(read(golden))) {
      mirror.apply(batch);
    }
    assert.deepStrictEqual(mirror.readTagged(), golden.values.at(-1), golden.name);
  }
  for (const golden of runtimeGoldens()) {
    assert.equal(definesContentType(golden.stream), false, golden.path);
  }
});

function dispatchValue(json: Record<string, unknown>): DispatchValue {
  const [key, value] = Object.entries(json).find(([k]) => k === "record") ?? Object.entries(json)[0]!;
  switch (key) {
    case "empty":
      return { kind: "empty" };
    case "bool":
      return { kind: "bool", value: value as boolean };
    case "int":
      return { kind: "int", value: BigInt(value as string) };
    case "float":
      return { kind: "float", value: floatFromHex(value as string) };
    case "string":
      return { kind: "string", value: value as string };
    case "case": {
      const [type, index] = value as [number, number];
      return { kind: "case", type, index };
    }
    case "list":
      return { kind: "list", items: (value as Record<string, unknown>[]).map(dispatchValue) };
    case "record":
      return {
        kind: "record",
        type: value as number,
        fields: (json["fields"] as [number, Record<string, unknown>][]).map(([f, v]) => [f, dispatchValue(v)] as const)
      };
    case "open":
      return {
        kind: "open",
        entries: (value as [string, Record<string, unknown>][]).map(([n, v]) => [n, dispatchValue(v)] as const)
      };
    default:
      throw new Error(`unknown dispatch value ${key}`);
  }
}

test("dispatch batches match the goldens byte for byte", () => {
  const dir = new URL("dispatch/", goldensDir);
  const expected = readJson(new URL("expected.json", dir));
  assert.ok(Object.keys(expected).length >= 3);
  for (const [name, entry] of Object.entries(expected)) {
    const golden = entry as {
      epoch: number;
      sequence: number;
      dispatches: { token: number; value: Record<string, unknown> }[];
    };
    const bytes = read({ dir, name });
    const encoded = encodeDispatch({
      epoch: golden.epoch,
      sequence: golden.sequence,
      dispatches: golden.dispatches.map((d) => ({ token: d.token, value: dispatchValue(d.value) }))
    });
    assert.deepStrictEqual(encoded, bytes, name);
    const decoded = decodeDispatch(bytes);
    assert.equal(decoded.header.direction, 1);
    assert.equal(decoded.dispatches.length, golden.dispatches.length);
  }
});

test("both mirrors refuse every refused golden and stay unchanged", () => {
  const dir = new URL("refused/", goldensDir);
  const expected = readJson(new URL("expected.json", dir));
  const entries = Object.entries(expected) as [string, { kind: string; refusedAt: number; values: unknown[] }][];
  assert.ok(entries.length >= 30, `only ${entries.length} refused goldens`);
  for (const [name, entry] of entries) {
    const bytes = read({ dir, name });
    const refused = bytes.slice(entry.refusedAt);
    if (entry.kind === "dispatch") {
      assert.equal(entry.refusedAt, 0, name);
      assert.throws(() => decodeDispatch(refused), StreamError, `${name}: decodeDispatch accepts it`);
      continue;
    }
    const mirror = new HostMirror();
    const values = splitBatches(bytes.subarray(0, entry.refusedAt)).map((batch) => {
      mirror.apply(batch);
      return mirror.readTagged();
    });
    assert.deepStrictEqual(values, entry.values, name);
    const before = [mirror.readTagged(), mirror.readItemsTagged(), mirror.epoch, mirror.nextSequence];
    if (entry.kind === "structural") {
      assert.throws(() => decodeBatch(refused), StreamError, `${name}: decodeBatch accepts it`);
    } else {
      assert.equal(entry.kind, "semantic", name);
      decodeBatch(refused);
    }
    assert.throws(() => mirror.apply(refused), StreamError, `${name}: the mirror accepts it`);
    assert.deepStrictEqual([mirror.readTagged(), mirror.readItemsTagged(), mirror.epoch, mirror.nextSequence], before, name);
  }
});
