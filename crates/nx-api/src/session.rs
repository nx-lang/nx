//! A reactive session over a program artifact, with its inputs and results as JSON: what the C
//! ABI (`nx-ffi`) and the WebAssembly module (`@nx-lang/sdk-wasm`) both export.
//!
//! <para>A value crosses as canonical JSON, the form `NxValue` reads and writes. Batches are
//! value-stream bytes (`docs/nx-value-stream.md`) and cross as they are.</para>

use crate::codegen::{emit_nx_ir, NxIrEmitOptions};
use crate::ir_runtime::{
    DiscardedInput, Environment, FlushFailure, LinkOptions, NxIrRuntimeError, PreparedModule,
    Program, RealizeItem, ReloadOptions, Session, SessionOptions,
};
use crate::{program_diagnostics_to_api, NxDiagnostic, NxSeverity, ProgramArtifact};
use nx_value::NxValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Why a session call did not succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// The transport could not carry the call: bytes that are not UTF-8, or a result that does
    /// not serialize. Nothing a host wrote in a request is reported this way.
    Transport(String),
    /// NX reported diagnostics: the program's, the runtime's, or `nx-session-request` for a
    /// request that is not what the call takes. The session, when there is one, is still
    /// usable.
    Diagnostics(Vec<NxDiagnostic>),
}

/// What [`start_session`] takes, as JSON: `{ "root": "Counter", "arguments": { … },
/// "environment": { … }, "options": { "maxFuel": 1000, "keepUndo": true } }`. Every key but `root`
/// is optional.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StartRequest {
    /// The root entrypoint of the entry module: a function or a component.
    root: String,
    /// The root's arguments, by name.
    #[serde(default)]
    arguments: BTreeMap<String, NxValue>,
    /// The root environment values, by name.
    #[serde(default)]
    environment: BTreeMap<String, NxValue>,
    /// The session's limits that differ from the defaults, by the names diagnostics give them,
    /// and `keepUndo`, which has the session keep what [`session_undo_flush`] needs.
    #[serde(default)]
    options: OptionsRequest,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OptionsRequest {
    max_fuel: Option<u64>,
    max_instance_depth: Option<u32>,
    max_live_nodes: Option<u64>,
    max_live_items: Option<u64>,
    max_batch_cells: Option<u64>,
    max_call_depth: Option<u32>,
    max_component_depth: Option<u32>,
    max_range_length: Option<u64>,
    max_stack_bytes: Option<usize>,
    max_input_size: Option<u64>,
    keep_undo: Option<bool>,
}

impl OptionsRequest {
    /// `defaults` with each limit the request names set to what it gives.
    fn options(self, mut options: SessionOptions) -> SessionOptions {
        if let Some(value) = self.max_fuel {
            options.max_fuel = value;
        }
        if let Some(value) = self.max_instance_depth {
            options.max_instance_depth = value;
        }
        if let Some(value) = self.max_live_nodes {
            options.max_live_nodes = value;
        }
        if let Some(value) = self.max_live_items {
            options.max_live_items = value;
        }
        if let Some(value) = self.max_batch_cells {
            options.max_batch_cells = value;
        }
        if let Some(value) = self.max_call_depth {
            options.max_call_depth = value;
        }
        if let Some(value) = self.max_component_depth {
            options.max_component_depth = value;
        }
        if let Some(value) = self.max_range_length {
            options.max_range_length = value;
        }
        if let Some(value) = self.max_stack_bytes {
            options.max_stack_bytes = value;
        }
        if let Some(value) = self.max_input_size {
            options.max_input_size = Some(value);
        }
        if let Some(value) = self.keep_undo {
            options.keep_undo = value;
        }
        options
    }
}

/// What [`session_dispatch`] answers with, as JSON.
#[derive(Debug, Serialize)]
struct DispatchedResponse {
    /// The actions no handler of the output took, in the order they were produced.
    effects: Vec<EffectResponse>,
    /// The tokens the session does not hold, which ran nothing.
    stale: Vec<u32>,
}

