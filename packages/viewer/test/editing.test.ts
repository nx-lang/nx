import { document } from "./dom.js";

import assert from "node:assert/strict";
import { after, afterEach, describe, it, type TestContext } from "node:test";

import { fixture, nxHost, treeOf, type Fixture } from "./fixtures.js";
import { editOf, editTargets, exactlyInUnit, isRemovable, unwrittenProperties } from "../src/edit.js";
import { cardOf } from "../src/card.js";
import { offsetAtPoint, rangeProblem, sameValue } from "../src/editors.js";
import { indexTree } from "../src/tree.js";
import type { NxEditDetail, NxOpenDetail, NxViewerElement } from "../src/index.js";

const { NX_DRAFT_EVENT, NX_EDIT_EVENT, NX_OPEN_EVENT } = await import("../src/index.js");

const window = document.defaultView!;
const created: NxViewerElement[] = [];

// Each test's elements leave the page with it, so none still listening to the document, as one
// keeping an invalid entry does, takes a later test's presses.
afterEach(() => {
  for (const element of created.splice(0)) {
    element.remove();
  }
});

after(async () => (await nxHost()).dispose());

/** The element showing `fixture`, everything unfolded, editable unless `editable` says otherwise. */
function show({ tree, text }: Fixture, editable = true): NxViewerElement {
  const element = document.createElement("nx-viewer");
  document.body.append(element);
  element.folded = [];
  element.editable = editable;
  element.text = text;
  element.tree = tree;
  // Every row's inspector open, so every property reads.
  element.detailsState = { pinned: tree.nodes.filter((node) => node.role === "element").map((node) => node.key) };
  created.push(element);
  return element;
}

/**
 * Lays the reading out as jsdom does not, for the test `t`: a line of more than `columns` characters
 * takes two lines, so its element gives each property a row.
 */
function narrow(t: TestContext, columns: number): void {
  const prototype = window.HTMLElement.prototype;
  const { getClientRects } = prototype;
  Object.defineProperty(prototype, "clientWidth", { configurable: true, get: () => columns * 8 });
  const tooLong = (element: Element): boolean => (element.textContent ?? "").replace(/\s+/g, " ").length > columns;
  prototype.getClientRects = function (this: HTMLElement) {
    const squeezed = this.parentElement?.closest(".line-element, .sheet-head");
    const long = tooLong(this) || (squeezed !== null && squeezed !== undefined && tooLong(squeezed));
    const height = long ? 36 : 18;
    return [{ top: 0, bottom: height, left: 0, right: 100, width: 100, height, x: 0, y: 0, toJSON: () => ({}) }] as unknown as DOMRectList;
  };
  t.after(() => {
    prototype.getClientRects = getClientRects;
    delete (prototype as { clientWidth?: number }).clientWidth;
  });
}

function root(element: NxViewerElement): ShadowRoot {
  return element.shadowRoot!;
}

/** The rendering of the node with `key`. */
function rendered(element: NxViewerElement, key: string): HTMLElement {
  const found = Array.from(root(element).querySelectorAll<HTMLElement>("[data-key]")).find((candidate) => candidate.dataset["key"] === key);
  assert.ok(found, `the node ${key} is rendered`);
  return found;
}

function body(element: NxViewerElement): HTMLElement {
  return root(element).querySelector<HTMLElement>(".body")!;
}

function press(target: Element, key: string, init: KeyboardEventInit = {}): void {
  target.dispatchEvent(new window.KeyboardEvent("keydown", { key, bubbles: true, composed: true, cancelable: true, ...init }));
}

/** The open field, if any. */
function field(element: NxViewerElement): HTMLElement | null {
  return root(element).querySelector<HTMLElement>(".field");
}

/**
 * Every `nx-edit` and `nx-open` the element fires, in order: the edits it commits, and apart from
 * them the live edits it fires while a value changes.
 */
function events(element: NxViewerElement): { edits: NxEditDetail[]; opens: NxOpenDetail[]; lives: NxEditDetail[] } {
  const edits: NxEditDetail[] = [];
  const opens: NxOpenDetail[] = [];
  const lives: NxEditDetail[] = [];
  element.addEventListener(NX_EDIT_EVENT, (event) => {
    const detail = (event as CustomEvent<NxEditDetail>).detail;
    (detail.live === true ? lives : edits).push(detail);
  });
  element.addEventListener(NX_OPEN_EVENT, (event) => opens.push((event as CustomEvent<NxOpenDetail>).detail));
  return { edits, opens, lives };
}

/**
 * A selection that holds ranges in a shadow root, as browsers' do and jsdom's does not, standing in
 * for the document's for the test `t`.
 */
function fakeSelection(t: TestContext): Selection {
  let ranges: Range[] = [];
  const selection = {
    get rangeCount() {
      return ranges.length;
    },
    get isCollapsed() {
      return ranges.every((range) => range.collapsed);
    },
    getRangeAt: (index: number) => ranges[index]!,
    removeAllRanges: () => {
      ranges = [];
    },
    addRange: (range: Range) => {
      ranges = [range];
    },
    selectAllChildren: (node: Node) => {
      const range = document.createRange();
      range.selectNodeContents(node);
      ranges = [range];
    }
  } as unknown as Selection;
  const { getSelection } = document;
  document.getSelection = () => selection;
  t.after(() => {
    document.getSelection = getSelection;
  });
  return selection;
}

/** A pointer event as jsdom lacks one: a mouse event with a pointer id. */
function pointer(type: string, clientX: number, init: MouseEventInit = {}): MouseEvent {
  const event = new window.MouseEvent(type, { bubbles: true, composed: true, cancelable: true, clientX, button: 0, ...init });
  Object.defineProperty(event, "pointerId", { value: 1 });
  return event;
}

describe("what the reading can edit", () => {
  it("offers the picker for an sRGB color and only shows a color in a wider space", async () => {
    const source = ['import "@nx/color" as c', "let plain = { c.srgb(1, 0, 0) }", "let p3 = { c.displayP3(1, 0, 0) }", "let lch = <c.Color.oklch l=0.7 c=0.1 h=200 />", ""].join("\n");
    const { tree, text } = await treeOf([{ uri: "nx:///colors.nx", identity: "colors.nx", source }]);
    const colors = [...editTargets(indexTree(tree, text)).values()].filter((target) => target.kind === "color");
    assert.deepEqual(colors.map((target) => target.value), ["#ff0000ff"], "only the sRGB color is a picker target");
    assert.ok(tree.nodes.some((node) => node.color?.startsWith("color(display-p3") === true), "the P3 color still has its swatch");
  });

  it("finds each editable value and its editor from the tree", async () => {
    const { tree, text } = await fixture("editing");
    const targets = editTargets(indexTree(tree, text));
    const kind = (key: string): string | undefined => targets.get(key)?.kind;
    assert.equal(kind("latte.value.name.value"), "text");
    assert.equal(targets.get("latte.value.name.value")?.value, "Latte");
    assert.equal(kind("latte.value.label.value"), "text", "a uitext string");
    assert.equal(targets.get("latte.value.label.value")?.value, 'Hot "latte"', "without its quotes and escapes");
    assert.equal(kind("latte.value.size.value"), "case");
    assert.deepEqual(
      targets.get("latte.value.size.value")?.cases?.map((option) => option.name),
      ["small", "medium", "large"],
      "the cases that hold no properties"
    );
    assert.equal(kind("latte.value.iced.value"), "boolean");
    assert.equal(kind("latte.value.shots.value"), "number", "a number typed by an alias of int");
    assert.equal(kind("latte.value.color.value"), "color", "a string its alias's visualizer formats as a color");
    assert.equal(kind("latte.value.tags.value[0]"), "text", "an item of a braced list");
    assert.equal(kind("total.value"), "number", "a parameterless let's value");
    assert.equal(kind("ratio.value"), "number");
    assert.equal(kind("note.value.text[0]"), "run", "a run of text on one line");
    assert.equal(kind("counter.value.count.value"), undefined, "an expression");
    assert.equal(kind("counter.value.count.value.right"), undefined, "an operand");
    assert.equal(kind("Drink.size.default"), undefined, "a default");
  });

  it("knows which properties may be left out", async () => {
    const { tree, text } = await fixture("editing");
    const index = indexTree(tree, text);
    const removable = (key: string) => isRemovable(index, index.byKey.get(key)!);
    assert.equal(removable("latte.value.size"), true, "a property with a default");
    assert.equal(removable("latte.value.color"), true, "an optional property");
    assert.equal(removable("latte.value.name"), false, "a required property");
  });
});

describe("a reading drawn again", () => {
  it("keeps its height while it is drawn, so what scrolls it does not move up", async () => {
    const editing = await fixture("editing");
    const element = show(editing);
    const body = root(element).querySelector<HTMLElement>(".body")!;
    // jsdom lays nothing out: the reading is 500 pixels tall, and the fitting's first measure, taken
    // on a draft that may be shorter, says what holds the reading's height then.
    let held: string | undefined;
    Object.defineProperty(body, "offsetHeight", { configurable: true, get: () => 500 });
    Object.defineProperty(body, "clientWidth", {
      configurable: true,
      get: () => {
        held = body.style.minHeight;
        return 0;
      }
    });
    // As the playground gives a tree after an edit: none, then the next.
    element.tree = undefined;
    element.tree = editing.tree;
    assert.equal(held, "500px", "the height it had holds while it is measured");
    assert.equal(body.style.minHeight, "", "and lets go once it is drawn");
    // A host that gives the next tree a task later, once it has it, keeps the height too.
    held = undefined;
    element.tree = undefined;
    await new Promise((resolve) => setTimeout(resolve, 0));
    element.tree = editing.tree;
    assert.equal(held, "500px", "the height holds across a tree given later");
    assert.equal(body.style.minHeight, "", "and lets go once it is drawn");
  });

  it("lets an empty reading's height go when no tree comes", async (t) => {
    const editing = await fixture("editing");
    const element = show(editing);
    const body = root(element).querySelector<HTMLElement>(".body")!;
    Object.defineProperty(body, "offsetHeight", { configurable: true, get: () => 500 });
    t.mock.timers.enable({ apis: ["setTimeout"] });
    element.tree = undefined;
    assert.equal(body.style.minHeight, "500px", "it holds the height a while");
    t.mock.timers.tick(1000);
    assert.equal(body.style.minHeight, "", "and lets it go when no tree has come");
  });
});

describe("where a click puts the caret", () => {
  it("falls before or after the character the point is over, on the point's line", (t) => {
    // Lays out text as jsdom does not: eight pixels a character, four characters a line.
    const prototype = window.Range.prototype as Range & { getBoundingClientRect(): DOMRect };
    const original = Object.getOwnPropertyDescriptor(prototype, "getBoundingClientRect");
    Object.defineProperty(prototype, "getBoundingClientRect", {
      configurable: true,
      value(this: Range) {
        const at = this.startOffset;
        const left = (at % 4) * 8;
        const top = Math.floor(at / 4) * 18;
        return { left, right: left + 8, top, bottom: top + 18, width: 8, height: 18, x: left, y: top } as DOMRect;
      }
    });
    t.after(() => {
      if (original === undefined) {
        delete (prototype as { getBoundingClientRect?: unknown }).getBoundingClientRect;
      } else {
        Object.defineProperty(prototype, "getBoundingClientRect", original);
      }
    });
    const span = document.createElement("span");
    span.textContent = "abcdefgh";
    document.body.append(span);
    t.after(() => span.remove());
    assert.equal(offsetAtPoint(span, 19, 9), 2, "before the third character, left of its middle");
    assert.equal(offsetAtPoint(span, 21, 9), 3, "after it, right of its middle");
    assert.equal(offsetAtPoint(span, 1, 27), 4, "the second line's start");
    assert.equal(offsetAtPoint(span, 200, 27), 8, "past the second line's end");
    assert.equal(offsetAtPoint(span, 200, 9), 4, "past the first line's end, at its end");
  });
});

