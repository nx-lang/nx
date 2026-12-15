/**
 * The flush: what changes the live tree after its first build, as the Rust session's `flush.rs`
 * does it. A write of a cell marks its readers; the flush visits the marked slots from the root,
 * parents before children, runs each marked computation again and reconciles what it gives with
 * what the stream holds, writing the ops that change it.
 */
import { NxFragment } from "../evaluate.js";
import { fail } from "../image.js";
import { eachString } from "./commit.js";
import { differenceOf, internal, sameData, shortcutCheck, shortcutFailed } from "./engine.js";
import { dropItems, dropRealized, visitItem, visitItems } from "./items.js";
import { irBodies } from "./bodies.js";
import { Mark, compIndex, compRef, compSlot, refsCount, refsSorted } from "./journal.js";
import { INEXACT } from "./static-reads.js";
import { rerunEntry, rerunHeld } from "./lean.js";
import { NO_SITE, holeSite } from "./meter.js";
import { NX_IR_NONE } from "../image.js";
import { creatorAt, CellKind, ENTRY, LEVEL, ROOT, aroundOf, atId, atLevel, atOwn, cellRef, entryOf, environmentOf, isLevel, levelAt, levelCount, sameScope, } from "./live.js";
import { blockKind, blockRefs, buildBranch, buildRow, emitInstance, holeValue, holdPlaced, itemsOf, placeItem, placedLen, propValue, propsAt, leafSite, plainKey, refsInto, rootArguments, rootProps, rootValue, rowLen, runFor, runIf, runLeaf, runOverride, runPlain, runProp, runProps, setEmits, setEntry, setProps, signature, } from "./place.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** Sets the engine's hooks a flush answers. */
export function attach(engine) {
    engine.write = (cell, value) => {
        write(engine, cell, value);
    };
    engine.markEntries = (id, old, now, around) => markEntries(engine, id, old, now, around);
}
/** Whether a write may defer an exact read ({@link runsToSame}); only a test of the metered build turns it off. */
let deferral = true;
/**
 * Turns part C3's deferral on or off for every session (`$session.setDeferral` of the metered
 * build), so that a test can run a script both ways and compare the batches, fuel and meter.
 */
export function setDeferral(on) {
    deferral = on;
}
/** Whether a keyed loop's rerun may take {@link appendRows}; only a test of the metered build turns it off. */
let appendShortcut = true;
/**
 * Turns the append shortcut of {@link rerunFor} on or off for every session
 * (`$session.setAppendShortcut` of the metered build), so that a test can run a script both ways
 * and compare the batches, fuel and meter.
 */
export function setAppendShortcut(on) {
    appendShortcut = on;
}
/** How far the append shortcut's splice is moved: a fault a test of the metered build plants, 0 otherwise. */
let appendFault = 0;
/**
 * Moves the splice {@link appendRows} writes by `offset` (`$session.setAppendFault` of the metered
 * build), so that a test can show that its check against the general path's plan fails, through a
 * reload's update of pending inputs too; 0 takes the fault out. The guarded build holds none of it.
 */
export function setAppendFault(offset) {
    appendFault = offset;
}
/**
 * Writes a cell. A value the same as the one held, as a host would see them written, changes
 * nothing; another marks every reader to run. Returns whether the value changed.
 */
export function write(engine, cell, value) {
    const live = engine.live;
    const held = live.cell(cell);
    if (held === undefined) {
        return internal("A cell of the live tree is gone.");
    }
    if (sameData(held.value, value)) {
        return false;
    }
    const old = held.value;
    if (refsCount(held.readers) === 0) {
        live.setCell(cell, value);
        return true;
    }
    const readers = refsSorted(held.readers);
    live.setCell(cell, value);
    const tables = engine.tables;
    // An exact read is run again only where the write changes what it gives (`runsToSame`).
    const exact = (!metered || deferral) && !engine.runDeferred && engine.bodies === irBodies && engine.evaluation.remaining === Infinity;
    let deferred;
    for (const reader of readers) {
        if (exact && tables.markOf(reader) === Mark.clean && runsToSame(engine, reader, cell, old, value)) {
            (deferred ??= []).push(reader);
        }
        else {
            tables.mark(live, reader, Mark.run);
        }
    }
    if (deferred !== undefined) {
        tables.defer(deferred);
        engine.owedRuns = true;
    }
    return true;
}
/** The slots of the exact read {@link runsToSame} runs, bound from the cells of its record. */
const exactFrame = [];
/**
 * Whether the computation `reader`, which read `cell`, gives what it holds now that the cell went
 * from `old` to `now`: it is the exact read of an `if` or of a leaf (`static-reads.ts`), every slot
 * it reads is a cell of its record, and run over those cells with the old value and with the new
 * it answers the same boolean, or the same text, boolean or number, which is what its block holds.
 *
 * <para>Such a computation is not marked. Marked, it would be visited by the next flush, run
 * again, charged one run at its site, and found to give what it held, with nothing written. So the
 * write notes it as owed that run (`Journaled.defer`) and the flush charges the run without making
 * it ({@link chargeDeferred}): the fuel, the meter's counts and the batch are the ones the mark
 * gives. A row whose class compares its id with the selection is the case: a selection change
 * reaches every row and changes two (the design's *As built (part C3)* of add-typescript-session).</para>
 *
 * <para>The cells of a record are in the order of the read's slots whenever the read is definite:
 * an exact read that answers binds every slot it names, and each bound slot has its cell. What
 * the block holds is compared with the answer over the old value, so a record that is not the
 * read's own defers nothing.</para>
 */
function runsToSame(engine, reader, cell, old, now) {
    const live = engine.live;
    const id = compSlot(reader);
    const slot = live.get(id);
    if (slot === undefined) {
        return false;
    }
    // A computation does not defer one of the position that is running: a level of the running slot
    // or its own part. A reader in another position of the running slot is eligible, as it was when
    // the positions were slots of their own (D10, *TypeScript's deferral*).
    const running = live.running === id ? live.runningLevel : undefined;
    const index = compIndex(reader);
    if (index >= LEVEL && slot.levels !== undefined) {
        // A level's prop computation, by its index among the level's.
        const level = live.levelOfComp(reader);
        return (level !== undefined &&
            (running === undefined || running < 0 || levelAt(slot, running) !== level) &&
            propRunsToSame(engine, level, index - LEVEL - level.comps, cell, old, now));
    }
    if (running === -1) {
        return false;
    }
    switch (slot.kind) {
        case "block":
            return compIndex(reader) === 0 && blockRunsToSame(engine, slot, cell, old, now);
        case "instance":
            return entryRunsToSame(engine, slot, compIndex(reader) - slot.plain.length, cell, old, now);
        case "component":
            return propRunsToSame(engine, slot, compIndex(reader), cell, old, now);
        default:
            return false;
    }
}
/** What an exact read over the cells of a record answers with `cell` at its old value and at its new, or `undefined` where either is not known. */
function answers(engine, read, cells, cell, old, now) {
    const live = engine.live;
    const slots = read.slots;
    const count = slots.length;
    if (count === 0 || cells.length !== count) {
        return undefined;
    }
    let written = -1;
    let bound = true;
    for (let index = 0; index < count; index += 1) {
        const ref = cells[index];
        if (ref === cell) {
            written = index;
        }
        else {
            const other = live.cell(ref);
            if (other === undefined) {
                bound = false;
                break;
            }
            exactFrame[slots[index]] = other.value;
        }
    }
    let before = INEXACT;
    let after = INEXACT;
    if (bound && written >= 0) {
        exactFrame[slots[written]] = old;
        before = read.run(exactFrame);
        if (before !== INEXACT) {
            exactFrame[slots[written]] = now;
            after = read.run(exactFrame);
        }
    }
    for (let index = 0; index < count; index += 1) {
        exactFrame[slots[index]] = undefined;
    }
    return before === INEXACT || after === INEXACT ? undefined : [before, after];
}
/** Whether an exact read answers the one text, boolean or number `held` holds both before and after. */
function sameAnswer(found, held) {
    const [before, after] = found;
    switch (typeof before) {
        case "string":
        case "boolean":
            return before === after && held === before;
        case "number":
            // A NaN is the same as nothing, and `-0` is not `0`.
            return Object.is(before, after) && before === before && Object.is(held, before);
        default:
            return false;
    }
}
/** {@link runsToSame} for the computation of block `block`: an if block's exact condition, or a one-item leaf's exact read. */
function blockRunsToSame(engine, block, cell, old, now) {
    const content = block.content;
    let read;
    let condition;
    if (content.kind === "if") {
        condition = engine.statics.condition(block.linked, block.node);
        read = condition?.read;
    }
    else if (content.kind === "leaf" && !block.listed && content.items.length === 1 && content.items[0].placed.kind === "inline") {
        read = engine.statics.exact(block.linked, block.node);
    }
    const found = read === undefined ? undefined : answers(engine, read, block.comp.cells, cell, old, now);
    if (found === undefined) {
        return false;
    }
    if (condition !== undefined && content.kind === "if") {
        const [before, after] = found;
        return typeof before === "boolean" && before === after && (before ? condition.then : condition.otherwise) === content.taken;
    }
    return content.kind === "leaf" && sameAnswer(found, content.items[0].value);
}
/**
 * {@link runsToSame} for value entry `entry` of `instance`: an exact read that gives the one item
 * the entry holds, or an `if` with an exact condition and literal branches that takes the branch it
 * took (D5 of add-lean-live-tree).
 */
