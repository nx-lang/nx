/**
 * The session conformance (add-typescript-session D14): every session script of
 * `specs/value-stream/runtime/` run through `startSession` of the metered entry, step by step,
 * against what the Rust session recorded for it.
 *
 * At the start and after every step that wrote a batch: the batch's bytes, the value a mirror
 * reads, the fuel, the live nodes, the live items and the meter report. For a dispatch its effects
 * and how many tokens were stale; for a failure its code and limit, and for a failed flush the
 * inputs it discarded. After every failed step `$session.dump` is compared with the state the
 * design gives for its kind: the last flushed state with the inbound sequence kept after a failed
 * flush or reset, and the state before the step otherwise. After every undo it is compared with
 * the state before the undone call.
 *
 * `cut` names the kinds of step this runtime does not run yet; a script is run up to its first
 * such step, and the run prints which scripts were cut and where.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, encodeDispatch, splitBatches } from "@nx-lang/value-stream";

import * as meteredEntry from "../dist/src/session/metered.js";
import {
  counts, cut, cutAt, dispatchValue, failureOf, handlersOf, link, loadProgram, nodesWithField, runThrice, sameJson,
} from "./session-runner.mjs";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const scriptsRoot = resolve(testRoot, "../../../specs/value-stream/runtime");

const only = process.env.NX_SCRIPT_ONLY;
let failures = 0;
let passed = 0;

const identityRecords = new Map();
function identitiesOf(program) {
  if (!identityRecords.has(program)) {
    identityRecords.set(program, JSON.parse(readFileSync(join(scriptsRoot, "../identity", `${program}.json`), "utf8")));
  }
  return identityRecords.get(program);
}

let scripts = 0;
for (const name of readdirSync(scriptsRoot).sort()) {
  if (name === "probes") {
    continue;
  }
  const dir = join(scriptsRoot, name);
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
      continue;
    }
    const stem = file.replace(/\.json$/, "");
    const label = `${name}/${stem}`;
    if (only !== undefined && !label.includes(only)) {
      continue;
    }
    scripts += 1;
    try {
      const script = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const expected = JSON.parse(readFileSync(join(dir, `${stem}.expected.json`), "utf8"));
      const path = join(dir, `${stem}.nxcs`);
      const batches = existsSync(path) ? splitBatches(new Uint8Array(readFileSync(path))) : [];
      runThrice(label, script, expected, batches, identitiesOf(name)[stem]);
      passed += 1;
    } catch (error) {
      failures += 1;
      const text = process.env.NX_SCRIPT_STACK ? String(error?.stack ?? error) : String(error?.message ?? error);
      console.log(`not ok - ${label}\n  ${text.split("\n").slice(0, 12).join("\n  ")}`);
    }
  }
}

// ---------------------------------------------------------------------------- the limit probes

/**
 * What each call of a script gives under its options, the start first: `ok`, or the failure's code
 * with `:` and the limit's name. The steps stop at the first one a later stage runs.
 */
