//! Session scripts and the runtime goldens (`specs/value-stream/README.md`): every script under
//! `specs/value-stream/runtime/` is run through a session, and the batches the session writes
//! and what a mirror reads after each step must be the recorded ones, byte for byte.
//!
//! <para>With `NX_UPDATE_CORPUS=1` and `--features metered` the test writes them instead, and
//! first writes a script for every component lifecycle of the conformance corpus and for the
//! roots listed here. Each step's meter report is recorded with it; the default build counts
//! none, and compares everything else.</para>

mod common;

use common::{corpus_root, link, load_corpus, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{
    DiscardedInput, Environment, NxIrRuntimeError, RealizeItem, ReloadOptions, Session,
    SessionOptions,
};
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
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
            "maxLiveItems" => options.max_live_items = value,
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

/// A script's action, in the tagged form, as the host value a dispatch batch carries: types by
/// the ids the mirror holds them under.
fn host_value(mirror: &HostMirror, json: &Json) -> HostValue {
    let object = json.as_object().expect("a tagged value");
    if let Some(name) = object.get("record").and_then(Json::as_str) {
        let (ty, found) = mirror
            .types()
            .iter()
            .enumerate()
            .find(|(_, ty)| ty.name == name)
            .unwrap_or_else(|| panic!("the mirror holds no type '{name}'"));
        let fields = object
            .get("fields")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
            .map(|(field, value)| {
                let index = found
                    .fields
                    .iter()
                    .position(|declared| declared.name == *field)
                    .unwrap_or_else(|| panic!("{name} has no field '{field}'"));
                (index as u32, host_value(mirror, value))
            })
            .collect();
        return HostValue::Record {
            ty: ty as u32,
            fields,
        };
    }
    let (key, value) = object.iter().next().expect("a tagged value");
    match key.as_str() {
        "empty" => HostValue::Empty,
        "bool" => HostValue::Bool(value.as_bool().expect("a bool")),
        "int" => HostValue::Int(value.as_str().expect("an int").parse().expect("an int")),
        "float" => HostValue::Float(f64::from_bits(
            u64::from_str_radix(value.as_str().expect("a float"), 16).expect("a float"),
        )),
        "string" => HostValue::Str(value.as_str().expect("a string").to_string()),
        "list" => HostValue::List(
            value
                .as_array()
                .expect("a list")
                .iter()
                .map(|item| host_value(mirror, item))
                .collect(),
        ),
        "open" => HostValue::Open(
            value
                .as_object()
                .expect("an open record")
                .iter()
                .map(|(name, value)| (name.clone(), host_value(mirror, value)))
                .collect(),
        ),
        other => panic!("a script's action holds no '{other}'"),
    }
}

/// Applies a batch a step wrote, and records what the mirror reads.
fn wrote(
    at: &str,
    session: &Session,
    mirror: &mut HostMirror,
    batch: &[u8],
    stream: &mut Vec<u8>,
) -> Json {
    mirror
        .apply(batch)
        .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
    assert_eq!(
        mirror.live_nodes() as u64,
        session.live_nodes(),
        "{at}: live nodes"
    );
    assert_eq!(
        session.counted_live_items(),
        session.live_items(),
        "{at}: live items"
    );
    stream.extend_from_slice(batch);
    let mut recorded = json!({
        "batch": true,
        "value": mirror.read_tagged(),
        "liveNodes": session.live_nodes(),
        "liveItems": session.live_items(),
        "fuel": session.fuel_spent(),
    });
    with_items(session, mirror, &mut recorded);
    recorded
}

/// Adds the realized items the mirror holds and the items the flush emptied, when there are
/// any.
fn with_items(session: &Session, mirror: &HostMirror, recorded: &mut Json) {
    let items = mirror.read_items_tagged();
    if items.as_array().is_some_and(|items| !items.is_empty()) {
        recorded["items"] = items;
    }
    let failures: Vec<Json> = session
        .item_failures()
        .iter()
        .map(|failure| json!({ "item": failure.item, "failure": code(&failure.error) }))
        .collect();
    if !failures.is_empty() {
        recorded["itemFailures"] = Json::Array(failures);
    }
}

/// Checks the session against the rebuild model: the output built again from the session's
/// arguments, root values and component state, and what its handlers do.
fn rebuilt(at: &str, session: &Session, mirror: &HostMirror) {
    // A probe runs a script under limits its rebuild would pass too.
    if PROBING.with(std::cell::Cell::get) {
        return;
    }
    common::model::check(
        at,
        session,
        mirror,
        &common::model::Random::seeded(1),
        common::model::spread(6),
    );
}

fn discarded(inputs: &[DiscardedInput]) -> Json {
    Json::Array(
        inputs
            .iter()
            .map(|input| match input {
                DiscardedInput::Dispatch(sequence) => json!({ "dispatch": sequence }),
                DiscardedInput::Arguments => json!("setArguments"),
                DiscardedInput::Environment => json!("setEnvironment"),
                DiscardedInput::Item(item) => json!({ "realizeItem": item }),
                DiscardedInput::ItemReleased(item) => json!({ "releaseItem": item }),
            })
            .collect(),
    )
}

/// Adds the meter report of what a step did to what is recorded for it. Only the `metered`
/// build has one.
#[cfg(feature = "metered")]
fn with_meter(session: &mut Session, mut recorded: Json) -> Json {
    recorded["meter"] =
        serde_json::from_str(&session.take_meter_report().to_json()).expect("a report");
    recorded
}

#[cfg(not(feature = "metered"))]
fn with_meter(_session: &mut Session, recorded: Json) -> Json {
    recorded
}

/// What is recorded without its meter reports, which the default build does not count.
fn without_meter(mut recorded: Json) -> Json {
    if let Some(start) = recorded["start"].as_object_mut() {
        start.remove("meter");
    }
    for step in recorded["steps"].as_array_mut().into_iter().flatten() {
        if let Some(step) = step.as_object_mut() {
            step.remove("meter");
        }
    }
    recorded
}

/// The kinds of step a script holds.
const STEPS: &[&str] = &[
    "setArguments",
    "setEnvironment",
    "dispatch",
    "realizeItem",
    "releaseItem",
    "flush",
    "reset",
    "reload",
    "undoFlush",
];

/// The last step that wrote a batch, as an `undoFlush` step finds it: its number, the mirror
/// the runner held before the batch, and the epoch and batch sequence the session had then.
/// A session that is back at those has had that batch undone.
struct Wrote {
    step: usize,
    mirror: HostMirror,
    epoch: u32,
    sequence: u32,
}

/// What a script's run holds beside its session: the mirror of a host that applies every
/// batch, the batches written, the realized items by the step that realized them, and the
/// last batch an undo could take back.
struct Runner<'c> {
    corpus: &'c BTreeMap<String, CorpusProgram>,
    module: String,
    mirror: HostMirror,
    stream: Vec<u8>,
    realized: Vec<u32>,
    wrote: Option<Wrote>,
}

