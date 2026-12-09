/**
 * Stream templates derived from IR templates, by the rule of the `value-stream` capability, as
 * `nx-value-stream`'s `templates.rs` derives them.
 *
 * <para>The input is a template of a module's templates section. Each of its template nodes is
 * resolved against the module and the schema: what it constructs, its static entries read as
 * values, and its holes. Authored components become holes, since hosts see rendered output, and
 * their content subtrees become templates of their own. Spreads become one value hole per field
 * they can set, defaults become value holes, and a field with several sources gets one value
 * hole. Inline records fold into their parent's field. Each namespace context of an IR template
 * is its own stream template.</para>
 */

import { constantKinds, fail, nodeKinds, type NxPreparedModule } from "../image.js";
import { DECLARED_ANY, DECLARED_FLOAT, DECLARED_FLOAT32, Namespace, Occurrence, Schema, TypeKind, ValueKind, type Declared } from "./schema.js";

const NONE = 0xffffffff;
/** Bit 30 of a component field reference: the field is a handler, indexing the emit list. */
export const HANDLER_FIELD = 0x4000_0000;

/** The kinds of an IR template hole. */
export const IrHoleKind = { value: 0, items: 1, default: 2, spread: 3 } as const;
/** The kinds of a stream template hole. */
export const StreamHoleKind = { value: 0, items: 1 } as const;

/** A template node of the templates section. */
export interface IrTnode {
  readonly node: number;
  readonly shape: number;
  /** `NONE` for the root. */
  readonly parent: number;
  readonly field: number;
  readonly position: number;
  readonly staticStart: number;
  readonly staticCount: number;
  readonly holeStart: number;
  readonly holeCount: number;
}

export interface IrStatic {
  readonly field: number;
  readonly position: number;
  readonly node: number;
}

export interface IrHole {
  readonly kind: number;
  readonly tnode: number;
  readonly field: number;
  readonly position: number;
  /** The hole's expression, or `NONE`. */
  readonly node: number;
  readonly extra: number;
}

/** A template of a module's templates section, read out of its cells. */
export interface IrTemplate {
  readonly declaration: number;
  readonly case: number;
  readonly handler: number;
  readonly root: number;
  readonly nodes: readonly IrTnode[];
  readonly statics: readonly IrStatic[];
  readonly holes: readonly IrHole[];
  readonly spreadFields: readonly (readonly number[])[];
}

/** Reads template `index` of a module's templates section, which preparing the module validated. */
export function readIrTemplate(module: NxPreparedModule, index: number): IrTemplate {
  const section = module.artifact.templatesSection!;
  const cells = section.templates.pool.subarray(section.templates.offsets[index]!, section.templates.offsets[index + 1]!);
  let at = 4;
  const nodes: IrTnode[] = [];
  for (let left = cells[at++]!; left > 0; left -= 1, at += 9) {
    nodes.push({
      node: cells[at]!, shape: cells[at + 1]!, parent: cells[at + 2]!, field: cells[at + 3]!, position: cells[at + 4]!,
      staticStart: cells[at + 5]!, staticCount: cells[at + 6]!, holeStart: cells[at + 7]!, holeCount: cells[at + 8]!,
    });
  }
  const statics: IrStatic[] = [];
  for (let left = cells[at++]!; left > 0; left -= 1, at += 3) {
    statics.push({ field: cells[at]!, position: cells[at + 1]!, node: cells[at + 2]! });
  }
  const holes: IrHole[] = [];
  for (let left = cells[at++]!; left > 0; left -= 1, at += 6) {
    holes.push({
      kind: cells[at]!, tnode: cells[at + 1]!, field: cells[at + 2]!, position: cells[at + 3]!, node: cells[at + 4]!,
      extra: cells[at + 5]!,
    });
  }
  const spreadFields: number[][] = [];
  for (let left = cells[at++]!; left > 0; left -= 1) {
    const count = cells[at++]!;
    spreadFields.push(Array.from(cells.subarray(at, at + count)));
    at += count;
  }
  return { declaration: cells[0]!, case: cells[1]!, handler: cells[2]!, root: cells[3]!, nodes, statics, holes, spreadFields };
}

