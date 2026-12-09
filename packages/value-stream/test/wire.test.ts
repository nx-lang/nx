import assert from "node:assert/strict";
import { test } from "node:test";
import { encodeBatch } from "../src/encode.js";
import { StreamError, decodeBatch, type Op } from "../src/wire.js";

/** A one-op batch's bytes: the header (7), the empty string section (2), the type, template and op counts. */
function opBatch(op: Op): Uint8Array {
  return encodeBatch({
    header: { reset: false, direction: 0, epoch: 0, sequence: 0 },
    strings: { firstId: 0xffffffff, strings: [] },
    types: [],
    templates: [],
    ops: [op],
    frees: []
  });
}

/** The op's cells, less the free section's count, checking that they decode back to the op. */
function opCells(op: Op): number[] {
  const bytes = opBatch(op);
  assert.deepStrictEqual(decodeBatch(bytes).ops, [op]);
  const cells = [...new Uint32Array(bytes.buffer)];
  return cells.slice(12, cells.length - 1);
}

/** A batch whose op cells are `cells`. */
function withOpCells(cells: number[]): Uint8Array {
  const all = [...new Uint32Array(opBatch({ op: "free", node: 0 }).buffer)];
  all.splice(12, 1, ...cells);
  all[6] = all.length;
  return new Uint8Array(new Uint32Array(all).buffer);
}

test("an op word packs the op code and the field", () => {
  assert.deepStrictEqual(opCells({ op: "set", node: 7, field: 2, value: { tag: "string", id: 40 } }), [0x24, 7, 0x285]);
});

test("a field that does not fit escapes", () => {
  assert.deepStrictEqual(opCells({ op: "set", node: 7, field: 0x10000000, value: { tag: "empty" } }), [
    0xfffffff4, 0x10000000, 7, 1
  ]);
  assert.deepStrictEqual(opCells({ op: "set", node: 7, field: 0x0ffffffe, value: { tag: "empty" } }), [0xffffffe4, 7, 1]);
});

test("small ints take one cell and large ints three", () => {
  const root = (value: bigint) => opCells({ op: "root", value: { tag: "int", value } });
  assert.deepStrictEqual(root(5n), [1, 0x5d]);
  assert.deepStrictEqual(root(-1n), [1, 0xfffffffd]);
  assert.deepStrictEqual(root(-(1n << 27n)), [1, 0x8000000d]);
  assert.deepStrictEqual(root((1n << 27n) - 1n), [1, 0x7ffffffd]);
  assert.deepStrictEqual(root(1n << 27n), [1, 3, 0x08000000, 0]);
  assert.deepStrictEqual(root(-(1n << 27n) - 1n), [1, 3, 0xf7ffffff, 0xffffffff]);
});

test("packed cells refuse reserved bits and bad escapes", () => {
  const refused = (cells: number[], message: RegExp) =>
    assert.throws(() => decodeBatch(withOpCells(cells)), (e: unknown) => e instanceof StreamError && message.test(e.message));
  refused([0x11, 0x5d], /reserved bits/);
  refused([1, 0x11], /reserved bits/);
  refused([1, 0x13, 0, 0], /reserved bits/);
  refused([1, 0x22], /not 0 or 1/);
  refused([0xfffffff9, 5], /fits in the packed cell/);
  refused([0xfffffff9, 0xffffffff], /none/);
  refused([1, 3, 5, 0], /small int/);
  refused([1, 14], /unknown value tag 14/);
  refused([15], /unknown op code 15/);
});

test("a writer that takes the cells of one before it writes the same bytes", () => {
  const batch = (strings: string[]) => ({
    header: { reset: false, direction: 0 as const, epoch: 0, sequence: 0 },
    strings: { firstId: 0, strings },
    types: [],
    templates: [],
    ops: [{ op: "root" as const, value: { tag: "string" as const, id: 0 } }],
    frees: []
  });
  const long = batch(["héllo wörld, a string longer than the next batch's", "x".repeat(5000)]);
  const short = batch(["a", "bc"]);
  const first = encodeBatch(short);
  const bytes = encodeBatch(long);
  assert.deepStrictEqual(decodeBatch(bytes).strings.strings, long.strings.strings);
  // The cells held the long batch: the short one's padding is written, and its bytes are its own.
  const again = encodeBatch(short);
  assert.deepStrictEqual(again, first);
  assert.deepStrictEqual(decodeBatch(again).strings.strings, ["a", "bc"]);
  assert.deepStrictEqual(encodeBatch(long), bytes);
});
