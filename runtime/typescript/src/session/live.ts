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
import { KeptStore, dumpInput, type KeptView } from "./kept.js";
import type { SOp, Sv } from "./commit.js";
import { compIndex, compRef, compSlot, refsSorted, type CompRef, type MarkedComp, type MarkedTree, type Refs } from "./journal.js";
import { pageCopy, slotCopy, wholeCopy } from "./probe.js";
import { NodeRuns } from "./tables.js";
import type { Site } from "./meter.js";
import type { Declared } from "./schema.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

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
  readonly result: { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration } | undefined;
  /** Whether the position is under a loop or a sequence, so a value is some of the field's items. */
  readonly items: boolean;
}

/** The id of a slot. */
export type Id = number;

/** The root's slot. */
export const ROOT: Id = 0;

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

export const CellKind = { arg: 0, prop: 1, state: 2, capture: 3, item: 4, index: 5, param: 6 } as const;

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

export function cellRef(kind: number, id: Id, index: number): CellRef {
  return (id * 0x10000 + index) * 8 + kind;
}

const cellKind = (cell: CellRef): number => cell % 8;
const cellId = (cell: CellRef): Id => Math.floor(cell / 0x80000);
const cellIndex = (cell: CellRef): number => Math.floor(cell / 8) % 0x10000;

/** {@link Refs} as the tree that holds them writes them. */
type RefsW = CompRef[] | Set<CompRef>;

/** How many computations a list of them holds before it becomes a set. */
const FEW = 8;

function refsHave(refs: Refs, at: CompRef): boolean {
  return Array.isArray(refs) ? refs.includes(at) : (refs as ReadonlySet<CompRef>).has(at);
}

/** Takes `at` out of `refs`, which its holder may write. */
function refsLeave(refs: RefsW, at: CompRef): void {
  if (Array.isArray(refs)) {
    const found = refs.indexOf(at);
    if (found >= 0) {
      refs.splice(found, 1);
    }
  } else {
    refs.delete(at);
  }
}

/** A source value, and the computations that read it. */
export interface Cell {
  readonly value: NxCanonicalValue;
  readonly readers: Refs;
}

interface CellW {
  value: NxCanonicalValue;
  readers: RefsW;
}

/**
 * The readers of a cell nothing reads, and the watchers of a slot nothing watches: one empty set
 * that is never written. A cell or a slot gets a set of its own at its first reader ({@link joined}),
 * so the many that have none (a row's index, a block that supplies no environment) hold no set.
 */
const NO_REFS: CompRef[] = [];
/** The watchers of a new slot: the shared empty list. */
export const NO_WATCHERS: CompRef[] = NO_REFS;
/** The content of a block before it is filled: a leaf of no item, never written. */
export const EMPTY_LEAF: BlockContent = { kind: "leaf", items: [] };

/** `refs` with `at` in it: a set of the holder's own when it held the shared empty one. */
function joined(refs: RefsW, at: CompRef): RefsW {
  if (!Array.isArray(refs)) {
    refs.add(at);
    return refs;
  }
  if (refs.includes(at)) {
    return refs;
  }
  const count = refs.length;
  if (count >= FEW) {
    const set = new Set(refs);
    set.add(at);
    return set;
  }
  // A list of exactly its computations: one grown by a push holds room for sixteen more.
  const own = new Array<CompRef>(count + 1);
  for (let index = 0; index < count; index += 1) {
    own[index] = refs[index]!;
  }
  own[count] = at;
  return own;
}

/** A copy of `refs` that a copy of its holder may write. */
const copyRefs = (refs: Refs): RefsW =>
  (Array.isArray(refs) ? (refs.length === 0 ? NO_REFS : (refs as readonly CompRef[]).slice()) : new Set(refs as ReadonlySet<CompRef>));

export function newCell(value: NxCanonicalValue): Cell {
  return { value, readers: NO_REFS };
}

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

/** The realized items of an instance that has none. */
export const NO_ITEMS: readonly never[] = [];

const NO_SOURCES: readonly Id[] = [];

/** The value entries of an instance that has none: never written. */
export const NO_ENTRIES: ValueEntry[] = [];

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
}

export const NO_COMP: Comp = { cells: [], inputs: [], verified: 0, overridden: false, captured: false, sources: [], around: 0 };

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
export type Placed =
  | { readonly kind: "inline"; readonly value: Sv }
  /** A data node: its type (`undefined` for an open record) and what its fields and entries hold. */
  | {
      readonly kind: "data"; readonly node: number; readonly type: number | undefined;
      readonly fields: readonly (readonly [number, Placed])[]; readonly named: readonly (readonly [string, Placed])[];
    }
  | { readonly kind: "instance"; readonly id: Id }
  | { readonly kind: "component"; readonly id: Id }
  | { readonly kind: "list"; readonly items: readonly Placed[] };

/** An item of a leaf: the value it was placed from, and what was placed. */
export interface Item {
  readonly value: NxCanonicalValue;
  readonly placed: Placed;
}

export type BlockContent =
  | { readonly kind: "leaf"; readonly items: readonly Item[] }
  /** The branch taken, and its body. */
  | { readonly kind: "if"; readonly taken: number | undefined; readonly body: Id | undefined }
  | { readonly kind: "for"; readonly rows: readonly Id[] }
  | { readonly kind: "seq"; readonly elements: readonly Id[] }
  /** A provide scope: the `$env` entries each override gave, the override's computations, and the body they are around. */
  | {
      readonly kind: "provide"; readonly entries: readonly (readonly NxCanonicalValue[])[]; readonly comps: readonly Comp[];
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
  /** The computations that read the environment this slot supplies. */
  watchers: RefsW;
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
  readonly value: NxCanonicalValue;
  readonly ctx: Ctx;
  readonly listed: boolean;
  /** The site entered while its computation runs, as the leaf's was. */
  readonly within: Site | undefined;
  /** Where the position's node is: its module and declaration, as the leaf's block held them. */
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
}