/**
 * A static entry's literal as the field's value. An int is a `bigint`, exact beyond 2^53; a number
 * at a `float32` field is rounded to the nearest `float32`.
 */
export type StaticValue =
  | { readonly tag: "bool"; readonly value: boolean }
  | { readonly tag: "int"; readonly value: bigint }
  | { readonly tag: "float"; readonly value: number }
  | { readonly tag: "string"; readonly value: string }
  | { readonly tag: "array"; readonly items: readonly StaticValue[] }
  /** An inline record with no holes: its properties by name, in the order of the names' UTF-8 bytes. */
  | { readonly tag: "record"; readonly typeName: string; readonly properties: readonly (readonly [string, StaticValue])[] };

/** What an IR template node constructs, resolved against the schema. */
type Construct =
  /** An element, whose field references index its module's shape for the tag: these names. */
  | { readonly kind: "element"; readonly tag: string; readonly names: readonly string[] }
  | { readonly kind: "record"; readonly key: number }
  | { readonly kind: "component"; readonly key: number }
  /** A constant case of a linked union, which the section may hold as a template node. */
  | { readonly kind: "constantCase"; readonly name: string }
  /** A record or a union case of a module the schema does not hold: one hole the producer fills whole. */
  | { readonly kind: "foreign" };

interface ViewHole {
  readonly kind: number;
  /** For a spread, the field references its binding bags can set. */
  readonly spread: readonly number[];
  readonly field: number | undefined;
  readonly position: number | undefined;
  /** Its index in the IR template's hole list. */
  readonly index: number;
}

interface ViewTnode {
  readonly construct: Construct;
  readonly parent: number | undefined;
  readonly field: number | undefined;
  readonly position: number | undefined;
  readonly statics: readonly (readonly [number, number | undefined, StaticValue])[];
  readonly holes: readonly ViewHole[];
  /** Its index in the IR template. */
  readonly origin: number;
}

/** Where a stream hole's value comes from, for the engine that fills it. */
export type HoleSource =
  /** An IR value, items or default hole: the IR template's node and its index in the template's hole list. */
  | { readonly kind: "hole"; readonly tnode: number; readonly hole: number }
  /** One field of a spread hole, absent when no bag set it. */
  | { readonly kind: "spreadField"; readonly tnode: number; readonly hole: number; readonly field: number }
  /** A static entry overridden by another source of the same field. */
  | { readonly kind: "static"; readonly tnode: number; readonly field: number }
  /** Several sources of one field, computed in evaluation order. */
  | { readonly kind: "merged"; readonly sources: readonly HoleSource[] }
  /** The rendered output of an authored component. */
  | { readonly kind: "component"; readonly tnode: number }
  /** A whole inline record that holds a hole. */
  | { readonly kind: "inlineRecord"; readonly tnode: number };

export interface StreamTnode {
  readonly type: number;
  addressable: boolean;
  readonly parent: number | undefined;
  readonly field: number | undefined;
  readonly position: number | undefined;
  /** `[field, position, value]`, sorted by field and then position, no position first. */
  readonly statics: [number, number | undefined, StaticValue][];
  /** The IR template's node it came from. */
  readonly irTnode: number;
}

export interface StreamHole {
  readonly tnode: number;
  readonly field: number;
  readonly position: number | undefined;
  readonly kind: number;
  readonly source: HoleSource;
}

/** A stream template, before the encoder gives it an id. */
export interface StreamTemplate {
  readonly ns: number;
  readonly tnodes: StreamTnode[];
  readonly holes: StreamHole[];
}

/** What an IR template derives to in one namespace context. */
export type Derivation =
  | { readonly kind: "template"; readonly template: StreamTemplate }
  /** All its nodes are inline records: the value is sent inline. */
  | { readonly kind: "inline" }
  /** Its root is an authored component: the component's body templates go in its place. */
  | { readonly kind: "componentBody"; readonly component: number };

