import { document } from "./dom.js";

import assert from "node:assert/strict";
import { after, describe, it, type TestContext } from "node:test";

import type { SourceNode, SourceTree } from "@nx-lang/language-protocol";

import { fixture, nxHost, type Fixture } from "./fixtures.js";
import type { NxViewerElement } from "../src/index.js";

const { NxViewerElement: ViewerClass } = await import("../src/index.js");

const window = document.defaultView!;
const created: NxViewerElement[] = [];

after(async () => {
  for (const element of created) {
    element.remove();
  }
  (await nxHost()).dispose();
});

/** The element showing `fixture` in `parent`, everything unfolded, with an icon for every element. */
function show({ tree, text }: { tree: SourceTree; text: string }, parent: Node = document.body): NxViewerElement {
  const element = document.createElement("nx-viewer");
  parent.appendChild(element);
  element.folded = [];
  element.icons = () => document.createElementNS("http://www.w3.org/2000/svg", "svg");
  element.text = text;
  element.tree = tree;
  // Every row's inspector open, so every property reads.
  element.detailsState = { pinned: tree.nodes.filter((node) => node.role === "element").map((node) => node.key) };
  created.push(element);
  return element;
}

function root(element: NxViewerElement): ShadowRoot {
  return element.shadowRoot!;
}

/** The key of the first node of `fixture`'s `root` that `test` picks. */
function keyIn(fixture: Fixture, test: (node: SourceNode) => boolean): string {
  const node = fixture.tree.nodes.find((candidate) => candidate.key.startsWith("root.") && test(candidate));
  assert.ok(node, "the fixture has the node the test looks for");
  return node.key;
}

/** The node drawn with `key`. */
function drawn(element: NxViewerElement, key: string): HTMLElement {
  const found = [...root(element).querySelectorAll<HTMLElement>("[data-key]")].find((node) => node.dataset["key"] === key);
  assert.ok(found, `the node ${key} is drawn`);
  return found;
}

/** What marks the card of `key`, as the reading draws them. */
function marksOf(element: NxViewerElement, key: string): HTMLElement[] {
  return [...root(element).querySelectorAll<HTMLElement>("[data-hover]")].filter((node) => node.dataset["hover"] === key);
}

function card(element: NxViewerElement): HTMLElement {
  return root(element).querySelector<HTMLElement>(".card")!;
}

function body(element: NxViewerElement): HTMLElement {
  return root(element).querySelector<HTMLElement>(".body")!;
}

/** Moves the pointer onto `target`. */
let pointerX = 0;

/**
 * Moves the pointer onto `target`, as a browser does: over it, then a move on it, at `clientX`, or a
 * little past where it last was.
 */
function pointAt(target: Element, clientX = (pointerX += 1)): void {
  pointerX = clientX;
  target.dispatchEvent(new window.MouseEvent("pointerover", { bubbles: true, composed: true, clientX }));
  target.dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true, composed: true, clientX }));
}

function press(target: Element, key: string): void {
  target.dispatchEvent(new window.KeyboardEvent("keydown", { key, bubbles: true, composed: true }));
}

/**
 * Lays the reading out as jsdom does not, for the test `t`: the element and its frame fill 400 by
 * 300 pixels, the card is 200 by 60, and each node is a line 18 pixels high at `place(node)`.
 */
function layOut(
  t: TestContext,
  element: NxViewerElement,
  place: (node: HTMLElement) => { top: number; left: number; width?: number }
): void {
  const prototype = window.HTMLElement.prototype;
  const { getBoundingClientRect } = prototype;
  const rect = (left: number, top: number, width: number, height: number): DOMRect =>
    ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) }) as DOMRect;
  prototype.getBoundingClientRect = function (this: HTMLElement) {
    if (this === element || this.classList.contains("frame")) {
      return rect(0, 0, 400, 300);
    }
    if (this.classList.contains("card")) {
      return rect(0, 0, 200, 60);
    }
    const { top, left, width } = place(this);
    return rect(left, top, width ?? 80, 18);
  };
  t.after(() => {
    prototype.getBoundingClientRect = getBoundingClientRect;
  });
}

/**
 * Lays the reading out for the test `t` so a line or a group's header of more than `columns`
 * characters takes two lines, and each element gives each property a row.
 */
