/**
 * The meter: every costed event of the engine, reported with its source site.
 *
 * <para>The engine calls one hook for each event. Every hook spends fuel, in every build. What
 * counts the event by site stands behind the constant `METERED`, which the package build defines
 * as `false` for the `session` entry and `true` for `session/metered`, so the build a client ships
 * holds the fuel subtraction and its check and nothing else: no table of sites and no report.</para>
 */
/** The kinds of site, in the order a report sorts them. */
export declare const SiteKind: {
    readonly template: 0;
    readonly hole: 1;
    readonly node: 2;
    readonly component: 3;
    readonly function: 4;
    readonly value: 5;
};
export type SiteKind = (typeof SiteKind)[keyof typeof SiteKind];
declare const siteKindNames: readonly ["template", "hole", "node", "component", "function", "value"];
/** The events, in the order a report lists a site's counts. */
export declare const MeterEvent: {
    readonly instantiation: 0;
    readonly holeRun: 1;
    readonly derivedRun: 2;
    readonly component: 3;
    readonly call: 4;
    readonly iteration: 5;
    readonly key: 6;
    readonly handlerRun: 7;
};
export type MeterEvent = (typeof MeterEvent)[keyof typeof MeterEvent];
/**
 * Where an event happened: a module by its index in link order, the kind of site, and `index`,
 * which is a template of the module's templates section, a node of its node table or one of its
 * declarations. A hole is named by its template and its index in the template's hole list.
 */
export interface Site {
    readonly module: number;
    readonly kind: SiteKind;
    readonly index: number;
    readonly hole: number;
}
/** The site of a call's start, and the one every hook takes in the build that counts nothing. */
export declare const NO_SITE: Site;
export declare function site(module: number, kind: SiteKind, index: number): Site;
export declare function holeSite(module: number, template: number, hole: number): Site;
/** One site of a report, with a member for each event it counted. */
export interface NxMeterSite {
    readonly module: string;
    readonly kind: (typeof siteKindNames)[number];
    readonly template?: number;
    readonly hole?: number;
    readonly node?: number;
    readonly name?: string;
    readonly instantiation?: number;
    readonly holeRun?: number;
    readonly derivedRun?: number;
    readonly component?: number;
    readonly call?: number;
    readonly iteration?: number;
    readonly key?: number;
    readonly handlerRun?: number;
}
/**
 * What one call of the engine ran, by source site, and what it wrote, in the form the render-once
 * records hold (`specs/value-stream/README.md`, *Meter reports*). It holds no time.
 */
export interface NxMeterReport {
    sites?: NxMeterSite[];
    flushes?: {
        ops: number;
        cells: number;
    }[];
}
/** How a report names a module and a declaration of it. */
export interface SiteNames {
    identity(module: number): string;
    declaration(module: number, index: number): string;
}
/**
 * The fuel of one call, and in the metered build its counts by site.
 */
export declare class Meter {
    #private;
    constructor(maxFuel: number);
    /** Starts a call: its whole fuel, under `maxFuel`. The counts by site stay until they are taken. */
    begin(maxFuel: number): void;
    /** The counts by site as they are now, for a call that may fail; `undefined` in the guarded build. */
    saveCounts(): unknown;
    /**
     * The sites of what was counted since {@link saveCounts} gave `saved`, as {@link report} gives
     * them: what a call that failed charged before it failed. The guarded build has none.
     */
    sitesSince(saved: unknown, names: SiteNames): NxMeterSite[];
    /** Puts back the counts {@link saveCounts} gave: a call that failed counted nothing. */
    restoreCounts(saved: unknown): void;
    /** Forgets the counts by site. */
    clearCounts(): void;
    /** Makes `at` the site of the computation running, and returns the one it replaces. */
    enter(at: Site): Site;
    get site(): Site;
    /** The fuel the call has spent. A charge that was refused is not counted. */
    get spent(): number;
    instantiation(at: Site): void;
    holeRun(at: Site): void;
    derivedRun(at: Site): void;
    component(at: Site): void;
    call(at: Site): void;
    iteration(at: Site): void;
    /** A key matched: `units` of fuel, and one event. */
    key(at: Site, units: number): void;
    handlerRun(at: Site): void;
    /**
     * The report of a call that returned, which wrote a batch of `ops` ops and `cells` cells. Sites
     * are sorted by module in link order, then kind, index, hole and name; a site of a declaration
     * is named and sorts by its name. The guarded build reports nothing.
     */
    report(names: SiteNames, ops: number, cells: number): NxMeterReport | undefined;
}
/** Orders two strings by their code points, which is the order of their UTF-8 bytes. */
export declare function compareCodePoints(left: string, right: string): number;
export {};
