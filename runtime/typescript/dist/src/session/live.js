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
import { KeptStore, dumpInput } from "./kept.js";
import { compIndex, compRef, compSlot, refsSorted } from "./journal.js";
import { pageCopy, partCopy, slotCopy, wholeCopy } from "./probe.js";
import { NodeRuns } from "./tables.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** The root's slot. */
export const ROOT = 0;
/** The level of a reference that names a slot's own part, and not one of its levels. */
export const OWN = -1;
/**
 * The first computation index of a slot's levels: the own part's computations keep the indices from
 * 0 they have in a slot with no levels (D10, *References to a level*).
 */
export const LEVEL = 0x80000;
/** The own part of slot `id`. */
export const atOwn = (id) => (id * 256);
/** Level `level` of slot `id`. */
export const atLevel = (id, level) => (id * 256 + level + 1);
/** The place `level` names of slot `id`: a level, or the own part for {@link OWN}. */
export const atOf = (id, level) => (id * 256 + level + 1);
/** The slot of `at`. */
export const atId = (at) => (at - (at & 255)) / 256;
/** The level of `at`, or {@link OWN}. */
export const levelOf = (at) => (at & 255) - 1;
export const isLevel = (at) => (at & 255) !== 0;
/**
 * The kinds of cell. A `level` cell is a capture or a prop entry of a level of the slot, numbered
 * through the slot's levels, outermost first: each level's captures, then its props.
 */
export const CellKind = { arg: 0, prop: 1, state: 2, capture: 3, item: 4, index: 5, param: 6, level: 7 };
export function cellRef(kind, id, index) {
    return (id * 0x10000 + index) * 8 + kind;
}
const cellKind = (cell) => cell % 8;
const cellId = (cell) => Math.floor(cell / 0x80000);
const cellIndex = (cell) => Math.floor(cell / 8) % 0x10000;
/** How many computations a list of them holds before it becomes a set. */
const FEW = 8;
function refsHave(refs, at) {
    return Array.isArray(refs) ? refs.includes(at) : refs.has(at);
}
/** Takes `at` out of `refs`, which its holder may write. */
function refsLeave(refs, at) {
    if (Array.isArray(refs)) {
        const found = refs.indexOf(at);
        if (found >= 0) {
            refs.splice(found, 1);
        }
    }
    else {
        refs.delete(at);
    }
}
/**
 * The readers of a cell nothing reads, and the watchers of a slot nothing watches: one empty set
 * that is never written. A cell or a slot gets a set of its own at its first reader ({@link joined}),
 * so the many that have none (a row's index, a block that supplies no environment) hold no set.
 */
const NO_REFS = [];
/** The watchers of a new slot: the shared empty list. */
export const NO_WATCHERS = NO_REFS;
/** The levels of a slot that holds none: never written. */
export const NO_LEVELS = [];
/** The content of a block before it is filled: a leaf of no item, never written. */
export const EMPTY_LEAF = { kind: "leaf", items: [] };
/** `refs` with `at` in it: a set of the holder's own when it held the shared empty one. */
function joined(refs, at) {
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
    const own = new Array(count + 1);
    for (let index = 0; index < count; index += 1) {
        own[index] = refs[index];
    }
    own[count] = at;
    return own;
}
/** A copy of `refs` that a copy of its holder may write. */
const copyRefs = (refs) => (Array.isArray(refs) ? (refs.length === 0 ? NO_REFS : refs.slice()) : new Set(refs));
export function newCell(value) {
    return { value, readers: NO_REFS };
}
/** The realized items of an instance that has none. */
export const NO_ITEMS = [];
const NO_SOURCES = [];
/** The value entries of an instance that has none: never written. */
export const NO_ENTRIES = [];
export const NO_COMP = { cells: [], inputs: [], verified: 0, overridden: false, captured: false, sources: [], around: 0 };
/** No slot: the entry of an instance's `holes` for a hole that is a value entry. */
export const ENTRY = 0xffffffff;
/**
 * No slot yet: what a parent names as the content of a block position while the construction held
 * there is being made, before its slot is.
 */
export const PENDING = 0xfffffffe;
/**
 * The creator of a derived `Made` (D10): the body scope of the level above the place that holds
 * it, which {@link creatorAt} gives. A derived `Made` is shared by every place of its body, so it
 * names no slot.
 */
export const BODY = { id: -1, generation: -1, body: true, level: -1 };
/** The props, emits, computations and aliases of a level that has none: never written. */
const NO_LEVEL_CELLS = [];
const NO_LEVEL_EMITS = [];
const NO_LEVEL_PLAIN = [];
const NO_LEVEL_ALIASES = [];
/** The empty state of a level: never written. */
const NO_LEVEL_STATE = [];
/** The carried entries of a level, which no descriptor gives: never written. */
const NO_CARRIED = [];
/**
 * A folded stateless placement (D10): what an expanded placement's component slot held of its
 * own, and nothing the declaration fixes, which its {@link LevelInfo} holds once. It stands on the
 * slot its body makes, between the slot's own part and the slot's parent. Its `made` is level 0's
 * own, and every later level's the derived one its info holds; its `state` is empty;
 * its `held` is the record of the position that holds it, with no fragment.
 */
