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
import { pageCopy, slotCopy, wholeCopy } from "./probe.js";
import { NodeRuns } from "./tables.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** The root's slot. */
export const ROOT = 0;
export const CellKind = { arg: 0, prop: 1, state: 2, capture: 3, item: 4, index: 5, param: 6 };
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
/** The cell a read of prop `index` of component `id` reads: an alias's source, or the prop's own cell. */
export function propCell(component, id, index) {
    return component.aliases[index] ?? cellRef(CellKind.prop, id, index);
}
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
const cloneMade = (made) => ({ ...made, captures: made.captures.map(([slot, cell]) => [slot, cloneCell(cell)]) });
const clonePlain = (plain) => plain.map((entry) => ({ comp: entry.comp, values: entry.values }));
/** A copy of a slot that shares nothing a write changes in place with the slot it was made from. */
function cloneSlot(slot, generation) {
    const base = { generation, watchers: copyRefs(slot.watchers) };
    switch (slot.kind) {
        case "root":
            return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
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
            return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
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
    watchersOf(id) {
        return this.#slots.get(id)?.watchers;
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
        return { id, generation: this.generation(id), body };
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
    writableInstance(id) {
        return this.writable(id);
    }
    writableComponent(id) {
        return this.writable(id);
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
        slot.parent = parent;
        this.#slots.set(id, slot, this.#generation, undefined);
        if (id >= this.#generations.length) {
            this.#generations.set(id, 0, this.#generation, 0);
        }
        return id;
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
            default:
                return this.#cells(slot, kind)?.[cellIndex(cell)];
        }
    }
    /** The cell `cell` of a slot made writable. */
    #cellW(cell) {
        const kind = cellKind(cell);
        const id = kind === CellKind.arg ? ROOT : cellId(cell);
        if (this.cell(cell) === undefined) {
            return undefined;
        }
        this.writable(id);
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
        const slot = this.writable(compSlot(at));
        const index = compIndex(at);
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
    /** The computation of a slot held directly at a block position: the one that makes its fragment, numbered after the slot's other computations. */
    heldComp(id) {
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
    held(id) {
        const slot = this.#slots.get(id);
        return slot?.kind === "instance" || slot?.kind === "component" ? slot.held : undefined;
    }
    /** How many items of the stream the content at a block position is: a block's, a held template instance's one node, or a held component's body's. */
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
    /** Whether the content at a block position is a list whatever it holds: a block's flag, or for a held slot the one its leaf would have had. */
    listedOf(id) {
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
    /**
     * The slots whose environment the computation `at` reads, nearest first, and how many of them
     * supply the overrides a handler or a fragment made there captures.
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
        // A held slot's own computation stands where the leaf it replaces stood: below its parent, not
        // inside itself.
        const own = (first.kind === "instance" || first.kind === "component") && this.heldComp(compSlot(at)) !== at;
        let below = compSlot(at);
        let next = own ? compSlot(at) : first.parent;
        while (next !== undefined) {
            const id = next;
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
            }
            else if (layersOpen) {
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
            const watching = this.#slots.get(source);
            if (watching !== undefined && refsHave(watching.watchers, at)) {
                refsLeave(this.writable(source).watchers, at);
            }
        }
    }
}
function cellsOf(slot, kind) {
    if (slot.kind !== "component") {
        return undefined;
    }
    return kind === CellKind.prop ? slot.props : kind === CellKind.state ? slot.state : undefined;
}
/** The scope a computation of the block or row `id` runs in: the nearest row, instance or component body at or above it, or the root. */
export function scopeAt(live, id) {
    let at = id;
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
export function sameScope(left, right) {
    return left === right
        || (left !== undefined && right !== undefined && left.id === right.id && left.generation === right.generation && left.body === right.body);
}
/** How many slots of one kind are at or above `id`. */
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
export function environmentOf(live, child, own) {
    return environmentUnder(live, own ? child : live.get(child)?.parent, child);
}
/** The environment of a position under slot `start` whose content is `child`: the walk of {@link environmentOf} from `start` up. */
export function environmentUnder(live, start, child) {
    // Innermost first, each layer's entries in order. Most positions are under no provide, no stamp
    // and no carried layer, and then nothing is allocated.
    let layers;
    let whole;
    let below = child;
    let at = start;
    while (at !== undefined) {
        const slot = live.get(at);
        if (slot === undefined) {
            break;
        }
        if (slot.kind === "block") {
            const content = slot.content;
            if (content.kind === "provide" && content.body === below) {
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
    const entries = whole === undefined ? [] : [...whole];
    for (let index = layers.length - 1; index >= 0; index -= 1) {
        entries.push(...layers[index]);
    }
    return entries;
}
/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body starts
 * from nothing.
 */
export function aroundOf(live, child, own) {
    return aroundUnder(live, own ? child : live.get(child)?.parent, child);
}
/** The overrides written around a position under slot `start` whose content is `child`: the walk of {@link aroundOf} from `start` up. */
export function aroundUnder(live, start, child) {
    const layers = [];
    let base;
    let item;
    let below = child;
    let at = start;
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
                        layers.push(content.entries[index]);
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
