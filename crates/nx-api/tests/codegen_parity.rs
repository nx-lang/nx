//! Code generation and execution parity across services.
#[path = "codegen/bare_case_tests.rs"]
mod bare_case_tests;
#[path = "codegen/bundle_alias_tests.rs"]
mod bundle_alias_tests;
#[path = "codegen/color_transport_tests.rs"]
mod color_transport_tests;
#[path = "codegen/graphics_tests.rs"]
mod graphics_tests;
#[path = "codegen/implicit_case_tests.rs"]
mod implicit_case_tests;
#[path = "codegen/inferred_types_tests.rs"]
mod inferred_types_tests;
#[path = "codegen/ir_corpus_tests.rs"]
mod ir_corpus_tests;
#[path = "codegen/ir_image_tests.rs"]
mod ir_image_tests;
#[path = "codegen/ir_runtime_tests.rs"]
mod ir_runtime_tests;
#[cfg(feature = "metered")]
#[path = "codegen/ir_session_meter_tests.rs"]
mod ir_session_meter_tests;
#[path = "codegen/ir_session_tests.rs"]
mod ir_session_tests;
#[path = "codegen/ir_session_update_tests.rs"]
mod ir_session_update_tests;
#[path = "codegen/math_tests.rs"]
mod math_tests;
#[path = "codegen/positional_tests.rs"]
mod positional_tests;
#[path = "codegen/same_program.rs"]
mod same_program;
#[path = "codegen/spread_tests.rs"]
mod spread_tests;
mod support;
#[path = "codegen/tests.rs"]
mod tests;
#[path = "codegen/unit_literal_tests.rs"]
mod unit_literal_tests;
#[path = "codegen/value_tag_alias_tests.rs"]
mod value_tag_alias_tests;
