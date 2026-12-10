/**
 * A session: one live output of a program that takes inputs and writes what changes, with the
 * members of `sdk-wasm`'s `NxSession` (add-typescript-session D1), as the Rust session's `mod.rs`
 * runs it.
 *
 * <para>The session holds two points of its live tree: `now`, which every input changes, and
 * `flushed`, what the last batch left the host holding. Each call works on a fork of `now`
 * (`live.ts`) and writes the stream tables through their journal; a call that fails drops its fork
 * and undoes what it wrote, and a failed flush goes back to `flushed` and discards the inputs
 * since (D5).</para>
 */
import { type NxIrDiagnostic, type NxPreparedModule } from "../image.js";
import { type NxPreparedProgram } from "../link.js";
import type { NxMeterReport } from "./meter.js";
import { type NxSink } from "./sink.js";
/** The limits of a session, with the Rust runtime's names and defaults. */
export interface NxSessionLimits {
    /** The fuel of one call: each hole run, instantiation, call, iteration and handler costs one. */
    maxFuel?: number;
    /** How deeply template instances may nest. */
    maxInstanceDepth?: number;
    /** The most nodes the output may hold, checked each time the count rises. */
    maxLiveNodes?: number;
    /** The most rows of for blocks and items of leaves the session may hold, checked as `maxLiveNodes` is. */
    maxLiveItems?: number;
    /** The most 32-bit cells one batch may hold. */
    maxBatchCells?: number;
    /** How deeply function calls may nest in one computation. */
    maxCallDepth?: number;
    /** How deeply component instances may nest. */
    maxComponentDepth?: number;
    /** The most integers one range may hold when a loop iterates it. */
    maxRangeLength?: number;
    /** Checked as every limit is and then ignored: this runtime has no stack budget. */
    maxStackBytes?: number;
    /** The largest input one call may be given, as the IR runtimes measure it. Unlimited when left out. */
    maxInputSize?: number;
}
/** What a session starts from. */
export interface NxSessionStart {
    /** The root entrypoint of the entry module: a function or a component. */
    root: string;
    arguments?: Readonly<Record<string, unknown>>;
    /** The root values of the environment, by name. */
    environment?: Readonly<Record<string, unknown>>;
    limits?: NxSessionLimits;
    /** Keeps what `undoFlush` needs. Refused with a sink. */
    keepUndo?: boolean;
}
/** An action a handler produced that no handler of the session took. */
export interface NxSessionEffect {
    /** The component that emitted the action, or `null` for a handler no component owns. */
    component: string | null;
    action: unknown;
}
export interface NxSessionDispatched {
    effects: readonly NxSessionEffect[];
    /** The tokens of the batch that name no handler the output holds any more. */
    stale: readonly number[];
}
/** One in-process dispatch: the token of a handler value, and the action as a canonical host value with its `$type`. */
export interface NxActionDispatch {
    token: number;
    action: Readonly<Record<string, unknown>>;
}
export interface NxRealizeItemOptions {
    node: number;
    template: string;
    items: string;
    index: number;
    item: string;
    indexParam?: string;
}
/** A realized item that failed in a flush, with the runtime's diagnostics. */
export interface NxIrItemFailure {
    item: number;
    diagnostics: readonly NxIrDiagnostic[];
}
/** A session; see {@link startSession}. `R` is what a call that writes ops returns: the batch, or what the sink's `end` gave. */
export interface NxSession<R = Uint8Array> {
    /** What the first build wrote. */
    readonly firstBatch: R;
    /** Runs the handlers a dispatch batch names. */
    dispatch(batch: Uint8Array): NxSessionDispatched;
    /** Runs handlers by token with no bytes: one dispatch batch that takes the next inbound sequence number. */
    dispatchActions(actions: readonly NxActionDispatch[]): NxSessionDispatched;
    /** The sequence number the next dispatch batch must carry. */
    readonly nextDispatchSequence: number;
    setArguments(values: Readonly<Record<string, unknown>>): void;
    setEnvironment(values: Readonly<Record<string, unknown>>): void;
    realizeItem(options: NxRealizeItemOptions): number;
    releaseItem(item: number): void;
    itemFailures(): readonly NxIrItemFailure[];
    /** Runs what the inputs since the last flush changed, and writes it; `undefined` when nothing is to be said. */
    flush(): R | undefined;
    /** Writes the whole output again as a new epoch. */
    reset(): R;
    undoFlush(): readonly string[];
    readonly liveNodes: number;
    /** The fuel the last call spent. */
    readonly fuelSpent: number;
    dispose(): void;
    [Symbol.dispose](): void;
}
/**
 * Starts a session: builds the root entrypoint `options.root` of `program` with
 * `options.arguments`, and holds its output live. Without a sink the session writes value-stream
 * batches, the first of which is `firstBatch`; with one, each call that writes ops gives them to
 * the sink once the call has succeeded, and returns what the sink's `end` gave.
 *
 * <para>A failed call throws `NxIrRuntimeError` and leaves the session as it was before the call,
 * but for a failed `flush` or `reset`, which discards the inputs since the last flush and names
 * them in the note of the first diagnostic. A sink that throws breaks the session
 * (`nx-session-sink`) until `reset`.</para>
 */
export declare function startSession(program: NxPreparedProgram | NxPreparedModule, options: NxSessionStart): NxSession;
export declare function startSession<R>(program: NxPreparedProgram | NxPreparedModule, options: NxSessionStart & {
    sink: NxSink<R>;
}): NxSession<R>;
/**
 * What a session's component instances are told apart by, as the Rust session's tests write it:
 * each identity path written out, in the order of the texts, with the state there, and each reload
 * path, in tree order, with the state there. A state value is written as an identity path writes
 * data.
 */
export interface NxSessionIdentity {
    readonly states: readonly (readonly [string, readonly string[]])[];
    readonly instances: readonly (readonly [string, readonly string[]])[];
    /**
     * For each entry of `instances`, what the tree says of the instance by itself: the reload path
     * of the instance that encloses it, or `null` for none, and the keys of the keyed rows between.
     */
    readonly enclosing: readonly (readonly [string | null, readonly string[]])[];
}
/** @internal What the metered entry's `$session` reads of a session; `undefined` in the guarded build. */
export declare const sessionInternals: {
    dump: (session: NxSession<unknown>) => unknown;
    clone: <R>(session: NxSession<R>) => NxSession<R>;
    setLimits: (session: NxSession<unknown>, limits: NxSessionLimits) => void;
    liveItems: (session: NxSession<unknown>) => number;
    identity: (session: NxSession<unknown>) => NxSessionIdentity;
    takeMeterReport: (session: NxSession<unknown>) => NxMeterReport;
    probe: import("./probe.js").Probe;
} | undefined;
