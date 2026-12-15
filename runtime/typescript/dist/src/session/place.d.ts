/**
 * Building the live tree: blocks, items, template instances and component instances, and the ops
 * that create what they place, as the Rust session's `place.rs` builds them.
 */
import { NxFragment } from "../evaluate.js";
import { type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { type PreparedDeclaration } from "../image.js";
import type { LinkedModule } from "../link.js";
import { type Looped } from "./bodies.js";
import { type Sv } from "./commit.js";
import { type Engine, type PropHoles, type StreamInfo } from "./engine.js";
import { type At, type BlockSlot, type Cell, type ComponentPart, type Ctx, type Id, type Made, type Placed } from "./live.js";
import { type Site } from "./meter.js";
import { type Declared } from "./schema.js";
/** Where a value is placed, for the markup formulas it holds: the slot whose position it is, and the declaration of its node. */
export interface Position {
    readonly id: Id;
    /** The level of slot `id` the position is under, when it is one (D10); a block's own part otherwise. */
    readonly level?: number;
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
}
/** A block position to build: where its node is, what its computation is charged at and how its content is placed. */
export interface Spec {
    readonly linked: LinkedModule;
    readonly module: number;
    readonly declaration: PreparedDeclaration;
    readonly node: number;
    readonly site: Site | undefined;
    readonly within: Site | undefined;
    readonly body: boolean;
    readonly ctx: Ctx;
}
/** A new block under `parent`, with no content yet. */
export declare function newBlock(engine: Engine, parent: Id, spec: Spec): Id;
/**
 * A new block for the content of realized item `id`: the body of the item's function, as the root
 * function's body stands under the root.
 */
export declare function itemBlock(engine: Engine, id: Id, linked: LinkedModule, module: number, declaration: PreparedDeclaration, ns: number): Id;
/** The block position of a node nested in `spec`'s: a branch, a loop body, a sequence element or a provide body. */
export declare function childSpec(engine: Engine, spec: Spec, node: number, items: boolean): Spec;
/** Runs the condition of an if block, and returns the node of the branch taken. */
export declare function runIf(engine: Engine, id: Id): number | undefined;
/** Builds the branch an if block took as its content. */
export declare function buildBranch(engine: Engine, id: Id, taken: number | undefined): void;
/** Runs the items of a for block, and its keys, which must not repeat. */
export declare function runFor(engine: Engine, id: Id): Looped;
/** Builds one row of the for block `id` at `position`, and returns it; the block does not hold it yet. */
export declare function buildRow(engine: Engine, id: Id, position: number, item: NxCanonicalValue, key: NxCanonicalValue | undefined): Id;
/** How many items of the stream a row's body is. */
export declare function rowLen(engine: Engine, row: Id): number;
/** Runs override `index` of a provide scope, and returns the `$env` entry it gives. */
export declare function runOverride(engine: Engine, id: Id, index: number): NxCanonicalValue;
/** The site a run of a leaf's computation is charged at, or `undefined` for a leaf whose run costs nothing. */
export declare function leafSite(engine: Engine, block: BlockSlot): Site | undefined;
/** Runs the computation of a leaf, and returns its value. */
export declare function runLeaf(engine: Engine, id: Id): NxCanonicalValue;
/** What kind of block a node is. */
export declare function blockKind(block: BlockSlot): "if" | "for" | "seq" | "provide" | "leaf";
/** Builds the content of a new block. */
export declare function fill(engine: Engine, id: Id): void;
/** Sets the `$env` entries override `index` of a provide scope gave. */
export declare function setEntry(engine: Engine, id: Id, index: number, entry: readonly NxCanonicalValue[]): void;
/** Charges one `key` event for each item's key and refuses a key an earlier item of the run has. */
export declare function matchKeys(engine: Engine, block: BlockSlot, looped: Looped, keys: readonly NxCanonicalValue[]): void;
/**
 * Whether a key is told from every other key by the value itself, as a `Set` or a `Map` compares
 * values: a text, a boolean, or a number that is neither `-0`, which a `Set` takes for `0` and a
 * signature does not, nor a NaN. Two such keys have one {@link signature} exactly when they are
 * the same value, and none has the signature of a list, a record, a fragment or a handler, so a
 * table of plain keys beside a table of signatures finds what one table of signatures finds.
 */
export declare function plainKey(value: NxCanonicalValue): boolean;
/** What matching one key costs: one, and more for long text and for what a list or a record holds. */
export declare function keyCost(value: NxCanonicalValue): number;
/** A value as a key tells data apart: what a host would see written, with a fragment by the template node it constructs and its captures. */
export declare function signature(engine: Engine, value: NxCanonicalValue): string;
/**
 * The items a leaf's value is: normalized at the leaf's field, every markup formula built as the
 * fragment of its markup, and every list spliced. The second result is whether the value was a
 * list.
 */
export declare function itemsOf(engine: Engine, block: Position, ctx: Ctx, value: NxCanonicalValue, normalize: boolean): [NxCanonicalValue[], boolean];
/** Places the items of a new leaf. */
export declare function fillLeaf(engine: Engine, id: Id, ctx: Ctx, values: readonly NxCanonicalValue[], listed: boolean): void;
/** Places the item at `index` of a leaf, and counts the strings its values hold. */
export declare function placeItem(engine: Engine, owner: Id, index: number, value: NxCanonicalValue, hint: Declared, ns: number): Placed;
/** Counts every string occurrence in the values of an item a live node now holds. */
export declare function holdPlaced(engine: Engine, placed: Placed): void;
/** How many items of the stream a placed item is. */
export declare function placedLen(engine: Engine, placed: Placed): number;
/**
 * Places a value in a field, in a hole or at the root, under the block `owner`: every fragment it
 * holds is instantiated and every authored component's descriptor becomes a component instance.
 */
export declare function place(engine: Engine, owner: Id, value: NxCanonicalValue, hint: Declared, ns: number): Placed;
/** What an op names for something placed and kept: a node by its id, and an inline value whole. */
export declare function refs(engine: Engine, placed: Placed): Sv;
/** Appends the items of the stream a placed item is. */
export declare function refsInto(engine: Engine, placed: Placed, out: Sv[]): void;
/** Appends the items of the stream a block's content is, in order. */
export declare function blockRefs(engine: Engine, id: Id, out: Sv[]): void;
/** The whole value of a block's content: its one item, a list of its items, or `empty`. */
export declare function compose(engine: Engine, id: Id): Sv;
/**
 * The whole value of position `position` of slot `id` (D10, *Which position a slot answers for*):
 * every position holds the same items, and only its `listed` differs.
 */
export declare function composeAt(engine: Engine, id: Id, position: number): Sv;
/** Sets the engine's hook that creates a data node. */
export declare function attachPlace(engine: Engine): void;
/**
 * Places the construction held at a level's body position from its derived `Made` (D10), with no
 * fragment: what {@link instantiateAt} does with the fragment that `Made` was derived from.
 */
export declare function placeBody(engine: Engine, owner: Id, made: Made, ns: number): Placed;
/** Takes the node ids of a template instance whose holes hold their content, and writes its `INSTANCE`. */
export declare function emitInstance(engine: Engine, id: Id): void;
/** The whole value of a stream hole, as an `INSTANCE` writes it. */
export declare function holeValue(engine: Engine, id: Id, index: number): Sv;
export declare function holeCtx(info: StreamInfo, index: number): Ctx;
/** The fragment of the component a component hole of instance `id` constructs: it reads what the instance's fragment captured. */
export declare function holeFragment(engine: Engine, id: Id, src: {
    readonly tnode: number;
    readonly node: number;
}): NxCanonicalValue;
/** Runs a plain computation of a template instance: a default, or a spread group. */
export declare function runPlain(engine: Engine, id: Id, info: StreamInfo, index: number): (NxCanonicalValue | undefined)[];
/**
 * Whether a placement of component `declaration` of `linked` from `fragment` under `owner` folds
 * (D10): its declaration folds, and, when it would start a chain (its owner is no reserved slot),
 * the chain passes none of the per-slot bounds of *References to a level*. The bounds count level
 * 0's captures and computations from the fragment, and the rest from the declaration's walk. A
 * later level is checked again against the cell bound with the cells the levels before it took and
 * its own captures (review RF86): one that does not fit ends the chain as the reserved slot's own
 * part. Exported for the session API test, which drives it with a reserved slot made by hand
 * (review RF92).
 */
export declare function folds(engine: Engine, owner: Id, linked: LinkedModule, declaration: PreparedDeclaration, fragment: Pick<NxFragment, "linked" | "template" | "tnode">, captures: number): boolean;
/** How the template node of the component instance or level `id` gives its props. */
export declare function propsAt(engine: Engine, id: At): PropHoles | "whole";
/**
 * Runs one computation of a component instance's template node and keeps what it gave: a hole,
 * which is one hole run, or the node's literals and child constructions. In a `build` an exact
 * prop is read from the cells with no run ({@link exactProp}).
 */
export declare function runProp(engine: Engine, id: At, holes: PropHoles, index: number, build?: boolean): void;
/**
 * Makes {@link recordExact} mark its computation to be checked where it clears the mark
 * (`$session.setExactRecordFault` of the metered build), so that a test can show that its check
 * reads the direct write before `Engine.record` runs over it. The guarded build holds none of it.
 */
export declare function setExactRecordFault(on: boolean): void;
/** The value of prop `prop` of a component instance, from what the computations of its template node gave. */
export declare function propValue(engine: Engine, id: At, holes: PropHoles, prop: number): NxCanonicalValue;
/** Binds each emit of a component instance to the handler its hole gave. */
export declare function setEmits(engine: Engine, id: At, holes: PropHoles): void;
/**
 * Runs the one computation of a component instance's template node whose props are one evaluation:
 * its construction, which gives the descriptor whose fields are the props. Each hole of the node
 * is one hole run.
 */
export declare function runProps(engine: Engine, id: At): Record<string, NxCanonicalValue>;
/**
 * Writes a component instance's props, its emits and the layers its descriptor carried from the
 * descriptor's fields. The props of an instance that has some are written as cells are, so their
 * readers run again.
 */
export declare function setProps(engine: Engine, id: At, descriptor: Record<string, NxCanonicalValue>): void;
/**
 * Starts a component instance whose props are set: its state from its defaults, evaluated once and
 * forced at every depth, and its body.
 */
export declare function start(engine: Engine, id: At, part?: ComponentPart): void;
/** The root function's parameters bound from the host's arguments, as cells by slot. */
export declare function rootArguments(engine: Engine, found: PreparedDeclaration, args: NxHostRecord): (readonly [number, Cell])[];
/** The props of the root component normalized from the host's arguments, by prop. */
export declare function rootProps(engine: Engine, root: string, component: PreparedDeclaration, args: NxHostRecord): NxCanonicalValue[];
/** The whole value of the root's content. */
export declare function rootValue(engine: Engine): Sv;
/**
 * Builds the root entrypoint `root` of the entry module with `args` by name, and writes the op
 * that makes its content the root.
 */
export declare function buildRoot(engine: Engine, root: string, args: NxHostRecord): void;
