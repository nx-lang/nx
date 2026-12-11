// The order of a delegated dispatch's microtask flush and the element's own listeners in Chromium
// (design D11 of add-typescript-session, RF80): for a click the user causes, the platform runs its
// microtask checkpoint as soon as the container's capture listener returns, so `mountSession`'s
// default flush comes before the element's own listeners; for `element.click()` from script it
// comes after all of them. It needs Chromium (`CHROME`, or playwright-core's own build) and is
// skipped without one, unless `NX_JFB_REQUIRE_BROWSER` is set.
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";
import { chromium } from "playwright-core";

const browserPath = process.env.CHROME ?? chromium.executablePath();
const missing = !fs.existsSync(browserPath);
if (missing && process.env.NX_JFB_REQUIRE_BROWSER) {
  throw new Error(`no Chromium at ${browserPath}: set CHROME or run \`playwright-core install chromium\``);
}

test("a user's click flushes before the element's own listener; a scripted click after", {
  skip: missing && `no Chromium at ${browserPath}`
}, async () => {
  // The package's own delegation, with a flush queued as `mountSession` queues it.
  const bundle = await build({
    stdin: {
      contents: `import { Delegation } from ${JSON.stringify(
        fileURLToPath(new URL("../../dist/src/shared.js", import.meta.url))
      )}; window.Delegation = Delegation;`,
      resolveDir: fileURLToPath(new URL(".", import.meta.url))
    },
    bundle: true,
    write: false,
    format: "iife",
    platform: "browser",
    logLevel: "silent"
  });
  const browser = await chromium.launch({ executablePath: browserPath });
  try {
    const page = await browser.newPage();
    await page.setContent('<div id="app"><button id="go">go</button></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    await page.evaluate(() => {
      const app = document.getElementById("app");
      const button = document.getElementById("go");
      window.order = [];
      new window.Delegation(app).listen(button, "click", () => {
        window.order.push("delegated");
        queueMicrotask(() => window.order.push("flush"));
      });
      button.addEventListener("click", () => window.order.push("own"));
    });
    await page.click("#go");
    assert.deepEqual(await page.evaluate(() => window.order), ["delegated", "flush", "own"]);
    const scripted = await page.evaluate(async () => {
      window.order = [];
      document.getElementById("go").click();
      await Promise.resolve();
      return window.order;
    });
    assert.deepEqual(scripted, ["delegated", "own", "flush"]);
  } finally {
    await browser.close();
  }
});
