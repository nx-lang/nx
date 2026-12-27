import { expect, it } from "vitest";

import type { NxWasmExports } from "../src/abi.js";
import { createNxHost } from "../src/node.js";
import { nxModule } from "./support.js";

const twoGiB = 2 ** 31;
const pageBytes = 65_536;
const large = 5_000_000;

it("works when the module's memory is past 2 GiB, where its addresses reach JavaScript as negative numbers", () => {
  const host = createNxHost(nxModule);
  try {
    // Grown pages take no real memory until they are used, and the module allocates above them.
    (host as unknown as { call(operation: string, run: (exports: NxWasmExports) => number): unknown }).call(
      "nx_wasm_registry_new",
      (exports) => {
        exports.memory.grow(twoGiB / pageBytes);
        const address = exports.nx_wasm_alloc(large);
        expect(address).toBeLessThan(0);
        exports.nx_wasm_free(address, large);
        return exports.nx_wasm_registry_new();
      }
    );

    // More text than fits below, so it is passed in above.
    const words = "word ".repeat(large / 5);
    const source = `/// ${words}\nlet title = "${words}"\nlet root() = { title }`;
    const snapshot = host.createLanguageSnapshot([{ uri: "nx:///main.nx", source }]);
    const tree = snapshot.sourceTree("nx:///main.nx");
    expect(JSON.stringify(tree)).toContain(words);
    snapshot.dispose();

    const artifact = host.buildProgramArtifact(source);
    expect(artifact.generateNxIr()[0]!.bytes.byteLength).toBeGreaterThan(words.length);
    artifact.dispose();
  } finally {
    host.dispose();
  }
});

/** What a host's memory grows to when it checks a workspace of `modules` modules. */
function memoryFor(modules: number): number {
  const host = createNxHost(nxModule);
  try {
    host.validateWorkspace({
      modules: Array.from({ length: modules }, (_, index) => ({
        identity: `m${index}.nx`,
        source: Array.from({ length: 20 }, (_, item) => `type R${index}_${item} = { a: int  b: string }`).join("\n")
      }))
    });
    return host.memoryBytes;
  } finally {
    host.dispose();
  }
}

it("takes memory in proportion to the modules of a workspace", () => {
  // Every module holds the others as peers, so a copy for each would make four times the modules take
  // fifteen times the memory.
  const [none, some, many] = [memoryFor(1), memoryFor(50), memoryFor(200)];
  expect(many - none).toBeLessThan(6 * (some - none));
});