describe("editing in place", () => {
  it("is off by default: nothing opens and nothing fires", async () => {
    const element = show(await fixture("editing"), false);
    const { edits, opens } = events(element);
    assert.equal(root(element).querySelector(".editable-value"), null, "no value is marked editable");
    const value = rendered(element, "latte.value.name.value");
    value.click();
    value.click();
    value.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    element.selection = "latte.value";
    press(body(element), "Enter");
    press(body(element), " ");
    press(body(element), "Delete");
    rendered(element, "counter.value.count.value").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    assert.equal(field(element), null);
    assert.deepEqual(edits, []);
    assert.deepEqual(opens, []);
  });

  it("takes editable set before the element is defined", async () => {
    const { tree, text } = await fixture("editing");
    const tag = "nx-viewer-editable-late";
    const element = document.createElement(tag) as NxViewerElement;
    document.body.append(element);
    Object.assign(element, { text, tree, editable: true });
    const { NxViewerElement: ViewerClass } = await import("../src/index.js");
    customElements.define(tag, class extends ViewerClass {});
    created.push(element);
    assert.equal(element.editable, true);
    assert.ok(root(element).querySelector(".editable-value"), "values are marked editable");
  });

  it("edits a string: Enter opens it, Enter commits, and the value reads muted until a newer tree", async (t) => {
    narrow(t, 40);
    const fixed = await fixture("editing");
    const element = show(fixed);
    const { edits } = events(element);
    element.selection = "latte.value.name";
    assert.ok(rendered(element, "latte.value.name").matches(".sheet-row"), "the name reads as a row");
    press(body(element), "Enter");
    const open = field(element);
    assert.ok(open, "a field opens");
    assert.equal(open.textContent, "Latte", "holding the value without quotes");
    assert.ok(rendered(element, "latte.value.name.value").contains(open), "in the value's own place");
    open.textContent = "Flat white";
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "latte.value.name.value", edit: { kind: "setValue", value: { kind: "string", value: "Flat white" } } }]);
    assert.equal(field(element), null, "the field closes");
    const value = rendered(element, "latte.value.name.value");
    assert.equal(value.textContent, "Flat white");
    assert.ok(value.classList.contains("pending"), "muted until the host's tree");
    element.text = fixed.text;
    assert.equal(rendered(element, "latte.value.name.value").textContent, "Flat white", "kept when the text is set again");
    // The host refuses: it sets the same tree again.
    element.tree = fixed.tree;
    assert.equal(rendered(element, "latte.value.name.value").textContent, "Latte", "the tree as it is");
    assert.equal(element.selection, "latte.value.name", "the selection is kept");
  });

  it("says when an open field holds a change, and when it no longer does", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const drafts: boolean[] = [];
    element.addEventListener(NX_DRAFT_EVENT, (event) => drafts.push((event as CustomEvent<{ changed: boolean }>).detail.changed));
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    assert.deepEqual(drafts, [], "opening changes nothing");
    const open = field(element)!;
    open.textContent = "Mocha";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    open.textContent = "Mochas";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(drafts, [true], "a change, once");
    open.textContent = "Latte";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(drafts, [true, false], "typed back to its value");
    open.textContent = "Mocha";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(open, "Enter");
    assert.deepEqual(drafts, [true, false, true, false], "committed");
  });

  it("cancels on Escape: nothing fires, the value reads as before and the unit stays selected", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.label";
    press(body(element), "F2");
    const open = field(element)!;
    assert.equal(open.textContent, 'Hot "latte"', "a string's escapes read as what they escape");
    open.textContent = "Cold";
    press(open, "Escape");
    assert.deepEqual(edits, []);
    assert.equal(field(element), null);
    assert.ok(rendered(element, "latte.value.label.value").textContent!.includes('Hot "latte"'), "as before");
    assert.equal(element.selection, "latte.value.label");
  });

  it("opens a value on a click, with a caret and its property selected, and selects on a click on its name", async (t) => {
    narrow(t, 40);
    const selection = fakeSelection(t);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    root(element).querySelector<HTMLElement>('.sheet-name[data-hover="latte.value.name"]')!.click();
    assert.equal(element.selection, "latte.value.name", "a click on the name selects the row");
    assert.equal(field(element), null, "and opens nothing");
    element.selection = undefined;
    rendered(element, "latte.value.name.value").click();
    const open = field(element);
    assert.ok(open, "a click on a value opens its field");
    assert.equal(element.selection, "latte.value.name", "and selects its property");
    const range = selection.getRangeAt(0);
    assert.ok(open.contains(range.startContainer), "the caret is in the field");
    assert.equal(range.collapsed, true, "where the click fell, with nothing selected");
    press(open, "Escape");
    assert.deepEqual(edits, []);
    // The second click of a double-click is the field's own, and opens nothing again.
    rendered(element, "latte.value.shots.value").click();
    const number = field(element)!;
    number.dispatchEvent(new window.MouseEvent("click", { bubbles: true, composed: true, detail: 2 }));
    number.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    assert.equal(field(element), number);
    assert.equal(number.textContent, "2");
  });

  it("selects a value's text on Enter, to type over it", async (t) => {
    narrow(t, 40);
    const selection = fakeSelection(t);
    const element = show(await fixture("editing"));
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    const range = selection.getRangeAt(0);
    assert.equal(range.toString(), "Latte");
  });

  it("moves to the next and previous value with Tab and Shift+Tab, committing", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    field(element)!.textContent = "Mocha";
    press(field(element)!, "Tab");
    assert.equal(edits.length, 1, "Tab commits");
    assert.equal(root(element).querySelector<HTMLElement>(".popover")!.hidden, false, "opening the next value's editor");
    assert.equal(element.selection, "latte.value.size", "and selecting its property");
    press(root(element).querySelector(".popover-filter")!, "Tab", { shiftKey: true });
    assert.ok(field(element) !== null, "Shift+Tab goes back");
    assert.equal(field(element)?.textContent, "Mocha", "to the value as the reader left it");
  });

  it("keeps an editor open across a newer tree", async (t) => {
    narrow(t, 40);
    const fixed = await fixture("editing");
    const element = show(fixed);
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    field(element)!.textContent = "Half typed";
    element.tree = fixed.tree;
    assert.equal(field(element)?.textContent, "Half typed");
  });

  it("keeps the caret of an editor open across a newer tree, and through a tree cleared first", async (t) => {
    narrow(t, 40);
    const selection = fakeSelection(t);
    const fixed = await fixture("editing");
    const element = show(fixed);
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    const open = field(element)!;
    open.textContent = "Half typed";
    const caret = document.createRange();
    caret.setStart(open.firstChild!, 4);
    caret.collapse(true);
    selection.removeAllRanges();
    selection.addRange(caret);
    // As a host does: the tree cleared, the text set, then the new tree.
    element.tree = undefined;
    element.text = fixed.text;
    element.tree = fixed.tree;
    const reopened = field(element)!;
    assert.equal(reopened.textContent, "Half typed");
    assert.equal(selection.rangeCount, 1);
    const range = selection.getRangeAt(0);
    assert.ok(reopened.contains(range.startContainer), "the caret is in the field");
    assert.equal(range.collapsed, true, "nothing is selected, so the next key does not replace the draft");
    assert.equal(range.startOffset, 4, "the caret is where the reader left it");
  });

  it("puts the caret after the draft when where it was cannot be read", async (t) => {
    narrow(t, 40);
    const selection = fakeSelection(t);
    const fixed = await fixture("editing");
    const element = show(fixed);
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    field(element)!.textContent = "Half typed";
    selection.removeAllRanges();
    // An engine that takes the shadow roots in another form throws.
    (selection as Selection & { getComposedRanges(): never }).getComposedRanges = () => {
      throw new TypeError("not a ShadowRoot");
    };
    element.tree = fixed.tree;
    const range = selection.getRangeAt(0);
    assert.ok(field(element)!.contains(range.startContainer));
    assert.equal(range.collapsed, true, "a reopened field never selects the draft");
    assert.equal(range.startOffset, "Half typed".length);
  });

  it("takes a sign only where the grammar takes one", async (t) => {
    narrow(t, 40);
    const fixed = await fixture("editingEdges");
    const targets = editTargets(indexTree(fixed.tree, fixed.text));
    assert.equal(targets.get("total.value")?.signed, true, "an unbraced let value");
    assert.equal(targets.get("box.value.depth.value")?.signed, false, "a braced value");
    assert.equal(targets.get("box.value.items.value[0]")?.signed, false, "an item of a sequence");
    const element = show(fixed);
    const { edits } = events(element);
    rendered(element, "box.value.depth.value").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    const open = field(element)!;
    assert.equal(open.textContent, "3");
    press(open, "ArrowDown", { shiftKey: true });
    assert.equal(open.textContent, "0", "the arrows stop at zero");
    open.textContent = "-1";
    press(open, "Enter");
    assert.deepEqual(edits, [], "a negative number is not committed");
    assert.ok(open.classList.contains("invalid"));
  });

  it("reads a string's quote and backslash escapes as what they escape outside code, and other escapes as written", async (t) => {
    fakeSelection(t);
    const element = show(await fixture("editingEdges"));
    assert.equal(rendered(element, "box.value.note.value").textContent, 'say "hi" \\ ok');
    assert.equal(rendered(element, "box.value.title.value").textContent, "a\\nb");
    const { edits } = events(element);
    // A string drawn as code, between its own quotes, as an item of a sequence is, keeps its escapes:
    // a bare quote there would look like the string's end.
    const item = root(element).querySelector<HTMLElement>('[data-key^="said."][data-role="literal"]')!;
    assert.equal(item.textContent, '"say \\"hi\\""');
    item.click();
    const open = field(element)!;
    assert.equal(open.textContent, 'say "hi"', "its field holds the value itself");
    assert.equal(item.textContent, '"say "hi""', "between the quotes the reading draws");
    open.textContent = 'say "yo"';
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: item.dataset["key"], edit: { kind: "setValue", value: { kind: "string", value: 'say "yo"' } } }]);
    assert.equal(item.textContent, '"say \\"yo\\""', "and shown as the reading draws it until the host's tree");
  });

  it("offers no text field for a string with an escape other than a quote or a backslash", async () => {
    const fixed = await fixture("editingEdges");
    const targets = editTargets(indexTree(fixed.tree, fixed.text));
    assert.equal(targets.get("box.value.title.value"), undefined, "\\n would be written back as n");
    assert.equal(targets.get("box.value.note.value")?.value, 'say "hi" \\ ok');
    const element = show(fixed);
    const { opens } = events(element);
    rendered(element, "box.value.title.value").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    assert.equal(field(element), null);
    assert.equal(opens.length, 1, "it opens in the source instead");
  });

  it("edits a run of text without the space that separates it from what follows", async () => {
    const element = show(await fixture("editingEdges"));
    const { edits } = events(element);
    rendered(element, "mixed.value.text[0]").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    const open = field(element)!;
    assert.equal(open.textContent, "Hello");
    open.textContent = "Hi";
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "mixed.value.text[0]", edit: { kind: "setText", text: "Hi" } }]);
  });

  it("picks a case from a popover of the union's cases", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.size";
    press(body(element), "Enter");
    const popover = root(element).querySelector<HTMLElement>(".popover")!;
    assert.equal(popover.hidden, false);
    const options = Array.from(popover.querySelectorAll<HTMLElement>(".option"));
    assert.deepEqual(options.map((option) => option.dataset["name"]), ["small", "medium", "large"]);
    assert.equal(popover.querySelector(".option.current")?.textContent?.startsWith("medium"), true, "the current case is marked");
    assert.equal(options[0]!.querySelector(".option-doc")?.textContent, "The smallest cup.", "each with its doc");
    const filter = popover.querySelector<HTMLInputElement>(".popover-filter")!;
    filter.value = "lar";
    filter.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(
      options.filter((option) => !option.hidden).map((option) => option.dataset["name"]),
      ["large"],
      "typing filters"
    );
    press(filter, "Enter");
    assert.deepEqual(edits, [{ key: "latte.value.size.value", edit: { kind: "setValue", value: { kind: "case", name: "large" } } }]);
    assert.equal(popover.hidden, true);
    assert.equal(rendered(element, "latte.value.size.value").querySelector(".case-name")?.textContent, "large");
  });

  it("closes a case's popover on a click on its value, as a dropdown does", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const value = rendered(element, "latte.value.size.value");
    value.click();
    const popover = root(element).querySelector<HTMLElement>(".popover")!;
    assert.equal(popover.hidden, false, "a click opens it");
    value.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    value.click();
    assert.equal(popover.hidden, true, "a second click closes it");
    value.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    value.click();
    assert.equal(popover.hidden, false, "and a third opens it again");
  });

  it("chooses a case with the pointer and moves through them with the arrows", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.size";
    press(body(element), "Enter");
    const popover = root(element).querySelector<HTMLElement>(".popover")!;
    const filter = popover.querySelector(".popover-filter")!;
    press(filter, "ArrowDown");
    assert.equal(popover.querySelector(".option.active")?.getAttribute("data-name"), "large");
    press(filter, "Escape");
    assert.equal(edits.length, 0, "Escape chooses nothing");
    press(body(element), "Enter");
    root(element).querySelector<HTMLElement>('.option[data-name="small"]')!.click();
    assert.deepEqual(edits.map((edit) => edit.edit), [{ kind: "setValue", value: { kind: "case", name: "small" } }]);
  });

  it("toggles a boolean with Space, and with a click on its mark", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.iced";
    press(body(element), " ");
    assert.deepEqual(edits[0], { key: "latte.value.iced.value", edit: { kind: "setValue", value: { kind: "boolean", value: true } } });
    assert.equal(rendered(element, "latte.value.iced.value").textContent, "✓", "reads as a check");
    rendered(element, "latte.value.iced.value").click();
    assert.deepEqual(edits[1]?.edit, { kind: "setValue", value: { kind: "boolean", value: false } }, "a click toggles it back");
    assert.equal(field(element), null, "no field opens");
    rendered(element, "latte.value.iced.value").dispatchEvent(
      new window.MouseEvent("click", { bubbles: true, composed: true, detail: 2 })
    );
    assert.equal(edits.length, 2, "a double-click's second click does not toggle it again");
    element.selection = undefined;
    rendered(element, "latte.value.iced.value").click();
    assert.equal(edits.length, 3, "a click toggles it with nothing selected first");
    assert.equal(element.selection, "latte.value.iced", "and selects its property");
  });

  it("steps a number with the arrows and keeps an entry it cannot take in the field, marked", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.shots";
    press(body(element), "Enter");
    const open = field(element)!;
    press(open, "ArrowUp");
    assert.equal(open.textContent, "3");
    press(open, "ArrowUp", { shiftKey: true });
    assert.equal(open.textContent, "13");
    press(open, "ArrowDown");
    assert.equal(open.textContent, "12");
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const problem = root(element).querySelector<HTMLElement>(".edit-problem")!;
    open.textContent = "12px";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.ok(open.classList.contains("invalid"));
    assert.equal(problem.hidden, true, "why waits for typing to pause");
    t.mock.timers.tick(400);
    assert.equal(problem.hidden, false, "and then says why");
    assert.equal(problem.textContent, "Not a number");
    assert.equal(open.getAttribute("aria-describedby"), problem.id);
    open.textContent = "1";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.equal(problem.hidden, true, "an entry it can take says nothing");
    open.textContent = "12px";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(open, "Enter");
    assert.deepEqual(edits, [], "not committed");
    assert.equal(field(element), open, "the field stays open");
    assert.equal(problem.hidden, false, "Enter says why at once");
    open.textContent = "12";
    press(open, "Enter");
    assert.equal(problem.hidden, true, "and closing the field hides it");
    assert.deepEqual(edits, [{ key: "latte.value.shots.value", edit: { kind: "setValue", value: { kind: "number", text: "12" } } }]);
  });

  it("sets a color from a hex field", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.color";
    press(body(element), "Enter");
    const hex = root(element).querySelector<HTMLInputElement>(".popover-hex")!;
    assert.equal(hex.value, "#5a3a22");
    assert.equal(root(element).querySelector<HTMLInputElement>(".popover-picker")!.value, "#5a3a22");
    hex.value = "brown";
    press(hex, "Enter");
    assert.deepEqual(edits, [], "a hex field takes a hex color");
    assert.ok(hex.classList.contains("invalid"));
    hex.value = "#336699";
    press(hex, "Enter");
    assert.deepEqual(edits, [{ key: "latte.value.color.value", edit: { kind: "setValue", value: { kind: "string", value: "#336699" } } }]);
    const popover = root(element).querySelector<HTMLElement>(".popover")!;
    assert.equal(popover.hidden, true);
    assert.equal(popover.className, "popover", "a closed popover keeps no kind");
    assert.equal(window.getComputedStyle(popover).display, "none", "and nothing of it shows");
  });

  it("sets a run of text as written, and keeps what would not read back in the field", async () => {
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    rendered(element, "note.value.text[0]").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    const open = field(element)!;
    assert.equal(open.textContent, "Hello there");
    open.textContent = "Hi <there>";
    press(open, "Enter");
    assert.deepEqual(edits, []);
    open.textContent = "Hi & bye";
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "note.value.text[0]", edit: { kind: "setText", text: "Hi & bye" } }]);
  });

  it("resets a property with a default, and selects its element", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.size";
    assert.equal(root(element).querySelector(".row-action"), null, "no button offers it");
    press(body(element), "Delete");
    assert.deepEqual(edits[0], { key: "latte.value.size", edit: { kind: "remove" } });
    assert.equal(element.selection, "latte.value", "the element is selected");
    element.selection = "latte.value.color";
    press(body(element), "Backspace");
    assert.equal(edits.length, 1, "Backspace, pressed to change the text, does not remove it");
    press(body(element), "Backspace", { metaKey: true });
    assert.deepEqual(edits[1], { key: "latte.value.color", edit: { kind: "remove" } }, "Cmd+Backspace, a Mac laptop's Delete, clears it");
  });

  it("leaves a required property in place", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const { edits } = events(element);
    element.selection = "latte.value.name";
    press(body(element), "Delete");
    assert.deepEqual(edits, []);
  });

  it("asks the host to open an expression in the source", async () => {
    const element = show(await fixture("editing"));
    const { edits, opens } = events(element);
    const operand = rendered(element, "counter.value.count.value.left");
    operand.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    assert.equal(opens.length, 1);
    assert.equal(opens[0]!.key, "counter.value.count.value", "the whole value");
    assert.equal(opens[0]!.role, "operator");
    assert.deepEqual(edits, []);
  });

  it("leaves Ctrl+Z to the host, and keeps a field's keys to itself", async (t) => {
    narrow(t, 40);
    const element = show(await fixture("editing"));
    const reached: string[] = [];
    element.addEventListener("keydown", (event) => reached.push((event as KeyboardEvent).key));
    press(body(element), "z", { ctrlKey: true });
    assert.deepEqual(reached, ["z"], "the reading's undo is the host's");
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    reached.length = 0;
    press(field(element)!, "z", { ctrlKey: true });
    assert.deepEqual(reached, [], "a field's undo is its own");
  });

  it("moves nothing else when an editor opens, and closes a hover card", async () => {
    const element = show(await fixture("editing"));
    const before = Array.from(root(element).querySelectorAll<HTMLElement>("[data-key]"), (node) => [node, node.textContent] as const);
    const card = root(element).querySelector<HTMLElement>(".card")!;
    element.selection = "counter.value";
    press(body(element), "i");
    assert.equal(card.hidden, false, "a card is open");
    rendered(element, "latte.value.name.value").dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    const open = field(element)!;
    assert.ok(open);
    assert.equal(card.hidden, true, "opening an editor closes the card");
    for (const [node, text] of before) {
      if (!node.contains(open)) {
        assert.ok(node.isConnected, `${node.dataset["key"]} is still drawn`);
        assert.equal(node.textContent, text, `${node.dataset["key"]} reads as it did`);
      }
    }
  });
});

