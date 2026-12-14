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
import { NxFragment, engineLimit, isFunctionReference, isObject, normalizeValue, resolveReference } from "../evaluate.js";
import { NX_IR_NONE, NxIrRuntimeError, fail, } from "../image.js";
import { isActionHandler } from "../lifecycle.js";
import { SV_EMPTY } from "./commit.js";
import { internal } from "./engine.js";
import { children, dropSlot, forget, takeMark, visit, write } from "./flush.js";
import { signature } from "./identity.js";
import { compRef } from "./journal.js";
import { CellKind, NEW_GENERATION, NEW_ID, NO_COMP, NO_WATCHERS, cellRef, newCell } from "./live.js";
import { NO_SITE, SiteKind, site } from "./meter.js";
import { heldValue } from "./lean.js";
import { compose, fill, itemBlock, keyCost } from "./place.js";
import { guard } from "./probe.js";
import { Namespace, TypeKind } from "./schema.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** The code of every refusal of `realizeItem` that is about what the host named. */
const ITEM = "nx-session-item";
const WHOLE_CALL = ["maxFuel", "maxLiveNodes", "maxLiveItems", "maxBatchCells"];
/** Whether a failure bounds the whole call, and so fails a flush and not one item. */
function wholeCall(error) {
    return error.diagnostics.some((diagnostic) => diagnostic.limit !== undefined && WHOLE_CALL.includes(diagnostic.limit.name));
}
/** Whether a failure is a limit of the call, which a check returns as it is rather than as a refusal of the value it checked. */
function hitLimit(error) {
    return error.diagnostics.some((diagnostic) => diagnostic.limit !== undefined);
}
function contextAt(engine, linked, declaration) {
    return { program: engine.program, linked, declaration, frame: [], evaluation: engine.evaluation, depth: 0 };
}
/** A value with a fragment evaluated as ordinary evaluation evaluates its construction; any other value is itself. */
function forced(engine, value) {
    const held = value;
    if (!(held instanceof NxFragment)) {
        return value;
    }
    return engine.forced(contextAt(engine, held.linked, held.declaration), held);
}
/** The function a function value names. */
function targetOf(engine, value) {
    const held = value;
    if (!isFunctionReference(held) || held.declaration.kind.tag !== "function") {
        return fail("nx-ir-function-value", "the template field names no function of the program.");
    }
    return { linked: held.linked, module: engine.module(held.linked), declaration: held.declaration };
}
function sameFunction(left, right) {
    const first = left;
    const second = right;
    return isFunctionReference(first) && isFunctionReference(second) && first.declaration === second.declaration;
}
function paramsOf(declaration) {
    const kind = declaration.kind;
    return kind.tag === "function" ? kind.params : internal("A realized item names no function.");
}
// ------------------------------------------------------------------------------------- reading
/** The fragment of the construction held directly at a block position by slot `id`, when `id` is one: its outer position's. */
function heldAt(live, id) {
    const value = heldValue(live, live.outer(id));
    return value === undefined ? undefined : { value };
}
/**
 * The values a hole's block holds, as its computations gave them. A construction held directly at
 * a block position is the one value its leaf held.
 */
function blockValues(live, id, out) {
    // A slot with levels is level 0's held construction, whatever its own part is (D10).
    const content = live.levelCount(id) === 0 ? live.block(id)?.content : undefined;
    if (content === undefined) {
        const held = heldAt(live, id);
        if (held !== undefined) {
            out.push(held.value);
        }
        return;
    }
    switch (content.kind) {
        case "leaf":
            for (const item of content.items) {
                out.push(item.value);
            }
            return;
        case "if":
        case "provide":
            if (content.body !== undefined) {
                blockValues(live, content.body, out);
            }
            return;
        case "seq":
            for (const element of content.elements) {
                blockValues(live, element, out);
            }
            return;
        case "for":
            for (const row of content.rows) {
                const body = live.row(row)?.body;
                if (body !== undefined) {
                    blockValues(live, body, out);
                }
            }
            return;
        default:
            return;
    }
}
/** The values of stream hole `hole` of `instance`, as the last flush left them. */
function holeValues(engine, instance, hole) {
    const out = [];
    const block = engine.live.instance(instance)?.holes[hole];
    if (block !== undefined) {
        blockValues(engine.live, block, out);
    }
    return out;
}
/**
 * The value at `position` of a block's content, without reading the others, or how many values
 * the block holds when it has no such position.
 */
