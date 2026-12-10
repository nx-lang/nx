/**
 * The live tree a build makes: the root, blocks, rows, template instances and component
 * instances, each under the slot that placed it, as the Rust session's `live.rs` holds them.
 *
 * <para>The slots are held by id in pages of 256, and a tree is forked for each call
 * (add-typescript-session D5): a fork shares every page with the tree it was made from, and copies
 * a page, and a slot of it, the first time it writes one. Every write of a slot goes through
 * {@link Live.writable}, which is the write barrier; the types a reader gets are read-only, so a
 * write that skips it does not compile. A tree that was forked is never written again.</para>
 */
import type { NxCanonicalValue } from "../host.js";
import type { PreparedDeclaration, PreparedField } from "../image.js";
import type { LinkedModule } from "../link.js";
import type { StreamInfo } from "./engine.js";
import type { KeptInput } from "../environment.js";
import type { Sv } from "./commit.js";
import { type CompRef, type MarkedComp, type MarkedTree } from "./journal.js";
import { NodeRuns } from "./tables.js";
import type { Site } from "./meter.js";
import type { Declared } from "./schema.js";
/** A declared field a template names: a record's, a union case's or a component's prop. */
export interface FieldRef {
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
    readonly fields: readonly PreparedField[];
    readonly field: number;
    /** Whether the field is a component's prop, which a diagnostic names as one. */
    readonly props: boolean;
}
/** How the content of a block position is placed. */
export interface Ctx {
    /** The declared item type of the field the content goes to. */
    readonly hint: Declared;
    /** The namespace context of the position. */
    readonly ns: number;
    /** The declared field a leaf's value is normalized at. */
    readonly field: FieldRef | undefined;
    /** The function whose result the content is, normalized at its declared result type. */
    readonly result: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
    } | undefined;
    /** Whether the position is under a loop or a sequence, so a value is some of the field's items. */
    readonly items: boolean;
}
/** The id of a slot. */
export type Id = number;
/** The root's slot. */
export declare const ROOT: Id;
/**
 * A scope: the slot whose cells a computation's frame is read from, with the slot's generation
 * when the reference was made, so that one to a slot since removed is known. `body` tells a
 * component instance's body, over its props and state, from the computations of its template
 * node, over what its fragment captured.
 */
