// SPIKE (add-compiled-hole-bodies D13): builds the jfb NX pages from source with the spike hooks,
// one per variant and app, and serves them beside the vendored apps.
//
// A page is `nx/sink.js` (inline) or `nx/sink-rowview.js` (RowView) with a module before it that
// installs the variant's hand-written code (`variants.mjs`). The whole runtime is bundled from
// `runtime/typescript/src` (the session with `build.mjs`'s hooks), `packages/web/dist` and
// `@nx-lang/value-stream`, in one copy.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";

import { spikePlugin } from "./build.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const jfbDir = path.resolve(here, "..");
const webDir = path.resolve(jfbDir, "..", "..");
const repoDir = path.resolve(webDir, "..", "..");
const vendorDir = path.join(jfbDir, "vendor");
export const pagesDir = path.join(here, "out", "pages");

export const VARIANTS = ["base", "l13", "l13s", "l13n", "l13i", "l4"];
export const APP_ENTRIES = { inline: "sink.js", rowview: "sink-rowview.js" };

/** Builds every variant's page for every app; returns each bundle's minified and gzipped size. */
export async function buildPages({ minify = true, variants = VARIANTS, metafile = false } = {}) {
  fs.mkdirSync(pagesDir, { recursive: true });
  const entries = path.join(here, "out", "entries");
  fs.mkdirSync(entries, { recursive: true });
  const results = {};
  for (const variant of variants) {
    fs.writeFileSync(
      path.join(entries, `install-${variant}.js`),
      `import { $spike } from "@nx-lang/ir-runtime/session";\n`
        + `import { $internals } from "@nx-lang/ir-runtime";\n`
        + `import { install } from ${JSON.stringify(path.join(here, "variants.mjs"))};\n`
        + `install($spike, ${JSON.stringify(variant)}, $internals);\n`,
    );
    for (const [app, file] of Object.entries(APP_ENTRIES)) {
      const name = `${variant}-${app}`;
      const entry = path.join(entries, `${name}.js`);
      fs.writeFileSync(entry, `import "./install-${variant}.js";\nimport ${JSON.stringify(path.join(jfbDir, "nx", file))};\n`);
      const result = await build({
        absWorkingDir: repoDir,
        entryPoints: [entry],
        outfile: path.join(pagesDir, `${name}.js`),
        bundle: true,
        minify,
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
        metafile,
        // packages/web says `"sideEffects": false`; these entries are all side effects.
        ignoreAnnotations: true,
      });
      const bytes = fs.readFileSync(path.join(pagesDir, `${name}.js`));
      const { gzipSync } = await import("node:zlib");
      results[name] = { minified: bytes.length, gzipped: gzipSync(bytes, { level: 9 }).length, metafile: result.metafile };
    }
  }
  return results;
}

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".nxir": "application/octet-stream" };
const ISOLATION = { "cross-origin-opener-policy": "same-origin", "cross-origin-embedder-policy": "require-corp" };

const page = (name) =>
  '<!DOCTYPE html>\n<html lang="en">\n<head>\n<meta charset="utf-8" />\n<title>NX</title>\n'
  + '<link href="/css/currentStyle.css" rel="stylesheet"/>\n</head>\n<body>\n<div id="main"></div>\n'
  + `<script type="module" src="/spike/${name}.js"></script>\n</body>\n</html>\n`;

/** Serves `/spike-<variant>-<app>/index.html`, the bundles, `jfb/build` and the vendored apps. */
export function serve() {
  const server = http.createServer((req, res) => {
    const name = decodeURIComponent(req.url.split("?")[0]);
    const html = /^\/spike-([\w-]+)\/index\.html$/.exec(name);
    if (html !== null) {
      res.writeHead(200, { "content-type": "text/html", ...ISOLATION });
      res.end(page(html[1]));
      return;
    }
    const [root, rel] = name.startsWith("/spike/")
      ? [pagesDir, name.slice("/spike/".length)]
      : name.startsWith("/build/")
        ? [jfbDir, name.slice(1)]
        : [vendorDir, name.slice(1)];
    const file = path.join(root, path.normalize(rel));
    if (!file.startsWith(root)) {
      res.writeHead(403);
      res.end();
      return;
    }
    fs.readFile(file, (error, data) => {
      if (error) {
        res.writeHead(404);
        res.end();
        return;
      }
      res.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream", ...ISOLATION });
      res.end(data);
    });
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}
