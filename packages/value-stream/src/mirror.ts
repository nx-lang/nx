/**
 * `HostMirror`: a host that keeps the session's value and validates every batch semantically. It
 * applies a batch to a copy of its state and keeps the copy only when every op and the end-of-batch
 * rule pass, so a refused batch leaves it unchanged. It reads its value back in the same tagged
 * JSON form as the Rust mirror, keeping ints and floats apart.
 */

import { compareCodePoints } from "./dispatch.js";
import {
  FIELD_FLAG_CONTENT,
  HoleKind,
  NONE,
  Occurrence,
  StreamError,
  TYPE_FLAG_UPDATE,
  TypeKind,
  decodeBatch,
  floatHex,
  type Batch,
  type Header,
  type Op,
  type TemplateEntry,
  type TypeEntry,
  type Value
} from "./wire.js";

/** A value as a host holds it: strings resolved, nodes by key. */
export type MValue =
  | { readonly k: "empty" }
  | { readonly k: "bool"; readonly v: boolean }
  | { readonly k: "int"; readonly v: bigint }
  | { readonly k: "float"; readonly v: number }
  | { readonly k: "string"; readonly v: string }
  | { readonly k: "case"; readonly type: number; readonly index: number }
  | { readonly k: "node"; readonly key: number }
  | { readonly k: "list"; readonly items: readonly MValue[] }
  | { readonly k: "record"; readonly type: number; readonly fields: readonly (readonly [number, MValue])[] }
  | { readonly k: "open"; readonly entries: readonly (readonly [string, MValue])[] }
  | { readonly k: "handler"; readonly token: number; readonly side: number; readonly action: number }
  | { readonly k: "function"; readonly module: string; readonly name: string };

export interface MField {
  readonly name: string;
  readonly valueKind: number;
  readonly occurrence: number;
  readonly flags: number;
  readonly action: number | null;
}

/** A type as a host holds it, its strings resolved. */
export interface MType {
  readonly kind: number;
  readonly flags: number;
  readonly module: string | null;
  readonly name: string;
  readonly ns: number;
  readonly union: number | null;
  readonly case: number | null;
  readonly fields: readonly MField[];
  readonly cases: readonly string[];
}

interface MTnode {
  readonly type: number;
  readonly addressable: boolean;
  readonly parent: number | null;
  readonly field: number | null;
  readonly position: number | null;
  readonly statics: readonly (readonly [number, number | null, MValue])[];
}

interface MTemplate {
  readonly tnodes: readonly MTnode[];
  readonly holes: TemplateEntry["holes"];
  readonly addressable: number;
}

/**
 * A live node. A typed node holds `fields` and an open record holds `named`; the map a node does
 * not use is one empty map every such node shares, which nothing writes to.
 */
export interface MNode {
  readonly type: number | null;
  readonly fields: Map<number, MValue>;
  readonly named: Map<string, MValue>;
  placed: boolean;
}

const NO_FIELDS = new Map<number, MValue>();
const NO_NAMED = new Map<string, MValue>();

/** A realized item: a content slot a producer realized for an element node, beside its fields. */
export interface MItem {
  /** The element node's wire id. */
  readonly node: number;
  /** The element's field the item belongs to. */
  readonly field: number;
  readonly index: number;
  readonly content: MValue;
}

/** The open-record entry that carries a host value's type name. */
export const TYPE_ENTRY = "$type";

/** A node key above every wire id, for a template tnode built without an id. */
const ANONYMOUS_BASE = 2 ** 32;

export type Tagged = { readonly [key: string]: unknown };

class State {
  started = false;
  epoch = 0;
  nextSequence = 0;
  strings: (string | null)[] = [];
  types: MType[] = [];
  templates: MTemplate[] = [];
  nodes = new Map<number, MNode>();
  root: MValue | null = null;
  /** The realized items by id, and how many each element node holds. */
  items = new Map<number, MItem>();
  itemNodes = new Map<number, number>();
  nextAnonymous = ANONYMOUS_BASE;
  freedNow = new Set<number>();

