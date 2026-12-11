/**
 * Evaluation over the node table: one call's state, the node kinds, content, normalization and the
 * operators.
 */

import { nxStandardColor } from "./color.js";
import { nxStandardMath } from "./math.js";
import {
  MAX_EXPRESSION_NESTING, NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_RANGE_LENGTH, NxOriginEntry, NxRuntimeOptions,
  NxRuntimeOrigins, NxRuntimeUsage, TEXT_UNITS,
} from "./limits.js";
import {
  NX_IR_NONE, NxIrRuntimeError, NxPreparedModule, PreparedDeclaration, PreparedDeclarationKind, PreparedDeclaredParam,
  PreparedField, PreparedType, TextType, admitsEmpty, admitsMany, binaryOperators, constantKinds, constrainedInterval,
  diagnostic, fail, failLimit, float32Text, float64Cells, float64View, intervalAdmits, intervalNumberText, intervalText,
  intrinsicNames, isObjectType, littleEndian, nodeKinds, unaryOperators,
} from "./image.js";
import { LinkedModule, NominalShape, NxPreparedProgram, programOf } from "./link.js";
import {
  InputMeasure, NxCanonicalValue, NxHostRecord, NxHostValue, decodeHostRecord, isPlainInput, measureRecord,
  measureValue, measureValues, readHostValue, requireHostList, requirePlainRecord,
} from "./host.js";
import {
  DerivedSource, EnvironmentLayerContent, EnvironmentState, EnvironmentTrack, EvaluatedOverride, NxEnvironment, beginEnvironment, bundleEntriesOf,
  capturedOverrides, derivedOf, environmentField, environmentIndex, evalEnvironmentBundle, evalEnvironmentProvide,
  evalEnvironmentRead, newEnvironmentState, nodeChildren, pushEnvironmentLayer, rootEnvironment, slotsRead,
  stampEnvironment,
} from "./environment.js";
import {
  ActionHandlerValue, NxComponentInstance, budgeted, canonicalizeRendered, handlerObject, isActionHandler, lengthCost,
  madeHandlers, reportedOutput, splitHandlerProperties,
} from "./lifecycle.js";

/** The `$type` of the prelude's range record. Its field names are `integerRange`'s. */
const rangeTypeName = "Range";

/** The `$type` of a rendered handler, and of the batch entry that invokes one by token. */
export const actionHandlerTypeName = "ActionHandler";
export const handlerInvocationTypeName = "ActionHandlerInvocation";
/** The `$type` of a rendered function value: a reference to a declaration by module and name. */
const functionTypeName = "Function";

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
export function integerRange(value: NxCanonicalValue): { start: number; count: number } | undefined {
  if (!isObject(value)) {
    return undefined;
  }
  const record = value;
  if (record["$type"] !== rangeTypeName) {
    return undefined;
  }
  const start = record["start"];
  const end = record["end"];
  const endInclusive = record["endInclusive"];
  if (
    typeof start !== "number" ||
    typeof end !== "number" ||
    typeof endInclusive !== "boolean" ||
    !Number.isSafeInteger(start) ||
    !Number.isSafeInteger(end)
  ) {
    return undefined;
  }
  const count = end > start ? end - start + (endInclusive ? 1 : 0) : end === start && endInclusive ? 1 : 0;
  return { start, count };
}

export function evaluateFunction(
  program: NxPreparedProgram | NxPreparedModule,
  name: string,
  args: readonly (NxHostValue | undefined)[] = [],
  options: NxRuntimeOptions = {},
): NxCanonicalValue {
  return evaluate(options, (input) => measureValues(input, args), (evaluation) => {
    requireHostList(args, `the arguments of '${name}'`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const declaration = linkedProgram.functionEntrypoints.get(name);
    if (declaration === undefined || declaration.kind.tag !== "function") {
      fail("nx-ir-missing-entrypoint", `Function entrypoint '${name}' was not found.`);
    }
    // Counted before any is read, so a list far longer than the function takes is refused for
    // its length and is not copied.
    requireArgumentCount(declaration.name, declaration.kind.params, args.length);
    const read = readHostArguments(args, declaration.kind.params, evaluation);
    const result = invokeFunction(linkedProgram, linkedProgram.entry, declaration, read, evaluation, 0, true);
    return entryResult(declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation), result);
  });
}

// ------------------------------------------------------------------------------------------------
// Evaluation over the node table
// ------------------------------------------------------------------------------------------------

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
export function noteRenderSlot(evaluation: Evaluation, slot: number, propsOnly: boolean): void {
  if (propsOnly && slot >= evaluation.renderState[0] && slot < evaluation.renderState[1]) {
    return;
  }
  evaluation.renderRead[slot] = true;
}

/**
 * A construction the template engine left unevaluated: what it constructs, where, and what its
 * nodes read. Only a call the engine makes holds one. Placing it instantiates its template; an
 * operation that needs what it holds evaluates it, as ordinary evaluation would have where it was
 * written ({@link EngineHooks.forced}).
 */
export class NxFragment {
  constructor(
    readonly linked: LinkedModule,
    readonly declaration: PreparedDeclaration,
    readonly depth: number,
    /** The construction node, and the template node it is the root of. */
    readonly node: number,
    readonly template: number,
    readonly tnode: number,
    /** The `$type` its construction gives. */
    readonly typeName: string,
    /** Whether it constructs a record or a union case, which holds the environment it was made in. */
    readonly isData: boolean,
    /** The slots its nodes read, as the frame held them where it was made. */
    readonly frame: readonly NxCanonicalValue[],
    /** The overrides written around it, as a handler made there would capture them. */
    readonly around: readonly NxCanonicalValue[],
    /** For data, the whole environment it was made in, as `$env` entries. */
    readonly environment: readonly NxCanonicalValue[],
    /** The overrides stamped on it since, outermost first. */
    readonly stamps: readonly NxCanonicalValue[],
    /** The namespace context it was made in, for a node that is not its template's root. */
    readonly ns: number | undefined,
    /** The `envContent` node that yielded it, when one did. */
    readonly deferred: number | undefined,
    /** The scope of the computation that made it. */
    readonly scope: unknown,
    /** Whether it reads the cells of that scope where its frame holds no slot of its own. */
    readonly through: boolean = false,
  ) {}

  /** The fragment as a value the evaluator carries. */
  get value(): NxCanonicalValue {
    return this as unknown as NxCanonicalValue;
  }

  /** The fragment with other stamps or another `deferred`. */
  with(change: { stamps?: readonly NxCanonicalValue[]; deferred?: number; frame?: readonly NxCanonicalValue[] }): NxFragment {
    return new NxFragment(
      this.linked, this.declaration, this.depth, this.node, this.template, this.tnode, this.typeName, this.isData,
      change.frame ?? this.frame, this.around, this.environment, change.stamps ?? this.stamps, this.ns,
      change.deferred ?? this.deferred, this.scope, this.through,
    );
  }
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
  takeKept(evaluation: Evaluation, key: unknown, start: number): { value: NxCanonicalValue } | undefined;
  /** Before a derived result is evaluated. Returns what {@link endDerived} takes. */
  beginDerived(): unknown;
  /**
   * After a derived result was evaluated: keeps it when it is a place's, adding to `track` what it
   * holds of the place, and returns its variant when it was kept and whether the call's own reuse
   * may hold it.
   */
  endDerived(
    mark: unknown, evaluation: Evaluation, key: unknown, source: DerivedSource | undefined, value: NxCanonicalValue, track: EnvironmentTrack,
    passed: number | undefined,
  ): { readonly variant: number | undefined; readonly reusable: boolean };
  /** Notes that the evaluation under way made a handler, which belongs to the scope running. */
  madeHandler(capturesOverrides: boolean): unknown;
}

/** `value`, evaluated if it is a fragment: for an operation that needs what a fragment holds. */
export function force(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue {
  return value instanceof NxFragment ? context.evaluation.engine!.forced(context, value) : value;
}

/** Whether `value` holds a fragment at any depth. */
export function holdsFragment(value: NxCanonicalValue): boolean {
  if (value instanceof NxFragment) {
    return true;
  }
  if (Array.isArray(value)) {
    return value.some(holdsFragment);
  }
  if (isObject(value) && Object.getPrototypeOf(value) === Object.prototype && !isActionHandler(value)) {
    for (const key in value) {
      if (holdsFragment(value[key]!)) {
        return true;
      }
    }
  }
  return false;
}

/**
 * `value` with every fragment it holds evaluated, at any depth. With `deferred`, a fragment an
 * `envContent` node yielded is evaluated too, as `==` and a write to state need; without, it stays
 * as it is, as the formula it stands for would, with its captures forced the same way.
 */
export function forceHeld(context: EvalContext, value: NxCanonicalValue, deferred: boolean): NxCanonicalValue {
  if (context.evaluation.engine === undefined || !holdsFragment(value)) {
    return value;
  }
  if (value instanceof NxFragment) {
    if (value.deferred !== undefined && !deferred) {
      return value.frame.some(holdsFragment)
        ? value.with({ frame: value.frame.map((captured) => (captured === undefined ? captured : forceHeld(context, captured, false))) }).value
        : value;
    }
    return forceHeld(context, force(context, value), deferred);
  }
  if (Array.isArray(value)) {
    return value.map((item) => forceHeld(context, item, deferred));
  }
  const forced: Record<string, NxCanonicalValue> = {};
  for (const [key, field] of Object.entries(value as Record<string, NxCanonicalValue>)) {
    forced[key] = forceHeld(context, field, deferred);
  }
  return carryOrigin(forced, value as object, context.evaluation);
}

/** Runs `work` with every construction it evaluates evaluated as ordinary evaluation evaluates it. */
export function forcing<T>(evaluation: Evaluation, work: () => T): T {
  const engine = evaluation.engine;
  if (engine === undefined) {
    return work();
  }
  engine.forcing += 1;
  try {
    return work();
  } finally {
    engine.forcing -= 1;
  }
}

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
export const instanceOrigins = new WeakMap<NxComponentInstance, RecordOrigins>();

/** Records that node `nodeIndex` of `context` constructed `record`, in a call given an origins report. */
export function originated<T extends object>(record: T, context: EvalContext, nodeIndex: number): T {
  const evaluation = context.evaluation;
  if (evaluation.recording) {
    evaluation.origins!.set(record, {
      linked: context.linked, node: nodeIndex,
      ...(evaluation.callSites === undefined ? {} : { callSites: evaluation.callSites.slice().reverse() }),
    });
  }
  return record;
}

/** Gives `record`, rebuilt from `from`, the origin `from` has, in a call that keeps track of origins. */
export function carryOrigin<T extends object>(record: T, from: object, evaluation: Evaluation): T {
  const origins = evaluation.origins;
  if (origins !== undefined) {
    const origin = origins.get(from);
    if (origin !== undefined) {
      origins.set(record, origin);
    }
  }
  return record;
}

/**
 * The `nx-ir-resource-limit` diagnostic, naming the `engine` limit, that a `RangeError` of the
 * JavaScript engine is reported as.
 */
export function engineLimit(error: RangeError): NxIrRuntimeError {
  return new NxIrRuntimeError([
    {
      severity: "error",
      code: "nx-ir-resource-limit",
      message: `The evaluation reached a limit of the JavaScript engine: ${error.message}`,
      limit: { name: "engine" },
    },
  ]);
}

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
export function evaluate<T>(options: NxRuntimeOptions, input: (measure: InputMeasure) => void, run: (evaluation: Evaluation) => T): T {
  // The reports are cleared before anything else can refuse the call, so that an object the host
  // gave to an earlier call never shows that call's numbers or entries for this one. Each is
  // cleared before either is refused, so one the runtime cannot write to leaves the other cleared.
  let refusal: unknown;
  const cleared = <R>(clear: () => R): R | undefined => {
    try {
      return clear();
    } catch (error) {
      refusal ??= error;
      return undefined;
    }
  };
  const usage = cleared(() => clearedUsage(options.usage));
  const origins = cleared(() => clearedOrigins(options.origins));
  if (refusal !== undefined) {
    throw refusal;
  }
  const maxOperations = options.maxOperations;
  if (maxOperations !== undefined && !(Number.isSafeInteger(maxOperations) && maxOperations >= 0)) {
    fail("nx-ir-options", `The maxOperations option must be a non-negative safe integer, got ${String(maxOperations)}.`);
  }
  const maxInputSize = options.maxInputSize;
  if (maxInputSize !== undefined && !(Number.isSafeInteger(maxInputSize) && maxInputSize >= 0)) {
    fail("nx-ir-options", `The maxInputSize option must be a non-negative safe integer, got ${String(maxInputSize)}.`);
  }
  const evaluation: Evaluation = {
    maxCallDepth: options.maxCallDepth ?? NX_DEFAULT_MAX_CALL_DEPTH,
    maxRangeLength: options.maxRangeLength ?? NX_DEFAULT_MAX_RANGE_LENGTH,
    maxOperations,
    remaining: maxOperations ?? Infinity,
    nesting: 0,
    defaultFailed: false,
    origins: origins === undefined ? undefined : new WeakMap(),
    recording: origins !== undefined,
    entries: [],
    callSites: origins?.includeCallSites === true ? [] : undefined,
    environment: options.environment ?? rootEnvironment,
    env: newEnvironmentState(),
    engine: undefined,
    renderFrame: undefined,
    renderRead: [],
    renderState: [0, 0],
  };
  if (!(evaluation.environment instanceof NxEnvironment)) {
    fail("nx-ir-options", "The environment option must be an environment made with environment(values).");
  }
  let inputSize: number | undefined;
  try {
    if (maxInputSize !== undefined) {
      const measure: InputMeasure = { size: 0, limit: maxInputSize };
      input(measure);
      if (measure.size > maxInputSize) {
        failLimit({ name: "maxInputSize", value: maxInputSize }, `The call's input is larger than its limit of ${maxInputSize}.`);
      }
      inputSize = measure.size;
    }
    const result = run(evaluation);
    if (origins !== undefined) {
      // As for `usage` below: a write to the host's object that fails is dropped.
      try {
        origins.entries = evaluation.entries;
      } catch {
        // Dropped.
      }
    }
    return result;
  } catch (error) {
    if (error instanceof RangeError) {
      throw engineLimit(error);
    }
    throw error;
  } finally {
    if (usage !== undefined) {
      // The object is the host's, and a write to it can run the host's code. Whatever that does,
      // the call's own outcome stands.
      try {
        if (maxOperations !== undefined) {
          usage.operations = maxOperations - evaluation.remaining;
        }
        if (inputSize !== undefined) {
          usage.inputSize = inputSize;
        }
      } catch {
        // Dropped: see above.
      }
    }
  }
}

/**
 * The `usage` object of a call's options with both of its members removed, ready for the call's
 * report, or `undefined` when the host gave none. The object must be one the runtime can write to,
 * and writing is the test: both members are set and then removed, and a value that is no object,
 * or on which either step throws, is refused. Removing a member a frozen object does not have
 * succeeds, so removing alone would not find one.
 */
function clearedUsage(usage: unknown): NxRuntimeUsage | undefined {
  if (usage === undefined) {
    return undefined;
  }
  if (typeof usage !== "object" || usage === null) {
    fail("nx-ir-options", `The usage option must be an object the runtime can write to, got ${usage === null ? "null" : typeof usage}.`);
  }
  const sink = usage as NxRuntimeUsage;
  try {
    sink.operations = 0;
    sink.inputSize = 0;
    delete sink.operations;
    delete sink.inputSize;
    delete sink.fuel;
  } catch {
    fail("nx-ir-options", "The usage option must be an object the runtime can write to: its members could not be set and removed.");
  }
  return sink;
}

/**
 * The `origins` object of a call's options with its `entries` set to an empty list, ready for the
 * call's report, or `undefined` when the host gave none. Setting the member is the test that the
 * object is one the runtime can write to: a value that is no object, or on which it throws, is
 * refused.
 */
function clearedOrigins(origins: unknown): NxRuntimeOrigins | undefined {
  if (origins === undefined) {
    return undefined;
  }
  if (typeof origins !== "object" || origins === null) {
    fail("nx-ir-options", `The origins option must be an object the runtime can write to, got ${origins === null ? "null" : typeof origins}.`);
  }
  const sink = origins as NxRuntimeOrigins;
  try {
    sink.entries = [];
  } catch {
    fail("nx-ir-options", "The origins option must be an object the runtime can write to: its entries could not be set.");
  }
  if (sink.includeCallSites !== undefined && typeof sink.includeCallSites !== "boolean") {
    fail("nx-ir-options", "The origins includeCallSites option must be a boolean.");
  }
  return sink;
}

/**
 * Charges `amount` operations, failing before the operation is performed when the budget does not
 * cover it. The failure names the declaration of `context` and, when the charge is for a node,
 * that node's span; a charge for work no node did, such as writing a result for the host, has none.
 */
export function charge(context: EvalContext, nodeIndex: number | undefined, amount: number): void {
  if ((context.evaluation.remaining -= amount) < 0) {
    budgetExhausted(context, nodeIndex, amount);
  }
}

/** The context a charge is made in when it is for a declaration as a whole and not for a node of it. */
export function declarationContext(
  program: NxPreparedProgram,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  evaluation: Evaluation,
): EvalContext {
  return { program, linked, declaration, frame: [], evaluation, depth: 0 };
}

/**
 * Fails an evaluation whose budget did not cover a charge of `amount`. The charge was subtracted
 * before it was tested and was not made, so it is put back: what is left is what the call had
 * before the charge it was refused, which is what the usage report counts from.
 */
function budgetExhausted(context: EvalContext, nodeIndex: number | undefined, amount: number): never {
  context.evaluation.remaining += amount;
  const budget = context.evaluation.maxOperations!;
  failLimit({ name: "maxOperations", value: budget }, `The evaluation exceeded its budget of ${budget} operations.`, context, nodeIndex);
}

/**
 * A function as a value: a reference to a declaration of a linked module. It captures nothing,
 * so two references are equal exactly when they name one declaration, which is what its JSON
 * form — the canonical `Function` record — compares by.
 */
class FunctionReferenceValue {
  readonly $nxKind = "functionReference" as const;
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;

  constructor(linked: LinkedModule, declaration: PreparedDeclaration) {
    this.linked = linked;
    this.declaration = declaration;
  }

  toJSON(): NxCanonicalValue {
    return functionRecord(this);
  }
}

/** The canonical record of a function value: `{ $type: "Function", module, name }`. */
export function functionRecord(reference: FunctionReferenceValue): NxCanonicalValue {
  return { $type: functionTypeName, module: reference.linked.module.identity, name: reference.declaration.name };
}

/**
 * The record a function value renders as, and the one a host supplies where a function value is
 * expected. Read it from a member declared at a function type, and call it with `callFunction`.
 */
export type NxFunctionRecord = {
  readonly $type: "Function";
  readonly module: string;
  readonly name: string;
};

/** The `Function` record a host supplies where a function value is expected, if `value` is one. */
function asFunctionRecord(value: unknown): { module: string; name: string } | undefined {
  if (!isObject(value) || value.$type !== functionTypeName) {
    return undefined;
  }
  const { module, name } = value;
  if (typeof module !== "string" || typeof name !== "string") {
    return undefined;
  }
  return { module, name };
}

/**
 * Resolves a host-supplied `Function` record to the declaration it names, failing by name when
 * the linked program has no such module or function.
 */
function resolveFunctionRecord(program: NxPreparedProgram, record: { module: string; name: string }, path: string): FunctionReferenceValue {
  const linked = program.modulesByIdentity.get(record.module);
  if (linked === undefined) {
    fail("nx-ir-function-value", `${path} names function '${record.name}' of module '${record.module}', which the program does not link.`);
  }
  const declaration = linked.module.declarationsByName.get(record.name);
  if (declaration === undefined || declaration.kind.tag !== "function") {
    fail("nx-ir-function-value", `${path} names function '${record.name}', which module '${record.module}' does not declare.`);
  }
  return new FunctionReferenceValue(linked, declaration);
}

/** An internal value smuggled through `NxCanonicalValue` positions until the boundary. */
export function internal(value: FunctionReferenceValue | ActionHandlerValue): NxCanonicalValue {
  return value as unknown as NxCanonicalValue;
}

export function resolveReference(linked: LinkedModule, slot: number, name: string): { linked: LinkedModule; declaration: PreparedDeclaration } {
  const target = linked.slots[slot];
  if (target === undefined) {
    fail("nx-ir-reference", `Module '${linked.module.identity}' has no module at slot ${slot}.`);
  }
  const declaration = target.module.declarationsByName.get(name);
  if (declaration === undefined) {
    fail("nx-ir-reference", `Module '${target.module.identity}' does not declare '${name}'.`);
  }
  return { linked: target, declaration };
}

/**
 * Calls a function with its arguments by position. An argument that is `undefined`, or past the
 * end of `args`, was left out: the function fills its parameter with the default it declares,
 * evaluated here after the parameters before it, or with empty when the parameter is optional.
 *
 * `fromHost` says the call is the one a host made through `evaluateFunction` or `callFunction`,
 * and not one a body or a default makes: a failure in an argument of that call names the argument.
 */
function invokeFunction(
  program: NxPreparedProgram,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  args: readonly (NxCanonicalValue | undefined)[],
  evaluation: Evaluation,
  depth: number,
  fromHost: boolean,
): NxCanonicalValue {
  const maxCallDepth = evaluation.maxCallDepth;
  if (depth > maxCallDepth) {
    failLimit({ name: "maxCallDepth", value: maxCallDepth }, `Maximum NX IR call depth ${maxCallDepth} was exceeded.`);
  }
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${declaration.name}' is not a function.`);
  }
  const context = bindParameters(program, linked, declaration, args, evaluation, depth, fromHost);
  const result = evalNode(kind.body, context);
  return kind.result === undefined
    ? result
    : normalizeValue(context, kind.result, result, `return value for '${declaration.name}'`);
}