function narrow(t: TestContext, columns: number): void {
  const prototype = window.HTMLElement.prototype;
  const { getClientRects } = prototype;
  Object.defineProperty(prototype, "clientWidth", { configurable: true, get: () => columns * 8 });
  prototype.getClientRects = function (this: HTMLElement) {
    const height = (this.textContent ?? "").replace(/\s+/g, " ").length > columns ? 36 : 18;
    return [{ top: 0, bottom: height, left: 0, right: 100, width: 100, height, x: 0, y: 0, toJSON: () => ({}) }] as unknown as DOMRectList;
  };
  t.after(() => {
    prototype.getClientRects = getClientRects;
    delete (prototype as { clientWidth?: number }).clientWidth;
  });
}

const firstShape = (node: SourceNode): boolean => node.role === "element" && node.name === "Shape";

function signatureOf(element: NxViewerElement): string | undefined {
  return card(element).hidden ? undefined : (card(element).querySelector(":is(.card-signature, .card-title)")?.textContent ?? undefined);
}

describe("hover targets", () => {
  it("are an element's icon, a property's name, an id, and a value", async () => {
    const hover = await fixture("hover");
    const element = show(hover);
    const shape = keyIn(hover, firstShape);
    const line = drawn(element, shape);
    assert.deepEqual(
      marksOf(element, shape).map((mark) => mark.className),
      ["element-icon", "inspector-doc"],
      "the element's icon and its doc's line: its name, rested on to drag or select it, opens nothing"
    );
    assert.equal(line.querySelector(".element-icon")!.hasAttribute("title"), false, "the card names it, not a tooltip");
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    assert.deepEqual(
      marksOf(element, type).map((mark) => mark.className),
      ["field-lead lead-caption sheet-name"],
      "its field's lead"
    );
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    assert.deepEqual(marksOf(element, circle).map((mark) => mark.dataset["key"]), [circle], "a case marks itself");
    for (const value of [
      keyIn(hover, (node) => node.role === "case" && node.name === "Rectangle"),
      keyIn(hover, (node) => node.role === "member"),
      keyIn(hover, (node) => node.role === "call"),
      keyIn(hover, (node) => node.role === "reference" && node.name === "size"),
    ]) {
      assert.equal(drawn(element, value).dataset["hover"], value, `${value} is a value with a card`);
    }
    const union = keyIn(hover, (node) => node.role === "reference" && node.name === "ShapeType");
    assert.equal(drawn(element, union).dataset["hover"], undefined, "a qualified case's union is the case's");
    // A task's title reads without its name on its row, and opens no card there; its field's lead
    // does. Its id, with a title to name the task, reads only in its inspector.
    const id = keyIn(hover, (node) => node.role === "attribute" && node.name === "id");
    const title = keyIn(hover, (node) => node.role === "attribute" && node.name === "title");
    assert.deepEqual(marksOf(element, id).map((mark) => mark.textContent), ["ID"]);
    assert.deepEqual(marksOf(element, title).map((mark) => mark.textContent), ["Title"]);
    // Nothing else is marked: a literal, a comment, or a unit's room.
    const hi = keyIn(hover, (node) => node.role === "literal" && node.value === '"hi"');
    const note = keyIn(hover, (node) => node.role === "comment");
    assert.equal(drawn(element, hi).closest("[data-hover]"), null);
    assert.equal(drawn(element, note).closest("[data-hover]"), null);
    assert.equal(root(element).querySelectorAll(":is(.line-element, .sheet, .sheet-row, .sheet-head)[data-hover]").length, 0);
  });

  it("are a row's icon and its fields' leads", async () => {
    const wrapped = await fixture("wrappedAttributes");
    const element = show(wrapped);
    const row = root(element).querySelector<HTMLElement>(".row-element")!;
    assert.equal(row.querySelector(":scope > .row-head > .element-icon")!.getAttribute("data-hover"), row.dataset["key"]);
    assert.equal(row.querySelector(":scope > .row-head > .sheet-kind")!.getAttribute("data-hover"), null);
    const fields = [...row.querySelectorAll<HTMLElement>(":scope > .inspector .prop-field[data-key]")];
    assert.ok(fields.length > 0);
    for (const field of fields) {
      assert.equal(field.querySelector(".field-lead")!.getAttribute("data-hover"), field.dataset["key"]);
    }
  });
});

