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
    const driver = kind === "vanilla" ? new Vanilla(root) : new WasmDriver(kind, wasm.instance, root);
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
  const driver = kind === "vanilla" ? new Vanilla(root) : new WasmDriver(kind, wasm.instance, root);
  driver.create(1000);
  driver.update10();
  driver.select(5);
  driver.swap();
  driver.append(5);
  return root.innerHTML.replace(/ class=""/g, "");
}