/** A derivation, with the templates of the authored components' content subtrees. */
export interface Derived {
  readonly root: Derivation;
  /** `[the IR template's node at the subtree's root, its derivation]`. */
  readonly content: [number, Derived][];
}

function refuse(message: string): never {
  return fail("nx-ir-templates", message);
}

const opt = (cell: number): number | undefined => (cell === NONE ? undefined : cell);
const positionKey = (position: number | undefined): number => position ?? -1;

const encoder = new TextEncoder();
/** Orders two names by their UTF-8 bytes, as a Rust `BTreeMap<String, _>` does. */
function compareBytes(left: string, right: string): number {
  if (left === right) {
    return 0;
  }
  const a = encoder.encode(left);
  const b = encoder.encode(right);
  const length = Math.min(a.length, b.length);
  for (let index = 0; index < length; index += 1) {
    if (a[index] !== b[index]) {
      return a[index]! - b[index]!;
    }
  }
  return a.length - b.length;
}

const numberCells = new DataView(new ArrayBuffer(8));

/**
 * A static entry's literal as the field's value: a number at a `float32` field rounded to the
 * nearest `float32`, and an integer at a float field a float.
 */
function staticValue(module: NxPreparedModule, node: number, declared: Declared): StaticValue {
  const image = module.artifact;
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.bool:
      return { tag: "bool", value: entry[1] !== 0 };
    case nodeKinds.string:
      return { tag: "string", value: image.string(entry[1]!) };
    case nodeKinds.number: {
      const constant = image.entry("constants", entry[1]!);
      numberCells.setUint32(0, constant[1] ?? 0, true);
      numberCells.setUint32(4, constant[2] ?? 0, true);
      if (constant[0] === constantKinds.int) {
        const value = numberCells.getBigInt64(0, true);
        if (declared === DECLARED_FLOAT32) {
          return { tag: "float", value: Math.fround(Number(value)) };
        }
        return declared === DECLARED_FLOAT ? { tag: "float", value: Number(value) } : { tag: "int", value };
      }
      if (constant[0] === constantKinds.float) {
        const value = numberCells.getFloat64(0, true);
        return { tag: "float", value: declared === DECLARED_FLOAT32 ? Math.fround(value) : value };
      }
      return refuse("a static number is not an int or float constant");
    }
    case nodeKinds.array:
      if (entry[1] !== 0) {
        refuse("a static array is not empty");
      }
      return { tag: "array", items: [] };
    case nodeKinds.unionCase:
      return { tag: "string", value: image.string(entry[3]!) };
    default:
      return refuse("a static entry's node is not a literal");
  }
}

