/**
 * The lean live tree (`add-lean-live-tree`), as the Rust session's `lean.rs` builds it:
 * constructions held directly at a block position, value entries for the holes the compiler marked
 * scalar, and the props of an expanded placement that are aliases of the cell their hole reads.
 *
 * <para>A construction alone at a block position (a row body that is one `tr`, a component's body
 * that is one element) is the position's content: its template instance or component instance is
 * the parent's child, with no leaf between. The leaf's computation, which made the fragment and
 * watched the provide scopes around the position, is kept on the held slot, so what follows a
 * change of those scopes is what the leaf's run did.</para>
 *
 * <para>A value entry is a hole's computation kept in its template instance, which writes the op
 * the block or leaf it stands for would have written: one `SET` of a value hole's field, including
 * when an `if` inside it changes branch, and one `LIST_SET` of an items hole's position.</para>
 */

import { NxFragment } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import { NX_IR_NONE, admitsEmpty, fail, nodeKinds, type PreparedDeclaration } from "../image.js";
import type { LinkedModule } from "../link.js";
import { irBodies } from "./bodies.js";
import { SV_ABSENT, SV_EMPTY, type Sv } from "./commit.js";
import { Class, internal, onlyHole, sameData, sameWritten, type Engine, type HoleInfo, type PropHoles, type Reads, type StreamInfo } from "./engine.js";
import { carry, keptMade, listOps, release, type Change } from "./flush.js";
import { compRef } from "./journal.js";
import {
  partPropCount, partAliasCount, BODY, creatorAt, CellKind, ENTRY, NO_COMP, type Census, type Live, NO_ENTRIES, PENDING, aroundOf, aroundUnder, atId, atOf, atOwn, cellRef, entryOf, environmentOf,
  environmentUnder, isLevel, levelOf, sameScope, scopeAtPlace, scopeAt, type At, type CellRef, type Ctx, type Held, type Id, type LevelSlot, type Made, type Placed, type ScopeRef, type ValueEntry,
} from "./live.js";
import { NO_SITE, holeSite, type Site } from "./meter.js";
import { fillLeaf, holeCtx, holdPlaced, itemsOf, newBlock, place, placeBody, type Spec } from "./place.js";
import { INEXACT } from "./static-reads.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** The code of a value entry whose value is not one scalar. */
const SCALAR = "nx-ir-templates-scalar";

// ---------------------------------------------------------------------------- held constructions

/**
 * Whether the content of block position `spec` is a construction held directly: its node is a
 * construction whose derivation is a stream template or an authored component.
 */
function holdsDirectly(engine: Engine, spec: Spec): boolean {
  if (spec.node === NX_IR_NONE || engine.statics.classOf(spec.module, spec.node) !== Class.lazy) {
    return false;
  }
  switch (spec.linked.module.artifact.entry("nodes", spec.node)[0]) {
    case nodeKinds.element:
    case nodeKinds.component:
    case nodeKinds.record:
    case nodeKinds.unionCase:
      return true;
    default:
      return false;
  }
}

/**
 * Builds block position `spec` under `parent`, which names its content: the construction held there
 * directly, or a block. The parent names the content before what it holds is built, so that content
 * reads the environment of the position. A level's body position is built into the level's
 * reserved slot, as the next level or the slot's own part (D10).
 */
