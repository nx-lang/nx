/**
 * The host boundary: the values a host passes and receives, how they are read and written, and the
 * input measure.
 */

import { nxStandardColor, nxStandardColorNames } from "./color.js";
import { NxIrRuntimeError, fail } from "./image.js";
import { NxRecordObject, isFunctionReference, isObject } from "./evaluate.js";
import { lengthCost, madeHandlers } from "./lifecycle.js";

/**
 * The channels of an `@nx/color` `Color` as an sRGB screen shows it, for a host that draws in sRGB.
 *
 * Takes a `Color` value as the runtime hands it to a host (a `Color.srgb`, `Color.displayP3`,
 * `Color.oklab` or `Color.oklch` record) and returns `[red, green, blue, alpha]`, each in `[0, 1]`.
 * A color outside sRGB is mapped into it with the CSS Color 4 gamut-mapping algorithm, and every
 * channel is rounded to float32, exactly as NX graphics and the Rust runtime's
 * `nx_value::color::srgb_channels` do. Throws an `Error` whose `code` is `color-invalid-channel`
 * for anything that is not a valid `Color`.
 */
export function colorToSrgb(value: unknown): [number, number, number, number] {
  const srgb = nxStandardColor(colorToGamutOperation, [value, "srgb"]);
  return [srgb.r, srgb.g, srgb.b, srgb.alpha];
}
const colorToGamutOperation = nxStandardColorNames.indexOf("toGamut");

/**
 * A canonical value in its JavaScript form, which `docs/nx-ir-format.md` (*Host values*) defines:
 * what a host passes to an evaluation API and gets back, held in plain JavaScript data. A host
 * that computed a value passes it as it is, as one that read it from JSON does; nothing is
 * encoded on the way. A record is a plain object and a sequence is an array. Anything else
 * JavaScript can hold, an instance of a class, a `Date`, a `Map`, a typed array, a function, is
 * refused where it is passed. A host may also set a member to `undefined` to leave it out, which
 * {@link NxHostValue}, the type the evaluation APIs take, admits; a value the runtime returns
 * has no such member.
 *
 * <para>The empty value — an absent optional, an untaken branch, an empty `for` — is the empty
 * array, and the runtime never holds `null` as an NX value. `null` is here for the host boundary
 * only: it is read as the empty value wherever the site admits zero, and it is written for a
 * cleared field of an update record, which is the one place canonical JSON spells `null`.</para>
 */
export type NxCanonicalValue =
  | null
  | boolean
  | number
  | string
  | readonly NxCanonicalValue[]
  | { readonly [key: string]: NxCanonicalValue };

/**
 * A canonical value as a host passes one: an {@link NxCanonicalValue} in which a member of a plain
 * object may be `undefined`, which is a member left out. Every evaluation API takes its input at
 * this type and returns an `NxCanonicalValue`, which has no such member, so a value the runtime
 * returned is one a host can pass back.
 */
export type NxHostValue =
  | null
  | boolean
  | number
  | string
  | readonly NxHostValue[]
  | { readonly [key: string]: NxHostValue | undefined };

/** Named host values as a host passes them: props, a state, a state patch or arguments by name. */
export type NxHostRecord = { readonly [key: string]: NxHostValue | undefined };

/** The running size of a call's input against the limit it must stay within. */
export interface InputMeasure {
  size: number;
  readonly limit: number;
}

/** A list or an object the measuring walk has entered, and how far it has read. */
interface PendingInput {
  readonly items: readonly unknown[] | undefined;
  readonly object: Readonly<Record<string, unknown>> | undefined;
  readonly keys: readonly string[] | undefined;
  index: number;
  /** How many of an object's members are still counted among the walk's reserved ones. */
  reserved: number;
}

/**
 * Whether `value` is an object the measure enters: one whose prototype is `Object.prototype`, of
 * this realm or another, or nothing. A `Date`, a `Map`, an instance of a class and a function
 * value are not, and neither is a handler the runtime made, which holds the linked program.
 */
export function isPlainInput(value: unknown): value is Readonly<Record<string, unknown>> {
  if (typeof value !== "object" || value === null || madeHandlers.has(value)) {
    return false;
  }
  const prototype: unknown = Object.getPrototypeOf(value);
  return prototype === null || Object.getPrototypeOf(prototype) === null;
}

