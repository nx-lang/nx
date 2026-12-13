/**
 * Dispatch: running a handler against the component instance that owns it, and routing what it
 * returns, as the Rust session's `dispatch.rs` does. An update record of the owner's state patches
 * the state's cells; an action the owner emits goes to the handler bound to that emit, when one
 * is; everything else is an effect for the host.
 */


import type { NxCanonicalValue } from "../host.js";
import { fail, failLimit, type PreparedDeclaration } from "../image.js";
import { declarationKey } from "../link.js";
import { invokeHandler, isActionHandler, isUpdateRecordFor, propsFrame, type ActionHandlerValue } from "../lifecycle.js";
import { NxFragment, forcing, isFunctionReference, normalizeFields, resolveReference, type EvalContext } from "../evaluate.js";
import { internal, type Engine } from "./engine.js";
import { write } from "./flush.js";
import { CellKind, OWN, atId, creatorAt, atOf, atOwn, cellRef, environmentOf, environmentUnder, isLevel, scopeAt, type At, type Id, type ScopeRef } from "./live.js";
import { NO_SITE, SiteKind, site } from "./meter.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** What a handler produced for the host: the component that emitted it, when one did, and the action. */
export type Produced = readonly [string | undefined, NxCanonicalValue];

/** The component instance or the level whose body the computations of `scope` belong to. */
export function ownerOf(engine: Engine, scope: ScopeRef): At | undefined {
  const live = engine.live;
  let at: ScopeRef | undefined = scope;
  while (at !== undefined) {
    if (!live.alive(at)) {
      return undefined;
    }
    if (at.level !== OWN) {
      const place = atOf(at.id, at.level);
      if (at.body) {
        return place;
      }
      const made = live.madeAt(place);
      at = made === undefined ? undefined : creatorAt(live, place, made);
      continue;
    }
    const slot = live.get(at.id);
    switch (slot?.kind) {
      case "component":
        if (at.body) {
          return atOwn(at.id);
        }
        at = slot.made === undefined ? undefined : creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "instance":
        at = creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "row":
        at = slot.parent === undefined ? undefined : scopeAt(live, slot.parent);
        break;
      default:
        return undefined;
    }
  }
  return undefined;
}

/**
 * The realized item whose function body, outside any component, made the scope: where a handler
 * made there runs. `undefined` for any other scope.
 */
export function itemOf(engine: Engine, scope: ScopeRef): Id | undefined {
  const live = engine.live;
  let at: ScopeRef | undefined = scope;
  while (at !== undefined) {
    if (!live.alive(at)) {
      return undefined;
    }
    if (at.level !== OWN) {
      if (at.body) {
        return undefined;
      }
      const place = atOf(at.id, at.level);
      const made = live.madeAt(place);
      at = made === undefined ? undefined : creatorAt(live, place, made);
      continue;
    }
    const slot = live.get(at.id);
    switch (slot?.kind) {
      case "realized":
        return at.id;
      case "component":
        if (at.body) {
          return undefined;
        }
        at = slot.made === undefined ? undefined : creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "instance":
        at = creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "row":
        at = slot.parent === undefined ? undefined : scopeAt(live, slot.parent);
        break;
      default:
        return undefined;
    }
  }
  return undefined;
}

/**
 * Runs `handler` with `action`, and what it returns: a state update patches its owner, an emitted
 * action runs the handler bound to that emit, and anything else is added to `effects`.
 */
export function runHandler(engine: Engine, handler: ActionHandlerValue, action: Readonly<Record<string, NxCanonicalValue>>, depth: number, effects: Produced[]): void {
  const limit = engine.limits.maxCallDepth;
  if (depth > limit) {
    failLimit({ name: "maxCallDepth", value: limit }, `Emits nest more than the ${limit} levels maxCallDepth allows.`);
  }
  const live = engine.live;
  const scope = handler.scope as ScopeRef | undefined;
  const owner = scope === undefined ? undefined : ownerOf(engine, scope);
  const context: EvalContext = {
    program: engine.program, linked: handler.linked, declaration: handler.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
  };
  let owned: { id: At; declaration: PreparedDeclaration; state: Record<string, NxCanonicalValue>; environment: readonly NxCanonicalValue[] } | undefined;
  if (owner !== undefined) {
    const component = live.componentAt(owner) ?? internal("A handler's owner is no component instance.");
    const body = isLevel(owner) ? undefined : live.component(atId(owner))?.body;
    const kind = component.declaration.kind;
    if (kind.tag !== "component") {
      return internal("A component instance names no component.");
    }
    const state: Record<string, NxCanonicalValue> = {};
    kind.state.forEach((field, index) => {
      state[field.name] = component.state[index]?.value ?? [];
    });
    // A level's body is the next level or the slot's own part.
    owned = {
      id: owner, declaration: component.declaration, state,
      environment: isLevel(owner)
        ? environmentUnder(live, owner, atOwn(atId(owner)))
        : body === undefined ? [] : environmentUnder(live, owner, atOwn(body)),
    };
  }
  const ownerSlot = owned === undefined ? undefined : live.componentAt(owned.id)!;
  const at = !metered
    ? NO_SITE
    : ownerSlot !== undefined
      ? site(ownerSlot.module, SiteKind.component, ownerSlot.declaration.index)
      : site(engine.module(handler.linked), SiteKind.function, handler.declaration.index);
  engine.meter.handlerRun(at);
  const outer = engine.meter.enter(at);
  let results: NxCanonicalValue[];
  try {
    const kind = ownerSlot?.declaration.kind;
    const key = ownerSlot === undefined ? undefined : `${ownerSlot.linked.module.identity}::${ownerSlot.declaration.name}`;
    const liveState = owned !== undefined && kind?.tag === "component" && handler.owner === key ? { component: kind, state: owned.state } : undefined;
    // A handler with no owner that a realized item's function body made runs in the environment
    // of the item's position.
    const item = owned !== undefined || scope === undefined ? undefined : itemOf(engine, scope);
    const environment = owned?.environment ?? (item === undefined ? [] : environmentOf(live, live.outer(item), false));
    results = engine.outside(() =>
      forcing(engine.evaluation, () =>
        engine.inEnvironment(context, handler.body, environment, [], () =>
          invokeHandler(engine.program, handler, action, liveState, engine.evaluation))));
  } finally {
    engine.meter.enter(outer);
  }
  for (const result of results) {
    const record = result as Record<string, NxCanonicalValue>;
    if (owned === undefined || ownerSlot === undefined) {
      effects.push([undefined, result]);
      continue;
    }
    const name = ownerSlot.declaration.name;
    const kind = ownerSlot.declaration.kind;
    if (kind.tag !== "component") {
      return internal("A component instance names no component.");
    }
    const stateKey = kind.stateRecord === undefined ? undefined : declarationKey(ownerSlot.linked, kind.stateRecord);
    if (stateKey !== undefined && isUpdateRecordFor(result, engine.program, stateKey)) {
      // A level holds no state: only an own part is patched.
      patch(engine, atId(owned.id), record);
      continue;
    }
    const emitted = kind.emits.findIndex((emit) => {
      try {
        return resolveReference(ownerSlot.linked, emit.action.slot, emit.action.name).declaration.name === record.$type;
      } catch {
        return false;
      }
    });
    const bound = emitted < 0 ? undefined : live.componentAt(owned.id)?.emits[emitted];
    if (bound !== undefined) {
      runHandler(engine, bound as unknown as ActionHandlerValue, record, depth + 1, effects);
    } else {
      effects.push([name, result]);
    }
  }
}