describe("hover cards", () => {
  it("opens an element's declaration once the pointer rests on its name, and moves nothing", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const shape = keyIn(hover, firstShape);
    const name = drawn(element, shape).querySelector(".element-icon")!;
    layOut(t, element, (node) => (node === name ? { top: 100, left: 50 } : { top: 0, left: 0 }));
    const folded = element.folded;
    pointAt(name);
    t.mock.timers.tick(999);
    assert.equal(card(element).hidden, true, "not yet: the pointer may be passing");
    t.mock.timers.tick(1);
    assert.equal(card(element).hidden, false);
    assert.equal(card(element).querySelector(".card-title")!.textContent, "component Shape extends Node", "titled by its name");
    assert.equal(card(element).querySelector(".card-kind")!.textContent, "component", "after its kind's chip");
    assert.equal(card(element).querySelector(".card-detail")!.textContent, "extends Node", "its base, quietly");
    assert.equal(card(element).querySelector(".card-doc")!.textContent, "A filled shape.");
    assert.equal(card(element).style.top, "122px", "below what it describes");
    assert.equal(card(element).style.left, "138px", "starting just past its right end, clear of the labels below");
    assert.equal(element.selection, undefined, "the selection is as it was");
    assert.deepEqual(element.folded, folded, "and so are the folds");
    assert.ok(!body(element).contains(card(element)), "the card is outside what scrolls the reading");
  });

  it("opens above what it describes where there is no room below, inside the element's box", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const name = drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!;
    layOut(t, element, (node) => (node === name ? { top: 260, left: 350 } : { top: 0, left: 0 }));
    pointAt(name);
    t.mock.timers.tick(1000);
    assert.equal(card(element).style.top, "196px");
    assert.equal(card(element).style.left, "200px", "kept from running past the element's right edge");
  });

  it("starts just past the pointer when what it describes is wide, such as a doc line", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const doc = drawn(element, keyIn(hover, firstShape)).querySelector(".inspector-doc")!;
    layOut(t, element, (node) => (node === doc ? { top: 100, left: 20, width: 300 } : { top: 0, left: 0 }));
    pointAt(doc, 60);
    t.mock.timers.tick(1000);
    assert.equal(card(element).hidden, false);
    assert.equal(card(element).style.left, "72px", "past the pointer, not past the line's far end");
  });

  it("stays while the pointer moves onto it, and closes once the pointer has left both", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    pointAt(marksOf(element, type)[0]!);
    t.mock.timers.tick(1000);
    assert.equal(card(element).querySelector(".card-signature")!.textContent, "(property) Type: ShapeType = Rectangle");
    body(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    t.mock.timers.tick(200);
    card(element).dispatchEvent(new window.MouseEvent("pointerenter"));
    t.mock.timers.tick(1000);
    assert.equal(card(element).hidden, false, "on the card, it stays");
    card(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    t.mock.timers.tick(299);
    assert.equal(card(element).hidden, false, "a moment's grace");
    t.mock.timers.tick(1);
    assert.equal(card(element).hidden, true, "then it closes");
  });

  it("opens nothing over a literal, a comment or a unit's room", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const hi = drawn(element, keyIn(hover, (node) => node.role === "literal" && node.value === '"hi"'));
    const note = drawn(element, keyIn(hover, (node) => node.role === "comment"));
    const room = drawn(element, keyIn(hover, firstShape)).querySelector(".row-head")!;
    for (const target of [hi, note, room]) {
      pointAt(target);
      t.mock.timers.tick(1000);
      assert.equal(card(element).hidden, true, `nothing over ${target.textContent}`);
    }
  });

  it("closes on Escape, on a scroll and on a new text", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    let x = 0;
    const open = (): void => {
      pointAt(document.body);
      body(element).dispatchEvent(new window.MouseEvent("pointerleave"));
      pointAt(drawn(element, circle));
      // The pointer moves on, so a scroll before no longer keeps cards quiet.
      drawn(element, circle).dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true, composed: true, clientX: ++x }));
      t.mock.timers.tick(1000);
      assert.equal(card(element).hidden, false);
    };
    open();
    assert.equal(card(element).querySelector(".card-signature")!.textContent, "(case) ShapeType.Circle");
    press(body(element), "Escape");
    assert.equal(card(element).hidden, true, "Escape");
    open();
    document.dispatchEvent(new window.Event("scroll"));
    assert.equal(card(element).hidden, true, "a scroll");
    open();
    element.text = `${hover.text}\n`;
    assert.equal(card(element).hidden, true, "a new text");
  });

  it("shows the selected unit's card on i and says it, and Escape closes it, the selection kept", async (t) => {
    narrow(t, 10);
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    element.selection = type;
    assert.ok(drawn(element, type).classList.contains("sheet-row"), "the property has a row");
    press(body(element), "i");
    assert.equal(card(element).hidden, false);
    assert.equal(card(element).querySelector(".card-signature")!.textContent, "(property) Type: ShapeType = Rectangle");
    assert.equal(
      root(element).querySelector('[role="status"]')!.textContent,
      "(property) Type: ShapeType = Rectangle. What the shape draws."
    );
    press(body(element), "Escape");
    assert.equal(card(element).hidden, true);
    assert.equal(element.selection, type, "the row is still selected");
  });

  it("renders a doc with the host's markdown, set before the element is defined too", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const markdown = (doc: string): Node => {
      const bold = document.createElement("b");
      bold.textContent = doc.toUpperCase();
      return bold;
    };
    const tag = "nx-viewer-hover-late";
    const element = document.createElement(tag) as NxViewerElement;
    document.body.append(element);
    Object.assign(element, { folded: [], text: hover.text, tree: hover.tree, markdown });
    customElements.define(tag, class extends ViewerClass {});
    created.push(element);
    assert.equal(element.markdown, markdown);
    // With no icons, the row's card is its name's.
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".row-head > [data-hover]")!);
    t.mock.timers.tick(1000);
    assert.equal(card(element).querySelector(".card-doc > b")!.textContent, "A FILLED SHAPE.");
  });

  it("shows a doc's markup as text and makes no link that runs script", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const tree: SourceTree = structuredClone(hover.tree);
    const shape = tree.declarations.find((declaration) => declaration.name === "Shape")!;
    shape.doc = 'Draws <img src=x onerror="alert(1)"> and [runs](javascript:alert(1)).';
    const element = show({ tree, text: hover.text });
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!);
    t.mock.timers.tick(1000);
    const doc = card(element).querySelector(".card-doc")!;
    assert.equal(doc.querySelector("img, a"), null);
    assert.equal(doc.textContent, 'Draws <img src=x onerror="alert(1)"> and runs.');
  });

  it("opens the next target's card once the pointer rests there, after the first", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    pointAt(marksOf(element, type)[0]!);
    t.mock.timers.tick(1000);
    pointAt(drawn(element, circle));
    t.mock.timers.tick(100);
    assert.equal(signatureOf(element), "(case) ShapeType.Circle", "the next opens at once while the cards are warm");
    // From the card onto another target, and across a gap, the same.
    card(element).dispatchEvent(new window.MouseEvent("pointerenter"));
    card(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".row-head")!);
    pointAt(marksOf(element, type)[0]!);
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), "(property) Type: ShapeType = Rectangle");
  });

  it("waits a second for the first card, and opens none after a press until the pointer moves on", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    const lead = marksOf(element, type)[0]!;
    pointAt(lead);
    t.mock.timers.tick(999);
    assert.equal(signatureOf(element), undefined, "not yet: the pointer may be passing");
    lead.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), undefined, "a press means the reader is doing something");
    pointAt(drawn(element, circle));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), "(case) ShapeType.Circle", "once the pointer moves on, cards open again");
    drawn(element, circle).dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    assert.equal(signatureOf(element), undefined, "a press closes the card");
    lead.dispatchEvent(new window.MouseEvent("pointerover", { bubbles: true, composed: true, buttons: 1 }));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), undefined, "nor does one open under a held button, as in a drag");
  });

  it("opens none for what a wheel scrolls under a still pointer, until the pointer moves", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    const lead = marksOf(element, type)[0]!;
    pointAt(lead, 10);
    body(element).dispatchEvent(new window.WheelEvent("wheel", { bubbles: true, composed: true }));
    // The reading scrolls Circle under the pointer, which has not moved.
    pointAt(drawn(element, circle), 10);
    t.mock.timers.tick(2000);
    assert.equal(signatureOf(element), undefined, "what scrolls under a still pointer opens nothing");
    drawn(element, circle).dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true, composed: true, clientX: 10 }));
    t.mock.timers.tick(2000);
    assert.equal(signatureOf(element), undefined, "nor does a move event that goes nowhere");
    drawn(element, circle).dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true, composed: true, clientX: 12 }));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), "(case) ShapeType.Circle", "once the pointer moves, cards open again");
  });

  it("opens none for what scrolls under a still pointer however the reading scrolled", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    const circle = keyIn(hover, (node) => node.role === "case" && node.name === "Circle");
    pointAt(marksOf(element, type)[0]!, 40);
    t.mock.timers.tick(1000);
    pointAt(document.body, 50);
    body(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    pointAt(marksOf(element, type)[0]!, 60);
    // Keyboard paging, or a selection brought into view, moves Circle under the pointer: no wheel,
    // no scroll the viewer heard, just the browser saying the pointer is over it now.
    drawn(element, circle).dispatchEvent(new window.MouseEvent("pointerover", { bubbles: true, composed: true, clientX: 60 }));
    t.mock.timers.tick(2000);
    assert.notEqual(signatureOf(element), "(case) ShapeType.Circle", "what came under a still pointer opens nothing");
    drawn(element, circle).dispatchEvent(new window.MouseEvent("pointermove", { bubbles: true, composed: true, clientX: 61 }));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), "(case) ShapeType.Circle", "once the pointer moves, it does");
  });

  it("closes on a new tree", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!);
    t.mock.timers.tick(1000);
    assert.notEqual(signatureOf(element), undefined);
    element.tree = structuredClone(hover.tree);
    assert.equal(card(element).hidden, true);
  });

  it("closes when what scrolls the reading scrolls, inside a host's shadow root too", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const host = document.createElement("div");
    document.body.append(host);
    t.after(() => host.remove());
    const scroller = document.createElement("div");
    scroller.style.overflowY = "auto";
    host.attachShadow({ mode: "open" }).append(scroller);
    const element = show(hover, scroller);
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!);
    t.mock.timers.tick(1000);
    assert.equal(card(element).hidden, false);
    scroller.dispatchEvent(new window.Event("scroll"));
    assert.equal(card(element).hidden, true, "a scroll the document does not hear of");
  });

  it("keeps a card asked for from the keyboard while the pointer crosses it, until the selection moves", async (t) => {
    narrow(t, 10);
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    const type = keyIn(hover, (node) => node.role === "attribute" && node.name === "Type");
    element.selection = type;
    press(body(element), "i");
    card(element).dispatchEvent(new window.MouseEvent("pointerenter"));
    card(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    body(element).dispatchEvent(new window.MouseEvent("pointerleave"));
    t.mock.timers.tick(1000);
    assert.equal(signatureOf(element), "(property) Type: ShapeType = Rectangle", "the pointer does not close it");
    press(body(element), "ArrowDown");
    assert.equal(card(element).hidden, true, "a new selection does");
  });

  it("says there is nothing on i where the tree says nothing, closing any other card", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    const element = show(hover);
    pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!);
    t.mock.timers.tick(1000);
    assert.equal(card(element).hidden, false);
    element.selection = keyIn(hover, (node) => node.role === "literal" && node.value === '"hi"');
    press(body(element), "i");
    assert.equal(card(element).hidden, true);
    assert.equal(root(element).querySelector('[role="status"]')!.textContent, "No information");
  });

  it("falls back to the built-in Markdown when the host's throws or gives no node", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const hover = await fixture("hover");
    for (const markdown of [
      (): Node => {
        throw new Error("no renderer");
      },
      (): Node => "A string" as unknown as Node,
    ]) {
      const element = show(hover);
      element.markdown = markdown;
      pointAt(drawn(element, keyIn(hover, firstShape)).querySelector(".element-icon")!);
      t.mock.timers.tick(1000);
      assert.equal(card(element).querySelector(".card-doc > p")!.textContent, "A filled shape.");
    }
  });
});

