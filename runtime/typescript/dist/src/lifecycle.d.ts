/**
 * The whole-value component lifecycle: descriptors, initialization, evaluation, dispatch, state
 * patches and handlers.
 */
import { NxOriginEntry, NxRuntimeOptions } from "./limits.js";
import { NxPreparedModule, PreparedDeclaration, PreparedDeclarationKind } from "./image.js";
import { LinkedModule, NxPreparedProgram } from "./link.js";
import { NxCanonicalValue, NxHostRecord, NxHostValue } from "./host.js";
import { EvalContext, Evaluation, RecordOrigins } from "./evaluate.js";
/**
 * A handler as the runtime holds it between the render that created it and the dispatch that
 * runs it. Opaque to hosts: it reaches them only as an `ActionHandler` record in canonical output,
 * and comes back only as a token.
 */
export interface ActionHandlerValue {
    readonly $nxKind: "actionHandler";
    /** The module and declaration the handler node was written in, where its body is evaluated. */
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
    /** The declaration key of the component whose emit the handler answers. */
    readonly component: string;
    /** That component's declaration name, for diagnostics. */
    readonly componentName: string;
    readonly emit: string;
    /** The action record the handler accepts; its declaration name is the public action name. */
    readonly action: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
    };
    readonly actionSlot: number;
    /** The declaration key of the component whose body bound the handler, or `undefined` at the root. */
    readonly owner: string | undefined;
    /** The handler node's index in that module's node table. */
    readonly node: number;
    readonly body: number;
    /** The frame as it stood when the handler was created: the by-value capture. */
    readonly captured: readonly NxCanonicalValue[];
    /**
     * For a handler whose node reads the environment, the overrides of the provides around it when
     * it was made, as `$env` entries, outermost first; `undefined` for any other.
     */
    readonly environment: readonly NxCanonicalValue[] | undefined;
    /** In a session, the scope of the computation that made it. */
    readonly scope?: unknown;
}
/**
 * A component instance: what dispatch needs to run a batch against a component that initialization
 * or a previous dispatch rendered. Opaque to hosts and never modified; every dispatch returns a new
 * one, and the one it was given stays valid for a retry.
 */
export interface NxComponentInstance {
    readonly component: string;
    readonly declaration: PreparedDeclaration;
    /** The declared props, normalized. */
    readonly props: Readonly<Record<string, NxCanonicalValue>>;
    /** The handlers the parent bound, by property name (`onTapped`). Never in the body's scope. */
    readonly handlerProps: ReadonlyMap<string, ActionHandlerValue>;
    readonly state: Readonly<Record<string, NxCanonicalValue>>;
    /** The handlers in the most recent rendered output, by the token that output carries. */
    readonly handlers: ReadonlyMap<string, ActionHandlerValue>;
    /** The render generation the tokens belong to. */
    readonly generation: number;
}
export interface ComponentInitOptions extends NxRuntimeOptions {
    /**
     * The instance whose rendered output the props were read from. Every `ActionHandler` record in
     * the props, at any depth, is replaced by the handler that instance holds under the record's
     * token, which is how a parent's binding reaches a child the host initializes.
     */
    readonly parent?: NxComponentInstance;
    /**
     * The state to use in place of the initial one, validated as a complete state for the component.
     * Initializing again with the state an instance holds and new props is how a host re-renders an
     * instance whose props changed without losing its state.
     */
    readonly state?: NxHostRecord;
}
export interface ComponentInitResult {
    readonly rendered: NxCanonicalValue;
    readonly state: Record<string, NxCanonicalValue>;
    readonly instance: NxComponentInstance;
}
export interface ComponentEvaluateResult {
    readonly rendered: NxCanonicalValue;
}
export interface ComponentDispatchResult {
    /** The body rendered against the next state, its handlers carrying fresh tokens. */
    readonly rendered: NxCanonicalValue;
    /** Everything the handlers returned for the host, in dispatch order. */
    readonly effects: readonly NxCanonicalValue[];
    readonly state: Record<string, NxCanonicalValue>;
    readonly instance: NxComponentInstance;
}
export declare function constructComponentDescriptor(program: NxPreparedProgram | NxPreparedModule, name: string, props?: NxHostRecord, content?: readonly NxHostValue[], options?: NxRuntimeOptions): NxCanonicalValue;
export declare function initializeComponent(program: NxPreparedProgram | NxPreparedModule, name: string, props?: NxHostRecord, options?: ComponentInitOptions): ComponentInitResult;
export declare function evaluateComponent(program: NxPreparedProgram | NxPreparedModule, name: string, props: NxHostRecord, state: NxHostRecord, options?: NxRuntimeOptions): ComponentEvaluateResult;
/**
 * Dispatches a batch against an instance and returns the next one, without touching the instance
 * given. Each entry is either an action the component emits, which runs the handler the parent
 * bound on the instance's props, or an `ActionHandlerInvocation` naming a handler of the
 * instance's most recent rendered output by token, with the action to feed it. Entries run in
 * order. A handler the component's own body bound reads the state live and patches it with the
 * component's `State.Update` records; any other handler sees only what it captured, and
 * everything it returns is an effect. The body is rendered once against the state the batch
 * produced. A failure throws before anything is returned, so the instance given stays the state of
 * record. One operation budget covers the whole batch and the render after it.
 */
