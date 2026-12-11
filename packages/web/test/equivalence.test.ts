/**
 * `DomSink` against `DomApplier` on programs the session scripts may not hold (RF78 of
 * add-typescript-session): SVG, form properties with a `select`, a hole that is its element's only
 * content changing between text, an element, an int and nothing, and two list holes in one parent.
 * Each program's root is started with arguments, which then change step by step; the two containers
 * are compared by {@link structure} after every step. The programs are compiled with the SDK's
 * build in `bindings/wasm/dist`, which this package cannot declare: without it the test is skipped
 * with a message, and under CI (`CI` set) it fails.
 */

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

import { JSDOM } from "jsdom";
import { prepareNxIrProgram, type NxPreparedProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";

import { DomApplier } from "../src/dom.js";
import { DomSink } from "../src/session/index.js";
import { structure } from "./structure.js";

const sdk = fileURLToPath(new URL("../../../../bindings/wasm/dist/src/node.js", import.meta.url));
const noSdk = existsSync(sdk)
  ? false
  : 'bindings/wasm is not built: run `pnpm --filter "@nx-lang/sdk-wasm..." build` (or `pnpm -r build`)';
if (noSdk !== false && process.env["CI"]) {
  throw new Error(noSdk);
}

const SOURCE = `
component <Shapes wide:boolean tone:string /> = {
  <svg class={tone} width={if wide { "200" } else { "100" }}><circle r="4" class={tone} /><text>{tone}</text></svg>
}
component <Forms text:string on:boolean pick:string /> = {
  <form>
    <input value={text} checked={on} />
    <select value={pick}><option value="a">A</option><option value="b" selected={on}>B</option></select>
    <textarea value={text} />
  </form>
}
component <Sole mode:int /> = {
  <p>{if mode == 0 { "text" } else { if mode == 1 { <b>bold</b> } else { if mode == 2 { 42 } else { "" } } }}</p>
}
component <Sparse mode:int /> = {
  <p>{if mode == 0 { "text" }}</p>
}
component <Lists a:int b:int /> = {
  <ul>{for i in 0..a { <li>{i}</li> }}<hr />text {a}{for j in 0..b { <li class="b">{j}</li> }}</ul>
}
`;

const CASES: Record<string, Record<string, unknown>[]> = {
  Shapes: [
    { wide: false, tone: "red" },
    { wide: true, tone: "blue" },
    { wide: true, tone: "" }
  ],
  Forms: [
    { text: "one", on: false, pick: "a" },
    { text: "two", on: true, pick: "b" },
    { text: "", on: false, pick: "a" }
  ],
  Sole: [{ mode: 0 }, { mode: 1 }, { mode: 2 }, { mode: 3 }, { mode: 0 }, { mode: 3 }, { mode: 1 }, { mode: 0 }],
  Sparse: [{ mode: 0 }, { mode: 1 }, { mode: 0 }],
  Lists: [
    { a: 2, b: 1 },
    { a: 0, b: 3 },
    { a: 3, b: 0 },
    { a: 1, b: 2 },
    { a: 0, b: 0 },
    { a: 2, b: 2 }
  ]
};

async function compile(): Promise<NxPreparedProgram> {
  const { createNxHost, loadNxModule } = (await import(pathToFileURL(sdk).href)) as {
    createNxHost(module: unknown): {
      buildProgramArtifact(
        source: string,
        options: { fileName: string }
      ): { generateNxIr(): { bytes: Uint8Array }[]; dispose(): void };
    };
    loadNxModule(): Promise<unknown>;
  };
  const host = createNxHost(await loadNxModule());
  const artifact = host.buildProgramArtifact(SOURCE, { fileName: "equivalence.nx" });
  const program = prepareNxIrProgram(artifact.generateNxIr()[0]!.bytes);
  artifact.dispose();
  return program;
}

test("the structural dump sees what serialization hides", () => {
  const { window } = new JSDOM("<!doctype html><body></body>");
  const document = window.document;
  const one = document.createElement("div");
  const two = document.createElement("div");
  one.append("ab");
  two.append("a", "b", "");
  assert.equal(one.innerHTML, two.innerHTML);
  assert.notEqual(structure(one), structure(two));
  const html = document.createElement("div");
  const svg = document.createElement("div");
  html.append(document.createElement("circle"));
  svg.append(document.createElementNS("http://www.w3.org/2000/svg", "circle"));
  assert.equal(html.innerHTML, svg.innerHTML);
  assert.notEqual(structure(html), structure(svg));
  const typed = document.createElement("div");
  const input = document.createElement("input");
  typed.append(input);
  const before = structure(typed);
  input.value = "typed";
  assert.notEqual(structure(typed), before);
});

test("DomSink renders what DomApplier renders on SVG, forms, sole-content holes and two list holes", {
  skip: noSdk
}, async () => {
  const program = await compile();
  for (const [root, steps] of Object.entries(CASES)) {
    const { window } = new JSDOM("<!doctype html><body></body>");
    const document = window.document;
    const viaApplier = document.createElement("div");
    const viaSink = document.createElement("div");
    document.body.append(viaApplier, viaSink);
    const applier = new DomApplier(viaApplier);
    const bytes = startSession(program, { root, arguments: steps[0]! });
    applier.apply(bytes.firstBatch);
    const sunk = startSession(program, { root, arguments: steps[0]!, sink: new DomSink(viaSink) });
    const same = (at: string): void =>
      assert.equal(structure(viaSink), structure(viaApplier), `${root} ${at}: the two containers differ`);
    same("start");
    steps.slice(1).forEach((args, index) => {
      bytes.setArguments(args);
      const batch = bytes.flush();
      if (batch !== undefined) {
        applier.apply(batch);
      }
      sunk.setArguments(args);
      sunk.flush();
      same(`step ${index + 1} ${JSON.stringify(args)}`);
    });
    // A reset builds both again from nothing.
    applier.apply(bytes.reset());
    sunk.reset();
    same("reset");
    bytes.dispose();
    sunk.dispose();
  }
});