function blockValue(live, id, position) {
    const content = live.levelCount(id) === 0 ? live.block(id)?.content : undefined;
    if (content === undefined) {
        // A construction held directly is one value, as `blockValues` reads it.
        const held = heldAt(live, id);
        return held === undefined ? 0 : position === 0 ? { value: held.value } : 1;
    }
    let before = 0;
    const inner = (below) => {
        if (below === undefined) {
            return undefined;
        }
        const found = blockValue(live, below, position - before);
        if (typeof found === "number") {
            before += found;
            return undefined;
        }
        return found;
    };
    switch (content.kind) {
        case "leaf": {
            const item = content.items[position];
            return item === undefined ? content.items.length : { value: item.value };
        }
        case "if":
        case "provide": {
            const found = inner(content.body);
            if (found !== undefined) {
                return found;
            }
            break;
        }
        case "seq":
            for (const element of content.elements) {
                const found = inner(element);
                if (found !== undefined) {
                    return found;
                }
            }
            break;
        case "for":
            for (const row of content.rows) {
                const found = inner(live.row(row)?.body);
                if (found !== undefined) {
                    return found;
                }
            }
            break;
    }
    return before;
}
/** The value at `position` of stream hole `hole` of `instance`, or the hole's length. */
function holeValueAt(engine, instance, hole, position) {
    const block = engine.live.instance(instance)?.holes[hole];
    return block === undefined ? 0 : blockValue(engine.live, block, position);
}
/** The function a template hole holds, when it holds exactly one. */
function templateFunction(engine, instance, hole) {
    const first = holeValueAt(engine, instance, hole, 0);
    if (typeof first === "number" || typeof holeValueAt(engine, instance, hole, 1) !== "number") {
        return undefined;
    }
    const held = first.value;
    return isFunctionReference(held) ? first.value : undefined;
}
/** The instance and stream node whose wire id is `node`. */
function nodeAt(engine, node) {
    const live = engine.live;
    const id = live.owner(node);
    const instance = live.instance(id);
    if (id === undefined || instance === undefined || node < instance.base) {
        return undefined;
    }
    const tnode = instance.info.offsets.indexOf(node - instance.base);
    return tnode < 0 ? undefined : [id, tnode];
}
/** The element `tnode` of `instance` with its fields `template` and `items`, by name. */
function elementOf(engine, instance, tnode, template, items) {
    const slot = engine.live.instance(instance) ?? internal("A template instance of the live tree is gone.");
    const info = slot.info;
    const found = info.template.tnodes[tnode] ?? internal("A stream template has no such node.");
    const type = engine.schema.get(found.type);
    if (type.kind !== TypeKind.element && type.kind !== TypeKind.externalComponent) {
        fail(ITEM, `The node is a ${type.name}, not an element.`);
    }
    const field = (name) => engine.schema.fieldIndex(found.type, name) ?? fail(ITEM, `${type.name} has no field '${name}'.`);
    const templateField = field(template);
    const itemsField = field(items);
    const hole = (at, name) => {
        const index = info.template.holes.findIndex((each) => each.tnode === tnode && each.field === at);
        return index < 0 ? fail(ITEM, `The field '${name}' is not set by an expression.`) : index;
    };
    const templateHole = hole(templateField, template);
    const itemsHole = hole(itemsField, items);
    const at = info.holes[templateHole]?.field ?? fail(ITEM, `The field '${template}' has no declared type.`);
    const declared = at.fields[at.field] ?? internal("A template names a field its declaration does not hold.");
    const ty = declared.ty.kind === "seq" ? declared.ty.item : declared.ty;
    if (ty.kind !== "function" && ty.kind !== "anyFunction") {
        fail(ITEM, `The field '${template}' is not declared with a function type.`);
    }
    const offset = info.offsets[tnode];
    if (offset === undefined) {
        return internal("An element with a hole has no id.");
    }
    return {
        instance, tnode, node: slot.base + offset, ns: info.childNs[tnode] ?? Namespace.html, template: templateField, items: itemsField,
        templateHole, itemsHole, params: ty.kind === "function" ? ty.params : undefined,
        declared: { linked: at.linked, declaration: at.declaration },
    };
}
// ---------------------------------------------------------------------------------------- keys
const itemKeys = new WeakMap();
/**
 * What keys records named `name`, as a list whose template is declared in `module` sees the type.
 * It is the program's alone, so it is looked up once for each type.
 */
