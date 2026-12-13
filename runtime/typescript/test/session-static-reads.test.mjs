/**
 * Static slot reads (design D10 of add-typescript-session; `src/session/static-reads.ts`).
 *
 * Three checks over the conformance corpus (`specs/ir-conformance/`):
 *
 * - The derivation, node by node: every node of every module is asked whether it is an exact
 *   read, and each that is one is checked against a walk of the image this test makes itself. It
 *   holds only the node kinds and operators the rule admits, its slots are the slots those nodes
 *   read, ascending and each once, and its depth is the walk's.
 * - What an exact read answers over a frame: its value where every slot is bound to what it reads,
 *   and `INEXACT` for an unbound slot, an operand of the wrong type, a member of a list, of a markup
 *   formula or of a record that does not store it.
 * - That an exact read never answers anything but what ordinary evaluation gives: each sampled
 *   read is run over generated frames (`NaN`, `-0`, integers outside the safe range, infinities,
 *   strings against numbers, lists, fragments, handlers) and beside it the evaluator's `evalNode`
 *   over the same frame; a read that answers must answer the evaluator's value, and one the
 *   evaluator fails on must answer `INEXACT`.
 * - That the engine's use of it changes nothing: every render-once entrypoint is rendered by the
 *   metered build twice, with exact reads and over hole bodies that turn them off, and the batch,
 *   the fuel, the live nodes, the meter report or the failure must be the same; and that exact
 *   reads ran in the first and not in the second, by the metered build's count of them.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { NxFragment, evalNode, evaluate } from "../dist/src/evaluate.js";
import { binaryOperators, nodeKinds, unaryOperators } from "../dist/src/image.js";
import { madeHandlers } from "../dist/src/lifecycle.js";
import { environment, linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import { $session } from "../dist/src/session/metered.js";
import { INEXACT, MAX_EXACT_DEPTH, exactCondition, exactRead } from "../dist/src/session/static-reads.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const recordsRoot = resolve(testRoot, "../../../specs/value-stream/render-once");

let failures = 0;
let passed = 0;
function check(label, run) {
  try {
    run();
    passed += 1;
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").slice(0, 8).join("\n  ")}`);
  }
}

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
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

function link(modules, entry) {
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

const programNames = readdirSync(corpusRoot, { withFileTypes: true })
  .filter((entry) => entry.isDirectory()).map((entry) => entry.name).sort();

// ------------------------------------------------------------------------------ the derivation

const STRICT = new Set(["add", "sub", "mul", "lt", "le", "gt", "ge", "eq", "ne"]);
const TEXT = new Set(["boolean", "float64", "int", "int32", "int64"]);

/**
 * This test's own reading of the rule: the slots node `node` reads and how deep it nests, or
 * `undefined` when a node of it is not one the rule admits.
 */
function walk(image, node, depth = MAX_EXACT_DEPTH) {
  if (depth === 0 || node >= image.entryCount("nodes")) {
    return undefined;
  }
  const entry = image.entry("nodes", node);
  const under = (nodes) => {
    const slots = new Set();
    let deepest = 0;
    for (const child of nodes) {
      const found = walk(image, child, depth - 1);
      if (found === undefined) {
        return undefined;
      }
      found.slots.forEach((slot) => slots.add(slot));
      deepest = Math.max(deepest, found.depth);
    }
    return { slots: [...slots].sort((left, right) => left - right), depth: deepest + 1 };
  };
  switch (entry[0]) {
    case nodeKinds.bool:
    case nodeKinds.string:
      return { slots: [], depth: 1 };
    case nodeKinds.number:
      // An integer outside the safe range (constant kind 1) is refused where it is read.
      return image.entry("constants", entry[1])[0] === 1 ? undefined : { slots: [], depth: 1 };
    case nodeKinds.slot:
      return { slots: [entry[1]], depth: 1 };
    case nodeKinds.member:
      return under([entry[1]]);
    case nodeKinds.text:
      return TEXT.has(image.string(entry[2])) ? under([entry[1]]) : undefined;
    case nodeKinds.unary:
      return unaryOperators[entry[1]] === undefined ? undefined : under([entry[2]]);
    case nodeKinds.binary:
      return STRICT.has(binaryOperators[entry[1]]) ? under([entry[2], entry[3]]) : undefined;
    default:
      return undefined;
  }
}

