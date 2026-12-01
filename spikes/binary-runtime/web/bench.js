// Spike benchmark: four ways to get the same table into the DOM, timed in the browser.
//
//   vanilla  plain JS that owns the data and patches the DOM directly (the codegen-to-JS floor)
//   tmpl     a Rust/wasm template-with-holes core writes a binary mutation stream; JS applies it
//   ops      today's NX runtime (wasm) evaluates the page; Rust diffs it into the same stream
//   json     today's NX runtime (wasm) evaluates the page; JSON goes to JS, which diffs and patches

const now = () => performance.now();

// ---------------------------------------------------------------- the mutation stream applier

class Applier {
  constructor(memory, root) {
    this.memory = memory;
    this.nodes = [root];
    this.strings = [];
    this.templates = [];
    this.decoder = new TextDecoder();
  }

  reset(root) {
    this.nodes = [root];
    this.templates = [];
  }

  apply(ptr) {
    const u32 = new Uint32Array(this.memory.buffer);
    let p = ptr >>> 2;
    const opCells = u32[p];
    const count = u32[p + 1];
    const first = u32[p + 2];
    const blobBytes = u32[p + 3];
    p += 4;
    const ends = p;
    p += count;
    if (count > 0) {
      // One decode for every new string of the batch, then cut by UTF-16 offsets.
      const blob = this.decoder.decode(new Uint8Array(this.memory.buffer, p * 4, blobBytes));
      let start = 0;
      for (let i = 0; i < count; i++) {
        const end = u32[ends + i];
        this.strings[first + i] = blob.substring(start, end);
        start = end;
      }
    }
    p += (blobBytes + 3) >>> 2;
    const end = p + opCells;
    const N = this.nodes;
    const S = this.strings;
    while (p < end) {
      switch (u32[p]) {
        case 1: // ELEM id tag
          N[u32[p + 1]] = document.createElement(S[u32[p + 2]]);
          p += 3;
          break;
        case 2: // TEXT id str
          N[u32[p + 1]] = document.createTextNode(S[u32[p + 2]]);
          p += 3;
          break;
        case 3: // ATTR id name value
          N[u32[p + 1]].setAttribute(S[u32[p + 2]], S[u32[p + 3]]);
          p += 4;
          break;
        case 4: // APPEND parent child
          N[u32[p + 1]].appendChild(N[u32[p + 2]]);
          p += 3;
          break;
        case 5: // SET_TEXT id str
          N[u32[p + 1]].data = S[u32[p + 2]];
          p += 3;
          break;
        case 6: // REMOVE id
          N[u32[p + 1]].remove();
          N[u32[p + 1]] = undefined;
          p += 2;
          break;
        case 7: {
          // CLONE id template
          const id = u32[p + 1];
          const t = this.templates[u32[p + 2]];
          const root = t.root.cloneNode(true);
          N[id] = root;
          for (let h = 0; h < t.paths.length; h++) {
            let node = root;
            for (const index of t.paths[h]) {
              node = node.firstChild;
              for (let k = 0; k < index; k++) node = node.nextSibling;
            }
            N[id + 1 + h] = node;
          }
          p += 3;
          break;
        }
        case 8: // INSERT_BEFORE parent child before
          N[u32[p + 1]].insertBefore(N[u32[p + 2]], N[u32[p + 3]]);
          p += 4;
          break;
        case 9: // DEL_ATTR id name
          N[u32[p + 1]].removeAttribute(S[u32[p + 2]]);
          p += 3;
          break;
        case 10: {
          // TEMPLATE template root holeCount holeId...
          const root = N[u32[p + 2]];
          const holes = u32[p + 3];
          const paths = [];
          for (let h = 0; h < holes; h++) {
            const path = [];
            let node = N[u32[p + 4 + h]];
            while (node !== root) {
              path.unshift(Array.prototype.indexOf.call(node.parentNode.childNodes, node));
              node = node.parentNode;
            }
            paths.push(path);
          }
          this.templates[u32[p + 1]] = { root, paths };
          p += 4 + holes;
          break;
        }
        case 11: // CLEAR id
          N[u32[p + 1]].textContent = "";
          p += 2;
          break;
        case 12: // REPLACE old new
          N[u32[p + 1]].replaceWith(N[u32[p + 2]]);
          p += 3;
          break;
        default:
          throw new Error(`bad op ${u32[p]} at ${p}`);
      }
    }
  }
}

