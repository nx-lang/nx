//! The template engine: a root entrypoint rendered once, or kept as a session that writes
//! value-stream batches.

mod dispatch;
mod encode;
pub(crate) mod engine;
mod flush;
mod identity;
mod items;
mod lean;
mod live;
pub(crate) mod meter;
mod options;
mod place;
pub(crate) mod probe;
mod reload;
mod tables;

pub use lean::Census;
pub use meter::{ActiveMeter, GuardMeter, Meter, Site, SiteKind};
#[cfg(feature = "metered")]
pub use meter::{Event, FlushCount, MeterReport, SiteCount, SiteMeter};
pub use options::{
    SessionOptions, NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
    NX_DEFAULT_MAX_LIVE_ITEMS, NX_DEFAULT_MAX_LIVE_NODES,
};
pub use reload::{ReloadEntry, ReloadOptions, ReloadReport, Reloaded};

use crate::environment::Environment;
use crate::error::{fail, fail_limit, Limit, Result};
use crate::eval::Machine;
use crate::program::{Program, ProgramData};
use encode::{encode, SOp};
use engine::{Caches, Engine, Finished};
use live::Live;
use nx_value::NxValue;
use nx_value_stream::HostMirror;
use options::MAX_BATCH_CELLS;
use std::collections::BTreeMap;
use std::sync::Arc;
use tables::{Journaled, TablesGuard};

/// Refuses inputs larger than the options allow.
fn measure(
    arguments: &BTreeMap<String, NxValue>,
    environment: &Environment,
    options: &SessionOptions,
) -> Result<()> {
    if let Some(limit) = options.max_input_size {
        let mut measure = crate::input::Measure::new(Some(limit));
        measure.record(arguments);
        for (_, value) in environment.roots() {
            measure.value(value);
        }
        measure.finish()?;
    }
    Ok(())
}

/// Runs one call of the engine over a snapshot of a live tree, with the session's tables lent
/// through `guard`, and returns what the call gave with what it left. What the call wrote to
/// the tables stays only when the caller commits the guard.
///
/// <para>The native stack the call may use is measured from here, the start of the host's
/// call.</para>
fn call<T>(
    program: &ProgramData,
    (environment, live): (Environment, Live),
    options: &SessionOptions,
    caches: Caches,
    guard: &TablesGuard<'_>,
    keeping: bool,
    work: impl for<'e, 'p> FnOnce(&'e Engine<'p>, &'e Machine<'p>) -> Result<T>,
) -> Result<(T, Finished)> {
    let runtime = options.runtime(environment);
    let store = Arc::clone(&live.kept);
    let kept = crate::kept::Session::new(&store);
    let engine = Engine::new(program, options, caches, live, guard.lend())?;
    let value = {
        let machine = if keeping {
            Machine::for_engine_keeping(program, &runtime, &engine, &kept)
        } else {
            Machine::for_engine(program, &runtime, &engine)
        };
        match machine
            .begin_environment()
            .and_then(|()| work(&engine, &machine))
        {
            Ok(value) => value,
            Err(error) => {
                // What the failed run charged, for the metered build's `take_failed_call`.
                #[cfg(feature = "metered")]
                FAILED_CALL.with(|failed| {
                    *failed.borrow_mut() =
                        Some((engine.metering().spent(), engine.metering().take_counts()));
                });
                return Err(error);
            }
        }
    };
    let mut finished = engine.finish();
    if keeping {
        // What the call kept, and the records it wrote, in the reverse indexes.
        let store = finished.live.kept_mut();
        store.commit(kept.into_changes());
        for (at, old, new) in finished.links.drain(..) {
            let user = crate::kept::User::Computation(at.slot, at.index);
            store.unlink(&user, &old);
            store.link(&user, &new);
        }
        store.sweep();
    }
    Ok((value, finished))
}

/// The fuel and the counts by site a failed run charged.
#[cfg(feature = "metered")]
type FailedCall = (u64, Vec<(Site, Event, u64)>);

#[cfg(feature = "metered")]
thread_local! {
    /// The fuel and the counts of the last run on this thread that failed, which
    /// [`Session::take_failed_call`] takes: a session is driven from one thread at a time.
    static FAILED_CALL: std::cell::RefCell<Option<FailedCall>> =
        const { std::cell::RefCell::new(None) };
}

/// Encodes the ops of a call as one batch, within `max_cells` when it is given (the batch size
/// the options allow, for a batch a host receives), and gives back the id runs and the handles
/// the call let go of. Returns no batch when there is nothing to say. The encoder writes the
/// tables through the call's guard, so a batch that is refused leaves them as the call found
/// them.
fn batch(
    finished: &mut Finished,
    guard: &TablesGuard<'_>,
    ops: &[SOp],
    reset: bool,
    epoch: u32,
    max_cells: Option<u64>,
) -> Result<Option<Vec<u8>>> {
    let live = &mut finished.live;
    let sequence = live.sequence;
    let bytes = {
        let mut tables = guard.tables();
        let encoded = encode(
            &finished.caches.schema,
            &mut tables,
            ops,
            reset,
            epoch,
            sequence,
        );
        // No op of a later batch names a handle this flush released.
        tables.free_released();
        match encoded {
            Ok(bytes) => bytes,
            Err(message) => return fail("nx-ir-templates", message),
        }
    };
    if !finished.released.is_empty() {
        let runs = live.runs_mut();
        for (base, length) in finished.released.drain(..) {
            runs.release(base, length);
        }
    }
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    let cells = (bytes.len() / 4) as u64;
    if let Some(max_cells) = max_cells.filter(|max_cells| cells > *max_cells) {
        return fail_limit(
            Limit {
                name: MAX_BATCH_CELLS,
                value: Some(max_cells),
            },
            format!("The batch holds {cells} cells, more than the {max_cells} {MAX_BATCH_CELLS} allows."),
        );
    }
    live.sequence = live.sequence.saturating_add(1);
    Ok(Some(bytes))
}

/// The realized items a call's flush emptied.
fn failures(finished: &mut Finished) -> Vec<ItemFailure> {
    finished
        .item_failures
        .drain(..)
        .map(|(item, error)| ItemFailure { item, error })
        .collect()
}

/// What a call counted and wrote, for the report of the `metered` build.
#[cfg(feature = "metered")]
fn counted(
    finished: &Finished,
    ops: usize,
    bytes: Option<&[u8]>,
    started: std::time::Instant,
) -> meter::Counted {
    let mut counted = meter::Counted::default();
    counted.add(&finished.counts);
    counted.wrote(
        bytes.map(|bytes| (ops as u64, (bytes.len() / 4) as u64)),
        started.elapsed(),
    );
    counted
}

/// What [`Program::render_once_reported`] returns: the rendered value and what rendering it
/// cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub value: NxValue,
    /// The fuel the call spent.
    pub fuel: u64,
    /// What the call counted by site, and what it wrote.
    #[cfg(feature = "metered")]
    pub report: MeterReport,
}

/// An action a dispatch left for the host: no handler of the tree took it.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    /// The component whose instance produced the action, or `None` for the root entrypoint.
    pub component: Option<String>,
    pub action: NxValue,
}

/// What [`Session::dispatch`] returns.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dispatched {
    /// The effects, in the order they were produced.
    pub effects: Vec<Effect>,
    /// The tokens the session does not hold, which ran nothing.
    pub stale: Vec<u32>,
}

/// An input a failed flush discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardedInput {
    /// A dispatch batch, by its sequence number.
    Dispatch(u32),
    Arguments,
    Environment,
    /// A realized item the host realized, by its id.
    Item(u32),
    /// A realized item the host released, by its id.
    ItemReleased(u32),
}

/// What a host names to realize an item: the element by its stream node id, its template and
/// items fields by name, the item's position in the items field, and the parameters of the
/// template's function type that take the item and, optionally, its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RealizeItem<'a> {
    pub node: u32,
    pub template: &'a str,
    pub items: &'a str,
    pub index: u32,
    pub item: &'a str,
    pub index_param: Option<&'a str>,
}

/// A realized item whose content failed in a flush: the flush emptied it and went on.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemFailure {
    pub item: u32,
    pub error: crate::NxIrRuntimeError,
}

/// A flush or a reset that failed: the runtime's diagnostics, and the inputs since the last
/// successful flush, in order, which the session discarded.
#[derive(Debug, Clone, PartialEq)]
pub struct FlushFailure {
    pub error: crate::NxIrRuntimeError,
    pub discarded: Vec<DiscardedInput>,
}

impl std::fmt::Display for FlushFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(formatter)
    }
}

impl std::error::Error for FlushFailure {}

/// What a session holds that a failed flush restores by putting back the copy it kept. The id
/// tables and the marks are not here: the session writes them in place and a failed flush
/// undoes them from their journal.
#[derive(Debug, Clone)]
struct Held {
    arguments: BTreeMap<String, NxValue>,
    environment: Environment,
    live: Live,
}

/// What a reload swaps: everything a session holds that the program gives or that was built
/// under it. A reload builds one aside and puts it in whole, and with `keep_undo` keeps the one
/// it replaced, so that an undone reload puts it back as it was.
#[derive(Debug, Clone)]
struct Swapped {
    program: Program,
    caches: Caches,
    now: Held,
    flushed: Held,
    tables: Journaled,
    inputs: Vec<DiscardedInput>,
    item_failures: Vec<ItemFailure>,
    epoch: u32,
    inbound: u32,
    report: Option<ReloadReport>,
}

/// What [`Session::undo_flush`] puts back, kept by the last successful flush, reset or reload
/// of a session started with `keep_undo`.
// One slot for each session, filled in place by each flush: the larger variant is not boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
enum Undo {
    /// A flush or a reset: what the session held after the successful flush before it, moved
    /// here where it would have been dropped. The journal's first segment takes the tables
    /// back to it.
    Flush {
        /// Whether the call was a reset, which changed the epoch and the dispatch sequence.
        reset: bool,
        held: Held,
        /// The inputs the call flushed.
        inputs: Vec<DiscardedInput>,
        /// The item failures of the flush before the call.
        item_failures: Vec<ItemFailure>,
        epoch: u32,
        inbound: u32,
    },
    /// A reload: the whole session it replaced.
    Reload(Box<Swapped>),
}

