/**
 * `DomApplier`: applies batches straight to the DOM. It precomputes each element type's namespace,
 * tag and field setters when the type arrives, keeps one DOM node per content item so list positions
 * are child indices, builds each template's static structure once and clones it, and renders
 * external components through factories the host registers.
 *
 * It validates batches structurally but not semantically, as design decision 8 allows: an error
 * found while applying marks the session broken, and only a reset batch mends it.
 */

import {
  FIELD_FLAG_CONTENT,
  HoleKind,
  StreamError,
  ITEM_OP_NAMES,
  isItemOp,
  TypeKind,
  ValueKind,
  decodeBatch,
  encodeDispatch,
  setOwn,
  type Batch,
  type DispatchValue,
  type Header,
  type MValue,
  type Op,
  type TemplateEntry,
  type TypeEntry,
  type Value
} from "@nx-lang/value-stream";

const NAMESPACES = ["http://www.w3.org/1999/xhtml", "http://www.w3.org/2000/svg", "http://www.w3.org/1998/Math/MathML"];
const FORM_TAGS = new Set(["input", "select", "textarea", "option"]);
const PROPERTY_FIELDS = new Set(["value", "checked", "selected"]);
const ANONYMOUS_BASE = 2 ** 32;

/** A field value as an external-component factory sees it. */
export type HostField =
  | null
  | boolean
  | bigint
  | number
  | string
  | Node
  | Handler
  | readonly HostField[]
  | { readonly [name: string]: HostField };

/** A handler field's value: the token to dispatch and the name of its action type. */
export interface Handler {
  readonly token: number;
  readonly action: string;
}

/** An action field's value as a factory passes it to `dispatch`. */
export type DispatchArg = boolean | bigint | number | string | readonly DispatchArg[] | DispatchValue;

/** What a factory receives. `fields` is always current. */
export interface ExternalContext {
  /** The external component's type name. */
  readonly type: string;
  /** The node's fields by name: nodes as their DOM nodes, cases as their names, `empty` as `[]`. */
  readonly fields: Readonly<Record<string, HostField>>;
  /**
   * Sends a dispatch for the handler in field `field`, with an action value built from `args` by
   * the action type's field names. Returns `false`, sending nothing, when the field holds no handler.
   */
  dispatch(field: string, args?: Readonly<Record<string, DispatchArg>>): boolean;
}

/** What a factory returns: its DOM node, and how it follows field changes. */
export interface ExternalView {
  readonly node: Node;
  /** Called once at the end of a batch that changed the node's fields. */
  update?(fields: Readonly<Record<string, HostField>>): void;
  /** Called when the node is freed or the session resets. */
  dispose?(): void;
}

export type ExternalFactory = (context: ExternalContext) => ExternalView | Node;

export interface DomApplierOptions {
  /** External-component factories by type name. */
  readonly components?: Readonly<Record<string, ExternalFactory>>;
  /** Receives each dispatch batch the applier encodes. */
  readonly send?: (bytes: Uint8Array) => void;
}

/** Counters that tests and benchmarks read. */
export interface DomApplierStats {
  templatesBuilt: number;
  templateClones: number;
}

type Setter = (el: Element, value: MValue | null) => void;

interface DType {
  readonly kind: number;
  readonly name: string;
  readonly ns: number;
  readonly cases: readonly string[];
  readonly fields: readonly { readonly name: string; readonly valueKind: number; readonly flags: number }[];
  /** An element type's tag; empty otherwise. */
  readonly tag: string;
  /** Per field: its setter, `"content"`, or `null` when ignored. */
  readonly setters: readonly (Setter | "content" | null)[];
}

/**
 * A node. Its fields are kept only once something needs them: a node built by `INSTANCE` points to
 * its instance and builds them from the template's plan on first use.
 */
interface DNode {
  readonly type: number | null;
  dom: Node;
  fieldMap: Map<number, MValue> | null;
  named: Map<string, MValue> | null;
  readonly instance: Instance | null;
  readonly index: number;
  view?: ExternalView;
  freed?: boolean;
}

interface Instance {
  readonly template: DTemplate;
  readonly keys: readonly number[];
  readonly nodes: readonly DNode[];
  readonly resolved: readonly (MValue | null)[];
}

type PlanEntry =
  | { readonly e: "static"; readonly position: number | null; readonly value: MValue }
  | { readonly e: "tnode"; readonly position: number | null; readonly index: number }
  | { readonly e: "hole"; readonly position: number | null; readonly index: number; readonly items: boolean };