/** No slot: the entry of an instance's `holes` for a hole that is a value entry. */
export const ENTRY: Id = 0xffffffff;

/**
 * No slot yet: what a parent names as the content of a block position while the construction held
 * there is being made, before its slot is.
 */
export const PENDING: Id = 0xfffffffe;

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
  /**
   * For each prop of an expanded placement given as an alias, the cell its hole's node reads: a
   * read of the prop reads that cell, and the entry of `props` holds nothing. Replaced, never changed.
   */
  aliases: readonly (CellRef | undefined)[];
  body: Id | undefined;
  /** When the instance or placement is held directly at a block position. */
  held: Held | undefined;
}

/** The cell a read of prop `index` of component `id` reads: an alias's source, or the prop's own cell. */
export function propCell(component: { readonly aliases: readonly (CellRef | undefined)[] }, id: Id, index: number): CellRef {
  return component.aliases[index] ?? cellRef(CellKind.prop, id, index);
}

/** The value entry of stream hole `hole` of an instance, by its index among the entries. */
export function entryOf(instance: { readonly holes: readonly Id[]; readonly entries: readonly ValueEntry[] }, hole: number): number | undefined {
  if (instance.holes[hole] !== ENTRY) {
    return undefined;
  }
  const entries = instance.entries;
  for (let index = 0; index < entries.length; index += 1) {
    if (entries[index]!.hole === hole) {
      return index;
    }
  }
  return undefined;
}

type View<T> = {
  readonly [K in keyof T]: RefsW extends T[K] ? Refs : T[K] extends Set<infer U> ? ReadonlySet<U> : T[K] extends (infer U)[] ? readonly U[] : T[K];
};

export type RootSlot = View<RootW>;
export type BlockSlot = View<BlockW>;
export type RowSlot = View<RowW>;
export type InstanceSlot = View<InstanceW>;
export type ComponentSlot = View<ComponentW>;
export type RealizedSlot = View<RealizedW>;
export type Slot = RootSlot | BlockSlot | RowSlot | InstanceSlot | ComponentSlot | RealizedSlot;
/** A slot as {@link Live.writable} gives it. */
export type Writable = RootW | BlockW | RowW | InstanceW | ComponentW | RealizedW;
type SlotW = Writable;

/**
 * What a new slot is made from: the slot whole, as one object literal that {@link Live.insert}
 * keeps and writes the id, the generation and the parent of. Its base members are
 * {@link NEW_ID}, {@link NEW_GENERATION}, `parent: undefined`, `ordinal: 0` and {@link NO_WATCHERS}.
 */
export type NewSlot = Writable;

/** The id and the generation a slot literal is written with before {@link Live.insert} gives it its own. */
export const NEW_ID: Id = 0;
export const NEW_GENERATION = 0;

const PAGE = 256;
const NO_SLOT = -1;

/** A list in pages, each shared with the lists it was forked from until it is written. */
class Pages<T> {
  pages: T[][] = [];
  /** The generation that may write each page in place. */
  owners: number[] = [];
  length = 0;

  fork(): Pages<T> {
    const copy = new Pages<T>();
    copy.pages = this.pages.slice();
    copy.owners = this.owners.slice();
    copy.length = this.length;
    return copy;
  }

  get(index: number): T | undefined {
    return index < this.length ? this.pages[index >> 8]![index & 255] : undefined;
  }

  /** The page of `index`, to write. */
  page(index: number, generation: number): T[] {
    const at = index >> 8;
    let page = this.pages[at];
    if (page === undefined) {
      page = [];
      this.pages[at] = page;
      this.owners[at] = generation;
    } else if (this.owners[at] !== generation) {
      page = page.slice();
      this.pages[at] = page;
      this.owners[at] = generation;
      pageCopy();
    }
    return page;
  }

  set(index: number, value: T, generation: number, fill: T): void {
    while (this.length <= index) {
      this.page(this.length, generation)[this.length & 255] = fill;
      this.length += 1;
    }
    this.page(index, generation)[index & 255] = value;
  }
}

let generations = 0;

const cloneCell = (cell: Cell): Cell => ({ value: cell.value, readers: copyRefs(cell.readers) });
const cloneMade = (made: Made): Made => ({ ...made, captures: made.captures.map(([slot, cell]) => [slot, cloneCell(cell)] as const) });
const clonePlain = (plain: readonly Plain[]): Plain[] => plain.map((entry) => ({ comp: entry.comp, values: entry.values }));

/** A copy of a slot that shares nothing a write changes in place with the slot it was made from. */
function cloneSlot(slot: SlotW, generation: number): SlotW {
  const base = { generation, watchers: copyRefs(slot.watchers) };
  switch (slot.kind) {
    case "root":
      return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)] as const) };
    case "block":
      return { ...slot, ...base };
    case "row":
      return { ...slot, ...base, item: cloneCell(slot.item), index: cloneCell(slot.index) };
    case "instance":
      return {
        ...slot, ...base, made: cloneMade(slot.made), plain: clonePlain(slot.plain), holes: slot.holes.slice(),
        entries: slot.entries.length === 0 ? slot.entries : slot.entries.slice(),
      };
    case "realized":
      return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)] as const) };
    case "component":
      return {
        ...slot, ...base, made: slot.made === undefined ? undefined : cloneMade(slot.made), props: slot.props.map(cloneCell),
        state: slot.state.map(cloneCell), emits: slot.emits.slice(), plain: clonePlain(slot.plain),
      };
  }
}