/// A root entrypoint rendered and kept: the producer of one value stream.
///
/// <para>[`start`](Self::start) renders the root and returns the first batch, which a host
/// applies to its mirror of the output. The session holds the live tree the batch describes:
/// its template instances, component instances and their state, what each computation read, and
/// the ids of what it has sent.</para>
///
/// <para>A session changes only through inputs: [`set_arguments`](Self::set_arguments),
/// [`set_environment`](Self::set_environment) and [`dispatch`](Self::dispatch) change source
/// cells and write nothing. [`flush`](Self::flush) runs the computations whose inputs changed
/// and returns one batch, or none when there is nothing to say.</para>
///
/// <para>[`reload`](Self::reload) swaps a new program into the session and keeps each
/// component's state where its state declaration is unchanged. A session started with
/// [`SessionOptions::keep_undo`] can back out its last successful flush, reset or reload with
/// [`undo_flush`](Self::undo_flush): it keeps, until the next one, the snapshot it held before
/// that call and the journal of the call's interval, and after a reload the whole session the
/// reload replaced. Without the option it keeps neither.</para>
///
/// <para>A clone is another session that holds what this one holds and shares nothing a later
/// input changes: the tests tap a handler in a clone to see what it does. It copies the id
/// tables, the marks and their journal whole, both segments, which no call does, so that it can
/// undo its own next failed flush, and it copies what `undo_flush` would put back, the tables
/// of a replaced session included.</para>
///
/// <para>A clone goes on from the same epoch, batch sequence, dispatch sequence and handler
/// tokens as the session it was made from, so the batches of the two are numbered alike and
/// are not one stream. A mirror applies the batches of one of them only: the batches of the
/// other go to a mirror of their own, which starts from a batch [`reset`](Self::reset)
/// returns.</para>
#[derive(Debug, Clone)]
pub struct Session {
    program: Program,
    root: String,
    options: SessionOptions,
    /// What the session holds now, with every input since the last flush.
    now: Held,
    /// What it held after its last successful flush: the host's tree.
    flushed: Held,
    /// The stream tables and the handler table, as `now` has them, with the journal of the
    /// writes since the last successful flush: what takes them back to `flushed`. With
    /// `keep_undo` the journal also holds the writes of the flush interval before, which take
    /// them back to what `undo` holds.
    tables: Journaled,
    /// The inputs since the last successful flush.
    inputs: Vec<DiscardedInput>,
    /// The realized items that failed in the last successful flush, in visit order.
    item_failures: Vec<ItemFailure>,
    epoch: u32,
    /// The sequence number the next dispatch batch must carry.
    inbound: u32,
    caches: Caches,
    fuel: u64,
    /// What `undo_flush` puts back: `None` without `keep_undo`, before the first successful
    /// flush, reset or reload, and after an undo.
    undo: Option<Undo>,
    /// The report of the last successful reload, if the session was reloaded.
    report: Option<ReloadReport>,
    #[cfg(feature = "metered")]
    counted: meter::Counted,
    /// The counts taken under a program the session has since swapped out, named from that
    /// program, for the next report.
    #[cfg(feature = "metered")]
    named: MeterReport,
}

/// The fields of a session one call of the engine works with, beside the tables its guard lends.
struct Parts<'s> {
    program: &'s Program,
    options: &'s SessionOptions,
    caches: &'s Caches,
    fuel: &'s mut u64,
}

impl Parts<'_> {
    /// Runs one call of the engine over `held`, a copy of the session's environment and live
    /// tree as they stand or ones the session has not taken yet, with the session's tables lent
    /// through `guard`. It changes nothing of the session but the fuel it reports and, in
    /// place, the tables: the caller takes the tree the call finished with and commits the
    /// guard once the whole call has succeeded, so a call that fails, or panics, leaves the
    /// session as it was.
    fn run<T>(
        self,
        held: (Environment, Live),
        guard: &TablesGuard<'_>,
        keeping: bool,
        work: impl for<'e, 'p> FnOnce(&'e Engine<'p>, &'e Machine<'p>) -> Result<T>,
    ) -> Result<(T, Finished)> {
        probe::cache_copy(self.caches.entries());
        let result = call(
            &self.program.data,
            held,
            self.options,
            self.caches.clone(),
            guard,
            keeping,
            work,
        );
        if let Ok((_, finished)) = &result {
            *self.fuel = finished.fuel;
        }
        result
    }
}