interface FieldPlan {
  readonly field: number;
  readonly single: boolean;
  readonly entries: readonly PlanEntry[];
}

interface DTemplate {
  readonly types: readonly number[];
  readonly addressable: readonly boolean[];
  /** Per tnode: the island it belongs to and its path of child indices from the island's root. */
  readonly places: readonly (readonly [number, readonly number[]])[];
  readonly islands: readonly Node[];
  readonly plans: readonly (readonly FieldPlan[])[];
  /** Per hole: the static entries before it in its field, where an items hole goes in the DOM. */
  readonly holes: readonly {
    readonly tnode: number;
    readonly field: number;
    readonly kind: number;
    readonly before: number;
  }[];
  /** Property statics, applied to each clone because cloning does not copy properties. */
  readonly properties: readonly (readonly [number, number, MValue])[];
  readonly externals: readonly number[];
  /** Per tnode: its child tnodes and the holes it holds, for freeing a node whose fields were never built. */
  readonly children: readonly (readonly number[])[];
  readonly holesOf: readonly (readonly number[])[];
}

function contentItems(value: MValue | null | undefined): readonly MValue[] {
  if (value === null || value === undefined || value.k === "empty") {
    return [];
  }
  return value.k === "list" ? value.items : [value];
}

function listOf(items: MValue[]): MValue {
  return items.length === 0 ? { k: "empty" } : { k: "list", items };
}

/** Applies batches to a container element. */
export class DomApplier {
  readonly stats: DomApplierStats = { templatesBuilt: 0, templateClones: 0 };
  private readonly doc: Document;
  private readonly components: Readonly<Record<string, ExternalFactory>>;
  private readonly send: (bytes: Uint8Array) => void;
  private started = false;
  private broken: string | null = null;
  private epoch = 0;
  private nextSequence = 0;
  private dispatchSequence = 0;
  private strings: (string | null)[] = [];
  private types: DType[] = [];
  private templates: DTemplate[] = [];
  private nodes = new Map<number, DNode>();
  private nextAnonymous = ANONYMOUS_BASE;
  private pendingSelects: [Element, MValue | null][] = [];
  private dirty = new Set<DNode>();
  /** Every node rendered by a factory, so a reset can dispose it even when it has no id. */
  private views = new Set<DNode>();

  constructor(
    private readonly container: Element,
    options: DomApplierOptions = {}
  ) {
    this.doc = container.ownerDocument;
    this.components = options.components ?? {};
    this.send = options.send ?? (() => {});
  }

  /** Why the session is broken, or `null`. A broken session takes only a reset batch. */
  get brokenReason(): string | null {
    return this.broken;
  }

  /** The nodes the applier tracks by key: every node with an id, and template nodes it has needed. */
  get liveNodes(): number {
    return this.nodes.size;
  }

  /** The DOM node of node `id`. */
  domOf(id: number): Node | undefined {
    return this.nodes.get(id)?.dom;
  }

  /** Decodes and applies one batch. */
  apply(bytes: Uint8Array | ArrayBuffer): void {
    this.applyBatch(decodeBatch(bytes));
  }

  applyBatch(batch: Batch): void {
    this.checkHeader(batch.header);
    // A DOM host realizes no items: it shows every item of a list, so it refuses the ops whole,
    // before it applies anything.
    const itemOp = batch.ops.findIndex(isItemOp);
    if (itemOp !== -1) {
      const name = ITEM_OP_NAMES[batch.ops[itemOp]?.op as keyof typeof ITEM_OP_NAMES];
      this.broken = `op ${itemOp}: a DOM host does not take realized-item ops (${name})`;
      throw new StreamError(this.broken);
    }
    if (batch.header.reset) {
      this.clear();
    }
    try {
      this.applyContents(batch);
    } catch (error) {
      this.broken = (error as Error).message;
      this.pendingSelects = [];
      this.dirty.clear();
      throw error;
    }
  }

  private checkHeader(header: Header): void {
    if (header.reset) {
      if (this.started && header.epoch !== (this.epoch + 1) >>> 0) {
        throw new StreamError(
          `a reset must raise the epoch by one: expected ${this.epoch + 1}, received ${header.epoch}`
        );
      }
      return;
    }
    if (this.broken !== null) {
      throw new StreamError(`the session is broken (${this.broken}) and needs a reset`);
    }
    if (header.epoch !== this.epoch) {
      throw new StreamError(`expected epoch ${this.epoch}, received ${header.epoch}`);
    }
    if (header.sequence !== this.nextSequence) {
      throw new StreamError(`expected sequence ${this.nextSequence}, received ${header.sequence}`);
    }
  }