class LevelW {
    /** The generation of the tree that may write the level in place. */
    generation;
    /** The computations whose environment takes entries from the level. */
    watchers;
    made;
    info;
    /**
     * How many prop cells, plain entries and alias refs the level holds, two bits each (props, then
     * plain, then aliases), when each list has at most two and they are the fields below; `WIDE` when
     * they are the lists of {@link wide} (speed-up-lean-rows D3: a level of up to two props holds no
     * list). Read through {@link props}, {@link plain} and {@link aliases}, or, on a hot path, through
     * {@link partProp}, {@link partPlain}, {@link partPlainCount} and {@link partAlias}.
     */
    counts;
    cell0;
    cell1;
    plain0;
    plain1;
    alias0;
    alias1;
    wide;
    emits;
    held;
    /** The `$env` entries of a construction whose props are evaluated whole (`setProps`); none for most. */
    carried;
    /** Its first number among the slot's level cells: its captures, then one for each prop its component declares. */
    cells;
    /** Its first computation, counted from {@link LEVEL}. */
    comps;
    constructor(generation, watchers, made, info, props, emits, plain, aliases, held, cells, comps, carried = NO_CARRIED) {
        this.generation = generation;
        this.watchers = watchers;
        this.made = made;
        this.info = info;
        this.counts = 0;
        this.cell0 = undefined;
        this.cell1 = undefined;
        this.plain0 = undefined;
        this.plain1 = undefined;
        this.alias0 = undefined;
        this.alias1 = undefined;
        this.wide = undefined;
        this.emits = emits;
        this.held = held;
        this.carried = carried;
        this.cells = cells;
        this.comps = comps;
        this.#store(props, plain, aliases);
    }
    /** Keeps the three lists as fields when each has at most two, and as {@link wide} otherwise or once it is. */
    #store(props, plain, aliases) {
        if (this.wide !== undefined || props.length > 2 || plain.length > 2 || aliases.length > 2) {
            this.counts = WIDE;
            this.wide = { props, plain, aliases };
            return;
        }
        this.counts = props.length | (plain.length << 2) | (aliases.length << 4);
        this.cell0 = props[0];
        this.cell1 = props[1];
        this.plain0 = plain[0];
        this.plain1 = plain[1];
        this.alias0 = aliases[0];
        this.alias1 = aliases[1];
    }
    /** The prop cells, as a list: a new one for a level that holds them as fields, so a write to it is lost (write through the setter). */
    get props() {
        if (this.wide !== undefined) {
            return this.wide.props;
        }
        const count = this.counts & 3;
        return count === 0 ? NO_LEVEL_CELLS : count === 1 ? [this.cell0] : [this.cell0, this.cell1];
    }
    set props(props) {
        if (this.wide !== undefined || props.length > 2) {
            this.#store(props, this.plain, this.aliases);
            return;
        }
        this.counts = (this.counts & ~3) | props.length;
        this.cell0 = props[0];
        this.cell1 = props[1];
    }
    /** The plain entries, as a list, as {@link props} gives its cells; one is written through {@link setPartPlain}. */
    get plain() {
        if (this.wide !== undefined) {
            return this.wide.plain;
        }
        const count = (this.counts >> 2) & 3;
        return count === 0 ? NO_LEVEL_PLAIN : count === 1 ? [this.plain0] : [this.plain0, this.plain1];
    }
    set plain(plain) {
        if (this.wide !== undefined || plain.length > 2) {
            this.#store(this.props, plain, this.aliases);
            return;
        }
        this.counts = (this.counts & ~12) | (plain.length << 2);
        this.plain0 = plain[0];
        this.plain1 = plain[1];
    }
    get aliases() {
        if (this.wide !== undefined) {
            return this.wide.aliases;
        }
        const count = (this.counts >> 4) & 3;
        return count === 0 ? NO_LEVEL_ALIASES : count === 1 ? [this.alias0] : [this.alias0, this.alias1];
    }
    set aliases(aliases) {
        if (this.wide !== undefined || aliases.length > 2) {
            this.#store(this.props, this.plain, aliases);
            return;
        }
        this.counts = (this.counts & ~48) | (aliases.length << 4);
        this.alias0 = aliases[0];
        this.alias1 = aliases[1];
    }
    /** A copy that shares nothing a write changes in place: each cell and plain entry list copied. */
    copy(generation) {
        const copy = new LevelW(generation, copyRefs(this.watchers), this.made === undefined ? undefined : cloneMade(this.made), this.info, NO_LEVEL_CELLS, this.emits.slice(), NO_LEVEL_PLAIN, NO_LEVEL_ALIASES, this.held, this.cells, this.comps, this.carried);
        const wide = this.wide;
        if (wide !== undefined) {
            copy.counts = WIDE;
            copy.wide = { props: wide.props.map(cloneCell), plain: clonePlain(wide.plain), aliases: wide.aliases };
        }
        else {
            copy.counts = this.counts;
            copy.cell0 = this.cell0 === undefined ? undefined : cloneCell(this.cell0);
            copy.cell1 = this.cell1 === undefined ? undefined : cloneCell(this.cell1);
            copy.plain0 = this.plain0;
            copy.plain1 = this.plain1;
            copy.alias0 = this.alias0;
            copy.alias1 = this.alias1;
        }
        return copy;
    }
    get linked() {
        return this.info.linked;
    }
    get module() {
        return this.info.module;
    }
    get declaration() {
        return this.info.declaration;
    }
    get ns() {
        return this.info.ns;
    }
    get state() {
        return NO_LEVEL_STATE;
    }
    /** How many level cells it may use: its captures, then one for each prop its component declares. */
    get cellCount() {
        const made = this.made;
        return (made === undefined ? 0 : made.captures.length) + this.info.props;
    }
}
/** `LevelW.counts` of a level whose lists are its `wide` ones. */
const WIDE = -1;
/** Prop cell `index` of a component instance or a level, with no list made for a level. */
export function partProp(part, index) {
    if (part instanceof LevelW && part.wide === undefined) {
        return index >= (part.counts & 3) ? undefined : index === 0 ? part.cell0 : part.cell1;
    }
    return part.props[index];
}
/** How many prop cells a component instance or a level holds, with no list made for a level. */
export function partPropCount(part) {
    return part instanceof LevelW && part.wide === undefined ? part.counts & 3 : part.props.length;
}
/** How many plain entries a component instance or a level holds, with no list made for a level. */
export function partPlainCount(part) {
    return part instanceof LevelW && part.wide === undefined ? (part.counts >> 2) & 3 : part.plain.length;
}
/** Plain entry `index` of a component instance or a level, with no list made for a level. */
export function partPlain(part, index) {
    if (part instanceof LevelW && part.wide === undefined) {
        return index >= ((part.counts >> 2) & 3) ? undefined : index === 0 ? part.plain0 : part.plain1;
    }
    return part.plain[index];
}
/** How many alias refs a component instance or a level holds, with no list made for a level. */
export function partAliasCount(part) {
    return part instanceof LevelW && part.wide === undefined ? (part.counts >> 4) & 3 : part.aliases.length;
}
/** Alias ref `index` of a component instance or a level, with no list made for a level. */
export function partAlias(part, index) {
    if (part instanceof LevelW && part.wide === undefined) {
        return index >= ((part.counts >> 4) & 3) ? undefined : index === 0 ? part.alias0 : part.alias1;
    }
    return part.aliases[index];
}
/** Writes plain entry `index`, one the part holds, of a writable component instance or level. */
export function setPartPlain(part, index, plain) {
    if (part instanceof LevelW && part.wide === undefined) {
        if (index === 0) {
            part.plain0 = plain;
        }
        else {
            part.plain1 = plain;
        }
        return;
    }
    part.plain[index] = plain;
}
/** How many computations a level holds: its prop computations, then its held record. */
const levelComps = (level) => partPlainCount(level) + (level.held === undefined ? 0 : 1);
/** The value entry of stream hole `hole` of an instance, by its index among the entries. */
export function entryOf(instance, hole) {
    if (instance.holes[hole] !== ENTRY) {
        return undefined;
    }
    const entries = instance.entries;
    for (let index = 0; index < entries.length; index += 1) {
        if (entries[index].hole === hole) {
            return index;
        }
    }
    return undefined;
}
/** The id and the generation a slot literal is written with before {@link Live.insert} gives it its own. */
export const NEW_ID = 0;
export const NEW_GENERATION = 0;
const PAGE = 256;
const NO_SLOT = -1;
/** A list in pages, each shared with the lists it was forked from until it is written. */
class Pages {
    pages = [];
    /** The generation that may write each page in place. */
    owners = [];
    length = 0;
    fork() {
        const copy = new Pages();
        copy.pages = this.pages.slice();
        copy.owners = this.owners.slice();
        copy.length = this.length;
        return copy;
    }
    get(index) {
        return index < this.length ? this.pages[index >> 8][index & 255] : undefined;
    }
    /** The page of `index`, to write. */
    page(index, generation) {
        const at = index >> 8;
        let page = this.pages[at];
        if (page === undefined) {
            page = [];
            this.pages[at] = page;
            this.owners[at] = generation;
        }
        else if (this.owners[at] !== generation) {
            page = page.slice();
            this.pages[at] = page;
            this.owners[at] = generation;
            pageCopy();
        }
        return page;
    }
    set(index, value, generation, fill) {
        while (this.length <= index) {
            this.page(this.length, generation)[this.length & 255] = fill;
            this.length += 1;
        }
        this.page(index, generation)[index & 255] = value;
    }
}
let generations = 0;
const cloneCell = (cell) => ({ value: cell.value, readers: copyRefs(cell.readers) });
/** A `Made` whose capture cells a write may change in place: one with none is shared, since a `Made` is otherwise replaced whole. */
const cloneMade = (made) => (made.captures.length === 0 ? made : { ...made, captures: made.captures.map(([slot, cell]) => [slot, cloneCell(cell)]) });
/** A list of computations that a write may change: each entry is replaced whole, never changed, so the entries are shared. */
const clonePlain = (plain) => plain.slice();
/**
 * A copy of a slot that shares nothing a write changes in place with the slot it was made from, but
 * its parts: a template instance's or a component instance's own part and each level, which their
 * own barriers copy ({@link Live.writableInstance}, {@link Live.writableComponent},
 * {@link Live.writableLevel}). The copy is the slot's shell, with the list of its levels.
 */
