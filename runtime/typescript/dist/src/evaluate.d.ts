/**
 * Evaluation over the node table: one call's state, the node kinds, content, normalization and the
 * operators.
 */
import { NxOriginEntry, NxRuntimeOptions } from "./limits.js";
import { NxIrRuntimeError, NxPreparedModule, PreparedDeclaration, PreparedDeclarationKind, PreparedDeclaredParam, PreparedField, PreparedType } from "./image.js";
import { LinkedModule, NxPreparedProgram } from "./link.js";
import { InputMeasure, NxCanonicalValue, NxHostRecord, NxHostValue } from "./host.js";
import { DerivedSource, EnvironmentState, EnvironmentTrack, NxEnvironment } from "./environment.js";
import { ActionHandlerValue, NxComponentInstance } from "./lifecycle.js";
/** The `$type` of a rendered handler, and of the batch entry that invokes one by token. */
export declare const actionHandlerTypeName = "ActionHandler";
export declare const handlerInvocationTypeName = "ActionHandlerInvocation";
/**
 * The start and the number of integers of a `Range` record, or `undefined` when the value is not one.
 *
 * <para>The count is computed once, so a closed range ending at the largest exact integer terminates,
 * and it is checked against the host's limit before the loop body runs at all. Bounds must be safe
 * integers: a `Range` of another type is constructible in NX but does not iterate, and the checker
 * has already refused one, so a non-integer range here came from a host.</para>
 *
 * <para>A range is recognized by shape, and that is the whole of what the value offers. A canonical
 * value carries `$type` as a bare declaration name with no module — which is why
 * `nominalShapesFor` can answer with more than one shape — and the prelude's `T` is erased to
 * `object` in the image, so neither the declaring module nor the element type is recoverable here.
 * Provenance is decided where it can be: the checker emits a `forRange` node only for a range whose
 * declaration is the prelude's, and `normalizeNominalValue` resolves a host value's site through
 * that module-qualified slot. What is left is a host handing a look-alike to a range-typed site,
 * which is the same exposure every record of a shared name has. `the range the runtime iterates is
 * the prelude's declaration` holds the names below to `prelude.nx`.</para>
 *
 * <para>One consequence is visible only in JavaScript: `4.0` and `4` are one value, so a
 * `<Range T=float64/>` with integral bounds iterates here where the interpreter, which has a
 * separate float, refuses it. Checked NX cannot reach that one — `range-not-iterable` refuses a
 * non-integer range iterable outright — so it takes a host value or a hand-built image. The item's
 * carrier is a separate matter and checked NX does reach it: items bind as plain numbers, so
 * `int32` arithmetic over them widens here and wraps under the interpreter. That divergence belongs
 * to `int32` rather than to ranges — it is the same for any `int32` in this backend — and
 * `docs/nx-ir-format.md` records it.</para>
 */
export declare function integerRange(value: NxCanonicalValue): {
    start: number;
    count: number;
} | undefined;
export declare function evaluateFunction(program: NxPreparedProgram | NxPreparedModule, name: string, args?: readonly (NxHostValue | undefined)[], options?: NxRuntimeOptions): NxCanonicalValue;
export interface EvalContext {
    readonly program: NxPreparedProgram;
    /** The module whose node table the indices being evaluated belong to. */
    readonly linked: LinkedModule;
    /** The declaration the nodes belong to, for diagnostics. */
    readonly declaration: PreparedDeclaration;
    /** The declaration's locals, by slot. */
    readonly frame: NxCanonicalValue[];
    readonly evaluation: Evaluation;
    readonly depth: number;
}
/**
 * What one call of an exported evaluation function carries through everything it evaluates: the
 * limits it runs under, the operations its budget has left, and how deeply expressions nest.
 *
 * <para>Only `evaluate` creates one, and only the exported functions call `evaluate`, so an
 * internal path that one API shares with another — dispatch rendering, initialization normalizing
 * state — receives the state it was given and has no options to start a fresh budget from.</para>
 */
