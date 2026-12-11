/**
 * The session's schema, stream-template derivation, tables and encoder, checked against the first
 * batch the Rust session writes for every session script (`specs/value-stream/runtime/`).
 *
 * Each first batch is decoded and its ops are lifted back to the symbolic form the engine writes:
 * a type by the schema's key for its module, name and namespace, a string by its text, and a
 * template by the stream template this runtime derives that has the same nodes, statics and
 * holes. The lifted ops are then encoded again, and the bytes must be the Rust batch's. So a type
 * entry with another field order, a derivation with another hole, a static typed otherwise or a
 * string numbered in another order fails here, naming the script and the first differing byte.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { decodeBatch, splitBatches } from "@nx-lang/value-stream";

import { prepareNxIrModule } from "../dist/src/image.js";
import { linkNxIrProgram } from "../dist/src/link.js";
import { derive, readIrTemplate } from "../dist/src/session/derive.js";
import { commit, eachString, numberValue, typeStatic } from "../dist/src/session/commit.js";
import { Journaled } from "../dist/src/session/journal.js";
import { DECLARED_ANY, DECLARED_INT, Namespace, Schema, TypeKind, elementShapes, linkOrder, writesAsInt } from "../dist/src/session/schema.js";
import { NodeRuns } from "../dist/src/session/tables.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const scriptsRoot = resolve(testRoot, "../../../specs/value-stream/runtime");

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

/** The modules of a corpus program, prepared, by identity. */
function loadProgram(name) {
  const dir = join(corpusRoot, name, "expected");
  const modules = new Map();
  for (const file of readdirSync(dir)) {
    if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
      const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
      modules.set(module.identity, module);
    }
  }
  return modules;
}

const json = (value) => JSON.stringify(value, (_, held) => (typeof held === "bigint" ? `${held}n` : Object.is(held, -0) ? "-0" : held));

/** Every stream template a derivation holds: its root's, and those of its content subtrees. */
function* templatesOf(derived) {
  if (derived.root.kind === "template") {
    yield derived.root.template;
  }
  for (const [, content] of derived.content) {
    yield* templatesOf(content);
  }
}

/** A stream template as the comparison reads it: its nodes with their statics typed, and its holes. */
function shapeOf(schema, template) {
  return json({
    tnodes: template.tnodes.map((tnode) => ({
      type: tnode.type, addressable: tnode.addressable, parent: tnode.parent ?? null, field: tnode.field ?? null,
      position: tnode.position ?? null,
      statics: tnode.statics.map(([field, position, value]) => [
        field, position ?? null, typeStatic(schema, value, schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY),
      ]),
    })),
    holes: template.holes.map((hole) => [hole.tnode, hole.field, hole.position ?? null, hole.kind]),
  });
}