/** The empty field of the property being added to the element with `key`, in its inspector. */
function unset(element: NxViewerElement, key: string): HTMLElement[] {
  return Array.from(rendered(element, key).querySelectorAll<HTMLElement>(":scope > .inspector .dimmed-row, :scope > .inspector .added-row"));
}

/** What a row reads, its spaces run together. */
function reads(row: Element): string {
  return Array.from(row.children)
    .map((cell) => cell.textContent ?? "")
    .join(" ")
    .replace(/\s+/g, " ")
    .trim();
}

function popover(element: NxViewerElement): HTMLElement {
  return root(element).querySelector<HTMLElement>(".popover")!;
}

/** The mark that lists what the element with `key` does not set. */
function unsetMark(element: NxViewerElement, key: string): HTMLElement | undefined {
  return Array.from(root(element).querySelectorAll<HTMLElement>(".unset-mark")).find((mark) => mark.dataset["unsetKey"] === key);
}

function unsetRows(element: NxViewerElement): HTMLElement[] {
  return Array.from(popover(element).querySelectorAll<HTMLElement>(".unset-row"));
}

/** Chooses the property `name` from the list of what the element with `key` does not set. */
function add(element: NxViewerElement, key: string, name: string): void {
  unsetMark(element, key)!.click();
  unsetRows(element).find((row) => row.dataset["name"] === name)!.click();
}

/** Once the click or key just sent has been taken in full. */
function settled(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 5));
}

describe("what an element does not write", () => {
  it("lists the unwritten properties in the visualizer's order, else declaration order, with their editors", async () => {
    const { tree, text } = await fixture("adding");
    const index = indexTree(tree, text);
    const listed = (key: string) =>
      unwrittenProperties(index, index.byKey.get(key)!).map((entry) => `${entry.property.name}:${entry.editor?.kind ?? "-"}`);
    assert.deepEqual(listed("latte.value"), ["note:text", "iced:boolean", "shots:number", "color:color"]);
    assert.deepEqual(listed("bare.value"), ["gap:number", "count:number", "mode:case", "body:text", "padding:number", "theme:-"]);
    assert.deepEqual(listed("latte.value.code"), [], "an attribute is no element");
  });

  it("counts them on its header, and lists them with their defaults, choices and docs", async () => {
    const element = show(await fixture("adding"));
    const mark = unsetMark(element, "latte.value")!;
    assert.equal(mark.textContent, "+4");
    assert.equal(mark.getAttribute("aria-label"), "4 more properties of Drink");
    assert.equal(unset(element, "latte.value").length, 0, "the inspector shows none of them");
    mark.click();
    assert.equal(mark.getAttribute("aria-expanded"), "true");
    assert.equal(popover(element).querySelector(".unset-heading")!.textContent, "More you can set");
    assert.deepEqual(unsetRows(element).map(reads), ["Note string What the barista should know.", "Iced \u2717", "Shots 1", "Color Swatch"]);
    press(popover(element).querySelector("input")!, "Escape");
    assert.ok(popover(element).hidden);
    assert.equal(mark.getAttribute("aria-expanded"), "false");
    assert.equal(unsetMark(element, "wide.value")!.textContent, "+14");
  });

  it("lists a property's doc, its choices under a default, and what is required", async () => {
    const source = [
      "type Tone = quiet | loud",
      "type Card = {",
      "  /// How it *reads* aloud.",
      "  ///",
      "  /// More of it.",
      "  tone:Tone = quiet",
      "  shade?:Tone",
      "  label:string",
      "}",
      "let card = <Card />",
      ""
    ].join("\n");
    const element = show(await treeOf([{ uri: "nx:///docs.nx", identity: "docs.nx", source }], { visualizers: { modules: [] } }));
    unsetMark(element, "card.value")!.click();
    assert.deepEqual(unsetRows(element).map(reads), [
      "Tone quiet How it reads aloud. quiet \u00b7 loud",
      "Shade quiet \u00b7 loud",
      "Label string Required"
    ]);
  });

  it("only lists them where the reading is not editable", async () => {
    const element = show(await fixture("adding"), false);
    const { edits, opens } = events(element);
    unsetMark(element, "latte.value")!.click();
    assert.equal(popover(element).querySelector(".unset-heading")!.textContent, "Not set");
    assert.equal(unsetRows(element).length, 4);
    unsetRows(element)[1]!.click();
    press(popover(element).querySelector("input")!, "ArrowDown");
    press(popover(element).querySelector("input")!, "Enter");
    assert.ok(!popover(element).hidden, "choosing does nothing");
    assert.deepEqual([edits, opens], [[], []]);
    press(popover(element).querySelector("input")!, "Escape");
    assert.ok(popover(element).hidden);
  });

  it("closes the list on a second press on its mark, and on a press elsewhere", async () => {
    const element = show(await fixture("adding"));
    const mark = unsetMark(element, "latte.value")!;
    const pressAndClick = (target: HTMLElement) => {
      target.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
      target.dispatchEvent(new window.MouseEvent("pointerup", { bubbles: true, composed: true }));
      target.click();
    };
    pressAndClick(mark);
    assert.ok(!popover(element).hidden);
    pressAndClick(mark);
    assert.ok(popover(element).hidden, "the second press closes it");
    pressAndClick(mark);
    assert.ok(!popover(element).hidden, "and the next opens it again");
    pressAndClick(body(element));
    assert.ok(popover(element).hidden);
  });

  it("opens the list with +, filters it as the reader types, and adds with Enter", async () => {
    const element = show(await fixture("adding"));
    element.selection = "wide.value";
    press(body(element), "+", { shiftKey: true });
    const input = popover(element).querySelector<HTMLInputElement>("input")!;
    assert.equal(root(element).activeElement, input);
    assert.ok(!popover(element).classList.contains("short"), "a long list shows its filter");
    const name = unsetRows(element)[3]!.dataset["name"]!;
    input.value = name;
    input.dispatchEvent(new window.Event("input", { bubbles: true }));
    const left = unsetRows(element).filter((row) => !row.hidden).map((row) => row.dataset["name"]);
    assert.ok(left.includes(name) && left.length < unsetRows(element).length, left.join(" "));
    press(input, "Escape");
    element.selection = "latte.value.size";
    press(body(element), "+", { shiftKey: true });
    const drink = popover(element).querySelector("input")!;
    press(drink, "ArrowDown");
    press(drink, "Enter");
    assert.equal(unset(element, "latte.value")[0]?.dataset["name"], "note", "of the element the selection is in");
    assert.ok(field(element));
  });

  it("shows the field of the property being added, and takes it away once it is left empty", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    add(element, "latte.value", "note");
    const note = rendered(element, "latte.value.note.value");
    assert.equal(field(element)!.dataset["placeholder"], "Add note", "text asks for itself by its label");
    assert.equal(unset(element, "latte.value").length, 1);
    press(field(element)!, "Escape");
    await settled();
    assert.equal(unset(element, "latte.value").length, 0);
    assert.ok(!note.isConnected);
    assert.equal(root(element).activeElement, body(element));
    assert.deepEqual(edits, []);
  });

  it("keeps the empty field in place until the press that leaves it is over", async () => {
    const element = show(await fixture("adding"));
    add(element, "latte.value", "note");
    const size = rendered(element, "latte.value.size.value");
    size.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    field(element)?.dispatchEvent(new window.FocusEvent("blur"));
    await settled();
    assert.equal(unset(element, "latte.value").length, 1, "nothing moves under the pointer");
    size.dispatchEvent(new window.MouseEvent("pointerup", { bubbles: true, composed: true }));
    size.click();
    await settled();
    assert.equal(unset(element, "latte.value").length, 0);
  });

  it("gives way to whatever else opens, however it was opened", async () => {
    const element = show(await fixture("adding"));
    const mark = unsetMark(element, "latte.value")!;
    mark.click();
    rendered(element, "card.value.mode.value").click();
    assert.equal(mark.getAttribute("aria-expanded"), "false");
    assert.equal(unsetRows(element).length, 0);
    press(popover(element).querySelector("input")!, "Escape");
    assert.ok(popover(element).hidden, "its keys are its own");
    mark.click();
    rendered(element, "card.value.mode").querySelector<HTMLElement>(".row-menu")!.click();
    assert.ok(popover(element).hidden, "a menu closes it");
    mark.click();
    mark.click();
    assert.ok(popover(element).hidden, "a second click with no press before it closes it");
  });

  it("drops the field of a refused property, and of any once the reading only reads", async () => {
    const fixed = await fixture("adding");
    const element = show(fixed);
    add(element, "latte.value", "iced");
    assert.equal(unset(element, "latte.value").length, 1);
    element.tree = fixed.tree;
    assert.equal(unset(element, "latte.value").length, 0, "the host's tree does not write it");
    add(element, "latte.value", "iced");
    element.editable = false;
    assert.equal(unset(element, "latte.value").length, 0);
  });

  it("keeps the field being typed in across a tree and none between, and drops it as the element leaves the page", async () => {
    const fixed = await fixture("adding");
    const element = show(fixed);
    add(element, "latte.value", "note");
    field(element)!.textContent = "oat";
    element.tree = undefined;
    await settled();
    element.tree = fixed.tree;
    await settled();
    assert.equal(field(element)?.textContent, "oat");
    element.remove();
    document.body.append(element);
    assert.equal(unset(element, "latte.value").length, 0);
  });

  it("opens the inspector of an element whose row is closed to add to it", async () => {
    const element = show(await fixture("adding"));
    element.folded = ["latte.value"];
    assert.equal(rendered(element, "latte.value").querySelector(":scope > .inspector"), null);
    add(element, "latte.value", "shots");
    assert.equal(field(element)?.textContent, "1");
  });

  it("turns a boolean on from its default at once, and reads it as written", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    element.selection = "latte.value";
    add(element, "latte.value", "iced");
    assert.deepEqual(edits, [
      { key: "latte.value", edit: { kind: "addProperty", name: "iced", value: { kind: "boolean", value: true } } }
    ]);
    const row = unset(element, "latte.value").find((candidate) => candidate.dataset["name"] === "iced")!;
    assert.ok(row.classList.contains("added-row"), "no longer dimmed");
    assert.equal(element.selection, "latte.value", "the selection is kept");
  });

  it("reads an added property as written once the newer tree writes it", async () => {
    const fixed = await fixture("adding");
    const element = show(fixed);
    element.selection = "latte.value";
    add(element, "latte.value", "iced");
    const text = fixed.text.replace('size=small />', "size=small iced=true />");
    assert.notEqual(text, fixed.text);
    element.tree = (await treeOf([{ uri: "nx:///adding.nx", identity: "adding.nx", source: text }], { visualizers: { modules: [] } })).tree;
    assert.equal(element.selection, "latte.value", "the selection is kept");
    assert.ok(rendered(element, "latte.value.iced"), "the property reads as written");
    await settled();
    assert.equal(unset(element, "latte.value").length, 0);
    assert.equal(unsetMark(element, "latte.value")!.textContent, "+3");
  });

  it("opens an unset number on its default and adds what is typed", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    add(element, "latte.value", "shots");
    const open = field(element)!;
    assert.equal(open.textContent, "1", "its default");
    open.textContent = "3";
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "latte.value", edit: { kind: "addProperty", name: "shots", value: { kind: "number", text: "3" } } }]);
  });

  it("opens Source for a property no editor takes", async () => {
    const element = show(await fixture("adding"));
    const { edits, opens } = events(element);
    add(element, "bare.value", "theme");
    assert.deepEqual(edits, []);
    assert.deepEqual(opens.map((open) => open.key), ["bare.value"]);
    assert.equal(unset(element, "bare.value").length, 0);
  });

  it("shows an unset property's card on its lead", async () => {
    const element = show(await fixture("adding"));
    add(element, "latte.value", "note");
    const lead = unset(element, "latte.value")[0]!.querySelector<HTMLElement>(".sheet-name")!;
    assert.equal(lead.dataset["hover"], "latte.value.note");
  });
});

