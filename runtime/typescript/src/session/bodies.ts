/**
 * The bodies the template engine runs: every computation of a build that evaluates an IR node.
 *
 * <para>The engine decides what runs, in which scope and environment, and what it is charged at.
 * What the computation is, it asks of a {@link HoleBodies}: the engine names the body, the sites
 * it charged for it and the context its frame and environment are read through, and takes the
 * value. The one implementation here evaluates the IR with the runtime's evaluator. The interface
 * is internal: a later stage records reads through it, and another implements it with generated
 * functions.</para>
 */

import { overrideEntry, provideCells, slotsRead } from "../environment.js";
import {
  NxFragment, bindParameters, evalNode, evalPlain, force, forceHeld, forcing, isEmptyValue, isObject, normalizeFields,
  normalizeValue, readNamedHostArguments, settleValue, takenBranch, integerRange, type EvalContext,
} from "../evaluate.js";
import type { NxCanonicalValue, NxHostRecord } from "../host.js";
import {
  NX_IR_NONE, admitsEmpty, admitsMany, fail, failLimit, nodeKinds, type PreparedDeclaration, type PreparedType,
} from "../image.js";
import { splitHandlerProperties } from "../lifecycle.js";
import type { LinkedModule } from "../link.js";
import { MAX_EXPRESSION_NESTING } from "../limits.js";
import { internal, onlyHole, type Engine, type PlainInfo, type PropHoles } from "./engine.js";
import { INEXACT } from "./static-reads.js";
import type { FieldRef } from "./live.js";
import { NO_SITE, holeSite, type Site } from "./meter.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

interface Common {
  /** The module the body's nodes belong to, in link order. */
  readonly module: number;
  /** The node the body is of, or `NX_IR_NONE` for one that is of a declaration. */
  readonly node: number;
  /** The sites the engine charged one hole run at for this body, in the order it charged them. */
  readonly sites: readonly Site[];
}

/** One computation the engine asks for. */
export type Body = Common & (
  /** The branch an `if` or an `if is` takes: the branch's node, or `undefined` for none. */
  | { readonly what: "condition" }
  /** The items a loop runs over, whether they are a list, and each item's key when the loop has one. */
  | { readonly what: "items" }
  /** A sequence or a provide scope, whose own run evaluates nothing: its elements, overrides and body are bodies of their own. */
  | { readonly what: "block" }
  /** The `$env` entry override `index` of a provide gives. */
  | { readonly what: "override"; readonly index: number }
  /** The value of a node: a value or items hole's expression, a branch, a loop body, a sequence element, a component's or the root's body. */
  | { readonly what: "leaf" }
  /** The markup of an `envContent` node. */
  | { readonly what: "content" }
  /**
   * The value of a value entry's node, evaluated as ordinary evaluation evaluates it, with the
   * branch each `if` and `ifIs` on the way to the value takes pushed on `branches`.
   */
  | { readonly what: "entry"; readonly branches: number[] }
  /** A default hole: the declared default of `field`, or the field as the whole `construction` gives it. */
  | { readonly what: "default"; readonly field: FieldRef; readonly default: number | undefined; readonly construction: number }
  /** The spreads of one stream node with the properties and defaults of the fields a bag can set. */
  | { readonly what: "group"; readonly info: Extract<PlainInfo, { kind: "group" }>; readonly template: number; readonly construction: number }
  /** One hole of a component's template node: a prop's value, its default, or an emit's handler. */
  | {
      readonly what: "prop"; readonly holes: PropHoles; readonly index: number; readonly construction: number;
      readonly target: { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration };
    }
  /** The literals and child constructions of a component's template node. */
  | { readonly what: "fixed"; readonly nodes: readonly number[] }
  /** A component's props taken as one descriptor: its construction, evaluated as ordinary evaluation evaluates it. */
  | { readonly what: "props" }
  /** A component's state from its defaults, over its props. */
  | { readonly what: "state"; readonly component: PreparedDeclaration }
  /** The root function's parameters, bound to the host's arguments by name, a default evaluated for one left out. */
  | { readonly what: "arguments"; readonly function: PreparedDeclaration; readonly arguments: NxHostRecord }
  /** The parameters of a realized item's function, bound to values by position, a default evaluated for one left out. */
  | { readonly what: "parameters"; readonly function: PreparedDeclaration; readonly values: readonly (NxCanonicalValue | undefined)[] }
);

