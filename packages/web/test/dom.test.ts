import assert from "node:assert/strict";
import { test } from "node:test";
import { JSDOM } from "jsdom";
import {
  HoleKind,
  Namespace,
  TypeKind,
  ValueKind,
  decodeDispatch,
  encodeDispatch,
  type TemplateEntry,
  type Value
} from "@nx-lang/value-stream";
import { DomApplier, type ExternalContext } from "../src/dom.js";
import { Session, bool, float, int, list, node } from "./support.js";

function dom() {
  const { window } = new JSDOM("<!doctype html><body></body>");
  const container = window.document.createElement("div");
  window.document.body.append(container);
  return { window, document: window.document, container };
}

/** A tbody of `tr` rows, each with a class and text content. */
function rowsPage(s: Session, rows: number) {
  const types = [
    s.element(0, "tr", [{ name: "class" }, { name: "content", content: true }]),
    s.element(1, "tbody", [{ name: "content", content: true }])
  ];
  const ops = [];
  for (let i = 0; i < rows; i++) {
    ops.push({
      op: "create" as const,
      node: i,
      type: 0,
      fields: [
        [0, s.string("")],
        [1, list(s.string(`row ${i}`))]
      ] as const
    });
  }
  ops.push({
    op: "create" as const,
    node: rows,
    type: 1,
    fields: [[0, list(...Array.from({ length: rows }, (_, i) => node(i)))]] as const
  });
  ops.push({ op: "root" as const, value: node(rows) });
  return s.batch({ reset: true, types, ops });
}

test("a row selection sets one attribute and touches no other element", () => {
  const { window, container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  applier.apply(rowsPage(s, 3));
  const observer = new window.MutationObserver(() => {});
  observer.observe(container, { subtree: true, attributes: true, childList: true, characterData: true });
  applier.apply(s.batch({ ops: [{ op: "set", node: 1, field: 0, value: s.string("danger") }] }));
  const records = observer.takeRecords();
  assert.equal(records.length, 1);
  assert.equal(records[0]!.type, "attributes");
  assert.equal(records[0]!.attributeName, "class");
  assert.equal(records[0]!.target, applier.domOf(1));
  assert.equal((applier.domOf(1) as Element).getAttribute("class"), "danger");
  assert.equal(
    container.innerHTML,
    '<tbody><tr class="">row 0</tr><tr class="danger">row 1</tr><tr class="">row 2</tr></tbody>'
  );
});

test("false removes a boolean attribute, and numbers and cases are text", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const button = s.element(0, "button", [
    { name: "disabled", kind: ValueKind.bool },
    { name: "tabindex", kind: ValueKind.int },
    { name: "data-ratio", kind: ValueKind.float },
    { name: "data-mode", kind: ValueKind.case },
    { name: "title" }
  ]);
  const mode = { ...s.type(1, TypeKind.union, "Mode", []), cases: [s.str("light"), s.str("dark")] };
  applier.apply(
    s.batch({
      reset: true,
      types: [button, mode],
      ops: [
        {
          op: "create",
          node: 0,
          type: 0,
          fields: [
            [0, bool(true)],
            [1, int(-9007199254740993n)],
            [2, float(0.5)],
            [3, { tag: "case", type: 1, index: 1 }],
            [4, s.string("")]
          ]
        },
        { op: "root", value: node(0) }
      ]
    })
  );
  const el = container.firstChild as Element;
  assert.equal(el.getAttribute("disabled"), "");
  assert.equal(el.getAttribute("tabindex"), "-9007199254740993");
  assert.equal(el.getAttribute("data-ratio"), "0.5");
  assert.equal(el.getAttribute("data-mode"), "dark");
  assert.equal(el.getAttribute("title"), "");
  applier.apply(
    s.batch({
      ops: [
        { op: "set", node: 0, field: 0, value: bool(false) },
        { op: "set", node: 0, field: 4, value: { tag: "absent" } },
        { op: "set", node: 0, field: 2, value: { tag: "empty" } }
      ]
    })
  );
  assert.equal(el.hasAttribute("disabled"), false);
  assert.equal(el.hasAttribute("title"), false);
  assert.equal(el.hasAttribute("data-ratio"), false);
});