function outcomesOf(script) {
  const outcome = (run) => {
    try {
      run();
      return "ok";
    } catch (error) {
      const failure = failureOf(error);
      return failure.limit === undefined ? failure.code : `${failure.code}:${failure.limit}`;
    }
  };
  const program = link(loadProgram(script.program), script.module);
  let session;
  const found = [outcome(() => {
    session = meteredEntry.startSession(program, {
      root: script.root, arguments: script.arguments ?? {}, environment: script.environment ?? {}, limits: script.options ?? {},
    });
  })];
  if (session === undefined) {
    return found;
  }
  let mirror = new HostMirror();
  mirror.apply(session.firstBatch);
  const realized = [];
  for (const step of script.steps) {
    const kind = Object.keys(step).find((name) => name !== "epoch" && name !== "census");
    if (cut.includes(kind)) {
      break;
    }
    found.push(outcome(() => {
      switch (kind) {
        case "setArguments":
          session.setArguments(step.setArguments);
          break;
        case "setEnvironment":
          session.setEnvironment(step.setEnvironment);
          break;
        case "dispatch": {
          const handlers = handlersOf(mirror);
          session.dispatch(encodeDispatch({
            epoch: step.epoch === "before" ? mirror.epoch - 1 : mirror.epoch,
            sequence: session.nextDispatchSequence,
            dispatches: step.dispatch.map((dispatch) => ({ token: dispatch.token ?? handlers[dispatch.handler], value: dispatchValue(mirror, dispatch.action) })),
          }));
          break;
        }
        case "realizeItem": {
          const body = step.realizeItem;
          const before = meteredEntry.$session.dump(session).now.live.items.map(([item]) => item);
          const item = session.realizeItem({
            node: nodesWithField(mirror, body.template)[body.element], template: body.template, items: body.items, index: body.index,
            item: body.item, ...(body.indexParam === undefined ? {} : { indexParam: body.indexParam }),
          });
          if (!before.includes(item)) {
            realized.push(item);
          }
          break;
        }
        case "releaseItem":
          session.releaseItem(realized[step.releaseItem]);
          break;
        case "flush": {
          const batch = session.flush();
          if (batch !== undefined) {
            mirror.apply(batch);
          }
          break;
        }
        case "reset": {
          const batch = session.reset();
          mirror = new HostMirror();
          mirror.apply(batch);
          break;
        }
        default:
          throw new Error(`a script has no step '${kind}'`);
      }
    }));
  }
  return found;
}

// Each probe lists, for a limit swept with others fixed, the values at which a call of its script
// changes its outcome, with the outcome of every call. The script is run at each listed value and
// at the value below it, which gives what the listed value before it gives.
let sweeps = 0;
let probed = 0;
const probesRoot = join(scriptsRoot, "probes");
for (const file of only === undefined && existsSync(probesRoot) ? readdirSync(probesRoot).sort() : []) {
  const probe = JSON.parse(readFileSync(join(probesRoot, file), "utf8"));
  const script = JSON.parse(readFileSync(join(scriptsRoot, probe.script), "utf8"));
  const all = [
    ...Object.entries(probe.limits).map(([swept, changes]) => ({ fixed: {}, swept, changes })),
    ...(probe.crossed ?? []),
  ];
  for (const { fixed, swept, changes } of all) {
    sweeps += 1;
    const under = Object.entries(fixed).map(([limit, value]) => `${limit} ${value}, `).join("");
    try {
      changes.forEach((change, index) => {
        const cases = [[change.value, change.outcomes]];
        if (index > 0 && change.value - 1 > changes[index - 1].value) {
          cases.push([change.value - 1, changes[index - 1].outcomes]);
        }
        for (const [value, wanted] of cases) {
          const found = outcomesOf({ ...script, options: { ...script.options, ...fixed, [swept]: value } });
          // A script cut at a later stage's step is compared up to there.
          sameJson(found, wanted.slice(0, found.length), `with ${under}${swept} ${value} the outcomes of the calls`);
          probed += 1;
        }
      });
    } catch (error) {
      failures += 1;
      console.log(`not ok - probe ${probe.script} ${under}${swept}\n  ${String(error?.message ?? error).split("\n").slice(0, 6).join("\n  ")}`);
    }
  }
}
console.log(`# limit probes: ${sweeps} sweeps, ${probed} runs`);

console.log(`# session scripts: ${passed} of ${scripts} pass, ${counts.steps} steps run on three runs`);
console.log(`# identity records: ${counts.identities} comparisons of the identity paths and the reload paths with Rust's`);
if (cutAt.length > 0) {
  console.log(`# ${cutAt.length} scripts cut at a step a later stage runs:`);
  for (const line of cutAt) {
    console.log(`#   ${line}`);
  }
}
if (failures > 0) {
  console.log(`# ${failures} session scripts differ`);
  process.exit(1);
}