export function buildPosition(engine: Engine, parent: At, spec: Spec, fill: (engine: Engine, id: Id) => void, level?: LevelSlot): Id {
  const live = engine.live;
  const owner = atId(parent);
  // Whether the parent is an own part that names its content.
  const names = !isLevel(parent);
  if (!holdsDirectly(engine, spec)) {
    const block = newBlock(engine, owner, spec);
    if (names) {
      live.setChild(owner, block);
    }
    fill(engine, block);
    return block;
  }
  // The content of a level's body stands pending in the reserved slot, which the walks read as
  // that level's body.
  let below: At;
  if (names) {
    live.setChild(owner, PENDING);
    below = atOwn(PENDING);
  } else {
    below = atOwn(owner);
  }
  const within = spec.within ?? spec.site;
  if (!names) {
    // A level's body: once a held construction there gave its derived `Made`, every later one is
    // placed from it, with no fragment (D10, *The `Made` each level keeps*).
    // `start` passes the level it built the body of.
    const body = (level ?? live.level(parent) ?? internal("A level is gone.")).info.body;
    const mark = metered && body !== undefined ? engine.checkMark() : undefined;
    if (
      body !== undefined && body.node === spec.node && body.linked === spec.linked && engine.bodies === irBodies
      && engine.heldBody(spec.linked, spec.node, parent, below)
    ) {
      return holdBody(engine, parent, owner, spec, within, body, below, mark);
    }
  }
  const value = runHeld(engine, parent, below, spec.linked, spec.declaration, spec.node, spec.ctx, within);
  const reads = engine.reads;
  const [values, listed] = itemsOf(engine, { id: owner, level: levelOf(parent), linked: spec.linked, declaration: spec.declaration }, spec.ctx, value, true);
  const only = values.length === 1 ? values[0] : undefined;
  if (!(only instanceof NxFragment) || engine.module(only.linked) !== spec.module || only.node !== spec.node) {
    // What a construction gave when it is evaluated whole, as inside a forcing: a leaf, as it was before.
    const block = newBlock(engine, owner, spec);
    if (names) {
      live.setChild(owner, block);
    }
    engine.reads = reads;
    engine.record(compRef(block, 0));
    fillLeaf(engine, block, spec.ctx, values, listed);
    return block;
  }
  // The leaf counted its one item before placing it.
  engine.countItems(1);
  // A fragment the position's `Made` gives again is not kept, and a record alike in every field is shared.
  const held: Held = plainHeld(only, spec.ctx.ns)
    ? engine.shareHeld({ comp: NO_COMP, value: undefined, ctx: spec.ctx, listed, within, linked: spec.linked, declaration: spec.declaration })
    : { comp: NO_COMP, value: only, ctx: spec.ctx, listed, within, linked: spec.linked, declaration: spec.declaration };
  engine.holding = { parent, held };
  let placed: Placed;
  let unclaimed: boolean;
  try {
    placed = place(engine, owner, only, spec.ctx.hint, spec.ctx.ns);
  } finally {
    unclaimed = engine.holding !== undefined;
    engine.holding = undefined;
  }
  if (unclaimed || (placed.kind !== "instance" && placed.kind !== "component")) {
    return internal("A construction held directly made no slot of its own.");
  }
  const holder = names ? live.outer(placed.id) : live.position(placed.id, levelOf(parent) + 1);
  const at = live.heldCompAt(holder) ?? internal("A slot held directly holds no computation.");
  engine.reads = reads;
  engine.record(at);
  if (metered && held.value === undefined) {
    sameRebuilt(heldValue(live, holder), only);
  }
  return placed.id;
}

/**
 * Places the construction held at the body position of level `parent` of `owner` from its derived
 * `Made`, `body`: what {@link buildPosition} does with the fragment that `Made` gives, which the
 * leaf's run would make with no run, read nothing for and keep none of, at a position that is no list.
 */
function holdBody(
  engine: Engine, parent: At, owner: Id, spec: Spec, within: Site | undefined, body: Made, below: At,
  mark: { readonly memo: unknown; readonly reads: Reads } | undefined,
): Id {
  const live = engine.live;
  if (metered) {
    // The metered build checks the shortcut as `runHeld` checks a fragment made with no run: the
    // leaf's run gives the fragment `body` gives at this position, with the same reads and kept
    // results (review RF73), and counts it among the held fragments made with no run.
    engine.heldFragments += 1;
    if (mark !== undefined) {
      const scope = live.scopeRefAt(parent, true);
      const made = madeFragment(body, body.creator === BODY ? scope : body.creator);
      engine.recheck(mark, "fragments", made, () =>
        runLeaf(engine, parent, below, scope, aroundUnder(live, parent, below), spec.linked, spec.declaration, spec.node, spec.ctx, within));
    }
  }
  const reads = engine.reads;
  engine.countItems(1);
  const held = engine.shareHeld({ comp: NO_COMP, value: undefined, ctx: spec.ctx, listed: false, within, linked: spec.linked, declaration: spec.declaration });
  engine.holding = { parent, held };
  let placed: Placed;
  let unclaimed: boolean;
  try {
    placed = placeBody(engine, owner, body, spec.ctx.ns);
  } finally {
    unclaimed = engine.holding !== undefined;
    engine.holding = undefined;
  }
  if (unclaimed || (placed.kind !== "instance" && placed.kind !== "component")) {
    return internal("A construction held directly made no slot of its own.");
  }
  const at = live.heldCompAt(live.position(placed.id, levelOf(parent) + 1)) ?? internal("A slot held directly holds no computation.");
  engine.reads = reads;
  engine.record(at);
  return placed.id;
}

