//! The NX IR conformance corpus, from the emitter's side.
//!
//! <para>`specs/ir-conformance` holds NX programs with the images the emitter produces for them,
//! the explained text of each image, the values the Rust IR runtime evaluates their entrypoints to,
//! what it renders and emits when a host drives their component lifecycles, and what each
//! evaluation costs in operations. An entrypoint may name arguments to be evaluated with, as a
//! *case*. A case may be marked as one that fails, and then the code and the argument of the
//! Rust IR runtime's diagnostic are recorded in place of a result. These tests pin the images
//! byte for byte, keep the explained text, the expected results, the recorded diagnostics, the
//! operation counts, the input sizes and the origins reports in step, check that the corpus
//! covers every kind the schema defines, and hold the size budget. Set
//! `NX_UPDATE_CORPUS=1` to rewrite the expected files after an intended change, then review the
//! diff of the explained text.</para>

use crate::support::{eval_program_artifact_function, EvalResult};
use nx_api::{
    build_workspace_program_artifact, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use nx_codegen::NxIrEmitOptions;
use nx_codegen::{build_codegen_program, build_nx_ir_artifacts};
use nx_ir::{explain_nx_ir, explain_nx_ir_image};
use nx_ir::{kinds, write_nx_ir_image, NxIrArtifact, NxIrImage};
use nx_ir_runtime::{
    ComponentInit, Environment, LinkOptions, NxIrRuntimeError, OriginEntry, Origins,
    PreparedModule, Program, RuntimeOptions, Usage,
};
use nx_value::NxValue;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SIZE_BUDGET: f64 = 6.0;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProgramManifest {
    entry: String,
    #[serde(default)]
    implicit_imports: Vec<String>,
    #[serde(default)]
    versions: BTreeMap<String, String>,
    emit: Vec<String>,
    entrypoints: Vec<Entrypoint>,
    #[serde(default)]
    lifecycles: Vec<Lifecycle>,
    /// Whether `operations.json` also records, for each entrypoint, where budgets below its count
    /// stop it.
    #[serde(default)]
    record_failures: bool,
    /// Whether `operations.json` also records the input size of each case and of each lifecycle's
    /// initialization and batches.
    #[serde(default)]
    record_input_sizes: bool,
}

/// A function to evaluate. With `arguments` it is a *case*: the canonical values to pass by
/// position, under a name that keeps two cases of one function apart. The two go together. A case
/// with `fails` is one every runtime fails alike: its diagnostic is recorded, and no result, count
/// or input size.
#[derive(Debug, Deserialize)]
struct Entrypoint {
    module: String,
    function: String,
    #[serde(default)]
    arguments: Option<Vec<Value>>,
    #[serde(default)]
    case: Option<String>,
    #[serde(default)]
    fails: bool,
    /// The root environment values a case is evaluated with, by the name a host gives them.
    #[serde(default)]
    environment: Option<BTreeMap<String, Value>>,
}

impl Entrypoint {
    /// `options` with the case's root environment values, when it names any.
    fn options(&self, options: &RuntimeOptions) -> RuntimeOptions {
        let mut options = options.clone();
        if let Some(environment) = &self.environment {
            assert!(
                self.case.is_some(),
                "an entrypoint with an environment must be a case"
            );
            options.environment = Environment::root(
                environment
                    .iter()
                    .map(|(name, value)| (name.clone(), nx_value(value))),
            );
        }
        options
    }

    /// The key results, counts and failures are kept under: `identity::function`, and
    /// `identity::function#case` for a case.
    fn key(&self) -> String {
        match &self.case {
            Some(case) => format!("{}::{}#{case}", self.module, self.function),
            None => format!("{}::{}", self.module, self.function),
        }
    }

    /// The arguments of a case as the Rust runtime takes them; none for an entrypoint without.
    fn arguments(&self) -> Vec<NxValue> {
        self.arguments.iter().flatten().map(nx_value).collect()
    }
}

/// A component to initialize and the batches to dispatch against it, in order, written as a host
/// would send them: handler tokens are literal, since the token scheme is deterministic and the
/// literal is itself the claim a runtime is checked against.
#[derive(Debug, Deserialize)]
struct Lifecycle {
    module: String,
    component: String,
    #[serde(default)]
    props: BTreeMap<String, Value>,
    batches: Vec<Vec<Value>>,
}

pub(crate) struct CorpusProgram {
    pub(crate) name: String,
    dir: PathBuf,
    manifest: ProgramManifest,
    sources: BTreeMap<String, String>,
    artifact: ProgramArtifact,
}

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance")
}

fn updating() -> bool {
    std::env::var_os("NX_UPDATE_CORPUS").is_some()
}

/// The source of a standard library module, such as `@nx/design/tokens.nx`.
fn standard_library_module_source(identity: &str) -> Option<&'static str> {
    let library = nx_api::standard_library_for_module(identity)?;
    let rest = &identity[library.root.len() + 1..];
    library
        .modules
        .iter()
        .find(|module| module.identity == rest)
        .map(|module| module.source)
}

fn collect_sources(dir: &Path, prefix: &str, sources: &mut BTreeMap<String, String>) {
    let mut entries = fs::read_dir(dir)
        .expect("corpus program directory")
        .map(|entry| entry.expect("directory entry").path())
        .collect::<Vec<_>>();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "expected" {
                collect_sources(&path, &format!("{prefix}{name}/"), sources);
            }
        } else if name.ends_with(".nx") {
            let source = fs::read_to_string(&path).expect("corpus source");
            sources.insert(format!("{prefix}{name}"), source);
        }
    }
}

