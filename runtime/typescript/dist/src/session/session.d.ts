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
import { setFoldBounds } from "./engine.js";
import { setAppendFault, setAppendShortcut, setDeferral } from "./flush.js";
import { type Census } from "./live.js";
import type { NxMeterReport, NxMeterSite } from "./meter.js";
import { setExactRecordFault } from "./place.js";
import { type NxReloadOptions, type NxSessionReloaded } from "./reload.js";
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
/**
 * What `realizeItem` is asked for: one item of a templated list, built by calling the list's
 * template with it.
 */
export interface NxRealizeItemOptions {
    /** The id of the list's element node, as the session's output names it. */
    node: number;
    /** The name of the element's field that holds the template, a function. */
    template: string;
    /** The name of the element's field that holds the items. */
    items: string;
    /** The item's position among the items. */
    index: number;
    /** The name of the template's parameter that takes the item. */
    item: string;
    /** The name of the template's parameter that takes the item's index, for a template that has one. */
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
    /**
     * Builds one item of a templated list and returns its id, which the next flush's batch names in
     * an `ITEM_REALIZE` op. An item the session holds already, found by its key or, with no key, its
     * position, gives the id it has and builds nothing. A failed call builds nothing and takes no
     * id. Refused with `nx-session-item` on a sink that takes no items.
     */
    realizeItem(options: NxRealizeItemOptions): number;
    /** Lets a realized item go: the next flush frees what it holds and says `ITEM_RELEASE`. An id the session does not hold is ignored. */
    releaseItem(item: number): void;
    /** The realized items the last flush or reset emptied because building them failed, each with its diagnostics. */
    itemFailures(): readonly NxIrItemFailure[];
    /** Runs what the inputs since the last flush changed, and writes it; `undefined` when nothing is to be said. */
    flush(): R | undefined;
    /** Writes the whole output again as a new epoch. */
    reset(): R;
    /**
     * Takes back the last successful flush or reset of a session started with `keepUndo`, for a
     * host that could not apply its batch: the session holds what it held after the flush before,
     * and the inputs since are discarded and returned by name, those the undone call flushed first.
     * One call is undone: with nothing to undo the call fails with `nx-session-undo` and changes
     * nothing.
     */
    undoFlush(): readonly string[];
    /**
     * Swaps `program` into the session: builds the root of the same name again under it, from the
     * session's root arguments, root environment values and component state, the inputs not yet
     * flushed included, and returns a reset batch in the next epoch with the report of what started
     * over. State is kept per component instance, matched by reload path, when its state declaration
     * is unchanged and every value it holds fits the new program. With `resetAll` every instance
     * starts over. A reload that fails changes nothing.
     */
    reload(program: NxPreparedProgram | NxPreparedModule, options?: NxReloadOptions): NxSessionReloaded<R>;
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
    census: (session: NxSession<unknown>) => Census;
    /** How many runs the session's engine deferred and charged with none made (part C3). */
    deferredRuns: (session: NxSession<unknown>) => number;
    /**
     * The fuel and the meter sites the session's last run that failed charged before it failed,
     * which the session itself reports nothing of; `undefined` when none failed since the last
     * take. Test-only, as Rust's `Session::take_failed_call` (review RF89).
     */
    takeFailedCall: (session: NxSession<unknown>) => {
        fuel: number;
        sites: NxMeterSite[];
    } | undefined;
    identity: (session: NxSession<unknown>) => NxSessionIdentity;
    takeMeterReport: (session: NxSession<unknown>) => NxMeterReport;
    probe: import("./probe.js").Probe;
    shortcutCheck: {
        on: boolean;
        fragments: number;
        props: number;
        propsNormalized: number;
        kept: number;
        keptPlaced: number;
        keptForgot: number;
        keptData: number;
        appended: number;
        appendedEmpty: number;
        appendPlans: boolean;
        appendedOntoNone: number;
        exactRecords: number;
    };
    /** Lowers the fold bounds of the sessions started from here on (`foldBounds` of a session script); `undefined` puts them back. */
    setFoldBounds: typeof setFoldBounds;
    /** Turns part C3's deferral of exact reads off (`false`) or back on, for every session. */
    setDeferral: typeof setDeferral;
    /** Turns the append shortcut of a keyed loop's rerun off (`false`) or back on, for every session. */
    setAppendShortcut: typeof setAppendShortcut;
    /** Moves the append shortcut's splice by an offset, a fault its check must catch; 0 takes it out. */
    setAppendFault: typeof setAppendFault;
    /** Makes the direct write of an exact prop's record leave its computation marked, a fault its check must catch; `false` takes it out. */
    setExactRecordFault: typeof setExactRecordFault;
} | undefined;
