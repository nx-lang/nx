/**
 * The session entry: `renderOnce`, which renders a root of a program once through the template
 * engine and returns the value a host mirror reads from the first batch.
 *
 * <para>This is the guarded build's source and the metered build's: the package build bundles it
 * twice, with `METERED` false for `@nx-lang/ir-runtime/session`, which charges fuel and holds no
 * attribution code, and true for `@nx-lang/ir-runtime/session/metered`, which also counts events
 * by site and fills the `meter` option.</para>
 */

import {
  FIELD_FLAG_CONTENT, HostMirror, Occurrence, TYPE_FLAG_UPDATE, TypeKind, type MType, type MValue,
} from "@nx-lang/value-stream";

import { beginEnvironment } from "../environment.js";
import { evaluate } from "../evaluate.js";
import { measureRecord, measureValue, requirePlainRecord, type InputMeasure, type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { fail, type NxPreparedModule } from "../image.js";
import { programOf, type NxPreparedProgram } from "../link.js";
import { irBodies, type HoleBodies } from "./bodies.js";
import type { StaticValue, StreamTemplate } from "./derive.js";
import { encode, typeStatic, type Sv } from "./encode.js";
import { Engine, statics } from "./engine.js";
import type { NxMeterReport } from "./meter.js";
import { readSessionLimits, type NxSessionOptions, type SessionLimits } from "./options.js";
import { buildRoot } from "./place.js";
import { DECLARED_ANY, type SchemaType } from "./schema.js";

export {
  NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_COMPONENT_DEPTH, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
  NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES, type NxSessionOptions,
} from "./options.js";
export type { NxMeterReport, NxMeterSite } from "./meter.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** The options a render reads: those of the API, and in the metered build where to report what it ran. */
type RenderOptions = NxSessionOptions & { readonly meter?: unknown };

/** What one render gave, for the package's own tests: the first batch as well as the value. */
export interface Rendered {
  readonly value: NxCanonicalValue;
  readonly batch: Uint8Array;
  readonly fuel: number;
  readonly liveNodes: number;
  /** The rows and leaf items the build held. */
  readonly liveItems: number;
}

/** The `meter` object of a render's options with its members removed, or `undefined` when there is none to fill. */
function clearedMeter(meter: unknown): NxMeterReport | undefined {
  if (!metered || meter === undefined) {
    return undefined;
  }
  if (typeof meter !== "object" || meter === null) {
    fail("nx-ir-options", `The meter option must be an object the runtime can write to, got ${meter === null ? "null" : typeof meter}.`);
  }
  const sink = meter as NxMeterReport;
  try {
    sink.sites = [];
    sink.flushes = [];
    delete sink.sites;
    delete sink.flushes;
  } catch {
    fail("nx-ir-options", "The meter option must be an object the runtime can write to: its members could not be set and removed.");
  }
  return sink;
}

/**
 * Removes what an earlier call left in the `usage` and `meter` objects of a render's options, for
 * a call that is refused before it runs. Neither object is checked here: one the runtime cannot
 * write to is refused where it is cleared for a call that runs, and holds no report to remove.
 */
function dropReports(options: RenderOptions): void {
  const drop = (sink: unknown, member: string): void => {
    if (typeof sink === "object" && sink !== null) {
      try {
        delete (sink as Record<string, unknown>)[member];
      } catch {
        // An object that cannot be written to holds nothing the runtime wrote.
      }
    }
  };
  drop(options.usage, "operations");
  drop(options.usage, "inputSize");
  drop(options.usage, "fuel");
  if (metered) {
    drop(options.meter, "sites");
    drop(options.meter, "flushes");
  }
}

/**
 * Runs the first build of `root` under the session guards and hands the engine, holding the
 * build's op log, to `finish` inside the evaluation, so that what `finish` throws is a failure of
 * the call.
 */
function firstBuild<T>(
  program: NxPreparedProgram | NxPreparedModule,
  root: string,
  args: NxHostRecord,
  options: NxSessionOptions,
  bodies: HoleBodies,
  limits: SessionLimits,
  finish: (engine: Engine) => T,
): T {
  // A render takes fuel and no operation budget, and reports no origins.
  const runtime = {
    maxCallDepth: limits.maxCallDepth,
    maxRangeLength: limits.maxRangeLength,
    ...(limits.maxInputSize === undefined ? {} : { maxInputSize: limits.maxInputSize }),
    ...(options.environment === undefined ? {} : { environment: options.environment }),
    ...(options.usage === undefined ? {} : { usage: options.usage }),
  };
  const measured = (input: InputMeasure): void => {
    measureRecord(input, args);
    for (const [, value] of options.environment?.roots ?? []) {
      measureValue(input, value);
    }
  };
  return evaluate(runtime, measured, (evaluation) => {
    requirePlainRecord(args, "the arguments renderOnce is given");
    const linked = programOf(program);
    // Every image carries a templates section, or the program is refused before anything runs.
    statics(linked);
    beginEnvironment(linked, evaluation);
    const engine = new Engine(linked, limits, evaluation, bodies);
    evaluation.engine = engine;
    evaluation.env.tracks = [];
    buildRoot(engine, root, args);
    return finish(engine);
  });
}

function render(
  program: NxPreparedProgram | NxPreparedModule,
  root: string,
  args: NxHostRecord,
  options: RenderOptions,
  bodies: HoleBodies,
): Rendered {
  // The reports are cleared before an option can refuse the call, so that an object the host gave
  // to an earlier render never shows that render's numbers for this one. `evaluate` clears
  // `usage` when it is reached; a call refused here, for its `meter` or for a limit, clears it
  // itself.
  let meter: NxMeterReport | undefined;
  let limits: SessionLimits;
  try {
    meter = clearedMeter(options.meter);
    limits = readSessionLimits(options);
  } catch (refusal) {
    dropReports(options);
    throw refusal;
  }
  const rendered = firstBuild(program, root, args, options, bodies, limits, (engine) => {
    // Nothing receives the batch, so it is not bound by `maxBatchCells`.
    const batch = encode(engine.schema, engine.tables, engine.ops);
    const cells = batch.length / 4;
    const mirror = new HostMirror();
    try {
      mirror.apply(batch);
    } catch (error) {
      fail("nx-ir-templates", `The rendered output is not a value stream: ${error instanceof Error ? error.message : String(error)}.`);
    }
    const value = mirror.root === null ? [] : read(mirror, mirror.root);
    const report = metered
      ? engine.meter.report(
          {
            identity: (module) => engine.statics.order[module]!.identity,
            declaration: (module, index) => engine.statics.order[module]!.declarations[index]!.name,
          },
          engine.ops.length,
          cells,
        )
      : undefined;
    return { value, batch, fuel: engine.meter.spent, liveNodes: engine.liveNodes, liveItems: engine.liveItems, report };
  });
  // The reports are the host's objects, and a write to one can run the host's code. Whatever that
  // does, the call's own outcome stands.
  if (options.usage !== undefined) {
    try {
      options.usage.fuel = rendered.fuel;
    } catch {
      // Dropped.
    }
  }
  if (metered && meter !== undefined && rendered.report !== undefined) {
    try {
      if (rendered.report.sites !== undefined) {
        meter.sites = rendered.report.sites;
      }
      if (rendered.report.flushes !== undefined) {
        meter.flushes = rendered.report.flushes;
      }
    } catch {
      // Dropped.
    }
  }
  return rendered;
}

// ------------------------------------------------------------------------------------------------
// The value a mirror holds, in the runtime's canonical host form
// ------------------------------------------------------------------------------------------------

/**
 * Sets an own enumerable property, as `JSON.parse` does. A plain assignment to `__proto__` would
 * set the prototype and drop the field, so that one name is defined; every other is assigned,
 * which on an object literal is the same property and costs a tenth of defining it.
 */
function setOwn(target: Record<string, NxCanonicalValue>, name: string, value: NxCanonicalValue): void {
  if (name === "__proto__") {
    Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
  } else {
    target[name] = value;
  }
}

function read(mirror: HostMirror, value: MValue): NxCanonicalValue {
  switch (value.k) {
    case "empty":
      return [];
    case "bool":
      return value.v;
    case "int":
      return Number(value.v);
    case "float":
      return value.v;
    case "string":
      return value.v;
    case "case":
      return mirror.types[value.type]!.cases[value.index]!;
    case "node": {
      const node = mirror.node(value.key)!;
      if (node.type === null) {
        return readOpen(mirror, node.named.entries());
      }
      // A node's fields are read in field order, whatever order the batch set them in.
      const type = mirror.types[node.type]!;
      const out: Record<string, NxCanonicalValue> = { $type: type.name };
      const fields = node.fields;
      if (fields.size === 1) {
        for (const [field, held] of fields) {
          readField(mirror, out, type, field, held);
        }
        return out;
      }
      const indices = Array.from(fields.keys()).sort(ascending);
      for (let at = 0; at < indices.length; at += 1) {
        readField(mirror, out, type, indices[at]!, fields.get(indices[at]!)!);
      }
      return out;
    }
    case "list":
      return readItems(mirror, value.items);
    case "record": {
      const type = mirror.types[value.type]!;
      const out: Record<string, NxCanonicalValue> = { $type: type.name };
      for (const [field, held] of value.fields) {
        readField(mirror, out, type, field, held);
      }
      return out;
    }
    case "open":
      return readOpen(mirror, value.entries);
    case "handler":
      return { $type: "ActionHandler", action: mirror.types[value.action]!.name, token: String(value.token) };
    case "function":
      return { $type: "Function", module: value.module, name: value.name };
  }
}

const ascending = (left: number, right: number): number => left - right;

function readItems(mirror: HostMirror, items: readonly MValue[]): NxCanonicalValue[] {
  const out = new Array<NxCanonicalValue>(items.length);
  for (let at = 0; at < items.length; at += 1) {
    out[at] = read(mirror, items[at]!);
  }
  return out;
}

/** Reads one field of a record into `out`, shaped as the mirror's own reads shape it. */
function readField(mirror: HostMirror, out: Record<string, NxCanonicalValue>, type: MType, field: number, value: MValue): void {
  const declared = type.fields[field]!;
  const content = (declared.flags & FIELD_FLAG_CONTENT) !== 0;
  if (value.k === "empty") {
    if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
      setOwn(out, declared.name, null);
      return;
    }
    if (content) {
      return;
    }
  }
  if (value.k === "list") {
    const single = (type.kind === TypeKind.element && content)
      || declared.occurrence === Occurrence.one || declared.occurrence === Occurrence.optional;
    setOwn(out, declared.name, single && value.items.length === 1 ? read(mirror, value.items[0]!) : readItems(mirror, value.items));
    return;
  }
  setOwn(out, declared.name, read(mirror, value));
}