/** The metered build's check that a fragment made again from a position's `Made` is the one the position was given. */
function sameRebuilt(rebuilt: NxCanonicalValue | undefined, given: NxFragment): void {
  const made = rebuilt as unknown;
  const same = made instanceof NxFragment && made.linked === given.linked && made.declaration === given.declaration && made.depth === given.depth
    && made.node === given.node && made.template === given.template && made.tnode === given.tnode && made.typeName === given.typeName
    && made.isData === given.isData && made.frame.length === given.frame.length && sameWritten(made.around, given.around)
    && sameWritten(made.environment, given.environment) && made.stamps.length === given.stamps.length && made.ns === given.ns
    && made.deferred === given.deferred && sameScope(made.scope as ScopeRef | undefined, given.scope as ScopeRef | undefined)
    && made.through === given.through;
  if (!same) {
    internal("A held position's fragment made again is not the one it was given.");
  }
}

/** Makes `at`, a level or an own part just made under `owner`, the content held directly at the position the engine is building under `owner`, when it is building one. */
export function adopt(engine: Engine, at: At, owner: Id): void {
  const holding = engine.holding;
  if (holding === undefined || atId(holding.parent) !== owner) {
    return;
  }
  engine.holding = undefined;
  const live = engine.live;
  live.setHeld(at, holding.held);
  if (!isLevel(holding.parent)) {
    live.setChild(owner, atId(at));
  }
}

/**
 * Runs the computation of a construction held under `parent`, whose content is `below`: the leaf's
 * run, which makes the construction's fragment and charges nothing.
 */
function runHeld(
  engine: Engine, parent: At, below: At, linked: LinkedModule, declaration: PreparedDeclaration, node: number, ctx: Ctx,
  within: Site | undefined,
): NxCanonicalValue {
  const live = engine.live;
  const scope = isLevel(parent) ? live.scopeRefAt(parent, true) : scopeAt(live, atId(parent));
  const around = aroundUnder(live, parent, below);
  // The leaf's run evaluates the construction, which makes its fragment and reads nothing: made
  // here with no run where ordinary evaluation would make the same.
  if (engine.bodies === irBodies) {
    const mark = metered ? engine.checkMark() : undefined;
    const made = engine.heldFragment(scope, linked, declaration, node, parent, below, around, ctx.ns);
    if (made !== INEXACT) {
      if (metered && mark !== undefined) {
        engine.recheck(mark, "fragments", made, () => runLeaf(engine, parent, below, scope, around, linked, declaration, node, ctx, within));
      }
      return made;
    }
  }
  return runLeaf(engine, parent, below, scope, around, linked, declaration, node, ctx, within);
}

/** The leaf's run of {@link runHeld}. */
function runLeaf(
  engine: Engine, parent: At, below: At, scope: ScopeRef, around: readonly NxCanonicalValue[], linked: LinkedModule,
  declaration: PreparedDeclaration, node: number, ctx: Ctx, within: Site | undefined,
): NxCanonicalValue {
  const module = engine.module(linked);
  return engine.run(
    { linked, declaration, node }, scope, environmentUnder(engine.live, parent, below), around,
    within, ctx.ns, (context) => engine.bodies.run({ what: "leaf", module, node, sites: [] }, context, engine),
  ) as NxCanonicalValue;
}

/**
 * Runs again the computation of held position `at`, a level or an own part, marked because a
 * provide scope around its position changed: the new fragment's around and stamps are carried to
 * it, as the leaf's run carried them to the instance it kept.
 */
