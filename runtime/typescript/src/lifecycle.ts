/**
 * The whole-value component lifecycle: descriptors, initialization, evaluation, dispatch, state
 * patches and handlers.
 */

import { NxOriginEntry, NxRuntimeOptions, TEXT_UNITS } from "./limits.js";
import { NxPreparedModule, PreparedDeclaration, PreparedDeclarationKind, fail } from "./image.js";
import { LinkedModule, NxPreparedProgram, declarationKey, programOf } from "./link.js";
import {
  InputMeasure, NxCanonicalValue, NxHostRecord, NxHostValue, measureRecord, measureValues, readHostRecord,
  readHostValues,
} from "./host.js";
import {
  EvalContext, Evaluation, NxRecordObject, RecordOrigins, actionHandlerTypeName, applyContentBinding, carryOrigin,
  charge, declarationContext, evalNode, evaluate, functionRecord, handlerInvocationTypeName, instanceOrigins, internal,
  isEmptyValue, isFunctionReference, isObject, normalizeFields, placeOutput, requireObject, resolveReference,
  settleState, settleValue,
} from "./evaluate.js";
import { beginEnvironment, withCapturedOverrides, withoutEnvironment } from "./environment.js";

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
  readonly action: { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration };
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

export function constructComponentDescriptor(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  props: NxHostRecord = {},
  content: readonly NxHostValue[] = [],
  options: NxRuntimeOptions = {},
): NxCanonicalValue {
  const measured = (input: InputMeasure): void => {
    measureRecord(input, props);
    measureValues(input, content);
  };
  return evaluate(options, measured, (evaluation) => {
    const readProps = readHostRecord(props, `${name} props`);
    const readContent = readHostValues(content, `${name} content`, (index) => `${name} content[${index}]`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const { fields: input, handlers } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, `${name} props`);
    const contentField = component.props.find((field) => field.isContent);
    // A host supplies content as an argument, with no body to have been written or not written,
    // and the argument defaults to the empty array. So no content passed means no content: there is
    // no way for a caller to say "a body that produced nothing", and the declared default stands.
    applyContentBinding(input, contentField?.name, component.props, readContent, name, false);
    const normalized = normalizeFields(
      linkedProgram,
      linkedProgram.entry,
      declaration,
      component.props,
      input,
      [],
      `${name} props`,
      false,
      evaluation,
    );
    return canonicalizeRendered(
      { $type: declaration.name, ...normalized, ...handlerObject(handlers) },
      undefined,
      declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation),
    ).value;
  });
}

export function initializeComponent(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  props: NxHostRecord = {},
  options: ComponentInitOptions = {},
): ComponentInitResult {
  // The props, and the state when the host passes one. The parent instance is not input.
  const measured = (input: InputMeasure): void => {
    measureRecord(input, props);
    if (options.state !== undefined) {
      measureRecord(input, options.state);
    }
  };
  return evaluate(options, measured, (evaluation) => {
    const path = `${name} props`;
    const readProps = withoutEnvironment(readHostRecord(props, path));
    const readState = options.state === undefined ? undefined : readHostRecord(options.state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    if (component.isAbstract || component.body < 0) {
      fail("nx-ir-component", `Component '${name}' cannot be initialized because it has no body.`);
    }
    const resolved = resolveParentHandlersInProps(readProps, options.parent, path);
    const { fields, handlers: handlerProps } = splitHandlerProperties(linkedProgram.entry, declaration, resolved, path);
    const frame: NxCanonicalValue[] = [];
    const normalizedProps = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
    const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
    const state = settleState(
      output,
      component,
      readState === undefined
        ? normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, {}, frame, `${name} state`, false, evaluation)
        : normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, { ...readState }, frame, `${name} state`, true, evaluation),
      frame,
    );
    const { value: rendered, handlers } = reportedOutput(
      placeOutput(
        output,
        evalNode(component.body, {
          program: linkedProgram,
          linked: linkedProgram.entry,
          declaration,
          frame,
          evaluation,
          depth: 0,
        }),
      ),
      1,
      output,
    );
    chargeWrittenFields(state, output);
    const instance = freezeInstance({
      component: name,
      declaration,
      props: normalizedProps,
      handlerProps,
      state,
      handlers,
      generation: 1,
    });
    if (evaluation.origins !== undefined) {
      instanceOrigins.set(instance, evaluation.origins);
    }
    return { rendered, state: { ...state }, instance };
  });
}

