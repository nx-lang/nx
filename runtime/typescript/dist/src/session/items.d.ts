/**
 * Realized items: the content a host asks for, one item of a list at a time, the way a
 * virtualizing list view asks for its visible rows, as the Rust session's `items.rs` has them.
 *
 * <para>A realized item is one call of the function an element's template field holds, with one
 * item of the element's items field. It stands in the live tree under the template instance that
 * holds the element, as the root function stands under the root: its cells are the function's
 * parameters and its content is the block of the function's body. Everything below it is tracked
 * as anywhere else, so a flush updates it in place.</para>
 */
import { type Engine } from "./engine.js";
import { type Id, type Live } from "./live.js";
/** What a host names to realize an item. */
export interface ItemRequest {
    readonly node: number;
    readonly template: string;
    readonly items: string;
    readonly index: number;
    readonly item: string;
    readonly indexParam: string | undefined;
}
/** What keys the records of one type: the type that declares the key clause, and the names of its key fields in written order. */
export interface KeyInfo {
    readonly declaring: readonly [number, number];
    readonly fields: readonly string[];
}
/** Realizes an item for a host. Returns the item's id and whether it is a new one. */
export declare function realizeItem(engine: Engine, request: ItemRequest): readonly [number, boolean];
/** Takes a host's release of an item: the next flush drops it. Returns whether the session holds the item. */
export declare function releaseItem(engine: Engine, item: number): boolean;
/**
 * What dropping a realized item's slot leaves to do: its record, its content, and its release when
 * a batch has realized it. A released item's nested items go first.
 */
export declare function dropRealized(engine: Engine, id: Id, realized: NonNullable<ReturnType<Live["realized"]>>): void;
/** Releases every realized item with no op, for a reset. */
export declare function dropItems(engine: Engine): void;
/**
 * The realized items of instance `id`: drops those the host released, matches the rest to the
 * items and the template their element holds now, and visits each in ascending id.
 */
export declare function visitItems(engine: Engine, id: Id): void;
/**
 * Visits realized item `id`: writes the ops that create it when no batch has, runs what is marked
 * in its content, builds it again when it failed and something it waits on changed, and writes its
 * content whole when an item of it changed.
 */
export declare function visitItem(engine: Engine, id: Id): void;
