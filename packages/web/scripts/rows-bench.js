// The rows benchmark, ported from the binary-runtime spike: the same table built and patched two
// ways, timed in the page.
//
//   vanilla  plain JS that owns the data and patches the DOM directly (the spike's floor)
//   stream   a JS producer writes change-stream batches (the RowView template, INSTANCE, SET,
//            LIST_SET, LIST_MOVE, LIST_SPLICE, FREE) and DomApplier applies them
//
// The module takes its document as an argument, so it runs in a browser page or under jsdom.

import {
  HoleKind,
  HostMirror,
  Occurrence,
  TypeKind,
  ValueKind,
  decodeBatch,
  encodeBatch
} from "@nx-lang/change-stream";
import { DomApplier } from "../dist/src/index.js";

const A = [
  "pretty",
  "large",
  "big",
  "small",
  "tall",
  "short",
  "long",
  "handsome",
  "plain",
  "quaint",
  "clean",
  "elegant",
  "easy",
  "angry",
  "crazy",
  "helpful",
  "mushy",
  "odd",
  "unsightly",
  "adorable",
  "important",
  "inexpensive",
  "cheap",
  "expensive",
  "fancy"
];
const C = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"];
const N = [
  "table",
  "chair",
  "house",
  "bbq",
  "desk",
  "car",
  "pony",
  "cookie",
  "sandwich",
  "burger",
  "pizza",
  "mouse",
  "keyboard"
];

const now = () => performance.now();

class Labels {
  constructor() {
    this.seed = 0;
  }
  random(max) {
    this.seed = (Math.imul(this.seed, 1103515245) + 12345) >>> 0;
    return (this.seed >>> 16) % max;
  }
  next() {
    return `${A[this.random(A.length)]} ${C[this.random(C.length)]} ${N[this.random(N.length)]}`;
  }
}

// ---------------------------------------------------------------- vanilla JS, as in the spike

class Vanilla {
  constructor(document, root) {
    this.labels = new Labels();
    this.nextId = 0;
    this.rows = [];
    this.selected = null;
    const page = document.createElement("div");
    page.className = "container";
    page.innerHTML =
      '<div class="jumbotron"><div class="row"><div class="col-md-6"><h1>NX rows</h1></div></div></div>' +
      '<table class="table table-hover table-striped test-data"><tbody></tbody></table>';
    root.appendChild(page);
    this.tbody = page.querySelector("tbody");
    const t = document.createElement("template");
    t.innerHTML =
      '<tr><td class="col-md-1"> </td><td class="col-md-4"><a class="lbl"> </a></td>' +
      '<td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove"></span></a></td><td class="col-md-6"></td></tr>';
    this.tmpl = t.content.firstChild;
  }
  create(count) {
    this.clear();
    this.append(count);
  }
  append(count) {
    for (let i = 0; i < count; i++) {
      const id = ++this.nextId;
      const label = this.labels.next();
      const tr = this.tmpl.cloneNode(true);
      const idText = tr.firstChild.firstChild;
      const labelText = tr.firstChild.nextSibling.firstChild.firstChild;
      idText.data = String(id);
      labelText.data = label;
      this.tbody.appendChild(tr);
      this.rows.push({ id, label, tr, labelText });
    }
  }
  update10() {
    for (let i = 0; i < this.rows.length; i += 10) {
      const r = this.rows[i];
      r.label += " !!!";
      r.labelText.data = r.label;
    }
  }
  select(index) {
    if (this.selected) this.selected.tr.removeAttribute("class");
    this.selected = this.rows[index];
    this.selected.tr.setAttribute("class", "danger");
  }
  swap() {
    const r = this.rows;
    if (r.length > 998) {
      const a = r[1].tr;
      const b = r[998].tr;
      const afterB = b.nextSibling;
      this.tbody.insertBefore(b, a);
      this.tbody.insertBefore(a, afterB);
      [r[1], r[998]] = [r[998], r[1]];
    }
  }
  clear() {
    this.tbody.textContent = "";
    this.rows = [];
    this.selected = null;
  }
}