function keyInfo(engine, module, name) {
    let known = itemKeys.get(engine);
    if (known === undefined) {
        known = new Map();
        itemKeys.set(engine, known);
    }
    const at = `${module}\0${name}`;
    if (known.has(at)) {
        return known.get(at);
    }
    // A record value carries its type's name and no module. Of two modules that declare the name,
    // the template's own module is taken first.
    let first;
    let own;
    engine.statics.linked.some((linked, index) => {
        for (const skeleton of linked.module.nominalShapeSkeletons.get(name) ?? []) {
            const declaration = linked.module.declarationsByName.get(skeleton.declarationName);
            const kind = declaration?.kind;
            if (declaration === undefined || kind?.tag !== "record" || kind.keyFields.length === 0) {
                continue;
            }
            // The type that declares the clause: the farthest base that carries it.
            let declaring = [index, declaration.index];
            for (const base of kind.bases) {
                try {
                    const target = resolveReference(linked, base.slot, base.name);
                    if (target.declaration.kind.tag === "record" && target.declaration.kind.keyFields.length > 0) {
                        declaring = [engine.module(target.linked), target.declaration.index];
                    }
                }
                catch (error) {
                    if (!(error instanceof NxIrRuntimeError)) {
                        throw error;
                    }
                }
            }
            const fields = [];
            for (const field of kind.keyFields) {
                const held = kind.fields[field];
                if (held !== undefined) {
                    fields.push(held.name);
                }
            }
            const info = { declaring, fields };
            if (index === module) {
                own = info;
                return true;
            }
            first ??= info;
        }
        return false;
    });
    const info = own ?? first;
    known.set(at, info);
    return info;
}
function isRecord(value) {
    const held = value;
    return isObject(held) && !Array.isArray(held) && !(held instanceof NxFragment) && !isFunctionReference(held) && !isActionHandler(held);
}
/**
 * An item's key: the record type that declares its key clause with the values of the key fields,
 * or its position. Computing it is one `key` event. `element` is the element's stream node and its
 * template and items fields, which the key's `sort` names.
 */
function itemKey(engine, cx, element, item, position) {
    const held = forced(engine, item);
    let declaring;
    let value = position;
    if (isRecord(held) && typeof held.$type === "string") {
        const info = keyInfo(engine, cx.module, held.$type);
        if (info !== undefined) {
            const values = info.fields.map((field) => (Object.prototype.hasOwnProperty.call(held, field) ? held[field] : []));
            declaring = info.declaring;
            value = forced(engine, values.length === 1 ? values[0] : values);
        }
    }
    engine.meter.key(metered ? site(cx.module, SiteKind.function, cx.declaration.index) : NO_SITE, keyCost(value));
    const text = `${declaring === undefined ? "P" : `K${declaring[0]}.${declaring[1]}|`}${signature(value, (linked) => engine.module(linked))}`;
    return { declaring, value, text, sort: `${element[0]}.${element[1]}.${element[2]}/${text}` };
}
/** The first position of `keyed` whose key is not before `sort`. */
function lowerBound(entries, wanted) {
    let low = 0;
    let high = entries.length;
    while (low < high) {
        const middle = (low + high) >> 1;
        if (entries[middle][0] < wanted) {
            low = middle + 1;
        }
        else {
            high = middle;
        }
    }
    return low;
}
/** The realized item of `instance` that has `key`, when one is held and not released. */
function keyedItem(engine, instance, key) {
    const live = engine.live;
    const keyed = live.instance(instance)?.keyed;
    if (keyed === undefined) {
        return undefined;
    }
    for (let at = lowerBound(keyed, key.sort); at < keyed.length && keyed[at][0] === key.sort; at += 1) {
        const slot = keyed[at][1];
        if (live.realized(slot)?.releasing === false) {
            return slot;
        }
    }
    return undefined;
}
/** Enters realized item `slot` in the tables of its instance and of the session. */
function indexItem(engine, instance, item, sort, slot) {
    const live = engine.live;
    live.holdItem(item, slot);
    if (live.instance(instance) !== undefined) {
        const found = live.writableInstance(instance);
        const realized = found.realized.slice();
        realized.splice(lowerBound(realized, item), 0, [item, slot]);
        found.realized = realized;
        const keyed = found.keyed.slice();
        keyed.splice(lowerBound(keyed, sort), 0, [sort, slot]);
        found.keyed = keyed;
    }
}
/** Takes realized item `slot` out of its instance's tables. */
function unindexItem(engine, slot) {
    const live = engine.live;
    const realized = live.realized(slot);
    const parent = realized?.parent;
    if (realized === undefined || parent === undefined || live.instance(parent) === undefined) {
        return;
    }
    const instance = live.writableInstance(parent);
    const at = lowerBound(instance.realized, realized.item);
    if (instance.realized[at]?.[1] === slot) {
        instance.realized = instance.realized.filter((held) => held[1] !== slot);
    }
    if (instance.keyed.some((held) => held[1] === slot)) {
        instance.keyed = instance.keyed.filter((held) => held[1] !== slot);
    }
}
/** A key in its written form, as the `nx-ir-duplicate-key` diagnostic prints it. */
function written(value) {
    if (typeof value === "string") {
        return JSON.stringify(value);
    }
    if (Array.isArray(value)) {
        return `[${value.map(written).join(", ")}]`;
    }
    if (isRecord(value)) {
        const fields = Object.entries(value).filter(([name]) => name !== "$type").map(([name, held]) => ` ${name}=${written(held)}`);
        return `${typeof value.$type === "string" ? value.$type : "record"} {${fields.join("")} }`;
    }
    return value === null ? "[]" : typeof value === "object" ? "a value" : String(value);
}
function duplicateItemKey(engine, cx, key, first, second) {
    const kind = cx.declaration.kind;
    return fail("nx-ir-duplicate-key", `The items at ${first} and ${second} of this list have the key ${written(key)}, which is the key of their type. Realized items are `
        + "matched by key, so a key must not repeat.", contextAt(engine, cx.linked, cx.declaration), kind.tag === "function" ? kind.body : undefined);
}
/**
 * Binds a function's parameters for an item: the cells of the item's scope, and which of them hold
 * the item and the index.
 */
