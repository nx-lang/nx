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
import { KeptStore, type KeptView } from "./kept.js";
import type { SOp, Sv } from "./commit.js";
import { type CompRef, type MarkedComp, type MarkedTree, type Refs } from "./journal.js";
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
    /** The level of the slot the scope is, or {@link OWN} for the slot's own part (D10). */
    readonly level: number;
}
/** The level of a reference that names a slot's own part, and not one of its levels. */
export declare const OWN = -1;
/**
 * The first computation index of a slot's levels: the own part's computations keep the indices from
 * 0 they have in a slot with no levels (D10, *References to a level*).
 */
export declare const LEVEL = 524288;
declare const atBrand: unique symbol;
/**
 * A place of the tree that holds computations, cells and watchers: a slot's own part, or one of the
 * levels a slot holds (a folded stateless placement), by its index from the outermost. One number:
 * the slot's id times 256, plus the level's index plus one for a level.
 */
export type At = number & {
    readonly [atBrand]: true;
};
/** The own part of slot `id`. */
export declare const atOwn: (id: Id) => At;
/** Level `level` of slot `id`. */
export declare const atLevel: (id: Id, level: number) => At;
/** The place `level` names of slot `id`: a level, or the own part for {@link OWN}. */
export declare const atOf: (id: Id, level: number) => At;
/** The slot of `at`. */
export declare const atId: (at: At) => Id;
/** The level of `at`, or {@link OWN}. */
export declare const levelOf: (at: At) => number;
export declare const isLevel: (at: At) => boolean;
/** What names a cell: its kind, the slot that holds it and its index there, as one number. */
export type CellRef = number;
/**
 * The kinds of cell. A `level` cell is a capture or a prop entry of a level of the slot, numbered
 * through the slot's levels, outermost first: each level's captures, then its props.
 */
export declare const CellKind: {
    readonly arg: 0;
    readonly prop: 1;
    readonly state: 2;
    readonly capture: 3;
    readonly item: 4;
    readonly index: 5;
    readonly param: 6;
    readonly level: 7;
};
/**
 * The key of a realized item: the record type that declares the key clause with the values of the
 * key fields, or the item's position. `text` tells two keys of one element apart, and `sort` two
 * keys of one instance: it also names the element's stream node and its two fields.
 */
export interface ItemKey {
    /** The module and declaration of the record type that declares the key clause, or `undefined` for an item keyed by its position. */
    readonly declaring: readonly [number, number] | undefined;
    readonly value: NxCanonicalValue;
    /** The key as an identity path writes it. */
    readonly text: string;
    readonly sort: string;
}
export declare function cellRef(kind: number, id: Id, index: number): CellRef;
/** {@link Refs} as the tree that holds them writes them. */
type RefsW = CompRef[] | Set<CompRef>;
/** A source value, and the computations that read it. */
export interface Cell {
    readonly value: NxCanonicalValue;
    readonly readers: Refs;
}
/** The watchers of a new slot: the shared empty list. */
export declare const NO_WATCHERS: CompRef[];
/** The levels of a slot that holds none: never written. */
export declare const NO_LEVELS: readonly LevelW[];
/** The content of a block before it is filled: a leaf of no item, never written. */
export declare const EMPTY_LEAF: BlockContent;
export declare function newCell(value: NxCanonicalValue): Cell;
/** What a computation read when it last ran. A record is replaced whole, never changed. */
export interface Comp extends MarkedComp {
    readonly cells: readonly CellRef[];
    readonly inputs: readonly KeptInput[];
    /** The revision of the kept results the inputs were last found to hold at. */
    readonly verified: number;
    readonly overridden: boolean;
    readonly captured: boolean;
    /** The slots and levels whose environment the computation reads, nearest first. */
    readonly sources: readonly At[];
    /** How many of the sources supply the overrides a handler or a fragment made here captures. */
    readonly around: number;
}
/** The realized items of an instance that has none. */
export declare const NO_ITEMS: readonly never[];
/** The value entries of an instance that has none: never written. */
export declare const NO_ENTRIES: ValueEntry[];
/** What the live tree holds, by kind, as the Rust session's `Census` counts it and a script names it. */
export interface Census {
    root: number;
    realized: number;
    components: number;
    placements: number;
    instances: number;
    blocks: number;
    rows: number;
    /** The sum of the seven kinds of slot above. */
    slots: number;
    held: number;
    valueEntries: number;
    propCells: number;
    aliases: number;
    /** Folded placements (D10): the levels of every slot, which are no slots. */
    folded: number;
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
    /** The slot's id, which {@link Live.insert} gives it. */
    id: Id;
    /** The generation of the tree that may write the slot in place. */
    generation: number;
    parent: Id | undefined;
    /** The slot's number among the instances the item that placed it made. */
    ordinal: number;
    /** The computations that read the environment this slot's own part supplies. */
    watchers: RefsW;
    /**
     * The folded placements that stand on the slot, outermost first (D10), on a slot that holds any:
     * the one level itself, as most chains are one level, or a list of them. A slot that holds none
     * has no such member, so it costs nothing. A copy of the slot's shell copies the list and shares
     * each level, which has a generation of its own. Read through {@link levelCount} and {@link levelAt}.
     */
    levels?: LevelW | LevelW[] | undefined;
}
/**
 * What a template instance and a component instance have beside the slot: the generation of the
 * tree that may write the slot's own part in place, which a copy of the shell shares (D10, *Copying
 * a written slot*).
 */
