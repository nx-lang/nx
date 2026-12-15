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
import { type DerivedSource, type EnvironmentTrack, type KeptInput, type NxEnvironment } from "../environment.js";
import { NxFragment, evalNode, type EngineHooks, type EvalContext, type Evaluation } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import { NxIrRuntimeError, type NxIrImage, type NxPreparedModule, type PreparedDeclaration } from "../image.js";
import type { LinkedModule, NxPreparedProgram } from "../link.js";
import type { Body, HoleBodies } from "./bodies.js";
import { type IrTemplate, type StreamTemplate } from "./derive.js";
import type { SOp } from "./commit.js";
import { Live, type At, type CellRef, type Comp, type FieldRef, type Held, type LevelInfo, type Placed, type ScopeRef } from "./live.js";
import { Meter, type Site } from "./meter.js";
import type { SessionLimits } from "./options.js";
import { Schema, type Declared } from "./schema.js";
import { INEXACT, type ExactCondition, type ExactRead } from "./static-reads.js";
import { Journaled, type CompRef } from "./journal.js";
import type { Placing } from "./identity.js";
import { type VariantId } from "./kept.js";
import type { Build } from "./reload.js";
/** What a computation read: the cells, its direct inputs of the environment, and what it made that holds its place. */
export interface Reads {
    readonly cells: readonly CellRef[];
    readonly inputs: readonly KeptInput[];
    readonly overridden: boolean;
    readonly captured: boolean;
}
/**
 * The check of the values the engine makes with no run, against the run (`Engine.checked`), and
 * how often {@link Engine.heldFragment} took its branch under kept results: in the metered build,
 * for the package's tests, which turn `on` and read the counts. Process-wide.
 */
export declare const shortcutCheck: {
    /** Whether each value made with no run is made again by the run and compared. */
    on: boolean;
    /** Held fragments and exact props compared. */
    fragments: number;
    props: number;
    /** Exact props whose value normalizing to the prop's type made another value than the one read. */
    propsNormalized: number;
    /** Held fragments made while kept results stood: of markup under `$env` entries, forgetting them, of data. */
    kept: number;
    keptPlaced: number;
    keptForgot: number;
    keptData: number;
    /** Appended reruns of a keyed loop (`appendRows` in `flush.ts`) onto at least one held row, and those that inserted no item. */
    appended: number;
    appendedEmpty: number;
    /**
     * Whether each appended rerun is held to the general path's plan when `on` is off: the stress
     * replay turns it on alone, as the plan is cheap beside the fragments' and props' runs again.
     */
    appendPlans: boolean;
    /** Appended reruns of a keyed loop onto no held rows: a build of a loop's first rows by a rerun. */
    appendedOntoNone: number;
    /** Exact props whose record was written directly (`recordExact` in `place.ts`) and held to `Engine.record`'s. */
    exactRecords: number;
};
/**
 * Fails a metered build's check of a shortcut against the path it stands in for. The error is a
 * plain `Error` named `NxShortcutCheckError`, by which the session runner tells it apart: no
 * `NxIrRuntimeError`, which a reload's speculative update, an item that fails alone or a check of
 * a kept variant would take for a failure of the program and recover from, and no `RangeError`,
 * which an item turns into the `engine` limit. So it leaves the call that met it, and the session
 * runner names the script and the step.
 */
export declare const shortcutFailed: (message: string) => never;
/**
 * Where `a` and `b`, two values or records of reads, differ, as a path, or `undefined`: the same
 * object or primitive (`Object.is`), or lists or objects of one prototype whose own fields do. In
 * the metered build alone, as {@link shortcutCheck}.
 */
export declare const differenceOf: (a: unknown, b: unknown, path: string) => string | undefined;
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
    /**
     * For an items hole, the entries of its content list in position order, each one item
     * (`undefined`) or the stream hole that gives its items, and which entry the hole is.
     */
    readonly list: {
        readonly entries: readonly (number | undefined)[];
        readonly at: number;
    } | undefined;
    /** The declared field the hole's value is normalized at, for a node that is not an element. */
    readonly field: FieldRef | undefined;
    readonly src: Src;
    /** Whether the compiler marked the hole scalar: a value entry of the instance, not a block. */
    readonly scalar: boolean;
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
    /** The id each stream node takes, as an offset from the instance's base, for a node that is addressable. */
    readonly offsets: readonly (number | undefined)[];
    /** The stream holes in the order of the IR template's hole list, which a flush visits them in. */
    readonly order: readonly number[];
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
    /** Whether the compiler marked the hole an alias of the cell its node reads. */
    readonly alias: boolean;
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
 * What a component declaration that folds (D10) holds for the per-slot bounds: the sums over its
 * walk, from the declaration on, of what its levels take.
 */