/** Resolves a template of `module`'s templates section against the schema. */
function resolve(schema: Schema, module: NxPreparedModule, shapes: readonly [string, string[]][], template: IrTemplate): ViewTnode[] {
  const image = module.artifact;
  return template.nodes.map((tnode, index): ViewTnode => {
    const entry = image.entry("nodes", tnode.node);
    const kind = entry[0];
    let construct: Construct;
    if (kind === nodeKinds.element) {
      const shape = shapes[tnode.shape];
      if (shape === undefined) {
        return refuse(`tnode ${index}: shape ${tnode.shape} is out of range`);
      }
      construct = { kind: "element", tag: shape[0], names: shape[1] };
    } else if (kind === nodeKinds.record || kind === nodeKinds.component || kind === nodeKinds.unionCase) {
      const slot = entry[1]!;
      const identity = image.modules[slot]?.identity;
      if (identity === undefined) {
        return refuse(`module slot ${slot} is out of range`);
      }
      const name = image.string(entry[2]!);
      const key = schema.byModuleName(identity, name);
      const found = key === undefined ? undefined : schema.get(key);
      const wrongKind = (): never => refuse(`tnode ${index}: ${name} is not what node ${tnode.node} constructs`);
      if (key === undefined || found === undefined) {
        if (kind === nodeKinds.component) {
          return refuse(`${identity}: ${name} is not in the schema`);
        }
        // A record or a union the schema does not hold: one hole.
        construct = { kind: "foreign" };
      } else if (kind === nodeKinds.component) {
        if (found.kind !== TypeKind.externalComponent && found.kind !== TypeKind.authoredComponent) {
          wrongKind();
        }
        construct = { kind: "component", key };
      } else if (kind === nodeKinds.unionCase) {
        const caseName = image.string(entry[3]!);
        const at = found.kind === TypeKind.union ? found.cases.indexOf(caseName) : -1;
        if (at < 0) {
          return refuse(`tnode ${index}: ${name} has no case ${caseName}`);
        }
        if (found.constantCases[at] === true) {
          construct = { kind: "constantCase", name: caseName };
        } else {
          const caseKey = schema.byModuleName(identity, `${name}.${caseName}`);
          if (caseKey === undefined) {
            return refuse(`${identity}: ${name}.${caseName} is not in the schema`);
          }
          construct = { kind: "record", key: caseKey };
        }
      } else {
        if (found.kind !== TypeKind.record) {
          wrongKind();
        }
        construct = { kind: "record", key };
      }
    } else {
      return refuse(`tnode ${index}: node ${tnode.node} is no construction`);
    }
    // The declared item type of each field, for reading a static entry.
    const fieldType = (field: number): Declared =>
      (construct.kind === "record" || construct.kind === "component" ? schema.get(construct.key).fields[field]?.declared : undefined)
      ?? DECLARED_ANY;
    const statics = template.statics.slice(tnode.staticStart, tnode.staticStart + tnode.staticCount)
      .map((entry) => [entry.field, opt(entry.position), staticValue(module, entry.node, fieldType(entry.field))] as const);
    const holes = template.holes.slice(tnode.holeStart, tnode.holeStart + tnode.holeCount).map((hole, offset): ViewHole => {
      if (hole.kind > IrHoleKind.spread) {
        refuse(`tnode ${index}: unknown hole kind ${hole.kind}`);
      }
      const spread = hole.kind === IrHoleKind.spread ? template.spreadFields[hole.extra] : [];
      if (spread === undefined) {
        return refuse(`tnode ${index}: a spread's fields are out of range`);
      }
      return { kind: hole.kind, spread, field: opt(hole.field), position: opt(hole.position), index: tnode.holeStart + offset };
    });
    return { construct, parent: opt(tnode.parent), field: opt(tnode.field), position: opt(tnode.position), statics, holes, origin: index };
  });
}

type Single =
  | { readonly kind: "static"; readonly value: StaticValue }
  | { readonly kind: "child"; readonly child: number }
  | { readonly kind: "hole"; readonly source: HoleSource };

interface FieldSources {
  readonly single: Single[];
  readonly positioned: [number, Single][];
}

class Context {
  readonly children: number[][];

  constructor(readonly schema: Schema, readonly ir: readonly ViewTnode[]) {
    this.children = ir.map(() => []);
    ir.forEach((tnode, index) => {
      if (index === 0) {
        if (tnode.parent !== undefined) {
          refuse("the root has a parent");
        }
      } else if (tnode.parent !== undefined && tnode.parent < index) {
        this.children[tnode.parent]!.push(index);
      } else {
        refuse(`tnode ${index} needs an earlier parent`);
      }
    });
  }

  isAuthored(t: number): boolean {
    const construct = this.ir[t]!.construct;
    return construct.kind === "component" && this.schema.get(construct.key).kind === TypeKind.authoredComponent;
  }

  /** Whether a node's value is a stream node: an element or component, or a record holding one. */
  isNode(t: number): boolean {
    const construct = this.ir[t]!.construct;
    switch (construct.kind) {
      case "element":
      case "component":
        return true;
      case "record":
        return this.children[t]!.some((child) => this.isNode(child));
      default:
        return false;
    }
  }

