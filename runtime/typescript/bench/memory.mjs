/**
 * What a render holds for each live node and each live item: the heap the engine of a finished
 * build holds, on the `rows` page at two sizes and on a loop whose rows make no node, so the cost
 * of a row of items and the cost of a node are told apart. The README's worker profile is
 * computed from these, beside the Rust runtime's (`session_bench --memory`).
 *
 *   node --expose-gc bench/memory.mjs
 *
 * The engine and the live tree are reached through the IR's own hole bodies (`$session.bodies`),
 * whose `run` is handed the engine on every run and is wrapped in place for the call: passing
 * other bodies would turn exact reads off (`place.ts` takes them only for the IR's own), and the
 * figures would not be of the path that ships. The engine is held past the call, the heap is
 * collected, and what it holds is what collecting once more frees when it is let go.
 *
 * <para>What the live tree holds is not what a render needs: while it runs it also holds its ops,
 * its batch, the mirror and the value it returns. So last, a whole `renderOnce` of the `rows` page
 * near the worker profile's limits is run in child processes under smaller and smaller heaps
 * (`--max-old-space-size`), and the least heap it succeeds under is printed beside the same
 * render of ten rows.</para>
 */
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { linkNxIrProgram, prepareNxIrModule, prepareNxIrProgram } from "../dist/src/index.js";
import { $session } from "../dist/src/session/index.js";

if (typeof globalThis.gc !== "function") {
  console.error("run with node --expose-gc");
  process.exit(2);
}

const here = fileURLToPath(new URL(".", import.meta.url));
const repository = resolve(here, "../../..");

function corpus(name, entry) {
  const dir = join(repository, "specs/ir-conformance", name, "expected");
  const modules = new Map();
  for (const file of readdirSync(dir)) {
    if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
      const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
      modules.set(module.identity, module);
    }
  }
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

/** The program the compiler builds of `source`, with `cargo run`. */
function compiled(source) {
  const dir = mkdtempSync(join(tmpdir(), "nx-memory-"));
  try {
    const path = join(dir, "main.nx");
    writeFileSync(path, source);
    execFileSync("cargo", ["run", "-q", "-p", "nx-cli", "--", "codegen", path, "--target", "nx-ir", "--output", join(dir, "ir")], {
      cwd: repository, stdio: "pipe",
    });
    return prepareNxIrProgram(new Uint8Array(readFileSync(join(dir, "ir", "main.nxir"))));
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
}

/** The heap a finished build of `root` holds, with its live counts. */
function held(program, root, args) {
  // The engine holds the live tree (`engine.live`), and each run of a body is handed the engine.
  // The engine takes exact reads only while its bodies are the IR's own object, so that object's
  // `run` is wrapped in place for the call instead of other bodies being passed.
  let engine;
  const bodies = $session.bodies;
  const run = bodies.run;
  bodies.run = (body, context, given) => {
    engine = given;
    return run(body, context, given);
  };
  const options = { maxLiveNodes: Number.MAX_SAFE_INTEGER, maxLiveItems: Number.MAX_SAFE_INTEGER, maxRangeLength: Number.MAX_SAFE_INTEGER };
  try {
    $session.render(program, root, args, options);
  } finally {
    bodies.run = run;
  }
  globalThis.gc();
  globalThis.gc();
  const holding = process.memoryUsage().heapUsed;
  const counts = [engine.live.liveNodes, engine.live.liveItems];
  engine = undefined;
  globalThis.gc();
  globalThis.gc();
  return { bytes: holding - process.memoryUsage().heapUsed, nodes: counts[0], items: counts[1] };
}

function measure(label, program, root, name, sizes) {
  const [small, large] = sizes.map((size) => held(program, root, { [name]: size }));
  const bytes = large.bytes - small.bytes;
  const nodes = large.nodes - small.nodes;
  const items = large.items - small.items;
  console.log(
    `  ${label}, ${sizes[0]} to ${sizes[1]}: ${bytes} bytes held, ${nodes} nodes and ${items} items more: ` +
      `${nodes > 0 ? Math.round(bytes / nodes) : 0} bytes a node, ${items > 0 ? Math.round(bytes / items) : 0} bytes an item`,
  );
  return { bytes, nodes, items };
}

console.log("memory: the heap a finished build holds");
const items = measure("rows of one item", compiled("let page(n: int) = <ul>{for i in 0..n { i }}</ul>"), "page", "n", [10_000, 100_000]);
const perItem = items.bytes / items.items;
const rows = measure("rows page", corpus("rows", "main.nx"), "Page", "count", [1_000, 10_000]);
console.log(
  `  a live item: ${Math.round(perItem)} bytes; a live node, with the items of the rows page taken out: ` +
    `${Math.round((rows.bytes - rows.items * perItem) / rows.nodes)} bytes`,
);

/** The least `--max-old-space-size`, in MB, under which a `renderOnce` of `rows` `Page` succeeds. */
function leastHeap(count) {
  const entry = new URL("../dist/src/index.js", import.meta.url).href;
  const session = new URL("../dist/src/session/index.js", import.meta.url).href;
  const rowsDir = join(repository, "specs/ir-conformance/rows/expected");
  const script = `
    import { readdirSync, readFileSync } from "node:fs";
    import { join } from "node:path";
    import { linkNxIrProgram, prepareNxIrModule } from ${JSON.stringify(entry)};
    import { renderOnce } from ${JSON.stringify(session)};
    const dir = ${JSON.stringify(rowsDir)};
    const modules = new Map();
    for (const file of readdirSync(dir)) {
      if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
        const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
        modules.set(module.identity, module);
      }
    }
    const program = linkNxIrProgram(modules.get("main.nx"), { resolve: (identity) => modules.get(identity) });
    renderOnce(program, "Page", { count: ${count} }, { maxLiveNodes: 25000, maxLiveItems: 50000 });
  `;
  const passes = (megabytes) =>
    spawnSync(process.execPath, [`--max-old-space-size=${megabytes}`, "--input-type=module", "-e", script], { stdio: "ignore" }).status === 0;
  let [low, high] = [1, 512];
  if (!passes(high)) {
    throw new Error(`renderOnce of ${count} rows fails under ${high} MB`);
  }
  while (high - low > 1) {
    const middle = Math.floor((low + high) / 2);
    if (passes(middle)) {
      high = middle;
    } else {
      low = middle;
    }
  }
  return high;
}

const atProfile = held(corpus("rows", "main.nx"), "Page", { count: 4_990 });
console.log(
  `  rows page of 4,990 rows (${atProfile.nodes} nodes, ${atProfile.items} items, inside the worker profile): ` +
    `the live tree holds ${(atProfile.bytes / 1e6).toFixed(1)} MB; renderOnce needs a heap of ${leastHeap(4_990)} MB, ` +
    `and of ${leastHeap(10)} MB for 10 rows`,
);