function bindItem(engine, fn, itemParam, indexParam, item, index) {
    const target = targetOf(engine, fn);
    const params = paramsOf(target.declaration);
    const positional = params.map((param) => (param.name === itemParam ? item : param.name === indexParam ? index : undefined));
    const at = metered ? site(target.module, SiteKind.function, target.declaration.index) : NO_SITE;
    const outer = metered ? engine.meter.enter(at) : undefined;
    let frame;
    try {
        frame = engine.bodies.run({ what: "parameters", module: target.module, node: NX_IR_NONE, sites: [], function: target.declaration, values: positional }, contextAt(engine, target.linked, target.declaration), engine);
    }
    finally {
        if (outer !== undefined) {
            engine.meter.enter(outer);
        }
    }
    const args = [];
    frame.forEach((value, slot) => {
        if (value !== undefined) {
            args.push([slot, newCell(value)]);
        }
    });
    const arg = (wanted) => {
        const slot = wanted === undefined ? -1 : params.findIndex((param) => param.name === wanted);
        const position = slot < 0 ? -1 : args.findIndex(([found]) => found === slot);
        return position < 0 ? undefined : position;
    };
    return { ...target, args, itemArg: arg(itemParam), indexArg: arg(indexParam) };
}
/** Builds the content of realized item `id`: the block of its function's body. */
function buildItem(engine, id) {
    const realized = engine.live.realized(id) ?? internal("A realized item is gone.");
    const block = itemBlock(engine, id, realized.linked, realized.module, realized.declaration, realized.ns);
    engine.live.writableRealized(id).body = block;
    fill(engine, block);
}
/** Checks what the host named against the function type and the item. */
function admit(engine, element, fn, request, item) {
    if (request.indexParam === request.item) {
        fail(ITEM, `The item and the index are both bound to '${request.item}'.`);
    }
    // A function reference type states no parameters: the function's own stand for them.
    const params = element.params
        ?? paramsOf(targetOf(engine, fn).declaration).map((param) => ({
            name: param.name, ty: param.ty, isContent: param.isContent, isOptional: param.isOptional || param.default >= 0,
        }));
    const find = (name) => params.find((param) => param.name === name) ?? fail(ITEM, `The template's function type has no parameter '${name}'.`);
    const itemParam = find(request.item);
    if (itemParam.isContent) {
        fail(ITEM, `'${request.item}' is a content parameter.`);
    }
    const context = contextAt(engine, element.declared.linked, element.declared.declaration);
    const indexParam = request.indexParam;
    if (indexParam !== undefined) {
        const index = find(indexParam);
        try {
            normalizeValue(context, index.ty, request.index, `parameter '${indexParam}'`);
        }
        catch (error) {
            // A limit the check ran into is the call's failure, not the parameter's.
            if (!(error instanceof NxIrRuntimeError) || hitLimit(error)) {
                throw error;
            }
            fail(ITEM, `The parameter '${indexParam}' does not take an int.`);
        }
    }
    const required = params.find((param) => !param.isOptional && param.name !== request.item && param.name !== indexParam);
    if (required !== undefined) {
        fail(ITEM, `The template's function type requires the parameter '${required.name}'.`);
    }
    try {
        normalizeValue(context, itemParam.ty, item, `parameter '${request.item}'`);
    }
    catch (error) {
        if (!(error instanceof NxIrRuntimeError) || hitLimit(error)) {
            throw error;
        }
        fail(ITEM, error.message);
    }
}
/** Realizes an item for a host. Returns the item's id and whether it is a new one. */
export function realizeItem(engine, request) {
    const found = nodeAt(engine, request.node) ?? fail(ITEM, `Node ${request.node} is not a live element.`);
    const element = elementOf(engine, found[0], found[1], request.template, request.items);
    const [item, slot] = realizeIn(engine, element, request, undefined, true);
    if (slot !== undefined) {
        engine.tables.markSlot(engine.live, slot);
        return [item, true];
    }
    return [item, false];
}
/**
 * Realizes an item of `element`. With `pending` its creation ops wait for the next flush; without,
 * they are the call's own. Returns the item's id, and its slot when it is new.
 */
