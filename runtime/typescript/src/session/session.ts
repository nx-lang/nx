/**
 * A session: one live output of a program that takes inputs and writes what changes, with the
 * members of `sdk-wasm`'s `NxSession` (add-typescript-session D1), as the Rust session's `mod.rs`
 * runs it.
 *
 * <para>The session holds two points of its live tree: `now`, which every input changes, and
 * `flushed`, what the last batch left the host holding. Each call works on a fork of `now`
 * (`live.ts`) and writes the stream tables through their journal; a call that fails drops its fork
 * and undoes what it wrote, and a failed flush goes back to `flushed` and discards the inputs
 * since (D5).</para>
 */

import { decodeDispatch, type Value as Wire } from "@nx-lang/value-stream";

import { NxEnvironment, beginEnvironment, environment as rootEnvironmentOf } from "../environment.js";
import { evaluate } from "../evaluate.js";
import { measureRecord, measureValue, ownHostValue, readHostValue, requirePlainRecord, type InputMeasure, type NxCanonicalValue, type NxHostRecord, type NxHostValue } from "../host.js";
import { NxIrRuntimeError, fail, failLimit, type NxIrDiagnostic, type NxPreparedModule } from "../image.js";
import { canonicalizeRendered, type ActionHandlerValue } from "../lifecycle.js";
import { type LinkedModule, programOf, type NxPreparedProgram } from "../link.js";
import { irBodies } from "./bodies.js";
import { commit, type SOp } from "./commit.js";
import { runHandler, type Produced } from "./dispatch.js";
import { Engine, setFoldBounds, shortcutCheck, statics } from "./engine.js";
import { enclosingInstance, reloadStates, signature, statesWritten, writtenReloadPath, type ReloadState } from "./identity.js";
import { attach, finish, reset as resetOutput, setAppendFault, setAppendShortcut, setArguments, setDeferral, update } from "./flush.js";
import { realizeItem, releaseItem } from "./items.js";
import { Journaled } from "./journal.js";
import { Live, ROOT, atOwn, type Census } from "./live.js";
import { censusOf } from "./lean.js";
import type { NxMeterReport, NxMeterSite, SiteNames } from "./meter.js";
import { readSessionLimits, type SessionLimits } from "./options.js";
import { attachPlace, buildRoot, setExactRecordFault } from "./place.js";
import { callEntry, probe } from "./probe.js";
import type { Schema } from "./schema.js";
import { Build, type NxReloadOptions, type NxReloadReport, type NxSessionReloaded } from "./reload.js";
import { replay, type NxSink } from "./sink.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** The limits of a session, with the Rust runtime's names and defaults. */
export interface NxSessionLimits {
  /** The fuel of one call: each hole run, instantiation, call, iteration and handler costs one. */
  maxFuel?: number;
  /** How deeply template instances may nest. */
  maxInstanceDepth?: number;
  /** The most nodes the output may hold, checked each time the count rises. */
  maxLiveNodes?: number;
  /** The most rows of for blocks and items of leaves the session may hold, checked as `maxLiveNodes` is. */
  maxLiveItems?: number;
  /** The most 32-bit cells one batch may hold. */
  maxBatchCells?: number;
  /** How deeply function calls may nest in one computation. */
  maxCallDepth?: number;
  /** How deeply component instances may nest. */
  maxComponentDepth?: number;
  /** The most integers one range may hold when a loop iterates it. */
  maxRangeLength?: number;
  /** Checked as every limit is and then ignored: this runtime has no stack budget. */
  maxStackBytes?: number;
  /** The largest input one call may be given, as the IR runtimes measure it. Unlimited when left out. */
  maxInputSize?: number;
}

/** What a session starts from. */
export interface NxSessionStart {
  /** The root entrypoint of the entry module: a function or a component. */
  root: string;
  arguments?: Readonly<Record<string, unknown>>;
  /** The root values of the environment, by name. */
  environment?: Readonly<Record<string, unknown>>;
  limits?: NxSessionLimits;
  /** Keeps what `undoFlush` needs. Refused with a sink. */
  keepUndo?: boolean;
}

/** An action a handler produced that no handler of the session took. */
export interface NxSessionEffect {
  /** The component that emitted the action, or `null` for a handler no component owns. */
  component: string | null;
  action: unknown;
}

export interface NxSessionDispatched {
  effects: readonly NxSessionEffect[];
  /** The tokens of the batch that name no handler the output holds any more. */
  stale: readonly number[];
}

/** One in-process dispatch: the token of a handler value, and the action as a canonical host value with its `$type`. */
export interface NxActionDispatch {
  token: number;
  action: Readonly<Record<string, unknown>>;
}

/**
 * What `realizeItem` is asked for: one item of a templated list, built by calling the list's
 * template with it.
 */
export interface NxRealizeItemOptions {
  /** The id of the list's element node, as the session's output names it. */
  node: number;
  /** The name of the element's field that holds the template, a function. */
  template: string;
  /** The name of the element's field that holds the items. */
  items: string;
  /** The item's position among the items. */
  index: number;
  /** The name of the template's parameter that takes the item. */
  item: string;
  /** The name of the template's parameter that takes the item's index, for a template that has one. */
  indexParam?: string;
}

/** A realized item that failed in a flush, with the runtime's diagnostics. */
export interface NxIrItemFailure {
  item: number;
  diagnostics: readonly NxIrDiagnostic[];
}

/** A session; see {@link startSession}. `R` is what a call that writes ops returns: the batch, or what the sink's `end` gave. */
export interface NxSession<R = Uint8Array> {
  /** What the first build wrote. */
  readonly firstBatch: R;
  /** Runs the handlers a dispatch batch names. */
  dispatch(batch: Uint8Array): NxSessionDispatched;
  /** Runs handlers by token with no bytes: one dispatch batch that takes the next inbound sequence number. */
  dispatchActions(actions: readonly NxActionDispatch[]): NxSessionDispatched;
  /** The sequence number the next dispatch batch must carry. */
  readonly nextDispatchSequence: number;
  setArguments(values: Readonly<Record<string, unknown>>): void;
  setEnvironment(values: Readonly<Record<string, unknown>>): void;
  /**
   * Builds one item of a templated list and returns its id, which the next flush's batch names in
   * an `ITEM_REALIZE` op. An item the session holds already, found by its key or, with no key, its
   * position, gives the id it has and builds nothing. A failed call builds nothing and takes no
   * id. Refused with `nx-session-item` on a sink that takes no items.
   */
  realizeItem(options: NxRealizeItemOptions): number;
  /** Lets a realized item go: the next flush frees what it holds and says `ITEM_RELEASE`. An id the session does not hold is ignored. */
  releaseItem(item: number): void;
  /** The realized items the last flush or reset emptied because building them failed, each with its diagnostics. */
  itemFailures(): readonly NxIrItemFailure[];
  /** Runs what the inputs since the last flush changed, and writes it; `undefined` when nothing is to be said. */
  flush(): R | undefined;
  /** Writes the whole output again as a new epoch. */
  reset(): R;
  /**
   * Takes back the last successful flush or reset of a session started with `keepUndo`, for a
   * host that could not apply its batch: the session holds what it held after the flush before,
   * and the inputs since are discarded and returned by name, those the undone call flushed first.
   * One call is undone: with nothing to undo the call fails with `nx-session-undo` and changes
   * nothing.
   */
  undoFlush(): readonly string[];
  /**
   * Swaps `program` into the session: builds the root of the same name again under it, from the
   * session's root arguments, root environment values and component state, the inputs not yet
   * flushed included, and returns a reset batch in the next epoch with the report of what started
   * over. State is kept per component instance, matched by reload path, when its state declaration
   * is unchanged and every value it holds fits the new program. With `resetAll` every instance
   * starts over. A reload that fails changes nothing.
   */
  reload(program: NxPreparedProgram | NxPreparedModule, options?: NxReloadOptions): NxSessionReloaded<R>;
  readonly liveNodes: number;
  /** The fuel the last call spent. */
  readonly fuelSpent: number;
  dispose(): void;
  [Symbol.dispose](): void;
}