  clone(): State {
    const copy = new State();
    copy.started = this.started;
    copy.epoch = this.epoch;
    copy.nextSequence = this.nextSequence;
    copy.strings = this.strings.slice();
    copy.types = this.types.slice();
    copy.templates = this.templates.slice();
    for (const [key, node] of this.nodes) {
      copy.nodes.set(key, {
        type: node.type,
        fields: node.type === null ? NO_FIELDS : new Map(node.fields),
        named: node.type === null ? new Map(node.named) : NO_NAMED,
        placed: node.placed
      });
    }
    copy.root = this.root;
    copy.items = new Map(this.items);
    copy.itemNodes = new Map(this.itemNodes);
    copy.nextAnonymous = this.nextAnonymous;
    return copy;
  }

  apply(batch: Batch): void {
    this.started = true;
    this.epoch = batch.header.epoch;
    this.nextSequence = batch.header.sequence + 1;
    this.freedNow.clear();
    if (batch.strings.strings.length > 0) {
      if (batch.strings.firstId !== this.strings.length) {
        throw new StreamError(`new strings start at id ${batch.strings.firstId}, expected ${this.strings.length}`);
      }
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
      for (let id = first; id < first + count; id++) {
        if (typeof this.strings[id] !== "string") {
          throw new StreamError(`string ${id} is freed but not live`);
        }
        this.strings[id] = null;
      }
    }
    this.checkEnd();
  }

  string(id: number): string {
    const s = this.strings[id];
    if (s === undefined) {
      throw new StreamError(`string ${id} is not defined`);
    }
    if (s === null) {
      throw new StreamError(`string ${id} was freed`);
    }
    return s;
  }

  type(id: number): MType {
    const t = this.types[id];
    if (t === undefined) {
      throw new StreamError(`type ${id} is not defined`);
    }
    return t;
  }

  defineType(entry: TypeEntry): void {
    const fields = entry.fields.map((field) => {
      if (field.actionType !== null) {
        this.type(field.actionType);
      }
      return {
        name: this.string(field.name),
        valueKind: field.valueKind,
        occurrence: field.occurrence,
        flags: field.flags,
        action: field.actionType
      };
    });
    const cases = entry.cases.map((c) => this.string(c));
    if (entry.union !== null && entry.case !== null) {
      const union = this.type(entry.union);
      if (union.kind !== TypeKind.union || entry.case >= union.cases.length) {
        throw new StreamError(
          `type ${entry.id} names case ${entry.case} of type ${entry.union}, which is not such a case`
        );
      }
    }
    const type: MType = {
      kind: entry.kind,
      flags: entry.flags,
      module: entry.module === null ? null : this.string(entry.module),
      name: this.string(entry.name),
      ns: entry.ns,
      union: entry.union,
      case: entry.case,
      fields,
      cases
    };
    if (entry.id === this.types.length) {
      this.types.push(type);
      return;
    }
    const old = this.types[entry.id];
    if (old === undefined) {
      throw new StreamError(`type id ${entry.id} skips ahead; the next new type is ${this.types.length}`);
    }
    const sameHead =
      old.kind === type.kind &&
      old.flags === type.flags &&
      old.module === type.module &&
      old.name === type.name &&
      old.ns === type.ns &&
      old.union === type.union &&
      old.case === type.case &&
      old.cases.length === type.cases.length &&
      old.cases.every((c, i) => c === type.cases[i]);
    const prefix =
      type.fields.length >= old.fields.length &&
      old.fields.every((f, i) => {
        const g = type.fields[i]!;
        return (
          f.name === g.name &&
          f.valueKind === g.valueKind &&
          f.occurrence === g.occurrence &&
          f.flags === g.flags &&
          f.action === g.action
        );
      });
    if (!sameHead || !prefix) {
      throw new StreamError(`type ${entry.id} is sent again with a change other than appended fields`);
    }
    this.types[entry.id] = type;
  }

