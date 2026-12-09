/**
 * The live tree a build makes: the root, blocks, rows, template instances and component
 * instances, each under the slot that placed it, as the Rust session's `live.rs` holds them.
 *
 * <para>A render builds the tree once and drops it, so a slot holds what the build reads again
 * while it runs: where a block's node is, the environment a provide scope or a stamped fragment
 * gives the positions under it, the frame a scope's computations run over, and what each block
 * placed, from which the ops name their values. The cells, revisions and records a session keeps
 * to update the tree are stage 2's.</para>
 */
/** The scope a computation of the block or row `slot` runs in: the nearest row, instance or component body at or above it, or the root. */
export function scopeAt(slot) {
    let at = slot;
    while (at !== undefined) {
        switch (at.kind) {
            case "row":
            case "component":
            case "root":
                return { slot: at, body: true };
            case "instance":
                return { slot: at, body: false };
            case "block":
                break;
        }
        at = at.parent;
    }
    throw new Error("a slot of the live tree has no root");
}
/** Whether two scopes are one. */
export function sameScope(left, right) {
    return left === right || (left !== undefined && right !== undefined && left.slot === right.slot && left.body === right.body);
}
/** How many slots of one kind are at or above `slot`. */
export function depthOf(slot, kind) {
    let depth = 0;
    for (let at = slot; at !== undefined; at = at.parent) {
        if (at.kind === kind) {
            depth += 1;
        }
    }
    return depth;
}
/**
 * The environment of the position of `child`, as `$env` entries, outermost first: the provide
 * scopes, the stamps of the template instances and the layers of the component instances above it.
 * `own` is whether the layers of `child` itself are among them, as they are for the holes of an
 * instance and the body of a component.
 */
export function environmentOf(child, own) {
    // Innermost first, each layer's entries in order.
    const layers = [];
    let whole;
    let below = child;
    let at = own ? child : child.parent;
    while (at !== undefined) {
        if (at.kind === "block") {
            const content = at.content;
            if (content.kind === "provide" && content.body === below) {
                for (let index = content.entries.length - 1; index >= 0; index -= 1) {
                    layers.push(content.entries[index]);
                }
            }
        }
        else if (at.kind === "instance") {
            layers.push(at.made.stamps);
            if (at.made.isData) {
                whole = at.made.environment;
                break;
            }
        }
        else if (at.kind === "component") {
            // The body reads the layers a descriptor carried; the computations of the component's own
            // template node do not.
            if (at.body === below) {
                layers.push(at.carried);
            }
            if (at.made !== undefined) {
                layers.push(at.made.stamps);
            }
        }
        below = at;
        at = at.parent;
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
export function aroundOf(child, own) {
    const layers = [];
    let base;
    let below = child;
    let at = own ? child : child.parent;
    scan: while (at !== undefined) {
        switch (at.kind) {
            case "block": {
                const content = at.content;
                if (content.kind === "provide" && content.body === below) {
                    for (let index = content.entries.length - 1; index >= 0; index -= 1) {
                        layers.push(content.entries[index]);
                    }
                }
                break;
            }
            case "instance":
                base = at.made.around;
                break scan;
            case "component":
                if (at.body !== below) {
                    base = at.made?.around;
                }
                break scan;
            case "root":
                break scan;
            case "row":
                break;
        }
        below = at;
        at = at.parent;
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