const counts = { nodes: 0, exact: 0, withSlots: 0, ifs: 0, conditions: 0 };
const byProgram = [];
/** Exact reads to run over frames below: `[linked, node, read, program]`. */
const samples = [];
let constants = 0;
for (const name of programNames) {
  check(`${name}: each node's exactness is the rule's, with the slots its nodes read`, () => {
    const modules = loadProgram(name);
    const own = { exact: 0, conditions: 0 };
    for (const identity of [...modules.keys()].sort()) {
      let linked;
      let program;
      try {
        program = link(modules, identity);
        linked = program.entry;
      } catch {
        // A module that does not link alone is read through the module that imports it.
        continue;
      }
      const image = linked.module.artifact;
      for (let node = 0; node < image.entryCount("nodes"); node += 1) {
        counts.nodes += 1;
        const wanted = walk(image, node);
        const found = exactRead(linked, node);
        assert((found === undefined) === (wanted === undefined), `${identity} node ${node}: exact is ${found !== undefined}, and the rule says ${wanted !== undefined}`);
        const kind = image.entry("nodes", node)[0];
        if (kind === nodeKinds.if) {
          counts.ifs += 1;
        }
        const condition = exactCondition(linked, node);
        if (kind !== nodeKinds.if) {
          assert(condition === undefined, `${identity} node ${node}: a node that is no plain if has an exact condition`);
        } else {
          const entry = image.entry("nodes", node);
          const inner = walk(image, entry[1]);
          assert((condition === undefined) === (inner === undefined), `${identity} node ${node}: the condition's exactness differs from the rule's`);
          if (condition !== undefined) {
            counts.conditions += 1;
            own.conditions += 1;
            assert(condition.then === entry[2], `${identity} node ${node}: the branch taken`);
            assert(condition.otherwise === (entry[3] === 0xffffffff ? undefined : entry[3]), `${identity} node ${node}: the branch not taken`);
            assert(JSON.stringify(condition.read.slots) === JSON.stringify(inner.slots), `${identity} node ${node}: the condition's slots`);
          }
        }
        if (found === undefined) {
          continue;
        }
        counts.exact += 1;
        own.exact += 1;
        assert(JSON.stringify(found.slots) === JSON.stringify(wanted.slots), `${identity} node ${node}: slots ${JSON.stringify(found.slots)}, and its nodes read ${JSON.stringify(wanted.slots)}`);
        assert(found.depth === wanted.depth, `${identity} node ${node}: depth ${found.depth}, and its nodes nest ${wanted.depth} deep`);
        if (found.slots.length > 0) {
          counts.withSlots += 1;
          // With nothing bound, the first slot it reads is unbound, which ordinary evaluation refuses.
          assert(found.run([]) === INEXACT, `${identity} node ${node}: it answers over a frame that binds nothing`);
        } else {
          const value = found.run([]);
          assert(value === INEXACT || ["string", "number", "boolean"].includes(typeof value), `${identity} node ${node}: a read of no slot gives ${typeof value}`);
        }
        // Every read of a slot, and the constants up to a bound.
        if (found.slots.length > 0 || constants < 2000) {
          constants += found.slots.length > 0 ? 0 : 1;
          samples.push([linked, node, found, program]);
        }
      }
    }
    byProgram.push(`${name} ${own.exact}/${own.conditions}`);
  });
}

check("the corpus holds exact reads of slots and exact conditions", () => {
  assert(counts.withSlots > 100 && counts.conditions > 10, JSON.stringify(counts));
});

// ------------------------------------------------------------------- what a read answers

/** An evaluation of the evaluator's own, with no engine attached and no operation budget. */
function newEvaluation() {
  let made;
  evaluate({}, () => {}, (evaluation) => {
    made = evaluation;
  });
  return made;
}

/** What ordinary evaluation gives for node `node` over `frame`: `{ value }`, or `{ failed }` where it throws. */
function ordinary(program, linked, node, frame) {
  const evaluation = newEvaluation();
  const context = { program, linked, declaration: linked.module.declarations[0], frame, evaluation, depth: 0 };
  try {
    return { value: evalNode(node, context) };
  } catch (error) {
    return { failed: error };
  }
}