/**
 * The live tree of one session at one point: the slots by id, the node ids each instance owns,
 * the free ids and the counts a limit bounds.
 */
export class Live implements MarkedTree {
  #generation: number;
  #slots: Pages<SlotW | undefined>;
  /** How many times each slot id was removed. */
  #generations: Pages<number>;
  #free: Id[];
  #freeShared: boolean;
  /** The instance that owns each node id. */
  #owners: Pages<Id>;
  #runs: NodeRuns;
  #runsShared: boolean;
  /** The slot of each realized item, by the item's id. */
  #items: Pages<Id>;
  /** The item ids below the table's length that no item holds, ascending. */
  #itemsFree: number[];
  #itemsFreeShared: boolean;
  liveNodes = 0;
  /** The rows of for blocks and the items of leaves: what `maxLiveItems` bounds. */
  liveItems = 0;
  /** The sequence number of the next batch. */
  sequence = 0;
  /** The slot whose computation is running. */
  running: Id | undefined;

  constructor(from?: Live) {
    generations += 1;
    this.#generation = generations;
    if (from === undefined) {
      this.#slots = new Pages();
      this.#generations = new Pages();
      this.#free = [];
      this.#freeShared = false;
      this.#owners = new Pages();
      this.#runs = new NodeRuns();
      this.#runsShared = false;
      this.#items = new Pages();
      this.#itemsFree = [];
      this.#itemsFreeShared = false;
      this.#slots.set(ROOT, {
        kind: "root", id: ROOT, generation: this.#generation, parent: undefined, ordinal: 0, watchers: NO_REFS, args: [], child: undefined,
      }, this.#generation, undefined);
      this.#generations.set(ROOT, 0, this.#generation, 0);
      return;
    }
    this.#slots = from.#slots.fork();
    this.#generations = from.#generations.fork();
    this.#free = from.#free;
    this.#freeShared = true;
    this.#owners = from.#owners.fork();
    this.#runs = from.#runs;
    this.#runsShared = true;
    this.#items = from.#items.fork();
    this.#itemsFree = from.#itemsFree;
    this.#itemsFreeShared = true;
    this.#kept = from.#kept;
    this.#keptShared = true;
    this.liveNodes = from.liveNodes;
    this.liveItems = from.liveItems;
    this.sequence = from.sequence;
    this.running = from.running;
  }

  #kept = new KeptStore();
  #keptShared = false;

  /**
   * The results kept across calls, with the revision of each root value of the environment, to
   * read: the store may be the last flushed tree's too, so the view has no member that writes.
   */
  get kept(): KeptView {
    return this.#kept;
  }

  /** The kept results, to write: copied whole the first time a call writes them. */
  keptMut(): KeptStore {
    if (this.#keptShared) {
      this.#kept = new KeptStore(this.#kept);
      this.#keptShared = false;
      wholeCopy();
    }
    return this.#kept;
  }

  /** A tree that holds what this one holds and shares its pages. This one is not written again. */
  fork(): Live {
    return new Live(this);
  }

  /**
   * What the tree holds now, for a step of the call that may fail and be taken back: a fork, which
   * shares every page. This tree goes on under a new generation, so what it writes from here it
   * copies first, and the snapshot keeps what it was given.
   */
  snapshot(): Live {
    const held = new Live(this);
    generations += 1;
    this.#generation = generations;
    this.#freeShared = true;
    this.#itemsFreeShared = true;
    return held;
  }

  /**
   * Puts back what {@link snapshot} took, but for the node id runs and the kept results, which stay
   * as the step left them: the runs it took stay taken until the batch is written, and what it kept
   * is the call's.
   */
  restore(held: Live): void {
    this.#generation = held.#generation;
    this.#slots = held.#slots;
    this.#generations = held.#generations;
    this.#free = held.#free;
    this.#freeShared = true;
    this.#owners = held.#owners;
    this.#items = held.#items;
    this.#itemsFree = held.#itemsFree;
    this.#itemsFreeShared = true;
    this.liveNodes = held.liveNodes;
    this.liveItems = held.liveItems;
    this.sequence = held.sequence;
    this.running = held.running;
  }

  // ------------------------------------------------------------------------------------ reading

  get(id: Id): Slot | undefined {
    return this.#slots.get(id);
  }

  holds(id: Id): boolean {
    return this.#slots.get(id) !== undefined;
  }

  parentOf(id: Id): Id | undefined {
    return this.#slots.get(id)?.parent;
  }

  watchersOf(id: Id): Refs | undefined {
    return this.#slots.get(id)?.watchers;
  }

  /** How many slot ids the tree has given. */
  get size(): number {
    return this.#slots.length;
  }

  block(id: Id | undefined): BlockSlot | undefined {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    return slot?.kind === "block" ? slot : undefined;
  }

  instance(id: Id | undefined): InstanceSlot | undefined {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    return slot?.kind === "instance" ? slot : undefined;
  }

  component(id: Id | undefined): ComponentSlot | undefined {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    return slot?.kind === "component" ? slot : undefined;
  }

  row(id: Id | undefined): RowSlot | undefined {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    return slot?.kind === "row" ? slot : undefined;
  }

  realized(id: Id | undefined): RealizedSlot | undefined {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    return slot?.kind === "realized" ? slot : undefined;
  }

  // ----------------------------------------------------------------------------- realized items

  /** The slot of realized item `item`. */
  itemSlot(item: number): Id | undefined {
    const found = this.#items.get(item);
    return found === undefined || found === NO_SLOT ? undefined : found;
  }

  /** The realized items, in ascending id, each with its slot. */
  itemSlots(): (readonly [number, Id])[] {
    const out: (readonly [number, Id])[] = [];
    for (let item = 0; item < this.#items.length; item += 1) {
      const slot = this.#items.get(item)!;
      if (slot !== NO_SLOT) {
        out.push([item, slot]);
      }
    }
    return out;
  }

  /** The first realized item, in ascending id. */
  firstItem(): Id | undefined {
    for (let item = 0; item < this.#items.length; item += 1) {
      const slot = this.#items.get(item)!;
      if (slot !== NO_SLOT) {
        return slot;
      }
    }
    return undefined;
  }

  /** The lowest item id that is not realized. */
  freeItem(): number {
    return this.#itemsFree[0] ?? this.#items.length;
  }

  #freeItems(): number[] {
    if (this.#itemsFreeShared) {
      this.#itemsFree = this.#itemsFree.slice();
      this.#itemsFreeShared = false;
      wholeCopy();
    }
    return this.#itemsFree;
  }

  holdItem(item: number, slot: Id): void {
    const known = this.#items.length;
    if (item < known) {
      const free = this.#freeItems();
      const at = free.indexOf(item);
      if (at >= 0) {
        free.splice(at, 1);
      }
    } else if (item > known) {
      const free = this.#freeItems();
      for (let id = known; id < item; id += 1) {
        free.push(id);
      }
    }
    this.#items.set(item, slot, this.#generation, NO_SLOT);
  }

  /** Lets go of item id `item` when `slot` holds it. */
  letItem(item: number, slot: Id): void {
    if (this.itemSlot(item) !== slot) {
      return;
    }
    this.#items.set(item, NO_SLOT, this.#generation, NO_SLOT);
    const free = this.#freeItems();
    let at = 0;
    while (at < free.length && free[at]! < item) {
      at += 1;
    }
    free.splice(at, 0, item);
  }

  get root(): RootSlot {
    return this.#slots.get(ROOT) as RootW;
  }

  made(id: Id): Made | undefined {
    const slot = this.#slots.get(id);
    return slot?.kind === "instance" || slot?.kind === "component" ? slot.made : undefined;
  }

  generation(id: Id): number {
    return this.#generations.get(id) ?? 0;
  }

  scopeRef(id: Id, body: boolean): ScopeRef {
    return { id, generation: this.generation(id), body };
  }

  alive(scope: ScopeRef): boolean {
    return this.#slots.get(scope.id) !== undefined && this.generation(scope.id) === scope.generation;
  }

  /** The instance that owns node `node`. */
  owner(node: number): Id | undefined {
    const found = this.#owners.get(node);
    return found === undefined || found === NO_SLOT ? undefined : found;
  }

  /** Every slot id in use, ascending. */
  *ids(): IterableIterator<Id> {
    for (let id = 0; id < this.#slots.length; id += 1) {
      if (this.#slots.get(id) !== undefined) {
        yield id;
      }
    }
  }

  /** @internal What the tree holds, for a test to compare two points; nothing in the guarded build. */
  static readonly internals = metered
    ? {
      dump(live: Live): unknown {
        const slots: unknown[] = [];
        for (const id of live.ids()) {
          slots.push(dumpSlot(live.#slots.get(id)!, live.generation(id)));
        }
        return {
          slots, liveNodes: live.liveNodes, liveItems: live.liveItems, sequence: live.sequence, runs: NodeRuns.internals!.dump(live.#runs),
          free: [...live.#free], kept: KeptStore.internals!.dump(live.#kept), items: live.itemSlots(), itemsFree: [...live.#itemsFree],
        };
      },
    }
    : undefined;

  // ------------------------------------------------------------------------------------ writing

  /**
   * The slot `id`, to write: the write barrier. A slot of an older generation is copied first,
   * and its page before it, so the trees this one was forked from keep theirs.
   */
  writable(id: Id): Writable {
    const slot = this.#slots.get(id);
    if (slot === undefined) {
      throw new Error("A slot of the live tree is gone.");
    }
    if (slot.generation === this.#generation) {
      return slot;
    }
    const copy = cloneSlot(slot, this.#generation);
    slotCopy();
    this.#slots.page(id, this.#generation)[id & 255] = copy;
    return copy;
  }

  writableBlock(id: Id): BlockW {
    return this.writable(id) as BlockW;
  }

  writableRow(id: Id): RowW {
    return this.writable(id) as RowW;
  }

  writableInstance(id: Id): InstanceW {
    return this.writable(id) as InstanceW;
  }

  writableComponent(id: Id): ComponentW {
    return this.writable(id) as ComponentW;
  }

  writableRealized(id: Id): RealizedW {
    return this.writable(id) as RealizedW;
  }

  get writableRoot(): RootW {
    return this.writable(ROOT) as RootW;
  }

  #freeList(): Id[] {
    if (this.#freeShared) {
      this.#free = this.#free.slice();
      this.#freeShared = false;
      wholeCopy();
    }
    return this.#free;
  }

  /** The node id runs, to allocate from or release to. */
  get writableRuns(): NodeRuns {
    if (this.#runsShared) {
      this.#runs = this.#runs.clone();
      this.#runsShared = false;
      wholeCopy();
    }
    return this.#runs;
  }

  /** Adds a slot under `parent`, and returns its id. */
  insert(parent: Id | undefined, slot: NewSlot): Id {
    const free = this.#freeList();
    const id = free.length > 0 ? free.pop()! : this.#slots.length;
    // The literal the caller made is the slot: a copy of it was a second object for every slot.
    slot.id = id;
    slot.generation = this.#generation;
    slot.parent = parent;
    this.#slots.set(id, slot, this.#generation, undefined);
    if (id >= this.#generations.length) {
      this.#generations.set(id, 0, this.#generation, 0);
    }
    return id;
  }

  /** Removes a slot, and returns what it held. Its id is free at once, with a new generation. */
  remove(id: Id): Slot | undefined {
    const slot = this.#slots.get(id);
    if (slot === undefined) {
      return undefined;
    }
    this.#slots.page(id, this.#generation)[id & 255] = undefined;
    this.#generations.set(id, this.generation(id) + 1, this.#generation, 0);
    this.#freeList().push(id);
    return slot;
  }

  /** Gives the `count` node ids from `base` to `instance`, or to none. */
  own(base: number, count: number, instance: Id | undefined): void {
    for (let node = base; node < base + count; node += 1) {
      if (instance !== undefined) {
        this.#owners.set(node, instance, this.#generation, NO_SLOT);
      } else if (node < this.#owners.length) {
        this.#owners.set(node, NO_SLOT, this.#generation, NO_SLOT);
      }
    }
  }

  // -------------------------------------------------------------------------------------- cells

  #cells(slot: Slot | undefined, kind: number): readonly Cell[] | undefined {
    return slot === undefined ? undefined : cellsOf(slot, kind);
  }

  cell(cell: CellRef): Cell | undefined {
    const kind = cellKind(cell);
    const slot = this.#slots.get(kind === CellKind.arg ? ROOT : cellId(cell));
    if (slot === undefined) {
      return undefined;
    }
    switch (kind) {
      case CellKind.arg:
        return slot.kind === "root" ? slot.args[cellIndex(cell)]?.[1] : undefined;
      case CellKind.capture:
        return (slot.kind === "instance" || slot.kind === "component" ? slot.made : undefined)?.captures[cellIndex(cell)]?.[1];
      case CellKind.item:
        return slot.kind === "row" ? slot.item : undefined;
      case CellKind.index:
        return slot.kind === "row" ? slot.index : undefined;
      case CellKind.param:
        return slot.kind === "realized" ? slot.args[cellIndex(cell)]?.[1] : undefined;
      default:
        return this.#cells(slot, kind)?.[cellIndex(cell)];
    }
  }

  /** The cell `cell` of a slot made writable. */
  #cellW(cell: CellRef): CellW | undefined {
    const kind = cellKind(cell);
    const id = kind === CellKind.arg ? ROOT : cellId(cell);
    if (this.cell(cell) === undefined) {
      return undefined;
    }
    this.writable(id);
    return this.cell(cell) as CellW;
  }

  /** Sets the value of a cell, whoever reads it. */
  setCell(cell: CellRef, value: NxCanonicalValue): void {
    const held = this.#cellW(cell);
    if (held !== undefined) {
      held.value = value;
    }
  }

  // ------------------------------------------------------------------------------- computations

  compOf(at: CompRef): Comp | undefined {
    const slot = this.#slots.get(compSlot(at));
    const index = compIndex(at);
    switch (slot?.kind) {
      case "block":
        return index === 0 ? slot.comp : slot.content.kind === "provide" ? slot.content.comps[index - 1] : undefined;
      case "instance": {
        const plain = slot.plain.length;
        if (index < plain) {
          return slot.plain[index]!.comp;
        }
        const entries = plain + slot.entries.length;
        return index < entries ? slot.entries[index - plain]!.comp : index === entries ? slot.held?.comp : undefined;
      }
      case "component":
        return index < slot.plain.length ? slot.plain[index]!.comp : index === slot.plain.length ? slot.held?.comp : undefined;
      case "realized":
        return index === 0 ? slot.comp : undefined;
      default:
        return undefined;
    }
  }

  #setComp(at: CompRef, comp: Comp): void {
    const slot = this.writable(compSlot(at));
    const index = compIndex(at);
    if (slot.kind === "block") {
      if (index === 0) {
        slot.comp = comp;
      } else if (slot.content.kind === "provide") {
        const comps = slot.content.comps.slice();
        comps[index - 1] = comp;
        slot.content = { ...slot.content, comps };
      }
    } else if (slot.kind === "instance" || slot.kind === "component") {
      const plain = slot.plain[index];
      if (plain !== undefined) {
        slot.plain[index] = { comp, values: plain.values };
        return;
      }
      const at = index - slot.plain.length;
      const entries = slot.kind === "instance" ? slot.entries : NO_ENTRIES;
      // Each record written whole, in its one shape: a spread costs several times more.
      if (at < entries.length) {
        const entry = entries[at]!;
        entries[at] = { hole: entry.hole, comp, value: entry.value, placed: entry.placed, listed: entry.listed, branches: entry.branches };
      } else if (at === entries.length && slot.held !== undefined) {
        const held = slot.held;
        slot.held = {
          comp, value: held.value, ctx: held.ctx, listed: held.listed, within: held.within, linked: held.linked, declaration: held.declaration,
        };
      }
    } else if (slot.kind === "realized" && index === 0) {
      slot.comp = comp;
    }
  }

  /** The computation of a slot held directly at a block position: the one that makes its fragment, numbered after the slot's other computations. */
  heldComp(id: Id): CompRef | undefined {
    const slot = this.#slots.get(id);
    if (slot?.kind === "instance" && slot.held !== undefined) {
      return compRef(id, slot.plain.length + slot.entries.length);
    }
    if (slot?.kind === "component" && slot.held !== undefined) {
      return compRef(id, slot.plain.length);
    }
    return undefined;
  }

  /** What a slot held directly at a block position keeps of its leaf. */
  held(id: Id): Held | undefined {
    const slot = this.#slots.get(id);
    return slot?.kind === "instance" || slot?.kind === "component" ? slot.held : undefined;
  }

  /** How many items of the stream the content at a block position is: a block's, a held template instance's one node, or a held component's body's. */
  lenOf(id: Id | undefined): number {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    switch (slot?.kind) {
      case "block":
        return slot.len;
      case "instance":
        return 1;
      case "component":
        return this.lenOf(slot.body);
      default:
        return 0;
    }
  }

  /** Whether the content at a block position is a list whatever it holds: a block's flag, or for a held slot the one its leaf would have had. */
  listedOf(id: Id | undefined): boolean {
    const slot = id === undefined ? undefined : this.#slots.get(id);
    switch (slot?.kind) {
      case "block":
        return slot.listed;
      case "instance":
      case "component":
        return slot.held === undefined || slot.held.listed;
      default:
        return true;
    }
  }

  /** How many items of the stream stream hole `hole` of `instance` holds: its value entry's item, or its block's. */
  holeLen(instance: InstanceSlot, hole: number): number {
    const entry = entryOf(instance, hole);
    if (entry !== undefined) {
      return instance.entries[entry]!.placed === undefined ? 0 : 1;
    }
    return this.lenOf(instance.holes[hole]);
  }

  /** Names `child` as the content of block position `parent`: the root's, a row's, a component's body, an if block's branch or a provide scope's body. */
  setChild(parent: Id, child: Id | undefined): void {
    const slot = this.writable(parent);
    switch (slot.kind) {
      case "root":
        slot.child = child;
        return;
      case "row":
      case "component":
      case "realized":
        slot.body = child;
        return;
      case "block":
        if (slot.content.kind === "if" || slot.content.kind === "provide") {
          slot.content = { ...slot.content, body: child };
        }
        return;
      default:
        return;
    }
  }

  computations(id: Id): number {
    const slot = this.#slots.get(id);
    switch (slot?.kind) {
      case "instance":
        return slot.plain.length + slot.entries.length + (slot.held === undefined ? 0 : 1);
      case "component":
        return slot.plain.length + (slot.held === undefined ? 0 : 1);
      case "block":
        return slot.content.kind === "provide" ? slot.content.comps.length + 1 : 1;
      case "realized":
        return 1;
      default:
        return 0;
    }
  }

  /**
   * The slots whose environment the computation `at` reads, nearest first, and how many of them
   * supply the overrides a handler or a fragment made there captures.
   */
  #sourcesOf(at: CompRef): [Id[], number] {
    const sources: Id[] = [];
    let around = 0;
    let aroundOpen = true;
    let layersOpen = true;
    // Under a realized item, what is captured as written around a place is the whole environment
    // of the item's position: every source but the root.
    let whole = false;
    const first = this.#slots.get(compSlot(at));
    if (first === undefined) {
      return [sources, around];
    }
    // A held slot's own computation stands where the leaf it replaces stood: below its parent, not
    // inside itself.
    const own = (first.kind === "instance" || first.kind === "component") && this.heldComp(compSlot(at)) !== at;
    let below = compSlot(at);
    let next: Id | undefined = own ? compSlot(at) : first.parent;
    while (next !== undefined) {
      const id: Id = next;
      const slot = this.#slots.get(id);
      if (slot === undefined) {
        break;
      }
      if (slot.kind === "root") {
        sources.push(id);
        break;
      }
      if (slot.kind === "realized") {
        if (aroundOpen) {
          whole = true;
        }
      } else if (layersOpen) {
        switch (slot.kind) {
          case "block":
            if (slot.content.kind === "provide" && slot.content.body === below) {
              sources.push(id);
              if (aroundOpen) {
                around = sources.length;
              }
            }
            break;
          case "instance":
            sources.push(id);
            if (aroundOpen) {
              around = sources.length;
              aroundOpen = whole;
            }
            if (slot.made.isData) {
              layersOpen = false;
            }
            break;
          case "component":
            sources.push(id);
            if (aroundOpen) {
              if (whole || slot.body !== below) {
                around = sources.length;
              }
              aroundOpen = whole;
            }
            break;
          case "row":
            break;
        }
      }
      below = id;
      next = slot.parent;
    }
    return [sources, around];
  }

  /**
   * Records what the computation `at` read: it leaves the cells it reads no more and joins those
   * it reads now, and watches the slots that supply its environment when it read any of it.
   */
  record(at: CompRef, cells: readonly CellRef[], inputs: readonly KeptInput[], overridden: boolean, captured: boolean, verified: number): void {
    const old = this.compOf(at);
    if (old === undefined) {
      return;
    }
    for (const cell of old.cells) {
      if (!cells.includes(cell)) {
        const held = this.#cellW(cell);
        if (held !== undefined) {
          refsLeave(held.readers, at);
        }
      }
    }
    for (const cell of cells) {
      if (!old.cells.includes(cell)) {
        const held = this.#cellW(cell);
        if (held !== undefined) {
          held.readers = joined(held.readers, at);
        }
      }
    }
    let sources: readonly Id[] = NO_SOURCES;
    let around = 0;
    if (overridden || captured || inputs.length > 0) {
      [sources, around] = this.#sourcesOf(at);
    }
    const watched = old.sources;
    if (sources.length !== watched.length || sources.some((source, index) => source !== watched[index])) {
      for (const source of watched) {
        const watching = this.#slots.get(source);
        if (watching !== undefined && refsHave(watching.watchers, at)) {
          refsLeave(this.writable(source).watchers, at);
        }
      }
      for (const source of sources) {
        if (this.#slots.get(source) !== undefined) {
          const slot = this.writable(source);
          slot.watchers = joined(slot.watchers, at);
        }
      }
    }
    // The record of a computation that read nothing, at the revision a session starts at, is the
    // one every computation starts with.
    const nothing = cells.length === 0 && inputs.length === 0 && verified === 0 && !overridden && !captured && sources.length === 0;
    if (nothing && old === NO_COMP) {
      // A computation that read nothing again keeps its record: nothing is written.
      return;
    }
    this.#setComp(at, nothing ? NO_COMP : { cells, inputs, verified, overridden, captured, sources, around });
  }

  /** Marks the record of `at` as found to hold at revision `verified`. */
  verify(at: CompRef, verified: number): void {
    const comp = this.compOf(at);
    if (comp !== undefined && comp.verified !== verified) {
      this.#setComp(at, { ...comp, verified });
    }
  }

  /** Takes a computation that is gone, whose record was `comp`, out of what it read. */
  forget(at: CompRef, comp: Comp): void {
    for (const cell of comp.cells) {
      const held = this.cell(cell);
      if (held !== undefined && refsHave(held.readers, at)) {
        refsLeave(this.#cellW(cell)!.readers, at);
      }
    }
    for (const source of comp.sources) {
      const watching = this.#slots.get(source);
      if (watching !== undefined && refsHave(watching.watchers, at)) {
        refsLeave(this.writable(source).watchers, at);
      }
    }
  }
}

