/**
 * The template engine: what a program gives every build (the class of each node, the stream
 * template each template node derives to and how its holes are filled), and what one build holds
 * while it runs, as the Rust session's `engine.rs` has them.
 *
 * <para>The engine runs the evaluator with itself attached. A construction that is the root of a
 * stream template, or of an authored component, then yields a fragment and evaluates nothing.
 * Placing a fragment instantiates its template in the live tree (`live.ts`): one computation for
 * each hole, run over the frame of the scope that made the fragment and in the environment of the
 * place. An authored component is replaced by what its body places. What is placed is written as
 * symbolic ops, children before parents, which `encode.ts` turns into a batch. The build is in
 * `place.ts`.</para>
 */
import { type EnvironmentTrack } from "../environment.js";
import { NxFragment, evalNode, type EngineHooks, type EvalContext, type Evaluation } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import { type NxIrImage, type NxPreparedModule, type PreparedDeclaration } from "../image.js";
import type { LinkedModule, NxPreparedProgram } from "../link.js";
import type { Body, HoleBodies } from "./bodies.js";
import { type IrTemplate, type StreamTemplate } from "./derive.js";
import type { SOp } from "./encode.js";
import { type FieldRef, type ScopeRef } from "./live.js";
import { Meter, type Site } from "./meter.js";
import type { SessionLimits } from "./options.js";
import { Schema, type Declared } from "./schema.js";
import { NodeRuns, Tables } from "./tables.js";
export declare function internal(message: string): never;
/** What the engine does with a node when the evaluator reaches it. */
export declare const Class: {
    /** Ordinary evaluation. */
    readonly plain: 0;
    /** A construction that yields a fragment. */
    readonly lazy: 1;
    /** The expression of a value or items hole on a stream node: one hole run at the hole's site. */
    readonly hole: 2;
    /** A nested block position: one hole run at the node's own site. */
    readonly block: 3;
};
/** The class of every node of one module, and for a lazy node its template and template node. */
interface ClassTable {
    readonly kind: Uint8Array;
    readonly template: Uint32Array;
    readonly tnode: Uint32Array;
}
/** One entry of a content list as a template lays it out: one item, or the items of the stream hole with this index. */
export type Entry = number | "one";
/** Where a stream hole's value comes from. */
export type Src = 
/** A value or items hole: a block position at the IR hole's node. */
{
    readonly kind: "block";
    readonly hole: number;
    readonly node: number;
}
/** An authored component: template node `tnode`, whose construction is `node`. */
 | {
    readonly kind: "component";
    readonly tnode: number;
    readonly node: number;
}
/** An inline record that holds a hole, evaluated whole. */
 | {
    readonly kind: "inline";
    readonly node: number;
}
/** What one of the instance's plain computations gives: a default, or field `at` of a spread group. */
 | {
    readonly kind: "plain";
    readonly plain: number;
    readonly at: number;
};
/** What the engine reads of one stream hole when it fills it. */
export interface HoleInfo {
    readonly hint: Declared;
    /** Whether the field is an element's content, whose value is always a list. */
    readonly wraps: boolean;
    /** Whether the hole gives the items of a content list. */
    readonly layout: boolean;
    /** The declared field the hole's value is normalized at, for a node that is not an element. */
    readonly field: FieldRef | undefined;
    readonly src: Src;
}
/** One field a spread group gives. */
export interface GroupField {
    readonly name: string;
    readonly field: FieldRef | undefined;
    /** The conditional default, evaluated when no bag and no property set the field: its hole and its node. */
    readonly default: {
        readonly hole: number;
        readonly node: number | undefined;
    } | undefined;
}
/** A computation of a stream node that is no block position. */
export type PlainInfo = 
/** A default hole: the declared default, evaluated in the declaration's frame. */
{
    readonly kind: "default";
    readonly hole: number;
    readonly node: number | undefined;
    readonly field: FieldRef;
    readonly construction: number;
}
/**
 * The spreads of one stream node, with the plain properties and conditional defaults of the
 * fields a bag can set, evaluated in the order the properties were written. Each entry is the
 * field of the group it sets, or `undefined` for a spread, and its node.
 */
 | {
    readonly kind: "group";
    readonly hole: number;
    entries: (readonly [number | undefined, number])[];
    readonly fields: GroupField[];
};
/** A stream template with what the engine needs to instantiate it. */
export interface StreamInfo {
    readonly template: StreamTemplate;
    /** The namespace context each stream node gives the content placed in it. */
    readonly childNs: number[];
    readonly holes: HoleInfo[];
    readonly plain: PlainInfo[];
    /** The lowest IR hole each stream hole's source names. */
    readonly first: number[];
    readonly addressable: number;
}
/** What a lazy node derives to: a stream template, or an authored component whose body's output goes in its place. */
export type Stream = StreamInfo | "component";
/** The computations of a component's template node, when each prop is its own. */
export interface PropHoles {
    /** The node's first hole in the IR template's hole list. */
    readonly first: number;
    readonly holes: PropHole[];
    /** The nodes of the template node's static entries and of its child constructions. */
    readonly fixed: number[];
    /** What gives each prop its value, in content order: a hole by its offset, or a fixed node by its index. */
    readonly props: PropParts[];
    /** The hole that gives each emit its handler. */
    readonly emits: (number | undefined)[];
}
export interface PropHole {
    /** The hole's expression, or `NX_IR_NONE` for the default of a declaration in a linked module. */
    readonly node: number;
    readonly default: boolean;
    /** For a default, whether it reads a prop declared before it: it then runs over the props. */
    readonly reads: boolean;
    readonly target: {
        readonly prop: number;
    } | {
        readonly emit: number;
    };
}
export interface PropParts {
    readonly parts: ({
        readonly hole: number;
    } | {
        readonly fixed: number;
    })[];
    /** Whether the parts are the items of the construction's content. */
    readonly content: boolean;
}
/** The one hole whose computation gives a prop its whole value. */
export declare function onlyHole(parts: PropParts): number | undefined;
/** The key of a derivation: the module, the template, the template node at its root and the namespace context. */
export declare function streamKey(module: number, template: number, tnode: number, ns: number): string;
/**
 * What the engine reads of a program whatever it renders: its modules in link order, its schema,
 * the class of every node and every template derived in the HTML namespace.
 */
