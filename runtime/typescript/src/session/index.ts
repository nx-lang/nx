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
  FIELD_FLAG_CONTENT, HostMirror, Occurrence, TYPE_FLAG_UPDATE, TypeKind, type MField, type MType, type MValue,
} from "@nx-lang/value-stream";

import { beginEnvironment } from "../environment.js";
import { evaluate } from "../evaluate.js";
import { measureRecord, measureValue, requirePlainRecord, type InputMeasure, type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { fail, failLimit, type NxPreparedModule } from "../image.js";
import { programOf, type NxPreparedProgram } from "../link.js";
import { irBodies, type HoleBodies } from "./bodies.js";
import { encode } from "./encode.js";
import { Engine, statics } from "./engine.js";
import type { NxMeterReport } from "./meter.js";
import { readSessionLimits, type NxSessionOptions, type SessionLimits } from "./options.js";
import { buildRoot } from "./place.js";

export {
  NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_COMPONENT_DEPTH, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
  NX_DEFAULT_MAX_LIVE_NODES, type NxSessionOptions,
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
  const rendered = evaluate(runtime, measured, (evaluation) => {
    requirePlainRecord(args, "the arguments renderOnce is given");
    const linked = programOf(program);
    // Every image carries a templates section, or the program is refused before anything runs.
    statics(linked);
    beginEnvironment(linked, evaluation);
    const engine = new Engine(linked, limits, evaluation, bodies);
    evaluation.engine = engine;
    evaluation.env.tracks = [];
    buildRoot(engine, root, args);
    const batch = encode(engine.schema, engine.tables, engine.ops);
    const cells = batch.length / 4;
    if (cells > limits.maxBatchCells) {
      failLimit(
        { name: "maxBatchCells", value: limits.maxBatchCells },
        `The batch holds ${cells} cells, more than the ${limits.maxBatchCells} maxBatchCells allows.`,
      );
    }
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
    return { value, batch, fuel: engine.meter.spent, liveNodes: engine.liveNodes, report };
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

type Shape =
  | { readonly s: "omit" }
  | { readonly s: "null" }
  | { readonly s: "list"; readonly items: readonly MValue[] }
  | { readonly s: "value"; readonly value: MValue };

/** How a field's value reads back, as the mirror's own reads shape it. */
function readShape(type: MType, field: MField, value: MValue): Shape {
  const content = (field.flags & FIELD_FLAG_CONTENT) !== 0;
  if (value.k === "empty") {
    if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
      return { s: "null" };
    }
    if (content) {
      return { s: "omit" };
    }
  }
  if (value.k === "list") {
    const single = (type.kind === TypeKind.element && content)
      || field.occurrence === Occurrence.one || field.occurrence === Occurrence.optional;
    return single && value.items.length === 1 ? { s: "value", value: value.items[0]! } : { s: "list", items: value.items };
  }
  return { s: "value", value };
}

function setOwn(target: Record<string, NxCanonicalValue>, name: string, value: NxCanonicalValue): void {
  Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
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
      return node.type === null
        ? readOpen(mirror, node.named.entries())
        : readRecord(mirror, node.type, [...node.fields.entries()].sort((left, right) => left[0] - right[0]));
    }
    case "list":
      return value.items.map((item) => read(mirror, item));
    case "record":
      return readRecord(mirror, value.type, value.fields);
    case "open":
      return readOpen(mirror, value.entries);
    case "handler":
      return { $type: "ActionHandler", action: mirror.types[value.action]!.name, token: String(value.token) };
    case "function":
      return { $type: "Function", module: value.module, name: value.name };
  }
}

function readRecord(mirror: HostMirror, typeId: number, fields: Iterable<readonly [number, MValue]>): NxCanonicalValue {
  const type = mirror.types[typeId]!;
  const out: Record<string, NxCanonicalValue> = { $type: type.name };
  for (const [field, value] of fields) {
    const declared = type.fields[field]!;
    const shape = readShape(type, declared, value);
    switch (shape.s) {
      case "omit":
        break;
      case "null":
        setOwn(out, declared.name, null);
        break;
      case "list":
        setOwn(out, declared.name, shape.items.map((item) => read(mirror, item)));
        break;
      case "value":
        setOwn(out, declared.name, read(mirror, shape.value));
        break;
    }
  }
  return out;
}

function readOpen(mirror: HostMirror, entries: Iterable<readonly [string, MValue]>): NxCanonicalValue {
  const out: Record<string, NxCanonicalValue> = {};
  for (const [name, value] of entries) {
    setOwn(out, name, read(mirror, value));
  }
  return out;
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
 * (`maxFuel`, `maxInstanceDepth`, `maxComponentDepth`, `maxLiveNodes`, `maxBatchCells`,
 * `maxCallDepth`, `maxRangeLength`, `maxInputSize`); one that is exceeded fails the call with
 * `nx-ir-resource-limit`, naming the limit. `maxOperations` and `origins` are ignored. With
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
  bodies: irBodies,
  metered,
};
