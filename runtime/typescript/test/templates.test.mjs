/**
 * The templates section, from the runtime's side (`ir-templates`): every image under
 * `specs/ir-templates/refused` is refused when it is prepared, and every pair under `link/` is
 * refused when it is linked, each with the diagnostic `refused.json` records. The files are written
 * by the Rust tests that make each refusal, and the Rust runtime's message is recorded with the
 * code, so a refusal here for another reason than the Rust reader's fails. An image's templates are
 * also read back in place through `NxIrImage`.
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import {
  NxIrRuntimeError,
  linkNxIrProgram,
  prepareNxIrModule,
  tryLinkNxIrProgram,
  tryPrepareNxIrModule,
} from "../dist/src/index.js";
import { $session as guardedSession, startSession } from "../dist/src/session/index.js";
import { $session as meteredSession, startSession as startMetered } from "../dist/src/session/metered.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const refusedRoot = resolve(testRoot, "../../../specs/ir-templates/refused");
const runRoot = resolve(testRoot, "../../../specs/ir-templates/run");
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");

let failures = 0;
function check(label, run) {
  try {
    run();
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}: ${error instanceof Error ? error.message : String(error)}`);
  }
}

function expect(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

const read = (file) => new Uint8Array(readFileSync(join(refusedRoot, file)));
const describe = (diagnostics) => diagnostics.map((diagnostic) => `${diagnostic.code}: ${diagnostic.message}`).join("; ");

/** What a call throws, which must be the runtime's own error. */
function thrownBy(run) {
  try {
    run();
  } catch (error) {
    expect(error instanceof NxIrRuntimeError, `threw a ${error?.constructor?.name}: ${error?.message}`);
    return error;
  }
  throw new Error("nothing was thrown");
}

const refused = JSON.parse(readFileSync(join(refusedRoot, "refused.json"), "utf8"));
const images = Object.entries(refused.images);
const links = Object.entries(refused.links);

check("refused.json names images and link pairs", () => {
  expect(images.length > 0 && links.length > 0, `${images.length} images and ${links.length} links`);
});

// Every file under the directory is one `refused.json` names, so none goes unread.
check("every file under specs/ir-templates/refused is named by refused.json", () => {
  const named = new Set(["refused.json"]);
  for (const [, entry] of images) {
    named.add(entry.file);
  }
  for (const [, entry] of links) {
    named.add(entry.module);
    named.add(entry.library);
  }
  const found = [];
  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) {
        walk(path);
      } else {
        found.push(relative(refusedRoot, path).replaceAll("\\", "/"));
      }
    }
  };
  walk(refusedRoot);
  const unnamed = found.filter((file) => !named.has(file));
  const missing = [...named].filter((file) => !found.includes(file));
  expect(unnamed.length === 0 && missing.length === 0, `unnamed: ${unnamed.join(", ") || "none"}; missing: ${missing.join(", ") || "none"}`);
});

// A reader refuses each image before it answers anything about it: `tryPrepareNxIrModule` returns
// the diagnostic as a result, and `prepareNxIrModule` throws it.
for (const [name, entry] of images) {
  check(`${name} is refused with ${entry.code}`, () => {
    const result = tryPrepareNxIrModule(read(entry.file));
    expect(!result.ok, "the image prepared");
    expect(
      result.diagnostics.length === 1 && result.diagnostics[0].code === entry.code && result.diagnostics[0].message === entry.message,
      `expected ${entry.code}: ${entry.message}; got ${describe(result.diagnostics)}`,
    );
    expect(result.diagnostics[0].severity === "error" && result.diagnostics[0].limit === undefined, "the diagnostic is no plain error");
    const error = thrownBy(() => prepareNxIrModule(read(entry.file)));
    expect(describe(error.diagnostics) === describe(result.diagnostics), `prepareNxIrModule threw ${describe(error.diagnostics)}`);
  });
}