export declare class Statics {
    #private;
    readonly program: NxPreparedProgram;
    readonly order: NxPreparedModule[];
    readonly linked: LinkedModule[];
    readonly schema: Schema;
    readonly streams: Map<string, Stream>;
    /** How each component template node gives its props. */
    readonly props: Map<string, PropHoles | "whole">;
    /** The authored component each name stands for: the entry module's, or the first linked module's that declares one. */
    readonly components: Map<string, {
        linked: LinkedModule;
        declaration: PreparedDeclaration;
    } | undefined>;
    constructor(program: NxPreparedProgram);
    /** The index of a linked module in link order. */
    index(linked: LinkedModule): number;
    classes(linked: LinkedModule): ClassTable;
    classOf(module: number, node: number): number;
    template(module: number, template: number): IrTemplate | undefined;
    shapes(module: number): [string, string[]][];
    captures(linked: LinkedModule, node: number): boolean;
    slots(linked: LinkedModule, node: number): readonly number[];
}
/** The statics of a program, built on its first render. A program with an image that has no templates section is refused. */
export declare function statics(program: NxPreparedProgram): Statics;
/** The block positions a node holds: its branches, its loop body, its elements or its provide body. */
export declare function nested(image: NxIrImage, index: number): number[];
interface Flags {
    captured: boolean;
    madeData: boolean;
    madeScoped: boolean;
}
/** One render: the evaluator's hooks, and what the build writes. */
export declare class Engine implements EngineHooks {
    #private;
    readonly program: NxPreparedProgram;
    readonly limits: SessionLimits;
    readonly evaluation: Evaluation;
    readonly bodies: HoleBodies;
    forcing: number;
    readonly statics: Statics;
    readonly meter: Meter;
    /** The namespace context of the instantiation whose nodes are being evaluated. */
    keyNs: number;
    /** The scope of the computation running. */
    current: ScopeRef | undefined;
    /** Whether the evaluation under way made a fragment or a handler that captures the overrides around it, data, or anything that belongs to its scope. */
    readonly flags: Flags;
    readonly runs: NodeRuns;
    readonly tables: Tables<unknown>;
    readonly ops: SOp[];
    liveNodes: number;
    /**
     * Whether the output already holds more nodes than `maxLiveNodes` allows. Nothing a first build
     * does takes a node away, so the call can only fail from here on: at the event the fuel runs out
     * at, at an error of the program, or at the end with `maxLiveNodes`. The build goes on as before,
     * with every evaluation and every charge, so that it fails as the Rust runtime does, and keeps
     * nothing more of what it builds: what it holds stops growing at the limit, whatever the fuel.
     */
    pastLiveNodes: boolean;
    constructor(program: NxPreparedProgram, limits: SessionLimits, evaluation: Evaluation, bodies: HoleBodies);
    get schema(): Schema;
    /** Counts `count` more live nodes. Past `maxLiveNodes` the build keeps no output: see {@link pastLiveNodes}. */
    count(count: number): void;
    /** Adds an op to the batch, unless the build keeps no output. */
    emit(op: SOp): void;
    elementType(ns: number, tag: string): number;
    elementField(key: number, name: string): number;
    module(linked: LinkedModule): number;
    intercept(index: number, context: EvalContext): NxCanonicalValue | undefined;
    /**
     * An `envContent` node: one hole run at the node's own site, and then its body, which is the
     * root of a template of its own and so yields a fragment. Inside a forced fragment it is what
     * ordinary evaluation makes of it, a markup formula, and no event.
     */
    content(context: EvalContext, nodeIndex: number, body: number): NxCanonicalValue;
    call(_context: EvalContext, _nodeIndex: number, linked: LinkedModule, declaration: PreparedDeclaration): unknown;
    leave(outer: unknown): void;
    iteration(_context: EvalContext, _nodeIndex: number): void;
    derived<T>(_context: EvalContext, linked: LinkedModule, declaration: PreparedDeclaration, work: () => T): T;
    madeHandler(_capturesOverrides: boolean): void;
    /**
     * A fragment evaluated as ordinary evaluation evaluates its construction. Markup is evaluated in
     * the environment of the operation that forces it, with the overrides stamped on it since
     * inside, as a markup formula is run; data is evaluated in the environment it was made in.
     * Either way the stamps go on the result, and a handler made on the way captures the overrides
     * the fragment was made under.
     */
    forced(context: EvalContext, fragment: NxFragment): NxCanonicalValue;
    /** Runs `work` in the environment `environment` names, with the kept results found valid for that place. */
    inEnvironment<T>(context: EvalContext, node: number, environment: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[], work: () => T): T;
    takeKept(evaluation: Evaluation, key: unknown, start: number): {
        value: NxCanonicalValue;
    } | undefined;
    beginDerived(): unknown;
    endDerived(mark: unknown, evaluation: Evaluation, key: unknown, _start: number, value: NxCanonicalValue, track: EnvironmentTrack, passed: number | undefined): boolean;
    /** What the node `(template, tnode)` of module `module` derives to in the namespace context `ns`. */
    stream(module: number, template: number, tnode: number, ns: number): Stream;
    /** How the component template node `tnode` of template `template`, whose construction is `node`, gives its props. */
    propsOf(linked: LinkedModule, template: number, tnode: number, node: number): PropHoles | "whole";
    /** Charges one hole run at each of a body's sites, and runs it. */
    body(body: Body, context: EvalContext): unknown;
    /**
     * Runs `work` as a computation of `scope` in `environment`, at `at`, over a copy of the scope's
     * frame.
     */
    run<T>(where: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
        readonly node: number;
    }, scope: ScopeRef, environment: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[], at: Site | undefined, ns: number, work: (context: EvalContext) => T): T;
    /** Runs `work` as no computation: what it makes belongs to no scope. */
    outside<T>(work: () => T): T;
}
/** The frame of a scope: each slot the scope binds, as a frame a computation may write to. */
export declare function frameOf(scope: ScopeRef): NxCanonicalValue[];
/**
 * Whether two values are the same as a host would see them written: `-0` distinct from `0`, and a
 * NaN the same as nothing.
 */
export declare function sameWritten(left: unknown, right: unknown): boolean;
export { evalNode };
