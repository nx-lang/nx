/**
 * @internal What the metered build counts of the session's own mechanism, for the package's tests
 * (`$session.probe`): the journaled table writes, the pages and slots a call copied, and a fault a
 * test plants. The guarded build holds none of it: every use is behind the `metered` constant.
 */

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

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

export const probe: Probe = {
  tableWrites: 0, pageCopies: 0, slotCopies: 0, partCopies: 0, wholeCopies: 0, guards: 0, faultAfterWrites: undefined, faultAtCall: false,
};

/** The error a planted fault throws: no diagnostic, as a panic of the Rust session is none. */
export class ProbeFault extends Error {
  constructor(where: string) {
    super(`A planted fault ${where}.`);
    this.name = "ProbeFault";
  }
}

/** Counts one journaled table write, after its record is kept, and throws the planted fault when its count is reached. */
export function tableWrite(): void {
  if (metered) {
    probe.tableWrites += 1;
    if (probe.faultAfterWrites !== undefined) {
      probe.faultAfterWrites -= 1;
      if (probe.faultAfterWrites <= 0) {
        probe.faultAfterWrites = undefined;
        throw new ProbeFault("after a table write");
      }
    }
  }
}

/** Throws the fault planted at a call's entry. */
export function callEntry(): void {
  if (metered && probe.faultAtCall) {
    probe.faultAtCall = false;
    throw new ProbeFault("at a call's entry");
  }
}

export function pageCopy(): void {
  if (metered) {
    probe.pageCopies += 1;
  }
}

export function slotCopy(): void {
  if (metered) {
    probe.slotCopies += 1;
  }
}

export function partCopy(): void {
  if (metered) {
    probe.partCopies += 1;
  }
}

export function wholeCopy(): void {
  if (metered) {
    probe.wholeCopies += 1;
  }
}

export function guard(): void {
  if (metered) {
    probe.guards += 1;
  }
}
