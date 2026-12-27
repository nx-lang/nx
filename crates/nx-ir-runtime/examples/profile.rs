//! A profiling harness: loads every `.nxir` image under a directory, links the entry, and runs one
//! workload many times, printing the time per run. It is meant to be run under a profiler.
//!
//! ```text
//! cargo run --release -p nx-ir-runtime --example profile -- <images-dir> <entry> function <name> [runs]
//! cargo run --release -p nx-ir-runtime --example profile -- <images-dir> <entry> lifecycle <program.json> [runs]
//! cargo run --release -p nx-ir-runtime --example profile -- <images-dir> <entry> session <component> [runs]
//! ```
//!
//! Images are keyed by the identity each one carries, so a corpus `expected` directory and a
//! `nxlang codegen --target nx-ir` output directory both work. Stripped images are skipped.
//!
//! The workloads used to profile the runtime: `profile-programs/fib.nx` and `list.nx`, compiled
//! with `nxlang codegen <file> --target nx-ir -o <dir>` and run as `function root`; and from the
//! corpus, `large-catalog` (`input.nx`, `function root`), `design-tokens-theme` (`main.nx`,
//! `function root`), and `question-flow` (`main.nx`, `function definition`, and `lifecycle` with
//! its `program.json`, which initializes `Flow` and dispatches its 30 batches). Under callgrind:
//!
//! ```text
//! valgrind --tool=callgrind target/release/examples/profile specs/ir-conformance/large-catalog/expected input.nx function root 20
//! ```

use nx_ir_runtime::{
    ComponentInit, Environment, LinkOptions, PreparedModule, Program, RuntimeOptions, Session,
    SessionOptions,
};
use nx_value::NxValue;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

fn collect(dir: &Path, modules: &mut BTreeMap<String, PreparedModule>) {
    for entry in fs::read_dir(dir).expect("a directory of images") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect(&path, modules);
        } else {
            let name = path.to_string_lossy();
            if name.ends_with(".nxir") && !name.ends_with(".stripped.nxir") {
                let module = PreparedModule::prepare(fs::read(&path).expect("an image"))
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                modules.insert(module.identity().to_string(), module);
            }
        }
    }
}

fn value(json: &serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).expect("a canonical value")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(&args[1]);
    let entry = &args[2];
    let mode = args[3].as_str();
    let target = &args[4];
    let runs: usize = args
        .get(5)
        .map_or(100, |runs| runs.parse().expect("a run count"));

    let mut modules = BTreeMap::new();
    collect(dir, &mut modules);
    let program = Program::link(
        modules
            .get(entry)
            .unwrap_or_else(|| panic!("no image for {entry}; have {:?}", modules.keys())),
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("a linked program");
    let options = RuntimeOptions::default();

    let run: Box<dyn Fn()> = match mode {
        "function" => {
            let name = target.clone();
            Box::new(move || {
                program
                    .evaluate_function(&name, &[], &options)
                    .expect("an evaluation");
            })
        }
        "session" => {
            let name = target.clone();
            Box::new(move || {
                Session::start(
                    &program,
                    &name,
                    &BTreeMap::new(),
                    Environment::default(),
                    &SessionOptions::default(),
                )
                .expect("a session");
            })
        }
        "lifecycle" => {
            let manifest: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(target).expect("program.json"))
                    .expect("JSON");
            let lifecycle = &manifest["lifecycles"][0];
            let component = lifecycle["component"]
                .as_str()
                .expect("component")
                .to_string();
            let props: BTreeMap<String, NxValue> = lifecycle["props"]
                .as_object()
                .map(|object| object.iter().map(|(k, v)| (k.clone(), value(v))).collect())
                .unwrap_or_default();
            let batches: Vec<Vec<NxValue>> = lifecycle["batches"]
                .as_array()
                .expect("batches")
                .iter()
                .map(|batch| {
                    batch
                        .as_array()
                        .expect("a batch")
                        .iter()
                        .map(value)
                        .collect()
                })
                .collect();
            Box::new(move || {
                let init = ComponentInit {
                    parent: None,
                    state: None,
                };
                let mut instance = program
                    .initialize_component(&component, &props, &init, &options)
                    .expect("an initialization")
                    .instance;
                for batch in &batches {
                    instance = program
                        .dispatch_component_actions(&instance, batch, &options)
                        .expect("a dispatch")
                        .instance;
                }
            })
        }
        other => panic!("unknown mode {other}"),
    };

    run();
    let start = Instant::now();
    for _ in 0..runs {
        run();
    }
    let elapsed = start.elapsed();
    println!(
        "{runs} runs, {:.3} ms per run",
        elapsed.as_secs_f64() * 1000.0 / runs as f64
    );
}