export interface Evaluation {
    readonly maxCallDepth: number;
    readonly maxRangeLength: number;
    /** The budget the host set, for diagnostics; `undefined` when it set none. */
    readonly maxOperations: number | undefined;
    /** The operations left: `Infinity` when the host set no budget, which subtraction leaves alone. */
    remaining: number;
    /**
     * How many `evalNode` calls are in progress. A throw out of `evalNode` leaves the count raised:
     * nothing unwinds it. A caller that catches a failure and goes on with the same evaluation
     * (`guarded` in `session/items.ts`, for an item that fails alone) puts back the count it noted.
     */
    nesting: number;
    /**
     * Whether a default failed, by its expression or by its value not fitting its type. A failure
     * ends the evaluation, so once this is set the failure that leaves is that one, and it is not
     * in an argument even when the default was filled in while an argument was checked.
     */
    defaultFailed: boolean;
    /**
     * The origins of the call's records: a new map when the host gave an origins report, and in a
     * dispatch the one its instance's lineage keeps, so a record held in state keeps its origin
     * from call to call, a call given no report included. A record rebuilt from one in it is given
     * the same origin. `undefined` when there is neither, and then nothing is carried.
     */
    origins: RecordOrigins | undefined;
    /** Whether the host gave an origins report, and so whether the records the call constructs are given origins. */
    readonly recording: boolean;
    /** The entries of the call's report, once its value has been written for the host. */
    readonly entries: NxOriginEntry[];
    readonly callSites: RecordOrigin[] | undefined;
    /**
     * The environment the host gave the call. A session puts its own copy here once the call's
     * input is measured and before anything reads it.
     */
    environment: NxEnvironment;
    /** The environment state of the call: its layers of overrides and its root values. */
    readonly env: EnvironmentState;
    /** The template engine, in a call it makes; `undefined` in every call of the value-evaluation APIs. */
    engine: EngineHooks | undefined;
    /** The frame of the engine's computation that is running, whose slot reads are noted; `undefined` for none. */
    renderFrame: readonly NxCanonicalValue[] | undefined;
    /** The slots of {@link renderFrame} the computation read. */
    renderRead: boolean[];
    /** The slots of the frame that are the owner's state, as a first slot and an end. */
    renderState: readonly [number, number];
}
/**
 * Notes that the engine's computation read slot `slot` of its own frame. For a handler the body
 * bound, only a prop slot is a read: the handler reads the state live when it runs.
 */
export declare function noteRenderSlot(evaluation: Evaluation, slot: number, propsOnly: boolean): void;
/**
 * A construction the template engine left unevaluated: what it constructs, where, and what its
 * nodes read. Only a call the engine makes holds one. Placing it instantiates its template; an
 * operation that needs what it holds evaluates it, as ordinary evaluation would have where it was
 * written ({@link EngineHooks.forced}).
 */
export declare class NxFragment {
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
    readonly depth: number;
    /** The construction node, and the template node it is the root of. */
    readonly node: number;
    readonly template: number;
    readonly tnode: number;
    /** The `$type` its construction gives. */
    readonly typeName: string;
    /** Whether it constructs a record or a union case, which holds the environment it was made in. */
    readonly isData: boolean;
    /** The slots its nodes read, as the frame held them where it was made. */
    readonly frame: readonly NxCanonicalValue[];
    /** The overrides written around it, as a handler made there would capture them. */
    readonly around: readonly NxCanonicalValue[];
    /** For data, the whole environment it was made in, as `$env` entries. */
    readonly environment: readonly NxCanonicalValue[];
    /** The overrides stamped on it since, outermost first. */
    readonly stamps: readonly NxCanonicalValue[];
    /** The namespace context it was made in, for a node that is not its template's root. */
    readonly ns: number | undefined;
    /** The `envContent` node that yielded it, when one did. */
    readonly deferred: number | undefined;
    /** The scope of the computation that made it. */
    readonly scope: unknown;
    /** Whether it reads the cells of that scope where its frame holds no slot of its own. */
    readonly through: boolean;
    constructor(linked: LinkedModule, declaration: PreparedDeclaration, depth: number, 
    /** The construction node, and the template node it is the root of. */
    node: number, template: number, tnode: number, 
    /** The `$type` its construction gives. */
    typeName: string, 
    /** Whether it constructs a record or a union case, which holds the environment it was made in. */
    isData: boolean, 
    /** The slots its nodes read, as the frame held them where it was made. */
    frame: readonly NxCanonicalValue[], 
    /** The overrides written around it, as a handler made there would capture them. */
    around: readonly NxCanonicalValue[], 
    /** For data, the whole environment it was made in, as `$env` entries. */
    environment: readonly NxCanonicalValue[], 
    /** The overrides stamped on it since, outermost first. */
    stamps: readonly NxCanonicalValue[], 
    /** The namespace context it was made in, for a node that is not its template's root. */
    ns: number | undefined, 
    /** The `envContent` node that yielded it, when one did. */
    deferred: number | undefined, 
    /** The scope of the computation that made it. */
    scope: unknown, 
    /** Whether it reads the cells of that scope where its frame holds no slot of its own. */
    through?: boolean);
    /** The fragment as a value the evaluator carries. */
    get value(): NxCanonicalValue;
    /** The fragment with other stamps or another `deferred`. */
    with(change: {
        stamps?: readonly NxCanonicalValue[];
        deferred?: number;
        frame?: readonly NxCanonicalValue[];
    }): NxFragment;
}
/**
 * What the template engine attaches to an evaluation it makes. The evaluator asks it what a node
 * is before it evaluates one, reports each call, iteration and derived evaluation to it for the
 * engine's fuel, and has it evaluate a fragment an operation needs whole.
 */