  private clear(): void {
    // Every node of the old session is freed, so a context a factory kept cannot dispatch into the
    // new one, where its token and type id would mean something else.
    for (const node of this.nodes.values()) {
      node.freed = true;
    }
    for (const node of this.views) {
      node.freed = true;
      node.view?.dispose?.();
    }
    this.views.clear();
    this.pendingSelects = [];
    this.container.replaceChildren();
    this.broken = null;
    this.dispatchSequence = 0;
    this.strings = [];
    this.types = [];
    this.templates = [];
    this.nodes = new Map();
    this.nextAnonymous = ANONYMOUS_BASE;
    this.dirty.clear();
  }

  private applyContents(batch: Batch): void {
    this.started = true;
    this.epoch = batch.header.epoch;
    this.nextSequence = batch.header.sequence + 1;
    if (batch.strings.strings.length > 0) {
      this.strings.length = batch.strings.firstId;
      // A loop, not a spread: a batch can hold more strings than a call takes arguments.
      for (const string of batch.strings.strings) {
        this.strings.push(string);
      }
    }
    for (const entry of batch.types) {
      this.defineType(entry);
    }
    for (const entry of batch.templates) {
      this.defineTemplate(entry);
    }
    batch.ops.forEach((op, index) => {
      try {
        this.applyOp(op);
      } catch (error) {
        throw new StreamError(`op ${index}: ${(error as Error).message}`);
      }
    });
    for (const [first, count] of batch.frees) {
      this.strings.fill(null, first, first + count);
    }
    for (const [el, value] of this.pendingSelects) {
      (el as HTMLSelectElement).value = propertyText(value, this.types);
    }
    this.pendingSelects = [];
    for (const node of this.dirty) {
      node.view?.update?.(this.hostFields(node));
    }
    this.dirty.clear();
  }

  private string(id: number): string {
    const s = this.strings[id];
    if (typeof s !== "string") {
      throw new StreamError(`string ${id} is not live`);
    }
    return s;
  }

  private type(id: number): DType {
    const t = this.types[id];
    if (t === undefined) {
      throw new StreamError(`type ${id} is not defined`);
    }
    return t;
  }

  private defineType(entry: TypeEntry): void {
    const name = this.string(entry.name);
    const fields = entry.fields.map((f) => ({ name: this.string(f.name), valueKind: f.valueKind, flags: f.flags }));
    const element = entry.kind === TypeKind.element;
    const setters = fields.map((field) => {
      if (!element) {
        return null;
      }
      if ((field.flags & FIELD_FLAG_CONTENT) !== 0) {
        return "content" as const;
      }
      return this.makeSetter(entry.ns === 0 ? name : "", field.name, field.valueKind);
    });
    this.types[entry.id] = {
      kind: entry.kind,
      name,
      ns: entry.ns,
      cases: entry.cases.map((c) => this.string(c)),
      fields,
      tag: element ? name : "",
      setters
    };
  }

  /** One field's setter, following the spec's setter table. */
  private makeSetter(htmlTag: string, name: string, valueKind: number): Setter | null {
    if (
      valueKind === ValueKind.node ||
      valueKind === ValueKind.record ||
      valueKind === ValueKind.handler ||
      valueKind === ValueKind.function
    ) {
      return null;
    }
    const types = this.types;
    if (PROPERTY_FIELDS.has(name) && FORM_TAGS.has(htmlTag)) {
      if (name === "value") {
        if (htmlTag === "select") {
          return (el, value) => {
            this.pendingSelects.push([el, value]);
          };
        }
        return (el, value) => {
          (el as HTMLInputElement).value = propertyText(value, types);
        };
      }
      return (el, value) => {
        (el as unknown as Record<string, boolean>)[name] = value !== null && value.k === "bool" && value.v;
      };
    }
    return (el, value) => {
      if (value === null) {
        el.removeAttribute(name);
        return;
      }
      switch (value.k) {
        case "empty":
          el.removeAttribute(name);
          return;
        case "bool":
          if (value.v) {
            el.setAttribute(name, "");
          } else {
            el.removeAttribute(name);
          }
          return;
        case "int":
          el.setAttribute(name, value.v.toString());
          return;
        case "float":
          el.setAttribute(name, String(value.v));
          return;
        case "case":
          el.setAttribute(name, types[value.type]!.cases[value.index]!);
          return;
        case "string":
          el.setAttribute(name, value.v);
          return;
        default:
          // A value the table does not map (a list, a record, a node) removes the attribute, so the
          // attribute never shows a value the field no longer holds.
          el.removeAttribute(name);
          return;
      }
    };
  }