function reencode(script, bytes) {
  const modules = loadProgram(script.program);
  const program = linkNxIrProgram(modules.get(script.module), { resolve: (identity) => modules.get(identity) });
  const order = linkOrder(program);
  const schema = Schema.fromModules(order);
  // Every template in the HTML namespace first, module by module, as the Rust engine derives them.
  const derivations = [];
  const shapes = order.map((module) => elementShapes(module));
  const deriveAll = (ns) => {
    order.forEach((module, index) => {
      for (let template = 0; template < module.artifact.templateCount; template += 1) {
        for (const stream of templatesOf(derive(schema, module, shapes[index], readIrTemplate(module, template), ns))) {
          derivations.push(stream);
        }
      }
    });
  };
  deriveAll(Namespace.html);
  let others = false;

  const batch = decodeBatch(bytes);
  equal(batch.frees, [], "the first batch frees no string");
  const text = (id) => batch.strings.strings[id - batch.strings.firstId];
  const typeKeys = new Map();
  for (const entry of batch.types) {
    const name = text(entry.name);
    let key;
    if (entry.kind === TypeKind.element) {
      key = schema.elementType(entry.ns, name);
    } else if (entry.kind === TypeKind.content) {
      key = schema.contentType();
    } else {
      key = schema.byModuleName(text(entry.module), name);
    }
    if (key === undefined) {
      throw new Error(`the schema holds no type ${name}`);
    }
    typeKeys.set(entry.id, key);
  }
  const tables = new Journaled();
  const lift = (value) => {
    switch (value.tag) {
      case "string":
        return { tag: "string", value: text(value.id) };
      case "case":
        return { tag: "case", type: typeKeys.get(value.type), index: value.index };
      case "list":
        return { tag: "list", items: value.items.map(lift) };
      case "record":
        return { tag: "record", type: typeKeys.get(value.type), fields: value.fields.map(([field, held]) => [field, lift(held)]) };
      case "open":
        return { tag: "open", entries: value.entries.map(([name, held]) => [text(name), lift(held)]) };
      case "handler":
        return { tag: "handler", action: typeKeys.get(value.action), handle: tables.hold(undefined) };
      case "function":
        return { tag: "function", module: text(value.module), name: text(value.name) };
      default:
        return value;
    }
  };
  const wireTemplates = new Map(batch.templates.map((entry) => [entry.id, entry]));
  const matched = new Map();
  const templateOf = (id) => {
    if (matched.has(id)) {
      return matched.get(id);
    }
    const entry = wireTemplates.get(id);
    const wanted = json({
      tnodes: entry.tnodes.map((tnode) => ({
        type: typeKeys.get(tnode.type), addressable: tnode.addressable, parent: tnode.parent, field: tnode.field,
        position: tnode.position, statics: tnode.statics.map((held) => [held.field, held.position, lift(held.value)]),
      })),
      holes: entry.holes.map((hole) => [hole.tnode, hole.field, hole.position, hole.kind]),
    });
    let found = derivations.find((candidate) => shapeOf(schema, candidate) === wanted);
    if (found === undefined && !others) {
      // A template instantiated inside `svg` or `math` is derived in that namespace when it is met.
      others = true;
      deriveAll(Namespace.svg);
      deriveAll(Namespace.mathml);
      found = derivations.find((candidate) => shapeOf(schema, candidate) === wanted);
    }
    if (found === undefined) {
      throw new Error(`no derivation gives template ${id}: ${wanted}`);
    }
    matched.set(id, found);
    return found;
  };
  const ops = batch.ops.map((op) => {
    switch (op.op) {
      case "root":
        return { op: "root", value: lift(op.value) };
      case "create":
        return op.type === null
          ? { op: "createOpen", node: op.node, named: op.fields.map(([name, held]) => [text(name), lift(held)]) }
          : { op: "create", node: op.node, type: typeKeys.get(op.type), fields: op.fields.map(([field, held]) => [field, lift(held)]) };
      case "instance":
        return { op: "instance", base: op.base, key: `wire ${op.template}`, template: templateOf(op.template), values: op.values.map(lift) };
      default:
        throw new Error(`a first batch holds the op ${op.op}`);
    }
  });
  // The engine counts every string a live value holds as it places it.
  const hold = (text) => tables.holdString(text);
  for (const op of ops) {
    if (op.op === "root") {
      eachString(op.value, hold);
    } else if (op.op === "create") {
      op.fields.forEach(([, held]) => eachString(held, hold));
    } else if (op.op === "createOpen") {
      op.named.forEach(([name, held]) => {
        hold(name);
        eachString(held, hold);
      });
    } else {
      op.values.forEach((held) => eachString(held, hold));
    }
  }
  const again = commit(schema, tables, ops, { reset: false, epoch: 0, sequence: 0 }, true).batch;
  const length = Math.min(again.length, bytes.length);
  for (let index = 0; index < length; index += 1) {
    if (again[index] !== bytes[index]) {
      throw new Error(`byte ${index} is ${again[index]}, and the Rust batch has ${bytes[index]} (cell ${index >> 2})`);
    }
  }
  equal(again.length, bytes.length, "the batch's length");
}

