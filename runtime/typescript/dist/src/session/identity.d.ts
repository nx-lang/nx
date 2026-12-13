/**
 * Identity paths: where a component instance stands in the live tree, in terms a second build of
 * the same output gives the same instance. A build that starts over carries state from one tree to
 * the next by them. Ported from Rust's `session/identity.rs`.
 *
 * <para>Reload paths are here too: where a component instance stands among the instances of its
 * component, in terms that hold across two programs. A reload carries state from the old program's
 * tree to the new one's by them.</para>
 */
import type { NxCanonicalValue } from "../host.js";
import type { LinkedModule } from "../link.js";
import { type At, type Id, type Live } from "./live.js";
/** One step of an identity path, from the root down. */
export type Step = 
/** A block, by its node: a branch, an element of a sequence, the body of a loop, a provide or a component. */
{
    readonly kind: "node";
    readonly module: number;
    readonly node: number;
}
/** A row, by its position, or by its key when the loop has one. */
 | {
    readonly kind: "row";
    readonly index: number;
} | {
    readonly kind: "keyed";
    readonly key: string;
}
/** A hole of a template instance, by its stream index. */
 | {
    readonly kind: "hole";
    readonly hole: number;
}
/**
 * An item of a leaf, by its position; for something data holds, the data by value and which of
 * the things placed for it this is; for a fragment, the scope that made it, by that scope's own
 * path. A fragment of the same template made by another scope is another item, as it is to a
 * flush, which keeps an instance only for a fragment of its scope.
 */
 | {
    readonly kind: "item";
    readonly index: number;
    readonly data: string | undefined;
    readonly ordinal: number;
    readonly creator: readonly Step[] | undefined;
}
/** A template instance, by its template node. */
 | {
    readonly kind: "instance";
    readonly module: number;
    readonly template: number;
    readonly tnode: number;
}
/** A component instance, by its declaration. */
 | {
    readonly kind: "component";
    readonly module: number;
    readonly index: number;
}
/** A realized item, by its element's stream node, its template field and its key. */
 | {
    readonly kind: "realized";
    readonly tnode: number;
    readonly template: number;
    readonly key: string;
};
/** The item of a leaf being placed: the leaf, the item's position and value, and how many instances it has placed so far. */
export interface Placing {
    readonly leaf: Id;
    readonly index: number;
    readonly value: NxCanonicalValue;
    next: number;
}
/** The index of a linked module in the program's link order, which a path names a module by. */
export type ModuleIndex = (linked: LinkedModule) => number;
/**
 * A string as Rust's `{:?}` writes it: in double quotes, with `"`, `\` and the common control
 * characters escaped by a letter and any other control character as `\u{hex}`.
 */
export declare function quoted(text: string): string;
/**
 * A value as an identity path tells data apart: what a host would see written, with a fragment by
 * the template node it constructs and its captures.
 *
 * <para>A number that is an integer is written in decimal and any other by the bits of its
 * double, as Rust writes an `int` and a `float`. This runtime holds both as a number, so a float
 * that holds an integer is written as the integer is.</para>
 */
export declare function signature(value: NxCanonicalValue | undefined, moduleOf: ModuleIndex): string;
/**
 * The identity path of slot `id`. `placing` is the items being placed, innermost last, for a slot
 * whose leaf does not hold its item yet.
 */
export declare function pathOf(live: Live, id: Id, placing: readonly Placing[], moduleOf: ModuleIndex): Step[];
/** The identity path of `at`, a slot's own part or one of its levels: a level's is the path its placement slot had (D10). */
export declare function pathAt(live: Live, at: At, placing: readonly Placing[], moduleOf: ModuleIndex): Step[];
/** An identity path written out, as Rust's `{:?}` writes its steps: two paths are the same when their texts are. */
export declare function writtenPath(path: readonly Step[]): string;
/** A component instance or a level with its identity path and its state. */
export interface PathState {
    readonly id: At;
    readonly path: readonly Step[];
    readonly state: readonly NxCanonicalValue[];
}
/** The state of every component instance, by its identity path written out. */
export declare function states(live: Live, moduleOf: ModuleIndex): Map<string, PathState>;
/**
 * The state of every component instance as the model tells instances apart: each identity path
 * written out, in the order of the texts, with the state values there as {@link signature} writes
 * them. Two sessions that hold the same instances with the same state give the same entries, and
 * so does the Rust session's `states`.
 */
export declare function statesWritten(live: Live, moduleOf: ModuleIndex): [string, string[]][];
/** One step of a reload path: a component instance among the instances of its component under the instance that encloses it. */
export interface ReloadStep {
    /** The identity of the module that declares the component, and its declared name. */
    readonly module: string;
    readonly name: string;
    /** The keys of every keyed row between the enclosing instance and this one, outermost first, each as {@link signature} writes it. */
    readonly keys: readonly string[];
    /** How many instances of the same component with the same keys come before it under the same enclosing instance, in tree order. */
    readonly ordinal: number;
}
/**
 * A reload path: from the root, one step for each component instance that encloses an instance,
 * and one for the instance itself. It names no program index, so it matches an instance of one
 * program with an instance of another.
 */
export type ReloadPath = readonly ReloadStep[];
/** The next ordinal of each kind of instance under one enclosing instance: a kind is a component, by its module's identity and its name, and the keys. */
export declare class Ordinals {
    #private;
    /** The step of the next instance of a component with these keys. */
    step(module: string, name: string, keys: readonly string[]): ReloadStep;
}
/**
 * A reload path written out, as a reload's report gives it: each step as the component's name,
 * then its keys, if any, in brackets, comma-separated and outermost first, then `#` and the
 * ordinal, with the steps joined by `/`: `Page#0/TodoList["a"]#0`. A name is written
 * `module::Name` where `qualified` says more than one module declares it.
 */
export declare function writtenReloadPath(path: ReloadPath, qualified: (name: string) => boolean): string;
/** A component instance as a reload finds it in the old tree: its reload path, its declaration, and its state in the declaration's order. */
export interface ReloadState {
    /** The component instance or the level. */
    readonly id: At;
    readonly path: ReloadPath;
    readonly module: number;
    readonly index: number;
    readonly state: readonly NxCanonicalValue[];
}
/** Every component instance, in tree order, with its reload path and its state. */
export declare function reloadStates(live: Live, moduleOf: ModuleIndex): ReloadState[];
/**
 * The component instance or level that encloses `id`, a level or an own part, if any, and the keys
 * of every keyed row between the two, outermost first. A level encloses the next level of its slot
 * and the slot's own part.
 */
export declare function enclosingInstance(live: Live, id: At, moduleOf: ModuleIndex): readonly [At | undefined, string[]];