impl Session {
    /// Renders the root entrypoint `root` of the program's entry module, a function or a
    /// component, with `arguments` by name, and returns the session and its first batch.
    ///
    /// <para>Every authored component is rendered in place, so the batch describes the root's
    /// value with each component replaced by its output. A program with an image that has no
    /// templates section is refused with `nx-ir-templates`.</para>
    pub fn start(
        program: &Program,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        environment: Environment,
        options: &SessionOptions,
    ) -> Result<(Session, Vec<u8>)> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        measure(arguments, &environment, options)?;
        let caches = Engine::caches(&program.data)?;
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let ((), mut finished) = call(
            &program.data,
            (environment.clone(), Live::default()),
            options,
            caches,
            &guard,
            true,
            |engine, machine| engine.root(machine, root, arguments),
        )?;
        let ops = std::mem::take(&mut finished.ops);
        let bytes = batch(
            &mut finished,
            &guard,
            &ops,
            false,
            0,
            Some(options.max_batch_cells),
        )?
        .unwrap_or_default();
        guard.commit();
        // A first build has nothing before it to undo to: its journal is dropped, not kept.
        tables.clear();
        debug_assert!(tables.marks().is_empty(), "a build left a mark");
        #[cfg(feature = "metered")]
        let counted = counted(&finished, ops.len(), Some(&bytes), started);
        let now = Held {
            arguments: arguments.clone(),
            environment,
            live: finished.live,
        };
        Ok((
            Session {
                program: program.clone(),
                root: root.to_string(),
                options: options.clone(),
                flushed: now.clone(),
                now,
                tables,
                inputs: Vec::new(),
                item_failures: Vec::new(),
                epoch: 0,
                inbound: 0,
                caches: finished.caches,
                fuel: finished.fuel,
                undo: None,
                report: None,
                #[cfg(feature = "metered")]
                counted,
                #[cfg(feature = "metered")]
                named: MeterReport::default(),
            },
            bytes,
        ))
    }

    /// Opens a call: the fields of the session the call works with, a copy of the environment
    /// and the live tree as they stand for it to work on, and the guard that lends it the
    /// tables. The three hold apart fields of the session, so the guard stands until the caller
    /// commits or drops it.
    fn open(&mut self) -> (Parts<'_>, (Environment, Live), TablesGuard<'_>) {
        probe::panic_point();
        (
            Parts {
                program: &self.program,
                options: &self.options,
                caches: &self.caches,
                fuel: &mut self.fuel,
            },
            (self.now.environment.clone(), self.now.live.clone()),
            self.tables.guard(),
        )
    }

    /// Takes what a successful call left besides the live tree: the caches it filled, which
    /// hold only what the program gives and so are kept whatever the call changed, and, in the
    /// `metered` build, its counts.
    /// Returns the live tree the call finished with.
    fn took(&mut self, finished: Finished) -> Live {
        self.caches = finished.caches;
        #[cfg(feature = "metered")]
        self.counted.add(&finished.counts);
        finished.live
    }

    /// Gives the root new arguments, by name, checked as [`start`](Self::start) checks them.
    /// An argument set to the value it holds changes nothing. Nothing is written until the next
    /// [`flush`](Self::flush).
    pub fn set_arguments(&mut self, arguments: &BTreeMap<String, NxValue>) -> Result<()> {
        measure(arguments, &self.now.environment, &self.options)?;
        let root = self.root.clone();
        let (parts, held, guard) = self.open();
        let (changed, finished) = parts.run(held, &guard, false, |engine, machine| {
            engine.set_arguments(machine, &root, arguments)
        })?;
        // The tables keep what the call wrote only when the session takes its tree.
        guard.keep(changed);
        let live = self.took(finished);
        self.now.arguments = arguments.clone();
        if changed {
            self.now.live = live;
            self.inputs.push(DiscardedInput::Arguments);
        }
        Ok(())
    }

    /// Gives the session new root environment values, checked as [`start`](Self::start) checks
    /// them. A value set to the one it holds, and a value cleared that was not set, change
    /// nothing. Nothing is written until the next [`flush`](Self::flush).
    pub fn set_environment(&mut self, environment: Environment) -> Result<()> {
        measure(&self.now.arguments, &environment, &self.options)?;
        if self.now.environment.same_written(&environment) {
            return Ok(());
        }
        let runtime = self.options.runtime(environment.clone());
        let new = self.program.root_values(&environment, &runtime)?;
        let old = self.program.root_values(
            &self.now.environment,
            &self.options.runtime(self.now.environment.clone()),
        )?;
        let mut keys = std::collections::BTreeSet::new();
        let same = |left: &crate::value::Value, right: &crate::value::Value| {
            crate::kept::same_written(
                left,
                right,
                false,
                &crate::eval::Meter::uncharged(&self.program.data),
                &crate::eval::Stack::begin(self.options.max_stack_bytes),
            )
        };
        for (name, value) in &new {
            let unchanged = match old.iter().find(|(held, _)| held == name) {
                Some((_, held)) => same(held, value)?,
                None => false,
            };
            if !unchanged {
                keys.extend(self.program.environment_key(name));
            }
        }
        for (name, _) in &old {
            if !new.iter().any(|(set, _)| set == name) {
                keys.extend(self.program.environment_key(name));
            }
        }
        // The host's own overrides are under every place, so a change of them reaches every
        // reader of the environment; a change of root values reaches the readers of those.
        let entries = !self.now.environment.same_entries(&environment);
        // The root's arguments are bound again: a default the host left to the program may
        // read the environment, and no computation of the live tree stands for it.
        let root = self.root.clone();
        let arguments = self.now.arguments.clone();
        // The change is made to a copy of the live tree, which the session takes only when the
        // whole call has succeeded.
        let (parts, (_, mut live), guard) = self.open();
        live.kept_mut().change_roots(&keys, entries);
        // The marks are written through the call's guard, so a call that fails takes them back.
        guard.tables().mark_watchers(
            &live,
            live::At::own(live::ROOT),
            true,
            (!entries).then_some(&keys),
            false,
        );
        // The marked copy goes into the call, and the session takes the tree the call finished
        // with: the marks, and the root's cells where binding changed one.
        let (_, finished) = parts.run(
            (environment.clone(), live),
            &guard,
            false,
            |engine, machine| engine.set_arguments(machine, &root, &arguments),
        )?;
        guard.commit();
        self.now.live = self.took(finished);
        self.now.environment = environment;
        self.inputs.push(DiscardedInput::Environment);
        Ok(())
    }

    /// Realizes one item of an element's list, as a virtualizing list view asks for a visible
    /// row: calls the function the element's template field holds with the item at `index` of
    /// its items field, and returns the realized item's id. The content is built at once and
    /// written by the next [`flush`](Self::flush), which keeps it up to date from then on.
    ///
    /// <para>An item with the key of one already realized for the element is that item when
    /// its index is the same, and is refused with `nx-ir-duplicate-key` otherwise. What the
    /// host named wrongly is refused with `nx-session-item`. A call that fails changes
    /// nothing.</para>
    pub fn realize_item(&mut self, request: RealizeItem<'_>) -> Result<u32> {
        let asked = items::ItemRequest {
            node: request.node,
            template: request.template,
            items: request.items,
            index: request.index,
            item: request.item,
            index_param: request.index_param,
        };
        let (parts, held, guard) = self.open();
        let ((item, new), finished) = parts.run(held, &guard, true, |engine, machine| {
            engine.realize_item(machine, &asked)
        })?;
        // An item the session holds already is not built again: what the call wrote is undone
        // with the tree it is discarded with.
        guard.keep(new);
        let live = self.took(finished);
        if new {
            self.now.live = live;
            self.inputs.push(DiscardedInput::Item(item));
        }
        Ok(item)
    }

    /// Releases a realized item: the next [`flush`](Self::flush) detaches and frees its content
    /// and discards its state. Releasing an item the session does not hold changes nothing.
    pub fn release_item(&mut self, item: u32) -> Result<()> {
        let (parts, now, guard) = self.open();
        let (held, finished) =
            parts.run(
                now,
                &guard,
                false,
                |engine, _| Ok(engine.release_item(item)),
            )?;
        guard.keep(held);
        let live = self.took(finished);
        if held {
            self.now.live = live;
            self.inputs.push(DiscardedInput::ItemReleased(item));
        }
        Ok(())
    }

    /// The realized items whose content failed in the last successful flush, in the order the
    /// flush visited them. Each was emptied and stays realized; a later flush builds it again
    /// when what it read changes.
    pub fn item_failures(&self) -> &[ItemFailure] {
        &self.item_failures
    }

    /// The ids of the realized items the session holds, in ascending order.
    pub fn realized_items(&self) -> Vec<u32> {
        self.now.live.item_slots().map(|(item, _)| item).collect()
    }

    /// Takes a dispatch batch from the host, whole or not at all, and runs its dispatches in
    /// order: each held token's handler against its owner, with what it returns routed as it
    /// comes. Returns the effects and the tokens the session does not hold. Nothing is written
    /// until the next [`flush`](Self::flush).
    ///
    /// <para>A batch that is malformed, from a later epoch or out of sequence is refused and
    /// not taken. A batch whose handler fails is taken, so the host's next batch follows it,
    /// and leaves every state as it was.</para>
    pub fn dispatch(&mut self, bytes: &[u8]) -> Result<Dispatched> {
        let stream = |error: nx_value_stream::wire::StreamError| {
            crate::NxIrRuntimeError::new("nx-ir-dispatch", error.0)
        };
        let batch = nx_value_stream::wire::decode_dispatch(bytes).map_err(stream)?;
        let mut outcome = Dispatched::default();
        if batch.header.epoch < self.epoch {
            outcome
                .stale
                .extend(batch.dispatches.iter().map(|dispatch| dispatch.token));
            return Ok(outcome);
        }
        if batch.header.epoch > self.epoch {
            return fail(
                "nx-ir-dispatch",
                format!(
                    "A dispatch from epoch {}, after the session's epoch {}.",
                    batch.header.epoch, self.epoch
                ),
            );
        }
        if batch.header.sequence != self.inbound {
            return fail(
                "nx-ir-dispatch",
                format!(
                    "Expected dispatch sequence {}, received {}.",
                    self.inbound, batch.header.sequence
                ),
            );
        }
        // Every held dispatch's value is converted and checked before the batch is taken. A
        // dispatch holds and releases no handler, so the handler found here is the one the
        // call runs.
        let types = self.tables.stream().type_keys();
        let mut events: Vec<(Arc<crate::value::Handler>, NxValue)> = Vec::new();
        for (index, dispatch) in batch.dispatches.iter().enumerate() {
            let Some(handler) = self.tables.handlers().handler(dispatch.token) else {
                outcome.stale.push(dispatch.token);
                continue;
            };
            let value = encode::dispatch_value(
                &self.caches.schema,
                types,
                &dispatch.value,
                &batch.strings.strings,
            )
            .map_err(|message| {
                crate::NxIrRuntimeError::new(
                    "nx-ir-dispatch",
                    format!("Dispatch {index}: {message}."),
                )
            })?;
            let sent = match &value {
                NxValue::Record { type_name, .. } => type_name.as_deref(),
                _ => None,
            };
            if sent != Some(&*handler.action_name) {
                return fail(
                    "nx-ir-dispatch",
                    format!(
                        "Dispatch {index}: token {} takes a {} record.",
                        dispatch.token, handler.action_name
                    ),
                );
            }
            events.push((Arc::clone(handler), value));
        }
        if let Some(limit) = self.options.max_input_size {
            let mut measure = crate::input::Measure::new(Some(limit));
            for (_, value) in &events {
                measure.value(value);
            }
            measure.finish()?;
        }
        let sequence = self.inbound;
        let (parts, held, guard) = self.open();
        let ran = parts.run(held, &guard, false, |engine, machine| {
            let mut produced = Vec::new();
            for (handler, value) in &events {
                let action = crate::value::from_host(value, &machine.stack)?;
                let Some(action) = action.as_record() else {
                    return fail("nx-ir-dispatch", "A dispatch value is no record.");
                };
                engine.run_handler(machine, handler, action, 0, &mut produced)?;
            }
            let meter = crate::eval::Meter::uncharged(engine.program);
            produced
                .iter()
                .map(|(component, action)| {
                    Ok(Effect {
                        component: component.as_ref().map(|name| name.to_string()),
                        action: crate::value::to_host(action, None, &meter, &machine.stack)?,
                    })
                })
                .collect::<Result<Vec<Effect>>>()
        });
        // A dispatch whose handler failed drops what the call wrote with its tree.
        guard.keep(ran.is_ok());
        // The batch is taken whether or not its handlers succeeded.
        self.inbound = self.inbound.saturating_add(1);
        let (effects, finished) = ran?;
        self.now.live = self.took(finished);
        self.inputs.push(DiscardedInput::Dispatch(sequence));
        outcome.effects = effects;
        Ok(outcome)
    }

    /// Builds the output again from the session's source cells alone: the root arguments, the
    /// root environment values and the state of each component instance, with every cache
    /// dropped. Returns the first batch of that build, whose value is the value a host's
    /// mirror reads after a flush. The tests check a session with it; the session is not
    /// changed. It is no part of the session's interface: it is public only so the test crates
    /// reach it.
    #[doc(hidden)]
    pub fn rebuild(&self) -> Result<Vec<u8>> {
        Ok(self.rebuilt()?.1)
    }

    /// The rebuild model as a session of its own: one started from this session's root
    /// arguments, root environment values and component state, by identity path, and its first
    /// batch. Every handler of it is made by that build, so a handler of this session that a
    /// flush kept with something stale does other than the handler at the same place there.
    /// The tests tap both and compare; the session is not changed. It is no part of the
    /// session's interface: it is public only so the test crates reach it.
    #[doc(hidden)]
    pub fn rebuilt(&self) -> Result<(Session, Vec<u8>)> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        let seed = self.now.live.states();
        let items = self.now.live.item_seeds();
        let (root, arguments) = (self.root.clone(), self.now.arguments.clone());
        // The model is a session of its own: its tables and its journal start empty.
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let ((), mut finished) = call(
            &self.program.data,
            (self.now.environment.clone(), Live::default()),
            &self.options,
            Engine::caches(&self.program.data)?,
            &guard,
            true,
            |engine, machine| {
                engine.seed.replace(Some(seed));
                engine.fresh.set(true);
                engine.root(machine, &root, &arguments)?;
                engine.realize_seeds(machine, &items)
            },
        )?;
        let ops = std::mem::take(&mut finished.ops);
        let bytes = batch(
            &mut finished,
            &guard,
            &ops,
            false,
            0,
            Some(self.options.max_batch_cells),
        )?
        .unwrap_or_default();
        guard.commit();
        tables.clear();
        debug_assert!(tables.marks().is_empty(), "a build left a mark");
        #[cfg(feature = "metered")]
        let counted = counted(&finished, ops.len(), Some(&bytes), started);
        let item_failures = failures(&mut finished);
        let now = Held {
            arguments: self.now.arguments.clone(),
            environment: self.now.environment.clone(),
            live: finished.live,
        };
        Ok((
            Session {
                program: self.program.clone(),
                root: self.root.clone(),
                options: self.options.clone(),
                flushed: now.clone(),
                now,
                tables,
                inputs: Vec::new(),
                item_failures,
                epoch: 0,
                inbound: 0,
                caches: finished.caches,
                fuel: finished.fuel,
                undo: None,
                report: None,
                #[cfg(feature = "metered")]
                counted,
                #[cfg(feature = "metered")]
                named: MeterReport::default(),
            },
            bytes,
        ))
    }

    /// The state of every component instance, for the tests to compare two sessions by: each
    /// instance by its identity path written out, with its state values as a host would see
    /// them written. It is no part of the session's interface: it is public only so the test
    /// crates reach it.
    #[doc(hidden)]
    pub fn states(&self) -> BTreeMap<String, Vec<String>> {
        self.now.live.states_written()
    }

    /// How many inputs the session took since its last successful flush: while there are any,
    /// a host's mirror does not show what the session holds. For the tests; it is no part of
    /// the session's interface.
    #[doc(hidden)]
    pub fn pending_inputs(&self) -> usize {
        self.inputs.len()
    }

    /// Whether the session's stream tables, handler table and marks are those of `other`, as
    /// the tests compare a session with a clone taken earlier. It is no part of the session's
    /// interface.
    #[doc(hidden)]
    pub fn holds_the_tables_of(&self, other: &Session) -> bool {
        self.tables == other.tables
    }

    /// The component instances a reload would match, outside realized items and in tree order,
    /// for the tests: each one's reload path written out, its state values as a host would see
    /// them written, and whether its state holds a function, a handler, markup or a component
    /// descriptor, so that a reload with the same program starts it over. It is no part of the
    /// session's interface.
    #[doc(hidden)]
    pub fn reload_instances(&self) -> Vec<(String, Vec<String>, bool)> {
        reload::instances(&self.program.data, &self.now.live)
    }

    /// Restores the session to what it held after its last successful flush, and reports the
    /// inputs since as discarded. The failed call's guard has undone the call's own writes to
    /// the tables; the journal undoes the writes of the calls before it, back to that flush.
    fn fail_flush(&mut self, error: crate::NxIrRuntimeError) -> FlushFailure {
        self.now = self.flushed.clone();
        self.tables.undo_all();
        FlushFailure {
            error,
            discarded: std::mem::take(&mut self.inputs),
        }
    }

    /// Ends a successful flush or reset: the tables are the host's from here, `now` is what
    /// the session flushed, and no input is pending. With `keep_undo`, what the session held
    /// after the flush before goes into the undo slot, moved and not copied, with the inputs
    /// the call flushed and `item_failures`, the failures that flush left; the journal keeps
    /// the call's interval. Without, they are dropped. Called before a reset changes the epoch
    /// and the dispatch sequence, so the slot holds the ones before it.
    fn settle(&mut self, reset: bool, item_failures: Vec<ItemFailure>) {
        let keep = self.options.keep_undo;
        self.tables.settle(keep);
        debug_assert!(self.tables.marks().is_empty(), "a flush left a mark");
        let held = std::mem::replace(&mut self.flushed, self.now.clone());
        let inputs = std::mem::take(&mut self.inputs);
        self.undo = keep.then_some(Undo::Flush {
            reset,
            held,
            inputs,
            item_failures,
            epoch: self.epoch,
            inbound: self.inbound,
        });
    }

    /// Runs the computations whose inputs changed since the last flush, each once and in tree
    /// order, and returns one batch that brings the host's tree up to date, or `None` when
    /// there is nothing to say: no op, type, template, string or free.
    ///
    /// <para>A flush that fails writes nothing and restores the session to what it held after
    /// its last successful flush, so every input since is discarded and the host's tree is
    /// still the session's output. The failure lists the discarded inputs.</para>
    pub fn flush(&mut self) -> std::result::Result<Option<Vec<u8>>, FlushFailure> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        // With no input since the last flush nothing can have changed, so there is nothing to
        // run and no copy of the tree to make.
        if self.inputs.is_empty() {
            self.fuel = 0;
            self.item_failures.clear();
            #[cfg(feature = "metered")]
            self.counted.wrote(None, started.elapsed());
            return Ok(None);
        }
        let epoch = self.epoch;
        let options = self.options.clone();
        let (parts, held, guard) = self.open();
        let result = parts
            .run(held, &guard, true, |engine, machine| engine.update(machine))
            .and_then(|((), mut finished)| {
                let ops = std::mem::take(&mut finished.ops);
                let bytes = batch(
                    &mut finished,
                    &guard,
                    &ops,
                    false,
                    epoch,
                    Some(options.max_batch_cells),
                )?;
                Ok((bytes, ops.len(), finished))
            });
        // The call keeps its writes once its batch is written; a failed one undoes them here.
        guard.keep(result.is_ok());
        match result {
            Ok((bytes, _ops, mut finished)) => {
                let item_failures =
                    std::mem::replace(&mut self.item_failures, failures(&mut finished));
                // The counts are taken only now: a flush whose batch was refused reports none.
                let live = self.took(finished);
                #[cfg(feature = "metered")]
                self.counted.wrote(
                    bytes
                        .as_ref()
                        .map(|bytes| (_ops as u64, (bytes.len() / 4) as u64)),
                    started.elapsed(),
                );
                self.now.live = live;
                self.settle(false, item_failures);
                Ok(bytes)
            }
            Err(error) => Err(self.fail_flush(error)),
        }
    }

    /// Brings the live tree up to date as [`flush`](Self::flush) does, writing no batch for it,
    /// and returns a reset batch that builds the tree's output from nothing: new node, type,
    /// template, string and token ids from `0`, sequence `0` and the next epoch. Component
    /// instances and their state are kept. A reset that fails leaves the session as a failed
    /// flush does.
    pub fn reset(&mut self) -> std::result::Result<Vec<u8>, FlushFailure> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        let epoch = self.epoch.saturating_add(1);
        let options = self.options.clone();
        let (parts, held, guard) = self.open();
        let result = parts
            .run(held, &guard, true, |engine, machine| {
                engine.update(machine)?;
                engine.reset()
            })
            .and_then(|((), mut finished)| {
                let ops = std::mem::take(&mut finished.ops);
                // The runs a reset gave up are free already.
                finished.released.clear();
                let bytes = batch(
                    &mut finished,
                    &guard,
                    &ops,
                    true,
                    epoch,
                    Some(options.max_batch_cells),
                )?;
                Ok((bytes.unwrap_or_default(), ops.len(), finished))
            });
        guard.keep(result.is_ok());
        match result {
            Ok((bytes, _ops, mut finished)) => {
                let item_failures =
                    std::mem::replace(&mut self.item_failures, failures(&mut finished));
                let live = self.took(finished);
                #[cfg(feature = "metered")]
                self.counted.wrote(
                    Some((_ops as u64, (bytes.len() / 4) as u64)),
                    started.elapsed(),
                );
                self.now.live = live;
                self.settle(true, item_failures);
                self.epoch = epoch;
                self.inbound = 0;
                Ok(bytes)
            }
            Err(error) => Err(self.fail_flush(error)),
        }
    }

    /// Puts `new` in place of everything the session holds that a reload swaps, and returns
    /// what it held. Moves only: nothing here can fail.
    fn swap(&mut self, new: Swapped) -> Swapped {
        Swapped {
            program: std::mem::replace(&mut self.program, new.program),
            caches: std::mem::replace(&mut self.caches, new.caches),
            now: std::mem::replace(&mut self.now, new.now),
            flushed: std::mem::replace(&mut self.flushed, new.flushed),
            tables: std::mem::replace(&mut self.tables, new.tables),
            inputs: std::mem::replace(&mut self.inputs, new.inputs),
            item_failures: std::mem::replace(&mut self.item_failures, new.item_failures),
            epoch: std::mem::replace(&mut self.epoch, new.epoch),
            inbound: std::mem::replace(&mut self.inbound, new.inbound),
            report: std::mem::replace(&mut self.report, new.report),
        }
    }

    /// Names the counts not yet taken from the program they were counted under, before the
    /// session's program changes, and keeps them for the next report.
    #[cfg(feature = "metered")]
    fn name_counts(&mut self) {
        let report = std::mem::take(&mut self.counted).report(&self.program.data);
        self.named.sites.extend(report.sites);
        self.named.flushes.extend(report.flushes);
    }

    /// Swaps `program` into the session: builds the root of the same name again under it, from
    /// the session's root arguments, root environment values and component state, the inputs
    /// not yet flushed included, and returns a reset batch that builds the new output from
    /// nothing, in the next epoch, with the report of what started over.
    ///
    /// <para>State is kept per component. An instance of the new build is matched to the
    /// instance of the old tree that is the same component at the same place: under the same
    /// enclosing instance, with the keys of the keyed rows around it, the n-th of its
    /// component there. A matched instance keeps its whole state when its component's state
    /// declaration is unchanged, the same field names with the same types by structure, and
    /// every value it holds fits the new program. Otherwise it starts from its initial state,
    /// and so does every instance below it. With [`ReloadOptions::reset_all`] every instance
    /// starts over. Realized items are released, as by [`reset`](Self::reset).</para>
    ///
    /// <para>The batch is a reset batch: node, type, template, string and token ids start again
    /// from `0`, so a dispatch batch of the epoch before runs nothing and reports its tokens
    /// stale. After a reload the session has no input to flush.</para>
    ///
    /// <para>A reload that fails changes nothing: the session holds its program, its tree, its
    /// pending inputs and what [`undo_flush`](Self::undo_flush) would undo, as before the call.
    /// It fails when the new program fails to build the root, refuses the root arguments or
    /// the root environment values, reaches a limit, or has its batch refused.</para>
    pub fn reload(&mut self, program: &Program, options: ReloadOptions) -> Result<Reloaded> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        probe::panic_point();
        // The state to carry is the state of the tree as a flush would leave it: an input
        // writes cells and runs no hole, so an instance a pending input adds or removes is in
        // the tree only after an update. The update runs under the old program on a copy of
        // the tree, and its guard is never committed, so the session is as it was. When it
        // fails, the reload goes on from the tree as it stands: the old program may hold the
        // very fault the new one fixes.
        let states = if options.reset_all {
            Vec::new()
        } else {
            let updated = if self.inputs.is_empty() {
                None
            } else {
                let guard = self.tables.guard();
                call(
                    &self.program.data,
                    (self.now.environment.clone(), self.now.live.clone()),
                    &self.options,
                    self.caches.clone(),
                    &guard,
                    true,
                    |engine, machine| engine.update(machine),
                )
                .ok()
                .map(|((), finished)| finished.live)
            };
            updated
                .as_ref()
                .unwrap_or(&self.now.live)
                .reload_states(&self.program.data)
        };
        // The new session is built aside, as a first build is: nothing of this one is touched
        // until the build and its batch have succeeded.
        let (root, arguments) = (self.root.clone(), self.now.arguments.clone());
        let epoch = self.epoch.saturating_add(1);
        let old = self.program.clone();
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let ((), mut finished) = call(
            &program.data,
            (self.now.environment.clone(), Live::default()),
            &self.options,
            Engine::caches(&program.data)?,
            &guard,
            true,
            |engine, machine| {
                if !options.reset_all {
                    engine
                        .reload
                        .replace(Some(Box::new(reload::Build::new(&old, states))));
                }
                engine.root(machine, &root, &arguments)
            },
        )?;
        let ops = std::mem::take(&mut finished.ops);
        let bytes = batch(
            &mut finished,
            &guard,
            &ops,
            true,
            epoch,
            Some(self.options.max_batch_cells),
        )?
        .unwrap_or_default();
        guard.commit();
        tables.clear();
        debug_assert!(tables.marks().is_empty(), "a build left a mark");
        let report = match finished.reload.take() {
            Some(build) => build.report(),
            None => ReloadReport {
                all: true,
                ..ReloadReport::default()
            },
        };
        // From here nothing fails: the new session goes in by moves.
        #[cfg(feature = "metered")]
        {
            self.name_counts();
            self.counted = counted(&finished, ops.len(), Some(&bytes), started);
        }
        self.fuel = finished.fuel;
        let now = Held {
            arguments,
            environment: self.now.environment.clone(),
            live: finished.live,
        };
        let replaced = self.swap(Swapped {
            program: program.clone(),
            caches: finished.caches,
            flushed: now.clone(),
            now,
            tables,
            inputs: Vec::new(),
            item_failures: Vec::new(),
            epoch,
            inbound: 0,
            report: Some(report.clone()),
        });
        self.undo = self
            .options
            .keep_undo
            .then(|| Undo::Reload(Box::new(replaced)));
        Ok(Reloaded {
            batch: bytes,
            report,
        })
    }

    /// The report of the last successful reload, or `None` for a session that was not
    /// reloaded. An undone reload puts back the report the session held before it.
    pub fn reload_report(&self) -> Option<&ReloadReport> {
        self.report.as_ref()
    }

    /// Backs out the last successful [`flush`](Self::flush), [`reset`](Self::reset) or
    /// [`reload`](Self::reload), as if it had failed, and returns the inputs it discards, in
    /// order. Only a session started with [`SessionOptions::keep_undo`] can: without it, and
    /// with nothing to undo (after [`start`](Self::start), or after an undo), the call fails
    /// with `nx-session-undo` and changes nothing. One call is undone, never two.
    ///
    /// <para>After a flush or a reset the session holds what it held after the successful
    /// flush before it, and every input since is discarded: those the undone call flushed and
    /// those taken after it. The dispatch sequence and the epoch go back only for a reset. A
    /// flush that had no input is not a flush to undo, and a failed call leaves what can be
    /// undone as it was. After a reload the session holds exactly what it held before the
    /// reload, with its program, its pending inputs and its epoch, and the inputs taken since
    /// the reload are discarded.</para>
    ///
    /// <para>The host must not have applied the batch it undoes: it drops the batch and the
    /// realized item ids listed as discarded. The session's next batch follows the last batch
    /// the host applied: after an undone flush it carries the sequence number the dropped
    /// batch carried, and after an undone reset or reload it is an ordinary batch in the epoch
    /// before, as if the call had not run.</para>
    pub fn undo_flush(&mut self) -> Result<Vec<DiscardedInput>> {
        probe::panic_point();
        let Some(undo) = self.undo.take() else {
            return fail(
                "nx-session-undo",
                if self.options.keep_undo {
                    "The session has no flush to undo."
                } else {
                    "The session was started without keepUndo, so it keeps no flush to undo."
                },
            );
        };
        match undo {
            Undo::Flush {
                reset,
                held,
                mut inputs,
                item_failures,
                epoch,
                inbound,
            } => {
                self.tables.undo_flush();
                self.now = held.clone();
                self.flushed = held;
                self.item_failures = item_failures;
                if reset {
                    self.epoch = epoch;
                    self.inbound = inbound;
                }
                inputs.append(&mut self.inputs);
                Ok(inputs)
            }
            Undo::Reload(replaced) => {
                // The reload's own counts are named from the program it built.
                #[cfg(feature = "metered")]
                self.name_counts();
                let discarded = std::mem::take(&mut self.inputs);
                self.swap(*replaced);
                Ok(discarded)
            }
        }
    }

    /// The program the session renders.
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The root entrypoint's name.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// The root's arguments, by name.
    pub fn arguments(&self) -> &BTreeMap<String, NxValue> {
        &self.now.arguments
    }

    /// The root environment the session holds.
    pub fn environment(&self) -> &Environment {
        &self.now.environment
    }

    /// The limits the session runs under.
    pub fn options(&self) -> &SessionOptions {
        &self.options
    }

    /// Sets how much native stack each later call of the session may use, measured from where
    /// that call begins: [`SessionOptions::max_stack_bytes`] from here on. A host that calls from
    /// different depths of its own stack, such as `realize_item` from inside the layout of a
    /// nested list, sets it to what is free before the call. It is not an input: it changes no
    /// output, and a failed call does not put it back.
    ///
    /// <para>A realized item whose content runs out of the budget in a flush fails alone, as any
    /// item failure does: it is emptied, listed by [`item_failures`](Self::item_failures) naming
    /// `maxStackBytes`, and the flush goes on. Raising the budget later does not build it again,
    /// since the budget is not an input. A host that wants it back releases it and realizes it
    /// again with a budget that is enough.</para>
    pub fn set_stack_budget(&mut self, bytes: usize) {
        self.options.max_stack_bytes = bytes;
    }

    /// How many nodes the output holds.
    pub fn live_nodes(&self) -> u64 {
        self.now.live.live_nodes
    }

    /// How many rows of for blocks and items of leaves the session holds: what `maxLiveItems`
    /// bounds.
    pub fn live_items(&self) -> u64 {
        self.now.live.live_items
    }

    /// The rows and leaf items the session's tree holds, counted by walking it: a check of
    /// [`live_items`](Self::live_items) for tests, which must find the two equal.
    #[doc(hidden)]
    pub fn counted_live_items(&self) -> u64 {
        self.now.live.counted_items()
    }

    /// What the session's live tree holds, by kind: slots, value entries and prop cells. For
    /// tests and tools; it is no part of the session's stream.
    pub fn census(&self) -> Census {
        self.now.live.census(&self.program.data)
    }

    /// The lowest node id the session has never given out.
    pub fn next_node(&self) -> u32 {
        self.now.live.runs.next_fresh()
    }

    /// The sequence number of the session's next batch.
    pub fn next_sequence(&self) -> u32 {
        self.now.live.sequence
    }

    /// The session's epoch: how many times it was reset.
    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The sequence number the host's next dispatch batch must carry.
    pub fn next_dispatch_sequence(&self) -> u32 {
        self.inbound
    }

    /// The fuel the session's last call spent. A call that fails in its run leaves it where the
    /// last call whose run ended left it, in both runtimes (review RF87).
    pub fn fuel_spent(&self) -> u64 {
        self.fuel
    }

    /// The fuel and the meter report of what the last run that failed on this thread charged
    /// before it failed, which the session itself reports nothing of: a call that fails leaves
    /// [`fuel_spent`](Self::fuel_spent) and the counts where the last call that ended left them
    /// (review RF87). `None` when no run failed since the last take. It is no part of the
    /// session's interface; the tests compare it across runtimes and with the unfolded engine
    /// (review RF89), as TypeScript's `$session.takeFailedCall`.
    #[cfg(feature = "metered")]
    #[doc(hidden)]
    pub fn take_failed_call(&mut self) -> Option<(u64, MeterReport)> {
        let (fuel, counts) = FAILED_CALL.with(|failed| failed.borrow_mut().take())?;
        let mut counted = meter::Counted::default();
        counted.add(&counts);
        let mut report = counted.report(&self.program.data);
        report.flushes.clear();
        Some((fuel, report))
    }

    /// What the session counted since the report was last taken: each event by its source
    /// site, and what each `start`, `flush` and `reset` wrote.
    ///
    /// <para>Counts taken before a [`reload`](Self::reload), or before an undone one, are named
    /// from the program they were counted under. Their lines come first, in that program's
    /// order, and the lines counted under the session's program now follow in its order; the
    /// two are not merged.</para>
    #[cfg(feature = "metered")]
    pub fn take_meter_report(&mut self) -> MeterReport {
        let mut report = std::mem::take(&mut self.named);
        let now = std::mem::take(&mut self.counted).report(&self.program.data);
        report.sites.extend(now.sites);
        report.flushes.extend(now.flushes);
        report
    }
}

