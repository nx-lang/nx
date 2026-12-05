//! The session's performance harness: times the calls a host makes on a reactive session.
//!
//! <para>Three workloads. *rows* is the rows page of the conformance corpus (`rows`, root
//! `Page`): create, select, update every tenth, swap, append and clear. *corpus build* starts a
//! session for every session script of `specs/value-stream/runtime/`. *one cell* is a page of
//! many rows whose title changes: one hole runs and one `SET` is written, so what a call costs
//! beyond that is what the session pays for the size of its tree, which is the cost of copying
//! on write (`specs/future.md`, the session's copy-on-write rollback).</para>
//!
//! <para>Run it with `cargo run --release -p nx-api --example session_bench`. `--quick` takes
//! few samples of small pages, for a check that the harness still runs; `--rows <n>` sets the
//! rows page's size. Times are the median of the samples, on the machine it runs on: compare
//! runs of one machine only.</para>

use nx_api::codegen::{emit_nx_ir, NxIrEmitOptions};
use nx_api::ir_runtime::{
    Environment, LinkOptions, PreparedModule, Program, Session, SessionOptions,
};
use nx_api::{build_program_artifact_from_source, ProgramBuildContext};
use nx_value::NxValue;
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn specs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs")
}

/// A corpus program linked from its recorded images, with `entry` as its entry module.
fn corpus_program(name: &str, entry: &str) -> Program {
    let dir = specs().join("ir-conformance").join(name);
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("program.json")).expect("program.json"),
    )
    .expect("program.json");
    let modules: BTreeMap<String, PreparedModule> = manifest["emit"]
        .as_array()
        .expect("emit")
        .iter()
        .map(|identity| {
            let identity = identity.as_str().expect("an identity").to_string();
            let path = dir
                .join("expected")
                .join(format!("{}.nxir", identity.replace('/', "__")));
            let module =
                PreparedModule::prepare(std::fs::read(path).expect("an image")).expect("an image");
            (identity, module)
        })
        .collect();
    Program::link(
        &modules[entry],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("the program links")
}