pub(crate) fn load_programs() -> Vec<CorpusProgram> {
    let root = corpus_root();
    let mut dirs = fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("corpus root {}: {error}", root.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    dirs.sort();
    assert!(
        !dirs.is_empty(),
        "the corpus at {} has no programs",
        root.display()
    );

    dirs.into_iter()
        .map(|dir| {
            let name = dir.file_name().unwrap().to_string_lossy().to_string();
            let manifest: ProgramManifest = serde_json::from_str(
                &fs::read_to_string(dir.join("program.json"))
                    .unwrap_or_else(|error| panic!("{name}/program.json: {error}")),
            )
            .unwrap_or_else(|error| panic!("{name}/program.json: {error}"));
            for entrypoint in &manifest.entrypoints {
                assert_eq!(
                    entrypoint.arguments.is_some(),
                    entrypoint.case.is_some(),
                    "corpus program '{name}' entrypoint {}::{}: `arguments` and `case` go together: an entrypoint with arguments needs a case name, and one without has none",
                    entrypoint.module,
                    entrypoint.function
                );
                assert!(
                    !entrypoint.fails || entrypoint.arguments.is_some(),
                    "corpus program '{name}' entrypoint {}::{}: only a case, an entrypoint with arguments, is marked `fails`",
                    entrypoint.module,
                    entrypoint.function
                );
            }
            let mut sources = BTreeMap::new();
            collect_sources(&dir, "", &mut sources);
            let artifact = build(&name, &manifest, &sources);
            CorpusProgram {
                name,
                dir,
                manifest,
                sources,
                artifact,
            }
        })
        .collect()
}

fn build(
    name: &str,
    manifest: &ProgramManifest,
    sources: &BTreeMap<String, String>,
) -> ProgramArtifact {
    let modules = sources
        .iter()
        .map(|(identity, source)| {
            let module = NxWorkspaceModule::from_source(identity.clone(), source.clone())
                .expect("workspace module");
            match manifest.versions.get(identity) {
                Some(version) => module.with_version(version.clone()),
                None => module,
            }
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let build_context =
        ProgramBuildContext::empty().with_implicit_imports(&manifest.implicit_imports);
    build_workspace_program_artifact(&workspace, &manifest.entry, &build_context).unwrap_or_else(
        |diagnostics| {
            panic!("corpus program '{name}' does not build: {diagnostics:#?}\n{sources:#?}")
        },
    )
}

pub(crate) fn emit(program: &CorpusProgram, debug: bool) -> Vec<NxIrArtifact> {
    let codegen = build_codegen_program(&program.artifact).unwrap_or_else(|error| {
        panic!("corpus program '{}': {:?}", program.name, error.diagnostics)
    });
    build_nx_ir_artifacts(
        &codegen,
        &NxIrEmitOptions {
            modules: Some(program.manifest.emit.clone()),
            debug,
        },
    )
    .unwrap_or_else(|error| panic!("corpus program '{}': {:?}", program.name, error.diagnostics))
}

/// `expected/<identity>.nxir` or `.stripped.nxir`, with `/` in the identity written `__`.
fn expected_path(program: &CorpusProgram, identity: &str, debug: bool) -> PathBuf {
    let suffix = if debug { ".nxir" } else { ".stripped.nxir" };
    program
        .dir
        .join("expected")
        .join(format!("{}{suffix}", identity.replace('/', "__")))
}

/// The explained text beside an image: `<image>.txt`.
fn explained_path(image: &Path) -> PathBuf {
    let mut name = image.file_name().unwrap().to_os_string();
    name.push(".txt");
    image.with_file_name(name)
}

/// The first lines on which two explained artifacts differ, for a failure message a person can
/// act on without reading the tables.
fn explained_difference(expected: &str, actual: &str) -> String {
    let expected_lines = expected.lines().collect::<Vec<_>>();
    let actual_lines = actual.lines().collect::<Vec<_>>();
    let mut report = String::new();
    let mut shown = 0;
    for index in 0..expected_lines.len().max(actual_lines.len()) {
        let left = expected_lines.get(index).copied().unwrap_or("<end>");
        let right = actual_lines.get(index).copied().unwrap_or("<end>");
        if left != right {
            report.push_str(&format!(
                "  line {}:\n    expected: {left}\n    actual:   {right}\n",
                index + 1
            ));
            shown += 1;
            if shown == 10 {
                report.push_str("  ...\n");
                break;
            }
        }
    }
    if report.is_empty() {
        report.push_str("  (the explained text is identical; the difference is in the tables or the debug section)\n");
    }
    report
}

fn write_expected(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).expect("expected directory");
    fs::write(path, content).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}

/// The corpus's images: every program's artifacts with and without debug data, each with the path
/// its expected image lives at.
fn corpus_images() -> Vec<(String, PathBuf, NxIrArtifact, Vec<u8>)> {
    let mut images = Vec::new();
    for program in load_programs() {
        for debug in [false, true] {
            for artifact in emit(&program, debug) {
                let identity = artifact.modules[0].identity.clone();
                let path = expected_path(&program, &identity, debug);
                let bytes = write_nx_ir_image(&artifact).expect("image");
                let label = format!(
                    "{} ({identity}{})",
                    program.name,
                    if debug { ", with debug" } else { "" }
                );
                images.push((label, path, artifact, bytes));
            }
        }
    }
    images
}

#[test]
fn corpus_artifacts_are_pinned() {
    let mut failures = Vec::new();
    for (label, path, artifact, actual) in corpus_images() {
        let explained_actual = explain_nx_ir(&artifact).expect("explain");
        if updating() {
            write_expected(&path, &actual);
            write_expected(&explained_path(&path), explained_actual.as_bytes());
            continue;
        }
        let expected = match fs::read(&path) {
            Ok(expected) => expected,
            Err(_) => {
                failures.push(format!(
                    "{label}: no expected artifact at {} (run with NX_UPDATE_CORPUS=1 to create it)",
                    path.display()
                ));
                continue;
            }
        };
        if expected != actual {
            let explained_expected = explain_nx_ir_image(&expected)
                .unwrap_or_else(|error| format!("<the expected image does not open: {error}>"));
            failures.push(format!(
                "{label} differs from {}:\n{}",
                path.display(),
                explained_difference(&explained_expected, &explained_actual)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "corpus artifacts changed:\n{}",
        failures.join("\n")
    );
}

/// The committed text beside each image is the explanation of that image, so a reviewer reading
/// the text reads what the bytes say.
#[test]
fn corpus_explained_text_matches_the_committed_images() {
    if updating() {
        return;
    }
    let mut failures = Vec::new();
    for (label, path, _, _) in corpus_images() {
        let Ok(image) = fs::read(&path) else {
            continue;
        };
        let text_path = explained_path(&path);
        let expected = fs::read_to_string(&text_path).unwrap_or_default();
        let actual = explain_nx_ir_image(&image)
            .unwrap_or_else(|error| panic!("{label}: the committed image does not open: {error}"));
        if expected != actual {
            failures.push(format!(
                "{label}: {} is not the explanation of {}:\n{}",
                text_path.display(),
                path.display(),
                explained_difference(&expected, &actual)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "corpus explained text is stale (run with NX_UPDATE_CORPUS=1):\n{}",
        failures.join("\n")
    );
}

/// Every committed image opens, and reads back as the model the emitter produces for it.
#[test]
fn corpus_images_read_back_as_their_models() {
    for (label, _, artifact, bytes) in corpus_images() {
        let image = NxIrImage::open(&bytes).unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(image.to_artifact(), artifact, "{label}");
    }
}

/// The interpreter's JSON with every integer outside JavaScript's safe range spelled as the
/// runtime's `nx.int` wrapper, which is the canonical form `docs/nx-ir-format.md` gives such a
/// value: a JSON reader that parses the bare digits loses them.
fn canonical_json(value: Value) -> Value {
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
    match value {
        Value::Number(number) => match number.as_i64() {
            Some(int) if !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&int) => {
                serde_json::json!({ "$type": "nx.int", "value": int.to_string() })
            }
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(canonical_json).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key, canonical_json(value)))
                .collect(),
        ),
        other => other,
    }
}

fn canonical_nx_value(value: &NxValue) -> Value {
    canonical_json(
        serde_json::from_str(&value.to_json_string().expect("json")).expect("json value"),
    )
}

fn nx_value(value: &Value) -> NxValue {
    serde_json::from_value(value.clone()).expect("an NxValue")
}

/// Runs one lifecycle through `nx-api` and records what a runtime must reproduce: the rendered
/// output of initialization and, per batch, the rendered output and the effects. State is not
/// recorded, since `nx-api` returns it only inside an opaque snapshot; the rendered output
/// reflects it.
fn run_lifecycle(program: &CorpusProgram, lifecycle: &Lifecycle) -> Value {
    assert_eq!(
        lifecycle.module, program.manifest.entry,
        "corpus program '{}': a lifecycle's component is reached through the entry module",
        program.name
    );
    let linked =
        crate::support::link(&program.artifact, &lifecycle.module).expect("lifecycle links");
    let props = lifecycle
        .props
        .iter()
        .map(|(k, v)| (k.clone(), nx_value(v)))
        .collect();
    let initialized = linked
        .initialize_component(
            &lifecycle.component,
            &props,
            &ComponentInit::default(),
            &RuntimeOptions::default(),
        )
        .expect("initializes");
    let mut snapshot = initialized.instance;
    let mut batches = Vec::with_capacity(lifecycle.batches.len());
    for (index, batch) in lifecycle.batches.iter().enumerate() {
        let entries = batch.iter().map(nx_value).collect::<Vec<_>>();
        let dispatched = linked
            .dispatch_component_actions(&snapshot, &entries, &RuntimeOptions::default())
            .unwrap_or_else(|error| panic!("batch {index}: {error}"));
        batches.push(serde_json::json!({
            "rendered": canonical_nx_value(&dispatched.rendered),
            "effects": dispatched.effects.iter().map(canonical_nx_value).collect::<Vec<_>>(),
        }));
        snapshot = dispatched.instance;
    }
    serde_json::json!({
        "initial": canonical_nx_value(&initialized.rendered),
        "batches": batches,
    })
}

/// What a case marked as one that fails is recorded with: the code of the Rust IR runtime's
/// diagnostic and the argument it names, the member left out when it names none.
fn diagnostic_record(error: &NxIrRuntimeError) -> Value {
    let [diagnostic] = error.diagnostics.as_slice() else {
        panic!("a failed call has one diagnostic, got {error}");
    };
    let mut record = serde_json::json!({ "code": diagnostic.code });
    if let Some(argument) = &diagnostic.argument {
        record["argument"] = argument.as_str().into();
    }
    record
}

/// The recorded results are the interpreter's for every entrypoint and lifecycle. A case, an
/// entrypoint with arguments, is the exception: the interpreter's source evaluation takes no
/// arguments, so a case is not compared with it, and its result is recorded from the Rust IR
/// runtime, as the operation counts are. A case marked as one that fails has a diagnostic in
/// `diagnostics.json` and no result; a case fails only where its program says so, so that
/// regenerating never turns a result into a recorded failure, or a failure into a result.
#[test]
fn corpus_results_match_the_rust_ir_runtime() {
    let mut failures = Vec::new();
    for program in load_programs() {
        let mut results = BTreeMap::new();
        let mut diagnostics = BTreeMap::new();
        let mut modules = None;
        for entrypoint in &program.manifest.entrypoints {
            let key = entrypoint.key();
            assert!(
                !results.contains_key(&key),
                "corpus program '{}' records {key} twice",
                program.name
            );
            if entrypoint.arguments.is_some() {
                let modules = modules.get_or_insert_with(|| prepared_modules(&program, true));
                let outcome = linked_program(modules, &entrypoint.module).evaluate_function(
                    &entrypoint.function,
                    &entrypoint.arguments(),
                    &entrypoint.options(&RuntimeOptions::default()),
                );
                match (outcome, entrypoint.fails) {
                    (Ok(value), false) => {
                        results.insert(key, canonical_nx_value(&value));
                    }
                    (Err(error), true) => {
                        diagnostics.insert(key, diagnostic_record(&error));
                    }
                    (Err(error), false) => panic!(
                        "corpus program '{}' case {key} fails in the Rust runtime and is not marked `fails`: {error}",
                        program.name
                    ),
                    (Ok(_), true) => panic!(
                        "corpus program '{}' case {key} is marked `fails` and succeeds in the Rust runtime",
                        program.name
                    ),
                }
                continue;
            }
            let value = match eval_program_artifact_function(
                &program.artifact,
                &entrypoint.module,
                &entrypoint.function,
            ) {
                EvalResult::Ok(value) => value,
                EvalResult::Err(diagnostics) => panic!(
                    "corpus program '{}' entrypoint {}::{} failed: {diagnostics:#?}",
                    program.name, entrypoint.module, entrypoint.function
                ),
            };
            results.insert(key, canonical_nx_value(&value));
        }
        for lifecycle in &program.manifest.lifecycles {
            let key = format!("{}::{}", lifecycle.module, lifecycle.component);
            assert!(
                !results.contains_key(&key),
                "corpus program '{}' records {key} twice",
                program.name
            );
            results.insert(key, run_lifecycle(&program, lifecycle));
        }
        // A program with no case that fails has no `diagnostics.json`.
        let recorded = [
            ("results.json", Some(&results)),
            (
                "diagnostics.json",
                Some(&diagnostics).filter(|diagnostics| !diagnostics.is_empty()),
            ),
        ];
        for (file, content) in recorded {
            let path = program.dir.join("expected").join(file);
            let actual = content.map_or(String::new(), |content| {
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(content).expect("results")
                )
            });
            if updating() {
                if content.is_some() {
                    write_expected(&path, actual.as_bytes());
                } else if path.exists() {
                    fs::remove_file(&path)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                }
                continue;
            }
            let expected = fs::read_to_string(&path).unwrap_or_default();
            if expected != actual {
                failures.push(format!(
                    "{}: what the program evaluates to differs from {}:\n{}",
                    program.name,
                    path.display(),
                    explained_difference(&expected, &actual)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "corpus results changed:\n{}",
        failures.join("\n")
    );
}

/// A program's images as the Rust runtime prepares them, by identity.
fn prepared_modules(program: &CorpusProgram, debug: bool) -> BTreeMap<String, PreparedModule> {
    emit(program, debug)
        .into_iter()
        .map(|artifact| {
            let identity = artifact.modules[0].identity.clone();
            let bytes = write_nx_ir_image(&artifact).expect("image");
            let module = PreparedModule::prepare(bytes)
                .unwrap_or_else(|error| panic!("{}/{identity}: {error}", program.name));
            (identity, module)
        })
        .collect()
}

/// Links the program whose entry is `entry`. Only the program's own modules are supplied; an image
/// that names the prelude links the runtime's built-in one.
fn linked_program(modules: &BTreeMap<String, PreparedModule>, entry: &str) -> Program {
    Program::link(
        &modules[entry],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .unwrap_or_else(|error| panic!("{entry}: {error}"))
}

fn budget(operations: u64) -> RuntimeOptions {
    RuntimeOptions {
        max_operations: Some(operations),
        ..RuntimeOptions::default()
    }
}

/// A budget and an input limit no corpus evaluation reaches: what a host sets to read what a call
/// used and limit nothing.
const AMPLE: u64 = 1 << 40;

/// What an evaluation costs and how large its input is, read from the runtime's usage report in
/// one evaluation: its operation count, which is the least budget it succeeds under, and its
/// input size. An evaluation that fails fails the test. The runtimes' corpus tests then check each
/// recorded number from both sides, at the number and at one less.
fn measure<T>(
    label: &str,
    run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>,
) -> (u64, u64) {
    let usage = Arc::new(Usage::new());
    let options = RuntimeOptions {
        max_operations: Some(AMPLE),
        max_input_size: Some(AMPLE),
        usage: Some(Arc::clone(&usage)),
        ..RuntimeOptions::default()
    };
    if let Err(error) = run(&options) {
        panic!("{label} fails in the Rust runtime: {error}");
    }
    match (usage.operations(), usage.input_size()) {
        (Some(operations), Some(input_size)) => (operations, input_size),
        other => panic!("{label}: the usage report holds {other:?}"),
    }
}

/// Where a budget below an evaluation's count stops it: the declaration and the span of the node
/// whose charge exhausted it.
fn failure_record<T>(
    label: &str,
    operations: u64,
    run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>,
) -> Value {
    let Err(error) = run(&budget(operations)) else {
        panic!("{label} succeeds under a budget of {operations}, below its count");
    };
    let diagnostic = &error.diagnostics[0];
    assert_eq!(
        diagnostic.limit.map(|limit| limit.name),
        Some("maxOperations"),
        "{label}: {error}"
    );
    let mut record = serde_json::json!({
        "budget": operations,
        "declaration": diagnostic.declaration,
    });
    if let Some(source) = &diagnostic.source {
        record["source"] = serde_json::json!({
            "identity": source.identity,
            "start": source.start,
            "end": source.end,
        });
    }
    record
}

/// What every evaluation of a program costs in the Rust runtime: each entrypoint's count, keyed as
/// `results.json` keys it, and for each lifecycle the count of initialization and of each batch.
/// A program that records failures also gets, per entrypoint, where half its count and one less
/// than its count stop it; one that records input sizes, the input size of each case and of each
/// lifecycle's initialization and batches. A case marked as one that fails has none of these:
/// they say what a call that succeeds costs.
fn measure_operations(program: &CorpusProgram) -> Value {
    let modules = prepared_modules(program, true);
    let mut counts = serde_json::Map::new();
    let mut failures = serde_json::Map::new();
    let mut input_sizes = serde_json::Map::new();
    for entrypoint in program
        .manifest
        .entrypoints
        .iter()
        .filter(|entrypoint| !entrypoint.fails)
    {
        let key = entrypoint.key();
        let label = format!("corpus program '{}' entrypoint {key}", program.name);
        let linked = linked_program(&modules, &entrypoint.module);
        let arguments = entrypoint.arguments();
        let run = |options: &RuntimeOptions| {
            linked.evaluate_function(
                &entrypoint.function,
                &arguments,
                &entrypoint.options(options),
            )
        };
        let (operations, input_size) = measure(&label, run);
        counts.insert(key.clone(), operations.into());
        if entrypoint.arguments.is_some() {
            input_sizes.insert(key.clone(), input_size.into());
        }
        if program.manifest.record_failures && operations > 0 {
            let budgets = BTreeSet::from([operations / 2, operations - 1]);
            failures.insert(
                key,
                budgets
                    .into_iter()
                    .map(|budget| failure_record(&label, budget, run))
                    .collect(),
            );
        }
    }
    for lifecycle in &program.manifest.lifecycles {
        let key = format!("{}::{}", lifecycle.module, lifecycle.component);
        let label = format!("corpus program '{}' lifecycle {key}", program.name);
        let linked = linked_program(&modules, &lifecycle.module);
        let props = lifecycle
            .props
            .iter()
            .map(|(name, value)| (name.clone(), nx_value(value)))
            .collect::<BTreeMap<_, _>>();
        let initialize = |options: &RuntimeOptions| {
            linked.initialize_component(
                &lifecycle.component,
                &props,
                &ComponentInit::default(),
                options,
            )
        };
        let (initial, initial_size) = measure(&label, initialize);
        let mut instance = initialize(&RuntimeOptions::default())
            .expect("initializes")
            .instance;
        let mut batches = Vec::with_capacity(lifecycle.batches.len());
        let mut batch_sizes = Vec::with_capacity(lifecycle.batches.len());
        for (index, batch) in lifecycle.batches.iter().enumerate() {
            let entries = batch.iter().map(nx_value).collect::<Vec<_>>();
            let dispatch = |options: &RuntimeOptions| {
                linked.dispatch_component_actions(&instance, &entries, options)
            };
            let (operations, input_size) = measure(&format!("{label} batch {index}"), dispatch);
            batches.push(operations);
            batch_sizes.push(input_size);
            instance = dispatch(&RuntimeOptions::default())
                .expect("dispatches")
                .instance;
        }
        input_sizes.insert(
            key.clone(),
            serde_json::json!({ "initial": initial_size, "batches": batch_sizes }),
        );
        counts.insert(
            key,
            serde_json::json!({ "initial": initial, "batches": batches }),
        );
    }
    let mut operations = serde_json::json!({ "counts": counts });
    if !failures.is_empty() {
        operations["failures"] = Value::Object(failures);
    }
    if program.manifest.record_input_sizes {
        operations["inputSizes"] = Value::Object(input_sizes);
    }
    operations
}

/// The numbers of two `operations.json` files that differ, each named by its program and key, so a
/// failure says which evaluation's count moved.
fn operation_differences(program: &str, expected: &Value, actual: &Value) -> Vec<String> {
    let mut differences = Vec::new();
    let mut walk = |path: String, expected: Option<&Value>, actual: Option<&Value>| {
        if expected != actual {
            differences.push(format!(
                "{program}: {path}: recorded {}, the Rust runtime gives {}",
                expected.map_or("nothing".to_string(), Value::to_string),
                actual.map_or("nothing".to_string(), Value::to_string)
            ));
        }
    };
    for section in ["counts", "failures", "inputSizes"] {
        let keys = [expected, actual]
            .iter()
            .filter_map(|file| file.get(section).and_then(Value::as_object))
            .flat_map(|entries| entries.keys().cloned())
            .collect::<BTreeSet<_>>();
        for key in keys {
            walk(
                format!("{section} {key}"),
                expected.get(section).and_then(|entries| entries.get(&key)),
                actual.get(section).and_then(|entries| entries.get(&key)),
            );
        }
    }
    differences
}

/// Every corpus evaluation's operation count, the recorded failures and the recorded input sizes
/// are what the Rust runtime computes; regeneration writes them.
#[test]
fn corpus_operation_counts_match_the_rust_runtime() {
    let mut failures = Vec::new();
    for program in load_programs() {
        let actual = measure_operations(&program);
        let path = program.dir.join("expected").join("operations.json");
        if updating() {
            let text = format!(
                "{}\n",
                serde_json::to_string_pretty(&actual).expect("operations")
            );
            write_expected(&path, text.as_bytes());
            continue;
        }
        let expected = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .unwrap_or(Value::Null);
        failures.extend(operation_differences(&program.name, &expected, &actual));
    }
    assert!(
        failures.is_empty(),
        "corpus operation counts or input sizes changed (run with NX_UPDATE_CORPUS=1 after an intended change):\n{}",
        failures.join("\n")
    );
}

/// What a call's origins report holds, in the form `origins.json` records it.
fn origin_entries(entries: &[OriginEntry]) -> Value {
    entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "path": entry.path,
                "module": entry.source.identity,
                "start": entry.source.start,
                "end": entry.source.end,
            })
        })
        .collect()
}

/// What the Rust runtime's origins report gives for each evaluation of a program, from the images
/// with their debug sections: each entrypoint's entries, keyed as `results.json` keys it, and for
/// each lifecycle the entries of initialization and of each batch. A case marked as one that fails
/// has none: its report is empty.
fn report_origins(program: &CorpusProgram) -> Value {
    let modules = prepared_modules(program, true);
    let origins = Arc::new(Origins::new());
    let options = RuntimeOptions {
        origins: Some(Arc::clone(&origins)),
        ..RuntimeOptions::default()
    };
    let mut reports = serde_json::Map::new();
    for entrypoint in program
        .manifest
        .entrypoints
        .iter()
        .filter(|entrypoint| !entrypoint.fails)
    {
        let key = entrypoint.key();
        linked_program(&modules, &entrypoint.module)
            .evaluate_function(
                &entrypoint.function,
                &entrypoint.arguments(),
                &entrypoint.options(&options),
            )
            .unwrap_or_else(|error| {
                panic!(
                    "corpus program '{}' entrypoint {key} fails with an origins report: {error}",
                    program.name
                )
            });
        reports.insert(key, origin_entries(&origins.entries()));
    }
    for lifecycle in &program.manifest.lifecycles {
        let key = format!("{}::{}", lifecycle.module, lifecycle.component);
        let label = format!("corpus program '{}' lifecycle {key}", program.name);
        let linked = linked_program(&modules, &lifecycle.module);
        let props = lifecycle
            .props
            .iter()
            .map(|(name, value)| (name.clone(), nx_value(value)))
            .collect::<BTreeMap<_, _>>();
        let mut instance = linked
            .initialize_component(
                &lifecycle.component,
                &props,
                &ComponentInit::default(),
                &options,
            )
            .unwrap_or_else(|error| panic!("{label} fails with an origins report: {error}"))
            .instance;
        let initial = origin_entries(&origins.entries());
        let mut batches = Vec::with_capacity(lifecycle.batches.len());
        for (index, batch) in lifecycle.batches.iter().enumerate() {
            let entries = batch.iter().map(nx_value).collect::<Vec<_>>();
            instance = linked
                .dispatch_component_actions(&instance, &entries, &options)
                .unwrap_or_else(|error| {
                    panic!("{label} batch {index} fails with an origins report: {error}")
                })
                .instance;
            batches.push(origin_entries(&origins.entries()));
        }
        reports.insert(
            key,
            serde_json::json!({ "initial": initial, "batches": batches }),
        );
    }
    Value::Object(reports)
}

/// `origins.json` as it is written: indented, with each entry on one line, so that a diff names
/// the entries that moved.
fn origins_text(value: &Value) -> String {
    fn write(value: &Value, indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent + 1);
        match value {
            Value::Object(fields) if !fields.contains_key("path") && !fields.is_empty() => {
                out.push_str("{\n");
                for (index, (key, item)) in fields.iter().enumerate() {
                    out.push_str(&pad);
                    out.push_str(&serde_json::to_string(key).expect("key"));
                    out.push_str(": ");
                    write(item, indent + 1, out);
                    out.push_str(if index + 1 < fields.len() {
                        ",\n"
                    } else {
                        "\n"
                    });
                }
                out.push_str(&"  ".repeat(indent));
                out.push('}');
            }
            Value::Array(items) if !items.is_empty() => {
                out.push_str("[\n");
                for (index, item) in items.iter().enumerate() {
                    out.push_str(&pad);
                    write(item, indent + 1, out);
                    out.push_str(if index + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            // An entry, with its members in the order the report names them.
            Value::Object(entry) => {
                let member = |name: &str| serde_json::to_string(&entry[name]).expect("member");
                out.push_str(&format!(
                    "{{\"path\": {}, \"module\": {}, \"start\": {}, \"end\": {}}}",
                    member("path"),
                    member("module"),
                    member("start"),
                    member("end")
                ));
            }
            other => out.push_str(&serde_json::to_string(other).expect("origins")),
        }
    }
    let mut out = String::new();
    write(value, 0, &mut out);
    out.push('\n');
    out
}

/// Every corpus evaluation's origins report is what the Rust runtime gives; regeneration writes
/// them. Both runtimes' corpus tests then hold their own reports to these, which is what shows
/// that the two report the same origins.
#[test]
fn corpus_origins_match_the_rust_runtime() {
    let mut failures = Vec::new();
    for program in load_programs() {
        let actual = origins_text(&report_origins(&program));
        let path = program.dir.join("expected").join("origins.json");
        if updating() {
            write_expected(&path, actual.as_bytes());
            continue;
        }
        let expected = fs::read_to_string(&path).unwrap_or_default();
        if expected != actual {
            failures.push(format!(
                "{}: the origins the Rust runtime reports differ from {}:\n{}",
                program.name,
                path.display(),
                explained_difference(&expected, &actual)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "corpus origins changed (run with NX_UPDATE_CORPUS=1 after an intended change):\n{}",
        failures.join("\n")
    );
}

/// The `(module, start, end)` of every entry `report` holds, at any depth.
fn origin_spans(report: &Value, spans: &mut BTreeSet<(String, usize, usize)>) {
    match report {
        Value::Array(items) => items.iter().for_each(|item| origin_spans(item, spans)),
        Value::Object(fields) => {
            match (fields.get("module"), fields.get("start"), fields.get("end")) {
                (Some(Value::String(module)), Some(start), Some(end)) => {
                    let offset = |value: &Value| value.as_u64().expect("a byte offset") as usize;
                    spans.insert((module.clone(), offset(start), offset(end)));
                }
                _ => fields.values().for_each(|item| origin_spans(item, spans)),
            }
        }
        _ => {}
    }
}

/// Every origin recorded in the corpus is the byte range of a node of its module's syntax tree,
/// which the source tree's nodes carry, so a tool finds it by module and offsets: exactly one
/// element node for a record an element constructed, and an expression node that is no element
/// for a range or a record `apply`, `merge` or `diff` built.
#[test]
fn corpus_origins_are_the_byte_ranges_of_syntax_nodes() {
    use nx_syntax::{parse_str, SyntaxKind, SyntaxNode};

    fn matching<'tree>(node: SyntaxNode<'tree>, span: (usize, usize), out: &mut Vec<SyntaxKind>) {
        if node.start_byte() <= span.0 && span.1 <= node.end_byte() {
            if (node.start_byte(), node.end_byte()) == span {
                out.push(node.kind());
            }
            for child in node.children() {
                matching(child, span, out);
            }
        }
    }

    let mut failures = Vec::new();
    let mut checked = 0;
    for program in load_programs() {
        let path = program.dir.join("expected").join("origins.json");
        let report: Value = serde_json::from_str(&fs::read_to_string(&path).expect("origins.json"))
            .expect("origins.json is JSON");
        let mut spans = BTreeSet::new();
        origin_spans(&report, &mut spans);
        for (module, start, end) in spans {
            // An origin may lie in a standard library the program imports, whose source the
            // compiler carries rather than the program's directory.
            let source = program
                .sources
                .get(&module)
                .map(String::as_str)
                .or_else(|| standard_library_module_source(&module))
                .unwrap_or_else(|| panic!("{}: no source for {module}", program.name));
            let tree = parse_str(source, &module)
                .tree
                .expect("a corpus module parses");
            let mut kinds = Vec::new();
            matching(tree.root(), (start, end), &mut kinds);
            let elements = kinds
                .iter()
                .filter(|kind| {
                    matches!(
                        kind,
                        SyntaxKind::ELEMENT
                            | SyntaxKind::SELF_CLOSING_ELEMENT
                            | SyntaxKind::TEXT_CHILD_ELEMENT
                    )
                })
                .count();
            let text = &source[start..end];
            let expected = usize::from(text.starts_with('<'));
            if kinds.is_empty() || elements != expected {
                failures.push(format!(
                    "{} {module} {start}..{end} `{text}`: nodes of that range are {kinds:?}",
                    program.name
                ));
            }
            checked += 1;
        }
    }
    assert!(checked > 0, "the corpus records no origins");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The kinds an artifact uses, by table.
fn coverage_of(artifact: &NxIrArtifact) -> BTreeMap<&'static str, BTreeSet<String>> {
    let mut coverage: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    let mut note = |table: &'static str, names: &[(i64, &'static str)], kind: i64| {
        let name = kinds::name(names, kind)
            .map(str::to_string)
            .unwrap_or_else(|| panic!("{table} kind {kind} is not one the schema assigns"));
        coverage.entry(table).or_default().insert(name);
    };
    let first = |entry: &nx_ir::IrItem, position: usize| -> i64 {
        entry
            .as_list()
            .and_then(|items| items.get(position))
            .and_then(|item| item.as_int())
            .unwrap_or(-1)
    };
    for node in &artifact.nodes {
        let kind = first(node, 0);
        note("nodes", kinds::node::NAMES, kind);
        if kind == kinds::node::BINARY {
            note("binaryOperators", kinds::binary::NAMES, first(node, 1));
        }
        if kind == kinds::node::UNARY {
            note("unaryOperators", kinds::unary::NAMES, first(node, 1));
        }
        if kind == kinds::node::INTRINSIC {
            note("intrinsics", kinds::intrinsic::NAMES, first(node, 1));
        }
        if kind == kinds::node::STANDARD_MATH {
            note(
                "mathOperations",
                kinds::standard_math::NAMES,
                first(node, 1),
            );
        }
    }
    for ty in &artifact.types {
        note("types", kinds::ty::NAMES, first(ty, 0));
    }
    for constant in &artifact.constants {
        note("constants", kinds::constant::NAMES, first(constant, 0));
    }
    for declaration in &artifact.declarations {
        note(
            "declarations",
            kinds::declaration::NAMES,
            first(declaration, 0),
        );
    }
    coverage
}

#[test]
fn corpus_covers_every_kind() {
    let tables: [(&str, &[(i64, &str)]); 8] = [
        ("nodes", kinds::node::NAMES),
        ("types", kinds::ty::NAMES),
        ("constants", kinds::constant::NAMES),
        ("declarations", kinds::declaration::NAMES),
        ("binaryOperators", kinds::binary::NAMES),
        ("unaryOperators", kinds::unary::NAMES),
        ("intrinsics", kinds::intrinsic::NAMES),
        ("mathOperations", kinds::standard_math::NAMES),
    ];
    let mut coverage: BTreeMap<&str, BTreeMap<String, BTreeSet<String>>> = tables
        .iter()
        .map(|(table, names)| {
            (
                *table,
                names
                    .iter()
                    .map(|(_, name)| (name.to_string(), BTreeSet::new()))
                    .collect(),
            )
        })
        .collect();
    let programs = load_programs();
    for program in &programs {
        for artifact in emit(program, false) {
            for (table, names) in coverage_of(&artifact) {
                for name in names {
                    coverage
                        .get_mut(table)
                        .expect("known table")
                        .get_mut(&name)
                        .expect("known kind")
                        .insert(program.name.clone());
                }
            }
        }
    }

    let uncovered = coverage
        .iter()
        .flat_map(|(table, names)| {
            names
                .iter()
                .filter(|(_, programs)| programs.is_empty())
                .map(move |(name, _)| format!("{table}.{name}"))
        })
        .collect::<Vec<_>>();
    assert!(
        uncovered.is_empty(),
        "no corpus program covers: {}",
        uncovered.join(", ")
    );

    let manifest = serde_json::json!({
        "programs": programs.iter().map(|program| program.name.clone()).collect::<Vec<_>>(),
        "coverage": coverage,
    });
    let manifest = format!(
        "{}\n",
        serde_json::to_string_pretty(&manifest).expect("manifest")
    );
    let path = corpus_root().join("manifest.json");
    if updating() {
        write_expected(&path, manifest.as_bytes());
        return;
    }
    let expected = fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        expected,
        manifest,
        "the corpus manifest at {} is out of date; run with NX_UPDATE_CORPUS=1",
        path.display()
    );
}

#[test]
fn corpus_artifacts_fit_the_size_budget() {
    let mut over_budget = Vec::new();
    for program in load_programs() {
        for artifact in emit(&program, false) {
            let identity = artifact.modules[0].identity.clone();
            // The budget is the tables' and the module's; the templates section, which describes
            // the node table, is measured on its own (`ir-templates`).
            let image = write_nx_ir_image(&NxIrArtifact {
                templates: None,
                ..artifact.clone()
            })
            .expect("image");
            // A standard library module is not one of the workspace's files; its source is the
            // text the compiler carries, which the program artifact holds.
            let source_len = program
                .sources
                .get(&identity)
                .map(String::as_str)
                .or_else(|| program.artifact.source_text(&identity))
                .unwrap_or_else(|| panic!("{}/{identity}: no source", program.name))
                .len();
            // Runtime-provided declarations are compiler input too: count their canonical
            // descriptors alongside the source constants rather than exempting their image.
            let descriptor_len = nx_api::standard_library_for_module(&identity)
                .map(|library| {
                    library
                        .modules
                        .iter()
                        .filter(|module| {
                            format!("{}/{}", library.root, module.identity) == identity
                        })
                        .flat_map(|module| module.runtime_functions)
                        .map(|op| op.descriptor(&identity).len() + 1)
                        .sum::<usize>()
                })
                .unwrap_or(0);
            let source_len = source_len + descriptor_len;
            let ratio = image.len() as f64 / source_len as f64;
            println!(
                "{}/{}: {} bytes of IR for {} bytes of source, {ratio:.2}x",
                program.name,
                identity,
                image.len(),
                source_len
            );
            if ratio > SIZE_BUDGET {
                over_budget.push(format!("{}/{}: {ratio:.2}x", program.name, identity));
            }
        }
    }
    assert!(
        over_budget.is_empty(),
        "artifacts over the {SIZE_BUDGET}x budget: {}",
        over_budget.join(", ")
    );
}

/// Whether generated-code diagnostics refuse a construct executable source codegen does not
/// support, rather than report a failure of the emitter.
fn is_unsupported_by_source_codegen(message: &str) -> bool {
    message.contains("not supported")
}

/// Two canonical values, with numbers compared by value: generated JavaScript prints `2.0` as `2`.
///
/// <para>A function value in generated JavaScript is the JavaScript function itself, which knows
/// its name and not its module, so the harness prints it as a `Function` record without `module`
/// and it agrees with the recorded record of that name.</para>
///
/// <para>A formula in generated JavaScript is a closure holding its `module` and `locals`, which
/// the harness prints as a `Formula` record; it agrees with a recorded formula of that module and
/// those locals, whatever its `declaration`, `node` and `fingerprint`.</para>
fn canonical_values_agree(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Object(left), Value::Object(right))
            if left.get("$type").and_then(Value::as_str) == Some("Formula") =>
        {
            right.contains_key("node")
                && left.get("module") == right.get("module")
                && match (left.get("locals"), right.get("locals")) {
                    (Some(left), Some(right)) => canonical_values_agree(left, right),
                    (left, right) => left == right,
                }
        }
        (Value::Object(left), Value::Object(right))
            if left.get("$type").and_then(Value::as_str) == Some("Function")
                && !left.contains_key("module") =>
        {
            right.get("$type").and_then(Value::as_str) == Some("Function")
                && left.get("name") == right.get("name")
        }
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| canonical_values_agree(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| canonical_values_agree(value, other))
                })
        }
        _ => left == right,
    }
}

/// A generated entrypoint's result against the recorded one. A generated function is typed NX code,
/// not a host boundary: an empty `T?` result is `nxEmpty`, as its TypeScript signature says, where
/// an entry call through a runtime returns the host's `null`.
fn entry_results_agree(generated: &Value, recorded: &Value) -> bool {
    match (generated, recorded) {
        (Value::Array(items), Value::Null) => items.is_empty(),
        _ => canonical_values_agree(generated, recorded),
    }
}

/// The third engine: generated JavaScript run over every corpus entrypoint of an entry module
/// must evaluate to the result the interpreter recorded, which the IR runtime is held to as well.
///
/// <para>Executable source codegen refuses some constructs outright — matches on patterns other
/// than union cases, calls of function-typed values, action handlers — so a program it refuses and
/// an entrypoint that reaches an unsupported construct at run time are skipped, and only then.
/// Every refusal must be one of those; any other failure to generate or to run fails the test. A case, an entrypoint
/// with arguments, is not run here: its result is recorded from one IR runtime and checked in the
/// other, which is the comparison a case is for.</para>
#[test]
fn generated_javascript_agrees_with_the_recorded_results() {
    let mut failures = Vec::new();
    let mut compared = 0;
    let mut skipped = Vec::new();
    for program in load_programs() {
        let output = match nx_codegen::emit_program(
            &program.artifact,
            &nx_codegen::CodegenOptions::javascript(),
        ) {
            Ok(output) => output,
            Err(error) => {
                let unexpected = error
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| !is_unsupported_by_source_codegen(diagnostic.message()))
                    .map(|diagnostic| diagnostic.message().to_string())
                    .collect::<Vec<_>>();
                if !unexpected.is_empty() {
                    failures.push(format!(
                        "{}: JavaScript generation failed: {unexpected:?}",
                        program.name
                    ));
                }
                skipped.push(program.name.clone());
                continue;
            }
        };
        let entrypoints = program
            .manifest
            .entrypoints
            .iter()
            .filter(|entrypoint| entrypoint.module == program.manifest.entry)
            .filter(|entrypoint| entrypoint.arguments.is_none())
            .collect::<Vec<_>>();
        let dir = tempfile::TempDir::new().expect("temp dir");
        fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#)
            .expect("package file");
        for file in output.files {
            fs::write(dir.path().join(file.relative_path), file.content).expect("generated file");
        }
        let names = entrypoints
            .iter()
            .map(|entrypoint| serde_json::to_string(&entrypoint.function).expect("name"))
            .collect::<Vec<_>>()
            .join(", ");
        let script = format!(
            "const m = await import({:?});\n\
             const out = {{}};\n\
             for (const name of [{names}]) {{\n\
               try {{ out[name] = {{ ok: m[name]() }}; }}\n\
               catch (error) {{ out[name] = {{ error: String(error && error.message || error) }}; }}\n\
             }}\n\
             const plain = (value) => typeof value === 'function'\n\
               ? ('module' in value && 'locals' in value\n\
                 ? {{ $type: 'Formula', module: value.module, locals: plain(value.locals) }}\n\
                 : {{ $type: 'Function', name: value.name }})\n\
               : Array.isArray(value) ? value.map(plain)\n\
               : value !== null && typeof value === 'object'\n\
                 ? Object.fromEntries(Object.entries(value).map(([k, v]) => [k, plain(v)])) : value;\n\
             console.log(JSON.stringify(plain(out)));",
            format!("file://{}", dir.path().join("index.js").display())
        );
        let run = std::process::Command::new("node")
            .args(["--input-type=module", "--eval", &script])
            .output()
            .expect("node is required to run generated JavaScript");
        assert!(
            run.status.success(),
            "{}: node failed: {}",
            program.name,
            String::from_utf8_lossy(&run.stderr)
        );
        let actual: BTreeMap<String, Value> =
            serde_json::from_slice(&run.stdout).expect("generated results");
        let expected: BTreeMap<String, Value> = serde_json::from_str(
            &fs::read_to_string(program.dir.join("expected").join("results.json"))
                .expect("recorded results"),
        )
        .expect("recorded results");
        for entrypoint in entrypoints {
            let key = format!("{}::{}", entrypoint.module, entrypoint.function);
            let outcome = &actual[&entrypoint.function];
            match (outcome.get("ok"), outcome.get("error")) {
                (Some(value), _) => {
                    compared += 1;
                    if !entry_results_agree(value, &expected[&key]) {
                        failures.push(format!(
                            "{}: {key}: generated JavaScript gave {value}, the interpreter {}",
                            program.name, expected[&key]
                        ));
                    }
                }
                (None, Some(Value::String(message)))
                    if is_unsupported_by_source_codegen(message) =>
                {
                    skipped.push(key);
                }
                _ => failures.push(format!(
                    "{}: {key}: generated JavaScript failed: {outcome}",
                    program.name
                )),
            }
        }
    }
    println!("{compared} corpus entrypoints compared; skipped as unsupported: {skipped:?}");
    assert!(
        compared > 0,
        "no corpus entrypoint ran as generated JavaScript"
    );
    assert!(
        failures.is_empty(),
        "generated JavaScript disagrees with the corpus:\n{}",
        failures.join("\n")
    );
}