export function rerunHeld(engine: Engine, at: At): void {
  const live = engine.live;
  const parent = live.up(at);
  const made = live.madeAt(at);
  const held = live.heldAt(at);
  const comp = live.heldCompAt(at);
  if (parent === undefined || made === undefined || held === undefined || comp === undefined) {
    return internal("A slot held directly is gone.");
  }
  const value = runHeld(engine, parent, at, made.linked, made.declaration, made.node, held.ctx, held.within);
  engine.record(comp);
  const [values, listed] = itemsOf(
    engine, { id: atId(parent), level: levelOf(parent), linked: held.linked, declaration: held.declaration }, held.ctx, value, true,
  );
  const fragment = values.length === 1 ? values[0] : undefined;
  if (!(fragment instanceof NxFragment)) {
    return internal("A construction held directly gave no fragment.");
  }
  if (!keptMade(engine, at, fragment, held.ctx.ns)) {
    return internal("A construction held directly gave the fragment of another place.");
  }
  carry(engine, at, fragment);
  const after = engine.live.heldAt(at);
  if (after !== undefined) {
    engine.live.setHeld(at, { ...after, value: plainHeld(fragment, held.ctx.ns) ? undefined : fragment, listed });
  }
}

/**
 * Whether `fragment`, held at a position of namespace `ns`, is the one {@link heldValue} makes
 * again from the `Made` its placement keeps, so the position need not keep it: a held construction's
 * fragment, made with no run (`Engine.heldFragment`), with call depth 0, no deferred node, no
 * capture and no stamp. Its `Made` is made from it (or derived where it gives the same) and holds
 * the rest: the template, the creator, the around and the data environment.
 */
function plainHeld(fragment: NxFragment, ns: number): boolean {
  return fragment.depth === 0 && fragment.deferred === undefined && fragment.through && fragment.frame.length === 0
    && fragment.stamps.length === 0 && fragment.ns === (fragment.tnode !== 0 ? ns : undefined);
}

/**
 * The fragment held at position `at`, a level or an own part: the one its held record keeps, or the
 * one its `Made` gives again ({@link plainHeld}), with call depth 0 and no deferred node, as every
 * held construction's fragment has.
 */
export function heldValue(live: Live, at: At): NxCanonicalValue | undefined {
  const held = live.heldAt(at);
  if (held === undefined || held.value !== undefined) {
    return held?.value;
  }
  const made = live.madeAt(at) ?? internal("A held position has no construction.");
  return madeFragment(made, creatorAt(live, at, made));
}

/** The fragment `made` gives again with `creator` as its scope ({@link heldValue}). */
function madeFragment(made: Made, creator: ScopeRef | undefined): NxCanonicalValue {
  const image = made.linked.module.artifact;
  const entry = image.entry("nodes", made.node);
  const typeName = entry[0] === nodeKinds.unionCase ? `${image.string(entry[2]!)}.${image.string(entry[3]!)}` : image.string(entry[2]!);
  return new NxFragment(
    made.linked, made.declaration, 0, made.node, made.template, made.tnode, typeName, made.isData, EMPTY_FRAME, made.around, made.environment,
    EMPTY_FRAME, made.tnode !== 0 ? made.ns : undefined, undefined, creator, true,
  ).value;
}

/** The frame and stamps of a fragment made again: empty, as a held construction's. */
const EMPTY_FRAME: readonly NxCanonicalValue[] = [];

// ------------------------------------------------------------------------------------- aliases

/**
 * For each prop of the component placed as `id`, the cell the prop reads as an alias: for an
 * expanded placement, a prop whose one hole the compiler marked an alias reads the cell its hole's
 * node reads. A component that declares state has none. `undefined` when no prop is an alias.
 */
export function aliasesOf(
  engine: Engine, id: At, declaration: PreparedDeclaration, holes: PropHoles, fragment: Pick<NxFragment, "linked">,
): (CellRef | undefined)[] | undefined {
  const slots = aliasSlots(engine, declaration, holes, fragment);
  if (slots.length === 0) {
    return undefined;
  }
  let aliases: (CellRef | undefined)[] | undefined;
  for (const [prop, slot] of slots) {
    const source = originOf(engine, id, slot);
    if (source !== undefined) {
      (aliases ??= holes.props.map(() => undefined))[prop] = source;
    }
  }
  return aliases;
}

