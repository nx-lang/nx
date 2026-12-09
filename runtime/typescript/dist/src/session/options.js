/**
 * The limits `renderOnce` runs under: the session options of the Rust runtime, by the names they
 * have in diagnostics.
 */
import { fail } from "../image.js";
import { NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_RANGE_LENGTH } from "../limits.js";
/** The default of {@link NxSessionOptions.maxFuel}: ten million units. */
export const NX_DEFAULT_MAX_FUEL = 10_000_000;
/** The default of {@link NxSessionOptions.maxInstanceDepth}. */
export const NX_DEFAULT_MAX_INSTANCE_DEPTH = 500;
/** The default of {@link NxSessionOptions.maxComponentDepth}. */
export const NX_DEFAULT_MAX_COMPONENT_DEPTH = 100;
/** The default of {@link NxSessionOptions.maxLiveNodes}: one million nodes. */
export const NX_DEFAULT_MAX_LIVE_NODES = 1_000_000;
/** The default of {@link NxSessionOptions.maxLiveItems}: four million rows and leaf items. */
export const NX_DEFAULT_MAX_LIVE_ITEMS = 4_000_000;
/** The default of {@link NxSessionOptions.maxBatchCells}: 16,777,216 cells. */
export const NX_DEFAULT_MAX_BATCH_CELLS = 1 << 24;
const defaults = {
    maxFuel: NX_DEFAULT_MAX_FUEL,
    maxInstanceDepth: NX_DEFAULT_MAX_INSTANCE_DEPTH,
    maxComponentDepth: NX_DEFAULT_MAX_COMPONENT_DEPTH,
    maxLiveNodes: NX_DEFAULT_MAX_LIVE_NODES,
    maxLiveItems: NX_DEFAULT_MAX_LIVE_ITEMS,
    maxBatchCells: NX_DEFAULT_MAX_BATCH_CELLS,
    maxCallDepth: NX_DEFAULT_MAX_CALL_DEPTH,
    maxRangeLength: NX_DEFAULT_MAX_RANGE_LENGTH,
};
/**
 * Reads the limits out of a render's options, with the default of each one left out. A limit that
 * is not a non-negative safe integer is refused with `nx-ir-options`, naming it.
 */
export function readSessionLimits(options) {
    const read = (name) => {
        const value = options[name];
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
        maxLiveItems: read("maxLiveItems") ?? defaults.maxLiveItems,
        maxBatchCells: read("maxBatchCells") ?? defaults.maxBatchCells,
        maxCallDepth: read("maxCallDepth") ?? defaults.maxCallDepth,
        maxRangeLength: read("maxRangeLength") ?? defaults.maxRangeLength,
        maxInputSize: read("maxInputSize"),
    };
}