export function evaluateComponent(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  props: NxHostRecord,
  state: NxHostRecord,
  options: NxRuntimeOptions = {},
): ComponentEvaluateResult {
  const measured = (input: InputMeasure): void => {
    measureRecord(input, props);
    measureRecord(input, state);
  };
  return evaluate(options, measured, (evaluation) => {
    const path = `${name} props`;
    const readProps = withoutEnvironment(readHostRecord(props, path));
    const readState = readHostRecord(state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    if (component.isAbstract || component.body < 0) {
      fail("nx-ir-component", `Component '${name}' cannot be evaluated because it has no body.`);
    }
    const { fields } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, path);
    const frame: NxCanonicalValue[] = [];
    normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
    const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
    settleState(
      output,
      component,
      normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, frame, `${name} state`, true, evaluation),
      frame,
    );
    return {
      rendered: reportedOutput(
        placeOutput(
          output,
          evalNode(component.body, {
            program: linkedProgram,
            linked: linkedProgram.entry,
            declaration,
            frame,
            evaluation,
            depth: 0,
          }),
        ),
        undefined,
        output,
      ).value,
    };
  });
}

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
export function dispatchComponentActions(
  program: NxPreparedProgram | NxPreparedModule,
  instance: NxComponentInstance,
  batch: readonly NxHostValue[],
  options: NxRuntimeOptions = {},
): ComponentDispatchResult {
  // The entries of the batch, all of them before any runs. The instance is not input.
  return evaluate(
    options,
    (input) => measureValues(input, batch),
    (evaluation) => {
      // The batch is host input, which has no origin. A host may pass back a record the runtime
      // handed it, in a state or an instance, which is a key of the lineage, so when the dispatch
      // keeps origins the batch is read as new objects that no map holds.
      const fresh = evaluation.origins !== undefined || instanceOrigins.has(instance);
      const entries = readHostValues(batch, "the dispatched batch", (index) => `dispatch entry ${index}`, fresh);
      const linkedProgram = programOf(program);
      beginEnvironment(linkedProgram, evaluation);
      return dispatchBatch(linkedProgram, instance, entries, evaluation);
    },
  );
}

