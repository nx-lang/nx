//! The NX IR runtime for Rust: prepares schema 5 images, links them by name, and evaluates them.
//!
//! <para>An image carries one module as flat tables over one string blob. [`PreparedModule::prepare`]
//! validates every section, offset and index of an image and indexes its declarations by name;
//! [`Program::link`] resolves the modules the entry names through a host resolver and checks
//! versions and referenced declarations eagerly; every evaluation API is then a method of the
//! linked [`Program`]. A prepared module is never copied by linking, so one prepared catalog
//! serves any number of programs, on any number of threads.</para>
//!
//! <para>This crate depends on the format crate `nx-ir` and the value crate `nx-value` and on no
//! part of the NX compiler. Values cross the API as [`nx_value::NxValue`]. Every API returns a
//! [`Result`] whose error is a list of diagnostics carrying the same `nx-ir-*` codes the
//! TypeScript runtime reports; nothing an image, a host value or an instance holds makes the
//! runtime panic.</para>

// The runtime is handed bytes and values it did not make. Everything that could panic on them is
// denied outside tests, so the absence of a panic is checked by the compiler and not only by the
// damage tests.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod component;
mod content;
mod environment;
mod error;
mod eval;
mod helpers;
mod input;
mod kept;
mod module;
mod normalize;
mod origins;
mod program;
mod reuse;
mod session;
mod stored;
mod text;
mod update;
mod usage;
mod value;

pub use component::{
    ComponentDispatchResult, ComponentInit, ComponentInitResult, ComponentInstance,
};
pub use environment::{Environment, EnvironmentEntry};
pub use error::{Diagnostic, Limit, NxIrRuntimeError, Result, SourceSpan};
pub use eval::{
    RuntimeOptions, NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_COMPONENT_DEPTH,
    NX_DEFAULT_MAX_RANGE_LENGTH, NX_DEFAULT_MAX_STACK_BYTES,
};
pub use helpers::{apply, diff, merge};
pub use input::{input_size, record_input_size};
pub use module::PreparedModule;
pub use nx_ir::{NX_IR_RUNTIME_ABI, NX_IR_SCHEMA_VERSION};
pub use origins::{OriginEntry, Origins};
pub use program::{LinkOptions, Program, NX_PRELUDE_MODULE_IDENTITY};
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub use session::engine::set_fold_bounds;
pub use session::{
    ActiveMeter, Census, DiscardedInput, Dispatched, Effect, FlushFailure, GuardMeter, ItemFailure,
    Meter, RealizeItem, ReloadEntry, ReloadOptions, ReloadReport, Reloaded, Rendered, Session,
    SessionOptions, Site, SiteKind, NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_FUEL,
    NX_DEFAULT_MAX_INSTANCE_DEPTH, NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES,
};
#[cfg(feature = "metered")]
pub use session::{Event, FlushCount, MeterReport, SiteCount, SiteMeter};
pub use text::float32_text;
pub use usage::Usage;
pub use value::{FunctionValue, ValueFields, ValueItems, ValueKind, ValueView};

/// The README's examples, compiled as doc tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_modules_programs_and_instances_are_shareable_across_threads() {
        fn shareable<T: Send + Sync>() {}
        shareable::<PreparedModule>();
        shareable::<Program>();
        shareable::<ComponentInstance>();
        shareable::<Session>();
        shareable::<Effect>();
        shareable::<NxIrRuntimeError>();
        shareable::<RuntimeOptions>();
        shareable::<Usage>();
        shareable::<Origins>();
    }
}