/**
 * Adds the size of one host value to `measure`, as `docs/nx-ir-format.md` defines the input size
 * of a call: one for the value, a list, an empty one and a `null` included, one more for every 64
 * UTF-16 code units of a string, of a type name and of each field name, and then what it holds.
 * A `$type` member that holds a string is the type name and counts its length alone. A member that
 * is `undefined` is a member left out, and neither its name nor a value is counted. A value that
 * is no canonical value is one value and is not entered: a call refuses it when it reads its
 * input, after the measure.
 *
 * <para>The walk keeps its own stack, so no nesting reaches the engine's, and it takes every
 * reference it meets as a new value, so an object that holds itself is counted until the limit is
 * passed. It stops as soon as the size passes the limit. A list is read by index, one item at a
 * time. An object's names have to be listed when it is entered, all at once, so the walk counts
 * them then, the ones whose value is not `undefined`: every member costs at least one, except a
 * `$type` that holds a string, so an object
 * with more members than the limit has room for is refused when its names are listed, and the
 * members of an object that is entered are reserved against the limit until they are read. Each
 * object entered is one of the size and its members but one are reserved, so the names listed in
 * one call that hold a value are no more than twice the limit, and those of the one object the
 * limit is passed in: that one listing is the only cost the limit does not bound, however an
 * object is nested in itself or in others, beside the names of members that are `undefined`,
 * which a value read from JSON never has.</para>
 */
export function measureValue(measure: InputMeasure, value: unknown): void {
  if (measure.size > measure.limit) {
    return;
  }
  const pending: PendingInput[] = [];
  // The members of the objects on the stack that are not read yet, less one for each object,
  // whose `$type` may cost nothing: what the size will grow by at the least.
  let reserved = 0;
  let next = value;
  for (;;) {
    measure.size += 1;
    if (typeof next === "string") {
      measure.size += lengthCost(next);
    } else if (Array.isArray(next)) {
      pending.push({ items: next, object: undefined, keys: undefined, index: 0, reserved: 0 });
    } else if (isPlainInput(next)) {
      const keys = Object.keys(next);
      let members = 0;
      for (const key of keys) {
        if (next[key] !== undefined) {
          members += 1;
        }
      }
      const least = Math.max(members - 1, 0);
      if (least > measure.limit - measure.size - reserved) {
        // The input is larger than the limit whatever the members hold, so none is read.
        measure.size += reserved + least;
        return;
      }
      reserved += least;
      pending.push({ items: undefined, object: next, keys, index: 0, reserved: least });
    }
    if (measure.size > measure.limit) {
      return;
    }
    // The next value to count: the next item or field of the innermost list or object that has one.
    for (;;) {
      const top = pending[pending.length - 1];
      if (top === undefined) {
        return;
      }
      if (top.items !== undefined) {
        if (top.index < top.items.length) {
          next = top.items[top.index++];
          break;
        }
        pending.pop();
        continue;
      }
      const keys = top.keys!;
      if (top.index >= keys.length) {
        pending.pop();
        continue;
      }
      const key = keys[top.index++]!;
      const held = top.object![key];
      if (held === undefined) {
        continue;
      }
      if (key === "$type" && typeof held === "string") {
        // The type name is the one member nothing was reserved for.
        measure.size += lengthCost(held);
        if (measure.size > measure.limit) {
          return;
        }
        continue;
      }
      if (top.reserved > 0) {
        top.reserved -= 1;
        reserved -= 1;
      }
      measure.size += lengthCost(key);
      if (measure.size > measure.limit) {
        return;
      }
      next = held;
      break;
    }
  }
}

/**
 * Adds each of `values` to `measure`: the positional arguments of a call, its content, or the
 * entries of a batch. The list itself is not a value the host supplied and is not counted. An
 * element that is `undefined`, or a hole, is the empty value and counts one.
 */
export function measureValues(measure: InputMeasure, values: readonly unknown[]): void {
  if (!Array.isArray(values)) {
    measureValue(measure, values);
    return;
  }
  for (let index = 0; index < values.length && measure.size <= measure.limit; index += 1) {
    measureValue(measure, values[index]);
  }
}

/**
 * Adds a map of named values to `measure` as the one record it is passed as: props, a state, a
 * patch or arguments by name. One the host left out is an empty record, which is one.
 */
export function measureRecord(measure: InputMeasure, fields: unknown): void {
  measureValue(measure, fields === undefined ? {} : fields);
}

