/**
 * The limits `renderOnce` runs under: the session options of the Rust runtime, by the names they
 * have in diagnostics.
 */

import { fail } from "../image.js";
import { NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_RANGE_LENGTH, type NxRuntimeOptions } from "../limits.js";

/** The default of {@link NxSessionOptions.maxFuel}: ten million units. */
export const NX_DEFAULT_MAX_FUEL = 10_000_000;
/** The default of {@link NxSessionOptions.maxInstanceDepth}. */
export const NX_DEFAULT_MAX_INSTANCE_DEPTH = 500;
/** The default of {@link NxSessionOptions.maxComponentDepth}. */
export const NX_DEFAULT_MAX_COMPONENT_DEPTH = 100;
/** The default of {@link NxSessionOptions.maxLiveNodes}: one million nodes. */
export const NX_DEFAULT_MAX_LIVE_NODES = 1_000_000;
/** The default of {@link NxSessionOptions.maxBatchCells}: 16,777,216 cells. */
export const NX_DEFAULT_MAX_BATCH_CELLS = 1 << 24;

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

const defaults = {
  maxFuel: NX_DEFAULT_MAX_FUEL,
  maxInstanceDepth: NX_DEFAULT_MAX_INSTANCE_DEPTH,
  maxComponentDepth: NX_DEFAULT_MAX_COMPONENT_DEPTH,
  maxLiveNodes: NX_DEFAULT_MAX_LIVE_NODES,
  maxBatchCells: NX_DEFAULT_MAX_BATCH_CELLS,
  maxCallDepth: NX_DEFAULT_MAX_CALL_DEPTH,
  maxRangeLength: NX_DEFAULT_MAX_RANGE_LENGTH,
} as const;

/**
 * Reads the limits out of a render's options, with the default of each one left out. A limit that
 * is not a non-negative safe integer is refused with `nx-ir-options`, naming it.
 */
export function readSessionLimits(options: NxSessionOptions): SessionLimits {
  const read = (name: keyof SessionLimits): number | undefined => {
    const value: unknown = options[name];
    if (value !== undefined && !(typeof value === "number" && Number.isSafeInteger(value) && value >= 0)) {
      fail("nx-ir-options", `The ${name} option must be a non-negative safe integer, got ${String(value)}.`);
    }
    return value;
  };
  return {
    maxFuel: read("maxFuel") ?? defaults.maxFuel,
    maxInstanceDepth: read("maxInstanceDepth") ?? defaults.maxInstanceDepth,
    maxComponentDepth: read("maxComponentDepth") ?? defaults.maxComponentDepth,
    maxLiveNodes: read("maxLiveNodes") ?? defaults.maxLiveNodes,
    maxBatchCells: read("maxBatchCells") ?? defaults.maxBatchCells,
    maxCallDepth: read("maxCallDepth") ?? defaults.maxCallDepth,
    maxRangeLength: read("maxRangeLength") ?? defaults.maxRangeLength,
    maxInputSize: read("maxInputSize"),
  };
}