function cellsOf(slot: Slot, kind: number): readonly Cell[] | undefined {
  if (slot.kind !== "component") {
    return undefined;
  }
  return kind === CellKind.prop ? slot.props : kind === CellKind.state ? slot.state : undefined;
}

/** The scope a computation of the block or row `id` runs in: the nearest row, instance or component body at or above it, or the root. */
export function scopeAt(live: Live, id: Id): ScopeRef {
  let at: Id | undefined = id;
  while (at !== undefined) {
    const slot = live.get(at);
    if (slot === undefined) {
      break;
    }
    switch (slot.kind) {
      case "row":
      case "component":
      case "realized":
        return live.scopeRef(at, true);
      case "instance":
        return live.scopeRef(at, false);
      case "root":
        return live.scopeRef(ROOT, true);
      case "block":
        break;
    }
    at = slot.parent;
  }
  return live.scopeRef(ROOT, true);
}

/** Whether two scopes are one. */
export function sameScope(left: ScopeRef | undefined, right: ScopeRef | undefined): boolean {
  return left === right
    || (left !== undefined && right !== undefined && left.id === right.id && left.generation === right.generation && left.body === right.body);
}

/** How many slots of one kind are at or above `id`. */
export function depthOf(live: Live, id: Id, kind: "instance" | "component"): number {
  let depth = 0;
  for (let at: Id | undefined = id; at !== undefined;) {
    const slot = live.get(at);
    if (slot === undefined) {
      break;
    }
    if (slot.kind === kind) {
      depth += 1;
    }
    at = slot.parent;
  }
  return depth;
}