/**
 * Binds the parameters of the function `declaration` to `args`, each normalized at its type, a
 * default evaluated for one left out, and returns the context whose frame holds them.
 */
export function bindParameters(
  program: NxPreparedProgram,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  args: readonly (NxCanonicalValue | undefined)[],
  evaluation: Evaluation,
  depth: number,
  fromHost: boolean,
): EvalContext {
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${declaration.name}' is not a function.`);
  }
  requireArgumentCount(declaration.name, kind.params, args.length);
  const frame: NxCanonicalValue[] = [];
  const context: EvalContext = { program, linked, declaration, frame, evaluation, depth };
  const bind = (param: PreparedDeclaredParam, arg: NxCanonicalValue | undefined): NxCanonicalValue => {
    let value: NxCanonicalValue;
    if (arg !== undefined) {
      // Body content reaches the content parameter as the list of children the emitter
      // gathered, and a child that is itself a list is spliced, as it is for a component's
      // content.
      value = param.isContent && Array.isArray(arg) ? bindContent(arg, context) : arg;
    } else if (param.default >= 0) {
      value = evalNode(param.default, context);
    } else if (param.isOptional) {
      value = [];
    } else {
      fail("nx-ir-arguments", `Function '${declaration.name}' requires argument '${param.name}'.`);
    }
    return normalizeValue(context, param.ty, value, param.name);
  };
  kind.params.forEach((param, index) => {
    const arg = args[index];
    // A parameter the host gave nothing for and that has a default is the function's own to
    // fill: what its default raises is not in anything the host passed.
    if (!fromHost || (arg === undefined && param.default >= 0)) {
      frame[index] = bind(param, arg);
      return;
    }
    try {
      frame[index] = bind(param, arg);
    } catch (error) {
      throw error instanceof NxIrRuntimeError ? namingArgument(error, param.name, evaluation) : error;
    }
  });
  return context;
}

/**
 * The failure of the host's call in the binding of `argument`, with the argument named on each
 * diagnostic that is about the value the host passed: a boundary failure, a missing required
 * argument or a `Function` record that names no function. A default that failed while the value
 * was checked is not about that value whatever its code, and neither is a limit or a failure of
 * the image, which have other codes.
 */
function namingArgument(error: NxIrRuntimeError, argument: string, evaluation: Evaluation): NxIrRuntimeError {
  if (evaluation.defaultFailed || !error.diagnostics.some((diagnostic) => isAboutArgument(diagnostic.code))) {
    return error;
  }
  return new NxIrRuntimeError(
    error.diagnostics.map((diagnostic) => (isAboutArgument(diagnostic.code) ? { ...diagnostic, argument } : diagnostic)),
  );
}

function isAboutArgument(code: string): boolean {
  return code === "nx-ir-arguments" || code === "nx-ir-function-value" || code.startsWith("nx-ir-boundary-");
}

/** What the host passed for the parameter `name` of the function it called, read as a host value. */
function readHostArgument(value: NxHostValue, name: string, evaluation: Evaluation): NxCanonicalValue {
  try {
    return readHostValue(value, name);
  } catch (error) {
    throw error instanceof NxIrRuntimeError ? namingArgument(error, name, evaluation) : error;
  }
}

/** Refuses a call of `name` with more positional arguments than the function has parameters. */
function requireArgumentCount(name: string, params: readonly PreparedDeclaredParam[], count: number): void {
  if (count > params.length) {
    fail("nx-ir-arguments", `Function '${name}' expected at most ${params.length} arguments, got ${count}.`);
  }
}

/**
 * The positional arguments a host passed, which are no more than `params`, each read as a host
 * value by its parameter's name, all of them before the first is bound. One that is `undefined`,
 * or a hole, or past the end of `args`, was left out and stays so.
 */
function readHostArguments(
  args: readonly (NxHostValue | undefined)[],
  params: readonly PreparedDeclaredParam[],
  evaluation: Evaluation,
): (NxCanonicalValue | undefined)[] {
  return params.map((param, index) => {
    const arg = args[index];
    return arg === undefined ? undefined : readHostArgument(arg, param.name, evaluation);
  });
}

/**
 * The arguments a host passed by name, as the positional arguments of `params`, each read as a
 * host value by its parameter's name. The record of them is the host's too, and so is what it
 * holds under a name the function does not declare, which is dropped, as the subset rule allows,
 * but is read, and is in no argument.
 */
export function readNamedHostArguments(
  args: NxHostRecord,
  params: readonly PreparedDeclaredParam[],
  evaluation: Evaluation,
): (NxCanonicalValue | undefined)[] {
  requirePlainRecord(args, "the arguments callFunction is given");
  const declared = new Set(params.map((param) => param.name));
  for (const key of Object.keys(args)) {
    const value = args[key];
    if (!declared.has(key) && value !== undefined) {
      readHostValue(value, key);
    }
  }
  return params.map((param) => {
    const value = Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name] : undefined;
    return value === undefined ? undefined : readHostArgument(value, param.name, evaluation);
  });
}

function entryAt(context: EvalContext, index: number): Uint32Array {
  return context.linked.module.artifact.entry("nodes", index);
}

/** Evaluates the `count, node × count` list at `at` and returns the values and the position after it. */
function nodesAt(context: EvalContext, entry: Uint32Array, at: number): { values: NxCanonicalValue[]; next: number } {
  const count = entry[at]!;
  const values: NxCanonicalValue[] = [];
  for (let position = at + 1; position < at + 1 + count; position += 1) {
    values.push(evalNode(entry[position]!, context));
  }
  return { values, next: at + 1 + count };
}

/**
 * Evaluates the content children at `at`, splicing a child that evaluates to a list into the
 * content: a `for`, a braced sequence or a list-valued call among an element's children
 * contributes its items, not itself. This is the interpreter's rule for body content, and it is
 * what makes two `for` loops side by side, or a list-returning function among the children, read
 * as one list of children.
 */
function contentAt(context: EvalContext, nodeIndex: number, entry: Uint32Array, at: number): NxCanonicalValue[] {
  return itemsAt(context, nodeIndex, entry, at);
}

/**
 * Whether a body was written at `at`, which is the count of children the element was given.
 *
 * A body of one child that contributes nothing still counts, which is the whole reason this is
 * asked separately from how many values the body produced.
 */
function hasBodyAt(entry: Uint32Array, at: number): boolean {
  return entry[at] !== 0;
}

/** Evaluates the `count, node × count` list at `at` as the items of the sequence node `nodeIndex` builds. */
function itemsAt(context: EvalContext, nodeIndex: number, entry: Uint32Array, at: number): NxCanonicalValue[] {
  const count = entry[at]!;
  const items: NxCanonicalValue[] = [];
  for (let position = at + 1; position < at + 1 + count; position += 1) {
    evalItemInto(entry[position]!, context, nodeIndex, items);
  }
  return items;
}

/**
 * Appends what one item contributes to the sequence it sits in.
 *
 * A list value contributes its elements and every other value contributes itself. That is the
 * whole rule. A conditional that takes no branch needs no case here: it evaluates to the empty
 * value, which is the empty sequence, so it splices away like any other list-valued item, and a
 * conditional nested in one is no different.
 *
 * `builder` is the node building the sequence, which pays one operation for every item placed. The
 * items of a list are appended in a loop, which the engine does not limit as it does the arguments
 * of a spread.
 */
function evalItemInto(index: number, context: EvalContext, builder: number, items: NxCanonicalValue[]): void {
  const value = evalNode(index, context);
  if (Array.isArray(value)) {
    charge(context, builder, value.length);
    for (const item of value) {
      items.push(item);
    }
  } else {
    charge(context, builder, 1);
    items.push(value);
  }
}