describe("a row's menu", () => {
  it("ends an item's own header, open or folded, in braces too, and the line of an item on one", async () => {
    const source = [
      "type Choice = { label: string }",
      "type Question = { id: string content choices: Choice* }",
      "type Flow = { content steps: Question* }",
      "let flow = <Flow>",
      '  <Question id="a">',
      '    <Choice label="X" />',
      '    <Choice label="Y" />',
      "  </Question>",
      '  <Question id="b">',
      '    <Choice label="X" />',
      '    <Choice label="Y" />',
      "  </Question>",
      "</Flow>",
      "type Select = { choices: Choice* }",
      "let shared = { <Question id=\"c\"><Choice label=\"X\" /></Question> <Question id=\"d\"><Choice label=\"X\" /></Question> }",
      'let pick = <Select choices={ <Choice label="X" /> <Choice label="Y" /> } />',
      ""
    ].join("\n");
    const element = show(await treeOf([{ uri: "nx:///flow.nx", identity: "flow.nx", source }], { visualizers: { modules: [] } }));
    const menuOf = (key: string): Element => Array.from(root(element).querySelectorAll<HTMLElement>(".row-menu")).find((menu) => menu.dataset["menuKey"] === key)!.parentElement!;
    const step = "flow.value.steps[0]";
    assert.ok(menuOf(step).matches(".sheet-head > .item-menu.at-end:last-child"));
    element.folded = [step];
    assert.ok(menuOf(step).matches(".sheet-head > .item-menu.at-end:last-child"));
    assert.ok(menuOf("pick.value.choices.value[0]").matches(".line-element > .item-menu.row-end"));
    assert.ok(menuOf("shared.value[0]").matches(".sheet-head > .item-menu.at-end"), "a header in braces has its menu too");
  });

  it("follows an item that shares its line, as a property there, and ends the line of the item around it", async () => {
    const source = [
      "type Choice = { label: string }",
      "type Question = { id: string choices: Choice* }",
      "type Flow = { steps: Question* }",
      'let flow = <Flow steps={ <Question id="a" choices={ <Choice label="X" /> <Choice label="Y" /> } /> <Question id="b" choices={ <Choice label="X" /> <Choice label="Y" /> } /> } />',
      ""
    ].join("\n");
    const element = show(await treeOf([{ uri: "nx:///flow.nx", identity: "flow.nx", source }], { visualizers: { modules: [] } }));
    const step = "flow.value.steps.value[0]";
    const choice = rendered(element, `${step}.choices.value[0]`);
    const mark = choice.nextElementSibling!.querySelector<HTMLElement>(":scope > .row-menu.shared")!;
    assert.equal(mark.dataset["menuKey"], `${step}.choices.value[0]`);
    element.selection = `${step}.choices.value[0]`;
    assert.ok(mark.classList.contains("selected"));
    assert.equal(rendered(element, step).querySelector<HTMLElement>(":scope > .item-menu.row-end > .row-menu")?.dataset["menuKey"], step);
  });

  it("ends an outlined item's header too, and lines every header's end up with the body's", async (t) => {
    // jsdom lays nothing out: the body ends at 700, a header at 500, and each starts where it says.
    const prototype = document.defaultView!.HTMLElement.prototype;
    const { getBoundingClientRect } = prototype;
    let headLeft = 40;
    let headRight = 500;
    prototype.getBoundingClientRect = function (this: HTMLElement) {
      const [left, right] = this.matches(".body") ? [0, 700] : this.matches(".sheet-head") ? [headLeft, headRight] : this.matches(".sheet-row") ? [40, 500] : [0, 0];
      return { left, right, width: right! - left!, x: left, y: 0, top: 0, bottom: 0, height: 0 } as DOMRect;
    };
    t.after(() => {
      prototype.getBoundingClientRect = getBoundingClientRect;
    });
    const source = [
      "type Choice = { label: string }",
      "type Question = { id: string choices: Choice* }",
      "type Flow = { steps: Question* }",
      "let flow = <Flow steps={",
      '  <Question id="a" choices={',
      '    <Choice label="X" />',
      '    <Choice label="Y" />',
      "  } />",
      '  <Question id="b" choices={',
      '    <Choice label="X" />',
      '    <Choice label="Y" />',
      "  } />",
      "} />",
      ""
    ].join("\n");
    const { tree } = await treeOf([{ uri: "nx:///flow.nx", identity: "flow.nx", source }], { visualizers: { modules: [] } });
    const element = show({ tree, text: source });
    const headOf = (selector: string): HTMLElement => root(element).querySelector<HTMLElement>(selector)!;
    const outlined = ".sheet:not(.row-element) > .sheet-head:has(> .item-menu.at-end:last-child)";
    assert.equal(headOf(outlined).style.width, "648px", "to 12 pixels inside the body's end");
    assert.equal(headOf(outlined).style.marginRight, "-188px", "its margin gives back what its width adds");
    assert.equal(headOf(".row-head").style.width, "648px", "a row's ends there too");
    assert.equal(headOf(".sheet-row[data-key]").style.getPropertyValue("--row-end"), "-188px", "a written row's menu stands that far past the row");
    const redraw = (): void => {
      element.tree = undefined;
      element.tree = tree;
    };
    [headLeft, headRight] = [690, 700];
    redraw();
    assert.equal(headOf(outlined).style.width + headOf(outlined).style.marginRight, "", "one that starts past the end is left alone");
    [headLeft, headRight] = [0, 0];
    redraw();
    assert.equal(headOf(outlined).style.width + headOf(outlined).style.marginRight, "", "and so is a hidden one");
  });

  it("resets a property with a default, removes an optional one, and shows any row in Source", async (t) => {
    narrow(t, 30);
    const element = show(await fixture("adding"));
    const { edits, opens } = events(element);
    const menuOf = (key: string): string[] => {
      rendered(element, key).querySelector<HTMLElement>(":scope > * > .row-anchor > .row-menu")!.click();
      return Array.from(root(element).querySelectorAll(".menu-item")).map(reads);
    };
    assert.ok(rendered(element, "latte.value.size").matches(".sheet-row"), "the drink reads as a group");
    assert.deepEqual(menuOf("latte.value.size"), ["Reset to default medium", "Show in Source"], "the default it resets to");
    assert.equal(element.selection, "latte.value.size", "opening the menu selects its row");
    root(element).querySelector<HTMLElement>(".menu-item")!.click();
    assert.deepEqual(edits, [{ key: "latte.value.size", edit: { kind: "remove" } }]);
    assert.ok(root(element).querySelector<HTMLElement>(".menu")!.hidden, "a choice closes it");
    assert.deepEqual(menuOf("mocha.value.color"), ["Remove", "Show in Source"]);
    press(root(element).querySelector(".menu-item")!, "Escape");
    assert.ok(root(element).querySelector<HTMLElement>(".menu")!.hidden, "Escape closes it");
    assert.equal(edits.length, 1);
    assert.deepEqual(menuOf("latte.value.name"), ["Show in Source"], "a required property is not left out");
    press(root(element).querySelector(".menu-item")!, "Escape");
    assert.deepEqual(menuOf("card.value.padding"), ["Reset to default 8", "Show in Source"]);
    press(root(element).querySelector(".menu-item")!, "Escape");
    assert.deepEqual(menuOf("card.value.gap"), ["Reset to default 4", "Show in Source"]);
    press(root(element).querySelector(".menu-item")!, "Escape");
    menuOf("latte.value.name");
    root(element).querySelector<HTMLElement>(".menu-item")!.click();
    assert.deepEqual(opens.map((open) => open.key), ["latte.value.name.value"]);
  });

  it("closes on a second press and click on its mark, and is not read as part of the row", async (t) => {
    narrow(t, 30);
    const element = show(await fixture("adding"));
    const mark = rendered(element, "latte.value.size").querySelector<HTMLElement>(":scope > * > .row-anchor > .row-menu")!;
    const menu = root(element).querySelector<HTMLElement>(".menu")!;
    const pressAndClick = () => {
      mark.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
      mark.dispatchEvent(new window.MouseEvent("pointerup", { bubbles: true, composed: true }));
      mark.click();
    };
    pressAndClick();
    assert.equal(menu.hidden, false, "the first opens it");
    pressAndClick();
    assert.equal(menu.hidden, true, "the second closes it");
    element.selection = "latte.value.size";
    assert.ok(!(element.getAttribute("aria-label") ?? "").includes("\u22EF"));
    const status = root(element).querySelector("[aria-live]")?.textContent ?? "";
    assert.ok(!status.includes("\u22EF"), status);
  });

  it("opens from the keyboard on the selected row", async (t) => {
    narrow(t, 30);
    const element = show(await fixture("adding"));
    element.selection = "latte.value.size";
    press(body(element), "F10", { shiftKey: true });
    const items = Array.from(root(element).querySelectorAll<HTMLElement>(".menu-item"));
    assert.equal(items.length, 2);
    assert.equal(root(element).activeElement, items[0], "its first item takes focus");
    press(items[0]!, "ArrowDown");
    assert.equal(root(element).activeElement, items[1]);
  });
});

describe("editor hints", () => {
  it("keeps a number out of range in its field with a note", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "card.value.padding.value").click();
    const input = field(element)!;
    input.textContent = "80";
    input.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(input, "Enter");
    assert.deepEqual(edits, []);
    assert.equal(root(element).querySelector(".edit-problem")?.textContent, "At most 64");
    input.textContent = "12";
    input.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(input, "Enter");
    assert.deepEqual(edits, [{ key: "card.value.padding.value", edit: { kind: "setValue", value: { kind: "number", text: "12" } } }]);
  });

  it("steps a number within its range", async () => {
    const element = show(await fixture("adding"));
    rendered(element, "card.value.count.value").click();
    const open = field(element)!;
    open.textContent = "9";
    press(open, "ArrowUp", { shiftKey: true });
    assert.equal(open.textContent, "10", "kept at the most");
  });

  it("follows a case with the description its union's visualizer gives it, and lists each case's description", async () => {
    const element = show(await fixture("adding"));
    const value = rendered(element, "card.value.mode.value");
    const description = (): string | null | undefined => value.parentElement?.querySelector(":scope > .case-description")?.textContent;
    assert.equal(description(), "", "light has no description");
    value.click();
    const docs = Array.from(popover(element).querySelectorAll<HTMLElement>(".option")).map((option) => option.querySelector(".option-doc")?.textContent);
    assert.deepEqual(docs, [undefined, "light text on black"], "a description reads under its case's name");
    press(root(element).querySelector(".popover-filter")!, "ArrowDown");
    press(root(element).querySelector(".popover-filter")!, "Enter");
    assert.equal(value.querySelector(".case-name")?.textContent, "dark");
    assert.equal(description(), "light text on black", "the chosen case's description follows it");
  });

  it("announces a selected case once, without its written form", async () => {
    const element = show(await fixture("adding"));
    rendered(element, "card.value.mode").querySelector<HTMLElement>(".field-lead")!.click();
    const said = root(element).querySelector('[role="status"]')!.textContent ?? "";
    assert.match(said, /light$/, "a case without a description ends with its name");
    assert.doesNotMatch(said, /light.*light/);
  });

  it("announces a selected case's description apart from its name", async () => {
    const element = show(await fixture("adding"));
    rendered(element, "card.value.mode.value").click();
    press(root(element).querySelector(".popover-filter")!, "ArrowDown");
    press(root(element).querySelector(".popover-filter")!, "Enter");
    rendered(element, "card.value.mode").querySelector<HTMLElement>(".field-lead")!.click();
    const said = root(element).querySelector('[role="status"]')!.textContent ?? "";
    assert.match(said, /dark, light text on black/);
  });

  it("lists a few cases with their filter out of sight, still taking the keys", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "card.value.mode.value").click();
    assert.ok(popover(element).classList.contains("short"));
    const filter = root(element).querySelector(".popover-filter")!;
    press(filter, "ArrowDown");
    press(filter, "Enter");
    assert.deepEqual(edits, [{ key: "card.value.mode.value", edit: { kind: "setValue", value: { kind: "case", name: "dark" } } }]);
  });

  it("breaks a string's line with Shift+Enter, and with Enter where it takes several lines", async (t) => {
    fakeSelection(t);
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "mocha.value.note.value").click();
    let open = field(element)!;
    open.textContent = "Ask for oat milk";
    const caret = document.createRange();
    caret.setStart(open.firstChild!, 3);
    caret.collapse(true);
    document.getSelection()!.removeAllRanges();
    document.getSelection()!.addRange(caret);
    press(open, "Enter", { shiftKey: true });
    assert.equal(open.textContent, "Ask\n for oat milk");
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "mocha.value.note.value", edit: { kind: "setValue", value: { kind: "string", value: "Ask\n for oat milk" } } }]);
    rendered(element, "card.value.body.value").click();
    open = field(element)!;
    assert.equal(open.dataset["placeholder"], "Say more", "an empty field shows its placeholder");
    assert.ok(open.classList.contains("field-lines"), "one box over several lines");
    open.textContent = "One";
    const end = document.createRange();
    end.setStart(open.firstChild!, 3);
    end.collapse(true);
    document.getSelection()!.removeAllRanges();
    document.getSelection()!.addRange(end);
    press(open, "Enter");
    assert.equal(edits.length, 1, "Enter breaks the line where the hint says several lines");
    assert.equal(open.textContent, "One\n\n", "with the line break a browser keeps after a last one");
    press(open, "Enter", { ctrlKey: true });
    assert.equal(edits.length, 2, "Ctrl+Enter commits");
    assert.deepEqual(edits[1]!.edit, { kind: "setValue", value: { kind: "string", value: "One\n" } }, "without the browser's line break");
  });
});

/** The rows of the choices list, shown or not. */
function choices(element: NxViewerElement): HTMLElement[] {
  return Array.from(popover(element).querySelectorAll<HTMLElement>(".option.choice"));
}

/** What the shown rows of the choices list read. */
function shownChoices(element: NxViewerElement): string[] {
  return popover(element).hidden ? [] : choices(element).filter((row) => !row.hidden).map(reads);
}

function tools(element: NxViewerElement): HTMLElement | null {
  return root(element).querySelector<HTMLElement>(".value-tools");
}

/** Presses `part` of the tools and lets go over it, as a click does, at the heights given. */
function pressTool(part: Element, init: { shiftKey?: boolean; from?: number; to?: number[] } = {}): void {
  const at = (type: string, clientY: number) =>
    part.dispatchEvent(new window.MouseEvent(type, { bubbles: true, composed: true, cancelable: true, clientY, shiftKey: init.shiftKey === true }));
  at("pointerdown", init.from ?? 0);
  for (const y of init.to ?? []) {
    at("pointermove", y);
  }
  at("pointerup", init.to?.at(-1) ?? init.from ?? 0);
}

