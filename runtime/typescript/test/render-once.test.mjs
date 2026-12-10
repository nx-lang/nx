/**
 * The render-once conformance: `renderOnce` against every render-once record
 * (`specs/value-stream/render-once/`) and the start of every session script
 * (`specs/value-stream/runtime/`).
 *
 * For a record, the entry module, entrypoint, arguments and root environment come from the
 * program's `program.json`; the mirror's tagged read of the batch must be the recorded value, then
 * the fuel and the meter report, or the failure as the records hold it: the code, with `:` and the
 * limit's name when the diagnostic names a limit. For a script, the first batch's bytes, the
 * mirror value, the fuel, the live nodes, the live items and the meter report must be the script's
 * `start`. For a limit probe (`runtime/probes/`), the start's outcome at each value where it changes,
 * in each sweep and each crossed sweep. A
 * difference fails, naming the program, the entrypoint or script, and the first differing byte,
 * site or path.
 *
 * `expected` lists the differences that are meant: each names an entry and the divergence
 * `docs/nx-ir-format.md` documents for it.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, splitBatches } from "@nx-lang/value-stream";

import { environment, linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import { $session } from "../dist/src/session/metered.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const recordsRoot = resolve(testRoot, "../../../specs/value-stream/render-once");
const scriptsRoot = resolve(testRoot, "../../../specs/value-stream/runtime");

/**
 * The differences that are meant, by `program entry` for a record and `program/script` for a
 * script start. Each value says which divergence of `docs/nx-ir-format.md` it is.
 */
const expected = new Map([
]);

const only = process.env.NX_RENDER_ONLY;
let failures = 0;
let passed = 0;
const differing = [];
function check(label, run) {
  if (only !== undefined && !label.includes(only)) {
    return;
  }
  try {
    run();
    passed += 1;
    if (expected.has(label)) {
      failures += 1;
      console.log(`not ok - ${label}\n  listed as an expected difference, and it does not differ: ${expected.get(label)}`);
    }
  } catch (error) {
    if (expected.has(label)) {
      console.log(`ok - ${label} # differs as expected: ${expected.get(label)}`);
      return;
    }
    failures += 1;
    differing.push(label);
    const text = process.env.NX_RENDER_STACK ? String(error?.stack ?? error) : String(error?.message ?? error);
    console.log(`not ok - ${label}\n  ${text.split("\n").slice(0, 12).join("\n  ")}`);
  }
}

/** The modules of a corpus program, prepared, by identity. */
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

