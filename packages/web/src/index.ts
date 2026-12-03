export {
  DomApplier,
  type DispatchArg,
  type DomApplierOptions,
  type DomApplierStats,
  type ExternalContext,
  type ExternalFactory,
  type ExternalView,
  type Handler,
  type HostField
} from "./dom.js";

// What the applier's own surface hands a host, so a browser host can depend on this package alone.
export { StreamError, type DispatchValue } from "@nx-lang/change-stream";