/**
 * What {@link aliasesOf} reads of the declaration and the template node alone, found once per node
 * (speed-up-lean-rows D4): each prop whose one hole the compiler marked an alias and whose node
 * reads a slot, with that slot, in prop order. None for a component that declares state.
 */
function aliasSlots(
  engine: Engine, declaration: PreparedDeclaration, holes: PropHoles, fragment: Pick<NxFragment, "linked">,
): readonly (readonly [number, number])[] {
  const known = engine.statics.aliasSlots.get(holes);
  if (known !== undefined) {
    return known;
  }
  const found: (readonly [number, number])[] = [];
  const kind = declaration.kind;
  if (kind.tag === "component" && kind.state.length === 0) {
    const image = fragment.linked.module.artifact;
    holes.props.forEach((parts, prop) => {
      const only = onlyHole(parts);
      const hole = only === undefined ? undefined : holes.holes[only];
      if (hole === undefined || !hole.alias || hole.default || hole.node === NX_IR_NONE) {
        return;
      }
      const entry = image.entry("nodes", hole.node);
      if (entry[0] === nodeKinds.slot) {
        found.push([prop, entry[1]!]);
      }
    });
  }
  const slots = found.length === 0 ? NO_ALIAS_SLOTS : found;
  engine.statics.aliasSlots.set(holes, slots);
  return slots;
}

/** The alias slots of a node that has none. */
const NO_ALIAS_SLOTS: readonly (readonly [number, number])[] = Object.freeze([]);

/**
 * The cell slot `slot` is read from in the construction of the fragment component `id`, a component
 * instance or a level, was placed from: one of its captures, or a cell of the scope that made it.
 */
function originOf(engine: Engine, id: At, slot: number): CellRef | undefined {
  const live = engine.live;
  const made = live.madeAt(id);
  if (made === undefined) {
    return undefined;
  }
  const captured = made.captures.findIndex(([found]) => found === slot);
  if (captured >= 0) {
    return live.captureRef(id, captured);
  }
  const creator = creatorAt(live, id, made);
  if (creator === undefined || !made.through) {
    return undefined;
  }
  let scope: ScopeRef = creator;
  for (;;) {
    const at = scope.id;
    const found = live.get(at);
    if (found === undefined) {
      return undefined;
    }
    const place = atOf(at, scope.level);
    const level = live.level(place);
    if (level !== undefined) {
      if (scope.body) {
        const props = Math.max(partPropCount(level), partAliasCount(level));
        return slot < props ? live.propRef(place, slot) : undefined;
      }
      const held = level.made;
      if (held === undefined) {
        return undefined;
      }
      const index = held.captures.findIndex(([each]) => each === slot);
      if (index >= 0) {
        return live.captureRef(place, index);
      }
      const above = creatorAt(live, place, held);
      if (above === undefined || !held.through) {
        return undefined;
      }
      scope = above;
      continue;
    }
    switch (found.kind) {
      case "root": {
        const index = found.args.findIndex(([held]) => held === slot);
        return index < 0 ? undefined : cellRef(CellKind.arg, 0, index);
      }
      case "realized": {
        const index = found.args.findIndex(([held]) => held === slot);
        return index < 0 ? undefined : cellRef(CellKind.param, at, index);
      }
      case "row":
        if (found.itemSlot === slot) {
          return cellRef(CellKind.item, at, 0);
        }
        if (found.indexSlot === slot) {
          return cellRef(CellKind.index, at, 0);
        }
        if (found.parent === undefined) {
          return undefined;
        }
        scope = scopeAt(live, found.parent);
        break;
      case "block":
      case "reserved":
        return undefined;
      case "component":
      case "instance": {
        if (found.kind === "component" && scope.body) {
          const props = Math.max(found.props.length, partAliasCount(found));
          if (slot < props) {
            return live.propRef(atOwn(at), slot);
          }
          const state = slot - props;
          return state < found.state.length ? cellRef(CellKind.state, at, state) : undefined;
        }
        // The computations of a template node read what its fragment captured, then its creator's scope.
        const held = found.made;
        if (held === undefined) {
          return undefined;
        }
        const index = held.captures.findIndex(([each]) => each === slot);
        if (index >= 0) {
          return cellRef(CellKind.capture, at, index);
        }
        const above = creatorAt(live, atOwn(at), held);
        if (above === undefined || !held.through) {
          return undefined;
        }
        scope = above;
        break;
      }
    }
  }
}

