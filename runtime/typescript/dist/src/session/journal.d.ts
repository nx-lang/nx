/**
 * What a session holds beside its live tree and writes in place: the stream tables, the handler
 * table, the marks of the next flush, and the journal that takes their writes back, as the Rust
 * session's `Journaled` (`tables.rs`) has them.
 *
 * <para>The live tree is restored after a failed call by putting back the tree the call started
 * from (`live.ts`). These tables are plain maps the session owns outright: a call writes them in
 * place and every write pushes one record onto the journal that says how to undo it. A call that
 * fails undoes back to where it started; a failed flush undoes back to the last successful flush;
 * a successful flush drops the journal. With `keepUndo` the journal keeps one more interval, the
 * records of the last flush interval, whose length is {@link Journaled.settled}.</para>
 *
 * <para>Every method that changes a table journals what it does, and the tables are private to
 * the class, so no write skips the journal.</para>
 */
import type { KeptInput } from "../environment.js";
/** Whether a computation is to run in the flush under way: clean, to be checked, or to run. */
export declare const Mark: {
    readonly clean: 0;
    readonly check: 1;
    readonly run: 2;
};
/** A computation: its slot and which of the slot's computations, as one number. */
export type CompRef = number;
export declare function compRef(slot: number, index: number): CompRef;
export declare function compSlot(at: CompRef): number;
export declare function compIndex(at: CompRef): number;
/**
 * The computations that read a cell, or that watch a slot: a list of exactly them while they are
 * few, and a set past a few (`live.ts`). Most cells have one to three readers (a row's item is read by
 * the holes of its row), and a set for each was most of what a row's cells held (the design's
 * *As built (part C3)* of add-typescript-session); a cell every row reads keeps a set.
 */
export type Refs = readonly CompRef[] | ReadonlySet<CompRef>;
export declare function refsCount(refs: Refs): number;
/** The computations of `refs`, ascending. */
export declare function refsSorted(refs: Refs): CompRef[];
/** What the marks read of a computation's record. */
export interface MarkedComp {
    readonly inputs: readonly KeptInput[];
    readonly overridden: boolean;
    readonly captured: boolean;
    readonly sources: readonly number[];
    readonly around: number;
}
/** What the marks read of the live tree. */
export interface MarkedTree {
    /** The slot whose computations a flush is running. */
    readonly running: number | undefined;
    /** Whether slot `id` is held. */
    holds(id: number): boolean;
    /** The parent of slot `id`, or `undefined` for the root and for a slot that is gone. */
    parentOf(id: number): number | undefined;
    compOf(at: CompRef): MarkedComp | undefined;
    /** How many computations the own part of slot `id` holds, numbered from 0. */
    computations(id: number): number;
    /** How many computations the levels of slot `id` hold, numbered from `LEVEL` (D10). */
    levelComputations(id: number): number;
    /** The watchers of a place: a slot's own part or one of its levels, as `live.ts`'s `At` numbers it. */
    watchersOf(source: number): Refs | undefined;
}
/** A string the stream may hold: its id once sent, how many live values hold it, and whether a type or a template does. */
export interface SentString {
    readonly id: number | undefined;
    readonly count: number;
    readonly pinned: boolean;
}
/** A handler the output holds, and the token the last batch that wrote it gave it. */
export interface Held<T> {
    readonly handler: T;
    token: number | undefined;
}
/** Whether a record's inputs may depend on one of `keys`; with no keys, on anything of the environment. */
export declare function readsAny(inputs: readonly KeptInput[], keys: ReadonlySet<string> | undefined): boolean;
/**
 * The stream tables, the handler table and the marks, with the journal of their writes. `T` is a
 * handler as the engine holds it.
 */
