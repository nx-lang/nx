/**
 * `@nx-lang/web/session`: a TypeScript session of `@nx-lang/ir-runtime` rendered straight into the
 * DOM. This is the only entry of the package that imports `@nx-lang/ir-runtime`, a peer dependency
 * it requires.
 */
export { DomSink, type DomSinkDispatch, type DomSinkOptions, type DomSinkStats } from "./dom-sink.js";
export { mountSession, type MountOptions, type NxMount } from "./mount.js";
export type {
  DispatchArg,
  ExternalContext,
  ExternalFactory,
  ExternalView,
  Handler,
  HostField,
  ListenArgs
} from "../shared.js";
