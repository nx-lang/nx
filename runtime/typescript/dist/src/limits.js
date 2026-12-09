/**
 * The limits an evaluation runs under, and the options, usage and origin reports a host passes with
 * a call.
 */
/** The default of {@link NxRuntimeOptions.maxCallDepth}. */
export const NX_DEFAULT_MAX_CALL_DEPTH = 100;
/** The default of {@link NxRuntimeOptions.maxRangeLength}. */
export const NX_DEFAULT_MAX_RANGE_LENGTH = 1_000_000;
/**
 * How deeply expressions may nest across every call of one evaluation: the bound the Rust runtime
 * holds. The call depth is the host's to raise, so it cannot be what keeps evaluation inside the
 * engine's stack; this bound is fixed.
 */
export const MAX_EXPRESSION_NESTING = 1000;
/**
 * The UTF-16 code units of a string per operation it costs, where its length is charged: when a
 * concatenation produces it and when it is written for the host.
 */
export const TEXT_UNITS = 64;