describe("choices", () => {
  it("lists a number's labeled choices under its field once asked, the default first, and picks one", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    assert.ok(popover(element).hidden, "the list waits to be asked for");
    assert.ok(tools(element)?.classList.contains("with-choices"), "a chevron says it is there");
    assert.equal(open.getAttribute("aria-expanded"), "false");
    press(open, "ArrowDown", { altKey: true });
    assert.deepEqual(shownChoices(element), ["Default 16", "sm 12", "base 16", "lg 20"]);
    assert.ok(popover(element).querySelector(".choices-list.labeled"), "two columns");
    assert.ok(popover(element).querySelector(".option.choice-default + .choices-rule"), "a rule sets the default apart");
    assert.deepEqual(
      choices(element).filter((row) => row.classList.contains("current")).map(reads),
      ["base 16"],
      "the current value's choice is marked, not the default's"
    );
    assert.equal(open.getAttribute("aria-expanded"), "true");
    press(open, "ArrowDown");
    assert.equal(open.getAttribute("aria-activedescendant"), choices(element)[3]!.id, "Down starts from the current value's row");
    press(open, "ArrowUp");
    press(open, "ArrowUp");
    assert.equal(open.getAttribute("aria-activedescendant"), choices(element)[1]!.id);
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "12" } } }]);
    assert.equal(field(element), null);
  });

  it("keeps a choice the field would refuse in the field, with its note; a field with choices is a combobox", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "card.value.count.value").click();
    const open = field(element)!;
    assert.equal(open.getAttribute("role"), "combobox");
    assert.equal(open.getAttribute("aria-autocomplete"), "list");
    assert.equal(open.getAttribute("aria-controls"), null, "no list is named while none is drawn");
    press(open, "ArrowDown", { altKey: true });
    assert.deepEqual(shownChoices(element), ["Default 0", "5", "99"]);
    assert.ok(!popover(element).querySelector(".choices-list")!.classList.contains("labeled"), "one column");
    const list = popover(element).querySelector(".choices-list")!;
    assert.equal(open.getAttribute("aria-controls"), list.id);
    const rule = list.querySelector(".choices-rule")!;
    assert.equal(rule.getAttribute("role"), "none");
    assert.equal(rule.getAttribute("aria-hidden"), "true");
    choices(element)[2]!.click();
    assert.deepEqual(edits, [], "past its max");
    assert.equal(field(element), open, "the field stays open");
    assert.equal(open.textContent, "99");
    assert.equal(open.getAttribute("aria-invalid"), "true");
    assert.equal(open.getAttribute("aria-expanded"), "false");
    assert.equal(open.getAttribute("aria-controls"), null);
    press(open, "ArrowDown", { altKey: true });
    choices(element)[1]!.click();
    assert.deepEqual(edits, [{ key: "card.value.count.value", edit: { kind: "setValue", value: { kind: "number", text: "5" } } }]);
  });

  it("shows its chevron under the pointer in the selected row, which opens the field and its list", async () => {
    const element = show(await fixture("adding"));
    const over = (target: Element) => target.dispatchEvent(new window.MouseEvent("pointerover", { bubbles: true, composed: true }));
    element.selection = "base.value.tone";
    over(rendered(element, "base.value.tone.value"));
    const shown = tools(element)!;
    assert.ok(shown.classList.contains("with-choices"), "a string's choices");
    element.selection = "big.value.size";
    over(rendered(element, "big.value.size.value"));
    assert.ok(tools(element)!.classList.contains("with-choices"), "a number's choices");
    pressTool(tools(element)!.querySelector(".choices-toggle")!);
    assert.ok(field(element), "the field opens");
    assert.deepEqual(shownChoices(element), ["Default 16", "sm 12", "base 16", "lg 20"], "with its list");
  });

  it("shows no tools under the pointer, only for the selected property", async () => {
    const over = (target: Element) => target.dispatchEvent(new window.MouseEvent("pointerover", { bubbles: true, composed: true }));
    const element = show(await fixture("adding"));
    over(rendered(element, "big.value.size.value"));
    assert.equal(tools(element), null, "a pointer over a value moves nothing");
    element.selection = "big.value.size";
    assert.equal(tools(element)?.dataset["toolsFor"], "big.value.size.value", "selected, they show");
    over(rendered(element, "base.value.size.value"));
    assert.equal(tools(element)?.dataset["toolsFor"], "big.value.size.value", "and stay with the selection");
  });

  it("shows a case's chevron as the tools, which opens and closes its popover", async () => {
    const element = show(await fixture("adding"));
    const size = rendered(element, "latte.value.size.value");
    element.selection = "latte.value.size";
    const shown = tools(element)!;
    assert.ok(shown.classList.contains("with-choices"));
    assert.equal(shown.previousElementSibling, size, "inside its field, past the value");
    pressTool(shown.querySelector(".choices-toggle")!);
    assert.ok(!popover(element).hidden, "the chevron opens the cases");
    assert.ok(tools(element)!.classList.contains("open"));
    pressTool(tools(element)!.querySelector(".choices-toggle")!);
    assert.ok(popover(element).hidden, "and closes them");
    assert.equal(tools(element)?.dataset["toolsFor"], "latte.value.size.value", "staying with the selection");
    pressTool(tools(element)!.querySelector(".choices-toggle")!);
    assert.ok(!popover(element).hidden, "so the next press opens them again");
  });

  it("shows an unset property's tools once its field opens", async () => {
    const element = show(await fixture("adding"));
    element.selection = "plain.value";
    add(element, "plain.value", "size");
    assert.ok(tools(element)?.classList.contains("with-choices"), "with its field");
  });

  it("opens from its chevron, and picks with the pointer", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "base.value.size.value").click();
    pressTool(tools(element)!.querySelector(".choices-toggle")!);
    assert.equal(shownChoices(element).length, 4);
    assert.ok(tools(element)!.classList.contains("open"));
    choices(element)[1]!.click();
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "12" } } }]);
  });

  it("resets to the default from its row, and adds nothing from it on an unset property", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "big.value.size.value").click();
    press(field(element)!, "ArrowDown", { altKey: true });
    choices(element)[0]!.click();
    assert.deepEqual(edits, [{ key: "big.value.size", edit: { kind: "remove" } }]);
    add(element, "plain.value", "size");
    press(field(element)!, "ArrowDown", { altKey: true });
    assert.ok(choices(element)[0]!.classList.contains("current"), "an unset property reads its default");
    choices(element)[0]!.click();
    assert.equal(edits.length, 1, "nothing to add");
    assert.equal(field(element), null);
  });

  it("filters as the reader types, and takes what is typed past them", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    open.textContent = "1";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(shownChoices(element), ["Default 16", "sm 12", "base 16"], "typing opens the list, by value");
    open.textContent = "l";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(shownChoices(element), ["Default 16", "lg 20"], "and by label");
    open.textContent = "17";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(shownChoices(element), [], "none holds it");
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "17" } } }]);
  });

  it("closes the list with Escape before the field, and steps the number while it is closed", async () => {
    const element = show(await fixture("adding"));
    const { edits, lives } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    press(open, "ArrowDown", { altKey: true });
    press(open, "Escape");
    assert.ok(popover(element).hidden);
    assert.equal(field(element), open, "the field stays open");
    press(open, "ArrowUp");
    assert.equal(open.textContent, "17");
    press(open, "Escape");
    assert.equal(field(element), null);
    // The step went live, and Escape takes it back.
    assert.deepEqual(lives, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "17" } }, live: true }]);
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "16" } } }]);
  });

  it("lists a string's choices in one column when none has a label", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "base.value.tone.value").click();
    press(field(element)!, "ArrowDown", { altKey: true });
    assert.deepEqual(shownChoices(element), ["warm", "cool"]);
    assert.equal(popover(element).querySelector(".choices-list.labeled"), null);
    assert.ok(choices(element)[0]!.classList.contains("current"));
    choices(element)[1]!.click();
    assert.deepEqual(edits, [{ key: "base.value.tone.value", edit: { kind: "setValue", value: { kind: "string", value: "cool" } } }]);
  });

  it("lists a color's choices over its field", async () => {
    const source = [
      'import "@nx/visualizer"',
      "type Swatch = string",
      'visualizer Swatch = <ValueVisualizer format=color><ValueChoice value="#c8a27a" label="tan" /><ValueChoice value="#5a3a22" label="brown" /></ValueVisualizer>',
      'type Cup = { color:Swatch = "#ffffff" }',
      'let cup = <Cup color="#c8a27a" />',
      ""
    ].join("\n");
    const element = show(await treeOf([{ uri: "nx:///cup.nx", identity: "cup.nx", source }], { visualizers: { modules: [] } }));
    const { edits } = events(element);
    rendered(element, "cup.value.color.value").click();
    assert.ok(popover(element).classList.contains("with-choices"));
    assert.deepEqual(shownChoices(element), ["Default #ffffff", "tan #c8a27a", "brown #5a3a22"]);
    assert.ok(choices(element)[1]!.querySelector(".swatch"), "each with its swatch");
    const hex = root(element).querySelector<HTMLInputElement>(".popover-hex")!;
    press(hex, "ArrowDown");
    press(hex, "ArrowDown");
    press(hex, "ArrowDown");
    press(hex, "Enter");
    assert.deepEqual(edits, [{ key: "cup.value.color.value", edit: { kind: "setValue", value: { kind: "string", value: "#5a3a22" } } }]);
  });
});

/** Presses `lead` and drags it sideways through `to`, letting go at the last, as a scrub does. */
function scrub(lead: Element, to: readonly number[], init: { shiftKey?: boolean; altKey?: boolean; cancel?: boolean } = {}): void {
  const at = (type: string, clientX: number) =>
    lead.dispatchEvent(
      new window.MouseEvent(type, { bubbles: true, composed: true, cancelable: true, clientX, shiftKey: init.shiftKey === true, altKey: init.altKey === true })
    );
  at("pointerdown", 0);
  for (const x of to) {
    at("pointermove", x);
  }
  at(init.cancel === true ? "pointercancel" : "pointerup", to.at(-1) ?? 0);
}

/** The lead of the field of the property with `key`: its icon, short label or caption. */
function lead(element: NxViewerElement, key: string): HTMLElement {
  return rendered(element, key).querySelector<HTMLElement>(":scope > .field-lead")!;
}

describe("scrubbing", () => {
  it("changes a number as its lead is dragged sideways, live as it changes, and commits once on release", async () => {
    const element = show(await fixture("adding"));
    const { edits, lives } = events(element);
    const caption = lead(element, "base.value.size");
    assert.ok(caption.classList.contains("scrubbable"), "a number's lead scrubs");
    assert.ok(!lead(element, "base.value.tone").classList.contains("scrubbable"), "a string's does not");
    // Past the four pixels a press may wander, one step for every three from the press.
    scrub(caption, [4, 7, 10, 13]);
    assert.deepEqual(lives.map((live) => (live.edit as { value: { text: string } }).value.text), ["17", "18", "19", "20"]);
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "20" } } }]);
    assert.equal(field(element), null, "no field opens");
  });

  it("takes ten steps with Shift, a tenth of one with Alt, and keeps within the range", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    scrub(lead(element, "card.value.gap"), [4, 5], { shiftKey: true });
    assert.deepEqual(edits, [{ key: "card.value.gap.value", edit: { kind: "setValue", value: { kind: "number", text: "14" } } }]);
    scrub(lead(element, "card.value.padding"), [4, -400]);
    assert.deepEqual(edits[1], { key: "card.value.padding.value", edit: { kind: "setValue", value: { kind: "number", text: "0" } } }, "no lower than its min");
    const fine = show(await treeOf([{ uri: "nx:///fine.nx", identity: "fine.nx", source: "type Dot = { r:float64 = 1.0 }\nlet dot = <Dot r=1.0 />\n" }]));
    const fired = events(fine);
    scrub(lead(fine, "dot.value.r"), [4, 7], { altKey: true });
    assert.deepEqual(fired.edits, [{ key: "dot.value.r.value", edit: { kind: "setValue", value: { kind: "number", text: "1.2" } } }]);
  });

  it("steps a whole number by at least one with Alt, and fires nothing before the first step", async () => {
    const whole = show(await treeOf([{ uri: "nx:///whole.nx", identity: "whole.nx", source: "type Dot = { count:int = 3 }\nlet dot = <Dot count=3 />\n" }]));
    const { edits, lives } = events(whole);
    scrub(lead(whole, "dot.value.count"), [4, 7], { altKey: true });
    assert.deepEqual(lives.map((live) => (live.edit as { value: { text: string } }).value.text), ["4", "5"]);
    assert.deepEqual(edits, [{ key: "dot.value.count.value", edit: { kind: "setValue", value: { kind: "number", text: "5" } } }]);
  });

  it("focuses the field on a press that moves less than four pixels", async () => {
    const element = show(await fixture("adding"));
    const { edits, lives } = events(element);
    scrub(lead(element, "base.value.size"), [2]);
    assert.ok(field(element), "the field opens");
    assert.equal(field(element)!.textContent, "16");
    assert.equal(element.selection, "base.value.size", "and its property is selected");
    assert.deepEqual([edits, lives], [[], []]);
  });

  it("puts the number back when the drag is cancelled", async () => {
    const element = show(await fixture("adding"));
    const { edits, lives } = events(element);
    scrub(lead(element, "base.value.size"), [4, 7, 10], { cancel: true });
    assert.equal(lives.length, 3);
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: { kind: "setValue", value: { kind: "number", text: "16" } } }], "the live edits end");
    assert.equal(rendered(element, "base.value.size.value").textContent, "16");
  });

  it("scrubs an unset number from its default, adding it", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    add(element, "latte.value", "shots");
    scrub(unset(element, "latte.value")[0]!.querySelector(".field-lead")!, [4, 5]);
    assert.equal(field(element)!.textContent, "2");
    press(field(element)!, "Enter");
    assert.deepEqual(edits, [{ key: "latte.value", edit: { kind: "addProperty", name: "shots", value: { kind: "number", text: "2" } } }]);
  });

  it("fills an open field from a drag, which commits on Enter", async () => {
    const element = show(await fixture("adding"));
    const { edits } = events(element);
    rendered(element, "card.value.count.value").click();
    scrub(lead(element, "card.value.count"), [4, 7]);
    assert.equal(field(element)!.textContent, "4");
    assert.deepEqual(edits, []);
    press(field(element)!, "Enter");
    assert.deepEqual(edits, [{ key: "card.value.count.value", edit: { kind: "setValue", value: { kind: "number", text: "4" } } }]);
  });

  it("shows no steppers", async () => {
    const element = show(await fixture("adding"));
    element.selection = "card.value.padding";
    rendered(element, "card.value.padding.value").click();
    assert.equal(root(element).querySelector(".stepper"), null);
  });
});