function realizeIn(engine, element, request, id, pending) {
    const live = engine.live;
    const fn = templateFunction(engine, element.instance, element.templateHole) ?? fail(ITEM, `The field '${request.template}' holds no function.`);
    const at = holeValueAt(engine, element.instance, element.itemsHole, request.index);
    if (typeof at === "number") {
        return fail(ITEM, `Index ${request.index} is outside the ${at} items of '${request.items}'.`);
    }
    const item = at.value;
    admit(engine, element, fn, request, item);
    const bound = bindItem(engine, fn, request.item, request.indexParam, item, request.index);
    const key = itemKey(engine, bound, [element.tnode, element.template, element.items], item, request.index);
    // An item of the same key is the same item.
    const held = live.realized(keyedItem(engine, element.instance, key));
    if (held !== undefined) {
        if (held.index === request.index) {
            return [held.item, undefined];
        }
        return duplicateItemKey(engine, bound, key.value, held.index, request.index);
    }
    const itemId = id ?? live.freeItem();
    const chain = [itemId];
    for (let above = live.get(element.instance); above !== undefined; above = above.parent === undefined ? undefined : live.get(above.parent)) {
        if (above.kind === "realized") {
            chain.push(above.item);
        }
    }
    chain.reverse();
    const slot = live.insert(element.instance, {
        id: NEW_ID, generation: NEW_GENERATION, parent: undefined, ordinal: 0, watchers: NO_WATCHERS,
        kind: "realized", item: itemId, tnode: element.tnode, node: element.node, template: element.template, items: element.items,
        templateHole: element.templateHole, itemsHole: element.itemsHole, itemParam: request.item, indexParam: request.indexParam,
        function: fn, linked: bound.linked, module: bound.module, declaration: bound.declaration, key, index: request.index,
        args: bound.args, itemArg: bound.itemArg, indexArg: bound.indexArg, body: undefined, ns: element.ns, chain, pending: undefined,
        written: false, releasing: false, failed: false, dirty: false, comp: NO_COMP,
    });
    indexItem(engine, element.instance, itemId, key.sort, slot);
    const first = engine.ops.length;
    buildItem(engine, slot);
    if (pending) {
        const ops = engine.ops.splice(first);
        live.writableRealized(slot).pending = ops;
    }
    return [itemId, slot];
}
/** Takes a host's release of an item: the next flush drops it. Returns whether the session holds the item. */
export function releaseItem(engine, item) {
    const live = engine.live;
    const slot = live.itemSlot(item);
    const realized = live.realized(slot);
    if (slot === undefined || realized === undefined || realized.releasing) {
        return false;
    }
    live.writableRealized(slot).releasing = true;
    engine.tables.markSlot(live, slot);
    return true;
}
/**
 * Runs `work`, and when it fails with anything but a guard of the whole call, puts the tree and
 * the batch back as they were and returns the failure. The node runs the work took stay taken
 * until the batch is written.
 *
 * <para>A `RangeError` of the JavaScript engine (its stack, or a string or an array past what it
 * holds) is such a failure, with the `engine` limit. Putting the tree back runs where the work
 * began, well above where the stack ran out; should it run out again there, that error leaves
 * and fails the whole call, which puts everything back.</para>
 */
