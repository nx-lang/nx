/**
 * The two builds of the `session` entry: `dist/src/session/index.js`, the guarded build a client
 * ships, and `dist/src/session/metered.js`.
 *
 * The guarded bundle must hold no meter attribution code and no per-site table, neither bundle may
 * hold a second copy of the evaluator (each takes it from the root entry, so a program the root
 * entry prepared is a program to the engine), the root entry must import nothing, and the two
 * builds must give the same value and spend the same fuel, or fail alike, for every render-once
 * record and every session script start.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { environment, linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import * as guarded from "../dist/src/session/index.js";
import * as metered from "../dist/src/session/metered.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const dist = resolve(testRoot, "../dist/src");
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const recordsRoot = resolve(testRoot, "../../../specs/value-stream/render-once");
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

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

/** The module specifiers a bundle imports. */
function importsOf(source) {
  return [...new Set([...source.matchAll(/\bfrom\s*"([^"]+)"/g)].map((found) => found[1]))].sort();
}

const guardedSource = readFileSync(join(dist, "session/index.js"), "utf8");
const meteredSource = readFileSync(join(dist, "session/metered.js"), "utf8");
const rootSource = readFileSync(join(dist, "index.js"), "utf8");

// What only attribution needs: the names a report gives its events and its flushes, and the key
// of the per-site table.
const attribution = ['"holeRun"', '"derivedRun"', '"handlerRun"', '"instantiation"', "flushes", "count:1}"];

check("the guarded bundle holds no meter attribution code and no per-site table", () => {
  for (const mark of attribution) {
    assert(!guardedSource.includes(mark), `the guarded bundle holds ${mark}`);
    assert(meteredSource.includes(mark), `the metered bundle does not hold ${mark}, so the mark tests nothing`);
  }
  assert(guarded.$session.metered === false && metered.$session.metered === true, "the builds do not say which they are");
  assert(guardedSource.length < meteredSource.length, "the guarded bundle is no smaller than the metered one");
});

// What only a test's dump and copy of a session need: the keys the dump writer gives an object of
// the program, one seen twice, a map and bytes; a key each of the dumps of the node runs, the kept
// store, the tables and the engine's caches; and the journal's whole copy.
const testOnly = ["$program", "$seen", "$map", "$bytes", "nextFresh:", "orphans:", "journal:[", "extended:", 'case"release":return{', "<not written>"];

check("the guarded bundle holds no dump writer and no copy path of a session (RF54)", () => {
  for (const mark of testOnly) {
    assert(!guardedSource.includes(mark), `the guarded bundle holds ${mark}`);
    assert(meteredSource.includes(mark), `the metered bundle does not hold ${mark}, so the mark tests nothing`);
  }
  // The one class of the copy path is the token a copy is made from, which holds the session as `of`.
  assert(!/\bthis\.of=/.test(guardedSource) && /\bthis\.of=/.test(meteredSource), "the guarded bundle holds the copy token");
  for (const name of ["dump", "clone", "setLimits", "probe", "liveItems", "identity", "takeMeterReport"]) {
    assert(!(name in guarded.$session) && name in metered.$session, `$session.${name}`);
  }
});

check("the session bundles take the evaluator from the root entry, and the root entry imports nothing", () => {
  for (const [name, source] of [["session", guardedSource], ["session/metered", meteredSource]]) {
    const found = importsOf(source);
    assert(
      JSON.stringify(found) === JSON.stringify(["../index.js", "@nx-lang/value-stream"]),
      `the ${name} bundle imports ${JSON.stringify(found)}`,
    );
    // The evaluator's own diagnostics are in the root entry alone.
    assert(!source.includes("Unknown NX IR node kind"), `the ${name} bundle holds the evaluator`);
    assert(!source.includes("NX IR image is malformed"), `the ${name} bundle holds the image reader`);
  }
  assert(!/^(?:import|export)\b[^\n]*\bfrom\s*"/m.test(rootSource) && !/^import\s*"/m.test(rootSource), "the root entry imports a module");
});

const programs = new Map();
function loadProgram(name) {
  let modules = programs.get(name);
  if (modules === undefined) {
    const dir = join(corpusRoot, name, "expected");
    modules = new Map();
    for (const file of readdirSync(dir)) {
      if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
        const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
        modules.set(module.identity, module);
      }
    }
    programs.set(name, modules);
  }
  return modules;
}

const link = (modules, entry) => linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });

