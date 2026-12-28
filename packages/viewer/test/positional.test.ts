/** Records written by position in the Visual view: how `(0, #dc2626)` reads, edits and is extended. */
import { document } from "./dom.js";

import assert from "node:assert/strict";
import { after, afterEach, describe, it } from "node:test";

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

const SHAPES = [
  'import { Color } from "@nx/color"',
  "type Point = (x: float64, y: float64)",
  "type Stop = (offset: float64, color: Color)",
  "type Turn = | none | rotate(degrees: float64, about?: Point) | scale(by: float64)",
  "abstract type Described = { note?: string }",
  "type Choice extends Described = (value: string, label: string, enabled: boolean = true, hint?: string)",
  "external component <Shape at?: Point stops?: Stop+ turn: Turn = none choices?: Choice+ same?: boolean />",
  ""
].join("\n");

const BY_POSITION = [
  "let stops: Stop+ = {",
  "  (0, #dc2626)",
  "  (1, #059669)",
  "}",
  "let root() = <Shape",
  "  at=(10, -5)",
  "  stops={(0, #dc2626) Stop(1, #059669)}",
  "  turn=rotate(45)",
  '  choices={("s", "Small") ("l", "Large", false)}',
  "  same={at(1) == (1, 2)}",
  "/>",
  "let at(n: float64): Point = {(n, n)}",
  ""
].join("\n");

const WITH_NAMES = [
  "let stops: Stop+ = {",
  "  <Stop offset=0 color=#dc2626 />",
  "  <Stop offset=1 color=#059669 />",
  "}",
  "let root() = <Shape",
  "  at=<Point x=10 y=-5 />",
  "  stops={<Stop offset=0 color=#dc2626 /> <Stop offset=1 color=#059669 />}",
  "  turn=<Turn.rotate degrees=45 />",
  '  choices={<Choice value="s" label="Small" /> <Choice value="l" label="Large" enabled=false />}',
  "/>",
  ""
].join("\n");

const SHAPE = "root.body";

async function shapes(source: string): Promise<Fixture> {
  return treeOf([{ uri: "nx:///shapes.nx", identity: "shapes.nx", source: SHAPES + source }], { visualizers: { modules: [] } });
}

/** The element showing `value`, its elements as they start, to be edited. */
function show(value: Fixture, folded?: string[]): NxViewerElement {
  const element = document.createElement("nx-viewer");
  document.body.append(element);
  if (folded !== undefined) {
    element.folded = folded;
  }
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

/**
 * What the reading shows under the node with `key`: each part's class, key and text, without what
 * differs by spelling alone, the `<` and `/>` of a tag and a case's union.
 */
function reading(element: NxViewerElement, key: string): string[] {
  return [drawn(element, key), ...drawn(element, key).querySelectorAll<HTMLElement>("*")]
    .filter((part) => !part.matches(".line-open, .line-close, .line-close *"))
    .map((part) => {
      const own = [...part.childNodes].filter((child) => child.nodeType === 3).map((child) => child.textContent).join("");
      const label = (part.getAttribute("aria-label") ?? "").replace("Turn.", "");
      return [part.className, part.dataset["key"], part.dataset["hover"], label, own].join(" ");
    });
}

/** The lines of the inspector of the element with `key`, each its label and value. */
function lines(element: NxViewerElement, key: string): string[] {
  const fields = drawn(element, key).querySelectorAll<HTMLElement>(":scope > .inspector > .inspector-fields > .sheet-row");
  return [...fields].map((field) =>
    [field.querySelector(":scope > .field-lead"), field.querySelector(":scope > .sheet-value")]
      .map((part) => (part?.textContent ?? "").replaceAll("\u22EF", "").trim())
      .filter((part) => part !== "")
      .join(" ")
  );
}

/** Selects the node with `key` and presses Delete. */
function remove(element: NxViewerElement, key: string): void {
  element.selection = key;
  element.shadowRoot!.querySelector(".body")!.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Delete", bubbles: true, composed: true, cancelable: true })
  );
}

function edits(element: NxViewerElement): NxEditDetail[] {
  const fired: NxEditDetail[] = [];
  element.addEventListener(NX_EDIT_EVENT, (event) => fired.push((event as CustomEvent<NxEditDetail>).detail));
  return fired;
}

/** Opens the editor of the value with `key` and types `text` into it. */
function type(element: NxViewerElement, key: string, text: string): void {
  drawn(element, key).dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true, composed: true }));
  const field = element.shadowRoot!.querySelector<HTMLElement>("[contenteditable]")!;
  field.textContent = text;
  field.dispatchEvent(new window.InputEvent("input", { bubbles: true, composed: true }));
  field.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter", bubbles: true, composed: true }));
}