  private resolve(value: Value): MValue {
    switch (value.tag) {
      case "absent":
        throw new StreamError("absent where a value is required");
      case "empty":
        return { k: "empty" };
      case "bool":
        return { k: "bool", v: value.value };
      case "int":
        return { k: "int", v: value.value };
      case "float":
        return { k: "float", v: value.value };
      case "string":
        return { k: "string", v: this.string(value.id) };
      case "case":
        return { k: "case", type: value.type, index: value.index };
      case "node":
        if (!this.nodes.has(value.id)) {
          throw new StreamError(`node ${value.id} is not live`);
        }
        return { k: "node", key: value.id };
      case "list":
        return { k: "list", items: value.items.map((v) => this.resolve(v)) };
      case "record":
        return { k: "record", type: value.type, fields: value.fields.map(([f, v]) => [f, this.resolve(v)] as const) };
      case "open":
        return { k: "open", entries: value.entries.map(([n, v]) => [this.string(n), this.resolve(v)] as const) };
      case "handler":
        return { k: "handler", token: value.token, side: value.side, action: value.action };
      case "function":
        return { k: "function", module: this.string(value.module), name: this.string(value.name) };
    }
  }

  /** The DOM node for a content item or a root value. */
  private itemDom(value: MValue): Node {
    switch (value.k) {
      case "node":
        return this.nodes.get(value.key)!.dom;
      case "string":
        return this.doc.createTextNode(value.v);
      case "int":
        return this.doc.createTextNode(value.v.toString());
      case "float":
        return this.doc.createTextNode(String(value.v));
      case "record":
        return this.doc.createComment(this.types[value.type]?.name ?? "record");
      case "case":
        return this.doc.createComment(this.types[value.type]?.cases[value.index] ?? "case");
      default:
        return this.doc.createComment(value.k);
    }
  }

  private itemDoms(value: MValue | null | undefined): Node[] {
    return contentItems(value).map((v) => this.itemDom(v));
  }

  /**
   * Replaces a parent's children with a value's item nodes. It appends one fragment instead of
   * spreading the nodes into `replaceChildren`, which takes only so many arguments.
   */
  private replaceItems(parent: Element, value: MValue | null | undefined): void {
    parent.textContent = "";
    parent.appendChild(this.fragmentOf(contentItems(value)));
  }

  private fragmentOf(items: readonly MValue[]): DocumentFragment {
    const fragment = this.doc.createDocumentFragment();
    for (const item of items) {
      fragment.appendChild(this.itemDom(item));
    }
    return fragment;
  }

  /**
   * Refuses an op that would detach a template node without an id: nothing could free it or place
   * it again, so the producer never writes such an op.
   */
  private keepAnonymous(value: MValue | null | undefined): void {
    if (value === null || value === undefined) {
      return;
    }
    if (value.k === "node" && value.key >= ANONYMOUS_BASE) {
      throw new StreamError(`the op detaches node ${value.key}, a template node without an id`);
    }
    if (value.k === "list") {
      for (const item of value.items) {
        this.keepAnonymous(item);
      }
    }
  }

  /** A node's DOM before its fields are set: an element, a factory's node or a placeholder. */
  private nodeDom(type: number | null): Node {
    if (type === null) {
      return this.doc.createComment("open record");
    }
    const t = this.type(type);
    if (t.kind === TypeKind.element) {
      return this.doc.createElementNS(NAMESPACES[t.ns] ?? NAMESPACES[0]!, t.tag);
    }
    return this.doc.createComment(t.name);
  }

  /** Renders an external component through its factory, or leaves its placeholder. */
  private mountExternal(node: DNode): void {
    const type = this.types[node.type!]!;
    const factory = this.components[type.name];
    if (factory === undefined) {
      return;
    }
    const applier = this;
    const context: ExternalContext = {
      type: type.name,
      get fields() {
        return applier.hostFields(node);
      },
      dispatch: (field, args) => this.dispatchFrom(node, field, args ?? {})
    };
    const made = factory(context);
    const view: ExternalView = "nodeType" in made ? { node: made } : made;
    const placeholder = node.dom;
    node.view = view;
    node.dom = view.node;
    this.views.add(node);
    if (placeholder.parentNode !== null) {
      placeholder.parentNode.replaceChild(view.node, placeholder);
    }
  }