/** Evaluates node `node` as the rule's semantics say, over `frame`, or gives `INEXACT`. */
function reference(image, node, frame, literal) {
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.bool:
      return entry[1] !== 0;
    case nodeKinds.string:
      return image.string(entry[1]);
    case nodeKinds.number:
      // A number literal's value is the image's to say, and the evaluator reads it.
      return literal(node);
    case nodeKinds.slot:
      return frame[entry[1]] === undefined ? INEXACT : frame[entry[1]];
    case nodeKinds.member: {
      const base = reference(image, entry[1], frame, literal);
      if (base === INEXACT) {
        return base;
      }
      const name = image.string(entry[2]);
      if (typeof base !== "object" || base === null || Array.isArray(base) || base.$type === "$content" || !Object.hasOwn(base, name)) {
        return INEXACT;
      }
      return base[name];
    }
    case nodeKinds.text: {
      const value = reference(image, entry[1], frame, literal);
      if (value === INEXACT) {
        return value;
      }
      const carried = image.string(entry[2]) === "boolean" ? "boolean" : "number";
      return typeof value === carried ? String(value) : INEXACT;
    }
    case nodeKinds.unary: {
      const value = reference(image, entry[2], frame, literal);
      if (value === INEXACT) {
        return value;
      }
      return unaryOperators[entry[1]] === "neg"
        ? (typeof value === "number" ? -value : INEXACT)
        : (typeof value === "boolean" ? !value : INEXACT);
    }
    case nodeKinds.binary: {
      const lhs = reference(image, entry[2], frame, literal);
      if (lhs === INEXACT) {
        return lhs;
      }
      const rhs = reference(image, entry[3], frame, literal);
      if (rhs === INEXACT) {
        return rhs;
      }
      const operator = binaryOperators[entry[1]];
      if (operator === "eq" || operator === "ne") {
        if (typeof lhs !== typeof rhs || !["string", "number", "boolean"].includes(typeof lhs)) {
          return INEXACT;
        }
        return (lhs === rhs) === (operator === "eq");
      }
      if (typeof lhs !== "number" || typeof rhs !== "number") {
        return INEXACT;
      }
      return { add: lhs + rhs, sub: lhs - rhs, mul: lhs * rhs, lt: lhs < rhs, le: lhs <= rhs, gt: lhs > rhs, ge: lhs >= rhs }[operator];
    }
    default:
      throw new Error("not a node of an exact read");
  }
}

/** The member names read of each slot along a member chain, so a frame can hold records that store them. */
function membersOf(image, node, out = new Map()) {
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.member: {
      let base = entry[1];
      const path = [image.string(entry[2])];
      while (image.entry("nodes", base)[0] === nodeKinds.member) {
        path.unshift(image.string(image.entry("nodes", base)[2]));
        base = image.entry("nodes", base)[1];
      }
      if (image.entry("nodes", base)[0] === nodeKinds.slot) {
        const slot = image.entry("nodes", base)[1];
        out.set(slot, [...(out.get(slot) ?? []), path]);
      } else {
        membersOf(image, base, out);
      }
      break;
    }
    case nodeKinds.text:
      membersOf(image, entry[1], out);
      break;
    case nodeKinds.unary:
      membersOf(image, entry[2], out);
      break;
    case nodeKinds.binary:
      membersOf(image, entry[2], out);
      membersOf(image, entry[3], out);
      break;
    default:
      break;
  }
  return out;
}

check("an exact read answers what the rule's semantics give over a frame, and INEXACT where they refuse", () => {
  // The leaves a frame's records hold, by round: numbers, strings, booleans, and values no exact read reads through.
  const leaves = [
    () => 7, () => "seven", () => true, () => 2.5, () => [1, 2], () => ({ $type: "$content" }), () => null,
    () => NaN, () => -0, () => 2 ** 53 + 2,
  ];
  let answered = 0;
  let refused = 0;
  let literals = 0;
  for (const [linked, node, read, program] of samples) {
    if (read.slots.length === 0) {
      continue;
    }
    const image = linked.module.artifact;
    const literal = (index) => {
      literals += 1;
      const evaluated = ordinary(program, linked, index, []);
      assert(!("failed" in evaluated), `${linked.module.identity} node ${index}: the evaluator refuses a number literal an exact read holds`);
      return evaluated.value;
    };
    const members = membersOf(image, node);
    for (let round = 0; round < leaves.length * 2; round += 1) {
      const frame = [];
      read.slots.forEach((slot, position) => {
        const leaf = leaves[(round + (round >= leaves.length ? position : 0)) % leaves.length];
        const paths = members.get(slot);
        if (paths === undefined) {
          frame[slot] = leaf();
          return;
        }
        const record = { $type: "R" };
        for (const path of paths) {
          let at = record;
          path.forEach((name, index) => {
            if (index === path.length - 1) {
              at[name] = leaf();
            } else {
              at[name] = typeof at[name] === "object" && at[name] !== null && !Array.isArray(at[name]) ? at[name] : { $type: "R" };
              at = at[name];
            }
          });
        }
        frame[slot] = record;
      });
      const wanted = reference(image, node, frame, literal);
      const found = read.run(frame);
      assert(Object.is(found, wanted), `${linked.module.identity} node ${node} round ${round}: found ${String(found)}, the rule gives ${String(wanted)}`);
      if (found === INEXACT) {
        refused += 1;
      } else {
        answered += 1;
      }
    }
    // A record that stores no member read of it leaves the read to ordinary evaluation.
    if (members.size > 0) {
      const frame = [];
      read.slots.forEach((slot) => {
        frame[slot] = { $type: "R" };
      });
      assert(read.run(frame) === INEXACT, `${linked.module.identity} node ${node}: a member no record stores was read`);
    }
  }
  assert(answered > 500 && refused > 100 && literals > 100, `answered ${answered}, refused ${refused}, number literals read ${literals}`);
});