function guarded(engine, work) {
    // The tables and the marks are no part of the snapshot: what the step writes to them is
    // journaled, and undone back to here.
    guard();
    const live = engine.live;
    const snapshot = live.snapshot();
    const undo = engine.tables.position;
    const marks = [
        engine.ops.length, engine.frees.length, engine.released.length, engine.links.length, engine.itemIndex.length,
        engine.itemRelease.length, engine.taken.length, engine.itemFailures.length, engine.placing.length, engine.touchedLog.length,
    ];
    const nesting = engine.evaluation.nesting;
    try {
        return { ok: true, value: work() };
    }
    catch (thrown) {
        // An item that nests deeper than the engine's stack allows fails alone, as one that meets
        // `maxStackBytes` does in Rust: here the engine's `RangeError` becomes the `engine` limit the
        // call would report, and it is no guard of the whole call.
        const error = thrown instanceof RangeError ? engineLimit(thrown) : thrown;
        if (!(error instanceof NxIrRuntimeError) || wholeCall(error)) {
            throw thrown;
        }
        // The evaluation goes on, so the count of the nodes that were being evaluated is put back.
        engine.evaluation.nesting = nesting;
        engine.tables.undoTo(undo);
        live.restore(snapshot);
        for (const entry of engine.touchedLog.splice(marks[9])) {
            engine.touched.delete(entry);
        }
        engine.ops.length = marks[0];
        engine.frees.length = marks[1];
        engine.released.length = marks[2];
        engine.links.length = marks[3];
        engine.itemIndex.length = marks[4];
        engine.itemRelease.length = marks[5];
        const taken = engine.taken.splice(marks[6]);
        for (let at = 0; at < taken.length; at += 2) {
            engine.orphans.push([taken[at], taken[at + 1]]);
        }
        engine.itemFailures.length = marks[7];
        engine.placing.length = marks[8];
        return { ok: false, error };
    }
}
/**
 * Empties realized item `id`, whose content failed, and reports the failure. The item stays
 * realized, and waits on its cells and on the environment of its position.
 */
function failItem(engine, id, error) {
    const live = engine.live;
    if (live.realized(id) === undefined) {
        return;
    }
    const realized = live.writableRealized(id);
    realized.pending = undefined;
    const was = realized.failed;
    realized.failed = true;
    // A host that holds the item empty already is told nothing.
    realized.dirty = !(was && realized.written);
    const body = realized.body;
    const comp = realized.comp;
    realized.body = undefined;
    realized.comp = NO_COMP;
    const at = compRef(id, 0);
    forget(engine, at, comp);
    if (body !== undefined) {
        dropSlot(engine, body, realized.written);
    }
    const cells = realized.args.map((_, index) => cellRef(CellKind.param, id, index));
    engine.tables.clearMark(at);
    live.record(at, cells, [], true, false, live.kept.revision);
    engine.itemFailures.push([realized.item, error]);
}
/**
 * Builds realized item `id` again from nothing, with `fn` when the template field holds another:
 * the same id, and none of the state it had.
 */
function rebuildItem(engine, id, fn) {
    const live = engine.live;
    if (live.realized(id) === undefined) {
        return;
    }
    const realized = live.writableRealized(id);
    realized.pending = undefined;
    const instance = realized.parent;
    const body = realized.body;
    const comp = realized.comp;
    realized.body = undefined;
    realized.comp = NO_COMP;
    forget(engine, compRef(id, 0), comp);
    if (body !== undefined) {
        dropSlot(engine, body, realized.written);
    }
    const { itemParam, indexParam, itemsHole, index } = realized;
    const built = guarded(engine, () => {
        if (fn !== undefined && instance !== undefined) {
            const values = holeValues(engine, instance, itemsHole);
            if (index >= values.length) {
                return internal("A realized item has no item.");
            }
            const bound = bindItem(engine, fn, itemParam, indexParam, values[index], index);
            const slot = live.writableRealized(id);
            slot.function = fn;
            slot.linked = bound.linked;
            slot.module = bound.module;
            slot.declaration = bound.declaration;
            slot.args = bound.args;
            slot.itemArg = bound.itemArg;
            slot.indexArg = bound.indexArg;
        }
        buildItem(engine, id);
    });
    if (built.ok) {
        const slot = live.writableRealized(id);
        slot.failed = false;
        slot.dirty = true;
        return;
    }
    // The function is the new one even when its first build fails.
    if (fn !== undefined) {
        live.writableRealized(id).function = fn;
    }
    failItem(engine, id, built.error);
}
/** Drops realized item `slot` now and writes its release. */
function releaseNow(engine, slot) {
    unindexItem(engine, slot);
    dropSlot(engine, slot, true);
}
/**
 * What dropping a realized item's slot leaves to do: its record, its content, and its release when
 * a batch has realized it. A released item's nested items go first.
 */
