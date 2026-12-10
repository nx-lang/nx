/**
 * Building the live tree: blocks, items, template instances and component instances, and the ops
 * that create what they place, as the Rust session's `place.rs` builds them.
 */

import { bundleEntriesOf, environmentField, environmentIndex, provideCells, stampEnvironment, withoutEnvironment } from "../environment.js";
import {
  NxFragment, contentTypeName, evalNode, isFunctionReference, isObject, normalizeFields, normalizeValue, openContent,
  resolveReference, type EvalContext,
} from "../evaluate.js";
import { readHostRecord, type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { NX_IR_NONE, admitsEmpty, fail, failLimit, nodeKinds, type PreparedDeclaration } from "../image.js";
import { isActionHandler, lengthCost, resolveParentHandlersInProps, splitHandlerProperties, type ActionHandlerValue } from "../lifecycle.js";
import type { LinkedModule } from "../link.js";
import { finishProp, normalized, type Body, type Looped } from "./bodies.js";
import { SV_ABSENT, SV_EMPTY, TYPE_ENTRY, eachString, numberValue, type Sv } from "./commit.js";
import {
  Class, internal, nested, onlyHole, streamKey, type Engine, type PropHoles, type StreamInfo,
} from "./engine.js";
import {
  aroundOf, depthOf, environmentOf, scopeAt, type BlockSlot, type ComponentSlot, type Ctx, type InstanceSlot, type Made,
  type Placed, type RootSlot, type RowSlot, type Slot,
} from "./live.js";
import { NO_SITE, SiteKind, compareCodePoints, holeSite, site, type Site } from "./meter.js";
import { DECLARED_ANY, Namespace, type Declared } from "./schema.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

const EMPTY: readonly NxCanonicalValue[] = [];
const NONE = 0xffffffff;

const nodeSite = (module: number, node: number): Site => (metered ? site(module, SiteKind.node, node) : NO_SITE);
const holeAt = (module: number, template: number, hole: number): Site => (metered ? holeSite(module, template, hole) : NO_SITE);

/** A block position to build: where its node is, what its computation is charged at and how its content is placed. */
interface Spec {
  readonly linked: LinkedModule;
  readonly module: number;
  readonly declaration: PreparedDeclaration;
  readonly node: number;
  readonly site: Site | undefined;
  readonly within: Site | undefined;
  readonly body: boolean;
  readonly ctx: Ctx;
}

// ------------------------------------------------------------------------------------------ nodes

/** Takes a run of `count` node ids. */
function ids(engine: Engine, count: number): number {
  const base = engine.runs.allocate(count);
  if (base === undefined || base + count >= NONE) {
    return internal("The session ran out of node ids.");
  }
  return base;
}

// ----------------------------------------------------------------------------------------- blocks

/** A new block under `parent`, with no content yet. */
function newBlock(parent: Slot, spec: Spec): BlockSlot {
  // A spec may be a block itself, so each member is named.
  return {
    kind: "block", parent, linked: spec.linked, module: spec.module, declaration: spec.declaration, node: spec.node, site: spec.site,
    within: spec.within, body: spec.body, ctx: spec.ctx, content: { kind: "leaf", items: [] }, len: 0, listed: false,
  };
}

/** The block position of a node nested in `spec`'s: a branch, a loop body, a sequence element or a provide body. */
function childSpec(engine: Engine, spec: Spec, node: number, items: boolean): Spec {
  const kind = engine.statics.classOf(spec.module, node);
  return {
    linked: spec.linked,
    module: spec.module,
    declaration: spec.declaration,
    node,
    site: kind === Class.block || kind === Class.hole ? nodeSite(spec.module, node) : undefined,
    within: undefined,
    body: false,
    ctx: items && !spec.ctx.items ? { ...spec.ctx, items: true } : spec.ctx,
  };
}

/** A context over no frame, for work that is no computation of a scope. */
function contextAt(engine: Engine, linked: LinkedModule, declaration: PreparedDeclaration): EvalContext {
  return { program: engine.program, linked, declaration, frame: [], evaluation: engine.evaluation, depth: 0 };
}

/**
 * Runs a computation of `block` over the frame of the block's scope, in the environment of its
 * position, charging one hole run at `at` first.
 */
function runBlock(engine: Engine, block: BlockSlot, at: Site | undefined, what: "condition" | "items" | "leaf" | { override: number }): unknown {
  const sites = at === undefined ? [] : [at];
  for (const charged of sites) {
    engine.meter.holeRun(charged);
  }
  const body: Body = typeof what === "string"
    ? { what, module: block.module, node: block.node, sites }
    : { what: "override", index: what.override, module: block.module, node: block.node, sites };
  return engine.run(
    block, scopeAt(block), environmentOf(block, false), aroundOf(block, false), block.within ?? at ?? block.site, block.ctx.ns,
    (context) => engine.bodies.run(body, context, engine),
  );
}

/** Charges a block that evaluates nothing itself, a sequence or a provide scope, at its site. */
function chargeBlock(engine: Engine, block: BlockSlot): void {
  if (block.site !== undefined) {
    engine.meter.holeRun(block.site);
    engine.bodies.run(
      { what: "block", module: block.module, node: block.node, sites: [block.site] }, contextAt(engine, block.linked, block.declaration),
      engine,
    );
  }
}

/** Builds the content of a new block. */
export function fill(engine: Engine, block: BlockSlot): void {
  const image = block.linked.module.artifact;
  const entry = image.entry("nodes", block.node);
  switch (entry[0]) {
    case nodeKinds.if:
    case nodeKinds.ifIs: {
      const taken = runBlock(engine, block, block.site, "condition") as number | undefined;
      const body = taken === undefined ? undefined : newBlock(block, childSpec(engine, block, taken, false));
      block.content = { kind: "if", body };
      block.len = 0;
      block.listed = true;
      if (body !== undefined) {
        fill(engine, body);
        block.len = body.len;
        block.listed = body.listed;
      }
      return;
    }
    case nodeKinds.for:
    case nodeKinds.forRange: {
      const looped = runBlock(engine, block, block.site, "items") as Looped;
      if (looped.keys !== undefined) {
        matchKeys(engine, block, looped, looped.keys);
      }
      const rows: RowSlot[] = [];
      block.content = { kind: "for", rows };
      block.listed = looped.listed;
      const itemSlot = entry[1]!;
      const indexSlot = entry[3] === NX_IR_NONE ? undefined : entry[3]!;
      for (let position = 0; position < looped.count; position += 1) {
        const row: RowSlot = { kind: "row", parent: block, itemSlot, indexSlot, item: looped.item(position), index: position, body: undefined };
        // The row is counted when it is created, before its iteration is charged.
        engine.countItems(1);
        engine.meter.iteration(block.site ?? (metered ? engine.meter.site : NO_SITE));
        const body = newBlock(row, childSpec(engine, block, entry[6]!, true));
        row.body = body;
        fill(engine, body);
        rows.push(row);
        block.len += body.len;
      }
      return;
    }
    case nodeKinds.array: {
      chargeBlock(engine, block);
      const elements: BlockSlot[] = [];
      block.content = { kind: "seq", elements };
      block.listed = true;
      for (const element of nested(image, block.node)) {
        const child = newBlock(block, childSpec(engine, block, element, true));
        fill(engine, child);
        elements.push(child);
        block.len += child.len;
      }
      return;
    }
    case nodeKinds.envProvide: {
      chargeBlock(engine, block);
      const cells = provideCells(entry);
      const count = cells.overrides.length;
      const entries: NxCanonicalValue[][] = [];
      for (let index = 0; index < count; index += 1) {
        entries.push([]);
      }
      const content: Extract<BlockSlot["content"], { kind: "provide" }> = { kind: "provide", entries, body: undefined };
      block.content = content;
      for (let index = 0; index < count; index += 1) {
        // An override is charged at its value's node.
        const at = nodeSite(block.module, cells.overrides[index]!.value);
        entries[index] = [runBlock(engine, block, at, { override: index }) as NxCanonicalValue];
      }
      const child = newBlock(block, childSpec(engine, block, cells.body, false));
      content.body = child;
      fill(engine, child);
      block.len = child.len;
      block.listed = child.listed;
      return;
    }
    default: {
      // A construction and deferred markup are no computation of the leaf's: the first costs
      // nothing here, and the second charges its own capture.
      const kind = engine.statics.classOf(block.module, block.node);
      const at = block.body || kind === Class.block || kind === Class.hole ? block.site : undefined;
      const value = runBlock(engine, block, at, "leaf") as NxCanonicalValue;
      const [values, listed] = itemsOf(engine, block, block.ctx, value, true);
      fillLeaf(engine, block, block.ctx, values, listed);
    }
  }
}

/** Charges one `key` event for each item's key and refuses a key an earlier item of the run has. */
function matchKeys(engine: Engine, block: BlockSlot, looped: Looped, keys: readonly NxCanonicalValue[]): void {
  const at = block.site ?? (metered ? engine.meter.site : NO_SITE);
  const seen = new Set<string>();
  keys.forEach((key, index) => {
    const text = signature(engine, key);
    if (seen.has(text)) {
      fail("nx-ir-duplicate-key", duplicateKey(block, looped.item(index), key), contextAt(engine, block.linked, block.declaration), block.node);
    }
    seen.add(text);
    engine.meter.key(at, keyCost(key));
  });
}

/** What matching one key costs: one, and more for long text and for what a list or a record holds. */
function keyCost(value: NxCanonicalValue): number {
  if (typeof value === "string") {
    return lengthCost(value) + 1;
  }
  if (Array.isArray(value)) {
    return value.reduce<number>((cost, item) => cost + keyCost(item), 1);
  }
  if (isObject(value) && !isActionHandler(value) && !isFunctionReference(value) && !(value instanceof NxFragment)) {
    let cost = 1;
    for (const [name, held] of Object.entries(value)) {
      cost += name === "$type" ? (typeof held === "string" ? lengthCost(held) : 0) : lengthCost(name) * 2 + keyCost(held);
    }
    return cost;
  }
  return 1;
}

const bits = new DataView(new ArrayBuffer(8));

/** A value as a key tells data apart: what a host would see written, with a fragment by the template node it constructs and its captures. */
function signature(engine: Engine, value: NxCanonicalValue): string {
  if (value === null) {
    return "[]";
  }
  switch (typeof value) {
    case "boolean":
      return String(value);
    case "number":
      if (Number.isInteger(value) && !Object.is(value, -0)) {
        return String(value);
      }
      bits.setFloat64(0, value);
      return `f${bits.getBigUint64(0).toString(16)}`;
    case "string":
      return JSON.stringify(value);
    default:
      break;
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => `${signature(engine, item)},`).join("")}]`;
  }
  if (value instanceof NxFragment) {
    const captured = value.frame.filter((held) => held !== undefined).map((held) => `${signature(engine, held)},`).join("");
    return `<${engine.module(value.linked)}.${value.template}.${value.tnode}(${captured})>`;
  }
  if (isActionHandler(value)) {
    return `h ${value.linked.module.identity}::${value.body}`;
  }
  if (isFunctionReference(value)) {
    return `fn ${value.linked.module.identity}::${value.declaration.name}`;
  }
  const record = value as Record<string, NxCanonicalValue>;
  const fields = Object.entries(record).filter(([name]) => name !== "$type").map(([name, held]) => `${name}=${signature(engine, held)},`);
  return `${typeof record.$type === "string" ? record.$type : ""}{${fields.join("")}}`;
}

/** A key in its written form, as the `nx-ir-duplicate-key` diagnostic prints it. */
function written(value: NxCanonicalValue): string {
  if (typeof value === "string") {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(written).join(", ")}]`;
  }
  if (isObject(value) && !isActionHandler(value) && !isFunctionReference(value) && !(value instanceof NxFragment)) {
    const fields = Object.entries(value).filter(([name]) => name !== "$type").map(([name, held]) => ` ${name}=${written(held)}`);
    return `${typeof value.$type === "string" ? value.$type : "record"} {${fields.join("")} }`;
  }
  return value === null ? "[]" : typeof value === "object" ? "a value" : String(value);
}