export declare function dispatchComponentActions(program: NxPreparedProgram | NxPreparedModule, instance: NxComponentInstance, batch: readonly NxHostValue[], options?: NxRuntimeOptions): ComponentDispatchResult;
export declare function normalizeComponentState(program: NxPreparedProgram | NxPreparedModule, name: string, state: NxHostRecord, options?: NxRuntimeOptions): Record<string, NxCanonicalValue>;
/**
 * A frame with the prop slots left unbound, for validating state on its own: no default is
 * evaluated there, so nothing reads a prop, and a slot that is read anyway fails as unbound
 * rather than yielding a value the props never held.
 */
export declare function propsFrame(component: Extract<PreparedDeclarationKind, {
    tag: "component";
}>): NxCanonicalValue[];
/**
 * Applies a patch to host-owned component state and returns the validated next state.
 *
 * The patch is either a plain partial state object or the update record of the component's state,
 * `{ $type: "<Component>.State.Update", ... }`. Either way a present field replaces the current value, an
 * absent one keeps it, and a present empty value — `null` or `[]` — clears an optional state field,
 * so the next state carries no key for it; for a field that is not optional it is rejected.
 */
export declare function applyComponentStatePatch(program: NxPreparedProgram | NxPreparedModule, name: string, currentState: NxHostRecord, patch: NxHostRecord, options?: NxRuntimeOptions): Record<string, NxCanonicalValue>;
export declare function handlerObject(handlers: ReadonlyMap<string, ActionHandlerValue>): Record<string, NxCanonicalValue>;
/**
 * Splits a component's handler properties from its declared props. A property named `on<Emit>` for
 * an emit the component declares is a handler property: it is not a prop, a body cannot read it,
 * and it goes around normalization to ride on the descriptor or the instance. Its value must be a
 * handler for that very emit of that very component. A handler under any other name matches no
 * emit, and an `ActionHandler` record names a handler only through a parent instance.
 */
export declare function splitHandlerProperties(linked: LinkedModule, declaration: PreparedDeclaration, input: Readonly<Record<string, NxCanonicalValue>>, path: string): {
    fields: Record<string, NxCanonicalValue>;
    handlers: Map<string, ActionHandlerValue>;
};
export declare function resolveParentHandlersInProps(props: Readonly<Record<string, NxCanonicalValue>>, parent: NxComponentInstance | undefined, path: string): Record<string, NxCanonicalValue>;
/**
 * Turns a rendered tree into canonical output, replacing every handler by its `ActionHandler`
 * record: the public name of the action it accepts and, when a generation is given, a token
 * `h<generation>-<n>` numbered by a walk that visits lists in order and object keys in sorted
 * order, which is the interpreter's walk, so the two runtimes agree on every token. The handlers
 * met are returned by token, for the instance that owns the output.
 *
 * <para>Writing a value for the host costs the evaluation of `payer` one operation for each value
 * written, a sequence and the empty value included, and one more for every 64 UTF-16 code units
 * of text, charged before the value is written. This is where a value held once and
 * reached by many paths becomes as many copies, so it is where its size as a tree is paid for.
 * Without a payer, for a helper a host calls on values it holds, and for an evaluation with no
 * budget, nothing is charged.</para>
 */
export declare function canonicalizeRendered(value: NxCanonicalValue, generation?: number, payer?: EvalContext, report?: {
    readonly origins: RecordOrigins;
    readonly entries: NxOriginEntry[];
}): {
    value: NxCanonicalValue;
    handlers: Map<string, ActionHandlerValue>;
};
/**
 * Writes the value a call returns for the host, as {@link canonicalizeRendered} does, and, when
 * the host gave an origins report, collects the origin of each record written into the call's
 * entries: the function's value, or the rendered output.
 */
export declare function reportedOutput(value: NxCanonicalValue, generation: number | undefined, payer: EvalContext): {
    value: NxCanonicalValue;
    handlers: Map<string, ActionHandlerValue>;
};
/** What reading `text` costs beyond the value it belongs to: one operation for every 64 UTF-16 code units. */
export declare function lengthCost(text: string): number;
/**
 * The context to charge a walk over a value to, or `undefined` when the evaluation has no budget:
 * nothing reads its count, so the walk skips the charges and whatever only a count needs.
 */
export declare function budgeted(context: EvalContext | undefined): EvalContext | undefined;
/**
 * Runs a handler: the action is constructed against the record the handler accepts, the body runs
 * over the captured frame with `action` in its slot, and, for a handler its own component
 * dispatches, `live` names that component and its working state, whose slots the body reads
 * instead of what was captured. The result is one record or a non-empty list of them.
 */
export declare function invokeHandler(program: NxPreparedProgram, handler: ActionHandlerValue, action: Readonly<Record<string, NxCanonicalValue>>, live: {
    readonly component: Extract<PreparedDeclarationKind, {
        tag: "component";
    }>;
    readonly state: Readonly<Record<string, NxCanonicalValue>>;
} | undefined, evaluation: Evaluation): NxCanonicalValue[];
/** Whether `value` is the update record of the state record with `stateKey`. */
export declare function isUpdateRecordFor(value: NxCanonicalValue, program: NxPreparedProgram, stateKey: string): boolean;
/**
 * The handlers this runtime made. A value the host passes can carry the tag a handler has, so the
 * tag does not make one: such a value is a record, entered and paid for like any other.
 */
export declare const madeHandlers: WeakSet<object>;
export declare function isActionHandler(value: unknown): value is ActionHandlerValue;
