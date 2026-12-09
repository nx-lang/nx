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
export { NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_RANGE_LENGTH, } from "./limits.js";
export { NX_IR_NONE, NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1, NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1, NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4, NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1, NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1, NX_IR_REQUIRED_FEATURE_KEYS_V1, NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1, NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1, NX_IR_REQUIRED_FEATURE_RANGES_V1, NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1, NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1, NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1, NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1, NX_IR_RUNTIME_ABI, NX_IR_SCHEMA_VERSION, NxIrImage, NxIrRuntimeError, constantKinds, declarationKinds, float32Text, nodeKinds, occurrenceFlags, prepareNxIrModule, tryPrepareNxIrModule, typeKinds, } from "./image.js";
export { NX_PRELUDE_MODULE_IDENTITY, declarationAtOrigin, declarationKey, linkNxIrProgram, prepareNxIrProgram, tryLinkNxIrProgram, tryPrepareNxIrProgram, } from "./link.js";
export { colorToSrgb, measureInputSize } from "./host.js";
export { applyUpdate, callFunction, changedFields, diffRecords, evaluateFunction, mergeUpdates, } from "./evaluate.js";
export { NxEnvironment, environment } from "./environment.js";
export { applyComponentStatePatch, constructComponentDescriptor, dispatchComponentActions, evaluateComponent, initializeComponent, normalizeComponentState, } from "./lifecycle.js";
export { NX_PRELUDE_VERSION } from "./prelude-image.js";
