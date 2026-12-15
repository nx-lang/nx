// SPIKE (add-compiled-hole-bodies, design D13): not part of any package, not for merging as is.
//
// Builds the session entry of `@nx-lang/ir-runtime` from `runtime/typescript/src/session` with two
// spike hooks spliced in at bundle time, so that no runtime source and no committed `dist` file
// changes:
//
// - `bodies.ts`: `irBodies.run` first asks the compiled module installed for the engine's program
//   for a function for the body (by `what` and node) and runs it; otherwise the evaluator. The
//   object keeps its identity, so every `engine.bodies === irBodies` fast path (exact reads) stays.
// - `dispatch.ts`: `runHandler` asks the compiled module for the handler's body node and calls
//   that in place of `invokeHandler`.
// - `place.ts` / `lean.ts` (level 4 and direct DOM): `$spike.instance` may take over the build of
//   one stream template instance; see `rows.mjs`.
//
// The session's imports of the runtime's own modules are taken from the root entry's `$internals`,
// as `runtime/typescript/build.mjs` does, so one program class serves both. The root entry is built
// from `src` too, with a few helpers exported for the compiled modules (`HOOKS`).
//
// Writes `out/runtime/` laid out as `runtime/typescript/dist/src` (index.js, session/index.js,
// session/index.readable.js, session/metered.js), so `bench/steps.mjs --runtime` can load it.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "..", "..", "..", "..", "..");
const runtime = path.join(repo, "runtime", "typescript");
const sessionDir = path.join(runtime, "src", "session");
const out = path.join(here, "out", "runtime");

/** The names each session module imports from the runtime's own modules, by module. */
const imported = new Map();
for (const file of fs.readdirSync(sessionDir)) {
  if (!file.endsWith(".ts")) {
    continue;
  }
  const source = fs.readFileSync(path.join(sessionDir, file), "utf8");
  for (const [, names, module] of source.matchAll(/^import\s*\{([^}]*)\}\s*from\s*"\.\.\/([\w-]+)\.js";/gm)) {
    const known = imported.get(module) ?? new Set();
    for (const name of names.split(",")) {
      const trimmed = name.trim();
      if (trimmed === "" || trimmed.startsWith("type ")) {
        continue;
      }
      known.add(trimmed.split(/\s+as\s+/)[0]);
    }
    imported.set(module, known);
  }
}

/** Text edits, by session file: [what to find, what to put]. Each must match once. */
const HOOKS = {
  "session/bodies.ts": [
    ["export const irBodies: HoleBodies = {", "const interpretedBodies: HoleBodies = {"],
    [
      /$/,
      `
// ---- SPIKE hook (add-compiled-hole-bodies D13) ----
/** The compiled modules, and the hand-written instance builders, the spike installs. */
export const $spike: any = { modules: [], program: undefined, table: undefined, interpreted: interpretedBodies, rows: undefined, internals: undefined };
export function spikeTable(program: unknown): any {
  if ($spike.program !== program) {
    $spike.program = program;
    $spike.table = $spike.modules.find((m) => m.matches(program));
  }
  return $spike.table;
}
export const irBodies: HoleBodies = {
  run(body: Body, context: EvalContext, engine: Engine): unknown {
    const table = spikeTable(engine.program);
    const compiled = table === undefined ? undefined : table.bodies?.[body.what]?.[body.node];
    return compiled === undefined ? interpretedBodies.run(body, context, engine) : compiled(body, context, engine);
  },
};
`,
    ],
  ],
  "session/dispatch.ts": [
    [
      'import { internal, type Engine } from "./engine.js";',
      'import { internal, type Engine } from "./engine.js";\nimport { spikeTable } from "./bodies.js";',
    ],
    [
      "invokeHandler(engine.program, handler, action, liveState, engine.evaluation)",
      "(spikeTable(engine.program)?.handlers?.[handler.body] ?? ((e: Engine, h: any, a: any, l: any) => invokeHandler(e.program, h, a, l, e.evaluation)))(engine, handler, action, liveState)",
    ],
  ],
  // Level 4 (task 1.3): a hand-written builder may build a row of a loop block (`$spike.rows`); the
  // place.ts internals it builds with are handed to it as `$spike.internals`.
  "session/place.ts": [
    [
      'import { finishProp, irBodies, normalized, type Body, type Looped } from "./bodies.js";',
      'import { $spike, finishProp, irBodies, normalized, type Body, type Looped } from "./bodies.js";\n'
        + 'import { ENTRY as $spikeENTRY, aroundUnder as $spikeAroundUnder } from "./live.js";',
    ],
    [
      "export function buildRow(engine: Engine, id: Id, position: number, item: NxCanonicalValue, key: NxCanonicalValue | undefined): Id {",
      "export function buildRow(engine: Engine, id: Id, position: number, item: NxCanonicalValue, key: NxCanonicalValue | undefined): Id {\n"
        + "  const spikeRow = $spike.rows === undefined ? undefined : $spike.rows(engine, id, position, item, key);\n"
        + "  if (spikeRow !== undefined) {\n    return spikeRow;\n  }",
    ],
    [
      /$/,
      "\n$spike.internals = { number, ids, noPlain, madeOf, place, holdPlaced, emitInstance, adopt, depthOf, scopeAt, childSpec, "
        + "aroundUnder: $spikeAroundUnder, atOwn, compRef, newCell, NEW_ID, NEW_GENERATION, NO_WATCHERS, NO_ENTRIES, NO_ITEMS, NO_COMP, "
        + "PENDING, ENTRY: $spikeENTRY, NONE, NO_SITE, INEXACT, metered };\n",
    ],
  ],
  "session/index.ts": [[/$/, '\nexport { $spike } from "./bodies.js";\n']],
  // The root's helpers a compiled module calls that the root does not export (the spike's stand-in
  // for the compiled ABI, D3): reached as `$internals.evaluate.$spike*` and `$internals.lifecycle.$spike*`.
  "evaluate.ts": [[/$/, "\nexport { settledAs as $spikeSettledAs, listKey as $spikeListKey, normalizePatchFields as $spikeNormalizePatchFields, requireArgumentCount as $spikeRequireArgumentCount };\n"]],
  "lifecycle.ts": [[/$/, "\nexport { normalizeActionInput as $spikeNormalizeActionInput };\n"]],
};