export function dropRealized(engine, id, realized) {
    engine.live.letItem(realized.item, id);
    forget(engine, compRef(id, 0), realized.comp);
    if (realized.body !== undefined) {
        dropSlot(engine, realized.body, realized.written);
    }
    if (realized.written) {
        engine.itemRelease.push(realized.chain);
    }
}
/** Releases every realized item with no op, for a reset. */
export function dropItems(engine) {
    for (let slot = engine.live.firstItem(); slot !== undefined; slot = engine.live.firstItem()) {
        releaseNow(engine, slot);
    }
    engine.itemIndex = [];
    engine.itemRelease = [];
}
/**
 * The realized items of instance `id`: drops those the host released, matches the rest to the
 * items and the template their element holds now, and visits each in ascending id.
 */
export function visitItems(engine, id) {
    const live = engine.live;
    const held = live.instance(id)?.realized;
    if (held === undefined || held.length === 0) {
        return;
    }
    for (const [, slot] of held.slice()) {
        if (live.realized(slot)?.releasing === true) {
            releaseNow(engine, slot);
        }
    }
    matchItems(engine, id);
    for (const [, slot] of (live.instance(id)?.realized ?? []).slice()) {
        visitItem(engine, slot);
    }
}
/**
 * Matches the realized items of instance `id` to what their elements hold after the instance's own
 * computations ran: a new function builds each again, and new items are matched by key.
 */