/**
 * The size of one value as `docs/nx-ir-format.md` defines the input size of a call and as
 * {@link NxRuntimeOptions.maxInputSize} measures it. It evaluates nothing and needs no program.
 *
 * <para>With a `limit`, measuring stops as soon as the size passes it and the result is some
 * number greater than the limit: the value is too large, and how large is not found out. A host
 * uses this to hold one part of what it passes to a number of its own before it calls.</para>
 *
 * <para>Pass a limit for any value that did not come from JSON. The walk takes every reference
 * as a new value, so a value that holds itself has no finite size, and measuring one with no
 * limit does not return: it ends when the engine runs out of memory.</para>
 *
 * <para>An object is measured as one record, which is how the props, the state, the patch and the
 * arguments by name of a call are measured. An array is measured as the list it is, which is one
 * more than its items add to a call that takes them as its positional arguments, its content or
 * its batch, since a call counts the entries and not the list.</para>
 */
export function measureInputSize(value: unknown, limit?: number): number {
  if (limit !== undefined && !(Number.isSafeInteger(limit) && limit >= 0)) {
    fail("nx-ir-options", `The limit of measureInputSize must be a non-negative safe integer, got ${String(limit)}.`);
  }
  const measure: InputMeasure = { size: 0, limit: limit ?? Infinity };
  measureValue(measure, value);
  return measure.size;
}

/** A list or a plain object the reading of a host value has entered, and how far it has read. */
interface HostFrame {
  readonly source: readonly unknown[] | Readonly<Record<string, unknown>>;
  /** The names of an object's members; `undefined` for a list. */
  readonly keys: readonly string[] | undefined;
  /** The item or member to read next, so the one being read is the one before it. */
  index: number;
  /** `source` without what was left out below it, once something was. */
  copy: unknown[] | Record<string, unknown> | undefined;
}

/**
 * Reads a value a host passed as a canonical value in its JavaScript form, which
 * `docs/nx-ir-format.md` defines: `null`, a boolean, a number, a string, an array or a plain
 * object, which is what {@link isPlainInput} takes, and a handler or a function value this runtime
 * made. Anything else is refused with `nx-ir-boundary-type` and the path to it from `path`, and is
 * not read: nothing is converted. A member of a plain object that is `undefined` is a member left
 * out, and the value returned does not have it. An item of an array cannot be left out, so one
 * that is `undefined`, or a hole, is refused, and so is `undefined` itself.
 *
 * <para>The value returned is the host's own when nothing was left out, which is the usual case.
 * Otherwise the objects and arrays on the way down to a member that was left out are copied
 * without it and the rest is shared, so the host's value is never changed. With `fresh`, every
 * array and plain object is copied, so that none returned is an object the host holds: a dispatch
 * reads its batch so when it keeps origins by object, since a host may pass back a record the
 * runtime handed it, and a record a host passes has no origin. A handler or a function value is
 * still returned as it is: it is not a record and has no origin.</para>
 *
 * <para>The walk keeps its own stack, as the measure does, so no nesting reaches the engine's. It
 * keeps the objects it is inside, and refuses one found inside itself, which has no finite size;
 * the same object held twice side by side is two values. It charges no operation: it runs once in
 * a call, over input whose size is the host's to limit, and before anything is evaluated.</para>
 */
export function readHostValue(value: unknown, path: string, fresh = false): NxCanonicalValue {
  if (!fresh && isReadAsPassed(value, 0)) {
    return value as NxCanonicalValue;
  }
  const frames: HostFrame[] = [];
  const entered = new Set<object>();
  const copyOf = (frame: HostFrame): unknown[] | Record<string, unknown> =>
    (frame.copy ??= frame.keys === undefined ? (frame.source as readonly unknown[]).slice() : { ...frame.source });
  // Where the value being read is: the item or member each entered list and object is at.
  const here = (): string =>
    path + frames.map((frame) => (frame.keys === undefined ? `[${frame.index - 1}]` : `.${frame.keys[frame.index - 1]!}`)).join("");
  let next = value;
  for (;;) {
    if (Array.isArray(next) || isPlainInput(next)) {
      if (entered.has(next)) {
        fail("nx-ir-boundary-type", `Expected ${here()} to be a value of finite size, got an object that holds itself.`);
      }
      entered.add(next);
      frames.push({ source: next, keys: Array.isArray(next) ? undefined : Object.keys(next), index: 0, copy: undefined });
    } else {
      if (!isHostScalar(next)) {
        const got = describeHostValue(next);
        fail("nx-ir-boundary-type", `Expected ${here()} to be ${hostValueKinds}, got ${got}${typeof next === "object" ? ", which is not a plain object" : ""}.`);
      }
      if (frames.length === 0) {
        return next;
      }
    }
    // The next value to read: the next item or member of the innermost list or object that has
    // one. A list or an object with none left is read, and goes into the one it is in if anything
    // was left out of it.
    for (;;) {
      const top = frames[frames.length - 1]!;
      if (top.keys === undefined) {
        const items = top.source as readonly unknown[];
        if (top.index < items.length) {
          next = items[top.index++];
          break;
        }
      } else {
        const object = top.source as Readonly<Record<string, unknown>>;
        let held: unknown;
        while (held === undefined && top.index < top.keys.length) {
          const key = top.keys[top.index++]!;
          held = object[key];
          if (held === undefined) {
            delete (copyOf(top) as Record<string, unknown>)[key];
          }
        }
        if (held !== undefined) {
          next = held;
          break;
        }
      }
      frames.pop();
      entered.delete(top.source);
      const read = fresh ? copyOf(top) : (top.copy ?? top.source);
      const parent = frames[frames.length - 1];
      if (parent === undefined) {
        return read as NxCanonicalValue;
      }
      if (read !== top.source) {
        const copy = copyOf(parent);
        if (parent.keys === undefined) {
          (copy as unknown[])[parent.index - 1] = read;
        } else {
          (copy as Record<string, unknown>)[parent.keys[parent.index - 1]!] = read;
        }
      }
    }
  }
}