// ------------------------------------------------- an exact read beside ordinary evaluation

/** A generator of the same numbers on every run (mulberry32). */
function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

check("an exact read answers what evalNode gives over generated frames, and INEXACT wherever evalNode fails", () => {
  const first = samples.find(([linked]) => linked.module.declarations.length > 0)[0];
  const fragment = () => new NxFragment(first, first.module.declarations[0], 0, 0, 0, 0, "R", false, [], [], [], [], undefined, undefined, undefined);
  const handler = () => {
    const made = { $type: "ActionHandler" };
    madeHandlers.add(made);
    return made;
  };
  // The values where an exact read and ordinary evaluation could part, beside the ordinary ones.
  const leaves = [
    () => NaN, () => -0, () => 0, () => 2 ** 53 + 2, () => -(2 ** 53 + 2), () => Infinity, () => -Infinity, () => 1e21, () => 5e-324,
    () => 7, () => -3, () => 2.5, () => 0.1, () => "", () => "7", () => "seven", () => "NaN", () => true, () => false,
    () => [], () => [7], () => [1, 2], () => ({ $type: "$content" }), () => ({ $type: "R", value: 7 }), fragment, handler,
  ];
  const random = seeded(0x5eed);
  let answered = 0;
  let refused = 0;
  let failedBoth = 0;
  const kinds = { nan: 0, negativeZero: 0, unsafe: 0, fragment: 0, handler: 0 };
  for (const [linked, node, read, program] of samples) {
    if (read.slots.length === 0) {
      // A read of no slot is a constant: once.
      const evaluated = ordinary(program, linked, node, []);
      const found = read.run([]);
      if ("failed" in evaluated) {
        assert(found === INEXACT, `${linked.module.identity} node ${node}: it answers ${String(found)} where evalNode fails`);
      } else if (found !== INEXACT) {
        assert(Object.is(found, evaluated.value), `${linked.module.identity} node ${node}: found ${String(found)}, evalNode gives ${String(evaluated.value)}`);
        answered += 1;
      }
      continue;
    }
    const image = linked.module.artifact;
    const members = membersOf(image, node);
    for (let round = 0; round < 24; round += 1) {
      // Mostly numbers in the first rounds, so the arithmetic and the comparisons answer; anything after.
      const pick = () => leaves[Math.floor(random() * (round < 8 ? 13 : leaves.length))]();
      const frame = [];
      for (const slot of read.slots) {
        const paths = members.get(slot);
        if (paths === undefined) {
          frame[slot] = pick();
          continue;
        }
        const record = { $type: "R" };
        for (const path of paths) {
          let at = record;
          path.forEach((name, index) => {
            if (index === path.length - 1) {
              at[name] = pick();
            } else {
              at[name] = typeof at[name] === "object" && at[name] !== null && !Array.isArray(at[name]) && !(at[name] instanceof NxFragment) && !madeHandlers.has(at[name])
                ? at[name] : { $type: "R" };
              at = at[name];
            }
          });
        }
        frame[slot] = record;
      }
      const found = read.run(frame);
      const evaluated = ordinary(program, linked, node, frame);
      const where = `${linked.module.identity} node ${node} round ${round}`;
      if ("failed" in evaluated) {
        assert(found === INEXACT, `${where}: it answers ${String(found)} where evalNode fails with ${String(evaluated.failed?.message ?? evaluated.failed)}`);
        failedBoth += 1;
        continue;
      }
      if (found === INEXACT) {
        // Ordinary evaluation's to decide: a value the read does not handle.
        refused += 1;
        continue;
      }
      assert(Object.is(found, evaluated.value), `${where}: found ${String(found)}, evalNode gives ${String(evaluated.value)}`);
      answered += 1;
      if (typeof found === "number" || typeof found === "string") {
        kinds.nan += Number.isNaN(found) || found === "NaN" ? 1 : 0;
        kinds.negativeZero += Object.is(found, -0) ? 1 : 0;
        kinds.unsafe += typeof found === "number" && Number.isFinite(found) && !Number.isSafeInteger(found) && Number.isInteger(found) ? 1 : 0;
      }
      kinds.fragment += found instanceof NxFragment ? 1 : 0;
      kinds.handler += typeof found === "object" && found !== null && madeHandlers.has(found) ? 1 : 0;
    }
  }
  console.log(`# beside evalNode: ${answered} answered the same, ${refused} left to it, ${failedBoth} failed in both; answers ${JSON.stringify(kinds)}`);
  assert(answered > 5000 && failedBoth > 300, `answered ${answered}, failed in both ${failedBoth}`);
  assert(kinds.nan > 0 && kinds.negativeZero > 0 && kinds.unsafe > 0 && kinds.fragment > 0 && kinds.handler > 0, JSON.stringify(kinds));
});

