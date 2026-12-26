// Run by `session.test.ts` in a Node process whose native stack is smaller than the session's
// default stack budget (`node --stack-size=…`). Starts a session for a function that renders
// itself, with the nesting limits out of the way, once on the default budget and once on a budget
// that fits the stack, and prints what each start threw.

import { readFile } from "node:fs/promises";

import { compileNxModule, createNxHost } from "../../dist/src/node.js";

const module = await compileNxModule(await readFile(new URL("../../dist/nx.wasm", import.meta.url)));

function start(maxStackBytes) {
  const host = createNxHost(module);
  try {
    const artifact = host.buildProgramArtifact("let Tree(n: int): object = <div>{Tree(n + 1)}</div>", {
      fileName: "main.nx"
    });
    artifact.startSession({
      root: "Tree",
      arguments: { n: 0 },
      limits: { maxStackBytes, maxInstanceDepth: 1_000_000, maxFuel: 1_000_000_000 }
    });
    return { error: null };
  } catch (error) {
    return { error: error.constructor.name, help: error.diagnostics?.[0]?.help ?? null, crashed: host.crashed };
  }
}

console.log(JSON.stringify({ byDefault: start(undefined), fitted: start(128 * 1024) }));
