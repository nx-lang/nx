//! How a session script is run (`specs/value-stream/README.md`): each step through a session and a
//! mirror, with what is recorded for it. The script test and the stress test's emitter share it.

use super::{json as canonical_json, link, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{
    DiscardedInput, Environment, FlushFailure, NxIrRuntimeError, RealizeItem, ReloadOptions,
    Session, SessionOptions,
};
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

thread_local! {
    /// Whether this thread runs a probe, whose limits the rebuild model is not run under.
    pub static PROBING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `test` on a thread with a stack of 64 MiB and gives its panic to the caller's: a script
/// that raises `maxStackBytes`, as one that nests state to the deepest level a value may reach
/// must, needs more stack than a test's thread has.
pub fn on_a_deep_stack(test: fn()) {
    let joined = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(test)
        .expect("a thread")
        .join();
    if let Err(panic) = joined {
        std::panic::resume_unwind(panic);
    }
}

pub fn pretty(json: &Json) -> String {
    let mut text = serde_json::to_string_pretty(json).expect("json");
    text.push('\n');
    text
}

pub fn code(error: &NxIrRuntimeError) -> Json {
    let diagnostic = &error.diagnostics[0];
    match diagnostic.limit {
        Some(limit) => json!({ "code": diagnostic.code, "limit": limit.name }),
        None => json!({ "code": diagnostic.code }),
    }
}

/// The options a script names, by the limits' names, over the defaults.
pub fn options(script: &Json) -> SessionOptions {
    let mut options = SessionOptions::default();
    for (name, value) in script["options"].as_object().into_iter().flatten() {
        if name == "foldBounds" {
            continue;
        }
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

/// The fold bounds a script lowers (`options.foldBounds`, test-only), each one it names.
pub fn fold_bounds(script: &Json) -> Option<(Option<u32>, Option<u32>, Option<u32>)> {
    let bounds = script["options"].get("foldBounds")?;
    for name in bounds.as_object().expect("foldBounds is an object").keys() {
        assert!(
            ["levels", "levelCells", "levelComputations"].contains(&name.as_str()),
            "foldBounds names no bound '{name}'"
        );
    }
    let bound = |name: &str| {
        bounds
            .get(name)
            .and_then(Json::as_u64)
            .map(|value| value as u32)
    };
    Some((
        bound("levels"),
        bound("levelCells"),
        bound("levelComputations"),
    ))
}

/// Puts the fold bounds back when a script's run ends, however it ends.
struct FoldBoundsReset;

impl Drop for FoldBoundsReset {
    fn drop(&mut self) {
        nx_ir_runtime::set_fold_bounds(None);
    }
}

/// A script's action, in the tagged form, as the host value a dispatch batch carries: types by
/// the ids the mirror holds them under.
pub fn host_value(mirror: &HostMirror, json: &Json) -> HostValue {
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
pub fn wrote(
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
pub fn with_items(session: &Session, mirror: &HostMirror, recorded: &mut Json) {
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
pub fn rebuilt(at: &str, session: &Session, mirror: &HostMirror) {
    // A probe runs a script under limits its rebuild would pass too.
    if PROBING.with(std::cell::Cell::get) {
        return;
    }
    super::model::check(
        at,
        session,
        mirror,
        &super::model::Random::seeded(1),
        super::model::spread(6),
    );
}

/// What a failed flush or reset records. A run that fails leaves the fuel where the last call
/// that ended left it, in both runtimes (review RF87); a batch refused for its size comes after
/// a run that ended.
fn failed(at: &str, session: &Session, fuel: u64, failure: &FlushFailure) -> Json {
    let limit = failure.error.diagnostics[0].limit.map(|limit| limit.name);
    let mut recorded = json!({
        "batch": false,
        "failure": code(&failure.error),
        "discarded": discarded(&failure.discarded),
    });
    if limit == Some("maxBatchCells") {
        // The run ended and set the fuel before its batch was refused: what the session reports
        // then is recorded, and TypeScript's runner compares its own with it (review RF92).
        recorded["fuel"] = json!(session.fuel_spent());
    } else {
        assert_eq!(
            session.fuel_spent(),
            fuel,
            "{at}: the failed call moved fuelSpent"
        );
    }
    recorded
}

pub fn discarded(inputs: &[DiscardedInput]) -> Json {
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
pub fn with_meter(session: &mut Session, mut recorded: Json) -> Json {
    recorded["meter"] =
        serde_json::from_str(&session.take_meter_report().to_json()).expect("a report");
    recorded
}

#[cfg(not(feature = "metered"))]
pub fn with_meter(_session: &mut Session, recorded: Json) -> Json {
    recorded
}

/// Adds to a step whose call failed what its run charged before it failed (`failedRun`: its fuel
/// and its meter sites), which the step's meter report holds nothing of (review RF92): the session
/// keeps it only for the metered build's `take_failed_call`, and TypeScript's runner compares it
/// with `$session.takeFailedCall`. A call that failed before its run charged anything has none,
/// as TypeScript's runner reads an empty one. A call that ended records none: the hook is per
/// thread, and after an ended step it holds what the rebuild check's handler taps on a clone
/// charged (`model.rs`), not a run of the step's own call (review RF94). So what a failed first run
/// of a retried flush charged is compared nowhere.
#[cfg(feature = "metered")]
fn with_failed_run(session: &mut Session, recorded: &mut Json) {
    let failed = session.take_failed_call();
    if recorded.get("failure").is_none() {
        return;
    }
    if let Some((fuel, report)) = failed {
        let report: Json = serde_json::from_str(&report.to_json()).expect("a report");
        let sites = &report["sites"];
        if fuel > 0 || sites.as_array().is_some_and(|sites| !sites.is_empty()) {
            recorded["failedRun"] = json!({ "fuel": fuel, "sites": sites });
        }
    }
}

#[cfg(not(feature = "metered"))]
fn with_failed_run(_session: &mut Session, _recorded: &mut Json) {}

/// What is recorded without its meter reports, which the default build does not count.
pub fn without_meter(mut recorded: Json) -> Json {
    if let Some(start) = recorded["start"].as_object_mut() {
        start.remove("meter");
    }
    for step in recorded["steps"].as_array_mut().into_iter().flatten() {
        if let Some(step) = step.as_object_mut() {
            step.remove("meter");
            step.remove("failedRun");
        }
    }
    recorded
}

/// The session's census (`Session::census`) by the names a script gives its counts.
pub fn census_json(session: &Session) -> Json {
    let census = session.census();
    json!({
        "root": census.root,
        "realized": census.realized,
        "components": census.components,
        "placements": census.placements,
        "instances": census.instances,
        "blocks": census.blocks,
        "rows": census.rows,
        "held": census.held,
        "valueEntries": census.value_entries,
        "propCells": census.prop_cells,
        "aliases": census.aliases,
        "folded": census.folded,
        "slots": census.slots(),
    })
}

/// Checks the counts a script's `census` names, at its start or after a step, against the
/// session's census. A script states the counts the spec's scenarios state; a count it does not
/// name is not checked.
pub fn check_census(at: &str, expected: Option<&Json>, session: &Session) {
    let Some(expected) = expected.and_then(Json::as_object) else {
        return;
    };
    let found = census_json(session);
    for (name, count) in expected {
        assert!(
            found.get(name).is_some(),
            "{at}: the census has no count named {name}"
        );
        assert_eq!(&found[name], count, "{at}: census {name}, of {found}");
    }
}

/// The kinds of step a script holds.
pub const STEPS: &[&str] = &[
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
pub struct Wrote {
    step: usize,
    mirror: HostMirror,
    epoch: u32,
    sequence: u32,
}

/// What a script's run holds beside its session: the mirror of a host that applies every
/// batch, the batches written, the realized items by the step that realized them, and the
/// last batch an undo could take back.
pub struct Runner<'c> {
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
    pub fn step(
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
        // What a run that failed before this step charged is no part of it.
        #[cfg(feature = "metered")]
        let _ = session.take_failed_call();
        let (mut recorded, undone) = self.run_step(at, session, step);
        with_failed_run(session, &mut recorded);
        // The sequence number the next dispatch batch must carry, after every step: a failed
        // dispatch that was taken spends one, and an undone reset gives its own back.
        recorded["nextDispatchSequence"] = json!(session.next_dispatch_sequence());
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
pub fn run_step(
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
    let fuel = session.fuel_spent();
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
                                "action": serde_json::from_str::<Json>(&canonical_json(&effect.action))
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
            Err(failure) => failed(at, session, fuel, &failure),
        },
        "reset" => match session.reset() {
            Ok(batch) => {
                *mirror = HostMirror::new();
                let recorded = wrote(at, session, mirror, &batch, stream);
                rebuilt(at, session, mirror);
                recorded
            }
            Err(failure) => failed(at, session, fuel, &failure),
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
pub fn run(corpus: &BTreeMap<String, CorpusProgram>, script: &Json) -> (Vec<u8>, Json) {
    run_watched(corpus, script, &mut |_, _| {})
}

/// Runs a script as [`run`] does, and shows `watch` the session after its start, with no step,
/// and after each step, with the step's number.
pub fn run_watched(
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
    nx_ir_runtime::set_fold_bounds(fold_bounds(script));
    let _reset = FoldBoundsReset;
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
            check_census(&at, script.get("census"), &session);
            let mut recorded: Vec<Json> = Vec::with_capacity(steps.len());
            for (index, found) in steps.iter().enumerate() {
                let at = format!("{at} step {index}");
                let (step, undone) = runner.step(&at, index, &mut session, found);
                watch(Some(index), &session);
                check_census(&at, found.get("census"), &session);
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