/** Strips the `METERED` declaration of a session module and splices the spike hooks into it. */
function loadSession(file) {
  let source = fs.readFileSync(file, "utf8");
  const key = path.relative(path.join(runtime, "src"), file).split(path.sep).join("/");
  if (!key.startsWith("session/")) {
    for (const [find, put] of HOOKS[key] ?? []) {
      source = source.replace(find, put);
    }
    return source;
  }
  const declaration = 'const metered: boolean = typeof METERED === "undefined" ? true : METERED;\n';
  source = source.replace(declaration, "");
  if (source.includes("typeof METERED")) {
    throw new Error(`${file} reads METERED otherwise than into \`const metered\``);
  }
  for (const [find, put] of HOOKS[key] ?? []) {
    if (typeof find === "string" && source.split(find).length !== 2) {
      throw new Error(`${file}: the spike hook text '${find}' does not match once`);
    }
    source = source.replace(find, put);
  }
  return source;
}

/**
 * The spike's esbuild plugin. With `internals`, a session module's import of one of the runtime's
 * own modules resolves to the root entry's `$internals` (the steps runtime, beside the committed
 * root entry); without, everything is bundled from source (the pages, one copy of the runtime).
 */
export function spikePlugin({ internals }) {
  return {
    name: "spike-session",
    setup(context) {
      if (internals) {
        context.onResolve({ filter: /^\.\.\/[\w-]+\.js$/ }, (args) => {
          if (args.namespace === "internals") {
            return { path: "../index.js", external: true };
          }
          const module = args.path.slice(3, -3);
          if (path.dirname(args.importer) !== sessionDir) {
            return undefined;
          }
          if (!imported.has(module)) {
            return { errors: [{ text: `${args.importer} imports ${args.path}, which the spike does not map` }] };
          }
          return { path: module, namespace: "internals" };
        });
        context.onLoad({ filter: /.*/, namespace: "internals" }, (args) => {
          const names = [...imported.get(args.path)].sort();
          return {
            contents: `import { $internals } from "../index.js";\nconst from = $internals.${args.path};\n`
              + names.map((name) => `export const ${name} = from.${name};\n`).join(""),
            resolveDir: sessionDir,
          };
        });
      }
      context.onLoad({ filter: /[\\/]runtime[\\/]typescript[\\/]src[\\/](?:session[\\/])?[^\\/]+\.ts$/ }, (args) => {
        try {
          return { contents: loadSession(args.path), loader: "ts" };
        } catch (error) {
          return { errors: [{ text: String(error.message) }] };
        }
      });
    },
  };
}

async function bundle(entry, outfile, metered, minify) {
  await build({
    entryPoints: [path.join(sessionDir, entry)],
    outfile,
    bundle: true,
    minify,
    format: "esm",
    platform: "neutral",
    target: "es2022",
    charset: "utf8",
    legalComments: "none",
    logLevel: "warning",
    define: { metered: String(metered) },
    external: ["@nx-lang/value-stream", "../index.js"],
    plugins: [spikePlugin({ internals: true })],
  });
}

const isMain = process.argv[1] === fileURLToPath(import.meta.url);
if (isMain) {
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(out, "session"), { recursive: true });
// The root entry, from source with the spike's exports: the session bundles import it as `../index.js`.
await build({
  entryPoints: [path.join(runtime, "src", "index.ts")],
  outfile: path.join(out, "index.js"),
  bundle: true,
  format: "esm",
  platform: "neutral",
  target: "es2022",
  charset: "utf8",
  legalComments: "none",
  logLevel: "warning",
  plugins: [spikePlugin({ internals: false })],
});
await bundle("index.ts", path.join(out, "session", "index.js"), false, true);
await bundle("index.ts", path.join(out, "session", "index.readable.js"), false, false);
await bundle("metered.ts", path.join(out, "session", "metered.js"), true, true);
// `@nx-lang/value-stream` resolves from the runtime package's node_modules.
fs.symlinkSync(path.join(runtime, "node_modules"), path.join(out, "node_modules"));
// One runtime directory per variant for `bench/steps.mjs --runtime`: the same bundles, with the
// variant's modules installed in both session entries before they are used.
for (const variant of ["base", "l13", "l13s", "l13n", "l13i", "l4"]) {
  const dir = path.join(here, "out", `runtime-${variant}`);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(path.join(dir, "session"), { recursive: true });
  fs.writeFileSync(path.join(dir, "index.js"), 'export * from "../runtime/index.js";\n');
  for (const [entry, metered] of [["index.js", false], ["metered.js", true]]) {
    fs.writeFileSync(
      path.join(dir, "session", entry),
      `import { $internals } from "../../runtime/index.js";\n`
        + `import { $spike } from "../../runtime/session/${entry}";\n`
        + `import { install } from ${JSON.stringify(path.join(here, "variants.mjs"))};\n`
        + `install($spike, ${JSON.stringify(variant)}, $internals, { metered: ${metered} });\n`
        + `export * from "../../runtime/session/${entry}";\n`,
    );
  }
}
console.log(`spike runtime: ${out}`);
}