let scripts = 0;
for (const program of readdirSync(scriptsRoot).sort()) {
  // The limit probes are no scripts.
  if (program === "probes") {
    continue;
  }
  for (const file of readdirSync(join(scriptsRoot, program)).sort()) {
    if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
      continue;
    }
    const base = join(scriptsRoot, program, file.slice(0, -".json".length));
    const script = JSON.parse(readFileSync(`${base}.json`, "utf8"));
    const bytes = existsSync(`${base}.nxcs`) ? new Uint8Array(readFileSync(`${base}.nxcs`)) : new Uint8Array(0);
    if (bytes.length === 0) {
      continue;
    }
    scripts += 1;
    check(`${program}/${file}: the first batch encodes again to its bytes`, () => reencode(script, splitBatches(bytes)[0]));
  }
}
check("every session script that starts was encoded again", () => {
  if (scripts < 60) {
    throw new Error(`only ${scripts} scripts`);
  }
});

check("the node id allocator gives fresh runs end to end", () => {
  const runs = new NodeRuns();
  equal([runs.allocate(3), runs.allocate(0), runs.allocate(1), runs.nextFresh], [0, 3, 3, 4], "runs");
});

check("a number is written as an int by its value where no type says float", () => {
  const untyped = [1, -3, 0, 2 ** 53, -(2 ** 53)].map((value) => writesAsInt(value, DECLARED_ANY));
  equal(untyped, [true, true, true, true, true], "integral numbers");
  const floats = [1.5, -0, NaN, Infinity, -Infinity, 2 ** 53 + 2].map((value) => writesAsInt(value, DECLARED_ANY));
  equal(floats, [false, false, false, false, false, false], "numbers that stay floats");
  // Where the type says int, an integral number from -2^53 to 2^53 is an int, `-0` included,
  // which is the int `0` there. Anything else is the float it is: a fraction, NaN, an infinity,
  // and a whole number beyond 2^53, whether a host passed it or the program computed it. A
  // number of 2^63 or more is never wrapped to 64 bits.
  const ints = [1, -0, 2 ** 53, -(2 ** 53)];
  equal(ints.map((value) => writesAsInt(value, DECLARED_INT)), [true, true, true, true], "ints at an int position");
  const wide = [2 ** 53 + 2, -(2 ** 53) - 2, 2 ** 60, 2 ** 63, 2 ** 64, 2 ** 40 * 2 ** 40, 1e20, -1e20, 1e300, Number.MAX_VALUE];
  const others = [1.5, NaN, Infinity, -Infinity, ...wide];
  equal(others.map((value) => writesAsInt(value, DECLARED_INT)), others.map(() => false), "floats at an int position");
  const written = [1.5, -0, 2 ** 53].map((value) => numberValue(value, DECLARED_INT)).map(({ tag, value }) => [tag, String(value)]);
  equal(written, [["float", "1.5"], ["int", "0"], ["int", "9007199254740992"]], "a fraction, a negative zero and 2^53 at an int position");
  const sent = wide.map((value) => numberValue(value, DECLARED_INT)).map(({ tag, value }) => [tag, value]);
  equal(sent, wide.map((value) => ["float", value]), "whole numbers beyond 2^53 at an int position");
});

check("the root entry imports nothing, so it runs from the committed build with no node_modules", () => {
  const root = readFileSync(resolve(testRoot, "../dist/src/index.js"), "utf8");
  const imports = root.match(/^\s*import\s.*$|\bfrom\s+["'][^"']+["'];?$|\bimport\(/gm) ?? [];
  equal(imports, [], "the imports of dist/src/index.js");
  if (root.includes("@nx-lang/value-stream")) {
    throw new Error("dist/src/index.js names @nx-lang/value-stream");
  }
});

if (failures > 0) {
  console.error(`${failures} check(s) failed`);
  process.exit(1);
}
