/**
 * Builds the package: `tsc` compiles `src` and `test` to `dist`, with the declarations, and then
 * esbuild writes the root entry, `dist/src/index.js`, as one file in place of the module that
 * re-exports the others.
 *
 * A host loads the root entry to prepare, link and evaluate. As one file it is one read and one
 * parse where the modules it is written as are a dozen, which is what loading the runtime in a
 * fresh isolate costs. The bundle is not minified, so a stack trace reads as the source does, and
 * it imports nothing: the Rust job runs the cost differential over the committed `dist`, and
 * `bench/compare.mjs` reads `dist/src` out of a revision, both with no `node_modules`. The other
 * modules stay in `dist/src` as `tsc` wrote them, beside their declarations.
 */
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);

execFileSync(process.execPath, [require.resolve("typescript/bin/tsc"), "-p", "tsconfig.json"], { cwd: here, stdio: "inherit" });

await build({
  absWorkingDir: here,
  entryPoints: [join("dist", "src", "index.js")],
  outfile: join("dist", "src", "index.js"),
  allowOverwrite: true,
  bundle: true,
  format: "esm",
  platform: "neutral",
  target: "es2022",
  charset: "utf8",
  legalComments: "none",
  logLevel: "warning",
});