  /** A node's fields, built from its template's plan on first use. */
  private fields(node: DNode): Map<number, MValue> {
    if (node.fieldMap !== null) {
      return node.fieldMap;
    }
    const fields = new Map<number, MValue>();
    node.fieldMap = fields;
    const instance = node.instance;
    if (instance === null) {
      return fields;
    }
    const { resolved } = instance;
    for (const plan of instance.template.plans[node.index]!) {
      if (plan.single) {
        const e = plan.entries[0]!;
        const value =
          e.e === "static" ? e.value : e.e === "tnode" ? this.tnodeRef(instance, e.index) : resolved[e.index];
        if (value !== null && value !== undefined) {
          fields.set(plan.field, value);
        }
        continue;
      }
      const items: MValue[] = [];
      for (const e of plan.entries) {
        if (e.e === "tnode") {
          items.push(this.tnodeRef(instance, e.index));
        } else {
          for (const item of contentItems(e.e === "static" ? e.value : resolved[e.index])) {
            items.push(item);
          }
        }
      }
      fields.set(plan.field, listOf(items));
    }
    return fields;
  }

  /** A reference to an instance's tnode, which registers a tnode built without an id. */
  private tnodeRef(instance: Instance, index: number): MValue {
    const key = instance.keys[index]!;
    const node = instance.nodes[index]!;
    if (key >= ANONYMOUS_BASE && node.freed !== true) {
      this.nodes.set(key, node);
    }
    return { k: "node", key };
  }

  private namedOf(node: DNode): Map<string, MValue> {
    return (node.named ??= new Map());
  }

  private setField(node: DNode, field: number, value: MValue | null): void {
    if (value === null) {
      this.fields(node).delete(field);
    } else {
      this.fields(node).set(field, value);
    }
    if (node.type === null) {
      return;
    }
    const type = this.types[node.type]!;
    if (type.kind === TypeKind.element) {
      const setter = type.setters[field];
      if (setter === "content") {
        this.replaceItems(node.dom as Element, value);
      } else if (setter !== null && setter !== undefined) {
        setter(node.dom as Element, value);
      }
    } else if (node.view !== undefined) {
      this.dirty.add(node);
    }
  }

  private liveNode(id: number): DNode {
    const node = this.nodes.get(id);
    if (node === undefined) {
      throw new StreamError(`node ${id} is not live`);
    }
    return node;
  }

  /** A list op: the new items, and the content element when the field is an element's content. */
  private listField(id: number, field: number): [DNode, MValue[], Element | null] {
    const node = this.liveNode(id);
    const value = this.fields(node).get(field);
    const items = contentItems(value).slice();
    const type = node.type === null ? undefined : this.types[node.type];
    const content = type !== undefined && type.setters[field] === "content" ? (node.dom as Element) : null;
    return [node, items, content];
  }

  private storeList(node: DNode, field: number, items: MValue[]): void {
    const value = listOf(items);
    this.fields(node).set(field, value);
    if (node.type !== null) {
      const type = this.types[node.type]!;
      if (type.kind === TypeKind.element) {
        // An attribute or property field takes the new list through its setter, as a SET would.
        const setter = type.setters[field];
        if (setter !== null && setter !== undefined && setter !== "content") {
          setter(node.dom as Element, value);
        }
        return;
      }
    }
    if (node.view !== undefined) {
      this.dirty.add(node);
    }
  }