/**
 * A copy of a value a host passed that shares no array and no plain object with it, for a caller
 * that holds the value after its call returns: a session, whose host may change what it passed.
 * It is {@link readHostValue}'s `fresh` reading. A value that reading would refuse is returned as
 * it is, and so is whatever a later reading refuses it with, by the same path.
 */
export function ownHostValue<T>(value: T): T {
  if (isReadAsPassed(value, 0)) {
    return copyAsPassed(value) as T;
  }
  try {
    return readHostValue(value, "", true) as T;
  } catch (error) {
    if (error instanceof NxIrRuntimeError) {
      return value;
    }
    throw error;
  }
}

/**
 * The copy of a value {@link isReadAsPassed} answered `true` for: no deeper than
 * `READ_AS_PASSED_DEPTH`, with nothing to refuse and no member left out, so it needs no stack of
 * its own, no paths and no set of the objects it is inside. A handler or a function value is
 * returned as it is, as the `fresh` reading returns it.
 */
function copyAsPassed(value: unknown): unknown {
  if (typeof value !== "object" || value === null) {
    return value;
  }
  if (Array.isArray(value)) {
    const items = new Array<unknown>(value.length);
    for (let index = 0; index < value.length; index += 1) {
      const item: unknown = value[index];
      items[index] = typeof item === "object" ? copyAsPassed(item) : item;
    }
    return items;
  }
  const prototype: unknown = Object.getPrototypeOf(value);
  if ((prototype !== Object.prototype && prototype !== null) || madeHandlers.has(value)) {
    return value;
  }
  const copy: Record<string, unknown> = {};
  const object = value as Readonly<Record<string, unknown>>;
  for (const key in object) {
    const held = object[key];
    const own = typeof held === "object" ? copyAsPassed(held) : held;
    if (key === "__proto__") {
      // An own member of that name, as a spread copies it: an assignment would set the prototype.
      Object.defineProperty(copy, key, { value: own, writable: true, enumerable: true, configurable: true });
    } else {
      copy[key] = own;
    }
  }
  return copy;
}

/** How deeply {@link isReadAsPassed} looks into a value before it leaves the value to the full reading. */
const READ_AS_PASSED_DEPTH = 32;

/**
 * Whether {@link readHostValue} would return `value` as it is: every value in it is one a host
 * passes, and no member of an object in it is `undefined`. This is the usual case, answered
 * without the stack, the paths and the copies the full reading keeps. It answers `false` for
 * whatever it does not settle, and the full reading then decides: a value to refuse, a member to
 * leave out, an object whose prototype is another realm's, and a value nested more deeply than
 * `READ_AS_PASSED_DEPTH`, which is every value that holds itself. So its recursion is bounded by
 * that depth and not by the input.
 */
function isReadAsPassed(value: unknown, depth: number): boolean {
  if (typeof value !== "object") {
    return typeof value === "string" || typeof value === "number" || typeof value === "boolean";
  }
  if (value === null) {
    return true;
  }
  if (depth >= READ_AS_PASSED_DEPTH) {
    return false;
  }
  if (Array.isArray(value)) {
    for (let index = 0; index < value.length; index += 1) {
      const item: unknown = value[index];
      if (typeof item !== "string" && typeof item !== "number" && typeof item !== "boolean" && !isReadAsPassed(item, depth + 1)) {
        return false;
      }
    }
    return true;
  }
  const prototype: unknown = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) {
    return isFunctionReference(value);
  }
  const object = value as Readonly<Record<string, unknown>>;
  if (object.$nxKind !== undefined && madeHandlers.has(object)) {
    return true;
  }
  // Every name `Object.keys` lists is one this loop reads, so nothing the full reading would read
  // is missed; a name it reads beside them can only send the value to the full reading.
  for (const key in object) {
    const held = object[key];
    if (typeof held !== "string" && typeof held !== "number" && typeof held !== "boolean" && !isReadAsPassed(held, depth + 1)) {
      return false;
    }
  }
  return true;
}