// A host moves a session to the thread that drives it.
const _: fn() = || {
    fn sendable<T: Send>() {}
    sendable::<Session>();
};

impl Program {
    /// Renders a root entrypoint of the entry module once, a function or a component, with
    /// `arguments` by name, and returns its value with every authored component replaced by its
    /// rendered output. Nothing is kept after the call.
    ///
    /// <para>This is [`Session::start`] with nothing kept: the same build, and the value a
    /// mirror reads from the first batch.</para>
    pub fn render_once(
        &self,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        environment: Environment,
        options: &SessionOptions,
    ) -> Result<NxValue> {
        self.render_once_reported(root, arguments, environment, options)
            .map(|rendered| rendered.value)
    }

    /// [`render_once`](Self::render_once), with what the call cost.
    pub fn render_once_reported(
        &self,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        environment: Environment,
        options: &SessionOptions,
    ) -> Result<Rendered> {
        #[cfg(feature = "metered")]
        let started = std::time::Instant::now();
        measure(arguments, &environment, options)?;
        let caches = Engine::caches(&self.data)?;
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let ((), mut finished) = call(
            &self.data,
            (environment, Live::default()),
            options,
            caches,
            &guard,
            true,
            |engine, machine| engine.root(machine, root, arguments),
        )?;
        let ops = std::mem::take(&mut finished.ops);
        // Nothing receives the batch, so it is not bound by `max_batch_cells`.
        let bytes = batch(&mut finished, &guard, &ops, false, 0, None)?.unwrap_or_default();
        // The tables are dropped with the call: committing spares the undoing of every write.
        guard.commit();
        let mut mirror = HostMirror::new();
        if let Err(error) = mirror.apply(&bytes) {
            return fail(
                "nx-ir-templates",
                format!("The rendered output is not a value stream: {error}."),
            );
        }
        Ok(Rendered {
            value: mirror.read_value(),
            fuel: finished.fuel,
            #[cfg(feature = "metered")]
            report: counted(&finished, ops.len(), Some(&bytes), started).report(&self.data),
        })
    }
}

