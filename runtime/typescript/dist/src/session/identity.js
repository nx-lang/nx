/**
 * Identity paths: where a component instance stands in the live tree, in terms a second build of
 * the same output gives the same instance. A build that starts over carries state from one tree to
 * the next by them. Ported from Rust's `session/identity.rs`.
 *
 * <para>Reload paths are here too: where a component instance stands among the instances of its
 * component, in terms that hold across two programs. A reload carries state from the old program's
 * tree to the new one's by them.</para>
 */
import { NxFragment, isFunctionReference, isObject } from "../evaluate.js";
import { isActionHandler } from "../lifecycle.js";
import { placedSlots } from "./flush.js";
import { ROOT } from "./live.js";
/** How many scopes a path follows from a fragment to the scope that made it, each through its own path. */
const MAX_CREATORS = 8;
/**
 * A string as Rust's `{:?}` writes it: in double quotes, with `"`, `\` and the common control
 * characters escaped by a letter and any other control character as `\u{hex}`.
 */
export function quoted(text) {
    let out = "\"";
    for (const char of text) {
        const code = char.codePointAt(0);
        switch (char) {
            case "\"":
                out += "\\\"";
                break;
            case "\\":
                out += "\\\\";
                break;
            case "\n":
                out += "\\n";
                break;
            case "\r":
                out += "\\r";
                break;
            case "\t":
                out += "\\t";
                break;
            case "\0":
                out += "\\0";
                break;
            default:
                out += code < 0x20 || (code >= 0x7f && code < 0xa0) ? `\\u{${code.toString(16)}}` : char;
        }
    }
    return `${out}"`;
}
const floatBits = new DataView(new ArrayBuffer(8));
/**
 * A value as an identity path tells data apart: what a host would see written, with a fragment by
 * the template node it constructs and its captures.
 *
 * <para>A number that is an integer is written in decimal and any other by the bits of its
 * double, as Rust writes an `int` and a `float`. This runtime holds both as a number, so a float
 * that holds an integer is written as the integer is.</para>
 */
export function signature(value, moduleOf) {
    if (value === null || value === undefined) {
        return "[]";
    }
    switch (typeof value) {
        case "boolean":
            return String(value);
        case "number": {
            if (Number.isInteger(value) && !Object.is(value, -0)) {
                return String(value);
            }
            floatBits.setFloat64(0, value);
            return `f${floatBits.getBigUint64(0).toString(16)}`;
        }
        case "string":
            return quoted(value);
        default:
    }
    if (Array.isArray(value)) {
        return `[${value.map((item) => `${signature(item, moduleOf)},`).join("")}]`;
    }
    const held = value;
    if (held instanceof NxFragment) {
        const captures = held.frame.filter((slot) => slot !== undefined).map((slot) => `${signature(slot, moduleOf)},`).join("");
        return `<${moduleOf(held.linked)}.${held.template}.${held.tnode}(${captures})>`;
    }
    if (isFunctionReference(held)) {
        return `fn ${held.linked.module.identity}::${held.declaration.name}`;
    }
    if (isActionHandler(held)) {
        return `h ${held.linked.module.identity}::${held.node}`;
    }
    const record = value;
    const type = typeof record.$type === "string" ? record.$type : "";
    const fields = Object.entries(record).filter(([name]) => name !== "$type").map(([name, field]) => `${name}=${signature(field, moduleOf)},`);
    return `${type}{${fields.join("")}}`;
}
/** Whether a value is a record a host would see: data, which an item's path tells apart by value. */
function isRecord(value) {
    const held = value;
    return isObject(held) && !Array.isArray(held) && !(held instanceof NxFragment) && !isFunctionReference(held) && !isActionHandler(held);
}
/**
 * The identity path of slot `id`. `placing` is the items being placed, innermost last, for a slot
 * whose leaf does not hold its item yet.
 */
export function pathOf(live, id, placing, moduleOf) {
    return pathWithin(live, id, placing, moduleOf, 0);
}
/**
 * The path of the scope that made what slot `id` places, when a fragment did and its scope still
 * stands. A scope is made before what it makes, so the paths end; `depth` bounds them all the same.
 */