fn compiled(source: &str) -> Program {
    let artifact =
        build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
            .expect("the program builds");
    let images = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .expect("nx ir");
    let modules: BTreeMap<String, PreparedModule> = images
        .into_iter()
        .map(|image| {
            let module = PreparedModule::prepare(image.bytes).expect("an image");
            (image.identity, module)
        })
        .collect();
    Program::link(
        &modules["main.nx"],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("the program links")
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

/// A session with the mirror of a host that applies its batches.
#[derive(Clone)]
struct Run {
    session: Session,
    mirror: HostMirror,
}

impl Run {
    fn start(
        program: &Program,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        options: &SessionOptions,
    ) -> (Run, Duration, usize) {
        let started = Instant::now();
        let (session, batch) =
            Session::start(program, root, arguments, Environment::default(), options)
                .expect("the session starts");
        let time = started.elapsed();
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        (Run { session, mirror }, time, batch.len() / 4)
    }

    /// Taps the `index`th handler of the output with an action of no fields and flushes. Gives
    /// the time of the dispatch and of the flush, and the cells the flush wrote.
    fn tap(&mut self, index: usize) -> (Duration, Duration, usize) {
        let (token, action) = self.mirror.handlers()[index];
        let action = HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = encode_dispatch(
            self.session.epoch(),
            self.session.next_dispatch_sequence(),
            &[(token, action)],
        )
        .expect("a dispatch batch");
        let started = Instant::now();
        self.session.dispatch(&bytes).expect("the dispatch runs");
        let dispatched = started.elapsed();
        let (flushed, cells) = self.flush();
        (dispatched, flushed, cells)
    }

    fn flush(&mut self) -> (Duration, usize) {
        let started = Instant::now();
        let batch = self.session.flush().expect("the flush succeeds");
        let time = started.elapsed();
        let cells = batch.as_ref().map_or(0, |batch| batch.len() / 4);
        if let Some(batch) = batch {
            self.mirror
                .apply(&batch)
                .expect("the mirror applies the batch");
        }
        (time, cells)
    }
}

fn arguments(values: &[(&str, NxValue)]) -> BTreeMap<String, NxValue> {
    values
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect()
}

/// The rows page: each step from the state the steps before it left, `samples` times over.
fn rows(count: i64, samples: usize) {
    let program = corpus_program("rows", "main.nx");
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_batch_cells: u64::MAX,
        max_fuel: u64::MAX,
        ..SessionOptions::default()
    };
    let props = arguments(&[("count", NxValue::Int(count))]);
    // The page's commands, in the order its body writes them; a row's command follows them.
    const CREATE: usize = 0;
    const APPEND: usize = 1;
    const UPDATE: usize = 2;
    const SWAP: usize = 3;
    const CLEAR: usize = 4;
    const ROW: usize = 5;
    let steps: [(&str, usize); 7] = [
        ("select a row", ROW + 1),
        ("select another row", ROW + (count as usize) / 2),
        ("update every tenth row", UPDATE),
        ("swap two rows", SWAP),
        ("append as many rows", APPEND),
        ("clear", CLEAR),
        ("create again", CREATE),
    ];
    let mut times: Vec<Vec<(Duration, Duration, u64, usize)>> = vec![Vec::new(); steps.len()];
    let mut starts = Vec::new();
    let mut built = (0, 0);
    for _ in 0..samples {
        let (mut run, time, cells) = Run::start(&program, "Page", &props, &options);
        starts.push(time);
        built = (run.session.fuel_spent(), cells);
        for (index, (_, handler)) in steps.iter().enumerate() {
            let (dispatched, flushed, cells) = run.tap(*handler);
            times[index].push((dispatched, flushed, run.session.fuel_spent(), cells));
        }
    }
    println!("rows: the corpus rows page, {count} rows, median of {samples}");
    println!(
        "  {:<26} {:>12} {:>12} {:>10} {:>10}",
        "step", "dispatch µs", "flush µs", "fuel", "cells"
    );
    println!(
        "  {:<26} {:>12} {:>12.1} {:>10} {:>10}",
        "create (start)",
        "",
        micros(median(starts)),
        built.0,
        built.1
    );
    for ((name, _), samples) in steps.iter().zip(times) {
        let (_, _, fuel, cells) = samples[0];
        println!(
            "  {:<26} {:>12.1} {:>12.1} {:>10} {:>10}",
            name,
            micros(median(samples.iter().map(|sample| sample.0).collect())),
            micros(median(samples.iter().map(|sample| sample.1).collect())),
            fuel,
            cells
        );
    }
    println!();
}

/// Starts a session for every session script whose goldens record a first batch, and gives the
/// time of all of them together. A root that the goldens record as starting and that does not
/// start here ends the harness.
fn corpus_build(samples: usize) {
    let runtime = specs().join("value-stream/runtime");
    let mut scripts: Vec<PathBuf> = Vec::new();
    for program in std::fs::read_dir(&runtime)
        .expect("the runtime goldens")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
    {
        for file in std::fs::read_dir(program.path())
            .expect("a program's scripts")
            .filter_map(|entry| entry.ok())
        {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !name.ends_with(".expected.json") {
                scripts.push(file.path());
            }
        }
    }
    scripts.sort();
    let recorded = scripts.len();
    // A script whose start the goldens record as a failure, a root past a limit, is no build.
    scripts.retain(|path| {
        let expected = path.with_extension("expected.json");
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(expected).expect("the expectations"))
                .expect("the expectations");
        expected["start"]["batch"] == serde_json::Value::Bool(true)
    });
    let roots: Vec<(Program, String, BTreeMap<String, NxValue>, Environment)> = scripts
        .iter()
        .map(|path| {
            let script: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("a script"))
                    .expect("a script");
            let values = |key: &str| -> BTreeMap<String, NxValue> {
                script[key]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, value)| {
                        let value =
                            NxValue::from_json_str(&value.to_string()).expect("a canonical value");
                        (name.clone(), value)
                    })
                    .collect()
            };
            (
                corpus_program(
                    script["program"].as_str().expect("program"),
                    script["module"].as_str().expect("module"),
                ),
                script["root"].as_str().expect("root").to_string(),
                values("arguments"),
                Environment::root(values("environment")),
            )
        })
        .collect();
    let options = SessionOptions::default();
    let (mut times, mut fuel) = (Vec::new(), 0);
    for _ in 0..samples {
        fuel = 0;
        let started = Instant::now();
        for (program, root, arguments, environment) in &roots {
            let (session, _) =
                Session::start(program, root, arguments, environment.clone(), &options)
                    .unwrap_or_else(|error| panic!("{root} does not start: {error:?}"));
            fuel += session.fuel_spent();
        }
        times.push(started.elapsed());
    }
    println!(
        "corpus build: the {} of {recorded} session scripts that start, median of {samples}",
        roots.len()
    );
    println!(
        "  {:.1} µs for all of them, {fuel} fuel\n",
        micros(median(times))
    );
}