function dispatchBatch(
  linkedProgram: NxPreparedProgram,
  instance: NxComponentInstance,
  batch: readonly NxCanonicalValue[],
  evaluation: Evaluation,
): ComponentDispatchResult {
  const { declaration, component } = componentDeclaration(linkedProgram, instance.component);
  if (declaration !== instance.declaration) {
    fail("nx-ir-component", `The instance of '${instance.component}' was initialized by another program.`);
  }
  const linked = linkedProgram.entry;
  const ownerKey = `${linked.module.identity}::${declaration.name}`;
  // A component's state record is declared beside it, in the entry module.
  const stateKey = component.stateRecord === undefined ? undefined : declarationKey(linked, component.stateRecord);
  // The records the instance holds keep the origins its lineage recorded for them, whether or not
  // this call records any of its own.
  const lineage = instanceOrigins.get(instance);
  if (lineage !== undefined) {
    evaluation.origins = lineage;
  }
  let working: Record<string, NxCanonicalValue> = { ...instance.state };
  const effects: NxCanonicalValue[] = [];

  batch.forEach((entry, index) => {
    const path = `dispatch entry ${index}`;
    const object = requireObject(entry, path);
    if (object.$type === handlerInvocationTypeName) {
      const token = object.token;
      if (typeof token !== "string") {
        fail("nx-ir-boundary-type", `Expected ${path} to carry a string 'token' read from rendered output.`);
      }
      const handler = instance.handlers.get(token);
      if (handler === undefined) {
        fail("nx-ir-handler-token", `Unknown handler token '${token}' for the '${instance.component}' instance.`);
      }
      const owned = handler.owner === ownerKey;
      const results = invokeHandler(
        linkedProgram,
        handler,
        requireObject(object.action, `${path}.action`),
        owned ? { component, state: working } : undefined,
        evaluation,
      );
      for (const result of results) {
        if (owned && stateKey !== undefined && isUpdateRecordFor(result, linkedProgram, stateKey)) {
          working = patchComponentState(linkedProgram, linked, declaration, component, working, result as NxRecordObject, evaluation);
        } else {
          effects.push(result);
        }
      }
      return;
    }
    const typeName = object.$type;
    if (typeof typeName !== "string") {
      fail("nx-ir-boundary-type", `Expected ${path} to be an action record with a '$type' discriminator.`);
    }
    const emit = component.emits.find((candidate) => resolveReference(linked, candidate.action.slot, candidate.action.name).declaration.name === typeName);
    if (emit === undefined) {
      fail("nx-ir-component-action", `Component '${instance.component}' does not emit '${typeName}'.`);
    }
    // The entry is host input, so it is constructed against the emitted action before the handler
    // is looked up: a malformed payload fails whether or not the parent bound one.
    const action = normalizeActionInput(linkedProgram, resolveReference(linked, emit.action.slot, emit.action.name), object, `${typeName} action`, evaluation);
    const handler = instance.handlerProps.get(handlerPropertyName(emit.name));
    if (handler !== undefined) {
      // The parent bound this handler, so everything it returns belongs to the parent, via the
      // host. A loop rather than a spread, which the engine limits to so many arguments.
      for (const effect of invokeHandler(linkedProgram, handler, action, undefined, evaluation)) {
        effects.push(effect);
      }
    }
  });

  // The body sees the declared props and the state, as it did at initialization; the handler
  // props the parent bound are carried by the instance but were never in scope.
  // A prop or state field the instance carries no key for is an empty optional, which the body
  // reads as the empty value.
  const frame: NxCanonicalValue[] = [];
  component.props.forEach((field, index) => {
    frame[index] = instance.props[field.name] ?? [];
  });
  component.state.forEach((field, index) => {
    frame[component.props.length + index] = working[field.name] ?? [];
  });
  const generation = instance.generation + 1;
  const output = declarationContext(linkedProgram, linked, declaration, evaluation);
  const { value: rendered, handlers } = reportedOutput(
    placeOutput(output, evalNode(component.body, { program: linkedProgram, linked, declaration, frame, evaluation, depth: 0 })),
    generation,
    output,
  );
  const writtenEffects = effects.map((effect) => canonicalizeRendered(effect, undefined, output).value);
  chargeWrittenFields(working, output);
  const next = freezeInstance({
    component: instance.component,
    declaration,
    props: instance.props,
    handlerProps: instance.handlerProps,
    state: working,
    handlers,
    generation,
  });
  if (evaluation.origins !== undefined) {
    instanceOrigins.set(next, evaluation.origins);
  }
  return {
    rendered,
    effects: writtenEffects,
    state: { ...working },
    instance: next,
  };
}