test("a label update replaces one text node and touches no other", () => {
  const { window, container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const a = s.element(0, "a", [{ name: "class" }, { name: "content", content: true }]);
  applier.apply(
    s.batch({
      reset: true,
      types: [a],
      ops: [
        {
          op: "create",
          node: 0,
          type: 0,
          fields: [
            [0, s.string("lbl")],
            [1, list(s.string("old label"))]
          ]
        },
        { op: "root", value: list(node(0), s.string("tail")) }
      ]
    })
  );
  const observer = new window.MutationObserver(() => {});
  observer.observe(container, { subtree: true, attributes: true, childList: true, characterData: true });
  applier.apply(s.batch({ ops: [{ op: "listSet", node: 0, field: 1, position: 0, value: s.string("new label") }] }));
  const records = observer.takeRecords();
  assert.equal(records.length, 1);
  assert.equal(records[0]!.target, applier.domOf(0));
  assert.equal(records[0]!.removedNodes.length, 1);
  assert.equal(records[0]!.addedNodes[0]!.textContent, "new label");
  assert.equal(container.innerHTML, '<a class="lbl">new label</a>tail');
});

test("a list op on an attribute field sets the attribute as a SET of the new list does", () => {
  const build = () => {
    const { container } = dom();
    const s = new Session();
    const applier = new DomApplier(container);
    const a = s.element(0, "a", [{ name: "class" }, { name: "content", content: true }]);
    applier.apply(
      s.batch({
        reset: true,
        types: [a],
        ops: [
          // One string shows as the attribute; a list does not, so the setter's call can be seen.
          { op: "create", node: 0, type: 0, fields: [[0, s.string("one")]] },
          { op: "root", value: node(0) }
        ]
      })
    );
    return { s, applier, container };
  };
  const byOps = build();
  byOps.applier.apply(
    byOps.s.batch({
      ops: [
        { op: "listSplice", node: 0, field: 0, position: 1, remove: 0, values: [byOps.s.string("two")] },
        { op: "listSet", node: 0, field: 0, position: 0, value: byOps.s.string("uno") },
        { op: "listMove", node: 0, field: 0, from: 1, to: 0 }
      ]
    })
  );
  const bySet = build();
  const before = bySet.container.innerHTML;
  bySet.applier.apply(
    bySet.s.batch({
      ops: [
        {
          op: "set",
          node: 0,
          field: 0,
          value: list(bySet.s.string("two"), bySet.s.string("uno"))
        }
      ]
    })
  );
  assert.notEqual(bySet.container.innerHTML, before);
  assert.equal(byOps.container.innerHTML, bySet.container.innerHTML);
});

test("content list ops map to child indices", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const ul = s.element(0, "ul", [{ name: "content", content: true }]);
  const li = s.element(1, "li", [{ name: "content", content: true }]);
  const item = (id: number, text: string) => ({
    op: "create" as const,
    node: id,
    type: 1,
    fields: [[0, list(s.string(text))]] as const
  });
  applier.apply(
    s.batch({
      reset: true,
      types: [ul, li],
      ops: [
        item(0, "a"),
        item(1, "b"),
        item(2, "c"),
        { op: "create", node: 3, type: 0, fields: [[0, list(node(0), node(1), node(2))]] },
        { op: "root", value: node(3) }
      ]
    })
  );
  applier.apply(s.batch({ ops: [{ op: "listMove", node: 3, field: 0, from: 0, to: 2 }] }));
  assert.equal(container.textContent, "bca");
  applier.apply(
    s.batch({
      ops: [
        item(4, "d"),
        { op: "listSplice", node: 3, field: 0, position: 1, remove: 1, values: [node(4), int(7n)] },
        { op: "free", node: 2 }
      ]
    })
  );
  assert.equal(container.textContent, "bd7a");
  applier.apply(
    s.batch({
      ops: [
        { op: "listSplice", node: 3, field: 0, position: 0, remove: 4, values: [] },
        { op: "free", node: 0 },
        { op: "free", node: 1 },
        { op: "free", node: 4 }
      ]
    })
  );
  assert.equal(container.innerHTML, "<ul></ul>");
  assert.equal(applier.liveNodes, 1);
});