/** What the `nx-ir-duplicate-key` diagnostic says: the key as written, whose key it is, and how to match the loop's rows by position. */
function duplicateKey(block: BlockSlot, item: NxCanonicalValue, key: NxCanonicalValue): string {
  const itemType = item instanceof NxFragment
    ? item.typeName
    : isObject(item) && typeof item.$type === "string" ? item.$type : undefined;
  // A key a type's clause gave carries the whole loop's span; one the loop wrote has its own.
  const image = block.linked.module.artifact;
  const entry = image.entry("nodes", block.node);
  const loop = image.nodeSpan(block.node);
  const own = entry.length > 7 ? image.nodeSpan(entry[7]!) : undefined;
  const same = loop === undefined || own === undefined ? undefined : loop[0] === own[0] && loop[1] === own[1];
  let whose: string;
  if (same === true) {
    whose = itemType === undefined ? "the key of their type" : `the key of their type '${itemType}'`;
  } else if (same === false) {
    whose = "which the loop wrote";
  } else {
    whose = itemType === undefined
      ? "which is the loop's key or the key of the items' type"
      : `which is the loop's key or the key of the type '${itemType}'`;
  }
  return `Two items of this loop have the key ${written(key)}, ${whose}. A loop's rows are matched by key, so a key must not `
    + "repeat. To match the rows by position, write `key i` on the loop with an index binding `i`, as in "
    + "`for item, i in items key i`.";
}