export interface Fold {
    /** The levels a chain that starts at the declaration adds. */
    readonly levels: number;
    /** The props every level's declaration declares: an upper bound of the level cells their prop entries take. */
    readonly props: number;
    /** The computations of every level after the first, counted from the body nodes their constructions are. */
    readonly comps: number;
}
/**
 * The per-slot bounds of a chain of levels (D10, *References to a level*): the most levels on one
 * slot, level cells and level computations. A chain past any keeps its outer slot.
 */
export interface FoldBounds {
    readonly levels: number;
    readonly cells: number;
    readonly comps: number;
}
/**
 * Whether a level whose chain has taken `taken` level cells before it, and whose `Made` captures
 * `captures` slots, fits the cell bound with the `props` its declaration and the declarations after
 * it declare: what the chain's level cells can still number (review RF86). Level 0 has taken none;
 * a later level counts what the levels before it took, captures included, so a later level whose
 * fragment a run made, which keeps its captures as level cells, is counted as level 0's are. Rust's
 * `FoldBounds::cells_fit` is this test.
 */
export declare function cellsFit(bounds: FoldBounds, taken: number, captures: number, props: number): boolean;
/** The bounds of every build. */
export declare const FOLD_BOUNDS: FoldBounds;
/**
 * Lowers the fold bounds of the sessions started from here on, each one given, the others as in
 * every build; `undefined` puts them back. Only the session scripts' `foldBounds` reach it, through
 * the metered build's `$session`: no option of a session sets it.
 */
