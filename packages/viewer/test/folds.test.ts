/**
 * What starts folded, and what opens while it is selected.
 */
import { document } from "./dom.js";

import assert from "node:assert/strict";
import { after, afterEach, describe, it } from "node:test";

import type { NxFoldDetail, NxViewerElement } from "../src/index.js";
import { nxHost, treeOf, type Fixture } from "./fixtures.js";
import { narrow } from "./layout.js";

const { NX_FOLD_EVENT } = await import("../src/index.js");

const created: NxViewerElement[] = [];
afterEach(() => {
  for (const element of created.splice(0)) {
    element.remove();
  }
});
after(async () => (await nxHost()).dispose());

const question = (id: string, title: string): string =>
  `<Question id="${id}" title="${title}" look=<Look size=2 /> notes="A note long enough not to fit on a line" />`;

const survey = (...questions: string[]): string =>
  [
    'import "@nx/visualizer"',
    "type Look = { size:int }",
    "type Step = { id:string }",
    "type Question extends Step = { title:string look?:Look notes?:string }",
    "type Flow = { name:string steps:Step* }",
    "type Page = { flow:Flow look?:Look }",
    "visualizer Step = <ElementVisualizer collapsed=true />",
    "visualizer Question = <ElementVisualizer title=title />",
    "let page = <Page flow=<Flow name=\"First\" steps={",
    ...questions.map((written) => `  ${written}`),
    "} /> look=<Look size=2 /> />",
    ""
  ].join("\n");

const THREE = [question("a", "One"), question("b", "Two"), question("c", "Three")];

function read(source: string): Promise<Fixture> {
  return treeOf([{ uri: "nx:///folds.nx", identity: "folds.nx", source }], { visualizers: { modules: [] } });
}

function show({ tree, text }: Fixture): NxViewerElement {
  const element = document.createElement("nx-viewer");
  document.body.append(element);
  element.editable = true;
  element.text = text;
  element.tree = tree;
  created.push(element);
  return element;
}

const step = (at: number): string => `page.value.flow.value.steps.value[${at}]`;

function drawn(element: NxViewerElement, key: string): HTMLElement {
  const found = [...element.shadowRoot!.querySelectorAll<HTMLElement>("[data-key]")].find((node) => node.dataset["key"] === key);
  assert.ok(found, `${key} is drawn`);
  return found;
}

function chevron(element: NxViewerElement, key: string): HTMLButtonElement {
  const found = [...element.shadowRoot!.querySelectorAll<HTMLButtonElement>(".fold")].find((toggle) => toggle.dataset["foldKey"] === key);
  assert.ok(found, `${key} has a chevron`);
  return found;
}

const isOpen = (element: NxViewerElement, key: string): boolean => !chevron(element, key).classList.contains("folded");

const openSteps = (element: NxViewerElement, count = 3): number[] =>
  Array.from({ length: count }, (_, at) => at).filter((at) => isOpen(element, step(at)));

function press(element: NxViewerElement, key: string): void {
  const body = element.shadowRoot!.querySelector<HTMLElement>(".body")!;
  body.dispatchEvent(new document.defaultView!.KeyboardEvent("keydown", { key, bubbles: true, composed: true, cancelable: true }));
}

function folds(element: NxViewerElement): (readonly string[])[] {
  const fired: (readonly string[])[] = [];
  element.addEventListener(NX_FOLD_EVENT, (event) => fired.push((event as CustomEvent<NxFoldDetail>).detail.folded));
  return fired;
}