  defineTemplate(entry: TemplateEntry): void {
    if (entry.id !== this.templates.length) {
      throw new StreamError(`template id ${entry.id} is not the next id, ${this.templates.length}`);
    }
    const tnodes: MTnode[] = entry.tnodes.map((tnode, index) => {
      const type = this.type(tnode.type);
      if (type.kind === TypeKind.union) {
        throw new StreamError(`template ${entry.id}: tnode ${index} is a union`);
      }
      if (tnode.parent !== null && tnode.field !== null) {
        const parentType = this.type(entry.tnodes[tnode.parent]!.type);
        if (tnode.field >= parentType.fields.length) {
          throw new StreamError(`template ${entry.id}: tnode ${index}'s field ${tnode.field} is out of range`);
        }
      }
      const statics = tnode.statics.map((s) => {
        if (s.field >= type.fields.length) {
          throw new StreamError(`template ${entry.id}: a static's field ${s.field} is out of range`);
        }
        return [s.field, s.position, this.resolve(s.value, false)] as const;
      });
      return { ...tnode, statics };
    });
    for (const hole of entry.holes) {
      if (hole.field >= this.type(tnodes[hole.tnode]!.type).fields.length) {
        throw new StreamError(`template ${entry.id}: a hole's field ${hole.field} is out of range`);
      }
    }
    this.templates.push({ tnodes, holes: entry.holes, addressable: tnodes.filter((t) => t.addressable).length });
  }

