import type { NxCanonicalValue } from "../host.js";
import type { LinkedModule } from "../link.js";
/** What an exact read answers when ordinary evaluation must decide: a failure, or a value this module does not read. */
export declare const INEXACT: unique symbol;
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
export declare function exactRead(linked: LinkedModule, node: number): ExactRead | undefined;
/**
 * The exact condition `if` node `node` of `linked` has, or `undefined` when it is not an `if`
 * with one. An `if` over a pattern is not exact.
 */
export declare function exactCondition(linked: LinkedModule, node: number): ExactCondition | undefined;
/**
 * How deep an exact read's nodes may nest. A deeper expression is evaluated the ordinary way, which
 * is where the nesting limit is tested, and the derivation never nests deeper than this itself.
 */
export declare const MAX_EXACT_DEPTH = 32;
