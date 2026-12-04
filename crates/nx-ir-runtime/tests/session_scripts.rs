//! Session scripts and the runtime goldens (`specs/value-stream/README.md`): every script under
//! `specs/value-stream/runtime/` is run through a session, and the batches the session writes
//! and what a mirror reads after each step must be the recorded ones, byte for byte.
//!
//! <para>With `NX_UPDATE_CORPUS=1` the test writes them instead, and first writes a script for
//! every component lifecycle of the conformance corpus and for the roots listed here.</para>

mod common;

use common::{corpus_root, link, load_corpus, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{Environment, NxIrRuntimeError, Session, SessionOptions};
use nx_value_stream::HostMirror;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Function roots that have a script beside the corpus lifecycles: `(program, module, function)`.
const FUNCTION_ROOTS: &[(&str, &str, &str)] = &[
    ("rows", "main.nx", "page"),
    ("rows-function", "main.nx", "page"),
    ("components", "main.nx", "root"),
    ("environment-handlers", "main.nx", "root"),
    ("design-tokens-theme", "main.nx", "root"),
    // Markup placed under another body's provide: an argument, a run that builds a component, a
    // component that follows its place, an authored component's content and an override's value.
    ("environment-placed-content", "main.nx", "viaArgument"),
    ("environment-placed-content", "main.nx", "stamped"),
    ("environment-placed-content", "main.nx", "inLogo"),
    ("environment-placed-content", "main.nx", "unrendered"),
    ("environment-placed-content", "main.nx", "iconGiven"),
];

fn runtime_root() -> PathBuf {
    corpus_root().join("../value-stream/runtime")
}

/// A script's file name without its extension: the module and the root, `/` written `__`.
fn script_name(module: &str, root: &str) -> String {
    format!("{}--{root}", module.replace('/', "__"))
}

fn updating() -> bool {
    std::env::var_os("NX_UPDATE_CORPUS").is_some()
}

fn pretty(json: &Json) -> String {
    let mut text = serde_json::to_string_pretty(json).expect("json");
    text.push('\n');
    text
}

fn code(error: &NxIrRuntimeError) -> Json {
    let diagnostic = &error.diagnostics[0];
    match diagnostic.limit {
        Some(limit) => json!({ "code": diagnostic.code, "limit": limit.name }),
        None => json!({ "code": diagnostic.code }),
    }
}

/// The options a script names, by the limits' names, over the defaults.
fn options(script: &Json) -> SessionOptions {
    let mut options = SessionOptions::default();
    for (name, value) in script["options"].as_object().into_iter().flatten() {
        let value = value
            .as_u64()
            .unwrap_or_else(|| panic!("option {name} is not a count"));
        match name.as_str() {
            "maxFuel" => options.max_fuel = value,
            "maxInstanceDepth" => options.max_instance_depth = value as u32,
            "maxLiveNodes" => options.max_live_nodes = value,
            "maxBatchCells" => options.max_batch_cells = value,
            "maxCallDepth" => options.max_call_depth = value as u32,
            "maxComponentDepth" => options.max_component_depth = value as u32,
            "maxRangeLength" => options.max_range_length = value,
            "maxStackBytes" => options.max_stack_bytes = value as usize,
            "maxInputSize" => options.max_input_size = Some(value),
            other => panic!("a script names no option '{other}'"),
        }
    }
    options
}

/// Runs a script: the batches the session writes, end to end, and what is recorded beside them.
fn run(corpus: &BTreeMap<String, CorpusProgram>, script: &Json) -> (Vec<u8>, Json) {
    let name = script["program"].as_str().expect("program");
    let program = corpus
        .get(name)
        .unwrap_or_else(|| panic!("the corpus has no program '{name}'"));
    let modules = prepare_all(&program.images);
    let linked = link(&modules, script["module"].as_str().expect("module"));
    let root = script["root"].as_str().expect("root");
    let arguments = properties(script.get("arguments"));
    let environment = Environment::root(properties(script.get("environment")));
    let options = options(script);
    let steps = script["steps"].as_array().expect("steps");
    assert!(
        steps.is_empty(),
        "{name}/{root}: the runner starts a session and runs no step yet"
    );
    let once = linked.render_once(root, &arguments, environment.clone(), &options);
    match Session::start(&linked, root, &arguments, environment, &options) {
        Ok((session, batch)) => {
            let mut mirror = HostMirror::new();
            mirror
                .apply(&batch)
                .unwrap_or_else(|error| panic!("{name}/{root}: the mirror refuses: {error}"));
            assert_eq!(
                mirror.live_nodes() as u64,
                session.live_nodes(),
                "{name}/{root}: live nodes"
            );
            assert_eq!(
                once.unwrap_or_else(|error| panic!("{name}/{root}: render_once fails: {error}")),
                mirror.read_value(),
                "{name}/{root}: render_once"
            );
            let expected = json!({
                "start": {
                    "batch": true,
                    "value": mirror.read_tagged(),
                    "liveNodes": session.live_nodes(),
                    "fuel": session.fuel_spent(),
                },
                "steps": [],
            });
            (batch, expected)
        }
        Err(error) => {
            let once = once.expect_err("render_once fails where start does");
            assert_eq!(code(&once), code(&error), "{name}/{root}: render_once");
            (
                Vec::new(),
                json!({ "start": { "batch": false, "failure": code(&error) }, "steps": [] }),
            )
        }
    }
}

/// The scripts the corpus gives: one for each component lifecycle, started with its props, and
/// one for each listed function root.
fn corpus_scripts(corpus: &BTreeMap<String, CorpusProgram>) -> Vec<(PathBuf, Json)> {
    let mut scripts = Vec::new();
    for program in corpus.values() {
        let dir = runtime_root().join(&program.name);
        for lifecycle in &program.lifecycles {
            let arguments: serde_json::Map<String, Json> = lifecycle
                .props
                .iter()
                .map(|(name, value)| {
                    let json = serde_json::from_str(&common::json(value)).expect("json");
                    (name.clone(), json)
                })
                .collect();
            scripts.push((
                dir.join(format!(
                    "{}.json",
                    script_name(&lifecycle.module, &lifecycle.component)
                )),
                json!({
                    "program": program.name,
                    "module": lifecycle.module,
                    "root": lifecycle.component,
                    "arguments": arguments,
                    "environment": {},
                    "options": {},
                    "steps": [],
                }),
            ));
        }
    }
    for (program, module, function) in FUNCTION_ROOTS {
        scripts.push((
            runtime_root()
                .join(program)
                .join(format!("{}.json", script_name(module, function))),
            json!({
                "program": program,
                "module": module,
                "root": function,
                "arguments": {},
                "environment": {},
                "options": {},
                "steps": [],
            }),
        ));
    }
    scripts
}

/// Every script on disk, in path order.
fn scripts_on_disk() -> Vec<PathBuf> {
    let mut scripts = Vec::new();
    let Ok(programs) = fs::read_dir(runtime_root()) else {
        return scripts;
    };
    for program in programs.filter_map(|entry| entry.ok()) {
        if !program.path().is_dir() {
            continue;
        }
        for file in fs::read_dir(program.path())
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
    scripts
}

fn beside(script: &Path, extension: &str) -> PathBuf {
    script.with_extension(extension)
}

#[test]
fn every_session_script_writes_its_recorded_batches() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    let given = corpus_scripts(&corpus);
    if updating() {
        for (path, script) in &given {
            fs::create_dir_all(path.parent().expect("a directory")).expect("the directory");
            fs::write(path, pretty(script)).expect("the script");
        }
    }
    let on_disk = scripts_on_disk();
    for (path, _) in &given {
        assert!(
            on_disk.contains(path),
            "{} is missing: run with NX_UPDATE_CORPUS=1",
            path.display()
        );
    }
    let (mut built, mut failed) = (0, 0);
    for path in &on_disk {
        let script: Json =
            serde_json::from_str(&fs::read_to_string(path).expect("a script")).expect("a script");
        let (stream, expected) = run(&corpus, &script);
        if expected["start"]["batch"] == json!(true) {
            built += 1;
        } else {
            failed += 1;
        }
        let (stream_path, expected_path) = (beside(path, "nxcs"), beside(path, "expected.json"));
        if updating() {
            fs::write(&stream_path, &stream).expect("the stream");
            fs::write(&expected_path, pretty(&expected)).expect("the expectations");
            continue;
        }
        let recorded = fs::read(&stream_path)
            .unwrap_or_else(|error| panic!("{}: {error}", stream_path.display()));
        assert!(
            recorded == stream,
            "{}: the session writes other bytes; after an intended change run with NX_UPDATE_CORPUS=1",
            stream_path.display()
        );
        let recorded = fs::read_to_string(&expected_path)
            .unwrap_or_else(|error| panic!("{}: {error}", expected_path.display()));
        assert_eq!(recorded, pretty(&expected), "{}", expected_path.display());
    }
    println!("{built} session scripts built and {failed} failed as recorded");
    assert!(built >= 15, "only {built} scripts built");
}

/// A script's batches do not depend on what ran before it in the process.
#[test]
fn a_script_run_twice_writes_the_same_bytes() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    for (_, script) in corpus_scripts(&corpus).iter().take(8) {
        assert_eq!(run(&corpus, script), run(&corpus, script));
    }
}
