/**
 * The session entry: `renderOnce`, which renders a root of a program once through the template
 * engine and returns the value a host mirror would read from the first batch, built by a value
 * sink from the ops (`value-sink.ts`).
 *
 * <para>This is the guarded build's source and the metered build's: the package build bundles it
 * twice, with `METERED` false for `@nx-lang/ir-runtime/session`, which charges fuel and holds no
 * attribution code, and true for `@nx-lang/ir-runtime/session/metered`, which also counts events
 * by site and fills the `meter` option.</para>
 */
import { type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { type NxPreparedModule } from "../image.js";
import { type NxPreparedProgram } from "../link.js";
import { type HoleBodies } from "./bodies.js";
import { type NxSessionOptions } from "./options.js";
import { sessionInternals } from "./session.js";
export { NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_COMPONENT_DEPTH, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH, NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES, type NxSessionOptions, } from "./options.js";
export type { NxMeterReport, NxMeterSite } from "./meter.js";
export { startSession, type NxActionDispatch, type NxIrItemFailure, type NxRealizeItemOptions, type NxSession, type NxSessionDispatched, type NxSessionEffect, type NxSessionLimits, type NxSessionStart, } from "./session.js";
export type { NxReloadEntry, NxReloadOptions, NxReloadReport, NxSessionReloaded } from "./reload.js";
export type { NxSink, SinkFrame, SinkValue, StreamTemplateEntry, StreamTypeEntry } from "./sink.js";
/** The options a render reads: those of the API, and in the metered build where to report what it ran. */
type RenderOptions = NxSessionOptions & {
    readonly meter?: unknown;
};
/** What one render gave, for the package's own tests: the first batch as well as the value. */
export interface Rendered {
    readonly value: NxCanonicalValue;
    /** The first batch, which the metered build alone writes. */
    readonly batch: Uint8Array | undefined;
    readonly fuel: number;
    readonly liveNodes: number;
    /** The rows and leaf items the build held. */
    readonly liveItems: number;
    /** How many holes and conditions the build ran as exact reads, exact props among them, which the metered build alone counts. */
    readonly exactReads: number | undefined;
    /** How many held constructions' fragments were made with no run, which the metered build alone counts. */
    readonly heldFragments: number | undefined;
}
/**
 * Renders the root entrypoint `root` of the entry module once, a function or a component, with
 * `args` by name, and returns its value with every authored component replaced by what its body
 * renders. A handler in the value is an `ActionHandler` record whose `token` is the stream's
 * token as a string. Nothing is kept after the call.
 *
 * <para>The render runs under fuel and the session guards, each with the Rust runtime's default
 * (`maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`, `maxLiveItems`,
 * `maxCallDepth`, `maxRangeLength`, `maxInputSize`); one that is exceeded fails the call with
 * `nx-ir-resource-limit`, naming the limit. `maxLiveNodes` and `maxLiveItems` are checked as the
 * output grows. `maxBatchCells` is read and checked as an option, but the render hands no batch to
 * a host, so it does not bind it. `maxOperations` and `origins` are ignored. With
 * `usage`, `usage.fuel` is the fuel the call spent when it returns. Every image of the program
 * must carry a templates section.</para>
 */
export declare function renderOnce(program: NxPreparedProgram | NxPreparedModule, root: string, args?: NxHostRecord, options?: NxSessionOptions): NxCanonicalValue;
/**
 * @internal What the package's own tests read of a render: the fuel and the live nodes beside the
 * value, and the render run over other hole bodies; and, in the metered build alone, the first
 * batch, the stage 1 reading of one (`mirrorValue`) and what a test reads of a session (`dump`,
 * `clone`, `setLimits`, `probe`). Not part of the API.
 */
export declare const $session: {
    render(program: NxPreparedProgram | NxPreparedModule, root: string, args?: NxHostRecord, options?: RenderOptions, bodies?: HoleBodies): Rendered;
    bodies: HoleBodies;
    metered: boolean;
    /** The stage 1 reading of a first batch (`mirror-value.ts`); in the metered build alone. */
    mirrorValue?: (batch: Uint8Array) => NxCanonicalValue;
} & Partial<NonNullable<typeof sessionInternals>>;