// ------------------------------------------------------------------------------- value entries

/** What one run of a value entry gave: its items, whether the value was a list, and the branches its `if`s took. */
interface EntryRun {
  readonly values: NxCanonicalValue[];
  readonly listed: boolean;
  readonly branches: readonly number[];
}

const NO_BRANCHES: readonly number[] = [];

/** Builds the value entry of stream hole `hole` of template instance `id`. */
export function buildEntry(engine: Engine, id: Id, info: StreamInfo, hole: number, ctx: Ctx): void {
  const live = engine.live;
  const slot = live.writableInstance(id);
  slot.holes.push(ENTRY);
  const entry: ValueEntry = { hole, comp: NO_COMP, value: [], placed: undefined, listed: true, branches: NO_BRANCHES };
  if (slot.entries === NO_ENTRIES) {
    slot.entries = [entry];
  } else {
    slot.entries.push(entry);
  }
  const index = slot.entries.length - 1;
  const run = runEntry(engine, id, info, index, ctx);
  // A new leaf's items are counted together, before any is placed.
  engine.countItems(run.values.length);
  const value = run.values[0];
  const placed = value === undefined ? undefined : placeScalar(engine, info.holes[hole]!, value);
  const written = live.writableInstance(id);
  const found = written.entries[index]!;
  written.entries[index] = {
    hole, comp: found.comp, value: value === undefined ? found.value : value, placed, listed: run.listed, branches: run.branches,
  };
}

/** Places a value entry's one item, which holds no node, and counts its strings. */
function placeScalar(engine: Engine, shape: HoleInfo, value: NxCanonicalValue): Sv {
  const placed = place(engine, ENTRY, value, shape.hint, 0);
  holdPlaced(engine, placed);
  return placed.kind === "inline" ? placed.value : internal("A value entry placed a node.");
}

/**
 * Runs value entry `entry` of instance `id`: one hole run at its hole's site, the hole's node
 * evaluated as ordinary evaluation evaluates it, normalized as a leaf's value is, and checked to be
 * one scalar.
 */
function runEntry(engine: Engine, id: Id, info: StreamInfo, entry: number, ctx: Ctx): EntryRun {
  const live = engine.live;
  const instance = live.instance(id) ?? internal("A template instance is gone.");
  const found = instance.entries[entry] ?? internal("A template instance has no such value entry.");
  const shape = info.holes[found.hole] ?? internal("A stream template has no such hole.");
  const src = shape.src;
  if (src.kind !== "block") {
    return internal("A value entry's hole is no value or items hole.");
  }
  const made = instance.made;
  const site = metered ? holeSite(made.module, made.template, src.hole) : NO_SITE;
  engine.meter.holeRun(site);
  const at = compRef(id, instance.plain.length + entry);
  let value: NxCanonicalValue | typeof INEXACT = INEXACT;
  let branches = NO_BRANCHES;
  const scope = live.scopeRef(id, false);
  if (engine.bodies === irBodies) {
    // An exact read is read from the cells of the scope (`static-reads.ts`), as a leaf's is.
    const exact = engine.statics.exact(made.linked, src.node);
    if (exact !== undefined) {
      value = engine.exact(exact, scope, atOwn(id), true);
    } else {
      const condition = engine.statics.condition(made.linked, src.node);
      if (condition !== undefined) {
        value = exactBranch(engine, condition.read, condition.then, condition.otherwise, made.linked, scope, id);
        if (value !== INEXACT) {
          branches = [taken];
        }
      }
    }
  }
  if (value === INEXACT) {
    const noted: number[] = [];
    value = engine.run(
      made, scope, environmentOf(live, atOwn(id), true), aroundOf(live, atOwn(id), true), site, ctx.ns,
      (context) => engine.bodies.run({ what: "entry", module: made.module, node: src.node, sites: [site], branches: noted }, context, engine),
    ) as NxCanonicalValue;
    branches = noted.length === 0 ? NO_BRANCHES : noted;
  }
  engine.record(at);
  const [values, listed] = itemsOf(engine, { id, linked: made.linked, declaration: made.declaration }, ctx, value, true);
  let scalar = true;
  for (const each of values) {
    const type = typeof each;
    if (type !== "boolean" && type !== "number" && type !== "string" && type !== "bigint") {
      scalar = false;
    }
  }
  const one = values.length === 0 ? !shape.layout : values.length === 1 && !listed;
  if (!scalar || !one) {
    fail(SCALAR, `Template ${made.template} marks hole ${src.hole} scalar, but its value is not one scalar.`);
  }
  return { values, listed, branches };
}

