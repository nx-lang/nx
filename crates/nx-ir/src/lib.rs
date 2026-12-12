//! The NX IR format: its constants and kind numbers, the artifact model, the image writer, the
//! validating in-place reader and the explainer.
//!
//! This crate depends on no other NX crate. The emitter in `nx-codegen` writes images through it
//! and the runtime in `nx-ir-runtime` reads them through it, so the two share one implementation of
//! the layout `docs/nx-ir-format.md` documents.

pub mod construct;
mod explain;
mod image;
mod model;
mod templates;

pub use explain::{
    explain_nx_ir, explain_nx_ir_image, explain_nx_ir_image_stats, explain_nx_ir_stats,
    ExplainError,
};
pub use image::{
    node_operands, section, write_nx_ir_image, Cells, NxIrImage, NxIrImageBuf, NxIrImageError,
    NxIrModuleRef, Table, FLAGGED, NONE, NX_IR_MAGIC,
};
pub use model::{
    kinds, IrItem, NxIrArtifact, NxIrDebug, NxIrDebugSpans, NxIrElementShape, NxIrHole,
    NxIrModuleEntry, NxIrStaticEntry, NxIrTemplate, NxIrTemplateNode, NxIrTemplates,
    NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1, NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
    NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4, NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1, NX_IR_REQUIRED_FEATURE_KEYS_V1,
    NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1, NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
    NX_IR_REQUIRED_FEATURE_RANGES_V1, NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
    NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1, NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1, NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
    NX_IR_RUNTIME_ABI, NX_IR_SCHEMA_VERSION,
};
pub use templates::{
    check_linked_templates, for_each_binding_bag, LinkedTemplateError, NxIrTemplateStats,
};

/// The README's example, compiled as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
