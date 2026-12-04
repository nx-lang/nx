//! The template engine: a root entrypoint rendered once, or kept as a session that writes
//! value-stream batches.

mod encode;
pub(crate) mod engine;
pub(crate) mod meter;
mod options;

pub use meter::{ActiveMeter, GuardMeter, Meter, Site, SiteKind};
#[cfg(feature = "metered")]
pub use meter::{Event, SiteMeter};
pub use options::{
    SessionOptions, NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
    NX_DEFAULT_MAX_LIVE_NODES,
};

use crate::environment::Environment;
use crate::error::{fail, fail_limit, Limit, Result};
use crate::eval::Machine;
use crate::program::{Program, ProgramData};
use encode::{encode, Sent};
use engine::{Built, Engine};
use nx_value::NxValue;
use nx_value_stream::HostMirror;
use options::MAX_BATCH_CELLS;
use std::collections::BTreeMap;

/// Builds the output of a root entrypoint: the ops of a first batch.
///
/// <para>The native stack the build may use is measured from here, the start of the host's
/// call.</para>
fn build(
    program: &ProgramData,
    root: &str,
    arguments: &BTreeMap<String, NxValue>,
    environment: Environment,
    options: &SessionOptions,
) -> Result<Built> {
    if let Some(limit) = options.max_input_size {
        let mut measure = crate::input::Measure::new(Some(limit));
        measure.record(arguments);
        for (_, value) in environment.roots() {
            measure.value(value);
        }
        measure.finish()?;
    }
    let runtime = options.runtime(environment);
    let engine = Engine::new(program, options, 0)?;
    {
        let machine = Machine::for_engine(program, &runtime, &engine);
        machine.begin_environment()?;
        engine.root(&machine, root, arguments)?;
    }
    Ok(engine.finish())
}

/// Encodes a build as one batch, within the batch size the options allow.
fn first_batch(built: &Built, sent: &mut Sent, options: &SessionOptions) -> Result<Vec<u8>> {
    let bytes = match encode(&built.schema, sent, &built.ops, false, 0) {
        Ok(bytes) => bytes,
        Err(message) => return fail("nx-ir-templates", message),
    };
    let cells = (bytes.len() / 4) as u64;
    if cells > options.max_batch_cells {
        return fail_limit(
            Limit {
                name: MAX_BATCH_CELLS,
                value: Some(options.max_batch_cells),
            },
            format!(
                "The batch holds {cells} cells, more than the {} {MAX_BATCH_CELLS} allows.",
                options.max_batch_cells
            ),
        );
    }
    Ok(bytes)
}

/// What [`Program::render_once_reported`] returns: the rendered value and what rendering it
/// cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub value: NxValue,
    /// The fuel the call spent.
    pub fuel: u64,
    /// The count of each event at each site, sorted by site and then event.
    #[cfg(feature = "metered")]
    pub counts: Vec<(Site, Event, u64)>,
}

/// A root entrypoint rendered and kept: the producer of one value stream.
///
/// <para>[`start`](Self::start) renders the root and returns the first batch, which a host
/// applies to its mirror of the output. The session holds what it has sent: the ids of its
/// strings, types and templates, and its node ids.</para>
#[derive(Debug)]
pub struct Session {
    program: Program,
    root: String,
    arguments: BTreeMap<String, NxValue>,
    environment: Environment,
    options: SessionOptions,
    sent: Sent,
    live_nodes: u64,
    fuel: u64,
    #[cfg(feature = "metered")]
    counts: Vec<(Site, Event, u64)>,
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
        let built = build(&program.data, root, arguments, environment.clone(), options)?;
        let mut sent = Sent::default();
        sent.next_node = built.next_node;
        let batch = first_batch(&built, &mut sent, options)?;
        Ok((
            Session {
                program: program.clone(),
                root: root.to_string(),
                arguments: arguments.clone(),
                environment,
                options: options.clone(),
                sent,
                live_nodes: built.live,
                fuel: built.fuel,
                #[cfg(feature = "metered")]
                counts: built.counts,
            },
            batch,
        ))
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
        &self.arguments
    }

    /// The root environment the session was started with.
    pub fn environment(&self) -> &Environment {
        &self.environment
    }

    /// The limits the session runs under.
    pub fn options(&self) -> &SessionOptions {
        &self.options
    }

    /// How many nodes the output holds.
    pub fn live_nodes(&self) -> u64 {
        self.live_nodes
    }

    /// The lowest node id the session has not given out.
    pub fn next_node(&self) -> u32 {
        self.sent.next_node
    }

    /// The sequence number of the session's next batch.
    pub fn next_sequence(&self) -> u32 {
        self.sent.sequence
    }

    /// The fuel the session's last call spent.
    pub fn fuel_spent(&self) -> u64 {
        self.fuel
    }

    /// The count of each event at each site since the counts were last taken, sorted by site and
    /// then event.
    #[cfg(feature = "metered")]
    pub fn take_meter_counts(&mut self) -> Vec<(Site, Event, u64)> {
        std::mem::take(&mut self.counts)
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
        let built = build(&self.data, root, arguments, environment, options)?;
        let batch = first_batch(&built, &mut Sent::default(), options)?;
        let mut mirror = HostMirror::new();
        if let Err(error) = mirror.apply(&batch) {
            return fail(
                "nx-ir-templates",
                format!("The rendered output is not a value stream: {error}."),
            );
        }
        Ok(Rendered {
            value: mirror.read_value(),
            fuel: built.fuel,
            #[cfg(feature = "metered")]
            counts: built.counts,
        })
    }
}

#[cfg(test)]
mod model;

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
        let engine = Engine::new(&program.data, &options, 0).expect("the engine");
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
        let engine = Engine::new(&program.data, &options, 0).expect("the engine");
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
                options::MAX_BATCH_CELLS
            ],
            [
                "maxFuel",
                "maxInstanceDepth",
                "maxLiveNodes",
                "maxBatchCells"
            ]
        );
    }
}
