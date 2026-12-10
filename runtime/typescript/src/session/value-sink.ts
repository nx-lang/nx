/**
 * The value sink: the sink `renderOnce` replays a first build to, which builds the canonical host
 * value the ops describe (add-typescript-session D13).
 *
 * <para>It gives the value a host mirror gives for the same ops written as a batch, applied and
 * read back, without the batch, the mirror or the read: a node's value is built when its op
 * arrives, and a reference to a node is that value. The ops of a first build name a node only
 * after the op that made it, and place each node once, so no value is built twice and none is
 * shared.</para>
 *
 * <para>It checks nothing: the commit that numbers the ops makes the encoder's checks before any
 * op reaches a sink (`commit.ts`), and the templates come from an image the reader validated.</para>
 */

import { FIELD_FLAG_CONTENT, HoleKind, Occurrence, TYPE_FLAG_UPDATE, TypeKind } from "@nx-lang/value-stream";

import type { NxCanonicalValue } from "../host.js";
import { fail } from "../image.js";
import type { NxSink, SinkFrame, SinkValue, StreamTemplateEntry, StreamTypeEntry } from "./sink.js";

/** Where an item of a template node's field comes from: a static of the node, a child node or a hole. */
type Source =
  | { readonly position: number | null; readonly value: SinkValue; readonly tnode: undefined; readonly hole: undefined }
  | { readonly position: number | null; readonly value: undefined; readonly tnode: number; readonly hole: undefined }
  | { readonly position: number | null; readonly value: undefined; readonly tnode: undefined; readonly hole: number };

/** How an instance of a stream template is built: for each node, its fields in field order, each with its sources in position order. */
interface Plan {
  readonly tnodes: readonly {
    readonly type: number;
    /** The node's offset among the instance's node ids, or `undefined` for a node without an id. */
    readonly offset: number | undefined;
    readonly fields: readonly { readonly field: number; readonly sources: readonly Source[] }[];
  }[];
  /** The template's nodes, each after every node that is a child of it. */
  readonly order: readonly number[];
  /** Whether each hole takes items. */
  readonly items: readonly boolean[];
}

function plan(template: StreamTemplateEntry): Plan {
  const fields: Map<number, Source[]>[] = template.tnodes.map(() => new Map());
  const source = (tnode: number, field: number, entry: Source): void => {
    const held = fields[tnode]!.get(field);
    if (held === undefined) {
      fields[tnode]!.set(field, [entry]);
    } else {
      held.push(entry);
    }
  };
  const depths: number[] = [];
  let next = 0;
  const offsets = template.tnodes.map((tnode, index) => {
    for (const held of tnode.statics) {
      source(index, held.field, { position: held.position, value: held.value, tnode: undefined, hole: undefined });
    }
    if (tnode.parent !== null && tnode.field !== null) {
      source(tnode.parent, tnode.field, { position: tnode.position, value: undefined, tnode: index, hole: undefined });
    }
    let depth = 0;
    for (let at = tnode.parent; at !== null && depth <= template.tnodes.length; at = template.tnodes[at]?.parent ?? null) {
      depth += 1;
    }
    depths.push(depth);
    if (!tnode.addressable) {
      return undefined;
    }
    next += 1;
    return next - 1;
  });
  template.holes.forEach((hole, index) => {
    source(hole.tnode, hole.field, { position: hole.position, value: undefined, tnode: undefined, hole: index });
  });
  // A source at no position is its field's whole value and stands alone; the others are in position order.
  const ascending = (left: Source, right: Source): number => (left.position ?? -1) - (right.position ?? -1);
  return {
    tnodes: template.tnodes.map((tnode, index) => ({
      type: tnode.type,
      offset: offsets[index],
      fields: [...fields[index]!].sort((left, right) => left[0] - right[0]).map(([field, sources]) => ({ field, sources: sources.sort(ascending) })),
    })),
    order: template.tnodes.map((_, index) => index).sort((left, right) => depths[right]! - depths[left]! || right - left),
    items: template.holes.map((hole) => hole.kind === HoleKind.items),
  };
}