  private applyOp(op: Op): void {
    switch (op.op) {
      case "root": {
        const value = this.resolve(op.value);
        this.replaceItems(this.container, value);
        return;
      }
      case "create": {
        const node: DNode = {
          type: op.type,
          dom: this.nodeDom(op.type),
          fieldMap: new Map(),
          named: null,
          instance: null,
          index: 0
        };
        if (op.type === null) {
          const named = this.namedOf(node);
          for (const [name, v] of op.fields) {
            named.set(this.string(name), this.resolve(v));
          }
        } else {
          for (const [field, v] of op.fields) {
            this.setField(node, field, this.resolve(v));
          }
        }
        this.nodes.set(op.node, node);
        if (op.type !== null && this.types[op.type]!.kind === TypeKind.externalComponent) {
          this.mountExternal(node);
        }
        return;
      }
      case "instance":
        this.instance(op.base, op.template, op.values);
        return;
      case "set": {
        const node = this.liveNode(op.node);
        const value = op.value.tag === "absent" ? null : this.resolve(op.value);
        this.keepAnonymous(this.fields(node).get(op.field));
        this.setField(node, op.field, value);
        return;
      }
      case "setNamed": {
        const node = this.liveNode(op.node);
        const name = this.string(op.name);
        if (op.value.tag === "absent") {
          this.namedOf(node).delete(name);
        } else {
          this.namedOf(node).set(name, this.resolve(op.value));
        }
        return;
      }
      case "listSplice": {
        const [node, items, content] = this.listField(op.node, op.field);
        const inserted = op.values.map((v) => this.resolve(v));
        for (let i = op.position; i < op.position + op.remove; i++) {
          this.keepAnonymous(items[i]);
        }
        // Slices, not a spread into splice: an op can insert more items than a call takes arguments.
        const next = items.slice(0, op.position).concat(inserted, items.slice(op.position + op.remove));
        if (content !== null) {
          if (op.position === 0 && op.remove === content.childNodes.length) {
            content.textContent = "";
          } else {
            for (let i = 0; i < op.remove; i++) {
              content.childNodes[op.position]!.remove();
            }
          }
          if (inserted.length === 1) {
            content.insertBefore(this.itemDom(inserted[0]!), content.childNodes[op.position] ?? null);
          } else if (inserted.length > 1) {
            content.insertBefore(this.fragmentOf(inserted), content.childNodes[op.position] ?? null);
          }
        }
        this.storeList(node, op.field, next);
        return;
      }
      case "listSet": {
        const [node, items, content] = this.listField(op.node, op.field);
        const value = this.resolve(op.value);
        this.keepAnonymous(items[op.position]);
        items[op.position] = value;
        if (content !== null) {
          content.replaceChild(this.itemDom(value), content.childNodes[op.position]!);
        }
        this.storeList(node, op.field, items);
        return;
      }
      case "listMove": {
        const [node, items, content] = this.listField(op.node, op.field);
        const [item] = items.splice(op.from, 1);
        items.splice(op.to, 0, item!);
        if (content !== null) {
          const moved = content.childNodes[op.from]!;
          content.removeChild(moved);
          content.insertBefore(moved, content.childNodes[op.to] ?? null);
        }
        this.storeList(node, op.field, items);
        return;
      }
      case "free":
        this.release(op.node);
        return;
      default:
        throw new StreamError("a DOM host does not take realized-item ops");
    }
  }

  private release(key: number): void {
    const node = this.nodes.get(key);
    if (node !== undefined) {
      this.releaseNode(node, key);
    }
  }

  /** Frees a node and, as FREE does, every node it holds. */
  private releaseNode(node: DNode, key: number): void {
    if (node.freed === true) {
      return;
    }
    this.nodes.delete(key);
    node.freed = true;
    if (node.view !== undefined) {
      this.views.delete(node);
      this.dirty.delete(node);
      node.view.dispose?.();
    }
    const visit = (value: MValue | null | undefined): void => {
      if (value === null || value === undefined) {
        return;
      }
      if (value.k === "node") {
        this.release(value.key);
      } else if (value.k === "list") {
        value.items.forEach(visit);
      }
    };
    if (node.fieldMap !== null) {
      node.fieldMap.forEach(visit);
    } else if (node.instance !== null) {
      const { template, keys, nodes, resolved } = node.instance;
      for (const child of template.children[node.index]!) {
        this.releaseNode(nodes[child]!, keys[child]!);
      }
      for (const hole of template.holesOf[node.index]!) {
        visit(resolved[hole]);
      }
    }
    node.named?.forEach(visit);
  }

