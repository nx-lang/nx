/**
 * `DomSink`: renders a TypeScript session (`@nx-lang/ir-runtime/session`) into a container element
 * from the engine's ops, with no encoding, no string table and no decoding. It renders what
 * `DomApplier` renders, with the same setter table, namespaces, content children, factories and
 * placeholders (`../shared.ts`), and differs in how:
 *
 * - a template's static DOM is built once, and an instance clones it and reaches the nodes it needs
 *   by a walk of `firstChild` and `nextSibling` steps computed once, with a placeholder text node
 *   for a hole that is an element's only content;
 * - only the template nodes an op can name (addressable ones) and external components get a record
 *   when an instance is made; the others, and every node's fields, are made on first need;
 * - a string that replaces a string in a text position sets the text node's `data`;
 * - nodes are kept in a dense array by id, which the session's ids keep small (they are reused in
 *   runs).
 */

import { FIELD_FLAG_CONTENT, HoleKind, setOwn, TypeKind, type DispatchValue } from "@nx-lang/value-stream";
import type {
  NxActionDispatch,
  NxSink,
  SinkFrame,
  SinkValue,
  StreamTemplateEntry,
  StreamTypeEntry
} from "@nx-lang/ir-runtime/session";

import {
  defaultReport,
  Delegation,
  disposeAll,
  isProperty,
  listenedArgs,
  makeSetter,
  NAMESPACES,
  propertyText,
  reportSafely,
  type AttrValue,
  type DispatchArg,
  type ExternalContext,
  type ExternalFactory,
  type ExternalView,
  type HostField,
  type Setter
} from "../shared.js";

export interface DomSinkOptions {
  /** External-component factories by type name, as `DomApplierOptions` names them. */
  readonly components?: Readonly<Record<string, ExternalFactory>>;
  /**
   * Receives the first error a factory view's `dispose` threw during a reset or `dispose`, once
   * every other view has been disposed and the reset's call has built the new page (its `end`), or
   * `dispose` has removed the listeners. A handler that throws does not fail the reset: what it
   * throws goes to the default. The default is `reportError` where
   * the platform defines it and `console.error` where it does not.
   */
  onError?(error: unknown): void;
}

/** Counters that tests and benchmarks read. */
export interface DomSinkStats {
  templatesBuilt: number;
  templateClones: number;
  /** Text nodes whose `data` a flush set in place of replacing them. */
  textsInPlace: number;
}

/** What a factory's dispatch sends: one action for one token, to `dispatchActions`. */
export type DomSinkDispatch = (dispatch: NxActionDispatch) => void;

/**
 * A field value as the sink keeps it. Element fields keep the op's own values; the fields of an
 * external component or an open record are *owned*: a handler carries its token and its action's
 * stream type id, and a case or a record its stream type id, since a frame's handles and schema
 * keys mean nothing once its call has returned. `tnode` is a template node with no id, which a
 * template's content lists by its record.
 */
type Held =
  | SinkValue
  | { readonly tag: "tnode"; readonly rec: DNode }
  | { readonly tag: "owned-handler"; readonly token: number; readonly action: number }
  | { readonly tag: "owned-case"; readonly type: number; readonly index: number }
  | { readonly tag: "owned-record"; readonly type: number; readonly fields: readonly (readonly [number, Held])[] }
  | { readonly tag: "list"; readonly items: readonly Held[] }
  | { readonly tag: "open"; readonly entries: readonly (readonly [string, Held])[] };

/** A list the sink made, which list ops change in place. */
interface OwnList {
  readonly tag: "list";
  items: Held[];
  readonly own: true;
}

interface DType {
  readonly kind: number;
  readonly name: string;
  readonly ns: number;
  readonly cases: readonly string[];
  readonly fieldNames: readonly string[];
  /** An element type's tag; empty otherwise. */
  readonly tag: string;
  /** Per field: its setter, `"content"`, or `null` when ignored. */
  readonly setters: readonly (Setter | "content" | null)[];
  /** Per field: whether it is a property, set on each clone because cloning does not copy properties. */
  readonly properties: readonly boolean[];
}

interface DNode {
  readonly type: DType | null;
  dom: Node;
  /** The node's id, or -1 for a template node with no id. */
  readonly id: number;
  /** Its fields once something needed them; until then they are its instance's. */
  fields: Map<number, Held> | null;
  named: Map<string, Held> | null;
  readonly inst: Instance | null;
  readonly index: number;
  view: ExternalView | undefined;
  freed: boolean;
}

interface Instance {
  readonly tpl: DTemplate;
  readonly doms: readonly Node[];
  readonly recs: (DNode | undefined)[];
  readonly values: readonly SinkValue[];
}

type PlanEntry =
  | { readonly e: "static"; readonly position: number | null; readonly value: SinkValue }
  | { readonly e: "tnode"; readonly position: number | null; readonly index: number }
  | { readonly e: "hole"; readonly position: number | null; readonly index: number };

interface FieldPlan {
  readonly field: number;
  readonly single: boolean;
  readonly entries: readonly PlanEntry[];
}

