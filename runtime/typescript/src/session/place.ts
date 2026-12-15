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
import { finishProp, irBodies, normalized, type Body, type Looped } from "./bodies.js";
import { SV_ABSENT, SV_EMPTY, TYPE_ENTRY, eachString, numberValue, type Sv } from "./commit.js";
import {
  Class, FOLD_BOUNDS, cellsFit, differenceOf, internal, nested, onlyHole, sameData, shortcutCheck, shortcutFailed, type Engine, type Fold, type FoldBounds, type PropHoles, type StreamInfo,
} from "./engine.js";
import { Mark, compRef, refsSorted, type CompRef, type Refs } from "./journal.js";
import { adopt, aliasesOf, buildEntry, buildPosition, entryValue } from "./lean.js";
import {
  BODY, CellKind, EMPTY_LEAF, NEW_GENERATION, NEW_ID, NO_COMP, NO_ENTRIES, NO_ITEMS, NO_WATCHERS, OWN, PENDING, ROOT, aroundOf, atId, atOf, atOwn, cellRef,
  depthOf, environmentOf, environmentUnder, isLevel, levelAt, levelCount, levelOf, newCell, scopeAt, type At, type CellRef, type BlockSlot, type Cell, type ComponentPart, type Ctx, type Id,
  type FieldRef, type InstanceSlot, type Item, type LevelSlot, type Made, type Placed, type Plain, type ScopeRef,
} from "./live.js";
import { NO_SITE, SiteKind, compareCodePoints, holeSite, site, type Site } from "./meter.js";
import { DECLARED_ANY, Namespace, type Declared } from "./schema.js";
import { INEXACT, type ExactRead } from "./static-reads.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

const EMPTY: readonly NxCanonicalValue[] = [];
const NONE = 0xffffffff;
const NO_SITES: readonly Site[] = [];
const ONE_SITE: readonly Site[] = [NO_SITE];

const nodeSite = (module: number, node: number): Site => (metered ? site(module, SiteKind.node, node) : NO_SITE);
const holeAt = (module: number, template: number, hole: number): Site => (metered ? holeSite(module, template, hole) : NO_SITE);

/** Where a value is placed, for the markup formulas it holds: the slot whose position it is, and the declaration of its node. */
export interface Position {
  readonly id: Id;
  /** The level of slot `id` the position is under, when it is one (D10); a block's own part otherwise. */
  readonly level?: number;
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
}

/** A block position to build: where its node is, what its computation is charged at and how its content is placed. */
export interface Spec {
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
  const base = engine.live.writableRuns.allocate(count);
  if (base === undefined || base + count >= NONE) {
    return internal("The session ran out of node ids.");
  }
  engine.taken.push(base, count);
  return base;
}

// ----------------------------------------------------------------------------------------- blocks

/** A new block under `parent`, with no content yet. */
export function newBlock(engine: Engine, parent: Id, spec: Spec): Id {
  // A spec may be a block itself, so each member is named. Under a reserved slot the block is its own part.
  return engine.live.buildInto(parent, {
    id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS,
    kind: "block", linked: spec.linked, module: spec.module, declaration: spec.declaration, node: spec.node, site: spec.site,
    within: spec.within, body: spec.body, ctx: spec.ctx, comp: NO_COMP, content: EMPTY_LEAF, len: 0, listed: false,
  });
}

/** `ctx` as the position of some of its field's items, kept by the `ctx` it is made from: every row of a loop has one. */
const itemsCtx = new WeakMap<Ctx, Ctx>();

function asItems(ctx: Ctx): Ctx {
  if (ctx.items) {
    return ctx;
  }
  let found = itemsCtx.get(ctx);
  if (found === undefined) {
    found = { ...ctx, items: true };
    itemsCtx.set(ctx, found);
  }
  return found;
}

/**
 * A new block under `parent` for a node nested in `spec`'s: {@link newBlock} of {@link childSpec},
 * with no object made for the spec between them.
 */
function childBlock(engine: Engine, parent: Id, spec: Spec, node: number, items: boolean): Id {
  const kind = engine.statics.classOf(spec.module, node);
  return engine.live.insert(parent, {
    id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS,
    kind: "block", linked: spec.linked, module: spec.module, declaration: spec.declaration, node,
    site: kind === Class.block || kind === Class.hole ? nodeSite(spec.module, node) : undefined,
    within: undefined, body: false, ctx: items ? asItems(spec.ctx) : spec.ctx, comp: NO_COMP, content: EMPTY_LEAF, len: 0, listed: false,
  });
}

/**
 * A new block for the content of realized item `id`: the body of the item's function, as the root
 * function's body stands under the root.
 */
export function itemBlock(engine: Engine, id: Id, linked: LinkedModule, module: number, declaration: PreparedDeclaration, ns: number): Id {
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    return internal("A realized item names no function.");
  }
  return newBlock(engine, id, {
    linked, module, declaration, node: kind.body, site: nodeSite(module, kind.body),
    within: metered ? site(module, SiteKind.function, declaration.index) : NO_SITE, body: true,
    ctx: { hint: DECLARED_ANY, ns, field: undefined, result: { linked, declaration }, items: false },
  });
}

/** The block `id`, which is held. */
function blockAt(engine: Engine, id: Id): BlockSlot {
  return engine.live.block(id) ?? internal("A block of the live tree is gone.");
}

/** The block position of a node nested in `spec`'s: a branch, a loop body, a sequence element or a provide body. */
export function childSpec(engine: Engine, spec: Spec, node: number, items: boolean): Spec {
  const kind = engine.statics.classOf(spec.module, node);
  return {
    linked: spec.linked,
    module: spec.module,
    declaration: spec.declaration,
    node,
    site: kind === Class.block || kind === Class.hole ? nodeSite(spec.module, node) : undefined,
    within: undefined,
    body: false,
    ctx: items ? asItems(spec.ctx) : spec.ctx,
  };
}

/** A context over no frame, for work that is no computation of a scope. */
function contextAt(engine: Engine, linked: LinkedModule, declaration: PreparedDeclaration): EvalContext {
  return { program: engine.program, linked, declaration, frame: [], evaluation: engine.evaluation, depth: 0 };
}

/**
 * Runs a computation of `block` over the frame of the block's scope, in the environment of its
 * position, charging one hole run at `at` first. What it read is the engine's `reads`.
 */
function runBlock(
  engine: Engine, block: BlockSlot, at: Site | undefined, what: "condition" | "items" | "leaf" | { override: number }, charged = false,
): unknown {
  // The guarded build has one site, so the lists of it are two shared ones.
  const sites = at === undefined ? NO_SITES : metered ? [at] : ONE_SITE;
  if (at !== undefined && !charged) {
    engine.meter.holeRun(at);
  }
  const body: Body = typeof what === "string"
    ? { what, module: block.module, node: block.node, sites }
    : { what: "override", index: what.override, module: block.module, node: block.node, sites };
  const live = engine.live;
  return engine.run(
    block, scopeAt(live, block.id), environmentOf(live, atOwn(block.id), false), aroundOf(live, atOwn(block.id), false),
    block.within ?? at ?? block.site, block.ctx.ns, (context) => engine.bodies.run(body, context, engine),
  );
}

/**
 * Runs the exact read a block's computation is (`static-reads.ts`), charged at `at` as
 * {@link runBlock} charges it. Where it answers `INEXACT` the block is run with `runBlock`, which
 * does not charge it again.
 */