// ---------------------------------------------------------------- the JSON value differ

const textOf = (v) =>
  typeof v === "string" ? v : typeof v === "number" || typeof v === "boolean" ? String(v) : undefined;

function items(content, out) {
  if (content === undefined || content === null) return out;
  if (Array.isArray(content)) {
    for (const c of content) items(c, out);
  } else {
    out.push(content);
  }
  return out;
}

const isRecord = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

function build(v) {
  if (isRecord(v)) {
    const el = document.createElement(v.$type);
    const attrs = {};
    for (const k in v) {
      if (k === "$type" || k === "content") continue;
      const t = textOf(v[k]);
      if (t !== undefined) {
        attrs[k] = t;
        el.setAttribute(k, t);
      }
    }
    const kids = [];
    for (const c of items(v.content, [])) {
      const m = build(c);
      el.appendChild(m.node);
      kids.push(m);
    }
    return { node: el, tag: v.$type, attrs, kids };
  }
  const text = textOf(v) ?? "";
  return { node: document.createTextNode(text), text };
}

function diff(m, v) {
  if (m.tag !== undefined && isRecord(v) && v.$type === m.tag) {
    const attrs = {};
    for (const k in v) {
      if (k === "$type" || k === "content") continue;
      const t = textOf(v[k]);
      if (t !== undefined) {
        attrs[k] = t;
        if (m.attrs[k] !== t) m.node.setAttribute(k, t);
      }
    }
    for (const k in m.attrs) if (!(k in attrs)) m.node.removeAttribute(k);
    m.attrs = attrs;
    const next = items(v.content, []);
    const kids = m.kids;
    const common = Math.min(kids.length, next.length);
    for (let i = 0; i < common; i++) kids[i] = diff(kids[i], next[i]);
    for (let i = common; i < kids.length; i++) kids[i].node.remove();
    kids.length = common;
    for (let i = common; i < next.length; i++) {
      const c = build(next[i]);
      m.node.appendChild(c.node);
      kids.push(c);
    }
    return m;
  }
  if (m.tag === undefined && !isRecord(v)) {
    const text = textOf(v) ?? "";
    if (text !== m.text) {
      m.node.data = text;
      m.text = text;
    }
    return m;
  }
  const b = build(v);
  m.node.replaceWith(b.node);
  return b;
}

// ---------------------------------------------------------------- vanilla JS

const A = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy"];
const C = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"];
const N = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard"];