  resolve(value: Value, allowNodes: boolean): MValue {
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
      case "case": {
        const union = this.type(value.type);
        if (union.kind !== TypeKind.union || value.index >= union.cases.length) {
          throw new StreamError(`case ${value.index} of type ${value.type} is not a union case`);
        }
        return { k: "case", type: value.type, index: value.index };
      }
      case "node":
        if (!allowNodes) {
          throw new StreamError(`node ${value.id} inside an inline record`);
        }
        if (!this.nodes.has(value.id)) {
          throw new StreamError(`node ${value.id} is not live`);
        }
        return { k: "node", key: value.id };
      case "list":
        return { k: "list", items: value.items.map((v) => this.resolve(v, allowNodes)) };
      case "record": {
        const record = this.type(value.type);
        if (record.kind !== TypeKind.record && record.kind !== TypeKind.unionCase) {
          throw new StreamError(`an inline record of type ${value.type}, which is not a record`);
        }
        return {
          k: "record",
          type: value.type,
          fields: value.fields.map(([field, v]) => {
            if (field >= record.fields.length) {
              throw new StreamError(`field ${field} of type ${value.type} is out of range`);
            }
            return [field, this.resolve(v, false)] as const;
          })
        };
      }
      case "open": {
        const entries: (readonly [string, MValue])[] = [];
        for (const [name, v] of value.entries) {
          const resolved = this.string(name);
          const last = entries[entries.length - 1];
          if (last !== undefined && compareCodePoints(last[0], resolved) >= 0) {
            throw new StreamError("an open record's names are not ascending");
          }
          entries.push([resolved, this.resolve(v, false)]);
        }
        return { k: "open", entries };
      }
      case "handler":
        this.type(value.action);
        return { k: "handler", token: value.token, side: value.side, action: value.action };
      case "function":
        return { k: "function", module: this.string(value.module), name: this.string(value.name) };
    }
  }

  place(value: MValue): void {
    if (value.k === "node") {
      const node = this.nodes.get(value.key);
      if (node === undefined) {
        throw new StreamError(`node ${value.key} is not live`);
      }
      if (node.placed) {
        throw new StreamError(`node ${value.key} is already placed`);
      }
      node.placed = true;
    } else if (value.k === "list") {
      for (const item of value.items) {
        this.place(item);
      }
    }
  }

  /**
   * Detaches the nodes a value places. A template node without an id can never be detached:
   * nothing could free it or place it again.
   */
  detach(value: MValue): void {
    if (value.k === "node") {
      if (value.key >= ANONYMOUS_BASE) {
        throw new StreamError(`the op detaches node ${value.key}, a template node without an id`);
      }
      const node = this.nodes.get(value.key);
      if (node !== undefined) {
        node.placed = false;
      }
    } else if (value.k === "list") {
      for (const item of value.items) {
        this.detach(item);
      }
    }
  }

  newId(id: number): number {
    if (id === NONE) {
      throw new StreamError("a node id is none");
    }
    if (this.nodes.has(id)) {
      throw new StreamError(`node ${id} is already live`);
    }
    if (this.freedNow.has(id)) {
      throw new StreamError(`node ${id} was freed in this batch`);
    }
    return id;
  }

  typedNode(id: number, field: number): MNode {
    const node = this.nodes.get(id);
    if (node === undefined) {
      throw new StreamError(`node ${id} is not live`);
    }
    if (node.type === null) {
      throw new StreamError(`node ${id} is an open record; use SET_NAMED`);
    }
    if (field >= this.types[node.type]!.fields.length) {
      throw new StreamError(`field ${field} of node ${id} is out of range`);
    }
    return node;
  }

  listItems(node: MNode, id: number, field: number): MValue[] | null {
    const value = node.fields.get(field);
    if (value === undefined) {
      return null;
    }
    if (value.k === "empty") {
      return [];
    }
    if (value.k === "list") {
      return value.items.slice();
    }
    throw new StreamError(`field ${field} of node ${id} does not hold a list`);
  }

  storeList(node: MNode, field: number, items: MValue[], wasPresent: boolean): void {
    if (items.length === 0) {
      if (wasPresent) {
        node.fields.set(field, { k: "empty" });
      }
    } else {
      node.fields.set(field, { k: "list", items });
    }
  }

  applyOp(op: Op): void {
    switch (op.op) {
      case "root": {
        const value = this.resolve(op.value, true);
        if (this.root !== null) {
          this.detach(this.root);
        }
        this.place(value);
        this.root = value;
        return;
      }
      case "create": {
        const key = this.newId(op.node);
        const created: MNode = {
          type: op.type,
          fields: op.type === null ? NO_FIELDS : new Map(),
          named: op.type === null ? new Map() : NO_NAMED,
          placed: false
        };
        if (op.type !== null) {
          const type = this.type(op.type);
          if (type.kind === TypeKind.union) {
            throw new StreamError(`CREATE of node ${op.node} with union type ${op.type}`);
          }
          for (const [field, v] of op.fields) {
            if (field >= type.fields.length) {
              throw new StreamError(`CREATE ${op.node}: field ${field} is out of range`);
            }
            const value = this.resolve(v, true);
            this.place(value);
            created.fields.set(field, value);
          }
        } else {
          let last: string | null = null;
          for (const [nameId, v] of op.fields) {
            const name = this.string(nameId);
            if (last !== null && compareCodePoints(last, name) >= 0) {
              throw new StreamError(`CREATE ${op.node}: names are not ascending`);
            }
            last = name;
            const value = this.resolve(v, true);
            this.place(value);
            created.named.set(name, value);
          }
        }
        this.nodes.set(key, created);
        return;
      }
      case "instance":
        this.instance(op.base, op.template, op.values);
        return;
      case "set": {
        const node = this.typedNode(op.node, op.field);
        const value = op.value.tag === "absent" ? null : this.resolve(op.value, true);
        const old = node.fields.get(op.field);
        if (old !== undefined) {
          node.fields.delete(op.field);
          this.detach(old);
        }
        if (value !== null) {
          this.place(value);
          node.fields.set(op.field, value);
        }
        return;
      }
      case "setNamed": {
        const node = this.nodes.get(op.node);
        if (node === undefined) {
          throw new StreamError(`node ${op.node} is not live`);
        }
        if (node.type !== null) {
          throw new StreamError(`SET_NAMED on node ${op.node}, which is not an open record`);
        }
        const name = this.string(op.name);
        const value = op.value.tag === "absent" ? null : this.resolve(op.value, true);
        const old = node.named.get(name);
        if (old !== undefined) {
          node.named.delete(name);
          this.detach(old);
        }
        if (value !== null) {
          this.place(value);
          node.named.set(name, value);
        }
        return;
      }
      case "listSplice": {
        const node = this.typedNode(op.node, op.field);
        const existing = this.listItems(node, op.node, op.field);
        const items = existing ?? [];
        if (op.position > items.length || op.position + op.remove > items.length) {
          throw new StreamError(`LIST_SPLICE at ${op.position} removing ${op.remove} of ${items.length} items`);
        }
        const inserted = op.values.map((v) => this.resolve(v, true));
        // Slices, not a spread into splice: an op can insert more items than a call takes arguments.
        const removed = items.slice(op.position, op.position + op.remove);
        const result = items.slice(0, op.position).concat(inserted, items.slice(op.position + op.remove));
        for (const value of removed) {
          this.detach(value);
        }
        for (const value of inserted) {
          this.place(value);
        }
        this.storeList(node, op.field, result, existing !== null);
        return;
      }
      case "listSet": {
        const node = this.typedNode(op.node, op.field);
        const items = this.listItems(node, op.node, op.field) ?? [];
        if (op.position >= items.length) {
          throw new StreamError(`LIST_SET at ${op.position} of ${items.length} items`);
        }
        const value = this.resolve(op.value, true);
        const old = items[op.position]!;
        items[op.position] = value;
        this.detach(old);
        this.place(value);
        this.storeList(node, op.field, items, true);
        return;
      }
      case "listMove": {
        const node = this.typedNode(op.node, op.field);
        const items = this.listItems(node, op.node, op.field) ?? [];
        if (op.from >= items.length || op.to >= items.length) {
          throw new StreamError(`LIST_MOVE ${op.from} to ${op.to} of ${items.length} items`);
        }
        const [item] = items.splice(op.from, 1);
        items.splice(op.to, 0, item!);
        this.storeList(node, op.field, items, true);
        return;
      }
      case "free": {
        const node = this.nodes.get(op.node);
        if (node === undefined) {
          throw new StreamError(`FREE of node ${op.node}, which is not live`);
        }
        if (node.placed) {
          throw new StreamError(`FREE of node ${op.node}, which is placed`);
        }
        this.release(op.node);
        return;
      }
      case "itemRealize": {
        const node = this.nodes.get(op.node);
        if (node === undefined) {
          throw new StreamError(`ITEM_REALIZE on node ${op.node}, which is not live`);
        }
        const type = node.type === null ? undefined : this.types[node.type];
        if (type === undefined || (type.kind !== TypeKind.element && type.kind !== TypeKind.externalComponent)) {
          throw new StreamError(`ITEM_REALIZE on node ${op.node}, which is not of an element type`);
        }
        if (op.field >= type.fields.length) {
          throw new StreamError(`ITEM_REALIZE: field ${op.field} of node ${op.node} is out of range`);
        }
        const value = this.resolve(op.value, true);
        const held = this.items.get(op.item);
        if (held === undefined) {
          this.itemNodes.set(op.node, (this.itemNodes.get(op.node) ?? 0) + 1);
        } else if (held.node !== op.node || held.field !== op.field) {
          throw new StreamError(
            `ITEM_REALIZE of item ${op.item}, which is realized under node ${held.node} field ${held.field}`
          );
        } else {
          this.detach(held.content);
        }
        this.place(value);
        this.items.set(op.item, { node: op.node, field: op.field, index: op.index, content: value });
        return;
      }
      case "itemIndex": {
        const held = this.items.get(op.item);
        if (held === undefined) {
          throw new StreamError(`ITEM_INDEX of item ${op.item}, which is not realized`);
        }
        this.items.set(op.item, { ...held, index: op.index });
        return;
      }
      case "itemRelease": {
        const held = this.items.get(op.item);
        if (held === undefined) {
          throw new StreamError(`ITEM_RELEASE of item ${op.item}, which is not realized`);
        }
        this.items.delete(op.item);
        this.detach(held.content);
        const count = this.itemNodes.get(held.node)! - 1;
        if (count === 0) {
          this.itemNodes.delete(held.node);
        } else {
          this.itemNodes.set(held.node, count);
        }
        return;
      }
    }
  }

  release(key: number): void {
    const node = this.nodes.get(key);
    if (node === undefined) {
      return;
    }
    if (this.itemNodes.has(key)) {
      throw new StreamError(`FREE releases node ${key}, which has realized items`);
    }
    this.nodes.delete(key);
    if (key < ANONYMOUS_BASE) {
      this.freedNow.add(key);
    }
    const children: number[] = [];
    for (const value of node.fields.values()) {
      collectNodes(value, children);
    }
    for (const value of node.named.values()) {
      collectNodes(value, children);
    }
    for (const child of children) {
      this.release(child);
    }
  }

  instance(base: number, template: number, values: readonly Value[]): void {
    const tpl = this.templates[template];
    if (tpl === undefined) {
      throw new StreamError(`template ${template} is not defined`);
    }
    if (values.length !== tpl.holes.length) {
      throw new StreamError(
        `INSTANCE of template ${template} has ${values.length} values for ${tpl.holes.length} holes`
      );
    }
    if (base + tpl.addressable > NONE) {
      throw new StreamError("INSTANCE's ids run past the id space");
    }
    for (let offset = 0; offset < tpl.addressable; offset++) {
      this.newId(base + offset);
    }
    const keys: number[] = [];
    let nextId = base;
    for (const tnode of tpl.tnodes) {
      keys.push(tnode.addressable ? nextId++ : this.nextAnonymous++);
    }
    // An entry is keyed by its tnode and field: as one number where the two fit in one exactly,
    // which they do for every template a batch of ordinary size holds, and as text otherwise.
    const entries = new Map<number | string, { tnode: number; field: number; list: [number | null, MValue[]][] }>();
    const entry = (tnode: number, field: number) => {
      const id = tnode < 0x200000 ? tnode * 0x100000000 + field : `${tnode}:${field}`;
      let e = entries.get(id);
      if (e === undefined) {
        e = { tnode, field, list: [] };
        entries.set(id, e);
      }
      return e;
    };
    tpl.tnodes.forEach((tnode, index) => {
      for (const [field, position, value] of tnode.statics) {
        entry(index, field).list.push([position, [value]]);
      }
      if (tnode.parent !== null && tnode.field !== null) {
        entry(tnode.parent, tnode.field).list.push([tnode.position, [{ k: "node", key: keys[index]! }]]);
      }
    });
    const holeValues: MValue[] = [];
    tpl.holes.forEach((hole, index) => {
      const value = values[index]!;
      if (value.tag === "absent") {
        if (hole.kind !== HoleKind.value) {
          throw new StreamError("an items hole's value is absent");
        }
        return;
      }
      const resolved = this.resolve(value, true);
      holeValues.push(resolved);
      let items: MValue[];
      if (hole.kind === HoleKind.items) {
        items = resolved.k === "empty" ? [] : resolved.k === "list" ? resolved.items.slice() : [resolved];
      } else {
        items = [resolved];
      }
      entry(hole.tnode, hole.field).list.push([hole.position, items]);
    });
    for (const value of holeValues) {
      this.place(value);
    }
    tpl.tnodes.forEach((tnode, index) => {
      this.nodes.set(keys[index]!, { type: tnode.type, fields: new Map(), named: NO_NAMED, placed: index !== 0 });
    });
    for (const { tnode, field, list } of entries.values()) {
      let value: MValue;
      if (list.length === 1 && list[0]![0] !== null) {
        // One source at a position: its items are the field's.
        const items = list[0]![1];
        value = items.length === 0 ? { k: "empty" } : { k: "list", items };
      } else if (list.some(([p]) => p === null)) {
        if (list.length !== 1) {
          throw new StreamError(`template ${template}: field ${field} of tnode ${tnode} has several sources`);
        }
        value = list[0]![1][0]!;
      } else {
        list.sort((a, b) => a[0]! - b[0]!);
        for (let i = 1; i < list.length; i++) {
          if (list[i]![0] === list[i - 1]![0]) {
            throw new StreamError(`template ${template}: two entries share a position in field ${field}`);
          }
        }
        const items = list.flatMap(([, i]) => i);
        value = items.length === 0 ? { k: "empty" } : { k: "list", items };
      }
      this.nodes.get(keys[tnode]!)!.fields.set(field, value);
    }
  }

  checkEnd(): void {
    let unplaced: number | undefined;
    for (const [key, node] of this.nodes) {
      if (!node.placed && (unplaced === undefined || key < unplaced)) {
        unplaced = key;
      }
    }
    if (unplaced !== undefined) {
      throw new StreamError(`the batch ends with node ${unplaced} live but not placed`);
    }
    const seen = new Set<number>();
    const stack: number[] = [];
    if (this.root !== null) {
      collectNodes(this.root, stack);
    }
    for (const item of this.items.values()) {
      collectNodes(item.content, stack);
    }
    while (stack.length > 0) {
      const key = stack.pop()!;
      if (seen.has(key)) {
        throw new StreamError(`node ${key} is reached twice`);
      }
      seen.add(key);
      const node = this.nodes.get(key)!;
      for (const value of node.fields.values()) {
        collectNodes(value, stack);
      }
      for (const value of node.named.values()) {
        collectNodes(value, stack);
      }
    }
    if (seen.size !== this.nodes.size) {
      throw new StreamError("some live nodes are placed in a cycle neither the root nor a realized item reaches");
    }
  }
}

