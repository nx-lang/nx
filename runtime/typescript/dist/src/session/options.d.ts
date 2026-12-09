/**
 * The limits `renderOnce` runs under: the session options of the Rust runtime, by the names they
 * have in diagnostics.
 */
import { type NxRuntimeOptions } from "../limits.js";
/** The default of {@link NxSessionOptions.maxFuel}: ten million units. */
export declare const NX_DEFAULT_MAX_FUEL = 10000000;
/** The default of {@link NxSessionOptions.maxInstanceDepth}. */
export declare const NX_DEFAULT_MAX_INSTANCE_DEPTH = 500;
/** The default of {@link NxSessionOptions.maxComponentDepth}. */
export declare const NX_DEFAULT_MAX_COMPONENT_DEPTH = 100;
/** The default of {@link NxSessionOptions.maxLiveNodes}: one million nodes. */
export declare const NX_DEFAULT_MAX_LIVE_NODES = 1000000;
/** The default of {@link NxSessionOptions.maxBatchCells}: 16,777,216 cells. */
export declare const NX_DEFAULT_MAX_BATCH_CELLS: number;
/**
 * The options of a render. The guards are always on: each has the default the Rust runtime gives
 * it, and one that is exceeded fails the call with `nx-ir-resource-limit`, naming the limit.
 *
 * <para>A render takes fuel and no operation budget, and reports no origins, so `maxOperations`
 * and `origins` are ignored: one options object can serve a render and an evaluation.</para>
 */
export interface NxSessionOptions extends NxRuntimeOptions {
    /** The fuel of the call: each costed event takes one unit, charged before its work. */
    readonly maxFuel?: number;
    /** How deeply template instances may nest in the live tree. */
    readonly maxInstanceDepth?: number;
    /** How deeply component instances may nest, counting an instance and every one above it. */
    readonly maxComponentDepth?: number;
    /**
     * The most nodes that may be live in the stream after the batch. It is checked when the build
     * ends, and it bounds what the build holds of its placed output: past it the build keeps nothing
     * more of that output while it runs on to the failure, at the fuel, at an error of the program or
     * at this limit. A value the program builds whole before placing it is bounded only by the fuel.
     */
    readonly maxLiveNodes?: number;
    /** The most cells the batch may hold. */
    readonly maxBatchCells?: number;
}
/** The limits of one render, each one set. */
export interface SessionLimits {
    readonly maxFuel: number;
    readonly maxInstanceDepth: number;
    readonly maxComponentDepth: number;
    readonly maxLiveNodes: number;
    readonly maxBatchCells: number;
    readonly maxCallDepth: number;
    readonly maxRangeLength: number;
    /** `undefined` is unlimited. */
    readonly maxInputSize: number | undefined;
}
/**
 * Reads the limits out of a render's options, with the default of each one left out. A limit that
 * is not a non-negative safe integer is refused with `nx-ir-options`, naming it.
 */
export declare function readSessionLimits(options: NxSessionOptions): SessionLimits;
