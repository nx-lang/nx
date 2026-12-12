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

import { defaultReport, type ExternalFactory } from "../shared.js";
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

/** A mounted session, and how to take it down. */
export interface NxMount {
  /** The session the mount started. Take the mount down with `unmount`, not `session.dispose()`. */
  readonly session: NxSession<void>;
  /**
   * Takes the mount down: disposes the session, cancels a queued flush, disposes every factory
   * view, empties the container and removes its delegated listeners. A dispatch after it sends
   * nothing and reports nothing. Calling it again does nothing.
   */
  unmount(): void;
  /** Calls `unmount`, for `using`. */
  [Symbol.dispose](): void;
}

/**
 * Starts a session of `program` from `start` on a {@link DomSink} that renders into `container`,
 * and returns it with its `unmount`. A factory's dispatch, from its context's `dispatch` or a
 * `listen`ed element, goes to the session's `dispatchActions` and is flushed as `options.flush`
 * says; neither a dispatch nor a flush throws into the event listener. A dispatch made while the
 * session writes to the sink (from a factory, in a flush, reset or reload the mount or the host
 * runs) is flushed after that call returns, never inside it. A failed flush leaves the container as
 * the last flush left it, and one that broke the session (its sink threw) leaves it broken until
 * the host calls `reset` or `reload`. A reload rebuilds the container from its reset frame, as a
 * reset does. The start itself throws as `startSession`
 * does, after disposing the views its build made and emptying the container.
 */
export function mountSession(
  program: NxPreparedProgram,
  start: NxSessionStart,
  container: Element,
  options: MountOptions = {}
): NxMount {
  const report = options.onError ?? defaultReport;
  const sink = new DomSink(
    container,
    options.components === undefined ? { onError: report } : { components: options.components, onError: report }
  );
  const begin = (options.startSession ?? startSession) as unknown as Start;
  let session: NxSession<void>;
  try {
    session = begin(program, { ...start, sink });
  } catch (error) {
    sink.dispose();
    throw error;
  }
  const sync = options.flush === "sync";
  let queued = false;
  let flushing = false;
  let again = false;
  let unmounted = false;
  const run = (): void => {
    flushing = true;
    try {
      do {
        again = false;
        try {
          session.flush();
        } catch (error) {
          // A factory that unmounted the page during the flush leaves the rest of the call's ops
          // nowhere to go; that failure is the unmount's, not the host's.
          if (!unmounted) {
            report(error);
          }
        }
      } while (again && !unmounted);
    } finally {
      flushing = false;
    }
  };
  // A microtask runs on an empty stack, so no session call is writing to the sink then; a
  // `writing` still set is left by a call that threw before its `end`.
  const runQueued = (): void => {
    queued = false;
    if (!unmounted) {
      run();
    }
  };
  const queue = (): void => {
    if (!queued) {
      queued = true;
      queueMicrotask(runQueued);
    }
  };
  const flushNow = (): void => {
    if (unmounted) {
      return;
    }
    if (flushing) {
      // A dispatch from a factory's `update` during the mount's flush: flushed once it returns.
      again = true;
    } else if (sink.writing) {
      // A dispatch from a factory during a call the host made on `session` (a flush, a reset, a reload):
      // flushed in a microtask, once that call has returned.
      queue();
    } else {
      run();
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
      flushNow();
    } else {
      queue();
    }
  });
  const unmount = (): void => {
    if (unmounted) {
      return;
    }
    unmounted = true;
    session.dispose();
    sink.dispose();
  };
  return { session, unmount, [Symbol.dispose]: unmount };
}