/** The branch an `if` or `if … is` takes, `undefined` when it takes none. */
export function takenBranch(context: EvalContext, entry: Uint32Array, index: number): number | undefined {
  if (entry[0] === nodeKinds.if) {
    if (requireBoolean(context, index, evalNode(entry[1]!, context), "if condition")) {
      return entry[2]!;
    }
    return entry[3] === NX_IR_NONE ? undefined : entry[3]!;
  }
  // A pattern that tests fields tests the markup a formula's run gives, so the formula runs when
  // the first such pattern is reached. Any other pattern, a literal, a constant case, an interval
  // or `{}`, is answered by the formula as it is: a markup value it never equals, and one item.
  let scrutinee = evalNode(entry[1]!, context);
  let ran = false;
  const arms = entry[2]!;
  let position = 3;
  for (let arm = 0; arm < arms; arm += 1) {
    const patterns = entry[position]!;
    let matched = false;
    for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
      if (matched) {
        continue;
      }
      const node = entry[pattern]!;
      const kind = entryAt(context, node)[0];
      if (!ran && (kind === nodeKinds.record || kind === nodeKinds.unionCase || kind === nodeKinds.element || kind === nodeKinds.component)) {
        ran = true;
        scrutinee = runIfContent(context, index, force(context, scrutinee));
      }
      if (kind === nodeKinds.interval) {
        matched = intervalPatternMatches(context, scrutinee, node);
        continue;
      }
      let tested = evalPattern(context, node);
      if (context.evaluation.engine !== undefined && !isEmptyValue(tested) && !(isObject(tested) && typeof tested.$type === "string")) {
        // Where the pattern is compared by equality, the comparison reads every level. A fragment
        // is one element, which no such pattern equals: it stays as it is.
        if (!(scrutinee instanceof NxFragment)) {
          scrutinee = forceHeld(context, scrutinee, false);
        }
        tested = forceHeld(context, tested, false);
      }
      matched = patternMatches(scrutinee, tested, context, node);
    }
    const body = entry[position + 1 + patterns]!;
    if (matched) {
      return body;
    }
    position += patterns + 2;
  }
  const otherwise = entry[position]!;
  return otherwise === NX_IR_NONE ? undefined : otherwise;
}

/**
 * Whether `scrutinee` lies in the interval pattern `index`. It costs what a literal pattern
 * does: the pattern, then the one comparison. It never matches the empty value or `NaN`.
 */
function intervalPatternMatches(context: EvalContext, scrutinee: NxCanonicalValue, index: number): boolean {
  const entry = entryAt(context, index);
  charge(context, index, 2);
  const item = Array.isArray(scrutinee) && scrutinee.length === 1 ? scrutinee[0]! : scrutinee;
  return typeof item === "number" && intervalAdmits(constrainedInterval(context.linked.module.artifact, entry[1]!), item);
}

/**
 * `[28, operand, type, site]`: the operand's value, once every item of it lies in the type's
 * interval. The empty value passes; each value checked costs one operation.
 */
function evalCheck(context: EvalContext, index: number, entry: Uint32Array): NxCanonicalValue {
  const value = evalNode(entry[1]!, context);
  const image = context.linked.module.artifact;
  const interval = constrainedInterval(image, entry[2]!);
  const items = Array.isArray(value) ? value : [value];
  for (const item of items) {
    charge(context, index, 1);
    if (typeof item !== "number" || !intervalAdmits(interval, item)) {
      fail(
        "nx-ir-constraint",
        `The value ${typeof item === "number" ? intervalNumberText(interval, item) : "that is not a number"} for '${image.string(entry[3]!)}' is outside its constraint ${intervalText(interval)}.`,
        context,
        index,
      );
    }
  }
  return value;
}

/**
 * A match arm's pattern as a value. A pattern naming a union case with fields stands for every
 * record of that case, so it is the case's `$type` alone: building the record would ask for fields
 * a pattern never supplies. Every other pattern is evaluated as the expression it is. The shortcut
 * costs what evaluating the node would have: one operation.
 */
function evalPattern(context: EvalContext, index: number): NxCanonicalValue {
  const entry = entryAt(context, index);
  if (entry[0] === nodeKinds.unionCase) {
    const image = context.linked.module.artifact;
    const unionName = image.string(entry[2]!);
    const caseName = image.string(entry[3]!);
    const { declaration } = resolveReference(context.linked, entry[1]!, unionName);
    if (
      declaration.kind.tag === "union" &&
      declaration.kind.cases.some((candidate) => candidate.name === caseName && !candidate.isConstant)
    ) {
      charge(context, index, 1);
      return { $type: `${unionName}.${caseName}` };
    }
  }
  return evalNode(index, context);
}

/**
 * The list a call binds to a content parameter: the children gathered, with a child that is itself
 * a list spliced. The list is built anew for the call, so each item of the argument is paid for by
 * the function it is bound in: one, or one for each item it contributes when it is itself a
 * sequence of several. A `null`, which only a list the host passed at `object` can hold, is one
 * item like any other here and is kept as the host wrote it.
 */
function bindContent(values: readonly NxCanonicalValue[], context: EvalContext): NxCanonicalValue[] {
  const items: NxCanonicalValue[] = [];
  for (const value of values) {
    if (Array.isArray(value)) {
      // A sequence among the items contributes its own, and costs one for each, or one when it
      // contributes none: the list is as long to go through whatever it holds.
      charge(context, undefined, Math.max(value.length, 1));
      for (const item of value) {
        items.push(item);
      }
    } else {
      charge(context, undefined, 1);
      items.push(value);
    }
  }
  return items;
}

/** Evaluates the `count, (name, node) × count` list at `at` into an object, in property order. */
function propertiesAt(
  context: EvalContext,
  entry: Uint32Array,
  at: number,
): { properties: Record<string, NxCanonicalValue>; next: number } {
  const image = context.linked.module.artifact;
  const count = entry[at]!;
  const properties: Record<string, NxCanonicalValue> = {};
  let position = at + 1;
  for (let index = 0; index < count; index += 1) {
    const key = entry[position]!;
    const value = evalNode(entry[position + 1]!, context);
    if (image.string(key) === "$spread") {
      if (typeof value !== "object" || value === null || Array.isArray(value)) {
        fail("nx-ir-type", "Expected a property binding bag.");
      }
      for (const [name, binding] of Object.entries(value)) {
        if (name !== "$type") properties[name] = binding;
      }
    } else {
      properties[image.string(key)] = value;
    }
    position += 2;
  }
  return { properties, next: position };
}

/**
 * Evaluates node `index`, after charging it one operation and checking that it nests no deeper
 * than evaluation may.
 */
export function evalNode(index: number, context: EvalContext): NxCanonicalValue {
  const evaluation = context.evaluation;
  if ((evaluation.remaining -= 1) < 0) {
    budgetExhausted(context, index, 1);
  }
  if (evaluation.nesting >= MAX_EXPRESSION_NESTING) {
    nestingExceeded(context, index);
  }
  evaluation.nesting += 1;
  const value = evaluation.engine === undefined ? evalNodeKind(index, context) : evalAttached(index, context, evaluation.engine);
  evaluation.nesting -= 1;
  return value;
}

/** Evaluates a node in a call the template engine makes: as the engine says, or as ordinary evaluation does. */
function evalAttached(index: number, context: EvalContext, engine: EngineHooks): NxCanonicalValue {
  if (engine.forcing === 0) {
    const made = engine.intercept(index, context);
    if (made !== undefined) {
      return made;
    }
  }
  return evalNodeKind(index, context);
}

/** Evaluates a node as ordinary evaluation does, whatever the engine says of the node itself. */
export function evalPlain(index: number, context: EvalContext): NxCanonicalValue {
  const evaluation = context.evaluation;
  if (evaluation.nesting >= MAX_EXPRESSION_NESTING) {
    nestingExceeded(context, index);
  }
  evaluation.nesting += 1;
  const value = evalNodeKind(index, context);
  evaluation.nesting -= 1;
  return value;
}

function nestingExceeded(context: EvalContext, index: number): never {
  failLimit(
    { name: "maxExpressionNesting", value: MAX_EXPRESSION_NESTING },
    `Maximum NX IR expression nesting was exceeded: expressions nest more than ${MAX_EXPRESSION_NESTING} deep.`,
    context,
    index,
  );
}

function evalNodeKind(index: number, context: EvalContext): NxCanonicalValue {
  const entry = entryAt(context, index);
  const image = context.linked.module.artifact;
  switch (entry[0]) {
    case nodeKinds.bool:
      return entry[1] !== 0;
    case nodeKinds.string:
      return image.string(entry[1]!);
    case nodeKinds.number:
      return evalConstant(context, entry[1]!, index);
    case nodeKinds.slot: {
      const slot = entry[1]!;
      if (context.frame === context.evaluation.renderFrame) {
        context.evaluation.renderRead[slot] = true;
      }
      if (slot >= context.frame.length || context.frame[slot] === undefined) {
        fail("nx-ir-slot", `Local slot '${image.string(entry[2]!)}' was not bound.`, context, index);
      }
      return context.frame[slot]!;
    }
    case nodeKinds.reference:
      return evalReference(context, entry[1]!, image.string(entry[2]!), index);
    case nodeKinds.namedCall:
      return evalNamedCall(context, index, entry);
    case nodeKinds.binary: {
      const operator = binaryOperators[entry[1]!]!;
      // `and` and `or` are the only non-strict operators: the left operand decides whether the
      // right one runs at all, so a guard such as `d != 0 && n / d > 1` never divides by zero.
      if (operator === "and" || operator === "or") {
        const left = requireBoolean(context, index, evalNode(entry[2]!, context), operator);
        if (left === (operator === "or")) {
          return left;
        }
        return requireBoolean(context, index, evalNode(entry[3]!, context), operator);
      }
      return evalBinary(context, index, operator, evalNode(entry[2]!, context), evalNode(entry[3]!, context));
    }
    case nodeKinds.text:
      return primitiveText(context, index, runIfContent(context, index, evalNode(entry[1]!, context)), image.string(entry[2]!));
    case nodeKinds.unary: {
      const operand = evalNode(entry[2]!, context);
      switch (unaryOperators[entry[1]!]) {
        case "neg":
          return -checkedNumber(context, index, operand, "neg");
        case "not":
          return !requireBoolean(context, index, operand, "not");
        default:
          fail("nx-ir-operator", `Unknown unary operator '${String(entry[1])}'.`, context, index);
      }
    }
    // eslint-disable-next-line no-fallthrough
    case nodeKinds.call:
      return evalCall(context, index, entry);
    case nodeKinds.standardColor: {
      const { values } = nodesAt(context, entry, 2);
      try { return nxStandardColor(entry[1]!, values); } catch(error) { const details=error as Error & {code:string}; fail(details.code,details.message,context,index); }
    }
    case nodeKinds.standardMath: {
      const { values } = nodesAt(context, entry, 2);
      const args = values.map(value => checkedNumber(context, index, value, "standardMath"));
      try { return nxStandardMath(entry[1]!, args); }
      catch (error) {
        const details = error as Error & { code: string };
        fail(details.code, details.message, context, index);
      }
    }
    case nodeKinds.intrinsic:
      return evalIntrinsic(context, index, entry);
    case nodeKinds.if:
    case nodeKinds.ifIs: {
      // A missing `else` is an `else { }`, so a conditional that takes no branch is the empty
      // value. Where the value is an item being collected that splices away to nothing, by the
      // same rule any other sequence-valued item follows; where one value is expected, the
      // expression's type admits zero and the empty value is what it promises.
      const body = takenBranch(context, entry, index);
      return body === undefined ? [] : evalNode(body, context);
    }
    case nodeKinds.array:
      return itemsAt(context, index, entry, 1);
    case nodeKinds.for: {
      // The iterable is read as its items: a `+` or `*` value is an array of them, and a `?` value
      // is the empty array or the one item it holds, so a `for` over an optional runs at most once.
      const iterable = evalNode(entry[5]!, context);
      const itemSlot = entry[1]!;
      const indexSlot = entry[3]!;
      // An optional that holds an item runs the body once, and the product of `?` with the body's
      // occurrence is the body's own, so the body's value is the loop's value unchanged: an item
      // stays an item rather than becoming a one-element array, as in the interpreter.
      const engine = context.evaluation.engine;
      if (!Array.isArray(iterable) && !isEmptyValue(iterable)) {
        context.frame[itemSlot] = iterable;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = 0;
        }
        engine?.iteration(context, index);
        return evalNode(entry[6]!, context);
      }
      const items = Array.isArray(iterable) ? iterable : [];
      // A `for` concatenates what its body yields, so each iteration contributes on the same terms
      // as an item of a braced value list.
      const results: NxCanonicalValue[] = [];
      items.forEach((item, position) => {
        context.frame[itemSlot] = item;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = position;
        }
        engine?.iteration(context, index);
        evalItemInto(entry[6]!, context, index, results);
      });
      return results;
    }
    case nodeKinds.forRange: {
      const iterable = evalNode(entry[5]!, context);
      const range = integerRange(iterable);
      if (range === undefined) {
        fail(
          "nx-ir-for",
          "For expression iterable must evaluate to a Range record with integer bounds.",
          context,
          index,
        );
      }
      const limit = context.evaluation.maxRangeLength;
      if (range.count > limit) {
        failLimit(
          { name: "maxRangeLength", value: limit },
          `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`,
          context,
          index,
        );
      }
      const itemSlot = entry[1]!;
      const indexSlot = entry[3]!;
      const results: NxCanonicalValue[] = [];
      const engine = context.evaluation.engine;
      for (let position = 0; position < range.count; position += 1) {
        context.frame[itemSlot] = range.start + position;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = position;
        }
        engine?.iteration(context, index);
        evalItemInto(entry[6]!, context, index, results);
      }
      return results;
    }
    case nodeKinds.member:
      // A member read of a markup formula reads the element its run gives.
      return readMember(context, index, runIfContent(context, index, force(context, evalNode(entry[1]!, context))), image.string(entry[2]!));
    case nodeKinds.optionalMember: {
      // `x?.m`: the receiver is evaluated once; when it is empty so is the result.
      const receiver = optionalItem(force(context, evalNode(entry[1]!, context)));
      return receiver === undefined ? [] : readMember(context, index, runIfContent(context, index, receiver), image.string(entry[2]!));
    }
    case nodeKinds.exists:
      return !isEmptyValue(evalNode(entry[1]!, context));
    case nodeKinds.check:
      return evalCheck(context, index, entry);
    // The reader refuses an image whose interval node is outside a pattern list, and a pattern
    // list tests one without evaluating it.
    case nodeKinds.interval:
      fail("nx-ir-malformed", "NX IR image is malformed: an 'interval' node was evaluated outside a pattern list.", context, index);
    case nodeKinds.coalesce: {
      // `x ?? y`: the right operand runs only when the left is empty.
      const left = evalNode(entry[1]!, context);
      return isEmptyValue(left) ? evalNode(entry[2]!, context) : left;
    }
    case nodeKinds.record:
      return evalRecord(context, index, entry);
    case nodeKinds.unionCase:
      return evalUnionCase(context, index, entry);
    case nodeKinds.element: {
      const { properties, next } = propertiesAt(context, entry, 3);
      const content = contentAt(context, index, entry, next);
      // The interpreter's rule for an element with no declared content field: one child is
      // bound as itself, several as a list.
      if (content.length === 1) {
        properties.content = content[0]!;
      } else if (content.length > 1) {
        properties.content = content;
      }
      return originated({ $type: image.string(entry[2]!), ...properties }, context, index);
    }
    case nodeKinds.component:
      return evalComponentDescriptor(context, index, entry);
    case nodeKinds.actionHandler:
      return evalActionHandler(context, index, entry);
    case nodeKinds.envRead:
      return evalEnvironmentRead(context, index, entry);
    case nodeKinds.envProvide:
      return evalEnvironmentProvide(context, index, entry);
    case nodeKinds.envUpdate:
      return evalEnvironmentBundle(context, index, entry);
    case nodeKinds.envContent: {
      const engine = context.evaluation.engine;
      return engine === undefined ? captureContent(context, index, entry[1]!) : engine.content(context, index, entry[1]!);
    }
    default:
      fail("nx-ir-expression", `Unknown NX IR node kind '${String(entry[0])}'.`, context, index);
  }
}