function link(modules, entry) {
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

/** The first path at which two JSON values differ, or `undefined` when they are equal. */
function firstDifference(found, wanted, path = "") {
  if (found === wanted) {
    return undefined;
  }
  const plain = (value) => typeof value === "object" && value !== null;
  if (!plain(found) || !plain(wanted) || Array.isArray(found) !== Array.isArray(wanted)) {
    return `${path || "/"}: found ${JSON.stringify(found)}, expected ${JSON.stringify(wanted)}`;
  }
  if (Array.isArray(found)) {
    for (let index = 0; index < Math.max(found.length, wanted.length); index += 1) {
      const inner = firstDifference(found[index], wanted[index], `${path}/${index}`);
      if (inner !== undefined) {
        return inner;
      }
    }
    return undefined;
  }
  for (const key of [...new Set([...Object.keys(found), ...Object.keys(wanted)])].sort()) {
    const inner = firstDifference(found[key], wanted[key], `${path}/${key}`);
    if (inner !== undefined) {
      return inner;
    }
  }
  return undefined;
}

function sameJson(found, wanted, what) {
  const difference = firstDifference(JSON.parse(JSON.stringify(found ?? null)), wanted ?? null);
  if (difference !== undefined) {
    throw new Error(`${what} differs at ${difference}`);
  }
}

/** A meter report against the recorded one: the first site that differs is named. */
function sameMeter(found, wanted) {
  const name = (site) => JSON.stringify(Object.fromEntries(["module", "kind", "template", "hole", "node", "name"]
    .filter((key) => site[key] !== undefined).map((key) => [key, site[key]])));
  const foundSites = new Map((found.sites ?? []).map((site) => [name(site), site]));
  const wantedSites = new Map((wanted.sites ?? []).map((site) => [name(site), site]));
  for (const key of [...new Set([...wantedSites.keys(), ...foundSites.keys()])]) {
    const [left, right] = [foundSites.get(key), wantedSites.get(key)];
    if (JSON.stringify(left) !== JSON.stringify(right && Object.fromEntries(Object.keys(left ?? right).map((field) => [field, right[field]])))
      || left === undefined || right === undefined || firstDifference(left, right) !== undefined) {
      throw new Error(`the meter differs at site ${key}: found ${JSON.stringify(left)}, expected ${JSON.stringify(right)}`);
    }
  }
  sameJson(found.sites, wanted.sites, "the meter's sites (their order)");
  sameJson(found.flushes, wanted.flushes, "the meter's flushes");
}

/** A failure as the records hold it: the code, with `:` and the limit's name when the diagnostic names one. */
function failureOf(error) {
  const diagnostic = error?.diagnostics?.[0];
  if (diagnostic === undefined) {
    throw error;
  }
  return diagnostic.limit === undefined ? diagnostic.code : `${diagnostic.code}:${diagnostic.limit.name}`;
}

function tagged(batch) {
  const mirror = new HostMirror();
  mirror.apply(batch);
  return mirror.readTagged();
}

function run(program, root, args, options) {
  const meter = {};
  const usage = {};
  try {
    const rendered = $session.render(program, root, args, { ...options, meter, usage });
    if (usage.fuel !== rendered.fuel) {
      throw new Error(`usage.fuel is ${usage.fuel}, and the call spent ${rendered.fuel}`);
    }
    return { ...rendered, meter };
  } catch (error) {
    const failure = failureOf(error);
    if (Object.keys(meter).length > 0 || usage.fuel !== undefined) {
      throw new Error(`a failed render left a report: ${JSON.stringify({ meter, usage })}`);
    }
    return { failure, message: error.diagnostics[0].message };
  }
}

// ---------------------------------------------------------------------------- the records

let roots = 0;
for (const file of readdirSync(recordsRoot).sort()) {
  const name = file.replace(/\.json$/, "");
  const records = JSON.parse(readFileSync(join(recordsRoot, file), "utf8"));
  const manifest = JSON.parse(readFileSync(join(corpusRoot, name, "program.json"), "utf8"));
  const modules = loadProgram(name);
  const seen = new Set();
  for (const entrypoint of manifest.entrypoints ?? []) {
    const key = entrypoint.case === undefined
      ? `${entrypoint.module}::${entrypoint.function}`
      : `${entrypoint.module}::${entrypoint.function}#${entrypoint.case}`;
    seen.add(key);
    roots += 1;
    check(`${name} ${key}`, () => {
      const record = records[key];
      if (record === undefined) {
        throw new Error("the records hold no such entry");
      }
      const program = link(modules, entrypoint.module);
      const params = program.functionEntrypoints.get(entrypoint.function)?.kind.params ?? [];
      const args = {};
      (entrypoint.arguments ?? []).forEach((argument, index) => {
        if (index < params.length) {
          args[params[index].name] = argument;
        }
      });
      const options = entrypoint.environment === undefined ? {} : { environment: environment(entrypoint.environment) };
      const found = run(program, entrypoint.function, args, options);
      if (record.failure !== undefined || found.failure !== undefined) {
        if (found.failure !== record.failure) {
          throw new Error(`the outcome differs: found ${found.failure === undefined ? "a value" : `${found.failure} (${found.message})`}, expected ${record.failure ?? "a value"}`);
        }
        return;
      }
      sameJson(tagged(found.batch), record.value, "the value");
      if (found.fuel !== record.fuel) {
        throw new Error(`the fuel differs: found ${found.fuel}, expected ${record.fuel}`);
      }
      sameMeter(found.meter, record.meter);
    });
  }
  for (const key of Object.keys(records)) {
    if (!seen.has(key)) {
      check(`${name} ${key}`, () => {
        throw new Error("the record names no entrypoint of program.json");
      });
    }
  }
}

// ------------------------------------------------------------------------ the script starts

let scripts = 0;
for (const name of readdirSync(scriptsRoot).sort()) {
  // The limit probes are no scripts: they are replayed below.
  if (name === "probes") {
    continue;
  }
  const dir = join(scriptsRoot, name);
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
      continue;
    }
    const stem = file.replace(/\.json$/, "");
    scripts += 1;
    check(`${name}/${stem}`, () => {
      const script = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const start = JSON.parse(readFileSync(join(dir, `${stem}.expected.json`), "utf8")).start;
      const program = link(loadProgram(script.program), script.module);
      const options = { ...script.options };
      delete options.maxStackBytes;
      if (Object.keys(script.environment ?? {}).length > 0) {
        options.environment = environment(script.environment);
      }
      const found = run(program, script.root, script.arguments ?? {}, options);
      if (start.failure !== undefined || found.failure !== undefined) {
        if (found.failure !== start.failure) {
          throw new Error(`the outcome differs: found ${found.failure === undefined ? "a value" : `${found.failure} (${found.message})`}, expected ${start.failure ?? "a value"}`);
        }
        return;
      }
      const path = join(dir, `${stem}.nxcs`);
      if (!existsSync(path)) {
        throw new Error("the script has no batches");
      }
      const wanted = splitBatches(new Uint8Array(readFileSync(path)))[0];
      const bytes = found.batch;
      for (let offset = 0; offset < Math.max(bytes.length, wanted.length); offset += 1) {
        if (bytes[offset] !== wanted[offset]) {
          // The value says more than a byte does: name its first difference beside the offset.
          let value = "";
          try {
            value = firstDifference(JSON.parse(JSON.stringify(tagged(bytes))), start.value) ?? "the values are equal";
          } catch (error) {
            value = String(error?.message ?? error);
          }
          throw new Error(
            `the first batch differs at byte ${offset} (cell ${Math.floor(offset / 4)}) of ${wanted.length}: found ${bytes[offset]}, expected ${wanted[offset]}; ${bytes.length} bytes written; value: ${value}`,
          );
        }
      }
      if (start.value !== undefined) {
        sameJson(tagged(bytes), start.value, "the value");
      }
      if (found.fuel !== start.fuel) {
        throw new Error(`the fuel differs: found ${found.fuel}, expected ${start.fuel}`);
      }
      if (found.liveNodes !== start.liveNodes) {
        throw new Error(`the live nodes differ: found ${found.liveNodes}, expected ${start.liveNodes}`);
      }
      if (found.liveItems !== start.liveItems) {
        throw new Error(`the live items differ: found ${found.liveItems}, expected ${start.liveItems}`);
      }
      sameMeter(found.meter, start.meter);
    });
  }
}

