/**
 * What a render holds for each live node and each live item: the heap the engine of a finished
 * build holds, on the `rows` page at two sizes and on a loop whose rows make no node, so the cost
 * of a row of items and the cost of a node are told apart. The README's worker profile is
 * computed from these, beside the Rust runtime's (`session_bench --memory`).
 *
 *   node --expose-gc bench/memory.mjs
 *
 * The engine and the live tree are reached through the hole bodies `$session.render` takes, which
 * are handed the engine, and its scope, on every run; they are held past the call, the heap is
 * collected, and what they hold is what collecting once more frees when they are let go.
 */
import { execFileSync } from "node:child_process";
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
  let engine;
  // The live tree hangs from the slot under the root, which the engine does not hold: each run's
  // scope leads up to it.
  let top;
  const bodies = {
    run(body, context, given) {
      engine = given;
      let slot = given.current?.slot;
      while (slot?.parent !== undefined && slot.parent.kind !== "root") {
        slot = slot.parent;
      }
      top = slot ?? top;
      return $session.bodies.run(body, context, given);
    },
  };
  const options = { maxLiveNodes: Number.MAX_SAFE_INTEGER, maxLiveItems: Number.MAX_SAFE_INTEGER, maxRangeLength: Number.MAX_SAFE_INTEGER };
  $session.render(program, root, args, options, bodies);
  globalThis.gc();
  globalThis.gc();
  const holding = process.memoryUsage().heapUsed;
  const counts = [engine.liveNodes, engine.liveItems];
  engine = undefined;
  top = undefined;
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