/**
 * The items a leaf's value is: normalized at the leaf's field, every markup formula built as the
 * fragment of its markup, and every list spliced. The second result is whether the value was a
 * list.
 */
function itemsOf(engine: Engine, block: BlockSlot, ctx: Ctx, value: NxCanonicalValue, normalize: boolean): [NxCanonicalValue[], boolean] {
  let fitted = value;
  if (normalize && ctx.field !== undefined) {
    fitted = normalized(engine, ctx.field, ctx.items, value);
  } else if (normalize && ctx.result !== undefined && !ctx.items) {
    const kind = ctx.result.declaration.kind;
    if (kind.tag === "function" && kind.result !== undefined) {
      fitted = normalizeValue(
        contextAt(engine, ctx.result.linked, ctx.result.declaration), kind.result, value,
        `return value for '${ctx.result.declaration.name}'`,
      );
    }
  }
  const listed = Array.isArray(fitted) || fitted === null;
  const items: NxCanonicalValue[] = [];
  splice(engine, block, fitted, items);
  return [items, listed];
}

function splice(engine: Engine, block: BlockSlot, value: NxCanonicalValue, out: NxCanonicalValue[]): void {
  if (value === null) {
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      splice(engine, block, item, out);
    }
  } else if (isFormula(value)) {
    splice(engine, block, formula(engine, block, value), out);
  } else {
    out.push(value);
  }
}

function isFormula(value: NxCanonicalValue): value is Record<string, NxCanonicalValue> {
  return isObject(value) && value.$type === contentTypeName && !(value instanceof NxFragment);
}

/**
 * The markup of a markup formula, which only a host's value or forced data holds, built as a
 * fragment in the environment of the position of `block`, with its stamps on the result. Building
 * it is no event; its template's instantiation and holes are.
 */
function formula(engine: Engine, block: BlockSlot, held: Record<string, NxCanonicalValue>): NxCanonicalValue {
  const open = openContent(contextAt(engine, block.linked, block.declaration), undefined, held);
  const environment = [...environmentOf(block, false), ...open.stamps];
  const value = engine.outside(() =>
    engine.inEnvironment(open.run, open.node, environment, open.around, () => evalNode(open.body, open.run)));
  return stampEnvironment(open.run, open.node, value, open.stamps, environmentIndex(engine.program));
}

/** Places the items of a new leaf. */
function fillLeaf(engine: Engine, block: BlockSlot, ctx: Ctx, values: readonly NxCanonicalValue[], listed: boolean): void {
  // A new leaf's items are counted together, before any is placed.
  engine.countItems(values.length);
  const items: Placed[] = [];
  let len = 0;
  for (const value of values) {
    const placed = place(engine, block, value, ctx.hint, ctx.ns);
    holdPlaced(engine, placed);
    len += placedLen(placed);
    items.push(placed);
  }
  block.content = { kind: "leaf", items };
  block.len = len;
  block.listed = listed;
}

/** How many items of the stream a placed item is. */
/** Counts every string occurrence in the values of an item a live node now holds. */
export function holdPlaced(engine: Engine, placed: Placed): void {
  const tables = engine.tables;
  const hold = (text: string): void => tables.holdString(text);
  switch (placed.kind) {
    case "inline":
      eachString(placed.value, hold);
      return;
    case "data":
      for (const [, held] of placed.fields) {
        holdPlaced(engine, held);
      }
      for (const [name, held] of placed.named) {
        tables.holdString(name);
        holdPlaced(engine, held);
      }
      return;
    case "list":
      for (const item of placed.items) {
        holdPlaced(engine, item);
      }
      return;
    default:
      return;
  }
}