function entryRunsToSame(engine, instance, entry, cell, old, now) {
    const found = entry < 0 ? undefined : instance.entries[entry];
    const src = found === undefined ? undefined : instance.info.holes[found.hole]?.src;
    if (found === undefined || src?.kind !== "block") {
        return false;
    }
    const linked = instance.made.linked;
    const exact = engine.statics.exact(linked, src.node);
    if (exact !== undefined) {
        if (found.placed === undefined || found.listed) {
            return false;
        }
        const answer = answers(engine, exact, found.comp.cells, cell, old, now);
        return answer !== undefined && sameAnswer(answer, found.value);
    }
    const condition = engine.statics.condition(linked, src.node);
    if (condition === undefined || found.branches.length !== 1 || !literal(engine, linked, condition.then) || !literal(engine, linked, condition.otherwise)) {
        return false;
    }
    const answer = answers(engine, condition.read, found.comp.cells, cell, old, now);
    if (answer === undefined) {
        return false;
    }
    const [before, after] = answer;
    return typeof before === "boolean" && before === after && (before ? condition.then : (condition.otherwise ?? NX_IR_NONE)) === found.branches[0];
}
/** Whether a branch is a literal, or none: a value an exact read gives with no slot. */
function literal(engine, linked, node) {
    if (node === undefined) {
        return true;
    }
    const read = engine.statics.exact(linked, node);
    return read !== undefined && read.slots.length === 0;
}
/** {@link runsToSame} for computation `index` of a component's template node: a prop's hole whose node is an exact read that gives the value it holds. */
function propRunsToSame(engine, component, index, cell, old, now) {
    const made = component.made;
    const plain = component.plain[index];
    if (made === undefined || plain === undefined) {
        return false;
    }
    const holes = engine.propsOf(made.linked, made.template, made.tnode, made.node);
    const hole = holes === "whole" ? undefined : holes.holes[index];
    if (hole === undefined || hole.default || !("prop" in hole.target) || hole.node === NX_IR_NONE) {
        return false;
    }
    const exact = engine.statics.exact(made.linked, hole.node);
    const held = plain.values[0];
    if (exact === undefined || held === undefined) {
        return false;
    }
    const answer = answers(engine, exact, plain.comp.cells, cell, old, now);
    return answer !== undefined && sameAnswer(answer, held);
}
/**
 * Charges the runs the flush owes: each computation a write noted and nothing marked since is
 * charged the run a mark would have made, at the site that run is charged at.
 */
export function chargeDeferred(engine) {
    const tables = engine.tables;
    if (tables.deferredCount === 0) {
        return;
    }
    for (const at of tables.takeDeferred()) {
        const site = deferredSite(engine, at);
        if (site !== undefined) {
            engine.meter.holeRun(site);
        }
        if (metered) {
            engine.exactReads += 1;
            engine.deferredRuns += 1;
        }
    }
}
/** The site the run a computation is owed is charged at: a block's, a value entry's hole or a prop's hole. */
function deferredSite(engine, at) {
    const live = engine.live;
    const slot = live.get(compSlot(at));
    if (live.namesLevel(at)) {
        const level = live.levelOfComp(at);
        const made = level?.made;
        if (level === undefined || made === undefined) {
            return internal("A computation owed a run is gone.");
        }
        if (!metered) {
            return NO_SITE;
        }
        const holes = engine.propsOf(made.linked, made.template, made.tnode, made.node);
        if (holes === "whole") {
            return internal("A computation owed a run is gone.");
        }
        return holeSite(made.module, made.template, holes.first + compIndex(at) - LEVEL - level.comps);
    }
    switch (slot?.kind) {
        case "block":
            return slot.content.kind === "if" ? slot.site : leafSite(engine, slot);
        case "instance": {
            const entry = slot.entries[compIndex(at) - slot.plain.length];
            const src = entry === undefined ? undefined : slot.info.holes[entry.hole]?.src;
            if (src?.kind !== "block") {
                break;
            }
            return metered ? holeSite(slot.made.module, slot.made.template, src.hole) : NO_SITE;
        }
        case "component": {
            const made = slot.made;
            const holes = made === undefined ? "whole" : engine.propsOf(made.linked, made.template, made.tnode, made.node);
            if (made === undefined || holes === "whole") {
                break;
            }
            return metered ? holeSite(made.module, made.template, holes.first + compIndex(at)) : NO_SITE;
        }
        default:
            break;
    }
    return internal("A computation owed a run is gone.");
}
/** Marks what reads the `$env` entries `source`, a slot or a level, supplies, which changed from `old` to `now`. */
export function markEntries(engine, source, old, now, around) {
    const keys = new Set();
    const known = engine.entryKeys(old, keys) && engine.entryKeys(now, keys);
    engine.tables.markWatchers(engine.live, source, true, known ? keys : undefined, around);
}
function hasWork(engine, id) {
    return engine.tables.isMarked(id) || engine.tables.isBelow(id);
}
/** Runs every marked computation of the tree, from the root. */
export function update(engine) {
    const tables = engine.tables;
    // A realized item's content fails by itself, with the fuel spent when it is reached, and a
    // flush that failed is run again as its marks alone give it: every run owed is made, and a
    // write of the flush itself defers none.
    const all = engine.runDeferred || engine.live.firstItem() !== undefined;
    if (all && tables.deferredCount > 0) {
        tables.markDeferred(engine.live);
    }
    const was = engine.runDeferred;
    engine.runDeferred = all;
    try {
        visit(engine, ROOT);
        chargeDeferred(engine);
    }
    finally {
        engine.runDeferred = was;
    }
    if (hasWork(engine, ROOT)) {
        return internal("A flush left a computation marked.");
    }
}
export function visit(engine, id) {
    const tables = engine.tables;
    if (engine.live.realized(id) !== undefined) {
        visitItem(engine, id);
        return;
    }
    if (!hasWork(engine, id) || !engine.live.holds(id)) {
        return;
    }
    // A template instance's value entries run in hole order among its holes' blocks.
    const found = engine.live.instance(id);
    const entries = found !== undefined && found.entries.length > 0;
    const marked = tables.clearMarked(id);
    if (marked) {
        engine.live.running = id;
        try {
            rerun(engine, id);
        }
        finally {
            engine.live.running = undefined;
            engine.live.runningLevel = -1;
        }
        if (!entries && tables.holdsMark(engine.live, id)) {
            return internal("A flush left a computation of a slot it ran marked.");
        }
    }
    if (entries) {
        const info = found.info;
        for (const hole of info.order) {
            const instance = engine.live.instance(id);
            const child = instance?.holes[hole];
            if (instance === undefined || child === undefined) {
                continue;
            }
            if (child !== ENTRY) {
                visit(engine, child);
                continue;
            }
            if (!marked || !tables.ownMayHoldMark(id)) {
                continue;
            }
            const entry = entryOf(instance, hole);
            if (entry === undefined) {
                return internal("A template instance has no such value entry.");
            }
            engine.live.running = id;
            try {
                if (takeMark(engine, compRef(id, instance.plain.length + entry))) {
                    rerunEntry(engine, id, info, entry);
                }
            }
            finally {
                engine.live.running = undefined;
            }
        }
        if (tables.holdsMark(engine.live, id)) {
            return internal("A flush left a computation of a slot it ran marked.");
        }
    }
    if (marked) {
        tables.ownRan(id);
    }
    const under = children(engine, id);
    if (!entries) {
        for (const child of under) {
            visit(engine, child);
        }
    }
    // The realized items of an instance's elements, after the instance's own content.
    visitItems(engine, id);
    if (under.some((child) => hasWork(engine, child)) || tables.isMarked(id)) {
        return internal("A flush marked a computation it had already passed.");
    }
    tables.clearBelow(id);
}
/** The slots a placed item made, outermost first. */
export function placedSlots(placed, out) {
    switch (placed.kind) {
        case "inline":
            return;
        case "instance":
        case "component":
            out.push(placed.id);
            return;
        case "list":
            placed.items.forEach((item) => placedSlots(item, out));
            return;
        case "data":
            placed.fields.forEach(([, held]) => placedSlots(held, out));
            placed.named.forEach(([, held]) => placedSlots(held, out));
    }
}
/** The slots under `id`, in the order a flush visits them. */
export function children(engine, id) {
    const slot = engine.live.get(id);
    if (slot === undefined) {
        return [];
    }
    const one = (child) => (child === undefined ? [] : [child]);
    switch (slot.kind) {
        case "reserved":
            return [];
        case "root":
            return one(slot.child);
        case "component":
        case "row":
        case "realized":
            return one(slot.body);
        case "instance": {
            const out = [];
            for (const hole of slot.info.order) {
                const block = slot.holes[hole];
                if (block !== undefined && block !== ENTRY) {
                    out.push(block);
                }
            }
            return out;
        }
        case "block": {
            const content = slot.content;
            switch (content.kind) {
                case "leaf": {
                    const out = [];
                    for (const item of content.items) {
                        placedSlots(item.placed, out);
                    }
                    return out;
                }
                case "if":
                case "provide":
                    return one(content.body);
                case "for":
                    return content.rows.slice();
                case "seq":
                    return content.elements.slice();
            }
        }
    }
}
/**
 * Takes the mark of a computation, and returns whether it must run: one marked to run does, and
 * one marked to be checked does unless its record still holds in the environment of its place.
 */