  /** Whether a subtree holds a hole or an authored component at any depth. */
  hasHoles(t: number): boolean {
    return this.ir[t]!.holes.length > 0 || this.isAuthored(t) || this.ir[t]!.construct.kind === "foreign"
      || this.children[t]!.some((child) => this.hasHoles(child));
  }

  /** The stream field index of field reference `field` of node `t`, whose stream type is `type`. */
  fieldIndex(t: number, type: number, field: number): number {
    const construct = this.ir[t]!.construct;
    if (construct.kind === "element") {
      const name = construct.names[field];
      if (name === undefined) {
        return refuse(`tnode ${t}: element field ${field} is not in the shape`);
      }
      return this.schema.elementField(type, name);
    }
    const fields = this.schema.get(type).fields;
    if (construct.kind === "component" && (field & HANDLER_FIELD) !== 0) {
      let emit = field & ~HANDLER_FIELD;
      for (let index = 0; index < fields.length; index += 1) {
        if (fields[index]!.valueKind === ValueKind.handler && emit-- === 0) {
          return index;
        }
      }
      return refuse(`tnode ${t}: emit ${field & ~HANDLER_FIELD} is out of range`);
    }
    if (field >= fields.length) {
      refuse(`tnode ${t}: field ${field} is out of range`);
    }
    return field;
  }

  /** The static value of an inline record with no holes. */
  inlineValue(t: number): StaticValue {
    const tnode = this.ir[t]!;
    const construct = tnode.construct;
    if (construct.kind === "constantCase") {
      return { tag: "string", value: construct.name };
    }
    if (construct.kind !== "record") {
      return refuse(`tnode ${t} is not a record`);
    }
    const type = this.schema.get(construct.key);
    const properties = new Map<string, [number | undefined, StaticValue][]>();
    const add = (field: number | undefined, position: number | undefined, value: StaticValue): void => {
      const name = field === undefined ? undefined : type.fields[field]?.name;
      if (name === undefined) {
        return refuse(`tnode ${t}: field ${String(field)} of ${type.name} is out of range`);
      }
      const entries = properties.get(name);
      if (entries === undefined) {
        properties.set(name, [[position, value]]);
      } else {
        entries.push([position, value]);
      }
    };
    for (const [field, position, value] of tnode.statics) {
      add(field, position, value);
    }
    for (const child of this.children[t]!) {
      add(this.ir[child]!.field, this.ir[child]!.position, this.inlineValue(child));
    }
    const entries = Array.from(properties, ([name, held]): [string, StaticValue] => {
      if (held.length === 1 && held[0]![0] === undefined) {
        return [name, held[0]![1]];
      }
      // A stable sort, with an entry that has no position first.
      held.sort((left, right) => positionKey(left[0]) - positionKey(right[0]));
      return [name, { tag: "array", items: held.map(([, value]) => value) }];
    });
    entries.sort((left, right) => compareBytes(left[0], right[0]));
    return { tag: "record", typeName: type.name, properties: entries };
  }
}

/**
 * Derives the stream templates of template `template` of `module` in the namespace context `ns`.
 * The schema must hold the module's types and shapes; a derivation adds the element types it
 * meets, and the fields of an element type its nodes name.
 */
export function derive(
  schema: Schema,
  module: NxPreparedModule,
  shapes: readonly [string, string[]][],
  template: IrTemplate,
  ns: number,
): Derived {
  return deriveView(schema, resolve(schema, module, shapes, template), ns);
}