function readOpen(mirror: HostMirror, entries: Iterable<readonly [string, MValue]>): NxCanonicalValue {
  const out: Record<string, NxCanonicalValue> = {};
  for (const [name, value] of entries) {
    setOwn(out, name, read(mirror, value));
  }
  return out;
}


// ------------------------------------------------------------------------------------------------
// The first build's seam, for part H's benchmark spike
// ------------------------------------------------------------------------------------------------

/**
 * @internal What a first build's sink receives, before part B1's commit numbers and checks the ops
 * (design D4): each op of the build's log in order, with its types as schema keys, its strings as
 * text and its templates as derived. Part H times a `DomSink` prototype through it. Not part of
 * the API.
 */
export interface FirstBuildSink {
  begin(frame: FirstBuildFrame): void;
  root(value: Sv): void;
  create(node: number, type: number, fields: readonly (readonly [number, Sv])[]): void;
  createOpen(node: number, named: readonly (readonly [string, Sv])[]): void;
  /** `key` names the stream template, which is the same object for every instance of one key. */
  instance(base: number, key: string, template: StreamTemplate, values: readonly Sv[]): void;
  end(): void;
}

/** @internal What a first build's sink reads of the engine. */
export interface FirstBuildFrame {
  /** The schema type of a key. */
  type(key: number): SchemaType;
  /** A template's static entry as an op's value: typed against field `field` of type `type`. */
  value(value: StaticValue, type: number, field: number): Sv;
  /** The token of a handler, numbered at first use as the encoder numbers it. */
  token(handle: number): number;
}

