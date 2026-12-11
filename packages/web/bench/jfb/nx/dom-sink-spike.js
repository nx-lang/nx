// Part H's spike (design D15): a `DomSink` prototype for the first build's ROOT, CREATE and
// INSTANCE, an `NxSink` of `startSession`: it is given the engine's op log once the call has
// committed, with no encoding, no string table and no decoding. It builds each stream template's static DOM once, clones it per
// instance and walks each hole's path once, renders external components through the factories
// `DomApplier` takes, and builds what `DomApplier` builds from the same build's batch (the harness
// compares the two). It builds only: an op that updates what a build made is refused. A spike: not
// part of the package. Part C2's `DomSink` (`@nx-lang/web/session`) replaces it; the probe page keeps
// it as the baseline its create parts are measured against.
import { FIELD_FLAG_CONTENT, HoleKind, TypeKind, ValueKind } from "@nx-lang/value-stream";

const NAMESPACES = ["http://www.w3.org/1999/xhtml", "http://www.w3.org/2000/svg", "http://www.w3.org/1998/Math/MathML"];
const FORM_TAGS = new Set(["input", "select", "textarea", "option"]);
const PROPERTY_FIELDS = new Set(["value", "checked", "selected"]);

function contentItems(value) {
  if (value === null || value === undefined || value.tag === "empty" || value.tag === "absent") {
    return [];
  }
  return value.tag === "list" ? value.items : [value];
}

export class DomSinkSpike {
  constructor(container, options = {}) {
    this.container = container;
    this.doc = container.ownerDocument;
    this.components = options.components ?? {};
    this.stats = { templatesBuilt: 0, templateClones: 0 };
    this.views = [];
    this.frame = null;
    this.takesItems = false;
    this.typeEntries = [];
    this.templateEntries = [];
    this.types = [];
    this.templates = [];
    this.nodes = [];
  }

  // ---------------------------------------------------------------- the sink's calls

  begin(frame) {
    if (!frame.reset && frame.sequence !== 0) {
      throw new Error("The DomSink spike builds only: it takes no flush.");
    }
    // Each first build is a new session: its ids and handles mean nothing to the last one.
    for (const view of this.views) {
      view.dispose?.();
    }
    this.views = [];
    this.frame = frame;
    this.typeEntries = [];
    this.templateEntries = [];
    this.types = [];
    this.templates = [];
    this.nodes = [];
  }

  /** A stream type, told before the op that first uses it. */
  type(id, entry) {
    this.typeEntries[id] = entry;
  }

  /** A stream template, told before its first instance. */
  template(id, entry) {
    this.templateEntries[id] = entry;
  }

  root(value) {
    this.container.textContent = "";
    this.container.appendChild(this.fragmentOf(contentItems(value)));
  }

  create(node, type, fields) {
    const t = this.typeById(type);
    const record = { dom: this.placeholderOf(t), type: t };
    this.nodes[node] = record;
    if (t.kind === TypeKind.element) {
      for (const [field, value] of fields) {
        this.setField(record.dom, t, field, value);
      }
    } else if (t.kind === TypeKind.externalComponent) {
      const values = new Map(fields);
      this.mount(record, t, () => {
        const out = {};
        for (const [field, value] of values) {
          out[t.fields[field].name] = this.hostField(value);
        }
        return out;
      });
    }
  }

  createOpen(node) {
    this.nodes[node] = { dom: this.doc.createComment("open record"), type: null };
  }

  instance(base, template, values) {
    const tpl = this.templates[template] ?? this.define(template, this.templateEntries[template]);
    this.stats.templateClones++;
    const clones = tpl.islands.map((island) => island.cloneNode(true));
    const records = new Array(tpl.types.length);
    let nextId = base;
    for (let index = 0; index < tpl.types.length; index++) {
      const [island, path] = tpl.places[index];
      let dom = clones[island];
      for (let step = 0; step < path.length; step++) {
        dom = dom.childNodes[path[step]];
      }
      const record = { dom, type: tpl.types[index] };
      records[index] = record;
      if (tpl.addressable[index]) {
        this.nodes[nextId++] = record;
      }
    }
    for (let i = tpl.holes.length - 1; i >= 0; i--) {
      const hole = tpl.holes[i];
      const value = values[i];
      const type = tpl.types[hole.tnode];
      if (type.kind !== TypeKind.element || value === undefined || value.tag === "absent") {
        continue;
      }
      const setter = type.setters[hole.field];
      const el = records[hole.tnode].dom;
      if (setter === "content") {
        const before = hole.kind === HoleKind.items ? (el.childNodes[hole.before] ?? null) : null;
        const items = contentItems(value);
        for (let at = 0; at < items.length; at++) {
          el.insertBefore(this.itemDom(items[at]), before);
        }
      } else if (setter !== null && setter !== undefined) {
        setter(el, value);
      }
    }
    for (const [tnode, field, value] of tpl.properties) {
      tpl.types[tnode].setters[field](records[tnode].dom, value);
    }
    for (const index of tpl.externals) {
      this.mount(records[index], tpl.types[index], () => this.instanceFields(tpl, records, values, index));
    }
  }