/**
 * Reads a member of a record value. A record stores no entry for an optional field that is empty,
 * so a declared field that is not stored reads as the empty value; an update record's fields are
 * all of that kind, since an absent one is unchanged. The declaration is found by the value's
 * `$type`, as `isUpdateRecordFor` finds it; a name two modules share reads as empty when either
 * declares the field so, which is what a value stamped with that name can be.
 */
function readMember(context: EvalContext, nodeIndex: number, base: NxCanonicalValue, member: string): NxCanonicalValue {
  const object = requireObject(base, "member access");
  if (Object.prototype.hasOwnProperty.call(object, member)) {
    return object[member]!;
  }
  if (typeof object.$type === "string" && fieldReadsAsEmpty(context.program, object.$type, member)) {
    return [];
  }
  fail("nx-ir-member", `Object does not contain member '${member}'.`, context, nodeIndex);
}

/** Whether `member` is a field of the shape `discriminator` names that reads as empty when it is not stored. */
function fieldReadsAsEmpty(program: NxPreparedProgram, discriminator: string, member: string): boolean {
  return program.nominalShapesFor(discriminator).some((shape) => {
    const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
    const isUpdate = declaration !== undefined && declaration.kind.tag === "record" && declaration.kind.updateTarget !== undefined;
    return shape.fields.some((field) => field.name === member && (isUpdate || admitsEmpty(field.ty)));
  });
}

/** The slots each handler node reads, in ascending order, by module: found from the image once, at no charge. */
const handlerSlotsCache = new WeakMap<LinkedModule, Map<number, readonly number[]>>();

/** The slots handler node `nodeIndex` of `linked` and the nodes beneath it read, in ascending order, each once. */
function handlerSlots(linked: LinkedModule, nodeIndex: number): readonly number[] {
  let byNode = handlerSlotsCache.get(linked);
  if (byNode === undefined) {
    byNode = new Map();
    handlerSlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(nodeIndex);
  if (slots === undefined) {
    slots = [...new Set(slotsRead(linked, nodeIndex).map(([slot]) => slot))].sort((left, right) => left - right);
    byNode.set(nodeIndex, slots);
  }
  return slots;
}

/**
 * What a handler made by node `nodeIndex` captures: the slots the node reads, as the frame holds
 * them now, and no other. The capture is as long as the node's highest slot, bound or not, so two
 * handlers made by one node capture as many slots, held in ascending slot index as Rust holds them.
 */
function capturedSlots(context: EvalContext, nodeIndex: number): NxCanonicalValue[] {
  const slots = handlerSlots(context.linked, nodeIndex);
  const captured: NxCanonicalValue[] = new Array(slots.length === 0 ? 0 : slots[slots.length - 1]! + 1);
  const rendering = context.frame === context.evaluation.renderFrame;
  for (const slot of slots) {
    if (rendering) {
      noteRenderSlot(context.evaluation, slot, true);
    }
    if (slot < context.frame.length) {
      captured[slot] = context.frame[slot]!;
    }
  }
  return captured;
}

/**
 * `[19, ref, str, ref, slot, ref?, node, 1?]`: the component and emit the handler answers, the
 * action record it accepts, the slot of its `action` binding, its owner, its body and the
 * environment flag. Nothing is evaluated here beyond copying the frame, which is the by-value
 * capture the interpreter takes, and, for a flagged handler, taking the list of the overrides of
 * the provides around it.
 */
function evalActionHandler(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const image = context.linked.module.artifact;
  const component = resolveReference(context.linked, entry[1]!, image.string(entry[2]!));
  const action = resolveReference(context.linked, entry[4]!, image.string(entry[5]!));
  const ownerSlot = entry[7]!;
  const owner = ownerSlot === NX_IR_NONE ? undefined : resolveReference(context.linked, ownerSlot, image.string(entry[8]!));
  const handler: ActionHandlerValue = {
    $nxKind: "actionHandler",
    linked: context.linked,
    declaration: context.declaration,
    component: `${component.linked.module.identity}::${component.declaration.name}`,
    componentName: component.declaration.name,
    emit: image.string(entry[3]!),
    action,
    actionSlot: entry[6]!,
    owner: owner === undefined ? undefined : `${owner.linked.module.identity}::${owner.declaration.name}`,
    node: nodeIndex,
    body: entry[9]!,
    captured: capturedSlots(context, nodeIndex),
    environment: entry.length > 10 ? capturedOverrides(context.evaluation.env) : undefined,
    scope: context.evaluation.engine?.madeHandler(entry.length > 10),
  };
  madeHandlers.add(handler);
  return internal(handler);
}

function evalConstant(context: EvalContext, constantIndex: number, nodeIndex: number): NxCanonicalValue {
  const image = context.linked.module.artifact;
  const constant = image.entry("constants", constantIndex);
  switch (constant[0]) {
    case constantKinds.int:
      // Two cells, low word first; the high word is signed. Every value the emitter writes with
      // this kind is inside the safe range, so the product is exact.
      return (constant[2]! | 0) * 4294967296 + constant[1]!;
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = constant[1]!;
      float64Cells[littleEndian ? 1 : 0] = constant[2]!;
      return float64View[0]!;
    case constantKinds.bigint:
      // A JavaScript number cannot hold it exactly, and nothing here computes with anything else,
      // so the integer is refused where it is read and never becomes a value this runtime holds.
      fail(
        "nx-ir-number",
        `The integer ${image.string(constant[1]!)} is outside JavaScript's safe range, which this runtime cannot hold.`,
        context,
        nodeIndex,
      );
    default:
      fail("nx-ir-literal", `Unknown constant kind '${String(constant[0])}'.`, context, nodeIndex);
  }
}

function evalReference(context: EvalContext, slot: number, name: string, nodeIndex: number): NxCanonicalValue {
  const { linked, declaration } = resolveReference(context.linked, slot, name);
  if (declaration.kind.tag === "function") {
    return internal(new FunctionReferenceValue(linked, declaration));
  }
  if (declaration.kind.tag === "value") {
    // The value reads no local, so it is reused while what it read is unchanged.
    return derivedOf(context.program, context.evaluation, declaration, { kind: "value", linked, declaration }, context.depth);
  }
  fail("nx-ir-reference", `Declaration '${name}' cannot be used as a value.`, context, nodeIndex);
}

/** Keep caller attribution separate from the node used to resolve a constructed declaration. */
function withOriginCall<T>(context: EvalContext, nodeIndex: number, run: () => T): T {
  const sites = context.evaluation.callSites;
  if (sites === undefined) return run();
  sites.push({ linked: context.linked, node: nodeIndex });
  try { return run(); } finally { sites.pop(); }
}

function evalCall(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const callee = evalNode(entry[1]!, context) as unknown;
  if (!isFunctionReference(callee)) {
    fail("nx-ir-call", "NX IR call callee did not evaluate to a function reference.", context, nodeIndex);
  }
  // An argument the call left out is `NX_IR_NONE`, passed on as `undefined` for the function to fill.
  const count = entry[2]!;
  const args: (NxCanonicalValue | undefined)[] = [];
  for (let position = 3; position < 3 + count; position += 1) {
    const node = entry[position]!;
    args.push(node === NX_IR_NONE ? undefined : evalNode(node, context));
  }
  const engine = context.evaluation.engine;
  if (engine !== undefined) {
    const outer = engine.call(context, nodeIndex, callee.linked, callee.declaration);
    try {
      return invokeFunction(context.program, callee.linked, callee.declaration, args, context.evaluation, context.depth + 1, false);
    } catch (error) {
      throw mathCallOrigin(error, context, nodeIndex);
    } finally {
      engine.leave(outer);
    }
  }
  try { return withOriginCall(context, nodeIndex, () => invokeFunction(context.program, callee.linked, callee.declaration, args, context.evaluation, context.depth + 1, false)); }
  catch (error) { throw mathCallOrigin(error, context, nodeIndex); }
}

/**
 * A call of a function-typed value by name: the callee is a slot or reference holding a function
 * value, and the arguments are bound to that function's parameters under the subset rule.
 */
function evalNamedCall(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const callee = evalNode(entry[1]!, context) as unknown;
  if (!isFunctionReference(callee)) {
    fail("nx-ir-call", "NX IR named call callee did not evaluate to a function value.", context, nodeIndex);
  }
  const { properties } = propertiesAt(context, entry, 2);
  const engine = context.evaluation.engine;
  if (engine !== undefined) {
    const outer = engine.call(context, nodeIndex, callee.linked, callee.declaration);
    try {
      return invokeFunctionByName(context.program, callee, properties, context.evaluation, context.depth + 1);
    } catch (error) {
      throw mathCallOrigin(error, context, nodeIndex);
    } finally {
      engine.leave(outer);
    }
  }
  try { return withOriginCall(context, nodeIndex, () => invokeFunctionByName(context.program, callee, properties, context.evaluation, context.depth + 1)); }
  catch (error) { throw mathCallOrigin(error, context, nodeIndex); }
}

/**
 * Invokes a function value with arguments by name. The caller supplied every parameter of the
 * function *type* it holds, so an argument the declaration does not name is dropped, and a
 * parameter the declaration names must be present unless it has a default or is optional, in
 * which case the function fills it.
 */
function invokeFunctionByName(
  program: NxPreparedProgram,
  callee: FunctionReferenceValue,
  args: Record<string, NxCanonicalValue>,
  evaluation: Evaluation,
  depth: number,
): NxCanonicalValue {
  const kind = callee.declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${callee.declaration.name}' is not a function.`);
  }
  const positional = kind.params.map((param) =>
    Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name]! : undefined,
  );
  return invokeFunction(program, callee.linked, callee.declaration, positional, evaluation, depth, false);
}

/**
 * Calls the function a canonical `Function` record names with arguments keyed by parameter name,
 * and returns the canonical result. An argument the function does not declare is dropped, as the
 * subset rule allows; a parameter it declares and the arguments lack is a diagnostic naming it.
 */
export function callFunction(
  program: NxPreparedProgram | NxPreparedModule,
  value: NxHostValue,
  args: NxHostRecord = {},
  options: NxRuntimeOptions = {},
): NxCanonicalValue {
  // The function record, and the arguments by name as one record.
  const measured = (input: InputMeasure): void => {
    measureValue(input, value);
    measureRecord(input, args);
  };
  return evaluate(options, measured, (evaluation) => {
    // What is no record at all is not a function record, which is said first; a record is then
    // read as any host value is.
    const record = isPlainInput(value) ? asFunctionRecord(readHostValue(value, "the function callFunction is given")) : undefined;
    if (record === undefined) {
      fail("nx-ir-function-value", "callFunction expects a Function record: { $type: \"Function\", module, name }.");
    }
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const callee = resolveFunctionRecord(linkedProgram, record, "callFunction");
    // `resolveFunctionRecord` answers a function, so its declaration has parameters.
    const params = callee.declaration.kind.tag === "function" ? callee.declaration.kind.params : [];
    const read = readNamedHostArguments(args, params, evaluation);
    const result = invokeFunction(linkedProgram, callee.linked, callee.declaration, read, evaluation, 0, true);
    return entryResult(declarationContext(linkedProgram, callee.linked, callee.declaration, evaluation), result);
  });
}

/**
 * An entry call's result as the host reads it: canonical, and `null` where the function's result
 * type is a standalone `T?` and holds nothing — the host's spelling of an absent single value.
 * Every other result keeps its encoding, so an empty `T*` stays `[]`.
 */
function entryResult(context: EvalContext, placed: NxCanonicalValue): NxCanonicalValue {
  const value = placeOutput(context, placed);
  const declaration = context.declaration;
  const isOptionalResult = declaration.kind.tag === "function" && declaration.kind.isOptionalResult;
  return isOptionalResult && isEmptyValue(value) ? null : reportedOutput(value, undefined, context).value;
}

function evalRecord(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const image = context.linked.module.artifact;
  const name = image.string(entry[2]!);
  const { linked, declaration } = resolveReference(context.linked, entry[1]!, name);
  if (declaration.kind.tag !== "record") {
    fail("nx-ir-record", `'${name}' is not a record.`, context, nodeIndex);
  }
  const record = declaration.kind;
  const { properties, next } = propertiesAt(context, entry, 3);
  const content = contentAt(context, nodeIndex, entry, next);
  const contentField = record.fields.find((field) => field.isContent)?.name;
  applyContentBinding(properties, contentField, record.fields, content, name, hasBodyAt(entry, next));
  const normalized =
    record.updateTarget !== undefined
      ? normalizePatchFields({ ...context, linked, declaration, frame: [] }, record.fields, properties, name)
      : undefined;
  if (normalized !== undefined) {
    return originated({ $type: name, ...normalized }, context, nodeIndex);
  }
  // The record is made with its `$type` first, as the spread above makes it, and is the object
  // the normalization returns, so what it found settled it finds settled again.
  const made = normalizeFields(context.program, linked, declaration, record.fields, properties, [], name, false, context.evaluation, name, true);
  return originated(made as Record<string, NxCanonicalValue> & { $type: string }, context, nodeIndex);
}