export interface ScopeRef {
    readonly id: Id;
    readonly generation: number;
    readonly body: boolean;
}
/** What names a cell: its kind, the slot that holds it and its index there, as one number. */
export type CellRef = number;
export declare const CellKind: {
    readonly arg: 0;
    readonly prop: 1;
    readonly state: 2;
    readonly capture: 3;
    readonly item: 4;
    readonly index: 5;
    readonly param: 6;
};
export declare function cellRef(kind: number, id: Id, index: number): CellRef;
/** A source value, and the computations that read it. */
export interface Cell {
    readonly value: NxCanonicalValue;
    readonly readers: ReadonlySet<CompRef>;
}
export declare function newCell(value: NxCanonicalValue): Cell;
/** What a computation read when it last ran. A record is replaced whole, never changed. */
export interface Comp extends MarkedComp {
    readonly cells: readonly CellRef[];
    readonly inputs: readonly KeptInput[];
    /** The revision of the kept results the inputs were last found to hold at. */
    readonly verified: number;
    readonly overridden: boolean;
    readonly captured: boolean;
    /** The slots whose environment the computation reads, nearest first. */
    readonly sources: readonly Id[];
    /** How many of the sources supply the overrides a handler or a fragment made here captures. */
    readonly around: number;
}
export declare const NO_COMP: Comp;
/** What a fragment gave the instance it was placed as. */
export interface Made {
    readonly linked: LinkedModule;
    readonly module: number;
    readonly declaration: PreparedDeclaration;
    readonly node: number;
    readonly template: number;
    readonly tnode: number;
    readonly ns: number;
    /** The scope of the computation that made the fragment. */
    readonly creator: ScopeRef | undefined;
    /** Whether the fragment reads the cells of its creator's scope where it captured none. */
    readonly through: boolean;
    /** The slots the fragment captured, each a cell the instance's computations read. */
    readonly captures: readonly (readonly [number, Cell])[];
    readonly stamps: readonly NxCanonicalValue[];
    readonly around: readonly NxCanonicalValue[];
    readonly environment: readonly NxCanonicalValue[];
    readonly isData: boolean;
}
/** One plain computation of an instance or of a component's template node, and what it gave. */
export interface Plain {
    readonly comp: Comp;
    readonly values: readonly (NxCanonicalValue | undefined)[];
}
/** Something placed and kept: what an op names for it. */
export type Placed = {
    readonly kind: "inline";
    readonly value: Sv;
}
/** A data node: its type (`undefined` for an open record) and what its fields and entries hold. */
 | {
    readonly kind: "data";
    readonly node: number;
    readonly type: number | undefined;
    readonly fields: readonly (readonly [number, Placed])[];
    readonly named: readonly (readonly [string, Placed])[];
} | {
    readonly kind: "instance";
    readonly id: Id;
} | {
    readonly kind: "component";
    readonly id: Id;
} | {
    readonly kind: "list";
    readonly items: readonly Placed[];
};
/** An item of a leaf: the value it was placed from, and what was placed. */
export interface Item {
    readonly value: NxCanonicalValue;
    readonly placed: Placed;
}
export type BlockContent = {
    readonly kind: "leaf";
    readonly items: readonly Item[];
}
/** The branch taken, and its body. */
 | {
    readonly kind: "if";
    readonly taken: number | undefined;
    readonly body: Id | undefined;
} | {
    readonly kind: "for";
    readonly rows: readonly Id[];
} | {
    readonly kind: "seq";
    readonly elements: readonly Id[];
}
/** A provide scope: the `$env` entries each override gave, the override's computations, and the body they are around. */
 | {
    readonly kind: "provide";
    readonly entries: readonly (readonly NxCanonicalValue[])[];
    readonly comps: readonly Comp[];
    readonly body: Id | undefined;
};
interface SlotBase {
    readonly id: Id;
    /** The generation of the tree that may write the slot in place. */
    generation: number;
    parent: Id | undefined;
    /** The slot's number among the instances the item that placed it made. */
    ordinal: number;
    /** The computations that read the environment this slot supplies. */
    watchers: Set<CompRef>;
}
interface RootW extends SlotBase {
    readonly kind: "root";
    /** The root function's parameters, by slot. */
    args: (readonly [number, Cell])[];
    child: Id | undefined;
}
/** A block position: where its node is, what its computation is charged at and how its content is placed. */
interface BlockW extends SlotBase {
    readonly kind: "block";
    readonly linked: LinkedModule;
    readonly module: number;
    readonly declaration: PreparedDeclaration;
    readonly node: number;
    readonly site: Site | undefined;
    readonly within: Site | undefined;
    /** Whether the block is a component's or the root function's body. */
    readonly body: boolean;
    readonly ctx: Ctx;
    comp: Comp;
    content: BlockContent;
    /** How many items of the stream the content is. */
    len: number;
    /** Whether the content is a list, however many items it holds. */
    listed: boolean;
}
/** One row of a for block: the scope that binds the item and its index. */
interface RowW extends SlotBase {
    readonly kind: "row";
    readonly itemSlot: number;
    readonly indexSlot: number | undefined;
    item: Cell;
    index: Cell;
    key: NxCanonicalValue | undefined;
    body: Id | undefined;
}
/** A template instance. */
interface InstanceW extends SlotBase {
    readonly kind: "instance";
    made: Made;
    /** The derivation's key: module, template, template node and namespace. */
    readonly key: string;
    readonly info: StreamInfo;
    /** The first node id of the instance's run. */
    base: number;
    plain: Plain[];
    /** The block of each stream hole. */
    holes: Id[];
}
/** A component instance, rendered in place. */
interface ComponentW extends SlotBase {
    readonly kind: "component";
    /** The fragment that constructed it; `undefined` for the root's and for one a descriptor in data named. */
    made: Made | undefined;
    readonly linked: LinkedModule;
    readonly module: number;
    readonly declaration: PreparedDeclaration;
    readonly ns: number;
    props: Cell[];
    state: Cell[];
    /** The handler bound to each emit, by the emit's index. */
    emits: (NxCanonicalValue | undefined)[];
    /** The computations of its template node. */
    plain: Plain[];
    /** The `$env` entries its descriptor carried, which its body reads inside the place's. */
    carried: readonly NxCanonicalValue[];
    body: Id | undefined;
}
type View<T> = {
    readonly [K in keyof T]: T[K] extends Set<infer U> ? ReadonlySet<U> : T[K] extends (infer U)[] ? readonly U[] : T[K];
};
export type RootSlot = View<RootW>;
export type BlockSlot = View<BlockW>;
export type RowSlot = View<RowW>;
export type InstanceSlot = View<InstanceW>;
export type ComponentSlot = View<ComponentW>;
export type Slot = RootSlot | BlockSlot | RowSlot | InstanceSlot | ComponentSlot;
/** A slot as {@link Live.writable} gives it. */
export type Writable = RootW | BlockW | RowW | InstanceW | ComponentW;
/** What a new slot is made from: everything but what the tree gives it. */
export type NewSlot = Omit<RootW, keyof SlotBase> | Omit<BlockW, keyof SlotBase> | Omit<RowW, keyof SlotBase> | Omit<InstanceW, keyof SlotBase> | Omit<ComponentW, keyof SlotBase>;
/**
 * The live tree of one session at one point: the slots by id, the node ids each instance owns,
 * the free ids and the counts a limit bounds.
 */