/** @internal What a first build gave: the batch on the byte path, the op count, fuel and live nodes. */
export interface FirstBuilt {
  readonly batch: Uint8Array | undefined;
  readonly ops: number;
  readonly fuel: number;
  readonly liveNodes: number;
}

function replay(engine: Engine, sink: FirstBuildSink): void {
  const schema = engine.schema;
  sink.begin({
    type: (key) => schema.get(key),
    value: (value, type, field) => typeStatic(schema, value, schema.get(type).fields[field]?.declared ?? DECLARED_ANY),
    token: (handle) => engine.tables.sendHandler(handle),
  });
  for (const op of engine.ops) {
    switch (op.op) {
      case "root":
        sink.root(op.value);
        break;
      case "create":
        sink.create(op.node, op.type, op.fields);
        break;
      case "createOpen":
        sink.createOpen(op.node, op.named);
        break;
      case "instance":
        sink.instance(op.base, op.key, op.template, op.values);
        break;
    }
  }
  sink.end();
}

/**
 * The first build alone, for the benchmark: `"ops"` stops at the op log, `"batch"` also writes
 * the batch (the byte path, with no mirror), and a sink receives the op log in place of a batch.
 */
function start(
  program: NxPreparedProgram | NxPreparedModule,
  root: string,
  args: NxHostRecord,
  options: NxSessionOptions,
  output: "ops" | "batch" | FirstBuildSink,
): FirstBuilt {
  const limits = readSessionLimits(options);
  return firstBuild(program, root, args, options, irBodies, limits, (engine) => {
    let batch: Uint8Array | undefined;
    if (output === "batch") {
      batch = encode(engine.schema, engine.tables, engine.ops);
    } else if (output !== "ops") {
      replay(engine, output);
    }
    return { batch, ops: engine.ops.length, fuel: engine.meter.spent, liveNodes: engine.liveNodes };
  });
}

