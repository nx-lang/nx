/**
 * The NX IR runtime: prepares schema 5 images, links them by name, and evaluates them.
 *
 * An image carries one module as flat tables of 32-bit cells over one string blob, and the runtime
 * reads it in place. `prepareNxIrModule` validates every section, offset and index of the image and
 * indexes the module's declarations by name; `linkNxIrProgram` resolves the modules the entry names
 * through a host resolver and checks versions and referenced declarations eagerly; every
 * evaluation API then takes the linked program. A prepared module is never copied by linking, so
 * one prepared catalog serves any number of programs.
 */

export {
  NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_RANGE_LENGTH, type NxIrLimit, type NxOriginEntry, type NxOriginSite,
  type NxRuntimeOptions, type NxRuntimeOrigins, type NxRuntimeUsage,
} from "./limits.js";
export {
  NX_IR_NONE, NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1, NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
  NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
  NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1, NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
  NX_IR_REQUIRED_FEATURE_KEYS_V1, NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1, NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
  NX_IR_REQUIRED_FEATURE_RANGES_V1, NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1, NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
  NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1, NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1, NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1, NX_IR_RUNTIME_ABI,
  NX_IR_SCHEMA_VERSION, NxIrImage, NxIrRuntimeError, constantKinds, declarationKinds, float32Text, nodeKinds,
  occurrenceFlags, prepareNxIrModule, tryPrepareNxIrModule, type Interval, type NxDiagnosticSeverity,
  type NxIrDiagnostic, type NxIrModuleEntry, type NxIrReference, type NxIrSourceSpan, type NxIrTable,
  type NxPreparedModule, type NxResult, type PreparedDeclaration, type PreparedDeclarationKind,
  type PreparedDeclaredParam, type PreparedEmit, type PreparedField, type PreparedParam, type PreparedProvide,
  type PreparedType, type PreparedUnionCase, typeKinds,
} from "./image.js";
export {
  NX_PRELUDE_MODULE_IDENTITY, declarationAtOrigin, declarationKey, linkNxIrProgram, prepareNxIrProgram,
  tryLinkNxIrProgram, tryPrepareNxIrProgram, type LinkedModule, type NominalShape, type NominalShapeSkeleton,
  type NxLinkOptions, type NxPreparedProgram,
} from "./link.js";
export { colorToSrgb, measureInputSize, type NxCanonicalValue, type NxHostRecord, type NxHostValue } from "./host.js";
export {
  applyUpdate, callFunction, changedFields, diffRecords, evaluateFunction, mergeUpdates, type NxFunctionRecord,
  type NxRecordObject, type NxUpdateOf,
} from "./evaluate.js";
export { NxEnvironment, environment, type NxEnvironmentEntry } from "./environment.js";
export {
  applyComponentStatePatch, constructComponentDescriptor, dispatchComponentActions, evaluateComponent,
  initializeComponent, normalizeComponentState, type ActionHandlerValue, type ComponentDispatchResult,
  type ComponentEvaluateResult, type ComponentInitOptions, type ComponentInitResult, type NxComponentInstance,
} from "./lifecycle.js";
export { NX_PRELUDE_VERSION } from "./prelude-image.js";
/** @internal What the `session` entries of this package take from the root entry. Not part of the API. */
export * as $internals from "./internals.js";