describe("bindings and other elements", () => {
  it("edits no reference, to a named value, a parameter or a loop variable", async () => {
    const { tree, text } = await fixture("bindings");
    const targets = editTargets(indexTree(tree, text));
    assert.equal(targets.get("banded.value.color.value"), undefined, "a let's member");
    assert.equal(targets.get("tinted.value.color.value"), undefined, "a let");
    assert.equal(targets.get("Special.body.name.value"), undefined, "a component's parameter");
    assert.equal(targets.get("menu.body[0].size.value"), undefined, "a loop variable");
  });

  it("opens Source for a binding or a reference, never an editor", async () => {
    const element = show(await fixture("bindings"));
    const { edits, opens } = events(element);
    const name = rendered(element, "Special.body.name.value");
    assert.ok(!name.classList.contains("editable-value"));
    name.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    const tint = rendered(element, "tinted.value.color.value");
    assert.ok(!tint.classList.contains("editable-value"));
    tint.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
    assert.deepEqual(opens.map((open) => open.key), ["Special.body.name.value", "tinted.value.color.value"]);
    assert.deepEqual(edits, []);
  });

  it("edits every integer and float type NX has, and its one boolean", async () => {
    const { tree, text } = await fixture("bindings");
    const index = indexTree(tree, text);
    assert.equal(editTargets(index).get("banded.value.big.value")?.kind, "number", "an int64");
    const listed = unwrittenProperties(index, index.byKey.get("banded.value")!).map(
      (entry) => `${entry.property.name}:${entry.editor?.kind ?? "-"}`
    );
    assert.deepEqual(listed, ["size:case", "few:number", "iced:boolean", "extra:case"]);
  });

  it("counts a property written under a condition as written", async () => {
    const { tree, text } = await fixture("bindings");
    const index = indexTree(tree, text);
    const names = unwrittenProperties(index, index.byKey.get("sometimes.value")!).map((entry) => entry.property.name);
    assert.ok(!names.includes("iced"), names.join(" "));
  });

  it("reads a value under a condition with its property's format and card", async () => {
    const { tree, text } = await fixture("bindings");
    const index = indexTree(tree, text);
    assert.equal(editTargets(index).get("tagged.value.if[0].then.tint.value")?.kind, "color");
    assert.equal(editTargets(index).get("tagged.value.if[0].then.label.value")?.kind, "text");
    const card = cardOf(index, index.byKey.get("tagged.value.if[0].then.tint")!);
    assert.equal(card?.signature, "(property) tint?: string");
  });

  it("offers a union case's element the properties it does not write", async () => {
    const element = show(await fixture("bindings"));
    const { edits } = events(element);
    element.selection = "promo.value";
    unsetMark(element, "promo.value")!.click();
    assert.deepEqual(unsetRows(element).map(reads), ["Pumps 1"]);
    unsetRows(element)[0]!.click();
    const open = field(element)!;
    open.textContent = "2";
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "promo.value", edit: { kind: "addProperty", name: "pumps", value: { kind: "number", text: "2" } } }]);
  });

  it("bounds nothing with an empty range", () => {
    const hints = { min: 10, max: 0 };
    assert.equal(rangeProblem("5", hints), undefined);
    assert.equal(rangeProblem("20", hints), undefined);
  });
});

describe("live edits", () => {
  const cup = async () => {
    const source = [
      'import "@nx/visualizer"',
      "type Swatch = string",
      "visualizer Swatch = <ValueVisualizer format=color />",
      'type Cup = { color:Swatch = "#ffffff" }',
      'let cup = <Cup color="#c8a27a" />',
      ""
    ].join("\n");
    return treeOf([{ uri: "nx:///cup.nx", identity: "cup.nx", source }], { visualizers: { modules: [] } });
  };
  const color = (value: string) => ({ kind: "setValue", value: { kind: "string", value } });
  const number = (text: string) => ({ kind: "setValue", value: { kind: "number", text } });

  it("goes live with each step of an open field's arrow keys, and commits on Enter", async () => {
    const element = show(await fixture("adding"));
    const { edits, lives } = events(element);
    rendered(element, "card.value.gap.value").click();
    const open = field(element)!;
    press(open, "ArrowUp");
    press(open, "ArrowUp");
    assert.deepEqual(lives.map((detail) => detail.edit), [number("5"), number("6")]);
    assert.ok(lives.every((detail) => detail.live === true && detail.key === "card.value.gap.value"));
    assert.deepEqual(edits, []);
    press(open, "Enter");
    assert.deepEqual(edits, [{ key: "card.value.gap.value", edit: number("6") }]);
  });

  it("goes live with a typed entry once typing pauses, and never with one it cannot take", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const element = show(await fixture("adding"));
    const { lives } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    for (const text of ["2", "24"]) {
      open.textContent = text;
      open.dispatchEvent(new window.Event("input", { bubbles: true }));
      t.mock.timers.tick(100);
    }
    assert.equal(lives.length, 0, "not while typing");
    t.mock.timers.tick(200);
    assert.deepEqual(lives.map((detail) => detail.edit), [number("24")]);
    open.textContent = "24px";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    t.mock.timers.tick(1000);
    assert.equal(lives.length, 1, "an entry it cannot take waits");
  });

  it("goes live with every keystroke when the host sets no typing delay", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const element = show(await fixture("adding"));
    assert.equal(element.liveTypingDelay, 300, "300 ms by default");
    element.liveTypingDelay = 0;
    const { edits, lives } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    for (const text of ["2", "24"]) {
      open.textContent = text;
      open.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    assert.deepEqual(lives.map((detail) => detail.edit), [number("2"), number("24")]);
    assert.deepEqual(edits, []);
    assert.throws(() => {
      element.liveTypingDelay = -1;
    }, RangeError);
    assert.equal(element.liveTypingDelay, 0);
  });

  it("with no typing delay and a host that draws on each live edit, Escape still takes the change back", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const item = await fixture("adding");
    const element = show(item);
    element.liveTypingDelay = 0;
    const { edits, lives } = events(element);
    // The host draws again as it handles each edit, before the viewer goes on.
    element.addEventListener("nx-edit", () => {
      element.tree = structuredClone(item.tree);
    });
    rendered(element, "base.value.size.value").click();
    for (const text of ["2", "24"]) {
      const open = field(element)!;
      open.textContent = text;
      open.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    assert.deepEqual(lives.map((detail) => detail.edit), [number("2"), number("24")]);
    assert.equal(field(element)?.textContent, "24", "the field opened again holds what was typed");
    press(field(element)!, "Escape");
    assert.equal(field(element), null, "Escape closes the field");
    assert.deepEqual(edits, [{ key: "base.value.size.value", edit: number("16") }], "and takes the change back once");
    assert.equal(lives.length, 2, "with nothing more going live");
  });

  it("goes live with a composed entry once it is composed, not while composing", async () => {
    const element = show(await fixture("adding"));
    element.liveTypingDelay = 0;
    const { lives } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    open.textContent = "2";
    open.dispatchEvent(new window.InputEvent("input", { bubbles: true, isComposing: true }));
    assert.equal(lives.length, 0, "not while composing");
    open.dispatchEvent(new window.Event("compositionend", { bubbles: true }));
    assert.deepEqual(lives.map((detail) => detail.edit), [number("2")]);
  });

  it("holds a typed entry waiting to go live while a composition starts", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const element = show(await fixture("adding"));
    const { lives } = events(element);
    rendered(element, "base.value.size.value").click();
    const open = field(element)!;
    open.textContent = "5";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    t.mock.timers.tick(100);
    open.dispatchEvent(new window.Event("compositionstart", { bubbles: true }));
    open.textContent = "52";
    open.dispatchEvent(new window.InputEvent("input", { bubbles: true, isComposing: true }));
    t.mock.timers.tick(1000);
    assert.equal(lives.length, 0, "nothing goes live while composing");
    open.dispatchEvent(new window.Event("compositionend", { bubbles: true }));
    t.mock.timers.tick(300);
    assert.deepEqual(lives.map((detail) => detail.edit), [number("52")]);
  });

  it("puts back the default typing delay for undefined, and refuses one no timer can wait", async () => {
    const element = show(await fixture("adding"));
    element.liveTypingDelay = 0;
    element.liveTypingDelay = undefined;
    assert.equal(element.liveTypingDelay, 300);
    for (const delay of [Number.NaN, Infinity, -1, 2 ** 31]) {
      assert.throws(() => {
        element.liveTypingDelay = delay;
      }, RangeError);
    }
    assert.equal(element.liveTypingDelay, 300);
  });

  it("goes live as the color picker moves, and takes it back on Escape", async () => {
    const element = show(await cup());
    const { edits, lives } = events(element);
    rendered(element, "cup.value.color.value").click();
    const picker = popover(element).querySelector<HTMLInputElement>(".popover-picker")!;
    for (const value of ["#112233", "#445566"]) {
      picker.value = value;
      picker.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    assert.deepEqual(lives.map((detail) => detail.edit), [color("#112233"), color("#445566")]);
    press(popover(element).querySelector(".popover-hex")!, "Escape");
    assert.deepEqual(edits, [{ key: "cup.value.color.value", edit: color("#c8a27a") }]);
  });

  it("keeps the color popover's picker in the page through the trees its live edits bring", async () => {
    const element = show(await cup());
    const { edits, lives } = events(element);
    rendered(element, "cup.value.color.value").click();
    const picker = popover(element).querySelector<HTMLInputElement>(".popover-picker")!;
    picker.value = "#112233";
    picker.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.equal(lives.length, 1);
    const tree = element.tree;
    element.tree = undefined;
    element.tree = tree;
    assert.ok(!popover(element).hidden, "still open");
    assert.equal(popover(element).querySelector(".popover-picker"), picker, "the same picker, which the browser keeps open");
    assert.ok(picker.isConnected);
    picker.value = "#445566";
    picker.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.deepEqual(lives.map((detail) => detail.edit), [color("#112233"), color("#445566")], "each move once");
    picker.dispatchEvent(new window.Event("change", { bubbles: true }));
    assert.deepEqual(edits, [{ key: "cup.value.color.value", edit: color("#445566") }]);
  });

  it("commits a color when its popover is left for something else", async () => {
    const element = show(await cup());
    const { edits } = events(element);
    rendered(element, "cup.value.color.value").click();
    const picker = popover(element).querySelector<HTMLInputElement>(".popover-picker")!;
    picker.value = "#112233";
    picker.dispatchEvent(new window.Event("input", { bubbles: true }));
    document.body.dispatchEvent(new window.MouseEvent("pointerdown", { bubbles: true, composed: true }));
    assert.deepEqual(edits, [{ key: "cup.value.color.value", edit: color("#112233") }]);
    assert.ok(popover(element).hidden);
  });

});

describe("selection as editors open, and gestures the reader moves on from", () => {
  it("keeps an element selected when the field of a property it does not write opens", async () => {
    const element = show(await fixture("adding"));
    element.selection = "plain.value";
    add(element, "plain.value", "size");
    assert.ok(field(element), "the field opens");
    assert.equal(element.selection, "plain.value", "the element stays selected");
  });

  it("keeps a property selected when Enter opens its value, and Escape leaves it selected", async () => {
    const element = show(await fixture("adding"));
    element.selection = "latte.value.name";
    press(body(element), "Enter");
    const open = field(element);
    assert.ok(open, "an editor opens");
    assert.equal(element.selection, "latte.value.name");
    press(open, "Escape");
    assert.equal(element.selection, "latte.value.name", "Escape keeps the selection");
  });

  it("keeps a double-click's word selected", async (t) => {
    const selection = fakeSelection(t);
    const element = show(await fixture("adding"));
    const name = rendered(element, "base.value.size").querySelector<HTMLElement>(".field-lead")!;
    selection.selectAllChildren(name);
    name.dispatchEvent(new window.MouseEvent("click", { bubbles: true, composed: true, detail: 2 }));
    assert.equal(selection.isCollapsed, false, "the word stays selected");
    assert.notEqual(element.selection, "base.value.size", "and nothing is chosen");
  });

  it("keeps the selected unit when Space toggles its boolean", async () => {
    const element = show(await fixture("editing"));
    element.selection = "latte.value";
    press(body(element), " ");
    assert.equal(element.selection, "latte.value");
  });
});

describe("typed color editors", () => {
  const fromSource = (source: string) => treeOf([{ uri: "nx:///typed-colors.nx", identity: "typed-colors.nx", source }], { visualizers: { modules: [] } });
  it("does not quantize or emit edits when a native picker is opened and dismissed", async () => {
    const item = await fromSource("let accent = #f008\n");
    const node = item.tree.nodes.find(node => node.value === "#f008")!;
    const element = show(item);
    const { edits, lives } = events(element);
    rendered(element,node.key).click();
    assert.ok(popover(element).querySelector(".popover-alpha"));
    press(popover(element).querySelector(".popover-hex")!,"Escape");
    assert.deepEqual(edits,[]);
    assert.deepEqual(lives,[]);
  });
  it("commits native alpha explicitly and leaves computed colors read-only", async () => {
    const item = await fromSource('import "@nx/color" as c\nlet accent = #33669980\nlet calculated = { c.withAlpha(accent,0.5) }\n');
    const node = item.tree.nodes.find(node => node.value === "#33669980")!;
    const element = show(item);
    const { edits } = events(element);
    rendered(element,node.key).click();
    const alpha=popover(element).querySelector<HTMLInputElement>(".popover-alpha")!;
    assert.equal(alpha.value,"50","opacity reads as a whole percent");
    assert.equal(popover(element).querySelector<HTMLInputElement>(".popover-hex")!.value,"#336699","the hex shows the color alone");
    alpha.value="25";
    alpha.dispatchEvent(new window.Event("change",{bubbles:true}));
    assert.deepEqual(edits,[{key:node.key,edit:{kind:"setValue",value:{kind:"color",text:"#33669940"}}}]);
    const targets=editTargets(indexTree(item.tree,item.text));
    const computed=item.tree.nodes.find(node=>node.role==="call")!;
    assert.equal(targets.has(computed.key),false);
  });
  it("commits a new hex with the opacity beside it, and a color left as it opened unchanged", async () => {
    const item = await fromSource("let accent = #f008\n");
    const node = item.tree.nodes.find(node => node.value === "#f008")!;
    const element = show(item);
    const { edits } = events(element);
    rendered(element,node.key).click();
    const hex=popover(element).querySelector<HTMLInputElement>(".popover-hex")!;
    assert.equal(hex.value,"#ff0000");
    press(hex,"Enter");
    assert.deepEqual(edits,[],"a percent that rounds the alpha writes nothing");
    rendered(element,node.key).click();
    const again=popover(element).querySelector<HTMLInputElement>(".popover-hex")!;
    again.value="#00ff00";
    again.dispatchEvent(new window.Event("input",{bubbles:true}));
    press(again,"Enter");
    assert.deepEqual(edits,[{key:node.key,edit:{kind:"setValue",value:{kind:"color",text:"#00ff0087"}}}]);
  });
  it("keeps legacy CSS string color editors free of the typed alpha control", async () => {
    const item=await fromSource('import "@nx/visualizer"\ntype Swatch = string\nvisualizer Swatch = <ValueVisualizer format=color/>\nlet accent:Swatch = "rgba(0, 0, 0, 0.5)"\n');
    const node=item.tree.nodes.find(node=>node.role==="literal" && node.value?.includes("rgba"))!;
    const element=show(item);
    const { edits }=events(element);
    rendered(element,node.key).click();
    assert.equal(popover(element).querySelector(".popover-alpha"),null);
    assert.equal(popover(element).querySelector<HTMLInputElement>(".popover-hex")!.value,"rgba(0, 0, 0, 0.5)");
    press(popover(element).querySelector(".popover-hex")!,"Escape");
    assert.deepEqual(edits,[]);
  });
});