/** A value as text that tells `-0` from `0`, a NaN from `null` and an infinity from a number. */
const written = (value) => JSON.stringify(value, (_, held) => (typeof held === "number" && (!Number.isFinite(held) || Object.is(held, -0)) ? `number ${Object.is(held, -0) ? "-0" : String(held)}` : held));

/** What one build makes of a render: its value and fuel, or its failure. */
function outcome(build, program, root, args, options) {
  const meter = {};
  try {
    const rendered = build.$session.render(program, root, args, { ...options, meter });
    // The guarded build writes no batch: its value is the value sink's, as the metered build's is.
    if ((rendered.batch === undefined) !== (build === guarded)) {
      throw new Error(build === guarded ? "the guarded build wrote a batch" : "the metered build wrote no batch");
    }
    return { value: written(rendered.value), fuel: rendered.fuel, liveNodes: rendered.liveNodes, liveItems: rendered.liveItems, meter };
  } catch (error) {
    const diagnostic = error?.diagnostics?.[0];
    if (diagnostic === undefined) {
      throw error;
    }
    return { failure: diagnostic.limit === undefined ? diagnostic.code : `${diagnostic.code}:${diagnostic.limit.name}`, meter };
  }
}

const differing = [];
let compared = 0;
let reported = 0;
function compare(label, program, root, args, options) {
  const [left, right] = [outcome(guarded, program, root, args, options), outcome(metered, program, root, args, options)];
  compared += 1;
  if (Object.keys(left.meter).length > 0) {
    differing.push(`${label}: the guarded build wrote to the meter option`);
  }
  if (right.failure === undefined && right.meter.sites !== undefined) {
    reported += 1;
  }
  if (left.failure !== right.failure || left.value !== right.value || left.fuel !== right.fuel || left.liveNodes !== right.liveNodes || left.liveItems !== right.liveItems) {
    differing.push(`${label}: guarded ${left.failure ?? `${left.fuel} fuel`}, metered ${right.failure ?? `${right.fuel} fuel`}${left.value === right.value ? "" : ", and the values differ"}`);
  }
}

check("the guarded and the metered build give the same values and spend the same fuel for the corpus", () => {
  for (const file of readdirSync(recordsRoot).sort()) {
    const name = file.replace(/\.json$/, "");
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
      compare(`${name} ${entrypoint.module}::${entrypoint.function}${entrypoint.case === undefined ? "" : `#${entrypoint.case}`}`, program, entrypoint.function, args, options);
    }
  }
  for (const name of readdirSync(scriptsRoot).sort()) {
    // The limit probes are no scripts.
    if (name === "probes") {
      continue;
    }
    for (const file of readdirSync(join(scriptsRoot, name)).sort()) {
      if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
        continue;
      }
      const script = JSON.parse(readFileSync(join(scriptsRoot, name, file), "utf8"));
      const options = { ...script.options };
      delete options.maxStackBytes;
      if (Object.keys(script.environment ?? {}).length > 0) {
        options.environment = environment(script.environment);
      }
      compare(`${name}/${file}`, link(loadProgram(script.program), script.module), script.root, script.arguments ?? {}, options);
    }
  }
  assert(differing.length === 0, `${differing.length} of ${compared} differ:\n${differing.slice(0, 20).join("\n")}`);
  assert(compared >= 500, `only ${compared} renders were compared`);
  assert(reported >= 400, `the metered build reported only ${reported} renders`);
});

if (failures > 0) {
  process.exitCode = 1;
}