  set() {
    this.updates();
  }

  listSplice() {
    this.updates();
  }

  listSet() {
    this.updates();
  }

  listMove() {
    this.updates();
  }

  itemRealize() {
    this.updates();
  }

  itemIndex() {
    this.updates();
  }

  itemRelease() {
    this.updates();
  }

  free() {
    this.updates();
  }

  updates() {
    throw new Error("The DomSink spike builds only: it takes no op that updates.");
  }

  end() {
    return undefined;
  }

  // ---------------------------------------------------------------- types and templates

  /** The type a value names by its schema key. */
  typeOf(key) {
    return this.typeById(this.frame.typeId(key));
  }

  typeById(id) {
    let t = this.types[id];
    if (t !== undefined) {
      return t;
    }
    const schema = this.typeEntries[id];
    const element = schema.kind === TypeKind.element;
    t = {
      kind: schema.kind,
      name: schema.name,
      ns: schema.ns,
      cases: schema.cases,
      fields: schema.fields,
      tag: element ? schema.name : "",
      setters: schema.fields.map((field) => {
        if (!element) {
          return null;
        }
        if ((field.flags & FIELD_FLAG_CONTENT) !== 0) {
          return "content";
        }
        return this.makeSetter(schema.ns === 0 ? schema.name : "", field.name, field.valueKind);
      })
    };
    this.types[id] = t;
    return t;
  }

  makeSetter(htmlTag, name, valueKind) {
    if (
      valueKind === ValueKind.node ||
      valueKind === ValueKind.record ||
      valueKind === ValueKind.handler ||
      valueKind === ValueKind.function
    ) {
      return null;
    }
    const text = (value) => this.propertyText(value);
    if (PROPERTY_FIELDS.has(name) && FORM_TAGS.has(htmlTag)) {
      if (name === "value") {
        return (el, value) => {
          el.value = text(value);
        };
      }
      return (el, value) => {
        el[name] = value.tag === "bool" && value.value;
      };
    }
    return (el, value) => {
      switch (value.tag) {
        case "bool":
          if (value.value) {
            el.setAttribute(name, "");
          } else {
            el.removeAttribute(name);
          }
          return;
        case "int":
          el.setAttribute(name, value.value.toString());
          return;
        case "float":
          el.setAttribute(name, String(value.value));
          return;
        case "case":
          el.setAttribute(name, this.typeOf(value.type).cases[value.index]);
          return;
        case "string":
          el.setAttribute(name, value.value);
          return;
        default:
          el.removeAttribute(name);
      }
    };
  }

  propertyText(value) {
    switch (value.tag) {
      case "string":
        return value.value;
      case "int":
        return value.value.toString();
      case "float":
        return String(value.value);
      case "case":
        return this.typeOf(value.type).cases[value.index];
      default:
        return "";
    }
  }

  /** Builds a template's static DOM once: islands, each tnode's path, field plans and hole anchors. */
  define(id, template) {
    const types = template.tnodes.map((tnode) => this.typeById(tnode.type));
    const plans = template.tnodes.map(() => new Map());
    const add = (tnode, field, entry) => {
      let list = plans[tnode].get(field);
      if (list === undefined) {
        list = [];
        plans[tnode].set(field, list);
      }
      list.push(entry);
    };
    template.tnodes.forEach((tnode, index) => {
      for (const { field, position, value } of tnode.statics) {
        add(index, field, { e: "static", position, value });
      }
      if (tnode.parent !== null && tnode.field !== null) {
        add(tnode.parent, tnode.field, { e: "tnode", position: tnode.position, index });
      }
    });
    template.holes.forEach((hole, index) => {
      add(hole.tnode, hole.field, { e: "hole", position: hole.position, index });
    });
    const before = new Array(template.holes.length).fill(0);
    const fieldPlans = plans.map((byField) => {
      const out = [];
      for (const [field, list] of byField) {
        const single = list.some((e) => e.position === null);
        list.sort((a, b) => (a.position ?? 0) - (b.position ?? 0));
        let statics = 0;
        for (const e of list) {
          if (e.e === "hole") {
            before[e.index] = statics;
          } else {
            statics += e.e === "static" ? contentItems(e.value).length : 1;
          }
        }
        out.push({ field, single, entries: list });
      }
      return out;
    });
    const doms = types.map((t) => this.placeholderOf(t));
    const properties = [];
    types.forEach((type, index) => {
      if (type.kind !== TypeKind.element) {
        return;
      }
      const el = doms[index];
      for (const plan of fieldPlans[index]) {
        const setter = type.setters[plan.field];
        if (setter === "content") {
          for (const e of plan.entries) {
            if (e.e === "static") {
              el.appendChild(this.fragmentOf(contentItems(e.value)));
            } else if (e.e === "tnode") {
              el.append(doms[e.index]);
            }
          }
        } else if (setter !== null && setter !== undefined) {
          for (const e of plan.entries) {
            if (e.e === "static") {
              if (PROPERTY_FIELDS.has(type.fields[plan.field].name) && FORM_TAGS.has(type.tag)) {
                properties.push([index, plan.field, e.value]);
              } else {
                setter(el, e.value);
              }
            }
          }
        }
      }
    });
    const islands = doms.filter((dom) => dom.parentNode === null);
    const places = doms.map((dom) => {
      const path = [];
      let at = dom;
      while (at.parentNode !== null) {
        path.unshift(Array.prototype.indexOf.call(at.parentNode.childNodes, at));
        at = at.parentNode;
      }
      return [islands.indexOf(at), path];
    });
    const tpl = {
      types,
      addressable: template.tnodes.map((t) => t.addressable),
      places,
      islands,
      plans: fieldPlans,
      holes: template.holes.map((h, i) => ({ tnode: h.tnode, field: h.field, kind: h.kind, before: before[i] })),
      properties,
      externals: types.flatMap((t, i) => (t.kind === TypeKind.externalComponent ? [i] : [])).reverse()
    };
    this.templates[id] = tpl;
    this.stats.templatesBuilt++;
    return tpl;
  }