function creatorOf(live, id, placing, moduleOf, depth) {
    const scope = live.made(id)?.creator;
    if (scope === undefined || depth >= MAX_CREATORS || scope.id === id || !live.alive(scope)) {
        return undefined;
    }
    return pathWithin(live, scope.id, placing, moduleOf, depth + 1);
}
function pathWithin(live, id, placing, moduleOf, depth) {
    const steps = [];
    let at = id;
    for (let slot = live.get(at); slot !== undefined; slot = live.get(at)) {
        switch (slot.kind) {
            case "instance":
                steps.push({ kind: "instance", module: slot.made.module, template: slot.made.template, tnode: slot.made.tnode });
                break;
            case "component":
                steps.push({ kind: "component", module: slot.module, index: slot.declaration.index });
                break;
            case "block":
                steps.push({ kind: "node", module: slot.module, node: slot.node });
                break;
            case "row": {
                const index = slot.index.value;
                steps.push(slot.key !== undefined
                    ? { kind: "keyed", key: signature(slot.key, moduleOf) }
                    : { kind: "row", index: typeof index === "number" ? index : 0 });
                break;
            }
            case "root":
                break;
            case "realized":
                steps.push({ kind: "realized", tnode: slot.tnode, template: slot.template, key: slot.key.text });
                break;
        }
        // A construction held directly at a block position is where the leaf it stands for held it:
        // the leaf's one item, at the position's node.
        const made = live.held(at) === undefined ? undefined : live.made(at);
        if (made !== undefined) {
            steps.push({ kind: "item", index: 0, data: undefined, ordinal: slot.ordinal, creator: creatorOf(live, at, placing, moduleOf, depth) });
            steps.push({ kind: "node", module: made.module, node: made.node });
        }
        const parent = slot.parent;
        if (parent === undefined) {
            break;
        }
        const above = live.get(parent);
        if (above?.kind === "instance") {
            const hole = above.holes.indexOf(at);
            if (hole >= 0) {
                steps.push({ kind: "hole", hole });
            }
        }
        else if (above?.kind === "block" && above.content.kind === "leaf") {
            let found;
            for (let entry = placing.length - 1; entry >= 0 && found === undefined; entry -= 1) {
                if (placing[entry].leaf === parent) {
                    found = [placing[entry].index, placing[entry].value];
                }
            }
            if (found === undefined) {
                const items = above.content.items;
                for (let index = 0; index < items.length && found === undefined; index += 1) {
                    const inside = [];
                    placedSlots(items[index].placed, inside);
                    if (inside.includes(at)) {
                        found = [index, items[index].value];
                    }
                }
            }
            if (found !== undefined) {
                // Data is told apart by value: a record that changes is another record, and what it held
                // is dropped with it.
                steps.push({
                    kind: "item",
                    index: found[0],
                    data: isRecord(found[1]) ? signature(found[1], moduleOf) : undefined,
                    ordinal: slot.ordinal,
                    creator: creatorOf(live, at, placing, moduleOf, depth),
                });
            }
        }
        at = parent;
    }
    return steps.reverse();
}
/** One step as Rust's `{:?}` writes it. */
function writtenStep(step) {
    switch (step.kind) {
        case "node":
            return `Node(${step.module}, ${step.node})`;
        case "row":
            return `Row(${step.index})`;
        case "keyed":
            return `Keyed(${quoted(step.key)})`;
        case "hole":
            return `Hole(${step.hole})`;
        case "item": {
            const data = step.data === undefined ? "None" : `Some(${quoted(step.data)})`;
            const creator = step.creator === undefined ? "None" : `Some(${writtenPath(step.creator)})`;
            return `Item { index: ${step.index}, data: ${data}, ordinal: ${step.ordinal}, creator: ${creator} }`;
        }
        case "instance":
            return `Instance(${step.module}, ${step.template}, ${step.tnode})`;
        case "component":
            return `Component(${step.module}, ${step.index})`;
        case "realized":
            return `Realized(${step.tnode}, ${step.template}, ${quoted(step.key)})`;
    }
}
/** An identity path written out, as Rust's `{:?}` writes its steps: two paths are the same when their texts are. */
export function writtenPath(path) {
    return `[${path.map(writtenStep).join(", ")}]`;
}
/** The state of every component instance, by its identity path written out. */
export function states(live, moduleOf) {
    const out = new Map();
    for (const id of live.ids()) {
        const slot = live.get(id);
        if (slot?.kind === "component") {
            const path = pathOf(live, id, [], moduleOf);
            out.set(writtenPath(path), { id, path, state: slot.state.map((cell) => cell.value) });
        }
    }
    return out;
}
/**
 * The state of every component instance as the model tells instances apart: each identity path
 * written out, in the order of the texts, with the state values there as {@link signature} writes
 * them. Two sessions that hold the same instances with the same state give the same entries, and
 * so does the Rust session's `states`.
 */
