/**
 * The reading is lossless: the source tree of every `.nx` file in the repository, rendered, carries
 * the key of every node exactly once, with every row's inspector open.
 */
import { document } from "./dom.js";

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { after, describe, it } from "node:test";

import type { SourceTree } from "@nx-lang/language-protocol";

import { fixture, fixtureNames, nxHost, repository, type Fixture } from "./fixtures.js";

const { renderSource } = await import("../src/source.js");
const { indexTree } = await import("../src/tree.js");

after(async () => (await nxHost()).dispose());

/** The keys of `tree` that do not appear exactly once in its rendering, with how often they do. */
function uncovered({ tree, text }: Fixture, wrapAll = false): string[] {
  // With every element wrapped, each reads as a group where it can, values under their names too,
  // and with every inspector open, so every property of every row is drawn.
  const elements = new Set(tree.nodes.filter((node) => node.role === "element").map((node) => node.key));
  const rendered = renderSource(document, indexTree(tree, text), [], { wrapped: wrapAll ? elements : undefined, details: elements, valuesOpen: elements });
  const counts = new Map<string, number>();
  for (const element of rendered.querySelectorAll<HTMLElement>("[data-key]")) {
    const key = element.dataset["key"]!;
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return tree.nodes
    .filter((node) => counts.get(node.key) !== 1)
    .map((node) => `${node.key} (${node.role}, rendered ${counts.get(node.key) ?? 0} times)`);
}

/** Every `.nx` file git tracks, as one snapshot so imports between them resolve. */
async function repositoryTrees(): Promise<{ path: string; fixture: Fixture }[]> {
  const root = fileURLToPath(repository);
  const paths = execFileSync("git", ["ls-files", "*.nx"], { cwd: root, encoding: "utf8" })
    .split("\n")
    .filter((path) => path !== "");
  const documents = paths.map((path) => ({
    uri: `nx:///${path}`,
    identity: path,
    source: readFileSync(new URL(path, repository), "utf8")
  }));
  const snapshot = (await nxHost()).createLanguageSnapshot(documents);
  try {
    return documents.map((document) => ({
      path: document.identity,
      // With visualizers, so every node a visualizer moves, as an element's id, is checked too.
      fixture: { text: document.source, tree: snapshot.sourceTree(document.uri, { visualizers: {} }) as SourceTree }
    }));
  } finally {
    snapshot.dispose();
  }
}

/** For each file with a node not rendered exactly once, its path and the first such keys. */
function failuresOf(trees: readonly { path: string; fixture: Fixture }[]): string[] {
  const failures: string[] = [];
  for (const { path, fixture } of trees) {
    for (const wrapAll of [false, true]) {
      const missing = uncovered(fixture, wrapAll);
      if (missing.length > 0) {
        const how = wrapAll ? " (everything wrapped)" : "";
        failures.push(`${path}${how}: ${missing.slice(0, 5).join(", ")}${missing.length > 5 ? ` and ${missing.length - 5} more` : ""}`);
      }
    }
  }
  return failures;
}

describe("coverage", () => {
  it("renders every node of every .nx file in the repository exactly once", async () => {
    const trees = await repositoryTrees();
    assert.ok(trees.length > 100, "the repository's .nx files are found");
    const failures = failuresOf(trees);
    assert.deepEqual(failures, [], `nodes not rendered exactly once:\n${failures.join("\n")}`);
  });

  it("renders every node of every fixture exactly once, shapes the repository lacks included", async () => {
    // Among them, ids a visualizer moves and comments inside a group's attributes.
    const trees = await Promise.all(fixtureNames.map(async (name) => ({ path: name, fixture: await fixture(name) })));
    assert.ok(trees.some(({ path }) => path === "attributeComments"));
    const failures = failuresOf(trees);
    assert.deepEqual(failures, [], `nodes not rendered exactly once:\n${failures.join("\n")}`);
  });

  it("renders a key clause and a loop key as written, each a node of its own", async () => {
    const keys = await fixture("keys");
    const rendered = renderSource(document, indexTree(keys.tree, keys.text), []);
    const clause = rendered.querySelector<HTMLElement>('[data-key="Seat.$key"]');
    assert.equal(clause?.dataset["role"], "keyClause");
    assert.match(clause?.textContent ?? "", /key\s*\{\s*row\s+number\s*\}/);
    assert.equal(rendered.querySelector<HTMLElement>('[data-key="Pair.$key[0]"]')?.textContent, "key");
    assert.equal(rendered.querySelector<HTMLElement>('[data-key="emails.body.$key"]')?.textContent, "m.email");
    assert.match(rendered.querySelector<HTMLElement>('[data-key="emails.body"]')?.textContent ?? "", /members\s+key\s+m\.email/);
  });

  it("reports how long the question-flow program takes to render", async () => {
    const path = "specs/ir-conformance/question-flow/main.nx";
    const { fixture } = (await repositoryTrees()).find((entry) => entry.path === path)!;
    const index = indexTree(fixture.tree, fixture.text);
    const started = performance.now();
    renderSource(document, index, []);
    const elapsed = performance.now() - started;
    console.log(`Rendered ${path} (${fixture.tree.nodes.length} nodes) in ${elapsed.toFixed(1)} ms`);
  });
});