/**
 * What the `items` body gives. The items of a range are not held: each is made when its row is
 * built, so a loop over a long range costs its rows and not its length.
 */
export interface Looped {
  readonly count: number;
  item(position: number): NxCanonicalValue;
  readonly listed: boolean;
  readonly keys: NxCanonicalValue[] | undefined;
}

/** How the engine runs a body. */
export interface HoleBodies {
  /**
   * Runs `body`. `context` is how it reads its scope's props, state, arguments and locals (the
   * frame), and through its evaluation the environment of its place; calls, iterations and derived
   * evaluations are reported to `engine`.
   */
  run(body: Body, context: EvalContext, engine: Engine): unknown;
}

/** The declared field a template names. */
function fieldOf(at: FieldRef): { ty: PreparedType; name: string; default: number; isRequired: boolean } {
  return at.fields[at.field] ?? internal("A template names a field its declaration does not hold.");
}

/**
 * Normalizes a hole's value at its declared field, as the construction's normalization would. Under
 * a loop or a sequence the value is some of the field's items.
 */
export function normalized(engine: Engine, at: FieldRef, items: boolean, value: NxCanonicalValue): NxCanonicalValue {
  const field = fieldOf(at);
  const context: EvalContext = {
    program: engine.program, linked: at.linked, declaration: at.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
  };
  const ty: PreparedType = !items
    ? field.ty
    : { kind: "seq", item: field.ty.kind === "seq" ? field.ty.item : field.ty, mayBeEmpty: true, mayBeMany: true };
  const name = at.declaration.name;
  return normalizeValue(context, ty, value, at.props ? `${name} props.${field.name}` : `${name}.${field.name}`);
}

/**
 * A default hole's value. A default that reads no field before it is evaluated by itself, in its
 * declaration; one that does is read from the whole construction, evaluated as ordinary evaluation
 * evaluates it.
 */
function defaultValue(
  engine: Engine,
  context: EvalContext,
  at: FieldRef,
  written: number | undefined,
  construction: number,
): NxCanonicalValue {
  const field = fieldOf(at);
  const node = written ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
  if (slotsRead(at.linked, node).length === 0) {
    const declared: EvalContext = {
      program: engine.program, linked: at.linked, declaration: at.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
    };
    try {
      return normalized(engine, at, false, evalNode(node, declared));
    } catch (error) {
      engine.evaluation.defaultFailed = true;
      throw error;
    }
  }
  const whole = forcing(engine.evaluation, () => evalPlain(construction, context));
  if (!isObject(whole)) {
    return internal("A construction gave no record.");
  }
  return Object.prototype.hasOwnProperty.call(whole, field.name) ? whole[field.name]! : [];
}

/**
 * A prop's value from the values of its parts: the items of the content placed in order and bound
 * as content is, or the one value a property gave, normalized at the prop.
 */
export function finishProp(engine: Engine, at: FieldRef, content: boolean, values: readonly NxCanonicalValue[]): NxCanonicalValue {
  let value: NxCanonicalValue;
  if (content) {
    const items: NxCanonicalValue[] = [];
    for (const each of values) {
      if (Array.isArray(each)) {
        items.push(...each);
      } else {
        items.push(each);
      }
    }
    value = items.length === 1 && !admitsMany(fieldOf(at).ty) ? items[0]! : items;
  } else {
    value = values.length > 0 ? values[0]! : [];
  }
  return normalized(engine, at, false, value);
}

