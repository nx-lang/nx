/**
 * @internal What the metered build counts of the session's own mechanism, for the package's tests
 * (`$session.probe`): the journaled table writes, the pages and slots a call copied, and a fault a
 * test plants. The guarded build holds none of it: every use is behind the `metered` constant.
 */
const metered = typeof METERED === "undefined" ? true : METERED;
export const probe = {
    tableWrites: 0, pageCopies: 0, slotCopies: 0, partCopies: 0, wholeCopies: 0, guards: 0, faultAfterWrites: undefined, faultAtCall: false,
};
/** The error a planted fault throws: no diagnostic, as a panic of the Rust session is none. */
export class ProbeFault extends Error {
    constructor(where) {
        super(`A planted fault ${where}.`);
        this.name = "ProbeFault";
    }
}
/** Counts one journaled table write, after its record is kept, and throws the planted fault when its count is reached. */
export function tableWrite() {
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
export function callEntry() {
    if (metered && probe.faultAtCall) {
        probe.faultAtCall = false;
        throw new ProbeFault("at a call's entry");
    }
}
export function pageCopy() {
    if (metered) {
        probe.pageCopies += 1;
    }
}
export function slotCopy() {
    if (metered) {
        probe.slotCopies += 1;
    }
}
export function partCopy() {
    if (metered) {
        probe.partCopies += 1;
    }
}
export function wholeCopy() {
    if (metered) {
        probe.wholeCopies += 1;
    }
}
export function guard() {
    if (metered) {
        probe.guards += 1;
    }
}