// ---------------------------------------------------------------------------- the limit probes

// Each probe lists, for `maxFuel`, `maxLiveNodes` and `maxLiveItems`, the values at which a call
// of its script changes its outcome, with the outcome of every call, the start first; and the
// crossed sweeps, the same for one limit with others fixed, which pin where a count rises among the
// charges and against the other count. The start is replayed at each listed value and at the value
// below it, which gives what the listed value before it gives; `test/session-scripts.test.mjs`
// replays the steps.
let probes = 0;
let crossed = 0;
const probesRoot = join(scriptsRoot, "probes");
for (const file of existsSync(probesRoot) ? readdirSync(probesRoot).sort() : []) {
  const probe = JSON.parse(readFileSync(join(probesRoot, file), "utf8"));
  const script = JSON.parse(readFileSync(join(scriptsRoot, probe.script), "utf8"));
  const sweeps = [
    ...Object.entries(probe.limits).map(([swept, changes]) => ({ fixed: {}, swept, changes })),
    ...(probe.crossed ?? []),
  ];
  for (const { fixed, swept, changes } of sweeps) {
    const isCrossed = Object.keys(fixed).length > 0;
    if (isCrossed) {
      crossed += 1;
    } else {
      probes += 1;
    }
    const under = Object.entries(fixed).map(([limit, value]) => `${limit} ${value}, `).join("");
    check(`probe ${probe.script} ${under}${swept}`, () => {
      const program = link(loadProgram(script.program), script.module);
      const startOf = (value) => {
        const options = { ...script.options, ...fixed, [swept]: value };
        delete options.maxStackBytes;
        if (Object.keys(script.environment ?? {}).length > 0) {
          options.environment = environment(script.environment);
        }
        return run(program, script.root, script.arguments ?? {}, options).failure ?? "ok";
      };
      changes.forEach((change, index) => {
        const cases = [[change.value, change.outcomes[0]]];
        if (index > 0 && change.value - 1 > changes[index - 1].value) {
          cases.push([change.value - 1, changes[index - 1].outcomes[0]]);
        }
        for (const [value, wanted] of cases) {
          const found = startOf(value);
          if (found !== wanted) {
            throw new Error(`with ${under}${swept} ${value} the start gives ${found}, expected ${wanted}`);
          }
        }
      });
    });
  }
}

console.log(`# ${roots} render-once records, ${scripts} session script starts, ${probes} limit probes and ${crossed} crossed sweeps: ${passed} pass, ${failures} fail, ${expected.size} expected differences`);
if (differing.length > 0 && process.env.NX_RENDER_LIST) {
  console.log(differing.join("\n"));
}
if (failures > 0) {
  process.exitCode = 1;
} else if (only === undefined && (roots < 400 || scripts < 60 || probes < 9 || crossed < 100)) {
  console.log(`not ok - the corpus is smaller than it was: ${roots} records, ${scripts} scripts, ${probes} probes and ${crossed} crossed sweeps`);
  process.exitCode = 1;
}