test("roots mount as children, text and placeholders", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  applier.apply(s.batch({ reset: true, ops: [{ op: "root", value: s.string("hello") }] }));
  assert.equal(container.innerHTML, "hello");
  applier.apply(s.batch({ ops: [{ op: "root", value: float(1.5) }] }));
  assert.equal(container.innerHTML, "1.5");
  applier.apply(s.batch({ ops: [{ op: "root", value: bool(true) }] }));
  assert.equal(container.childNodes.length, 1);
  assert.equal(container.firstChild!.nodeType, 8);
  applier.apply(s.batch({ ops: [{ op: "root", value: list(s.string("a"), int(2n)) }] }));
  assert.equal(container.childNodes.length, 2);
  assert.equal(container.textContent, "a2");
});

test("elements are created in their namespace", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const svg = s.element(0, "svg", [{ name: "viewBox" }, { name: "content", content: true }], Namespace.svg);
  const circle = s.element(1, "circle", [{ name: "r", kind: ValueKind.int }], Namespace.svg);
  applier.apply(
    s.batch({
      reset: true,
      types: [svg, circle],
      ops: [
        { op: "create", node: 0, type: 1, fields: [[0, int(4n)]] },
        {
          op: "create",
          node: 1,
          type: 0,
          fields: [
            [0, s.string("0 0 8 8")],
            [1, list(node(0))]
          ]
        },
        { op: "root", value: node(1) }
      ]
    })
  );
  const root = container.firstChild as Element;
  assert.equal(root.namespaceURI, "http://www.w3.org/2000/svg");
  assert.equal((root.firstChild as Element).namespaceURI, "http://www.w3.org/2000/svg");
  assert.equal(root.getAttribute("viewBox"), "0 0 8 8");
});

test("form values are properties, and a select's value is set after its children", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const select = s.element(0, "select", [{ name: "value" }, { name: "content", content: true }]);
  const option = s.element(1, "option", [{ name: "value" }, { name: "content", content: true }]);
  const input = s.element(2, "input", [{ name: "checked", kind: ValueKind.bool }, { name: "value" }]);
  const opt = (id: number, v: string) => ({
    op: "create" as const,
    node: id,
    type: 1,
    fields: [
      [0, s.string(v)],
      [1, list(s.string(v.toUpperCase()))]
    ] as const
  });
  applier.apply(
    s.batch({
      reset: true,
      types: [select, option, input],
      ops: [
        opt(0, "a"),
        opt(1, "b"),
        {
          op: "create",
          node: 2,
          type: 0,
          fields: [
            [0, s.string("b")],
            [1, list(node(0), node(1))]
          ]
        },
        {
          op: "create",
          node: 3,
          type: 2,
          fields: [
            [0, bool(true)],
            [1, s.string("typed")]
          ]
        },
        { op: "root", value: list(node(2), node(3)) }
      ]
    })
  );
  const sel = applier.domOf(2) as HTMLSelectElement;
  const inp = applier.domOf(3) as HTMLInputElement;
  assert.equal(sel.value, "b");
  assert.equal(inp.checked, true);
  assert.equal(inp.value, "typed");
  assert.equal(inp.hasAttribute("value"), false);
});