export function takeMark(engine, at) {
    const mark = engine.tables.clearMark(at);
    const comp = engine.live.compOf(at);
    if (mark !== Mark.check) {
        return mark === Mark.run && comp !== undefined;
    }
    if (comp === undefined || comp.inputs.length === 0) {
        return false;
    }
    const holds = engine.recordHolds(at, comp);
    // A record that holds takes the revision it was checked at, which the next check compares its
    // inputs with: a write of the record, and so of its page.
    if (holds) {
        engine.live.verify(at, engine.live.kept.revision);
    }
    return !holds;
}
/**
 * Runs the marked computations of one slot: each level's, outermost first, in the order of the
 * placement slots they replace, then the own part's (D10, *Flushing*).
 */
function rerun(engine, id) {
    const live = engine.live;
    const levels = live.levelCount(id);
    for (let index = 0; index < levels; index += 1) {
        const at = atLevel(id, index);
        live.runningLevel = index;
        const held = live.heldCompAt(at);
        if (held !== undefined && takeMark(engine, held)) {
            rerunHeld(engine, at);
        }
        rerunComponent(engine, at, live.level(at)?.plain.length ?? 0);
    }
    live.runningLevel = -1;
    // An own part none of whose computations is marked has nothing to run: a level's write that
    // deferred every reader below it leaves it so (D10, *TypeScript's deferral*).
    if (!engine.tables.ownMayHoldMark(id)) {
        return;
    }
    // A construction held directly runs first, as the leaf it stands for did.
    const own = atOwn(id);
    const held = live.heldCompAt(own);
    if (held !== undefined && takeMark(engine, held)) {
        rerunHeld(engine, own);
    }
    const slot = live.get(id);
    switch (slot?.kind) {
        case "block":
            rerunBlock(engine, id);
            return;
        case "instance": {
            const count = slot.plain.length;
            for (let index = 0; index < count; index += 1) {
                if (takeMark(engine, compRef(id, index))) {
                    rerunPlain(engine, id, slot.info, index);
                }
            }
            return;
        }
        case "component":
            rerunComponent(engine, own, slot.plain.length);
            return;
        default:
            return;
    }
}
/** Runs the marked prop computations of `id`, a component instance or a level, of which it holds `count`. */
function rerunComponent(engine, id, count) {
    if (count === 0) {
        return;
    }
    const holes = propsAt(engine, id);
    if (holes === "whole") {
        if (takeMark(engine, compRef(atId(id), engine.live.compBase(id)))) {
            setProps(engine, id, runProps(engine, id));
        }
        return;
    }
    rerunProps(engine, id, holes, count);
}
function defaultOf(holes, prop) {
    const parts = holes.props[prop].parts;
    const only = parts.length === 1 ? parts[0] : undefined;
    return only !== undefined && "hole" in only && holes.holes[only.hole]?.default === true ? only.hole : undefined;
}
function rerunProps(engine, id, holes, count) {
    const base = engine.live.compBase(id);
    const slot = atId(id);
    const changed = holes.props.map(() => false);
    let emits = false;
    for (let index = 0; index < count; index += 1) {
        const hole = holes.holes[index];
        if (hole?.default === true || !takeMark(engine, compRef(slot, base + index))) {
            continue;
        }
        runProp(engine, id, holes, index);
        if (hole === undefined) {
            holes.props.forEach((parts, prop) => {
                changed[prop] ||= parts.parts.some((part) => "fixed" in part);
            });
        }
        else if ("prop" in hole.target) {
            changed[hole.target.prop] = true;
        }
        else {
            emits = true;
        }
    }
    holes.props.forEach((_, prop) => {
        let now = changed[prop];
        const fallback = defaultOf(holes, prop);
        if (fallback !== undefined && takeMark(engine, compRef(slot, base + fallback))) {
            runProp(engine, id, holes, fallback);
            now = true;
        }
        if (now) {
            const value = propValue(engine, id, holes, prop);
            write(engine, engine.live.propCellRef(id, prop), value);
        }
    });
    if (emits) {
        setEmits(engine, id, holes);
    }
}
function rerunPlain(engine, id, info, index) {
    const live = engine.live;
    const values = runPlain(engine, id, info, index);
    const slot = live.writableInstance(id);
    const old = slot.plain[index].values;
    slot.plain[index] = { comp: slot.plain[index].comp, values };
    info.holes.forEach((shape, hole) => {
        const src = shape.src;
        if (src.kind !== "plain" || src.plain !== index) {
            return;
        }
        const now = values[src.at];
        const was = old[src.at];
        if (now === undefined ? was === undefined : was !== undefined && sameData(was, now)) {
            return;
        }
        const block = live.instance(id)?.holes[hole];
        const found = live.block(block);
        if (block === undefined || found === undefined) {
            return;
        }
        const [items, listed] = now === undefined ? [[], true] : itemsOf(engine, found, found.ctx, now, false);
        const changed = reconcile(engine, block, found.ctx, items, listed);
        if (!changed && (now === undefined) !== (was === undefined)) {
            changedAt(engine, block, []);
        }
    });
}
function rerunBlock(engine, id) {
    const live = engine.live;
    const block = live.block(id);
    if (block === undefined) {
        return;
    }
    const content = block.content;
    switch (content.kind) {
        case "seq":
            return;
        case "leaf": {
            if (!takeMark(engine, compRef(id, 0))) {
                return;
            }
            const value = runLeaf(engine, id);
            const [values, listed] = itemsOf(engine, live.block(id), block.ctx, value, true);
            reconcile(engine, id, block.ctx, values, listed);
            return;
        }
        case "if": {
            if (!takeMark(engine, compRef(id, 0))) {
                return;
            }
            const next = runIf(engine, id);
            if (next === content.taken) {
                return;
            }
            const removed = live.lenOf(content.body);
            buildBranch(engine, id, next);
            const insert = [];
            blockRefs(engine, id, insert);
            adjust(engine, id, insert.length - removed);
            if (removed > 0 || insert.length > 0) {
                changedAt(engine, id, [{ k: "splice", at: 0, remove: removed, insert }]);
            }
            if (content.body !== undefined) {
                dropSlot(engine, content.body, true);
            }
            return;
        }
        case "for":
            if (takeMark(engine, compRef(id, 0))) {
                rerunFor(engine, id);
            }
            return;
        case "provide": {
            const count = content.comps.length;
            for (let index = 0; index < count; index += 1) {
                if (!takeMark(engine, compRef(id, index + 1))) {
                    continue;
                }
                const entry = runOverride(engine, id, index);
                const now = live.block(id).content;
                const held = now.kind === "provide" ? now.entries[index]?.[0] : undefined;
                if (held !== undefined && sameData(held, entry)) {
                    continue;
                }
                setEntry(engine, id, index, [entry]);
                markEntries(engine, atOwn(id), held === undefined ? [] : [held], [entry], true);
            }
        }
    }
}
function rerunFor(engine, id) {
    const live = engine.live;
    const looped = runFor(engine, id);
    const content = live.block(id).content;
    if (content.kind !== "for") {
        return internal("A for block holds no rows.");
    }
    const old = content.rows;
    if (sameRows(engine, old, looped)) {
        // The rows are the ones held, in their order: each takes its item, and nothing moves.
        for (let position = 0; position < old.length; position += 1) {
            const row = old[position];
            // Its index is the one it has.
            write(engine, cellRef(CellKind.item, row, 0), looped.item(position));
        }
        if (live.block(id).listed !== looped.listed) {
            live.writableBlock(id).listed = looped.listed;
        }
        return;
    }
    if ((!metered || appendShortcut) && appended(engine, old, looped)) {
        appendRows(engine, id, old, looped);
        return;
    }
    let matched;
    if (looped.keys !== undefined) {
        // A plain key is looked up as it is, and any other by its signature (`plainKey`).
        const byPlain = new Map();
        const byKey = new Map();
        old.forEach((row, position) => {
            const key = live.row(row)?.key;
            if (key === undefined) {
                return;
            }
            if (plainKey(key)) {
                byPlain.set(key, position);
            }
            else {
                byKey.set(signature(engine, key), position);
            }
        });
        matched = looped.keys.map((key) => (plainKey(key) ? byPlain.get(key) : byKey.get(signature(engine, key))));
    }
    const fromOf = (position) => (matched !== undefined ? matched[position] : position < old.length ? position : undefined);
    const rows = [];
    const isNew = [];
    const stays = old.map(() => false);
    for (let position = 0; position < looped.count; position += 1) {
        const item = looped.item(position);
        const key = looped.keys?.[position];
        const from = fromOf(position);
        if (from !== undefined) {
            const row = old[from];
            stays[from] = true;
            write(engine, cellRef(CellKind.item, row, 0), item);
            write(engine, cellRef(CellKind.index, row, 0), position);
            if (!sameKey(live.row(row)?.key, key)) {
                live.writableRow(row).key = key;
            }
            rows.push(row);
            isNew.push(false);
        }
        else {
            rows.push(buildRow(engine, id, position, item, key));
            isNew.push(true);
        }
    }
    const lens = new Map();
    for (const row of old) {
        lens.set(row, rowLen(engine, row));
    }
    for (const row of rows) {
        lens.set(row, rowLen(engine, row));
    }
    const plan = planRows(engine, old, rows, isNew, stays, (row) => lens.get(row) ?? 0);
    const block = live.writableBlock(id);
    block.content = { kind: "for", rows };
    block.listed = looped.listed;
    block.len = plan.len;
    adjust(engine, id, plan.len - plan.before);
    if (plan.changes.length > 0) {
        changedAt(engine, id, plan.changes);
    }
    for (const row of plan.dropped) {
        dropSlot(engine, row, true);
    }
}
/**
 * What a rerun of a loop changes, planned from the rows it held (`old`), the rows it gives in their
 * order (`rows`), which of those are new, which of the old stay, and each row's length: the splices
 * of the rows that leave, the moves of the rows that stay, the splices of the new rows, the rows
 * that leave, the kept rows in their new order, and the block's length before and after. It writes
 * nothing and builds nothing, so the metered build can hold a shortcut of {@link rerunFor} to it.
 */