/** The branch the last {@link exactBranch} took. */
let taken = NX_IR_NONE;

/**
 * The value of an `if` whose condition is an exact read and whose branch taken is a literal, read
 * from the cells of the scope with no run, or {@link INEXACT}. It leaves the branch taken in
 * {@link taken}.
 */
function exactBranch(
  engine: Engine, read: Parameters<Engine["exact"]>[0], then: number, otherwise: number | undefined, linked: LinkedModule, scope: ScopeRef,
  id: Id,
): NxCanonicalValue | typeof INEXACT {
  const literal = (node: number | undefined): NxCanonicalValue | typeof INEXACT => {
    if (node === undefined) {
      return [];
    }
    const branch = engine.statics.exact(linked, node);
    return branch === undefined || branch.slots.length > 0 ? INEXACT : branch.run([]);
  };
  // Both branches are literals, or no branch is read without a run.
  const yes = literal(then);
  const no = literal(otherwise);
  if (yes === INEXACT || no === INEXACT) {
    return INEXACT;
  }
  const condition = engine.exact(read, scope, atOwn(id), true);
  if (typeof condition !== "boolean") {
    return INEXACT;
  }
  taken = condition ? then : (otherwise ?? NX_IR_NONE);
  return condition ? yes : no;
}

/**
 * Runs value entry `entry` of instance `id` again, and writes what changed: the ops the if block or
 * leaf it stands for would have written.
 */
export function rerunEntry(engine: Engine, id: Id, info: StreamInfo, entry: number): void {
  const live = engine.live;
  const instance = live.instance(id) ?? internal("A value entry is gone.");
  const old = instance.entries[entry] ?? internal("A value entry is gone.");
  const hole = old.hole;
  const shape = info.holes[hole]!;
  const run = runEntry(engine, id, info, entry, holeCtx(info, hole));
  const next = run.values[0];
  const oldCount = old.placed === undefined ? 0 : 1;
  const newCount = next === undefined ? 0 : 1;
  // A branch that changes rebuilds what the old one held: the if block's one splice, when either holds an item.
  const branched = !sameBranches(old.branches, run.branches);
  const same = old.placed === undefined ? next === undefined : next !== undefined && !branched && sameData(old.value, next);
  let placed = old.placed;
  let value = old.value;
  let change: Change | undefined;
  let dropped: Sv | undefined;
  if (!same) {
    if (next !== undefined) {
      engine.countItems(1);
      const sv = placeScalar(engine, shape, next);
      change = old.placed !== undefined && !branched
        ? { k: "set", at: 0, value: sv }
        : { k: "splice", at: 0, remove: oldCount, insert: [sv] };
      placed = sv;
      value = next;
    } else {
      change = { k: "splice", at: 0, remove: oldCount, insert: [] };
      placed = undefined;
      value = [];
    }
    dropped = old.placed;
  }
  const written = live.writableInstance(id);
  const now = written.entries[entry]!;
  written.entries[entry] = { hole, comp: now.comp, value, placed, listed: run.listed, branches: run.branches };
  const wrote = branched ? oldCount > 0 || newCount > 0 : change !== undefined || old.listed !== run.listed;
  if (wrote) {
    entryChanged(engine, id, info, hole, change);
  }
  if (dropped !== undefined) {
    live.liveItems = Math.max(0, live.liveItems - 1);
    release(engine, dropped);
  }
}

function sameBranches(left: readonly number[], right: readonly number[]): boolean {
  if (left.length !== right.length) {
    return false;
  }
  for (let index = 0; index < left.length; index += 1) {
    if (left[index] !== right[index]) {
      return false;
    }
  }
  return true;
}

