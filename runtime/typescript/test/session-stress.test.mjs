/**
 * The differential stress replay (add-typescript-session D14): every script the Rust stress test
 * wrote with `NX_SESSION_STRESS_EMIT=<dir>` run as the session conformance runs a script, against
 * the batches and the expected file Rust recorded beside it. After every failed step
 * `$session.dump` is compared with the state the design gives for its kind of failure.
 *
 * `NX_SESSION_STRESS_DIR` names the directory, as a path or relative to the working directory.
 * Without it the test has nothing to replay and says so. The Rust test must have run with
 * `NX_SESSION_STRESS_NO_RELOAD` for a script to be replayed whole: one with a `reload` step is cut
 * there, as the conformance cuts it. `NX_SCRIPT_ONLY` keeps the scripts whose name holds it, and
 * `NX_SESSION_STRESS_SHARD=<i>/<n>` every `n`-th script from the `i`-th, so that `n` processes
 * replay a large directory between them.
 *
 * One difference is expected, and a script is replayed up to the first step that meets it: the
 * stack (`docs/nx-ir-format.md`, *The stack*). The Rust runtime bounds its stack in bytes, so a
 * step it failed naming `maxStackBytes` may run here, and how deep that is depends on how the Rust
 * test was built. The run says how many scripts were stopped there.
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

import { splitBatches } from "@nx-lang/value-stream";

import { counts, cutAt, runThrice } from "./session-runner.mjs";

const given = process.env.NX_SESSION_STRESS_DIR;
if (given === undefined || given === "") {
  console.log("# session stress: NX_SESSION_STRESS_DIR is not set, nothing to replay");
  process.exit(0);
}
const root = resolve(given);
if (!existsSync(root)) {
  console.log(`# session stress: ${root} does not exist`);
  process.exit(1);
}

const only = process.env.NX_SCRIPT_ONLY;
const shard = /^(\d+)\/([1-9]\d*)$/.exec(process.env.NX_SESSION_STRESS_SHARD ?? "0/1");
if (shard === null || Number(shard[1]) >= Number(shard[2])) {
  console.log(`# session stress: NX_SESSION_STRESS_SHARD is '${process.env.NX_SESSION_STRESS_SHARD}', expected <i>/<n> with i below n`);
  process.exit(1);
}
const [shardIndex, shardCount] = [Number(shard[1]), Number(shard[2])];
let found = 0;
let scripts = 0;
let passed = 0;
let failures = 0;
let failed = 0;
let stopped = 0;
for (const name of readdirSync(root).sort()) {
  const dir = join(root, name);
  if (!statSync(dir).isDirectory()) {
    continue;
  }
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
      continue;
    }
    const stem = file.replace(/\.json$/, "");
    const label = `${name}/${stem}`;
    if (only !== undefined && !label.includes(only)) {
      continue;
    }
    found += 1;
    if ((found - 1) % shardCount !== shardIndex) {
      continue;
    }
    scripts += 1;
    try {
      const script = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const expected = JSON.parse(readFileSync(join(dir, `${stem}.expected.json`), "utf8"));
      const batches = splitBatches(new Uint8Array(readFileSync(join(dir, `${stem}.nxcs`))));
      // The stack: a step Rust failed for its stack's bytes may run here.
      const stack = expected.steps.findIndex((step) => JSON.stringify(step).includes('"maxStackBytes"'));
      if (stack >= 0) {
        script.steps = script.steps.slice(0, stack);
        expected.steps = expected.steps.slice(0, stack);
        stopped += 1;
      }
      failed += expected.steps.filter((step) => step.failure !== undefined).length;
      // A stress script has no identity record.
      runThrice(label, script, expected, batches, null);
      passed += 1;
    } catch (error) {
      failures += 1;
      const text = process.env.NX_SCRIPT_STACK ? String(error?.stack ?? error) : String(error?.message ?? error);
      console.log(`not ok - ${label}\n  ${text.split("\n").slice(0, 12).join("\n  ")}`);
    }
  }
}

console.log(`# session stress: ${passed} of ${scripts} scripts pass, ${counts.steps} steps run on three runs, ${failed} of a script's steps fail`);
if (stopped > 0) {
  console.log(`# ${stopped} scripts stopped at a step Rust failed naming maxStackBytes, an expected difference (docs/nx-ir-format.md, The stack)`);
}
if (cutAt.length > 0) {
  console.log(`# ${cutAt.length} scripts cut at a step a later stage runs`);
}
if (found === 0) {
  console.log(`# session stress: ${root} holds no script`);
  process.exit(1);
}
if (failures > 0) {
  console.log(`# ${failures} stress scripts differ`);
  process.exit(1);
}
