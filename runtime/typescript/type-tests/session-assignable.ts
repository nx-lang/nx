/**
 * A type test, compiled and never run (`tsconfig.types.json`): a session of this package is one of
 * `@nx-lang/sdk-wasm`'s, but for `reload`, which takes this runtime's prepared program where
 * sdk-wasm's takes its artifact, and `itemFailures`, whose failures carry this runtime's
 * diagnostics; the options of one start a session of the other unchanged; and a reload's options,
 * report and result pass between the two each way.
 */

import type { NxSession as SdkSession } from "../../../bindings/wasm/src/host.js";
import type {
  NxRealizeItemOptions as SdkRealizeItemOptions, NxReloadEntry as SdkReloadEntry, NxReloadOptions as SdkReloadOptions,
  NxReloadReport as SdkReloadReport, NxSessionDispatched as SdkDispatched, NxSessionLimits as SdkLimits,
  NxSessionOptions as SdkOptions, NxSessionReloaded as SdkReloaded,
} from "../../../bindings/wasm/src/types.js";
import type {
  NxRealizeItemOptions, NxReloadEntry, NxReloadOptions, NxReloadReport, NxSession, NxSessionDispatched, NxSessionLimits,
  NxSessionReloaded, NxSessionStart,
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

declare const sdkReloadOptions: SdkReloadOptions;
declare const reloadOptions: NxReloadOptions;
export const reloadOptionsIn: NxReloadOptions = sdkReloadOptions;
export const reloadOptionsOut: SdkReloadOptions = reloadOptions;

declare const sdkEntry: SdkReloadEntry;
declare const entry: NxReloadEntry;
export const entryIn: NxReloadEntry = sdkEntry;
export const entryOut: SdkReloadEntry = entry;

declare const sdkReport: SdkReloadReport;
declare const report: NxReloadReport;
export const reportIn: NxReloadReport = sdkReport;
export const reportOut: SdkReloadReport = report;

declare const sdkReloaded: SdkReloaded;
declare const reloaded: NxSessionReloaded;
export const reloadedIn: NxSessionReloaded = sdkReloaded;
export const reloadedOut: SdkReloaded = reloaded;
/** A byte-path reload gives a batch, as `sdk-wasm`'s does. */
export const reloadBatch: Uint8Array = session.reload(undefined as never).batch;