export function normalizeComponentState(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  state: NxHostRecord,
  options: NxRuntimeOptions = {},
): Record<string, NxCanonicalValue> {
  return evaluate(options, (input) => measureRecord(input, state), (evaluation) => {
    const readState = readHostRecord(state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const normalized = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, propsFrame(component), `${name} state`, true, evaluation);
    chargeWrittenFields(normalized, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
    return normalized;
  });
}

/**
 * A frame with the prop slots left unbound, for validating state on its own: no default is
 * evaluated there, so nothing reads a prop, and a slot that is read anyway fails as unbound
 * rather than yielding a value the props never held.
 */
export function propsFrame(component: Extract<PreparedDeclarationKind, { tag: "component" }>): NxCanonicalValue[] {
  return new Array<NxCanonicalValue>(component.props.length);
}

/**
 * Applies a patch to host-owned component state and returns the validated next state.
 *
 * The patch is either a plain partial state object or the update record of the component's state,
 * `{ $type: "<Component>.State.Update", ... }`. Either way a present field replaces the current value, an
 * absent one keeps it, and a present empty value — `null` or `[]` — clears an optional state field,
 * so the next state carries no key for it; for a field that is not optional it is rejected.
 */
export function applyComponentStatePatch(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  currentState: NxHostRecord,
  patch: NxHostRecord,
  options: NxRuntimeOptions = {},
): Record<string, NxCanonicalValue> {
  const measured = (input: InputMeasure): void => {
    measureRecord(input, currentState);
    measureRecord(input, patch);
  };
  return evaluate(options, measured, (evaluation) => {
    const readState = readHostRecord(currentState, `${name} state`);
    const readPatch = readHostRecord(patch, `${name} state patch`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const patched = patchComponentState(linkedProgram, linkedProgram.entry, declaration, component, readState, readPatch, evaluation);
    chargeWrittenFields(patched, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
    return patched;
  });
}

/** Applies a patch to a component's state with full validation: what `applyComponentStatePatch` and dispatch share. */
function patchComponentState(
  program: NxPreparedProgram,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  component: Extract<PreparedDeclarationKind, { tag: "component" }>,
  currentState: Readonly<Record<string, NxCanonicalValue>>,
  patch: Readonly<Record<string, NxCanonicalValue>>,
  evaluation: Evaluation,
): Record<string, NxCanonicalValue> {
  const name = declaration.name;
  const { $type: discriminator, ...fields } = patch;
  const expectedUpdate = `${name}.State.Update`;
  if (discriminator !== undefined && discriminator !== expectedUpdate) {
    fail("nx-ir-state-patch", `Cannot apply '${String(discriminator)}' to ${name} state; only '${expectedUpdate}' patches it.`);
  }
  const known = new Set(component.state.map((field) => field.name));
  for (const key of Object.keys(fields)) {
    if (!known.has(key)) {
      fail("nx-ir-state-field", `Unknown ${name} state field '${key}'.`);
    }
  }
  return normalizeFields(program, linked, declaration, component.state, { ...currentState, ...fields }, propsFrame(component), `${name} state`, true, evaluation);
}

function componentDeclaration(
  program: NxPreparedProgram,
  name: string,
): { declaration: PreparedDeclaration; component: Extract<PreparedDeclarationKind, { tag: "component" }> } {
  const declaration = program.componentEntrypoints.get(name);
  if (declaration === undefined || declaration.kind.tag !== "component") {
    fail("nx-ir-component", `Component '${name}' was not found.`);
  }
  return { declaration, component: declaration.kind };
}

// ------------------------------------------------------------------------------------------------
// Action handlers: properties, canonical output, instances and dispatch
// ------------------------------------------------------------------------------------------------

/** The property a parent binds a handler for `emit` under: `onTapped` for `Tapped`. */
function handlerPropertyName(emit: string): string {
  return `on${emit}`;
}

export function handlerObject(handlers: ReadonlyMap<string, ActionHandlerValue>): Record<string, NxCanonicalValue> {
  const output: Record<string, NxCanonicalValue> = {};
  for (const [name, handler] of handlers) {
    output[name] = internal(handler);
  }
  return output;
}

/**
 * Splits a component's handler properties from its declared props. A property named `on<Emit>` for
 * an emit the component declares is a handler property: it is not a prop, a body cannot read it,
 * and it goes around normalization to ride on the descriptor or the instance. Its value must be a
 * handler for that very emit of that very component. A handler under any other name matches no
 * emit, and an `ActionHandler` record names a handler only through a parent instance.
 */
export function splitHandlerProperties(
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  input: Readonly<Record<string, NxCanonicalValue>>,
  path: string,
): { fields: Record<string, NxCanonicalValue>; handlers: Map<string, ActionHandlerValue> } {
  const component = declaration.kind;
  if (component.tag !== "component") {
    fail("nx-ir-component", `'${declaration.name}' is not a component.`);
  }
  const componentKey = `${linked.module.identity}::${declaration.name}`;
  const emitsByProperty = new Map(component.emits.map((emit) => [handlerPropertyName(emit.name), emit]));
  const fields: Record<string, NxCanonicalValue> = {};
  const handlers = new Map<string, ActionHandlerValue>();
  for (const [key, value] of Object.entries(input)) {
    const emit = emitsByProperty.get(key);
    if (emit === undefined) {
      if (isActionHandler(value)) {
        fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': '${declaration.name}' emits nothing a handler named '${key}' would answer.`);
      }
      fields[key] = value;
      continue;
    }
    if (isCanonicalActionHandler(value)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': an ActionHandler record names a handler only through a parent instance.`);
    }
    if (!isActionHandler(value)) {
      fail("nx-ir-type", `Expected ${path}.${key} to be an action handler for ${declaration.name}.${emit.name}.`);
    }
    if (value.component !== componentKey || value.emit !== emit.name) {
      // Two components of one name in different modules are told apart by their keys.
      const [expected, got] =
        value.componentName === declaration.name ? [componentKey, value.component] : [declaration.name, value.componentName];
      fail(
        "nx-ir-type",
        `Expected ${path}.${key} to be an action handler for ${expected}.${emit.name}, got one for ${got}.${value.emit}.`,
      );
    }
    handlers.set(key, value);
  }
  return { fields, handlers };
}

/**
 * Replaces every `ActionHandler` record in host-supplied props, at any depth, by the handler the
 * parent instance holds under its token. Without a parent such a record names nothing.
 *
 * <para>Only lists and plain records are walked: a value of a class of the runtime's (a fragment, a
 * function reference) and a handler the runtime made (a plain object noted in `madeHandlers`) are
 * no record a host wrote and are kept as they are. Their fields lead to modules and frames, which a
 * walk would copy and could follow without end (review RF72 and RF77 of add-lean-live-tree).</para>
 */
function resolveParentHandlers(
  value: NxCanonicalValue,
  parent: NxComponentInstance | undefined,
  path: string,
): NxCanonicalValue {
  if (Array.isArray(value)) {
    return value.map((item, index) => resolveParentHandlers(item, parent, `${path}[${index}]`));
  }
  if (!isObject(value) || !isPlainRecord(value) || isActionHandler(value)) {
    return value;
  }
  if (isCanonicalActionHandler(value)) {
    if (parent === undefined) {
      fail("nx-ir-boundary-field", `Unknown field ${path}: an ActionHandler record names a handler only through a parent instance.`);
    }
    const token = value.token;
    const handler = typeof token === "string" ? parent.handlers.get(token) : undefined;
    if (handler === undefined) {
      fail("nx-ir-handler-token", `Unknown handler token '${String(token)}' at ${path} for the '${parent.component}' instance.`);
    }
    return internal(handler);
  }
  const output: Record<string, NxCanonicalValue> = {};
  for (const [key, item] of Object.entries(value)) {
    output[key] = resolveParentHandlers(item, parent, `${path}.${key}`);
  }
  return output;
}

/** Whether `value` is a record written as an object literal, not an object of a class. */
function isPlainRecord(value: object): boolean {
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

export function resolveParentHandlersInProps(
  props: Readonly<Record<string, NxCanonicalValue>>,
  parent: NxComponentInstance | undefined,
  path: string,
): Record<string, NxCanonicalValue> {
  return resolveParentHandlers(props, parent, path) as Record<string, NxCanonicalValue>;
}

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
export function canonicalizeRendered(
  value: NxCanonicalValue,
  generation?: number,
  payer?: EvalContext,
  report?: { readonly origins: RecordOrigins; readonly entries: NxOriginEntry[] },
): { value: NxCanonicalValue; handlers: Map<string, ActionHandlerValue> } {
  const handlers = new Map<string, ActionHandlerValue>();
  const paid = budgeted(payer);
  // The item indices and field names from the value to the item walked, while a report is
  // collected. They are joined into a JSON pointer only for a record with an origin, so a walk
  // over records without one, a host's own data say, builds no strings.
  const path: (string | number)[] | undefined = report === undefined ? undefined : [];
  const walk = (item: NxCanonicalValue): NxCanonicalValue => {
    if (paid !== undefined) {
      charge(paid, undefined, writtenCost(item));
    }
    if (Array.isArray(item)) {
      const output: NxCanonicalValue[] = [];
      for (let index = 0; index < item.length; index += 1) {
        path?.push(index);
        output.push(walk(item[index]!));
        path?.pop();
      }
      return output;
    }
    if (!isObject(item)) {
      return item;
    }
    if (isActionHandler(item)) {
      const record: Record<string, NxCanonicalValue> = { $type: actionHandlerTypeName, action: item.action.declaration.name };
      if (generation !== undefined) {
        const token = `h${generation}-${handlers.size + 1}`;
        handlers.set(token, item);
        record.token = token;
      }
      return record;
    }
    if (isFunctionReference(item)) {
      return functionRecord(item);
    }
    if (report !== undefined) {
      const origin = report.origins.get(item);
      const span = origin?.linked.module.artifact.nodeSpan(origin.node);
      if (origin !== undefined && span !== undefined) {
        const pointer = path!.map((segment) => `/${typeof segment === "number" ? segment : pointerToken(segment)}`).join("");
        const callSites = origin.callSites?.flatMap(site => {
          const span = site.linked.module.artifact.nodeSpan(site.node);
          return span === undefined ? [] : [{ module: site.linked.module.identity, start: span[0], end: span[1] }];
        });
        report.entries.push({ path: pointer, module: origin.linked.module.identity, start: span[0], end: span[1],
          ...(callSites === undefined ? {} : { callSites }) });
      }
    }
    // Keys are visited in sorted order so the numbering matches, and written back in their own
    // order so the output reads as the declaration does.
    const canonical = new Map<string, NxCanonicalValue>();
    for (const key of Object.keys(item).sort()) {
      // The discriminator is the record's type, not a value it holds.
      if (key === "$type") {
        canonical.set(key, item[key]!);
        continue;
      }
      path?.push(key);
      canonical.set(key, walk(item[key]!));
      path?.pop();
    }
    // An update record is the one place the canonical encoding writes `null`: a present empty
    // field is a cleared one, and key presence is what carries that, so the value is `null`
    // rather than the empty array an empty `*` field would be.
    const isUpdate = typeof item.$type === "string" && item.$type.endsWith(".Update");
    const output: Record<string, NxCanonicalValue> = {};
    for (const key of Object.keys(item)) {
      const value = canonical.get(key)!;
      output[key] = isUpdate && key !== "$type" && isEmptyValue(value) ? null : value;
    }
    return output;
  };
  return { value: walk(value), handlers };
}

/** A field name as one token of a JSON pointer: `~` is written `~0` and `/` is written `~1`. */
function pointerToken(name: string): string {
  return name.replaceAll("~", "~0").replaceAll("/", "~1");
}

/**
 * Writes the value a call returns for the host, as {@link canonicalizeRendered} does, and, when
 * the host gave an origins report, collects the origin of each record written into the call's
 * entries: the function's value, or the rendered output.
 */
export function reportedOutput(
  value: NxCanonicalValue,
  generation: number | undefined,
  payer: EvalContext,
): { value: NxCanonicalValue; handlers: Map<string, ActionHandlerValue> } {
  const evaluation = payer.evaluation;
  const origins = evaluation.origins;
  return canonicalizeRendered(value, generation, payer, evaluation.recording && origins !== undefined ? { origins, entries: evaluation.entries } : undefined);
}

/**
 * What writing `item` for the host costs, apart from the values inside it: one for a value, a
 * sequence and the empty value included, and one more for every 64 UTF-16 code units of a string,
 * of a record's type name and of each of its field names, which are text written with it. A
 * declared name is short and costs nothing; one a host supplied may not be. Every value costs one
 * because every value takes a place in what is written: a list of empty values is as long to copy
 * as a list of numbers. A `null`, which only a value the host passed at `object` can hold, is the
 * empty value and one value.
 */
function writtenCost(item: NxCanonicalValue): number {
  if (typeof item === "string") {
    return 1 + lengthCost(item);
  }
  if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
    return 1;
  }
  let cost = 1;
  for (const key of Object.keys(item)) {
    const text = key === "$type" ? item.$type : key;
    if (typeof text === "string") {
      cost += lengthCost(text);
    }
  }
  return cost;
}

/** What reading `text` costs beyond the value it belongs to: one operation for every 64 UTF-16 code units. */
export function lengthCost(text: string): number {
  return Math.floor(text.length / TEXT_UNITS);
}

/**
 * The context to charge a walk over a value to, or `undefined` when the evaluation has no budget:
 * nothing reads its count, so the walk skips the charges and whatever only a count needs.
 */
export function budgeted(context: EvalContext | undefined): EvalContext | undefined {
  return context === undefined || context.evaluation.maxOperations === undefined ? undefined : context;
}

/**
 * Charges `payer` for values returned to the host as they are, as `canonicalizeRendered` charges
 * for the ones it rewrites, so that what a call returns costs the same in every runtime whether or
 * not this one has to copy it. Nothing reads the count of an evaluation with no budget, so the
 * walk is made only under one.
 */
function chargeWrittenFields(fields: Readonly<Record<string, NxCanonicalValue>>, payer: EvalContext): void {
  if (payer.evaluation.maxOperations === undefined) {
    return;
  }
  const walk = (item: NxCanonicalValue): void => {
    charge(payer, undefined, writtenCost(item));
    if (Array.isArray(item)) {
      item.forEach(walk);
      return;
    }
    if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
      return;
    }
    for (const key of Object.keys(item)) {
      if (key !== "$type") {
        walk(item[key]!);
      }
    }
  };
  for (const key of Object.keys(fields)) {
    walk(fields[key]!);
  }
}

function freezeInstance(instance: NxComponentInstance): NxComponentInstance {
  Object.freeze(instance.props);
  Object.freeze(instance.state);
  return Object.freeze(instance);
}

/** Constructs a host-supplied action against the record the emit declares, defaults and all. */
function normalizeActionInput(
  program: NxPreparedProgram,
  action: { linked: LinkedModule; declaration: PreparedDeclaration },
  input: Readonly<Record<string, NxCanonicalValue>>,
  path: string,
  evaluation: Evaluation,
): NxRecordObject {
  const expected = action.declaration.name;
  const kind = action.declaration.kind;
  if (kind.tag !== "record") {
    fail("nx-ir-type", `'${expected}' is not an action record.`);
  }
  const { $type: discriminator, ...rest } = input;
  if (discriminator !== undefined && discriminator !== expected) {
    fail("nx-ir-type", `Expected ${path} to be a '${expected}' action, got '${String(discriminator)}'.`);
  }
  return carryOrigin(
    { $type: expected, ...normalizeFields(program, action.linked, action.declaration, kind.fields, rest, [], path, false, evaluation) },
    input,
    evaluation,
  );
}

/**
 * Runs a handler: the action is constructed against the record the handler accepts, the body runs
 * over the captured frame with `action` in its slot, and, for a handler its own component
 * dispatches, `live` names that component and its working state, whose slots the body reads
 * instead of what was captured. The result is one record or a non-empty list of them.
 */
export function invokeHandler(
  program: NxPreparedProgram,
  handler: ActionHandlerValue,
  action: Readonly<Record<string, NxCanonicalValue>>,
  live: {
    readonly component: Extract<PreparedDeclarationKind, { tag: "component" }>;
    readonly state: Readonly<Record<string, NxCanonicalValue>>;
  } | undefined,
  evaluation: Evaluation,
): NxCanonicalValue[] {
  const label = `${handler.componentName}.${handler.emit}`;
  const expected = handler.action.declaration.name;
  if (action.$type !== expected) {
    fail("nx-ir-type", `Expected an action of type '${expected}' for handler ${label}, got '${String(action.$type)}'.`);
  }
  const normalizedAction = normalizeActionInput(program, handler.action, action, `${label} action`, evaluation);
  const frame = handler.captured.slice();
  if (live !== undefined) {
    live.component.state.forEach((field, index) => {
      frame[live.component.props.length + index] = live.state[field.name] ?? [];
    });
  }
  frame[handler.actionSlot] = normalizedAction;
  const context: EvalContext = {
    program,
    linked: handler.linked,
    declaration: handler.declaration,
    frame,
    evaluation,
    depth: 0,
  };
  // What a handler returns is written to state, emitted or an effect: settled.
  const result = withCapturedOverrides(context, handler.body, handler.environment, () =>
    settleValue(context, evalNode(handler.body, context)),
  );
  const results = Array.isArray(result) ? result.slice() : [result];
  if (results.length === 0) {
    fail("nx-ir-handler-result", `Handler ${label} returned an empty list; a handler returns an action, an update record, or a list of them.`);
  }
  for (const item of results) {
    if (!isObject(item) || typeof item.$type !== "string") {
      fail("nx-ir-handler-result", `Handler ${label} returned ${JSON.stringify(item)}; a handler returns an action, an update record, or a list of them.`);
    }
  }
  return results;
}

/** Whether `value` is the update record of the state record with `stateKey`. */
export function isUpdateRecordFor(value: NxCanonicalValue, program: NxPreparedProgram, stateKey: string): boolean {
  if (!isObject(value) || typeof value.$type !== "string") {
    return false;
  }
  return program.nominalShapesFor(value.$type).some((shape) => {
    // A record's discriminator is its declaration name; a union case's never names an update record.
    const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
    return (
      declaration !== undefined &&
      declaration.kind.tag === "record" &&
      declaration.kind.updateTarget !== undefined &&
      declarationKey(shape.linked, declaration.kind.updateTarget) === stateKey
    );
  });
}

/**
 * The handlers this runtime made. A value the host passes can carry the tag a handler has, so the
 * tag does not make one: such a value is a record, entered and paid for like any other.
 */
export const madeHandlers = new WeakSet<object>();

export function isActionHandler(value: unknown): value is ActionHandlerValue {
  return typeof value === "object" && value !== null && madeHandlers.has(value);
}

/** A rendered handler as a host sees it: the record canonical output carries in a handler's place. */
function isCanonicalActionHandler(value: unknown): value is Record<string, NxCanonicalValue> & { readonly $type: "ActionHandler" } {
  return isObject(value) && value.$type === actionHandlerTypeName;
}
