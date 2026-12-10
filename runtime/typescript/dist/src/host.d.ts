/**
 * The host boundary: the values a host passes and receives, how they are read and written, and the
 * input measure.
 */
import { NxRecordObject } from "./evaluate.js";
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
export declare function colorToSrgb(value: unknown): [number, number, number, number];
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
export type NxCanonicalValue = null | boolean | number | string | readonly NxCanonicalValue[] | {
    readonly [key: string]: NxCanonicalValue;
};
/**
 * A canonical value as a host passes one: an {@link NxCanonicalValue} in which a member of a plain
 * object may be `undefined`, which is a member left out. Every evaluation API takes its input at
 * this type and returns an `NxCanonicalValue`, which has no such member, so a value the runtime
 * returned is one a host can pass back.
 */
export type NxHostValue = null | boolean | number | string | readonly NxHostValue[] | {
    readonly [key: string]: NxHostValue | undefined;
};
/** Named host values as a host passes them: props, a state, a state patch or arguments by name. */
export type NxHostRecord = {
    readonly [key: string]: NxHostValue | undefined;
};
/** The running size of a call's input against the limit it must stay within. */
export interface InputMeasure {
    size: number;
    readonly limit: number;
}
/**
 * Whether `value` is an object the measure enters: one whose prototype is `Object.prototype`, of
 * this realm or another, or nothing. A `Date`, a `Map`, an instance of a class and a function
 * value are not, and neither is a handler the runtime made, which holds the linked program.
 */
export declare function isPlainInput(value: unknown): value is Readonly<Record<string, unknown>>;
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
export declare function measureValue(measure: InputMeasure, value: unknown): void;
/**
 * Adds each of `values` to `measure`: the positional arguments of a call, its content, or the
 * entries of a batch. The list itself is not a value the host supplied and is not counted. An
 * element that is `undefined`, or a hole, is the empty value and counts one.
 */
export declare function measureValues(measure: InputMeasure, values: readonly unknown[]): void;
/**
 * Adds a map of named values to `measure` as the one record it is passed as: props, a state, a
 * patch or arguments by name. One the host left out is an empty record, which is one.
 */
export declare function measureRecord(measure: InputMeasure, fields: unknown): void;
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
export declare function measureInputSize(value: unknown, limit?: number): number;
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
export declare function readHostValue(value: unknown, path: string, fresh?: boolean): NxCanonicalValue;
/**
 * A copy of a value a host passed that shares no array and no plain object with it, for a caller
 * that holds the value after its call returns: a session, whose host may change what it passed.
 * It is {@link readHostValue}'s `fresh` reading. A value that reading would refuse is returned as
 * it is, and so is whatever a later reading refuses it with, by the same path.
 */
export declare function ownHostValue<T>(value: T): T;
/**
 * Requires `fields` to be the plain object a host passes named values in: props, a state, a patch
 * or arguments by name.
 */
export declare function requirePlainRecord(fields: unknown, path: string): void;
/**
 * Requires `values` to be the array a host passes a list of values in: positional arguments,
 * content or a batch. Anything else that holds values, a `Set` or an object with a length, would
 * be measured as one value and read as none.
 */
export declare function requireHostList(values: unknown, path: string): void;
/** Reads a map of named values a host passed, as {@link readHostValue} reads any value. */
export declare function readHostRecord(fields: NxHostRecord, path: string): Record<string, NxCanonicalValue>;
/**
 * Reads each of `values`, a call's content or the entries of its batch, as {@link readHostValue}
 * reads any value, by the path `pathOf` gives its index; `path` names the list itself. The list
 * is returned as it is when nothing was left out of any, unless `fresh` asks for copies.
 */
export declare function readHostValues(values: readonly NxHostValue[], path: string, pathOf: (index: number) => string, fresh?: boolean): readonly NxCanonicalValue[];
export declare function decodeHostRecord(value: NxRecordObject): NxRecordObject;
