/**
 * `mountSession`: a TypeScript session rendered by a `DomSink` into a container, with its factories'
 * dispatches sent in process and flushed once per microtask (design D11 of add-typescript-session).
 */

import type { NxPreparedProgram } from "@nx-lang/ir-runtime";
import {
  startSession,
  type NxSession,
  type NxSessionDispatched,
  type NxSessionStart,
  type NxSink
} from "@nx-lang/ir-runtime/session";

import type { ExternalFactory } from "../shared.js";
import { DomSink } from "./dom-sink.js";

export interface MountOptions {
  /** External-component factories by type name, as `DomApplierOptions` names them. */
  readonly components?: Readonly<Record<string, ExternalFactory>>;
  /**
   * When a dispatch is flushed: `"microtask"` (the default) queues one microtask at the first
   * dispatch after a flush, so the dispatches made before it runs share one flush; `"sync"`
   * flushes after each dispatch.
   */
  readonly flush?: "microtask" | "sync";
  /** Receives what each dispatch gave: the effects no handler took, and the stale tokens. */
  onDispatched?(dispatched: NxSessionDispatched): void;
  /**
   * Receives what a dispatch or a flush threw. The default is `reportError` where the platform
   * defines it and `console.error` where it does not.
   */
  onError?(error: unknown): void;
  /** The `startSession` to run, such as the metered entry's for a test; the guarded entry's by default. */
  readonly startSession?: typeof startSession;
}

type Start = (
  program: NxPreparedProgram,
  options: NxSessionStart & { sink: NxSink<void> }
) => NxSession<void>;

/** The default error report: `reportError` where defined, `console.error` where not (Node 22). */
function defaultReport(error: unknown): void {
  const report = (globalThis as { reportError?: (error: unknown) => void }).reportError;
  if (typeof report === "function") {
    report(error);
  } else {
    console.error(error);
  }
}

/**
 * Starts a session of `program` from `start` on a {@link DomSink} that renders into `container`,
 * and returns it. A factory's dispatch, from its context's `dispatch` or a `listen`ed element, goes
 * to the session's `dispatchActions` and is flushed as `options.flush` says; neither a dispatch nor
 * a flush throws into the event listener. A failed flush leaves the container as the last flush
 * left it, and one that broke the session (its sink threw) leaves it broken until the host calls
 * `reset`. The start itself throws as `startSession` does.
 */
export function mountSession(
  program: NxPreparedProgram,
  start: NxSessionStart,
  container: Element,
  options: MountOptions = {}
): NxSession<void> {
  const sink = new DomSink(container, options.components === undefined ? {} : { components: options.components });
  const begin = (options.startSession ?? startSession) as unknown as Start;
  const session = begin(program, { ...start, sink });
  const report = options.onError ?? defaultReport;
  const sync = options.flush === "sync";
  let queued = false;
  const flush = (): void => {
    queued = false;
    try {
      session.flush();
    } catch (error) {
      report(error);
    }
  };
  sink.connect((dispatch) => {
    let dispatched: NxSessionDispatched;
    try {
      dispatched = session.dispatchActions([dispatch]);
    } catch (error) {
      // A refused dispatch changed nothing, so there is nothing to flush.
      report(error);
      return;
    }
    try {
      options.onDispatched?.(dispatched);
    } catch (error) {
      report(error);
    }
    if (sync) {
      flush();
    } else if (!queued) {
      queued = true;
      queueMicrotask(flush);
    }
  });
  return session;
}