impl Runner<'_> {
    /// Runs one step of a script, and returns what is recorded for it with the number of an
    /// earlier step whose batch the step undid.
    fn step(
        &mut self,
        at: &str,
        index: usize,
        session: &mut Session,
        step: &Json,
    ) -> (Json, Option<usize>) {
        let before = (
            self.mirror.clone(),
            session.epoch(),
            session.next_sequence(),
        );
        let length = self.stream.len();
        let (recorded, undone) = self.run_step(at, session, step);
        if self.stream.len() > length {
            let (mirror, epoch, sequence) = before;
            self.wrote = Some(Wrote {
                step: index,
                mirror,
                epoch,
                sequence,
            });
        }
        (with_meter(session, recorded), undone)
    }

    fn run_step(&mut self, at: &str, session: &mut Session, step: &Json) -> (Json, Option<usize>) {
        let recorded = match step.get("undoFlush") {
            Some(_) => return self.undo(at, session),
            None => run_step(
                at,
                self.corpus,
                &self.module,
                session,
                &mut self.mirror,
                step,
                &mut self.stream,
                &mut self.realized,
            ),
        };
        (recorded, None)
    }

    /// Undoes the session's last flush, reset or reload. The runner's mirror goes back to the
    /// one it held before the batch that call wrote, as a host that refused the batch holds
    /// it, and the session is checked against the rebuild model when it has no input pending:
    /// an undone reload gives back the inputs the session held before it.
    fn undo(&mut self, at: &str, session: &mut Session) -> (Json, Option<usize>) {
        match session.undo_flush() {
            Ok(inputs) => {
                let undone = self.wrote.take().filter(|wrote| {
                    (wrote.epoch, wrote.sequence) == (session.epoch(), session.next_sequence())
                });
                let step = undone.map(|wrote| {
                    self.mirror = wrote.mirror;
                    wrote.step
                });
                if session.pending_inputs() == 0 {
                    rebuilt(at, session, &self.mirror);
                }
                (
                    json!({ "batch": false, "discarded": discarded(&inputs) }),
                    step,
                )
            }
            Err(error) => (json!({ "batch": false, "failure": code(&error) }), None),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_step(
    at: &str,
    corpus: &BTreeMap<String, CorpusProgram>,
    module: &str,
    session: &mut Session,
    mirror: &mut HostMirror,
    step: &Json,
    stream: &mut Vec<u8>,
    realized: &mut Vec<u32>,
) -> Json {
    let (kind, body) = step
        .as_object()
        .and_then(|object| {
            object
                .iter()
                .find(|(name, _)| STEPS.contains(&name.as_str()))
        })
        .unwrap_or_else(|| panic!("{at}: a step names none of {STEPS:?}"));
    match kind.as_str() {
        "setArguments" => match session.set_arguments(&properties(Some(body))) {
            Ok(()) => json!({ "batch": false }),
            Err(error) => json!({ "batch": false, "failure": code(&error) }),
        },
        "setEnvironment" => {
            match session.set_environment(Environment::root(properties(Some(body)))) {
                Ok(()) => json!({ "batch": false }),
                Err(error) => json!({ "batch": false, "failure": code(&error) }),
            }
        }
        "dispatch" => {
            let handlers = mirror.handlers();
            let dispatches: Vec<(u32, HostValue)> = body
                .as_array()
                .expect("a dispatch step's dispatches")
                .iter()
                .map(|dispatch| {
                    let token = match dispatch.get("token").and_then(Json::as_u64) {
                        // A token no handler of the output has: one the session never sent.
                        Some(token) => token as u32,
                        None => {
                            let index = dispatch["handler"].as_u64().expect("a handler") as usize;
                            handlers
                                .get(index)
                                .unwrap_or_else(|| {
                                    panic!("{at}: the output has no handler {index}")
                                })
                                .0
                        }
                    };
                    (token, host_value(mirror, &dispatch["action"]))
                })
                .collect();
            // `"epoch": "before"` sends the batch from the epoch before the session's, as a
            // host does that has not applied a reset or a reload batch yet.
            let epoch = match step.get("epoch").and_then(Json::as_str) {
                None => session.epoch(),
                Some("before") => session
                    .epoch()
                    .checked_sub(1)
                    .unwrap_or_else(|| panic!("{at}: the session has no epoch before")),
                Some(other) => panic!("{at}: a dispatch step has no epoch '{other}'"),
            };
            let bytes = encode_dispatch(epoch, session.next_dispatch_sequence(), &dispatches)
                .expect("a dispatch batch");
            match session.dispatch(&bytes) {
                Ok(outcome) => {
                    let effects: Vec<Json> = outcome
                        .effects
                        .iter()
                        .map(|effect| {
                            json!({
                                "component": effect.component,
                                "action": serde_json::from_str::<Json>(&common::json(&effect.action))
                                    .expect("json"),
                            })
                        })
                        .collect();
                    json!({ "batch": false, "effects": effects, "stale": outcome.stale.len() })
                }
                Err(error) => json!({ "batch": false, "failure": code(&error) }),
            }
        }
        // An element is named by its place among the nodes whose type has the template field.
        "realizeItem" => {
            let template = body["template"].as_str().expect("a template field");
            let element = body["element"].as_u64().expect("an element") as usize;
            let node = mirror
                .nodes_with_field(template)
                .get(element)
                .copied()
                .unwrap_or_else(|| panic!("{at}: the output has no element {element}"));
            let before = session.realized_items();
            match session.realize_item(RealizeItem {
                node,
                template,
                items: body["items"].as_str().expect("an items field"),
                index: body["index"].as_u64().expect("an index") as u32,
                item: body["item"].as_str().expect("an item parameter"),
                index_param: body.get("indexParam").and_then(Json::as_str),
            }) {
                Ok(item) => {
                    let new = !before.contains(&item);
                    if new {
                        realized.push(item);
                    }
                    json!({ "batch": false, "item": item, "new": new })
                }
                Err(error) => json!({ "batch": false, "failure": code(&error) }),
            }
        }
        // An item is named by the `realizeItem` step that realized it, among those that did.
        "releaseItem" => {
            let index = body.as_u64().expect("a realized item") as usize;
            let item = *realized
                .get(index)
                .unwrap_or_else(|| panic!("{at}: no step realized item {index}"));
            match session.release_item(item) {
                Ok(()) => json!({ "batch": false }),
                Err(error) => json!({ "batch": false, "failure": code(&error) }),
            }
        }
        "flush" => match session.flush() {
            Ok(Some(batch)) => {
                let recorded = wrote(at, session, mirror, &batch, stream);
                rebuilt(at, session, mirror);
                recorded
            }
            Ok(None) => {
                rebuilt(at, session, mirror);
                let mut recorded = json!({ "batch": false });
                with_items(session, mirror, &mut recorded);
                recorded
            }
            Err(failure) => json!({
                "batch": false,
                "failure": code(&failure.error),
                "discarded": discarded(&failure.discarded),
            }),
        },
        "reset" => match session.reset() {
            Ok(batch) => {
                *mirror = HostMirror::new();
                let recorded = wrote(at, session, mirror, &batch, stream);
                rebuilt(at, session, mirror);
                recorded
            }
            Err(failure) => json!({
                "batch": false,
                "failure": code(&failure.error),
                "discarded": discarded(&failure.discarded),
            }),
        },
        // A reload names the corpus program to swap in, linked from the script's module.
        "reload" => {
            let (name, reset_all) = match body {
                Json::String(name) => (name.as_str(), false),
                body => (
                    body["program"].as_str().expect("a program to reload"),
                    body["resetAll"].as_bool().unwrap_or(false),
                ),
            };
            let program = corpus
                .get(name)
                .unwrap_or_else(|| panic!("{at}: the corpus has no program '{name}'"));
            let linked = link(&prepare_all(&program.images), module);
            match session.reload(&linked, ReloadOptions { reset_all }) {
                Ok(reloaded) => {
                    // The mirror takes a reload batch as it takes a reset batch.
                    *mirror = HostMirror::new();
                    let mut recorded = wrote(at, session, mirror, &reloaded.batch, stream);
                    recorded["report"] =
                        serde_json::from_str(&reloaded.report.to_json()).expect("a report");
                    rebuilt(at, session, mirror);
                    recorded
                }
                Err(error) => json!({ "batch": false, "failure": code(&error) }),
            }
        }
        other => panic!("{at}: a script has no step '{other}'"),
    }
}

/// Runs a script: the batches the session writes, end to end, and what is recorded beside them.
fn run(corpus: &BTreeMap<String, CorpusProgram>, script: &Json) -> (Vec<u8>, Json) {
    run_watched(corpus, script, &mut |_, _| {})
}

/// Runs a script as [`run`] does, and shows `watch` the session after its start, with no step,
/// and after each step, with the step's number.
fn run_watched(
    corpus: &BTreeMap<String, CorpusProgram>,
    script: &Json,
    watch: &mut dyn FnMut(Option<usize>, &Session),
) -> (Vec<u8>, Json) {
    let name = script["program"].as_str().expect("program");
    let program = corpus
        .get(name)
        .unwrap_or_else(|| panic!("the corpus has no program '{name}'"));
    let modules = prepare_all(&program.images);
    let linked = link(&modules, script["module"].as_str().expect("module"));
    let root = script["root"].as_str().expect("root");
    let arguments = properties(script.get("arguments"));
    let environment = Environment::root(properties(script.get("environment")));
    let steps = script["steps"].as_array().expect("steps");
    // A script that undoes a flush starts its session with the undo kept.
    let options = SessionOptions {
        keep_undo: steps.iter().any(|step| step.get("undoFlush").is_some()),
        ..options(script)
    };
    let at = format!("{name}/{root}");
    let once = linked.render_once(root, &arguments, environment.clone(), &options);
    match Session::start(&linked, root, &arguments, environment, &options) {
        Ok((mut session, batch)) => {
            let mut runner = Runner {
                corpus,
                module: script["module"].as_str().expect("module").to_string(),
                mirror: HostMirror::new(),
                stream: Vec::new(),
                realized: Vec::new(),
                wrote: None,
            };
            let start = wrote(
                &at,
                &session,
                &mut runner.mirror,
                &batch,
                &mut runner.stream,
            );
            let start = with_meter(&mut session, start);
            assert_eq!(
                once.unwrap_or_else(|error| panic!("{at}: render_once fails: {error}")),
                runner.mirror.read_value(),
                "{at}: render_once"
            );
            watch(None, &session);
            let mut recorded: Vec<Json> = Vec::with_capacity(steps.len());
            for (index, found) in steps.iter().enumerate() {
                let at = format!("{at} step {index}");
                let (step, undone) = runner.step(&at, index, &mut session, found);
                watch(Some(index), &session);
                // The batch stays in the stream, and its step says that it was undone.
                if let Some(undone) = undone {
                    recorded[undone]["undone"] = json!(true);
                }
                recorded.push(step);
            }
            (runner.stream, json!({ "start": start, "steps": recorded }))
        }
        Err(error) => {
            let once = once.expect_err("render_once fails where start does");
            assert_eq!(code(&once), code(&error), "{at}: render_once");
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

/// The script whose flush replaces content, for the peak pairs: `Toggle` flips its branch,
/// which builds the new side's counter before it drops the old one's.
const PEAK_BASE: (&str, &str, &str) = ("session-updates", "main.nx", "Toggle");

/// The limits the peak pairs pin, each with the name its scripts carry.
const PEAK_LIMITS: &[(&str, &str)] = &[
    ("maxLiveNodes", "live-nodes"),
    ("maxLiveItems", "live-items"),
];

/// The paths of a peak pair: the script at the peak, which succeeds, and the one at the peak
/// less one, which fails.
fn peak_paths(suffix: &str) -> (PathBuf, PathBuf) {
    let (program, module, root) = PEAK_BASE;
    let dir = runtime_root().join(program);
    let name = script_name(module, root);
    (
        dir.join(format!("{name}.peak-{suffix}.json")),
        dir.join(format!("{name}.below-peak-{suffix}.json")),
    )
}

/// What each call of a run gave, the start first: `ok`, or the failure's code with `:` and the
/// limit's name when it names one. A start that fails has no steps.
fn outcomes(expected: &Json) -> Vec<String> {
    let outcome = |entry: &Json| match entry.get("failure") {
        Some(failure) => match failure["limit"].as_str() {
            Some(limit) => format!("{}:{limit}", failure["code"].as_str().unwrap_or("")),
            None => failure["code"].as_str().unwrap_or("").to_string(),
        },
        None => "ok".to_string(),
    };
    std::iter::once(&expected["start"])
        .chain(expected["steps"].as_array().into_iter().flatten())
        .map(outcome)
        .collect()
}

/// `script` with the option `limit` set to `value`.
fn limited(script: &Json, limit: &str, value: u64) -> Json {
    let mut script = script.clone();
    script["options"][limit] = json!(value);
    script
}

/// The smallest value of `limit` under which every call of `script` gives what it gives under
/// the defaults, counting up from `0`: for a live limit, the highest the count rose to in any
/// call.
fn least(corpus: &BTreeMap<String, CorpusProgram>, script: &Json, limit: &str) -> u64 {
    let unlimited = outcomes(&run(corpus, script).1);
    (0..100_000)
        .find(|value| outcomes(&run(corpus, &limited(script, limit, *value)).1) == unlimited)
        .unwrap_or_else(|| panic!("{limit}: no value under 100,000 runs the script"))
}

/// The peak pairs of D14: for the flush that flips `Toggle`'s branch, the script with each live
/// limit at the call's peak, which succeeds, and at the peak less one, which fails at that
/// flush and not at the start.
fn peak_scripts(corpus: &BTreeMap<String, CorpusProgram>) -> Vec<(PathBuf, Json)> {
    let (program, module, root) = PEAK_BASE;
    let tapped = json!({ "record": "Button.Tapped", "fields": {} });
    let base = json!({
        "program": program,
        "module": module,
        "root": root,
        "arguments": {},
        "environment": {},
        "options": {},
        "steps": [
            { "dispatch": [{ "handler": 0, "action": tapped }] },
            { "flush": true },
        ],
    });
    let mut scripts = Vec::new();
    for (limit, suffix) in PEAK_LIMITS {
        let peak = least(corpus, &base, limit);
        let below = outcomes(&run(corpus, &limited(&base, limit, peak - 1)).1);
        assert_eq!(
            below,
            ["ok", "ok", &format!("nx-ir-resource-limit:{limit}")],
            "{limit}: under the peak less one, the flip's flush fails and the start does not"
        );
        if *limit == "maxLiveNodes" {
            // The flush ends holding fewer nodes than its peak: it built before it dropped.
            let (_, at_peak) = run(corpus, &limited(&base, limit, peak));
            let after = at_peak["steps"][1]["liveNodes"]
                .as_u64()
                .expect("the flush's nodes");
            assert!(
                after < peak,
                "{limit}: the flush ends at {after}, its peak is {peak}"
            );
        }
        let (at, under) = peak_paths(suffix);
        scripts.push((at, limited(&base, limit, peak)));
        scripts.push((under, limited(&base, limit, peak - 1)));
    }
    scripts
}

/// The scripts the limit probes sweep, by program: a page of rows, keyed rows that are
/// replaced, and realized items.
const PROBES: &[(&str, &str)] = &[
    ("rows", "main.nx--Page.json"),
    ("session-updates", "main.nx--Listing.json"),
    ("realized-items", "main.nx--Things.json"),
];

/// The limits a probe sweeps.
const PROBED: &[&str] = &["maxFuel", "maxLiveNodes", "maxLiveItems"];

fn probes_root() -> PathBuf {
    runtime_root().join("probes")
}

thread_local! {
    /// Whether this thread runs a probe, whose limits the rebuild model is not run under.
    static PROBING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The changes of one sweep: `script` with the options `fixed` set is run under every value of
/// `swept` from `0` until a run gives what it gives with `swept` at its default, and each value at
/// which a call's outcome changes is listed with the outcomes of every call, the start first. A
/// value not listed gives what the listed value below it gives.
fn sweep(
    corpus: &BTreeMap<String, CorpusProgram>,
    script: &Json,
    fixed: &[(&str, u64)],
    swept: &str,
) -> Vec<Json> {
    let script = fixed.iter().fold(script.clone(), |script, (limit, value)| {
        limited(&script, limit, *value)
    });
    let unlimited = outcomes(&run(corpus, &script).1);
    let mut changes: Vec<Json> = Vec::new();
    let mut last: Option<Vec<String>> = None;
    for value in 0..100_000 {
        let found = outcomes(&run(corpus, &limited(&script, swept, value)).1);
        if last.as_ref() != Some(&found) {
            changes.push(json!({ "value": value, "outcomes": found }));
            last = Some(found.clone());
        }
        if found == unlimited {
            return changes;
        }
    }
    panic!("{swept}: no value under 100,000 gives what the default gives");
}

/// The least value of a live limit, from its sweep, under which the start succeeds.
fn start_peak(changes: &[Json]) -> u64 {
    changes
        .iter()
        .find(|change| change["outcomes"][0] == "ok")
        .and_then(|change| change["value"].as_u64())
        .expect("a value under which the start succeeds")
}

/// The differential probe of D14 for one program.
///
/// <para>`limits` holds, for each limit, its sweep with the other limits at their defaults.
/// `crossed` holds sweeps with other limits fixed, which pin where a count rises among the
/// charges and against the other count: `maxFuel` under each value of a live limit under which
/// the start fails, and under both live limits one below the least the start passes; and
/// `maxLiveItems` under each value of `maxLiveNodes` below the least under which every call
/// gives what it gives under the defaults.</para>
fn probe(corpus: &BTreeMap<String, CorpusProgram>, program: &str, script: &str) -> Json {
    let path = runtime_root().join(program).join(script);
    let base: Json =
        serde_json::from_str(&fs::read_to_string(&path).expect("a script")).expect("a script");
    let mut limits = serde_json::Map::new();
    for limit in PROBED {
        limits.insert(
            limit.to_string(),
            Json::Array(sweep(corpus, &base, &[], limit)),
        );
    }
    let crossing = |fixed: &[(&str, u64)], swept: &str| {
        let fixed_json: serde_json::Map<String, Json> = fixed
            .iter()
            .map(|(limit, value)| (limit.to_string(), json!(value)))
            .collect();
        json!({ "fixed": fixed_json, "swept": swept, "changes": sweep(corpus, &base, fixed, swept) })
    };
    let peak_of = |limit: &str| {
        let changes = limits[limit].as_array().expect("a sweep");
        let least = changes
            .last()
            .and_then(|change| change["value"].as_u64())
            .expect("a sweep's last value");
        (start_peak(changes), least)
    };
    let mut crossed = Vec::new();
    for live in ["maxLiveNodes", "maxLiveItems"] {
        for value in 0..peak_of(live).0 {
            crossed.push(crossing(&[(live, value)], "maxFuel"));
        }
    }
    for value in 0..peak_of("maxLiveNodes").1 {
        crossed.push(crossing(&[("maxLiveNodes", value)], "maxLiveItems"));
    }
    let (nodes, _) = peak_of("maxLiveNodes");
    let (items, _) = peak_of("maxLiveItems");
    crossed.push(crossing(
        &[("maxLiveNodes", nodes - 1), ("maxLiveItems", items - 1)],
        "maxFuel",
    ));
    json!({
        "script": format!("{program}/{script}"),
        "limits": limits,
        "crossed": crossed,
    })
}

/// Every script on disk, in path order.
fn scripts_on_disk() -> Vec<PathBuf> {
    let mut scripts = Vec::new();
    let Ok(programs) = fs::read_dir(runtime_root()) else {
        return scripts;
    };
    for program in programs.filter_map(|entry| entry.ok()) {
        // The probes are no scripts: `the_limit_probes_are_recorded` reads them.
        if !program.path().is_dir() || program.file_name() == "probes" {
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
            // The steps of a script are written by hand, and kept.
            let mut script = script.clone();
            if let Some(steps) = fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str::<Json>(&text).ok())
                .and_then(|on_disk| on_disk.get("steps").cloned())
            {
                script["steps"] = steps;
            }
            fs::write(path, pretty(&script)).expect("the script");
        }
        for (path, script) in peak_scripts(&corpus) {
            fs::write(path, pretty(&script)).expect("a peak script");
        }
    }
    let on_disk = scripts_on_disk();
    for (limit, suffix) in PEAK_LIMITS {
        let (at, below) = peak_paths(suffix);
        assert!(
            on_disk.contains(&at) && on_disk.contains(&below),
            "the peak pair of {limit} is missing: run with NX_UPDATE_CORPUS=1"
        );
    }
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
            if !cfg!(feature = "metered") {
                panic!("the goldens hold meter reports: update them with --features metered");
            }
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
        if cfg!(feature = "metered") {
            assert_eq!(recorded, pretty(&expected), "{}", expected_path.display());
        } else {
            let recorded: Json = serde_json::from_str(&recorded).expect("the expectations");
            assert_eq!(
                pretty(&without_meter(recorded)),
                pretty(&expected),
                "{}",
                expected_path.display()
            );
        }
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

/// The limit probes: what each value of `maxFuel`, `maxLiveNodes` and `maxLiveItems` gives each
/// call of a few scripts, which every runtime that implements a session replays. With
/// `NX_UPDATE_CORPUS=1` the test writes them.
#[test]
fn the_limit_probes_are_recorded() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    PROBING.with(|probing| probing.set(true));
    for (program, script) in PROBES {
        let found = probe(&corpus, program, script);
        let path = probes_root().join(format!("{program}.json"));
        if updating() {
            fs::create_dir_all(probes_root()).expect("the probes' directory");
            fs::write(&path, pretty(&found)).expect("the probe");
            continue;
        }
        let recorded = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("{}: {error}; run with NX_UPDATE_CORPUS=1", path.display())
        });
        assert_eq!(recorded, pretty(&found), "{}", path.display());
    }
}

fn identity_root() -> PathBuf {
    corpus_root().join("../value-stream/identity")
}

/// What a session's component instances are told apart by, as the session holds them now: each
/// identity path written out with the state there, and each reload path, in tree order, with
/// the state there.
fn identity(session: &Session) -> Json {
    let instances: Vec<Json> = session
        .reload_instances()
        .into_iter()
        .map(|(path, state, _)| json!([path, state]))
        .collect();
    json!({ "states": session.states(), "instances": instances })
}

/// The identity records: for every script, the identity paths and the reload paths of the
/// session's component instances after the start and after each step that changed them, with
/// each instance's state as a path writes a value. A runtime that implements a session computes
/// the same texts over its own tree, so two runtimes tell instances apart alike. With
/// `NX_UPDATE_CORPUS=1` the test writes them.
#[test]
fn the_identity_paths_are_recorded() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    let mut programs: BTreeMap<String, BTreeMap<String, Json>> = BTreeMap::new();
    for path in scripts_on_disk() {
        let script: Json =
            serde_json::from_str(&fs::read_to_string(&path).expect("a script")).expect("a script");
        let mut entries: Vec<Json> = Vec::new();
        let mut last = None;
        run_watched(&corpus, &script, &mut |step, session| {
            let found = identity(session);
            if last.as_ref() != Some(&found) {
                let mut entry = found.clone();
                entry["step"] = json!(step);
                entries.push(entry);
                last = Some(found);
            }
        });
        let name = path
            .file_name()
            .expect("a script's name")
            .to_string_lossy()
            .trim_end_matches(".json")
            .to_string();
        programs
            .entry(script["program"].as_str().expect("program").to_string())
            .or_default()
            .insert(name, json!(entries));
    }
    let mut instances = 0;
    for (program, scripts) in &programs {
        let path = identity_root().join(format!("{program}.json"));
        let found = pretty(&json!(scripts));
        instances += found.matches("Component(").count();
        if updating() {
            fs::create_dir_all(identity_root()).expect("the directory");
            fs::write(&path, found).expect("the identity record");
            continue;
        }
        let recorded = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("{}: {error}; run with NX_UPDATE_CORPUS=1", path.display())
        });
        assert_eq!(recorded, found, "{}", path.display());
    }
    assert!(instances > 100, "only {instances} instances are recorded");
}