describe("what starts folded", () => {
  it("opens elements, and folds a collapsed kind and a value whose line shows all it sets", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    assert.equal(isOpen(element, "page.value"), true);
    assert.equal(isOpen(element, "page.value.flow.value"), true, "a value that holds more than a line opens");
    assert.deepEqual(openSteps(element), [], "a kind that extends a collapsed one starts collapsed");
    assert.equal(isOpen(element, "page.value.look.value"), false);
    assert.ok(drawn(element, "page.value.look").querySelector(".inline-props"), "its line shows its size");
  });

  it("counts a value as short by how much it sets", async () => {
    const element = show(
      await read(
        [
          "type Size = { a?:int b?:int c?:int d?:int e?:int text?:string }",
          "type Box = { x?:Size }",
          "let four = <Box x=<Size a=1 b=2 c=3 d=4 /> />",
          "let five = <Box x=<Size a=1 b=2 c=3 d=4 e=5 /> />",
          `let fits = <Box x=<Size text="${"x".repeat(24)}" /> />`,
          `let long = <Box x=<Size text="${"x".repeat(25)}" /> />`,
          "let computed = <Box x=<Size a={four.x.a + 1} /> />",
          ""
        ].join("\n")
      )
    );
    assert.deepEqual(
      ["four", "five", "fits", "long"].map((name) => isOpen(element, `${name}.value.x.value`)),
      [false, true, false, true]
    );
  });

  it("opens an item of a row's content when its kind says collapsed=false", async () => {
    const source = (collapsed: string): string =>
      [
        'import "@nx/visualizer"',
        "type Card = { title:string wide:boolean = false }",
        "type Panel = { content children:Card* }",
        `visualizer Card = <ElementVisualizer title=title${collapsed} />`,
        "let panel = <Panel>",
        '  <Card title="A title that is longer than a line shows" wide=true />',
        "</Panel>",
        ""
      ].join("\n");
    const shown = async (collapsed: string): Promise<boolean> =>
      drawn(show(await read(source(collapsed))), "panel.value.children[0]").querySelector(":scope > .inspector") !== null;
    assert.equal(await shown(""), false, "unset, it stays one line");
    assert.equal(await shown(" collapsed=false"), true);
  });

  it("opens the declarations of a document that holds nothing else", async () => {
    const element = show(await read("// Kinds.\ntype Task = {\n  title:string\n}\ntype Size = small | large\n"));
    assert.deepEqual(element.folded, []);
    assert.equal(element.shadowRoot!.querySelector(".fold-run.folded, .fold-declaration.folded"), null);
  });

  it("starts an element a newer tree adds as its kind does, and says so", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE.slice(0, 2))));
    element.folded = [];
    const fired = folds(element);
    const next = await read(survey(...THREE));
    element.text = next.text;
    element.tree = next.tree;
    assert.deepEqual(openSteps(element), [0, 1], "what was open stays open");
    assert.ok(fired.at(-1)!.includes(step(2)));
  });

  it("expands everything but the values whose line shows all they set", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.collapseAll();
    element.expandAll();
    assert.deepEqual(openSteps(element), [0, 1, 2]);
    assert.deepEqual(element.folded, ["page.value.look.value"]);
  });
});

describe("a collapsed kind and the selection", () => {
  it("opens the selected item alone, leaving the folds as they are", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    const before = element.folded;
    const fired = folds(element);
    element.selection = step(0);
    assert.deepEqual(openSteps(element), [0]);
    drawn(element, step(1)).querySelector<HTMLElement>(".sheet-kind")!.click();
    assert.equal(element.selection, step(1));
    assert.deepEqual(openSteps(element), [1]);
    element.selection = `${step(2)}.look.value.size`;
    assert.deepEqual(openSteps(element), [2], "what an item holds opens it too");
    assert.equal(isOpen(element, "page.value.flow.value"), true, "what holds the list stays open");
    assert.deepEqual(element.folded, before);
    assert.deepEqual(fired, []);
  });

  it("keeps an item its chevron opened, until its chevron closes it", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    chevron(element, step(2)).click();
    assert.equal(element.selection, step(0), "a chevron selects nothing");
    assert.deepEqual(openSteps(element), [0, 2]);
    element.selection = step(1);
    assert.deepEqual(openSteps(element), [1, 2]);
    chevron(element, step(2)).click();
    assert.deepEqual(openSteps(element), [1]);
  });

  it("closes the selected item on its chevron or its header, until it is selected again", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    const header = (): HTMLElement => drawn(element, step(0)).querySelector<HTMLElement>(".sheet-kind")!;
    element.selection = step(0);
    chevron(element, step(0)).click();
    assert.deepEqual(openSteps(element), []);
    assert.equal(element.selection, step(0));
    header().click();
    assert.deepEqual(openSteps(element), [0]);
    header().click();
    assert.deepEqual(openSteps(element), []);
    element.selection = step(1);
    element.selection = step(0);
    assert.deepEqual(openSteps(element), [0]);
  });

  it("goes through the list with the arrows, opening each", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    press(element, "ArrowDown");
    assert.equal(element.selection, step(1));
    assert.deepEqual(openSteps(element), [1]);
    press(element, "ArrowDown");
    press(element, "ArrowUp");
    assert.equal(element.selection, step(1));
    press(element, "ArrowUp");
    press(element, "ArrowUp");
    assert.ok(!element.selection!.startsWith(step(0)), "past the first, it leaves the list");
  });
});
