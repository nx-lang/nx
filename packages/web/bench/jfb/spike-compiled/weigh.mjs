// SPIKE (add-compiled-hole-bodies D13, task 1.5, design D9): what the jfb page's bundle weighs by
// module group: the minified bytes esbuild's metafile gives each input, and each group's share of
// the gzipped bundle (in proportion to its minified bytes; gzip does not split by module).
//
//   node weigh.mjs [--variant base|l13i] [--json file]
//
// The page is `nx/sink.js` built as the spike's pages are (pages.mjs: the runtime from source, so
// that the metafile sees its modules; the committed root entry is one file), minified.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import zlib from "node:zlib";
import fs from "node:fs";

import { build } from "esbuild";

import { spikePlugin } from "./build.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const jfbDir = path.resolve(here, "..");
const webDir = path.resolve(jfbDir, "..", "..");
const repoDir = path.resolve(webDir, "..", "..");
const { values: options } = parseArgs({ options: { variant: { type: "string", default: "base" }, json: { type: "string" } } });

const entry = path.join(here, "out", "entries", `weigh-${options.variant}.js`);
fs.mkdirSync(path.dirname(entry), { recursive: true });
fs.writeFileSync(
  entry,
  options.variant === "base"
    ? `import ${JSON.stringify(path.join(jfbDir, "nx", "sink.js"))};\n`
    : `import "./install-${options.variant}.js";\nimport ${JSON.stringify(path.join(jfbDir, "nx", "sink.js"))};\n`,
);
const result = await build({
  absWorkingDir: repoDir,
  entryPoints: [entry],
  write: false,
  outfile: path.join(here, "out", "weigh.js"),
  bundle: true,
  minify: true,
  format: "esm",
  platform: "browser",
  target: "es2022",
  define: { "process.env.NODE_ENV": '"production"', metered: "false" },
  alias: {
    "@nx-lang/ir-runtime/session": path.join(repoDir, "runtime", "typescript", "src", "session", "index.ts"),
    "@nx-lang/ir-runtime": path.join(repoDir, "runtime", "typescript", "src", "index.ts"),
    "@nx-lang/web/session": path.join(webDir, "dist", "src", "session", "index.js"),
  },
  nodePaths: [path.join(webDir, "node_modules")],
  plugins: [spikePlugin({ internals: false })],
  legalComments: "none",
  logLevel: "warning",
  metafile: true,
  ignoreAnnotations: true,
});
const bytes = result.outputFiles[0].contents;
const gzipped = zlib.gzipSync(bytes, { level: 9 }).length;
const inputs = Object.values(result.metafile.outputs)[0].inputs;

/** The group of a module, by path. */
function group(file) {
  if (/runtime\/typescript\/src\/session\//.test(file)) {
    return "session engine (src/session)";
  }
  if (/runtime\/typescript\/src\/(evaluate|environment|lifecycle|construct|math|color)\.ts$/.test(file)) {
    return "evaluator (evaluate, environment, lifecycle, construct, math, color)";
  }
  if (/runtime\/typescript\/src\/(image|templates|prelude-image)\.ts$/.test(file)) {
    return "image reader (image, templates, prelude-image)";
  }
  if (/runtime\/typescript\/src\/(link|limits|host)\.ts$/.test(file)) {
    return "linker and checks (link, limits, host)";
  }
  if (/runtime\/typescript\/src\//.test(file)) {
    return "runtime other (index, internals)";
  }
  if (/value-stream/.test(file)) {
    return "@nx-lang/value-stream";
  }
  if (/spike-compiled/.test(file)) {
    return "spike compiled module (compiled-app, rows, variants)";
  }
  if (/packages\/web\/dist/.test(file)) {
    return "@nx-lang/web (DomSink, mount)";
  }
  return "the app page (bench/jfb/nx)";
}
const groups = {};
const modules = {};
for (const [file, { bytesInOutput }] of Object.entries(inputs)) {
  const g = group(file);
  groups[g] = (groups[g] ?? 0) + bytesInOutput;
  modules[file.replace(/^.*?(runtime\/typescript\/src\/|packages\/web\/|node_modules\/)/, "$1")] = bytesInOutput;
}
const total = Object.values(groups).reduce((a, b) => a + b, 0);
const report = { variant: options.variant, minified: bytes.length, gzipped, groups: {}, modules };
console.log(`bundle: ${bytes.length} B minified, ${gzipped} B gzipped`);
console.log("| group | minified B | share | gzipped B (by share) |");
for (const [g, b] of Object.entries(groups).sort((x, y) => y[1] - x[1])) {
  report.groups[g] = { minified: b, share: +(b / total).toFixed(4), gzippedByShare: Math.round((b / total) * gzipped) };
  console.log(`| ${g} | ${b} | ${((b / total) * 100).toFixed(1)}% | ${Math.round((b / total) * gzipped)} |`);
}
if (options.json !== undefined) {
  fs.writeFileSync(options.json, `${JSON.stringify(report, null, 2)}\n`);
}