function runExact(engine: Engine, block: BlockSlot, at: Site | undefined, read: ExactRead): NxCanonicalValue | typeof INEXACT {
  if (at !== undefined) {
    engine.meter.holeRun(at);
  }
  return engine.exact(read, scopeAt(engine.live, block.id), atOwn(block.id));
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

/** Runs the condition of an if block, and returns the node of the branch taken. */
export function runIf(engine: Engine, id: Id): number | undefined {
  const block = blockAt(engine, id);
  const exact = engine.bodies === irBodies ? engine.statics.condition(block.linked, block.node) : undefined;
  if (exact !== undefined) {
    const value = runExact(engine, block, block.site, exact.read);
    if (typeof value === "boolean") {
      engine.record(compRef(id, 0));
      return value ? exact.then : exact.otherwise;
    }
  }
  const taken = runBlock(engine, block, block.site, "condition", exact !== undefined) as number | undefined;
  engine.record(compRef(id, 0));
  return taken;
}

/** Builds the branch an if block took as its content. */
export function buildBranch(engine: Engine, id: Id, taken: number | undefined): void {
  const spec = blockAt(engine, id);
  const block = engine.live.writableBlock(id);
  block.content = { kind: "if", taken, body: undefined };
  block.len = 0;
  block.listed = true;
  if (taken !== undefined) {
    const body = buildPosition(engine, atOwn(id), childSpec(engine, spec, taken, false), fill);
    const live = engine.live;
    const after = live.writableBlock(id);
    after.len = live.lenOf(body);
    after.listed = live.listedOf(body);
  }
}

/** Runs the items of a for block, and its keys, which must not repeat. */
export function runFor(engine: Engine, id: Id): Looped {
  const block = blockAt(engine, id);
  const looped = runBlock(engine, block, block.site, "items") as Looped;
  engine.record(compRef(id, 0));
  if (looped.keys !== undefined) {
    matchKeys(engine, block, looped, looped.keys);
  }
  return looped;
}

/** Builds one row of the for block `id` at `position`, and returns it; the block does not hold it yet. */
export function buildRow(engine: Engine, id: Id, position: number, item: NxCanonicalValue, key: NxCanonicalValue | undefined): Id {
  const block = blockAt(engine, id);
  const entry = block.linked.module.artifact.entry("nodes", block.node);
  const row = engine.live.insert(id, {
    id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS,
    kind: "row", itemSlot: entry[1]!, indexSlot: entry[3] === NX_IR_NONE ? undefined : entry[3]!, item: newCell(item),
    index: newCell(position), key, body: undefined,
  });
  // The row is counted when it is created, before its iteration is charged.
  engine.countItems(1);
  engine.meter.iteration(block.site ?? (metered ? engine.meter.site : NO_SITE));
  buildPosition(engine, atOwn(row), childSpec(engine, block, entry[6]!, true), fill);
  return row;
}

/** How many items of the stream a row's body is. */
export function rowLen(engine: Engine, row: Id): number {
  return engine.live.lenOf(engine.live.row(row)?.body);
}

/** Runs override `index` of a provide scope, and returns the `$env` entry it gives. */
export function runOverride(engine: Engine, id: Id, index: number): NxCanonicalValue {
  const block = blockAt(engine, id);
  const cells = provideCells(block.linked.module.artifact.entry("nodes", block.node));
  // An override is charged at its value's node.
  const at = nodeSite(block.module, cells.overrides[index]!.value);
  const value = runBlock(engine, block, at, { override: index }) as NxCanonicalValue;
  engine.record(compRef(id, index + 1));
  return value;
}

/** The site a run of a leaf's computation is charged at, or `undefined` for a leaf whose run costs nothing. */
export function leafSite(engine: Engine, block: BlockSlot): Site | undefined {
  // A construction and deferred markup are no computation of the leaf's: the first costs nothing
  // here, and the second charges its own capture.
  const kind = engine.statics.classOf(block.module, block.node);
  return block.body || kind === Class.block || kind === Class.hole ? block.site : undefined;
}

/** Runs the computation of a leaf, and returns its value. */
export function runLeaf(engine: Engine, id: Id): NxCanonicalValue {
  const block = blockAt(engine, id);
  const at = leafSite(engine, block);
  const exact = engine.bodies === irBodies ? engine.statics.exact(block.linked, block.node) : undefined;
  if (exact !== undefined) {
    const found = runExact(engine, block, at, exact);
    if (found !== INEXACT) {
      engine.record(compRef(id, 0));
      return found;
    }
  }
  const value = runBlock(engine, block, at, "leaf", exact !== undefined) as NxCanonicalValue;
  engine.record(compRef(id, 0));
  return value;
}

/** What kind of block a node is. */
export function blockKind(block: BlockSlot): "if" | "for" | "seq" | "provide" | "leaf" {
  if (block.node === NX_IR_NONE) {
    return "leaf";
  }
  switch (block.linked.module.artifact.entry("nodes", block.node)[0]) {
    case nodeKinds.if:
    case nodeKinds.ifIs:
      return "if";
    case nodeKinds.for:
    case nodeKinds.forRange:
      return "for";
    case nodeKinds.array:
      return "seq";
    case nodeKinds.envProvide:
      return "provide";
    default:
      return "leaf";
  }
}

/** Builds the content of a new block. */
export function fill(engine: Engine, id: Id): void {
  const spec = blockAt(engine, id);
  const image = spec.linked.module.artifact;
  const live = engine.live;
  switch (blockKind(spec)) {
    case "if":
      buildBranch(engine, id, runIf(engine, id));
      return;
    case "for": {
      const looped = runFor(engine, id);
      const block = live.writableBlock(id);
      const rows: Id[] = [];
      block.content = { kind: "for", rows };
      block.listed = looped.listed;
      for (let position = 0; position < looped.count; position += 1) {
        const row = buildRow(engine, id, position, looped.item(position), looped.keys?.[position]);
        rows.push(row);
        block.len += rowLen(engine, row);
      }
      return;
    }
    case "seq": {
      chargeBlock(engine, spec);
      const block = live.writableBlock(id);
      const elements: Id[] = [];
      block.content = { kind: "seq", elements };
      block.listed = true;
      for (const element of nested(image, spec.node)) {
        const child = childBlock(engine, id, spec, element, true);
        fill(engine, child);
        elements.push(child);
        block.len += blockAt(engine, child).len;
      }
      return;
    }
    case "provide": {
      chargeBlock(engine, spec);
      const cells = provideCells(image.entry("nodes", spec.node));
      const count = cells.overrides.length;
      const entries: NxCanonicalValue[][] = [];
      const comps = [];
      for (let index = 0; index < count; index += 1) {
        entries.push([]);
        comps.push(NO_COMP);
      }
      live.writableBlock(id).content = { kind: "provide", entries, comps, body: undefined };
      for (let index = 0; index < count; index += 1) {
        const entry = runOverride(engine, id, index);
        setEntry(engine, id, index, [entry]);
      }
      const child = buildPosition(engine, atOwn(id), childSpec(engine, spec, cells.body, false), fill);
      const block = live.writableBlock(id);
      block.len = live.lenOf(child);
      block.listed = live.listedOf(child);
      return;
    }
    default: {
      const value = runLeaf(engine, id);
      const [values, listed] = itemsOf(engine, blockAt(engine, id), spec.ctx, value, true);
      fillLeaf(engine, id, spec.ctx, values, listed);
    }
  }
}

/** Sets the `$env` entries override `index` of a provide scope gave. */
export function setEntry(engine: Engine, id: Id, index: number, entry: readonly NxCanonicalValue[]): void {
  const block = engine.live.writableBlock(id);
  if (block.content.kind === "provide") {
    const entries = block.content.entries.slice();
    entries[index] = entry;
    block.content = { ...block.content, entries };
  }
}

/** Charges one `key` event for each item's key and refuses a key an earlier item of the run has. */
export function matchKeys(engine: Engine, block: BlockSlot, looped: Looped, keys: readonly NxCanonicalValue[]): void {
  const at = block.site ?? (metered ? engine.meter.site : NO_SITE);
  // A plain key is told apart as it is, and any other by its signature ({@link plainKey}).
  const plain = new Set<NxCanonicalValue>();
  const seen = new Set<string>();
  for (let index = 0; index < keys.length; index += 1) {
    const key = keys[index]!;
    let repeated: boolean;
    if (plainKey(key)) {
      repeated = plain.has(key);
      plain.add(key);
    } else {
      const text = signature(engine, key);
      repeated = seen.has(text);
      seen.add(text);
    }
    if (repeated) {
      fail("nx-ir-duplicate-key", duplicateKey(block, looped.item(index), key), contextAt(engine, block.linked, block.declaration), block.node);
    }
    engine.meter.key(at, keyCost(key));
  }
}

/**
 * Whether a key is told from every other key by the value itself, as a `Set` or a `Map` compares
 * values: a text, a boolean, or a number that is neither `-0`, which a `Set` takes for `0` and a
 * signature does not, nor a NaN. Two such keys have one {@link signature} exactly when they are
 * the same value, and none has the signature of a list, a record, a fragment or a handler, so a
 * table of plain keys beside a table of signatures finds what one table of signatures finds.
 */
export function plainKey(value: NxCanonicalValue): boolean {
  switch (typeof value) {
    case "string":
    case "boolean":
      return true;
    case "number":
      return value === value && (value !== 0 || !Object.is(value, -0));
    default:
      return false;
  }
}

/** What matching one key costs: one, and more for long text and for what a list or a record holds. */
export function keyCost(value: NxCanonicalValue): number {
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
export function signature(engine: Engine, value: NxCanonicalValue): string {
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
export function itemsOf(engine: Engine, block: Position, ctx: Ctx, value: NxCanonicalValue, normalize: boolean): [NxCanonicalValue[], boolean] {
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
  if (!listed && !isFormula(fitted)) {
    // One item that is no list and no formula is the leaf's only item: a list of exactly that.
    return [[fitted], false];
  }
  const items: NxCanonicalValue[] = [];
  splice(engine, block, fitted, items);
  return [items, listed];
}

function splice(engine: Engine, block: Position, value: NxCanonicalValue, out: NxCanonicalValue[]): void {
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
function formula(engine: Engine, block: Position, held: Record<string, NxCanonicalValue>): NxCanonicalValue {
  const open = openContent(contextAt(engine, block.linked, block.declaration), undefined, held);
  const environment = [...environmentOf(engine.live, atOf(block.id, block.level ?? OWN), false), ...open.stamps];
  const value = engine.outside(() =>
    engine.inEnvironment(open.run, open.node, environment, open.around, () => evalNode(open.body, open.run)));
  return stampEnvironment(open.run, open.node, value, open.stamps, environmentIndex(engine.program));
}

/** Places the items of a new leaf. */
export function fillLeaf(engine: Engine, id: Id, ctx: Ctx, values: readonly NxCanonicalValue[], listed: boolean): void {
  // A new leaf's items are counted together, before any is placed.
  engine.countItems(values.length);
  let items: Item[];
  let len = 0;
  if (values.length === 1) {
    // Most leaves hold one item: a list of exactly that, where one grown by a push holds room for sixteen more.
    const value = values[0]!;
    const placed = placeItem(engine, id, 0, value, ctx.hint, ctx.ns);
    len = placedLen(engine, placed);
    items = [{ value, placed }];
  } else {
    items = [];
    for (const value of values) {
      const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
      len += placedLen(engine, placed);
      items.push({ value, placed });
    }
  }
  const block = engine.live.writableBlock(id);
  block.content = { kind: "leaf", items };
  block.len = len;
  block.listed = listed;
}

/** Places the item at `index` of a leaf, and counts the strings its values hold. */
export function placeItem(engine: Engine, owner: Id, index: number, value: NxCanonicalValue, hint: Declared, ns: number): Placed {
  engine.placing.push({ leaf: owner, index, value, next: 0 });
  let placed: Placed;
  try {
    placed = place(engine, owner, value, hint, ns);
  } finally {
    engine.placing.pop();
  }
  holdPlaced(engine, placed);
  return placed;
}

/** Numbers an instance just made among the instances the item being placed under `owner` has placed. */
function number(engine: Engine, id: Id, owner: Id): void {
  const entry = engine.placing[engine.placing.length - 1];
  if (entry === undefined || entry.leaf !== owner) {
    return;
  }
  const ordinal = entry.next;
  entry.next = ordinal + 1;
  if (ordinal !== 0) {
    engine.live.writable(id).ordinal = ordinal;
  }
}

/** Counts every string occurrence in the values of an item a live node now holds. */
export function holdPlaced(engine: Engine, placed: Placed): void {
  const tables = engine.tables;
  switch (placed.kind) {
    case "inline": {
      // Most inline values are one scalar: a text is counted, and any other holds no string.
      const value = placed.value;
      switch (value.tag) {
        case "string":
          tables.holdString(value.value);
          return;
        case "int":
        case "float":
        case "bool":
        case "empty":
        case "absent":
        case "node":
          return;
        default:
          eachString(value, (text) => tables.holdString(text));
          return;
      }
    }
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

/** How many items of the stream a placed item is. */
export function placedLen(engine: Engine, placed: Placed): number {
  if (placed.kind !== "component") {
    return 1;
  }
  const live = engine.live;
  // A slot with levels holds level 0's body position's content itself.
  return live.levelCount(placed.id) > 0 ? live.lenOf(placed.id) : live.lenOf(live.component(placed.id)?.body);
}

// ---------------------------------------------------------------------------------------- placing

const inline = (value: Sv): Placed => ({ kind: "inline", value });

/**
 * Places a value in a field, in a hole or at the root, under the block `owner`: every fragment it
 * holds is instantiated and every authored component's descriptor becomes a component instance.
 */
export function place(engine: Engine, owner: Id, value: NxCanonicalValue, hint: Declared, ns: number): Placed {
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
    return instantiateAt(engine, owner, value, value.ns ?? ns, ns, undefined);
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
    return place(engine, owner, formula(engine, blockAt(engine, owner), record), hint, ns);
  }
  if (name !== undefined && environmentIndex(engine.program).componentNames.has(name)) {
    return descriptor(engine, owner, record, name, ns);
  }
  return data(engine, owner, record, name, hint, ns);
}

/** What an op names for something placed and kept: a node by its id, and an inline value whole. */
export function refs(engine: Engine, placed: Placed): Sv {
  switch (placed.kind) {
    case "inline":
      return placed.value;
    case "data":
      return { tag: "node", id: placed.node };
    case "instance":
      return { tag: "node", id: engine.live.instance(placed.id)?.base ?? NONE };
    case "component": {
      if (engine.live.levelCount(placed.id) > 0) {
        return composeAt(engine, placed.id, 1);
      }
      const body = engine.live.component(placed.id)?.body;
      return body === undefined ? SV_EMPTY : compose(engine, body);
    }
    case "list": {
      const out: Sv[] = [];
      for (const item of placed.items) {
        refsInto(engine, item, out);
      }
      return out.length === 0 ? SV_EMPTY : { tag: "list", items: out };
    }
  }
}

/** Appends the items of the stream a placed item is. */
export function refsInto(engine: Engine, placed: Placed, out: Sv[]): void {
  if (placed.kind === "component") {
    if (engine.live.levelCount(placed.id) > 0) {
      blockRefs(engine, placed.id, out);
      return;
    }
    const body = engine.live.component(placed.id)?.body;
    if (body !== undefined) {
      blockRefs(engine, body, out);
    }
  } else {
    out.push(refs(engine, placed));
  }
}

/** Appends the items of the stream a block's content is, in order. */
export function blockRefs(engine: Engine, id: Id, out: Sv[]): void {
  const live = engine.live;
  const slot = live.get(id);
  // A construction held directly at the position: a template instance's one node, or a component's body.
  if (slot?.kind === "instance") {
    out.push({ tag: "node", id: slot.base });
    return;
  }
  if (slot?.kind === "component") {
    if (slot.body !== undefined) {
      blockRefs(engine, slot.body, out);
    }
    return;
  }
  const content = slot?.kind === "block" ? slot.content : undefined;
  switch (content?.kind) {
    case "leaf":
      for (const item of content.items) {
        refsInto(engine, item.placed, out);
      }
      break;
    case "if":
    case "provide":
      if (content.body !== undefined) {
        blockRefs(engine, content.body, out);
      }
      break;
    case "seq":
      for (const element of content.elements) {
        blockRefs(engine, element, out);
      }
      break;
    case "for":
      for (const row of content.rows) {
        const body = live.row(row)?.body;
        if (body !== undefined) {
          blockRefs(engine, body, out);
        }
      }
      break;
    default:
      break;
  }
}

/** The whole value of a block's content: its one item, a list of its items, or `empty`. */
export function compose(engine: Engine, id: Id): Sv {
  return composeAt(engine, id, 0);
}

/**
 * The whole value of position `position` of slot `id` (D10, *Which position a slot answers for*):
 * every position holds the same items, and only its `listed` differs.
 */
export function composeAt(engine: Engine, id: Id, position: number): Sv {
  const items: Sv[] = [];
  blockRefs(engine, id, items);
  if (items.length === 0) {
    return SV_EMPTY;
  }
  return items.length === 1 && !engine.live.listedAt(id, position) ? items[0]! : { tag: "list", items };
}

function create(engine: Engine, type: number | undefined, fields: readonly (readonly [number, Placed])[], named: readonly (readonly [string, Placed])[]): Placed {
  engine.count(1);
  const node = ids(engine, 1);
  if (type === undefined) {
    engine.emit({ op: "createOpen", node, named: named.map(([name, placed]) => [name, refs(engine, placed)] as const) });
  } else {
    engine.emit({ op: "create", node, type, fields: fields.map(([index, placed]) => [index, refs(engine, placed)] as const) });
  }
  return { kind: "data", node, type, fields, named };
}

/** Sets the engine's hook that creates a data node. */
export function attachPlace(engine: Engine): void {
  engine.create = (type, fields, named) => create(engine, type, fields, named);
}

/**
 * A record that is data: a declared record, case or external component by its type's field
 * indexes, an intrinsic element, or an open record by name. One that is a node, or holds one, is
 * created.
 */
function data(engine: Engine, owner: Id, record: Record<string, NxCanonicalValue>, name: string | undefined, hint: Declared, ns: number): Placed {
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

function element(engine: Engine, owner: Id, tag: string, record: Record<string, NxCanonicalValue>, around: number): Placed {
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

function open(engine: Engine, owner: Id, name: string | undefined, record: Record<string, NxCanonicalValue>, ns: number): Placed {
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

/** The captures of a fragment that captured nothing: never written. */
const NO_CAPTURES: (readonly [number, Cell])[] = [];

function madeOf(engine: Engine, fragment: NxFragment, ns: number): Made {
  // A list of exactly the captures: a fragment made in its scope's own frame captures none.
  const frame = fragment.frame;
  let count = 0;
  for (let slot = 0; slot < frame.length; slot += 1) {
    if (frame[slot] !== undefined) {
      count += 1;
    }
  }
  let captures: (readonly [number, Cell])[] = NO_CAPTURES;
  if (count > 0) {
    captures = new Array<readonly [number, Cell]>(count);
    let position = 0;
    for (let slot = 0; slot < frame.length; slot += 1) {
      const value = frame[slot];
      if (value !== undefined) {
        captures[position] = [slot, newCell(value)];
        position += 1;
      }
    }
  }
  return {
    linked: fragment.linked, module: engine.module(fragment.linked), declaration: fragment.declaration, node: fragment.node,
    template: fragment.template, tnode: fragment.tnode, ns, creator: fragment.scope as Made["creator"], through: fragment.through,
    captures, stamps: fragment.stamps, around: fragment.around, environment: fragment.environment, isData: fragment.isData,
  };
}

/** Whether the construction being placed under `owner` is held at the body position of a level of `owner`. */
function atLevelBody(engine: Engine, owner: Id): boolean {
  const holding = engine.holding;
  return holding !== undefined && isLevel(holding.parent) && atId(holding.parent) === owner;
}

/**
 * The derived `Made` of `fragment` placed under `owner`, held at the body position of a level of
 * `owner` ({@link atLevelBody}), when it gives what that position gives by construction (D10, *The
 * `Made` each level keeps*): no captures, stamps, around or data environment, made in the level's
 * body scope. Every
 * place of that body shares it, with {@link BODY} for its creator. `undefined` otherwise: a
 * fragment that a forcing or a run made, or data, keeps a `Made` of its own.
 */
function derivedMade(engine: Engine, owner: Id, fragment: NxFragment, ns: number): Made | undefined {
  const holding = engine.holding!;
  const scope = fragment.scope as ScopeRef | undefined;
  if (
    fragment.isData || !fragment.through || fragment.stamps.length > 0 || fragment.around.length > 0 || fragment.environment.length > 0
    || scope === undefined || scope.id !== owner || scope.level !== levelOf(holding.parent) || !scope.body
    || scope.generation !== engine.live.generation(owner)
  ) {
    return undefined;
  }
  const frame = fragment.frame;
  for (let slot = 0; slot < frame.length; slot += 1) {
    if (frame[slot] !== undefined) {
      return undefined;
    }
  }
  const info = (engine.live.level(holding.parent) ?? internal("A level is gone.")).info;
  const known = info.body;
  if (known === undefined) {
    const made: Made = {
      linked: fragment.linked, module: engine.module(fragment.linked), declaration: fragment.declaration, node: fragment.node,
      template: fragment.template, tnode: fragment.tnode, ns, creator: BODY, through: true, captures: NO_CAPTURES, stamps: EMPTY, around: EMPTY,
      environment: EMPTY, isData: false,
    };
    info.body = made;
    return made;
  }
  return known.linked === fragment.linked && known.declaration === fragment.declaration && known.node === fragment.node
    && known.template === fragment.template && known.tnode === fragment.tnode && known.ns === ns
    ? known
    : undefined;
}

/**
 * Places the construction held at a level's body position from its derived `Made` (D10), with no
 * fragment: what {@link instantiateAt} does with the fragment that `Made` was derived from.
 */
export function placeBody(engine: Engine, owner: Id, made: Made, ns: number): Placed {
  return instantiateAt(engine, owner, made, made.ns, ns, made);
}

/** What a placement reads of a construction: the fragment's, or a derived `Made`'s. */
type Construction = Pick<NxFragment, "linked" | "declaration" | "node" | "template" | "tnode">;

/** Places a fragment, or a derived `Made`: instantiates its template, or creates the component instance it describes. */
function instantiateAt(engine: Engine, owner: Id, fragment: Construction, keyNs: number, ns: number, made: Made | undefined): Placed {
  const module = engine.module(fragment.linked);
  const { stream, key } = engine.streamOf(module, fragment.template, fragment.tnode, keyNs);
  const limit = engine.limits.maxInstanceDepth;
  if (depthOf(engine.live, owner, "instance") >= limit) {
    failLimit(
      { name: "maxInstanceDepth", value: limit }, `Template instances nest more than the ${limit} levels maxInstanceDepth allows.`,
      contextAt(engine, fragment.linked, fragment.declaration), fragment.node,
    );
  }
  return stream === "component"
    ? componentFragment(engine, owner, fragment, keyNs, ns, made)
    : instance(engine, owner, fragment, key, keyNs, stream, made);
}

/**
 * `value`, an object every slot of the process shares and nothing writes, frozen, so that a write
 * to one fails rather than changing every placement of every session. Freezing them costs nothing
 * `bench/steps.mjs` can see (*As built*, part 7).
 */
function shared<T extends object>(value: T): T {
  return Object.freeze(value);
}

/** A plain computation that has not run: one record every such entry shares, never written. */
const UNRUN: Plain = shared({ comp: NO_COMP, values: shared([]) });
/** The plain computations of an instance or component that has none: never written. */
const NO_PLAIN: Plain[] = shared([]);

/** A list of exactly `count` plain computations that have not run. */
function noPlain(count: number): Plain[] {
  if (count === 0) {
    return NO_PLAIN;
  }
  const plain = new Array<Plain>(count);
  for (let index = 0; index < count; index += 1) {
    plain[index] = UNRUN;
  }
  return plain;
}

function instance(engine: Engine, owner: Id, fragment: Construction, key: string, ns: number, info: StreamInfo, given: Made | undefined): Placed {
  const made = given ?? (atLevelBody(engine, owner) ? derivedMade(engine, owner, fragment as NxFragment, ns) : undefined)
    ?? madeOf(engine, fragment as NxFragment, ns);
  engine.meter.instantiation(metered ? site(made.module, SiteKind.template, fragment.template) : NO_SITE);
  const live = engine.live;
  const plains = info.plain.length;
  const id = live.buildInto(owner, {
    id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS, ownGeneration: NEW_GENERATION, levels: undefined,
    kind: "instance", made, key, info, base: NONE, plain: noPlain(plains), holes: [], entries: NO_ENTRIES, held: undefined,
    realized: NO_ITEMS, keyed: NO_ITEMS,
  });
  if (id !== owner) {
    number(engine, id, owner);
  }
  adopt(engine, atOwn(id), owner);
  // A plain computation runs where the first hole it feeds stands among the holes, and before any
  // hole it feeds. Most templates have none, and then nothing is kept of which ran.
  const ran: boolean[] | undefined = plains === 0 ? undefined : new Array<boolean>(plains).fill(false);
  for (let index = 0; index < info.holes.length; index += 1) {
    if (ran !== undefined) {
      const first = info.first[index] ?? NONE;
      const src = info.holes[index]!.src;
      for (let plain = 0; plain < plains; plain += 1) {
        if (info.plain[plain]!.hole <= first || (src.kind === "plain" && src.plain === plain)) {
          runOnce(engine, id, info, plain, ran);
        }
      }
    }
    if (info.holes[index]!.scalar) {
      buildEntry(engine, id, info, index, holeCtx(info, index));
      continue;
    }
    const block = holeBlock(engine, id, info, index);
    live.writableInstance(id).holes.push(block);
    fillHole(engine, id, info, index, block);
  }
  if (ran !== undefined) {
    for (let plain = 0; plain < plains; plain += 1) {
      runOnce(engine, id, info, plain, ran);
    }
  }
  if (info.holes.length > 0) {
    // The holes and the value entries as lists of exactly them: the ones the pushes grew hold room
    // for sixteen more.
    const slot = live.writableInstance(id);
    slot.holes = slot.holes.slice();
    if (slot.entries.length > 1) {
      slot.entries = slot.entries.slice();
    }
  }
  emitInstance(engine, id);
  return { kind: "instance", id };
}

/** Runs plain computation `index` of the new instance `id` unless it ran. */
function runOnce(engine: Engine, id: Id, info: StreamInfo, index: number, ran: boolean[]): void {
  if (ran[index] !== false) {
    return;
  }
  ran[index] = true;
  const values = runPlain(engine, id, info, index);
  const slot = engine.live.writableInstance(id);
  slot.plain[index] = { comp: slot.plain[index]!.comp, values };
}

/** Takes the node ids of a template instance whose holes hold their content, and writes its `INSTANCE`. */
export function emitInstance(engine: Engine, id: Id): void {
  const live = engine.live;
  const info = live.instance(id)!.info;
  engine.count(info.template.tnodes.length);
  const base = ids(engine, info.addressable);
  const slot = live.writableInstance(id);
  slot.base = base;
  live.own(base, info.addressable, id);
  engine.emit({
    op: "instance", base, key: slot.key, template: info.template, values: info.holes.map((_, index) => holeValue(engine, id, index)),
  });
}

/** The whole value of a stream hole, as an `INSTANCE` writes it. */
export function holeValue(engine: Engine, id: Id, index: number): Sv {
  const slot = engine.live.instance(id)!;
  const info = slot.info;
  const hole = info.holes[index]!;
  const block = slot.holes[index];
  if (block === undefined) {
    return SV_ABSENT;
  }
  if (hole.scalar) {
    const value = entryValue(engine, id, index);
    if (value !== undefined) {
      return value;
    }
  }
  if (hole.layout) {
    const items: Sv[] = [];
    blockRefs(engine, block, items);
    return items.length === 0 ? SV_EMPTY : { tag: "list", items };
  }
  const unset = hole.src.kind === "plain" && slot.plain[hole.src.plain]?.values[hole.src.at] === undefined;
  const value = compose(engine, block);
  if (value.tag === "empty") {
    if (unset) {
      return SV_ABSENT;
    }
    const declared = hole.field?.fields[hole.field.field];
    return declared !== undefined && admitsEmpty(declared.ty) ? SV_ABSENT : value;
  }
  return value.tag !== "list" && hole.wraps ? { tag: "list", items: [value] } : value;
}

/**
 * How the content of each stream hole of a derivation is placed, made at the hole's first block
 * and kept by the derivation: it is the same for every instance of the template.
 */
const holeCtxs = new WeakMap<StreamInfo, (Ctx | undefined)[]>();

export function holeCtx(info: StreamInfo, index: number): Ctx {
  let ctxs = holeCtxs.get(info);
  if (ctxs === undefined) {
    ctxs = [];
    holeCtxs.set(info, ctxs);
  }
  let ctx = ctxs[index];
  if (ctx === undefined) {
    const hole = info.template.holes[index]!;
    const shape = info.holes[index]!;
    ctx = {
      hint: shape.hint, ns: info.childNs[hole.tnode] ?? Namespace.html, field: shape.src.kind === "inline" ? undefined : shape.field,
      result: undefined, items: shape.layout,
    };
    ctxs[index] = ctx;
  }
  return ctx;
}

/** The block of a stream hole, before it has content. */
function holeBlock(engine: Engine, id: Id, info: StreamInfo, index: number): Id {
  const { linked, module, declaration, template } = engine.live.instance(id)!.made;
  const src = info.holes[index]!.src;
  let node: number;
  let at: Site | undefined;
  switch (src.kind) {
    case "block":
      node = src.node;
      at = holeAt(module, template, src.hole);
      break;
    case "inline":
      node = src.node;
      at = nodeSite(module, src.node);
      break;
    default:
      node = NX_IR_NONE;
      at = undefined;
  }
  return engine.live.insert(id, {
    id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS,
    kind: "block", linked, module, declaration, node, site: at, within: undefined, body: false, ctx: holeCtx(info, index),
    comp: NO_COMP, content: EMPTY_LEAF, len: 0, listed: false,
  });
}

/** The fragment of the component a component hole of instance `id` constructs: it reads what the instance's fragment captured. */
export function holeFragment(engine: Engine, id: Id, src: { readonly tnode: number; readonly node: number }): NxCanonicalValue {
  const slot = engine.live.instance(id)!;
  const made = slot.made;
  const image = made.linked.module.artifact;
  const entry = image.entry("nodes", src.node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component hole's node is no component.");
  }
  return new NxFragment(
    made.linked, made.declaration, 0, src.node, made.template, src.tnode, image.string(entry[2]!), false, [], made.around, EMPTY,
    EMPTY, made.ns, undefined, engine.live.scopeRef(id, false), true,
  ).value;
}

function fillHole(engine: Engine, id: Id, info: StreamInfo, index: number, block: Id): void {
  const src = info.holes[index]!.src;
  const ctx = blockAt(engine, block).ctx;
  switch (src.kind) {
    case "block":
    case "inline":
      fill(engine, block);
      return;
    case "component":
      fillLeaf(engine, block, ctx, [holeFragment(engine, id, src)], false);
      return;
    case "plain": {
      const value = engine.live.instance(id)!.plain[src.plain]?.values[src.at];
      const [values, listed] = value === undefined ? [[], true] as const : itemsOf(engine, blockAt(engine, block), ctx, value, false);
      fillLeaf(engine, block, ctx, values, listed);
    }
  }
}

/** Runs a plain computation of a template instance: a default, or a spread group. */
export function runPlain(engine: Engine, id: Id, info: StreamInfo, index: number): (NxCanonicalValue | undefined)[] {
  const live = engine.live;
  const made = live.instance(id)!.made;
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
    made, live.scopeRef(id, false), environmentOf(live, atOwn(id), true), made.around, at, made.ns,
    (context) => engine.bodies.run(body, context, engine),
  );
  engine.record(compRef(id, index));
  return plain.kind === "default" ? [value as NxCanonicalValue] : (value as (NxCanonicalValue | undefined)[]);
}

// ------------------------------------------------------------------------------------- components

/**
 * Makes the component instance or the level a placement under `owner` is, after its body and depth
 * checks: a level when `fold` is set, added to `owner` when it is a reserved slot and on a new
 * reserved slot otherwise (D10, *Building*); else a component slot, built into `owner` when it is
 * reserved.
 */
function newComponent(
  engine: Engine,
  owner: Id,
  made: Made | undefined,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  name: string,
  ns: number,
  fold: boolean,
): At {
  const component = declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  if (component.body < 0 || component.isAbstract) {
    fail("nx-ir-component", `Component '${name}' cannot be rendered because it has no body.`);
  }
  const limit = engine.limits.maxComponentDepth;
  if (depthOf(engine.live, owner, "component") >= limit) {
    failLimit(
      { name: "maxComponentDepth", value: limit }, `Component instances nest more than the ${limit} levels maxComponentDepth allows.`,
      contextAt(engine, linked, declaration),
    );
  }
  const live = engine.live;
  let at: At;
  if (fold) {
    const reserved = live.get(owner)?.kind === "reserved";
    const info = engine.statics.levelInfo(linked, declaration, ns);
    // A chain starts on a reserved slot made with its first level, so that the slot never gains a
    // member (speed-up-lean-rows D3); a later level is added to it.
    at = reserved
      ? live.addLevel(owner, made ?? internal("A level has no construction."), info)
      : live.insertReserved(owner, made ?? internal("A level has no construction."), info);
    const id = atId(at);
    // Every level cell the chain may number is below the cell bound (review RF86).
    if (metered) {
      const level = live.level(at)!;
      if (level.cells + level.cellCount > engine.foldBounds.cells) {
        internal("A level's cells pass the cell bound.");
      }
    }
    if (!reserved) {
      number(engine, id, owner);
    }
  } else {
    const id = live.buildInto(owner, {
      id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS, ownGeneration: NEW_GENERATION, levels: undefined,
      kind: "component", made, linked, module: engine.module(linked), declaration, ns, props: NO_SLOT_CELLS, state: NO_SLOT_CELLS, emits: NO_EMITS,
      plain: NO_PLAIN, carried: EMPTY, aliases: NO_ALIASES, body: undefined, held: undefined,
    });
    if (id !== owner) {
      number(engine, id, owner);
    }
    at = atOwn(id);
  }
  adopt(engine, at, owner);
  return at;
}

/**
 * Whether a placement of component `declaration` of `linked` from `fragment` under `owner` folds
 * (D10): its declaration folds, and, when it would start a chain (its owner is no reserved slot),
 * the chain passes none of the per-slot bounds of *References to a level*. The bounds count level
 * 0's captures and computations from the fragment, and the rest from the declaration's walk. A
 * later level is checked again against the cell bound with the cells the levels before it took and
 * its own captures (review RF86): one that does not fit ends the chain as the reserved slot's own
 * part. Exported for the session API test, which drives it with a reserved slot made by hand
 * (review RF92).
 */
export function folds(
  engine: Engine, owner: Id, linked: LinkedModule, declaration: PreparedDeclaration, fragment: Pick<NxFragment, "linked" | "template" | "tnode">,
  captures: number,
): boolean {
  const fold = engine.statics.fold(linked, declaration);
  if (fold === undefined) {
    return false;
  }
  const reserved = engine.live.get(owner);
  if (reserved?.kind === "reserved") {
    const count = levelCount(reserved);
    const last = count === 0 ? undefined : levelAt(reserved, count - 1);
    return cellsFit(engine.foldBounds, last === undefined ? 0 : last.cells + last.cellCount, captures, fold.props);
  }
  const bounds = engine.foldBounds;
  const module = engine.module(fragment.linked);
  if (bounds !== FOLD_BOUNDS) {
    // A session script lowered the bounds, and the statics outlive it: no answer is kept.
    return startsChain(engine, fold, bounds, module, fragment, captures);
  }
  const byNode = ((engine.statics.chainStarts[module] ??= [])[fragment.template] ??= []);
  let known = byNode[fragment.tnode];
  if (known === undefined || known.captures !== captures) {
    known = { captures, folds: startsChain(engine, fold, bounds, module, fragment, captures) };
    byNode[fragment.tnode] = known;
  } else if (metered && known.folds !== startsChain(engine, fold, bounds, module, fragment, captures)) {
    shortcutFailed("A placement's kept answer of whether it starts a chain is not the one it gives.");
  }
  return known.folds;
}

/** Whether a placement that starts a chain folds under `bounds`: level 0's captures and computations from the fragment, the rest from the declaration's walk. */
function startsChain(
  engine: Engine, fold: Fold, bounds: FoldBounds, module: number, fragment: Pick<NxFragment, "template" | "tnode">, captures: number,
): boolean {
  const first = (engine.statics.template(module, fragment.template)?.nodes[fragment.tnode]?.holeCount ?? 0) + 2;
  return fold.levels <= bounds.levels && cellsFit(bounds, 0, captures, fold.props) && first + fold.comps <= bounds.comps;
}

/** The aliases of a component instance that has none: never written. */
const NO_ALIASES: readonly undefined[] = shared([]);
/**
 * The props or state cells of a component instance that has none: never written. (The engine's
 * `NO_CELLS` is a list of cell references, of a computation that read none.)
 */
const NO_SLOT_CELLS: Cell[] = shared([]);
/** The emits of a component instance that has none: never written. */
const NO_EMITS: (NxCanonicalValue | undefined)[] = shared([]);
/**
 * The cell an alias prop keeps in the props, so that a prop's index stays its declaration index: a
 * read of the prop reads the alias's source, so nothing reads or writes it, and every alias shares it.
 */
const ALIASED: Cell = shared(newCell(shared([])));

/** How the template node of the component instance or level `id` gives its props. */
export function propsAt(engine: Engine, id: At): PropHoles | "whole" {
  const made = engine.live.madeAt(id) ?? internal("A component instance has no construction.");
  return engine.propsOf(made.linked, made.template, made.tnode, made.node);
}

/**
 * A fragment that is an authored component: a component instance whose props its construction
 * gives, evaluated in the scope that made the fragment and the environment of its place, with its
 * content left as fragments.
 */
function componentFragment(engine: Engine, owner: Id, fragment: Construction, keyNs: number, ns: number, given: Made | undefined): Placed {
  const image = fragment.linked.module.artifact;
  const entry = image.entry("nodes", fragment.node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component's fragment is no component construction.");
  }
  const name = image.string(entry[2]!);
  const target = resolveReference(fragment.linked, entry[1]!, name);
  const made = given ?? (atLevelBody(engine, owner) ? derivedMade(engine, owner, fragment as NxFragment, keyNs) : undefined)
    ?? madeOf(engine, fragment as NxFragment, keyNs);
  const fold = folds(engine, owner, target.linked, target.declaration, fragment, made.captures.length);
  const id = newComponent(engine, owner, made, target.linked, target.declaration, name, ns, fold);
  const live = engine.live;
  const props = engine.propsOf(fragment.linked, fragment.template, fragment.tnode, fragment.node);
  // The part was made in this call's tree, so it is written in place from here on.
  const part = live.writableComponentAt(id);
  if (props === "whole") {
    part.plain = noPlain(1);
    setProps(engine, id, runProps(engine, id));
  } else {
    // The holes the construction wrote run first, then each default as its prop is reached, since
    // a default may read the props before it. That is the order of the IR template's hole list.
    const computations = props.holes.length + (props.fixed.length > 0 ? 1 : 0);
    part.plain = noPlain(computations);
    // An expanded placement reads each prop the compiler marked an alias from the cell its hole's
    // node reads: no computation, normalized nowhere.
    const aliases = aliasesOf(engine, id, target.declaration, props, fragment);
    if (aliases !== undefined) {
      part.aliases = aliases;
    }
    for (let index = 0; index < computations; index += 1) {
      if (props.holes[index]?.default !== true && !aliasHole(props, aliases, index)) {
        runProp(engine, id, props, index, true);
      }
    }
    // A list of exactly the props. A default that reads the props before it runs over those, so
    // the instance holds them when one runs.
    const count = props.props.length;
    const cells = count === 0 ? NO_SLOT_CELLS : new Array<Cell>(count);
    for (let prop = 0; prop < count; prop += 1) {
      if (aliases?.[prop] !== undefined) {
        cells[prop] = ALIASED;
        continue;
      }
      const only = onlyHole(props.props[prop]!);
      if (only !== undefined && props.holes[only]?.default === true) {
        part.props = cells.slice(0, prop);
        runProp(engine, id, props, only);
      }
      cells[prop] = newCell(propValue(engine, id, props, prop));
    }
    part.props = cells;
    setEmits(engine, id, props);
  }
  start(engine, id, part);
  return { kind: "component", id: atId(id) };
}

/** Whether hole `hole` of a component's template node gives a prop that is an alias. */
function aliasHole(props: PropHoles, aliases: readonly (CellRef | undefined)[] | undefined, hole: number): boolean {
  if (aliases === undefined) {
    return false;
  }
  for (let prop = 0; prop < aliases.length; prop += 1) {
    if (aliases[prop] !== undefined && onlyHole(props.props[prop]!) === hole) {
      return true;
    }
  }
  return false;
}

/**
 * Runs one computation of a component instance's template node and keeps what it gave: a hole,
 * which is one hole run, or the node's literals and child constructions. In a `build` an exact
 * prop is read from the cells with no run ({@link exactProp}).
 */
export function runProp(engine: Engine, id: At, holes: PropHoles, index: number, build = false): void {
  const live = engine.live;
  const slot = live.componentAt(id) ?? internal("A component instance is gone.");
  const made = slot.made ?? internal("A component instance has no construction.");
  const hole = holes.holes[index];
  // A default that reads the props before it runs over the instance's props.
  const scope = live.scopeRefAt(id, hole !== undefined && hole.default && hole.reads);
  let values: NxCanonicalValue[];
  if (hole === undefined) {
    const body: Body = { what: "fixed", module: made.module, node: made.node, sites: [], nodes: holes.fixed };
    values = engine.run(
      made, scope, environmentOf(live, id, true), made.around, undefined, made.ns, (context) => engine.bodies.run(body, context, engine),
    ) as NxCanonicalValue[];
  } else {
    const at = holeAt(made.module, made.template, holes.first + index);
    engine.meter.holeRun(at);
    // A build reads an exact prop from the cells; a run again (whose value part C3's deferral has
    // found changed) runs the hole's body.
    const mark = build && metered ? engine.checkMark() : undefined;
    const given: { value?: NxCanonicalValue } | undefined = mark !== undefined ? {} : undefined;
    const exact = build ? exactProp(engine, slot, made.linked, holes, index, scope, id, given) : INEXACT;
    if (exact !== INEXACT) {
      if (metered && mark !== undefined) {
        engine.recheck(mark, "props", exact, () => runPropHole(engine, slot, id, index, holes, at, scope), given!.value);
      }
      values = [exact];
      if (recordExact(engine, id, index, values)) {
        return;
      }
    } else {
      values = [runPropHole(engine, slot, id, index, holes, at, scope)];
    }
  }
  engine.record(compRef(atId(id), live.compBase(id) + index));
  const written = live.writableComponentAt(id);
  written.plain[index] = { comp: written.plain[index]!.comp, values };
}

/** The metered check's count of the engine's links before {@link recordExact}'s direct write. */
let linksBefore = 0;

/** Whether {@link recordExact} leaves its computation marked: a fault a test of the metered build plants. */
let exactRecordFault = false;

/**
 * Makes {@link recordExact} mark its computation to be checked where it clears the mark
 * (`$session.setExactRecordFault` of the metered build), so that a test can show that its check
 * reads the direct write before `Engine.record` runs over it. The guarded build holds none of it.
 */
export function setExactRecordFault(on: boolean): void {
  exactRecordFault = on;
}

/**
 * Writes the record of exact prop `index` of component part `id`, built just now, directly, with
 * the value it gave: what {@link Engine.record} and the write after it in {@link runProp} leave for
 * a computation that starts with the empty record and read cells alone (speed-up-lean-rows D4,
 * conditional). Its readers are joined and its mark cleared; with no input it links nothing.
 * Returns false, writing nothing, where that does not hold. The metered build under
 * `shortcutCheck` holds the result to `Engine.record`'s.
 */
function recordExact(engine: Engine, id: At, index: number, values: NxCanonicalValue[]): boolean {
  const live = engine.live;
  const reads = engine.reads;
  const written = live.writableComponentAt(id);
  const plain = written.plain[index];
  if (plain === undefined || plain.comp !== NO_COMP || reads.inputs.length > 0 || reads.overridden || reads.captured) {
    return false;
  }
  const at = compRef(atId(id), live.compBase(id) + index);
  if (metered && shortcutCheck.on) {
    // The check's links are counted before the direct write, so that a link it added would be seen.
    linksBefore = engine.links.length;
  }
  const comp = live.newRecord(at, reads.cells, reads.inputs, live.kept.revision);
  if (metered && exactRecordFault) {
    engine.tables.mark(live, at, Mark.check);
  } else {
    engine.tables.clearMark(at);
  }
  written.plain[index] = { comp, values };
  if (metered && shortcutCheck.on) {
    checkExactRecord(engine, id, index, at, plain, reads.cells, linksBefore);
  }
  return true;
}

/**
 * In the metered build, fails unless what {@link recordExact} wrote at `at` holds by itself and is
 * what `Engine.record` writes from the state before it; and counts it. The direct write is read
 * first, before anything runs that could repair it: its mark is clear, each cell read lists the
 * computation among its readers, and no link was added since `links` was counted before it. Then
 * `Engine.record` runs from that state, with `before`, the plain computation the direct write
 * replaced, put back, and its record, links and readers are compared with the direct write's.
 * The direct write stands after.
 */
const checkExactRecord = metered ? function checkExactRecord(
  engine: Engine, id: At, index: number, at: CompRef, before: Plain, cells: readonly CellRef[], links: number,
): void {
  const live = engine.live;
  const directPlain = live.writableComponentAt(id).plain[index]!;
  const direct = live.compOf(at);
  const readersOf = (): CompRef[][] => cells.map((cell) => refsSorted(live.cell(cell)?.readers ?? NO_READERS));
  const directReaders = readersOf();
  if (engine.tables.markOf(at) !== Mark.clean) {
    shortcutFailed("An exact prop's record written directly leaves its computation marked.");
  }
  if (engine.links.length !== links) {
    shortcutFailed("An exact prop's record written directly added a link.");
  }
  if (directReaders.some((readers) => !readers.includes(at))) {
    shortcutFailed("An exact prop's record written directly is missing from a cell's readers.");
  }
  live.writableComponentAt(id).plain[index] = before;
  engine.record(at);
  const differs = differenceOf(direct, live.compOf(at), "record") ?? differenceOf(directReaders, readersOf(), "readers");
  const linked = engine.links.length !== links;
  live.writableComponentAt(id).plain[index] = directPlain;
  if (differs !== undefined || linked) {
    shortcutFailed(`An exact prop's record written directly is not Engine.record's: ${differs ?? "its links"} differ.`);
  }
  shortcutCheck.exactRecords += 1;
} : undefined!;

/** The readers of a cell that is gone. */
const NO_READERS: Refs = [];

/** The run of prop hole `index` of component `id`, at `at`, in `scope`. */
function runPropHole(
  engine: Engine, slot: ComponentPart, id: At, index: number, holes: PropHoles, at: Site, scope: ScopeRef,
): NxCanonicalValue {
  const made = slot.made ?? internal("A component instance has no construction.");
  const body: Body = {
    what: "prop", module: made.module, node: made.node, sites: [at], holes, index, construction: made.node,
    target: { linked: slot.linked, declaration: slot.declaration },
  };
  return engine.run(
    made, scope, environmentOf(engine.live, id, true), made.around, at, made.ns, (context) => engine.bodies.run(body, context, engine),
  ) as NxCanonicalValue;
}

/**
 * The value of prop hole `index` of component `id` read from the cells of its scope with no run,
 * as an exact leaf or value entry is (`static-reads.ts`), or {@link INEXACT}: only for a hole that
 * is the one part of a prop that is no content, whose node is an exact read giving a boolean, a
 * number or a string, normalized as the run normalizes it. The caller has charged the hole run.
 * Under the metered build's check, `given` is given the value read before it was normalized.
 */
function exactProp(
  engine: Engine, slot: ComponentPart, linked: LinkedModule, holes: PropHoles, index: number, scope: ScopeRef, id: At,
  given?: { value?: NxCanonicalValue },
): NxCanonicalValue | typeof INEXACT {
  const hole = holes.holes[index]!;
  if (engine.bodies !== irBodies || hole.default || hole.node === NX_IR_NONE || "emit" in hole.target) {
    return INEXACT;
  }
  const prop = hole.target.prop;
  const parts = holes.props[prop];
  if (parts === undefined || parts.content || onlyHole(parts) !== index) {
    return INEXACT;
  }
  const read = engine.statics.exact(linked, hole.node);
  if (read === undefined) {
    return INEXACT;
  }
  const value = engine.exact(read, scope, id, true);
  const type = typeof value;
  if (type !== "boolean" && type !== "number" && type !== "string") {
    // The hole is run after all, so it was no exact read: `exact` counted it.
    if (metered && value !== INEXACT) {
      engine.exactReads -= 1;
    }
    return INEXACT;
  }
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const at: FieldRef = { linked: slot.linked, declaration: slot.declaration, fields: component.props, field: prop, props: true };
  if (metered && given !== undefined) {
    given.value = value as NxCanonicalValue;
  }
  return normalized(engine, at, false, value as NxCanonicalValue);
}

/** The value of prop `prop` of a component instance, from what the computations of its template node gave. */
export function propValue(engine: Engine, id: At, holes: PropHoles, prop: number): NxCanonicalValue {
  const slot = engine.live.componentAt(id) ?? internal("A component instance is gone.");
  const parts = holes.props[prop] ?? internal("A component's template node has no such prop.");
  const only = onlyHole(parts);
  if (only !== undefined) {
    return slot.plain[only]?.values[0] ?? [];
  }
  const given = (index: number, at: number): NxCanonicalValue => slot.plain[index]?.values[at] ?? [];
  const values = parts.parts.map((part) => ("hole" in part ? given(part.hole, 0) : given(holes.holes.length, part.fixed)));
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

/** Binds each emit of a component instance to the handler its hole gave. */
export function setEmits(engine: Engine, id: At, holes: PropHoles): void {
  const slot = engine.live.writableComponentAt(id);
  slot.emits = holes.emits.length === 0 ? NO_EMITS : holes.emits.map((hole) => {
    const given = hole === undefined ? undefined : slot.plain[hole]?.values[0];
    return given !== undefined && isActionHandler(given) ? given : undefined;
  });
}

/**
 * Runs the one computation of a component instance's template node whose props are one evaluation:
 * its construction, which gives the descriptor whose fields are the props. Each hole of the node
 * is one hole run.
 */
export function runProps(engine: Engine, id: At): Record<string, NxCanonicalValue> {
  const live = engine.live;
  const made = live.madeAt(id) ?? internal("A component instance has no construction.");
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
    made, live.scopeRefAt(id, false), environmentOf(live, id, true), made.around, undefined, made.ns,
    (context) => engine.bodies.run(body, context, engine),
  ) as NxCanonicalValue;
  engine.record(compRef(atId(id), live.compBase(id)));
  if (!isObject(value) || value instanceof NxFragment) {
    return internal("A component's construction gave no descriptor.");
  }
  return value;
}

/**
 * Writes a component instance's props, its emits and the layers its descriptor carried from the
 * descriptor's fields. The props of an instance that has some are written as cells are, so their
 * readers run again.
 */
export function setProps(engine: Engine, id: At, descriptor: Record<string, NxCanonicalValue>): void {
  const live = engine.live;
  const slot = live.componentAt(id) ?? internal("A component instance is gone.");
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const first = slot.props.length === 0;
  const given = (name: string): NxCanonicalValue | undefined =>
    (Object.prototype.hasOwnProperty.call(descriptor, name) ? descriptor[name] : undefined);
  if (first) {
    if (component.props.length > 0) {
      live.writableComponentAt(id).props = component.props.map((field) => newCell(given(field.name) ?? []));
    }
  } else {
    component.props.forEach((field, prop) => {
      engine.write(live.propCellRef(id, prop), given(field.name) ?? []);
    });
  }
  const carried = descriptor[environmentField];
  const entries: readonly NxCanonicalValue[] = Array.isArray(carried) ? carried : EMPTY;
  const written = live.writableComponentAt(id);
  written.emits = component.emits.length === 0 ? NO_EMITS : component.emits.map((emit) => {
    const handler = given(`on${emit.name}`);
    return handler !== undefined && isActionHandler(handler) ? handler : undefined;
  });
  const old = written.carried;
  written.carried = entries;
  if (!first && !sameData(old, entries)) {
    engine.markEntries(id, old, entries, false);
  }
}

/**
 * Starts a component instance whose props are set: its state from its defaults, evaluated once and
 * forced at every depth, and its body.
 */
export function start(engine: Engine, id: At, part?: ComponentPart): void {
  const live = engine.live;
  // The caller that just made the part passes it (speed-up-lean-rows D4).
  const slot = part ?? live.componentAt(id) ?? internal("A component instance is gone.");
  const component = slot.declaration.kind;
  if (component.tag !== "component" || component.body < 0) {
    return internal("A component instance has no body.");
  }
  const at = metered ? site(slot.module, SiteKind.component, slot.declaration.index) : NO_SITE;
  engine.meter.component(at);
  const spec: Spec = {
    linked: slot.linked, module: slot.module, declaration: slot.declaration, node: component.body,
    site: nodeSite(slot.module, component.body), within: undefined, body: true, ctx: bodyCtx(slot.ns),
  };
  // The body's position stands named before its content is built, so the state defaults read the
  // environment of the body. A level's body is pending in its reserved slot.
  let below: At;
  if (isLevel(id)) {
    below = atOwn(atId(id));
  } else {
    live.setChild(atId(id), PENDING);
    below = atOwn(PENDING);
  }
  // The state's defaults are evaluated once: what they read is no record of any computation. A
  // component that declares none (an expanded placement) has nothing to evaluate, and its run
  // would charge nothing and read nothing, so it is skipped.
  let state: readonly NxCanonicalValue[] = NO_STATE_VALUES;
  if (component.state.length > 0) {
    const body: Body = { what: "state", module: slot.module, node: NX_IR_NONE, sites: [], component: slot.declaration };
    state = engine.run(
      { linked: slot.linked, declaration: slot.declaration, node: component.body }, live.scopeRefAt(id, true),
      environmentUnder(live, id, below), EMPTY, at, slot.ns, (context) => engine.bodies.run(body, context, engine),
    ) as NxCanonicalValue[];
  }
  const seeded = engine.seeded(id, state) ?? state;
  if (seeded.length > 0 && !isLevel(id)) {
    live.writableComponent(atId(id)).state = seeded.map(newCell);
  }
  buildPosition(engine, id, spec, fill, isLevel(id) ? slot as LevelSlot : undefined);
}

/** The context of a component's body position, one per namespace: a body has no field and no result. */
const bodyCtxs: Ctx[] = [];

/** The context of a component's body position at namespace `ns`, shared by every body there. */
function bodyCtx(ns: number): Ctx {
  return bodyCtxs[ns] ??= { hint: DECLARED_ANY, ns, field: undefined, result: undefined, items: false };
}

/**
 * The state values of a component that declares none: never written. (The engine's `NO_STATE` is
 * the walked state of a scope with none.)
 */
const NO_STATE_VALUES: NxCanonicalValue[] = shared([]);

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
 * that never change and the handlers it binds for emits as its emit table, in the environment of
 * its place with the descriptor's `$env` entries inside it. The descriptor may be a host's, so its
 * props are normalized as a component's props are at the boundary and its `$env` entries are
 * checked to be this program's.
 */
function descriptor(engine: Engine, owner: Id, record: Record<string, NxCanonicalValue>, name: string, ns: number): Placed {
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
  const environment = [...environmentOf(engine.live, atOwn(owner), true), ...(Array.isArray(carried) ? carried : [])];
  const path = `${name} props`;
  const supplied: Record<string, NxCanonicalValue> = {};
  for (const [field, value] of Object.entries(record)) {
    if (field !== environmentField && field !== "$type") {
      supplied[field] = value;
    }
  }
  // An `ActionHandler` record names a handler only through a parent instance, and a descriptor
  // placed as data has none. A handler the descriptor's construction bound for an emit stays bound:
  // it runs against the instance whose body wrote it, as it would with the construction placed
  // where it is written.
  const resolved = resolveParentHandlersInProps(supplied, undefined, path);
  const { fields } = splitHandlerProperties(linked, declaration, resolved, path);
  const frame: NxCanonicalValue[] = [];
  engine.outside(() =>
    engine.inEnvironment(context, node, environment, EMPTY, () =>
      normalizeFields(engine.program, linked, declaration, component.props, fields, frame, path, false, engine.evaluation)));
  const id = newComponent(engine, owner, undefined, linked, declaration, name, ns, false);
  const slot = engine.live.writableComponent(atId(id));
  slot.props = component.props.map((_, index) => newCell(frame[index] ?? []));
  slot.carried = Array.isArray(carried) ? carried : EMPTY;
  slot.emits = component.emits.length === 0 ? NO_EMITS : component.emits.map((emit) => {
    const handler = resolved[`on${emit.name}`];
    return handler !== undefined && isActionHandler(handler) ? handler : undefined;
  });
  start(engine, id);
  return { kind: "component", id: atId(id) };
}

// ------------------------------------------------------------------------------------------- root

/** The root function's parameters bound from the host's arguments, as cells by slot. */
export function rootArguments(engine: Engine, found: PreparedDeclaration, args: NxHostRecord): (readonly [number, Cell])[] {
  const entry = engine.program.entry;
  const module = engine.module(entry);
  const at = metered ? site(module, SiteKind.function, found.index) : NO_SITE;
  const outer = metered ? engine.meter.enter(at) : undefined;
  let frame: NxCanonicalValue[];
  try {
    frame = engine.bodies.run(
      { what: "arguments", module, node: NX_IR_NONE, sites: [], function: found, arguments: args }, contextAt(engine, entry, found), engine,
    ) as NxCanonicalValue[];
  } finally {
    if (outer !== undefined) {
      engine.meter.enter(outer);
    }
  }
  const cells: (readonly [number, Cell])[] = [];
  frame.forEach((value, slot) => {
    if (value !== undefined) {
      cells.push([slot, newCell(value)]);
    }
  });
  return cells;
}

/** The props of the root component normalized from the host's arguments, by prop. */
export function rootProps(engine: Engine, root: string, component: PreparedDeclaration, args: NxHostRecord): NxCanonicalValue[] {
  const kind = component.kind;
  if (kind.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const entry = engine.program.entry;
  const path = `${root} props`;
  const read = withoutEnvironment(readHostRecord(args, path));
  const { fields } = splitHandlerProperties(entry, component, resolveParentHandlersInProps(read, undefined, path), path);
  const frame: NxCanonicalValue[] = [];
  normalizeFields(engine.program, entry, component, kind.props, fields, frame, path, false, engine.evaluation);
  return kind.props.map((_, index) => frame[index] ?? []);
}

/** The whole value of the root's content. */
export function rootValue(engine: Engine): Sv {
  const live = engine.live;
  const child = live.root.child;
  // The root component, which is no construction held at the root's position.
  const component = live.component(child);
  const body = component !== undefined && component.held === undefined ? component.body : child;
  return body === undefined ? SV_EMPTY : compose(engine, body);
}

/**
 * Builds the root entrypoint `root` of the entry module with `args` by name, and writes the op
 * that makes its content the root.
 */
export function buildRoot(engine: Engine, root: string, args: NxHostRecord): void {
  const program = engine.program;
  const entry = program.entry;
  const live = engine.live;
  const ctx: Ctx = { hint: DECLARED_ANY, ns: Namespace.html, field: undefined, result: undefined, items: false };
  const module = engine.module(entry);
  const found = program.functionEntrypoints.get(root);
  const component = program.componentEntrypoints.get(root);
  if (found !== undefined && found.kind.tag === "function") {
    const at = metered ? site(module, SiteKind.function, found.index) : NO_SITE;
    live.writableRoot.args = rootArguments(engine, found, args);
    buildPosition(engine, atOwn(ROOT), {
      linked: entry, module, declaration: found, node: found.kind.body, site: nodeSite(module, found.kind.body), within: at, body: true,
      ctx: { ...ctx, result: { linked: entry, declaration: found } },
    }, fill);
  } else if (component !== undefined && component.kind.tag === "component") {
    const props = rootProps(engine, root, component, args);
    const id = atId(newComponent(engine, ROOT, undefined, entry, component, root, Namespace.html, false));
    live.writableComponent(id).props = props.map(newCell);
    live.writableRoot.child = id;
    start(engine, atOwn(id));
  } else {
    fail("nx-ir-missing-entrypoint", `Root entrypoint '${root}' was not found.`);
  }
  engine.emit({ op: "root", value: rootValue(engine) });
}