  /** Builds a template's static structure once: islands of DOM, paths, and field plans. */
  private defineTemplate(entry: TemplateEntry): void {
    const doms: Node[] = [];
    const places: [number, number[]][] = [];
    const islands: Node[] = [];
    const properties: [number, number, MValue][] = [];
    const plans: FieldPlan[][] = entry.tnodes.map(() => []);
    const planEntries = new Map<string, { tnode: number; field: number; list: PlanEntry[] }>();
    const add = (tnode: number, field: number, e: PlanEntry) => {
      const id = `${tnode}:${field}`;
      let plan = planEntries.get(id);
      if (plan === undefined) {
        plan = { tnode, field, list: [] };
        planEntries.set(id, plan);
      }
      plan.list.push(e);
    };
    entry.tnodes.forEach((tnode, index) => {
      for (const s of tnode.statics) {
        add(index, s.field, { e: "static", position: s.position, value: this.resolve(s.value) });
      }
      if (tnode.parent !== null && tnode.field !== null) {
        add(tnode.parent, tnode.field, { e: "tnode", position: tnode.position, index });
      }
    });
    entry.holes.forEach((hole, index) => {
      add(hole.tnode, hole.field, { e: "hole", position: hole.position, index, items: hole.kind === HoleKind.items });
    });
    const holeBefore = new Array<number>(entry.holes.length).fill(0);
    for (const { tnode, field, list } of planEntries.values()) {
      const single = list.some((e) => e.position === null);
      list.sort((a, b) => (a.position ?? 0) - (b.position ?? 0));
      let statics = 0;
      for (const e of list) {
        if (e.e === "hole") {
          holeBefore[e.index] = statics;
        } else {
          statics += e.e === "static" ? contentItems(e.value).length : 1;
        }
      }
      plans[tnode]!.push({ field, single, entries: list });
    }
    // The static DOM: each tnode's node, its attribute statics, and its content in position order.
    entry.tnodes.forEach((tnode) => {
      doms.push(this.nodeDom(tnode.type));
    });
    entry.tnodes.forEach((tnode, index) => {
      const type = this.type(tnode.type);
      if (type.kind !== TypeKind.element) {
        return;
      }
      const el = doms[index] as Element;
      for (const plan of plans[index]!) {
        const setter = type.setters[plan.field];
        if (setter === "content") {
          for (const e of plan.entries) {
            if (e.e === "static") {
              el.appendChild(this.fragmentOf(contentItems(e.value)));
            } else if (e.e === "tnode") {
              el.append(doms[e.index]!);
            }
          }
        } else if (setter !== null && setter !== undefined) {
          for (const e of plan.entries) {
            if (e.e === "static") {
              if (PROPERTY_FIELDS.has(type.fields[plan.field]!.name) && FORM_TAGS.has(type.tag)) {
                properties.push([index, plan.field, e.value]);
              } else {
                setter(el, e.value);
              }
            }
          }
        }
      }
    });
    for (const dom of doms) {
      if (dom.parentNode === null) {
        islands.push(dom);
      }
    }
    entry.tnodes.forEach((_, index) => {
      const dom = doms[index]!;
      const path: number[] = [];
      let at: Node = dom;
      while (at.parentNode !== null) {
        path.unshift(Array.prototype.indexOf.call(at.parentNode.childNodes, at) as number);
        at = at.parentNode;
      }
      places.push([islands.indexOf(at), path]);
    });
    this.templates[entry.id] = {
      types: entry.tnodes.map((t) => t.type),
      addressable: entry.tnodes.map((t) => t.addressable),
      places,
      islands,
      plans,
      holes: entry.holes.map((h, i) => ({ tnode: h.tnode, field: h.field, kind: h.kind, before: holeBefore[i]! })),
      properties,
      externals: entry.tnodes
        .flatMap((t, i) => (this.type(t.type).kind === TypeKind.externalComponent ? [i] : []))
        .reverse(),
      children: entry.tnodes.map((_, i) => entry.tnodes.flatMap((t, c) => (t.parent === i ? [c] : []))),
      holesOf: entry.tnodes.map((_, i) => entry.holes.flatMap((h, index) => (h.tnode === i ? [index] : [])))
    };
    this.stats.templatesBuilt++;
  }

  private instance(base: number, template: number, values: readonly Value[]): void {
    const tpl = this.templates[template];
    if (tpl === undefined) {
      throw new StreamError(`template ${template} is not defined`);
    }
    this.stats.templateClones++;
    const clones = tpl.islands.map((island) => island.cloneNode(true));
    const keys: number[] = [];
    const nodes: DNode[] = [];
    const resolved = values.map((v) => (v.tag === "absent" ? null : this.resolve(v)));
    const instance: Instance = { template: tpl, keys, nodes, resolved };
    let nextId = base;
    for (let index = 0; index < tpl.types.length; index++) {
      const [island, path] = tpl.places[index]!;
      let dom = clones[island]!;
      for (const step of path) {
        dom = dom.childNodes[step]!;
      }
      keys.push(tpl.addressable[index] ? nextId++ : this.nextAnonymous++);
      nodes.push({ type: tpl.types[index]!, dom, fieldMap: null, named: null, instance, index });
    }
    // Holes in the DOM: items holes in descending order per field, so each finds its static anchor.
    for (let i = tpl.holes.length - 1; i >= 0; i--) {
      const hole = tpl.holes[i]!;
      const value = resolved[i];
      const type = this.types[tpl.types[hole.tnode]!]!;
      if (type.kind !== TypeKind.element || value === null || value === undefined) {
        continue;
      }
      const setter = type.setters[hole.field];
      const el = nodes[hole.tnode]!.dom as Element;
      if (setter === "content") {
        const before = hole.kind === HoleKind.items ? (el.childNodes[hole.before] ?? null) : null;
        for (const dom of this.itemDoms(value)) {
          el.insertBefore(dom, before);
        }
      } else if (setter !== null && setter !== undefined) {
        setter(el, value);
      }
    }
    for (const [tnode, field, value] of tpl.properties) {
      const setter = this.types[tpl.types[tnode]!]!.setters[field];
      if (typeof setter === "function") {
        setter(nodes[tnode]!.dom as Element, value);
      }
    }
    // Only the addressable tnodes are registered now; the others when their parent's fields are built.
    for (let index = 0; index < nodes.length; index++) {
      if (tpl.addressable[index]) {
        this.nodes.set(keys[index]!, nodes[index]!);
      }
    }
    for (const index of tpl.externals) {
      this.mountExternal(nodes[index]!);
    }
  }