function planRows(engine, old, rows, isNew, stays, lenOf) {
    const live = engine.live;
    // The rows that are gone leave first, each maximal run of them as one splice.
    const changes = [];
    const current = [];
    const dropped = [];
    let at = 0;
    let run = 0;
    let removedAny = false;
    old.forEach((row, position) => {
        if (stays[position] === true) {
            if (removedAny && run > 0) {
                changes.push({ k: "splice", at, remove: run, insert: [] });
            }
            removedAny = false;
            run = 0;
            at += lenOf(row);
            current.push(row);
        }
        else {
            removedAny = true;
            run += lenOf(row);
            dropped.push(row);
        }
    });
    if (removedAny && run > 0) {
        changes.push({ k: "splice", at, remove: run, insert: [] });
    }
    // The rows that stay are moved into their new order: those of a longest run already in order
    // stay where they are.
    const kept = rows.filter((_, index) => isNew[index] !== true);
    const oldRank = new Map();
    current.forEach((row, rank) => oldRank.set(row, rank));
    const staying = increasing(kept.map((row) => oldRank.get(row) ?? 0));
    kept.forEach((row, place) => {
        if (staying[place] !== false) {
            return;
        }
        const now = current.indexOf(row);
        if (now < 0) {
            return;
        }
        current.splice(now, 1);
        let target = 0;
        if (place > 0) {
            const found = current.indexOf(kept[place - 1]);
            target = found < 0 ? 0 : found + 1;
        }
        let from = 0;
        for (let index = 0; index < now && index < current.length; index += 1) {
            from += lenOf(current[index]);
        }
        let to = 0;
        for (let index = 0; index < target && index < current.length; index += 1) {
            to += lenOf(current[index]);
        }
        const count = lenOf(row);
        current.splice(Math.min(target, current.length), 0, row);
        for (let item = 0; item < count; item += 1) {
            if (to > from) {
                changes.push({ k: "move", from, to: to + count - 1 });
            }
            else if (to < from) {
                changes.push({ k: "move", from: from + item, to: to + item });
            }
        }
    });
    // The new rows arrive last, each run of them as one splice.
    at = 0;
    let insert = [];
    let start = 0;
    rows.forEach((row, index) => {
        if (isNew[index] === true) {
            if (insert.length === 0) {
                start = at;
            }
            const body = live.row(row)?.body;
            if (body !== undefined) {
                blockRefs(engine, body, insert);
            }
        }
        else if (insert.length > 0) {
            changes.push({ k: "splice", at: start, remove: 0, insert });
            insert = [];
        }
        at += lenOf(row);
    });
    if (insert.length > 0) {
        changes.push({ k: "splice", at: start, remove: 0, insert });
    }
    let before = 0;
    for (const row of old) {
        before += lenOf(row);
    }
    return { changes, dropped, current, before, len: at };
}
/**
 * Whether a keyed loop that ran again gives the rows the block holds, each where it is, followed by
 * new rows: more items than rows, and its first keys the keys the rows hold, compared as
 * {@link sameKey} compares them. A build from no rows is one too. {@link appendRows} writes it.
 */