function evalUnionCase(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const image = context.linked.module.artifact;
  const unionName = image.string(entry[2]!);
  const caseName = image.string(entry[3]!);
  const { linked, declaration } = resolveReference(context.linked, entry[1]!, unionName);
  if (declaration.kind.tag !== "union") {
    fail("nx-ir-union", `'${unionName}' is not a union.`, context, nodeIndex);
  }
  const unionCase = declaration.kind.cases.find((candidate) => candidate.name === caseName);
  if (unionCase === undefined) {
    fail("nx-ir-union", `'${unionName}' has no case '${caseName}'.`, context, nodeIndex);
  }
  // A constant case carries nothing beyond its own name.
  if (unionCase.isConstant) {
    return caseName;
  }
  const { properties, next } = propertiesAt(context, entry, 4);
  const content = contentAt(context, nodeIndex, entry, next);
  const path = `${unionName}.${caseName}`;
  const contentField = unionCase.fields.find((field) => field.isContent)?.name;
  applyContentBinding(properties, contentField, unionCase.fields, content, path, hasBodyAt(entry, next));
  const normalized = normalizeFields(context.program, linked, declaration, unionCase.fields, properties, [], path, false, context.evaluation);
  return originated({ $type: path, ...normalized }, context, nodeIndex);
}

function evalComponentDescriptor(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const image = context.linked.module.artifact;
  const name = image.string(entry[2]!);
  const { linked, declaration } = resolveReference(context.linked, entry[1]!, name);
  if (declaration.kind.tag !== "component") {
    fail("nx-ir-component", `'${name}' is not a component.`, context, nodeIndex);
  }
  const component = declaration.kind;
  const { properties, next } = propertiesAt(context, entry, 3);
  const content = contentAt(context, nodeIndex, entry, next);
  const { fields: props, handlers } = splitHandlerProperties(linked, declaration, properties, `${name} props`);
  const contentField = component.props.find((field) => field.isContent)?.name;
  applyContentBinding(props, contentField, component.props, content, name, hasBodyAt(entry, next));
  const normalized = normalizeFields(context.program, linked, declaration, component.props, props, [], `${name} props`, false, context.evaluation);
  return originated({ $type: name, ...normalized, ...handlerObject(handlers) }, context, nodeIndex);
}

// ------------------------------------------------------------------------------------------------
// Markup formulas
// ------------------------------------------------------------------------------------------------

/** The reserved `$type` of a markup formula, in the runtime and in host form. */
export const contentTypeName = "$content";

/** Whether `value` is a markup formula. */
function isContent(value: NxCanonicalValue): value is Record<string, NxCanonicalValue> {
  return isObject(value) && !isActionHandler(value) && value.$type === contentTypeName;
}

/** The slots a formula's body reads, in ascending order, each once, by module and body node. */
const contentSlotsCache = new WeakMap<LinkedModule, Map<number, readonly (readonly [number, string])[]>>();