function placedLen(placed: Placed): number {
  return placed.kind === "component" ? (placed.slot.body?.len ?? 0) : 1;
}

// ---------------------------------------------------------------------------------------- placing

const inline = (value: Sv): Placed => ({ kind: "inline", value });

/**
 * Places a value in a field, in a hole or at the root, under the block `owner`: every fragment it
 * holds is instantiated and every authored component's descriptor becomes a component instance.
 */
function place(engine: Engine, owner: BlockSlot, value: NxCanonicalValue, hint: Declared, ns: number): Placed {
  if (value === null) {
    return inline(SV_EMPTY);
  }
  switch (typeof value) {
    case "boolean":
      return inline({ tag: "bool", value });
    case "number":
      return inline(numberValue(value, hint));
    case "string": {
      const found = engine.schema.resolveCase(value, hint);
      return inline(found === undefined ? { tag: "string", value } : { tag: "case", type: found[0], index: found[1] });
    }
    default:
      break;
  }
  if (Array.isArray(value)) {
    const placed: Placed[] = [];
    for (const item of value) {
      const each = place(engine, owner, item, hint, ns);
      if (each.kind === "inline" && each.value.tag === "empty") {
        continue;
      }
      if (each.kind === "inline" && each.value.tag === "list") {
        for (const held of each.value.items) {
          placed.push(inline(held));
        }
      } else if (each.kind === "list") {
        placed.push(...each.items);
      } else {
        placed.push(each);
      }
    }
    if (placed.every((item) => item.kind === "inline")) {
      const items = placed.map((item) => (item as Extract<Placed, { kind: "inline" }>).value);
      return inline(items.length === 0 ? SV_EMPTY : { tag: "list", items });
    }
    return { kind: "list", items: placed };
  }
  if (value instanceof NxFragment) {
    return instantiate(engine, owner, value, ns);
  }
  if (isFunctionReference(value)) {
    return inline({ tag: "function", module: value.linked.module.identity, name: value.declaration.name });
  }
  if (isActionHandler(value)) {
    const name = value.action.declaration.name;
    const action = engine.schema.resolveType(name, DECLARED_ANY);
    if (action === undefined) {
      return internal(`A handler accepts '${name}', which the schema does not hold.`);
    }
    return inline({ tag: "handler", action, handle: engine.tables.hold(value) });
  }
  const record = value as Record<string, NxCanonicalValue>;
  const name = typeof record.$type === "string" ? record.$type : undefined;
  if (name === contentTypeName) {
    return place(engine, owner, formula(engine, owner, record), hint, ns);
  }
  if (name !== undefined && environmentIndex(engine.program).componentNames.has(name)) {
    return descriptor(engine, owner, record, name, ns);
  }
  return data(engine, owner, record, name, hint, ns);
}

/** What an op names for something placed and kept: a node by its id, and an inline value whole. */
function refs(placed: Placed): Sv {
  switch (placed.kind) {
    case "inline":
      return placed.value;
    case "data":
      return { tag: "node", id: placed.node };
    case "instance":
      return { tag: "node", id: placed.slot.base };
    case "component":
      return placed.slot.body === undefined ? SV_EMPTY : compose(placed.slot.body);
    case "list": {
      const out: Sv[] = [];
      for (const item of placed.items) {
        refsInto(item, out);
      }
      return out.length === 0 ? SV_EMPTY : { tag: "list", items: out };
    }
  }
}

/** Appends the items of the stream a placed item is. */
function refsInto(placed: Placed, out: Sv[]): void {
  if (placed.kind === "component") {
    if (placed.slot.body !== undefined) {
      blockRefs(placed.slot.body, out);
    }
  } else {
    out.push(refs(placed));
  }
}

/** Appends the items of the stream a block's content is, in order. */
function blockRefs(block: BlockSlot, out: Sv[]): void {
  const content = block.content;
  switch (content.kind) {
    case "leaf":
      for (const item of content.items) {
        refsInto(item, out);
      }
      break;
    case "if":
    case "provide":
      if (content.body !== undefined) {
        blockRefs(content.body, out);
      }
      break;
    case "seq":
      for (const element of content.elements) {
        blockRefs(element, out);
      }
      break;
    case "for":
      for (const row of content.rows) {
        if (row.body !== undefined) {
          blockRefs(row.body, out);
        }
      }
      break;
  }
}

/** The whole value of a block's content: its one item, a list of its items, or `empty`. */
function compose(block: BlockSlot): Sv {
  const items: Sv[] = [];
  blockRefs(block, items);
  if (items.length === 0) {
    return SV_EMPTY;
  }
  return items.length === 1 && !block.listed ? items[0]! : { tag: "list", items };
}

function create(engine: Engine, type: number | undefined, fields: readonly (readonly [number, Placed])[], named: readonly (readonly [string, Placed])[]): Placed {
  engine.count(1);
  const node = ids(engine, 1);
  if (type === undefined) {
    engine.emit({ op: "createOpen", node, named: named.map(([name, placed]) => [name, refs(placed)] as const) });
  } else {
    engine.emit({ op: "create", node, type, fields: fields.map(([index, placed]) => [index, refs(placed)] as const) });
  }
  return { kind: "data", node, type, fields, named };
}

/**
 * A record that is data: a declared record, case or external component by its type's field
 * indexes, an intrinsic element, or an open record by name. One that is a node, or holds one, is
 * created.
 */