function appended(engine, old, looped) {
    const keys = looped.keys;
    if (keys === undefined || looped.count <= old.length) {
        return false;
    }
    const live = engine.live;
    for (let position = 0; position < old.length; position += 1) {
        const key = keys[position];
        if (key === undefined || !sameKey(live.row(old[position])?.key, key)) {
            return false;
        }
    }
    return true;
}
/**
 * Writes a rerun of a loop that kept its rows in their order and gained rows at its end
 * ({@link appended}), in the order and with the changes of the general path of {@link rerunFor}
 * (design D2 of `speed-up-lean-rows`). It rests on three facts. The loop's keys are distinct:
 * `runFor` refuses a repeated key (`matchKeys`) before a path is chosen, so no new key is an old
 * row's. A row's index cell holds its position: a row is built with it, the general path writes
 * it, and {@link sameRows} and this leave it. A block's `len` is the sum of its rows' lengths:
 * `adjust` keeps it. So each old row takes its item, nothing leaves or moves, and the new rows are
 * one splice at the block's old length, or none when they hold no items. The metered build holds
 * the result to {@link planRows} under `shortcutCheck`.
 */
function appendRows(engine, id, old, looped) {
    const live = engine.live;
    for (let position = 0; position < old.length; position += 1) {
        // Its index is its position, and its key the one it holds.
        write(engine, cellRef(CellKind.item, old[position], 0), looped.item(position));
    }
    const keys = looped.keys;
    const rows = old.slice();
    for (let position = old.length; position < looped.count; position += 1) {
        rows.push(buildRow(engine, id, position, looped.item(position), keys[position]));
    }
    const insert = [];
    for (let position = old.length; position < rows.length; position += 1) {
        const body = live.row(rows[position])?.body;
        if (body !== undefined) {
            blockRefs(engine, body, insert);
        }
    }
    const before = live.block(id).len;
    const changes = insert.length > 0 ? [{ k: "splice", at: metered ? before + appendFault : before, remove: 0, insert }] : [];
    if (metered && (shortcutCheck.on || shortcutCheck.appendPlans)) {
        checkAppended(engine, old, rows, before, changes);
    }
    const block = live.writableBlock(id);
    // The old list is never written: a tree of an older generation and the journal share it.
    block.content = { kind: "for", rows };
    block.listed = looped.listed;
    block.len = before + insert.length;
    adjust(engine, id, insert.length);
    if (changes.length > 0) {
        changedAt(engine, id, changes);
    }
}
/**
 * In the metered build under `shortcutCheck` (`on` or `appendPlans`), fails unless
 * {@link appendRows}'s changes, rows and length are what {@link planRows} gives for the same rows,
 * each old row's index cell holds its position, and the block's old length is the sum of its old
 * rows' lengths; and counts the rerun, onto held rows or onto none. A failure is
 * {@link shortcutFailed}'s, which no recovery of the session takes for the program's.
 */
const checkAppended = metered ? function checkAppended(engine, old, rows, before, changes) {
    const live = engine.live;
    let sum = 0;
    old.forEach((row, position) => {
        const index = live.cell(cellRef(CellKind.index, row, 0))?.value;
        if (index !== position) {
            shortcutFailed(`An appended rerun's row ${position} holds index ${String(index)}.`);
        }
        sum += rowLen(engine, row);
    });
    if (sum !== before) {
        shortcutFailed(`An appended rerun's block holds length ${before}, and its rows ${sum}.`);
    }
    const isNew = rows.map((_, position) => position >= old.length);
    const plan = planRows(engine, old, rows, isNew, old.map(() => true), (row) => rowLen(engine, row));
    const shortcut = { changes, dropped: [], current: old, before, len: before + changes.reduce((total, change) => total + (change.k === "splice" ? change.insert.length : 0), 0) };
    const differs = differenceOf(shortcut, plan, "plan") ?? differenceOf(rows, [...plan.current, ...rows.slice(old.length)], "rows");
    if (differs !== undefined) {
        shortcutFailed(`An appended rerun is not the general path's: ${differs} differs.`);
    }
    shortcutCheck.appended += old.length > 0 ? 1 : 0;
    shortcutCheck.appendedOntoNone += old.length === 0 ? 1 : 0;
    shortcutCheck.appendedEmpty += changes.length === 0 ? 1 : 0;
} : undefined;
/** Whether a row holds `key` already, told without a walk: one text, boolean or number, or no key at all. */
function sameKey(held, key) {
    return held === key && (typeof key !== "object" || key === null) && (typeof key !== "number" || key !== 0 || Object.is(held, key));
}
/**
 * Whether a loop that ran again gives the rows the block holds, each where it is: as many items,
 * and with keys the key each row holds, compared as {@link sameKey} compares them. A loop over a
 * list of which some items changed and none moved is the common case, and it needs no table of
 * keys and no plan of moves.
 */
function sameRows(engine, old, looped) {
    if (looped.count !== old.length) {
        return false;
    }
    const keys = looped.keys;
    const live = engine.live;
    for (let position = 0; position < old.length; position += 1) {
        const held = live.row(old[position])?.key;
        // A loop with no keys holds rows with none.
        if (keys === undefined ? held !== undefined : keys[position] === undefined || !sameKey(held, keys[position])) {
            return false;
        }
    }
    return true;
}
/** Which of `ranks` are in a longest strictly increasing run of them. */
function increasing(ranks) {
    const tails = [];
    const before = [];
    ranks.forEach((rank, index) => {
        let low = 0;
        let high = tails.length;
        while (low < high) {
            const middle = (low + high) >> 1;
            if (ranks[tails[middle]] < rank) {
                low = middle + 1;
            }
            else {
                high = middle;
            }
        }
        before.push(low > 0 ? tails[low - 1] : undefined);
        tails[low] = index;
    });
    const stays = ranks.map(() => false);
    let next = tails.length > 0 ? tails[tails.length - 1] : undefined;
    while (next !== undefined) {
        stays[next] = true;
        next = before[next];
    }
    return stays;
}
/**
 * The instance or component instance an item placed that the fragment `now` would place again. The
 * item's slot is compared at its outer position: level 0's fragment when it holds levels.
 */
function keptInstance(engine, old, now, ns) {
    const placed = old.placed;
    if ((placed.kind !== "instance" && placed.kind !== "component") || !(now instanceof NxFragment)) {
        return undefined;
    }
    const at = engine.live.outer(placed.id);
    return keptMade(engine, at, now, ns) ? at : undefined;
}
/**
 * Whether `now` is a fragment of the template instance, component instance or level `id` was
 * placed from: the same template of the same module, made in the same scope.
 */