#[derive(Debug, Serialize)]
struct EffectResponse {
    /// The component whose instance produced the action, or `null` for the root entrypoint.
    component: Option<String>,
    action: NxValue,
}

/// The code of the diagnostic for a request a host wrote that the call cannot take: JSON that
/// does not parse, a member or a limit the call does not have, or a value that is no canonical
/// value.
pub const SESSION_REQUEST_CODE: &str = "nx-session-request";

fn request<T: for<'de> Deserialize<'de>>(json: &str, what: &str) -> Result<T, SessionError> {
    serde_json::from_str(json).map_err(|error| {
        SessionError::Diagnostics(vec![NxDiagnostic {
            severity: NxSeverity::Error,
            code: Some(SESSION_REQUEST_CODE.to_string()),
            message: format!("{what} cannot be read: {error}."),
            labels: Vec::new(),
            help: None,
            note: None,
        }])
    })
}

/// The runtime's diagnostics in the form the SDKs report.
pub fn runtime_diagnostics_to_api(error: &NxIrRuntimeError) -> Vec<NxDiagnostic> {
    error
        .diagnostics
        .iter()
        .map(|diagnostic| NxDiagnostic {
            severity: NxSeverity::Error,
            code: Some(diagnostic.code.to_string()),
            message: diagnostic.message.clone(),
            labels: Vec::new(),
            // The limit by the name a start request sets it under, so a host can tell which one
            // to raise without reading the message.
            help: diagnostic.limit.map(|limit| match limit.value {
                Some(value) => format!("The limit reached is {} ({value}).", limit.name),
                None => format!("The limit reached is {}.", limit.name),
            }),
            note: diagnostic
                .declaration
                .as_ref()
                .map(|declaration| format!("In {declaration}.")),
        })
        .collect()
}

fn runtime(error: NxIrRuntimeError) -> SessionError {
    SessionError::Diagnostics(runtime_diagnostics_to_api(&error))
}

/// A failed flush or reset: the runtime's diagnostics, with the inputs the session discarded
/// named in the first one's note, in order.
fn flush_failure(failure: FlushFailure) -> SessionError {
    let mut diagnostics = runtime_diagnostics_to_api(&failure.error);
    if let (Some(first), false) = (diagnostics.first_mut(), failure.discarded.is_empty()) {
        let discarded = discarded_inputs(&failure.discarded);
        let discarded = format!("Discarded inputs: {}.", discarded.join(", "));
        first.note = Some(match first.note.take() {
            Some(note) => format!("{note} {discarded}"),
            None => discarded,
        });
    }
    SessionError::Diagnostics(diagnostics)
}

/// The inputs a session discarded, each as a failed flush's note and [`session_undo_flush`]
/// write it: `dispatch 3` with the batch's sequence number, `setArguments`, `setEnvironment`,
/// and `realizeItem 2` and `releaseItem 2` with the item's id.
fn discarded_inputs(discarded: &[DiscardedInput]) -> Vec<String> {
    discarded
        .iter()
        .map(|input| match input {
            DiscardedInput::Dispatch(sequence) => format!("dispatch {sequence}"),
            DiscardedInput::Arguments => "setArguments".to_string(),
            DiscardedInput::Environment => "setEnvironment".to_string(),
            DiscardedInput::Item(item) => format!("realizeItem {item}"),
            DiscardedInput::ItemReleased(item) => format!("releaseItem {item}"),
        })
        .collect()
}