  // ---------------------------------------------------------------- values and external components

  placeholderOf(t) {
    if (t.kind === TypeKind.element) {
      return this.doc.createElementNS(NAMESPACES[t.ns] ?? NAMESPACES[0], t.tag);
    }
    return this.doc.createComment(t.name);
  }

  setField(el, t, field, value) {
    const setter = t.setters[field];
    if (setter === "content") {
      el.textContent = "";
      el.appendChild(this.fragmentOf(contentItems(value)));
    } else if (setter !== null && setter !== undefined && value.tag !== "absent") {
      setter(el, value);
    }
  }

  itemDom(value) {
    switch (value.tag) {
      case "node":
        return this.nodes[value.id].dom;
      case "string":
        return this.doc.createTextNode(value.value);
      case "int":
        return this.doc.createTextNode(value.value.toString());
      case "float":
        return this.doc.createTextNode(String(value.value));
      case "record":
        return this.doc.createComment(this.typeOf(value.type).name);
      case "case":
        return this.doc.createComment(this.typeOf(value.type).cases[value.index]);
      default:
        return this.doc.createComment(value.tag);
    }
  }

  fragmentOf(items) {
    const fragment = this.doc.createDocumentFragment();
    for (let at = 0; at < items.length; at++) {
      fragment.appendChild(this.itemDom(items[at]));
    }
    return fragment;
  }

  /** An instance's tnode's fields by name, as `DomApplier` gives a factory them. */
  instanceFields(tpl, records, values, index) {
    const type = tpl.types[index];
    const out = {};
    for (const plan of tpl.plans[index]) {
      const read = (e) =>
        e.e === "static" ? e.value : e.e === "tnode" ? { tag: "dom", dom: records[e.index].dom } : values[e.index];
      let value;
      if (plan.single) {
        const held = read(plan.entries[0]);
        if (held === undefined || held.tag === "absent") {
          continue;
        }
        value = held.tag === "dom" ? held.dom : this.hostField(held);
      } else {
        value = [];
        for (const e of plan.entries) {
          if (e.e === "tnode") {
            value.push(records[e.index].dom);
          } else {
            for (const item of contentItems(read(e))) {
              value.push(this.hostField(item));
            }
          }
        }
      }
      out[type.fields[plan.field].name] = value;
    }
    return out;
  }

  hostField(value) {
    switch (value.tag) {
      case "empty":
        return [];
      case "bool":
      case "int":
      case "float":
      case "string":
        return value.value;
      case "case":
        return this.typeOf(value.type).cases[value.index];
      case "node":
        return this.nodes[value.id]?.dom ?? null;
      case "list":
        return value.items.map((item) => this.hostField(item));
      case "record": {
        const type = this.typeOf(value.type);
        const out = { $type: type.name };
        for (const [field, held] of value.fields) {
          out[type.fields[field].name] = this.hostField(held);
        }
        return out;
      }
      case "open": {
        const out = {};
        for (const [name, held] of value.entries) {
          out[name] = this.hostField(held);
        }
        return out;
      }
      case "handler":
        return { token: this.frame.token(value.handle), action: this.typeOf(value.action).name };
      case "function":
        return { module: value.module, name: value.name };
      default:
        return null;
    }
  }

  mount(record, type, fields) {
    const factory = this.components[type.name];
    if (factory === undefined) {
      return;
    }
    // The spike has no session to dispatch to: a factory's `dispatch` and `listen` send nothing.
    const made = factory({
      type: type.name,
      get fields() {
        return fields();
      },
      dispatch: () => false,
      listen: () => {}
    });
    const view = "nodeType" in made ? { node: made } : made;
    this.views.push(view);
    const placeholder = record.dom;
    record.dom = view.node;
    if (placeholder.parentNode !== null) {
      placeholder.parentNode.replaceChild(view.node, placeholder);
    }
  }
}