describe("the room between two rows", () => {
  it("belongs to the nearer one, for the highlight and for a click, and past it to what holds them", async () => {
    const editing = await fixture("editing");
    const element = show(editing);
    const holder = drawn(element, "latte.value").querySelector<HTMLElement>(".inspector-fields")!;
    const [above, below] = [...holder.querySelectorAll<HTMLElement>(":scope > .prop-field[data-key]")] as [HTMLElement, HTMLElement];
    // jsdom has no hit test: the first row ends at 100, the second starts at 104, and beside them is their holder.
    Object.defineProperty(root(element), "elementFromPoint", {
      configurable: true,
      value: (x: number, y: number): Element => (x > 200 || (y > 100 && y < 104) ? holder : y <= 100 ? above : below)
    });
    const hovered = (): (string | undefined)[] => [...root(element).querySelectorAll<HTMLElement>(".source .hovered")].map((unit) => unit.dataset["key"]);
    const send = (type: string, clientX: number, clientY: number): void => {
      holder.dispatchEvent(new window.MouseEvent(type, { bubbles: true, composed: true, clientX, clientY }));
    };
    send("pointerover", 50, 101);
    assert.deepEqual(hovered(), [above.dataset["key"]]);
    send("pointermove", 50, 103);
    assert.deepEqual(hovered(), [below.dataset["key"]], "it moves on within the room");
    send("click", 50, 103);
    assert.equal(element.selection, below.dataset["key"]);
    send("click", 50, 101);
    assert.equal(element.selection, above.dataset["key"]);
    send("pointermove", 300, 101);
    assert.deepEqual(hovered(), ["latte.value"], "beside the rows is their element's");
    send("click", 300, 101);
    assert.equal(element.selection, "latte.value");
  });
});