/** How an instance sets a hole. */
const enum HoleMode {
  /** Not rendered: a hole of a node that is not an element, or of a field with no setter. */
  Skip,
  Attribute,
  /** An element's only content: the clone holds a placeholder text node for it. */
  Text,
  Content
}

interface DHole {
  readonly tnode: number;
  readonly field: number;
  readonly mode: HoleMode;
  readonly setter: Setter | null;
  /** For a content hole of items: the static children before it, where its items go. */
  readonly before: number;
  readonly items: boolean;
}

interface DTemplate {
  readonly types: readonly DType[];
  readonly addressable: readonly boolean[];
  readonly islands: readonly Node[];
  /**
   * How an instance reaches tnode `i`'s clone, in tnode order: from tnode `from[i]`'s node (or, when
   * negative, island `-1 - from[i]`), its first child when `first[i]`, then `next[i]` next siblings.
   */
  readonly from: Int32Array;
  readonly first: Uint8Array;
  readonly next: Int32Array;
  readonly plans: readonly (readonly FieldPlan[])[];
  readonly holes: readonly DHole[];
  /** Property statics: tnode, setter and the value. */
  readonly properties: readonly (readonly [number, Setter, AttrValue])[];
  /** The external tnodes, in reverse order, as `DomApplier` mounts them. */
  readonly externals: readonly number[];
  readonly children: readonly (readonly number[])[];
  readonly holesOf: readonly (readonly number[])[];
}

const EMPTY: readonly Held[] = [];

function contentItems(value: Held | null | undefined): readonly Held[] {
  if (value === null || value === undefined || value.tag === "empty" || value.tag === "absent") {
    return EMPTY;
  }
  return value.tag === "list" ? value.items : [value];
}

/** The text of a scalar that a content position shows as a text node, or `null`. */
function textOf(value: Held): string | null {
  switch (value.tag) {
    case "string":
      return value.value;
    case "int":
      return value.value.toString();
    case "float":
      return String(value.value);
    default:
      return null;
  }
}

function listOf(items: Held[]): Held {
  return items.length === 0 ? { tag: "empty" } : { tag: "list", items };
}

/** Renders a TypeScript session's ops into a container element. */
export class DomSink implements NxSink<void> {
  readonly takesItems = false;
  readonly stats: DomSinkStats = { templatesBuilt: 0, templateClones: 0, textsInPlace: 0 };
  private readonly doc: Document;
  private readonly components: Readonly<Record<string, ExternalFactory>>;
  private readonly report: (error: unknown) => void;
  private readonly delegation: Delegation;
  private dispatcher: DomSinkDispatch | null = null;
  private frame: SinkFrame | null = null;
  private typeEntries: StreamTypeEntry[] = [];
  private templateEntries: StreamTemplateEntry[] = [];
  private types: DType[] = [];
  private templates: DTemplate[] = [];
  private nodes: (DNode | undefined)[] = [];
  private views = new Set<DNode>();
  private dirty = new Set<DNode>();
  /** The first error a `dispose` threw in `clear()`, reported when the call ends. */
  private disposeFailure: { error: unknown } | null = null;
  private inCall = false;
  private pendingSelects: [Element, AttrValue][] = [];
  private readonly deferSelect = (el: Element, value: AttrValue): void => {
    this.pendingSelects.push([el, value]);
  };

  constructor(
    private readonly container: Element,
    options: DomSinkOptions = {}
  ) {
    this.doc = container.ownerDocument;
    this.components = options.components ?? {};
    this.report = options.onError ?? defaultReport;
    this.delegation = new Delegation(container);
  }

  /** Where a factory's dispatches go: `mountSession` connects the session here. */
  connect(dispatch: DomSinkDispatch | null): void {
    this.dispatcher = dispatch;
  }

  /** The event types the container has a delegated listener for, one listener each. */
  get listenedTypes(): readonly string[] {
    return this.delegation.listenedTypes;
  }

  /**
   * Whether a session call is writing to the sink: from its `begin` until its `end` returns.
   * `mountSession` flushes no dispatch while it is set.
   */
  get writing(): boolean {
    return this.inCall;
  }

  /** The DOM node of node `id`. */
  domOf(id: number): Node | undefined {
    return this.nodes[id]?.dom;
  }

  /**
   * Takes the sink down: disposes every factory view, as a reset does, empties the container,
   * removes the container's delegated listeners and disconnects the dispatches. Calling it again
   * does nothing more.
   */
  dispose(): void {
    this.dispatcher = null;
    this.inCall = false;
    this.clear();
    this.delegation.dispose();
    this.reportDisposeFailure();
  }

  // ---------------------------------------------------------------- the sink's calls

  begin(frame: SinkFrame): void {
    // One left by a call that failed before its `end`.
    this.reportDisposeFailure();
    this.inCall = true;
    // A reset, and the first build, start a new stream: its ids mean nothing to the last one.
    if (frame.reset || frame.sequence === 0) {
      this.clear();
    }
    this.frame = frame;
  }

  type(id: number, entry: StreamTypeEntry): void {
    this.typeEntries[id] = entry;
    this.types[id] = undefined as unknown as DType;
  }

  template(id: number, entry: StreamTemplateEntry): void {
    this.templateEntries[id] = entry;
    this.templates[id] = undefined as unknown as DTemplate;
  }