function cloneSlot(slot, generation) {
    const base = { generation, watchers: copyRefs(slot.watchers) };
    if (slot.levels !== undefined) {
        // Only a slot that holds levels has the member.
        return { ...slot, ...base, levels: Array.isArray(slot.levels) ? slot.levels.slice() : slot.levels };
    }
    switch (slot.kind) {
        case "root":
            return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
        case "row":
            return { ...slot, ...base, item: cloneCell(slot.item), index: cloneCell(slot.index) };
        case "realized":
            return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
        default:
            return { ...slot, ...base };
    }
}
/** Copies the own part of an instance or a component instance whose shell `slot` is, in place: what a write of it changes is its own from here on. */
function copyOwn(slot, generation) {
    slot.ownGeneration = generation;
    if (slot.kind === "instance") {
        slot.made = cloneMade(slot.made);
        slot.plain = clonePlain(slot.plain);
        slot.holes = slot.holes.slice();
        if (slot.entries.length > 0) {
            slot.entries = slot.entries.slice();
        }
    }
    else {
        if (slot.made !== undefined) {
            slot.made = cloneMade(slot.made);
        }
        slot.props = slot.props.map(cloneCell);
        slot.state = slot.state.map(cloneCell);
        slot.emits = slot.emits.slice();
        slot.plain = clonePlain(slot.plain);
    }
    partCopy();
}
/** A copy of a level that shares nothing a write changes in place with the level it was made from. */
function cloneLevel(level, generation) {
    partCopy();
    return level.copy(generation);
}
/**
 * The live tree of one session at one point: the slots by id, the node ids each instance owns,
 * the free ids and the counts a limit bounds.
 */
