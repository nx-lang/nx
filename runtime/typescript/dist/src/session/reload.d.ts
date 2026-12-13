/**
 * Hot reload: what a build under a new program takes from the tree of the old one. Ported from
 * Rust's `session/reload.rs`, name for name (add-typescript-hot-reload D2).
 *
 * <para>A reload builds the root again under the new program, and each component instance of that
 * build is matched to at most one instance of the old tree by its reload path (`identity.ts`). A
 * matched instance keeps its whole state when its component's state declaration is unchanged and
 * every kept value fits the new program; otherwise it starts from its initial state, and so does
 * every instance below it. The build lists what started over, for the reload's report.</para>
 *
 * <para>Two declarations are compared by structure, across the two programs: a type names its
 * declarations by their module's identity and their name, never by an index, so nothing here
 * assumes the two programs number anything alike.</para>
 */
import type { NxCanonicalValue } from "../host.js";
import { type NxIrReference, type PreparedDeclaration, type PreparedField, type PreparedType } from "../image.js";
import type { LinkedModule, NxPreparedProgram } from "../link.js";
import type { Engine } from "./engine.js";
import { type ReloadState } from "./identity.js";
import type { At } from "./live.js";
/** How `reload` treats component state. */
export interface NxReloadOptions {
    /** Starts every component instance over, whatever its state declaration. */
    resetAll?: boolean;
}
/** A component instance a reload report names. */
export interface NxReloadEntry {
    /** The component's declared name. */
    component: string;
    /** The identity of the module that declares it. */
    module: string;
    /**
     * The instance's reload path written out: one step for each component instance that encloses
     * it and one for itself, from the root's component down, as `Page#0/TodoList["a"]#0`.
     */
    path: string;
}
/** What a reload started over, and why. */
export interface NxReloadReport {
    /** Whether the reload was asked to reset all: every instance started over, and the lists are empty. */
    all: boolean;
    /** The matched instances that held state and started over because their declaration changed or a value no longer fits. */
    changed: readonly NxReloadEntry[];
    /** The matched instances that held state and started over only because an instance above them did. */
    below: readonly NxReloadEntry[];
    /** The instances of the old tree whose component declares state and that no instance of the new tree took. */
    unmatched: readonly NxReloadEntry[];
}
/** What `reload` returns: the reset batch (or what the sink's `end` gave) and the report. */
export interface NxSessionReloaded<R = Uint8Array> {
    batch: R;
    report: NxReloadReport;
}
/** A declaration of one program: where it is and what it is. */
interface Found {
    readonly key: string;
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
}
/** The comparison of declarations across the old program and the new one. */
export declare class Compare {
    #private;
    readonly old: NxPreparedProgram;
    readonly now: NxPreparedProgram;
    constructor(old: NxPreparedProgram, now: NxPreparedProgram);
    /** Answers one question, and forgets what it assumed on the way when the answer is no. */
    ask(question: () => boolean): boolean;
    types(oldLinked: LinkedModule, old: PreparedType, newLinked: LinkedModule, found: PreparedType): boolean;
    /** Whether two references name the same declaration, by module identity and name, with the same structure. */
    references(oldLinked: LinkedModule, old: NxIrReference, newLinked: LinkedModule, found: NxIrReference): boolean;
    bases(oldLinked: LinkedModule, old: readonly NxIrReference[], newLinked: LinkedModule, found: readonly NxIrReference[]): boolean;
    /** Whether two field lists are the same: names, types and flags, in order, since a record is addressed by index. */
    fields(oldLinked: LinkedModule, old: readonly PreparedField[], newLinked: LinkedModule, found: readonly PreparedField[]): boolean;
    /** Whether the declaration `old.key` names has the same structure in both programs, with every declaration it reaches and every one that extends it. */
    declared(old: Found, found: Found): boolean;
    /** Whether a component's state declaration is unchanged: the same field names, each with a type the same by structure, in any order. */
    state(oldLinked: LinkedModule, old: readonly PreparedField[], newLinked: LinkedModule, found: readonly PreparedField[]): boolean;
    /** The declarations of a program that a value's `$type` may name: every record and union case shape of that name, and every component or union declared with it. */
    static named(program: NxPreparedProgram, name: string): Found[];
    /** Whether the declarations a `$type` stands for are the same in both programs. A name neither program declares is not the same. */
    name(name: string): boolean;
    /**
     * The part of the value check that needs no evaluation: a kept value holds no function, handler,
     * markup or component descriptor, which name the old program, and every record it holds is
     * declared the same in both programs. A union case is a string here, as it is to a host (D11).
     */
    value(value: NxCanonicalValue): boolean;
}
/** Whether `error` is a boundary's refusal of a value, which says the value no longer fits its field; any other error, a limit among them, says nothing of it. */
export declare function refusedByType(error: unknown): boolean;
/** What the build of a reload holds: the state of the old tree by reload path, where each instance it has started stands, and what it found started over. */
export declare class Build {
    #private;
    readonly compare: Compare;
    /** `linkedOf` gives the old program's linked module by its index, as the old engine numbers them. */
    constructor(old: NxPreparedProgram, now: NxPreparedProgram, states: readonly ReloadState[], linkedOf: (module: number) => LinkedModule);
    /** The lists of the report, once the build is done. */
    report(): NxReloadReport;
    /**
     * The state component instance or level `id` starts with: the old tree's instance's at its reload path
     * when its declaration is unchanged, its values fit the new program and no instance above it
     * started over, and `initial` otherwise. Throws when a kept value cannot be checked against its
     * new type for another reason than the type refusing it, as when the check reaches a limit.
     */
    stateOf(engine: Engine, id: At, initial: readonly NxCanonicalValue[]): readonly NxCanonicalValue[];
}
export {};