/** Writes the op for a change of value entry `hole` of `instance`: its field whole for a value hole, and list ops at its position for an items hole. */
function entryChanged(engine: Engine, instance: Id, info: StreamInfo, hole: number, change: Change | undefined): void {
  const live = engine.live;
  const found = live.instance(instance);
  if (found === undefined) {
    return;
  }
  const shape = info.holes[hole]!;
  let offset = 0;
  const list = shape.list;
  if (list !== undefined) {
    for (let index = 0; index < list.at; index += 1) {
      const each = list.entries[index];
      offset += each === undefined ? 1 : live.holeLen(found, each);
    }
  }
  const stream = info.template.holes[hole];
  if (stream === undefined) {
    return;
  }
  const at = info.offsets[stream.tnode];
  if (at === undefined) {
    return internal("A hole's node has no id.");
  }
  const node = found.base + at;
  engine.touch(node, stream.field);
  if (shape.layout) {
    listOps(engine, node, stream.field, offset, change === undefined ? [] : [change]);
  } else {
    engine.emit({ op: "set", node, field: stream.field, value: entryValue(engine, instance, hole) ?? SV_ABSENT });
  }
}

/** The whole value of stream hole `hole` of `instance` when it is a value entry, as an `INSTANCE` or a `SET` writes it. */
export function entryValue(engine: Engine, instance: Id, hole: number): Sv | undefined {
  const found = engine.live.instance(instance);
  if (found === undefined) {
    return undefined;
  }
  const index = entryOf(found, hole);
  if (index === undefined) {
    return undefined;
  }
  const entry = found.entries[index]!;
  const shape = found.info.holes[hole]!;
  const placed = entry.placed;
  if (shape.layout) {
    return placed === undefined ? SV_EMPTY : { tag: "list", items: [placed] };
  }
  if (placed === undefined) {
    const declared = shape.field?.fields[shape.field.field];
    return declared !== undefined && admitsEmpty(declared.ty) ? SV_ABSENT : SV_EMPTY;
  }
  if (entry.listed) {
    return { tag: "list", items: [placed] };
  }
  return placed.tag !== "list" && placed.tag !== "empty" && shape.wraps ? { tag: "list", items: [placed] } : placed;
}

// --------------------------------------------------------------------------------------- census

/** What the tree holds, by kind: what the scripts of `add-lean-live-tree` check, as the Rust session's `census` counts it. For tests and tools. */
export function censusOf(live: Live): Census {
  const census: Census = {
    root: 0, realized: 0, components: 0, placements: 0, instances: 0, blocks: 0, rows: 0, slots: 0, held: 0, valueEntries: 0,
    propCells: 0, aliases: 0, folded: 0,
  };
  for (const id of live.ids()) {
    const slot = live.get(id)!;
    for (const level of live.levels(id)) {
      census.folded += 1;
      census.held += level.held === undefined ? 0 : 1;
      let aliases = 0;
      for (const alias of level.aliases) {
        if (alias !== undefined) {
          aliases += 1;
        }
      }
      census.aliases += aliases;
      census.propCells += Math.max(0, level.props.length - aliases);
    }
    switch (slot.kind) {
      case "root":
        census.root += 1;
        break;
      case "realized":
        census.realized += 1;
        break;
      case "block":
        census.blocks += 1;
        break;
      case "row":
        census.rows += 1;
        break;
      case "instance":
        census.instances += 1;
        census.held += slot.held === undefined ? 0 : 1;
        census.valueEntries += slot.entries.length;
        break;
      case "component": {
        const kind = slot.declaration.kind;
        if (kind.tag === "component" && kind.state.length > 0) {
          census.components += 1;
        } else {
          census.placements += 1;
        }
        census.held += slot.held === undefined ? 0 : 1;
        let aliases = 0;
        for (const alias of slot.aliases) {
          if (alias !== undefined) {
            aliases += 1;
          }
        }
        census.aliases += aliases;
        census.propCells += Math.max(0, slot.props.length - aliases);
        break;
      }
    }
  }
  census.slots = census.root + census.realized + census.components + census.placements + census.instances + census.blocks + census.rows;
  return census;
}