export class Live {
    #generation;
    #slots;
    /** How many times each slot id was removed. */
    #generations;
    #free;
    #freeShared;
    /** The instance that owns each node id. */
    #owners;
    #runs;
    #runsShared;
    /** The slot of each realized item, by the item's id. */
    #items;
    /** The item ids below the table's length that no item holds, ascending. */
    #itemsFree;
    #itemsFreeShared;
    liveNodes = 0;
    /** The rows of for blocks and the items of leaves: what `maxLiveItems` bounds. */
    liveItems = 0;
    /** The sequence number of the next batch. */
    sequence = 0;
    /** The slot whose computation is running. */
    running;
    /**
     * The position of {@link running} whose computations run: a level's index, or -1 for the own part
     * (D10, *TypeScript's deferral*). A reader of the running slot in another position may be deferred.
     */
    runningLevel = -1;
    /**
     * Whether a reserved slot was ever inserted in this tree or the trees it was forked from: until
     * one is, {@link buildInto} inserts with no lookup of its owner.
     */
    #reserving = false;
    constructor(from) {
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
        this.runningLevel = from.runningLevel;
        this.#reserving = from.#reserving;
    }
    #kept = new KeptStore();
    #keptShared = false;
    /**
     * The results kept across calls, with the revision of each root value of the environment, to
     * read: the store may be the last flushed tree's too, so the view has no member that writes.
     */
    get kept() {
        return this.#kept;
    }
    /** The kept results, to write: copied whole the first time a call writes them. */
    keptMut() {
        if (this.#keptShared) {
            this.#kept = new KeptStore(this.#kept);
            this.#keptShared = false;
            wholeCopy();
        }
        return this.#kept;
    }
    /** A tree that holds what this one holds and shares its pages. This one is not written again. */
    fork() {
        return new Live(this);
    }
    /**
     * What the tree holds now, for a step of the call that may fail and be taken back: a fork, which
     * shares every page. This tree goes on under a new generation, so what it writes from here it
     * copies first, and the snapshot keeps what it was given.
     */
    snapshot() {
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
    restore(held) {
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
        this.runningLevel = held.runningLevel;
    }
    // ------------------------------------------------------------------------------------ reading
    get(id) {
        return this.#slots.get(id);
    }
    holds(id) {
        return this.#slots.get(id) !== undefined;
    }
    parentOf(id) {
        return this.#slots.get(id)?.parent;
    }
    /** How many slot ids the tree has given. */
    get size() {
        return this.#slots.length;
    }
    block(id) {
        const slot = id === undefined ? undefined : this.#slots.get(id);
        return slot?.kind === "block" ? slot : undefined;
    }
    instance(id) {
        const slot = id === undefined ? undefined : this.#slots.get(id);
        return slot?.kind === "instance" ? slot : undefined;
    }
    component(id) {
        const slot = id === undefined ? undefined : this.#slots.get(id);
        return slot?.kind === "component" ? slot : undefined;
    }
    row(id) {
        const slot = id === undefined ? undefined : this.#slots.get(id);
        return slot?.kind === "row" ? slot : undefined;
    }
    realized(id) {
        const slot = id === undefined ? undefined : this.#slots.get(id);
        return slot?.kind === "realized" ? slot : undefined;
    }
    // ----------------------------------------------------------------------------- realized items
    /** The slot of realized item `item`. */
    itemSlot(item) {
        const found = this.#items.get(item);
        return found === undefined || found === NO_SLOT ? undefined : found;
    }
    /** The realized items, in ascending id, each with its slot. */
    itemSlots() {
        const out = [];
        for (let item = 0; item < this.#items.length; item += 1) {
            const slot = this.#items.get(item);
            if (slot !== NO_SLOT) {
                out.push([item, slot]);
            }
        }
        return out;
    }
    /** The first realized item, in ascending id. */
    firstItem() {
        for (let item = 0; item < this.#items.length; item += 1) {
            const slot = this.#items.get(item);
            if (slot !== NO_SLOT) {
                return slot;
            }
        }
        return undefined;
    }
    /** The lowest item id that is not realized. */
    freeItem() {
        return this.#itemsFree[0] ?? this.#items.length;
    }
    #freeItems() {
        if (this.#itemsFreeShared) {
            this.#itemsFree = this.#itemsFree.slice();
            this.#itemsFreeShared = false;
            wholeCopy();
        }
        return this.#itemsFree;
    }
    holdItem(item, slot) {
        const known = this.#items.length;
        if (item < known) {
            const free = this.#freeItems();
            const at = free.indexOf(item);
            if (at >= 0) {
                free.splice(at, 1);
            }
        }
        else if (item > known) {
            const free = this.#freeItems();
            for (let id = known; id < item; id += 1) {
                free.push(id);
            }
        }
        this.#items.set(item, slot, this.#generation, NO_SLOT);
    }
    /** Lets go of item id `item` when `slot` holds it. */
    letItem(item, slot) {
        if (this.itemSlot(item) !== slot) {
            return;
        }
        this.#items.set(item, NO_SLOT, this.#generation, NO_SLOT);
        const free = this.#freeItems();
        let at = 0;
        while (at < free.length && free[at] < item) {
            at += 1;
        }
        free.splice(at, 0, item);
    }
    get root() {
        return this.#slots.get(ROOT);
    }
    made(id) {
        const slot = this.#slots.get(id);
        return slot?.kind === "instance" || slot?.kind === "component" ? slot.made : undefined;
    }
    generation(id) {
        return this.#generations.get(id) ?? 0;
    }
    scopeRef(id, body) {
        return { id, generation: this.generation(id), body, level: OWN };
    }
    /** The scope of a slot's own part or of one of its levels. */
    scopeRefAt(at, body) {
        const id = atId(at);
        return { id, generation: this.generation(id), body, level: levelOf(at) };
    }
    // ------------------------------------------------------------------------------------- levels
    /** The levels slot `id` holds, outermost first, as a list: for what is no step of a flush (a census, a reload, identity). */
    levels(id) {
        const levels = this.#slots.get(id)?.levels;
        return levels === undefined ? NO_LEVELS : Array.isArray(levels) ? levels : [levels];
    }
    /** How many levels slot `id` holds. */
    levelCount(id) {
        const slot = this.#slots.get(id);
        return slot === undefined ? 0 : levelCount(slot);
    }
    level(at) {
        // `isLevel`, `atId` and `levelOf` written out: this is the read of every level's part.
        const index = (at & 255) - 1;
        if (index < 0) {
            return undefined;
        }
        const levels = this.#slots.get((at - index - 1) / 256)?.levels;
        return levels === undefined ? undefined : Array.isArray(levels) ? levels[index] : index === 0 ? levels : undefined;
    }
    /** What the slot's parent sees of slot `id`: its outermost level, or its own part. */
    outer(id) {
        return this.#slots.get(id)?.levels === undefined ? atOwn(id) : atLevel(id, 0);
    }
    /**
     * The place a walk upward goes to from `at`: from the own part to the innermost level, from a
     * level to the one outside it, and from the outermost level, or the own part of a slot with no
     * levels, to the slot's parent.
     */
    up(at) {
        const slot = this.#slots.get(atId(at));
        return slot === undefined ? undefined : upFrom(slot, at);
    }
    /** The place that holds position `position` of slot `id`: level `position` while there is one, and the own part otherwise. */
    position(id, position) {
        return position < this.levelCount(id) ? atLevel(id, position) : atOwn(id);
    }
    /** The component instance or the level `at` names. */
    componentAt(at) {
        if ((at & 255) !== 0) {
            return this.level(at);
        }
        const slot = this.#slots.get(at / 256);
        return slot?.kind === "component" ? slot : undefined;
    }
    /** The fragment a level or an own part was placed from. */
    madeAt(at) {
        return isLevel(at) ? this.level(at)?.made : this.made(atId(at));
    }
    /** The first computation index of `at`: 0 for an own part, and from {@link LEVEL} for a level. */
    compBase(at) {
        const level = this.level(at);
        return level === undefined ? 0 : LEVEL + level.comps;
    }
    /** The held record of the position that holds `at`, a level or an own part. */
    heldCompAt(at) {
        if (isLevel(at)) {
            const level = this.level(at);
            return level?.held === undefined ? undefined : compRef(atId(at), LEVEL + level.comps + partPlainCount(level));
        }
        const id = atId(at);
        const slot = this.#slots.get(id);
        if (slot?.kind === "instance" && slot.held !== undefined) {
            return compRef(id, slot.plain.length + slot.entries.length);
        }
        if (slot?.kind === "component" && slot.held !== undefined) {
            return compRef(id, slot.plain.length);
        }
        return undefined;
    }
    /** What the position that holds `at` keeps of its leaf. */
    heldAt(at) {
        if (isLevel(at)) {
            return this.level(at)?.held;
        }
        const slot = this.#slots.get(atId(at));
        return slot?.kind === "instance" || slot?.kind === "component" ? slot.held : undefined;
    }
    /** What slot `id`'s outer position keeps of its leaf, when a construction is held there. */
    held(id) {
        return this.heldAt(this.outer(id));
    }
    /** Sets what the position that holds `at` keeps of its leaf. */
    setHeld(at, held) {
        if (isLevel(at)) {
            this.writableLevel(at).held = held;
            return;
        }
        const slot = this.writable(atId(at));
        if (slot.kind === "instance" || slot.kind === "component") {
            slot.held = held;
        }
    }
    /** The cell a read of prop `index` of `at` reads: an alias's source, or the prop's own cell. */
    propRef(at, index) {
        const component = this.componentAt(at);
        return (component === undefined ? undefined : partAlias(component, index)) ?? this.propCellRef(at, index);
    }
    /** The cell prop `index` of `at` holds itself, whether or not the prop reads an alias. */
    propCellRef(at, index) {
        const level = this.level(at);
        if (level === undefined) {
            return cellRef(CellKind.prop, atId(at), index);
        }
        const captures = level.made === undefined ? 0 : level.made.captures.length;
        return cellRef(CellKind.level, atId(at), level.cells + captures + index);
    }
    /** The cell of capture `index` of `at`. */
    captureRef(at, index) {
        const level = this.level(at);
        return level === undefined ? cellRef(CellKind.capture, atId(at), index) : cellRef(CellKind.level, atId(at), level.cells + index);
    }
    alive(scope) {
        return this.#slots.get(scope.id) !== undefined && this.generation(scope.id) === scope.generation;
    }
    /** The instance that owns node `node`. */
    owner(node) {
        const found = this.#owners.get(node);
        return found === undefined || found === NO_SLOT ? undefined : found;
    }
    /** Every slot id in use, ascending. */
    *ids() {
        for (let id = 0; id < this.#slots.length; id += 1) {
            if (this.#slots.get(id) !== undefined) {
                yield id;
            }
        }
    }
    /** @internal What the tree holds, for a test to compare two points; nothing in the guarded build. */
    static internals = metered
        ? {
            dump(live) {
                const slots = [];
                for (const id of live.ids()) {
                    slots.push(dumpSlot(live.#slots.get(id), live.generation(id)));
                }
                return {
                    slots, liveNodes: live.liveNodes, liveItems: live.liveItems, sequence: live.sequence, runs: NodeRuns.internals.dump(live.#runs),
                    free: [...live.#free], kept: KeptStore.internals.dump(live.#kept), items: live.itemSlots(), itemsFree: [...live.#itemsFree],
                };
            },
        }
        : undefined;
    // ------------------------------------------------------------------------------------ writing
    /**
     * The slot `id`, to write: the write barrier. A slot of an older generation is copied first,
     * and its page before it, so the trees this one was forked from keep theirs.
     */
    writable(id) {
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
    writableBlock(id) {
        return this.writable(id);
    }
    writableRow(id) {
        return this.writable(id);
    }
    /** Template instance `id`, to write its own part: the own part's barrier, past the shell's. */
    writableInstance(id) {
        const found = this.#slots.get(id);
        // A slot this tree wrote, shell and own part, is written in place.
        if (found !== undefined && found.generation === this.#generation && found.ownGeneration === this.#generation) {
            return found;
        }
        const slot = this.writable(id);
        if (slot.ownGeneration !== this.#generation) {
            copyOwn(slot, this.#generation);
        }
        return slot;
    }
    /** Component instance `id`, to write its own part: the own part's barrier, past the shell's. */
    writableComponent(id) {
        const slot = this.writable(id);
        if (slot.ownGeneration !== this.#generation) {
            copyOwn(slot, this.#generation);
        }
        return slot;
    }
    /** Level `at`, to write: the level's barrier, past the shell's. The slot's other levels and its own part are not copied. */
    writableLevel(at) {
        const index = (at & 255) - 1;
        const id = (at - index - 1) / 256;
        const found = this.#slots.get(id);
        // A level this tree wrote, in a shell it wrote, is written in place.
        if (found !== undefined && found.generation === this.#generation) {
            const levels = found.levels;
            const level = Array.isArray(levels) ? levels[index] : index === 0 ? levels : undefined;
            if (level !== undefined && level.generation === this.#generation) {
                return level;
            }
        }
        const slot = this.writable(id);
        const level = levelAt(slot, index);
        if (level === undefined) {
            throw new Error("A level of the live tree is gone.");
        }
        if (level.generation === this.#generation) {
            return level;
        }
        const copy = cloneLevel(level, this.#generation);
        if (Array.isArray(slot.levels)) {
            slot.levels[index] = copy;
        }
        else {
            slot.levels = copy;
        }
        return copy;
    }
    /** The component instance or the level `at` names, to write. */
    writableComponentAt(at) {
        return (at & 255) !== 0 ? this.writableLevel(at) : this.writableComponent(at / 256);
    }
    writableRealized(id) {
        return this.writable(id);
    }
    get writableRoot() {
        return this.writable(ROOT);
    }
    #freeList() {
        if (this.#freeShared) {
            this.#free = this.#free.slice();
            this.#freeShared = false;
            wholeCopy();
        }
        return this.#free;
    }
    /** The node id runs, to allocate from or release to. */
    get writableRuns() {
        if (this.#runsShared) {
            this.#runs = this.#runs.clone();
            this.#runsShared = false;
            wholeCopy();
        }
        return this.#runs;
    }
    /** Adds a slot under `parent`, and returns its id. */
    insert(parent, slot) {
        const free = this.#freeList();
        const id = free.length > 0 ? free.pop() : this.#slots.length;
        // The literal the caller made is the slot: a copy of it was a second object for every slot.
        slot.id = id;
        slot.generation = this.#generation;
        if (slot.kind === "instance" || slot.kind === "component") {
            slot.ownGeneration = this.#generation;
        }
        else if (slot.kind === "reserved") {
            this.#reserving = true;
        }
        slot.parent = parent;
        this.#slots.set(id, slot, this.#generation, undefined);
        if (id >= this.#generations.length) {
            this.#generations.set(id, 0, this.#generation, 0);
        }
        return id;
    }
    /**
     * Makes `slot` the content of a position under `owner`: built into `owner` when it is a reserved
     * slot, as its own part (D10, *The slot a body makes*), and a new slot under it otherwise.
     */
    buildInto(owner, slot) {
        if (!this.#reserving || this.#slots.get(owner)?.kind !== "reserved") {
            return this.insert(owner, slot);
        }
        const shell = this.writable(owner);
        slot.id = owner;
        slot.generation = this.#generation;
        if (slot.kind === "instance" || slot.kind === "component") {
            slot.ownGeneration = this.#generation;
        }
        slot.parent = shell.parent;
        slot.ordinal = shell.ordinal;
        slot.watchers = shell.watchers;
        if (shell.levels !== undefined) {
            slot.levels = shell.levels;
        }
        this.#slots.page(owner, this.#generation)[owner & 255] = slot;
        return owner;
    }
    /**
     * Adds a level for `part`, a placement whose declaration declares `props` props, to reserved slot
     * `id`, after its other levels: its cells and computations are numbered after theirs.
     */
    addLevel(id, made, info) {
        const slot = this.writable(id);
        const count = levelCount(slot);
        const last = count === 0 ? undefined : levelAt(slot, count - 1);
        const cells = last === undefined ? 0 : last.cells + last.cellCount;
        const comps = last === undefined ? 0 : last.comps + levelComps(last);
        const level = new LevelW(this.#generation, NO_REFS, made, info, NO_LEVEL_CELLS, NO_LEVEL_EMITS, NO_LEVEL_PLAIN, NO_LEVEL_ALIASES, undefined, cells, comps);
        if (slot.levels === undefined) {
            slot.levels = level;
        }
        else if (Array.isArray(slot.levels)) {
            slot.levels.push(level);
        }
        else {
            slot.levels = [slot.levels, level];
        }
        return atLevel(id, count);
    }
    /**
     * Inserts under `owner` the reserved slot a chain of levels starts on (D10), with its first level,
     * for `made`, already in it: the slot is made in its final shape, `levels` a member of its literal,
     * so that it gains no member later (speed-up-lean-rows D3: the shape it would change to is held
     * by no object once the slot's own part is built into it, and a full collection that keeps no
     * maps clears it from the code that embeds it). The first level's cells and computations start at
     * 0, so it needs nothing of the slot.
     */
    insertReserved(owner, made, info) {
        const level = new LevelW(this.#generation, NO_REFS, made, info, NO_LEVEL_CELLS, NO_LEVEL_EMITS, NO_LEVEL_PLAIN, NO_LEVEL_ALIASES, undefined, 0, 0);
        const id = this.insert(owner, {
            id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS, kind: "reserved", levels: level,
        });
        return atLevel(id, 0);
    }
    /** Removes a slot, and returns what it held. Its id is free at once, with a new generation. */
    remove(id) {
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
    own(base, count, instance) {
        for (let node = base; node < base + count; node += 1) {
            if (instance !== undefined) {
                this.#owners.set(node, instance, this.#generation, NO_SLOT);
            }
            else if (node < this.#owners.length) {
                this.#owners.set(node, NO_SLOT, this.#generation, NO_SLOT);
            }
        }
    }
    // -------------------------------------------------------------------------------------- cells
    #cells(slot, kind) {
        return slot === undefined ? undefined : cellsOf(slot, kind);
    }
    cell(cell) {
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
            case CellKind.level:
                return levelCellOf(slot, cellIndex(cell));
            default:
                return this.#cells(slot, kind)?.[cellIndex(cell)];
        }
    }
    /** The cell `cell` of a slot made writable, through the barrier of the part that holds it. */
    #cellW(cell) {
        const kind = cellKind(cell);
        const id = kind === CellKind.arg ? ROOT : cellId(cell);
        if (kind === CellKind.level) {
            // A level cell: found once, in the level made writable.
            const slot = this.#slots.get(id);
            const n = cellIndex(cell);
            const index = slot === undefined ? -1 : levelCellIndex(slot, n);
            if (index < 0) {
                return undefined;
            }
            const level = this.writableLevel(atLevel(id, index));
            const at = n - level.cells;
            const captures = level.made === undefined ? NO_CAPTURES : level.made.captures;
            return (at < captures.length ? captures[at][1] : partProp(level, at - captures.length));
        }
        if (this.cell(cell) === undefined) {
            return undefined;
        }
        switch (kind) {
            case CellKind.prop:
            case CellKind.state:
                this.writableComponent(id);
                break;
            case CellKind.capture:
                if (this.#slots.get(id).kind === "instance") {
                    this.writableInstance(id);
                }
                else {
                    this.writableComponent(id);
                }
                break;
            default:
                this.writable(id);
        }
        return this.cell(cell);
    }
    /** Sets the value of a cell, whoever reads it. */
    setCell(cell, value) {
        const held = this.#cellW(cell);
        if (held !== undefined) {
            held.value = value;
        }
    }
    // ------------------------------------------------------------------------------- computations
    compOf(at) {
        const slot = this.#slots.get(compSlot(at));
        const index = compIndex(at);
        if (index >= LEVEL && slot?.levels !== undefined) {
            const level = slot === undefined ? undefined : levelComp(slot, index - LEVEL);
            if (level === undefined) {
                return undefined;
            }
            const local = index - LEVEL - level.comps;
            return local < partPlainCount(level) ? partPlain(level, local).comp : level.held?.comp;
        }
        switch (slot?.kind) {
            case "block":
                return index === 0 ? slot.comp : slot.content.kind === "provide" ? slot.content.comps[index - 1] : undefined;
            case "instance": {
                const plain = slot.plain.length;
                if (index < plain) {
                    return slot.plain[index].comp;
                }
                const entries = plain + slot.entries.length;
                return index < entries ? slot.entries[index - plain].comp : index === entries ? slot.held?.comp : undefined;
            }
            case "component":
                return index < slot.plain.length ? slot.plain[index].comp : index === slot.plain.length ? slot.held?.comp : undefined;
            case "realized":
                return index === 0 ? slot.comp : undefined;
            default:
                return undefined;
        }
    }
    #setComp(at, comp) {
        const id = compSlot(at);
        const index = compIndex(at);
        if (this.namesLevel(at)) {
            const place = this.compPlace(at);
            if (!isLevel(place)) {
                return;
            }
            const level = this.writableLevel(place);
            const local = index - LEVEL - level.comps;
            const plain = partPlain(level, local);
            if (plain !== undefined) {
                setPartPlain(level, local, { comp, values: plain.values });
            }
            else if (local === partPlainCount(level) && level.held !== undefined) {
                const held = level.held;
                level.held = {
                    comp, value: held.value, ctx: held.ctx, listed: held.listed, within: held.within, linked: held.linked, declaration: held.declaration,
                };
            }
            return;
        }
        const found = this.#slots.get(id);
        const slot = found?.kind === "instance" ? this.writableInstance(id) : found?.kind === "component" ? this.writableComponent(id) : this.writable(id);
        if (slot.kind === "block") {
            if (index === 0) {
                slot.comp = comp;
            }
            else if (slot.content.kind === "provide") {
                const comps = slot.content.comps.slice();
                comps[index - 1] = comp;
                slot.content = { ...slot.content, comps };
            }
        }
        else if (slot.kind === "instance" || slot.kind === "component") {
            const plain = slot.plain[index];
            if (plain !== undefined) {
                slot.plain[index] = { comp, values: plain.values };
                return;
            }
            const at = index - slot.plain.length;
            const entries = slot.kind === "instance" ? slot.entries : NO_ENTRIES;
            // Each record written whole, in its one shape: a spread costs several times more.
            if (at < entries.length) {
                const entry = entries[at];
                entries[at] = { hole: entry.hole, comp, value: entry.value, placed: entry.placed, listed: entry.listed, branches: entry.branches };
            }
            else if (at === entries.length && slot.held !== undefined) {
                const held = slot.held;
                slot.held = {
                    comp, value: held.value, ctx: held.ctx, listed: held.listed, within: held.within, linked: held.linked, declaration: held.declaration,
                };
            }
        }
        else if (slot.kind === "realized" && index === 0) {
            slot.comp = comp;
        }
    }
    /**
     * Whether computation `at` is numbered among its slot's levels: an index from {@link LEVEL} on a
     * slot that holds levels. A slot with none numbers its own part's computations from 0 with no
     * bound, so there an index past {@link LEVEL} is its own part's (review RF84).
     */
    namesLevel(at) {
        return compIndex(at) >= LEVEL && this.#slots.get(compSlot(at))?.levels !== undefined;
    }
    /** The place that holds computation `at`: one of its slot's levels, or the own part. */
    compPlace(at) {
        const id = compSlot(at);
        const index = compIndex(at);
        if (index < LEVEL) {
            return atOwn(id);
        }
        const levels = this.#slots.get(id)?.levels;
        if (levels === undefined) {
            return atOwn(id);
        }
        const n = index - LEVEL;
        if (!Array.isArray(levels)) {
            const level = levels;
            return n >= level.comps && n < level.comps + levelComps(level) ? atLevel(id, 0) : atOwn(id);
        }
        for (let k = 0; k < levels.length; k += 1) {
            const level = levels[k];
            if (n >= level.comps && n < level.comps + levelComps(level)) {
                return atLevel(id, k);
            }
        }
        return atOwn(id);
    }
    /** The level whose computations hold `at`, an index from {@link LEVEL}, read in one lookup of its slot. */
    levelOfComp(at) {
        const slot = this.#slots.get(compSlot(at));
        if (slot === undefined) {
            return undefined;
        }
        const levels = slot.levels;
        if (levels === undefined) {
            return undefined;
        }
        const n = compIndex(at) - LEVEL;
        if (!Array.isArray(levels)) {
            const level = levels;
            return n >= level.comps && n < level.comps + levelComps(level) ? level : undefined;
        }
        return levelComp(slot, n);
    }
    /**
     * How many items of the stream the content at a block position is: a block's, a held template
     * instance's one node, or a held component's body's. The levels of a slot add nothing: every
     * position of the slot holds what its own part holds.
     */
    lenOf(id) {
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
    /** Whether the content at a block position is a list whatever it holds, as the slot's parent reads it: position 0 of the slot. */
    listedOf(id) {
        return id === undefined ? true : this.listedAt(id, 0);
    }
    /**
     * Whether position `position` of slot `id` is a list whatever it holds (D10, *Which position a
     * slot answers for*): position 0 is the slot's outer position, and position `k + 1` the body
     * position of level `k`. A level's position answers by the flag of its held record; the own
     * part's by a block's flag, or by its held record's.
     */
    listedAt(id, position) {
        const slot = this.#slots.get(id);
        const level = slot === undefined ? undefined : levelAt(slot, position);
        if (level !== undefined) {
            return level.held === undefined || level.held.listed;
        }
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
    holeLen(instance, hole) {
        const entry = entryOf(instance, hole);
        if (entry !== undefined) {
            return instance.entries[entry].placed === undefined ? 0 : 1;
        }
        return this.lenOf(instance.holes[hole]);
    }
    /** Names `child` as the content of block position `parent`: the root's, a row's, a component's body, an if block's branch or a provide scope's body. */
    setChild(parent, child) {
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
    /** How many computations the levels of slot `id` hold, numbered from {@link LEVEL} (review RF56). */
    levelComputations(id) {
        const slot = this.#slots.get(id);
        const count = slot === undefined ? 0 : levelCount(slot);
        const last = count === 0 ? undefined : levelAt(slot, count - 1);
        return last === undefined ? 0 : last.comps + levelComps(last);
    }
    /** How many computations the own part of slot `id` holds, numbered from 0. */
    computations(id) {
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
    /** The watchers of a slot's own part or of a level. */
    watchersOf(source) {
        return isLevel(source) ? this.level(source)?.watchers : this.#slots.get(atId(source))?.watchers;
    }
    /** Makes `at` a watcher of `source`, or no more of one. */
    #watch(source, at, watching) {
        if (isLevel(source)) {
            if (this.level(source) === undefined) {
                return;
            }
            const level = this.writableLevel(source);
            if (watching) {
                level.watchers = joined(level.watchers, at);
            }
            else {
                refsLeave(level.watchers, at);
            }
            return;
        }
        if (this.#slots.get(atId(source)) === undefined) {
            return;
        }
        const slot = this.writable(atId(source));
        if (watching) {
            slot.watchers = joined(slot.watchers, at);
        }
        else {
            refsLeave(slot.watchers, at);
        }
    }
    /**
     * The slots and levels whose environment the computation `at` reads, nearest first, and how many
     * of them supply the overrides a handler or a fragment made there captures. A level stands where
     * its placement slot stood, between the own part and the slot's parent.
     */
    #sourcesOf(at) {
        const sources = [];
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
        const place = this.compPlace(at);
        // A held position's own computation stands where the leaf it replaces stood: above the
        // position, not inside what it holds. A block's own computations start above it too.
        const own = (isLevel(place) || first.kind === "instance" || first.kind === "component") && this.heldCompAt(place) !== at;
        let below = place;
        let next = own ? place : this.up(place);
        while (next !== undefined) {
            const pos = next;
            const id = atId(pos);
            const slot = this.#slots.get(id);
            if (slot === undefined) {
                break;
            }
            if (isLevel(pos)) {
                if (layersOpen) {
                    sources.push(pos);
                    if (aroundOpen) {
                        if (whole || !levelBody(pos, below)) {
                            around = sources.length;
                        }
                        aroundOpen = whole;
                    }
                }
                below = pos;
                next = upFrom(slot, pos);
                continue;
            }
            if (slot.kind === "root") {
                sources.push(pos);
                break;
            }
            if (slot.kind === "realized") {
                if (aroundOpen) {
                    whole = true;
                }
            }
            else if (layersOpen) {
                switch (slot.kind) {
                    case "block":
                        if (slot.content.kind === "provide" && slot.content.body === atId(below) && atId(below) !== id) {
                            sources.push(pos);
                            if (aroundOpen) {
                                around = sources.length;
                            }
                        }
                        break;
                    case "instance":
                        sources.push(pos);
                        if (aroundOpen) {
                            around = sources.length;
                            aroundOpen = whole;
                        }
                        if (slot.made.isData) {
                            layersOpen = false;
                        }
                        break;
                    case "component":
                        sources.push(pos);
                        if (aroundOpen) {
                            if (whole || slot.body !== atId(below) || atId(below) === id) {
                                around = sources.length;
                            }
                            aroundOpen = whole;
                        }
                        break;
                    default:
                        break;
                }
            }
            below = pos;
            next = upFrom(slot, pos);
        }
        return [sources, around];
    }
    /**
     * Records what the computation `at` read: it leaves the cells it reads no more and joins those
     * it reads now, and watches the slots that supply its environment when it read any of it.
     */
    record(at, cells, inputs, overridden, captured, verified) {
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
        let sources = NO_SOURCES;
        let around = 0;
        if (overridden || captured || inputs.length > 0) {
            [sources, around] = this.#sourcesOf(at);
        }
        const watched = old.sources;
        if (sources.length !== watched.length || sources.some((source, index) => source !== watched[index])) {
            for (const source of watched) {
                const watching = this.watchersOf(source);
                if (watching !== undefined && refsHave(watching, at)) {
                    this.#watch(source, at, false);
                }
            }
            for (const source of sources) {
                this.#watch(source, at, true);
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
    /**
     * The record of a new computation `at` that read `cells` and nothing else at revision `verified`,
     * with `at` joined to the readers of each cell: what {@link record} writes for it over the empty
     * record it starts with, which the caller writes itself (`recordExact` in `place.ts`;
     * speed-up-lean-rows D4).
     */
    newRecord(at, cells, inputs, verified) {
        for (const cell of cells) {
            const held = this.#cellW(cell);
            if (held !== undefined) {
                held.readers = joined(held.readers, at);
            }
        }
        return cells.length === 0 && inputs.length === 0 && verified === 0
            ? NO_COMP
            : { cells, inputs, verified, overridden: false, captured: false, sources: NO_SOURCES, around: 0 };
    }
    /** Marks the record of `at` as found to hold at revision `verified`. */
    verify(at, verified) {
        const comp = this.compOf(at);
        if (comp !== undefined && comp.verified !== verified) {
            this.#setComp(at, { ...comp, verified });
        }
    }
    /** Takes a computation that is gone, whose record was `comp`, out of what it read. */
    forget(at, comp) {
        for (const cell of comp.cells) {
            const held = this.cell(cell);
            if (held !== undefined && refsHave(held.readers, at)) {
                refsLeave(this.#cellW(cell).readers, at);
            }
        }
        for (const source of comp.sources) {
            // A source that is dropped with it is already gone.
            const watching = this.watchersOf(source);
            if (watching !== undefined && refsHave(watching, at)) {
                this.#watch(source, at, false);
            }
        }
    }
}
/**
 * The place a walk upward goes to from `at`, given `slot`, the slot `at` names: {@link Live.up}
 * with the slot already read, as the walks hold it.
 */
export function upFrom(slot, at) {
    const levels = slot.levels;
    if (levels !== undefined) {
        const level = levelOf(at);
        if (level === OWN) {
            return atLevel(slot.id, Array.isArray(levels) ? levels.length - 1 : 0);
        }
        if (level > 0) {
            return at - 1;
        }
    }
    const parent = slot.parent;
    return parent === undefined ? undefined : atOwn(parent);
}
/** How many levels `slot` holds. */
export function levelCount(slot) {
    const levels = slot.levels;
    return levels === undefined ? 0 : Array.isArray(levels) ? levels.length : 1;
}
/** Level `index` of `slot`, outermost first. */
export function levelAt(slot, index) {
    const levels = slot.levels;
    return levels === undefined ? undefined : Array.isArray(levels) ? levels[index] : index === 0 ? levels : undefined;
}
/** The index of the level of `slot` that holds level cell `n`, or -1. */
function levelCellIndex(slot, n) {
    const levels = slot.levels;
    if (levels === undefined) {
        return -1;
    }
    if (!Array.isArray(levels)) {
        return n >= levels.cells && n < levels.cells + levels.cellCount ? 0 : -1;
    }
    for (let index = 0; index < levels.length; index += 1) {
        const level = levels[index];
        if (n >= level.cells && n < level.cells + level.cellCount) {
            return index;
        }
    }
    return -1;
}
/** The level of `slot` that holds level cell `n`. */
function levelCell(slot, n) {
    const index = levelCellIndex(slot, n);
    return index < 0 ? undefined : levelAt(slot, index);
}
/** The level of `slot` that holds level computation `n`, counted from {@link LEVEL}. */
function levelComp(slot, n) {
    const levels = slot.levels;
    if (levels === undefined) {
        return undefined;
    }
    if (!Array.isArray(levels)) {
        return n >= levels.comps && n < levels.comps + levelComps(levels) ? levels : undefined;
    }
    for (let index = 0; index < levels.length; index += 1) {
        const level = levels[index];
        if (n >= level.comps && n < level.comps + levelComps(level)) {
            return level;
        }
    }
    return undefined;
}
const NO_CAPTURES = [];
/** Level cell `n` of `slot`: a capture of the level that holds it, then its declared props. Kept out of {@link Live.cell}, so that the reads of the other kinds stay small. */
function levelCellOf(slot, n) {
    const level = levelCell(slot, n);
    if (level === undefined) {
        return undefined;
    }
    const at = n - level.cells;
    const captures = level.made === undefined ? NO_CAPTURES : level.made.captures;
    return at < captures.length ? captures[at][1] : partProp(level, at - captures.length);
}
/** Whether `body`, the body of slot `id`, is what a walk up came from, `below`: a child, and not a level of the slot. */
function bodyOf(body, below, id) {
    return body === atId(below) && atId(below) !== id;
}
/** Whether `below` is in the body of level `at`: a later level of the same slot, or its own part, pending or built. */
export function levelBody(at, below) {
    if (atId(below) !== atId(at)) {
        return false;
    }
    const level = levelOf(below);
    return level === OWN || level > levelOf(at);
}
function cellsOf(slot, kind) {
    if (slot.kind !== "component") {
        return undefined;
    }
    return kind === CellKind.prop ? slot.props : kind === CellKind.state ? slot.state : undefined;
}
/** The scope a computation of the block or row `id` runs in: the nearest row, instance or component body at or above it, or the root. */
export function scopeAt(live, id) {
    for (let at = id; at !== undefined;) {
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
            default:
                break;
        }
        // A block's own part (or a reserved slot's pending one) is the body of the slot's innermost level.
        const levels = slot.levels;
        if (levels !== undefined) {
            return live.scopeRefAt(atLevel(at, Array.isArray(levels) ? levels.length - 1 : 0), true);
        }
        at = slot.parent;
    }
    return live.scopeRef(ROOT, true);
}
/**
 * The scope a computation at `at` runs in: a level's body, or the nearest row, template instance,
 * component body or level body at or above a slot's own part, or the root.
 */
export function scopeAtPlace(live, at) {
    return isLevel(at) ? live.scopeRefAt(at, true) : scopeAt(live, atId(at));
}
/**
 * The scope that made `made`, the `Made` of place `at`: its own creator, or for a derived one
 * ({@link BODY}) the body scope of the level above `at`, whose body position `at` is.
 */
export function creatorAt(live, at, made) {
    const creator = made.creator;
    if (creator !== BODY) {
        return creator;
    }
    const above = live.up(at);
    return above === undefined ? undefined : live.scopeRefAt(above, true);
}
/** Whether two scopes are one. */
export function sameScope(left, right) {
    return left === right
        || (left !== undefined && right !== undefined && left.id === right.id && left.generation === right.generation && left.body === right.body
            && left.level === right.level);
}
/**
 * How many template instances, or how many component steps, are at or above `id`: a slot is one
 * instance when its own part is a template instance, and each of its levels is a component step, as
 * its own part is when it is a component instance (D10, *Building*).
 */
export function depthOf(live, id, kind) {
    let depth = 0;
    for (let at = id; at !== undefined;) {
        const slot = live.get(at);
        if (slot === undefined) {
            break;
        }
        if (slot.kind === kind) {
            depth += 1;
        }
        if (kind === "component") {
            depth += levelCount(slot);
        }
        at = slot.parent;
    }
    return depth;
}
/**
 * The environment of the position of `child`, a slot's own part or a level, as `$env` entries,
 * outermost first: the provide scopes, the stamps of the template instances and the layers of the
 * component instances and levels above it. `own` is whether the layers of `child` itself are among
 * them, as they are for the holes of an instance and the body of a component.
 */
export function environmentOf(live, child, own) {
    return environmentUnder(live, own ? child : live.up(child), child);
}
/**
 * The environment of a position under `start` whose content is `child`: the walk of
 * {@link environmentOf} from `start` up. A level reads as the stateless component slot it folds.
 */
export function environmentUnder(live, start, child) {
    // Innermost first, each layer's entries in order. Most positions are under no provide, no stamp
    // and no carried layer, and then nothing is allocated.
    let layers;
    let whole;
    let below = child;
    let at = start;
    while (at !== undefined) {
        const pos = at;
        const id = atId(pos);
        const slot = live.get(id);
        if (slot === undefined) {
            break;
        }
        if (isLevel(pos)) {
            const level = live.level(pos);
            if (level !== undefined) {
                if (levelBody(pos, below) && level.carried.length > 0) {
                    (layers ??= []).push(level.carried);
                }
                if (level.made !== undefined && level.made.stamps.length > 0) {
                    (layers ??= []).push(level.made.stamps);
                }
            }
            below = pos;
            at = upFrom(slot, pos);
            continue;
        }
        if (slot.kind === "block") {
            const content = slot.content;
            if (content.kind === "provide" && bodyOf(content.body, below, id)) {
                for (let index = content.entries.length - 1; index >= 0; index -= 1) {
                    if (content.entries[index].length > 0) {
                        (layers ??= []).push(content.entries[index]);
                    }
                }
            }
        }
        else if (slot.kind === "instance") {
            if (slot.made.stamps.length > 0) {
                (layers ??= []).push(slot.made.stamps);
            }
            if (slot.made.isData) {
                whole = slot.made.environment;
                break;
            }
        }
        else if (slot.kind === "component") {
            // The body reads the layers a descriptor carried; the computations of the component's own
            // template node do not.
            if (bodyOf(slot.body, below, id) && slot.carried.length > 0) {
                (layers ??= []).push(slot.carried);
            }
            if (slot.made !== undefined && slot.made.stamps.length > 0) {
                (layers ??= []).push(slot.made.stamps);
            }
        }
        below = pos;
        at = upFrom(slot, pos);
    }
    if (layers === undefined) {
        return whole === undefined || whole.length === 0 ? EMPTY : [...whole];
    }
    const entries = whole === undefined ? [] : [...whole];
    for (let index = layers.length - 1; index >= 0; index -= 1) {
        entries.push(...layers[index]);
    }
    return entries;
}
/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body, and a
 * level's, starts from nothing.
 */
export function aroundOf(live, child, own) {
    return aroundUnder(live, own ? child : live.up(child), child);
}
/** The overrides written around a position under `start` whose content is `child`: the walk of {@link aroundOf} from `start` up. */
export function aroundUnder(live, start, child) {
    const layers = [];
    let base;
    let item;
    let below = child;
    let at = start;
    scan: while (at !== undefined) {
        const pos = at;
        const id = atId(pos);
        const slot = live.get(id);
        if (slot === undefined) {
            break;
        }
        if (isLevel(pos)) {
            if (!levelBody(pos, below)) {
                base = live.level(pos)?.made?.around;
            }
            break;
        }
        switch (slot.kind) {
            case "block": {
                const content = slot.content;
                if (content.kind === "provide" && bodyOf(content.body, below, id)) {
                    for (let index = content.entries.length - 1; index >= 0; index -= 1) {
                        layers.push(content.entries[index]);
                    }
                }
                break;
            }
            case "instance":
                base = slot.made.around;
                break scan;
            case "component":
                if (!bodyOf(slot.body, below, id)) {
                    base = slot.made?.around;
                }
                break scan;
            case "realized":
                item = id;
                break scan;
            case "root":
                break scan;
            default:
                break;
        }
        below = pos;
        at = upFrom(slot, pos);
    }
    // A realized item's function body starts from the whole environment of the item's position: a
    // handler made there outside any component captures it.
    if (item !== undefined) {
        base = environmentOf(live, live.outer(item), false);
    }
    if (layers.length === 0) {
        return base ?? EMPTY;
    }
    const entries = base === undefined ? [] : [...base];
    for (let index = layers.length - 1; index >= 0; index -= 1) {
        entries.push(...layers[index]);
    }
    return entries;
}
const EMPTY = [];
function dumpSlot(slot, generation) {
    const cell = (held) => [held.value, refsSorted(held.readers)];
    const comp = (held) => [held.cells, held.inputs.map(dumpInput), held.verified, held.overridden, held.captured, held.sources, held.around];
    const made = (held) => (held === undefined ? null : [held.module, held.template, held.tnode, held.ns, held.creator ?? null, held.through, held.captures.map(([at, c]) => [at, cell(c)])]);
    const plain = (held) => held.map((entry) => [comp(entry.comp), entry.values]);
    const heldOf = (held) => (held === undefined ? null : [comp(held.comp), held.value, held.listed, held.within ?? null]);
    const levels = [];
    for (let index = 0; index < levelCount(slot); index += 1) {
        const level = levelAt(slot, index);
        levels.push({
            made: made(level.made), name: level.declaration.name, props: level.props.map(cell), emits: level.emits.map((emit) => emit !== undefined),
            plain: plain(level.plain), carried: level.carried, aliases: level.aliases.map((alias) => alias ?? null), held: heldOf(level.held),
            watchers: refsSorted(level.watchers), cells: level.cells, cellCount: level.cellCount, comps: level.comps,
        });
    }
    const base = {
        id: slot.id, kind: slot.kind, parent: slot.parent ?? null, ordinal: slot.ordinal, generation, watchers: refsSorted(slot.watchers),
        ...(levels.length === 0 ? {} : { levels }),
    };
    switch (slot.kind) {
        case "reserved":
            return base;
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
