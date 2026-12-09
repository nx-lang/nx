//! The limits a session and `render_once` run under.

use crate::environment::Environment;
use crate::eval::{
    RuntimeOptions, NX_DEFAULT_MAX_CALL_DEPTH, NX_DEFAULT_MAX_COMPONENT_DEPTH,
    NX_DEFAULT_MAX_RANGE_LENGTH, NX_DEFAULT_MAX_STACK_BYTES,
};

/// The default of [`SessionOptions::max_fuel`]: ten million units.
pub const NX_DEFAULT_MAX_FUEL: u64 = 10_000_000;
/// The default of [`SessionOptions::max_instance_depth`].
pub const NX_DEFAULT_MAX_INSTANCE_DEPTH: u32 = 500;
/// The default of [`SessionOptions::max_live_nodes`]: one million nodes.
pub const NX_DEFAULT_MAX_LIVE_NODES: u64 = 1_000_000;
/// The default of [`SessionOptions::max_live_items`]: four million rows and leaf items.
pub const NX_DEFAULT_MAX_LIVE_ITEMS: u64 = 4_000_000;
/// The default of [`SessionOptions::max_batch_cells`]: 16,777,216 cells.
pub const NX_DEFAULT_MAX_BATCH_CELLS: u64 = 1 << 24;

/// The name of the instance-depth limit.
pub(crate) const MAX_INSTANCE_DEPTH: &str = "maxInstanceDepth";
/// The name of the live-node limit.
pub(crate) const MAX_LIVE_NODES: &str = "maxLiveNodes";
/// The name of the live-item limit.
pub(crate) const MAX_LIVE_ITEMS: &str = "maxLiveItems";
/// The name of the batch-size limit.
pub(crate) const MAX_BATCH_CELLS: &str = "maxBatchCells";

/// The guards of a session and of [`Program::render_once`](crate::Program::render_once). They are
/// always on, in every build.
///
/// <para>A session takes no operation budget: where the value-evaluation APIs count operations
/// by node, the engine counts fuel at coarse events (a template instantiated, a hole run, a
/// function called, a loop iteration, a key matched, a handler run, a derived result evaluated).
/// Fuel is a function of the images, the inputs and what the session holds, so two runtimes stop
/// at the same event. A guard that is exceeded fails the call with `nx-ir-resource-limit`, naming
/// the limit, as any other failure does.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOptions {
    /// The fuel of one call of `start`, `render_once`, `dispatch`, `flush` or `reset`: each event
    /// costs one unit, charged before the work it stands for. [`NX_DEFAULT_MAX_FUEL`] by default.
    /// Named `maxFuel`.
    pub max_fuel: u64,
    /// How deeply template instances may nest in the live tree. [`NX_DEFAULT_MAX_INSTANCE_DEPTH`]
    /// by default. Named `maxInstanceDepth`.
    pub max_instance_depth: u32,
    /// The most nodes that may be live in the stream. The count is checked each time it rises,
    /// by what is created at once (one node, or a template instance's nodes together), so a call
    /// fails while creating what takes it above the limit. [`NX_DEFAULT_MAX_LIVE_NODES`] by
    /// default. Named `maxLiveNodes`.
    pub max_live_nodes: u64,
    /// The most rows and leaf items the session may hold: one for each row of a for block and one
    /// for each item a leaf holds (a value hole's placed items among them), realized items'
    /// content included. It bounds what a loop that makes no node holds, and is checked as
    /// `max_live_nodes` is. [`NX_DEFAULT_MAX_LIVE_ITEMS`] by default. Named `maxLiveItems`.
    pub max_live_items: u64,
    /// The most cells one batch a session hands to a host may hold.
    /// [`Program::render_once`](crate::Program::render_once), which hands no batch to a host, is
    /// not bound by it. [`NX_DEFAULT_MAX_BATCH_CELLS`] by default. Named `maxBatchCells`.
    pub max_batch_cells: u64,
    /// How deeply function calls may nest in one computation's run, as
    /// [`RuntimeOptions::max_call_depth`] is. 100 by default.
    pub max_call_depth: u32,
    /// How deeply component instances may nest, counting an instance and every one above it. 100
    /// by default. Named `maxComponentDepth`.
    pub max_component_depth: u32,
    /// The most integers one range may hold when a loop iterates it, as
    /// [`RuntimeOptions::max_range_length`] is. One million by default.
    pub max_range_length: u64,
    /// How much native stack one call of the session may use, measured from where that call
    /// began, so that building instances inside instances is bounded by one budget.
    /// [`NX_DEFAULT_MAX_STACK_BYTES`] by default.
    pub max_stack_bytes: usize,
    /// The largest input one call may be given: root arguments, root environment values and
    /// dispatch values, measured as [`RuntimeOptions::max_input_size`] is. `None`, the default,
    /// is unlimited.
    pub max_input_size: Option<u64>,
    /// Whether the session keeps what [`Session::undo_flush`](crate::Session::undo_flush) needs
    /// to back out its last successful flush, reset or reload: the snapshot it held before that
    /// call and one more interval of its journal, and after a reload the whole session it
    /// replaced. That is memory in proportion to the session, so it is off by default, and
    /// without it `undo_flush` fails with `nx-session-undo`. Named `keepUndo`.
    pub keep_undo: bool,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            max_fuel: NX_DEFAULT_MAX_FUEL,
            max_instance_depth: NX_DEFAULT_MAX_INSTANCE_DEPTH,
            max_live_nodes: NX_DEFAULT_MAX_LIVE_NODES,
            max_live_items: NX_DEFAULT_MAX_LIVE_ITEMS,
            max_batch_cells: NX_DEFAULT_MAX_BATCH_CELLS,
            max_call_depth: NX_DEFAULT_MAX_CALL_DEPTH,
            max_component_depth: NX_DEFAULT_MAX_COMPONENT_DEPTH,
            max_range_length: NX_DEFAULT_MAX_RANGE_LENGTH,
            max_stack_bytes: NX_DEFAULT_MAX_STACK_BYTES,
            max_input_size: None,
            keep_undo: false,
        }
    }
}

impl SessionOptions {
    /// The evaluator's options for a call of the engine: the same depth, range, stack and input
    /// limits, no operation budget and no report.
    pub(crate) fn runtime(&self, environment: Environment) -> RuntimeOptions {
        RuntimeOptions {
            max_call_depth: self.max_call_depth,
            max_component_depth: self.max_component_depth,
            max_range_length: self.max_range_length,
            max_operations: None,
            max_input_size: self.max_input_size,
            max_stack_bytes: self.max_stack_bytes,
            usage: None,
            origins: None,
            environment,
        }
    }
}
