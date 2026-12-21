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
          "let computed = <Box x=<Size a={count + 1} /> />",
          "let longer = <Box x=<Size a={count + count + count + count} /> />",
          "let count = 3",
          ""
        ].join("\n")
      )
    );
    assert.deepEqual(
      ["four", "five", "fits", "long", "computed", "longer"].map((name) => isOpen(element, `${name}.value.x.value`)),
      [false, true, false, true, false, true]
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
    const types = "// Kinds.\ntype Task = {\n  title:string\n}\ntype Size = small | large\n";
    assert.deepEqual(show(await read(`${types}}\n`)).folded, [], "nor what does not parse yet");
    const element = show(await read(types));
    assert.deepEqual(element.folded, []);
    assert.equal(element.shadowRoot!.querySelector(".fold-run.folded, .fold-declaration.folded"), null);
  });

  it("starts an element a newer tree adds as its kind does, and says so", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE.slice(0, 2))));
    chevron(element, step(0)).click();
    chevron(element, step(1)).click();
    const fired = folds(element);
    const next = await read(survey(...THREE));
    element.text = next.text;
    element.tree = next.tree;
    assert.deepEqual(openSteps(element), [0, 1], "what was open stays open");
    assert.ok(fired.at(-1)!.includes(step(2)));
  });

  it("does so for a host that clears the tree and hands the folds back for each update", async (t) => {
    narrow(t, 60);
    const update = (next: Fixture): void => {
      element.tree = undefined;
      element.text = next.text;
      element.folded = folded;
      element.tree = next.tree;
    };
    let folded: readonly string[] | undefined;
    const element = show(await read(survey(...THREE)));
    element.addEventListener(NX_FOLD_EVENT, (event) => (folded = (event as CustomEvent<NxFoldDetail>).detail.folded));
    element.selection = step(0);
    chevron(element, step(0)).click();
    update(await read(survey(...THREE).replace("One", "First")));
    assert.deepEqual(openSteps(element), [], "the selected item stays closed through an edit");
    chevron(element, step(1)).click();
    update(await read(survey(...THREE, THREE[0]!.replace("One", "Four"))));
    assert.deepEqual(openSteps(element), [1], "the added item starts closed");
    assert.ok(folded!.includes(step(3)));
  });

  it("folds exactly what the host sets before the first tree", async (t) => {
    narrow(t, 60);
    const { tree, text } = await read(survey(...THREE));
    const element = document.createElement("nx-viewer") as NxViewerElement;
    const fired = folds(element);
    element.text = text;
    element.folded = [];
    element.tree = tree;
    document.body.append(element);
    created.push(element);
    assert.deepEqual(openSteps(element), [0, 1, 2]);
    assert.deepEqual(element.folded, []);
    assert.deepEqual(fired, []);
  });

  it("starts a row nothing holds closed only where its line reads all it sets", async () => {
    const element = show(
      await read(
        [
          'import "@nx/visualizer"',
          "type Card = { title:string content body?:string }",
          "visualizer Card = <ElementVisualizer title=title />",
          'let short = <Card title="Hi" />',
          'let held = <Card title="Hi">Body text</Card>',
          ""
        ].join("\n")
      )
    );
    assert.equal(drawn(element, "short.value").querySelector(":scope > .inspector"), null);
    assert.ok(drawn(element, "held.value").querySelector(":scope > .inspector"), "its title takes the line its text would");
  });

  it("collapses what closed inspectors hold as it starts", async () => {
    const source = [
      "type Size = { a:int }",
      "type Wide = { a:int b:int c:int d:int e:int }",
      "type Card = { title:string size:Size wide:Wide }",
      "type Panel = { content children:Card* }",
      "let panel = <Panel>",
      '  <Card title="A" size=<Size a=1 /> wide=<Wide a=1 b=2 c=3 d=4 e=5 /> />',
      "</Panel>",
      ""
    ].join("\n");
    const element = show(await read(source));
    element.collapseAll();
    element.selection = "panel.value.children[0]";
    assert.equal(isOpen(element, "panel.value.children[0].size.value"), false);
    assert.equal(isOpen(element, "panel.value.children[0].wide.value"), false);
  });

  it("keeps an entry that cannot be taken when everything is expanded", async () => {
    const element = show(await read(["type Size = { a:int }", "type Box = { x:Size }", "let box = <Box x=<Size a=1 /> />", ""].join("\n")));
    chevron(element, "box.value.x.value").click();
    drawn(element, "box.value.x.value.a.value").click();
    const field = element.shadowRoot!.querySelector<HTMLElement>(".field")!;
    field.textContent = "abc";
    element.expandAll();
    assert.equal(element.shadowRoot!.querySelector(".field"), field);
    assert.equal(isOpen(element, "box.value.x.value"), true);
  });

  it("opens a folded row to a property selected in it", async () => {
    const element = show(await read(survey(...THREE)));
    chevron(element, "page.value").click();
    element.selection = "page.value.look";
    assert.equal(element.selection, "page.value.look");
    assert.equal(isOpen(element, "page.value"), true);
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

  it("stops at an item of another kind on the way through a list", async (t) => {
    narrow(t, 60);
    const source = survey(THREE[0]!, '<Note id="n" text="A line of text" />', THREE[1]!)
      .replace("type Flow", "type Note extends Step = { text:string }\ntype Flow")
      .replace("let page", "visualizer Note = <ElementVisualizer collapsed=false />\nlet page");
    const element = show(await read(source));
    element.selection = step(0);
    press(element, "ArrowDown");
    assert.equal(element.selection, step(1));
    press(element, "ArrowDown");
    assert.equal(element.selection, step(2));
    press(element, "ArrowUp");
    press(element, "ArrowUp");
    assert.equal(element.selection, step(0));
  });

  it("keeps the selected item closed as another's chevron opens that one", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    chevron(element, step(0)).click();
    chevron(element, step(1)).click();
    assert.deepEqual(openSteps(element), [1]);
  });

  it("closes the selected item on its chevron without a fold to report", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    const fired = folds(element);
    element.selection = step(0);
    chevron(element, step(0)).click();
    assert.deepEqual(openSteps(element), []);
    assert.deepEqual(fired, []);
  });

  it("opens to a host's selection under a fold without answering it", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    chevron(element, "page.value.flow.value").click();
    const selected: string[] = [];
    element.addEventListener("nx-select", (event) => selected.push((event as CustomEvent<{ key: string }>).detail.key));
    element.selection = step(1);
    assert.equal(element.selection, step(1));
    assert.deepEqual(openSteps(element), [1]);
    assert.deepEqual(selected, []);
  });

  it("closes the item the selection leaves as another value opens for editing", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    drawn(element, "page.value.flow.value.name.value").click();
    assert.ok(element.shadowRoot!.querySelector(".field"), "the value edits");
    assert.deepEqual(openSteps(element), []);
  });

  it("opens an element value of a collapsed kind by its header", async () => {
    const source = survey().replace("type Page = {", "type Page = { first:Question").replace("<Page ", `<Page first=${THREE[0]!} `);
    const element = show(await read(source));
    const head = (): HTMLElement => drawn(element, "page.value.first.value");
    assert.equal(isOpen(element, "page.value.first.value"), false);
    head().click();
    assert.equal(element.selection, "page.value.first.value");
    assert.equal(isOpen(element, "page.value.first.value"), true);
    head().click();
    assert.equal(isOpen(element, "page.value.first.value"), false);
    head().click();
    assert.equal(isOpen(element, "page.value.first.value"), true);
    press(element, "ArrowLeft");
    assert.equal(isOpen(element, "page.value.first.value"), false);
    press(element, "ArrowRight");
    assert.equal(isOpen(element, "page.value.first.value"), true);
  });

  it("folds what a row of a collapsed kind holds until the selection is in it", async () => {
    const source = [
      'import "@nx/visualizer"',
      "type Option = { text:string }",
      "type Question = { title:string content options:Option* }",
      "visualizer Question = <ElementVisualizer title=title collapsed=true />",
      "let question = <Question title=\"One\">",
      '  <Option text="A" />',
      "</Question>",
      ""
    ].join("\n");
    const element = show(await read(source));
    assert.equal(isOpen(element, "question.value"), false);
    element.selection = "question.value";
    assert.equal(isOpen(element, "question.value"), true);
    element.selection = "question.value.options[0]";
    assert.equal(isOpen(element, "question.value"), true);
    element.selection = "Option";
    assert.equal(isOpen(element, "question.value"), false);
  });

  it("opens the selected item the reader closed as something in it is selected", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    chevron(element, step(0)).click();
    assert.deepEqual(openSteps(element), []);
    element.selection = `${step(0)}.notes`;
    assert.deepEqual(openSteps(element), [0]);
    assert.ok(drawn(element, `${step(0)}.notes`));
  });

  it("opens and closes what a pinned row of a collapsed kind holds as the selection comes and goes", async () => {
    const source = [
      'import "@nx/visualizer"',
      "type Option = { text:string }",
      "type Question = { title:string content options:Option* }",
      "visualizer Question = <ElementVisualizer title=title collapsed=true />",
      "let show = true",
      'let question = <Question title="One">',
      '  if show { <Option text="A" /> }',
      "</Question>",
      ""
    ].join("\n");
    const element = show(await read(source));
    const held = (): boolean => element.shadowRoot!.querySelector('[data-key="question.value.options[0]"]') !== null;
    element.detailsState = { pinned: ["question.value"] };
    assert.equal(held(), false);
    element.selection = "question.value";
    assert.equal(held(), true, "opens as it is selected");
    element.selection = "Option";
    assert.equal(held(), false, "closes as the selection leaves");
    element.selection = "question.value";
    chevron(element, "question.value").click();
    assert.equal(held(), false, "its chevron closes it");
    element.selection = "question.value.options[0]";
    assert.equal(held(), true, "opens as something in it is selected");
  });

  it("keeps an item closed by hand while the selection is in it, and forgets that once it leaves", async () => {
    const source = [
      'import "@nx/visualizer"',
      "type Option = { text:string }",
      "type Question = { title:string score:int content options:Option* }",
      "visualizer Question = <ElementVisualizer title=title collapsed=true />",
      "type Page = { title:string count:int content questions:Question* }",
      "let page = <Page title=\"P\" count=3>",
      '  <Question title="One" score=10>',
      '    <Option text="A" />',
      "  </Question>",
      "</Page>",
      ""
    ].join("\n");
    const question = "page.value.questions[0]";
    const element = show(await read(source));
    const held = (): boolean => element.shadowRoot!.querySelector(`[data-key="${question}.options[0]"]`) !== null;
    element.detailsState = { pinned: [question] };
    element.selection = question;
    assert.equal(held(), true);
    chevron(element, question).click();
    element.selection = `${question}.score`;
    assert.equal(held(), false, "a property already shown opens nothing");
    drawn(element, "page.value.count.value").click();
    assert.equal(element.selection, "page.value.count");
    press(element, "Escape");
    drawn(element, `${question}.score.value`).click();
    assert.equal(element.selection, `${question}.score`);
    assert.equal(held(), true, "coming back by editing a value opens it again");
  });

  it("opens the item that takes a deleted one's place, though the deleted one was closed by hand", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.selection = step(0);
    chevron(element, step(0)).click();
    press(element, "Delete");
    const next = await read(survey(...THREE.slice(1), question("d", "Four")));
    element.tree = undefined;
    element.text = next.text;
    element.tree = next.tree;
    assert.equal(element.selection, step(0));
    assert.deepEqual(openSteps(element), [0]);
  });

  it("opens a value of a collapsed kind by its title only while the selection is in it", async (t) => {
    narrow(t, 60);
    const source = [
      'import "@nx/visualizer"',
      "type Question = { title:string notes:string }",
      "visualizer Question = <ElementVisualizer title=title collapsed=true />",
      "type Page = { first:Question other:string }",
      `let page = <Page first=<Question title="One" notes="${"Long note ".repeat(12)}" /> other="hi" />`,
      ""
    ].join("\n");
    const element = show(await read(source));
    const fired = folds(element);
    drawn(element, "page.value.first.value").querySelector<HTMLElement>(".row-title")!.click();
    assert.equal(element.selection, "page.value.first.value.title");
    assert.equal(isOpen(element, "page.value.first.value"), true);
    press(element, "Escape");
    element.selection = "page.value.other";
    assert.equal(isOpen(element, "page.value.first.value"), false);
    assert.deepEqual(fired, []);
  });

  it("folds nothing while no tree is shown", async (t) => {
    narrow(t, 60);
    const element = show(await read(survey(...THREE)));
    element.tree = undefined;
    const before = element.folded;
    const fired = folds(element);
    element.collapseAll();
    element.expandAll();
    assert.deepEqual(fired, []);
    assert.deepEqual(element.folded, before);
  });
});