function deriveView(schema: Schema, ir: readonly ViewTnode[], ns: number): Derived {
  if (ir.length === 0) {
    refuse("an IR template has no tnodes");
  }
  const cx = new Context(schema, ir);
  const content: [number, Derived][] = [];
  const root = ir[0]!.construct;
  if (root.kind === "component" && cx.isAuthored(0)) {
    collectContent(cx, 0, ns, content);
    return { root: { kind: "componentBody", component: root.key }, content };
  }
  if (!cx.isNode(0)) {
    return { root: { kind: "inline" }, content };
  }
  // Stream nodes: pre-order over the IR nodes that are elements, external components or node
  // records under included parents.
  const streamIndex: (number | undefined)[] = ir.map(() => undefined);
  const contextNs: number[] = ir.map(() => ns);
  const tnodes: StreamTnode[] = [];
  /** Each stream node's index in the view. */
  const viewIndex: number[] = [];
  const holes: StreamHole[] = [];
  ir.forEach((tnode, t) => {
    const parentNs = tnode.parent === undefined ? ns : contextNs[tnode.parent]!;
    const included = tnode.parent === undefined || (streamIndex[tnode.parent] !== undefined && cx.isNode(t) && !cx.isAuthored(t));
    let ownNs = parentNs;
    let childNs = parentNs;
    const construct = tnode.construct;
    if (construct.kind === "element") {
      ownNs = construct.tag === "svg" ? Namespace.svg : construct.tag === "math" ? Namespace.mathml : parentNs;
      childNs = ownNs === Namespace.svg && construct.tag === "foreignObject" ? Namespace.html : ownNs;
    }
    contextNs[t] = childNs;
    if (!included) {
      return;
    }
    let type: number;
    if (construct.kind === "element") {
      type = schema.elementType(ownNs, construct.tag);
    } else if (construct.kind === "record" || construct.kind === "component") {
      type = construct.key;
    } else {
      return refuse("a constant case or a foreign record is never a node");
    }
    streamIndex[t] = tnodes.length;
    viewIndex.push(t);
    const parent = tnode.parent === undefined ? undefined : streamIndex[tnode.parent];
    const field = tnode.parent !== undefined && tnode.field !== undefined
      ? cx.fieldIndex(tnode.parent, tnodes[parent!]!.type, tnode.field)
      : undefined;
    tnodes.push({ type, addressable: false, parent, field, position: tnode.position, statics: [], irTnode: tnode.origin });
  });
  // Each stream node's statics and holes.
  tnodes.forEach((stream, s) => {
    const t = viewIndex[s]!;
    const tnode = ir[t]!;
    const origin = tnode.origin;
    const type = stream.type;
    const fields = new Map<number, FieldSources>();
    const sourcesOf = (field: number): FieldSources => {
      let sources = fields.get(field);
      if (sources === undefined) {
        sources = { single: [], positioned: [] };
        fields.set(field, sources);
      }
      return sources;
    };
    const put = (field: number, position: number | undefined, item: Single): void => {
      const sources = sourcesOf(field);
      if (position === undefined) {
        sources.single.push(item);
      } else {
        sources.positioned.push([position, item]);
      }
    };
    for (const [field, position, value] of tnode.statics) {
      put(cx.fieldIndex(t, type, field), position, { kind: "static", value });
    }
    for (const hole of tnode.holes) {
      if (hole.kind === IrHoleKind.spread) {
        for (const field of hole.spread) {
          const mapped = cx.fieldIndex(t, type, field);
          sourcesOf(mapped).single.push({ kind: "hole", source: { kind: "spreadField", tnode: origin, hole: hole.index, field: mapped } });
        }
        continue;
      }
      if (hole.field === undefined) {
        return refuse(`tnode ${t}: a hole has no field`);
      }
      const source: HoleSource = { kind: "hole", tnode: origin, hole: hole.index };
      if (hole.kind === IrHoleKind.items) {
        if (hole.position === undefined) {
          return refuse(`tnode ${t}: an items hole has no position`);
        }
        sourcesOf(cx.fieldIndex(t, type, hole.field)).positioned.push([hole.position, { kind: "hole", source }]);
      } else {
        sourcesOf(cx.fieldIndex(t, type, hole.field)).single.push({ kind: "hole", source });
      }
    }
    for (const child of cx.children[t]!) {
      const tc = ir[child]!;
      const field = cx.fieldIndex(t, type, tc.field!);
      let item: Single;
      if (streamIndex[child] !== undefined) {
        item = { kind: "child", child };
      } else if (cx.isAuthored(child)) {
        collectContent(cx, child, contextNs[t]!, content);
        item = { kind: "hole", source: { kind: "component", tnode: tc.origin } };
      } else if (cx.hasHoles(child)) {
        item = { kind: "hole", source: { kind: "inlineRecord", tnode: tc.origin } };
      } else {
        item = { kind: "static", value: cx.inlineValue(child) };
      }
      put(field, tc.position, item);
    }
    for (const field of Array.from(fields.keys()).sort((left, right) => left - right)) {
      const sources = fields.get(field)!;
      if (sources.single.length === 1) {
        const single = sources.single[0]!;
        if (single.kind === "static") {
          stream.statics.push([field, undefined, single.value]);
        } else if (single.kind === "hole") {
          holes.push({ tnode: s, field, position: undefined, kind: StreamHoleKind.value, source: single.source });
        }
      } else if (sources.single.length > 1) {
        // Several sources of one field: one value hole, computed in evaluation order.
        const merged = sources.single.map((single): HoleSource => {
          switch (single.kind) {
            case "static":
              return { kind: "static", tnode: origin, field };
            case "hole":
              return single.source;
            case "child":
              return refuse(`tnode ${ir[single.child]!.origin} shares field ${field} with another source`);
          }
        });
        holes.push({ tnode: s, field, position: undefined, kind: StreamHoleKind.value, source: { kind: "merged", sources: merged } });
      }
      // A stable sort, as Rust's is.
      sources.positioned.sort((left, right) => left[0] - right[0]);
      for (const [position, item] of sources.positioned) {
        if (item.kind === "static") {
          stream.statics.push([field, position, item.value]);
        } else if (item.kind === "hole") {
          holes.push({ tnode: s, field, position, kind: StreamHoleKind.items, source: item.source });
        }
      }
    }
    stream.statics.sort((left, right) => left[0] - right[0] || positionKey(left[1]) - positionKey(right[1]));
  });
  holes.sort((left, right) => left.tnode - right.tnode || left.field - right.field || positionKey(left.position) - positionKey(right.position));
  tnodes.forEach((tnode, s) => {
    tnode.addressable = s === 0 || holes.some((hole) => hole.tnode === s);
  });
  return { root: { kind: "template", template: { ns, tnodes, holes } }, content };
}

