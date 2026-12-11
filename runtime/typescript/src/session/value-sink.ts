/**
 * The value sink: what `renderOnce` gives a first build's ops to, which builds the canonical host
 * value they describe (add-typescript-session D13).
 *
 * <para>It gives the value a host mirror gives for the same ops written as a batch, applied and
 * read back, without the batch, the mirror or the read: a node's value is built when its op is
 * reached, and a reference to a node is that value. The ops of a first build name a node only
 * after the op that made it, and place each node once, so no value is built twice and none is
 * shared.</para>
 *
 * <para>It reads the op log itself, with the schema, and not through `replay` (`sink.ts`): a
 * replay tells a sink each type and template as an entry numbered for the call, which a render
 * would build for every template it instantiates and use once. How an instance of a stream
 * template is put together depends on the template alone, so it is found once for a program and
 * kept by the template (the design's *As built (part C1)* has what that saved).</para>
 *
 * <para>It checks nothing: the commit that numbers the ops makes the encoder's checks first
 * (`commit.ts`), and the templates come from an image the reader validated.</para>
 */

import { HoleKind, Occurrence, TypeKind } from "@nx-lang/value-stream";

import type { NxCanonicalValue } from "../host.js";
import { fail } from "../image.js";
import { typeStatic, type SOp, type Sv } from "./commit.js";
import type { StaticValue, StreamTemplate } from "./derive.js";
import { DECLARED_ANY, type Schema, type SchemaType } from "./schema.js";

/** Where an item of a template node's field comes from: a static of the node, a child node or a hole. */
type Source =
  | { readonly position: number | undefined; readonly value: StaticValue; readonly tnode: undefined; readonly hole: undefined }
  | { readonly position: number | undefined; readonly value: undefined; readonly tnode: number; readonly hole: undefined }
  | { readonly position: number | undefined; readonly value: undefined; readonly tnode: undefined; readonly hole: number };

/** How an instance of a stream template is built: for each node, its fields in field order, each with its sources in position order. */
interface Plan {
  readonly tnodes: readonly {
    /** The schema key of the node's type. */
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

/** The plan of each stream template instantiated so far: a template is its program's, or its engine's, and is not changed once derived. */
const plans = new WeakMap<StreamTemplate, Plan>();

function planOf(template: StreamTemplate): Plan {
  let found = plans.get(template);
  if (found === undefined) {
    found = plan(template);
    plans.set(template, found);
  }
  return found;
}

function plan(template: StreamTemplate): Plan {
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
    for (const [field, position, value] of tnode.statics) {
      source(index, field, { position, value, tnode: undefined, hole: undefined });
    }
    if (tnode.parent !== undefined && tnode.field !== undefined) {
      source(tnode.parent, tnode.field, { position: tnode.position, value: undefined, tnode: index, hole: undefined });
    }
    let depth = 0;
    for (let at = tnode.parent; at !== undefined && depth <= template.tnodes.length; at = template.tnodes[at]?.parent) {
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

const EMPTY: Sv = { tag: "empty" };

/**
 * The canonical host value the ops of a first build describe: `[]` when they set no root.
 * `tokens` gives the token the commit gave each handler the ops hold.
 */
export function sinkValue(schema: Schema, ops: readonly SOp[], tokens: ReadonlyMap<number, number>): NxCanonicalValue {
  return new ValueSink(schema, tokens).read(ops);
}

class ValueSink {
  /** The value of each node, by id. */
  readonly #nodes: (NxCanonicalValue | undefined)[] = [];
  /** A template's statics typed against the schema, as the commit types them: each once for the call. */
  readonly #typed = new Map<Source, Sv>();

  constructor(readonly schema: Schema, readonly tokens: ReadonlyMap<number, number>) {}

  read(ops: readonly SOp[]): NxCanonicalValue {
    let root: NxCanonicalValue = [];
    for (let at = 0; at < ops.length; at += 1) {
      const op = ops[at]!;
      switch (op.op) {
        case "root":
          root = this.#read(op.value);
          break;
        case "create":
          this.#nodes[op.node] = this.#create(this.schema.get(op.type), op.fields);
          break;
        case "createOpen":
          this.#nodes[op.node] = this.#open(op.named);
          break;
        case "instance":
          this.#instance(op.base, planOf(op.template), op.values);
          break;
        default:
          return fail("nx-ir-templates", `The value sink was given '${op.op}', an op no first build writes.`);
      }
    }
    return root;
  }

  #create(type: SchemaType, fields: readonly (readonly [number, Sv])[]): NxCanonicalValue {
    const out: Record<string, NxCanonicalValue> = { $type: type.name };
    // A node's fields are read in field order, whatever order the op gives them in.
    let ordered = fields;
    for (let at = 1; at < fields.length; at += 1) {
      if (fields[at]![0] < fields[at - 1]![0]) {
        ordered = fields.slice().sort((left, right) => left[0] - right[0]);
        break;
      }
    }
    for (let at = 0; at < ordered.length; at += 1) {
      this.#field(out, type, ordered[at]![0], ordered[at]![1]);
    }
    return out;
  }

  #instance(base: number, found: Plan, values: readonly Sv[]): void {
    const built = new Array<NxCanonicalValue>(found.tnodes.length);
    for (const index of found.order) {
      const tnode = found.tnodes[index]!;
      const type = this.schema.get(tnode.type);
      const out: Record<string, NxCanonicalValue> = { $type: type.name };
      for (const { field, sources } of tnode.fields) {
        this.#sourced(out, type, field, sources, found, values, built);
      }
      built[index] = out;
      if (tnode.offset !== undefined) {
        this.#nodes[base + tnode.offset] = out;
      }
    }
  }

  /** A static of a template typed against the schema, as an op's value is. */
  #static(from: Source & { readonly value: StaticValue }, type: SchemaType, field: number): Sv {
    let typed = this.#typed.get(from);
    if (typed === undefined) {
      typed = typeStatic(this.schema, from.value, type.fields[field]?.declared ?? DECLARED_ANY);
      this.#typed.set(from, typed);
    }
    return typed;
  }

  /** Sets a template node's field from its sources: the items of each that is present, or the one value at no position. */
  #sourced(
    out: Record<string, NxCanonicalValue>, type: SchemaType, field: number, sources: readonly Source[], found: Plan,
    values: readonly Sv[], built: readonly NxCanonicalValue[],
  ): void {
    const info = type.fields[field]!;
    let items: NxCanonicalValue[] | undefined;
    for (let at = 0; at < sources.length; at += 1) {
      const from = sources[at]!;
      let value: Sv | undefined;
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
        value = this.#static(from, type, field);
      }
      if (from.position === undefined) {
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
      if (type.update) {
        setOwn(out, info.name, null);
      } else if (!info.content) {
        setOwn(out, info.name, []);
      }
      return;
    }
    const single = (type.kind === TypeKind.element && info.content)
      || info.occurrence === Occurrence.one || info.occurrence === Occurrence.optional;
    setOwn(out, info.name, single && items.length === 1 ? items[0]! : items);
  }