function loopItems(context: EvalContext, node: number, entry: Uint32Array, iterable: NxCanonicalValue): Omit<Looped, "keys"> {
  if (entry[0] === nodeKinds.forRange) {
    const range = integerRange(iterable);
    if (range === undefined) {
      fail("nx-ir-for", "For expression iterable must evaluate to a Range record with integer bounds.", context, node);
    }
    const limit = context.evaluation.maxRangeLength;
    if (range.count > limit) {
      failLimit(
        { name: "maxRangeLength", value: limit },
        `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`,
        context,
        node,
      );
    }
    const start = range.start;
    return { count: range.count, item: (position) => start + position, listed: true };
  }
  if (Array.isArray(iterable)) {
    return { count: iterable.length, item: (position) => iterable[position]!, listed: true };
  }
  return isEmptyValue(iterable)
    ? { count: 0, item: () => [], listed: true }
    : { count: 1, item: () => iterable, listed: false };
}

/** The implementation over the IR evaluator. */
export const irBodies: HoleBodies = {
  run(body: Body, context: EvalContext, engine: Engine): unknown {
    const image = context.linked.module.artifact;
    switch (body.what) {
      case "condition":
        return takenBranch(context, image.entry("nodes", body.node), body.node);
      case "items": {
        const entry = image.entry("nodes", body.node);
        const looped = loopItems(context, body.node, entry, evalNode(entry[5]!, context));
        // Each item's key, with the item and its index bound, before any row is matched.
        let keys: NxCanonicalValue[] | undefined;
        if (entry.length > 7) {
          keys = [];
          const itemSlot = entry[1]!;
          const indexSlot = entry[3]!;
          const keyNode = entry[7]!;
          const frame = context.frame;
          // A key that is an exact read of the item and its index (`static-reads.ts`), as `row.id`
          // is, is read from the frame without a walk of its nodes. It charges nothing a session
          // counts, and the slots it reads are noted as the nodes would note them; where it
          // answers `INEXACT` the nodes are evaluated, and give the value or the failure.
          const evaluation = context.evaluation;
          let read = engine.bodies === irBodies && evaluation.remaining === Infinity ? engine.statics.exact(context.linked, keyNode) : undefined;
          if (
            read !== undefined
            && (evaluation.nesting + read.depth > MAX_EXPRESSION_NESTING || !read.slots.every((slot) => slot === itemSlot || slot === indexSlot))
          ) {
            read = undefined;
          }
          if (read !== undefined && looped.count > 0 && frame === evaluation.renderFrame) {
            for (const slot of read.slots) {
              evaluation.renderRead[slot] = true;
            }
          }
          for (let position = 0; position < looped.count; position += 1) {
            frame[itemSlot] = looped.item(position);
            if (indexSlot !== NX_IR_NONE) {
              frame[indexSlot] = position;
            }
            const found = read === undefined ? INEXACT : read.run(frame);
            keys.push(force(context, found === INEXACT ? evalNode(keyNode, context) : found));
          }
        }
        return { ...looped, keys } satisfies Looped;
      }
      case "block":
        return undefined;
      case "override": {
        const override = provideCells(image.entry("nodes", body.node)).overrides[body.index];
        return override === undefined
          ? internal("A provide scope has no such override.")
          : overrideEntry(context, body.node, override);
      }
      case "leaf":
      case "content":
        return evalNode(body.node, context);
      case "entry": {
        let node = body.node;
        for (;;) {
          const entry = image.entry("nodes", node);
          if (entry[0] !== nodeKinds.if && entry[0] !== nodeKinds.ifIs) {
            return evalNode(node, context);
          }
          const taken = takenBranch(context, entry, node);
          body.branches.push(taken ?? NX_IR_NONE);
          if (taken === undefined) {
            return [];
          }
          node = taken;
        }
      }
      case "default":
        return defaultValue(engine, context, body.field, body.default, body.construction);
      case "group": {
        const { entries, fields } = body.info;
        const values: (NxCanonicalValue | undefined)[] = fields.map(() => undefined);
        for (const [target, node] of entries) {
          const value = evalNode(node, context);
          if (target !== undefined) {
            values[target] = value;
            continue;
          }
          if (!isObject(value) || value instanceof NxFragment) {
            fail("nx-ir-type", "Expected a property binding bag.");
          }
          for (const [name, held] of Object.entries(value)) {
            if (name === "$type") {
              continue;
            }
            const at = fields.findIndex((field) => field.name === name);
            if (at >= 0) {
              values[at] = held;
            }
          }
        }
        fields.forEach((field, index) => {
          const set = values[index];
          values[index] = undefined;
          if (set !== undefined) {
            if (field.field === undefined) {
              values[index] = set;
              return;
            }
            const fitted = normalized(engine, field.field, false, set);
            // An optional field that is empty is stored as no entry.
            if (!(admitsEmpty(fieldOf(field.field).ty) && isEmptyValue(fitted))) {
              values[index] = fitted;
            }
          } else if (field.field !== undefined && field.default !== undefined) {
            values[index] = engine.body(
              {
                what: "default", module: body.module, node: body.node,
                sites: [metered ? holeSite(body.module, body.template, field.default.hole) : NO_SITE],
                field: field.field, default: field.default.node, construction: body.construction,
              },
              context,
            ) as NxCanonicalValue;
          }
        });
        return values;
      }
      case "prop": {
        const hole = body.holes.holes[body.index] ?? internal("A component's template node has no such hole.");
        const component = body.target.declaration.kind;
        if (component.tag !== "component") {
          return internal("A component instance's declaration is no component.");
        }
        if ("emit" in hole.target) {
          const emit = component.emits[hole.target.emit] ?? internal("A template names an emit its component does not declare.");
          const key = `on${emit.name}`;
          const value = evalNode(hole.node, context);
          return splitHandlerProperties(body.target.linked, body.target.declaration, { [key]: value }, `${body.target.declaration.name} props`)
            .handlers.get(key) as unknown;
        }
        const prop = hole.target.prop;
        const at: FieldRef = { ...body.target, fields: component.props, field: prop, props: true };
        if (hole.default) {
          const written = hole.node !== NX_IR_NONE ? hole.node : undefined;
          if (!hole.reads) {
            return defaultValue(engine, context, at, written, body.construction);
          }
          const field = fieldOf(at);
          const node = written ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
          const declared: EvalContext = { ...context, linked: at.linked, declaration: at.declaration };
          try {
            return normalized(engine, at, false, evalNode(node, declared));
          } catch (error) {
            engine.evaluation.defaultFailed = true;
            throw error;
          }
        }
        const value = evalNode(hole.node, context);
        const parts = body.holes.props[prop];
        return parts !== undefined && onlyHole(parts) !== undefined ? finishProp(engine, at, parts.content, [value]) : value;
      }
      case "fixed":
        return body.nodes.map((node) => evalNode(node, context));
      case "props":
        return evalPlain(body.node, context);
      case "state": {
        const declaration = body.component;
        const component = declaration.kind;
        if (component.tag !== "component") {
          return internal("A component instance names no component.");
        }
        const frame = context.frame;
        const first = component.props.length;
        frame.length = first;
        normalizeFields(
          context.program, context.linked, declaration, component.state, {}, frame, `${declaration.name} state`, false,
          context.evaluation,
        );
        // State is data: every fragment and markup formula a state default holds is evaluated here,
        // in the component's environment, and never at a later place.
        const state: NxCanonicalValue[] = [];
        for (let index = 0; index < component.state.length; index += 1) {
          const value = forceHeld(context, frame[first + index] ?? [], true);
          state.push(forcing(context.evaluation, () => settleValue(context, value)));
        }
        return state;
      }
      case "arguments": {
        const declaration = body.function;
        const kind = declaration.kind;
        if (kind.tag !== "function") {
          return internal("The root names no function.");
        }
        const read = readNamedHostArguments(body.arguments, kind.params, context.evaluation);
        return bindParameters(context.program, context.linked, declaration, read, context.evaluation, 0, true).frame;
      }
      case "parameters":
        return bindParameters(context.program, context.linked, body.function, body.values, context.evaluation, 0, false).frame;
    }
  },
};