type Discarded =
  | { readonly k: "dispatch"; readonly sequence: number }
  | { readonly k: "arguments" }
  | { readonly k: "environment" }
  | { readonly k: "item"; readonly item: number }
  | { readonly k: "released"; readonly item: number };

function discardedName(input: Discarded): string {
  switch (input.k) {
    case "dispatch":
      return `dispatch ${input.sequence}`;
    case "arguments":
      return "setArguments";
    case "environment":
      return "setEnvironment";
    case "item":
      return `realizeItem ${input.item}`;
    case "released":
      return `releaseItem ${input.item}`;
  }
}

interface Written {
  readonly batch: Uint8Array | undefined;
  readonly committed: ReturnType<typeof commit>;
}

/** The text of the overrides a handler captured, for a dump. */
function writtenOf(value: unknown): string {
  try {
    return JSON.stringify(value, (_, held: unknown) => (typeof held === "bigint" ? String(held) : typeof held === "function" ? "<function>" : held));
  } catch {
    return "<not written>";
  }
}

/** What a session holds at one point. A point that was taken is never written again. */
interface Held {
  readonly arguments: NxHostRecord;
  readonly environment: NxEnvironment;
  readonly live: Live;
}

/**
 * What a reload swaps: everything a session holds that the program gives or that was built under
 * it. A reload builds one aside and puts it in whole, and with `keepUndo` keeps the one it
 * replaced, so that an undone reload puts it back as it was (Rust's `Swapped`).
 */
interface Swapped {
  readonly program: NxPreparedProgram;
  readonly engine: Engine;
  readonly now: Held;
  readonly flushed: Held;
  readonly tables: Journaled<ActionHandlerValue>;
  readonly inputs: readonly Discarded[];
  readonly itemFailures: readonly NxIrItemFailure[];
  readonly epoch: number;
  readonly inbound: number;
  readonly report: NxReloadReport | undefined;
}

/**
 * What `undoFlush` puts back, kept by the last successful flush, reset or reload of a session
 * started with `keepUndo`: after a flush or a reset, what the session held after the successful
 * flush before it, moved here where it would have been dropped, the journal's first segment taking
 * the tables back to it; after a reload, the whole session it replaced.
 */
type Undo = FlushUndo | { readonly kind: "reload"; readonly replaced: Swapped };

interface FlushUndo {
  readonly kind: "flush";
  /** Whether the call was a reset, which changed the epoch and the dispatch sequence. */
  readonly reset: boolean;
  readonly held: Held;
  /** The inputs the call flushed. */
  readonly inputs: readonly Discarded[];
  /** The item failures of the flush before the call. */
  readonly itemFailures: readonly NxIrItemFailure[];
  readonly epoch: number;
  readonly inbound: number;
}

/** A failed flush's error: the runtime's diagnostics, with the inputs the session discarded named in the first one's note. */
function withDiscarded(error: unknown, discarded: readonly Discarded[]): unknown {
  if (!(error instanceof NxIrRuntimeError) || discarded.length === 0 || error.diagnostics.length === 0) {
    return error;
  }
  const [first, ...rest] = error.diagnostics;
  const said = `Discarded inputs: ${discarded.map(discardedName).join(", ")}.`;
  const note = first!.note === undefined ? said : `${first!.note} ${said}`;
  return new NxIrRuntimeError([{ ...first!, note }, ...rest]);
}

function readLimits(limits: NxSessionLimits | undefined): SessionLimits {
  const given: unknown = limits ?? {};
  if (typeof given !== "object" || given === null) {
    fail("nx-ir-options", "The limits option must be an object.");
  }
  const stack: unknown = (given as NxSessionLimits).maxStackBytes;
  if (stack !== undefined && !(typeof stack === "number" && Number.isSafeInteger(stack) && stack >= 0)) {
    fail("nx-ir-options", `The maxStackBytes option must be a non-negative safe integer, got ${String(stack)}.`);
  }
  return readSessionLimits(given as NxSessionLimits);
}

/** A dispatch value as the host value it stands for. */
function dispatchValue(schema: Schema, types: readonly number[], value: Wire, strings: readonly string[]): NxCanonicalValue {
  const text = (id: number): string => strings[id] ?? unfit(`string ${id} is not in the batch`);
  const type = (id: number): number => types[id] ?? unfit(`type ${id} was not sent`);
  switch (value.tag) {
    case "empty":
    case "absent":
      return [];
    case "bool":
      return value.value;
    case "int":
      return Number(value.value);
    case "float":
      return value.value;
    case "string":
      return text(value.id);
    case "case":
      return schema.get(type(value.type)).cases[value.index] ?? unfit("a case index is out of range");
    case "list":
      return value.items.map((item) => dispatchValue(schema, types, item, strings));
    case "record": {
      const record = schema.get(type(value.type));
      const out: Record<string, NxCanonicalValue> = { $type: record.name };
      for (const [field, held] of value.fields) {
        const found = record.fields[field] ?? unfit("a field is out of range");
        out[found.name] = dispatchValue(schema, types, held, strings);
      }
      return out;
    }
    case "open": {
      const out: Record<string, NxCanonicalValue> = {};
      for (const [name, held] of value.entries) {
        const key = text(name);
        out[key] = key === "$type" && held.tag === "string" ? text(held.id) : dispatchValue(schema, types, held, strings);
      }
      return out;
    }
    default:
      return unfit("a dispatch value holds a node, handler or function");
  }
}

class Unfit extends Error {}

function unfit(message: string): never {
  throw new Unfit(message);
}

const dispatchError = (message: string): never => fail("nx-ir-dispatch", message);

/** The objects of a program, numbered: what a dump names and does not write out. Used by the metered build alone. */
/** Numbers the objects of `program` in `opaque` after those it holds. */
function opaqueOf(program: NxPreparedProgram, opaque = new Map<object, number>()): Map<object, number> {
  const pending: unknown[] = [program];
  while (pending.length > 0) {
    const next = pending.pop();
    if (typeof next !== "object" || next === null || opaque.has(next)) {
      continue;
    }
    opaque.set(next, opaque.size);
    if (next instanceof Map) {
      for (const [key, held] of next) {
        pending.push(key, held);
      }
    } else if (next instanceof Set) {
      pending.push(...next);
    } else if (!ArrayBuffer.isView(next)) {
      pending.push(...Object.values(next));
    }
  }
  return opaque;
}

/**
 * A value as plain data two dumps compare by: an object of the program by its number, any other
 * object written once and named by its number where it is held again. Used by the metered build
 * alone.
 */