  root(value: SinkValue): void {
    this.container.textContent = "";
    this.container.appendChild(this.fragmentOf(contentItems(value)));
  }

  create(node: number, type: number, fields: readonly (readonly [number, SinkValue])[]): void {
    const t = this.typeById(type);
    const rec = this.record(t, this.placeholderOf(t), node, null, 0);
    rec.fields = new Map();
    this.nodes[node] = rec;
    if (t.kind === TypeKind.element) {
      for (const [field, value] of fields) {
        this.setField(rec, field, value);
      }
    } else {
      for (const [field, value] of fields) {
        if (value.tag !== "absent") {
          rec.fields.set(field, this.own(value));
        }
      }
      if (t.kind === TypeKind.externalComponent) {
        this.mount(rec);
      }
    }
  }

  createOpen(node: number, entries: readonly (readonly [string, SinkValue])[]): void {
    const rec = this.record(null, this.doc.createComment("open record"), node, null, 0);
    rec.named = new Map();
    for (const [name, value] of entries) {
      if (value.tag !== "absent") {
        rec.named.set(name, this.own(value));
      }
    }
    this.nodes[node] = rec;
  }

  instance(base: number, template: number, values: readonly SinkValue[]): void {
    const tpl = this.templates[template] ?? this.define(template);
    this.stats.templateClones++;
    const count = tpl.types.length;
    const islands = tpl.islands;
    const clones: Node[] = islands.length === 1 ? [islands[0]!.cloneNode(true)] : islands.map((i) => i.cloneNode(true));
    const doms = new Array<Node>(count);
    const { from, first, next } = tpl;
    for (let i = 0; i < count; i++) {
      const f = from[i]!;
      let dom = f < 0 ? clones[-1 - f]! : doms[f]!;
      if (first[i] === 1) {
        dom = dom.firstChild!;
      }
      for (let n = next[i]!; n > 0; n--) {
        dom = dom.nextSibling!;
      }
      doms[i] = dom;
    }
    const recs = new Array<DNode | undefined>(count);
    const inst: Instance = { tpl, doms, recs, values };
    let id = base;
    for (let i = 0; i < count; i++) {
      if (tpl.addressable[i]) {
        const rec = this.record(tpl.types[i]!, doms[i]!, id, inst, i);
        recs[i] = rec;
        this.nodes[id++] = rec;
      }
    }
    // Holes in descending order, so that each items hole finds its static anchor.
    const holes = tpl.holes;
    for (let i = holes.length - 1; i >= 0; i--) {
      const hole = holes[i]!;
      const value = values[i];
      if (hole.mode === HoleMode.Skip || value === undefined || value.tag === "absent") {
        if (hole.mode === HoleMode.Text) {
          doms[hole.tnode]!.firstChild!.remove();
        }
        continue;
      }
      const el = doms[hole.tnode] as Element;
      switch (hole.mode) {
        case HoleMode.Attribute:
          hole.setter!(el, this.attrOf(value));
          break;
        case HoleMode.Text: {
          // An items hole holds its one text as a list of one.
          const text = textOf(value.tag === "list" && value.items.length === 1 ? value.items[0]! : value);
          if (text !== null) {
            (el.firstChild as Text).data = text;
          } else {
            el.firstChild!.remove();
            el.appendChild(this.fragmentOf(contentItems(value)));
          }
          break;
        }
        default: {
          const before = hole.items ? (el.childNodes[hole.before] ?? null) : null;
          const items = contentItems(value);
          if (items.length === 1) {
            el.insertBefore(this.itemDom(items[0]!), before);
          } else if (items.length > 1) {
            el.insertBefore(this.fragmentOf(items), before);
          }
        }
      }
    }
    for (const [tnode, setter, value] of tpl.properties) {
      setter(doms[tnode] as Element, value);
    }
    for (const index of tpl.externals) {
      const rec = this.tnodeRecord(inst, index);
      this.fields(rec);
      this.mount(rec);
    }
  }

  set(node: number, field: number, value: SinkValue): void {
    this.setField(this.live(node), field, value);
  }

  listSplice(node: number, field: number, at: number, remove: number, values: readonly SinkValue[]): void {
    const rec = this.live(node);
    const list = this.ownList(rec, field);
    const items = list.items;
    const el = this.contentOf(rec, field);
    const inserted: readonly Held[] = ownsFields(rec) ? values.map((v) => this.own(v)) : values;
    if (el !== null) {
      if (remove > 0) {
        if (at === 0 && remove === items.length) {
          el.textContent = "";
        } else if (remove === 1) {
          el.removeChild(this.childAt(el, items, at));
        } else {
          for (let i = at + remove - 1; i >= at; i--) {
            el.removeChild(this.childAt(el, items, i));
          }
        }
      }
      if (inserted.length > 0) {
        const anchor = at + remove < items.length ? this.childAt(el, items, at + remove, remove) : null;
        el.insertBefore(inserted.length === 1 ? this.itemDom(inserted[0]!) : this.fragmentOf(inserted), anchor);
      }
    }
    if (remove === items.length && at === 0) {
      list.items = inserted.slice();
    } else if (inserted.length < 1000) {
      items.splice(at, remove, ...inserted);
    } else {
      list.items = items.slice(0, at).concat(inserted, items.slice(at + remove));
    }
    this.storeList(rec, field, list);
  }

