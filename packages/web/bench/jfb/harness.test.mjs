// The harness's refusal of a non-keyed app (design D12, the `dom-applier` delta's scenario "An app
// that is not keyed is not reported"): `scripts/bench-jfb.mjs` runs on `test/nonkeyed.html`, which
// rewrites its rows in place, and must report no time for it. It needs Chromium: `CHROME`, or
// playwright-core's own build. Without one the test is skipped, unless `NX_JFB_REQUIRE_BROWSER` is set
// (CI's `dom-performance` job sets it).
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright-core";

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.resolve(here, "..", "..", "scripts", "bench-jfb.mjs");

const browser = process.env.CHROME ?? chromium.executablePath();
const missing = !fs.existsSync(browser);
if (missing && process.env.NX_JFB_REQUIRE_BROWSER) {
  throw new Error(`no Chromium at ${browser}: set CHROME or run \`playwright-core install chromium\``);
}

test("an app that fails the keyed checks is not timed", { skip: missing && `no Chromium at ${browser}` }, () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nx-jfb-"));
  const out = path.join(dir, "result.json");
  const markdownFile = path.join(dir, "report.md");
  execFileSync(
    process.execPath,
    [
      script,
      ...["--apps", "nonkeyed", "--rows", "01_run1k,05_swap1k", "--iterations", "1", "--memory", "1"],
      ...["--out", out, "--markdown", markdownFile]
    ],
    { env: { ...process.env, CHROME: browser }, stdio: "pipe", timeout: 120_000 }
  );
  const result = JSON.parse(fs.readFileSync(out, "utf8"));
  const app = result.apps.nonkeyed;
  assert.equal(app.keyedCheck.keyed, false);
  assert.equal(app.keyedCheck.scope, "full");
  assert.equal(app.keyedCheck.run, false, "a replace that keeps the row nodes is not keyed");
  assert.equal(app.keyedCheck.swap, false, "a swap that rewrites the rows' text is not keyed");
  assert.equal(app.keyedCheck.markup.ariaHidden, true, "the page has the benchmark's markup");
  assert.deepEqual(app.rows, {});
  assert.equal(app.memory, undefined);
  assert.deepEqual(result.failures, []);
  assert.match(fs.readFileSync(markdownFile, "utf8"), /nonkeyed FAILED \(full\)/);
  fs.rmSync(dir, { recursive: true, force: true });
});