/**
 * The environment of the position of `child`, as `$env` entries, outermost first: the provide
 * scopes, the stamps of the template instances and the layers of the component instances above it.
 * `own` is whether the layers of `child` itself are among them, as they are for the holes of an
 * instance and the body of a component.
 */
export function environmentOf(live: Live, child: Id, own: boolean): readonly NxCanonicalValue[] {
  return environmentUnder(live, own ? child : live.get(child)?.parent, child);
}

/** The environment of a position under slot `start` whose content is `child`: the walk of {@link environmentOf} from `start` up. */
export function environmentUnder(live: Live, start: Id | undefined, child: Id): readonly NxCanonicalValue[] {
  // Innermost first, each layer's entries in order. Most positions are under no provide, no stamp
  // and no carried layer, and then nothing is allocated.
  let layers: (readonly NxCanonicalValue[])[] | undefined;
  let whole: readonly NxCanonicalValue[] | undefined;
  let below: Id = child;
  let at: Id | undefined = start;
  while (at !== undefined) {
    const slot = live.get(at);
    if (slot === undefined) {
      break;
    }
    if (slot.kind === "block") {
      const content = slot.content;
      if (content.kind === "provide" && content.body === below) {
        for (let index = content.entries.length - 1; index >= 0; index -= 1) {
          if (content.entries[index]!.length > 0) {
            (layers ??= []).push(content.entries[index]!);
          }
        }
      }
    } else if (slot.kind === "instance") {
      if (slot.made.stamps.length > 0) {
        (layers ??= []).push(slot.made.stamps);
      }
      if (slot.made.isData) {
        whole = slot.made.environment;
        break;
      }
    } else if (slot.kind === "component") {
      // The body reads the layers a descriptor carried; the computations of the component's own
      // template node do not.
      if (slot.body === below && slot.carried.length > 0) {
        (layers ??= []).push(slot.carried);
      }
      if (slot.made !== undefined && slot.made.stamps.length > 0) {
        (layers ??= []).push(slot.made.stamps);
      }
    }
    below = at;
    at = slot.parent;
  }
  if (layers === undefined) {
    return whole === undefined || whole.length === 0 ? EMPTY : [...whole];
  }
  const entries: NxCanonicalValue[] = whole === undefined ? [] : [...whole];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]!);
  }
  return entries;
}