// ----------------------------------------------------------- the engine with and without

/** Hole bodies that are not the engine's own, so no exact read is used, and that run each body as the engine's do. */
const plainBodies = { run: (body, context, engine) => $session.bodies.run(body, context, engine) };

/** The exact reads the metered build counted: over the engine's own bodies, and over `plainBodies`. */
const exactReads = [0, 0];
/** The held constructions' fragments made with no run, counted the same way. */
const heldFragments = [0, 0];

function outcome(program, root, args, options, bodies) {
  const meter = {};
  try {
    const rendered = $session.render(program, root, args, { ...options, meter }, bodies);
    exactReads[bodies === undefined ? 0 : 1] += rendered.exactReads;
    heldFragments[bodies === undefined ? 0 : 1] += rendered.heldFragments;
    return { batch: Buffer.from(rendered.batch).toString("base64"), fuel: rendered.fuel, liveNodes: rendered.liveNodes, meter };
  } catch (error) {
    const diagnostic = error?.diagnostics?.[0];
    if (diagnostic === undefined) {
      throw error;
    }
    return { failure: diagnostic.code, message: diagnostic.message, limit: diagnostic.limit };
  }
}

let renders = 0;
for (const file of readdirSync(recordsRoot).sort()) {
  const name = file.replace(/\.json$/, "");
  check(`${name}: every entrypoint renders the same with exact reads and without`, () => {
    const manifest = JSON.parse(readFileSync(join(corpusRoot, name, "program.json"), "utf8"));
    const modules = loadProgram(name);
    for (const entrypoint of manifest.entrypoints ?? []) {
      const program = link(modules, entrypoint.module);
      const params = program.functionEntrypoints.get(entrypoint.function)?.kind.params ?? [];
      const args = {};
      (entrypoint.arguments ?? []).forEach((argument, index) => {
        if (index < params.length) {
          args[params[index].name] = argument;
        }
      });
      const options = entrypoint.environment === undefined ? {} : { environment: environment(entrypoint.environment) };
      const exact = JSON.stringify(outcome(program, entrypoint.function, args, options, undefined));
      const plain = JSON.stringify(outcome(program, entrypoint.function, args, options, plainBodies));
      renders += 1;
      assert(exact === plain, `${entrypoint.module}::${entrypoint.function}: with exact reads ${exact.slice(0, 300)}, without ${plain.slice(0, 300)}`);
    }
  });
}

check("exact reads and held fragments made with no run ran over the engine's own bodies, and none over bodies that turn them off", () => {
  assert(exactReads[0] > 100 && exactReads[1] === 0, `exact reads counted: ${exactReads[0]} with, ${exactReads[1]} without`);
  assert(
    heldFragments[0] > 100 && heldFragments[1] === 0, `held fragments made with no run: ${heldFragments[0]} with, ${heldFragments[1]} without`,
  );
});

console.log(
  `# static reads: ${counts.exact} of ${counts.nodes} nodes are exact reads (${counts.withSlots} read a slot), `
  + `${counts.conditions} of ${counts.ifs} plain ifs have an exact condition, ${renders} entrypoints rendered both ways `
  + `(${exactReads[0]} exact reads ran, ${heldFragments[0]} held fragments made with no run): `
  + `${passed} pass, ${failures} fail`,
);
console.log(`# exact reads / exact conditions by program: ${byProgram.join(", ")}`);
if (failures > 0) {
  process.exit(1);
}