  /** Reads one field of a record into `out`, shaped as a mirror's read shapes it. */
  #field(out: Record<string, NxCanonicalValue>, type: SchemaType, field: number, value: Sv): void {
    const declared = type.fields[field]!;
    if (value.tag === "empty") {
      if (type.update) {
        setOwn(out, declared.name, null);
        return;
      }
      if (declared.content) {
        return;
      }
    }
    if (value.tag === "list") {
      const single = (type.kind === TypeKind.element && declared.content)
        || declared.occurrence === Occurrence.one || declared.occurrence === Occurrence.optional;
      setOwn(out, declared.name, single && value.items.length === 1 ? this.#read(value.items[0]!) : this.#items(value.items));
      return;
    }
    setOwn(out, declared.name, this.#read(value));
  }

  #items(items: readonly Sv[]): NxCanonicalValue[] {
    const out = new Array<NxCanonicalValue>(items.length);
    for (let at = 0; at < items.length; at += 1) {
      out[at] = this.#read(items[at]!);
    }
    return out;
  }

  #open(entries: readonly (readonly [string, Sv])[]): NxCanonicalValue {
    const out: Record<string, NxCanonicalValue> = {};
    for (let at = 0; at < entries.length; at += 1) {
      setOwn(out, entries[at]![0], this.#read(entries[at]![1]));
    }
    return out;
  }

  #read(value: Sv): NxCanonicalValue {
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
        return this.schema.get(value.type).cases[value.index]!;
      case "node": {
        const node = this.#nodes[value.id];
        return node === undefined ? fail("nx-ir-templates", `An op names node ${value.id} before the op that makes it.`) : node;
      }
      case "list":
        return this.#items(value.items);
      case "record": {
        const type = this.schema.get(value.type);
        const out: Record<string, NxCanonicalValue> = { $type: type.name };
        for (let at = 0; at < value.fields.length; at += 1) {
          this.#field(out, type, value.fields[at]![0], value.fields[at]![1]);
        }
        return out;
      }
      case "open":
        return this.#open(value.entries);
      case "handler":
        return { $type: "ActionHandler", action: this.schema.get(value.action).name, token: String(this.tokens.get(value.handle)) };
      case "function":
        return { $type: "Function", module: value.module, name: value.name };
    }
  }
}
