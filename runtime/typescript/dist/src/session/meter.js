/**
 * The meter: every costed event of the engine, reported with its source site.
 *
 * <para>The engine calls one hook for each event. Every hook spends fuel, in every build. What
 * counts the event by site stands behind the constant `METERED`, which the package build defines
 * as `false` for the `session` entry and `true` for `session/metered`, so the build a client ships
 * holds the fuel subtraction and its check and nothing else: no table of sites and no report.</para>
 */
import { failLimit } from "../image.js";
const metered = typeof METERED === "undefined" ? true : METERED;
/** The kinds of site, in the order a report sorts them. */
export const SiteKind = { template: 0, hole: 1, node: 2, component: 3, function: 4, value: 5 };
const siteKindNames = ["template", "hole", "node", "component", "function", "value"];
/** The events, in the order a report lists a site's counts. */
export const MeterEvent = {
    instantiation: 0, holeRun: 1, derivedRun: 2, component: 3, call: 4, iteration: 5, key: 6, handlerRun: 7,
};
const eventNames = ["instantiation", "holeRun", "derivedRun", "component", "call", "iteration", "key", "handlerRun"];
/** The site of a call's start, and the one every hook takes in the build that counts nothing. */
export const NO_SITE = { module: 0, kind: SiteKind.value, index: 0, hole: 0 };
export function site(module, kind, index) {
    return { module, kind, index, hole: 0 };
}
export function holeSite(module, template, hole) {
    return { module, kind: SiteKind.hole, index: template, hole };
}
/**
 * The fuel of one call, and in the metered build its counts by site.
 */