function data(engine: Engine, owner: BlockSlot, record: Record<string, NxCanonicalValue>, name: string | undefined, hint: Declared, ns: number): Placed {
  if (name === undefined) {
    return open(engine, owner, undefined, record, ns);
  }
  const schema = engine.schema;
  const key = schema.resolveType(name, hint);
  if (key === undefined) {
    return schema.isElementTag(name) ? element(engine, owner, name, record, ns) : open(engine, owner, name, record, ns);
  }
  const type = schema.get(key);
  const fields: [number, Placed][] = [];
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type") {
      continue;
    }
    const index = schema.fieldIndex(key, field);
    if (index === undefined) {
      return internal(`${name} has no field ${field}.`);
    }
    const declared = field === environmentField ? DECLARED_ANY : type.fields[index]!.declared;
    fields.push([index, place(engine, owner, value, declared, ns)]);
  }
  fields.sort((left, right) => left[0] - right[0]);
  if (schema.isNodeKind(key) || fields.some(([, placed]) => placed.kind !== "inline")) {
    return create(engine, key, fields, []);
  }
  return inline({
    tag: "record", type: key,
    fields: fields.map(([index, placed]) => [index, (placed as Extract<Placed, { kind: "inline" }>).value] as const),
  });
}

function element(engine: Engine, owner: BlockSlot, tag: string, record: Record<string, NxCanonicalValue>, around: number): Placed {
  const ns = tag === "svg" ? Namespace.svg : tag === "math" ? Namespace.mathml : around;
  const childNs = ns === Namespace.svg && tag === "foreignObject" ? Namespace.html : ns;
  const key = engine.elementType(ns, tag);
  const fields: [number, Placed][] = [];
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type") {
      continue;
    }
    const index = engine.elementField(key, field);
    let placed = place(engine, owner, value, DECLARED_ANY, childNs);
    if (engine.schema.get(key).fields[index]?.content === true) {
      if (placed.kind === "inline") {
        if (placed.value.tag !== "list" && placed.value.tag !== "empty") {
          placed = inline({ tag: "list", items: [placed.value] });
        }
      } else if (placed.kind !== "list") {
        placed = { kind: "list", items: [placed] };
      }
    }
    fields.push([index, placed]);
  }
  fields.sort((left, right) => left[0] - right[0]);
  return create(engine, key, fields, []);
}

function open(engine: Engine, owner: BlockSlot, name: string | undefined, record: Record<string, NxCanonicalValue>, ns: number): Placed {
  const entries: [string, Placed][] = [];
  if (name !== undefined) {
    entries.push([TYPE_ENTRY, inline({ tag: "string", value: name })]);
  }
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type" && name !== undefined) {
      continue;
    }
    entries.push([field, place(engine, owner, value, DECLARED_ANY, ns)]);
  }
  entries.sort((left, right) => compareCodePoints(left[0], right[0]));
  if (entries.some(([, placed]) => placed.kind !== "inline")) {
    return create(engine, undefined, [], entries);
  }
  return inline({
    tag: "open",
    entries: entries.map(([field, placed]) => [field, (placed as Extract<Placed, { kind: "inline" }>).value] as const),
  });
}

// -------------------------------------------------------------------------------------- instances

function madeOf(engine: Engine, fragment: NxFragment, ns: number): Made {
  return {
    linked: fragment.linked, module: engine.module(fragment.linked), declaration: fragment.declaration, node: fragment.node,
    template: fragment.template, tnode: fragment.tnode, ns, frame: fragment.frame, stamps: fragment.stamps, around: fragment.around,
    environment: fragment.environment, isData: fragment.isData,
  };
}

/** Places a fragment: instantiates its template, or creates the component instance it describes. */
function instantiate(engine: Engine, owner: BlockSlot, fragment: NxFragment, ns: number): Placed {
  const keyNs = fragment.ns ?? ns;
  const module = engine.module(fragment.linked);
  const stream = engine.stream(module, fragment.template, fragment.tnode, keyNs);
  const limit = engine.limits.maxInstanceDepth;
  if (depthOf(owner, "instance") >= limit) {
    failLimit(
      { name: "maxInstanceDepth", value: limit }, `Template instances nest more than the ${limit} levels maxInstanceDepth allows.`,
      contextAt(engine, fragment.linked, fragment.declaration), fragment.node,
    );
  }
  return stream === "component"
    ? componentFragment(engine, owner, fragment, keyNs, ns)
    : instance(engine, owner, fragment, streamKey(module, fragment.template, fragment.tnode, keyNs), keyNs, stream);
}

function instance(engine: Engine, owner: BlockSlot, fragment: NxFragment, key: string, ns: number, info: StreamInfo): Placed {
  const made = madeOf(engine, fragment, ns);
  engine.meter.instantiation(metered ? site(made.module, SiteKind.template, fragment.template) : NO_SITE);
  const slot: InstanceSlot = { kind: "instance", parent: owner, made, key, info, base: NONE, plain: info.plain.map(() => []), holes: [] };
  // A plain computation runs where the first hole it feeds stands among the holes, and before any
  // hole it feeds.
  const ran = info.plain.map(() => false);
  const run = (index: number): void => {
    if (ran[index] !== false) {
      return;
    }
    ran[index] = true;
    slot.plain[index] = runPlain(engine, slot, info, index);
  };
  for (let index = 0; index < info.holes.length; index += 1) {
    const first = info.first[index] ?? NONE;
    const src = info.holes[index]!.src;
    info.plain.forEach((found, plain) => {
      if (found.hole <= first || (src.kind === "plain" && src.plain === plain)) {
        run(plain);
      }
    });
    const block = holeBlock(slot, info, index);
    slot.holes.push(block);
    fillHole(engine, slot, info, index, block);
  }
  for (let plain = 0; plain < info.plain.length; plain += 1) {
    run(plain);
  }
  // The nodes of a template instance whose holes hold their content, and its `INSTANCE`.
  engine.count(info.template.tnodes.length);
  slot.base = ids(engine, info.addressable);
  engine.emit({
    op: "instance", base: slot.base, key, template: info.template, values: info.holes.map((_, index) => holeValue(slot, info, index)),
  });
  return { kind: "instance", slot };
}