// ---------------------------------------------------------------- a change-stream producer

// Types: 0 div, 1 h1, 2 table, 3 tbody, 4 tr, 5 td, 6 a, 7 span. Each has `class` (field 0) and
// `content` (field 1), except span, which has only `class`.
const TAGS = ["div", "h1", "table", "tbody", "tr", "td", "a", "span"];
const TBODY_NODE = 6;
const CLASS = 0;
const CONTENT = 1;

/** Writes a session's batches for the rows page. Node ids are never reused. */
class RowsProducer {
  constructor() {
    this.strings = new Map();
    this.pending = [];
    this.firstPending = 0;
    this.sequence = 0;
    this.nextNode = 0;
  }
  str(s) {
    let id = this.strings.get(s);
    if (id === undefined) {
      id = this.strings.size;
      this.strings.set(s, id);
      this.pending.push(s);
    }
    return { tag: "string", id };
  }
  batch(parts) {
    const batch = {
      header: { reset: parts.reset ?? false, direction: 0, epoch: 0, sequence: this.sequence++ },
      strings: { firstId: this.pending.length === 0 ? 0xffffffff : this.firstPending, strings: this.pending },
      types: parts.types ?? [],
      templates: parts.templates ?? [],
      ops: parts.ops ?? [],
      frees: []
    };
    this.firstPending = this.strings.size;
    this.pending = [];
    return encodeBatch(batch);
  }
  /** The reset batch: types, the RowView template and the page around an empty tbody. */
  page() {
    const field = (name, content) => ({
      name: this.str(name).id,
      valueKind: content ? ValueKind.any : ValueKind.string,
      occurrence: content ? Occurrence.zeroOrMore : Occurrence.optional,
      flags: content ? 1 : 0,
      actionType: null
    });
    const types = TAGS.map((tag, id) => ({
      id,
      kind: TypeKind.element,
      flags: 0,
      module: null,
      name: this.str(tag).id,
      ns: 0,
      union: null,
      case: null,
      fields: tag === "span" ? [field("class", false)] : [field("class", false), field("content", true)],
      cases: []
    }));
    const cls = (v) => ({ field: CLASS, position: null, value: this.str(v) });
    const template = {
      id: 0,
      tnodes: [
        { type: 4, addressable: true, parent: null, field: null, position: null, statics: [] },
        { type: 5, addressable: true, parent: 0, field: CONTENT, position: 0, statics: [cls("col-md-1")] },
        { type: 5, addressable: false, parent: 0, field: CONTENT, position: 1, statics: [cls("col-md-4")] },
        { type: 6, addressable: true, parent: 2, field: CONTENT, position: 0, statics: [cls("lbl")] },
        { type: 5, addressable: false, parent: 0, field: CONTENT, position: 2, statics: [cls("col-md-1")] },
        { type: 6, addressable: false, parent: 4, field: CONTENT, position: 0, statics: [cls("remove")] },
        {
          type: 7,
          addressable: false,
          parent: 5,
          field: CONTENT,
          position: 0,
          statics: [cls("glyphicon glyphicon-remove")]
        },
        { type: 5, addressable: false, parent: 0, field: CONTENT, position: 3, statics: [cls("col-md-6")] }
      ],
      holes: [
        { tnode: 0, field: CLASS, position: null, kind: HoleKind.value },
        { tnode: 1, field: CONTENT, position: 0, kind: HoleKind.items },
        { tnode: 3, field: CONTENT, position: 0, kind: HoleKind.items }
      ]
    };
    const el = (node, type, cls, content) => ({
      op: "create",
      node,
      type,
      fields: [...(cls === null ? [] : [[CLASS, this.str(cls)]]), ...(content === null ? [] : [[CONTENT, content]])]
    });
    const n = (id) => ({ tag: "node", id });
    const ops = [
      el(0, 1, null, this.str("NX rows")),
      el(1, 0, "col-md-6", n(0)),
      el(2, 0, "row", n(1)),
      el(3, 0, "jumbotron", n(2)),
      el(TBODY_NODE, 3, null, null),
      el(4, 2, "table table-hover table-striped test-data", n(TBODY_NODE)),
      el(5, 0, "container", { tag: "list", items: [n(3), n(4)] }),
      { op: "root", value: n(5) }
    ];
    this.nextNode = 7;
    return this.batch({ reset: true, types, templates: [template], ops });
  }
  /** Ops that instantiate rows, and the splice that puts them at `position`. */
  rowOps(rows, position) {
    const ops = [];
    const nodes = [];
    for (const row of rows) {
      row.base = this.nextNode;
      this.nextNode += 3;
      ops.push({
        op: "instance",
        base: row.base,
        template: 0,
        values: [{ tag: "absent" }, { tag: "int", value: BigInt(row.id) }, this.str(row.label)]
      });
      nodes.push({ tag: "node", id: row.base });
    }
    ops.push({ op: "listSplice", node: TBODY_NODE, field: CONTENT, position, remove: 0, values: nodes });
    return ops;
  }
  clearOps(rows) {
    const ops = [{ op: "listSplice", node: TBODY_NODE, field: CONTENT, position: 0, remove: rows.length, values: [] }];
    for (const row of rows) {
      ops.push({ op: "free", node: row.base });
    }
    return ops;
  }
}

