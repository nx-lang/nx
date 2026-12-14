/**
 * The session entry: `renderOnce`, which renders a root of a program once through the template
 * engine and returns the value a host mirror would read from the first batch, built by a value
 * sink from the ops (`value-sink.ts`).
 *
 * <para>This is the guarded build's source and the metered build's: the package build bundles it
 * twice, with `METERED` false for `@nx-lang/ir-runtime/session`, which charges fuel and holds no
 * attribution code, and true for `@nx-lang/ir-runtime/session/metered`, which also counts events
 * by site and fills the `meter` option.</para>
 */

import { beginEnvironment } from "../environment.js";
import { evaluate } from "../evaluate.js";
import { measureRecord, measureValue, requirePlainRecord, type InputMeasure, type NxCanonicalValue, type NxHostRecord } from "../host.js";
import { fail, type NxPreparedModule } from "../image.js";
import { programOf, type NxPreparedProgram } from "../link.js";
import { irBodies, type HoleBodies } from "./bodies.js";
import { commit, typeStatic } from "./commit.js";
import { Engine, statics } from "./engine.js";
import type { NxMeterReport } from "./meter.js";
import { mirrorValue } from "./mirror-value.js";
import { readSessionLimits, type NxSessionOptions, type SessionLimits } from "./options.js";
import { buildRoot } from "./place.js";
import { DECLARED_ANY } from "./schema.js";
import { sessionInternals } from "./session.js";
import { sinkValue } from "./value-sink.js";

export {
  NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_COMPONENT_DEPTH, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
  NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES, type NxSessionOptions,
} from "./options.js";
export type { NxMeterReport, NxMeterSite } from "./meter.js";
export {
  startSession, type NxActionDispatch, type NxIrItemFailure, type NxRealizeItemOptions, type NxSession, type NxSessionDispatched,
  type NxSessionEffect, type NxSessionLimits, type NxSessionStart,
} from "./session.js";
export type { NxReloadEntry, NxReloadOptions, NxReloadReport, NxSessionReloaded } from "./reload.js";
export type { NxSink, SinkFrame, SinkValue, StreamTemplateEntry, StreamTypeEntry } from "./sink.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** The options a render reads: those of the API, and in the metered build where to report what it ran. */
type RenderOptions = NxSessionOptions & { readonly meter?: unknown };

/** What one render gave, for the package's own tests: the first batch as well as the value. */
export interface Rendered {
  readonly value: NxCanonicalValue;
  /** The first batch, which the metered build alone writes. */
  readonly batch: Uint8Array | undefined;
  readonly fuel: number;
  readonly liveNodes: number;
  /** The rows and leaf items the build held. */
  readonly liveItems: number;
  /** How many holes and conditions the build ran as exact reads, exact props among them, which the metered build alone counts. */
  readonly exactReads: number | undefined;
  /** How many held constructions' fragments were made with no run, which the metered build alone counts. */
  readonly heldFragments: number | undefined;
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
    // The commit numbers the ops and makes the encoder's checks, so the render fails where a
    // batch's encoding would, and the value sink builds the value from the ops. The metered
    // build also writes the batch, for its report and for the package's tests. Nothing receives a
    // batch, so neither build is bound by `maxBatchCells`.
    const committed = commit(engine.schema, engine.tables, engine.ops, FIRST, metered, false);
    const batch = committed.batch;
    const cells = batch === undefined ? 0 : batch.length / 4;
    const value = sinkValue(engine.schema, engine.ops, committed.tokens);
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
    return {
      value, batch, fuel: engine.meter.spent, liveNodes: engine.live.liveNodes, liveItems: engine.live.liveItems,
      exactReads: metered ? engine.exactReads : undefined, heldFragments: metered ? engine.heldFragments : undefined, report,
    };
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

const FIRST = { reset: false, epoch: 0, sequence: 0 };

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
 * @internal What the package's own tests read of a render: the fuel and the live nodes beside the
 * value, and the render run over other hole bodies; and, in the metered build alone, the first
 * batch, the stage 1 reading of one (`mirrorValue`) and what a test reads of a session (`dump`,
 * `clone`, `setLimits`, `probe`). Not part of the API.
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
  ...(metered ? { mirrorValue } : undefined),
  ...sessionInternals,
} as {
  render(program: NxPreparedProgram | NxPreparedModule, root: string, args?: NxHostRecord, options?: RenderOptions, bodies?: HoleBodies): Rendered;
  bodies: HoleBodies;
  metered: boolean;
  /** The stage 1 reading of a first batch (`mirror-value.ts`); in the metered build alone. */
  mirrorValue?: (batch: Uint8Array) => NxCanonicalValue;
} & Partial<NonNullable<typeof sessionInternals>>;
