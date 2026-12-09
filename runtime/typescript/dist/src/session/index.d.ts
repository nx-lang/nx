/**
 * The session entry: `renderOnce`, which renders a root of a program once through the template
 * engine and returns the value a host mirror reads from the first batch.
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
import type { StaticValue, StreamTemplate } from "./derive.js";
import { type Sv } from "./encode.js";
import { type NxSessionOptions } from "./options.js";
import { type SchemaType } from "./schema.js";
export { NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_COMPONENT_DEPTH, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH, NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES, type NxSessionOptions, } from "./options.js";
export type { NxMeterReport, NxMeterSite } from "./meter.js";
/** The options a render reads: those of the API, and in the metered build where to report what it ran. */
type RenderOptions = NxSessionOptions & {
    readonly meter?: unknown;
};
/** What one render gave, for the package's own tests: the first batch as well as the value. */
export interface Rendered {
    readonly value: NxCanonicalValue;
    readonly batch: Uint8Array;
    readonly fuel: number;
    readonly liveNodes: number;
    /** The rows and leaf items the build held. */
    readonly liveItems: number;
}
/**
 * @internal What a first build's sink receives, before part B1's commit numbers and checks the ops
 * (design D4): each op of the build's log in order, with its types as schema keys, its strings as
 * text and its templates as derived. Part H times a `DomSink` prototype through it. Not part of
 * the API.
 */
export interface FirstBuildSink {
    begin(frame: FirstBuildFrame): void;
    root(value: Sv): void;
    create(node: number, type: number, fields: readonly (readonly [number, Sv])[]): void;
    createOpen(node: number, named: readonly (readonly [string, Sv])[]): void;
    /** `key` names the stream template, which is the same object for every instance of one key. */
    instance(base: number, key: string, template: StreamTemplate, values: readonly Sv[]): void;
    end(): void;
}
/** @internal What a first build's sink reads of the engine. */
export interface FirstBuildFrame {
    /** The schema type of a key. */
    type(key: number): SchemaType;
    /** A template's static entry as an op's value: typed against field `field` of type `type`. */
    value(value: StaticValue, type: number, field: number): Sv;
    /** The token of a handler, numbered at first use as the encoder numbers it. */
    token(handle: number): number;
}
/** @internal What a first build gave: the batch on the byte path, the op count, fuel and live nodes. */
export interface FirstBuilt {
    readonly batch: Uint8Array | undefined;
    readonly ops: number;
    readonly fuel: number;
    readonly liveNodes: number;
}
/**
 * The first build alone, for the benchmark: `"ops"` stops at the op log, `"batch"` also writes
 * the batch (the byte path, with no mirror), and a sink receives the op log in place of a batch.
 */
declare function start(program: NxPreparedProgram | NxPreparedModule, root: string, args: NxHostRecord, options: NxSessionOptions, output: "ops" | "batch" | FirstBuildSink): FirstBuilt;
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
 * @internal What the package's own tests read of a render: the first batch, the fuel and the live
 * nodes beside the value, and the render run over other hole bodies. Not part of the API.
 */
export declare const $session: {
    render(program: NxPreparedProgram | NxPreparedModule, root: string, args?: NxHostRecord, options?: RenderOptions, bodies?: HoleBodies): Rendered;
    start: typeof start;
    bodies: HoleBodies;
    metered: boolean;
};