  listSet(node: number, field: number, at: number, value: SinkValue): void {
    const rec = this.live(node);
    const list = this.ownList(rec, field);
    const items = list.items;
    const el = this.contentOf(rec, field);
    const held = ownsFields(rec) ? this.own(value) : value;
    if (el !== null) {
      const old = items[at]!;
      const oldText = textOf(old);
      const text = oldText === null ? null : textOf(held);
      if (text !== null) {
        if (text !== oldText) {
          (el.childNodes[at] as Text).data = text;
        }
        this.stats.textsInPlace++;
      } else {
        el.replaceChild(this.itemDom(held), this.childAt(el, items, at));
      }
    }
    items[at] = held;
    this.storeList(rec, field, list);
  }

  listMove(node: number, field: number, from: number, to: number): void {
    const rec = this.live(node);
    const list = this.ownList(rec, field);
    const items = list.items;
    const el = this.contentOf(rec, field);
    const item = items[from]!;
    if (el !== null) {
      const dom = this.childAt(el, items, from);
      el.removeChild(dom);
      items.splice(from, 1);
      el.insertBefore(dom, to < items.length ? this.childAt(el, items, to) : null);
    } else {
      items.splice(from, 1);
    }
    items.splice(to, 0, item);
    this.storeList(rec, field, list);
  }

  itemRealize(): void {
    this.noItems();
  }

  itemIndex(): void {
    this.noItems();
  }

  itemRelease(): void {
    this.noItems();
  }

  free(node: number): void {
    const rec = this.nodes[node];
    if (rec !== undefined) {
      this.release(rec);
    }
  }

  end(): undefined {
    try {
      this.finish();
    } finally {
      this.inCall = false;
      this.reportDisposeFailure();
    }
    return undefined;
  }

  private finish(): void {
    for (const [el, value] of this.pendingSelects) {
      (el as HTMLSelectElement).value = propertyText(value);
    }
    this.pendingSelects = [];
    // Taken before the loop: a view's `update` may dispatch, and a flush that runs from there must
    // not update this call's views again. A view freed during the loop (an `update` that unmounts)
    // is skipped, so no `update` comes after a `dispose`.
    const dirty = this.dirty;
    this.dirty = new Set();
    for (const rec of dirty) {
      if (rec.freed) {
        continue;
      }
      rec.view?.update?.(this.hostFields(rec));
    }
  }

  private reportDisposeFailure(): void {
    const failure = this.disposeFailure;
    if (failure !== null) {
      this.disposeFailure = null;
      reportSafely(this.report, failure.error);
    }
  }

  // ---------------------------------------------------------------- nodes and fields

  private noItems(): never {
    throw new Error("A DOM sink takes no realized items.");
  }

  private clear(): void {
    // Every node of the old stream is freed, so a context a factory kept cannot dispatch into the
    // new one, where its token and type id would mean something else.
    for (const rec of this.nodes) {
      if (rec !== undefined) {
        rec.freed = true;
      }
    }
    // The tables are emptied before any `dispose` runs, so a `dispose` that throws leaves a
    // consistent sink and no view is disposed twice.
    const views = this.views;
    for (const rec of views) {
      rec.freed = true;
    }
    this.views = new Set();
    this.dirty = new Set();
    this.pendingSelects = [];
    this.typeEntries = [];
    this.templateEntries = [];
    this.types = [];
    this.templates = [];
    this.nodes = [];
    const disposed = disposeAll([...views].map((rec) => rec.view));
    this.container.textContent = "";
    // Reported when the call ends, once the new page is built: a handler that writes into the
    // container would otherwise be overwritten by the reset.
    if (disposed.failed && this.disposeFailure === null) {
      this.disposeFailure = { error: disposed.error };
    }
  }

  private record(type: DType | null, dom: Node, id: number, inst: Instance | null, index: number): DNode {
    return { type, dom, id, fields: null, named: null, inst, index, view: undefined, freed: false };
  }

  private live(id: number): DNode {
    const rec = this.nodes[id];
    if (rec === undefined) {
      throw new Error(`node ${id} is not live`);
    }
    return rec;
  }

  /** The record of an instance's tnode, made on first need. */
  private tnodeRecord(inst: Instance, index: number): DNode {
    let rec = inst.recs[index];
    if (rec === undefined) {
      rec = this.record(inst.tpl.types[index]!, inst.doms[index]!, -1, inst, index);
      inst.recs[index] = rec;
    }
    return rec;
  }