/** `action Tapped = { }` and `external component <Button label:string emits { Tapped } />`. */
function buttonPage(s: Session, token: number) {
  const tapped = s.type(0, TypeKind.record, "Tapped", []);
  const button = s.type(1, TypeKind.externalComponent, "Button", [
    { name: "label" },
    { name: "onTapped", kind: ValueKind.handler, action: 0 }
  ]);
  return s.batch({
    reset: true,
    types: [tapped, button],
    ops: [
      {
        op: "create",
        node: 0,
        type: 1,
        fields: [
          [0, s.string("Add")],
          [1, { tag: "handler", token, side: 0, action: 0 }]
        ]
      },
      { op: "root", value: node(0) }
    ]
  });
}

test("an external button dispatches its handler", () => {
  const { document, container } = dom();
  const s = new Session();
  const sent: Uint8Array[] = [];
  const updates: unknown[] = [];
  const applier = new DomApplier(container, {
    send: (bytes) => sent.push(bytes),
    components: {
      Button: (context: ExternalContext) => {
        const el = document.createElement("button");
        el.textContent = context.fields["label"] as string;
        el.addEventListener("click", () => context.dispatch("onTapped"));
        return {
          node: el,
          update: (fields) => {
            updates.push(fields);
            el.textContent = fields["label"] as string;
          }
        };
      }
    }
  });
  applier.apply(buttonPage(s, 5));
  const el = container.firstChild as HTMLButtonElement;
  assert.equal(el.outerHTML, "<button>Add</button>");
  el.click();
  assert.equal(sent.length, 1);
  assert.deepStrictEqual(
    sent[0],
    encodeDispatch({
      epoch: 0,
      sequence: 0,
      dispatches: [{ token: 5, value: { kind: "record", type: 0, fields: [] } }]
    })
  );
  const decoded = decodeDispatch(sent[0]!);
  assert.equal(decoded.dispatches[0]!.token, 5);
  assert.deepStrictEqual(decoded.dispatches[0]!.value, { tag: "record", type: 0, fields: [] });

  applier.apply(
    s.batch({
      ops: [
        { op: "set", node: 0, field: 1, value: { tag: "handler", token: 6, side: 0, action: 0 } },
        { op: "set", node: 0, field: 0, value: s.string("Add one") }
      ]
    })
  );
  assert.equal(updates.length, 1);
  assert.equal(el.textContent, "Add one");
  el.click();
  assert.equal(decodeDispatch(sent[1]!).dispatches[0]!.token, 6);
  assert.equal(decodeDispatch(sent[1]!).header.sequence, 1);

  applier.apply(s.batch({ ops: [{ op: "set", node: 0, field: 1, value: { tag: "absent" } }] }));
  el.click();
  assert.equal(sent.length, 2);
});

test("listen dispatches through one capture listener at the container", () => {
  const { window, document, container } = dom();
  const s = new Session();
  const sent: Uint8Array[] = [];
  const own: string[] = [];
  const realAdd = window.Element.prototype.addEventListener;
  window.Element.prototype.addEventListener = function (this: Element, type: string, ...rest: unknown[]) {
    own.push(`${this === container ? "container" : this.tagName.toLowerCase()} ${type}`);
    return (realAdd as (...args: unknown[]) => void).call(this, type, ...rest);
  } as typeof realAdd;
  const contexts: ExternalContext[] = [];
  const applier = new DomApplier(container, {
    send: (bytes) => sent.push(bytes),
    components: {
      Button: (context: ExternalContext) => {
        contexts.push(context);
        const wrapper = document.createElement("section");
        const el = document.createElement("button");
        const glyph = document.createElement("span");
        el.append(glyph);
        wrapper.append(el);
        context.listen(el, "click", "onTapped");
        context.listen(wrapper, "focus", "onTapped");
        context.listen(el, "mouseenter", "onTapped", () => null);
        return wrapper;
      }
    }
  });
  applier.apply(buttonPage(s, 5));
  assert.deepEqual(own, ["container click", "container focus", "container mouseenter"]);
  assert.deepEqual(applier.listenedTypes, ["click", "focus", "mouseenter"]);
  // A click on the glyph bubbles to the nearest listening element, the button.
  (container.querySelector("span") as HTMLElement).click();
  assert.equal(sent.length, 1);
  assert.equal(decodeDispatch(sent[0]!).dispatches[0]!.token, 5);
  // Focus does not bubble: the button's focus is not the wrapper's, which listens for it.
  container.querySelector("button")!.dispatchEvent(new window.FocusEvent("focus"));
  assert.equal(sent.length, 1);
  container.querySelector("section")!.dispatchEvent(new window.FocusEvent("focus"));
  assert.equal(sent.length, 2);
  // `args` giving null sends nothing.
  container.querySelector("button")!.dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(sent.length, 2);
  // After a reset the old view's elements and context send nothing.
  const old = container.querySelector("button")!;
  applier.apply(buttonPage(new Session(1), 9));
  assert.equal(contexts[0]!.dispatch("onTapped"), false);
  old.click();
  assert.equal(sent.length, 2);
  (container.querySelector("button") as HTMLElement).click();
  assert.equal(sent.length, 3);
  assert.equal(decodeDispatch(sent[2]!).dispatches[0]!.token, 9);
  window.Element.prototype.addEventListener = realAdd;
});