#[cfg(test)]
mod model;

#[cfg(test)]
mod rollback;

#[cfg(test)]
mod undo;

#[cfg(test)]
mod reloading;

#[cfg(test)]
mod tests {
    use super::meter::Metering;
    use super::*;
    use crate::eval::{Caller, Machine};
    use crate::{Program, RuntimeOptions};
    use std::path::PathBuf;

    fn evaluation_cost() -> Program {
        let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/ir-conformance/evaluation-cost/expected/main.nx.nxir");
        Program::prepare(std::fs::read(image).expect("the image")).expect("the program")
    }

    /// Runs a function of the entry module as the engine runs the evaluator: with a meter and no
    /// operation budget. Returns the fuel spent, or the limit reached.
    fn fuel(
        program: &Program,
        function: &str,
        max_fuel: u64,
    ) -> std::result::Result<u64, crate::Limit> {
        let options = SessionOptions::default().runtime(crate::Environment::default());
        let metering = Metering::new(max_fuel, Site::new(0, SiteKind::Function, 0));
        let machine = Machine::with_metering(&program.data, &options, &metering);
        let entry = &program.data.entry;
        let (index, _) = entry
            .entrypoint(&entry.function_entrypoints, function)
            .expect("the entrypoint");
        match machine.invoke(0, index, Vec::new(), 0, Caller::Host) {
            Ok(_) => Ok(metering.spent()),
            Err(error) => Err(error.diagnostics[0].limit.expect("a limit")),
        }
    }

    /// A handler in markup that another body places sees the overrides where it was written:
    /// `Page` writes a `Button` with a handler under no provide and hands it to `onPage`, which
    /// places it under `surface="page"`. The button's label reads "page", which the runtime
    /// golden of this root pins, and the handler captures no override.
    #[test]
    fn a_handler_in_placed_markup_captures_the_overrides_where_it_was_written() {
        let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/ir-conformance/environment-placed-handlers/expected/main.nx.nxir");
        let program =
            Program::prepare(std::fs::read(image).expect("the image")).expect("the program");
        let options = SessionOptions::default();
        let runtime = options.runtime(crate::Environment::default());
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let engine = Engine::new(
            &program.data,
            &options,
            Engine::caches(&program.data).expect("the caches"),
            Live::default(),
            guard.lend(),
        )
        .expect("the engine");
        let machine = Machine::for_engine(&program.data, &runtime, &engine);
        machine.begin_environment().expect("the environment");
        engine
            .root(&machine, "Page", &BTreeMap::new())
            .expect("the root builds");
        let handlers = engine.handlers.borrow();
        assert_eq!(handlers.len(), 2);
        for handler in handlers.iter() {
            match &handler.environment {
                Some(crate::value::Value::Seq(captured)) => {
                    assert!(captured.is_empty(), "{captured:?}")
                }
                other => panic!("a handler that reads the environment captures a list: {other:?}"),
            }
        }
    }

    /// `Framed` writes a `Button` with a handler under `surface="page"` and gives it to `Box`,
    /// which places it under `surface="box"`. The handler captures the one override it was
    /// written under and nothing of its place.
    #[test]
    fn a_handler_keeps_the_override_it_was_written_under_when_another_body_places_it() {
        let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/ir-conformance/environment-placed-handlers/expected/main.nx.nxir");
        let program =
            Program::prepare(std::fs::read(image).expect("the image")).expect("the program");
        let options = SessionOptions::default();
        let runtime = options.runtime(crate::Environment::default());
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let engine = Engine::new(
            &program.data,
            &options,
            Engine::caches(&program.data).expect("the caches"),
            Live::default(),
            guard.lend(),
        )
        .expect("the engine");
        let machine = Machine::for_engine(&program.data, &runtime, &engine);
        machine.begin_environment().expect("the environment");
        engine
            .root(&machine, "Framed", &BTreeMap::new())
            .expect("the root builds");
        let handlers = engine.handlers.borrow();
        assert_eq!(handlers.len(), 1);
        let Some(crate::value::Value::Seq(captured)) = &handlers[0].environment else {
            panic!("a handler that reads the environment captures a list");
        };
        let written = format!("{captured:?}");
        assert_eq!(captured.len(), 1, "{written}");
        assert!(written.contains("\"page\""), "{written}");
        assert!(!written.contains("\"box\""), "{written}");
    }