  /** A node's fields, built from its instance's plan on first use. */
  private fields(rec: DNode): Map<number, Held> {
    if (rec.fields !== null) {
      return rec.fields;
    }
    const fields = new Map<number, Held>();
    rec.fields = fields;
    const inst = rec.inst;
    if (inst === null) {
      return fields;
    }
    const own = ownsFields(rec);
    const value = (v: SinkValue): Held => (own ? this.own(v) : v);
    const { values } = inst;
    for (const plan of inst.tpl.plans[rec.index]!) {
      if (plan.single) {
        const e = plan.entries[0]!;
        if (e.e === "tnode") {
          fields.set(plan.field, { tag: "tnode", rec: this.tnodeRecord(inst, e.index) });
        } else {
          const held = e.e === "static" ? e.value : values[e.index];
          if (held !== undefined && held.tag !== "absent") {
            fields.set(plan.field, value(held));
          }
        }
        continue;
      }
      const items: Held[] = [];
      for (const e of plan.entries) {
        if (e.e === "tnode") {
          items.push({ tag: "tnode", rec: this.tnodeRecord(inst, e.index) });
        } else {
          for (const item of contentItems(e.e === "static" ? e.value : values[e.index])) {
            items.push(value(item as SinkValue));
          }
        }
      }
      fields.set(plan.field, listOf(items));
    }
    return fields;
  }

  /** A field's list as one the sink owns, so that list ops change it in place. */
  private ownList(rec: DNode, field: number): OwnList {
    const fields = this.fields(rec);
    const held = fields.get(field);
    if (held !== undefined && (held as Partial<OwnList>).own === true) {
      return held as OwnList;
    }
    const list: OwnList = { tag: "list", items: contentItems(held).slice(), own: true };
    fields.set(field, list);
    return list;
  }

  /** After a list op: an attribute field takes the new list as a `SET` would; an external is marked. */
  private storeList(rec: DNode, field: number, list: OwnList): void {
    const type = rec.type;
    if (type === null) {
      return;
    }
    if (type.kind === TypeKind.element) {
      const setter = type.setters[field];
      if (setter !== null && setter !== undefined && setter !== "content") {
        setter(rec.dom as Element, null);
      }
    } else if (rec.view !== undefined) {
      this.dirty.add(rec);
    }
  }

  /** The element whose children a field's items are, or `null`. */
  private contentOf(rec: DNode, field: number): Element | null {
    const type = rec.type;
    return type !== null && type.kind === TypeKind.element && type.setters[field] === "content"
      ? (rec.dom as Element)
      : null;
  }

  /**
   * The DOM child of item `at`: a node's own DOM node when the item is a node, which needs no
   * walk of the children, and the child at that index otherwise. `shift` is how many items before
   * `at` have been removed from the DOM but not yet from `items`.
   */
  private childAt(el: Element, items: readonly Held[], at: number, shift = 0): Node {
    const item = items[at]!;
    if (item.tag === "node") {
      return this.nodes[item.id]!.dom;
    }
    if (item.tag === "tnode") {
      return item.rec.dom;
    }
    return el.childNodes[at - shift]!;
  }

  private setField(rec: DNode, field: number, value: SinkValue): void {
    const type = rec.type;
    const fields = this.fields(rec);
    if (type === null || type.kind !== TypeKind.element) {
      if (value.tag === "absent") {
        fields.delete(field);
      } else {
        fields.set(field, this.own(value));
      }
      if (rec.view !== undefined) {
        this.dirty.add(rec);
      }
      return;
    }
    const old = fields.get(field);
    if (value.tag === "absent") {
      fields.delete(field);
    } else {
      fields.set(field, value);
    }
    const setter = type.setters[field];
    if (setter === "content") {
      this.setContent(rec.dom as Element, old, value);
    } else if (setter !== null && setter !== undefined) {
      setter(rec.dom as Element, this.attrOf(value));
    }
  }

  /**
   * Replaces an element's children with a value's items. When the two lists are as long and differ
   * only in text, the text nodes are kept and their `data` set.
   */
  private setContent(el: Element, old: Held | undefined, value: SinkValue): void {
    const before = contentItems(old);
    const after = contentItems(value);
    if (before.length === after.length && before.length > 0) {
      let same = true;
      for (let i = 0; i < after.length && same; i++) {
        const a = before[i]!;
        const b = after[i]!;
        same = textOf(a) !== null ? textOf(b) !== null : sameNode(a, b);
      }
      if (same) {
        let child = el.firstChild;
        for (let i = 0; i < after.length; i++) {
          const text = textOf(after[i]!);
          if (text !== null) {
            if ((child as Text).data !== text) {
              (child as Text).data = text;
            }
            this.stats.textsInPlace++;
          }
          child = child!.nextSibling;
        }
        return;
      }
    }
    el.textContent = "";
    if (after.length === 1) {
      el.appendChild(this.itemDom(after[0]!));
    } else if (after.length > 1) {
      el.appendChild(this.fragmentOf(after));
    }
  }

  /** Frees a node and, as FREE does, every node it holds. */
  private release(rec: DNode): void {
    if (rec.freed) {
      return;
    }
    rec.freed = true;
    if (rec.id >= 0 && this.nodes[rec.id] === rec) {
      this.nodes[rec.id] = undefined;
    }
    if (rec.view !== undefined) {
      this.views.delete(rec);
      this.dirty.delete(rec);
      rec.view.dispose?.();
    }
    if (rec.fields !== null) {
      rec.fields.forEach(this.visit);
    } else if (rec.inst !== null) {
      this.releaseTnode(rec.inst, rec.index);
    }
    rec.named?.forEach(this.visit);
  }