interface OwnPart {
    ownGeneration: number;
}
/** A slot that holds levels and has no own part yet, while its chain is being built. */
interface ReservedW extends SlotBase {
    readonly kind: "reserved";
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
/**
 * A scalar hole of a template instance (`ir-templates`' scalar mark): a computation the instance
 * holds, with no block or leaf below it. An entry is replaced whole, never changed.
 */
export interface ValueEntry {
    /** The stream hole it gives. */
    readonly hole: number;
    readonly comp: Comp;
    /** What its last run gave, normalized: the value and, for one item, the item placed. */
    readonly value: NxCanonicalValue;
    readonly placed: Sv | undefined;
    /** Whether the value was a list, as a leaf's `listed` is. */
    readonly listed: boolean;
    /**
     * The branch each `if` or `ifIs` took on the way to the value, outermost first, `NONE` for none:
     * a change of branch writes the field again, as the if block it stands for did.
     */
    readonly branches: readonly number[];
}
/**
 * What a construction held directly at a block position keeps of the leaf it stands for: the
 * computation that made its fragment, which watches the provide scopes around the position, the
 * fragment, how the position's value is placed and whether it was a list. Replaced whole, never
 * changed.
 */
export interface Held {
    readonly comp: Comp;
    /**
     * The fragment, or `undefined` where it is the one the position's `Made` gives again
     * ({@link heldValue}, `lean.ts`): at a level's position, or at a body position whose `Made` is
     * derived (D10, *What a level holds*).
     */
    readonly value: NxCanonicalValue | undefined;
    readonly ctx: Ctx;
    readonly listed: boolean;
    /** The site entered while its computation runs, as the leaf's was. */
    readonly within: Site | undefined;
    /** Where the position's node is: its module and declaration, as the leaf's block held them. */
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
}
/** No slot: the entry of an instance's `holes` for a hole that is a value entry. */
export declare const ENTRY: Id;
/**
 * No slot yet: what a parent names as the content of a block position while the construction held
 * there is being made, before its slot is.
 */
export declare const PENDING: Id;
/** A template instance. */
interface InstanceW extends SlotBase, OwnPart {
    readonly kind: "instance";
    /**
     * A member of the literal, `undefined` until a level stands on the slot: a member added to an
     * object after it is made is held out of it, in a list of its own.
     */
    levels: LevelW | LevelW[] | undefined;
    made: Made;
    /** The derivation's key: module, template, template node and namespace. */
    readonly key: string;
    readonly info: StreamInfo;
    /** The first node id of the instance's run. */
    base: number;
    plain: Plain[];
    /** The block of each stream hole, or {@link ENTRY} for a hole that is a value entry. */
    holes: Id[];
    /** The value entries, in the order of the template's hole list. A computation of one is numbered after the plain computations. */
    entries: ValueEntry[];
    /** When the instance is held directly at a block position. */
    held: Held | undefined;
    /**
     * The realized items of the instance's element nodes, in ascending item id: each item's id and
     * its slot. The list is replaced, never changed, so an instance with none holds no list of its own.
     */
    realized: readonly (readonly [number, Id])[];
    /** The same items by their key's `sort`, ascending: where a key is looked up. Replaced, never changed. */
    keyed: readonly (readonly [string, Id])[];
}
/**
 * A realized item: one call of the function an element's template field holds, for one item of the
 * element's items field, which a host asked for. It stands under the template instance that holds
 * the element, with the function's parameters as its cells and the block of the function's body as
 * its content, as the root function's stand under the root.
 */
interface RealizedW extends SlotBase {
    readonly kind: "realized";
    /** The id the stream knows the item by. */
    readonly item: number;
    /** The element: its stream node in the instance, and its wire id. */
    readonly tnode: number;
    readonly node: number;
    /** The template and items fields, by index in the element's type and by stream hole. */
    readonly template: number;
    readonly items: number;
    readonly templateHole: number;
    readonly itemsHole: number;
    /** The parameter names the host bound the item and its index to. */
    readonly itemParam: string;
    readonly indexParam: string | undefined;
    /** The function the template field held when the item was built, and its declaration. */
    function: NxCanonicalValue;
    linked: LinkedModule;
    module: number;
    declaration: PreparedDeclaration;
    readonly key: ItemKey;
    index: number;
    /** The function's parameters, by slot, and which of them hold the item and the index. */
    args: (readonly [number, Cell])[];
    itemArg: number | undefined;
    indexArg: number | undefined;
    body: Id | undefined;
    readonly ns: number;
    /** The ids of the realized items this one is nested in, outermost first, then its own. */
    readonly chain: readonly number[];
    /** The ops that create its content, while no batch has written them. */
    pending: readonly SOp[] | undefined;
    /** Whether a batch has realized it for the host. */
    written: boolean;
    /** Whether the host released it: the next flush drops it. */
    releasing: boolean;
    /** Whether its content failed in a flush and is empty. */
    failed: boolean;
    /** Whether the flush under way changed an item of its content. */
    dirty: boolean;
    /** What a failed item waits on: its cells and the environment of its position. */
    comp: Comp;
}
/** A component instance, rendered in place. */
interface ComponentW extends SlotBase, ComponentPartW, OwnPart {
    readonly kind: "component";
    /** As {@link InstanceW}'s. */
    levels: LevelW | LevelW[] | undefined;
    body: Id | undefined;
}
/** What a component instance and a level hold of the placement: everything but the slot and the body. */
interface ComponentPartW {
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
    /**
     * For each prop of an expanded placement given as an alias, the cell its hole's node reads: a
     * read of the prop reads that cell, and the entry of `props` holds nothing. Replaced, never changed.
     */
    aliases: readonly (CellRef | undefined)[];
    /** When the instance or placement is held directly at a block position. */
    held: Held | undefined;
}
/**
 * What every level of one component declaration at one namespace shares, kept once per declaration
 * and namespace (`Statics.levelInfo`): the component's identity, how many props it declares, and
 * the `Made` its body position gives by construction (D10, *The `Made` each level keeps*), with
 * {@link BODY} as its creator.
 */
export interface LevelInfo {
    readonly linked: LinkedModule;
    readonly module: number;
    readonly declaration: PreparedDeclaration;
    readonly ns: number;
    /** How many props the component declares: each takes a level cell, an alias's included. */
    readonly props: number;
    /** The derived `Made` of the body position, once a held construction there gave it. */
    body: Made | undefined;
}
/**
 * The creator of a derived `Made` (D10): the body scope of the level above the place that holds
 * it, which {@link creatorAt} gives. A derived `Made` is shared by every place of its body, so it
 * names no slot.
 */
export declare const BODY: ScopeRef;
/**
 * A folded stateless placement (D10): what an expanded placement's component slot held of its
 * own, and nothing the declaration fixes, which its {@link LevelInfo} holds once. It stands on the
 * slot its body makes, between the slot's own part and the slot's parent. Its `made` is level 0's
 * own, and every later level's the derived one its info holds; its `state` is empty;
 * its `held` is the record of the position that holds it, with no fragment.
 */
declare class LevelW implements ComponentPartW {
    #private;
    /** The generation of the tree that may write the level in place. */
    generation: number;
    /** The computations whose environment takes entries from the level. */
    watchers: RefsW;
    made: Made | undefined;
    readonly info: LevelInfo;
    /**
     * How many prop cells, plain entries and alias refs the level holds, two bits each (props, then
     * plain, then aliases), when each list has at most two and they are the fields below; `WIDE` when
     * they are the lists of {@link wide} (speed-up-lean-rows D3: a level of up to two props holds no
     * list). Read through {@link props}, {@link plain} and {@link aliases}, or, on a hot path, through
     * {@link partProp}, {@link partPlain}, {@link partPlainCount} and {@link partAlias}.
     */
    counts: number;
    cell0: Cell | undefined;
    cell1: Cell | undefined;
    plain0: Plain | undefined;
    plain1: Plain | undefined;
    alias0: CellRef | undefined;
    alias1: CellRef | undefined;
    wide: WideLevel | undefined;
    emits: (NxCanonicalValue | undefined)[];
    held: Held | undefined;
    /** The `$env` entries of a construction whose props are evaluated whole (`setProps`); none for most. */
    carried: readonly NxCanonicalValue[];
    /** Its first number among the slot's level cells: its captures, then one for each prop its component declares. */
    readonly cells: number;
    /** Its first computation, counted from {@link LEVEL}. */
    readonly comps: number;
    constructor(generation: number, watchers: RefsW, made: Made | undefined, info: LevelInfo, props: Cell[], emits: (NxCanonicalValue | undefined)[], plain: Plain[], aliases: readonly (CellRef | undefined)[], held: Held | undefined, cells: number, comps: number, carried?: readonly NxCanonicalValue[]);
    /** The prop cells, as a list: a new one for a level that holds them as fields, so a write to it is lost (write through the setter). */
    get props(): Cell[];
    set props(props: Cell[]);
    /** The plain entries, as a list, as {@link props} gives its cells; one is written through {@link setPartPlain}. */
    get plain(): Plain[];
    set plain(plain: Plain[]);
    get aliases(): readonly (CellRef | undefined)[];
    set aliases(aliases: readonly (CellRef | undefined)[]);
    /** A copy that shares nothing a write changes in place: each cell and plain entry list copied. */
    copy(generation: number): LevelW;
    get linked(): LinkedModule;
    get module(): number;
    get declaration(): PreparedDeclaration;
    get ns(): number;
    get state(): Cell[];
    /** How many level cells it may use: its captures, then one for each prop its component declares. */
    get cellCount(): number;
}
/** The lists of a level that holds more than two of one (`LevelW.wide`). */
interface WideLevel {
    readonly props: Cell[];
    readonly plain: Plain[];
    readonly aliases: readonly (CellRef | undefined)[];
}
/** Prop cell `index` of a component instance or a level, with no list made for a level. */
export declare function partProp(part: ComponentPart, index: number): Cell | undefined;
/** How many prop cells a component instance or a level holds, with no list made for a level. */
export declare function partPropCount(part: ComponentPart): number;
/** How many plain entries a component instance or a level holds, with no list made for a level. */
export declare function partPlainCount(part: ComponentPart): number;
/** Plain entry `index` of a component instance or a level, with no list made for a level. */
export declare function partPlain(part: ComponentPart, index: number): Plain | undefined;
/** How many alias refs a component instance or a level holds, with no list made for a level. */
export declare function partAliasCount(part: ComponentPart): number;
/** Alias ref `index` of a component instance or a level, with no list made for a level. */
export declare function partAlias(part: ComponentPart, index: number): CellRef | undefined;
/** Writes plain entry `index`, one the part holds, of a writable component instance or level. */
export declare function setPartPlain(part: WritablePart, index: number, plain: Plain): void;
/** The value entry of stream hole `hole` of an instance, by its index among the entries. */
export declare function entryOf(instance: {
    readonly holes: readonly Id[];
    readonly entries: readonly ValueEntry[];
}, hole: number): number | undefined;
type View<T> = {
    readonly [K in keyof T]: RefsW extends T[K] ? Refs : T[K] extends Set<infer U> ? ReadonlySet<U> : T[K] extends (infer U)[] ? readonly U[] : T[K];
};
export type RootSlot = View<RootW>;
export type BlockSlot = View<BlockW>;
export type RowSlot = View<RowW>;
export type InstanceSlot = View<InstanceW>;
export type ComponentSlot = View<ComponentW>;
export type RealizedSlot = View<RealizedW>;
export type ReservedSlot = View<ReservedW>;
export type LevelSlot = View<LevelW>;
/** A component instance or a level, as {@link Live.componentAt} gives it. */
export type ComponentPart = View<ComponentPartW>;
export type WritablePart = ComponentPartW;
export type Slot = RootSlot | BlockSlot | RowSlot | InstanceSlot | ComponentSlot | RealizedSlot | ReservedSlot;
/** A slot as {@link Live.writable} gives it. */
export type Writable = RootW | BlockW | RowW | InstanceW | ComponentW | RealizedW | ReservedW;
/**
 * What a new slot is made from: the slot whole, as one object literal that {@link Live.insert}
 * keeps and writes the id, the generation and the parent of. Its base members are
 * {@link NEW_ID}, {@link NEW_GENERATION}, `parent: undefined`, `ordinal: 0` and {@link NO_WATCHERS},
 * and for a template instance or a component instance `ownGeneration:` {@link NEW_GENERATION} and
 * `levels: undefined`.
 */
export type NewSlot = Writable;
/** The id and the generation a slot literal is written with before {@link Live.insert} gives it its own. */
export declare const NEW_ID: Id;
export declare const NEW_GENERATION = 0;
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
    /**
     * The position of {@link running} whose computations run: a level's index, or -1 for the own part
     * (D10, *TypeScript's deferral*). A reader of the running slot in another position may be deferred.
     */
    runningLevel: number;
    constructor(from?: Live);
    /**
     * The results kept across calls, with the revision of each root value of the environment, to
     * read: the store may be the last flushed tree's too, so the view has no member that writes.
     */
    get kept(): KeptView;
    /** The kept results, to write: copied whole the first time a call writes them. */
    keptMut(): KeptStore;
    /** A tree that holds what this one holds and shares its pages. This one is not written again. */
    fork(): Live;
    /**
     * What the tree holds now, for a step of the call that may fail and be taken back: a fork, which
     * shares every page. This tree goes on under a new generation, so what it writes from here it
     * copies first, and the snapshot keeps what it was given.
     */
    snapshot(): Live;
    /**
     * Puts back what {@link snapshot} took, but for the node id runs and the kept results, which stay
     * as the step left them: the runs it took stay taken until the batch is written, and what it kept
     * is the call's.
     */
    restore(held: Live): void;
    get(id: Id): Slot | undefined;
    holds(id: Id): boolean;
    parentOf(id: Id): Id | undefined;
    /** How many slot ids the tree has given. */
    get size(): number;
    block(id: Id | undefined): BlockSlot | undefined;
    instance(id: Id | undefined): InstanceSlot | undefined;
    component(id: Id | undefined): ComponentSlot | undefined;
    row(id: Id | undefined): RowSlot | undefined;
    realized(id: Id | undefined): RealizedSlot | undefined;
    /** The slot of realized item `item`. */
    itemSlot(item: number): Id | undefined;
    /** The realized items, in ascending id, each with its slot. */
    itemSlots(): (readonly [number, Id])[];
    /** The first realized item, in ascending id. */
    firstItem(): Id | undefined;
    /** The lowest item id that is not realized. */
    freeItem(): number;
    holdItem(item: number, slot: Id): void;
    /** Lets go of item id `item` when `slot` holds it. */
    letItem(item: number, slot: Id): void;
    get root(): RootSlot;
    made(id: Id): Made | undefined;
    generation(id: Id): number;
    scopeRef(id: Id, body: boolean): ScopeRef;
    /** The scope of a slot's own part or of one of its levels. */
    scopeRefAt(at: At, body: boolean): ScopeRef;
    /** The levels slot `id` holds, outermost first, as a list: for what is no step of a flush (a census, a reload, identity). */
    levels(id: Id): readonly LevelSlot[];
    /** How many levels slot `id` holds. */
    levelCount(id: Id): number;
    level(at: At): LevelSlot | undefined;
    /** What the slot's parent sees of slot `id`: its outermost level, or its own part. */
    outer(id: Id): At;
    /**
     * The place a walk upward goes to from `at`: from the own part to the innermost level, from a
     * level to the one outside it, and from the outermost level, or the own part of a slot with no
     * levels, to the slot's parent.
     */
    up(at: At): At | undefined;
    /** The place that holds position `position` of slot `id`: level `position` while there is one, and the own part otherwise. */
    position(id: Id, position: number): At;
    /** The component instance or the level `at` names. */
    componentAt(at: At): ComponentPart | undefined;
    /** The fragment a level or an own part was placed from. */
    madeAt(at: At): Made | undefined;
    /** The first computation index of `at`: 0 for an own part, and from {@link LEVEL} for a level. */
    compBase(at: At): number;
    /** The held record of the position that holds `at`, a level or an own part. */
    heldCompAt(at: At): CompRef | undefined;
    /** What the position that holds `at` keeps of its leaf. */
    heldAt(at: At): Held | undefined;
    /** What slot `id`'s outer position keeps of its leaf, when a construction is held there. */
    held(id: Id): Held | undefined;
    /** Sets what the position that holds `at` keeps of its leaf. */
    setHeld(at: At, held: Held): void;
    /** The cell a read of prop `index` of `at` reads: an alias's source, or the prop's own cell. */
    propRef(at: At, index: number): CellRef;
    /** The cell prop `index` of `at` holds itself, whether or not the prop reads an alias. */
    propCellRef(at: At, index: number): CellRef;
    /** The cell of capture `index` of `at`. */
    captureRef(at: At, index: number): CellRef;
    alive(scope: ScopeRef): boolean;
    /** The instance that owns node `node`. */
    owner(node: number): Id | undefined;
    /** Every slot id in use, ascending. */
    ids(): IterableIterator<Id>;
    /** @internal What the tree holds, for a test to compare two points; nothing in the guarded build. */
    static readonly internals: {
        dump(live: Live): unknown;
    } | undefined;
    /**
     * The slot `id`, to write: the write barrier. A slot of an older generation is copied first,
     * and its page before it, so the trees this one was forked from keep theirs.
     */
    writable(id: Id): Writable;
    writableBlock(id: Id): BlockW;
    writableRow(id: Id): RowW;
    /** Template instance `id`, to write its own part: the own part's barrier, past the shell's. */
    writableInstance(id: Id): InstanceW;
    /** Component instance `id`, to write its own part: the own part's barrier, past the shell's. */
    writableComponent(id: Id): ComponentW;
    /** Level `at`, to write: the level's barrier, past the shell's. The slot's other levels and its own part are not copied. */
    writableLevel(at: At): LevelW;
    /** The component instance or the level `at` names, to write. */
    writableComponentAt(at: At): WritablePart;
    writableRealized(id: Id): RealizedW;
    get writableRoot(): RootW;
    /** The node id runs, to allocate from or release to. */
    get writableRuns(): NodeRuns;
    /** Adds a slot under `parent`, and returns its id. */
    insert(parent: Id | undefined, slot: NewSlot): Id;
    /**
     * Makes `slot` the content of a position under `owner`: built into `owner` when it is a reserved
     * slot, as its own part (D10, *The slot a body makes*), and a new slot under it otherwise.
     */
    buildInto(owner: Id, slot: NewSlot): Id;
    /**
     * Adds a level for `part`, a placement whose declaration declares `props` props, to reserved slot
     * `id`, after its other levels: its cells and computations are numbered after theirs.
     */
    addLevel(id: Id, made: Made, info: LevelInfo): At;
    /**
     * Inserts under `owner` the reserved slot a chain of levels starts on (D10), with its first level,
     * for `made`, already in it: the slot is made in its final shape, `levels` a member of its literal,
     * so that it gains no member later (speed-up-lean-rows D3: the shape it would change to is held
     * by no object once the slot's own part is built into it, and a full collection that keeps no
     * maps clears it from the code that embeds it). The first level's cells and computations start at
     * 0, so it needs nothing of the slot.
     */
    insertReserved(owner: Id, made: Made, info: LevelInfo): At;
    /** Removes a slot, and returns what it held. Its id is free at once, with a new generation. */
    remove(id: Id): Slot | undefined;
    /** Gives the `count` node ids from `base` to `instance`, or to none. */
    own(base: number, count: number, instance: Id | undefined): void;
    cell(cell: CellRef): Cell | undefined;
    /** Sets the value of a cell, whoever reads it. */
    setCell(cell: CellRef, value: NxCanonicalValue): void;
    compOf(at: CompRef): Comp | undefined;
    /**
     * Whether computation `at` is numbered among its slot's levels: an index from {@link LEVEL} on a
     * slot that holds levels. A slot with none numbers its own part's computations from 0 with no
     * bound, so there an index past {@link LEVEL} is its own part's (review RF84).
     */
    namesLevel(at: CompRef): boolean;
    /** The place that holds computation `at`: one of its slot's levels, or the own part. */
    compPlace(at: CompRef): At;
    /** The level whose computations hold `at`, an index from {@link LEVEL}, read in one lookup of its slot. */
    levelOfComp(at: CompRef): LevelSlot | undefined;
    /**
     * How many items of the stream the content at a block position is: a block's, a held template
     * instance's one node, or a held component's body's. The levels of a slot add nothing: every
     * position of the slot holds what its own part holds.
     */
    lenOf(id: Id | undefined): number;
    /** Whether the content at a block position is a list whatever it holds, as the slot's parent reads it: position 0 of the slot. */
    listedOf(id: Id | undefined): boolean;
    /**
     * Whether position `position` of slot `id` is a list whatever it holds (D10, *Which position a
     * slot answers for*): position 0 is the slot's outer position, and position `k + 1` the body
     * position of level `k`. A level's position answers by the flag of its held record; the own
     * part's by a block's flag, or by its held record's.
     */
    listedAt(id: Id, position: number): boolean;
    /** How many items of the stream stream hole `hole` of `instance` holds: its value entry's item, or its block's. */
    holeLen(instance: InstanceSlot, hole: number): number;
    /** Names `child` as the content of block position `parent`: the root's, a row's, a component's body, an if block's branch or a provide scope's body. */
    setChild(parent: Id, child: Id | undefined): void;
    /** How many computations the levels of slot `id` hold, numbered from {@link LEVEL} (review RF56). */
    levelComputations(id: Id): number;
    /** How many computations the own part of slot `id` holds, numbered from 0. */
    computations(id: Id): number;
    /** The watchers of a slot's own part or of a level. */
    watchersOf(source: At): Refs | undefined;
    /**
     * Records what the computation `at` read: it leaves the cells it reads no more and joins those
     * it reads now, and watches the slots that supply its environment when it read any of it.
     */
    record(at: CompRef, cells: readonly CellRef[], inputs: readonly KeptInput[], overridden: boolean, captured: boolean, verified: number): void;
    /**
     * The record of a new computation `at` that read `cells` and nothing else at revision `verified`,
     * with `at` joined to the readers of each cell: what {@link record} writes for it over the empty
     * record it starts with, which the caller writes itself (`recordExact` in `place.ts`;
     * speed-up-lean-rows D4).
     */
    newRecord(at: CompRef, cells: readonly CellRef[], inputs: readonly KeptInput[], verified: number): Comp;
    /** Marks the record of `at` as found to hold at revision `verified`. */
    verify(at: CompRef, verified: number): void;
    /** Takes a computation that is gone, whose record was `comp`, out of what it read. */
    forget(at: CompRef, comp: Comp): void;
}
/**
 * The place a walk upward goes to from `at`, given `slot`, the slot `at` names: {@link Live.up}
 * with the slot already read, as the walks hold it.
 */