    /// A corpus program.
    pub(super) fn corpus_program(corpus: &str) -> Program {
        let image = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../specs/ir-conformance/{corpus}/expected/main.nx.nxir"
        ));
        Program::prepare(std::fs::read(image).expect("the image")).expect("the program")
    }

    /// A session over a corpus component with a mirror of its output.
    pub(super) fn corpus_session(
        corpus: &str,
        root: &str,
        arguments: &[(&str, NxValue)],
    ) -> (Session, HostMirror) {
        corpus_session_with(corpus, root, arguments, &SessionOptions::default())
    }

    /// A session over a corpus component, started with `options`, with a mirror of its output.
    pub(super) fn corpus_session_with(
        corpus: &str,
        root: &str,
        arguments: &[(&str, NxValue)],
        options: &SessionOptions,
    ) -> (Session, HostMirror) {
        let program = corpus_program(corpus);
        let arguments: BTreeMap<String, NxValue> = arguments
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        let (session, batch) =
            Session::start(&program, root, &arguments, Environment::default(), options)
                .expect("the session starts");
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        (session, mirror)
    }

    /// A dispatch batch for the `handler`th handler of the mirror's output, with an action of
    /// no fields.
    pub(super) fn tap(session: &Session, mirror: &HostMirror, handler: usize) -> Vec<u8> {
        let (token, action) = mirror.handlers()[handler];
        let action = nx_value_stream::HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        nx_value_stream::encode_dispatch(
            session.epoch(),
            session.next_dispatch_sequence(),
            &[(token, action)],
        )
        .expect("a batch")
    }

    /// Starts a corpus component, taps the `handler`th handler of its output, and returns what
    /// a flush counted of the things the reactive path must not do, with the ops the flush
    /// wrote.
    fn flush_counts(
        corpus: &str,
        root: &str,
        arguments: &[(&str, NxValue)],
        handler: usize,
    ) -> (probe::Counts, Vec<nx_value_stream::wire::Op>) {
        let (mut session, mut mirror) = corpus_session(corpus, root, arguments);
        let bytes = tap(&session, &mirror, handler);
        session.dispatch(&bytes).expect("the dispatch runs");
        probe::take();
        let batch = session
            .flush()
            .expect("the flush succeeds")
            .expect("the flush writes a batch");
        let counts = probe::take();
        mirror.apply(&batch).expect("the mirror applies the flush");
        (
            counts,
            nx_value_stream::decode_batch(&batch).expect("a batch").ops,
        )
    }

    /// The reactive path addresses fields by index: a flush that selects a row, and one that
    /// replaces an inline record in a field, hash no name, build no name-keyed map, convert no
    /// value to or from `NxValue`, and find no field by comparing names on the way from a
    /// hole's value to an op.
    ///
    /// <para>Two things compare names and are outside that claim. A member read in a hole's
    /// own expression (`row.id`) is the evaluator's, counted apart: selecting a row runs the
    /// `selected` hole of each of the fifty rows, which reads one member. And a component
    /// given its props through a spread or a conditional property takes them as one
    /// computation of the whole descriptor, whose fields are matched to the props by name;
    /// neither scenario has one, and it would count as name scans here.</para>
    #[test]
    fn a_flush_hashes_no_name_scans_no_field_builds_no_name_keyed_map_and_converts_no_value() {
        // The rows page: the page's five commands come first, then one for each row.
        let (counts, ops) = flush_counts("rows", "Page", &[("count", NxValue::Int(50))], 5 + 7);
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(
            counts,
            probe::Counts {
                member_reads: 50,
                ..probe::Counts::default()
            }
        );
        // `Holder` swaps the `Item` record its `Panel` holds in a field for another.
        let (counts, ops) = flush_counts("held-records", "Holder", &[], 1);
        assert!(!ops.is_empty());
        assert_eq!(counts, probe::Counts::default());
    }

    /// A component use held in data keeps the handler written on it for its emit: `Described`
    /// writes `<Btn onGo=<State.Update on={!on} /> />` as `Holding`'s `content` (and, one level
    /// deeper, as the content of a `Holding` in a `Holding`), which places it as a descriptor.
    /// Tapping the `Command` in `Btn` runs `onGo` against `Described`, as it would with the `Btn`
    /// placed where it is written, rather than giving `Btn.Go` to the host (review RF79 of
    /// `add-lean-live-tree`).
    #[test]
    fn a_handler_on_a_component_use_held_in_data_runs_when_the_use_is_placed() {
        let (mut session, mut mirror) = corpus_session("lean-live-tree-cases", "Described", &[]);
        // `Flip`, `Swap`, then `Inner` (`Btn` in `Holding`), then `Deeper`.
        let mut tap_and_flush = |handler: usize| {
            let bytes = tap(&session, &mirror, handler);
            let dispatched = session.dispatch(&bytes).expect("the dispatch runs");
            assert!(dispatched.effects.is_empty(), "{:?}", dispatched.effects);
            let batch = session
                .flush()
                .expect("the flush succeeds")
                .expect("the flush writes a batch");
            mirror.apply(&batch).expect("the mirror applies the flush");
            format!("{:?}", mirror.read_value())
        };
        // `on` starts `true`, so the first `Holding` shows `<b>a</b>`; each tap flips it.
        let off = r#"Some("i"), properties: {"content": String("b")"#;
        let on = r#"Some("b"), properties: {"content": String("a")"#;
        let shown = tap_and_flush(2);
        assert!(shown.contains(off) && !shown.contains(on), "{shown}");
        let shown = tap_and_flush(3);
        assert!(shown.contains(on) && !shown.contains(off), "{shown}");
        let shown = tap_and_flush(2);
        assert!(shown.contains(off) && !shown.contains(on), "{shown}");
    }

    /// A leaf beside a static sibling replaces its one item with `Items`, a placement whose body
    /// is a `for` block: with one row the replacement is one item for one, and its `LIST_SET`
    /// holds the row's node, not a list of one node, which no decoder accepts (review RF68 of
    /// `add-lean-live-tree`). With two rows it is a splice of the two nodes.
    #[test]
    fn a_leaf_replaced_by_a_listed_body_of_one_item_sets_the_item() {
        use nx_value_stream::wire::{Op, Value};
        let (mut session, mut mirror) = corpus_session("leaf-listed-body", "Picked", &[]);
        let mut replace = |handler: usize| {
            let bytes = tap(&session, &mirror, handler);
            session.dispatch(&bytes).expect("the dispatch runs");
            let batch = session
                .flush()
                .expect("the flush succeeds")
                .expect("the flush writes a batch");
            mirror.apply(&batch).expect("the mirror applies the flush");
            nx_value_stream::decode_batch(&batch)
                .expect("a batch")
                .ops
                .into_iter()
                .filter(|op| matches!(op, Op::ListSet { .. } | Op::ListSplice { .. }))
                .collect::<Vec<_>>()
        };
        // `One`: `<b>none</b>` gives way to `Items` with one row.
        let ops = replace(1);
        assert!(
            matches!(
                ops.as_slice(),
                [Op::ListSet {
                    position: 1,
                    value: Value::Node(_),
                    ..
                }]
            ),
            "{ops:?}"
        );
        // `None`, then `Two`: `<b>none</b>` gives way to `Items` with two rows.
        replace(0);
        let ops = replace(2);
        assert!(
            matches!(
                ops.as_slice(),
                [Op::ListSplice {
                    position: 1,
                    remove: 1,
                    values,
                    ..
                }] if values.len() == 2 && values.iter().all(|value| matches!(value, Value::Node(_)))
            ),
            "{ops:?}"
        );
    }

    /// What the second and the third selection of a row count in their dispatch, on a page of
    /// `rows` rows.
    fn dispatch_counts(rows: i64) -> Vec<probe::Counts> {
        let (mut session, mut mirror) =
            corpus_session("rows", "Page", &[("count", NxValue::Int(rows))]);
        let mut counts = Vec::new();
        for row in [7, 9, 11] {
            let bytes = tap(&session, &mirror, 5 + row);
            probe::take();
            session.dispatch(&bytes).expect("the dispatch runs");
            counts.push(probe::take());
            let batch = session
                .flush()
                .expect("the flush succeeds")
                .expect("a batch");
            mirror.apply(&batch).expect("the mirror applies the flush");
        }
        counts.split_off(1)
    }

    /// A dispatch keeps the caches it fills, so one that follows another derives nothing
    /// again. What it still hashes is a fixed number of names, whatever the size of the page: a
    /// handler value names its module, its declaration and its action so that it serializes,
    /// and running one finds each by name. It builds no name-keyed map, and it converts once,
    /// at the API, where the action comes in.
    #[test]
    fn a_dispatch_hashes_a_fixed_number_of_names() {
        let (small, large) = (dispatch_counts(20), dispatch_counts(80));
        for counts in small.iter().chain(&large) {
            assert_eq!(
                counts.name_hashes, small[0].name_hashes,
                "{small:?} {large:?}"
            );
            assert!(counts.name_hashes <= 9, "{counts:?}");
            assert_eq!((counts.name_maps, counts.conversions), (0, 1), "{counts:?}");
        }
    }

    /// A flush with no input since the last one runs nothing and writes nothing.
    #[test]
    fn a_flush_with_no_input_runs_nothing() {
        let (mut session, mirror) = corpus_session("rows", "Page", &[("count", NxValue::Int(5))]);
        assert_eq!(session.flush().expect("the flush succeeds"), None);
        // A stale token runs nothing either, and its flush is as idle.
        let (_, action) = mirror.handlers()[0];
        let action = nx_value_stream::HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = nx_value_stream::encode_dispatch(0, 0, &[(9_999, action)]).expect("a batch");
        assert_eq!(
            session.dispatch(&bytes).expect("the dispatch").stale,
            [9_999]
        );
        assert_eq!(session.flush().expect("the flush succeeds"), None);
        assert_eq!(session.fuel_spent(), 0);
    }

    /// A flush that keeps realized items takes a guard for the items it has work in, and none
    /// for the items it only keeps: an edit to one item of a list costs one.
    #[test]
    fn a_flush_guards_the_items_it_works_in_and_not_each_kept_item() {
        let (mut session, mut mirror) = corpus_session("realized-items", "Roster", &[]);
        let node = mirror.nodes_with_field("ItemTemplate")[0];
        for index in 0..3 {
            session
                .realize_item(RealizeItem {
                    node,
                    template: "ItemTemplate",
                    items: "ItemsSource",
                    index,
                    item: "Item",
                    index_param: Some("Index"),
                })
                .expect("the item is realized");
        }
        let batch = session.flush().expect("the flush").expect("a batch");
        mirror.apply(&batch).expect("the mirror applies it");
        // `Fix` gives the second contact another weight: three items are kept, one has work.
        let (token, action) = mirror.handlers()[5];
        let action = nx_value_stream::HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = nx_value_stream::encode_dispatch(0, 0, &[(token, action)]).expect("a batch");
        assert!(session
            .dispatch(&bytes)
            .expect("the dispatch")
            .stale
            .is_empty());
        probe::take_guards();
        let batch = session.flush().expect("the flush").expect("a batch");
        let guards = probe::take_guards();
        mirror.apply(&batch).expect("the mirror applies it");
        assert_eq!(session.realized_items().len(), 3);
        assert_eq!(guards, 1, "one guard for the one item with work");
    }

    /// What a dispatch and the flush after it copy of a session that holds 2,000 strings and
    /// 2,000 handlers: `sized` places 2,000 counters, each with a title and a handler of its
    /// own, and the tap changes the state of one. The corpus has no program with thousands of
    /// element types; a copy of the tables would copy them with the rest.
    /// With `keep_undo`, the flush is then undone, and what the undo copies is the third.
    fn one_tap_copies(keep_undo: bool) -> (probe::Copies, probe::Copies, probe::Copies) {
        let options = SessionOptions {
            keep_undo,
            ..SessionOptions::default()
        };
        let (mut session, mut mirror) = corpus_session_with(
            "session-updates",
            "sized",
            &[("count", NxValue::Int(2_000))],
            &options,
        );
        // A first tap, so that the measured one is not the session's first flush.
        for handler in [700, 701] {
            let bytes = tap(&session, &mirror, handler);
            session.dispatch(&bytes).expect("the dispatch runs");
            let batch = session.flush().expect("the flush").expect("a batch");
            mirror.apply(&batch).expect("the mirror applies the flush");
        }
        let bytes = tap(&session, &mirror, 1_200);
        probe::take_copies();
        session.dispatch(&bytes).expect("the dispatch runs");
        let dispatched = probe::take_copies();
        let batch = session.flush().expect("the flush").expect("a batch");
        let flushed = probe::take_copies();
        if keep_undo {
            // The host refuses the batch: the session goes back with no copy of a table.
            drop(batch);
            session.undo_flush().expect("the undo");
        } else {
            mirror.apply(&batch).expect("the mirror applies the flush");
        }
        (dispatched, flushed, probe::take_copies())
    }

    /// A dispatch that changes one state cell, and the flush that rewrites the one hole that
    /// reads it, copy no entry of the id tables, visit no string but the ones counted out, and
    /// copy no slot page but the ones they write. The whole copies a call still makes are
    /// reported with them, so a change that adds one shows here.
    ///
    /// <para>With `keep_undo` the two copy the same: the flush moves what it held before into
    /// the undo slot and keeps one more segment of the journal. Undoing the flush then copies
    /// nothing at all: the journal takes the tables back, and the tree is the one the slot
    /// held.</para>
    #[test]
    fn a_one_hole_dispatch_and_flush_copy_no_table() {
        for keep_undo in [false, true] {
            one_hole_copies(keep_undo);
        }
    }

    fn one_hole_copies(keep_undo: bool) {
        let (dispatched, flushed, undone) = one_tap_copies(keep_undo);
        assert_eq!(undone, probe::Copies::default(), "the undo copies nothing");
        // The dispatch writes the page that holds the tapped counter's state cell, and marks
        // the two computations that read it without a page.
        assert_eq!(
            dispatched,
            probe::Copies {
                slot_pages: 1,
                cache_entries: 5,
                ..probe::Copies::default()
            }
        );
        // The flush writes the one page that holds the two computations it runs, the title's
        // and the handler's, and visits one string, the title it counted out. Taking the marks
        // copies nothing. The cache entries and the kept store are the whole copies a call
        // still makes (`specs/future.md`).
        assert_eq!(
            flushed,
            probe::Copies {
                slot_pages: 1,
                strings_visited: 1,
                cache_entries: 5,
                kept_stores: 1,
                ..probe::Copies::default()
            }
        );
    }

    /// The stack budget a host sets applies to the calls after it, and a larger one lets the
    /// same call through, with an index parameter or without one.
    #[test]
    fn a_stack_budget_set_between_calls_applies_to_the_next_call() {
        stack_budget_case("Roster", Some("Index"));
        stack_budget_case("Scraps", None);
    }

    fn stack_budget_case(root: &str, index_param: Option<&'static str>) {
        let (mut session, mirror) = corpus_session("realized-items", root, &[]);
        let node = mirror.nodes_with_field("ItemTemplate")[0];
        let request = || RealizeItem {
            node,
            template: "ItemTemplate",
            items: "ItemsSource",
            index: 0,
            item: "Item",
            index_param,
        };
        session.set_stack_budget(1);
        let error = session.realize_item(request()).expect_err("no stack");
        assert_eq!(error.diagnostics[0].code, "nx-ir-resource-limit", "{root}");
        assert_eq!(
            error.diagnostics[0].limit.as_ref().map(|limit| limit.name),
            Some("maxStackBytes")
        );
        assert!(session.realized_items().is_empty());
        session.set_stack_budget(1 << 20);
        assert_eq!(session.options().max_stack_bytes, 1 << 20);
        session
            .realize_item(request())
            .expect("the item is realized");
        assert!(session.flush().expect("the flush").is_some());
    }

    /// A call that panics part way leaves the session as it was: nothing of it is changed until
    /// the engine's work is done.
    #[test]
    fn a_call_that_panics_leaves_the_session_as_it_was() {
        let (mut session, mirror) = corpus_session("session-updates", "Themed", &[]);
        let before = session.rebuild().expect("the rebuild");
        let panics = |work: &mut dyn FnMut()| {
            probe::panic_next_call();
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err()
        };

        let environment = Environment::root([("locale".to_string(), NxValue::String("fr".into()))]);
        assert!(panics(&mut || {
            let _ = session.set_environment(environment.clone());
        }));
        assert!(session.environment().same_written(&Environment::default()));

        let bytes = tap(&session, &mirror, 0);
        assert!(panics(&mut || {
            let _ = session.dispatch(&bytes);
        }));
        assert_eq!(session.next_dispatch_sequence(), 0);

        // Nothing was taken as an input, and the output is what it was.
        assert_eq!(session.flush().expect("the flush succeeds"), None);
        assert_eq!(session.rebuild().expect("the rebuild"), before);

        // The same calls then go through.
        session
            .set_environment(environment)
            .expect("the environment");
        session.dispatch(&bytes).expect("the dispatch runs");
        assert!(session.flush().expect("the flush succeeds").is_some());
    }

    /// A flush or a reset that fails reports nothing: not when the engine's work fails, and not
    /// when the batch it made is refused for its size.
    #[cfg(feature = "metered")]
    #[test]
    fn a_failed_flush_or_reset_reports_nothing() {
        for (limit, reset) in [
            ("maxFuel", false),
            ("maxBatchCells", false),
            ("maxBatchCells", true),
        ] {
            let (mut session, mirror) =
                corpus_session("rows", "Page", &[("count", NxValue::Int(50))]);
            // Select a row, which a flush answers with two hole runs' worth of work.
            let bytes = tap(&session, &mirror, 5 + 7);
            session.dispatch(&bytes).expect("the dispatch runs");
            session.take_meter_report();
            match limit {
                "maxFuel" => session.options.max_fuel = 1,
                _ => session.options.max_batch_cells = 1,
            }
            let failure = if reset {
                session.reset().expect_err("the reset fails")
            } else {
                session.flush().expect_err("the flush fails")
            };
            let reached = failure.error.diagnostics[0].limit.map(|limit| limit.name);
            assert_eq!(reached, Some(limit));
            let report = session.take_meter_report();
            assert_eq!(
                (report.sites.len(), report.flushes.len()),
                (0, 0),
                "{limit}"
            );
        }
    }

    /// The counters count: the calls at the API, which convert, are seen.
    #[test]
    fn the_probe_counts_a_conversion_at_the_api() {
        probe::take();
        let stack = crate::eval::Stack::begin(1 << 20);
        crate::value::from_host(&NxValue::Int(1), &stack).expect("a value");
        assert_eq!(probe::take().conversions, 1);
    }

    #[test]
    fn the_evaluator_reports_calls_and_iterations_to_the_engines_meter() {
        let program = evaluation_cost();
        // `for i in 0..5 { i * i }`: five iterations.
        assert_eq!(fuel(&program, "forRange", 100), Ok(5));
        // `for n in numbers { n + 1 }` over three numbers, and the top-level value `numbers`
        // evaluated once: a derived run.
        assert_eq!(fuel(&program, "forItems", 100), Ok(4));
        // `one()`: one call. The host's own call of the entrypoint is no event.
        assert_eq!(fuel(&program, "directCall", 100), Ok(1));
        // `through(triple)` calls `through`, which calls the function it was passed.
        assert_eq!(fuel(&program, "valueCall", 100), Ok(2));
        // `accents + accents` has no call and no loop: its one event is the derived run of the
        // top-level value `accents`, which the second read reuses.
        assert_eq!(fuel(&program, "concat", 100), Ok(1));
    }

    #[test]
    fn fuel_is_charged_before_the_work_and_names_max_fuel() {
        let program = evaluation_cost();
        assert_eq!(
            fuel(&program, "forRange", 3),
            Err(crate::Limit {
                name: "maxFuel",
                value: Some(3)
            })
        );
        assert_eq!(fuel(&program, "forRange", 5), Ok(5));
    }

    #[test]
    fn a_value_evaluation_counts_operations_and_no_fuel() {
        // The value-evaluation APIs have no meter: their operation counts are the corpus's, which
        // `tests/corpus.rs` compares for every entrypoint.
        let program = evaluation_cost();
        let usage = std::sync::Arc::new(crate::Usage::default());
        let options = RuntimeOptions {
            max_operations: Some(1_000),
            usage: Some(std::sync::Arc::clone(&usage)),
            ..RuntimeOptions::default()
        };
        program
            .evaluate_function("forRange", &[], &options)
            .expect("the function evaluates");
        let metered = SessionOptions::default().runtime(crate::Environment::default());
        assert_eq!(metered.max_operations, None);
        assert!(usage.operations().is_some_and(|operations| operations > 5));
    }

    #[test]
    fn the_session_guards_default_as_the_capability_states() {
        let options = SessionOptions::default();
        assert_eq!(options.max_fuel, 10_000_000);
        assert_eq!(options.max_instance_depth, 500);
        assert_eq!(options.max_live_nodes, 1_000_000);
        assert_eq!(options.max_live_items, 4_000_000);
        assert_eq!(options.max_batch_cells, 16_777_216);
        assert_eq!(options.max_call_depth, 100);
        assert_eq!(options.max_component_depth, 100);
        assert_eq!(options.max_range_length, 1_000_000);
        assert_eq!(options.max_stack_bytes, 1 << 20);
        assert_eq!(options.max_input_size, None);
        assert_eq!(
            [
                meter::MAX_FUEL,
                options::MAX_INSTANCE_DEPTH,
                options::MAX_LIVE_NODES,
                options::MAX_LIVE_ITEMS,
                options::MAX_BATCH_CELLS
            ],
            [
                "maxFuel",
                "maxInstanceDepth",
                "maxLiveNodes",
                "maxLiveItems",
                "maxBatchCells"
            ]
        );
    }

    /// Starts a function root of the evaluation-cost program under `options`.
    fn cost_session(
        root: &str,
        arguments: &[(&str, NxValue)],
        options: &SessionOptions,
    ) -> Result<Session> {
        let arguments: BTreeMap<String, NxValue> = arguments
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        Session::start(
            &evaluation_cost(),
            root,
            &arguments,
            Environment::default(),
            options,
        )
        .map(|(session, _)| session)
    }

    fn limit_of(error: &crate::NxIrRuntimeError) -> Option<&'static str> {
        error.diagnostics[0].limit.map(|limit| limit.name)
    }

    /// `content()` is `<list><item /><item />{for i in 0..3 { <item index={i} /> }}</list>`:
    /// three item instances of one node each are created first, then the list's instance of
    /// three nodes. Each limit below six fails while creating the node that passes it, and the
    /// build holds at most the limit and that instance's nodes.
    #[test]
    fn a_build_stops_at_the_node_that_passes_the_limit() {
        let whole = cost_session("content", &[], &SessionOptions::default()).expect("the build");
        assert_eq!(whole.live_nodes(), 6);
        for limit in 0..6 {
            let options = SessionOptions {
                max_live_nodes: limit,
                ..SessionOptions::default()
            };
            probe::take_peaks();
            let error = cost_session("content", &[], &options).expect_err("over the limit");
            let (nodes, _) = probe::take_peaks();
            assert_eq!(limit_of(&error), Some(options::MAX_LIVE_NODES), "{limit}");
            // The items' nodes come one at a time, so a limit under three stops at the node
            // after it; the list's instance adds three at once, taking the count from three to
            // six, which is at most the limit and those three.
            let expected = if limit < 3 { limit + 1 } else { 6 };
            assert_eq!(nodes, expected, "{limit}");
            assert!(nodes <= limit + 3, "{limit}");
        }
        let options = SessionOptions {
            max_live_nodes: 6,
            ..SessionOptions::default()
        };
        assert!(cost_session("content", &[], &options).is_ok());
    }

    /// A loop that makes no node stops at the item limit: `repeated(o, n)` holds a row and a leaf
    /// of one item for each iteration, so it fails creating the row past the limit, before the
    /// fuel it would take to run on.
    #[test]
    fn a_loop_that_makes_no_node_stops_at_the_item_limit() {
        let repeated = |n: i64, options: &SessionOptions| {
            cost_session(
                "repeated",
                &[("o", NxValue::Int(7)), ("n", NxValue::Int(n))],
                options,
            )
        };
        let three = repeated(3, &SessionOptions::default()).expect("the build");
        assert_eq!(three.live_items(), 6);
        assert_eq!(three.counted_live_items(), 6);
        assert_eq!(three.live_nodes(), 0);
        let options = SessionOptions {
            max_live_items: 6,
            max_range_length: 1 << 40,
            ..SessionOptions::default()
        };
        assert!(repeated(3, &options).is_ok());
        probe::take_peaks();
        let error = repeated(1 << 40, &options).expect_err("the loop does not end");
        assert_eq!(limit_of(&error), Some(options::MAX_LIVE_ITEMS));
        assert_eq!(
            error.diagnostics[0].limit.and_then(|limit| limit.value),
            Some(6)
        );
        // The fourth row passes the limit: it is created and checked before its leaf.
        assert_eq!(probe::take_peaks().1, 7);
    }

    /// What `maxLiveItems` counts: a row of a for block, and each item of a leaf, a leaf of a
    /// list counting its items; a block's own slot, a template instance and a component instance
    /// are not counted.
    #[test]
    fn the_live_items_are_rows_and_leaf_items() {
        let items = |root: &str| {
            let session = cost_session(root, &[], &SessionOptions::default()).expect("the build");
            assert_eq!(session.live_items(), session.counted_live_items(), "{root}");
            session.live_items()
        };
        // A leaf of one value is one item.
        assert_eq!(items("greet"), 1);
        // A leaf of a list of six is six: `twice({ 1 2 3 })`.
        assert_eq!(items("spliced"), 6);
        // Five rows of one item each: ten.
        assert_eq!(items("forRange"), 10);
        // The root's leaf holds the list's instance (one item); the instance's hole holds
        // three rows, each with a leaf of one `<item index={i} />` instance, whose `index`
        // hole is a leaf of one item: 1 + 3 * 3. Neither the instances nor the blocks count.
        assert_eq!(items("content"), 10);
    }

    /// A slot with no levels numbers its own part's computations from 0 with no bound, so an
    /// index of `LEVEL` (0x80000) or more there is its own part's (review RF84): a provide block
    /// of 0x80000 overrides holds computations 0 to 0x80000. Before the fix the lookup took every
    /// such index for a level's and found none, so a run's record was dropped and a mark was not
    /// taken.
    #[test]
    fn a_slot_with_no_levels_holds_computations_at_level_and_past_it_as_its_own_parts() {
        use super::live::{Block, BlockKind, CompRef, Ctx, Kind, LEVEL};
        let mut live = Live::default();
        let id = live.insert(
            None,
            Kind::Block(Arc::new(Block {
                module: 0,
                declaration: 0,
                node: 0,
                site: None,
                within: None,
                body: false,
                ctx: Ctx {
                    hint: nx_value_stream::schema::Declared::Any,
                    ns: 0,
                    field: None,
                    result: None,
                    items: false,
                },
                comp: Default::default(),
                kind: BlockKind::Provide {
                    entries: Vec::new(),
                    comps: vec![Default::default(); LEVEL as usize],
                    body: None,
                },
                len: 0,
                listed: false,
            })),
        );
        let counted = live.computations(id);
        assert_eq!((counted.own, counted.levels), (LEVEL + 1, 0));
        for index in [LEVEL - 1, LEVEL] {
            let at = CompRef { slot: id, index };
            assert!(live.comp(at).is_some(), "computation {index:#x} is found");
            assert_eq!(
                live.comp_place(at),
                live.comp_place(CompRef { slot: id, index: 0 })
            );
            live.record(at, Vec::new(), Arc::from(Vec::new()), true, false);
            assert!(
                live.comp(at).is_some_and(|comp| comp.overridden),
                "computation {index:#x}'s record"
            );
            live.comp_mut(at).expect("a writable record").verified = 7;
            assert_eq!(live.comp(at).map(|comp| comp.verified), Some(7));
            let mut tables = Journaled::default();
            tables.mark(&live, at, super::live::Mark::Run);
            assert_eq!(tables.marks().comp(at), super::live::Mark::Run);
        }
    }

    /// The held records of alike positions that read nothing and keep no fragment are one record
    /// (`share_held`), and a run that records one again at the revision it holds does not copy
    /// it (review RF88): `Rows` places its rows' `RowView`s, whose positions share their
    /// records after the root is built. A write of one position's record copies that one only.
    #[test]
    fn alike_held_records_stay_shared_until_one_is_written() {
        use super::live::{At, Kind};
        let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/ir-conformance/lean-live-tree/expected/main.nx.nxir");
        let program =
            Program::prepare(std::fs::read(image).expect("the image")).expect("the program");
        let options = SessionOptions::default();
        let runtime = options.runtime(crate::Environment::default());
        let mut tables = Journaled::default();
        let guard = tables.guard();
        let engine = Engine::new(
            &program.data,
            &options,
            Engine::caches(&program.data).expect("the caches"),
            Live::default(),
            guard.lend(),
        )
        .expect("the engine");
        let machine = Machine::for_engine(&program.data, &runtime, &engine);
        machine.begin_environment().expect("the environment");
        engine
            .root(&machine, "Rows", &BTreeMap::new())
            .expect("the root builds");
        // Each level's held record, by its place.
        let records = |live: &Live| -> Vec<(At, Arc<super::live::Held>)> {
            let mut records = Vec::new();
            for id in live.ids() {
                let Some(slot) = live.get(id) else {
                    continue;
                };
                for (index, level) in slot.levels.iter().enumerate() {
                    if let Some(held) = &level.component.held {
                        records.push((At::level(id, index), Arc::clone(held)));
                    }
                }
                if let Kind::Instance(instance) = &slot.kind {
                    if let Some(held) = &instance.held {
                        records.push((At::own(id), Arc::clone(held)));
                    }
                }
            }
            records
        };
        let held = records(&engine.live.borrow());
        let shared = |held: &[(At, Arc<super::live::Held>)], at: At| {
            let (_, record) = held
                .iter()
                .find(|(place, _)| *place == at)
                .expect("the place");
            held.iter()
                .filter(|(place, other)| *place != at && Arc::ptr_eq(record, other))
                .count()
        };
        let sharing: Vec<At> = held
            .iter()
            .filter(|(at, _)| shared(&held, *at) > 0)
            .map(|(at, _)| *at)
            .collect();
        assert!(
            sharing.len() >= 3,
            "the rows' alike positions share their held records: {} of {} do",
            sharing.len(),
            held.len()
        );
        let written = sharing[0];
        let record = &held
            .iter()
            .find(|(at, _)| *at == written)
            .expect("the place")
            .1;
        let partner = held
            .iter()
            .find(|(at, other)| *at != written && Arc::ptr_eq(record, other))
            .expect("a position that shares the record")
            .0;
        let before = shared(&held, partner);
        {
            let mut live = engine.live.borrow_mut();
            let at = live.held_comp_at(written).expect("a held computation");
            live.comp_mut(at).expect("the record").verified = 1;
        }
        drop(held);
        let held = records(&engine.live.borrow());
        assert_eq!(shared(&held, written), 0, "the written record is its own");
        assert_eq!(
            shared(&held, partner),
            before - 1,
            "the others still share theirs"
        );
    }

    /// The cell bound counts every level's captures (review RF86): level 0 has taken no cells,
    /// and a later level fits only with the cells the levels before it took, captures included,
    /// its own captures and the props from it on. `session-api.test.mjs` checks the same cases
    /// against TypeScript's `cellsFit`.
    #[test]
    fn the_cell_bound_counts_a_later_levels_captures() {
        use super::engine::FoldBounds;
        let bounds = FoldBounds {
            levels: 0xFF,
            cells: 8,
            comps: super::live::LEVEL,
        };
        // (taken, captures, props, fits)
        let cases = [
            (0, 2, 6, true),
            (0, 3, 6, false),
            // A later level after a level 0 of two captures and two props, with four props on.
            (4, 0, 4, true),
            (4, 1, 4, false),
            (5, 0, 3, true),
            (5, 1, 3, false),
            (u32::MAX, usize::MAX, u32::MAX, false),
        ];
        for (taken, captures, props, fits) in cases {
            assert_eq!(
                bounds.cells_fit(taken, captures, props),
                fits,
                "{taken} taken, {captures} captures, {props} props"
            );
        }
        assert!(FoldBounds::default().cells_fit(0, 0, 0x1_0000));
        assert!(!FoldBounds::default().cells_fit(1, 0, 0x1_0000));
    }
}
