import assert from "node:assert/strict";
import { test } from "node:test";
import { HostMirror } from "../src/mirror.js";
import { StreamError, decodeBatch } from "../src/wire.js";
import { Session, float, int, list, node } from "./support.js";

function page(s: Session) {
  const p = s.element(0, "p", [{ name: "content", content: true }]);
  return s.batch({
    reset: true,
    types: [p],
    ops: [
      { op: "create", node: 0, type: 0, fields: [[0, list(int(1n), float(1))]] },
      { op: "root", value: node(0) }
    ]
  });
}

test("the mirror keeps ints and floats apart", () => {
  const mirror = new HostMirror();
  mirror.apply(page(new Session()));
  assert.deepStrictEqual(mirror.readTagged(), {
    element: "p",
    ns: 0,
    fields: { content: { list: [{ int: "1" }, { float: "3ff0000000000000" }] } }
  });
});

test("a refused batch leaves the mirror unchanged", () => {
  const s = new Session();
  const mirror = new HostMirror();
  mirror.apply(page(s));
  const before = mirror.readTagged();
  const bad = s.batch({
    ops: [
      { op: "set", node: 0, field: 0, value: list(s.string("changed")) },
      { op: "create", node: 1, type: 0, fields: [] }
    ]
  });
  assert.throws(() => mirror.apply(bad), /node 1 live but not placed/);
  assert.deepStrictEqual(mirror.readTagged(), before);
  assert.equal(mirror.nextSequence, 1);
});

test("the mirror refuses a node placed twice and a wrong sequence", () => {
  const s = new Session();
  const mirror = new HostMirror();
  mirror.apply(page(s));
  const twice = s.batch({ ops: [{ op: "root", value: list(node(0), node(0)) }] });
  assert.throws(() => mirror.apply(twice), /op 0: node 0 is already placed/);
  const skipped = s.batch({ ops: [] });
  assert.throws(() => mirror.apply(skipped), /expected sequence 1, received 2/);
});

test("a decoder reads U+FEFF and astral strings, and unaligned input", () => {
  const s = new Session();
  const bytes = s.batch({
    reset: true,
    ops: [{ op: "root", value: list(s.string("﻿BOM"), s.string("a😀b"), s.string("")) }]
  });
  const unaligned = new Uint8Array(bytes.length + 1).subarray(1);
  unaligned.set(bytes);
  const batch = decodeBatch(unaligned);
  assert.deepStrictEqual(batch.strings.strings, ["﻿BOM", "a😀b", ""]);
});

test("a decoder refuses invalid UTF-8 and a bad magic", () => {
  const s = new Session();
  const bytes = s.batch({ reset: true, ops: [{ op: "root", value: s.string("abcd") }] });
  const badUtf8 = bytes.slice();
  // The blob follows the header (7 cells), the section head (3 cells) and one end offset.
  badUtf8[44] = 0xff;
  assert.throws(() => decodeBatch(badUtf8), StreamError);
  const badMagic = bytes.slice();
  badMagic[0] = 0;
  assert.throws(() => decodeBatch(badMagic), StreamError);
});