export declare function upFrom(slot: Slot, at: At): At | undefined;
/** How many levels `slot` holds. */
export declare function levelCount(slot: Slot): number;
/** Level `index` of `slot`, outermost first. */
export declare function levelAt(slot: Slot, index: number): LevelSlot | undefined;
/** Whether `below` is in the body of level `at`: a later level of the same slot, or its own part, pending or built. */
export declare function levelBody(at: At, below: At): boolean;
/** The scope a computation of the block or row `id` runs in: the nearest row, instance or component body at or above it, or the root. */
export declare function scopeAt(live: Live, id: Id): ScopeRef;
/**
 * The scope a computation at `at` runs in: a level's body, or the nearest row, template instance,
 * component body or level body at or above a slot's own part, or the root.
 */
export declare function scopeAtPlace(live: Live, at: At): ScopeRef;
/**
 * The scope that made `made`, the `Made` of place `at`: its own creator, or for a derived one
 * ({@link BODY}) the body scope of the level above `at`, whose body position `at` is.
 */
export declare function creatorAt(live: Live, at: At, made: Made): ScopeRef | undefined;
/** Whether two scopes are one. */
export declare function sameScope(left: ScopeRef | undefined, right: ScopeRef | undefined): boolean;
/**
 * How many template instances, or how many component steps, are at or above `id`: a slot is one
 * instance when its own part is a template instance, and each of its levels is a component step, as
 * its own part is when it is a component instance (D10, *Building*).
 */
export declare function depthOf(live: Live, id: Id, kind: "instance" | "component"): number;
/**
 * The environment of the position of `child`, a slot's own part or a level, as `$env` entries,
 * outermost first: the provide scopes, the stamps of the template instances and the layers of the
 * component instances and levels above it. `own` is whether the layers of `child` itself are among
 * them, as they are for the holes of an instance and the body of a component.
 */
export declare function environmentOf(live: Live, child: At, own: boolean): readonly NxCanonicalValue[];
/**
 * The environment of a position under `start` whose content is `child`: the walk of
 * {@link environmentOf} from `start` up. A level reads as the stateless component slot it folds.
 */
export declare function environmentUnder(live: Live, start: At | undefined, child: At): readonly NxCanonicalValue[];
/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body, and a
 * level's, starts from nothing.
 */
export declare function aroundOf(live: Live, child: At, own: boolean): readonly NxCanonicalValue[];
/** The overrides written around a position under `start` whose content is `child`: the walk of {@link aroundOf} from `start` up. */
export declare function aroundUnder(live: Live, start: At | undefined, child: At): readonly NxCanonicalValue[];
export {};
