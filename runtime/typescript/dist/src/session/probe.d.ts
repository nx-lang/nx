/**
 * @internal What the metered build counts of the session's own mechanism, for the package's tests
 * (`$session.probe`): the journaled table writes, the pages and slots a call copied, and a fault a
 * test plants. The guarded build holds none of it: every use is behind the `metered` constant.
 */
/** The counts, and the fault a test planted. */
export interface Probe {
    /** Journaled table writes. */
    tableWrites: number;
    /** Pages of the live tree copied to be written. */
    pageCopies: number;
    /** Slots of the live tree copied to be written: their shells. */
    slotCopies: number;
    /** Parts of slots copied to be written: an instance's or a component instance's own part, or a level (D10). */
    partCopies: number;
    /** The parts of a live tree copied whole on their first write: free lists, node id runs and the kept-results store. */
    wholeCopies: number;
    /** The steps of a flush that were guarded: a snapshot of the tree taken so that the step alone can fail. */
    guards: number;
    /** A fault thrown once this many more table writes have been journaled; `undefined` for none. */
    faultAfterWrites: number | undefined;
    /** Whether the next call of a session throws a fault as it opens. */
    faultAtCall: boolean;
}
export declare const probe: Probe;
/** The error a planted fault throws: no diagnostic, as a panic of the Rust session is none. */
export declare class ProbeFault extends Error {
    constructor(where: string);
}
/** Counts one journaled table write, after its record is kept, and throws the planted fault when its count is reached. */
export declare function tableWrite(): void;
/** Throws the fault planted at a call's entry. */
export declare function callEntry(): void;
export declare function pageCopy(): void;
export declare function slotCopy(): void;
export declare function partCopy(): void;
export declare function wholeCopy(): void;
export declare function guard(): void;