test("listen finds an element inside an open shadow root, and an element outside the container sends nothing", () => {
  const { window, document, container } = dom();
  const s = new Session();
  const sent: Uint8Array[] = [];
  const fired: string[] = [];
  let outside: HTMLElement | undefined;
  const applier = new DomApplier(container, {
    send: (bytes) => sent.push(bytes),
    components: {
      Button: (context: ExternalContext) => {
        const wrapper = document.createElement("section");
        const root = wrapper.attachShadow({ mode: "open" });
        const inner = document.createElement("button");
        root.append(inner);
        context.listen(wrapper, "click", "onTapped", () => (fired.push("wrapper"), {}));
        context.listen(inner, "click", "onTapped", () => (fired.push("inner"), {}));
        context.listen(inner, "focus", "onTapped", () => (fired.push("inner focus"), {}));
        outside = document.createElement("dialog");
        document.body.append(outside);
        context.listen(outside, "click", "onTapped", () => (fired.push("outside"), {}));
        return wrapper;
      }
    }
  });
  applier.apply(buttonPage(s, 5));
  const inner = (container.firstChild as Element).shadowRoot!.querySelector("button")!;
  inner.dispatchEvent(new window.MouseEvent("click", { bubbles: true, composed: true }));
  assert.deepEqual(fired, ["inner"]);
  inner.dispatchEvent(new window.FocusEvent("focus", { composed: true }));
  assert.deepEqual(fired, ["inner", "inner focus"]);
  (container.firstChild as HTMLElement).click();
  assert.deepEqual(fired, ["inner", "inner focus", "wrapper"]);
  // Not in the container: its events never reach the container's listener.
  outside!.click();
  assert.deepEqual(fired, ["inner", "inner focus", "wrapper"]);
  assert.equal(sent.length, 3);
});

test("an external component without a factory is a placeholder naming its type", () => {
  const { container } = dom();
  const applier = new DomApplier(container);
  applier.apply(buttonPage(new Session(), 1));
  assert.equal(container.childNodes.length, 1);
  assert.equal(container.firstChild!.nodeType, 8);
  assert.equal(container.firstChild!.textContent, "Button");
});