// Each image of a pair opens on its own; linking the module with the other revision of the library,
// with the version check off, fails naming the module, the template and the declaration.
for (const [name, entry] of links) {
  check(`${name} is refused at link with ${entry.code}`, () => {
    const module = prepareNxIrModule(read(entry.module));
    const library = prepareNxIrModule(read(entry.library));
    const options = { resolve: (identity) => (identity === library.identity ? library : undefined), allowVersionMismatch: true };
    const result = tryLinkNxIrProgram(module, options);
    expect(!result.ok, "the pair linked");
    const found = result.diagnostics.find((diagnostic) => diagnostic.code === entry.code);
    expect(found !== undefined, `expected ${entry.code}; got ${describe(result.diagnostics)}`);
    for (const part of entry.names) {
      expect(found.message.includes(part), `the message does not name '${part}': ${found.message}`);
    }
    expect(found.message === entry.message, `expected: ${entry.message}; got: ${found.message}`);
    expect(result.diagnostics.length === 1, `other diagnostics: ${describe(result.diagnostics)}`);
    const error = thrownBy(() => linkNxIrProgram(module, options));
    expect(describe(error.diagnostics) === describe(result.diagnostics), `linkNxIrProgram threw ${describe(error.diagnostics)}`);
  });
}

// The scenarios of `ir-templates` that name what the diagnostic says.
check("a construction left out of the section is named", () => {
  const message = refused.images["construction-left-out"].message;
  expect(/node \d+ is a construction that no template node describes/.test(message), message);
});
check("the link refusal of a lost default names the module, the template and the declaration", () => {
  const message = refused.links["linked-default-lost"].message;
  expect(message.includes("'app.nx'") && /template \d+/.test(message) && message.includes("'Button'"), message);
});

// A valid section is read in place: the templates are sorted by root, and each is found by it.
check("a valid section's templates are read in place and found by root", () => {
  const bytes = new Uint8Array(readFileSync(join(corpusRoot, "templates/expected/main.nx.stripped.nxir")));
  const image = prepareNxIrModule(bytes).artifact;
  expect(image.hasTemplates && image.templateCount > 1, `${image.templateCount} templates`);
  let previous = -1;
  for (let index = 0; index < image.templateCount; index += 1) {
    const template = image.template(index);
    const root = template[3];
    expect(root > previous, `template ${index} is not after the one before it by root`);
    previous = root;
    expect(image.templateForRoot(root) === index, `template ${index} is not found by its root ${root}`);
    // Template node 0's node is the root.
    expect(template[4] > 0 && template[5] === root, `template ${index}'s first node is not its root`);
    // The view is over the image's own bytes.
    expect(template.buffer === bytes.buffer, `template ${index} was copied`);
  }
  expect(image.template(image.templateCount) === undefined, "a template past the table's end");
  expect(image.templateForRoot(0xfffffffe) === undefined, "a template for a root no node has");
});