export declare function setFoldBounds(bounds: {
    levels?: number;
    cells?: number;
    comps?: number;
} | undefined): void;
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
    /**
     * Whether a placement that starts a chain folds under {@link FOLD_BOUNDS}, by the construction's
     * module, template and node (which fix its declaration and level 0's computations) and its
     * captures: the last answer at each node (`folds` in `place.ts`; speed-up-lean-rows D4).
     */
    readonly chainStarts: ({
        readonly captures: number;
        readonly folds: boolean;
    } | undefined)[][][];
    /** The props of each component template node that are aliases, with the slot each one's node reads (`aliasesOf` in `lean.ts`). */
    readonly aliasSlots: Map<PropHoles, readonly (readonly [number, number])[]>;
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
    /** The exact read node `node` of `linked` is, if it is one: found from the image once. */
    exact(linked: LinkedModule, node: number): ExactRead | undefined;
    /** The exact condition `if` node `node` of `linked` has, if it has one: found from the image once. */
    condition(linked: LinkedModule, node: number): ExactCondition | undefined;
    /** What every level of component declaration `declaration` of `linked` at namespace `ns` shares (D10). */
    levelInfo(linked: LinkedModule, declaration: PreparedDeclaration, ns: number): LevelInfo;
    /**
     * The fold of component declaration `declaration` of `linked`, or `undefined` when its
     * placements keep their slots (D10, *Which placements fold*): its walk follows each body held
     * directly that constructs a stateless authored component with a body, and meets a declaration
     * already on the walk, or ends at an own part that takes {@link LEVEL} computations or more.
     */
    fold(linked: LinkedModule, declaration: PreparedDeclaration): Fold | undefined;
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
/** What {@link Engine.noteCaches} notes: the schema in force, and how many derivations were made. */
export interface CachesMark {
    readonly schema: Schema;
    readonly streams: number;
    readonly derived: number;
}
/** One render: the evaluator's hooks, and what the build writes. */
export declare class Engine implements EngineHooks {
    #private;
    readonly program: NxPreparedProgram;
    limits: SessionLimits;
    evaluation: Evaluation;
    readonly bodies: HoleBodies;
    forcing: number;
    readonly statics: Statics;
    readonly meter: Meter;
    /** The namespace context of the instantiation whose nodes are being evaluated. */
    keyNs: number;
    /** The scope of the computation running. */
    current: ScopeRef | undefined;
    /** What the last computation to end read. */
    reads: Reads;
    /** The live tree the call works on. */
    live: Live;
    /** The items of leaves being placed, innermost last: an instance made under one is numbered among those the item placed. */
    placing: Placing[];
    /** The node id runs the call freed, which the next batch gives back. */
    released: (readonly [number, number])[];
    /** The node id runs the call took, in order: each run's base and then its length. */
    taken: number[];
    /** The runs taken for content that failed and was put back: no op names them, and they are released when the batch is written. */
    orphans: (readonly [number, number])[];
    /** The `ITEM_INDEX` ops of the batch, in visit order, and the realized items it releases, each by its chain of ids. */
    itemIndex: SOp[];
    itemRelease: (readonly number[])[];
    /** The element fields whose value the call changed, by node and field, in the order they were first changed. */
    touched: Set<number>;
    touchedLog: number[];
    /** The realized items that failed in the flush, in visit order. */
    itemFailures: (readonly [number, NxIrRuntimeError])[];
    /** Whether the evaluation under way made a fragment or a handler that captures the overrides around it, data, or anything that belongs to its scope. */
    readonly flags: Flags;
    tables: Journaled<unknown>;
    ops: SOp[];
    /** Whether the call keeps derived results and takes the ones kept: a build or a flush does, a handler does not. */
    keeping: boolean;
    /** The records the call wrote or dropped: the computation, the inputs it held and the ones it holds now. */
    links: (readonly [CompRef, readonly KeptInput[], readonly KeptInput[]])[];
    /**
     * How many holes and conditions answered as exact reads (`exact` below, an exact prop among
     * them), which the metered build alone counts, for the package's tests.
     */
    exactReads: number;
    /** How many held constructions' fragments were made with no run ({@link heldFragment}), counted as {@link exactReads} is. */
    heldFragments: number;
    /** How many runs a write deferred and a flush charged with none made (`chargeDeferred`), counted as {@link exactReads} is. */
    deferredRuns: number;
    /**
     * The construction being placed to be held directly at a block position: its parent and what the
     * slot made for it keeps, which the first slot made under the parent takes (`place.ts`, `adopt`).
     */
    holding: {
        readonly parent: At;
        readonly held: Held;
    } | undefined;
    /**
     * A held record with no fragment (D10) alike in every field to `held`: one given before, which is
     * shared, since a record is replaced whole and never changed; or `held`, kept to share from here.
     * So the positions of the rows of one list, which read nothing and keep no fragment, hold one record.
     */
    shareHeld(held: Held): Held;
    /** The per-slot bounds a chain of levels is held to (D10, *References to a level*): those of every build, or what a test lowered them to. */
    get foldBounds(): FoldBounds;
    /** Whether the flush under way makes every run a write deferred, as a flush that failed is run again (`flush.ts`). */
    runDeferred: boolean;
    /** Whether a write has deferred a run since the session last cleared this: a call that fails after is run again. */
    owedRuns: boolean;
    constructor(program: NxPreparedProgram, limits: SessionLimits, evaluation: Evaluation, bodies: HoleBodies);
    get schema(): Schema;
    /**
     * Counts `count` more live nodes, created at once: one for a node of data, a template instance's
     * nodes together. The count is checked each time it rises, so the call fails while creating what
     * takes it above `maxLiveNodes`, as the Rust runtime's does.
     */
    count(count: number): void;
    /** Counts `count` more live items, created at once: a row of a for block, or the items of a leaf. */
    countItems(count: number): void;
    /** Adds an op to the batch. */
    emit(op: SOp): void;
    /** Starts the output of a call: no op, nothing freed, taken or released, and no item touched or failed. */
    beginOutput(): void;
    /** Notes that the call changed field `field` of node `node`. */
    touch(node: number, field: number): void;
    /** Whether the call changed field `field` of node `node`. */
    isTouched(node: number, field: number): boolean;
    /**
     * Notes the schema and the derivations in force, for a call that may fail: Rust's session gives
     * each call a copy of its caches and takes them back only when the call succeeds. The schema is
     * no longer this engine's to write, so a call that extends it copies it first, and the noted one
     * stays as it was.
     */
    noteCaches(): CachesMark;
    /** Puts back what {@link noteCaches} noted: a call that failed extended nothing. */
    restoreCaches(mark: CachesMark): void;
    /**
     * @internal What a dump says of the caches, in the metered build: each type the schema holds
     * beyond the program's, or with more fields than the program's has, and the derivations made; and
     * how a copy of a session takes another engine's caches.
     */
    static readonly internals: {
        /**
         * Gives `engine` the caches of `other`, for a copy of a session: the schema shared until
         * either extends it, the derivations copied, and the counts by site.
         */
        copyCaches(engine: Engine, other: Engine): void;
        dump(engine: Engine): unknown;
    } | undefined;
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
    madeHandler(capturesOverrides: boolean): unknown;
    /**
     * A fragment evaluated as ordinary evaluation evaluates its construction. Markup is evaluated in
     * the environment of the operation that forces it, with the overrides stamped on it since
     * inside, as a markup formula is run; data is evaluated in the environment it was made in.
     * Either way the stamps go on the result, and a handler made on the way captures the overrides
     * the fragment was made under.
     */
    forced(context: EvalContext, fragment: NxFragment): NxCanonicalValue;
    /**
     * The frame a fragment's nodes read: what it captured, and for the slots it left to its scope
     * the scope's cells as they stand, each a read of the computation running.
     */
    fragmentFrame(fragment: NxFragment): NxCanonicalValue[];
    /** The nodes the call detached, which its batch frees. */
    frees: number[];
    /** Creates a data node; `place.ts` sets it. */
    create: (type: number | undefined, fields: readonly (readonly [number, Placed])[], named: readonly (readonly [string, Placed])[]) => Placed;
    /**
     * Adds the keys of the environment values `entries` set to `keys`, and returns whether every
     * entry was understood.
     */
    entryKeys(_entries: readonly NxCanonicalValue[], _keys: Set<string>): boolean;
    /**
     * The keys of the root values that differ between two environments of the host, or `undefined`
     * when the two are the same as written.
     */
    changedRoots(old: NxEnvironment, now: NxEnvironment): ReadonlySet<string> | undefined;
    /** Whether the record of a computation marked to be checked still holds in the environment of its place. */
    recordHolds(at: CompRef, comp: Comp): boolean;
    /** Writes a cell during a flush; the flush sets it. */
    write: (cell: CellRef, value: NxCanonicalValue) => void;
    /** Marks the readers of the environment entries a slot or a level supplies; the flush sets it. */
    markEntries: (id: At, old: readonly NxCanonicalValue[], now: readonly NxCanonicalValue[], around: boolean) => void;
    /**
     * The build of a reload, while one runs on this engine: what the old tree held, by reload path.
     * Set and taken by `Session.reload` around its build only (add-typescript-hot-reload D2), since
     * this engine lives across calls and no later flush may seed an instance from the old tree.
     */
    reload: Build | undefined;
    /** The state a component instance starts from in place of its defaults: in a reload's build, what the old tree held for it. */
    seeded(id: At, state: readonly NxCanonicalValue[]): readonly NxCanonicalValue[] | undefined;
    /** Records what the last computation to end read as the record of `at`, and clears its mark. */
    record(at: CompRef): void;
    /** Runs `work` in the environment `environment` names, with the kept results found valid for that place. */
    inEnvironment<T>(context: EvalContext, node: number, environment: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[], work: (context: EvalContext) => T): T;
    /**
     * The kept variant of `key` this use may take, entered into the call's own reuse, or `undefined`
     * when the session keeps none valid here or the call keeps nothing.
     */
    takeKept(evaluation: Evaluation, key: unknown, start: number): {
        value: NxCanonicalValue;
    } | undefined;
    /** Starts a call: what an earlier call found valid at its places is forgotten. */
    beginCall(keeping: boolean): void;
    /**
     * Ends a call that keeps results: the store takes the revisions the call found variants valid at
     * and the records it wrote or dropped, and drops every variant nothing holds an edge to. A call
     * that fails does not come here, and its tree, with what it kept, is dropped.
     */
    endCall(): void;
    /** A new revision of the environment, in which the root values of `keys` changed. */
    changeRoots(keys: ReadonlySet<string>): void;
    beginDerived(): unknown;
    endDerived(mark: unknown, evaluation: Evaluation, key: unknown, source: DerivedSource | undefined, value: NxCanonicalValue, track: EnvironmentTrack, passed: number | undefined): {
        readonly variant: VariantId | undefined;
        readonly reusable: boolean;
    };
    /**
     * The stream a node derives to and its key, as {@link stream} and {@link streamKey} give them,
     * the same objects each time for a stream of the program's own, so that a template placed many
     * times builds no key and looks up no string.
     */
    streamOf(module: number, template: number, tnode: number, ns: number): {
        readonly stream: Stream;
        readonly key: string;
    };
    /** What the node `(template, tnode)` of module `module` derives to in the namespace context `ns`. */
    stream(module: number, template: number, tnode: number, ns: number): Stream;
    /** How the component template node `tnode` of template `template`, whose construction is `node`, gives its props. */
    propsOf(linked: LinkedModule, template: number, tnode: number, node: number): PropHoles | "whole";
    /** Charges one hole run at each of a body's sites, and runs it. */
    body(body: Body, context: EvalContext): unknown;
    /**
     * Runs an exact read over the cells of `scope`, at the place of the block `block`, and leaves
     * its reads as {@link run} would: the cells of the slots it reads, known from the
     * image, and nothing else, since it reads no environment value and makes nothing. Returns
     * {@link INEXACT}, with nothing changed, wherever ordinary evaluation must decide; the caller
     * then runs the node with {@link run}.
     *
     * <para>It builds no frame and no context and holds no track of what is read, which is most of
     * what a computation costs a first build (the design's *As built (part C1)*).</para>
     */
    exact(read: ExactRead, scope: ScopeRef, block: At, own?: boolean): NxCanonicalValue | typeof INEXACT;
    /**
     * Whether the construction `node` of `linked`, held directly at the body position of a level
     * under `parent` whose content is `below`, can be placed from its derived `Made` with no fragment
     * (D10): where {@link heldFragment} would make its fragment with no run. Leaves the reads as that
     * would, and forgets the kept results as it would, so the position's record is the same.
     */
    heldBody(linked: LinkedModule, node: number, parent: At, below: At): boolean;
    /**
     * The fragment the construction `node`, held directly at a block position under `parent` whose
     * content is `below`, makes in `scope`, with the overrides `around`, at namespace `ns`, made with no run,
     * and leaves its reads as {@link run} would: it reads no cell and no environment value, and it
     * captures no slot, since every slot it reads is a cell of the scope. Returns {@link INEXACT},
     * with nothing changed, where ordinary evaluation must decide (a forcing, an operation budget,
     * the nesting limit, a node that is no lazy construction); the caller then runs the node with
     * {@link run}.
     */
    heldFragment(scope: ScopeRef, linked: LinkedModule, declaration: PreparedDeclaration, node: number, parent: At, below: At, around: readonly NxCanonicalValue[], ns: number): NxCanonicalValue | typeof INEXACT;
    /**
     * In the metered build under {@link shortcutCheck}, the state a value made with no run begins
     * in, which {@link recheck} takes; elsewhere `undefined`.
     */
    checkMark(): {
        readonly memo: unknown;
        readonly reads: Reads;
    } | undefined;
    /**
     * Makes `made`, a value made with no run from the state `mark` holds, again by `run` from that
     * state and compares the two field by field, with the reads each leaves and whether each forgot
     * the kept results found at another place; a difference fails. The state the value made with no
     * run left stands after, even when the run throws, so that the check changes nothing the session
     * does. For an exact prop, `read` is the value read before it was normalized to the prop's type,
     * counted in `propsNormalized` where normalizing changed it.
     */
    recheck(mark: {
        readonly memo: unknown;
        readonly reads: Reads;
    }, what: "fragments" | "props", made: unknown, run: () => unknown, read?: unknown): void;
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
/** The frame of a scope, the cell each of its slots came from, and which slots are the owner's state. */
export interface Framed {
    readonly frame: NxCanonicalValue[];
    readonly origins: (CellRef | undefined)[];
    readonly state: readonly [number, number];
}
/**
 * The frame of a scope: each slot the scope binds, from the cells along the scopes it is in, the
 * nearest first, as a frame a computation may write to.
 *
 * <para>The scopes are walked once, into two lists every walk shares, and the frame and its
 * origins are each one copy of the part bound. A computation runs over a frame of its own, and a
 * first build runs several for every row, so what this allocates was a large part of what a build
 * allocates (the design's *As built (part C1)*).</para>
 */
export declare function frameOf(live: Live, scope: ScopeRef): Framed;
/**
 * Whether two values are the same as a host would see them written: `-0` distinct from `0`, and a
 * NaN the same as nothing. A fragment is the same as nothing: see {@link sameData}.
 */
export declare function sameWritten(left: unknown, right: unknown): boolean;
/**
 * Whether two values the session compares, a cell's, an item's, a stamp's or an override's, are the
 * same: as {@link sameWritten}, with a fragment inside either compared with what the other holds
 * at the same place as *the same fragment* (review RF85): the same template of the same module, made
 * by the same construction in the same scope, with equal captures by slot, and equal stamped
 * overrides, around and data environment. Rust's `Engine::same` is this test.
 */
export declare function sameData(left: unknown, right: unknown): boolean;
export { evalNode };
