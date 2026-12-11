/**
 * A type test, compiled and never run (`tsconfig.types.json`): a session of this package is one of
 * `@nx-lang/sdk-wasm`'s, but for `reload`, which this runtime does not have yet, and
 * `itemFailures`, whose failures carry this runtime's diagnostics; and the options of one start a
 * session of the other unchanged.
 */

import type { NxSession as SdkSession } from "../../../bindings/wasm/src/host.js";
import type {
  NxRealizeItemOptions as SdkRealizeItemOptions, NxSessionDispatched as SdkDispatched, NxSessionLimits as SdkLimits,
  NxSessionOptions as SdkOptions,
} from "../../../bindings/wasm/src/types.js";
import type {
  NxRealizeItemOptions, NxSession, NxSessionDispatched, NxSessionLimits, NxSessionStart,
} from "../src/session/index.js";
import type { NxMeteredSession } from "../src/session/metered.js";

declare const session: NxSession<Uint8Array>;
declare const metered: NxMeteredSession;

/** A host written against `sdk-wasm`'s session takes this package's. */
export const asSdk: Omit<SdkSession, "reload" | "itemFailures"> = session;
export const meteredAsSdk: Omit<SdkSession, "reload" | "itemFailures"> = metered;
/** The default session writes batches. */
export const batch: Uint8Array = session.firstBatch;
export const flushed: Uint8Array | undefined = session.flush();

declare const sdkLimits: SdkLimits;
declare const limits: NxSessionLimits;
/** Limits objects pass unchanged, each way. */
export const limitsIn: NxSessionLimits = sdkLimits;
export const limitsOut: SdkLimits = limits;

declare const sdkOptions: SdkOptions;
declare const start: NxSessionStart;
export const optionsIn: NxSessionStart = sdkOptions;
export const optionsOut: SdkOptions = start;

declare const sdkRealize: SdkRealizeItemOptions;
export const realizeIn: NxRealizeItemOptions = sdkRealize;

declare const dispatched: NxSessionDispatched;
export const dispatchedOut: SdkDispatched = dispatched;