// ------------------------------------------------------------------------------------------------
// The API
// ------------------------------------------------------------------------------------------------

/**
 * Renders the root entrypoint `root` of the entry module once, a function or a component, with
 * `args` by name, and returns its value with every authored component replaced by what its body
 * renders. A handler in the value is an `ActionHandler` record whose `token` is the stream's
 * token as a string. Nothing is kept after the call.
 *
 * <para>The render runs under fuel and the session guards, each with the Rust runtime's default
 * (`maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`, `maxLiveItems`,
 * `maxCallDepth`, `maxRangeLength`, `maxInputSize`); one that is exceeded fails the call with
 * `nx-ir-resource-limit`, naming the limit. `maxLiveNodes` and `maxLiveItems` are checked as the
 * output grows. `maxBatchCells` is read and checked as an option, but the render hands no batch to
 * a host, so it does not bind it. `maxOperations` and `origins` are ignored. With
 * `usage`, `usage.fuel` is the fuel the call spent when it returns. Every image of the program
 * must carry a templates section.</para>
 */
export function renderOnce(
  program: NxPreparedProgram | NxPreparedModule,
  root: string,
  args: NxHostRecord = {},
  options: NxSessionOptions = {},
): NxCanonicalValue {
  return render(program, root, args, options, irBodies).value;
}

/**
 * @internal What the package's own tests read of a render: the first batch, the fuel and the live
 * nodes beside the value, and the render run over other hole bodies. Not part of the API.
 */
export const $session = {
  render(
    program: NxPreparedProgram | NxPreparedModule,
    root: string,
    args: NxHostRecord = {},
    options: RenderOptions = {},
    bodies: HoleBodies = irBodies,
  ): Rendered {
    return render(program, root, args, options, bodies);
  },
  start,
  bodies: irBodies,
  metered,
};