class Vanilla {
  constructor(root) {
    this.root = root;
    this.seed = 0;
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
  random(max) {
    this.seed = (Math.imul(this.seed, 1103515245) + 12345) >>> 0;
    return (this.seed >>> 16) % max;
  }
  create(count) {
    this.clear();
    this.append(count);
  }
  append(count) {
    for (let i = 0; i < count; i++) {
      const id = ++this.nextId;
      const label = `${A[this.random(A.length)]} ${C[this.random(C.length)]} ${N[this.random(N.length)]}`;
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
      this.tbody.insertBefore(b, a.nextSibling === b ? a : a);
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


// ---------------------------------------------------------------- JS codegen with templates and reactivity
//
// What an NX-to-JS compiler would emit for rows.nx under a template-with-holes design: the static
// row is a cloned template, each hole is a compiled closure run as a tracked computation, and only
// a hole whose value changed touches the DOM. The signals library uses the same algorithm as the
// Rust interpreter variant (generation-stamped subscriptions, a run queue, equality cutoff), so the
// two differ only in compiled JS closures against interpreted expressions in wasm.

let Listener = null;
const Queue = [];

class Sig {
  constructor(v) {
    this.v = v;
    this.subs = [];
  }
  get() {
    const l = Listener;
    if (l !== null) this.subs.push(l, l.gen);
    return this.v;
  }
  set(v) {
    if (v === this.v) return;
    this.v = v;
    const subs = this.subs;
    this.subs = [];
    for (let i = 0; i < subs.length; i += 2) {
      const c = subs[i];
      if (c.alive && c.gen === subs[i + 1] && !c.queued) {
        c.queued = true;
        Queue.push(c);
      }
    }
  }
}

class Comp {
  constructor(fn) {
    this.fn = fn;
    this.gen = 0;
    this.alive = true;
    this.queued = false;
  }
  run() {
    if (!this.alive) return;
    this.gen++;
    this.queued = false;
    const prev = Listener;
    Listener = this;
    try {
      this.fn();
    } finally {
      Listener = prev;
    }
  }
  dispose() {
    this.alive = false;
    this.gen++;
  }
}

function flush() {
  for (let i = 0; i < Queue.length; i++) Queue[i].run();
  Queue.length = 0;
}

class Codegen {
  constructor(root) {
    this.seed = 0;
    this.nextId = 0;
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
    this.rowTemplate = t.content.firstChild;
    this.rows = new Sig([]);
    this.selected = new Sig(0);
    this.entries = [];
    this.list = new Comp(() => this.reconcile(this.rows.get()));
    this.list.run();
  }
  random(max) {
    this.seed = (Math.imul(this.seed, 1103515245) + 12345) >>> 0;
    return (this.seed >>> 16) % max;
  }
  make(count, out) {
    for (let i = 0; i < count; i++) {
      const id = ++this.nextId;
      out.push({ id, label: new Sig(`${A[this.random(A.length)]} ${C[this.random(C.length)]} ${N[this.random(N.length)]}`) });
    }
    return out;
  }

  // The compiled body of <RowView row selected />.
  rowView(row) {
    const selected = this.selected;
    const tr = this.rowTemplate.cloneNode(true);
    const idText = tr.firstChild.firstChild;
    const labelText = tr.firstChild.nextSibling.firstChild.firstChild;
    idText.data = String(row.id);
    let lastLabel;
    let lastClass;
    const label = new Comp(() => {
      const v = row.label.get();
      if (v !== lastLabel) {
        labelText.data = v;
        lastLabel = v;
      }
    });
    const cls = new Comp(() => {
      const v = row.id === selected.get() ? "danger" : "";
      if (v !== lastClass) {
        if (v === "") {
          if (lastClass !== undefined) tr.removeAttribute("class");
        } else {
          tr.setAttribute("class", v);
        }
        lastClass = v;
      }
    });
    label.run();
    cls.run();
    return { row, tr, label, cls };
  }

  // The keyed `for`: same algorithm as the Rust variant.
  reconcile(rows) {
    const old = this.entries;
    const tbody = this.tbody;
    if (rows.length === 0) {
      if (old.length > 0) {
        tbody.textContent = "";
        for (const e of old) {
          e.label.dispose();
          e.cls.dispose();
        }
      }
      this.entries = [];
      return;
    }
    const n = old.length;
    const m = rows.length;
    let start = 0;
    while (start < n && start < m && old[start].row === rows[start]) start++;
    let endOld = n;
    let endNew = m;
    while (endOld > start && endNew > start && old[endOld - 1].row === rows[endNew - 1]) {
      endOld--;
      endNew--;
    }
    const entries = old.slice(0, start);
    const insert = (before) => {
      for (let i = start; i < endNew; i++) {
        const e = this.rowView(rows[i]);
        tbody.insertBefore(e.tr, before);
        entries.push(e);
      }
    };
    if (start === endOld) {
      insert(endOld < n ? old[endOld].tr : null);
    } else if (
      endOld - start === endNew - start &&
      endNew - start >= 2 &&
      old[start].row === rows[endNew - 1] &&
      old[endOld - 1].row === rows[start] &&
      (() => {
        for (let i = start + 1; i < endNew - 1; i++) if (old[i].row !== rows[i]) return false;
        return true;
      })()
    ) {
      const a = old[start];
      const b = old[endOld - 1];
      const afterA = a.tr.nextSibling;
      const afterB = b.tr.nextSibling;
      tbody.insertBefore(b.tr, afterA);
      tbody.insertBefore(a.tr, afterB);
      entries.push(b);
      for (let i = start + 1; i < endOld - 1; i++) entries.push(old[i]);
      entries.push(a);
    } else {
      for (let i = start; i < endOld; i++) {
        old[i].tr.remove();
        old[i].label.dispose();
        old[i].cls.dispose();
      }
      insert(endOld < n ? old[endOld].tr : null);
    }
    for (let i = endOld; i < n; i++) entries.push(old[i]);
    this.entries = entries;
  }

  create(count) {
    this.rows.set(this.make(count, []));
    flush();
  }
  append(count) {
    this.rows.set(this.make(count, this.rows.v.slice()));
    flush();
  }
  update10() {
    const rows = this.rows.v;
    for (let i = 0; i < rows.length; i += 10) rows[i].label.set(rows[i].label.v + " !!!");
    flush();
  }
  select(index) {
    const row = this.rows.v[index];
    if (row) this.selected.set(row.id);
    flush();
  }
  swap() {
    const rows = this.rows.v.slice();
    if (rows.length > 998) {
      [rows[1], rows[998]] = [rows[998], rows[1]];
      this.rows.set(rows);
    }
    flush();
  }
  clear() {
    this.rows.set([]);
    flush();
  }
}


// ---------------------------------------------------------------- JS interpreter with templates and reactivity
//
// The same design as the wasm interpreter, as static JS (like today's TypeScript IR runtime): the
// template and its hole expressions are data, a generic evaluator interprets each expression with
// a switch per node, and hole computations run under the same signals library as the codegen
// variant. Nothing is generated per program; DOM writes are direct.

const E_LIT = 0, E_ITEM_FIELD = 1, E_GLOBAL = 2, E_EQ = 3, E_IF = 4, E_TEXT = 5;
const H_TEXT = 0, H_CLASS = 1;

class JsInterp {
  constructor(root) {
    this.seed = 0;
    this.nextId = 0;
    // What a runtime would hold after preparing an image: a static page, a row template with
    // hole paths, and hole expressions as node tables. Field reads are resolved to indices.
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
    this.signals = [new Sig([]), new Sig(0)]; // rows, selected
    this.exprs = [
      { k: E_ITEM_FIELD, field: 0 }, // 0: row.id
      { k: E_GLOBAL, signal: 1 }, // 1: selected
      { k: E_EQ, a: 0, b: 1 }, // 2: row.id == selected
      { k: E_LIT, value: "danger" }, // 3
      { k: E_LIT, value: "" }, // 4
      { k: E_IF, c: 2, a: 3, b: 4 }, // 5: class
      { k: E_ITEM_FIELD, field: 1 }, // 6: row.label
      { k: E_TEXT, a: 0 }, // 7: text(row.id)
    ];
    this.template = {
      root: t.content.firstChild,
      // Holes: a path of child indices from the root, a kind, an expression, and whether it is
      // static per item (evaluated once, no computation).
      holes: [
        { path: [], kind: H_CLASS, expr: 5, tracked: true },
        { path: [0, 0], kind: H_TEXT, expr: 7, tracked: false },
        { path: [1, 0, 0], kind: H_TEXT, expr: 6, tracked: true },
      ],
    };
    this.entries = [];
    this.list = new Comp(() => this.reconcile(this.signals[0].get()));
    this.list.run();
  }

  // The interpreter: one switch per node, values read through the item's field array.
  eval(id, item) {
    const e = this.exprs[id];
    switch (e.k) {
      case E_LIT:
        return e.value;
      case E_ITEM_FIELD: {
        const v = item.fields[e.field];
        return v instanceof Sig ? v.get() : v;
      }
      case E_GLOBAL:
        return this.signals[e.signal].get();
      case E_EQ:
        return this.eval(e.a, item) === this.eval(e.b, item);
      case E_IF:
        return this.eval(e.c, item) === true ? this.eval(e.a, item) : this.eval(e.b, item);
      case E_TEXT: {
        const v = this.eval(e.a, item);
        return typeof v === "number" ? String(v) : v;
      }
      default:
        throw new Error(`bad expression ${e.k}`);
    }
  }

  write(kind, node, value, last) {
    if (kind === H_TEXT) {
      node.data = value;
    } else if (value === "") {
      if (last !== undefined) node.removeAttribute("class");
    } else {
      node.setAttribute("class", value);
    }
  }

  instantiate(item) {
    const t = this.template;
    const root = t.root.cloneNode(true);
    const comps = [];
    for (const hole of t.holes) {
      let node = root;
      for (const index of hole.path) {
        node = node.firstChild;
        for (let k = 0; k < index; k++) node = node.nextSibling;
      }
      if (!hole.tracked) {
        this.write(hole.kind, node, this.eval(hole.expr, item), undefined);
        continue;
      }
      let last;
      const comp = new Comp(() => {
        const v = this.eval(hole.expr, item);
        if (v !== last) {
          this.write(hole.kind, node, v, last);
          last = v;
        }
      });
      comp.run();
      comps.push(comp);
    }
    return { row: item, tr: root, comps };
  }

  dispose(e) {
    for (const c of e.comps) c.dispose();
  }

  reconcile(rows) {
    const old = this.entries;
    const tbody = this.tbody;
    if (rows.length === 0) {
      if (old.length > 0) {
        tbody.textContent = "";
        for (const e of old) this.dispose(e);
      }
      this.entries = [];
      return;
    }
    const n = old.length;
    const m = rows.length;
    let start = 0;
    while (start < n && start < m && old[start].row === rows[start]) start++;
    let endOld = n;
    let endNew = m;
    while (endOld > start && endNew > start && old[endOld - 1].row === rows[endNew - 1]) {
      endOld--;
      endNew--;
    }
    const entries = old.slice(0, start);
    const insert = (before) => {
      for (let i = start; i < endNew; i++) {
        const e = this.instantiate(rows[i]);
        tbody.insertBefore(e.tr, before);
        entries.push(e);
      }
    };
    let swapped = endOld - start === endNew - start && endNew - start >= 2 &&
      old[start].row === rows[endNew - 1] && old[endOld - 1].row === rows[start];
    for (let i = start + 1; swapped && i < endNew - 1; i++) if (old[i].row !== rows[i]) swapped = false;
    if (start === endOld) {
      insert(endOld < n ? old[endOld].tr : null);
    } else if (swapped) {
      const a = old[start];
      const b = old[endOld - 1];
      const afterA = a.tr.nextSibling;
      const afterB = b.tr.nextSibling;
      tbody.insertBefore(b.tr, afterA);
      tbody.insertBefore(a.tr, afterB);
      entries.push(b);
      for (let i = start + 1; i < endOld - 1; i++) entries.push(old[i]);
      entries.push(a);
    } else {
      for (let i = start; i < endOld; i++) {
        old[i].tr.remove();
        this.dispose(old[i]);
      }
      insert(endOld < n ? old[endOld].tr : null);
    }
    for (let i = endOld; i < n; i++) entries.push(old[i]);
    this.entries = entries;
  }

  random(max) {
    this.seed = (Math.imul(this.seed, 1103515245) + 12345) >>> 0;
    return (this.seed >>> 16) % max;
  }
  make(count, out) {
    for (let i = 0; i < count; i++) {
      const id = ++this.nextId;
      const label = `${A[this.random(A.length)]} ${C[this.random(C.length)]} ${N[this.random(N.length)]}`;
      out.push({ fields: [id, new Sig(label)] });
    }
    return out;
  }
  create(count) {
    this.signals[0].set(this.make(count, []));
    flush();
  }
  append(count) {
    this.signals[0].set(this.make(count, this.signals[0].v.slice()));
    flush();
  }
  update10() {
    const rows = this.signals[0].v;
    for (let i = 0; i < rows.length; i += 10) {
      const label = rows[i].fields[1];
      label.set(label.v + " !!!");
    }
    flush();
  }
  select(index) {
    const row = this.signals[0].v[index];
    if (row) this.signals[1].set(row.fields[0]);
    flush();
  }
  swap() {
    const rows = this.signals[0].v.slice();
    if (rows.length > 998) {
      [rows[1], rows[998]] = [rows[998], rows[1]];
      this.signals[0].set(rows);
    }
    flush();
  }
  clear() {
    this.signals[0].set([]);
    flush();
  }
}

// ---------------------------------------------------------------- the wasm interpreter with templates and reactivity

class RxDriver {
  constructor(wasm, root) {
    this.w = wasm.exports;
    this.applier = new Applier(this.w.memory, root);
    this.applier.strings = wasm.strings ??= [];
    this.parts = {};
    this.w.nx_rx_reset();
    this.w.nx_reset_mirror();
    this.step(() => this.w.nx_rx_start());
  }
  step(f) {
    let t = now();
    f();
    this.parts.rust = (this.parts.rust ?? 0) + (now() - t);
    t = now();
    this.applier.apply(this.w.nx_buf_ptr());
    this.parts.apply = (this.parts.apply ?? 0) + (now() - t);
  }
  create(count) {
    this.step(() => this.w.nx_rx_create(count));
  }
  append(count) {
    this.step(() => this.w.nx_rx_append(count));
  }
  update10() {
    this.step(() => this.w.nx_rx_update10());
  }
  select(index) {
    this.step(() => this.w.nx_rx_select(index));
  }
  swap() {
    this.step(() => this.w.nx_rx_swap());
  }
  clear() {
    this.step(() => this.w.nx_rx_clear());
  }
}

// ---------------------------------------------------------------- the wasm drivers

class WasmDriver {
  constructor(kind, wasm, root) {
    this.kind = kind;
    this.w = wasm.exports;
    this.memory = wasm.exports.memory;
    this.root = root;
    this.applier = new Applier(this.memory, root);
    // Strings are interned by the module for its whole life, so the table is the module's too.
    this.applier.strings = wasm.strings ??= [];
    this.mirror = null;
    this.parts = {};
    this.w.nx_reset_mirror();
    this.w.nx_tmpl_reset();
    this.w.nx_data_reset();
    this.render();
  }
  part(name, ms) {
    this.parts[name] = (this.parts[name] ?? 0) + ms;
  }
  render() {
    const w = this.w;
    if (this.kind === "tmpl") {
      let t = now();
      w.nx_tmpl_render();
      this.part("rust", now() - t);
      t = now();
      this.applier.apply(w.nx_buf_ptr());
      this.part("apply", now() - t);
      return;
    }
    let t = now();
    if (w.nx_eval() !== 1) throw new Error("eval failed");
    this.part("eval", now() - t);
    if (this.kind === "ops") {
      t = now();
      w.nx_diff_ops();
      this.part("rust diff", now() - t);
      t = now();
      this.applier.apply(w.nx_buf_ptr());
      this.part("apply", now() - t);
    } else {
      t = now();
      const len = w.nx_json();
      this.part("to JSON", now() - t);
      t = now();
      const text = new TextDecoder().decode(new Uint8Array(this.memory.buffer, w.nx_json_ptr(), len));
      const value = JSON.parse(text);
      this.part("decode+parse", now() - t);
      t = now();
      if (this.mirror === null) {
        this.mirror = build(value);
        this.root.appendChild(this.mirror.node);
      } else {
        this.mirror = diff(this.mirror, value);
      }
      this.part("js diff+apply", now() - t);
    }
  }
  create(count) {
    this.w.nx_data_create(count);
    this.render();
  }
  append(count) {
    this.w.nx_data_append(count);
    this.render();
  }
  update10() {
    this.w.nx_data_update10();
    this.render();
  }
  select(index) {
    this.w.nx_data_select(index);
    this.render();
  }
  swap() {
    this.w.nx_data_swap();
    this.render();
  }
  clear() {
    this.w.nx_data_reset();
    this.render();
  }
}

// ---------------------------------------------------------------- the harness

function makeDriver(kind, wasm, root) {
  if (kind === "vanilla") return new Vanilla(root);
  if (kind === "codegen") return new Codegen(root);
  if (kind === "jsinterp") return new JsInterp(root);
  if (kind === "interp") return new RxDriver(wasm.instance, root);
  return new WasmDriver(kind, wasm.instance, root);
}

export async function load() {
  const [wasmBytes, image] = await Promise.all([
    fetch("nx_binary_runtime_spike.wasm").then((r) => r.arrayBuffer()),
    fetch("rows.nxir").then((r) => r.arrayBuffer()),
  ]);
  const t = now();
  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const compileMs = now() - t;
  const w = instance.exports;
  const ptr = w.nx_alloc(image.byteLength);
  new Uint8Array(w.memory.buffer, ptr, image.byteLength).set(new Uint8Array(image));
  const t2 = now();
  if (w.nx_load(ptr, image.byteLength) !== 1) throw new Error("load failed");
  return { instance, compileMs, loadMs: now() - t2, wasmBytes: wasmBytes.byteLength };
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

export async function run(kind, wasm, reps) {
  const results = {};
  const parts = {};
  const record = (name, m, driver) => {
    (results[name] ??= { script: [], total: [] }).script.push(m.script);
    results[name].total.push(m.total);
    if (driver && driver.parts) {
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
    const driver = makeDriver(kind, wasm, root);
    driver.parts = {};
    return { root, driver };
  };
  for (let rep = 0; rep < reps; rep++) {
    let { root, driver } = fresh();
    record("create 1k rows", measure(root, () => driver.create(1000)), driver);
    record("update every 10th of 1k", measure(root, () => driver.update10()), driver);
    record("select a row (1k)", measure(root, () => driver.select(5)), driver);
    record("swap two rows (1k)", measure(root, () => driver.swap()), driver);
    record("append 1k to 1k", measure(root, () => driver.append(1000)), driver);
    record("clear 2k rows", measure(root, () => driver.clear()), driver);
    ({ root, driver } = fresh());
    record("create 10k rows", measure(root, () => driver.create(10000)), driver);
    record("update every 10th of 10k", measure(root, () => driver.update10()), driver);
    record("select a row (10k)", measure(root, () => driver.select(7)), driver);
    record("clear 10k rows", measure(root, () => driver.clear()), driver);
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

// A check that every implementation shows the same table.
export function snapshot(kind, wasm) {
  const host = document.getElementById("host");
  host.textContent = "";
  const root = document.createElement("div");
  host.appendChild(root);
  const driver = makeDriver(kind, wasm, root);
  driver.create(1000);
  driver.update10();
  driver.select(5);
  driver.swap();
  driver.append(5);
  return root.innerHTML.replace(/ class=""/g, "");
}
