/**
 * The metered session entry, `@nx-lang/ir-runtime/session/metered`: the engine of the `session`
 * entry, which also counts its events by site and fills the `meter` option. For tests, tooling
 * and CI; a client ships the `session` entry, which holds no meter.
 */

import type { NxCanonicalValue, NxHostRecord } from "../host.js";
import type { NxPreparedModule } from "../image.js";
import type { NxPreparedProgram } from "../link.js";
import { $session } from "./index.js";
import type { NxMeterReport } from "./meter.js";
import type { NxSessionOptions } from "./options.js";
import type { NxSession } from "./session.js";

export * from "./index.js";

/** The options of a render in the metered build: those of any render, and where to report what it ran. */
export interface NxMeteredSessionOptions extends NxSessionOptions {
  /**
   * An object of the host's that the render writes its meter report to. Its `sites` and `flushes`
   * are removed when the call begins and set when it returns; a call that throws leaves it empty.
   * The report is in the form the render-once records hold, and holds no time.
   */
  readonly meter?: NxMeterReport;
}

/**
 * `renderOnce` of the `session` entry, which also fills `options.meter`, when the options carry
 * one, with what the call ran by source site and what it wrote.
 */
export function renderOnce(
  program: NxPreparedProgram | NxPreparedModule,
  root: string,
  args: NxHostRecord = {},
  options: NxMeteredSessionOptions = {},
): NxCanonicalValue {
  return $session.render(program, root, args, options).value;
}

/** A session of the metered build: one of the `session` entry's, which also reports what its calls ran. */
export interface NxMeteredSession<R = Uint8Array> extends NxSession<R> {
  /** What the calls since the report was last taken ran by source site, and what each wrote. */
  takeMeterReport(): NxMeterReport;
}