export function keptMade(engine, id, now, ns) {
    const made = engine.live.madeAt(id);
    if (made === undefined) {
        return false;
    }
    let captured = 0;
    now.frame.forEach((value) => {
        if (value !== undefined) {
            captured += 1;
        }
    });
    const same = made.linked === now.linked
        && made.template === now.template
        && made.tnode === now.tnode
        && sameScope(creatorAt(engine.live, id, made), now.scope)
        && made.through === now.through
        && made.ns === (now.ns ?? ns)
        && made.captures.length === captured
        && made.captures.every(([slot]) => now.frame[slot] !== undefined);
    return same;
}
/** Gives an instance or a level that is kept what the fragment that would place it again captured and was stamped with. */
export function carry(engine, id, fragment) {
    const live = engine.live;
    const first = live.madeAt(id);
    if (first === undefined) {
        return;
    }
    first.captures.map(([slot]) => slot).forEach((slot, index) => {
        const value = fragment.frame[slot];
        if (value !== undefined) {
            write(engine, live.captureRef(id, index), value);
        }
    });
    const made = live.madeAt(id);
    const sameStamps = sameData(made.stamps, fragment.stamps) && sameData(made.environment, fragment.environment);
    const sameAround = sameData(made.around, fragment.around);
    if (sameStamps && sameAround) {
        return;
    }
    // The new `Made` is built from the writable part's: the barrier copied its capture cells, which
    // the `Made` read above may still share with the tree this one was forked from (review RF82).
    if (isLevel(id)) {
        const level = live.writableLevel(id);
        level.made = { ...level.made, around: fragment.around, environment: fragment.environment, stamps: fragment.stamps };
    }
    else {
        const slot = live.get(atId(id));
        if (slot?.kind === "instance") {
            const instance = live.writableInstance(atId(id));
            instance.made = { ...instance.made, around: fragment.around, environment: fragment.environment, stamps: fragment.stamps };
        }
        else if (slot?.kind === "component") {
            const component = live.writableComponent(atId(id));
            component.made = { ...component.made, around: fragment.around, environment: fragment.environment, stamps: fragment.stamps };
        }
    }
    if (!sameStamps) {
        if (made.isData) {
            engine.tables.markWatchers(live, id, true, undefined, false);
        }
        else {
            markEntries(engine, id, made.stamps, fragment.stamps, false);
        }
    }
    if (!sameAround) {
        engine.tables.markWatchers(live, id, false, undefined, true);
        if (!isLevel(id)) {
            carryAround(engine, atId(id), fragment.around);
        }
    }
}
/** Gives the component instances the component holes of an instance placed the overrides now around it. */
function carryAround(engine, id, around) {
    const live = engine.live;
    const instance = live.instance(id);
    if (instance === undefined) {
        return;
    }
    const uses = [];
    instance.info.holes.forEach((hole, at) => {
        const block = instance.holes[at];
        const content = live.block(block)?.content;
        if (hole.src.kind !== "component" || block === undefined || content?.kind !== "leaf") {
            return;
        }
        content.items.forEach((item, index) => {
            if (item.value instanceof NxFragment && item.placed.kind === "component") {
                uses.push([block, index, item.placed.id, item.value]);
            }
        });
    });
    for (const [block, index, component, fragment] of uses) {
        const now = new NxFragment(fragment.linked, fragment.declaration, fragment.depth, fragment.node, fragment.template, fragment.tnode, fragment.typeName, fragment.isData, fragment.frame, around, fragment.environment, fragment.stamps, fragment.ns, fragment.deferred, fragment.scope, fragment.through);
        carry(engine, live.outer(component), now);
        const written = live.writableBlock(block);
        if (written.content.kind === "leaf") {
            const items = written.content.items.slice();
            items[index] = { value: now.value, placed: items[index].placed };
            written.content = { kind: "leaf", items };
        }
    }
}
/**
 * Makes the items of a leaf the items `values` gives, keeping what is the same: an item whose
 * value is unchanged, and an instance the fragment in its place would make again. Returns whether
 * the items of the stream changed.
 */