export class Meter {
    #limit;
    #left;
    /** The counts by site; `undefined` in the guarded build, which has no such table. */
    #counts;
    /** The site of the computation running: where a loop iteration outside any function is counted. */
    #site = NO_SITE;
    constructor(maxFuel) {
        this.#limit = maxFuel;
        this.#left = maxFuel;
        this.#counts = metered ? new Map() : undefined;
    }
    /** Starts a call: its whole fuel, under `maxFuel`. The counts by site stay until they are taken. */
    begin(maxFuel) {
        this.#limit = maxFuel;
        this.#left = maxFuel;
        this.#site = NO_SITE;
    }
    /** The counts by site as they are now, for a call that may fail; `undefined` in the guarded build. */
    saveCounts() {
        if (!metered) {
            return undefined;
        }
        const saved = new Map();
        for (const [key, held] of this.#counts) {
            saved.set(key, { ...held });
        }
        return saved;
    }
    /**
     * The sites of what was counted since {@link saveCounts} gave `saved`, as {@link report} gives
     * them: what a call that failed charged before it failed. The guarded build has none.
     */
    sitesSince(saved, names) {
        return metered ? sitesSince(this.#counts, saved, names) : [];
    }
    /** Puts back the counts {@link saveCounts} gave: a call that failed counted nothing. */
    restoreCounts(saved) {
        if (metered) {
            const counts = this.#counts;
            counts.clear();
            for (const [key, held] of saved) {
                counts.set(key, held);
            }
        }
    }
    /** Forgets the counts by site. */
    clearCounts() {
        this.#counts?.clear();
    }
    /** Makes `at` the site of the computation running, and returns the one it replaces. */
    enter(at) {
        const outer = this.#site;
        this.#site = at;
        return outer;
    }
    get site() {
        return this.#site;
    }
    /** The fuel the call has spent. A charge that was refused is not counted. */
    get spent() {
        return this.#limit - this.#left;
    }
    #spend(units) {
        if (units > this.#left) {
            this.#left = 0;
            failLimit({ name: "maxFuel", value: this.#limit }, `The call ran out of fuel: it made more than the ${this.#limit} costed events maxFuel allows.`);
        }
        this.#left -= units;
    }
    instantiation(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.instantiation);
        }
    }
    holeRun(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.holeRun);
        }
    }
    derivedRun(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.derivedRun);
        }
    }
    component(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.component);
        }
    }
    call(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.call);
        }
    }
    iteration(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.iteration);
        }
    }
    /** A key matched: `units` of fuel, and one event. */
    key(at, units) {
        this.#spend(units);
        if (metered) {
            count(this.#counts, at, MeterEvent.key);
        }
    }
    handlerRun(at) {
        this.#spend(1);
        if (metered) {
            count(this.#counts, at, MeterEvent.handlerRun);
        }
    }
    /**
     * The report of a call that returned, which wrote a batch of `ops` ops and `cells` cells. Sites
     * are sorted by module in link order, then kind, index, hole and name; a site of a declaration
     * is named and sorts by its name. The guarded build reports nothing.
     */
    report(names, ops, cells) {
        return metered ? reportOf(this.#counts, names, ops, cells) : undefined;
    }
}
/** Counts one event at a site. Only the metered build calls it, so only that build holds it. */
function count(counts, at, event) {
    const key = `${at.module},${at.kind},${at.index},${at.hole},${event}`;
    const held = counts.get(key);
    if (held === undefined) {
        counts.set(key, { site: at, event, count: 1 });
    }
    else {
        held.count += 1;
    }
}
/** The sites of what `counts` counted past `before`. */
function sitesSince(counts, before, names) {
    const since = new Map();
    for (const [key, held] of counts) {
        const count = held.count - (before.get(key)?.count ?? 0);
        if (count > 0) {
            since.set(key, { site: held.site, event: held.event, count });
        }
    }
    return reportOf(since, names, 0, 0).sites ?? [];
}
function reportOf(counts, names, ops, cells) {
    const lines = Array.from(counts.values(), ({ site: at, event, count }) => {
        const declared = at.kind >= SiteKind.component;
        return {
            module: at.module,
            kind: at.kind,
            index: declared ? 0 : at.index,
            hole: at.hole,
            name: declared ? names.declaration(at.module, at.index) : undefined,
            event,
            count,
        };
    });
    const text = (name) => name ?? "";
    lines.sort((left, right) => left.module - right.module
        || left.kind - right.kind
        || left.index - right.index
        || left.hole - right.hole
        // Rust orders `None` before `Some`, and names by their UTF-8 bytes, which is code point order.
        || Number(left.name !== undefined) - Number(right.name !== undefined)
        || compareCodePoints(text(left.name), text(right.name))
        || left.event - right.event);
    const sites = [];
    let previous;
    let current;
    for (const line of lines) {
        const same = previous !== undefined
            && previous.module === line.module && previous.kind === line.kind && previous.index === line.index
            && previous.hole === line.hole && previous.name === line.name;
        if (!same) {
            current = { module: names.identity(line.module), kind: siteKindNames[line.kind] };
            if (line.name !== undefined) {
                current.name = line.name;
            }
            else if (line.kind === SiteKind.node) {
                current.node = line.index;
            }
            else if (line.kind === SiteKind.hole) {
                current.template = line.index;
                current.hole = line.hole;
            }
            else {
                current.template = line.index;
            }
            sites.push(current);
        }
        current[eventNames[line.event]] = line.count;
        previous = line;
    }
    return { sites, flushes: [{ ops, cells }] };
}
/** Orders two strings by their code points, which is the order of their UTF-8 bytes. */
export function compareCodePoints(left, right) {
    const length = Math.min(left.length, right.length);
    for (let index = 0; index < length; index += 1) {
        const a = left.charCodeAt(index);
        const b = right.charCodeAt(index);
        if (a !== b) {
            // A surrogate sorts after every other unit of the basic plane in code point order.
            const high = (unit) => (unit >= 0xd800 && unit <= 0xdfff ? unit + 0x2000 : unit >= 0xe000 ? unit - 0x800 : unit);
            return high(a) - high(b);
        }
    }
    return left.length - right.length;
}
