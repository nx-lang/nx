/**
 * Builds the package: `tsc` compiles `src` and `test` to `dist`, with the declarations, and then
 * esbuild writes the root entry, `dist/src/index.js`, as one file in place of the module that
 * re-exports the others.
 *
 * A host loads the root entry to prepare, link and evaluate. As one file it is one read and one
 * parse where the modules it is written as are a dozen, which is what loading the runtime in a
 * fresh isolate costs. The bundle is not minified, so a stack trace reads as the source does, and
 * it imports nothing: the Rust tests run the cost differential over the committed `dist`, and
 * `bench/compare.mjs` reads `dist/src` out of a revision, both with no `node_modules`. The other
 * modules stay in `dist/src` as `tsc` wrote them, beside their declarations.
 *
 * The `session` entry is then bundled twice from one source, minified, with the `METERED` constant
 * defined: false for `dist/src/session/index.js`, the guarded build a client ships, in which every
 * meter hook is the fuel subtraction and nothing else, and true for `dist/src/session/metered.js`,
 * which also counts events by site. Neither holds the evaluator: what a session module imports
 * from the runtime's own modules it takes from the root entry's `$internals`, so the root entry
 * and a session entry are one copy of the image reader, the linker and the evaluator, and a
 * program one prepared is a program to the other. `@nx-lang/value-stream` stays an import.
 */
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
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

// What the session modules import from the runtime's own modules, by module: the names each
// shim below re-exports out of the root entry.
const sessionDir = join(here, "dist", "src", "session");
const imported = new Map();
for (const file of readdirSync(sessionDir)) {
  if (!file.endsWith(".js")) {
    continue;
  }
  const source = readFileSync(join(sessionDir, file), "utf8");
  for (const [, names, module] of source.matchAll(/^import\s*\{([^}]*)\}\s*from\s*"\.\.\/([\w-]+)\.js";/gm)) {
    const known = imported.get(module) ?? new Set();
    for (const name of names.split(",")) {
      const [from] = name.trim().split(/\s+as\s+/);
      if (from !== "") {
        known.add(from);
      }
    }
    imported.set(module, known);
  }
}

/** Resolves a session module's import of one of the runtime's own modules to its names in the root entry's `$internals`. */
const internals = {
  name: "internals",
  setup(context) {
    context.onResolve({ filter: /^\.\.\/[\w-]+\.js$/ }, (args) => {
      if (args.namespace === "internals") {
        return { path: "../index.js", external: true };
      }
      const module = args.path.slice(3, -3);
      if (dirname(args.importer) !== sessionDir || !imported.has(module)) {
        return { errors: [{ text: `${args.importer} imports ${args.path}, which the session bundles do not take from the root entry` }] };
      }
      return { path: module, namespace: "internals" };
    });
    // A module reads `METERED` into one constant, `metered`. esbuild does not fold a top-level
    // constant of a module that has imports into its uses, so the declaration is taken out and
    // the constant is defined for the bundle, which leaves each use a literal the minifier
    // drops the dead branch of.
    context.onLoad({ filter: /[\\/]dist[\\/]src[\\/]session[\\/][^\\/]+\.js$/ }, (args) => {
      const source = readFileSync(args.path, "utf8");
      const declaration = 'const metered = typeof METERED === "undefined" ? true : METERED;\n';
      const contents = source.replace(declaration, "");
      if (contents.includes("typeof METERED")) {
        return { errors: [{ text: `${args.path} reads METERED otherwise than into \`const metered\`` }] };
      }
      return { contents, loader: "js" };
    });
    context.onLoad({ filter: /.*/, namespace: "internals" }, (args) => {
      const names = [...imported.get(args.path)].sort();
      return {
        contents: `import { $internals } from "../index.js";\nconst from = $internals.${args.path};\n`
          + names.map((name) => `export const ${name} = from.${name};\n`).join(""),
        resolveDir: sessionDir,
      };
    });
  },
};

const bundleSession = async (entry, metered, minify = true) => {
  const result = await build({
    absWorkingDir: here,
    entryPoints: [join("dist", "src", "session", entry)],
    outfile: join("dist", "src", "session", entry),
    write: false,
    bundle: true,
    minify,
    format: "esm",
    platform: "neutral",
    target: "es2022",
    charset: "utf8",
    legalComments: "none",
    logLevel: "warning",
    define: { metered: String(metered) },
    external: ["@nx-lang/value-stream"],
    plugins: [internals],
  });
  return result.outputFiles[0];
};

// Both are bundled before either is written: the metered entry is written over the module that
// imports the guarded one.
const bundles = [await bundleSession("index.js", false), await bundleSession("metered.js", true)];
// For a profile that names the source's functions (`node --cpu-prof`): with NX_SESSION_READABLE
// set, the guarded build is also written unminified, as `dist/src/session/index.readable.js`,
// which is no part of the package.
const readable = process.env.NX_SESSION_READABLE ? await bundleSession("index.js", false, false) : undefined;
for (const bundle of bundles) {
  writeFileSync(bundle.path, bundle.contents);
}
if (readable !== undefined) {
  writeFileSync(join(sessionDir, "index.readable.js"), readable.contents);
}