export function reconcile(engine, id, ctx, given, listed) {
    const live = engine.live;
    const block = live.writableBlock(id);
    if (block.content.kind !== "leaf") {
        return internal("A leaf holds no items.");
    }
    const wasListed = block.listed;
    const oldLen = block.len;
    let old = block.content.items.slice();
    let values = given.slice();
    block.content = { kind: "leaf", items: [] };
    // The items a value hole keeps at its end are set aside, so a list that grows or shrinks before
    // them changes by one splice.
    const tail = [];
    if (sinkOf(engine, id).k === "value") {
        while (old.length > 0 && values.length > 0) {
            const was = old[old.length - 1];
            if (was.placed.kind !== "inline" || !sameData(was.value, values[values.length - 1])) {
                break;
            }
            tail.push(old.pop());
            values.pop();
        }
        tail.reverse();
    }
    const items = [];
    const changes = [];
    const dropped = [];
    let offset = 0;
    const shared = Math.min(old.length, values.length);
    for (let index = 0; index < shared; index += 1) {
        const was = old[index];
        const value = values[index];
        const kept = keptInstance(engine, was, value, ctx.ns);
        if (kept !== undefined) {
            carry(engine, kept, value);
            offset += placedLen(engine, was.placed);
            items.push({ value, placed: was.placed });
            continue;
        }
        if (sameData(was.value, value)) {
            offset += placedLen(engine, was.placed);
            items.push(was);
            continue;
        }
        engine.countItems(1);
        const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
        const removed = placedLen(engine, was.placed);
        const added = placedLen(engine, placed);
        // The items the placement is in the stream, flattened: a component whose body is a listed
        // block of one item is that one item here, not a list of it (review RF68).
        const insert = [];
        refsInto(engine, placed, insert);
        if (removed === 1 && insert.length === 1) {
            changes.push({ k: "set", at: offset, value: insert[0] });
        }
        else {
            changes.push({ k: "splice", at: offset, remove: removed, insert });
        }
        offset += added;
        dropped.push(was.placed);
        items.push({ value, placed });
    }
    old = old.slice(shared);
    values = values.slice(shared);
    let removed = 0;
    for (const was of old) {
        removed += placedLen(engine, was.placed);
        dropped.push(was.placed);
    }
    const insert = [];
    for (const value of values) {
        engine.countItems(1);
        const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
        refsInto(engine, placed, insert);
        items.push({ value, placed });
    }
    const at = offset;
    offset += insert.length;
    if (removed > 0 || insert.length > 0) {
        changes.push({ k: "splice", at, remove: removed, insert });
    }
    offset += tail.length;
    items.push(...tail);
    const written = live.writableBlock(id);
    written.content = { kind: "leaf", items };
    written.len = offset;
    written.listed = listed;
    adjust(engine, id, offset - oldLen);
    const changed = changes.length > 0;
    if (changed || wasListed !== listed) {
        changedAt(engine, id, changes);
    }
    live.liveItems = Math.max(0, live.liveItems - dropped.length);
    for (const placed of dropped) {
        dropPlaced(engine, placed, true);
    }
    return changed;
}
/** Adds `delta` to the length of every block above `id` up to the hole or the root its items go to. */
function adjust(engine, id, delta) {
    if (delta === 0) {
        return;
    }
    const live = engine.live;
    let at = live.get(id)?.parent;
    while (at !== undefined) {
        const slot = live.get(at);
        if (slot === undefined || slot.kind === "instance" || slot.kind === "root" || slot.kind === "realized") {
            break;
        }
        if (slot.kind === "block") {
            const block = live.writableBlock(at);
            block.len = Math.max(0, block.len + delta);
        }
        at = slot.parent;
    }
}
/** Where the items of block `id` go, and at what offset. */
function sinkOf(engine, id) {
    const live = engine.live;
    let offset = 0;
    let at = id;
    for (;;) {
        const parent = live.get(at)?.parent;
        if (parent === undefined) {
            return { k: "root" };
        }
        const slot = live.get(parent);
        if (slot === undefined) {
            return internal("A slot's parent is gone.");
        }
        switch (slot.kind) {
            case "root":
                return { k: "root" };
            case "realized":
                return { k: "item", item: parent };
            case "component":
            case "reserved":
                break;
            case "row": {
                const above = slot.parent;
                if (above === undefined) {
                    return internal("A row has no for block.");
                }
                const content = live.block(above)?.content;
                if (content?.kind === "for") {
                    for (const row of content.rows) {
                        if (row === parent) {
                            break;
                        }
                        offset += rowLen(engine, row);
                    }
                }
                at = above;
                continue;
            }
            case "block": {
                const content = slot.content;
                if (content.kind === "seq") {
                    for (const element of content.elements) {
                        if (element === at) {
                            break;
                        }
                        offset += live.lenOf(element);
                    }
                }
                else if (content.kind === "leaf") {
                    let found = false;
                    for (const item of content.items) {
                        const placed = item.placed;
                        if ((placed.kind === "instance" || placed.kind === "component") && placed.id === at) {
                            found = true;
                            break;
                        }
                        const inside = [];
                        placedSlots(placed, inside);
                        if (inside.includes(at)) {
                            return internal("The content of a component held by data changed.");
                        }
                        offset += placedLen(engine, placed);
                    }
                    if (!found) {
                        return internal("A leaf does not hold the item placed under it.");
                    }
                }
                break;
            }
            case "instance": {
                const info = slot.info;
                const hole = slot.holes.indexOf(at);
                if (hole < 0) {
                    return internal("A template instance does not hold its hole's block.");
                }
                const shape = info.holes[hole];
                const found = info.template.holes[hole];
                if (shape === undefined || found === undefined) {
                    return internal("A stream template has no such hole.");
                }
                const list = shape.list;
                if (list === undefined) {
                    return { k: "value", instance: parent, hole, offset };
                }
                for (let index = 0; index < list.at; index += 1) {
                    const entry = list.entries[index];
                    offset += entry === undefined ? 1 : live.holeLen(slot, entry);
                }
                const node = info.offsets[found.tnode];
                if (node === undefined) {
                    return internal("A hole's node has no id.");
                }
                return { k: "list", node: slot.base + node, field: found.field, offset };
            }
        }
        at = parent;
    }
}
/** Writes the ops that make the stream hold what block `id` holds now, given how its items changed. */
function changedAt(engine, id, changes) {
    const live = engine.live;
    const sink = sinkOf(engine, id);
    switch (sink.k) {
        case "root":
            if (live.root.child !== undefined) {
                engine.emit({ op: "root", value: rootValue(engine) });
            }
            return;
        case "item":
            // An item's content is written whole, once, after the flush has visited it.
            if (live.realized(sink.item) !== undefined) {
                live.writableRealized(sink.item).dirty = true;
            }
            return;
        case "value": {
            const instance = live.instance(sink.instance);
            if (instance === undefined) {
                return;
            }
            const info = instance.info;
            const shape = info.template.holes[sink.hole];
            if (shape === undefined) {
                return;
            }
            const offset = info.offsets[shape.tnode];
            if (offset === undefined) {
                return internal("A hole's node has no id.");
            }
            const node = instance.base + offset;
            engine.touch(node, shape.field);
            const len = live.block(instance.holes[sink.hole])?.len ?? 0;
            let was = len;
            for (const change of changes) {
                if (change.k === "splice") {
                    was = was - change.insert.length + change.remove;
                }
            }
            if (changes.length > 0 && len >= 2 && was >= 2) {
                listOps(engine, node, shape.field, sink.offset, changes);
            }
            else {
                engine.emit({ op: "set", node, field: shape.field, value: holeValue(engine, sink.instance, sink.hole) });
            }
            return;
        }
        case "list":
            engine.touch(sink.node, sink.field);
            listOps(engine, sink.node, sink.field, sink.offset, changes);
    }
}
export function listOps(engine, node, field, offset, changes) {
    for (const change of changes) {
        let op;
        switch (change.k) {
            case "set":
                op = { op: "listSet", node, field, position: offset + change.at, value: change.value };
                break;
            case "splice":
                op = { op: "listSplice", node, field, position: offset + change.at, remove: change.remove, values: change.insert };
                break;
            case "move":
                op = { op: "listMove", node, field, from: offset + change.from, to: offset + change.to };
                break;
        }
        engine.emit(op);
    }
}
// ---------------------------------------------------------------------------------------- dropping
export function forget(engine, at, comp) {
    if (comp.inputs.length > 0) {
        engine.links.push([at, comp.inputs, []]);
    }
    // A computation that is dropped takes its mark with it.
    engine.tables.clearMark(at);
    engine.live.forget(at, comp);
}
/** Gives up `run` node ids from `node`, which held `nodes` live nodes; a node detached itself is freed by an op. */
function free(engine, node, run, nodes, top) {
    if (top) {
        engine.frees.push(node);
    }
    if (run > 0) {
        engine.released.push([node, run]);
    }
    engine.live.liveNodes = Math.max(0, engine.live.liveNodes - nodes);
}
/** Lets go of an inline value a live node no longer holds: its strings are counted out and its handlers' tokens retired. */
export function release(engine, value) {
    // Most inline values are one scalar: a text is counted out, and any other holds no string and no handler.
    switch (value.tag) {
        case "string":
            engine.tables.releaseString(value.value);
            return;
        case "int":
        case "float":
        case "bool":
        case "empty":
        case "absent":
        case "node":
            return;
        default:
            eachString(value, (text) => engine.tables.releaseString(text));
            releaseHandlers(engine, value);
    }
}
function releaseHandlers(engine, value) {
    switch (value.tag) {
        case "handler":
            engine.tables.release(value.handle);
            return;
        case "list":
            value.items.forEach((item) => releaseHandlers(engine, item));
            return;
        case "record":
            value.fields.forEach(([, held]) => releaseHandlers(engine, held));
            return;
        case "open":
            value.entries.forEach(([, held]) => releaseHandlers(engine, held));
            return;
        default:
            return;
    }
}
/**
 * Drops what was placed for an item: its instances, component instances and their state, their
 * computations and records, the tokens of its handlers and its nodes. `top` is whether the item
 * is detached itself, and not held by a node that is.
 */