describe("colors in an inspector", () => {
  const fill = async () => {
    const item = await treeOf([{ uri: "nx:///fill.nx", identity: "fill.nx", source: "type Fill = { tint:color }\nlet fill = <Fill tint=#33669980 />\n" }]);
    const node = item.tree.nodes.find((node) => node.value === "#33669980")!;
    const element = show(item);
    return { element, key: node.key, value: () => rendered(element, node.key) };
  };
  const color = (text: string) => ({ kind: "setValue", value: { kind: "color", text } });

  it("reads a color in its parts, a six-digit hex and its opacity in percent", async () => {
    const { value } = await fill();
    assert.ok(value().closest(".inspector"), "in its element's inspector");
    assert.equal(value().querySelector(".color-hex")?.textContent, "#336699");
    assert.equal(value().querySelector(".opacity-value")?.textContent, "50");
    assert.equal(value().querySelector(".opacity-unit")?.textContent, "%");
    assert.ok(value().querySelector(":scope > .swatch"));
  });

  it("reads a shorthand color's hex in six digits", async () => {
    for (const [written, hex, percent] of [["#abc", "#aabbcc", "100"], ["#abcd", "#aabbcc", "87"]] as const) {
      const item = await treeOf([{ uri: "nx:///short.nx", identity: "short.nx", source: `type Fill = { tint:color }\nlet fill = <Fill tint=${written} />\n` }]);
      const node = item.tree.nodes.find((node) => node.value === written)!;
      const element = show(item);
      const value = rendered(element, node.key);
      assert.equal(value.querySelector(".color-hex")?.textContent, hex, written);
      assert.equal(value.querySelector(".opacity-value")?.textContent, percent, written);
    }
  });

  it("edits the hex in place, keeping the opacity, and the opacity, keeping the hex", async () => {
    const { element, key, value } = await fill();
    const { edits } = events(element);
    value().querySelector<HTMLElement>(".color-hex")!.click();
    let open = field(element)!;
    assert.equal(open.textContent, "#336699");
    open.textContent = "#ff0000";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(open, "Enter");
    assert.deepEqual(edits, [{ key, edit: color("#ff000080") }]);
    value().querySelector<HTMLElement>(".opacity-value")!.click();
    open = field(element)!;
    assert.equal(open.textContent, "50");
    press(open, "Enter");
    assert.equal(edits.length, 1, "an opacity left as it opened writes nothing");
    value().querySelector<HTMLElement>(".opacity-value")!.click();
    open = field(element)!;
    open.textContent = "25";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    press(open, "Enter");
    assert.deepEqual(edits.at(-1), { key, edit: color("#ff000040") }, "on the hex it committed");
  });

  it("opens a color's hex with no typing delay and fires nothing until it is typed in", async () => {
    const { element, value } = await fill();
    element.liveTypingDelay = 0;
    const { edits, lives } = events(element);
    value().querySelector<HTMLElement>(".color-hex")!.click();
    press(field(element)!, "Escape");
    assert.deepEqual([edits, lives], [[], []]);
  });

  it("opens the color picker from the swatch, live as it moves, committing once", async () => {
    const { element, key, value } = await fill();
    const { edits, lives } = events(element);
    const swatch = value().querySelector<HTMLElement>(":scope > .swatch")!;
    const rect = (left: number, top: number, width: number, height: number) => () =>
      ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) }) as DOMRect;
    // Where the swatch is, so the picker opens there (over it, not under it as a 1px box).
    swatch.getBoundingClientRect = rect(140, 90, 12, 12);
    root(element).querySelector<HTMLElement>(".frame")!.getBoundingClientRect = rect(100, 50, 600, 400);
    swatch.click();
    assert.equal(popover(element).hidden || !popover(element).isConnected || popover(element).querySelector(".popover-hex") === null, true, "no popover");
    const picker = root(element).querySelector<HTMLInputElement>(".swatch-picker")!;
    assert.equal(picker.value, "#336699");
    assert.deepEqual(
      [picker.style.left, picker.style.top, picker.style.width, picker.style.height],
      ["40px", "40px", "12px", "12px"],
    );
    for (const next of ["#112233", "#445566"]) {
      picker.value = next;
      picker.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    assert.deepEqual(lives.map((detail) => detail.edit), [color("#11223380"), color("#44556680")]);
    picker.dispatchEvent(new window.Event("change", { bubbles: true }));
    assert.deepEqual(edits, [{ key, edit: color("#44556680") }]);
    assert.equal(root(element).querySelector(".swatch-picker"), null, "the picker goes once closed");
  });

  it("scrubs the opacity as its percent sign is dragged, committing once on release", async () => {
    const { element, key, value } = await fill();
    const { edits, lives } = events(element);
    scrub(value().querySelector(".opacity-unit")!, [2, 6, 30]);
    assert.deepEqual(lives.map((detail) => detail.edit), [color("#33669985"), color("#33669999")], "once past a few pixels");
    assert.deepEqual(edits, [{ key, edit: color("#33669999") }]);
    scrub(value().querySelector(".opacity-unit")!, [-3000]);
    assert.deepEqual(edits.at(-1), { key, edit: color("#33669900") }, "no less than none");
  });
});

describe("color editor revisions", () => {
  it("ignores a detached alpha control after the document tree changes", async () => {
    const before=await treeOf([{uri:"nx:///revision.nx",identity:"revision.nx",source:"let accent = #33669980\n"}]);
    const element=show(before);
    const {edits}=events(element);
    const node=before.tree.nodes.find(node=>node.value==="#33669980")!;
    rendered(element,node.key).click();
    const old=popover(element).querySelector<HTMLInputElement>(".popover-alpha")!;
    const after=await treeOf([{uri:"nx:///revision.nx",identity:"revision.nx",source:"let accent = #abcdef80\n"}]);
    element.tree=undefined;
    element.text=after.text;
    element.tree=after.tree;
    old.value="0";
    old.dispatchEvent(new window.Event("change",{bubbles:true}));
    assert.deepEqual(edits,[]);
  });
});

/** Types `entry` in the open field of `element` and presses Enter. */
function enter(element: NxViewerElement, entry: string): void {
  const input = field(element)!;
  input.textContent = entry;
  input.dispatchEvent(new window.Event("input", { bubbles: true }));
  press(input, "Enter");
}

function note(element: NxViewerElement): string | null | undefined {
  return root(element).querySelector(".edit-problem")?.textContent;
}

describe("value constraints", () => {
  it("edits a constrained number as a number, through an alias and in a let, with its bounds", async () => {
    const { tree, text } = await fixture("constraints");
    const index = indexTree(tree, text);
    const targets = editTargets(index);
    assert.equal(targets.get("paint.value.opacity.value")?.kind, "number");
    assert.deepEqual(targets.get("paint.value.opacity.value")?.hints, { min: 0, max: 1, step: 0.1 });
    assert.deepEqual(targets.get("paint.value.layer.value")?.hints, { min: 0, max: 1, step: 0.1, maxExclusive: true });
    assert.deepEqual(targets.get("paint.value.weight.value")?.hints, { min: 0, minExclusive: true });
    assert.deepEqual(targets.get("paint.value.columns.value")?.hints, { min: 1, max: 12, integer: true }, "an integer steps by one");
    assert.deepEqual(targets.get("half.value")?.hints, { min: 0, max: 1, step: 0.1, maxExclusive: true });
    assert.deepEqual(
      targets.get("paint.value.dim.value")?.hints,
      { min: 0, max: 1, step: 0.1 },
      "the step comes from the range the hint narrows to, not the constraint's"
    );
    // Hints alone, or over a constraint with one end, step by the same rule.
    assert.deepEqual(targets.get("paint.value.plain.value")?.hints, { min: 0, max: 1, step: 0.1 });
    assert.deepEqual(targets.get("paint.value.upper.value")?.hints, { min: 0, max: 1, step: 0.1 });
    const extra = unwrittenProperties(index, index.byKey.get("paint.value")!).find((entry) => entry.property.name === "extra");
    assert.equal(extra?.editor?.kind, "number");
    assert.deepEqual(extra?.hints, { min: 1, max: 10, integer: true });
  });

  it("steps up to an inclusive end and stays there", async () => {
    const element = show(await fixture("constraints"));
    rendered(element, "paint.value.opacity.value").click();
    const open = field(element)!;
    press(open, "ArrowUp");
    assert.equal(open.textContent, "1.0");
    press(open, "ArrowUp");
    assert.equal(open.textContent, "1.0", "kept at the end");
  });

  it("does not step onto an exclusive end", async () => {
    const element = show(await fixture("constraints"));
    rendered(element, "paint.value.layer.value").click();
    const open = field(element)!;
    open.textContent = "0.95";
    press(open, "ArrowUp");
    assert.equal(open.textContent, "0.95", "1.0 is past the end, so the value stays");
    press(open, "ArrowDown");
    assert.equal(open.textContent, "0.85");
  });

  it("keeps a number outside its constraint in the field with a note", async () => {
    const element = show(await fixture("constraints"));
    const { edits } = events(element);
    rendered(element, "paint.value.opacity.value").click();
    enter(element, "1.5");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "At most 1");
    press(field(element)!, "Escape");
    rendered(element, "paint.value.weight.value").click();
    enter(element, "0");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "Above 0");
    press(field(element)!, "Escape");
    rendered(element, "paint.value.layer.value").click();
    enter(element, "1");
    assert.equal(note(element), "Below 1");
    enter(element, "0.75");
    assert.deepEqual(edits, [{ key: "paint.value.layer.value", edit: { kind: "setValue", value: { kind: "number", text: "0.75" } } }]);
  });

  it("compares a float32 with its bounds as a float32, and shows them as written", async () => {
    const { tree, text } = await fixture("constraints");
    assert.deepEqual(editTargets(indexTree(tree, text)).get("paint.value.fine.value")?.hints, {
      max: 0.1,
      maxExclusive: true,
      float32: true
    });
    const element = show(await fixture("constraints"));
    const { edits } = events(element);
    rendered(element, "paint.value.fine.value").click();
    // `0.1` rounds to the bound itself as a float32, so it is not below it.
    enter(element, "0.1");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "Below 0.1");
    enter(element, "0.09");
    assert.deepEqual(edits, [{ key: "paint.value.fine.value", edit: { kind: "setValue", value: { kind: "number", text: "0.09" } } }]);
  });

  it("lets a hint narrow the constraint but not widen it", async () => {
    const element = show(await fixture("constraints"));
    rendered(element, "paint.value.columns.value").click();
    enter(element, "20");
    assert.equal(note(element), "At most 12");
    press(field(element)!, "Escape");
    rendered(element, "paint.value.wide.value").click();
    enter(element, "1500");
    assert.equal(note(element), "At most 1000");
    press(field(element)!, "Escape");
    rendered(element, "paint.value.apart.value").click();
    enter(element, "1500");
    assert.equal(note(element), "At most 1000", "a hint range that misses the constraint is ignored");
  });

  it("refuses a choice outside the constraint", async () => {
    const element = show(await fixture("constraints"));
    const { edits } = events(element);
    rendered(element, "paint.value.size.value").click();
    const open = field(element)!;
    press(open, "ArrowDown", { altKey: true });
    choices(element).find((row) => row.dataset["value"] === "50")!.click();
    assert.deepEqual(edits, []);
    assert.equal(note(element), "At most 10");
  });
});

describe("numbers with a unit", () => {
  /** What the open field reads, with the suffix shown beside it. */
  function reads(element: NxViewerElement): string {
    const open = field(element)!;
    const unit = open.nextElementSibling as HTMLElement | null;
    return `${open.textContent}|${unit?.className === "number-unit" && !unit.hidden ? unit.textContent : ""}`;
  }

  /** The number edits fired, as their text. */
  function written(edits: readonly NxEditDetail[]): string[] {
    return edits.map(({ edit }) => (edit.kind !== "remove" && "value" in edit && edit.value.kind === "number" ? edit.value.text : edit.kind));
  }

  it("opens on the number with its suffix beside it, and writes the same suffix back", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.opacity.value").click();
    assert.equal(reads(element), "85|%");
    assert.equal(field(element)!.getAttribute("aria-label"), "opacity (%)");
    enter(element, "60");
    assert.deepEqual(edits, [{ key: "card.value.opacity.value", edit: { kind: "setValue", value: { kind: "number", text: "60%" } } }]);
    assert.match(rendered(element, "card.value.opacity.value").textContent ?? "", /60%/);
    rendered(element, "card.value.count.value").click();
    assert.equal(reads(element), "3|");
  });

  it("takes a percentage only where the type lists it", async () => {
    const source = "type Offset = { x: float64 }\nlet offset = <Offset x=10 />\n";
    const element = show(await treeOf([{ uri: "nx:///offset.nx", identity: "offset.nx", source }], { visualizers: { modules: [] } }));
    const { edits } = events(element);
    rendered(element, "offset.value.x.value").click();
    enter(element, "50%");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "Not a number");
  });

  it("changes nothing when the number is left as it was", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.opacity.value").click();
    press(field(element)!, "Enter");
    assert.deepEqual(edits, []);
    assert.match(rendered(element, "card.value.opacity.value").textContent ?? "", /85%/);
  });

  it("steps a percentage through the constraint's range, in percent", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.opacity.value").click();
    const open = field(element)!;
    press(open, "ArrowUp");
    assert.equal(reads(element), "95|%");
    press(open, "ArrowUp");
    assert.equal(reads(element), "100|%");
    press(open, "Enter");
    assert.deepEqual(written(edits), ["100%"]);
  });

  it("notes a range in the written unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.opacity.value").click();
    enter(element, "150");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "At most 100%");
    enter(element, "1.5");
    assert.deepEqual(written(edits), ["1.5%"], "a number typed alone keeps the suffix");
  });

  it("divides a step hint by the unit's factor", async () => {
    const element = show(await fixture("units"));
    rendered(element, "card.value.delay.value").click();
    press(field(element)!, "ArrowUp");
    assert.equal(reads(element), "1.6|s");
    press(field(element)!, "ArrowDown", { shiftKey: true });
    assert.equal(reads(element), "0.6|s");
  });

  it("takes another suffix the type accepts, and no other", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.delay.value").click();
    const open = field(element)!;
    enter(element, "20px");
    assert.deepEqual(edits, []);
    assert.equal(note(element), "Takes ms or s");
    open.textContent = "250ms";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    assert.equal(reads(element), "250ms|", "the entry's own suffix is the one it has");
    press(open, "ArrowUp");
    assert.equal(reads(element), "350ms|", "stepped in its own unit");
    press(open, "Enter");
    assert.deepEqual(written(edits), ["350ms"]);
    rendered(element, "card.value.count.value").click();
    enter(element, "3px");
    assert.equal(note(element), "Not a number");
  });

  it("lets a number written plainly take a unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "plain.value.delay.value").click();
    enter(element, "2s");
    rendered(element, "plain.value.opacity.value").click();
    enter(element, "0.4");
    assert.deepEqual(written(edits), ["2s", "0.4"]);
  });

  it("bounds a number at a union by its case's field, and takes any case's unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.width.value").click();
    assert.equal(reads(element), "50|%");
    enter(element, "101");
    assert.equal(note(element), "At most 100%");
    enter(element, "-1px");
    assert.equal(note(element), "At least 0px");
    enter(element, "101px");
    // Through an alias of the union too.
    rendered(element, "card.value.height.value").click();
    press(field(element)!, "ArrowUp");
    assert.equal(reads(element), "13|px");
    press(field(element)!, "Enter");
    assert.deepEqual(written(edits), ["101px", "13px"]);
  });

  it("edits an item of a list in its unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.steps.value[1]").click();
    assert.equal(reads(element), "2|s");
    enter(element, "3");
    assert.deepEqual(edits, [{ key: "card.value.steps.value[1]", edit: { kind: "setValue", value: { kind: "number", text: "3s" } } }]);
  });

  it("steps a whole number's unit by one, and a float32 between its bounds as written", async () => {
    const element = show(await fixture("units"));
    rendered(element, "card.value.hours.value").click();
    press(field(element)!, "ArrowUp");
    assert.equal(reads(element), "3|day");
    press(field(element)!, "Escape");
    rendered(element, "card.value.fine.value").click();
    enter(element, "71");
    assert.equal(note(element), "At most 70%");
    enter(element, "9");
    assert.equal(note(element), "At least 10%");
  });

  it("offers choices in the value's own unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    rendered(element, "card.value.fade.value").click();
    press(field(element)!, "ArrowDown", { altKey: true });
    const rows = choices(element);
    assert.deepEqual(rows.map((row) => row.dataset["value"]), ["1.5s", "0.25s"]);
    assert.ok(rows[1]!.classList.contains("current"), "0.25s is the 250 of its row");
    rows[0]!.click();
    assert.deepEqual(written(edits), ["1.5s"]);
  });

  it("opens an unwritten property on its default, unit and all", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    add(element, "card.value", "dim");
    assert.equal(reads(element), "50|%");
    press(field(element)!, "ArrowUp");
    press(field(element)!, "Enter");
    assert.deepEqual(edits, [
      { key: "card.value", edit: { kind: "addProperty", name: "dim", value: { kind: "number", text: "60%" } } }
    ]);
  });

  it("scrubs in the written unit", async () => {
    const element = show(await fixture("units"));
    const { edits } = events(element);
    const caption = lead(element, "card.value.delay");
    scrub(caption, [4, 7]);
    assert.equal(written(edits).at(-1), "1.7s");
  });

  it("keeps an entry and its suffix when the reading is drawn again", async () => {
    const shown = await fixture("units");
    const element = show(shown);
    rendered(element, "card.value.delay.value").click();
    const open = field(element)!;
    open.textContent = "2.5";
    open.dispatchEvent(new window.Event("input", { bubbles: true }));
    element.tree = structuredClone(shown.tree);
    assert.equal(reads(element), "2.5|s");
  });
});