function plain(program: Pick<ReadonlyMap<object, number>, "get">, value: unknown): unknown {
  const seen = new Map<object, number>();
  const write = (held: unknown): unknown => {
    switch (typeof held) {
      case "bigint":
        return `${held}n`;
      case "function":
        return "<function>";
      case "symbol":
        return String(held);
      case "number":
        return Number.isFinite(held) && !Object.is(held, -0) ? held : `<${Object.is(held, -0) ? "-0" : String(held)}>`;
      case "undefined":
        return "<undefined>";
      case "object":
        break;
      default:
        return held;
    }
    if (held === null) {
      return null;
    }
    const known = program.get(held as object);
    if (known !== undefined) {
      return { $program: known };
    }
    const again = seen.get(held as object);
    if (again !== undefined) {
      return { $seen: again };
    }
    seen.set(held as object, seen.size);
    if (Array.isArray(held)) {
      return held.map(write);
    }
    if (held instanceof Map) {
      return { $map: Array.from(held, ([key, inner]) => [write(key), write(inner)]) };
    }
    if (held instanceof Set) {
      return { $set: Array.from(held, write) };
    }
    if (ArrayBuffer.isView(held)) {
      return { $bytes: Array.from(held as Uint8Array) };
    }
    const out: Record<string, unknown> = {};
    for (const [key, inner] of Object.entries(held as object)) {
      out[key] = write(inner);
    }
    return out;
  };
  return write(value);
}

/**
 * `given` with every root value copied ({@link ownHostValue}), so that the session holds no object
 * of its host's. An environment with no array and no object among its values is returned as it is.
 */
function ownEnvironment(given: NxEnvironment): NxEnvironment {
  let roots: (readonly [string, NxHostValue])[] | undefined;
  given.roots.forEach(([name, value], index) => {
    const owned = ownHostValue(value);
    if (owned !== value) {
      (roots ??= given.roots.slice())[index] = [name, owned];
    }
  });
  return roots === undefined ? given : new NxEnvironment(roots, given.entries);
}

/**
 * What a copy of a session is made from, in the metered build. The module keeps the class to
 * itself, so nothing a host passes `startSession` is one, and the guarded build holds no copy path.
 */
class Copy<R> {
  constructor(readonly of: Session<R>) {}
}

class Session<R> implements NxSession<R> {
  #program: NxPreparedProgram;
  readonly #root: string;
  #limits: SessionLimits;
  readonly #keepUndo: boolean;
  #sink: NxSink<R> | undefined;
  #engine: Engine;
  #tables = new Journaled<ActionHandlerValue>();
  #now: Held;
  #flushed: Held;
  #inputs: Discarded[] = [];
  /** The realized items that failed in the last successful flush, in visit order. */
  #itemFailures: readonly NxIrItemFailure[] = [];
  /** What `undoFlush` puts back: nothing without `keepUndo`, before the first successful flush or reset, and after an undo. */
  #undo: Undo | undefined;
  #epoch = 0;
  #inbound = 0;
  #fuel = 0;
  /** What the last run that failed charged, for the metered build's `failedCall`. */
  #failedCall: { fuel: number; sites: NxMeterSite[] } | undefined;
  #disposed = false;
  /** Whether a sink threw while it was given a call's ops: every call but `reset`, `reload` and `dispose` is then refused. */
  #broken = false;
  #first: R | undefined;
  /** The ops and cells of each batch written since the report was last taken. */
  #flushes: { ops: number; cells: number }[] = [];
  /**
   * The objects of the programs the session holds, which a dump names and does not write out, with
   * the programs they were numbered for; made by a dump, in the metered build.
   */
  #opaque: { readonly programs: readonly NxPreparedProgram[]; readonly opaque: Map<object, number> } | undefined;
  /** The report of the last successful reload, or `undefined` for a session that was not reloaded. */
  #report: NxReloadReport | undefined;
  /**
   * The counts by site named before the session's program last changed, not yet taken: a report
   * names a count by the program it was counted under, in the metered build.
   */
  #named: NxMeterSite[] = [];

  constructor(program: NxPreparedProgram | NxPreparedModule | Copy<R>, options: NxSessionStart & { sink?: NxSink<R> }) {
    if (metered && program instanceof Copy) {
      // A copy of a session, for a test, as Rust's `Clone` makes one: the tables and their journal
      // copied whole, the trees shared, as two points of one session share them, and an engine of
      // its own with the caches and the counts of the other's.
      const from = program.of;
      this.#program = from.#program;
      this.#root = from.#root;
      this.#limits = from.#limits;
      this.#keepUndo = from.#keepUndo;
      this.#sink = from.#sink;
      const copyEngine = (other: Engine): Engine => {
        const engine = new Engine(other.program, from.#limits, other.evaluation, irBodies);
        attach(engine);
        attachPlace(engine);
        Engine.internals!.copyCaches(engine, other);
        return engine;
      };
      this.#engine = copyEngine(from.#engine);
      this.#tables = Journaled.internals!.clone(from.#tables);
      this.#now = from.#now;
      this.#flushed = from.#flushed;
      this.#inputs = [...from.#inputs];
      this.#itemFailures = from.#itemFailures;
      // A reload's slot gets an engine of its own, as Rust's `Clone` copies `Swapped`; the trees,
      // the tables' copy aside, and the program stay shared.
      const undo = from.#undo;
      this.#undo = undo?.kind === "reload" ? { kind: "reload", replaced: { ...undo.replaced, engine: copyEngine(undo.replaced.engine), tables: Journaled.internals!.clone(undo.replaced.tables) } } : undo;
      this.#report = from.#report;
      this.#named = [...from.#named];
      this.#epoch = from.#epoch;
      this.#inbound = from.#inbound;
      this.#fuel = from.#fuel;
      this.#broken = from.#broken;
      this.#first = from.#first;
      this.#flushes = from.#flushes.map((flush) => ({ ...flush }));
      this.#member();
      return;
    }
    const source: unknown = program;
    if (typeof source !== "object" || source === null || !("entry" in source || "artifact" in source)) {
      fail("nx-ir-options", "startSession takes a prepared program or a prepared module.");
    }
    if (typeof options !== "object" || options === null) {
      fail("nx-ir-options", "startSession takes an options object.");
    }
    this.#limits = readLimits(options.limits);
    this.#keepUndo = options.keepUndo === true;
    this.#sink = options.sink;
    if (this.#keepUndo && this.#sink !== undefined) {
      fail("nx-ir-options", "The keepUndo option cannot be used with a sink: a sink's output cannot be undone.");
    }
    if (typeof options.root !== "string") {
      fail("nx-ir-options", "The root option must name the root entrypoint.");
    }
    this.#root = options.root;
    let args = (options.arguments ?? {}) as NxHostRecord;
    let given = rootEnvironmentOf((options.environment ?? {}) as NxHostRecord);
    const linked = programOf(program as NxPreparedProgram | NxPreparedModule);
    this.#program = linked;
    // Every image carries a templates section, or the program is refused before anything runs.
    statics(linked);
    const live = new Live();
    let engine: Engine | undefined;
    const ops = this.#run(given, live, (input) => this.#measure(input, args, given), (evaluation) => {
      requirePlainRecord(args, "the arguments startSession is given");
      engine = new Engine(linked, this.#limits, evaluation, irBodies);
      engine.tables = this.#tables;
      attach(engine);
      attachPlace(engine);
      return engine;
    }, (built) => {
      buildRoot(built, this.#root, args);
      return finish(built);
    }, true, () => {
      args = ownHostValue(args);
      given = ownEnvironment(given);
      return given;
    });
    this.#engine = engine!;
    const written = this.#write(live, ops, false, 0);
    // A first build has nothing before it to undo to: its journal is dropped, not kept.
    this.#tables.clear();
    this.#now = { arguments: args, environment: given, live };
    this.#flushed = this.#now;
    this.#first = this.#deliver(written, ops, false, 0, 0);
    this.#member();
  }

  /** Gives the session its `takeMeterReport` member, in the metered build. */
  #member(): void {
    if (metered) {
      (this as unknown as { takeMeterReport: () => NxMeterReport }).takeMeterReport = () => Session.internals!.takeMeterReport(this);
    }
  }