export interface EngineHooks {
    /** How many forcings are under way: while one is, every construction is evaluated as ordinary evaluation evaluates it. */
    forcing: number;
    /** The fragment a lazy node yields, or `undefined` for ordinary evaluation. */
    intercept(index: number, context: EvalContext): NxCanonicalValue | undefined;
    /** An `envContent` node. */
    content(context: EvalContext, nodeIndex: number, body: number): NxCanonicalValue;
    /** Before a call of `declaration`: one `call` event. Returns what {@link leave} takes. */
    call(context: EvalContext, nodeIndex: number, linked: LinkedModule, declaration: PreparedDeclaration): unknown;
    leave(outer: unknown): void;
    /** One `iteration` event of a loop the evaluator runs. */
    iteration(context: EvalContext, nodeIndex: number): void;
    /** Runs the evaluation of a derived result declared by `declaration`: one `derivedRun` event. */
    derived<T>(context: EvalContext, linked: LinkedModule, declaration: PreparedDeclaration, work: () => T): T;
    /** A fragment evaluated as ordinary evaluation evaluates its construction. */
    forced(context: EvalContext, fragment: NxFragment): NxCanonicalValue;
    /** A kept result of `key` valid here, entered into the call's reuse; see `derivedResult`. */
    takeKept(evaluation: Evaluation, key: unknown, start: number): {
        value: NxCanonicalValue;
    } | undefined;
    /** Before a derived result is evaluated. Returns what {@link endDerived} takes. */
    beginDerived(): unknown;
    /**
     * After a derived result was evaluated: keeps it when it is a place's, adding to `track` what it
     * holds of the place, and returns its variant when it was kept and whether the call's own reuse
     * may hold it.
     */
    endDerived(mark: unknown, evaluation: Evaluation, key: unknown, source: DerivedSource | undefined, value: NxCanonicalValue, track: EnvironmentTrack, passed: number | undefined): {
        readonly variant: number | undefined;
        readonly reusable: boolean;
    };
    /** Notes that the evaluation under way made a handler, which belongs to the scope running. */
    madeHandler(capturesOverrides: boolean): unknown;
}
/** `value`, evaluated if it is a fragment: for an operation that needs what a fragment holds. */
export declare function force(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue;
/** Whether `value` holds a fragment at any depth. */
export declare function holdsFragment(value: NxCanonicalValue): boolean;
/**
 * `value` with every fragment it holds evaluated, at any depth. With `deferred`, a fragment an
 * `envContent` node yielded is evaluated too, as `==` and a write to state need; without, it stays
 * as it is, as the formula it stands for would, with its captures forced the same way.
 */
export declare function forceHeld(context: EvalContext, value: NxCanonicalValue, deferred: boolean): NxCanonicalValue;
/** Runs `work` with every construction it evaluates evaluated as ordinary evaluation evaluates it. */
export declare function forcing<T>(evaluation: Evaluation, work: () => T): T;
/** The node that constructed a record: the module it belongs to and its index in that module's node table. */
interface RecordOrigin {
    readonly callSites?: readonly RecordOrigin[];
    readonly linked: LinkedModule;
    readonly node: number;
}
/**
 * The origins of the records of one lineage of calls, by record object: those of one call, or of
 * an instance and the instances dispatch made from it. A record object is never changed once
 * built, so its origin stays what it was; the map holds nothing alive and changes no object, so an
 * origin takes no part in equality.
 */
export type RecordOrigins = WeakMap<object, RecordOrigin>;
/**
 * The origins kept for each instance's lineage, so a dispatch finds the origins of the records its
 * state holds. A value a host passes is never in one: a dispatch reads its batch as new objects
 * (see {@link readHostValue}), and every other call starts a map of its own, so a record the host
 * passes in has no origin, as it has none in every runtime.
 */
export declare const instanceOrigins: WeakMap<NxComponentInstance, RecordOrigins>;
/** Records that node `nodeIndex` of `context` constructed `record`, in a call given an origins report. */
export declare function originated<T extends object>(record: T, context: EvalContext, nodeIndex: number): T;
/** Gives `record`, rebuilt from `from`, the origin `from` has, in a call that keeps track of origins. */
export declare function carryOrigin<T extends object>(record: T, from: object, evaluation: Evaluation): T;
/**
 * The `nx-ir-resource-limit` diagnostic, naming the `engine` limit, that a `RangeError` of the
 * JavaScript engine is reported as.
 */
export declare function engineLimit(error: RangeError): NxIrRuntimeError;
/**
 * Runs one call of an exported evaluation function under the limits `options` sets, with the whole
 * budget. An option that is not what it must be is refused before anything runs. Then the host's
 * input is measured, when it set a limit on it: `input` adds each value the call was passed to the
 * measure it is given, and a call whose input is over the limit is refused before `run` looks at
 * the program. `run` starts by reading the same values as host values, limit or no limit: see
 * {@link readHostValue}. A `RangeError` the engine raises along the way — a call stack, a string or an array
 * past what the engine holds — is reported as `nx-ir-resource-limit` naming the `engine` limit.
 * Every other exception propagates: it is a fault of the runtime, not of the program. However the
 * call ends, what it used is written to the `usage` object the host gave, if it gave one.
 */
export declare function evaluate<T>(options: NxRuntimeOptions, input: (measure: InputMeasure) => void, run: (evaluation: Evaluation) => T): T;
/**
 * Charges `amount` operations, failing before the operation is performed when the budget does not
 * cover it. The failure names the declaration of `context` and, when the charge is for a node,
 * that node's span; a charge for work no node did, such as writing a result for the host, has none.
 */
export declare function charge(context: EvalContext, nodeIndex: number | undefined, amount: number): void;
/** The context a charge is made in when it is for a declaration as a whole and not for a node of it. */
export declare function declarationContext(program: NxPreparedProgram, linked: LinkedModule, declaration: PreparedDeclaration, evaluation: Evaluation): EvalContext;
/**
 * A function as a value: a reference to a declaration of a linked module. It captures nothing,
 * so two references are equal exactly when they name one declaration, which is what its JSON
 * form — the canonical `Function` record — compares by.
 */
declare class FunctionReferenceValue {
    readonly $nxKind: "functionReference";
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
    constructor(linked: LinkedModule, declaration: PreparedDeclaration);
    toJSON(): NxCanonicalValue;
}
/** The canonical record of a function value: `{ $type: "Function", module, name }`. */
export declare function functionRecord(reference: FunctionReferenceValue): NxCanonicalValue;
/**
 * The record a function value renders as, and the one a host supplies where a function value is
 * expected. Read it from a member declared at a function type, and call it with `callFunction`.
 */
export type NxFunctionRecord = {
    readonly $type: "Function";
    readonly module: string;
    readonly name: string;
};
/** An internal value smuggled through `NxCanonicalValue` positions until the boundary. */
export declare function internal(value: FunctionReferenceValue | ActionHandlerValue): NxCanonicalValue;
export declare function resolveReference(linked: LinkedModule, slot: number, name: string): {
    linked: LinkedModule;
    declaration: PreparedDeclaration;
};
/**
 * Binds the parameters of the function `declaration` to `args`, each normalized at its type, a
 * default evaluated for one left out, and returns the context whose frame holds them.
 */
export declare function bindParameters(program: NxPreparedProgram, linked: LinkedModule, declaration: PreparedDeclaration, args: readonly (NxCanonicalValue | undefined)[], evaluation: Evaluation, depth: number, fromHost: boolean): EvalContext;
/**
 * The arguments a host passed by name, as the positional arguments of `params`, each read as a
 * host value by its parameter's name. The record of them is the host's too, and so is what it
 * holds under a name the function does not declare, which is dropped, as the subset rule allows,
 * but is read, and is in no argument.
 */
export declare function readNamedHostArguments(args: NxHostRecord, params: readonly PreparedDeclaredParam[], evaluation: Evaluation): (NxCanonicalValue | undefined)[];
/** The branch an `if` or `if … is` takes, `undefined` when it takes none. */
export declare function takenBranch(context: EvalContext, entry: Uint32Array, index: number): number | undefined;
/**
 * Evaluates node `index`, after charging it one operation and checking that it nests no deeper
 * than evaluation may.
 */
export declare function evalNode(index: number, context: EvalContext): NxCanonicalValue;
/** Evaluates a node as ordinary evaluation does, whatever the engine says of the node itself. */
export declare function evalPlain(index: number, context: EvalContext): NxCanonicalValue;
/**
 * Calls the function a canonical `Function` record names with arguments keyed by parameter name,
 * and returns the canonical result. An argument the function does not declare is dropped, as the
 * subset rule allows; a parameter it declares and the arguments lack is a diagnostic naming it.
 */
export declare function callFunction(program: NxPreparedProgram | NxPreparedModule, value: NxHostValue, args?: NxHostRecord, options?: NxRuntimeOptions): NxCanonicalValue;
/** The reserved `$type` of a markup formula, in the runtime and in host form. */
export declare const contentTypeName = "$content";
/**
 * An `envContent` node: the markup formula of `body`, capturing the locals it reads in ascending
 * slot order and the overrides of the provides around it. Capturing costs one operation.
 */
export declare function captureContent(context: EvalContext, nodeIndex: number, body: number): NxCanonicalValue;
/** A markup formula opened to be run: the context its body is evaluated in, with its captured locals bound, its stamps and its `around`. */
export interface OpenContent {
    readonly run: EvalContext;
    /** The formula's `envContent` node, and the node of its markup. */
    readonly node: number;
    readonly body: number;
    readonly stamps: readonly NxCanonicalValue[];
    readonly around: readonly NxCanonicalValue[];
}
/** Opens a markup formula. One that is not one of this program's is refused with `nx-ir-boundary-type`. */
export declare function openContent(context: EvalContext, nodeIndex: number | undefined, formula: Record<string, NxCanonicalValue>): OpenContent;
/**
 * Places an output: every markup formula it holds outside authored component descriptors, whose
 * props are the child's to place, is run in the environment of the evaluation and replaced by its
 * result, which is placed in turn. The walk itself costs nothing.
 */
export declare function placeOutput(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue;
/**
 * Settles a value written to state, emitted or returned as an effect: every markup formula it
 * holds, at any depth, authored descriptors' props included, is run in the environment of the write
 * and replaced by its result.
 */
export declare function settleValue(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue;
/**
 * Settles a component's state as it starts, a default's value or the host's alike: state holds no
 * formula, so each one is run in the component's environment and its slot in `frame` rebound.
 */
export declare function settleState<T extends Record<string, NxCanonicalValue>>(context: EvalContext, component: Extract<PreparedDeclarationKind, {
    tag: "component";
}>, state: T, frame: NxCanonicalValue[]): T;
/** A record or update record as the runtime holds it: a `$type` and its fields. */
export type NxRecordObject = {
    readonly $type: string;
    readonly [key: string]: NxCanonicalValue;
};
/** The update record of `T`: the same `$type` family, every field optional. */
export type NxUpdateOf<T extends NxRecordObject> = {
    readonly $type: string;
} & {
    readonly [K in keyof T as K extends "$type" ? never : K]?: T[K];
};
/**
 * `apply(record, update)`: the record with each field present in the update replaced, and each
 * field the update clears — present as `null` or the empty value — left out of the result, which
 * is how the canonical encoding writes an empty optional field; every absent field keeps its
 * value. The update must be the record's own `<Type>.Update`.
 */
export declare function applyUpdate<T extends NxRecordObject>(record: T, update: NxUpdateOf<T>): T;
/**
 * `merge(first, second)`: every field present in either update, the second winning, a cleared
 * field included. A cleared field is `null` in the result, as the canonical encoding spells it.
 */
export declare function mergeUpdates<T extends NxRecordObject>(first: T, second: T): T;
/**
 * `diff(before, after)`: the `<Type>.Update` carrying exactly the fields whose values differ, each
 * with its value from `after`, comparing records and lists structurally. A field either record
 * leaves out is empty there, so a field `after` clears is present and `null` in the result.
 */
export declare function diffRecords<T extends NxRecordObject>(before: T, after: T): NxUpdateOf<T>;
/**
 * `changed(update)`: the names of the fields present in the update, cleared ones included, in the
 * order the update record's declaration in `program` lists them. Fails when the program does not
 * declare the update record, since the order is then unknowable from the value.
 */
export declare function changedFields(update: NxRecordObject, program: NxPreparedProgram): string[];
/**
 * Every present field of the update replaces the record's. A present empty value clears the
 * field, and a record stores no entry for an empty optional field, so the key is removed rather
 * than set to the empty value.
 */
export declare function applyRecordUpdate(record: NxRecordObject, update: NxRecordObject): NxRecordObject;
/**
 * Whether two handlers are one handler as a session's flush compares them: the same node with the
 * same capture, and nobody pays for the walk.
 */
export declare function sameHandler(left: ActionHandlerValue, right: ActionHandlerValue): boolean;
/**
 * Binds an element's body to its content property.
 *
 * `hasBody` is whether a body was written, which is not the same as whether it produced anything.
 * An element with no body leaves the content property to its declared default; a body that was
 * written and produced nothing binds the empty value, so `<Box>{}</Box>` means what `<Box items={}
 * />` means, and so do a `for` that iterates zero times and a conditional child that is not taken.
 * Falling back to the default for either would disagree with the interpreter and with generated
 * code, which both bind the empty value.
 *
 * <para>The lone-child rule every engine shares: a content property declared `+` or `*` binds an
 * array however many children were supplied, one included; one declared exactly-one or `?` binds
 * a single child as the child itself. That is the child's value lifted once to the declared type,
 * which is what `normalizeValue` does at any sequence site.</para>
 */
export declare function applyContentBinding(input: Record<string, NxCanonicalValue>, contentField: string | undefined, fields: readonly PreparedField[], content: readonly NxCanonicalValue[], path: string, hasBody: boolean): void;
/**
 * Normalizes host or program input against a declaration's fields, binding each field's slot in
 * `frame` as it goes so a later field's default can read an earlier field.
 *
 * <para>A field that is not written binds its default, or the empty value when its type admits
 * zero — an optional field, `p?:T`, is typed by its read type `T?` — and is otherwise missing. An
 * optional field whose value is empty, written or not, is stored as no key at all: the canonical
 * encoding omits it, and a read of the declared field yields the empty value. Its slot in `frame`
 * still holds the empty value, so a default or a body reads it as such.</para>
 *
 * `linked` and `declaration` are where the fields were declared: defaults are node indices of that
 * module, and a nominal type resolves through that module's table. `evaluation` is the caller's
 * own, so a default is evaluated under the host's limits and charged to the call's budget.
 */
export declare function normalizeFields(program: NxPreparedProgram, linked: LinkedModule, declaration: PreparedDeclaration, fields: readonly PreparedField[], input: Record<string, NxCanonicalValue>, frame: NxCanonicalValue[], path: string, requireExplicit: boolean, evaluation: Evaluation, typed?: string, untyped?: boolean): Record<string, NxCanonicalValue>;
/**
 * Normalizes a value to a declared type, which is where a value takes its site's occurrence.
 *
 * <para>At a `seq` site the value is read as its items: a single value is one item, the language's
 * one-level lift — `xs={3.0}` at `float64+` is a one-element sequence, and the IR records the
 * value at its own type rather than wrapping it — and a host's `null`, like a missing key, is no
 * items. No items is the empty value where the occurrence admits zero and an error where it does
 * not; more than one is an error where it admits one at most. A `+` or `*` value is always an
 * array and a `?` value that holds an item is the item itself, so `[x]` at a `?` site is `x`. The
 * lift applies once, since an item type is never a `seq`.</para>
 *
 * <para>An exactly-one site takes exactly one value: a one-element sequence reaching it — a `for`
 * over an optional, say — is read as its element, and `null`, the empty value and a longer
 * sequence are what it cannot take. `object` is the one exception: it may hold a sequence,
 * opaquely.</para>
 */
export declare function normalizeValue(context: EvalContext, ty: PreparedType, value: NxCanonicalValue, path: string): NxCanonicalValue;
export declare function describeValue(value: NxCanonicalValue): string;
/** The empty value: the empty sequence, which is also the absent value. */
export declare function isEmptyValue(value: NxCanonicalValue): boolean;
export declare function isFunctionReference(value: unknown): value is FunctionReferenceValue;
export declare function requireObject(value: unknown, path: string): Record<string, NxCanonicalValue>;
export declare function isObject(value: unknown): value is Record<string, NxCanonicalValue>;
export {};
