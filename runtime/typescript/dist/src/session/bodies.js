/**
 * The bodies the template engine runs: every computation of a build that evaluates an IR node.
 *
 * <para>The engine decides what runs, in which scope and environment, and what it is charged at.
 * What the computation is, it asks of a {@link HoleBodies}: the engine names the body, the sites
 * it charged for it and the context its frame and environment are read through, and takes the
 * value. The one implementation here evaluates the IR with the runtime's evaluator. The interface
 * is internal: a later stage records reads through it, and another implements it with generated
 * functions.</para>
 */
import { overrideEntry, provideCells, slotsRead } from "../environment.js";
import { NxFragment, bindParameters, evalNode, evalPlain, force, forceHeld, forcing, isEmptyValue, isObject, normalizeFields, normalizeValue, readNamedHostArguments, settleValue, takenBranch, integerRange, } from "../evaluate.js";
import { NX_IR_NONE, admitsEmpty, admitsMany, fail, failLimit, nodeKinds, } from "../image.js";
import { splitHandlerProperties } from "../lifecycle.js";
import { MAX_EXPRESSION_NESTING } from "../limits.js";
import { internal, onlyHole } from "./engine.js";
import { INEXACT } from "./static-reads.js";
import { NO_SITE, holeSite } from "./meter.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** The declared field a template names. */
function fieldOf(at) {
    return at.fields[at.field] ?? internal("A template names a field its declaration does not hold.");
}
/**
 * Normalizes a hole's value at its declared field, as the construction's normalization would. Under
 * a loop or a sequence the value is some of the field's items.
 */
export function normalized(engine, at, items, value) {
    const field = fieldOf(at);
    const context = {
        program: engine.program, linked: at.linked, declaration: at.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
    };
    const ty = !items
        ? field.ty
        : { kind: "seq", item: field.ty.kind === "seq" ? field.ty.item : field.ty, mayBeEmpty: true, mayBeMany: true };
    const name = at.declaration.name;
    return normalizeValue(context, ty, value, at.props ? `${name} props.${field.name}` : `${name}.${field.name}`);
}
/**
 * A default hole's value. A default that reads no field before it is evaluated by itself, in its
 * declaration; one that does is read from the whole construction, evaluated as ordinary evaluation
 * evaluates it.
 */
function defaultValue(engine, context, at, written, construction) {
    const field = fieldOf(at);
    const node = written ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
    if (slotsRead(at.linked, node).length === 0) {
        const declared = {
            program: engine.program, linked: at.linked, declaration: at.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
        };
        try {
            return normalized(engine, at, false, evalNode(node, declared));
        }
        catch (error) {
            engine.evaluation.defaultFailed = true;
            throw error;
        }
    }
    const whole = forcing(engine.evaluation, () => evalPlain(construction, context));
    if (!isObject(whole)) {
        return internal("A construction gave no record.");
    }
    return Object.prototype.hasOwnProperty.call(whole, field.name) ? whole[field.name] : [];
}
/**
 * A prop's value from the values of its parts: the items of the content placed in order and bound
 * as content is, or the one value a property gave, normalized at the prop.
 */
