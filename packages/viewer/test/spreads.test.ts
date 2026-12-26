/** Spreads in the Visual view: how `...look` reads, what comes from it, and what can be left out. */
import { document } from "./dom.js";

import assert from "node:assert/strict";
import { after, afterEach, describe, it } from "node:test";

import { indexTree, spreadsSetting, spreadUnder } from "../src/tree.js";
import type { NxEditDetail, NxViewerElement } from "../src/index.js";
import { nxHost, treeOf, type Fixture } from "./fixtures.js";

const { NX_EDIT_EVENT } = await import("../src/index.js");

const created: NxViewerElement[] = [];
afterEach(() => {
  for (const element of created.splice(0)) {
    element.remove();
  }
});
after(async () => (await nxHost()).dispose());

const TAGS = [
  'import "@nx/visualizer"',
  "type Look = { padding: int  color: string }",
  "external component <Tag label: string radius: int = 8 padding: int = 4 note?: string />",
  "external component <Box radius: int = 8 padding: int = 4 color?: string head?: object content children?: object+ />",
  "visualizer Box = <ElementVisualizer>",
  "  <PropertyVisualizer property=color />",
  "  <PropertyVisualizer property=radius />",
  "</ElementVisualizer>",
  'let look = <Look padding=1 color="blue" />',
  'let saved = <Tag.Props label="Saved" radius=8 padding=4 />',
  "let some = <Tag.Props.Update radius=3 />",
  "let root() = <Box radius=1 ...look color=\"red\" padding=24>",
  "  <Tag ...saved />",
  '  <Tag ...saved label="New" />',
  '  <Tag label="Own" ...some />',
  '  <Tag ...some label="Own" />',
  "  <Box head=<Tag ...saved note=\"n\" /> />",
  "</Box>",
  ""
].join("\n");

const BOX = "root.body";
const tag = (position: number): string => `${BOX}.children[${position}]`;

async function tags(source = TAGS): Promise<Fixture> {
  return treeOf([{ uri: "nx:///tags.nx", identity: "tags.nx", source }], { visualizers: { modules: [] } });
}

/** The element showing `value`, unfolded, to be edited. */
function show(value: Fixture): NxViewerElement {
  const element = document.createElement("nx-viewer");
  document.body.append(element);
  element.folded = [];
  element.editable = true;
  element.text = value.text;
  element.tree = value.tree;
  created.push(element);
  return element;
}

function drawn(element: NxViewerElement, key: string): HTMLElement {
  const found = [...element.shadowRoot!.querySelectorAll<HTMLElement>("[data-key]")].find((node) => node.dataset["key"] === key);
  assert.ok(found, `${key} is drawn`);
  return found;
}

/** The lines of the inspector of the element with `key`, each its label and value. */
function lines(element: NxViewerElement, key: string): string[] {
  element.selection = key;
  const fields = drawn(element, key).querySelectorAll<HTMLElement>(":scope > .inspector > .inspector-fields > .sheet-row");
  return [...fields].map((field) =>
    [field.querySelector(":scope > .field-lead"), field.querySelector(":scope > .sheet-value")]
      .map((part) => (part?.textContent ?? "").replace("\u22EF", "").trim())
      .filter((part) => part !== "")
      .join(" ")
  );
}

/** The menu of the row with `key`. */
function menu(element: NxViewerElement, owner: string, key: string): HTMLElement[] {
  element.selection = owner;
  drawn(element, key).querySelector<HTMLElement>(".row-menu")!.click();
  return [...element.shadowRoot!.querySelectorAll<HTMLElement>(".menu-item")];
}

function words(items: readonly HTMLElement[]): (string | null)[] {
  return items.map((item) => item.querySelector(".menu-label")!.textContent);
}

/** The list of what the element with `key` does not set, each its name, what is beside it, and the rest. */
function unset(element: NxViewerElement, key: string): string[][] {
  element.selection = key;
  [...element.shadowRoot!.querySelectorAll<HTMLElement>(".unset-mark")].find((node) => node.dataset["unsetKey"] === key)!.click();
  return [...element.shadowRoot!.querySelectorAll<HTMLElement>(".unset-row")].map((row) => [...row.children].map((part) => part.textContent ?? ""));
}

function edits(element: NxViewerElement): NxEditDetail[] {
  const fired: NxEditDetail[] = [];
  element.addEventListener(NX_EDIT_EVENT, (event) => fired.push((event as CustomEvent<NxEditDetail>).detail));
  return fired;
}

describe("a spread in the Visual view", () => {
  it("reads as a line between the properties on its two sides", async () => {
    const element = show(await tags());
    // `color` leads the visualizer's order and is written after the spread, so it stays after it.
    assert.deepEqual(lines(element, BOX), ["Radius 1", "...look", "Color red", "Padding 24"]);
    assert.deepEqual(lines(element, tag(0)), ["...saved"]);
  });

  it("reads on the line of an element value", async () => {
    const element = show(await tags());
    element.folded = undefined;
    lines(element, tag(4));
    assert.match(drawn(element, `${tag(4)}.head.value`).textContent!, /\.\.\.saved\s*Note\s*n/);
  });

  it("lists what comes from a spread with the spread", async () => {
    const element = show(await tags());
    assert.deepEqual(unset(element, tag(0)), [
      ["Label", "from ...saved"],
      ["Radius", "from ...saved"],
      ["Padding", "from ...saved"],
      ["Note", "from ...saved"]
    ]);
    assert.deepEqual(unset(element, tag(2)), [
      ["Radius", "8 or from ...some"],
      ["Padding", "4 or from ...some"],
      ["Note", "maybe from ...some"]
    ]);
  });

  it("offers to go back to the spread's value, for a required property too", async () => {
    const element = show(await tags());
    const fired = edits(element);
    const items = menu(element, tag(1), `${tag(1)}.label`);
    assert.deepEqual(words(items), ["Reset to ...saved", "Show in Source"]);
    items[0]!.click();
    assert.deepEqual(fired.map(({ key, edit }) => [key, edit]), [[`${tag(1)}.label`, { kind: "remove" }]]);
  });

  it("does not offer it where the spread may hold no value", async () => {
    const element = show(await tags());
    assert.deepEqual(words(menu(element, tag(3), `${tag(3)}.label`)), ["Show in Source"]);
  });

  it("removes a spread, unless a required property then has no value", async () => {
    const element = show(await tags());
    const fired = edits(element);
    assert.deepEqual(words(menu(element, tag(0), `${tag(0)}.$spread[0]`)), ["Show in Source"]);
    const items = menu(element, tag(1), `${tag(1)}.$spread[0]`);
    assert.deepEqual(words(items), ["Remove", "Show in Source"]);
    items[0]!.click();
    assert.deepEqual(fired.map(({ key, edit }) => [key, edit]), [[`${tag(1)}.$spread[0]`, { kind: "remove" }]]);
  });

  it("knows which spread a property's value is from", async () => {
    const value = await tags(TAGS.replace("<Tag ...saved />", "<Tag ...some ...saved ...some />"));
    const index = indexTree(value.tree, value.text);
    const at = (key: string): number => index.byKey.get(key)!;
    assert.deepEqual(spreadsSetting(index, at(tag(0)), "label"), {
      always: at(`${tag(0)}.$spread[1]`),
      maybe: [at(`${tag(0)}.$spread[2]`)]
    });
    assert.equal(spreadUnder(index, at(`${tag(1)}.label`)), at(`${tag(1)}.$spread[0]`));
    assert.equal(spreadUnder(index, at(`${tag(3)}.label`)), undefined);
  });
});