/** The rows benchmark's `RowView` template: a `tr` with a class hole, an id hole and a label hole. */
function rowViewTemplate(s: Session): { types: ReturnType<Session["element"]>[]; template: TemplateEntry } {
  const types = [
    s.element(0, "tr", [{ name: "class" }, { name: "content", content: true }]),
    s.element(1, "td", [{ name: "class" }, { name: "content", content: true }]),
    s.element(2, "a", [{ name: "class" }, { name: "content", content: true }]),
    s.element(3, "span", [{ name: "class" }, { name: "aria-hidden" }]),
    s.element(4, "tbody", [{ name: "content", content: true }])
  ];
  const cls = (v: string) => ({ field: 0, position: null, value: s.string(v) });
  const template: TemplateEntry = {
    id: 0,
    tnodes: [
      { type: 0, addressable: true, parent: null, field: null, position: null, statics: [] },
      { type: 1, addressable: true, parent: 0, field: 1, position: 0, statics: [cls("col-md-1")] },
      { type: 1, addressable: false, parent: 0, field: 1, position: 1, statics: [cls("col-md-4")] },
      { type: 2, addressable: true, parent: 2, field: 1, position: 0, statics: [cls("lbl")] },
      { type: 1, addressable: false, parent: 0, field: 1, position: 2, statics: [cls("col-md-1")] },
      { type: 2, addressable: false, parent: 4, field: 1, position: 0, statics: [cls("remove")] },
      {
        type: 3,
        addressable: false,
        parent: 5,
        field: 1,
        position: 0,
        statics: [cls("glyphicon glyphicon-remove"), { field: 1, position: null, value: s.string("true") }]
      },
      { type: 1, addressable: false, parent: 0, field: 1, position: 3, statics: [cls("col-md-6")] }
    ],
    holes: [
      { tnode: 0, field: 0, position: null, kind: HoleKind.value },
      { tnode: 1, field: 1, position: 0, kind: HoleKind.items },
      { tnode: 3, field: 1, position: 0, kind: HoleKind.items }
    ]
  };
  return { types, template };
}

test("a thousand rows clone one template", () => {
  const { document, container } = dom();
  let created = 0;
  const createElementNS = document.createElementNS.bind(document);
  document.createElementNS = ((ns: string, tag: string) => {
    created++;
    return createElementNS(ns, tag);
  }) as typeof document.createElementNS;
  const s = new Session();
  const applier = new DomApplier(container);
  const { types, template } = rowViewTemplate(s);
  const ops: { op: "instance"; base: number; template: number; values: Value[] }[] = [];
  const rows: Value[] = [];
  for (let i = 0; i < 1000; i++) {
    ops.push({
      op: "instance",
      base: i * 3,
      template: 0,
      values: [s.string(i === 3 ? "danger" : ""), int(BigInt(i + 1)), s.string(`label ${i}`)]
    });
    rows.push(node(i * 3));
  }
  applier.apply(
    s.batch({
      reset: true,
      types,
      templates: [template],
      ops: [
        ...ops,
        { op: "create", node: 3000, type: 4, fields: [[0, list(...rows)]] },
        { op: "root", value: node(3000) }
      ]
    })
  );
  assert.equal(applier.stats.templatesBuilt, 1);
  assert.equal(applier.stats.templateClones, 1000);
  assert.equal(created, 9);
  const tbody = container.firstChild as Element;
  assert.equal(tbody.childNodes.length, 1000);
  assert.equal(
    (tbody.childNodes[3] as Element).outerHTML,
    '<tr class="danger"><td class="col-md-1">4</td><td class="col-md-4"><a class="lbl">label 3</a></td>' +
      '<td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove" aria-hidden="true"></span></a></td>' +
      '<td class="col-md-6"></td></tr>'
  );
  applier.apply(
    s.batch({ ops: [{ op: "listSet", node: 3 * 3 + 2, field: 1, position: 0, value: s.string("relabelled") }] })
  );
  assert.equal(tbody.childNodes[3]!.textContent, "4relabelled");
  // The applier tracks the 3 addressable nodes of each row; the others stay with their instance.
  assert.equal(applier.liveNodes, 1000 * 3 + 1);
});

test("a semantic error breaks the session until a reset", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  applier.apply(rowsPage(s, 1));
  assert.throws(
    () => applier.apply(s.batch({ ops: [{ op: "set", node: 42, field: 0, value: s.string("x") }] })),
    /op 0: node 42 is not live/
  );
  assert.match(applier.brokenReason!, /node 42/);
  assert.throws(() => applier.apply(s.batch({ ops: [] })), /broken/);
  applier.apply(rowsPage(new Session(1), 2));
  assert.equal(applier.brokenReason, null);
  assert.equal((container.firstChild as Element).childNodes.length, 2);
});