/**
 * Sets an own enumerable property, as `JSON.parse` does. A plain assignment to `__proto__` would
 * set the prototype and drop the field.
 */
export function setOwn(target: Record<string, unknown>, name: string, value: unknown): void {
  Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
}

function collectNodes(value: MValue, out: number[]): void {
  if (value.k === "node") {
    out.push(value.key);
  } else if (value.k === "list") {
    for (const item of value.items) {
      collectNodes(item, out);
    }
  }
}

type Shape =
  | { readonly s: "omit" }
  | { readonly s: "null" }
  | { readonly s: "list"; readonly items: readonly MValue[] }
  | { readonly s: "value"; readonly value: MValue };

/**
 * How a field's value reads back: `empty` as the empty sequence (present and empty on an update
 * record, absent on a content field, an element's or a component's), and a list by the field's
 * occurrence or by the element content rule.
 */
function readShape(type: MType, field: MField, value: MValue): Shape {
  const content = (field.flags & FIELD_FLAG_CONTENT) !== 0;
  const elementContent = type.kind === TypeKind.element && content;
  if (value.k === "empty") {
    if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
      return { s: "null" };
    }
    if (content) {
      return { s: "omit" };
    }
  }
  if (value.k === "list") {
    const single = elementContent || field.occurrence === Occurrence.one || field.occurrence === Occurrence.optional;
    return single && value.items.length === 1
      ? { s: "value", value: value.items[0]! }
      : { s: "list", items: value.items };
  }
  return { s: "value", value };
}