/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body starts
 * from nothing.
 */
export function aroundOf(live: Live, child: Id, own: boolean): readonly NxCanonicalValue[] {
  return aroundUnder(live, own ? child : live.get(child)?.parent, child);
}

/** The overrides written around a position under slot `start` whose content is `child`: the walk of {@link aroundOf} from `start` up. */
export function aroundUnder(live: Live, start: Id | undefined, child: Id): readonly NxCanonicalValue[] {
  const layers: (readonly NxCanonicalValue[])[] = [];
  let base: readonly NxCanonicalValue[] | undefined;
  let item: Id | undefined;
  let below: Id = child;
  let at: Id | undefined = start;
  scan: while (at !== undefined) {
    const slot = live.get(at);
    if (slot === undefined) {
      break;
    }
    switch (slot.kind) {
      case "block": {
        const content = slot.content;
        if (content.kind === "provide" && content.body === below) {
          for (let index = content.entries.length - 1; index >= 0; index -= 1) {
            layers.push(content.entries[index]!);
          }
        }
        break;
      }
      case "instance":
        base = slot.made.around;
        break scan;
      case "component":
        if (slot.body !== below) {
          base = slot.made?.around;
        }
        break scan;
      case "realized":
        item = at;
        break scan;
      case "root":
        break scan;
      case "row":
        break;
    }
    below = at;
    at = slot.parent;
  }
  // A realized item's function body starts from the whole environment of the item's position: a
  // handler made there outside any component captures it.
  if (item !== undefined) {
    base = environmentOf(live, item, false);
  }
  if (layers.length === 0) {
    return base ?? EMPTY;
  }
  const entries: NxCanonicalValue[] = base === undefined ? [] : [...base];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]!);
  }
  return entries;
}