/// The type of each top-level declaration of a module, as the checker shows it.
fn declared_types(module: &nx_types::ModuleArtifact) -> BTreeMap<String, String> {
    let lowered = module.lowered_module.as_ref().expect("lowered module");
    lowered
        .items()
        .iter()
        .filter_map(|item| {
            let ty = module.type_env.lookup(item.name())?;
            Some((item.name().to_string(), ty.to_string()))
        })
        .collect()
}

/// `source` with the lines of its last declaration first, and its imports where they were.
fn with_declarations_reversed(source: &str, module: &nx_types::ModuleArtifact) -> String {
    let lowered = module.lowered_module.as_ref().expect("lowered module");
    let within = |inner: &nx_hir::Item, outer: &nx_hir::Item| {
        outer.span() != inner.span() && outer.span().contains_range(inner.span())
    };
    let starts = lowered
        .items()
        .iter()
        // A component's `emits` clause declares records inside it.
        .filter(|item| !lowered.items().iter().any(|outer| within(item, outer)))
        .map(|item| {
            let line = |end: usize| source[..end].rfind('\n').map_or(0, |newline| newline + 1);
            let mut start = line(usize::from(item.span().start()));
            // The comment above a declaration goes with it.
            while start > 0
                && source[line(start - 1)..start]
                    .trim_start()
                    .starts_with("//")
            {
                start = line(start - 1);
            }
            start
        })
        .collect::<BTreeSet<_>>();
    let mut end = source.len();
    let mut declarations = String::new();
    for start in starts.into_iter().rev() {
        declarations.push_str(&source[start..end]);
        declarations.push('\n');
        end = start;
    }
    format!("{}\n{declarations}", &source[..end])
}

