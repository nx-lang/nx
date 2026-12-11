/**
 * A type test, compiled and never run (`tsconfig.types.json`): what a live tree shares with the
 * last flushed one cannot be written but through the accessors that copy it first. `Live.kept` is
 * a view with no member that writes, and the node id runs have no accessor but `writableRuns`.
 */

import type { KeptStore } from "../src/session/kept.js";
import type { Live } from "../src/session/live.js";
import type { NodeRuns } from "../src/session/tables.js";

declare const live: Live;

/** Reads go through the view. */
export const revision: number = live.kept.revision;
export const swept: boolean = live.kept.swept;

// @ts-expect-error The view has no `sweep`: a write goes through `keptMut()`.
live.kept.sweep();
// @ts-expect-error Nor `link`.
live.kept.link(0, []);
// @ts-expect-error Nor `changeRoots`.
live.kept.changeRoots(new Set<string>());
// @ts-expect-error The revision is read-only there.
live.kept.revision = 1;
// @ts-expect-error The view is not the store.
export const store: KeptStore = live.kept;
// @ts-expect-error The runs have no accessor that does not copy them first.
export const shared: NodeRuns = live.runs;

/** The accessors that copy a shared part first give the part to write. */
export const written: KeptStore = live.keptMut();
export const runs: NodeRuns = live.writableRuns;