/**
 * Sets an own enumerable property, as `JSON.parse` does. A plain assignment to `__proto__` would
 * set the prototype and drop the field, so that one name is defined; every other is assigned,
 * which on an object literal is the same property and costs a tenth of defining it.
 */
function setOwn(target: Record<string, NxCanonicalValue>, name: string, value: NxCanonicalValue): void {
  if (name === "__proto__") {
    Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
  } else {
    target[name] = value;
  }
}

const EMPTY: SinkValue = { tag: "empty" };

/** A sink that builds the canonical host value of a first build. Its `end` returns the value. */
export class ValueSink implements NxSink<NxCanonicalValue> {
  readonly takesItems = false;
  #frame: SinkFrame | undefined;
  readonly #types: StreamTypeEntry[] = [];
  readonly #plans: Plan[] = [];
  /** The value of each node, by id. */
  readonly #nodes: (NxCanonicalValue | undefined)[] = [];
  #root: NxCanonicalValue = [];

  begin(frame: SinkFrame): void {
    this.#frame = frame;
  }

  type(id: number, type: StreamTypeEntry): void {
    this.#types[id] = type;
  }

  template(id: number, template: StreamTemplateEntry): void {
    this.#plans[id] = plan(template);
  }

  root(value: SinkValue): void {
    this.#root = this.#read(value);
  }

  create(node: number, type: number, fields: readonly (readonly [number, SinkValue])[]): void {
    const declared = this.#types[type]!;
    const out: Record<string, NxCanonicalValue> = { $type: declared.name };
    // A node's fields are read in field order, whatever order the op gives them in.
    let ordered = fields;
    for (let at = 1; at < fields.length; at += 1) {
      if (fields[at]![0] < fields[at - 1]![0]) {
        ordered = fields.slice().sort((left, right) => left[0] - right[0]);
        break;
      }
    }
    for (let at = 0; at < ordered.length; at += 1) {
      this.#field(out, declared, ordered[at]![0], ordered[at]![1]);
    }
    this.#nodes[node] = out;
  }

  createOpen(node: number, entries: readonly (readonly [string, SinkValue])[]): void {
    this.#nodes[node] = this.#open(entries);
  }

  instance(base: number, template: number, values: readonly SinkValue[]): void {
    const found = this.#plans[template]!;
    const built = new Array<NxCanonicalValue>(found.tnodes.length);
    for (const index of found.order) {
      const tnode = found.tnodes[index]!;
      const declared = this.#types[tnode.type]!;
      const out: Record<string, NxCanonicalValue> = { $type: declared.name };
      for (const { field, sources } of tnode.fields) {
        this.#sourced(out, declared, field, sources, found, values, built);
      }
      built[index] = out;
      if (tnode.offset !== undefined) {
        this.#nodes[base + tnode.offset] = out;
      }
    }
  }