const hostValueKinds = "null, a boolean, a number, a string, an array or a plain object";

/** Whether `value` is a host value with nothing inside it to read: a scalar, or a handler or a function value this runtime made. */
function isHostScalar(value: unknown): value is NxCanonicalValue {
  switch (typeof value) {
    case "string":
    case "number":
    case "boolean":
      return true;
    case "object":
      return value === null || madeHandlers.has(value) || isFunctionReference(value);
    default:
      return false;
  }
}

/** What a value that is no host value is, for the diagnostic that refuses it. */
function describeHostValue(value: unknown): string {
  if (typeof value !== "object" || value === null) {
    return value === undefined ? "undefined" : typeof value === "function" ? "a function" : `a ${typeof value}`;
  }
  // The object is the host's, and so is whatever answers for its class.
  let name: unknown;
  try {
    name = (Object.getPrototypeOf(value) as { constructor?: { name?: unknown } } | null)?.constructor?.name;
  } catch {
    name = undefined;
  }
  return typeof name === "string" && name !== "" ? `an instance of ${name}` : "an object of a class with no name";
}

/**
 * Requires `fields` to be the plain object a host passes named values in: props, a state, a patch
 * or arguments by name.
 */
export function requirePlainRecord(fields: unknown, path: string): void {
  if (!isPlainInput(fields)) {
    const got = Array.isArray(fields) ? "an array" : fields === null ? "null" : describeHostValue(fields);
    fail("nx-ir-boundary-type", `Expected ${path} to be a plain object, got ${got}.`);
  }
}

/**
 * Requires `values` to be the array a host passes a list of values in: positional arguments,
 * content or a batch. Anything else that holds values, a `Set` or an object with a length, would
 * be measured as one value and read as none.
 */
export function requireHostList(values: unknown, path: string): void {
  if (!Array.isArray(values)) {
    const got = values === null ? "null" : isPlainInput(values) ? "a plain object" : describeHostValue(values);
    fail("nx-ir-boundary-type", `Expected ${path} to be an array, got ${got}.`);
  }
}

/** Reads a map of named values a host passed, as {@link readHostValue} reads any value. */
export function readHostRecord(fields: NxHostRecord, path: string): Record<string, NxCanonicalValue> {
  requirePlainRecord(fields, path);
  return readHostValue(fields, path) as Record<string, NxCanonicalValue>;
}

/**
 * Reads each of `values`, a call's content or the entries of its batch, as {@link readHostValue}
 * reads any value, by the path `pathOf` gives its index; `path` names the list itself. The list
 * is returned as it is when nothing was left out of any, unless `fresh` asks for copies.
 */
export function readHostValues(
  values: readonly NxHostValue[],
  path: string,
  pathOf: (index: number) => string,
  fresh = false,
): readonly NxCanonicalValue[] {
  requireHostList(values, path);
  let read: NxCanonicalValue[] | undefined;
  for (let index = 0; index < values.length; index += 1) {
    const value = readHostValue(values[index], pathOf(index), fresh);
    if (value !== values[index]) {
      (read ??= values.slice() as NxCanonicalValue[])[index] = value;
    }
  }
  return read ?? (values as readonly NxCanonicalValue[]);
}

/**
 * A host-held value as the runtime holds it: every `null` — the canonical spelling of a cleared
 * update field, and what a JSON host writes for an absent optional — is the empty value. Nothing
 * else in a canonical value is `null`, so the decoding is safe at any depth.
 */
function decodeHostValue(value: NxCanonicalValue): NxCanonicalValue {
  if (value === null) {
    return [];
  }
  if (Array.isArray(value)) {
    return value.map(decodeHostValue);
  }
  if (!isObject(value)) {
    return value;
  }
  const output: Record<string, NxCanonicalValue> = {};
  for (const [key, item] of Object.entries(value)) {
    output[key] = decodeHostValue(item);
  }
  return output;
}

export function decodeHostRecord(value: NxRecordObject): NxRecordObject {
  return decodeHostValue(value) as NxRecordObject;
}
