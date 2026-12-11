// Static slot reads (design D10 of add-typescript-session): which holes the engine can evaluate
// from their scope's cells without a frame, a context or a record of what was read, because what
// they read is known from the image.

import { NxFragment, contentTypeName } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import {
  NX_IR_NONE, binaryOperators, constantKinds, float64Cells, float64View, littleEndian, nodeKinds, unaryOperators,
} from "../image.js";
import type { LinkedModule } from "../link.js";

/** What an exact read answers when ordinary evaluation must decide: a failure, or a value this module does not read. */
export const INEXACT: unique symbol = Symbol("inexact");

/** The slots of a scope as a walk of its cells bound them: a slot nothing bound is `undefined`. */
export type ExactFrame = readonly (NxCanonicalValue | undefined)[];

/**
 * An expression whose reads are known from the image: it reads the same slots on every run that
 * succeeds, calls nothing, makes nothing and reads no environment value.
 *
 * <para>`run` evaluates it over the slots of its scope and gives the value ordinary evaluation
 * gives, or {@link INEXACT} wherever ordinary evaluation would fail or would do more than read: an
 * unbound slot, an operand of the wrong type, a member of a fragment or of a markup formula, a
 * field stored nowhere. It never throws and changes nothing, so the caller then evaluates the
 * node the ordinary way, which gives the failure or the value with its own record.</para>
 */
export interface ExactRead {
  /** The slots it reads, in ascending order, each once. */
  readonly slots: readonly number[];
  /** How deep its nodes nest: 1 for a node with none beneath it. */
  readonly depth: number;
  run(frame: ExactFrame): NxCanonicalValue | typeof INEXACT;
}

/** An `if` whose condition is an exact read, with the nodes of its branches. */
export interface ExactCondition {
  readonly read: ExactRead;
  readonly then: number;
  readonly otherwise: number | undefined;
}

type Run = (frame: ExactFrame) => NxCanonicalValue | typeof INEXACT;

interface Derived {
  readonly slots: number[];
  readonly depth: number;
  readonly run: Run;
}

/** The text types whose form is what `String()` prints for the value carried, by the type of that value. */
const TEXT_TYPES: Readonly<Record<string, "boolean" | "number">> = {
  boolean: "boolean", float64: "number", int: "number", int32: "number", int64: "number",
};

const hasOwn = Object.prototype.hasOwnProperty;

/**
 * The exact read node `node` of `linked` is, or `undefined` when it is not one. A pure function of
 * the image.
 *
 * <para>Exact are: a slot; a member of an exact read; a boolean, string or number literal (an
 * integer outside the safe range is refused where it is read, so it is not one); a text conversion
 * of an exact read to `boolean`, `float64` or an integer type; `neg` and `not`; and a strict binary
 * operator over two exact reads, among `add`, `sub`, `mul`, the comparisons, `eq` and `ne`. Not
 * exact are `and` and `or`, which read their right operand on some runs only, every conditional, loop,
 * call, construction and environment read, and the operators that charge by the size of a value or
 * fail on a value (`concat`, the divisions and remainders, the `float32` forms).</para>
 */
export function exactRead(linked: LinkedModule, node: number): ExactRead | undefined {
  return derive(linked, node, MAX_EXACT_DEPTH);
}

/**
 * The exact condition `if` node `node` of `linked` has, or `undefined` when it is not an `if`
 * with one. An `if` over a pattern is not exact.
 */
export function exactCondition(linked: LinkedModule, node: number): ExactCondition | undefined {
  const image = linked.module.artifact;
  if (node === NX_IR_NONE || node >= image.entryCount("nodes")) {
    return undefined;
  }
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.if) {
    return undefined;
  }
  const read = derive(linked, entry[1]!, MAX_EXACT_DEPTH);
  if (read === undefined) {
    return undefined;
  }
  return { read, then: entry[2]!, otherwise: entry[3] === NX_IR_NONE ? undefined : entry[3]! };
}

/**
 * How deep an exact read's nodes may nest. A deeper expression is evaluated the ordinary way, which
 * is where the nesting limit is tested, and the derivation never nests deeper than this itself.
 */
export const MAX_EXACT_DEPTH = 32;