  /** Frees what an instance's tnode holds while its fields are still the instance's. */
  private releaseTnode(inst: Instance, index: number): void {
    const { tpl, recs, values } = inst;
    for (const child of tpl.children[index]!) {
      const rec = recs[child];
      if (rec !== undefined) {
        this.release(rec);
      } else {
        this.releaseTnode(inst, child);
      }
    }
    for (const hole of tpl.holesOf[index]!) {
      const value = values[hole];
      if (value !== undefined) {
        this.visit(value);
      }
    }
  }

  private readonly visit = (value: Held): void => {
    switch (value.tag) {
      case "node": {
        const rec = this.nodes[value.id];
        if (rec !== undefined) {
          this.release(rec);
        }
        return;
      }
      case "tnode":
        this.release(value.rec);
        return;
      case "list":
        value.items.forEach(this.visit);
        return;
      default:
    }
  };

  // ---------------------------------------------------------------- types and templates

  private typeById(id: number): DType {
    const known = this.types[id];
    if (known !== undefined) {
      return known;
    }
    const entry = this.typeEntries[id];
    if (entry === undefined) {
      throw new Error(`type ${id} is not defined`);
    }
    const element = entry.kind === TypeKind.element;
    const htmlTag = element && entry.ns === 0 ? entry.name : "";
    const t: DType = {
      kind: entry.kind,
      name: entry.name,
      ns: entry.ns,
      cases: entry.cases,
      fieldNames: entry.fields.map((f) => f.name),
      tag: element ? entry.name : "",
      setters: entry.fields.map((field) => {
        if (!element) {
          return null;
        }
        if ((field.flags & FIELD_FLAG_CONTENT) !== 0) {
          return "content" as const;
        }
        return makeSetter(htmlTag, field.name, field.valueKind, this.deferSelect);
      }),
      properties: entry.fields.map((field) => element && isProperty(htmlTag, field.name))
    };
    this.types[id] = t;
    return t;
  }

  private typeOfKey(key: number): DType {
    return this.typeById(this.frame!.typeId(key));
  }