const ONE_CELL: &str = r#"
let page(title: string, count: int) = {
  <div><h1>{title}</h1><ul>{for i in 0..count { <li class="row">{i}</li> }}</ul></div>
}
"#;

/// A page of `count` rows whose title changes: one hole run and one `SET`, whatever the size.
/// Returns the microseconds of one `set_arguments` and one `flush`, and of a flush with nothing
/// to do.
fn one_cell(program: &Program, count: i64, samples: usize) -> (f64, f64, f64) {
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_batch_cells: u64::MAX,
        ..SessionOptions::default()
    };
    let titled = |title: &str| {
        arguments(&[
            ("title", NxValue::String(title.into())),
            ("count", NxValue::Int(count)),
        ])
    };
    let (mut run, _, _) = Run::start(program, "page", &titled("t"), &options);
    let (mut sets, mut flushes, mut idles) = (Vec::new(), Vec::new(), Vec::new());
    for sample in 0..samples {
        let next = titled(&format!("t{sample}"));
        let started = Instant::now();
        run.session.set_arguments(&next).expect("the arguments");
        sets.push(started.elapsed());
        let (time, cells) = run.flush();
        assert!(cells > 0, "the title's flush writes a batch");
        assert_eq!(run.session.fuel_spent(), 1, "one hole runs");
        flushes.push(time);
        let (time, cells) = run.flush();
        assert_eq!(cells, 0, "a flush with nothing to do writes nothing");
        idles.push(time);
    }
    (
        micros(median(sets)),
        micros(median(flushes)),
        micros(median(idles)),
    )
}

fn one_cell_report(sizes: &[i64], samples: usize) {
    let program = compiled(ONE_CELL);
    println!("one cell: a title changes on a page of n rows, median of {samples}");
    println!(
        "  {:>9} {:>18} {:>12} {:>16} {:>14}",
        "rows", "set_arguments µs", "flush µs", "idle flush µs", "flush ns/row"
    );
    for count in sizes {
        let (set, flush, idle) = one_cell(&program, *count, samples);
        println!(
            "  {:>9} {:>18.1} {:>12.1} {:>16.1} {:>14.2}",
            count,
            set,
            flush,
            idle,
            flush * 1000.0 / *count as f64
        );
    }
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quick = args.iter().any(|argument| argument == "--quick");
    let count = args
        .iter()
        .position(|argument| argument == "--rows")
        .and_then(|index| args.get(index + 1))
        .map(|count| count.parse().expect("--rows takes a number"))
        .unwrap_or(if quick { 50 } else { 1_000 });
    let samples = if quick { 3 } else { 21 };
    rows(count, samples);
    corpus_build(samples);
    if quick {
        one_cell_report(&[100, 1_000], samples);
    } else {
        one_cell_report(&[1_000, 10_000, 100_000], samples);
    }
}
