/**
 * The values the session engine makes with no run, held to the run (design *As built*, part 7;
 * review RF31): a held construction's fragment (`Engine.heldFragment`) and an exact prop
 * (`exactProp` in `place.ts`).
 *
 * With the metered build's `shortcutCheck` on, each such value is made again by the run from the
 * state it began in and compared field by field, with the reads each leaves and whether each
 * forgot the kept results found at another place (`Engine.recheck`); a difference fails the step.
 * The check leaves the state the value made with no run left, so every session script runs as
 * `session-scripts.test.mjs` runs it, against Rust's batches, counts and identity records, and so
 * does a quarter of the Rust stress runs when `NX_SESSION_STRESS_DIR` names them
 * (`NX_SESSION_STRESS_SHARD`, `0/4` unless given). Then the counts are required: values of each
 * kind were compared, and the held fragments include some made while kept results stood under
 * `$env` entries, some that forgot them, and some of data, and the exact props include some whose
 * value normalizing to the prop's type changed (a string given to a list prop), which
 * `lean-live-tree`'s `KeptAround` reaches.
 *
 * The append shortcut of a keyed loop's rerun (`appendRows` in `flush.ts`, design D2 of
 * `speed-up-lean-rows`) is held to the general path's plan under the same switch; the count of
 * appended reruns onto at least one held row must be above zero in the session scripts and, where
 * it runs, in the stress replay, and the count of those that inserted no item is reported. So is
 * an exact prop's record written directly (`recordExact` in `place.ts`), which is held to the one
 * `Engine.record` writes from the state before it. (`session-stress.test.mjs` holds every appended
 * rerun of the whole stress replay to the plan by itself.)
 *
 * A check's failure is no failure of the program (`shortcutFailed` in `engine.ts`): with a fault
 * planted in the append shortcut, and one in the direct record, a script must fail with the
 * check's own error, named by its step. Last, one prepared program runs `Chained` under several
 * fold bounds in turn, so that the fold decision kept per program is shown to hold apart from
 * lowered bounds.
 */
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { splitBatches } from "@nx-lang/value-stream";

import * as meteredEntry from "../dist/src/session/metered.js";
import { SHORTCUT_FAILED, link, loadProgram, runScript } from "./session-runner.mjs";

const { $session } = meteredEntry;
const scriptsRoot = resolve(fileURLToPath(new URL(".", import.meta.url)), "../../../specs/value-stream/runtime");

const check = $session.shortcutCheck;
check.on = true;

await import("./session-scripts.test.mjs");
const scripts = { appended: check.appended, appendedEmpty: check.appendedEmpty };
let stress;
if (process.env.NX_SESSION_STRESS_DIR) {
  process.env.NX_SESSION_STRESS_SHARD ??= "0/4";
  await import("./session-stress.test.mjs");
  stress = { appended: check.appended - scripts.appended, appendedEmpty: check.appendedEmpty - scripts.appendedEmpty };
}

const { fragments, props, propsNormalized, kept, keptPlaced, keptForgot, keptData, exactRecords } = check;
console.log(
  `# shortcuts: ${fragments} held fragments and ${props} exact props compared with the run, ${propsNormalized} of the props changed by normalizing; `
  + `${kept} fragments made under kept results, ${keptPlaced} of markup under $env entries, ${keptForgot} forgetting them, ${keptData} of data; `
  + `${exactRecords} exact props' records written directly and held to Engine.record's`,
);
console.log(
  `# appended reruns held to the general path: ${scripts.appended} onto held rows and ${scripts.appendedEmpty} inserting no item in the session scripts`
  + (stress === undefined ? "" : `, ${stress.appended} and ${stress.appendedEmpty} in the stress replay`),
);
// ------------------------------------------------------------------ the checks fail on a fault