  /** Sets a template node's field from its sources: the items of each that is present, or the one value at no position. */
  #sourced(
    out: Record<string, NxCanonicalValue>, declared: StreamTypeEntry, field: number, sources: readonly Source[], found: Plan,
    values: readonly SinkValue[], built: readonly NxCanonicalValue[],
  ): void {
    const type = declared;
    const info = type.fields[field]!;
    const content = (info.flags & FIELD_FLAG_CONTENT) !== 0;
    let items: NxCanonicalValue[] | undefined;
    for (let at = 0; at < sources.length; at += 1) {
      const from = sources[at]!;
      let value: SinkValue | undefined;
      let node: NxCanonicalValue | undefined;
      let spread = false;
      if (from.hole !== undefined) {
        value = values[from.hole]!;
        if (value.tag === "absent") {
          // A value hole that is absent is no source of its field.
          continue;
        }
        spread = found.items[from.hole]!;
      } else if (from.tnode !== undefined) {
        node = built[from.tnode]!;
      } else {
        value = from.value;
      }
      if (from.position === null) {
        // The field's whole value. An items hole gives its first item, as the mirror's instance does.
        if (node !== undefined) {
          setOwn(out, info.name, node);
        } else {
          const whole = spread && value!.tag === "list" ? value!.items[0] ?? EMPTY : value!;
          this.#field(out, type, field, whole);
        }
        return;
      }
      items ??= [];
      if (node !== undefined) {
        items.push(node);
      } else if (spread && value!.tag === "list") {
        for (const item of value!.items) {
          items.push(this.#read(item));
        }
      } else if (!(spread && value!.tag === "empty")) {
        items.push(this.#read(value!));
      }
    }
    if (items === undefined) {
      return;
    }
    // The field holds a list of the items, or the empty value: read as a field that holds either is.
    if (items.length === 0) {
      if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
        setOwn(out, info.name, null);
      } else if (!content) {
        setOwn(out, info.name, []);
      }
      return;
    }
    const single = (type.kind === TypeKind.element && content)
      || info.occurrence === Occurrence.one || info.occurrence === Occurrence.optional;
    setOwn(out, info.name, single && items.length === 1 ? items[0]! : items);
  }

  /** Reads one field of a record into `out`, shaped as a mirror's read shapes it. */
  #field(out: Record<string, NxCanonicalValue>, type: StreamTypeEntry, field: number, value: SinkValue): void {
    const declared = type.fields[field]!;
    const content = (declared.flags & FIELD_FLAG_CONTENT) !== 0;
    if (value.tag === "empty") {
      if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
        setOwn(out, declared.name, null);
        return;
      }
      if (content) {
        return;
      }
    }
    if (value.tag === "list") {
      const single = (type.kind === TypeKind.element && content)
        || declared.occurrence === Occurrence.one || declared.occurrence === Occurrence.optional;
      setOwn(out, declared.name, single && value.items.length === 1 ? this.#read(value.items[0]!) : this.#items(value.items));
      return;
    }
    setOwn(out, declared.name, this.#read(value));
  }

  #items(items: readonly SinkValue[]): NxCanonicalValue[] {
    const out = new Array<NxCanonicalValue>(items.length);
    for (let at = 0; at < items.length; at += 1) {
      out[at] = this.#read(items[at]!);
    }
    return out;
  }

  #open(entries: readonly (readonly [string, SinkValue])[]): NxCanonicalValue {
    const out: Record<string, NxCanonicalValue> = {};
    for (let at = 0; at < entries.length; at += 1) {
      setOwn(out, entries[at]![0], this.#read(entries[at]![1]));
    }
    return out;
  }

  #read(value: SinkValue): NxCanonicalValue {
    switch (value.tag) {
      case "absent":
        return fail("nx-ir-templates", "An op holds an absent value where a value is required.");
      case "empty":
        return [];
      case "bool":
        return value.value;
      case "int":
        return Number(value.value);
      case "float":
        return value.value;
      case "string":
        return value.value;
      case "case":
        return this.#types[this.#frame!.typeId(value.type)]!.cases[value.index]!;
      case "node": {
        const node = this.#nodes[value.id];
        return node === undefined ? fail("nx-ir-templates", `An op names node ${value.id} before the op that makes it.`) : node;
      }
      case "list":
        return this.#items(value.items);
      case "record": {
        const type = this.#types[this.#frame!.typeId(value.type)]!;
        const out: Record<string, NxCanonicalValue> = { $type: type.name };
        for (let at = 0; at < value.fields.length; at += 1) {
          this.#field(out, type, value.fields[at]![0], value.fields[at]![1]);
        }
        return out;
      }
      case "open":
        return this.#open(value.entries);
      case "handler":
        return {
          $type: "ActionHandler", action: this.#types[this.#frame!.typeId(value.action)]!.name, token: String(this.#frame!.token(value.handle)),
        };
      case "function":
        return { $type: "Function", module: value.module, name: value.name };
    }
  }

  set(): void {
    notFirst();
  }

  listSplice(): void {
    notFirst();
  }

  listSet(): void {
    notFirst();
  }

  listMove(): void {
    notFirst();
  }

  itemRealize(): void {
    notFirst();
  }

  itemIndex(): void {
    notFirst();
  }

  itemRelease(): void {
    notFirst();
  }

  free(): void {
    notFirst();
  }

  end(): NxCanonicalValue {
    return this.#root;
  }
}

function notFirst(): never {
  return fail("nx-ir-templates", "The value sink was given an op no first build writes.");
}