export declare class Live implements MarkedTree {
    #private;
    liveNodes: number;
    /** The rows of for blocks and the items of leaves: what `maxLiveItems` bounds. */
    liveItems: number;
    /** The sequence number of the next batch. */
    sequence: number;
    /** The slot whose computation is running. */
    running: Id | undefined;
    constructor(from?: Live);
    /** The results kept across calls, and the revision of each root value of the environment. */
    get kept(): Readonly<KeptStore>;
    /** The kept results, to write: copied whole the first time a call writes them. */
    keptMut(): KeptStore;
    /** A tree that holds what this one holds and shares its pages. This one is not written again. */
    fork(): Live;
    get(id: Id): Slot | undefined;
    holds(id: Id): boolean;
    parentOf(id: Id): Id | undefined;
    watchersOf(id: Id): ReadonlySet<CompRef> | undefined;
    /** How many slot ids the tree has given. */
    get size(): number;
    block(id: Id | undefined): BlockSlot | undefined;
    instance(id: Id | undefined): InstanceSlot | undefined;
    component(id: Id | undefined): ComponentSlot | undefined;
    row(id: Id | undefined): RowSlot | undefined;
    get root(): RootSlot;
    made(id: Id): Made | undefined;
    generation(id: Id): number;
    scopeRef(id: Id, body: boolean): ScopeRef;
    alive(scope: ScopeRef): boolean;
    /** The instance that owns node `node`. */
    owner(node: number): Id | undefined;
    get runs(): NodeRuns;
    /** Every slot id in use, ascending. */
    ids(): IterableIterator<Id>;
    /** What the tree holds, for a test to compare two points. */
    dump(): unknown;
    /**
     * The slot `id`, to write: the write barrier. A slot of an older generation is copied first,
     * and its page before it, so the trees this one was forked from keep theirs.
     */
    writable(id: Id): Writable;
    writableBlock(id: Id): BlockW;
    writableRow(id: Id): RowW;
    writableInstance(id: Id): InstanceW;
    writableComponent(id: Id): ComponentW;
    get writableRoot(): RootW;
    /** The node id runs, to allocate from or release to. */
    get writableRuns(): NodeRuns;
    /** Adds a slot under `parent`, and returns its id. */
    insert(parent: Id | undefined, slot: NewSlot): Id;
    /** Removes a slot, and returns what it held. Its id is free at once, with a new generation. */
    remove(id: Id): Slot | undefined;
    /** Gives the `count` node ids from `base` to `instance`, or to none. */
    own(base: number, count: number, instance: Id | undefined): void;
    cell(cell: CellRef): Cell | undefined;
    /** Sets the value of a cell, whoever reads it. */
    setCell(cell: CellRef, value: NxCanonicalValue): void;
    compOf(at: CompRef): Comp | undefined;
    computations(id: Id): number;
    /**
     * Records what the computation `at` read: it leaves the cells it reads no more and joins those
     * it reads now, and watches the slots that supply its environment when it read any of it.
     */
    record(at: CompRef, cells: readonly CellRef[], inputs: readonly KeptInput[], overridden: boolean, captured: boolean, verified: number): void;
    /** Marks the record of `at` as found to hold at revision `verified`. */
    verify(at: CompRef, verified: number): void;
    /** Takes a computation that is gone, whose record was `comp`, out of what it read. */
    forget(at: CompRef, comp: Comp): void;
}
/** The scope a computation of the block or row `id` runs in: the nearest row, instance or component body at or above it, or the root. */
export declare function scopeAt(live: Live, id: Id): ScopeRef;
/** Whether two scopes are one. */
export declare function sameScope(left: ScopeRef | undefined, right: ScopeRef | undefined): boolean;
/** How many slots of one kind are at or above `id`. */
export declare function depthOf(live: Live, id: Id, kind: "instance" | "component"): number;
/**
 * The environment of the position of `child`, as `$env` entries, outermost first: the provide
 * scopes, the stamps of the template instances and the layers of the component instances above it.
 * `own` is whether the layers of `child` itself are among them, as they are for the holes of an
 * instance and the body of a component.
 */
export declare function environmentOf(live: Live, child: Id, own: boolean): NxCanonicalValue[];
/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body starts
 * from nothing.
 */
export declare function aroundOf(live: Live, child: Id, own: boolean): readonly NxCanonicalValue[];
/**
 * What a session keeps of derived results from one call to the next: the revision counter, the
 * revision at which each root value of the environment last changed, and the variants of each
 * result. A list of variants is replaced, never written in place.
 */
export interface KeptStore {
    revision: number;
    readonly roots: Map<string, number>;
    readonly variants: Map<unknown, readonly unknown[]>;
}
export {};