function contentSlots(linked: LinkedModule, body: number): readonly (readonly [number, string])[] {
  let byNode = contentSlotsCache.get(linked);
  if (byNode === undefined) {
    byNode = new Map();
    contentSlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(body);
  if (slots === undefined) {
    const seen = new Map<number, string>();
    for (const [slot, name] of slotsRead(linked, body)) {
      if (!seen.has(slot)) {
        seen.set(slot, name);
      }
    }
    slots = [...seen.entries()].sort((left, right) => left[0] - right[0]);
    byNode.set(body, slots);
  }
  return slots;
}

/** The slots only handler bodies beneath a formula's body read, by module and body node. */
const handlerOnlySlotsCache = new WeakMap<LinkedModule, Map<number, ReadonlySet<number>>>();

function handlerOnlySlots(linked: LinkedModule, body: number): ReadonlySet<number> {
  let byNode = handlerOnlySlotsCache.get(linked);
  if (byNode === undefined) {
    byNode = new Map();
    handlerOnlySlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(body);
  if (slots === undefined) {
    const image = linked.module.artifact;
    const outside = new Set<number>();
    const inside = new Set<number>();
    const stack: [number, boolean][] = [[body, false]];
    const seen = new Set<string>();
    while (stack.length > 0) {
      const [index, inHandler] = stack.pop()!;
      const key = `${index}:${inHandler}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      const entry = image.entry("nodes", index);
      if (entry[0] === nodeKinds.slot) {
        (inHandler ? inside : outside).add(entry[1]!);
      }
      const below = inHandler || entry[0] === nodeKinds.actionHandler;
      for (const child of nodeChildren(image, index)) {
        stack.push([child, below]);
      }
    }
    slots = new Set([...inside].filter((slot) => !outside.has(slot)));
    byNode.set(body, slots);
  }
  return slots;
}

/**
 * The locals two formulas of one markup node are compared by, in ascending slot order: every
 * local the markup captures except a state field only handler bodies beneath it read. `undefined`
 * when the markup is not one of this program's.
 */
function comparedLocals(context: EvalContext, formula: Readonly<Record<string, NxCanonicalValue>>): string[] | undefined {
  const { module: identity, declaration: declarationName, node } = formula;
  if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number") {
    return undefined;
  }
  const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : undefined);
  const declaration = linked?.module.declarationsByName.get(declarationName);
  if (linked === undefined || declaration === undefined) {
    return undefined;
  }
  const image = linked.module.artifact;
  if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
    return undefined;
  }
  const body = image.entry("nodes", node)[1]!;
  const kind = declaration.kind;
  const first = kind.tag === "component" ? kind.props.length : 0;
  const end = kind.tag === "component" ? first + kind.state.length : 0;
  const handlerOnly = handlerOnlySlots(linked, body);
  const names: string[] = [];
  for (const [slot, name] of contentSlots(linked, body)) {
    if (handlerOnly.has(slot) && slot >= first && slot < end) {
      continue;
    }
    if (!names.includes(name)) {
      names.push(name);
    }
  }
  return names;
}

/**
 * Whether two markup formulas are equal by computation: one markup node of one build, then their
 * compared locals in ascending slot order, then their stamps and their `around` as two lists,
 * stopping at the first difference. The pair is the caller's charge. `undefined` when the markup
 * is not this program's, for the caller to compare the records.
 */
function formulasEqual(
  left: Readonly<Record<string, NxCanonicalValue>>,
  right: Readonly<Record<string, NxCanonicalValue>>,
  context: EvalContext | undefined,
  nodeIndex: number | undefined,
  known: EvalContext,
): boolean | undefined {
  const names = comparedLocals(known, left);
  if (names === undefined) {
    return undefined;
  }
  if (["module", "declaration", "node", "fingerprint"].some((name) => left[name] !== right[name])) {
    return false;
  }
  const locals = (formula: Readonly<Record<string, NxCanonicalValue>>) =>
    isObject(formula.locals) ? (formula.locals as Readonly<Record<string, NxCanonicalValue>>) : {};
  const [leftLocals, rightLocals] = [locals(left), locals(right)];
  for (const name of names) {
    const has = (locals: Readonly<Record<string, NxCanonicalValue>>) => Object.prototype.hasOwnProperty.call(locals, name);
    if (!has(leftLocals) && !has(rightLocals)) {
      continue;
    }
    if (has(leftLocals) !== has(rightLocals) || !valuesEqual(leftLocals[name]!, rightLocals[name]!, context, nodeIndex, known)) {
      return false;
    }
  }
  for (const field of ["$env", "around"]) {
    const list = (formula: Readonly<Record<string, NxCanonicalValue>>) => (Array.isArray(formula[field]) ? formula[field] : []);
    if (!valuesEqual(list(left), list(right), context, nodeIndex, known)) {
      return false;
    }
  }
  return true;
}

/**
 * The markup formula ordinary evaluation captures where the engine made `fragment`: the same
 * identity, the locals its markup reads as the fragment captured them, the overrides stamped on it
 * and those written around it. `undefined` for a fragment no `envContent` node yielded. It is built
 * to be compared and is never run.
 */
function formulaOf(fragment: NxFragment): Record<string, NxCanonicalValue> | undefined {
  if (fragment.deferred === undefined) {
    return undefined;
  }
  const locals: Record<string, NxCanonicalValue> = {};
  for (const [slot, name] of contentSlots(fragment.linked, fragment.node)) {
    const bound = slot < fragment.frame.length ? fragment.frame[slot] : undefined;
    if (bound !== undefined && !Object.prototype.hasOwnProperty.call(locals, name)) {
      locals[name] = bound;
    }
  }
  const formula: Record<string, NxCanonicalValue> = {
    $type: contentTypeName,
    module: fragment.linked.module.identity,
    declaration: fragment.declaration.name,
    node: fragment.deferred,
    fingerprint: fragment.linked.module.fingerprint,
    locals,
  };
  if (fragment.around.length > 0) {
    formula.around = [...fragment.around];
  }
  if (fragment.stamps.length > 0) {
    formula.$env = [...fragment.stamps];
  }
  return formula;
}

/**
 * An `envContent` node: the markup formula of `body`, capturing the locals it reads in ascending
 * slot order and the overrides of the provides around it. Capturing costs one operation.
 */
export function captureContent(context: EvalContext, nodeIndex: number, body: number): NxCanonicalValue {
  charge(context, nodeIndex, 1);
  const locals: Record<string, NxCanonicalValue> = {};
  const rendering = context.frame === context.evaluation.renderFrame;
  const handlerOnly = rendering ? handlerOnlySlots(context.linked, body) : undefined;
  for (const [slot, name] of contentSlots(context.linked, body)) {
    if (handlerOnly !== undefined) {
      noteRenderSlot(context.evaluation, slot, handlerOnly.has(slot));
    }
    const bound = slot < context.frame.length ? context.frame[slot] : undefined;
    if (bound !== undefined && !Object.prototype.hasOwnProperty.call(locals, name)) {
      locals[name] = bound;
    }
  }
  const formula: Record<string, NxCanonicalValue> = {
    $type: contentTypeName,
    module: context.linked.module.identity,
    declaration: context.declaration.name,
    node: nodeIndex,
    fingerprint: context.linked.module.fingerprint,
    locals,
  };
  const around = capturedOverrides(context.evaluation.env);
  if (around.length > 0) {
    formula.around = [...around];
  }
  return originated(formula, context, nodeIndex);
}

/**
 * The refusal a host-supplied formula carries once entering found it builds another type than the
 * position it was entered in, reported by its first run. A symbol, so it is the runtime's own note:
 * it takes no part in equality, the host form or the value stream, and a spread copy keeps it.
 */
const refusalKey: unique symbol = Symbol("nx.refusal");

/** The refusal entering noted on `formula`, if any. */
function refusalOf(formula: object): string | undefined {
  return (formula as { [refusalKey]?: string })[refusalKey];
}

/** The type a formula's markup builds: its component's name or its element's tag; `undefined` when it is not one of this program's. */
function contentBuilds(program: NxPreparedProgram, formula: Record<string, NxCanonicalValue>): string | undefined {
  const { module: identity, node } = formula;
  if (typeof identity !== "string" || typeof node !== "number") {
    return undefined;
  }
  const linked = program.modulesByIdentity.get(identity) ?? (program.entry.module.identity === identity ? program.entry : undefined);
  const image = linked?.module.artifact;
  if (linked === undefined || image === undefined || !Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes")) {
    return undefined;
  }
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.envContent) {
    return undefined;
  }
  const body = image.entry("nodes", entry[1]!);
  if (body[0] === nodeKinds.element) {
    return image.string(body[2]!);
  }
  if (body[0] === nodeKinds.component) {
    return resolveReference(linked, body[1]!, image.string(body[2]!)).declaration.name;
  }
  return undefined;
}

/**
 * Runs a markup formula in the environment of the evaluation: its body with its captured locals
 * bound, its stamps as layers and its `around` as what handlers capture, and then its stamps in
 * front of every descriptor and formula the result holds. A formula that is not one of this
 * program's is refused with `nx-ir-boundary-type`.
 */
function runContent(context: EvalContext, nodeIndex: number | undefined, formula: Record<string, NxCanonicalValue>): NxCanonicalValue {
  const { run: runContext, node, body, stamps, around } = openContent(context, nodeIndex, formula);
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers: EnvironmentLayerContent[] = [];
  for (const item of stamps) {
    const bundle = isObject(item) && item.bundle !== undefined;
    const entries: EvaluatedOverride[] = [];
    bundleEntriesOf(runContext, node, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: around, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  // The records a run builds are attributed to the calls the formula was captured under, not to
  // the place: markup a library function returns maps back to the caller's source.
  const sites = context.evaluation.callSites;
  const placeSites = sites?.splice(0, sites.length);
  const captured = context.evaluation.origins?.get(formula)?.callSites;
  if (sites !== undefined && captured !== undefined) {
    sites.push(...captured.slice().reverse());
  }
  let result: NxCanonicalValue;
  try {
    result = evalNode(body, runContext);
  } finally {
    state.layers.length = depth;
    state.provided.pop();
    if (sites !== undefined) {
      sites.splice(0, sites.length, ...placeSites!);
    }
  }
  return stampEnvironment(runContext, node, result, stamps, index);
}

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
export function openContent(context: EvalContext, nodeIndex: number | undefined, formula: Record<string, NxCanonicalValue>): OpenContent {
  const refuse = (reason: string): never =>
    fail("nx-ir-boundary-type", `A markup formula is not one of this program's: ${reason}.`, context, nodeIndex);
  const refusal = refusalOf(formula);
  if (refusal !== undefined) {
    fail("nx-ir-boundary-type", refusal, context, nodeIndex);
  }
  const { module: identity, declaration: declarationName, node, fingerprint } = formula;
  if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number" || typeof fingerprint !== "string") {
    return refuse("it is not {module, declaration, node, fingerprint, locals}");
  }
  const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : undefined);
  if (linked === undefined) {
    return refuse(`module '${identity}' is not in the program`);
  }
  if (linked.module.fingerprint !== fingerprint) {
    return refuse(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
  }
  const declaration = linked.module.declarationsByName.get(declarationName);
  if (declaration === undefined) {
    return refuse(`'${identity}' declares nothing named '${declarationName}'`);
  }
  const image = linked.module.artifact;
  if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
    return refuse(`node ${node} of '${identity}' is not an envContent node`);
  }
  const body = image.entry("nodes", node)[1]!;
  const frame: NxCanonicalValue[] = [];
  const locals = formula.locals;
  if (isObject(locals)) {
    for (const [slot, name] of contentSlots(linked, body)) {
      if (Object.prototype.hasOwnProperty.call(locals, name)) {
        frame[slot] = locals[name]!;
      }
    }
  }
  const runContext: EvalContext = {
    program: context.program,
    linked,
    declaration,
    frame,
    evaluation: context.evaluation,
    depth: context.depth,
  };
  const stamps = Array.isArray(formula[environmentField]) ? (formula[environmentField] as NxCanonicalValue[]) : [];
  const around = Array.isArray(formula.around) ? (formula.around as NxCanonicalValue[]) : [];
  return { run: runContext, node, body, stamps, around };
}

/** `value`, run when it is a markup formula: what a member read, a field pattern and text see. */
function runIfContent(context: EvalContext, nodeIndex: number, value: NxCanonicalValue): NxCanonicalValue {
  return isContent(value) ? runContent(context, nodeIndex, value) : value;
}

/**
 * Places an output: every markup formula it holds outside authored component descriptors, whose
 * props are the child's to place, is run in the environment of the evaluation and replaced by its
 * result, which is placed in turn. The walk itself costs nothing.
 */
export function placeOutput(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue {
  const index = environmentIndex(context.program);
  return index.hasContent ? placeWalk(context, value, false, index.componentNames) : value;
}

/**
 * Settles a value written to state, emitted or returned as an effect: every markup formula it
 * holds, at any depth, authored descriptors' props included, is run in the environment of the write
 * and replaced by its result.
 */
export function settleValue(context: EvalContext, value: NxCanonicalValue): NxCanonicalValue {
  const index = environmentIndex(context.program);
  return index.hasContent ? placeWalk(context, value, true, index.componentNames) : value;
}

/**
 * Settles a component's state as it starts, a default's value or the host's alike: state holds no
 * formula, so each one is run in the component's environment and its slot in `frame` rebound.
 */
export function settleState<T extends Record<string, NxCanonicalValue>>(
  context: EvalContext,
  component: Extract<PreparedDeclarationKind, { tag: "component" }>,
  state: T,
  frame: NxCanonicalValue[],
): T {
  if (!environmentIndex(context.program).hasContent) {
    return state;
  }
  let settled: Record<string, NxCanonicalValue> | undefined;
  component.state.forEach((field, index) => {
    if (!Object.prototype.hasOwnProperty.call(state, field.name)) {
      return;
    }
    const value = state[field.name]!;
    const placed = settleValue(context, value);
    if (placed !== value) {
      settled ??= { ...state };
      settled[field.name] = placed;
      frame[component.props.length + index] = placed;
    }
  });
  return (settled ?? state) as T;
}

function placeWalk(context: EvalContext, value: NxCanonicalValue, settle: boolean, componentNames: ReadonlySet<string>): NxCanonicalValue {
  if (Array.isArray(value)) {
    let changed: NxCanonicalValue[] | undefined;
    value.forEach((item, index) => {
      const placed = placeWalk(context, item, settle, componentNames);
      if (placed !== item && changed === undefined) {
        changed = value.slice(0, index);
      }
      changed?.push(placed);
    });
    return changed ?? value;
  }
  if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
    return value;
  }
  const type = value.$type;
  if (type === contentTypeName) {
    return placeWalk(context, runContent(context, undefined, value), settle, componentNames);
  }
  if (!settle && typeof type === "string" && componentNames.has(type)) {
    return value;
  }
  let changed: Record<string, NxCanonicalValue> | undefined;
  for (const [key, field] of Object.entries(value)) {
    const placed = key === environmentField ? field : placeWalk(context, field, settle, componentNames);
    if (placed !== field && changed === undefined) {
      changed = {};
      for (const [before, kept] of Object.entries(value)) {
        if (before === key) {
          break;
        }
        changed[before] = kept;
      }
    }
    if (changed !== undefined) {
      changed[key] = placed;
    }
  }
  return changed === undefined ? value : carryOrigin(changed, value, context.evaluation);
}

// ------------------------------------------------------------------------------------------------
// Intrinsics
// ------------------------------------------------------------------------------------------------

/** A record or update record as the runtime holds it: a `$type` and its fields. */
export type NxRecordObject = { readonly $type: string; readonly [key: string]: NxCanonicalValue };

/** The update record of `T`: the same `$type` family, every field optional. */
export type NxUpdateOf<T extends NxRecordObject> = { readonly $type: string } & {
  readonly [K in keyof T as K extends "$type" ? never : K]?: T[K];
};

function evalIntrinsic(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const intrinsic = intrinsicNames[entry[1]!] ?? String(entry[1]);
  const { values: evaluated, next } = nodesAt(context, entry, 2);
  // A record intrinsic reads its arguments' fields, and `diff` compares them.
  const args = context.evaluation.engine === undefined ? evaluated : evaluated.map((value) => forceHeld(context, value, false));
  const expectArity = (arity: number): void => {
    if (args.length !== arity) {
      fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects ${arity} arguments, got ${args.length}.`, context, nodeIndex);
    }
  };
  // A record `apply`, `merge` or `diff` builds takes the origin of the expression that applied the
  // intrinsic, which is the code that produced the new value.
  switch (intrinsic) {
    case "apply":
      expectArity(2);
      return originated(applyRecordUpdate(intrinsicRecord(args[0]!, intrinsic), intrinsicRecord(args[1]!, intrinsic)), context, nodeIndex);
    case "merge":
      expectArity(2);
      return originated(mergeUpdateRecords(intrinsicRecord(args[0]!, intrinsic), intrinsicRecord(args[1]!, intrinsic)), context, nodeIndex);
    case "diff":
      expectArity(2);
      return originated(
        diffRecordValues(intrinsicRecord(args[0]!, intrinsic), intrinsicRecord(args[1]!, intrinsic), context, nodeIndex),
        context,
        nodeIndex,
      );
    case "changed": {
      expectArity(1);
      const update = intrinsicRecord(args[0]!, intrinsic);
      const image = context.linked.module.artifact;
      const order = Array.from(entry.subarray(next + 1, next + 1 + entry[next]!), (name) => image.string(name));
      return changedFieldsInOrder(update, order.length > 0 ? order : declaredFieldOrder(update, context.program));
    }
    default:
      fail("nx-ir-intrinsic", `Unknown intrinsic '${intrinsic}'.`, context, nodeIndex);
  }
}

function intrinsicRecord(value: NxCanonicalValue, intrinsic: string): NxRecordObject {
  if (!isObject(value) || typeof value.$type !== "string") {
    fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects a record value, got ${JSON.stringify(value)}.`);
  }
  return value as NxRecordObject;
}

/**
 * `apply(record, update)`: the record with each field present in the update replaced, and each
 * field the update clears — present as `null` or the empty value — left out of the result, which
 * is how the canonical encoding writes an empty optional field; every absent field keeps its
 * value. The update must be the record's own `<Type>.Update`.
 */
export function applyUpdate<T extends NxRecordObject>(record: T, update: NxUpdateOf<T>): T {
  return canonicalizeRendered(applyRecordUpdate(decodeHostRecord(record), decodeHostRecord(update as unknown as NxRecordObject))).value as T;
}

/**
 * `merge(first, second)`: every field present in either update, the second winning, a cleared
 * field included. A cleared field is `null` in the result, as the canonical encoding spells it.
 */
export function mergeUpdates<T extends NxRecordObject>(first: T, second: T): T {
  return canonicalizeRendered(mergeUpdateRecords(decodeHostRecord(first), decodeHostRecord(second))).value as T;
}

/**
 * `diff(before, after)`: the `<Type>.Update` carrying exactly the fields whose values differ, each
 * with its value from `after`, comparing records and lists structurally. A field either record
 * leaves out is empty there, so a field `after` clears is present and `null` in the result.
 */
export function diffRecords<T extends NxRecordObject>(before: T, after: T): NxUpdateOf<T> {
  return canonicalizeRendered(diffRecordValues(decodeHostRecord(before), decodeHostRecord(after))).value as unknown as NxUpdateOf<T>;
}

/**
 * `changed(update)`: the names of the fields present in the update, cleared ones included, in the
 * order the update record's declaration in `program` lists them. Fails when the program does not
 * declare the update record, since the order is then unknowable from the value.
 */
export function changedFields(update: NxRecordObject, program: NxPreparedProgram): string[] {
  return changedFieldsInOrder(update, declaredFieldOrder(update, program));
}

function declaredFieldOrder(update: NxRecordObject, program: NxPreparedProgram): string[] {
  const shapes = program.nominalShapesFor(update.$type);
  if (shapes.length !== 1) {
    fail("nx-ir-intrinsic", `Cannot order the fields of '${update.$type}': the program does not declare it.`);
  }
  return shapes[0]!.fields.map((field) => field.name);
}

function changedFieldsInOrder(update: NxRecordObject, order: readonly string[]): string[] {
  const keys = Object.keys(update).filter((key) => key !== "$type");
  const position = (key: string): number => {
    const index = order.indexOf(key);
    return index < 0 ? order.length : index;
  };
  return keys.sort((left, right) => position(left) - position(right));
}

/**
 * Every present field of the update replaces the record's. A present empty value clears the
 * field, and a record stores no entry for an empty optional field, so the key is removed rather
 * than set to the empty value.
 */
export function applyRecordUpdate(record: NxRecordObject, update: NxRecordObject): NxRecordObject {
  const expected = `${record.$type}.Update`;
  if (update.$type !== expected) {
    fail("nx-ir-intrinsic", `Cannot apply '${update.$type}' to a '${record.$type}': only '${expected}' patches it.`);
  }
  const output: Record<string, NxCanonicalValue> = { ...record };
  for (const [key, value] of Object.entries(update)) {
    if (key === "$type") {
      continue;
    }
    if (isEmptyValue(value)) {
      delete output[key];
    } else {
      output[key] = value;
    }
  }
  return output as NxRecordObject;
}

function mergeUpdateRecords(first: NxRecordObject, second: NxRecordObject): NxRecordObject {
  if (first.$type !== second.$type) {
    fail("nx-ir-intrinsic", `Cannot merge '${first.$type}' with '${second.$type}': the updates target different records.`);
  }
  const { $type: _second, ...later } = second;
  return { ...first, ...later };
}

/** Each comparison is paid for by the node at `nodeIndex` of `context`, as any equality is; a host's own call has neither. */
function diffRecordValues(before: NxRecordObject, after: NxRecordObject, context?: EvalContext, nodeIndex?: number): NxRecordObject {
  if (before.$type !== after.$type) {
    fail("nx-ir-intrinsic", `Cannot diff '${before.$type}' against '${after.$type}': the records have different types.`);
  }
  const output: Record<string, NxCanonicalValue> = { $type: `${before.$type}.Update` };
  // A field either record leaves out is an empty optional there, so a field only one of them
  // carries still compares, and one `after` leaves out is present and empty in the result.
  for (const key of new Set([...Object.keys(before), ...Object.keys(after)])) {
    if (key === "$type") {
      continue;
    }
    const next = fieldOrEmpty(after, key);
    if (!valuesEqual(fieldOrEmpty(before, key), next, budgeted(context), nodeIndex, context)) {
      output[key] = next;
    }
  }
  return output as NxRecordObject;
}

/** A record's field, or the empty value for a key the record does not store. */
function fieldOrEmpty(record: Readonly<Record<string, NxCanonicalValue>>, key: string): NxCanonicalValue {
  return Object.prototype.hasOwnProperty.call(record, key) ? record[key]! : [];
}

/**
 * The one equality `==`, match patterns and `diff` share: numbers, strings and booleans by value,
 * lists by their items in order, records by their fields, and a function value by the
 * declaration it names. Every value compares as a sequence, so an item equals a one-element list
 * holding an equal item. The empty value equals only the empty value, being the empty sequence,
 * and every empty is the one empty value, so an omitted optional field compares equal to one
 * written empty.
 *
 * <para>Comparing two values costs the node at `nodeIndex` of `context` one operation for the
 * pair. Two sequences of one length then compare their items in order and stop at the first pair
 * that differs: the order of a sequence is the same in every runtime, so what was compared, and
 * its cost, is too. Two records of one type are lined up by name and compare every pair of field
 * values, whether or not an earlier pair already differed: the order fields are held in is not the
 * same in every runtime, so stopping at the first difference would make the count depend on it. A
 * name only one of them holds costs one. Text costs its length wherever it is read: two
 * strings one more for every 64 UTF-16 code units of the shorter, two records likewise for their
 * type names, and every field name for each record that holds it. So the cost of a comparison is a
 * property of the two values.</para>
 *
 * <para>`context` is `undefined` when nobody pays: for a helper a host calls, and for an
 * evaluation with no budget (see `budgeted`). The walk then stops at the first difference between
 * two records as well, which cannot change the result. `known` is the evaluation the walk belongs
 * to, paid for or not: with it two markup formulas of its program compare by computation, and
 * without it, for a helper a host calls, as the records they are.</para>
 */
function valuesEqual(
  left: NxCanonicalValue, right: NxCanonicalValue, context?: EvalContext, nodeIndex?: number, known: EvalContext | undefined = context,
): boolean {
  if (context !== undefined) {
    charge(context, nodeIndex, 1);
  }
  if (Array.isArray(left) && Array.isArray(right)) {
    let equal = left.length === right.length;
    if (equal) {
      for (let index = 0; index < left.length; index += 1) {
        if (!valuesEqual(left[index]!, right[index]!, context, nodeIndex, known)) {
          equal = false;
          break;
        }
      }
    }
    return equal;
  }
  if (Array.isArray(left)) {
    return left.length === 1 && valuesEqual(left[0]!, right, context, nodeIndex, known);
  }
  if (Array.isArray(right)) {
    return right.length === 1 && valuesEqual(left, right[0]!, context, nodeIndex, known);
  }
  if (isFunctionReference(left) || isFunctionReference(right)) {
    return isFunctionReference(left) && isFunctionReference(right) && left.declaration === right.declaration;
  }
  if (isActionHandler(left) || isActionHandler(right)) {
    return isActionHandler(left) && isActionHandler(right) && handlersEqual(left, right, context, nodeIndex);
  }
  // A fragment that stands for a markup formula compares as that formula, with another such
  // fragment and with a formula alike. Nothing of it is run. Any other fragment is forced before
  // it is compared, so a pair with one is unequal.
  if (left instanceof NxFragment || right instanceof NxFragment) {
    const formula = (value: NxCanonicalValue): NxCanonicalValue | undefined =>
      value instanceof NxFragment ? formulaOf(value) : isObject(value) ? value : undefined;
    const [leftFormula, rightFormula] = [formula(left), formula(right)];
    if (leftFormula === undefined || rightFormula === undefined) {
      return false;
    }
    return valuesEqual(leftFormula, rightFormula, context, nodeIndex, known);
  }
  if (isObject(left) || isObject(right)) {
    if (!isObject(left) || !isObject(right)) {
      return false;
    }
    if (known !== undefined && isContent(left) && isContent(right)) {
      const equal = formulasEqual(left, right, context, nodeIndex, known);
      if (equal !== undefined) {
        return equal;
      }
    }
    return recordsEqual(left, right, context, nodeIndex, known);
  }
  if (context !== undefined && typeof left === "string" && typeof right === "string") {
    charge(context, nodeIndex, lengthCost(left.length < right.length ? left : right));
  }
  return left === right;
}

/**
 * Whether two records are equal: one type, the same field names, and equal values under each.
 *
 * Two records of different types cost the pair and the shorter type name, and nothing about their
 * fields is read. Two of one type are lined up by field name, and every name either holds is paid
 * for: its length, for each record that holds it; then the pair of values where both hold it, and
 * one operation where only one does. So a comparison that fails on the names costs as much as the
 * names it had to read, however wide the records are and whichever is the wider. A walk nobody
 * pays for answers from the field counts when they differ, and stops at the first difference.
 */
function recordsEqual(
  left: Readonly<Record<string, NxCanonicalValue>>,
  right: Readonly<Record<string, NxCanonicalValue>>,
  context?: EvalContext,
  nodeIndex?: number,
  known: EvalContext | undefined = context,
): boolean {
  const [leftType, rightType] = [left.$type, right.$type];
  if (context !== undefined && typeof leftType === "string" && typeof rightType === "string") {
    charge(context, nodeIndex, lengthCost(leftType.length < rightType.length ? leftType : rightType));
  }
  // The discriminator is the record's type, compared here before any field is looked at, and not a
  // value the record holds.
  if (leftType !== rightType) {
    return false;
  }
  const isField = (key: string): boolean => key !== "$type";
  const leftKeys = Object.keys(left).filter(isField);
  const rightKeys = Object.keys(right).filter(isField);
  let equal = leftKeys.length === rightKeys.length;
  if (context === undefined) {
    return equal && leftKeys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && valuesEqual(left[key]!, right[key]!, undefined, undefined, known));
  }
  for (const key of leftKeys) {
    charge(context, nodeIndex, lengthCost(key));
  }
  for (const key of rightKeys) {
    charge(context, nodeIndex, lengthCost(key));
  }
  let held = 0;
  for (const key of leftKeys) {
    if (Object.prototype.hasOwnProperty.call(right, key)) {
      held += 1;
      if (!valuesEqual(left[key]!, right[key]!, context, nodeIndex, known)) {
        equal = false;
      }
    } else {
      charge(context, nodeIndex, 1);
      equal = false;
    }
  }
  // The names only `right` holds: one operation each.
  charge(context, nodeIndex, rightKeys.length - held);
  return equal && held === rightKeys.length;
}

/**
 * Whether two handlers are one handler: the same node with the same capture. The captured values
 * are compared slot by slot, each pair paid for as `valuesEqual` compares any pair, up to the first
 * slot that differs: the slots of a frame are in one order in every runtime.
 */
function handlersEqual(left: ActionHandlerValue, right: ActionHandlerValue, context?: EvalContext, nodeIndex?: number): boolean {
  let equal =
    left.linked === right.linked &&
    left.declaration === right.declaration &&
    left.body === right.body &&
    left.captured.length === right.captured.length;
  if (equal) {
    for (let slot = 0; slot < left.captured.length; slot += 1) {
      const [mine, theirs] = [left.captured[slot], right.captured[slot]];
      const same = mine === undefined || theirs === undefined ? mine === theirs : valuesEqual(mine, theirs, context, nodeIndex);
      if (!same) {
        equal = false;
        break;
      }
    }
  }
  // Handlers of one node are flagged alike, so both hold overrides or neither does.
  if (equal) {
    const [mine, theirs] = [left.environment, right.environment];
    equal = mine === undefined || theirs === undefined ? mine === theirs : valuesEqual(mine as NxCanonicalValue, theirs as NxCanonicalValue, context, nodeIndex);
  }
  return equal;
}

/**
 * Whether two handlers are one handler as a session's flush compares them: the same node with the
 * same capture, and nobody pays for the walk.
 */
export function sameHandler(left: ActionHandlerValue, right: ActionHandlerValue): boolean {
  return left === right || handlersEqual(left, right);
}

// ------------------------------------------------------------------------------------------------
// Boundary normalization
// ------------------------------------------------------------------------------------------------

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
export function applyContentBinding(
  input: Record<string, NxCanonicalValue>,
  contentField: string | undefined,
  fields: readonly PreparedField[],
  content: readonly NxCanonicalValue[],
  path: string,
  hasBody: boolean,
): void {
  if (content.length === 0 && !hasBody) {
    return;
  }
  if (contentField === undefined) {
    fail("nx-ir-boundary-field", `${path} does not accept content.`);
  }
  if (Object.prototype.hasOwnProperty.call(input, contentField)) {
    fail("nx-ir-boundary-field", `${path} field '${contentField}' was supplied both as a property and as content.`);
  }
  const declared = fields.find((field) => field.name === contentField)?.ty;
  const bindsList = declared !== undefined && admitsMany(declared);
  input[contentField] = bindsList || content.length !== 1 ? [...content] : content[0]!;
}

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
export function normalizeFields(
  program: NxPreparedProgram,
  linked: LinkedModule,
  declaration: PreparedDeclaration,
  fields: readonly PreparedField[],
  input: Record<string, NxCanonicalValue>,
  frame: NxCanonicalValue[],
  path: string,
  requireExplicit: boolean,
  evaluation: Evaluation,
  typed?: string,
  untyped = false,
): Record<string, NxCanonicalValue> {
  // With `typed`, `input` is a record as it was passed, its `$type` still in it, and the result
  // starts with `$type: typed`: no copy of the input without it, and none of the result with it.
  // With `untyped` too, `input` is a list of properties that holds no `$type`.
  const isTyped = typed !== undefined && !untyped;
  let known = fieldNames.get(fields);
  if (known === undefined) {
    known = new Set(fields.map((field) => field.name));
    fieldNames.set(fields, known);
  }
  for (const key in input) {
    if (!known.has(key) && !(isTyped && key === "$type") && Object.prototype.hasOwnProperty.call(input, key)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
    }
  }
  // The host's limits hold while a default is evaluated too: a `forRange` in a field default is as
  // much of a loop as one in a body, and a host that lowered the limit to bound untrusted IR means
  // it everywhere.
  const context: EvalContext = { program, linked, declaration, frame, evaluation, depth: 0 };
  const firstSlot = frame.length;
  const output: Record<string, NxCanonicalValue> = typed !== undefined ? { $type: typed } : {};
  // Whether normalizing the output again, as a value of the record it is, would give it back and
  // evaluate nothing ({@link settledAs}).
  let settles = typed === declaration.name && declaration.kind.tag === "record" && declaration.kind.fields === fields
    && declaration.kind.updateTarget === undefined && !declaration.kind.isAbstract;
  for (let offset = 0; offset < fields.length; offset += 1) {
    const field = fields[offset]!;
    let value: NxCanonicalValue;
    if (Object.prototype.hasOwnProperty.call(input, field.name) && !(isTyped && field.name === "$type")) {
      value = normalizeValue(context, field.ty, input[field.name]!, `${path}.${field.name}`);
    } else if (!requireExplicit && field.default >= 0) {
      try {
        value = normalizeValue(context, field.ty, evalNode(field.default, context), `${path}.${field.name}`);
      } catch (error) {
        evaluation.defaultFailed = true;
        throw error;
      }
    } else if (!field.isRequired && admitsEmpty(field.ty)) {
      value = [];
    } else {
      fail("nx-ir-boundary-field", `Missing required ${path} field '${field.name}'.`, context);
    }
    if (!(admitsEmpty(field.ty) && isEmptyValue(value))) {
      output[field.name] = value;
      settles &&= isSettled(value);
    } else {
      // A field left out is read again as one not written, which runs its default.
      settles &&= field.default < 0;
    }
    frame[firstSlot + offset] = value;
  }
  if (settles) {
    settledAs.set(output, declaration);
  }
  return output;
}

/**
 * The records and lists normalization made that it would give back unchanged, and evaluate
 * nothing for, were they normalized again at the same type: a record by its declaration, and a
 * list by the declaration of the record its items are or by the name of their primitive type.
 *
 * <para>A handler that rebuilds a list of a thousand records from the state it read passes every
 * record it kept through normalization again: as an argument, as a field of the record it builds
 * and as the state it patches. Each pass copied the record. With no operation budget to count the
 * pass against (a session and a render set none), a settled value is returned as it is, which also
 * keeps it the same object, so the comparison of a cell's old value with its new one ends at the
 * reference (the design's *As built (part C3)* of add-typescript-session).</para>
 *
 * <para>A record is settled when every field it holds is a primitive, an empty list or a settled
 * value, and every field it leaves out has no default: a default would be evaluated again. A
 * value of a union, a component, a function or the `object` type is not, nor is a fragment.</para>
 */
const settledAs = new WeakMap<object, unknown>();

function isSettled(value: NxCanonicalValue): boolean {
  return typeof value !== "object" || (value !== null && ((Array.isArray(value) && value.length === 0) || settledAs.has(value)));
}

/** What a list of settled items of type `ty` is settled as, or `undefined` for a type whose lists are not remembered. */
function listKey(context: EvalContext, ty: PreparedType): unknown {
  if (ty.kind === "primitive") {
    return ty.name === "object" ? undefined : ty.name;
  }
  if (ty.kind !== "nominal") {
    return undefined;
  }
  const declaration = resolveReference(context.linked, ty.slot, ty.name).declaration;
  return declaration.kind.tag === "record" && declaration.kind.updateTarget === undefined ? declaration : undefined;
}

/** The names of a declaration's fields, kept by the field list: a record is normalized against them each time one is made. */
const fieldNames = new WeakMap<readonly PreparedField[], Set<string>>();

/**
 * Normalizes the fields of an update record: only the fields supplied, each checked against its
 * declared type. An absent field means "unchanged", so it stays absent; a present empty value —
 * `null` or `[]` from a host, the empty value from the program — clears the field, and is accepted
 * only where the target declares the field optional, which its type says by admitting zero. A
 * cleared field is stored as present and empty, so key presence carries "cleared"; the canonical
 * encoder writes it as `null`.
 */
function normalizePatchFields(
  context: EvalContext,
  fields: readonly PreparedField[],
  input: Record<string, NxCanonicalValue>,
  path: string,
): Record<string, NxCanonicalValue> {
  const byName = new Map(fields.map((field) => [field.name, field]));
  for (const key of Object.keys(input)) {
    if (!byName.has(key)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
    }
  }
  const output: Record<string, NxCanonicalValue> = {};
  for (const field of fields) {
    if (!Object.prototype.hasOwnProperty.call(input, field.name)) {
      continue;
    }
    const value = input[field.name]!;
    if ((value === null || isEmptyValue(value)) && !admitsEmpty(field.ty)) {
      fail(
        "nx-ir-boundary-type",
        `Expected ${path}.${field.name} to hold a value; an update record clears a field only where the target declares it optional.`,
      );
    }
    output[field.name] = normalizeValue(context, field.ty, value, `${path}.${field.name}`);
  }
  return output;
}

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
export function normalizeValue(context: EvalContext, ty: PreparedType, value: NxCanonicalValue, path: string): NxCanonicalValue {
  if (ty.kind === "seq") {
    const items = value === null ? [] : Array.isArray(value) ? value : [value];
    if (items.length === 0) {
      if (ty.mayBeEmpty) {
        return [];
      }
      fail("nx-ir-boundary-type", `Expected ${path} to hold at least one value, got the empty value.`);
    }
    if (!ty.mayBeMany && items.length > 1) {
      fail("nx-ir-boundary-type", `Expected ${path} to hold at most one value, got a sequence of ${items.length}.`);
    }
    // A list found settled at this item type is what normalizing its items gives, and with no
    // operation budget nothing counts the items.
    const unbudgeted = context.evaluation.remaining === Infinity;
    let key: unknown;
    if (ty.mayBeMany && unbudgeted && items === value) {
      key = listKey(context, ty.item);
      if (key !== undefined && settledAs.get(items) === key) {
        return items;
      }
    }
    const normalized = new Array<NxCanonicalValue>(items.length);
    let settles = key !== undefined;
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index]!;
      const fitted = settles && typeof item === "object" && item !== null && settledAs.get(item) === key
        ? item
        : normalizeValue(context, ty.item, item, `${path}[${index}]`);
      normalized[index] = fitted;
      settles &&= isSettled(fitted);
    }
    if (settles) {
      settledAs.set(normalized, key);
    }
    return ty.mayBeMany ? normalized : normalized[0]!;
  }
  if (Array.isArray(value) && !isObjectType(ty)) {
    if (value.length === 1) {
      return normalizeValue(context, ty, value[0]!, path);
    }
    fail(
      "nx-ir-boundary-type",
      value.length === 0
        ? `Expected ${path} to hold a value, got the empty value.`
        : `Expected ${path} to hold one value, got a sequence of ${value.length}.`,
    );
  }
  // Checking one value against the type it is to have costs one operation, charged before the
  // check: a record's fields are values of their own, and so are a sequence's items, which is why
  // a sequence type costs nothing above.
  charge(context, undefined, 1);
  if (value === null) {
    fail("nx-ir-boundary-type", `Expected ${path} to hold a value, got null.`);
  }
  if (value instanceof NxFragment) {
    // A fragment is checked by the type its root constructs, without forcing it. Where that does
    // not settle it, the value is what ordinary evaluation would check.
    if (fragmentFits(context, ty, value, path)) {
      return value;
    }
    value = force(context, value);
  }
  switch (ty.kind) {
    case "primitive":
      return normalizePrimitiveValue(ty.name, value, path);
    // The value is read at the base first, so a `float32` is compared once rounded.
    case "constrained": {
      const normalized = normalizePrimitiveValue(ty.base, value, path);
      if (typeof normalized !== "number" || !intervalAdmits(ty.interval, normalized)) {
        fail("nx-ir-boundary-constraint", `Expected ${path} to be in ${intervalText(ty.interval)}, got ${typeof normalized === "number" ? intervalNumberText(ty.interval, normalized) : String(normalized)}.`);
      }
      return normalized;
    }
    case "nominal":
      return normalizeNominalValue(context, ty, value, path);
    case "function":
    case "anyFunction": {
      // A function value from the program is already a reference; one from a host is the
      // canonical record, resolved to the declaration it names. The checker related the value's
      // declaration to the type by name, so no parameter is re-checked here, and at a function
      // reference type, `<function ... />: R`, neither is the result: any function of the linked
      // program is accepted.
      if (isFunctionReference(value)) {
        return value;
      }
      const record = asFunctionRecord(value);
      if (record === undefined) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a function value.`);
      }
      return internal(resolveFunctionRecord(context.program, record, path));
    }
    default:
      fail("nx-ir-schema", `Unknown type kind '${String((ty as { kind: unknown }).kind)}'.`);
  }
}

/**
 * Whether a fragment is a value of `ty` by what its root constructs alone: its own type, a record
 * that extends the declared one, a case of the declared union, or anything where the type takes
 * any record.
 */
function fragmentFits(context: EvalContext, ty: PreparedType, fragment: NxFragment, path: string): boolean {
  if (ty.kind === "primitive") {
    return ty.name === "object";
  }
  if (ty.kind !== "nominal") {
    return false;
  }
  let resolved: { linked: LinkedModule; declaration: PreparedDeclaration };
  try {
    resolved = resolveReference(context.linked, ty.slot, ty.name);
  } catch {
    return false;
  }
  const { linked, declaration } = resolved;
  const kind = declaration.kind;
  const constructed = fragment.typeName;
  if (kind.tag === "record") {
    if (kind.updateTarget !== undefined) {
      return false;
    }
    if (constructed === declaration.name) {
      return !kind.isAbstract;
    }
    try {
      resolveSubtype(context.program, constructed, `${linked.module.identity}::${declaration.name}`, declaration.name, path);
      return true;
    } catch {
      return false;
    }
  }
  if (kind.tag === "union") {
    return constructed.startsWith(`${declaration.name}.`)
      && kind.cases.some((candidate) => !candidate.isConstant && candidate.name === constructed.slice(declaration.name.length + 1));
  }
  return true;
}

function normalizePrimitiveValue(name: string, value: NxCanonicalValue, path: string): NxCanonicalValue {
  switch (name) {
    case "int":
    case "int64":
    case "float64":
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      return value;
    // A host format such as JSON cannot spell the narrow types, so a number takes the width of its
    // site on the terms a literal written there does.
    case "int32":
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      if (!Number.isInteger(value)) {
        fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value}.`);
      }
      if (value < -2147483648 || value > 2147483647) {
        fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value} (out of range for int32).`);
      }
      return value;
    case "float32": {
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      const rounded = Math.fround(value);
      if (Number.isInteger(value) && rounded !== value) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a float32, got ${value} (not exact as a float32).`);
      }
      return rounded;
    }
    case "string":
      if (typeof value !== "string") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a string.`);
      }
      return value;
    case "boolean":
      if (typeof value !== "boolean") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a boolean.`);
      }
      return value;
    case "object":
      return value;
    default:
      fail("nx-ir-schema", `Unknown primitive type '${name}'.`);
  }
}