const EMPTY: readonly NxCanonicalValue[] = [];

function dumpSlot(slot: Slot, generation: number): unknown {
  const cell = (held: Cell): unknown => [held.value, refsSorted(held.readers)];
  const comp = (held: Comp): unknown =>
    [held.cells, held.inputs.map(dumpInput), held.verified, held.overridden, held.captured, held.sources, held.around];
  const made = (held: Made | undefined): unknown =>
    (held === undefined ? null : [held.module, held.template, held.tnode, held.ns, held.creator ?? null, held.through, held.captures.map(([at, c]) => [at, cell(c)])]);
  const plain = (held: readonly Plain[]): unknown => held.map((entry) => [comp(entry.comp), entry.values]);
  const heldOf = (held: Held | undefined): unknown => (held === undefined ? null : [comp(held.comp), held.value, held.listed, held.within ?? null]);
  const base = { id: slot.id, kind: slot.kind, parent: slot.parent ?? null, ordinal: slot.ordinal, generation, watchers: refsSorted(slot.watchers) };
  switch (slot.kind) {
    case "root":
      return { ...base, args: slot.args.map(([at, c]) => [at, cell(c)]), child: slot.child ?? null };
    case "row":
      return { ...base, item: cell(slot.item), index: cell(slot.index), key: slot.key ?? null, body: slot.body ?? null };
    case "instance":
      return {
        ...base, made: made(slot.made), key: slot.key, base: slot.base, plain: plain(slot.plain), holes: slot.holes,
        entries: slot.entries.map((entry) => [entry.hole, comp(entry.comp), entry.value, entry.placed ?? null, entry.listed, entry.branches]),
        held: heldOf(slot.held), realized: slot.realized, keyed: slot.keyed,
      };
    case "realized":
      return {
        ...base, item: slot.item, tnode: slot.tnode, node: slot.node, template: slot.template, items: slot.items,
        templateHole: slot.templateHole, itemsHole: slot.itemsHole, itemParam: slot.itemParam, indexParam: slot.indexParam ?? null,
        function: slot.function, name: slot.declaration.name, key: [slot.key.declaring ?? null, slot.key.value, slot.key.sort],
        index: slot.index, args: slot.args.map(([at, c]) => [at, cell(c)]), itemArg: slot.itemArg ?? null, indexArg: slot.indexArg ?? null,
        body: slot.body ?? null, ns: slot.ns, chain: slot.chain, pending: slot.pending ?? null, written: slot.written,
        releasing: slot.releasing, failed: slot.failed, dirty: slot.dirty, comp: comp(slot.comp),
      };
    case "component":
      return {
        ...base, made: made(slot.made), name: slot.declaration.name, props: slot.props.map(cell), state: slot.state.map(cell),
        emits: slot.emits.map((emit) => emit !== undefined), plain: plain(slot.plain), carried: slot.carried, body: slot.body ?? null,
        aliases: slot.aliases.map((alias) => alias ?? null), held: heldOf(slot.held),
      };
    case "block":
      return { ...base, node: slot.node, comp: comp(slot.comp), content: slot.content, len: slot.len, listed: slot.listed };
  }
}