/** Writes the fields an update record names to the state cells of component instance `id`. */
function patch(engine: Engine, id: Id, update: Readonly<Record<string, NxCanonicalValue>>): void {
  const live = engine.live;
  const component = live.component(id) ?? internal("A patched component instance is gone.");
  const kind = component.declaration.kind;
  if (kind.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const name = component.declaration.name;
  const merged: Record<string, NxCanonicalValue> = {};
  kind.state.forEach((field, index) => {
    merged[field.name] = component.state[index]?.value ?? [];
  });
  const given = Object.keys(update).filter((key) => key !== "$type");
  for (const key of given) {
    if (!kind.state.some((field) => field.name === key)) {
      fail("nx-ir-state-field", `Unknown ${name} state field '${key}'.`);
    }
    merged[key] = update[key]!;
  }
  const next = engine.outside(() =>
    normalizeFields(
      engine.program, component.linked, component.declaration, kind.state, merged, propsFrame(kind), `${name} state`, true,
      engine.evaluation,
    ));
  // Only a field the patch supplies can have changed.
  const levels = new Map<object, number>();
  for (const key of given) {
    levelsOf(next[key] ?? [], 1, levels);
  }
  kind.state.forEach((field, position) => {
    if (given.includes(field.name)) {
      write(engine, cellRef(CellKind.state, id, position), next[field.name] ?? []);
    }
  });
}

/**
 * How deeply a value of component state may nest, a handler's capture counting as a level: the Rust
 * runtime's bound.
 */
export const MAX_VALUE_NESTING = 256;

/**
 * How many levels `value` nests, itself included, having checked that none of them is past
 * {@link MAX_VALUE_NESTING} when `value` sits at `depth`: the Rust session's `Depths::check`, with
 * its failure. A handler patches state one level deeper at a time, and nothing else bounds how
 * deep the state of a long-lived session grows.
 *
 * <para>`levels` remembers, for one patch, what each list, record and handler was found to nest,
 * so a value that holds another twice is walked once and not as the tree it unfolds to. A fragment
 * is one level, as it is in Rust.</para>
 */
function levelsOf(value: unknown, depth: number, levels: Map<object, number>): number {
  if (depth > MAX_VALUE_NESTING) {
    failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
  }
  if (typeof value !== "object" || value === null || value instanceof NxFragment || isFunctionReference(value)) {
    return 1;
  }
  // A record of primitives is the item of most lists. It is not remembered: what walking its fields
  // gives is known without the walk, two levels and a field one level below it, or one level when
  // it has no field.
  if (!Array.isArray(value) && !isActionHandler(value)) {
    let flat = true;
    let fields = false;
    for (const key in value) {
      const part = (value as Record<string, unknown>)[key];
      if (typeof part === "object" && part !== null) {
        flat = false;
        break;
      }
      // A record's type name is no value of it.
      fields ||= key !== "$type";
    }
    if (flat) {
      if (!fields) {
        return 1;
      }
      if (depth + 1 > MAX_VALUE_NESTING) {
        failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
      }
      return 2;
    }
  }
  const known = levels.get(value);
  if (known !== undefined) {
    if (depth + known - 1 > MAX_VALUE_NESTING) {
      failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
    }
    return known;
  }
  let below = 0;
  const under = (part: unknown): void => {
    below = Math.max(below, levelsOf(part, depth + 1, levels));
  };
  if (Array.isArray(value)) {
    value.forEach(under);
  } else if (isActionHandler(value)) {
    for (const captured of value.captured) {
      if (captured !== undefined) {
        under(captured);
      }
    }
    if (value.environment !== undefined) {
      under(value.environment);
    }
  } else {
    for (const key in value) {
      // A record's type name is no value of it.
      if (key !== "$type") {
        under((value as Record<string, unknown>)[key]);
      }
    }
  }
  levels.set(value, below + 1);
  return below + 1;
}