describe("a record written by position in the Visual view", () => {
  it("reads as the element that names the same fields", async () => {
    const [byPosition, withNames] = [await shapes(BY_POSITION), await shapes(WITH_NAMES)];
    for (const folded of [undefined, []]) {
      const elements = [show(byPosition, folded), show(withNames, folded)] as const;
      for (const [selected, key] of [
        ["stops.value[0]", "stops.value[0]"],
        [`${SHAPE}.at.value`, `${SHAPE}.at.value`],
        [SHAPE, `${SHAPE}.stops.value`],
        [`${SHAPE}.turn.value`, `${SHAPE}.turn.value`],
        [SHAPE, `${SHAPE}.choices.value`]
      ] as const) {
        const [first, second] = elements.map((element) => {
          element.selection = selected;
          return reading(element, key);
        });
        assert.ok(first!.length > 5, `${key} is read`);
        assert.deepEqual(first, second, `${key} ${folded === undefined ? "folded" : "open"}`);
      }
    }
  });

  it("names each value by its field", async () => {
    const element = show(await shapes(BY_POSITION), []);
    element.selection = "stops.value[0]";
    assert.deepEqual(lines(element, "stops.value[0]"), ["Offset 0", "Color #dc2626100%"]);
    assert.ok(drawn(element, "stops.value[0].color.value").querySelector(".swatch"), "the color has its swatch");
    element.selection = SHAPE;
    assert.deepEqual(lines(element, `${SHAPE}.at.value`), ["X 10", "Y -5"]);
    assert.deepEqual(lines(element, `${SHAPE}.turn.value`), ["Degrees 45"]);
  });

  it("keeps its parentheses in an expression", async () => {
    const element = show(await shapes(BY_POSITION));
    element.selection = SHAPE;
    assert.equal(drawn(element, `${SHAPE}.same.value`).textContent, "at(1) == (1, 2)");
  });

  it("reads as written where no record is expected", async () => {
    const element = show(await shapes("let pair = (1, 2)\n"));
    assert.equal(drawn(element, "pair.value").textContent, "(1, 2)");
    assert.equal(element.shadowRoot!.querySelector(".row-element"), null);
  });

  it("sets a value in place, signed or not", async () => {
    const element = show(await shapes(BY_POSITION), []);
    element.selection = SHAPE;
    const fired = edits(element);
    type(element, `${SHAPE}.at.value.x.value`, "-12.5");
    assert.deepEqual(fired.at(-1), { key: `${SHAPE}.at.value.x.value`, edit: { kind: "setValue", value: { kind: "number", text: "-12.5" } } });
  });

  it("offers to leave out only the last value, where it may be", async () => {
    const element = show(await shapes(BY_POSITION));
    const fired = edits(element);
    const choices = `${SHAPE}.choices.value`;
    for (const kept of ["[0].label", "[1].value", "[1].label"]) {
      remove(element, `${choices}${kept}`);
      assert.deepEqual(fired, [], `${kept} stays`);
    }
    remove(element, `${choices}[1].enabled`);
    assert.deepEqual(fired, [{ key: `${choices}[1].enabled`, edit: { kind: "remove" } }]);
  });

  it("keeps the parentheses of values that no record takes", async () => {
    const element = show(await shapes("let root() = <Shape at=(1, 2, 3) turn=(1, 2) same=(1, 2) />\n"), []);
    element.selection = SHAPE;
    for (const [name, written] of [["at", "(1, 2, 3)"], ["turn", "(1, 2)"], ["same", "(1, 2)"]] as const) {
      const field = drawn(element, `${SHAPE}.${name}`);
      assert.ok(field.textContent!.includes(written), `${name}: ${field.textContent}`);
      assert.equal(field.querySelector(".nested-kind, .inline-prop"), null, name);
    }
  });

  it("moves an item as one edit", async () => {
    const element = show(await shapes(BY_POSITION));
    element.selection = "stops.value[0]";
    const fired = edits(element);
    element.shadowRoot!.querySelector(".body")!.dispatchEvent(
      new window.KeyboardEvent("keydown", { key: "ArrowDown", altKey: true, bubbles: true, composed: true, cancelable: true })
    );
    assert.deepEqual(fired, [{ key: "stops.value[0]", edit: { kind: "move", to: 1 } }]);
  });

  it("offers to add only the next value, and lists the rest", async () => {
    const element = show(await shapes('let small: Choice = ("s", "Small")\n'), []);
    element.selection = "small.value";
    element.shadowRoot!.querySelector<HTMLElement>(".unset-mark")!.click();
    const rows = [...element.shadowRoot!.querySelectorAll<HTMLElement>(".unset-row")];
    assert.deepEqual(
      rows.map((row) => [row.dataset["name"], row.getAttribute("aria-disabled"), row.querySelector(".unset-doc")?.textContent]),
      [
        ["note", "true", "Needs names, as in a tag"],
        ["enabled", null, undefined],
        ["hint", "true", "Comes after Enabled"]
      ]
    );
    rows[2]!.click();
    assert.ok(element.shadowRoot!.querySelector(".unset-row"), "the list stays open for one that cannot be added");
    const fired = edits(element);
    rows[1]!.click();
    assert.deepEqual(fired, [{ key: "small.value", edit: { kind: "addProperty", name: "enabled", value: { kind: "boolean", value: false } } }]);
  });
});
