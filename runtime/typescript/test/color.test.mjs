import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { nxStandardColor, nxStandardColorNames } from "../dist/src/color.js";
import { colorToSrgb } from "../dist/src/index.js";
const corpus = JSON.parse(readFileSync(new URL("../../../crates/nx-value/src/color-cases.json", import.meta.url), "utf8"));
const call = (name, args) => nxStandardColor(nxStandardColorNames.indexOf(name), args);
const channels = {
  srgb: ["r", "g", "b", "alpha"],
  displayP3: ["r", "g", "b", "alpha"],
  oklab: ["l", "a", "b", "alpha"],
  oklch: ["l", "c", "h", "alpha"],
};
function compare(actual, expected, context) {
  if (typeof expected === "number") assert.ok(Math.abs(actual - expected) <= 2e-6, `${context}: ${actual} vs ${expected}`);
  else if (expected !== null && typeof expected === "object") {
    for (const key of Object.keys(expected)) compare(actual[key], expected[key], context);
  } else assert.equal(actual, expected, context);
}
for (const [index, entry] of corpus.cases.entries()) {
  const args = entry.args.map(value => value?.color ? call("parse", [value.color]) : value);
  const context = `case ${index}: ${entry.op}`;
  if (entry.error) {
    assert.throws(() => call(entry.op, args), error => error.code === entry.error, context);
    continue;
  }
  let actual = call(entry.op, args);
  if (Array.isArray(entry.expected)) {
    const space = entry.space ?? "srgb";
    assert.equal(actual.$type, `Color.${space}`, context);
    actual = channels[space].map(key => actual[key]);
  }
  if (entry.exact) assert.deepEqual(actual, entry.expected.map(Math.fround), context);
  else compare(actual, entry.expected, context);
}
for (const channels of [[0.123456789, 0.4, 0.8, 0.5], [1, 0, 0, 0], [1e-30, 0.99, 0, 1]]) {
  const value = call("srgb", channels);
  assert.deepEqual(call("parse", [call("toCss", [value])]), value, "CSS preserves exact float32 components");
}
// A host's sRGB view of a color is the color's own channels in sRGB and its gamut-mapped ones in
// any other space, rounded to float32.
assert.deepEqual(colorToSrgb(call("srgb", [0.1, 0.2, 0.3, 0.5])), [0.1, 0.2, 0.3, 0.5].map(Math.fround));
for (const color of [call("displayP3", [1, 0, 0, 1]), call("oklch", [0.7, 0.4, 150, 0.25]), call("oklab", [0.5, 0.1, -0.1, 1])]) {
  const mapped = call("toGamut", [color, "srgb"]);
  assert.deepEqual(colorToSrgb(color), channels.srgb.map(key => mapped[key]), `colorToSrgb(${color.$type})`);
}
assert.deepEqual(colorToSrgb({ $type: "@nx/color/color.nx::Color.srgb", r: 1, g: 0, b: 0, alpha: 1 }), [1, 0, 0, 1]);
assert.throws(() => colorToSrgb("#FFFFFF"), error => error.code === "color-invalid-channel");
// The same screen channels as the Rust runtime's `srgb_channels`, bit for bit.
const srgbCases = JSON.parse(readFileSync(new URL("../../../crates/nx-value/src/srgb-channel-cases.json", import.meta.url), "utf8"));
for (const { color, expected } of srgbCases.cases) {
  assert.deepEqual(colorToSrgb(call("parse", [color])), expected, `colorToSrgb(${color})`);
}
console.log(`${corpus.cases.length} standard color reference cases passed in TypeScript.`);