function matchItems(engine, id) {
    const live = engine.live;
    const instance = live.instance(id);
    if (instance === undefined) {
        return;
    }
    // Each element with items, by its stream node and fields.
    const groups = [];
    for (const [, slot] of instance.realized) {
        const realized = live.realized(slot);
        if (realized === undefined) {
            continue;
        }
        const group = groups.find((each) => each.tnode === realized.tnode && each.template === realized.template && each.items === realized.items);
        if (group !== undefined) {
            group.slots.push(slot);
        }
        else {
            groups.push({ tnode: realized.tnode, template: realized.template, items: realized.items, slots: [slot] });
        }
    }
    for (const group of groups) {
        const first = live.realized(group.slots[0]);
        if (first === undefined) {
            continue;
        }
        const templateChanged = engine.isTouched(first.node, group.template);
        const itemsChanged = engine.isTouched(first.node, group.items);
        if (!templateChanged && !itemsChanged) {
            continue;
        }
        const { templateHole, itemsHole } = first;
        const slots = itemsChanged ? matchKeysOf(engine, itemsHole, id, group.slots) : group.slots;
        if (templateChanged) {
            const fn = templateFunction(engine, id, templateHole);
            for (const slot of slots) {
                const held = live.realized(slot)?.function;
                if (held === undefined) {
                    continue;
                }
                if (fn === undefined) {
                    // A field that holds no function any more has no items.
                    releaseNow(engine, slot);
                }
                else if (!sameFunction(fn, held)) {
                    rebuildItem(engine, slot, fn);
                }
            }
        }
    }
}
/** Matches the realized items `slots` of one element to its new items by key. Returns the items kept. */
function matchKeysOf(engine, itemsHole, instance, slots) {
    const live = engine.live;
    const first = live.realized(slots[0]);
    if (first === undefined) {
        return slots.slice();
    }
    const cx = { linked: first.linked, module: first.module, declaration: first.declaration };
    const element = [first.tnode, first.template, first.items];
    const values = holeValues(engine, instance, itemsHole);
    // Each key's position.
    const positions = new Map();
    values.forEach((value, position) => {
        const key = itemKey(engine, cx, element, value, position);
        const earlier = positions.get(key.sort);
        if (earlier !== undefined) {
            duplicateItemKey(engine, cx, key.value, earlier, position);
        }
        positions.set(key.sort, position);
    });
    const kept = [];
    for (const slot of slots) {
        const realized = live.realized(slot);
        if (realized === undefined) {
            continue;
        }
        const position = positions.get(realized.key.sort);
        if (position === undefined) {
            releaseNow(engine, slot);
            continue;
        }
        kept.push(slot);
        const raw = values[position];
        const { item, itemArg, indexArg, written: sent } = realized;
        if (position !== realized.index) {
            live.writableRealized(slot).index = position;
            if (sent) {
                engine.itemIndex.push({ op: "itemIndex", item, index: position });
            }
        }
        // The item is checked as the call's boundary checks an argument, before any cell is written:
        // one the parameter does not admit fails the item alone.
        let admitted = raw;
        let refused;
        if (itemArg !== undefined) {
            const params = paramsOf(realized.declaration);
            const bound = realized.args[itemArg];
            const param = bound === undefined ? undefined : params[bound[0]];
            if (param === undefined) {
                return internal("A realized item's parameter is gone.");
            }
            try {
                admitted = normalizeValue(contextAt(engine, realized.linked, realized.declaration), param.ty, raw, `parameter '${param.name}' of '${realized.declaration.name}'`);
            }
            catch (error) {
                if (!(error instanceof NxIrRuntimeError) || wholeCall(error)) {
                    throw error;
                }
                refused = error;
            }
        }
        // The cells take the item and the index whether or not the item is admitted, so a failed item
        // is marked exactly when one of the two is another value.
        if (itemArg !== undefined) {
            write(engine, cellRef(CellKind.param, slot, itemArg), admitted);
        }
        if (indexArg !== undefined) {
            write(engine, cellRef(CellKind.param, slot, indexArg), position);
        }
        if (refused !== undefined) {
            failItem(engine, slot, refused);
            engine.tables.markSlot(live, slot);
        }
    }
    return kept;
}
/**
 * Visits realized item `id`: writes the ops that create it when no batch has, runs what is marked
 * in its content, builds it again when it failed and something it waits on changed, and writes its
 * content whole when an item of it changed.
 */
export function visitItem(engine, id) {
    const live = engine.live;
    const tables = engine.tables;
    const at = compRef(id, 0);
    const found = live.realized(id);
    // An item its element's matching built again or emptied is written though nothing in it is marked.
    const runs = tables.isBelow(id);
    if (found === undefined || !(tables.isMarked(id) || runs || found.dirty)) {
        return;
    }
    tables.clearMarked(id);
    const failed = found.failed;
    const heal = takeMark(engine, at);
    if (failed) {
        if (heal) {
            // The parameters are bound again: the failure may have been in binding them.
            rebuildItem(engine, id, live.realized(id)?.function);
            if (live.realized(id)?.failed === false) {
                // The record of a failed item is dropped when it heals.
                live.writableRealized(id).comp = NO_COMP;
            }
            // The record is replaced in place, which clears no mark by itself.
            tables.clearMark(at);
        }
    }
    else {
        const work = () => {
            const pending = live.realized(id)?.pending;
            if (pending !== undefined) {
                engine.ops.push(...pending);
            }
            for (const child of children(engine, id)) {
                visit(engine, child);
            }
        };
        // Nothing is marked below an item that is only new: its ops are written as they were built,
        // nothing runs, and so nothing is guarded.
        let failure;
        if (runs) {
            const visited = guarded(engine, work);
            failure = visited.ok ? undefined : visited.error;
        }
        else {
            work();
        }
        if (failure !== undefined) {
            failItem(engine, id, failure);
        }
        else if (live.realized(id)?.pending !== undefined) {
            const slot = live.writableRealized(id);
            slot.pending = undefined;
            slot.dirty = true;
        }
    }
    tables.clearMarked(id);
    tables.clearBelow(id);
    // An item that is not to be written is not written to: its page stays shared.
    if (live.realized(id)?.dirty !== true) {
        return;
    }
    const slot = live.writableRealized(id);
    slot.dirty = false;
    slot.written = true;
    const value = slot.body === undefined ? SV_EMPTY : compose(engine, slot.body);
    const op = { op: "itemRealize", node: slot.node, field: slot.template, item: slot.item, index: slot.index, value };
    engine.ops.push(op);
}