/** Derives each content subtree of an authored component as a template of its own. */
function collectContent(cx: Context, component: number, ns: number, out: [number, Derived][]): void {
  const construct = cx.ir[component]!.construct;
  if (construct.kind !== "component") {
    return;
  }
  const contentField = cx.schema.get(construct.key).fields.findIndex((field) => field.content);
  if (contentField < 0) {
    return;
  }
  for (const child of cx.children[component]!) {
    // A construction in a prop is not stream structure.
    if (cx.ir[child]!.field !== contentField) {
      continue;
    }
    out.push([cx.ir[child]!.origin, deriveView(cx.schema, subtree(cx.ir, child), ns)]);
  }
}

/** The subtree rooted at a node, as a template of its own. */
function subtree(ir: readonly ViewTnode[], root: number): ViewTnode[] {
  const map = new Map<number, number>([[root, 0]]);
  const tnodes: ViewTnode[] = [{ ...ir[root]!, parent: undefined, field: undefined, position: undefined }];
  for (let index = root + 1; index < ir.length; index += 1) {
    const parent = ir[index]!.parent;
    const mapped = parent === undefined ? undefined : map.get(parent);
    if (mapped === undefined) {
      break;
    }
    map.set(index, tnodes.length);
    tnodes.push({ ...ir[index]!, parent: mapped });
  }
  return tnodes;
}

/** Whether a field's occurrence admits more than one item. */
export function occursMany(occurrence: number): boolean {
  return occurrence === Occurrence.zeroOrMore || occurrence === Occurrence.oneOrMore;
}