export function dropPlaced(engine, placed, top) {
    switch (placed.kind) {
        case "inline":
            release(engine, placed.value);
            return;
        case "data":
            free(engine, placed.node, 1, 1, top);
            for (const [, held] of placed.fields) {
                dropPlaced(engine, held, false);
            }
            for (const [name, held] of placed.named) {
                engine.tables.releaseString(name);
                dropPlaced(engine, held, false);
            }
            return;
        case "list":
            for (const item of placed.items) {
                dropPlaced(engine, item, top);
            }
            return;
        case "instance":
        case "component":
            dropSlot(engine, placed.id, top);
    }
}
/** Forgets the computation of a slot held directly, and the one live item it counts as. */
function forgetHeld(engine, at, comp) {
    forget(engine, at, comp);
    engine.live.liveItems = Math.max(0, engine.live.liveItems - 1);
}
export function dropSlot(engine, id, top) {
    const live = engine.live;
    if (!live.holds(id)) {
        return;
    }
    engine.tables.clearSlot(live, id);
    const slot = live.remove(id);
    // Its levels first, outermost first, as their placement slots were dropped.
    for (let index = 0; slot !== undefined && index < levelCount(slot); index += 1) {
        const level = levelAt(slot, index);
        const first = LEVEL + level.comps;
        if (level.held !== undefined) {
            forgetHeld(engine, compRef(id, first + level.plain.length), level.held.comp);
        }
        level.plain.forEach((plain, index) => forget(engine, compRef(id, first + index), plain.comp));
    }
    switch (slot?.kind) {
        case "row":
            live.liveItems = Math.max(0, live.liveItems - 1);
            if (slot.body !== undefined) {
                dropSlot(engine, slot.body, top);
            }
            return;
        case "component":
            if (slot.held !== undefined) {
                forgetHeld(engine, compRef(id, slot.plain.length), slot.held.comp);
            }
            slot.plain.forEach((plain, index) => forget(engine, compRef(id, index), plain.comp));
            if (slot.body !== undefined) {
                dropSlot(engine, slot.body, top);
            }
            return;
        case "instance": {
            const plains = slot.plain.length;
            if (slot.held !== undefined) {
                forgetHeld(engine, compRef(id, plains + slot.entries.length), slot.held.comp);
            }
            slot.plain.forEach((plain, index) => forget(engine, compRef(id, index), plain.comp));
            if (slot.base !== 0xffffffff) {
                live.own(slot.base, slot.info.addressable, undefined);
                free(engine, slot.base, slot.info.addressable, slot.info.template.tnodes.length, top);
            }
            slot.holes.forEach((block, hole) => {
                if (block !== ENTRY) {
                    dropSlot(engine, block, false);
                    return;
                }
                const entry = entryOf(slot, hole);
                if (entry === undefined) {
                    return;
                }
                const found = slot.entries[entry];
                forget(engine, compRef(id, plains + entry), found.comp);
                if (found.placed !== undefined) {
                    live.liveItems = Math.max(0, live.liveItems - 1);
                    release(engine, found.placed);
                }
            });
            // The items of its elements are released with it, before its nodes are freed.
            for (const [, item] of slot.realized) {
                dropSlot(engine, item, true);
            }
            return;
        }
        case "realized":
            dropRealized(engine, id, slot);
            return;
        case "block": {
            forget(engine, compRef(id, 0), slot.comp);
            const content = slot.content;
            switch (content.kind) {
                case "leaf":
                    live.liveItems = Math.max(0, live.liveItems - content.items.length);
                    for (const item of content.items) {
                        dropPlaced(engine, item.placed, top);
                    }
                    return;
                case "if":
                    if (content.body !== undefined) {
                        dropSlot(engine, content.body, top);
                    }
                    return;
                case "provide":
                    content.comps.forEach((comp, index) => forget(engine, compRef(id, index + 1), comp));
                    if (content.body !== undefined) {
                        dropSlot(engine, content.body, top);
                    }
                    return;
                case "for":
                    for (const row of content.rows) {
                        dropSlot(engine, row, top);
                    }
                    return;
                case "seq":
                    for (const element of content.elements) {
                        dropSlot(engine, element, top);
                    }
            }
            return;
        }
        default:
            return;
    }
}
// ------------------------------------------------------------------------------------------ again
/** Writes again the ops that make what was placed for an item, with new node ids, and returns what is placed now. */
function againPlaced(engine, placed) {
    switch (placed.kind) {
        case "inline":
            holdPlaced(engine, placed);
            return placed;
        case "list":
            return { kind: "list", items: placed.items.map((item) => againPlaced(engine, item)) };
        case "data": {
            const fields = placed.fields.map(([index, held]) => [index, againPlaced(engine, held)]);
            const named = placed.named.map(([name, held]) => {
                engine.tables.holdString(name);
                return [name, againPlaced(engine, held)];
            });
            return engine.create(placed.type, fields, named);
        }
        case "instance":
            againInstance(engine, placed.id);
            return placed;
        case "component":
            // A component's body, or what the slot of a folded chain holds.
            againBlock(engine, placed.id);
            return placed;
    }
}
/** Writes again the ops that make a template instance and what its holes hold. */
function againInstance(engine, id) {
    const instance = engine.live.instance(id);
    if (instance === undefined) {
        return internal("A template instance of the live tree is gone.");
    }
    instance.holes.forEach((block, hole) => {
        if (block !== ENTRY) {
            againBlock(engine, block);
            return;
        }
        // A value entry's item holds no node: its strings are counted again.
        const entry = entryOf(instance, hole);
        const placed = entry === undefined ? undefined : instance.entries[entry].placed;
        if (placed !== undefined) {
            holdPlaced(engine, { kind: "inline", value: placed });
        }
    });
    emitInstance(engine, id);
}
function againBlock(engine, id) {
    const live = engine.live;
    const slot = live.get(id);
    // A construction held directly at the position: a template instance, or a component's body.
    if (slot?.kind === "instance") {
        againInstance(engine, id);
        return;
    }
    if (slot?.kind === "component") {
        if (slot.body !== undefined) {
            againBlock(engine, slot.body);
        }
        return;
    }
    const content = slot?.kind === "block" ? slot.content : undefined;
    switch (content?.kind) {
        case "leaf": {
            const items = content.items.map((item) => ({ value: item.value, placed: againPlaced(engine, item.placed) }));
            live.writableBlock(id).content = { kind: "leaf", items };
            return;
        }
        case "if":
        case "provide":
            if (content.body !== undefined) {
                againBlock(engine, content.body);
            }
            return;
        case "seq":
            content.elements.forEach((element) => againBlock(engine, element));
            return;
        case "for":
            for (const row of content.rows) {
                const body = live.row(row)?.body;
                if (body !== undefined) {
                    againBlock(engine, body);
                }
            }
            return;
        default:
            return;
    }
}
/**
 * Writes the whole output again as a first batch would: a reset gave up every id of the session,
 * so nothing is freed, every node takes a new id and every string is counted again.
 */
export function reset(engine) {
    const live = engine.live;
    // A reset releases every realized item: the reset batch holds no item op.
    dropItems(engine);
    engine.ops = [];
    engine.frees = [];
    engine.released = [];
    engine.orphans = [];
    live.writableRuns.clear();
    live.liveNodes = 0;
    live.sequence = 0;
    engine.tables.reset();
    const child = live.root.child;
    if (child === undefined) {
        return internal("The root has no content.");
    }
    const component = live.component(child);
    const body = component !== undefined ? component.body : child;
    if (body !== undefined) {
        againBlock(engine, body);
    }
    engine.emit({ op: "root", value: rootValue(engine) });
}
// -------------------------------------------------------------------------------------- arguments
/** Binds the root's arguments again, writing each cell, and returns whether any changed. */
export function setArguments(engine, root, args) {
    const program = engine.program;
    const live = engine.live;
    let changed = false;
    const found = program.functionEntrypoints.get(root);
    if (found !== undefined && found.kind.tag === "function") {
        const cells = rootArguments(engine, found, args);
        const held = live.root.args;
        if (held.length !== cells.length || held.some(([slot], index) => slot !== cells[index][0])) {
            return internal("The root's parameters do not bind the slots they did.");
        }
        cells.forEach(([, cell], position) => {
            changed = write(engine, cellRef(CellKind.arg, 0, position), cell.value) || changed;
        });
        return changed;
    }
    const component = program.componentEntrypoints.get(root);
    if (component === undefined || component.kind.tag !== "component") {
        fail("nx-ir-missing-entrypoint", `Root entrypoint '${root}' was not found.`);
    }
    const child = live.root.child;
    if (child === undefined) {
        return internal("The root has no content.");
    }
    rootProps(engine, root, component, args).forEach((value, slot) => {
        changed = write(engine, cellRef(CellKind.prop, child, slot), value) || changed;
    });
    return changed;
}
/**
 * The ops of a call: its own, then the items whose index changed, the items it released and the
 * nodes it freed, ascending and each once. The runs taken for content that failed are given back
 * with those the call freed.
 */
export function finish(engine) {
    const ops = engine.ops;
    ops.push(...engine.itemIndex);
    engine.itemIndex = [];
    // A released item's nested items come before it, and siblings in ascending id.
    const releases = engine.itemRelease.slice().sort((left, right) => {
        const shared = Math.min(left.length, right.length);
        for (let index = 0; index < shared; index += 1) {
            if (left[index] !== right[index]) {
                return left[index] - right[index];
            }
        }
        return right.length - left.length;
    });
    engine.itemRelease = [];
    for (const chain of releases) {
        ops.push({ op: "itemRelease", item: chain[chain.length - 1] });
    }
    const frees = [...new Set(engine.frees)].sort((left, right) => left - right);
    for (const node of frees) {
        ops.push({ op: "free", node });
    }
    engine.released.push(...engine.orphans);
    engine.orphans = [];
    return ops;
}
void aroundOf;
void environmentOf;
void blockKind;