export function statesWritten(live, moduleOf) {
    return [...states(live, moduleOf)]
        .map(([path, held]) => [path, held.state.map((value) => signature(value, moduleOf))])
        .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0));
}
/** The next ordinal of each kind of instance under one enclosing instance: a kind is a component, by its module's identity and its name, and the keys. */
export class Ordinals {
    #next = new Map();
    /** The step of the next instance of a component with these keys. */
    step(module, name, keys) {
        const kind = JSON.stringify([module, name, keys]);
        const ordinal = this.#next.get(kind) ?? 0;
        this.#next.set(kind, ordinal + 1);
        return { module, name, keys, ordinal };
    }
}
/**
 * A reload path written out, as a reload's report gives it: each step as the component's name,
 * then its keys, if any, in brackets, comma-separated and outermost first, then `#` and the
 * ordinal, with the steps joined by `/`: `Page#0/TodoList["a"]#0`. A name is written
 * `module::Name` where `qualified` says more than one module declares it.
 */
export function writtenReloadPath(path, qualified) {
    return path
        .map((step) => {
        const name = qualified(step.name) ? `${step.module}::${step.name}` : step.name;
        const keys = step.keys.length === 0 ? "" : `[${step.keys.join(",")}]`;
        return `${name}${keys}#${step.ordinal}`;
    })
        .join("/");
}
/** Every component instance, in tree order, with its reload path and its state. */
export function reloadStates(live, moduleOf) {
    const out = [];
    const walk = (id, under, keys) => {
        const slot = id === undefined ? undefined : live.get(id);
        switch (slot?.kind) {
            case undefined:
                return;
            case "root":
                walk(slot.child, under, keys);
                return;
            case "component": {
                const step = under.ordinals.step(slot.linked.module.identity, slot.declaration.name, keys.slice());
                const inside = { path: [...under.path, step], ordinals: new Ordinals() };
                out.push({ id: slot.id, path: inside.path, module: slot.module, index: slot.declaration.index, state: slot.state.map((cell) => cell.value) });
                walk(slot.body, inside, []);
                return;
            }
            // The realized items of an instance are not walked: they take no part in a reload.
            case "instance":
                for (const hole of slot.holes) {
                    walk(hole, under, keys);
                }
                return;
            case "realized":
                return;
            case "block": {
                const content = slot.content;
                switch (content.kind) {
                    case "leaf": {
                        const placed = [];
                        for (const item of content.items) {
                            placedSlots(item.placed, placed);
                        }
                        for (const inner of placed) {
                            walk(inner, under, keys);
                        }
                        return;
                    }
                    case "if":
                    case "provide":
                        walk(content.body, under, keys);
                        return;
                    case "for":
                        for (const row of content.rows) {
                            walk(row, under, keys);
                        }
                        return;
                    case "seq":
                        for (const element of content.elements) {
                            walk(element, under, keys);
                        }
                        return;
                }
                return;
            }
            case "row":
                if (slot.key !== undefined) {
                    keys.push(signature(slot.key, moduleOf));
                }
                walk(slot.body, under, keys);
                if (slot.key !== undefined) {
                    keys.pop();
                }
        }
    };
    walk(ROOT, { path: [], ordinals: new Ordinals() }, []);
    return out;
}
/**
 * The component instance that encloses slot `id`, if any, and the keys of every keyed row between
 * the two, outermost first.
 */
export function enclosingInstance(live, id, moduleOf) {
    const keys = [];
    let found;
    for (let at = live.get(id)?.parent; at !== undefined;) {
        const slot = live.get(at);
        if (slot === undefined) {
            break;
        }
        if (slot.kind === "component") {
            found = at;
            break;
        }
        if (slot.kind === "row" && slot.key !== undefined) {
            keys.push(signature(slot.key, moduleOf));
        }
        at = slot.parent;
    }
    return [found, keys.reverse()];
}
