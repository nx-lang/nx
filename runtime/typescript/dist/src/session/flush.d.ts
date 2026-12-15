/**
 * The flush: what changes the live tree after its first build, as the Rust session's `flush.rs`
 * does it. A write of a cell marks its readers; the flush visits the marked slots from the root,
 * parents before children, runs each marked computation again and reconciles what it gives with
 * what the stream holds, writing the ops that change it.
 */
import type { NxCanonicalValue, NxHostRecord } from "../host.js";
import { NxFragment } from "../evaluate.js";
import { type SOp, type Sv } from "./commit.js";
import { type Engine } from "./engine.js";
import { type CompRef } from "./journal.js";
import { type At, type CellRef, type Comp, type Ctx, type Id, type Placed } from "./live.js";
/** A change of the items a block's content is, at offsets in that content. */
export type Change = {
    readonly k: "set";
    readonly at: number;
    readonly value: Sv;
} | {
    readonly k: "splice";
    readonly at: number;
    readonly remove: number;
    readonly insert: Sv[];
} | {
    readonly k: "move";
    readonly from: number;
    readonly to: number;
};
/** Sets the engine's hooks a flush answers. */
export declare function attach(engine: Engine): void;
/**
 * Turns part C3's deferral on or off for every session (`$session.setDeferral` of the metered
 * build), so that a test can run a script both ways and compare the batches, fuel and meter.
 */
export declare function setDeferral(on: boolean): void;
/**
 * Turns the append shortcut of {@link rerunFor} on or off for every session
 * (`$session.setAppendShortcut` of the metered build), so that a test can run a script both ways
 * and compare the batches, fuel and meter.
 */
export declare function setAppendShortcut(on: boolean): void;
/**
 * Moves the splice {@link appendRows} writes by `offset` (`$session.setAppendFault` of the metered
 * build), so that a test can show that its check against the general path's plan fails, through a
 * reload's update of pending inputs too; 0 takes the fault out. The guarded build holds none of it.
 */
export declare function setAppendFault(offset: number): void;
/**
 * Writes a cell. A value the same as the one held, as a host would see them written, changes
 * nothing; another marks every reader to run. Returns whether the value changed.
 */
export declare function write(engine: Engine, cell: CellRef, value: NxCanonicalValue): boolean;
/**
 * Charges the runs the flush owes: each computation a write noted and nothing marked since is
 * charged the run a mark would have made, at the site that run is charged at.
 */
export declare function chargeDeferred(engine: Engine): void;
/** Marks what reads the `$env` entries `source`, a slot or a level, supplies, which changed from `old` to `now`. */
export declare function markEntries(engine: Engine, source: At, old: readonly NxCanonicalValue[], now: readonly NxCanonicalValue[], around: boolean): void;
/** Runs every marked computation of the tree, from the root. */
export declare function update(engine: Engine): void;
export declare function visit(engine: Engine, id: Id): void;
/** The slots a placed item made, outermost first. */
export declare function placedSlots(placed: Placed, out: Id[]): void;
/** The slots under `id`, in the order a flush visits them. */
export declare function children(engine: Engine, id: Id): Id[];
/**
 * Takes the mark of a computation, and returns whether it must run: one marked to run does, and
 * one marked to be checked does unless its record still holds in the environment of its place.
 */
export declare function takeMark(engine: Engine, at: CompRef): boolean;
/**
 * Whether `now` is a fragment of the template instance, component instance or level `id` was
 * placed from: the same template of the same module, made in the same scope.
 */
export declare function keptMade(engine: Engine, id: At, now: NxFragment, ns: number): boolean;
/** Gives an instance or a level that is kept what the fragment that would place it again captured and was stamped with. */
export declare function carry(engine: Engine, id: At, fragment: NxFragment): void;
/**
 * Makes the items of a leaf the items `values` gives, keeping what is the same: an item whose
 * value is unchanged, and an instance the fragment in its place would make again. Returns whether
 * the items of the stream changed.
 */
export declare function reconcile(engine: Engine, id: Id, ctx: Ctx, given: readonly NxCanonicalValue[], listed: boolean): boolean;
export declare function listOps(engine: Engine, node: number, field: number, offset: number, changes: readonly Change[]): void;
export declare function forget(engine: Engine, at: CompRef, comp: Comp): void;
/** Lets go of an inline value a live node no longer holds: its strings are counted out and its handlers' tokens retired. */
export declare function release(engine: Engine, value: Sv): void;
/**
 * Drops what was placed for an item: its instances, component instances and their state, their
 * computations and records, the tokens of its handlers and its nodes. `top` is whether the item
 * is detached itself, and not held by a node that is.
 */
export declare function dropPlaced(engine: Engine, placed: Placed, top: boolean): void;
export declare function dropSlot(engine: Engine, id: Id, top: boolean): void;
/**
 * Writes the whole output again as a first batch would: a reset gave up every id of the session,
 * so nothing is freed, every node takes a new id and every string is counted again.
 */
export declare function reset(engine: Engine): void;
/** Binds the root's arguments again, writing each cell, and returns whether any changed. */
export declare function setArguments(engine: Engine, root: string, args: NxHostRecord): boolean;
/**
 * The ops of a call: its own, then the items whose index changed, the items it released and the
 * nodes it freed, ascending and each once. The runs taken for content that failed are given back
 * with those the call freed.
 */
export declare function finish(engine: Engine): SOp[];