function derive(linked: LinkedModule, node: number, depth: number): Derived | undefined {
  const image = linked.module.artifact;
  if (depth === 0 || node === NX_IR_NONE || node >= image.entryCount("nodes")) {
    return undefined;
  }
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.bool: {
      const value = entry[1] !== 0;
      return { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.string: {
      const value = image.string(entry[1]!);
      return { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.number: {
      const value = constant(linked, entry[1]!);
      return value === undefined ? undefined : { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.slot: {
      const slot = entry[1]!;
      return {
        slots: [slot],
        depth: 1,
        run: (frame) => {
          const value = frame[slot];
          return value === undefined ? INEXACT : value;
        },
      };
    }
    case nodeKinds.member: {
      const base = derive(linked, entry[1]!, depth - 1);
      if (base === undefined) {
        return undefined;
      }
      const name = image.string(entry[2]!);
      const read = base.run;
      return {
        slots: base.slots,
        depth: base.depth + 1,
        run: (frame) => {
          const value = read(frame);
          // A fragment is forced and a markup formula run before a member of either is read, and
          // a field its record does not store may read as empty: ordinary evaluation's to decide.
          if (
            typeof value !== "object" || value === null || Array.isArray(value) || value instanceof NxFragment
            || !hasOwn.call(value, name)
          ) {
            return INEXACT;
          }
          const record = value as Readonly<Record<string, NxCanonicalValue>>;
          return record.$type === contentTypeName ? INEXACT : record[name]!;
        },
      };
    }
    case nodeKinds.text: {
      const operand = derive(linked, entry[1]!, depth - 1);
      const carried = TEXT_TYPES[image.string(entry[2]!)];
      if (operand === undefined || carried === undefined) {
        return undefined;
      }
      const read = operand.run;
      return {
        slots: operand.slots,
        depth: operand.depth + 1,
        run: (frame) => {
          const value = read(frame);
          return typeof value === carried ? String(value) : INEXACT;
        },
      };
    }
    case nodeKinds.unary: {
      const operand = derive(linked, entry[2]!, depth - 1);
      if (operand === undefined) {
        return undefined;
      }
      const read = operand.run;
      switch (unaryOperators[entry[1]!]) {
        case "neg":
          return {
            slots: operand.slots,
            depth: operand.depth + 1,
            run: (frame) => {
              const value = read(frame);
              return typeof value === "number" ? -value : INEXACT;
            },
          };
        case "not":
          return {
            slots: operand.slots,
            depth: operand.depth + 1,
            run: (frame) => {
              const value = read(frame);
              return typeof value === "boolean" ? !value : INEXACT;
            },
          };
        default:
          return undefined;
      }
    }
    case nodeKinds.binary: {
      const operator = binaryOperators[entry[1]!];
      const combine = operator === undefined ? undefined : BINARY[operator];
      if (combine === undefined) {
        return undefined;
      }
      const left = derive(linked, entry[2]!, depth - 1);
      const right = left === undefined ? undefined : derive(linked, entry[3]!, depth - 1);
      if (left === undefined || right === undefined) {
        return undefined;
      }
      const readLeft = left.run;
      const readRight = right.run;
      return {
        slots: [...new Set([...left.slots, ...right.slots])].sort((one, other) => one - other),
        depth: Math.max(left.depth, right.depth) + 1,
        run: (frame) => {
          const lhs = readLeft(frame);
          if (lhs === INEXACT) {
            return INEXACT;
          }
          const rhs = readRight(frame);
          return rhs === INEXACT ? INEXACT : combine(lhs, rhs);
        },
      };
    }
    default:
      return undefined;
  }
}

/** Two numbers combined, and anything else left to ordinary evaluation, which refuses it. */
function numeric(combine: (lhs: number, rhs: number) => NxCanonicalValue): (lhs: NxCanonicalValue, rhs: NxCanonicalValue) => NxCanonicalValue | typeof INEXACT {
  return (lhs, rhs) => typeof lhs === "number" && typeof rhs === "number" ? combine(lhs, rhs) : INEXACT;
}

/**
 * Two primitives of one type compared, which is what the language's equality answers for them at
 * no charge a session counts. A pair with a list, a record, a handler or a fragment in it is walked
 * and may be placed first, by ordinary evaluation.
 */
function equality(equal: boolean): (lhs: NxCanonicalValue, rhs: NxCanonicalValue) => NxCanonicalValue | typeof INEXACT {
  return (lhs, rhs) => {
    const type = typeof lhs;
    if (type !== typeof rhs || (type !== "string" && type !== "number" && type !== "boolean")) {
      return INEXACT;
    }
    return (lhs === rhs) === equal;
  };
}

/** The strict binary operators that only read: each fails on nothing but an operand of the wrong type. */
const BINARY: Readonly<Partial<Record<(typeof binaryOperators)[number], (lhs: NxCanonicalValue, rhs: NxCanonicalValue) => NxCanonicalValue | typeof INEXACT>>> = {
  add: numeric((lhs, rhs) => lhs + rhs),
  sub: numeric((lhs, rhs) => lhs - rhs),
  mul: numeric((lhs, rhs) => lhs * rhs),
  lt: numeric((lhs, rhs) => lhs < rhs),
  le: numeric((lhs, rhs) => lhs <= rhs),
  gt: numeric((lhs, rhs) => lhs > rhs),
  ge: numeric((lhs, rhs) => lhs >= rhs),
  eq: equality(true),
  ne: equality(false),
};

/** The number constant `index` of `linked` names, or `undefined` for one this runtime refuses where it is read. */
function constant(linked: LinkedModule, index: number): number | undefined {
  const image = linked.module.artifact;
  if (index >= image.entryCount("constants")) {
    return undefined;
  }
  const entry = image.entry("constants", index);
  switch (entry[0]) {
    case constantKinds.int:
      // As `evalConstant` reads it: two cells, low word first, the high word signed.
      return (entry[2]! | 0) * 4294967296 + entry[1]!;
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = entry[1]!;
      float64Cells[littleEndian ? 1 : 0] = entry[2]!;
      return float64View[0]!;
    default:
      return undefined;
  }
}
