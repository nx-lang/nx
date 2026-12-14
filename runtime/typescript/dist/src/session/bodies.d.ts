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
import { type EvalContext } from "../evaluate.js";
import type { NxCanonicalValue, NxHostRecord } from "../host.js";
import { type PreparedDeclaration } from "../image.js";
import type { LinkedModule } from "../link.js";
import { type Engine, type PlainInfo, type PropHoles } from "./engine.js";
import type { FieldRef } from "./live.js";
import { type Site } from "./meter.js";
interface Common {
    /** The module the body's nodes belong to, in link order. */
    readonly module: number;
    /** The node the body is of, or `NX_IR_NONE` for one that is of a declaration. */
    readonly node: number;
    /** The sites the engine charged one hole run at for this body, in the order it charged them. */
    readonly sites: readonly Site[];
}
/** One computation the engine asks for. */
export type Body = Common & (
/** The branch an `if` or an `if is` takes: the branch's node, or `undefined` for none. */
{
    readonly what: "condition";
}
/** The items a loop runs over, whether they are a list, and each item's key when the loop has one. */
 | {
    readonly what: "items";
}
/** A sequence or a provide scope, whose own run evaluates nothing: its elements, overrides and body are bodies of their own. */
 | {
    readonly what: "block";
}
/** The `$env` entry override `index` of a provide gives. */
 | {
    readonly what: "override";
    readonly index: number;
}
/** The value of a node: a value or items hole's expression, a branch, a loop body, a sequence element, a component's or the root's body. */
 | {
    readonly what: "leaf";
}
/** The markup of an `envContent` node. */
 | {
    readonly what: "content";
}
/**
 * The value of a value entry's node, evaluated as ordinary evaluation evaluates it, with the
 * branch each `if` and `ifIs` on the way to the value takes pushed on `branches`.
 */
 | {
    readonly what: "entry";
    readonly branches: number[];
}
/** A default hole: the declared default of `field`, or the field as the whole `construction` gives it. */
 | {
    readonly what: "default";
    readonly field: FieldRef;
    readonly default: number | undefined;
    readonly construction: number;
}
/** The spreads of one stream node with the properties and defaults of the fields a bag can set. */
 | {
    readonly what: "group";
    readonly info: Extract<PlainInfo, {
        kind: "group";
    }>;
    readonly template: number;
    readonly construction: number;
}
/** One hole of a component's template node: a prop's value, its default, or an emit's handler. */
 | {
    readonly what: "prop";
    readonly holes: PropHoles;
    readonly index: number;
    readonly construction: number;
    readonly target: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
    };
}
/** The literals and child constructions of a component's template node. */
 | {
    readonly what: "fixed";
    readonly nodes: readonly number[];
}
/** A component's props taken as one descriptor: its construction, evaluated as ordinary evaluation evaluates it. */
 | {
    readonly what: "props";
}
/** A component's state from its defaults, over its props. */
 | {
    readonly what: "state";
    readonly component: PreparedDeclaration;
}
/** The root function's parameters, bound to the host's arguments by name, a default evaluated for one left out. */
 | {
    readonly what: "arguments";
    readonly function: PreparedDeclaration;
    readonly arguments: NxHostRecord;
}
/** The parameters of a realized item's function, bound to values by position, a default evaluated for one left out. */
 | {
    readonly what: "parameters";
    readonly function: PreparedDeclaration;
    readonly values: readonly (NxCanonicalValue | undefined)[];
});
/**
 * What the `items` body gives. The items of a range are not held: each is made when its row is
 * built, so a loop over a long range costs its rows and not its length.
 */
export interface Looped {
    readonly count: number;
    item(position: number): NxCanonicalValue;
    readonly listed: boolean;
    readonly keys: NxCanonicalValue[] | undefined;
}
/** How the engine runs a body. */
export interface HoleBodies {
    /**
     * Runs `body`. `context` is how it reads its scope's props, state, arguments and locals (the
     * frame), and through its evaluation the environment of its place; calls, iterations and derived
     * evaluations are reported to `engine`.
     */
    run(body: Body, context: EvalContext, engine: Engine): unknown;
}
/**
 * Normalizes a hole's value at its declared field, as the construction's normalization would. Under
 * a loop or a sequence the value is some of the field's items.
 */
export declare function normalized(engine: Engine, at: FieldRef, items: boolean, value: NxCanonicalValue): NxCanonicalValue;
/**
 * A prop's value from the values of its parts: the items of the content placed in order and bound
 * as content is, or the one value a property gave, normalized at the prop.
 */
export declare function finishProp(engine: Engine, at: FieldRef, content: boolean, values: readonly NxCanonicalValue[]): NxCanonicalValue;
/** The implementation over the IR evaluator. */
export declare const irBodies: HoleBodies;
export {};