export declare class Journaled<T = unknown> {
    #private;
    /** Where the journal stands: a call that fails undoes back to the position it started at. */
    get position(): number;
    /** How many of the first records are of the last flush interval, kept for `undoFlush`. */
    get settled(): number;
    /** After a successful flush: with `keep` the records since the flush before become the kept interval, and without it the journal is dropped. */
    settle(keep: boolean): void;
    clear(): void;
    /** Undoes every write since the last successful flush. */
    undoAll(): void;
    /** Undoes both segments: back to the flush before the last successful one. */
    undoFlush(): void;
    /** Undoes back to `position`, where a call started. */
    undoTo(position: number): void;
    get nextString(): number;
    /** Counts one more live value that holds `text`. */
    holdString(text: string): void;
    /** Counts one live value fewer that holds `text`. One no value holds is noted, to be freed by the next batch. */
    releaseString(text: string): void;
    /**
     * The id of a string as a batch writes it, and whether this call gave it: a string not sent yet
     * takes the next id. With `pinning` a type or a template names it, and it is never freed.
     */
    stringId(text: string, pinning: boolean): readonly [number, boolean];
    /** Forgets every noted string no value holds, and returns the ids of those that were sent, ascending. */
    freeStrings(): number[];
    typeId(key: number): number | undefined;
    /** The schema key of each stream type, by its wire id. */
    get typeKeys(): readonly number[];
    /** Gives a type the next wire id. */
    addType(key: number): number;
    templateId(key: string): number | undefined;
    /** Gives a template the next id, in order of first instantiation. */
    addTemplate(key: string): number;
    /** The handler a token names, if the output holds it. */
    handler(token: number): T | undefined;
    /** The token the last batch gave the handler a handle names. */
    tokenOf(handle: number): number | undefined;
    /** Holds a handler the output places, and returns its handle. A handle is internal: no batch carries one. */
    hold(handler: T): number;
    /** Lets go of a handler no live value holds: its token is retired. The handle is free once the batch is written. */
    release(handle: number): void;
    /**
     * The token of a handler value as a batch writes it: the next token, each time the value is
     * written, so tokens follow the order of the batch's ops.
     */
    sendHandler(handle: number): number;
    /** Frees the handles released since the last batch: no op of a later batch names one. */
    freeReleased(): void;
    /** How many tokens and handles the table holds. */
    get handlerSizes(): readonly [number, number];
    /** Forgets every id the stream gave: strings, types, templates and tokens start again from `0`. Held handlers stay held. */
    reset(): void;
    isMarked(id: number): boolean;
    isBelow(id: number): boolean;
    markOf(at: CompRef): number;
    /** Whether a computation of slot `id` is marked. */
    holdsMark(live: MarkedTree, id: number): boolean;
    /** Whether the own part of slot `id` may hold a marked computation. */
    ownMayHoldMark(id: number): boolean;
    /** Notes that a flush ran the own part of slot `id` and left none of its computations marked. */
    ownRan(id: number): void;
    get marksEmpty(): boolean;
    /** How many computations are owed a run no flush has charged yet. */
    get deferredCount(): number;
    isDeferred(at: CompRef): boolean;
    /**
     * Notes computations a write reached that would run to the value they hold: none is marked, so
     * the flush visits none, and each is owed one run. A computation marked later is marked to run
     * and owed nothing ({@link mark}), and one whose slot is freed is owed nothing either.
     */
    defer(ats: readonly CompRef[]): void;
    /** Takes the computations owed a run, ascending: the flush charges each and they are owed nothing. */
    takeDeferred(): CompRef[];
    /** Marks every computation owed a run to run, as the write that reached it would have. */
    markDeferred(live: MarkedTree): void;
    /** Clears the mark of slot `id`, and returns whether it was marked. */
    clearMarked(id: number): boolean;
    clearBelow(id: number): void;
    /** Clears the mark of a computation, and returns the mark it had. */
    clearMark(at: CompRef): number;
    /** Marks a computation, and its slot for the flush to visit. A mark never lowers the one it has. */
    mark(live: MarkedTree, at: CompRef, mark: number): void;
    /** Marks slot `id` for the next flush to visit, and notes every slot above it. */
    markSlot(live: MarkedTree, id: number): void;
    /**
     * Marks the computations whose environment takes entries from `source`, a slot or a level: with `environment`
     * the ones that read a value of `keys` (every reader with no keys) have their records checked,
     * and one that read through an override of its place runs; with `around` what captured the
     * entries runs.
     */
    markWatchers(live: MarkedTree, source: number, environment: boolean, keys: ReadonlySet<string> | undefined, around: boolean): void;
    /** Clears every mark of slot `id`, which is being freed, while it still says how many computations it has. */
    clearSlot(live: MarkedTree, id: number): void;
    /**
     * @internal What a test reads of the tables, and nothing in the guarded build: `dump`, the tables
     * in a canonical form for a comparison of two sessions, in which `handler` names a handler; and
     * `clone`, a copy that shares nothing a later write changes, the tables and the journal whole,
     * as a copy of a session copies them.
     */
    static readonly internals: {
        dump<T_1>(tables: Journaled<T_1>, handler: (held: T_1) => unknown): unknown;
        clone<T_1>(tables: Journaled<T_1>): Journaled<T_1>;
    } | undefined;
}