test("a context kept from before a reset sends nothing", () => {
  const { document, container } = dom();
  const sent: Uint8Array[] = [];
  const contexts: ExternalContext[] = [];
  let disposed = 0;
  const applier = new DomApplier(container, {
    send: (bytes) => sent.push(bytes),
    components: {
      Button: (context: ExternalContext) => {
        contexts.push(context);
        return { node: document.createElement("button"), dispose: () => disposed++ };
      }
    }
  });
  applier.apply(buttonPage(new Session(), 0));
  applier.apply(buttonPage(new Session(1), 0));
  assert.equal(disposed, 1);
  // The old view's context (a queued click, a timer) must not dispatch into epoch 1, where
  // token 0 and type 0 belong to the new session.
  assert.equal(contexts[0]!.dispatch("onTapped"), false);
  assert.equal(sent.length, 0);
  // Nor does it add a listener to the container.
  contexts[0]!.listen(document.createElement("input"), "keydown", "onTapped");
  assert.deepEqual(applier.listenedTypes, []);
  assert.equal(contexts[1]!.dispatch("onTapped"), true);
  const decoded = decodeDispatch(sent[0]!);
  assert.equal(decoded.header.epoch, 1);
  assert.equal(decoded.header.sequence, 0);
});

/** Three `Button`s at the root, each labelled with its index. */
function threeButtons(s: Session) {
  const tapped = s.type(0, TypeKind.record, "Tapped", []);
  const button = s.type(1, TypeKind.externalComponent, "Button", [
    { name: "label" },
    { name: "onTapped", kind: ValueKind.handler, action: 0 }
  ]);
  return s.batch({
    reset: true,
    types: [tapped, button],
    ops: [
      ...[0, 1, 2].map((i) => ({
        op: "create" as const,
        node: i,
        type: 1,
        fields: [
          [0, s.string(`b${i}`)],
          [1, { tag: "handler" as const, token: i, side: 0, action: 0 }]
        ] as [number, Value][]
      })),
      { op: "root" as const, value: list(node(0), node(1), node(2)) }
    ]
  });
}

test("a dispose that throws during a reset is reported after the reset, and no view is disposed twice", () => {
  const { document, container } = dom();
  const errors: unknown[] = [];
  // The buttons the page holds when the report comes: the reset has built the new page by then.
  const shown: number[] = [];
  const disposed: string[] = [];
  let throwOnce = true;
  const applier = new DomApplier(container, {
    onError: (error) => {
      errors.push(error);
      shown.push(container.querySelectorAll("button").length);
    },
    components: {
      Button: (context: ExternalContext) => {
        const label = `${context.fields["label"]}`;
        const el = document.createElement("button");
        el.textContent = label;
        return {
          node: el,
          dispose: () => {
            disposed.push(label);
            if (label === "b1" && throwOnce) {
              throwOnce = false;
              throw new Error("the dispose failed");
            }
          }
        };
      }
    }
  });
  applier.apply(threeButtons(new Session()));
  applier.apply(threeButtons(new Session(1)));
  assert.deepEqual(disposed, ["b0", "b1", "b2"]);
  assert.deepEqual(errors.map((error) => (error as Error).message), ["the dispose failed"]);
  assert.deepEqual(shown, [3]);
  assert.equal(applier.brokenReason, null);
  assert.equal(container.querySelectorAll("button").length, 3);
  applier.apply(threeButtons(new Session(2)));
  assert.deepEqual(disposed, ["b0", "b1", "b2", "b0", "b1", "b2"]);
  assert.equal(errors.length, 1);
});