/// Emits every module of `artifact` as NX IR and links its entry module against the rest: the
/// program a session runs.
pub fn link_program_artifact(artifact: &ProgramArtifact) -> Result<Program, Vec<NxDiagnostic>> {
    let images = emit_nx_ir(
        artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .map_err(|error| {
        let fallback = artifact
            .source_text(&artifact.entry_identity)
            .unwrap_or_default();
        program_diagnostics_to_api(artifact, &error.diagnostics, fallback)
    })?;
    let mut modules: BTreeMap<String, PreparedModule> = BTreeMap::new();
    for image in images {
        let module = PreparedModule::prepare(image.bytes)
            .map_err(|error| runtime_diagnostics_to_api(&error))?;
        modules.insert(image.identity, module);
    }
    let Some(entry) = modules.get(&artifact.entry_identity) else {
        return Err(vec![NxDiagnostic {
            severity: NxSeverity::Error,
            code: Some("nx-ir-link".to_string()),
            message: format!(
                "The program has no module '{}' to run.",
                artifact.entry_identity
            ),
            labels: Vec::new(),
            help: None,
            note: None,
        }]);
    };
    Program::link(
        entry,
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .map_err(|error| runtime_diagnostics_to_api(&error))
}

/// Starts a session over `artifact` from a start request in JSON, `{ "root": "Counter",
/// "arguments": { … }, "environment": { … }, "options": { "maxFuel": 1000 } }`, and returns it
/// with its first batch. `defaults` gives the limits the request does not name: a host whose stack
/// is small lowers `max_stack_bytes` there.
pub fn start_session(
    artifact: &ProgramArtifact,
    request_json: &str,
    defaults: SessionOptions,
) -> Result<(Session, Vec<u8>), SessionError> {
    let request: StartRequest = request(request_json, "The session request")?;
    let program = link_program_artifact(artifact).map_err(SessionError::Diagnostics)?;
    Session::start(
        &program,
        &request.root,
        &request.arguments,
        Environment::root(request.environment),
        &request.options.options(defaults),
    )
    .map_err(runtime)
}

/// Gives the root new arguments: a JSON object of values by name.
pub fn session_set_arguments(
    session: &mut Session,
    arguments_json: &str,
) -> Result<(), SessionError> {
    let arguments: BTreeMap<String, NxValue> = request(arguments_json, "The arguments")?;
    session.set_arguments(&arguments).map_err(runtime)
}

/// Gives the session new root environment values: a JSON object of values by name. The host's
/// own overrides, if it entered any, are kept.
pub fn session_set_environment(
    session: &mut Session,
    environment_json: &str,
) -> Result<(), SessionError> {
    let values: BTreeMap<String, NxValue> = request(environment_json, "The environment")?;
    session
        .set_environment(Environment::root(values))
        .map_err(runtime)
}

/// Takes a dispatch batch, the bytes a host's value-stream encoder writes, and answers with
/// `{ "effects": [{ "component", "action" }], "stale": [token] }` as JSON.
pub fn session_dispatch(session: &mut Session, batch: &[u8]) -> Result<String, SessionError> {
    let outcome = session.dispatch(batch).map_err(runtime)?;
    let response = DispatchedResponse {
        effects: outcome
            .effects
            .into_iter()
            .map(|effect| EffectResponse {
                component: effect.component,
                action: effect.action,
            })
            .collect(),
        stale: outcome.stale,
    };
    serde_json::to_string(&response)
        .map_err(|error| SessionError::Transport(format!("The effects do not serialize: {error}")))
}

/// What [`session_realize_item`] takes, as JSON: `{ "node": 7, "template": "ItemTemplate",
/// "items": "ItemsSource", "index": 2, "item": "Item", "indexParam": "Index" }`. `indexParam`
/// is optional.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RealizeItemRequest {
    /// The element's node id in the value stream.
    node: u32,
    /// The element's field that holds the template function, and the one that holds the items.
    template: String,
    items: String,
    /// The item's position in the items field.
    index: u32,
    /// The parameters of the template's function type that take the item and its index.
    item: String,
    index_param: Option<String>,
}

/// Realizes one item of an element's list from a request in JSON, and returns the realized
/// item's id. The next flush writes its content.
pub fn session_realize_item(
    session: &mut Session,
    request_json: &str,
) -> Result<u32, SessionError> {
    let asked: RealizeItemRequest = request(request_json, "The item request")?;
    session_realize(
        session,
        RealizeItem {
            node: asked.node,
            template: &asked.template,
            items: &asked.items,
            index: asked.index,
            item: &asked.item,
            index_param: asked.index_param.as_deref(),
        },
    )
}

/// Realizes one item of an element's list, and returns the realized item's id. The next flush
/// writes its content.
pub fn session_realize(
    session: &mut Session,
    request: RealizeItem<'_>,
) -> Result<u32, SessionError> {
    session.realize_item(request).map_err(runtime)
}

/// Releases a realized item by its id. The next flush frees its content.
pub fn session_release_item(session: &mut Session, item: u32) -> Result<(), SessionError> {
    session.release_item(item).map_err(runtime)
}

#[derive(Debug, Serialize)]
struct ItemFailureResponse {
    item: u32,
    diagnostics: Vec<NxDiagnostic>,
}

/// The realized items the last successful flush emptied because their content failed, as JSON:
/// `[{ "item": 3, "diagnostics": [ … ] }]`, in the order the flush visited them.
pub fn session_item_failures(session: &Session) -> Result<String, SessionError> {
    let failures: Vec<ItemFailureResponse> = session
        .item_failures()
        .iter()
        .map(|failure| ItemFailureResponse {
            item: failure.item,
            diagnostics: runtime_diagnostics_to_api(&failure.error),
        })
        .collect();
    serde_json::to_string(&failures).map_err(|error| {
        SessionError::Transport(format!("The item failures do not serialize: {error}"))
    })
}

/// Flushes the session, and returns its batch, or `None` when there is nothing to say. A flush
/// that fails names the inputs it discarded in its first diagnostic's note.
pub fn session_flush(session: &mut Session) -> Result<Option<Vec<u8>>, SessionError> {
    session.flush().map_err(flush_failure)
}

/// Resets the session, and returns the batch that builds its output from nothing.
pub fn session_reset(session: &mut Session) -> Result<Vec<u8>, SessionError> {
    session.reset().map_err(flush_failure)
}

/// Swaps the program of `artifact` into the session, and returns the reset batch that builds
/// the new program's output from nothing, in the next epoch. Each component instance keeps its
/// state where the new program declares that state as the old one did; [`ReloadOptions`]'s
/// `reset_all` starts every instance over. A reload that fails, with the new program's
/// diagnostics or the runtime's, changes nothing: the session still runs the old program.
pub fn session_reload(
    session: &mut Session,
    artifact: &ProgramArtifact,
    options: ReloadOptions,
) -> Result<Vec<u8>, SessionError> {
    let program = link_program_artifact(artifact).map_err(SessionError::Diagnostics)?;
    session
        .reload(&program, options)
        .map(|reloaded| reloaded.batch)
        .map_err(runtime)
}

/// What the session's last successful reload did to the state of its component instances, as
/// JSON: `{ "all": false, "changed": [{ "component", "module", "path" }], "below": [ … ],
/// "unmatched": [ … ] }`, or `null` for a session that has not reloaded.
pub fn session_reload_report(session: &Session) -> String {
    match session.reload_report() {
        Some(report) => report.to_json(),
        None => "null".to_string(),
    }
}

/// Backs out the session's last successful flush, reset or reload, whose batch the host did
/// not apply, and returns the inputs that are gone with it as a JSON array, each written as a
/// failed flush's note writes it: `["dispatch 3", "realizeItem 2"]`. Fails with
/// `nx-session-undo` when the session keeps no undo (`keepUndo`) or has nothing to undo.
pub fn session_undo_flush(session: &mut Session) -> Result<String, SessionError> {
    let discarded = session.undo_flush().map_err(runtime)?;
    serde_json::to_string(&discarded_inputs(&discarded)).map_err(|error| {
        SessionError::Transport(format!("The discarded inputs do not serialize: {error}"))
    })
}