/** A session script, its expected file, batches and identity record, by its program and stem. */
function scriptOf(name, stem) {
  const dir = join(scriptsRoot, name);
  return {
    label: `${name}/${stem}`,
    script: JSON.parse(readFileSync(join(dir, `${stem}.json`), "utf8")),
    expected: JSON.parse(readFileSync(join(dir, `${stem}.expected.json`), "utf8")),
    batches: splitBatches(new Uint8Array(readFileSync(join(dir, `${stem}.nxcs`)))),
    identities: JSON.parse(readFileSync(join(scriptsRoot, "../identity", `${name}.json`), "utf8"))[stem],
  };
}

let faults = 0;
/**
 * Runs a script with a fault planted by `plant` (and taken out by `unplant`), and requires the run
 * to fail with the check's own error, named by the script and the step: the check's failure is no
 * failure of the program, which the runner would compare with the recording.
 */
function failsWith(name, stem, plant, unplant, says) {
  const { label, script, expected, batches, identities } = scriptOf(name, stem);
  let thrown;
  plant();
  try {
    runScript(meteredEntry, label, script, expected, batches, false, identities);
  } catch (error) {
    thrown = error;
  } finally {
    unplant();
  }
  if (thrown?.name !== SHORTCUT_FAILED || !thrown.message.startsWith(says)) {
    console.log(`not ok - shortcuts: a fault planted in ${label} did not fail with ${JSON.stringify(says)}: ${String(thrown?.message ?? "it passed")}`);
    process.exit(1);
  }
  faults += 1;
}
failsWith("lean-live-tree", "main.nx--Listing", () => $session.setAppendFault(1), () => $session.setAppendFault(0),
  "lean-live-tree/main.nx--Listing step 1 (flush): An appended rerun is not the general path's: plan.changes[0].at differs.");
failsWith("hot-reload", "main.nx--Page", () => $session.setExactRecordFault(true), () => $session.setExactRecordFault(false),
  "hot-reload/main.nx--Page start: An exact prop's record written directly leaves its computation marked.");

// ------------------------------------------------- one prepared program under several fold bounds

/**
 * The fold decision kept per prepared program (`folds` in `place.ts`, D4) is kept under the
 * default bounds only. The `foldBounds` scripts each link their program afresh, so here one linked
 * program runs `Chained` under the default bounds, then each lowered bound, then the default again,
 * and in a second order with a lowered bound first, each run held to its own recording: batches
 * byte for byte, fuel, meter, census (the `folded` count among it) and identity.
 */
const boundsRuns = [];
for (const order of [
  ["main.nx--Chained", "main.nx--Chained.fold-levels-1", "main.nx--Chained.fold-cells-1", "main.nx--Chained.fold-comps-5", "main.nx--Chained"],
  ["main.nx--Chained.fold-cells-1", "main.nx--Chained", "main.nx--Chained.fold-comps-5", "main.nx--Chained.fold-levels-1", "main.nx--Chained"],
]) {
  const shared = link(loadProgram("lean-live-tree"), "main.nx");
  for (const stem of order) {
    const { label, script, expected, batches, identities } = scriptOf("lean-live-tree", stem);
    try {
      runScript(meteredEntry, `${label} [one program]`, script, expected, batches, false, identities, shared);
    } catch (error) {
      console.log(`not ok - shortcuts: ${String(error?.message ?? error)}`);
      process.exit(1);
    }
    boundsRuns.push(stem.replace("main.nx--", ""));
  }
}
console.log(`# ${faults} planted faults failed their checks; one prepared program ran ${boundsRuns.join(", ")}`);

const missing = Object.entries({
  fragments, props, propsNormalized, kept, keptPlaced, keptForgot, keptData, exactRecords,
  appended: scripts.appended, ...(stress === undefined ? {} : { "appended (stress)": stress.appended }),
}).filter(([, count]) => count === 0);
if (missing.length > 0) {
  console.log(`not ok - shortcuts: no script reached ${missing.map(([name]) => name).join(", ")}`);
  process.exit(1);
}
console.log("ok - shortcuts: every kind of value made with no run is the run's");