test("an onError that throws on a dispose's report does not fail the reset", () => {
  const { document, container } = dom();
  const logged: unknown[] = [];
  const applier = new DomApplier(container, {
    onError: () => {
      throw new Error("the handler failed");
    },
    components: {
      Button: () => ({
        node: document.createElement("button"),
        dispose: () => {
          throw new Error("the dispose failed");
        }
      })
    }
  });
  applier.apply(threeButtons(new Session()));
  const real = console.error;
  console.error = (error: unknown) => logged.push(error);
  try {
    applier.apply(threeButtons(new Session(1)));
  } finally {
    console.error = real;
  }
  assert.equal(applier.brokenReason, null);
  assert.equal(container.querySelectorAll("button").length, 3);
  assert.deepEqual(logged.map((error) => (error as Error).message), ["the handler failed"]);
});

test("a dispatch that fails to encode uses no sequence number", () => {
  const { document, container } = dom();
  const s = new Session();
  const sent: Uint8Array[] = [];
  let context: ExternalContext | undefined;
  const applier = new DomApplier(container, {
    send: (bytes) => sent.push(bytes),
    components: {
      Field: (c: ExternalContext) => {
        context = c;
        return { node: document.createElement("input") };
      }
    }
  });
  const changed = s.type(0, TypeKind.record, "Changed", [{ name: "value" }]);
  const field = s.type(1, TypeKind.externalComponent, "Field", [
    { name: "onChanged", kind: ValueKind.handler, action: 0 }
  ]);
  applier.apply(
    s.batch({
      reset: true,
      types: [changed, field],
      ops: [
        { op: "create", node: 0, type: 1, fields: [[0, { tag: "handler", token: 0, side: 0, action: 0 }]] },
        { op: "root", value: node(0) }
      ]
    })
  );
  // A list item that is itself a list cannot be encoded.
  assert.throws(() => context!.dispatch("onChanged", { value: [[]] }));
  assert.equal(sent.length, 0);
  assert.equal(context!.dispatch("onChanged", { value: "ok" }), true);
  assert.equal(decodeDispatch(sent[0]!).header.sequence, 0);
});

test("a value the setter table does not map removes the attribute", () => {
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const span = s.element(0, "span", [{ name: "title", kind: ValueKind.any }]);
  applier.apply(
    s.batch({
      reset: true,
      types: [span],
      ops: [
        { op: "create", node: 0, type: 0, fields: [[0, s.string("old")]] },
        { op: "root", value: node(0) }
      ]
    })
  );
  assert.equal((applier.domOf(0) as Element).getAttribute("title"), "old");
  applier.apply(s.batch({ ops: [{ op: "set", node: 0, field: 0, value: list(int(1n), int(2n)) }] }));
  assert.equal((applier.domOf(0) as Element).hasAttribute("title"), false);
});

test("a batch with more strings and items than a call takes arguments", () => {
  // jsdom inserts children in quadratic time, so the items go to a field that is not content: the
  // string table and the splice are the paths a spread used to overflow. Content and roots append
  // one fragment, with no spread, at any size.
  const { container } = dom();
  const s = new Session();
  const applier = new DomApplier(container);
  const n = 210_000;
  const div = s.element(0, "div", [{ name: "data-items", kind: ValueKind.any, occurrence: 3 }]);
  const strings = Array.from({ length: n }, (_, i) => s.string(`s${i}`));
  applier.apply(
    s.batch({
      reset: true,
      types: [div],
      ops: [
        { op: "create", node: 0, type: 0, fields: [] },
        { op: "listSplice", node: 0, field: 0, position: 0, remove: 0, values: strings },
        { op: "root", value: node(0) }
      ]
    })
  );
  assert.equal(applier.brokenReason, null);
  applier.apply(
    s.batch({ ops: [{ op: "listSplice", node: 0, field: 0, position: 1, remove: n - 2, values: strings }] })
  );
  assert.equal(applier.brokenReason, null);
  assert.equal(container.innerHTML, "<div></div>");
});