/** The whole value of a stream hole, as an `INSTANCE` writes it. */
function holeValue(slot: InstanceSlot, info: StreamInfo, index: number): Sv {
  const hole = info.holes[index]!;
  const block = slot.holes[index];
  if (block === undefined) {
    return SV_ABSENT;
  }
  if (hole.layout) {
    const items: Sv[] = [];
    blockRefs(block, items);
    return items.length === 0 ? SV_EMPTY : { tag: "list", items };
  }
  const unset = hole.src.kind === "plain" && slot.plain[hole.src.plain]?.[hole.src.at] === undefined;
  const value = compose(block);
  if (value.tag === "empty") {
    if (unset) {
      return SV_ABSENT;
    }
    const declared = hole.field?.fields[hole.field.field];
    return declared !== undefined && admitsEmpty(declared.ty) ? SV_ABSENT : value;
  }
  return value.tag !== "list" && hole.wraps ? { tag: "list", items: [value] } : value;
}

/** The block of a stream hole, before it has content. */
function holeBlock(slot: InstanceSlot, info: StreamInfo, index: number): BlockSlot {
  const hole = info.template.holes[index]!;
  const shape = info.holes[index]!;
  const { linked, module, declaration, template } = slot.made;
  const ctx: Ctx = {
    hint: shape.hint, ns: info.childNs[hole.tnode] ?? Namespace.html, field: shape.field, result: undefined, items: shape.layout,
  };
  const common = { linked, module, declaration, within: undefined, body: false };
  const src = shape.src;
  switch (src.kind) {
    case "block":
      return newBlock(slot, { ...common, node: src.node, site: holeAt(module, template, src.hole), ctx });
    case "inline":
      return newBlock(slot, { ...common, node: src.node, site: nodeSite(module, src.node), ctx: { ...ctx, field: undefined } });
    default:
      return newBlock(slot, { ...common, node: NX_IR_NONE, site: undefined, ctx });
  }
}

function fillHole(engine: Engine, slot: InstanceSlot, info: StreamInfo, index: number, block: BlockSlot): void {
  const src = info.holes[index]!.src;
  switch (src.kind) {
    case "block":
    case "inline":
      fill(engine, block);
      return;
    case "component": {
      const made = slot.made;
      const image = made.linked.module.artifact;
      const entry = image.entry("nodes", src.node);
      if (entry[0] !== nodeKinds.component) {
        return internal("A component hole's node is no component.");
      }
      // The component's construction reads what the instance's fragment captured.
      const fragment = new NxFragment(
        made.linked, made.declaration, 0, src.node, made.template, src.tnode, image.string(entry[2]!), false, made.frame,
        made.around, EMPTY, EMPTY, made.ns, undefined, { slot, body: false },
      );
      fillLeaf(engine, block, block.ctx, [fragment.value], false);
      return;
    }
    case "plain": {
      const value = slot.plain[src.plain]?.[src.at];
      const [values, listed] = value === undefined ? [[], true] as const : itemsOf(engine, block, block.ctx, value, false);
      fillLeaf(engine, block, block.ctx, values, listed);
    }
  }
}

/** Runs a plain computation of a template instance: a default, or a spread group. */
function runPlain(engine: Engine, slot: InstanceSlot, info: StreamInfo, index: number): (NxCanonicalValue | undefined)[] {
  const made = slot.made;
  const plain = info.plain[index]!;
  const at = holeAt(made.module, made.template, plain.hole);
  engine.meter.holeRun(at);
  const body: Body = plain.kind === "default"
    ? {
        what: "default", module: made.module, node: made.node, sites: [at], field: plain.field, default: plain.node,
        construction: plain.construction,
      }
    : { what: "group", module: made.module, node: made.node, sites: [at], info: plain, template: made.template, construction: made.node };
  const value = engine.run(
    made, { slot, body: false }, environmentOf(slot, true), made.around, at, made.ns,
    (context) => engine.bodies.run(body, context, engine),
  );
  return plain.kind === "default" ? [value as NxCanonicalValue] : (value as (NxCanonicalValue | undefined)[]);
}

// ------------------------------------------------------------------------------------- components

function newComponent(
  engine: Engine,
  owner: Slot,
  made: Made | undefined,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  name: string,
  ns: number,
): ComponentSlot {
  const component = declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  if (component.body < 0 || component.isAbstract) {
    fail("nx-ir-component", `Component '${name}' cannot be rendered because it has no body.`);
  }
  const limit = engine.limits.maxComponentDepth;
  if (depthOf(owner, "component") >= limit) {
    failLimit(
      { name: "maxComponentDepth", value: limit }, `Component instances nest more than the ${limit} levels maxComponentDepth allows.`,
      contextAt(engine, linked, declaration),
    );
  }
  return {
    kind: "component", parent: owner, made, linked, module: engine.module(linked), declaration, ns, props: [], state: [], plain: [],
    carried: EMPTY, body: undefined,
  };
}

/**
 * A fragment that is an authored component: a component instance whose props its construction
 * gives, evaluated in the scope that made the fragment and the environment of its place, with its
 * content left as fragments.
 */