// An image that the readers take and the build refuses (`run.json`): a render and a session's
// start fail alike in both entries, with the Rust runtime's message.
const runs = JSON.parse(readFileSync(join(runRoot, "run.json"), "utf8"));
check("every file under specs/ir-templates/run is named by run.json", () => {
  const named = new Set(["run.json", "failed-call.json", ...Object.values(runs).map((entry) => entry.file)]);
  const unnamed = readdirSync(runRoot).filter((name) => !named.has(name));
  expect(unnamed.length === 0, `not named: ${unnamed.join(", ")}`);
});
for (const [name, wanted] of Object.entries(runs)) {
  const program = () => linkNxIrProgram(prepareNxIrModule(new Uint8Array(readFileSync(join(runRoot, wanted.file)))));
  const failing = wanted.update?.arguments ?? {};
  const failsAs = (error) => {
    const [diagnostic] = error.diagnostics;
    expect(diagnostic.code === wanted.code && diagnostic.message === wanted.message, describe(error.diagnostics));
  };
  const calls = [
    ["render, guarded", () => guardedSession.render(program(), wanted.root, failing, {})],
    ["render, metered", () => meteredSession.render(program(), wanted.root, failing, {})],
  ];
  if (wanted.start === undefined) {
    calls.push(
      ["a session, guarded", () => startSession(program(), { root: wanted.root, arguments: {} })],
      ["a session, metered", () => startMetered(program(), { root: wanted.root, arguments: {} })],
    );
  }
  for (const [what, call] of calls) {
    check(`${name}: ${what} fails with ${wanted.code}`, () => failsAs(thrownBy(call)));
  }
  if (wanted.start === undefined) {
    continue;
  }
  // A session that starts, then fails at a flush: the fuel of the start, and the tree the session
  // holds after the rollback, which a second flush has nothing to say about.
  for (const [what, start] of [["guarded", startSession], ["metered", startMetered]]) {
    check(`${name}: a session, ${what}, fails its flush with ${wanted.code} and rolls back`, () => {
      const session = start(program(), { root: wanted.root, arguments: wanted.start.arguments });
      expect(session.fuelSpent === wanted.start.fuel, `start fuel ${session.fuelSpent}, expected ${wanted.start.fuel}`);
      expect(session.liveNodes === wanted.start.liveNodes, `start live nodes ${session.liveNodes}`);
      session.setArguments(failing);
      failsAs(thrownBy(() => session.flush()));
      expect(session.liveNodes === wanted.liveNodes, `live nodes after the rollback ${session.liveNodes}`);
      expect(session.flush() === undefined, "a flush after the rollback wrote a batch");
    });
  }
}

// What a failed flush's run charged before it failed (`failed-call.json`, written by Rust's
// `a_failed_flush_charges_what_the_unfolded_engine_charged`, review RF89): the diagnostic, the
// fuel and the meter sites, the same with the fold on and off (a level bound of 0), and a failed run
// leaves the fuel the session reports where the call before it left it (review RF87).
const failedCalls = JSON.parse(readFileSync(join(runRoot, "failed-call.json"), "utf8"));
for (const [name, wanted] of Object.entries(failedCalls)) {
  check(`${name}: the failed run charges what Rust's and the unfolded engine's charged`, () => {
    const entry = runs[name];
    const program = () => linkNxIrProgram(prepareNxIrModule(new Uint8Array(readFileSync(join(runRoot, entry.file)))));
    const found = [undefined, { levels: 0 }].map((bounds) => {
      meteredSession.setFoldBounds(bounds);
      try {
        const session = startMetered(program(), { root: entry.root, arguments: entry.start.arguments });
        const startFuel = session.fuelSpent;
        session.takeMeterReport();
        meteredSession.takeFailedCall(session);
        session.setArguments(entry.update.arguments);
        const before = session.fuelSpent;
        const error = thrownBy(() => session.flush());
        const failed = meteredSession.takeFailedCall(session);
        expect(failed !== undefined, "no failed run was noted");
        expect(session.fuelSpent === before, `the failed flush moved the fuel from ${before} to ${session.fuelSpent}`);
        const [diagnostic] = error.diagnostics;
        return {
          code: diagnostic.code, fuel: failed.fuel, fuelAfter: session.fuelSpent, liveNodes: session.liveNodes, message: diagnostic.message,
          meter: failed.sites, startFuel,
        };
      } finally {
        meteredSession.setFoldBounds(undefined);
      }
    });
    const sorted = (value) => JSON.stringify(value, (_, held) =>
      (held !== null && typeof held === "object" && !Array.isArray(held) ? Object.fromEntries(Object.entries(held).sort(([a], [b]) => (a < b ? -1 : 1))) : held));
    expect(sorted(found[0]) === sorted(wanted), `folded: ${sorted(found[0])}, expected ${sorted(wanted)}`);
    expect(sorted(found[1]) === sorted(wanted), `unfolded: ${sorted(found[1])}, expected ${sorted(wanted)}`);
  });
}

if (failures > 0) {
  throw new Error(`${failures} templates check(s) failed`);
}
