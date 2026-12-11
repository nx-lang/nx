/**
 * The limits an evaluation runs under, and the options, usage and origin reports a host passes with
 * a call.
 */
import { NxEnvironment } from "./environment.js";
/**
 * A limit an evaluation reached. `name` is `maxOperations`, `maxInputSize`, `maxCallDepth` or
 * `maxRangeLength` for the limits a host sets, `maxExpressionNesting` for the fixed bound on
 * nesting, or `engine` for a limit of the JavaScript engine, which has no value and depends on
 * where the runtime runs. A session adds its guards' names and `maxValueNesting`, the fixed bound
 * of 256 levels on the state of a component after a patch. The Rust runtime reports the same names
 * for the limits the two share.
 */
export interface NxIrLimit {
    readonly name: string;
    readonly value?: number;
}
export interface NxRuntimeOptions {
    /** How deeply function calls may nest. 100 by default. */
    readonly maxCallDepth?: number;
    /**
     * The most integers one range may hold when a `forRange` iterates it. One million by default.
     *
     * <para>A range makes an enormous loop one token long, so the count is checked before the body
     * runs at all rather than discovered part-way through.</para>
     */
    readonly maxRangeLength?: number;
    /**
     * The most operations one call may cost, counted as `docs/nx-ir-format.md` defines an operation:
     * one per node evaluated, one per item placed in a sequence, and one per 64 UTF-16 code units of
     * a string a concatenation produces. Absent, the call is unlimited.
     *
     * <para>One budget covers one call of an evaluation function and everything it evaluates; for
     * `dispatchComponentActions`, every handler of the batch and the render after it. A host that
     * evaluates code it did not write should set it: the call depth and the range length bound
     * neither work nor allocation. A value that is not a non-negative safe integer is refused with
     * `nx-ir-options`.</para>
     */
    readonly maxOperations?: number;
    /**
     * The largest input one call may be given, measured as `docs/nx-ir-format.md` defines the input
     * size of a call and as {@link measureInputSize} measures one value: one for each value, and one
     * more for every 64 UTF-16 code units of a string, a type name and a field name. Absent, the
     * input is unlimited and nothing is measured.
     *
     * <para>It covers every value the host passes to one call: arguments, props, content, a state,
     * the entries of a batch and a state patch. An instance is not input. A call whose input is
     * larger fails with `nx-ir-resource-limit` whose `limit.name` is `maxInputSize`, before the
     * program is looked at, and measuring stops as soon as the size passes the limit. The limit is
     * separate from `maxOperations`: measuring charges no operation. A value that is not a
     * non-negative safe integer is refused with `nx-ir-options`.</para>
     */
    readonly maxInputSize?: number;
    /**
     * An object of the host's that the runtime reports what the call used to. The runtime removes
     * both members when the call begins and sets them when it ends, whether it returns or throws.
     * An object the runtime cannot write to is refused with `nx-ir-options` before anything runs.
     *
     * <para>Calls that overlap and share one object leave the numbers of whichever ended last, so
     * give each call its own.</para>
     */
    readonly usage?: NxRuntimeUsage;
    /**
     * An object of the host's that the runtime reports where the records of the call's value were
     * constructed to. The runtime sets its `entries` to an empty list when the call begins and, when
     * a call of `evaluateFunction`, `callFunction`, `initializeComponent`, `evaluateComponent` or
     * `dispatchComponentActions` returns, to one entry for each record of the function's value or of
     * the rendered output that has an origin. A call that throws, and every other call, leaves it
     * empty. An object the runtime cannot write to is refused with `nx-ir-options` before anything
     * runs.
     *
     * <para>Only a call given a report gives the records it constructs an origin, so a host that never
     * gives one does no more work than it did before origins existed, and a call's result is the
     * same either way. A record rebuilt from one that has an origin keeps it in any call, so an
     * instance keeps the origins of its state through a dispatch given no report. A record the host
     * passes in has none. A record has an origin only when the image of the module that constructed
     * it carries its debug section. Calls that overlap and share one object leave the entries of whichever ended last, so
     * give each call its own.</para>
     */
    readonly origins?: NxRuntimeOrigins;
    /**
     * The environment the call runs in: the root values a host gives, and the overrides of each
     * component descriptor down to the instance, made with {@link environment} and
     * {@link NxEnvironment.enter}. Absent, the call runs with no root values, so every `env.` read
     * finds an override, a provide of the entry module or the value's default. Its root values and
     * the values of its overrides are checked against their declared types when the call begins.
     */
    readonly environment?: NxEnvironment;
}
/** Where the records of one call's value were constructed, as {@link NxRuntimeOptions.origins} reports it. */
export interface NxRuntimeOrigins {
    /** Opt in to source call-site ancestry, innermost first, without changing construction identity.
     * Useful when a host maps expanded helper output back to authored invocations. */
    readonly includeCallSites?: boolean;
    /**
     * One entry for each record of the value that has an origin, in the order of a depth-first walk
     * of the value: a record before its fields, a list's items in order and a record's fields by
     * name, the walk that numbers handler tokens.
     */
    entries?: NxOriginEntry[];
}
/** One record of a call's value and where it was constructed. */
export interface NxOriginEntry {
    /**
     * The record's JSON pointer (RFC 6901) within the value the host received: `""` for the value
     * itself, `/content/0` for the first item of its `content` field.
     */
    readonly path: string;
    /** Optional call-site ancestry (innermost first), recorded only with includeCallSites. */
    readonly callSites?: readonly NxOriginSite[];
    /** The identity of the module whose source the span indexes. */
    readonly module: string;
    /** The UTF-8 byte offsets, in that module's source, of the element expression that constructed the record. */
    readonly start: number;
    readonly end: number;
}
/** A debug source location; offsets are UTF-8 bytes in the named module. */
export interface NxOriginSite {
    readonly module: string;
    readonly start: number;
    readonly end: number;
}
/** What one call of an evaluation function used, as {@link NxRuntimeOptions.usage} reports it. */
export interface NxRuntimeUsage {
    /**
     * The operations the call used, when `maxOperations` was set; absent otherwise, since with no
     * budget the runtime counts nothing. For a call that returned this is its operation count, the
     * least budget it succeeds under. For one that threw it is what was charged before the failure:
     * a charge the budget refused is not among them, so the number is never more than the budget.
     */
    operations?: number;
    /**
     * The input size of the call, when `maxInputSize` was set and the input was within it; absent
     * otherwise, since input that is refused is not measured to its end.
     */
    inputSize?: number;
    /**
     * The fuel a render spent, set when `renderOnce` returns; absent after any other call, and
     * after a render that threw.
     */
    fuel?: number;
}
/** The default of {@link NxRuntimeOptions.maxCallDepth}. */
export declare const NX_DEFAULT_MAX_CALL_DEPTH = 100;
/** The default of {@link NxRuntimeOptions.maxRangeLength}. */
export declare const NX_DEFAULT_MAX_RANGE_LENGTH = 1000000;
/**
 * How deeply expressions may nest across every call of one evaluation: the bound the Rust runtime
 * holds. The call depth is the host's to raise, so it cannot be what keeps evaluation inside the
 * engine's stack; this bound is fixed.
 */
export declare const MAX_EXPRESSION_NESTING = 1000;
/**
 * The UTF-16 code units of a string per operation it costs, where its length is charged: when a
 * concatenation produces it and when it is written for the host.
 */
export declare const TEXT_UNITS = 64;