describe("a unit the type needs", () => {
  const source = `import "@nx/visualizer"

type Spacing = float64 units { px }
type Duration = float64 where >= 0.0 units { s=1000  ms }
type Turn = float64 units { turn=360  grade=0.9 }
type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }
type Hide = | never | implicit after { delay: Duration }
type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }

type Card = {
  padding?: Spacing
  delay?: Duration
  opacity?: Opacity
  rate?: Percentage
  off?: Percentage
  angle?: Turn
  hide?: Hide
  len?: Len
  gap: Spacing = 0
  wait: Duration = 1.5s
}

visualizer Card = <ElementVisualizer>
  <PropertyVisualizer property=rate>
    <ValueChoice value=0.5 label="Half" />
  </PropertyVisualizer>
  <PropertyVisualizer property=angle>
    <ValueChoice value=90 label="Right" />
    <ValueChoice value=100 label="Inexact" />
  </PropertyVisualizer>
</ElementVisualizer>

let card = <Card />

let plain = <Card padding=8 delay=250 rate=0.2 off=0 angle=100 hide=250 len=0.2 />
`;

  const shown = async (): Promise<NxViewerElement> =>
    show(await treeOf([{ uri: "nx:///needed.nx", identity: "needed.nx", source }], { visualizers: { modules: [] } }));

  function reads(element: NxViewerElement): string {
    const open = field(element)!;
    const unit = open.nextElementSibling as HTMLElement | null;
    return `${open.textContent}|${unit?.className === "number-unit" && !unit.hidden ? unit.textContent : ""}`;
  }

  /** Opens the value `key`, or adds the property `name` of `card`, and types `entry`. */
  async function typed(open: { key: string } | { name: string }, entry: string): Promise<{ opened: string; text?: string; problem?: string | null | undefined }> {
    const element = await shown();
    const { edits } = events(element);
    if ("key" in open) {
      rendered(element, `plain.value.${open.key}.value`).click();
    } else {
      add(element, "card.value", open.name);
    }
    const opened = reads(element);
    enter(element, entry);
    const edit = edits.at(-1)?.edit;
    return edit !== undefined && "value" in edit && edit.value.kind === "number" ? { opened, text: edit.value.text } : { opened, problem: note(element) };
  }

  it("is beside the field of a property that isn't set", async () => {
    assert.deepEqual(await typed({ name: "padding" }, "12"), { opened: "|px", text: "12px" });
    assert.deepEqual(await typed({ name: "delay" }, "250"), { opened: "|ms", text: "250ms" }, "the unit worth 1, not the first");
    assert.deepEqual(await typed({ name: "delay" }, "1.5s"), { opened: "|ms", text: "1.5s" });
    assert.deepEqual(await typed({ name: "angle" }, "0.5"), { opened: "|turn", text: "0.5turn" }, "the first, where none is worth 1");
    assert.deepEqual(await typed({ name: "gap" }, "4"), { opened: "0|px", text: "4px" });
    assert.deepEqual(await typed({ name: "wait" }, "2"), { opened: "1.5|s", text: "2s" });
    assert.deepEqual(await typed({ name: "opacity" }, "0.5"), { opened: "|", text: "0.5" }, "optional units aren't written");
  });

  it("is given to a plain number, which opens as the same value", async () => {
    assert.deepEqual(await typed({ key: "padding" }, "9"), { opened: "8|px", text: "9px" });
    assert.deepEqual(await typed({ key: "rate" }, "30"), { opened: "20|%", text: "30%" });
    assert.deepEqual(await typed({ key: "off" }, "5"), { opened: "0|%", text: "5%" });
    assert.deepEqual(await typed({ key: "hide" }, "300"), { opened: "250|ms", text: "300ms" });
  });

  it("is asked for where the number can't be written in it exactly", async () => {
    assert.deepEqual(await typed({ key: "angle" }, "90"), { opened: "100|", problem: "Needs turn or grade" });
    assert.deepEqual(await typed({ key: "angle" }, "0"), { opened: "100|", text: "0" });
    assert.deepEqual(await typed({ key: "angle" }, "0.5turn"), { opened: "100|", text: "0.5turn" });
  });

  it("isn't given where it selects another case", async () => {
    assert.deepEqual(await typed({ key: "len" }, "0.3"), { opened: "0.2|", text: "0.3" });
  });

  it("changes nothing until the value changes", async () => {
    const element = await shown();
    const { edits } = events(element);
    rendered(element, "plain.value.rate.value").click();
    press(field(element)!, "Enter");
    assert.deepEqual(edits, []);
    assert.match(rendered(element, "plain.value.rate.value").textContent ?? "", /0\.2/);
  });

  it("is taken back with the change when that is cancelled", async () => {
    const element = await shown();
    element.liveTypingDelay = 0;
    const { edits } = events(element);
    rendered(element, "plain.value.rate.value").click();
    press(field(element)!, "ArrowUp");
    press(field(element)!, "Escape");
    const texts = edits.map(({ edit }) => (edit.kind === "setValue" && edit.value.kind === "number" ? edit.value.text : ""));
    assert.equal(texts.at(-1), "0.2");
  });

  it("is written on a choice, which is left out where that isn't exact", async () => {
    const element = await shown();
    const { edits } = events(element);
    add(element, "card.value", "rate");
    press(field(element)!, "ArrowDown", { altKey: true });
    const rows = choices(element);
    assert.deepEqual(rows.map((row) => row.dataset["value"]), ["50%"]);
    rows[0]!.click();
    assert.deepEqual(edits.at(-1)?.edit, { kind: "addProperty", name: "rate", value: { kind: "number", text: "50%" } });
    const other = await shown();
    add(other, "card.value", "angle");
    press(field(other)!, "ArrowDown", { altKey: true });
    assert.deepEqual(choices(other).map((row) => row.dataset["value"]), ["0.25turn"]);
  });
});

describe("a unit at a place its element doesn't declare", () => {
  const source = `type Radius = float64 where in 0.0..=100.0 units { px }
type Scale = { md: Radius = 4px }

environment radius: Scale = <Scale />
environment gap: Radius = 0

type Card = { pad: Radius  inner: Scale  steps?: Radius+ }

component <Box content?: object* /> = { content }

let base = <Card pad=1px inner=<Scale md=2px /> />

let box = <Box env.radius.md=8px />

let plain = <Box env.radius.md=6 />

let zero = <Box env.radius.md=0 />

let provided() = {provide env.radius.md=7px { <Box /> }}

let update = <env.Update radius.md=8px gap=3px />

let changed = {base with { pad=8px  inner.md=8px  steps={8px 9px} }}
`;

  it("is known, with the type's bounds", async () => {
    const { tree, text } = await treeOf([{ uri: "nx:///places.nx", identity: "places.nx", source }]);
    const index = indexTree(tree, text);
    const found = [...editTargets(index).values()].filter((target) => target.kind === "number" && !/^(?:Scale|gap|base)\b/.test(target.key));
    for (const target of found) {
      const { key, units, hints, usual } = target;
      assert.deepEqual([...(units?.keys() ?? [])], ["px"], key);
      assert.deepEqual([hints?.min, hints?.max, usual], [0, 100, "px"], key);
    }
    assert.deepEqual(
      found.map((target) => target.value),
      ["8px", "6px", "0px", "7px", "8px", "3px", "8px", "8px", "8px", "9px"]
    );
  });

  it("is written with a new number", async () => {
    for (const [value, opened] of [["box", "8|px"], ["plain", "6|px"], ["zero", "0|px"], ["update", "8|px"], ["changed", "8|px"]] as const) {
      const { tree, text } = await treeOf([{ uri: "nx:///places.nx", identity: "places.nx", source }]);
      const element = show({ tree, text });
      const { edits } = events(element);
      const { key } = [...editTargets(indexTree(tree, text)).values()].find((target) => target.key.startsWith(`${value}.`))!;
      rendered(element, key).click();
      const open = field(element)!;
      assert.equal(`${open.textContent}|${open.nextElementSibling?.textContent}`, opened, value);
      enter(element, "12");
      assert.deepEqual(edits.at(-1)?.edit, { kind: "setValue", value: { kind: "number", text: "12px" } }, value);
    }
  });
});

describe("a number in another unit", () => {
  it("is the same value, or isn't written", () => {
    assert.equal(exactlyInUnit("0.2", 0.01), "20");
    assert.equal(exactlyInUnit("-1.5e3", 1000), "-1.5");
    assert.equal(exactlyInUnit("2.5e-1", 0.01), "25");
    assert.equal(exactlyInUnit("0x10", 1000), "0.016");
    assert.equal(exactlyInUnit("1", 360), undefined);
    for (const text of ["1.0e999999999", "1.0e-999999999", "0e999999999", "-1e401"]) {
      assert.equal(exactlyInUnit(text, 0.01), undefined, text);
    }
  });
});

describe("plain values at a union", () => {
  /** Opens the value `key` of the `implicit` fixture and types `entry`; answers the text it writes. */
  async function typed(key: string, entry: string): Promise<{ text?: string | undefined; problem?: string | null | undefined }> {
    const element = show(await fixture("implicit"));
    const { edits } = events(element);
    rendered(element, key).click();
    enter(element, entry);
    const edit = edits.at(-1)?.edit;
    return edit?.kind === "setValue" && edit.value.kind === "number" ? { text: edit.value.text } : { problem: note(element) };
  }

  it("edits a plain number as one, and takes the suffixes of the union", async () => {
    assert.deepEqual(await typed("card.value.width.value", "140"), { text: "140" });
    assert.deepEqual(await typed("card.value.width.value", "50%"), { text: "50%" });
    assert.deepEqual(await typed("card.value.width.value", "2in"), { text: "2in" });
    assert.deepEqual(await typed("card.value.gaps.value[0]", "8"), { text: "8" });
  });

  it("keeps it within the bounds of the case's field, in the written unit", async () => {
    assert.deepEqual(await typed("card.value.width.value", "1500"), { problem: "At most 1000" });
    assert.deepEqual(await typed("card.value.width.value", "150%"), { problem: "At most 100%" });
    assert.deepEqual(await typed("card.value.width.value", "5s"), { problem: "Takes px, in or %" });
    const element = show(await fixture("implicit"));
    rendered(element, "card.value.width.value").click();
    press(field(element)!, "ArrowUp");
    assert.equal(field(element)!.textContent, "220", "a tenth of the field's range is a step");
  });

  it("reads a suffix at the case's field", async () => {
    assert.deepEqual(await typed("card.value.hide.value", "2"), { text: "2s" });
    assert.deepEqual(await typed("card.value.hide.value", "200ms"), { text: "200ms" });
    assert.deepEqual(await typed("card.value.hide.value", "-1"), { problem: "At least 0s" });
    assert.deepEqual(await typed("card.value.padding.value", "30"), { text: "30px" });
    assert.deepEqual(await typed("card.value.padding.value", "50%"), { text: "50%" });
    assert.deepEqual(await typed("card.value.track.value", "2fr"), { text: "2fr" });
    assert.deepEqual(await typed("card.value.track.value", "50%"), { problem: "Takes fr" }, "no type lists it");
    const element = show(await fixture("implicit"));
    rendered(element, "card.value.hide.value").click();
    press(field(element)!, "ArrowUp");
    assert.equal(field(element)!.textContent, "1.55", "a step of 50 is 0.05 seconds");
  });

  it("knows the same length in two spellings", async () => {
    const { tree, text } = await fixture("implicit");
    const targets = editTargets(indexTree(tree, text));
    const width = targets.get("card.value.width.value")!;
    assert.deepEqual([...width.units!.keys()], ["px", "in", "%"]);
    assert.equal(sameValue("number", "96", "1in", width.units), true);
    assert.equal(sameValue("number", "50", "50%", width.units), false);
    const padding = targets.get("card.value.padding.value")!;
    assert.deepEqual([...padding.units!.keys()], ["px", "in", "%"]);
    assert.equal(sameValue("number", "50px", "50%", padding.units), false);
  });

  it("edits text as text, and another case as a choice of cases", async () => {
    const { tree, text } = await fixture("implicit");
    const targets = editTargets(indexTree(tree, text));
    assert.equal(targets.get("card.value.label.value")?.kind, "text");
    const height = targets.get("card.value.height.value");
    assert.equal(height?.kind, "case");
    assert.deepEqual(height?.cases?.map((entry) => entry.name), ["auto"]);
  });

  it("picks a color at a paint", async () => {
    const { tree, text } = await fixture("implicit");
    const fill = editTargets(indexTree(tree, text)).get("paint.value.fill.value")!;
    assert.deepEqual([fill.kind, fill.value], ["color", "#ff0000"]);
    assert.deepEqual(editOf(fill, "#00ff00"), { kind: "setValue", value: { kind: "color", text: "#00ff00" } });
  });
});