class Stream {
  constructor(document, root) {
    this.labels = new Labels();
    this.nextId = 0;
    this.rows = [];
    this.selected = null;
    this.producer = new RowsProducer();
    this.applier = new DomApplier(root);
    this.parts = {};
    this.send(() => this.producer.page());
  }
  /** Times producing a batch and applying it, separately. */
  send(produce) {
    const t0 = now();
    const bytes = produce();
    const t1 = now();
    const batch = decodeBatch(bytes);
    const t2 = now();
    this.applier.applyBatch(batch);
    const t3 = now();
    this.parts.produce = (this.parts.produce ?? 0) + (t1 - t0);
    this.parts.decode = (this.parts.decode ?? 0) + (t2 - t1);
    this.parts.apply = (this.parts.apply ?? 0) + (t3 - t2);
    this.parts.bytes = (this.parts.bytes ?? 0) + bytes.length;
    this.last = bytes;
  }
  newRows(count) {
    const rows = [];
    for (let i = 0; i < count; i++) {
      rows.push({ id: ++this.nextId, label: this.labels.next(), base: 0 });
    }
    return rows;
  }
  create(count) {
    const rows = this.newRows(count);
    const old = this.rows;
    this.send(() => this.producer.batch({ ops: [...this.producer.clearOps(old), ...this.producer.rowOps(rows, 0)] }));
    this.rows = rows;
    this.selected = null;
  }
  append(count) {
    const rows = this.newRows(count);
    this.send(() => this.producer.batch({ ops: this.producer.rowOps(rows, this.rows.length) }));
    this.rows.push(...rows);
  }
  update10() {
    this.send(() => {
      const ops = [];
      for (let i = 0; i < this.rows.length; i += 10) {
        const r = this.rows[i];
        r.label += " !!!";
        ops.push({ op: "listSet", node: r.base + 2, field: CONTENT, position: 0, value: this.producer.str(r.label) });
      }
      return this.producer.batch({ ops });
    });
  }
  select(index) {
    this.send(() => {
      const ops = [];
      if (this.selected) ops.push({ op: "set", node: this.selected.base, field: CLASS, value: { tag: "absent" } });
      this.selected = this.rows[index];
      ops.push({ op: "set", node: this.selected.base, field: CLASS, value: this.producer.str("danger") });
      return this.producer.batch({ ops });
    });
  }
  swap() {
    const r = this.rows;
    if (r.length > 998) {
      this.send(() =>
        this.producer.batch({
          ops: [
            { op: "listMove", node: TBODY_NODE, field: CONTENT, from: 998, to: 1 },
            { op: "listMove", node: TBODY_NODE, field: CONTENT, from: 2, to: 998 }
          ]
        })
      );
      [r[1], r[998]] = [r[998], r[1]];
    }
  }
  clear() {
    const old = this.rows;
    this.send(() => this.producer.batch({ ops: this.producer.clearOps(old) }));
    this.rows = [];
    this.selected = null;
  }
}