export function finishProp(engine, at, content, values) {
    let value;
    if (content) {
        const items = [];
        for (const each of values) {
            if (Array.isArray(each)) {
                items.push(...each);
            }
            else {
                items.push(each);
            }
        }
        value = items.length === 1 && !admitsMany(fieldOf(at).ty) ? items[0] : items;
    }
    else {
        value = values.length > 0 ? values[0] : [];
    }
    return normalized(engine, at, false, value);
}
function loopItems(context, node, entry, iterable) {
    if (entry[0] === nodeKinds.forRange) {
        const range = integerRange(iterable);
        if (range === undefined) {
            fail("nx-ir-for", "For expression iterable must evaluate to a Range record with integer bounds.", context, node);
        }
        const limit = context.evaluation.maxRangeLength;
        if (range.count > limit) {
            failLimit({ name: "maxRangeLength", value: limit }, `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`, context, node);
        }
        const start = range.start;
        return { count: range.count, item: (position) => start + position, listed: true };
    }
    if (Array.isArray(iterable)) {
        return { count: iterable.length, item: (position) => iterable[position], listed: true };
    }
    return isEmptyValue(iterable)
        ? { count: 0, item: () => [], listed: true }
        : { count: 1, item: () => iterable, listed: false };
}
/** The implementation over the IR evaluator. */
export const irBodies = {
    run(body, context, engine) {
        const image = context.linked.module.artifact;
        switch (body.what) {
            case "condition":
                return takenBranch(context, image.entry("nodes", body.node), body.node);
            case "items": {
                const entry = image.entry("nodes", body.node);
                const looped = loopItems(context, body.node, entry, evalNode(entry[5], context));
                // Each item's key, with the item and its index bound, before any row is matched.
                let keys;
                if (entry.length > 7) {
                    keys = [];
                    const itemSlot = entry[1];
                    const indexSlot = entry[3];
                    const keyNode = entry[7];
                    const frame = context.frame;
                    // A key that is an exact read of the item and its index (`static-reads.ts`), as `row.id`
                    // is, is read from the frame without a walk of its nodes. It charges nothing a session
                    // counts, and the slots it reads are noted as the nodes would note them; where it
                    // answers `INEXACT` the nodes are evaluated, and give the value or the failure.
                    const evaluation = context.evaluation;
                    let read = engine.bodies === irBodies && evaluation.remaining === Infinity ? engine.statics.exact(context.linked, keyNode) : undefined;
                    if (read !== undefined
                        && (evaluation.nesting + read.depth > MAX_EXPRESSION_NESTING || !read.slots.every((slot) => slot === itemSlot || slot === indexSlot))) {
                        read = undefined;
                    }
                    if (read !== undefined && looped.count > 0 && frame === evaluation.renderFrame) {
                        for (const slot of read.slots) {
                            evaluation.renderRead[slot] = true;
                        }
                    }
                    for (let position = 0; position < looped.count; position += 1) {
                        frame[itemSlot] = looped.item(position);
                        if (indexSlot !== NX_IR_NONE) {
                            frame[indexSlot] = position;
                        }
                        const found = read === undefined ? INEXACT : read.run(frame);
                        keys.push(force(context, found === INEXACT ? evalNode(keyNode, context) : found));
                    }
                }
                return { ...looped, keys };
            }
            case "block":
                return undefined;
            case "override": {
                const override = provideCells(image.entry("nodes", body.node)).overrides[body.index];
                return override === undefined
                    ? internal("A provide scope has no such override.")
                    : overrideEntry(context, body.node, override);
            }
            case "leaf":
            case "content":
                return evalNode(body.node, context);
            case "entry": {
                let node = body.node;
                for (;;) {
                    const entry = image.entry("nodes", node);
                    if (entry[0] !== nodeKinds.if && entry[0] !== nodeKinds.ifIs) {
                        return evalNode(node, context);
                    }
                    const taken = takenBranch(context, entry, node);
                    body.branches.push(taken ?? NX_IR_NONE);
                    if (taken === undefined) {
                        return [];
                    }
                    node = taken;
                }
            }
            case "default":
                return defaultValue(engine, context, body.field, body.default, body.construction);
            case "group": {
                const { entries, fields } = body.info;
                const values = fields.map(() => undefined);
                for (const [target, node] of entries) {
                    const value = evalNode(node, context);
                    if (target !== undefined) {
                        values[target] = value;
                        continue;
                    }
                    if (!isObject(value) || value instanceof NxFragment) {
                        fail("nx-ir-type", "Expected a property binding bag.");
                    }
                    for (const [name, held] of Object.entries(value)) {
                        if (name === "$type") {
                            continue;
                        }
                        const at = fields.findIndex((field) => field.name === name);
                        if (at >= 0) {
                            values[at] = held;
                        }
                    }
                }
                fields.forEach((field, index) => {
                    const set = values[index];
                    values[index] = undefined;
                    if (set !== undefined) {
                        if (field.field === undefined) {
                            values[index] = set;
                            return;
                        }
                        const fitted = normalized(engine, field.field, false, set);
                        // An optional field that is empty is stored as no entry.
                        if (!(admitsEmpty(fieldOf(field.field).ty) && isEmptyValue(fitted))) {
                            values[index] = fitted;
                        }
                    }
                    else if (field.field !== undefined && field.default !== undefined) {
                        values[index] = engine.body({
                            what: "default", module: body.module, node: body.node,
                            sites: [metered ? holeSite(body.module, body.template, field.default.hole) : NO_SITE],
                            field: field.field, default: field.default.node, construction: body.construction,
                        }, context);
                    }
                });
                return values;
            }
            case "prop": {
                const hole = body.holes.holes[body.index] ?? internal("A component's template node has no such hole.");
                const component = body.target.declaration.kind;
                if (component.tag !== "component") {
                    return internal("A component instance's declaration is no component.");
                }
                if ("emit" in hole.target) {
                    const emit = component.emits[hole.target.emit] ?? internal("A template names an emit its component does not declare.");
                    const key = `on${emit.name}`;
                    const value = evalNode(hole.node, context);
                    return splitHandlerProperties(body.target.linked, body.target.declaration, { [key]: value }, `${body.target.declaration.name} props`)
                        .handlers.get(key);
                }
                const prop = hole.target.prop;
                const at = { ...body.target, fields: component.props, field: prop, props: true };
                if (hole.default) {
                    const written = hole.node !== NX_IR_NONE ? hole.node : undefined;
                    if (!hole.reads) {
                        return defaultValue(engine, context, at, written, body.construction);
                    }
                    const field = fieldOf(at);
                    const node = written ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
                    const declared = { ...context, linked: at.linked, declaration: at.declaration };
                    try {
                        return normalized(engine, at, false, evalNode(node, declared));
                    }
                    catch (error) {
                        engine.evaluation.defaultFailed = true;
                        throw error;
                    }
                }
                const value = evalNode(hole.node, context);
                const parts = body.holes.props[prop];
                return parts !== undefined && onlyHole(parts) !== undefined ? finishProp(engine, at, parts.content, [value]) : value;
            }
            case "fixed":
                return body.nodes.map((node) => evalNode(node, context));
            case "props":
                return evalPlain(body.node, context);
            case "state": {
                const declaration = body.component;
                const component = declaration.kind;
                if (component.tag !== "component") {
                    return internal("A component instance names no component.");
                }
                const frame = context.frame;
                const first = component.props.length;
                frame.length = first;
                normalizeFields(context.program, context.linked, declaration, component.state, {}, frame, `${declaration.name} state`, false, context.evaluation);
                // State is data: every fragment and markup formula a state default holds is evaluated here,
                // in the component's environment, and never at a later place.
                const state = [];
                for (let index = 0; index < component.state.length; index += 1) {
                    const value = forceHeld(context, frame[first + index] ?? [], true);
                    state.push(forcing(context.evaluation, () => settleValue(context, value)));
                }
                return state;
            }
            case "arguments": {
                const declaration = body.function;
                const kind = declaration.kind;
                if (kind.tag !== "function") {
                    return internal("The root names no function.");
                }
                const read = readNamedHostArguments(body.arguments, kind.params, context.evaluation);
                return bindParameters(context.program, context.linked, declaration, read, context.evaluation, 0, true).frame;
            }
            case "parameters":
                return bindParameters(context.program, context.linked, body.function, body.values, context.evaluation, 0, false).frame;
        }
    },
};