  /** A node's fields by name, as a factory sees them. */
  private hostFields(node: DNode): Record<string, HostField> {
    const out: Record<string, HostField> = {};
    if (node.type === null) {
      for (const [name, value] of this.namedOf(node)) {
        setOwn(out, name, this.hostField(value));
      }
      return out;
    }
    const type = this.types[node.type]!;
    for (const [field, value] of this.fields(node)) {
      setOwn(out, type.fields[field]!.name, this.hostField(value));
    }
    return out;
  }

  private hostField(value: MValue): HostField {
    switch (value.k) {
      case "empty":
        return [];
      case "bool":
      case "int":
      case "float":
      case "string":
        return value.v;
      case "case":
        return this.types[value.type]!.cases[value.index]!;
      case "node":
        return this.nodes.get(value.key)?.dom ?? null;
      case "list":
        return value.items.map((v) => this.hostField(v));
      case "record": {
        const type = this.types[value.type]!;
        const out: Record<string, HostField> = { $type: type.name };
        for (const [field, v] of value.fields) {
          setOwn(out, type.fields[field]!.name, this.hostField(v));
        }
        return out;
      }
      case "open": {
        const out: Record<string, HostField> = {};
        for (const [name, v] of value.entries) {
          setOwn(out, name, this.hostField(v));
        }
        return out;
      }
      case "handler":
        return { token: value.token, action: this.types[value.action]!.name };
      case "function":
        return { module: value.module, name: value.name };
    }
  }

  private dispatchFrom(node: DNode, fieldName: string, args: Readonly<Record<string, DispatchArg>>): boolean {
    if (node.type === null || node.freed === true || this.broken !== null) {
      return false;
    }
    const type = this.types[node.type]!;
    const field = type.fields.findIndex((f) => f.name === fieldName);
    const handler = field < 0 ? undefined : this.fields(node).get(field);
    if (handler === undefined || handler.k !== "handler") {
      return false;
    }
    const action = this.types[handler.action]!;
    const fields: [number, DispatchValue][] = [];
    for (const [name, arg] of Object.entries(args)) {
      const index = action.fields.findIndex((f) => f.name === name);
      if (index < 0) {
        throw new StreamError(`action ${action.name} has no field ${name}`);
      }
      fields.push([index, dispatchValue(arg)]);
    }
    // Encode first, so a value that fails to encode uses no sequence number.
    const batch = encodeDispatch({
      epoch: this.epoch,
      sequence: this.dispatchSequence,
      dispatches: [{ token: handler.token, value: { kind: "record", type: handler.action, fields } }]
    });
    this.dispatchSequence++;
    this.send(batch);
    return true;
  }
}

function propertyText(value: MValue | null, types: readonly DType[]): string {
  if (value === null) {
    return "";
  }
  switch (value.k) {
    case "string":
      return value.v;
    case "int":
      return value.v.toString();
    case "float":
      return String(value.v);
    case "case":
      return types[value.type]!.cases[value.index]!;
    default:
      return "";
  }
}

function dispatchValue(arg: DispatchArg): DispatchValue {
  switch (typeof arg) {
    case "boolean":
      return { kind: "bool", value: arg };
    case "bigint":
      return { kind: "int", value: arg };
    case "number":
      return { kind: "float", value: arg };
    case "string":
      return { kind: "string", value: arg };
  }
  if (Array.isArray(arg)) {
    return arg.length === 0 ? { kind: "empty" } : { kind: "list", items: arg.map(dispatchValue) };
  }
  return arg as DispatchValue;
}