function makeDriver(kind, document, root) {
  return kind === "vanilla" ? new Vanilla(document, root) : new Stream(document, root);
}

function measure(root, f) {
  const t = now();
  f();
  const script = now() - t;
  void root.offsetHeight; // style and layout, so DOM work is not deferred out of the timing
  return { script, total: now() - t };
}

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
};

/** Runs every scenario `reps` times for one kind and returns the medians, in milliseconds. */
export async function run(document, kind, reps) {
  const results = {};
  const parts = {};
  const record = (name, m, driver) => {
    (results[name] ??= { script: [], total: [] }).script.push(m.script);
    results[name].total.push(m.total);
    if (driver.parts) {
      for (const [k, v] of Object.entries(driver.parts)) {
        ((parts[name] ??= {})[k] ??= []).push(v);
      }
      driver.parts = {};
    }
  };
  const fresh = () => {
    const host = document.getElementById("host");
    host.textContent = "";
    const root = document.createElement("div");
    host.appendChild(root);
    const driver = makeDriver(kind, document, root);
    driver.parts = {};
    return { root, driver };
  };
  for (let rep = 0; rep < reps; rep++) {
    let { root, driver } = fresh();
    record(
      "create 1k rows",
      measure(root, () => driver.create(1000)),
      driver
    );
    record(
      "update every 10th of 1k",
      measure(root, () => driver.update10()),
      driver
    );
    record(
      "select a row (1k)",
      measure(root, () => driver.select(5)),
      driver
    );
    record(
      "swap two rows (1k)",
      measure(root, () => driver.swap()),
      driver
    );
    record(
      "append 1k to 1k",
      measure(root, () => driver.append(1000)),
      driver
    );
    record(
      "clear 2k rows",
      measure(root, () => driver.clear()),
      driver
    );
    ({ root, driver } = fresh());
    record(
      "create 10k rows",
      measure(root, () => driver.create(10000)),
      driver
    );
    record(
      "update every 10th of 10k",
      measure(root, () => driver.update10()),
      driver
    );
    record(
      "select a row (10k)",
      measure(root, () => driver.select(7)),
      driver
    );
    record(
      "clear 10k rows",
      measure(root, () => driver.clear()),
      driver
    );
    await new Promise((r) => setTimeout(r, 20));
  }
  const out = {};
  for (const [name, r] of Object.entries(results)) {
    out[name] = { script: median(r.script), total: median(r.total) };
    if (parts[name]) {
      out[name].parts = Object.fromEntries(Object.entries(parts[name]).map(([k, v]) => [k, median(v)]));
    }
  }
  return out;
}

/**
 * The table each kind shows after the spike's snapshot sequence, and for the stream, whether
 * `HostMirror` accepts every batch it wrote.
 */
export function snapshot(document, kind) {
  const host = document.getElementById("host");
  host.textContent = "";
  const root = document.createElement("div");
  host.appendChild(root);
  const driver = makeDriver(kind, document, root);
  let mirror = null;
  if (kind === "stream") {
    mirror = new HostMirror();
    mirror.apply(driver.last);
    const send = driver.send.bind(driver);
    driver.send = (produce) => {
      send(produce);
      mirror.apply(driver.last);
    };
  }
  driver.create(1000);
  driver.update10();
  driver.select(5);
  driver.swap();
  driver.append(5);
  driver.select(7);
  driver.clear();
  driver.create(1000);
  driver.update10();
  driver.select(5);
  driver.swap();
  driver.append(5);
  return { html: root.innerHTML.replace(/ class=""/g, ""), mirrorNodes: mirror === null ? null : mirror.liveNodes };
}