function checkHeader(state: State, header: Header): void {
  if (header.reset) {
    if (state.started && header.epoch !== (state.epoch + 1) >>> 0) {
      throw new StreamError(
        `a reset must raise the epoch by one: expected ${state.epoch + 1}, received ${header.epoch}`
      );
    }
    return;
  }
  if (header.epoch !== state.epoch) {
    throw new StreamError(`expected epoch ${state.epoch}, received ${header.epoch}`);
  }
  if (header.sequence !== state.nextSequence) {
    throw new StreamError(`expected sequence ${state.nextSequence}, received ${header.sequence}`);
  }
}

/** A host that mirrors the session's value and validates semantics. */
export class HostMirror {
  private state = new State();

  /** Decodes and applies one batch. A refused batch leaves the mirror unchanged. */
  apply(bytes: Uint8Array | ArrayBuffer): void {
    this.applyBatch(decodeBatch(bytes));
  }

  /** Applies a decoded batch. A refused batch leaves the mirror unchanged. */
  applyBatch(batch: Batch): void {
    checkHeader(this.state, batch.header);
    const next = batch.header.reset ? new State() : this.state.clone();
    next.apply(batch);
    this.state = next;
  }

  get epoch(): number {
    return this.state.epoch;
  }

  get nextSequence(): number {
    return this.state.nextSequence;
  }