function normalizeNominalValue(
  context: EvalContext,
  ty: Extract<PreparedType, { kind: "nominal" }>,
  value: NxCanonicalValue,
  path: string,
): NxCanonicalValue {
  const { linked, declaration } = resolveReference(context.linked, ty.slot, ty.name);
  const display = declaration.name;
  const kind = declaration.kind;
  if (kind.tag === "record" && kind.updateTarget !== undefined) {
    // An update record has no subtypes, so a discriminator must name it exactly.
    const object = requireObject(value, path);
    const { $type: discriminator, ...rest } = object;
    if (discriminator !== undefined && discriminator !== display) {
      fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${String(discriminator)}'.`);
    }
    const declaringContext: EvalContext = { ...context, linked, declaration, frame: [] };
    return carryOrigin({ $type: display, ...normalizePatchFields(declaringContext, kind.fields, rest, path) }, object, context.evaluation);
  }
  if (kind.tag === "record") {
    const object = requireObject(value, path);
    // The declared type supplies the field list, so a discriminator carried by the value selects
    // nothing and is dropped rather than used. It is still checked before it is dropped, because
    // this path also takes host input: a discriminator naming some other type is a value of the
    // wrong type. A derived value is not the wrong type: `User extends Base` is acceptable
    // wherever `Base` is, and it is normalized against its own schema.
    const discriminator = object.$type;
    if (discriminator !== undefined && discriminator !== display) {
      const key = `${linked.module.identity}::${declaration.name}`;
      const subtype = resolveSubtype(context.program, String(discriminator), key, display, path);
      const { $type: _derived, ...derived } = object;
      return carryOrigin(
        {
          $type: subtype.discriminator,
          ...normalizeFields(
            context.program,
            subtype.linked,
            subtype.linked.module.declarationsByName.get(subtype.discriminator) ?? declaration,
            subtype.fields,
            derived,
            [],
            path,
            false,
            context.evaluation,
          ),
        },
        object,
        context.evaluation,
      );
    }
    // A record settled as this type is what normalizing it gives (`settledAs`).
    if (context.evaluation.remaining === Infinity && settledAs.get(object) === declaration) {
      return object;
    }
    // Nothing is an instance of an abstract record.
    if (kind.isAbstract) {
      fail(
        "nx-ir-boundary-type",
        discriminator === undefined
          ? `Expected ${path} to be a concrete type extending ${display}, got an object with no '$type' discriminator naming one.`
          : `Expected ${path} to be a concrete type extending ${display}, got abstract '${display}'.`,
      );
    }
    return carryOrigin(
      normalizeFields(context.program, linked, declaration, kind.fields, object, [], path, false, context.evaluation, display),
      object,
      context.evaluation,
    );
  }
  if (kind.tag === "component") {
    const object = requireObject(value, path);
    // A markup formula is checked by the type its node builds. Entering checks only its shape; a
    // formula built for another type is refused when it first runs.
    if (object.$type === contentTypeName) {
      const built = contentBuilds(context.program, object);
      return built !== undefined && !kind.isAbstract && built !== display
        ? ({ ...object, [refusalKey]: `Expected ${path} to be a ${display}, got markup that builds a '${built}'.` } as typeof object)
        : value;
    }
    if (object.$type !== undefined && object.$type !== display) {
      return value;
    }
    const { $type: _discard, ...properties } = object;
    const { fields, handlers } = splitHandlerProperties(linked, declaration, properties, path);
    const normalized = normalizeFields(context.program, linked, declaration, kind.props, fields, [], path, false, context.evaluation);
    return carryOrigin({ $type: display, ...normalized, ...handlerObject(handlers) }, object, context.evaluation);
  }
  if (kind.tag === "union") {
    // A constant case arrives as its bare name rather than as a `$type` object.
    if (typeof value === "string") {
      const constantCase = kind.cases.find((item) => item.name === value && item.isConstant);
      if (constantCase === undefined) {
        fail("nx-ir-boundary-type", `Invalid constant union case for ${path}: '${value}' is not a case of ${display}.`);
      }
      return value;
    }
    const object = requireObject(value, path);
    const typeName = object.$type;
    if (typeof typeName !== "string") {
      fail("nx-ir-boundary-type", `Expected ${path} to include a '$type' discriminator.`);
    }
    const prefix = `${display}.`;
    if (!typeName.startsWith(prefix)) {
      fail("nx-ir-boundary-type", `Expected ${path} to be a ${display} union case.`);
    }
    const caseName = typeName.slice(prefix.length);
    const unionCase = kind.cases.find((item) => item.name === caseName);
    if (unionCase === undefined) {
      fail("nx-ir-boundary-type", `Invalid union case '${typeName}' for ${path}.`);
    }
    return carryOrigin(
      normalizeFields(context.program, linked, declaration, unionCase.fields, object, [], path, false, context.evaluation, typeName),
      object,
      context.evaluation,
    );
  }
  return value;
}