function componentFragment(engine: Engine, owner: BlockSlot, fragment: NxFragment, keyNs: number, ns: number): Placed {
  const image = fragment.linked.module.artifact;
  const entry = image.entry("nodes", fragment.node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component's fragment is no component construction.");
  }
  const name = image.string(entry[2]!);
  const target = resolveReference(fragment.linked, entry[1]!, name);
  const slot = newComponent(engine, owner, madeOf(engine, fragment, keyNs), target.linked, target.declaration, name, ns);
  const props = engine.propsOf(fragment.linked, fragment.template, fragment.tnode, fragment.node);
  if (props === "whole") {
    slot.plain = [[]];
    setProps(slot, runProps(engine, slot));
  } else {
    // The holes the construction wrote run first, then each default as its prop is reached, since
    // a default may read the props before it. That is the order of the IR template's hole list.
    const computations = props.holes.length + (props.fixed.length > 0 ? 1 : 0);
    slot.plain = [];
    for (let index = 0; index < computations; index += 1) {
      slot.plain.push([]);
    }
    for (let index = 0; index < computations; index += 1) {
      if (props.holes[index]?.default !== true) {
        runProp(engine, slot, props, index);
      }
    }
    props.props.forEach((parts, prop) => {
      const only = onlyHole(parts);
      if (only !== undefined && props.holes[only]?.default === true) {
        runProp(engine, slot, props, only);
      }
      slot.props.push(propValue(engine, slot, props, prop));
    });
  }
  start(engine, slot);
  return { kind: "component", slot };
}

/**
 * Runs one computation of a component instance's template node and keeps what it gave: a hole,
 * which is one hole run, or the node's literals and child constructions.
 */
function runProp(engine: Engine, slot: ComponentSlot, holes: PropHoles, index: number): void {
  const made = slot.made ?? internal("A component instance has no construction.");
  const hole = holes.holes[index];
  // A default that reads the props before it runs over the instance's props.
  const scope = { slot, body: hole !== undefined && hole.default && hole.reads };
  const environment = environmentOf(slot, true);
  if (hole === undefined) {
    const body: Body = { what: "fixed", module: made.module, node: made.node, sites: [], nodes: holes.fixed };
    slot.plain[index] = engine.run(
      made, scope, environment, made.around, undefined, made.ns, (context) => engine.bodies.run(body, context, engine),
    ) as NxCanonicalValue[];
    return;
  }
  const at = holeAt(made.module, made.template, holes.first + index);
  engine.meter.holeRun(at);
  const body: Body = {
    what: "prop", module: made.module, node: made.node, sites: [at], holes, index, construction: made.node,
    target: { linked: slot.linked, declaration: slot.declaration },
  };
  slot.plain[index] = [
    engine.run(made, scope, environment, made.around, at, made.ns, (context) => engine.bodies.run(body, context, engine)) as NxCanonicalValue,
  ];
}

/** The value of prop `prop` of a component instance, from what the computations of its template node gave. */
function propValue(engine: Engine, slot: ComponentSlot, holes: PropHoles, prop: number): NxCanonicalValue {
  const parts = holes.props[prop] ?? internal("A component's template node has no such prop.");
  const given = (index: number, at: number): NxCanonicalValue => slot.plain[index]?.[at] ?? [];
  const values = parts.parts.map((part) => ("hole" in part ? given(part.hole, 0) : given(holes.holes.length, part.fixed)));
  if (onlyHole(parts) !== undefined) {
    return values[0] ?? [];
  }
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const at = { linked: slot.linked, declaration: slot.declaration, fields: component.props, field: prop, props: true };
  if (parts.parts.length === 0) {
    // A prop the construction leaves out that has no default is an empty optional.
    const field = component.props[prop]!;
    if (!field.isRequired && admitsEmpty(field.ty)) {
      return [];
    }
    fail("nx-ir-boundary-field", `Missing required ${slot.declaration.name} props field '${field.name}'.`);
  }
  return engine.outside(() => finishProp(engine, at, parts.content, values));
}

/**
 * Runs the one computation of a component instance's template node whose props are one evaluation:
 * its construction, which gives the descriptor whose fields are the props. Each hole of the node
 * is one hole run.
 */
function runProps(engine: Engine, slot: ComponentSlot): Record<string, NxCanonicalValue> {
  const made = slot.made ?? internal("A component instance has no construction.");
  const found = engine.statics.template(made.module, made.template)?.nodes[made.tnode];
  const sites: Site[] = [];
  if (found !== undefined) {
    for (let hole = found.holeStart; hole < found.holeStart + found.holeCount; hole += 1) {
      const at = holeAt(made.module, made.template, hole);
      engine.meter.holeRun(at);
      sites.push(at);
    }
  }
  const body: Body = { what: "props", module: made.module, node: made.node, sites };
  const value = engine.run(
    made, { slot, body: false }, environmentOf(slot, true), made.around, undefined, made.ns,
    (context) => engine.bodies.run(body, context, engine),
  ) as NxCanonicalValue;
  if (!isObject(value) || value instanceof NxFragment) {
    return internal("A component's construction gave no descriptor.");
  }
  return value;
}

/** Writes a component instance's props and the layers its descriptor carried from the descriptor's fields. */
function setProps(slot: ComponentSlot, descriptor: Record<string, NxCanonicalValue>): void {
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  slot.props = component.props.map((field) => (Object.prototype.hasOwnProperty.call(descriptor, field.name) ? descriptor[field.name]! : []));
  const carried = descriptor[environmentField];
  slot.carried = Array.isArray(carried) ? carried : EMPTY;
}

/**
 * Starts a component instance whose props are set: its state from its defaults, evaluated once and
 * forced at every depth, and its body.
 */