  get types(): readonly MType[] {
    return this.state.types;
  }

  get liveNodes(): number {
    return this.state.nodes.size;
  }

  node(id: number): MNode | undefined {
    return this.state.nodes.get(id);
  }

  get root(): MValue | null {
    return this.state.root;
  }

  /** The value read back in tagged JSON, as the goldens record it. */
  readTagged(): Tagged {
    const tokens = new Map<number, number>();
    return this.state.root === null ? { empty: true } : this.tagged(this.state.root, tokens);
  }

  /** The realized items by id. */
  get realizedItems(): ReadonlyMap<number, MItem> {
    return this.state.items;
  }

  /**
   * The realized items in tagged JSON, in ascending id: each item's id, its element's type name,
   * its field's name, its index and its content. Handler tokens are numbered by first appearance
   * after those of the root.
   */
  readItemsTagged(): Tagged[] {
    const tokens = new Map<number, number>();
    if (this.state.root !== null) {
      this.tagged(this.state.root, tokens);
    }
    return [...this.state.items]
      .sort(([a], [b]) => a - b)
      .map(([id, item]) => {
        const type = this.state.types[this.state.nodes.get(item.node)!.type!]!;
        return {
          item: id,
          element: type.name,
          field: type.fields[item.field]!.name,
          index: item.index,
          content: this.tagged(item.content, tokens)
        };
      });
  }