/**
 * Finds the shape a value's `$type` names, given that a value of `expected` was asked for.
 *
 * The discriminator is a name, not an identity, so this can find more than one shape: two modules
 * may each declare a `Card` extending the same base. That is reported rather than guessed at.
 */
function resolveSubtype(program: NxPreparedProgram, discriminator: string, expected: string, display: string, path: string): NominalShape {
  const candidates = program.nominalShapesFor(discriminator).filter((shape) => shape.bases.includes(expected));
  if (candidates.length > 1) {
    fail(
      "nx-ir-boundary-type",
      `Ambiguous subtype at ${path}: ${candidates.length} declarations named '${discriminator}' extend ${display}, and a '$type' discriminator cannot tell them apart.`,
    );
  }
  const only = candidates[0];
  if (only === undefined) {
    fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${discriminator}'.`);
  }
  if (only.isAbstract) {
    fail("nx-ir-boundary-type", `Expected ${path} to be a concrete type extending ${display}, got abstract '${discriminator}'.`);
  }
  return only;
}

// ------------------------------------------------------------------------------------------------
// Operators
// ------------------------------------------------------------------------------------------------

/** Every operator but `and` and `or`, which `evalNode` applies without evaluating both operands. */
function evalBinary(
  context: EvalContext,
  nodeIndex: number,
  operator: Exclude<(typeof binaryOperators)[number], "and" | "or">,
  lhs: NxCanonicalValue,
  rhs: NxCanonicalValue,
): NxCanonicalValue {
  const number = (value: NxCanonicalValue): number => checkedNumber(context, nodeIndex, value, operator);
  switch (operator) {
    case "add":
      return number(lhs) + number(rhs);
    case "sub":
      return number(lhs) - number(rhs);
    case "mul":
      return number(lhs) * number(rhs);
    case "div": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return number(lhs) / divisor;
    }
    // A `float32` operation computed on `float64` operands and rounded to the nearest `float32` is
    // the `float32` operation itself, so its result is the value the interpreter computes.
    case "fadd32":
      return Math.fround(number(lhs) + number(rhs));
    case "fsub32":
      return Math.fround(number(lhs) - number(rhs));
    case "fmul32":
      return Math.fround(number(lhs) * number(rhs));
    case "fdiv32": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return Math.fround(number(lhs) / divisor);
    }
    case "idiv": {
      const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
      const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(Math.trunc(dividend / divisor));
    }
    case "mod": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(number(lhs) % divisor);
    }
    case "imod": {
      const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
      const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(dividend % divisor);
    }
    case "concat":
      // Strings only: the emitter wraps an operand that is not one in a `text` node, which is
      // where a primitive's text form is decided. Coercing here would print a `float32` as the
      // `float64` it is carried in.
      if (typeof lhs !== "string" || typeof rhs !== "string") {
        fail("nx-ir-operator", "Operator 'concat' requires string operands.", context, nodeIndex);
      }
      // One operation per 64 UTF-16 code units of the result, charged before it is built.
      charge(context, nodeIndex, Math.floor((lhs.length + rhs.length) / TEXT_UNITS));
      return lhs + rhs;
    // Equality compares what placing would give: the formulas placing would run are run.
    case "eq":
    case "ne": {
      // Equality compares what placing would give, and needs what a fragment holds.
      const [left, right] = forcing(context.evaluation, () => [
        placeOutput(context, forceHeld(context, lhs, true)), placeOutput(context, forceHeld(context, rhs, true)),
      ]);
      return valuesEqual(left!, right!, budgeted(context), nodeIndex, context) === (operator === "eq");
    }
    case "lt":
      return number(lhs) < number(rhs);
    case "le":
      return number(lhs) <= number(rhs);
    case "gt":
      return number(lhs) > number(rhs);
    case "ge":
      return number(lhs) >= number(rhs);
    default:
      fail("nx-ir-operator", `Unknown binary operator '${String(operator)}'.`, context, nodeIndex);
  }
}

/**
 * A `text` node: the canonical text form of a primitive value, by the static type the node names.
 *
 * For every type but `float32` that form is what `String()` prints for the carried value, which
 * is the ECMAScript number-to-string conversion the form is defined as. An integer outside the
 * safe range never reaches it: the runtime refuses one where it reads it.
 */
function primitiveText(context: EvalContext, nodeIndex: number, value: NxCanonicalValue, type: string): string {
  const refuse = (): never =>
    fail("nx-ir-operator", `A text conversion from '${type}' cannot render ${describeValue(value)}.`, context, nodeIndex);
  switch (type as TextType) {
    case "boolean":
      return typeof value === "boolean" ? String(value) : refuse();
    case "float32":
      return typeof value === "number" ? float32Text(value) : refuse();
    case "float64":
      return typeof value === "number" ? String(value) : refuse();
    case "int":
    case "int32":
    case "int64":
      return typeof value === "number" ? String(value) : refuse();
    default:
      return fail("nx-ir-operator", `A text conversion names '${type}', which has no text form.`, context, nodeIndex);
  }
}

export function describeValue(value: NxCanonicalValue): string {
  return Array.isArray(value) ? "a list" : `a ${typeof value}`;
}

function checkedNumber(context: EvalContext, nodeIndex: number, value: NxCanonicalValue, operation: string): number {
  if (typeof value !== "number") {
    fail("nx-ir-number", `Operator '${operation}' requires JavaScript-safe numeric values.`, context, nodeIndex);
  }
  return value;
}

function checkedInteger(context: EvalContext, nodeIndex: number, value: number, operation: string): number {
  if (!Number.isInteger(value)) {
    fail("nx-ir-number", `Operator '${operation}' requires integer operands for integer results.`, context, nodeIndex);
  }
  return value;
}

function normalizeSignedZero(value: number): number {
  return Object.is(value, -0) ? 0 : value;
}

/** A condition or a logical operand, which the checker typed as a boolean. */
function requireBoolean(context: EvalContext, nodeIndex: number, value: NxCanonicalValue, what: string): boolean {
  if (typeof value !== "boolean") {
    fail("nx-ir-type", `Expected a boolean for '${what}', got ${describeValue(value)}.`, context, nodeIndex);
  }
  return value;
}

/** The empty value: the empty sequence, which is also the absent value. */
export function isEmptyValue(value: NxCanonicalValue): boolean {
  return Array.isArray(value) && value.length === 0;
}

/**
 * The item an optional value holds, or `undefined` when it is empty. A `?` value that holds an
 * item is the item itself; a one-element sequence reaching an optional receiver — a `for` over an
 * optional, before any typed site normalized it — is read as that element.
 */
function optionalItem(value: NxCanonicalValue): NxCanonicalValue | undefined {
  if (Array.isArray(value) && value.length <= 1) {
    return value[0];
  }
  return value;
}

/**
 * Whether a match arm's pattern matches the scrutinee. The `{}` pattern — the empty value —
 * matches exactly the empty value; a record pattern matches by `$type`; anything else by the
 * language's equality, which is the one of the three that walks the values and so the one the
 * pattern's node pays for.
 */
function patternMatches(value: NxCanonicalValue, pattern: NxCanonicalValue, context: EvalContext, nodeIndex: number): boolean {
  if (isEmptyValue(pattern) || isEmptyValue(value)) {
    return isEmptyValue(pattern) && isEmptyValue(value);
  }
  if (isObject(value) && isObject(pattern) && typeof pattern.$type === "string") {
    return value.$type === pattern.$type;
  }
  return valuesEqual(value, pattern, budgeted(context), nodeIndex, context);
}

export function isFunctionReference(value: unknown): value is FunctionReferenceValue {
  return value instanceof FunctionReferenceValue;
}

export function requireObject(value: unknown, path: string): Record<string, NxCanonicalValue> {
  if (!isObject(value)) {
    fail("nx-ir-boundary-type", `Expected ${path} to be an object.`);
  }
  return value;
}

export function isObject(value: unknown): value is Record<string, NxCanonicalValue> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Synthetic math bodies name their operation but use the first available authored call span. */
function mathCallOrigin(error: unknown, context: EvalContext, nodeIndex: number): unknown {
  if (!(error instanceof NxIrRuntimeError) || !error.diagnostics.some(item => item.code.startsWith("nx-math-") && item.source === undefined)) return error;
  const source = diagnostic("", "", context, nodeIndex).source;
  if (source === undefined) return error;
  return new NxIrRuntimeError(error.diagnostics.map(item =>
    item.code.startsWith("nx-math-") && item.source === undefined ? { ...item, source } : item));
}
