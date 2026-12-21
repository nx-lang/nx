import { document } from "./dom.js";

import type { TestContext } from "node:test";

/**
 * Lays the reading out as jsdom does not, for the test `t`: a line or a group's header of more than
 * `columns` characters takes two lines, so its element gives each property a row.
 */
export function narrow(t: TestContext, columns: number): void {
  const prototype = document.defaultView!.HTMLElement.prototype;
  const { getClientRects } = prototype;
  Object.defineProperty(prototype, "clientWidth", { configurable: true, get: () => columns * 8 });
  // What runs past its line, as a folded group's header does rather than wrap.
  Object.defineProperty(prototype, "scrollWidth", {
    configurable: true,
    get(this: HTMLElement) {
      return (this.textContent ?? "").replace(/\s+/g, " ").length * 8;
    }
  });
  const tooLong = (element: Element): boolean => (element.textContent ?? "").replace(/\s+/g, " ").length > columns;
  prototype.getClientRects = function (this: HTMLElement) {
    // A folded group's header stays on one line however long, as its style keeps it. An element on
    // a line or a header too long for the pane is squeezed and wraps, wherever it would read once
    // that one has its rows.
    const squeezed = this.parentElement?.closest(".line-element, .sheet-head");
    const long =
      (tooLong(this) || (squeezed !== null && squeezed !== undefined && tooLong(squeezed))) &&
      !this.matches(".folded > .sheet-head");
    const height = long ? 36 : 18;
    return [{ top: 0, bottom: height, left: 0, right: 100, width: 100, height, x: 0, y: 0, toJSON: () => ({}) }] as unknown as DOMRectList;
  };
  t.after(() => {
    prototype.getClientRects = getClientRects;
    delete (prototype as { clientWidth?: number }).clientWidth;
    delete (prototype as { scrollWidth?: number }).scrollWidth;
  });
}
