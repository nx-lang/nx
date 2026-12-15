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
 * `Engine.record` writes again over it.
 */
import { $session } from "../dist/src/session/metered.js";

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
const missing = Object.entries({
  fragments, props, propsNormalized, kept, keptPlaced, keptForgot, keptData, exactRecords,
  appended: scripts.appended, ...(stress === undefined ? {} : { "appended (stress)": stress.appended }),
}).filter(([, count]) => count === 0);
if (missing.length > 0) {
  console.log(`not ok - shortcuts: no script reached ${missing.map(([name]) => name).join(", ")}`);
  process.exit(1);
}
console.log("ok - shortcuts: every kind of value made with no run is the run's");
