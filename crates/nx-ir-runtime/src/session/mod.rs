//! The template engine: a root entrypoint rendered once, or kept as a session that writes
//! value-stream batches.

pub(crate) mod meter;
mod options;

pub use meter::{ActiveMeter, GuardMeter, Meter, Site, SiteKind};
#[cfg(feature = "metered")]
pub use meter::{Event, SiteMeter};
pub use options::{
    SessionOptions, NX_DEFAULT_MAX_BATCH_CELLS, NX_DEFAULT_MAX_FUEL, NX_DEFAULT_MAX_INSTANCE_DEPTH,
    NX_DEFAULT_MAX_LIVE_NODES,
};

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
    fn fuel(program: &Program, function: &str, max_fuel: u64) -> Result<u64, crate::Limit> {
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

    #[test]
    fn the_evaluator_reports_calls_and_iterations_to_the_engines_meter() {
        let program = evaluation_cost();
        // `for i in 0..5 { i * i }`: five iterations.
        assert_eq!(fuel(&program, "forRange", 100), Ok(5));
        // `for n in numbers { n + 1 }` over three numbers.
        assert_eq!(fuel(&program, "forItems", 100), Ok(3));
        // `one()`: one call. The host's own call of the entrypoint is no event.
        assert_eq!(fuel(&program, "directCall", 100), Ok(1));
        // `through(triple)` calls `through`, which calls the function it was passed.
        assert_eq!(fuel(&program, "valueCall", 100), Ok(2));
        // An expression with no call and no loop costs nothing.
        assert_eq!(fuel(&program, "concat", 100), Ok(0));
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