function start(engine: Engine, slot: ComponentSlot): void {
  const component = slot.declaration.kind;
  if (component.tag !== "component" || component.body < 0) {
    return internal("A component instance has no body.");
  }
  const at = metered ? site(slot.module, SiteKind.component, slot.declaration.index) : NO_SITE;
  engine.meter.component(at);
  const block = newBlock(slot, {
    linked: slot.linked, module: slot.module, declaration: slot.declaration, node: component.body,
    site: nodeSite(slot.module, component.body), within: undefined, body: true,
    ctx: { hint: DECLARED_ANY, ns: slot.ns, field: undefined, result: undefined, items: false },
  });
  slot.body = block;
  const body: Body = { what: "state", module: slot.module, node: NX_IR_NONE, sites: [], component: slot.declaration };
  slot.state = engine.run(
    { linked: slot.linked, declaration: slot.declaration, node: component.body }, { slot, body: true }, environmentOf(block, false),
    EMPTY, at, slot.ns, (context) => engine.bodies.run(body, context, engine),
  ) as NxCanonicalValue[];
  fill(engine, block);
}

/** The declaration of the authored component named `name`: the entry module's, or the first linked module's that declares one. */
function componentNamed(engine: Engine, name: string): { linked: LinkedModule; declaration: PreparedDeclaration } | undefined {
  const known = engine.statics.components;
  if (known.has(name)) {
    return known.get(name);
  }
  let found: { linked: LinkedModule; declaration: PreparedDeclaration } | undefined;
  for (const linked of engine.statics.linked) {
    const declaration = linked.module.declarationsByName.get(name);
    if (declaration !== undefined && declaration.kind.tag === "component" && declaration.kind.body >= 0) {
      found = { linked, declaration };
      break;
    }
  }
  known.set(name, found);
  return found;
}

/**
 * Places the component a descriptor that data held names, with the descriptor's fields as props
 * that never change, in the environment of its place with the descriptor's `$env` entries inside
 * it. The descriptor may be a host's, so its props are normalized as a component's props are at
 * the boundary and its `$env` entries are checked to be this program's.
 */
function descriptor(engine: Engine, owner: BlockSlot, record: Record<string, NxCanonicalValue>, name: string, ns: number): Placed {
  const found = componentNamed(engine, name);
  if (found === undefined) {
    fail("nx-ir-component", `Component '${name}' was not found.`);
  }
  const { linked, declaration } = found;
  const component = declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const context = contextAt(engine, linked, declaration);
  const node = Math.max(component.body, 0);
  const carried = record[environmentField];
  if (carried !== undefined) {
    if (!Array.isArray(carried)) {
      fail("nx-ir-environment", "A handler's captured overrides are not a list.", context, node);
    }
    bundleEntriesOf(context, node, carried, environmentIndex(engine.program), []);
  }
  const environment = [...environmentOf(owner, true), ...(Array.isArray(carried) ? carried : [])];
  const path = `${name} props`;
  const supplied: Record<string, NxCanonicalValue> = {};
  for (const [field, value] of Object.entries(record)) {
    if (field !== environmentField && field !== "$type") {
      supplied[field] = value;
    }
  }
  // An `ActionHandler` record names a handler only through a parent instance, and a descriptor
  // placed as data has none.
  const { fields } = splitHandlerProperties(linked, declaration, resolveParentHandlersInProps(supplied, undefined, path), path);
  const frame: NxCanonicalValue[] = [];
  engine.outside(() =>
    engine.inEnvironment(context, node, environment, EMPTY, () =>
      normalizeFields(engine.program, linked, declaration, component.props, fields, frame, path, false, engine.evaluation)));
  const slot = newComponent(engine, owner, undefined, linked, declaration, name, ns);
  slot.props = component.props.map((_, index) => frame[index] ?? []);
  slot.carried = Array.isArray(carried) ? carried : EMPTY;
  start(engine, slot);
  return { kind: "component", slot };
}

// ------------------------------------------------------------------------------------------- root

/**
 * Builds the root entrypoint `root` of the entry module with `args` by name, and writes the op
 * that makes its content the root.
 */
export function buildRoot(engine: Engine, root: string, args: NxHostRecord): void {
  const program = engine.program;
  const entry = program.entry;
  const slot: RootSlot = { kind: "root", parent: undefined, frame: [] };
  const ctx: Ctx = { hint: DECLARED_ANY, ns: Namespace.html, field: undefined, result: undefined, items: false };
  const module = engine.module(entry);
  let body: BlockSlot | undefined;
  const found = program.functionEntrypoints.get(root);
  const component = program.componentEntrypoints.get(root);
  if (found !== undefined && found.kind.tag === "function") {
    const at = metered ? site(module, SiteKind.function, found.index) : NO_SITE;
    const outer = metered ? engine.meter.enter(at) : undefined;
    try {
      slot.frame = engine.bodies.run(
        { what: "arguments", module, node: NX_IR_NONE, sites: [], function: found, arguments: args }, contextAt(engine, entry, found), engine,
      ) as NxCanonicalValue[];
    } finally {
      if (outer !== undefined) {
        engine.meter.enter(outer);
      }
    }
    body = newBlock(slot, {
      linked: entry, module, declaration: found, node: found.kind.body, site: nodeSite(module, found.kind.body), within: at, body: true,
      ctx: { ...ctx, result: { linked: entry, declaration: found } },
    });
    fill(engine, body);
  } else if (component !== undefined && component.kind.tag === "component") {
    const path = `${root} props`;
    const read = withoutEnvironment(readHostRecord(args, path));
    const { fields } = splitHandlerProperties(entry, component, resolveParentHandlersInProps(read, undefined, path), path);
    const frame: NxCanonicalValue[] = [];
    normalizeFields(program, entry, component, component.kind.props, fields, frame, path, false, engine.evaluation);
    const instance = newComponent(engine, slot, undefined, entry, component, root, Namespace.html);
    instance.props = component.kind.props.map((_, index) => frame[index] ?? []);
    start(engine, instance);
    body = instance.body;
  } else {
    fail("nx-ir-missing-entrypoint", `Root entrypoint '${root}' was not found.`);
  }
  engine.emit({ op: "root", value: body === undefined ? SV_EMPTY : compose(body) });
}

export type { ActionHandlerValue };