  private tagged(value: MValue, tokens: Map<number, number>): Tagged {
    const types = this.state.types;
    switch (value.k) {
      case "empty":
        return { empty: true };
      case "bool":
        return { bool: value.v };
      case "int":
        return { int: value.v.toString() };
      case "float":
        return { float: floatHex(value.v) };
      case "string":
        return { string: value.v };
      case "case": {
        const type = types[value.type]!;
        return { case: type.cases[value.index], union: type.name };
      }
      case "node": {
        const node = this.state.nodes.get(value.key)!;
        return node.type === null
          ? this.taggedOpen(node.named.entries(), tokens)
          : this.taggedRecord(
              node.type,
              [...node.fields.entries()].sort((a, b) => a[0] - b[0]),
              tokens
            );
      }
      case "list":
        return { list: value.items.map((v) => this.tagged(v, tokens)) };
      case "record":
        return this.taggedRecord(value.type, value.fields, tokens);
      case "open":
        return this.taggedOpen(value.entries, tokens);
      case "handler": {
        let order = tokens.get(value.token);
        if (order === undefined) {
          order = tokens.size;
          tokens.set(value.token, order);
        }
        return { handler: order, side: value.side, action: types[value.action]!.name };
      }
      case "function":
        return { function: { module: value.module, name: value.name } };
    }
  }

  private taggedRecord(
    typeId: number,
    fields: Iterable<readonly [number, MValue]>,
    tokens: Map<number, number>
  ): Tagged {
    const type = this.state.types[typeId]!;
    const out: Record<string, unknown> = {};
    for (const [field, value] of fields) {
      const def = type.fields[field]!;
      const shape = readShape(type, def, value);
      switch (shape.s) {
        case "omit":
          continue;
        case "null":
          setOwn(out, def.name, { null: true });
          break;
        case "list":
          setOwn(out, def.name, { list: shape.items.map((v) => this.tagged(v, tokens)) });
          break;
        case "value":
          setOwn(out, def.name, this.tagged(shape.value, tokens));
          break;
      }
    }
    return type.kind === TypeKind.element
      ? { element: type.name, ns: type.ns, fields: out }
      : { record: type.name, fields: out };
  }

  private taggedOpen(entries: Iterable<readonly [string, MValue]>, tokens: Map<number, number>): Tagged {
    const sorted = [...entries].sort((a, b) => compareCodePoints(a[0], b[0]));
    const out: Record<string, unknown> = {};
    for (const [name, value] of sorted) {
      setOwn(out, name, this.tagged(value, tokens));
    }
    return { open: out };
  }
}