  // ------------------------------------------------------------------------------------ calls

  #measure(input: InputMeasure, args: NxHostRecord, given: NxEnvironment): void {
    measureRecord(input, args);
    for (const [, value] of given.roots) {
      measureValue(input, value);
    }
  }

  /**
   * Runs `work` as one call over `live`, in the environment `given`, under the call's own fuel.
   * What it wrote to the tables is undone when it throws.
   */
  #run<T>(
    given: NxEnvironment,
    live: Live,
    input: (measure: InputMeasure) => void,
    engineOf: ((evaluation: Parameters<Parameters<typeof evaluate>[2]>[0]) => Engine) | undefined,
    work: (engine: Engine) => T,
    keeping = true,
    own?: () => NxEnvironment | undefined,
    program: NxPreparedProgram = this.#program,
    tables: Journaled<ActionHandlerValue> = this.#tables,
  ): T {
    const limits = this.#limits;
    const runtime = {
      maxCallDepth: limits.maxCallDepth,
      maxRangeLength: limits.maxRangeLength,
      ...(limits.maxInputSize === undefined ? {} : { maxInputSize: limits.maxInputSize }),
      environment: given,
    };
    const mark = tables.position;
    // The first build makes its engine, and has no caches before it to go back to.
    const held = engineOf === undefined ? this.#engine : undefined;
    const caches = held?.noteCaches();
    let saved: unknown;
    let running: Engine | undefined;
    try {
      callEntry();
      return evaluate(runtime, input, (evaluation) => {
        // The input is measured: what the call was passed is copied before anything reads it.
        const owned = own?.();
        if (owned !== undefined) {
          evaluation.environment = owned;
        }
        const engine = engineOf === undefined ? this.#engine : engineOf(evaluation);
        engine.evaluation = evaluation;
        engine.tables = tables;
        engine.limits = this.#limits;
        engine.live = live;
        engine.beginOutput();
        engine.meter.begin(this.#limits.maxFuel);
        engine.beginCall(keeping);
        saved = engine.meter.saveCounts();
        running = engine;
        evaluation.engine = engine;
        beginEnvironment(program, evaluation);
        evaluation.env.tracks = [];
        const value = work(engine);
        // What the call kept, and the records it wrote, in the store's reverse indexes.
        engine.endCall();
        // Only a run that ends reports its fuel: one that fails leaves `fuelSpent` where the
        // last one that ended left it, as Rust's does (review RF87).
        this.#fuel = engine.meter.spent;
        return value;
      });
    } catch (error) {
      tables.undoTo(mark);
      if (metered && running !== undefined) {
        // What the failed run charged, for the metered build's `failedCall`.
        this.#failedCall = { fuel: running.meter.spent, sites: running.meter.sitesSince(saved, Session.#names(running)) };
      }
      running?.meter.restoreCounts(saved);
      // A call that fails extended no schema and made no derivation, as Rust's drops its caches.
      if (caches !== undefined) {
        held!.restoreCaches(caches);
      }
      throw error;
    }
  }

  /**
   * Runs the update of a flush or a reset over `live`, a fork of what `held` holds.
   *
   * <para>A write may have deferred runs: computations it reached that give what they hold, which
   * the flush charges and does not make (`flush.ts`, `runsToSame`). The fuel they cost is then
   * charged when the tree has been visited, and a flush that succeeds has spent what the runs
   * themselves would have and written the same. One that fails may not have failed where the
   * runs would have made it fail: they spend fuel in the order of the tree. So a flush that owed
   * runs and failed is run once more over a new fork, given by `again`, with every run it owed
   * marked to be made, and what that gives, a failure or a batch, is the call's. `#run` has by
   * then undone the tables to where the call began and put back the meter's counts and the
   * engine's caches.</para>
   */
  #updated(held: Held, live: Live, work: (engine: Engine) => SOp[], again: (live: Live) => void): SOp[] {
    const engine = this.#engine;
    // A write of the call itself may defer a run too, as a loop's write of a row it keeps.
    engine.owedRuns = this.#tables.deferredCount > 0;
    try {
      return this.#run(held.environment, live, () => undefined, undefined, work);
    } catch (error) {
      if (!engine.owedRuns || !(error instanceof NxIrRuntimeError)) {
        throw error;
      }
    }
    const fork = held.live.fork();
    again(fork);
    engine.runDeferred = true;
    try {
      return this.#run(held.environment, fork, () => undefined, undefined, work);
    } finally {
      engine.runDeferred = false;
    }
  }

  /**
   * Commits the ops of a call over `live`: numbers what they use, checks them, and on the byte
   * path writes the batch and checks its size. The node id runs the call freed are free after.
   */
  #write(
    live: Live,
    ops: readonly SOp[],
    reset: boolean,
    epoch: number,
    engine: Engine = this.#engine,
    tables: Journaled<ActionHandlerValue> = this.#tables,
  ): Written {
    const committed = commit(engine.schema, tables, ops, { reset, epoch, sequence: live.sequence }, this.#sink === undefined);
    if (engine.released.length > 0) {
      const runs = live.writableRuns;
      for (const [base, length] of engine.released) {
        runs.release(base, length);
      }
      engine.released = [];
    }
    const batch = committed.batch;
    if (batch !== undefined) {
      const cells = batch.length / 4;
      const limit = this.#limits.maxBatchCells;
      if (cells > limit) {
        failLimit({ name: "maxBatchCells", value: limit }, `The batch holds ${cells} cells, more than the ${limit} maxBatchCells allows.`);
      }
    }
    // A sink's call takes a sequence number whenever the byte path's batch would, a flush whose
    // only content is string frees included, so the sequence is the same on every path.
    if (committed.says) {
      live.sequence += 1;
    }
    return { batch, committed };
  }

  /** Gives a committed call's output to the host: the batch, or the ops to the sink, which may throw. */
  #deliver(written: Written, ops: readonly SOp[], reset: boolean, epoch: number, sequence: number): R | undefined {
    const sink = this.#sink;
    if (metered) {
      this.#flushes.push({ ops: written.committed.says ? ops.length : 0, cells: written.batch === undefined ? 0 : written.batch.length / 4 });
    }
    // The ops are the call's alone: once they are written or handed over nothing reads them, and a
    // first build's are a large part of what the session would hold (the design's *As built (part C1)*).
    this.#engine.ops = [];
    if (sink === undefined) {
      return written.batch as R | undefined;
    }
    if (!reset && ops.length === 0) {
      return undefined;
    }
    try {
      return replay(sink, this.#tables, written.committed, ops, { epoch, sequence, reset });
    } catch (error) {
      this.#broken = true;
      const message = error instanceof Error ? error.message : String(error);
      throw new NxIrRuntimeError([{
        severity: "error", code: "nx-session-sink",
        message: "The sink threw while it was given the call's ops, so its output is part-applied. Call reset() or reload() to write the output again.",
        note: message,
      }]);
    }
  }

  #undisposed(): void {
    if (this.#disposed) {
      fail("nx-session-disposed", "The session was disposed.");
    }
  }

  #open(resetting = false): void {
    this.#undisposed();
    if (this.#broken && !resetting) {
      fail("nx-session-sink", "The session's sink threw, so its output is part-applied. Call reset() or reload() to write the output again.");
    }
  }

  // ----------------------------------------------------------------------------------- inputs

  get firstBatch(): R {
    this.#undisposed();
    return this.#first as R;
  }

  get nextDispatchSequence(): number {
    this.#open();
    return this.#inbound;
  }

  get liveNodes(): number {
    this.#open();
    return this.#now.live.liveNodes;
  }

  get fuelSpent(): number {
    this.#open();
    return this.#fuel;
  }

  setArguments(values: Readonly<Record<string, unknown>>): void {
    this.#open();
    let args = values as NxHostRecord;
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const changed = this.#run(held.environment, live, (input) => this.#measure(input, args, held.environment), undefined, (engine) => {
      requirePlainRecord(args, "the arguments setArguments is given");
      return setArguments(engine, this.#root, args);
    }, false, () => {
      args = ownHostValue(args);
      return undefined;
    });
    if (changed) {
      this.#now = { arguments: args, environment: held.environment, live };
      this.#inputs.push({ k: "arguments" });
    } else {
      // The tables keep what the call wrote only when the session takes its tree.
      this.#tables.undoTo(mark);
      this.#now = { arguments: args, environment: held.environment, live: held.live };
    }
  }

  setEnvironment(values: Readonly<Record<string, unknown>>): void {
    this.#open();
    let given = rootEnvironmentOf(values as NxHostRecord);
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    let same = false;
    try {
      this.#run(given, live, (input) => this.#measure(input, held.arguments, given), undefined, (engine) => {
        const keys = engine.changedRoots(held.environment, given);
        if (keys === undefined) {
          same = true;
          return;
        }
        engine.changeRoots(keys);
        this.#tables.markWatchers(live, atOwn(ROOT), true, keys, false);
        // The root's arguments are bound again: a default the host left to the program may read
        // the environment, and no computation of the live tree stands for it.
        setArguments(engine, this.#root, held.arguments);
      }, false, () => (given = ownEnvironment(given)));
    } catch (error) {
      this.#tables.undoTo(mark);
      throw error;
    }
    if (same) {
      this.#tables.undoTo(mark);
      return;
    }
    this.#now = { arguments: held.arguments, environment: given, live };
    this.#inputs.push({ k: "environment" });
  }

  dispatch(batch: Uint8Array): NxSessionDispatched {
    this.#open();
    let decoded: ReturnType<typeof decodeDispatch>;
    try {
      decoded = decodeDispatch(batch);
    } catch (error) {
      return dispatchError(error instanceof Error ? error.message : String(error));
    }
    const stale: number[] = [];
    if (decoded.header.epoch < this.#epoch) {
      return { effects: [], stale: decoded.dispatches.map((dispatch) => dispatch.token) };
    }
    if (decoded.header.epoch > this.#epoch) {
      dispatchError(`A dispatch from epoch ${decoded.header.epoch}, after the session's epoch ${this.#epoch}.`);
    }
    if (decoded.header.sequence !== this.#inbound) {
      dispatchError(`Expected dispatch sequence ${this.#inbound}, received ${decoded.header.sequence}.`);
    }
    const types = this.#tables.typeKeys;
    const events: [ActionHandlerValue, NxCanonicalValue][] = [];
    decoded.dispatches.forEach((dispatch, index) => {
      const handler = this.#tables.handler(dispatch.token);
      if (handler === undefined) {
        stale.push(dispatch.token);
        return;
      }
      let value: NxCanonicalValue;
      try {
        value = dispatchValue(this.#engine.schema, types, dispatch.value, decoded.strings.strings);
      } catch (error) {
        if (error instanceof Unfit) {
          return dispatchError(`Dispatch ${index}: ${error.message}.`);
        }
        throw error;
      }
      this.#fits(index, dispatch.token, handler, value);
      events.push([handler, value]);
    });
    return this.#dispatched(events, stale, false);
  }

  dispatchActions(actions: readonly NxActionDispatch[]): NxSessionDispatched {
    this.#open();
    if (!Array.isArray(actions)) {
      dispatchError("dispatchActions takes a list of dispatches.");
    }
    const stale: number[] = [];
    const events: [ActionHandlerValue, NxCanonicalValue][] = [];
    actions.forEach((entry, index) => {
      const token: unknown = entry?.token;
      if (typeof token !== "number" || !Number.isInteger(token) || token < 0) {
        return dispatchError(`Dispatch ${index}: a token is a non-negative integer.`);
      }
      const handler = this.#tables.handler(token);
      if (handler === undefined) {
        stale.push(token);
        return;
      }
      let value: NxCanonicalValue;
      try {
        value = readHostValue(entry.action, `dispatch ${index}`);
      } catch (error) {
        if (error instanceof NxIrRuntimeError) {
          return dispatchError(`Dispatch ${index}: ${error.message}`);
        }
        throw error;
      }
      this.#fits(index, token, handler, value);
      events.push([handler, value]);
    });
    return this.#dispatched(events, stale, true);
  }

  #fits(index: number, token: number, handler: ActionHandlerValue, value: NxCanonicalValue): void {
    const name = handler.action.declaration.name;
    const sent = typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>).$type : undefined;
    if (sent !== name) {
      dispatchError(`Dispatch ${index}: token ${token} takes a ${name} record.`);
    }
  }

  #dispatched(
    passed: readonly (readonly [ActionHandlerValue, NxCanonicalValue])[],
    stale: number[],
    inProcess: boolean,
  ): NxSessionDispatched {
    let events = passed;
    const held = this.#now;
    const sequence = this.#inbound;
    const live = held.live.fork();
    let effects: NxSessionEffect[];
    let taken = false;
    try {
      effects = this.#run(held.environment, live, (input) => {
        for (const [, value] of events) {
          measureValue(input, value);
        }
      }, undefined, (engine) => {
        // The batch is taken once its input is measured: a handler that fails still spends its number.
        taken = true;
        const produced: Produced[] = [];
        for (const [handler, value] of events) {
          runHandler(engine, handler, value as Record<string, NxCanonicalValue>, 0, produced);
        }
        return produced.map(([component, action]) => ({ component: component ?? null, action: canonicalizeRendered(action).value }));
      }, false, inProcess ? () => {
        // An in-process action is the host's object, so it is copied; a byte dispatch's was decoded here and is
        // the session's own already.
        events = events.map(([handler, value]) => [handler, ownHostValue(value)] as const);
        return undefined;
      } : undefined);
    } catch (error) {
      // A handler that fails spends the batch's number; a fault that is no diagnostic leaves the session untouched.
      if (taken && error instanceof NxIrRuntimeError) {
        this.#inbound += 1;
      }
      throw error;
    }
    this.#inbound += 1;
    this.#now = { arguments: held.arguments, environment: held.environment, live };
    this.#inputs.push({ k: "dispatch", sequence });
    return { effects, stale };
  }

  realizeItem(options: NxRealizeItemOptions): number {
    this.#open();
    if (this.#sink !== undefined && this.#sink.takesItems !== true) {
      fail("nx-session-item", "The session's sink takes no realized items.");
    }
    const given: unknown = options;
    if (typeof given !== "object" || given === null) {
      fail("nx-ir-options", "realizeItem takes an options object.");
    }
    const { node, template, items, index, item, indexParam } = given as { readonly [name: string]: unknown };
    const id = (value: unknown, name: string): number =>
      (typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 0xffffffff
        ? value
        : fail("nx-ir-options", `The ${name} option must be a non-negative integer.`));
    const name = (value: unknown, option: string): string =>
      (typeof value === "string" ? value : fail("nx-ir-options", `The ${option} option must be a string.`));
    const request = {
      node: id(node, "node"), template: name(template, "template"), items: name(items, "items"), index: id(index, "index"),
      item: name(item, "item"), indexParam: indexParam === undefined ? undefined : name(indexParam, "indexParam"),
    };
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const [realized, isNew] = this.#run(held.environment, live, () => undefined, undefined, (engine) => realizeItem(engine, request));
    if (isNew) {
      this.#now = { arguments: held.arguments, environment: held.environment, live };
      this.#inputs.push({ k: "item", item: realized });
    } else {
      // An item the session holds already is not built again: what the call wrote is undone with
      // the tree it is discarded with.
      this.#tables.undoTo(mark);
    }
    return realized;
  }

  releaseItem(item: number): void {
    this.#open();
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const found = this.#run(held.environment, live, () => undefined, undefined, (engine) => releaseItem(engine, item), false);
    if (found) {
      this.#now = { arguments: held.arguments, environment: held.environment, live };
      this.#inputs.push({ k: "released", item });
    } else {
      this.#tables.undoTo(mark);
    }
  }

  itemFailures(): readonly NxIrItemFailure[] {
    this.#open();
    return this.#itemFailures;
  }

  undoFlush(): readonly string[] {
    this.#open();
    callEntry();
    const undo = this.#undo;
    if (undo === undefined) {
      return fail(
        "nx-session-undo",
        this.#keepUndo ? "The session has no flush to undo." : "The session was started without keepUndo, so it keeps no flush to undo.",
      );
    }
    this.#undo = undefined;
    if (undo.kind === "reload") {
      // The reload's own counts are named from the program it built. The put-back session keeps
      // its journal with its first segment, but the flush before the reload cannot be undone
      // after it, as in Rust.
      this.#nameCounts();
      const discarded = this.#inputs;
      this.#swap(undo.replaced);
      return discarded.map(discardedName);
    }
    this.#tables.undoFlush();
    this.#now = undo.held;
    this.#flushed = undo.held;
    this.#itemFailures = undo.itemFailures;
    if (undo.reset) {
      this.#epoch = undo.epoch;
      this.#inbound = undo.inbound;
    }
    const inputs = [...undo.inputs, ...this.#inputs];
    this.#inputs = [];
    return inputs.map(discardedName);
  }

  // ------------------------------------------------------------------------------------ output

  #failFlush(error: unknown): never {
    this.#now = this.#flushed;
    this.#tables.undoAll();
    const discarded = this.#inputs;
    this.#inputs = [];
    throw withDiscarded(error, discarded);
  }

  /**
   * Ends a successful flush or reset: the tables are the host's from here, `now` is what the
   * session flushed, and no input is pending. With `keepUndo`, what the session held after the
   * flush before goes into the undo slot, with the inputs the call flushed and the failures that
   * flush left; the journal keeps the call's interval. Called before a reset changes the epoch and
   * the dispatch sequence, so the slot holds the ones before it.
   */
  #settle(live: Live, held: Held, reset: boolean, failures: readonly NxIrItemFailure[]): void {
    const keep = this.#keepUndo;
    this.#tables.settle(keep);
    const before = this.#flushed;
    const itemFailures = this.#itemFailures;
    this.#itemFailures = failures;
    this.#now = { arguments: held.arguments, environment: held.environment, live };
    this.#flushed = this.#now;
    const inputs = this.#inputs;
    this.#inputs = [];
    this.#undo = keep ? { kind: "flush", reset, held: before, inputs, itemFailures, epoch: this.#epoch, inbound: this.#inbound } : undefined;
  }

  flush(): R | undefined {
    this.#open();
    // With no input since the last flush nothing can have changed, so there is nothing to run and
    // no copy of the tree to make.
    if (this.#inputs.length === 0) {
      this.#fuel = 0;
      this.#itemFailures = [];
      if (metered) {
        this.#flushes.push({ ops: 0, cells: 0 });
      }
      return undefined;
    }
    const held = this.#now;
    let live = held.live.fork();
    const epoch = this.#epoch;
    const sequence = live.sequence;
    let ops: SOp[];
    let written: Written;
    let failures: readonly NxIrItemFailure[] = [];
    const start = this.#tables.position;
    const counts = this.#engine.meter.saveCounts();
    const caches = this.#engine.noteCaches();
    try {
      ops = this.#updated(held, live, (engine) => {
        update(engine);
        failures = engine.itemFailures.map(([item, error]) => ({ item, diagnostics: error.diagnostics }));
        return finish(engine);
      }, (again) => (live = again));
      const mark = this.#tables.position;
      try {
        written = this.#write(live, ops, false, epoch);
      } catch (error) {
        this.#tables.undoTo(mark);
        throw error;
      }
    } catch (error) {
      this.#engine.meter.restoreCounts(counts);
      // The batch was refused, or the call failed: what the call added to the schema goes with it.
      this.#engine.restoreCaches(caches);
      if (!(error instanceof NxIrRuntimeError)) {
        // No failure of the program: the session is as it was before the call, its inputs kept.
        this.#tables.undoTo(start);
        throw error;
      }
      return this.#failFlush(error);
    }
    this.#settle(live, held, false, failures);
    return this.#deliver(written, ops, false, epoch, sequence);
  }

  reset(): R {
    this.#open(true);
    const held = this.#now;
    let live = held.live.fork();
    const epoch = this.#epoch + 1;
    let ops: SOp[];
    let written: Written;
    let failures: readonly NxIrItemFailure[] = [];
    const start = this.#tables.position;
    const counts = this.#engine.meter.saveCounts();
    const caches = this.#engine.noteCaches();
    try {
      ops = this.#updated(held, live, (engine) => {
        update(engine);
        failures = engine.itemFailures.map(([item, error]) => ({ item, diagnostics: error.diagnostics }));
        resetOutput(engine);
        const all = finish(engine);
        // The runs a reset gave up are free already.
        engine.released = [];
        return all;
      }, (again) => (live = again));
      const mark = this.#tables.position;
      try {
        written = this.#write(live, ops, true, epoch);
      } catch (error) {
        this.#tables.undoTo(mark);
        throw error;
      }
    } catch (error) {
      this.#engine.meter.restoreCounts(counts);
      // The batch was refused, or the call failed: what the call added to the schema goes with it.
      this.#engine.restoreCaches(caches);
      if (!(error instanceof NxIrRuntimeError)) {
        // No failure of the program: the session is as it was before the call, its inputs kept.
        this.#tables.undoTo(start);
        throw error;
      }
      return this.#failFlush(error);
    }
    this.#settle(live, held, true, failures);
    this.#epoch = epoch;
    this.#inbound = 0;
    this.#broken = false;
    return this.#deliver(written, ops, true, epoch, 0) as R;
  }

  /**
   * Swaps `program` into the session (Rust's `Session::reload`, add-typescript-hot-reload D3).
   * Nothing of the session is touched until the build and its batch have succeeded: the update
   * that brings the tree up to date runs on a fork and puts back what it wrote, and the build runs
   * into new tables under a new engine.
   */
  reload(program: NxPreparedProgram | NxPreparedModule, options?: NxReloadOptions): NxSessionReloaded<R> {
    this.#open(true);
    const source: unknown = program;
    if (typeof source !== "object" || source === null || !("entry" in source || "artifact" in source)) {
      fail("nx-ir-options", "reload takes a prepared program or a prepared module.");
    }
    // Read as sdk-wasm reads them: only `resetAll: true` resets all, and nothing is refused.
    const resetAll = typeof options === "object" && options !== null && (options as NxReloadOptions).resetAll === true;
    callEntry();
    const fuel = this.#fuel;
    try {
      const linked = programOf(program as NxPreparedProgram | NxPreparedModule);
      // Every image carries a templates section, or the program is refused before anything runs.
      statics(linked);
      const states = resetAll ? [] : this.#reloadStates();
      return this.#rebuild(linked, states, resetAll);
    } catch (error) {
      this.#fuel = fuel;
      throw error;
    }
  }

  /**
   * The state to carry: the state of the tree as a flush would leave it. An input writes cells and
   * runs no hole, so an instance a pending input adds or removes is in the tree only after an
   * update. The update runs under the old program on a fork, through the flush's own path, and
   * what it wrote to the tables, the caches and the counts are put back whether it succeeds or not.
   * When it fails, the states come from the tree as it stands: the old program may hold the very
   * fault the new one fixes.
   */
  #reloadStates(): ReloadState[] {
    const held = this.#now;
    const engine = this.#engine;
    const moduleOf = (linked: LinkedModule): number => engine.module(linked);
    if (this.#inputs.length === 0) {
      return reloadStates(held.live, moduleOf);
    }
    let live = held.live.fork();
    const start = this.#tables.position;
    const counts = engine.meter.saveCounts();
    const caches = engine.noteCaches();
    let updated: Live | undefined;
    try {
      this.#updated(held, live, (running) => {
        update(running);
        return [];
      }, (again) => (live = again));
      updated = live;
    } catch (error) {
      if (!(error instanceof NxIrRuntimeError)) {
        throw error;
      }
    } finally {
      this.#tables.undoTo(start);
      engine.meter.restoreCounts(counts);
      engine.restoreCaches(caches);
      engine.beginOutput();
    }
    return reloadStates(updated ?? held.live, moduleOf);
  }

  /** Builds the new session aside, writes its batch, and swaps it in. */
  #rebuild(linked: NxPreparedProgram, states: readonly ReloadState[], resetAll: boolean): NxSessionReloaded<R> {
    const held = this.#now;
    const old = this.#engine;
    const oldProgram = this.#program;
    const epoch = this.#epoch + 1;
    const tables = new Journaled<ActionHandlerValue>();
    const live = new Live();
    let engine: Engine | undefined;
    let build: Build | undefined;
    const ops = this.#run(held.environment, live, () => undefined, (evaluation) => {
      engine = new Engine(linked, this.#limits, evaluation, irBodies);
      engine.tables = tables;
      attach(engine);
      attachPlace(engine);
      return engine;
    }, (built) => {
      if (!resetAll) {
        built.reload = new Build(oldProgram, linked, states, (module) => old.statics.linked[module]!);
      }
      try {
        buildRoot(built, this.#root, held.arguments);
        return finish(built);
      } finally {
        // The engine lives on: no later call may seed an instance from the old tree.
        build = built.reload;
        built.reload = undefined;
      }
    }, true, undefined, linked, tables);
    const written = this.#write(live, ops, true, epoch, engine!, tables);
    // A build has nothing before it to undo to: its journal is dropped, not kept.
    tables.clear();
    const report: NxReloadReport = build?.report() ?? { all: true, changed: [], below: [], unmatched: [] };
    // From here nothing fails but the sink: the new session goes in by moves.
    this.#nameCounts();
    const now: Held = { arguments: held.arguments, environment: held.environment, live };
    const replaced = this.#swap({
      program: linked,
      engine: engine!,
      now,
      flushed: now,
      tables,
      inputs: [],
      itemFailures: [],
      epoch,
      inbound: 0,
      report,
    });
    this.#undo = this.#keepUndo ? { kind: "reload", replaced } : undefined;
    this.#broken = false;
    const batch = this.#deliver(written, ops, true, epoch, 0) as R;
    return { batch, report };
  }

  /** Puts `next` into the session and returns what it held. */
  #swap(next: Swapped): Swapped {
    const replaced: Swapped = {
      program: this.#program,
      engine: this.#engine,
      now: this.#now,
      flushed: this.#flushed,
      tables: this.#tables,
      inputs: this.#inputs,
      itemFailures: this.#itemFailures,
      epoch: this.#epoch,
      inbound: this.#inbound,
      report: this.#report,
    };
    this.#program = next.program;
    this.#engine = next.engine;
    this.#now = next.now;
    this.#flushed = next.flushed;
    this.#tables = next.tables;
    this.#inputs = [...next.inputs];
    this.#itemFailures = next.itemFailures;
    this.#epoch = next.epoch;
    this.#inbound = next.inbound;
    this.#report = next.report;
    return replaced;
  }

  /**
   * Names the counts not yet taken from the program they were counted under, before the session's
   * program changes, and keeps them for the next report. The engine's counts are cleared: an
   * undone reload brings that engine back, and its counts would be reported twice.
   */
  #nameCounts(): void {
    if (metered) {
      this.#named.push(...Session.#sitesOf(this.#engine));
      this.#engine.meter.clearCounts();
    }
  }

  /** The counts by site of `engine`, named by its program. */
  static #sitesOf(engine: Engine): NxMeterSite[] {
    return engine.meter.report(Session.#names(engine), 0, 0)?.sites ?? [];
  }

  /** The names of the sites of `engine`'s program. */
  static #names(engine: Engine): SiteNames {
    return {
      identity: (module) => engine.statics.order[module]!.identity,
      declaration: (module, index) => engine.statics.order[module]!.declarations[index]!.name,
    };
  }

  dispose(): void {
    if (this.#disposed) {
      return;
    }
    this.#disposed = true;
    // Every other member is refused from here (`#open`), so nothing reads these again: a host that
    // keeps the disposed session keeps no tree, no table, no engine, no sink and no program by it.
    const released = undefined as never;
    this.#first = undefined;
    this.#now = released;
    this.#flushed = released;
    this.#tables = released;
    this.#engine = released;
    this.#program = released;
    this.#sink = undefined;
    this.#inputs = [];
    this.#itemFailures = [];
    this.#undo = undefined;
    this.#report = undefined;
    this.#flushes = [];
    this.#named = [];
    this.#opaque = undefined;
  }

  [Symbol.dispose](): void {
    this.dispose();
  }

  // ------------------------------------------------------------------------- the metered build

  /**
   * @internal What the metered entry reads of a session, and nothing in the guarded build, which
   * holds none of it: the report, the dump, the copy and the limits.
   */
  static readonly internals = metered
    ? {
      takeMeterReport(session: Session<unknown>): NxMeterReport {
        session.#open();
        const engine = session.#engine;
        // The counts named before the program last changed come first, each part in its own order.
        const sites = [...session.#named, ...Session.#sitesOf(engine)];
        session.#named = [];
        engine.meter.clearCounts();
        const flushes = session.#flushes;
        session.#flushes = [];
        return { sites, flushes };
      },
      dump(session: Session<unknown>): unknown {
        session.#undisposed();
        const point = (held: Held): unknown => ({
          arguments: held.arguments,
          environment: held.environment.roots,
          live: Live.internals!.dump(held.live),
        });
        // The objects of every program the session holds are named, not written out: the
        // program's first, then a reload's undo slot's, numbered again when either changes, so
        // that a session names its objects as a session that holds the same programs does.
        const programs = [session.#program, ...(session.#undo?.kind === "reload" ? [session.#undo.replaced.program] : [])];
        const named = session.#opaque;
        if (named === undefined || named.programs.length !== programs.length || named.programs.some((held, index) => held !== programs[index])) {
          let opaque: Map<object, number> | undefined;
          for (const held of programs) {
            opaque = opaqueOf(held, opaque);
          }
          session.#opaque = { programs, opaque: opaque! };
        }
        const tablesOf = (tables: Journaled<ActionHandlerValue>): unknown => Journaled.internals!.dump(tables, (handler) => ({
          action: handler.action.declaration.name,
          // How many overrides the handler captured, and their text: a dump names an object held twice by its number.
          overrides: handler.environment?.length ?? null,
          written: handler.environment === undefined ? null : writtenOf(handler.environment),
        }));
        const undo = session.#undo;
        return plain(session.#opaque!.opaque, {
          program: session.#program.entry.module.identity,
          report: session.#report ?? null,
          named: session.#named,
          now: point(session.#now),
          flushed: point(session.#flushed),
          tables: tablesOf(session.#tables),
          caches: Engine.internals!.dump(session.#engine),
          inputs: session.#inputs.map(discardedName),
          itemFailures: session.#itemFailures.map((failure) => [failure.item, failure.diagnostics.map((diagnostic) => diagnostic.code)]),
          undo: undo === undefined
            ? null
            : undo.kind === "flush"
            ? {
              reset: undo.reset, held: point(undo.held), inputs: undo.inputs.map(discardedName),
              itemFailures: undo.itemFailures.map((failure) => failure.item), epoch: undo.epoch,
              inbound: undo.inbound,
            }
            : {
              reload: {
                program: undo.replaced.program.entry.module.identity,
                now: point(undo.replaced.now),
                flushed: point(undo.replaced.flushed),
                tables: tablesOf(undo.replaced.tables),
                caches: Engine.internals!.dump(undo.replaced.engine),
                inputs: undo.replaced.inputs.map(discardedName),
                itemFailures: undo.replaced.itemFailures.map((failure) => failure.item),
                epoch: undo.replaced.epoch,
                inbound: undo.replaced.inbound,
                report: undo.replaced.report ?? null,
              },
            },
          epoch: session.#epoch,
          inbound: session.#inbound,
          broken: session.#broken,
        });
      },
      clone<R>(session: Session<R>): Session<R> {
        session.#undisposed();
        return new Session<R>(new Copy(session), { root: session.#root });
      },
      setLimits(session: Session<unknown>, limits: NxSessionLimits): void {
        session.#undisposed();
        session.#limits = readLimits({ ...(session.#limits as unknown as NxSessionLimits), ...limits });
      },
      liveItems(session: Session<unknown>): number {
        session.#undisposed();
        return session.#now.live.liveItems;
      },
      census(session: Session<unknown>): Census {
        session.#undisposed();
        return censusOf(session.#now.live);
      },
      deferredRuns(session: Session<unknown>): number {
        session.#undisposed();
        return session.#engine.deferredRuns;
      },
      takeFailedCall(session: Session<unknown>): { fuel: number; sites: NxMeterSite[] } | undefined {
        session.#undisposed();
        const failed = session.#failedCall;
        session.#failedCall = undefined;
        return failed;
      },
      identity(session: Session<unknown>): NxSessionIdentity {
        session.#undisposed();
        const live = session.#now.live;
        const engine = session.#engine;
        const moduleOf = (linked: LinkedModule): number => engine.module(linked);
        // A name is written with its module where more than one module declares a component of it.
        const qualified = (name: string): boolean =>
          engine.statics.linked.filter((linked) => linked.module.declarationsByName.get(name)?.kind.tag === "component").length > 1;
        const found = reloadStates(live, moduleOf);
        const written = new Map(found.map((held) => [held.id, writtenReloadPath(held.path, qualified)]));
        return {
          states: statesWritten(live, moduleOf),
          instances: found.map((held) => [written.get(held.id)!, held.state.map((value) => signature(value, moduleOf))]),
          enclosing: found.map((held) => {
            const [above, keys] = enclosingInstance(live, held.id, moduleOf);
            return [above === undefined ? null : written.get(above) ?? null, keys];
          }),
        };
      },
    }
    : undefined;

}

/**
 * Starts a session: builds the root entrypoint `options.root` of `program` with
 * `options.arguments`, and holds its output live. Without a sink the session writes value-stream
 * batches, the first of which is `firstBatch`; with one, each call that writes ops gives them to
 * the sink once the call has succeeded, and returns what the sink's `end` gave.
 *
 * <para>A failed call throws `NxIrRuntimeError` and leaves the session as it was before the call,
 * but for a failed `flush` or `reset`, which discards the inputs since the last flush and names
 * them in the note of the first diagnostic. A sink that throws breaks the session
 * (`nx-session-sink`) until `reset`.</para>
 */
export function startSession(program: NxPreparedProgram | NxPreparedModule, options: NxSessionStart): NxSession;
export function startSession<R>(program: NxPreparedProgram | NxPreparedModule, options: NxSessionStart & { sink: NxSink<R> }): NxSession<R>;
export function startSession<R>(program: NxPreparedProgram | NxPreparedModule, options: NxSessionStart & { sink?: NxSink<R> }): NxSession<R> {
  return new Session<R>(program, options);
}


/**
 * What a session's component instances are told apart by, as the Rust session's tests write it:
 * each identity path written out, in the order of the texts, with the state there, and each reload
 * path, in tree order, with the state there. A state value is written as an identity path writes
 * data.
 */
export interface NxSessionIdentity {
  readonly states: readonly (readonly [string, readonly string[]])[];
  readonly instances: readonly (readonly [string, readonly string[]])[];
  /**
   * For each entry of `instances`, what the tree says of the instance by itself: the reload path
   * of the instance that encloses it, or `null` for none, and the keys of the keyed rows between.
   */
  readonly enclosing: readonly (readonly [string | null, readonly string[]])[];
}

/** @internal What the metered entry's `$session` reads of a session; `undefined` in the guarded build. */
export const sessionInternals = metered
  ? {
    dump: (session: NxSession<unknown>): unknown => Session.internals!.dump(session as Session<unknown>),
    clone: <R>(session: NxSession<R>): NxSession<R> => Session.internals!.clone(session as Session<R>),
    setLimits: (session: NxSession<unknown>, limits: NxSessionLimits): void => Session.internals!.setLimits(session as Session<unknown>, limits),
    liveItems: (session: NxSession<unknown>): number => Session.internals!.liveItems(session as Session<unknown>),
    census: (session: NxSession<unknown>): Census => Session.internals!.census(session as Session<unknown>),
    /** How many runs the session's engine deferred and charged with none made (part C3). */
    deferredRuns: (session: NxSession<unknown>): number => Session.internals!.deferredRuns(session as Session<unknown>),
    /**
     * The fuel and the meter sites the session's last run that failed charged before it failed,
     * which the session itself reports nothing of; `undefined` when none failed since the last
     * take. Test-only, as Rust's `Session::take_failed_call` (review RF89).
     */
    takeFailedCall: (session: NxSession<unknown>): { fuel: number; sites: NxMeterSite[] } | undefined =>
      Session.internals!.takeFailedCall(session as Session<unknown>),
    identity: (session: NxSession<unknown>): NxSessionIdentity => Session.internals!.identity(session as Session<unknown>),
    takeMeterReport: (session: NxSession<unknown>): NxMeterReport => Session.internals!.takeMeterReport(session as Session<unknown>),
    probe,
    shortcutCheck,
    /** Lowers the fold bounds of the sessions started from here on (`foldBounds` of a session script); `undefined` puts them back. */
    setFoldBounds,
    /** Turns part C3's deferral of exact reads off (`false`) or back on, for every session. */
    setDeferral,
    /** Turns the append shortcut of a keyed loop's rerun off (`false`) or back on, for every session. */
    setAppendShortcut,
    /** Moves the append shortcut's splice by an offset, a fault its check must catch; 0 takes it out. */
    setAppendFault,
    /** Makes the direct write of an exact prop's record leave its computation marked, a fault its check must catch; `false` takes it out. */
    setExactRecordFault,
  }
  : undefined;