/// A value without the parts of a formula that say where in its module's source it is.
fn without_addresses(mut value: Value) -> Value {
    match &mut value {
        Value::Object(fields) => {
            fields.remove("fingerprint");
            fields.remove("node");
            for field in fields.values_mut() {
                *field = without_addresses(field.take());
            }
        }
        Value::Array(items) => {
            for item in items {
                *item = without_addresses(item.take());
            }
        }
        _ => {}
    }
    value
}

/// Where a declaration is in its file changes neither what the checker finds nor the program.
#[test]
fn the_order_of_corpus_declarations_changes_no_type() {
    let mut untyped = 0;
    for program in load_programs() {
        let artifact = &program.artifact;
        let sources = program
            .sources
            .iter()
            .map(|(identity, source)| {
                let module = (artifact.root_modules.iter())
                    .find(|module| &module.file_name == identity)
                    .unwrap_or_else(|| panic!("{}: no module '{identity}'", program.name));
                (identity.clone(), with_declarations_reversed(source, module))
            })
            .collect();
        let reversed = build(&program.name, &program.manifest, &sources);
        for module in &artifact.root_modules {
            untyped += module.inferred_types.len();
            let other = (reversed.root_modules.iter())
                .find(|other| other.file_name == module.file_name)
                .expect("the same modules");
            assert_eq!(
                declared_types(module),
                declared_types(other),
                "{} '{}'",
                program.name,
                module.file_name
            );
        }
        for entrypoint in &program.manifest.entrypoints {
            if entrypoint.arguments.is_none() {
                let evaluate = |artifact: &ProgramArtifact| {
                    let (module, function) = (&entrypoint.module, &entrypoint.function);
                    match eval_program_artifact_function(artifact, module, function) {
                        EvalResult::Ok(value) => without_addresses(canonical_nx_value(&value)),
                        EvalResult::Err(diagnostics) => panic!("{diagnostics:?}"),
                    }
                };
                assert_eq!(
                    evaluate(artifact),
                    evaluate(&reversed),
                    "{} {}",
                    program.name,
                    entrypoint.key()
                );
            }
        }
    }
    assert!(untyped > 100, "{untyped}");
}

/// Two entries of an element can set one property, and one of an update record can be there or not,
/// which TypeScript has rules about in an object literal.
#[test]
fn generated_typescript_of_spreads_type_checks() {
    let corpus = load_programs();
    let program = (corpus.iter())
        .find(|program| program.name == "property-spreads")
        .expect("the corpus program");
    crate::tests::assert_generated_typescript_artifact_type_checks(&program.artifact);
}