  /** Builds a template's static DOM once: islands, the walk to each tnode, field plans and holes. */
  private define(id: number): DTemplate {
    const entry = this.templateEntries[id];
    if (entry === undefined) {
      throw new Error(`template ${id} is not defined`);
    }
    const types = entry.tnodes.map((tnode) => this.typeById(tnode.type));
    const planLists = entry.tnodes.map(() => new Map<number, PlanEntry[]>());
    const add = (tnode: number, field: number, e: PlanEntry): void => {
      const byField = planLists[tnode]!;
      let list = byField.get(field);
      if (list === undefined) {
        list = [];
        byField.set(field, list);
      }
      list.push(e);
    };
    entry.tnodes.forEach((tnode, index) => {
      for (const { field, position, value } of tnode.statics) {
        add(index, field, { e: "static", position, value });
      }
      if (tnode.parent !== null && tnode.field !== null) {
        add(tnode.parent, tnode.field, { e: "tnode", position: tnode.position, index });
      }
    });
    entry.holes.forEach((hole, index) => {
      add(hole.tnode, hole.field, { e: "hole", position: hole.position, index });
    });
    const before = new Array<number>(entry.holes.length).fill(0);
    /** The holes that are their element's only content. */
    const alone = new Array<boolean>(entry.holes.length).fill(false);
    const plans = planLists.map((byField) => {
      const out: FieldPlan[] = [];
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
        if (list.length === 1 && list[0]!.e === "hole") {
          alone[list[0]!.index] = true;
        }
        out.push({ field, single, entries: list });
      }
      return out;
    });
    const doms = types.map((t) => this.placeholderOf(t));
    const properties: [number, Setter, AttrValue][] = [];
    types.forEach((type, index) => {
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
              if (type.properties[plan.field]) {
                properties.push([index, setter, this.attrOf(e.value)]);
              } else {
                setter(el, this.attrOf(e.value));
              }
            }
          }
        }
      }
    });
    const holes: DHole[] = entry.holes.map((hole, index) => {
      const type = types[hole.tnode]!;
      const setter = type.kind === TypeKind.element ? type.setters[hole.field] : null;
      let mode = HoleMode.Skip;
      if (setter === "content") {
        mode = alone[index] ? HoleMode.Text : HoleMode.Content;
      } else if (setter !== null && setter !== undefined) {
        mode = HoleMode.Attribute;
      }
      if (mode === HoleMode.Text) {
        doms[hole.tnode]!.appendChild(this.doc.createTextNode(""));
      }
      return {
        tnode: hole.tnode,
        field: hole.field,
        mode,
        setter: typeof setter === "function" ? setter : null,
        before: before[index]!,
        items: hole.kind === HoleKind.items
      };
    });
    const islands = doms.filter((dom) => dom.parentNode === null);
    const count = doms.length;
    const from = new Int32Array(count);
    const first = new Uint8Array(count);
    const next = new Int32Array(count);
    const tnodeOf = new Map<Node, number>(doms.map((dom, index) => [dom, index]));
    doms.forEach((dom, index) => {
      const parent = dom.parentNode;
      if (parent === null) {
        from[index] = -1 - islands.indexOf(dom);
        return;
      }
      // From the nearest earlier sibling that is a tnode, or else from the parent's first child.
      let steps = 0;
      let at: Node | null = dom.previousSibling;
      while (at !== null && !tnodeOf.has(at)) {
        steps++;
        at = at.previousSibling;
      }
      if (at !== null && tnodeOf.get(at)! < index) {
        from[index] = tnodeOf.get(at)!;
        next[index] = steps + 1;
      } else {
        from[index] = tnodeOf.get(parent)!;
        first[index] = 1;
        next[index] = Array.prototype.indexOf.call(parent.childNodes, dom) as number;
      }
    });
    // The walk reads each tnode after the one it starts from.
    from.forEach((f, index) => {
      if (f >= index) {
        throw new Error(`template ${id}: tnode ${index} is reached from a later tnode`);
      }
    });
    const externals = types.flatMap((t, i) => (t.kind === TypeKind.externalComponent ? [i] : [])).reverse();
    const tpl: DTemplate = {
      types,
      addressable: entry.tnodes.map((t) => t.addressable),
      islands,
      from,
      first,
      next,
      plans,
      holes,
      properties,
      externals,
      children: entry.tnodes.map((_, i) => entry.tnodes.flatMap((t, c) => (t.parent === i ? [c] : []))),
      holesOf: entry.tnodes.map((_, i) => entry.holes.flatMap((h, index) => (h.tnode === i ? [index] : [])))
    };
    this.templates[id] = tpl;
    this.stats.templatesBuilt++;
    return tpl;
  }

  // ---------------------------------------------------------------- values

  private placeholderOf(t: DType): Node {
    if (t.kind === TypeKind.element) {
      return this.doc.createElementNS(NAMESPACES[t.ns] ?? NAMESPACES[0]!, t.tag);
    }
    return this.doc.createComment(t.name);
  }

  /** A value as the setter table reads it. */
  private attrOf(value: Held): AttrValue {
    switch (value.tag) {
      case "bool":
        return value.value;
      case "int":
        return value.value.toString();
      case "float":
        return String(value.value);
      case "case":
        return this.typeOfKey(value.type).cases[value.index]!;
      case "owned-case":
        return this.typeById(value.type).cases[value.index]!;
      case "string":
        return value.value;
      default:
        return null;
    }
  }

  /** A value of an external component's or an open record's field, as the sink keeps it. */
  private own(value: SinkValue): Held {
    switch (value.tag) {
      case "handler":
        return { tag: "owned-handler", token: this.frame!.token(value.handle), action: this.frame!.typeId(value.action) };
      case "case":
        return { tag: "owned-case", type: this.frame!.typeId(value.type), index: value.index };
      case "record":
        return {
          tag: "owned-record",
          type: this.frame!.typeId(value.type),
          fields: value.fields.map(([field, inner]) => [field, this.own(inner)] as const)
        };
      case "list":
        return { tag: "list", items: value.items.map((item) => this.own(item)) };
      case "open":
        return { tag: "open", entries: value.entries.map(([name, inner]) => [name, this.own(inner)] as const) };
      default:
        return value;
    }
  }

  /** The DOM node for a content item or a root value. */
  private itemDom(value: Held): Node {
    switch (value.tag) {
      case "node":
        return this.nodes[value.id]!.dom;
      case "tnode":
        return value.rec.dom;
      case "string":
        return this.doc.createTextNode(value.value);
      case "int":
        return this.doc.createTextNode(value.value.toString());
      case "float":
        return this.doc.createTextNode(String(value.value));
      case "record":
        return this.doc.createComment(this.typeOfKey(value.type).name);
      case "owned-record":
        return this.doc.createComment(this.typeById(value.type).name);
      case "case":
        return this.doc.createComment(this.typeOfKey(value.type).cases[value.index]!);
      case "owned-case":
        return this.doc.createComment(this.typeById(value.type).cases[value.index]!);
      case "owned-handler":
        return this.doc.createComment("handler");
      default:
        return this.doc.createComment(value.tag);
    }
  }

  private fragmentOf(items: readonly Held[]): DocumentFragment {
    const fragment = this.doc.createDocumentFragment();
    for (let i = 0; i < items.length; i++) {
      fragment.appendChild(this.itemDom(items[i]!));
    }
    return fragment;
  }

  // ---------------------------------------------------------------- external components

  private mount(rec: DNode): void {
    const type = rec.type!;
    const factory = this.components[type.name];
    if (factory === undefined) {
      return;
    }
    const sink = this;
    const context: ExternalContext = {
      type: type.name,
      get fields() {
        return sink.hostFields(rec);
      },
      dispatch: (field, args) => this.dispatchFrom(rec, field, args ?? {}),
      listen: (element, eventType, field, args) => {
        // A context kept past its node's free, a reset or the unmount adds no listener back.
        if (rec.freed) {
          return;
        }
        this.delegation.listen(element, eventType, (event) => {
          const fields = listenedArgs(args, event);
          if (fields !== null) {
            this.dispatchFrom(rec, field, fields);
          }
        });
      }
    };
    const made = factory(context);
    const view: ExternalView = "nodeType" in made ? { node: made } : made;
    const placeholder = rec.dom;
    rec.view = view;
    rec.dom = view.node;
    this.views.add(rec);
    if (placeholder.parentNode !== null) {
      placeholder.parentNode.replaceChild(view.node, placeholder);
    }
    if (rec.inst !== null) {
      (rec.inst.doms as Node[])[rec.index] = view.node;
    }
  }

  /** A node's fields by name, as a factory sees them. */
  private hostFields(rec: DNode): Record<string, HostField> {
    const out: Record<string, HostField> = {};
    if (rec.type === null) {
      for (const [name, value] of rec.named ?? []) {
        setOwn(out, name, this.hostField(value));
      }
      return out;
    }
    const names = rec.type.fieldNames;
    for (const [field, value] of this.fields(rec)) {
      setOwn(out, names[field]!, this.hostField(value));
    }
    return out;
  }

  private hostField(value: Held): HostField {
    switch (value.tag) {
      case "absent":
        return null;
      case "empty":
        return [];
      case "bool":
      case "int":
      case "float":
      case "string":
        return value.value;
      case "owned-case":
        return this.typeById(value.type).cases[value.index]!;
      case "case":
        return this.typeOfKey(value.type).cases[value.index]!;
      case "node":
        return this.nodes[value.id]?.dom ?? null;
      case "tnode":
        return value.rec.dom;
      case "list":
        return value.items.map((item) => this.hostField(item));
      case "owned-record": {
        const type = this.typeById(value.type);
        const out: Record<string, HostField> = { $type: type.name };
        for (const [field, inner] of value.fields) {
          setOwn(out, type.fieldNames[field]!, this.hostField(inner));
        }
        return out;
      }
      case "record": {
        const type = this.typeOfKey(value.type);
        const out: Record<string, HostField> = { $type: type.name };
        for (const [field, inner] of value.fields) {
          setOwn(out, type.fieldNames[field]!, this.hostField(inner as Held));
        }
        return out;
      }
      case "open": {
        const out: Record<string, HostField> = {};
        for (const [name, inner] of value.entries) {
          setOwn(out, name, this.hostField(inner as Held));
        }
        return out;
      }
      case "owned-handler":
        return { token: value.token, action: this.typeById(value.action).name };
      case "handler":
        return { token: this.frame!.token(value.handle), action: this.typeOfKey(value.action).name };
      case "function":
        return { module: value.module, name: value.name };
    }
  }

  private dispatchFrom(rec: DNode, fieldName: string, args: Readonly<Record<string, DispatchArg>>): boolean {
    if (rec.freed || rec.type === null || this.dispatcher === null) {
      return false;
    }
    const field = rec.type.fieldNames.indexOf(fieldName);
    const handler = field < 0 ? undefined : this.fields(rec).get(field);
    if (handler === undefined || handler.tag !== "owned-handler") {
      return false;
    }
    const action: Record<string, unknown> = { $type: this.typeById(handler.action).name };
    for (const name of Object.keys(args)) {
      setOwn(action, name, this.hostArg(args[name]!));
    }
    this.dispatcher({ token: handler.token, action });
    return true;
  }

  /** A factory's argument as the host value `dispatchActions` reads. */
  private hostArg(arg: DispatchArg): unknown {
    switch (typeof arg) {
      case "boolean":
      case "string":
      case "number":
        return arg;
      case "bigint":
        return hostInt(arg);
    }
    if (Array.isArray(arg)) {
      return (arg as DispatchArg[]).map((item) => this.hostArg(item));
    }
    return this.hostDispatchValue(arg as DispatchValue);
  }

  private hostDispatchValue(value: DispatchValue): unknown {
    switch (value.kind) {
      case "empty":
        return [];
      case "int":
        return hostInt(value.value);
      case "bool":
      case "float":
      case "string":
        return value.value;
      case "case":
        return this.typeById(value.type).cases[value.index];
      case "list":
        return value.items.map((item) => this.hostDispatchValue(item));
      case "record": {
        const type = this.typeById(value.type);
        const out: Record<string, unknown> = { $type: type.name };
        for (const [field, inner] of value.fields) {
          setOwn(out, type.fieldNames[field]!, this.hostDispatchValue(inner));
        }
        return out;
      }
      case "open": {
        const out: Record<string, unknown> = {};
        for (const [name, inner] of value.entries) {
          setOwn(out, name, this.hostDispatchValue(inner));
        }
        return out;
      }
    }
  }
}

/**
 * An int as a host value: a number, which a host value holds ints as. One beyond the safe integers
 * stays a bigint, which `dispatchActions` refuses, rather than arrive rounded.
 */
function hostInt(value: bigint): number | bigint {
  const number = Number(value);
  return Number.isSafeInteger(number) ? number : value;
}

/** Whether a node's fields are kept owned: those of an external component, a data node or an open record. */
function ownsFields(rec: DNode): boolean {
  return rec.type === null || rec.type.kind !== TypeKind.element;
}

function sameNode(a: Held, b: Held): boolean {
  if (a.tag === "node" && b.tag === "node") {
    return a.id === b.id;
  }
  return false;
}
