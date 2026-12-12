//! The build model: a root evaluated through the value-evaluation APIs, with every authored
//! component replaced by what the bare component lifecycle renders for its props, its initial
//! state and the environment of its place. It keeps nothing and shares no instantiation code
//! with the engine, so it is what the engine's first batch is checked against.

use super::*;
use crate::{ComponentInit, ComponentInstance, LinkOptions, PreparedModule, RuntimeOptions};
use nx_value_stream::ReferenceProducer;
use std::path::PathBuf;

fn value(json: &serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).expect("a canonical value")
}

pub(crate) fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance")
}

/// A corpus program's manifest and its prepared modules, by identity.
pub(crate) fn corpus(name: &str) -> (serde_json::Value, BTreeMap<String, PreparedModule>) {
    let dir = corpus_root().join(name);
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("program.json")).expect("program.json"),
    )
    .expect("program.json");
    let modules = manifest["emit"]
        .as_array()
        .expect("emit")
        .iter()
        .map(|identity| {
            let identity = identity.as_str().expect("identity").to_string();
            let path = dir
                .join("expected")
                .join(format!("{}.nxir", identity.replace('/', "__")));
            let bytes = std::fs::read(&path).expect("an image");
            let module = PreparedModule::prepare(bytes).expect("the reader accepts the image");
            (identity, module)
        })
        .collect();
    (manifest, modules)
}

pub(crate) fn link(modules: &BTreeMap<String, PreparedModule>, entry: &str) -> Program {
    Program::link(
        &modules[entry],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("the program links")
}

/// The names of a function entrypoint's parameters, in order.
fn parameters(program: &Program, function: &str) -> Vec<String> {
    let entry = &program.data.entry;
    let Some((_, declaration)) = entry.entrypoint(&entry.function_entrypoints, function) else {
        return Vec::new();
    };
    match &declaration.kind {
        crate::module::DeclarationKind::Function(function) => function
            .params
            .iter()
            .map(|param| param.name.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

/// The build model of a root.
struct Model<'a> {
    program: &'a Program,
    options: RuntimeOptions,
    /// How many component instances the model has rendered. A lifecycle numbers its handlers
    /// from one, so the model writes each token with its instance's number.
    instances: std::cell::Cell<u32>,
}

/// The model's own failure for a descriptor that holds a handler and is rendered under no
/// instance: a root function's value. The lifecycle resolves a handler record through a parent
/// instance only, so the model cannot express such a root.
const UNPARENTED_HANDLER: &str = "model-unparented-handler";
/// The model's own failure for an authored component of a linked module, which the lifecycle
/// does not render.
const LINKED_COMPONENT: &str = "model-linked-component";

/// Whether the model stopped because the value-evaluation APIs cannot express the root, and not
/// because the root fails. Both codes are the model's own, raised before it calls the lifecycle.
fn inexpressible(error: &crate::NxIrRuntimeError) -> bool {
    let code = error.diagnostics[0].code;
    code == LINKED_COMPONENT || code == UNPARENTED_HANDLER
}

fn is_handler_record(value: &NxValue) -> bool {
    matches!(value, NxValue::Record { type_name: Some(name), .. } if name == "ActionHandler")
}

impl Model<'_> {
    fn options(&self, environment: &Environment) -> RuntimeOptions {
        RuntimeOptions {
            environment: environment.clone(),
            ..self.options.clone()
        }
    }

    fn root(
        &self,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        environment: &Environment,
    ) -> Result<NxValue> {
        let entry = &self.program.data.entry;
        if entry
            .entrypoint(&entry.function_entrypoints, root)
            .is_some()
        {
            let function = NxValue::from_json_str(
                &serde_json::json!({
                    "$type": "Function",
                    "module": &*entry.identity,
                    "name": root,
                })
                .to_string(),
            )
            .expect("a function record");
            let value =
                self.program
                    .call_function(&function, arguments, &self.options(environment))?;
            self.expand(value, environment, None)
        } else {
            self.render(root, arguments, environment, None)
        }
    }

    /// What the bare lifecycle renders for a component, with the components in it expanded.
    fn render(
        &self,
        component: &str,
        props: &BTreeMap<String, NxValue>,
        environment: &Environment,
        parent: Option<&ComponentInstance>,
    ) -> Result<NxValue> {
        // The lifecycle renders a component of the entry module only, and a linked module's
        // component rendered in a program of its own would lose the entry's provides.
        let entry = &self.program.data.entry;
        if entry
            .entrypoint(&entry.component_entrypoints, component)
            .is_none()
        {
            return crate::error::fail(LINKED_COMPONENT, component.to_string());
        }
        if parent.is_none() && props.values().any(is_handler_record) {
            return crate::error::fail(UNPARENTED_HANDLER, component.to_string());
        }
        let program = self.program;
        let init = ComponentInit {
            parent,
            ..ComponentInit::default()
        };
        let initialized =
            program.initialize_component(component, props, &init, &self.options(environment))?;
        let number = self.instances.get() + 1;
        self.instances.set(number);
        self.expand(
            initialized.rendered,
            environment,
            Some((&initialized.instance, number)),
        )
    }

    fn expand(
        &self,
        value: NxValue,
        environment: &Environment,
        parent: Option<(&ComponentInstance, u32)>,
    ) -> Result<NxValue> {
        Ok(match value {
            NxValue::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    match self.expand(item, environment, parent)? {
                        NxValue::Array(spliced) => out.extend(spliced),
                        NxValue::Null => {}
                        other => out.push(other),
                    }
                }
                NxValue::Array(out)
            }
            // A markup formula left in a value sits in an authored descriptor's props, which the
            // child's render places: it goes to the lifecycle as it is.
            NxValue::Record {
                type_name: Some(name),
                properties,
            } if name == crate::content::CONTENT_TYPE => NxValue::Record {
                type_name: Some(name),
                properties,
            },
            NxValue::Record {
                type_name,
                properties,
            } => {
                let authored = type_name
                    .as_deref()
                    .is_some_and(|name| self.program.data.is_component_name(name));
                if authored {
                    let descriptor = NxValue::Record {
                        type_name: type_name.clone(),
                        properties: properties.clone(),
                    };
                    let inner = environment.enter(&descriptor)?;
                    let props = crate::environment::without_env(&properties);
                    self.render(
                        type_name.as_deref().unwrap_or_default(),
                        &props,
                        &inner,
                        parent.map(|(instance, _)| instance),
                    )?
                } else {
                    let is_handler = type_name.as_deref() == Some("ActionHandler");
                    let mut expanded = BTreeMap::new();
                    for (name, value) in properties {
                        let value = match (value, parent) {
                            (NxValue::String(token), Some((_, number)))
                                if is_handler && name == "token" =>
                            {
                                NxValue::String(format!("{number}:{token}"))
                            }
                            (value, _) => self.expand(value, environment, parent)?,
                        };
                        expanded.insert(name, value);
                    }
                    NxValue::Record {
                        type_name,
                        properties: expanded,
                    }
                }
            }
            other => other,
        })
    }
}

/// What a mirror reads of a value the reference producer sends.
fn reference(program: &Program, value: &NxValue) -> std::result::Result<serde_json::Value, String> {
    let statics = match program.data.statics.get() {
        Some(Ok(statics)) => statics,
        _ => return Err("no statics".to_string()),
    };
    let mut producer = ReferenceProducer::new(statics.schema().clone());
    let batch = producer.update(value).map_err(|error| error.to_string())?;
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).map_err(|error| error.to_string())?;
    Ok(mirror.read_tagged())
}

fn code(error: &crate::NxIrRuntimeError) -> String {
    let diagnostic = &error.diagnostics[0];
    match diagnostic.limit {
        Some(limit) => format!("{}:{}", diagnostic.code, limit.name),
        None => diagnostic.code.to_string(),
    }
}

/// How a root compared.
pub(crate) enum Compared {
    /// The session built what the model built.
    Built,
    /// Both failed, with one code and one limit.
    FailedAlike,
    /// The session built, `render_once` agrees with it, and the model cannot express the root.
    Inexpressible,
    /// The session built, `render_once` agrees with it, and the model ended at `maxCallDepth`:
    /// its calls nest through the output, where the engine's holes are computations of their
    /// own.
    ModelNestsCalls,
}

/// Compares one root: the session's first batch as a mirror reads it against the model, and
/// `render_once` against the batch. Returns what disagrees.
pub(crate) fn compare(
    program: &Program,
    root: &str,
    arguments: &BTreeMap<String, NxValue>,
    environment: &Environment,
) -> std::result::Result<Compared, String> {
    let options = SessionOptions::default();
    let model = Model {
        program,
        options: RuntimeOptions::default(),
        instances: std::cell::Cell::new(0),
    }
    .root(root, arguments, environment);
    let started = Session::start(program, root, arguments, environment.clone(), &options);
    let once = program.render_once_reported(root, arguments, environment.clone(), &options);
    let (session, batch) = match (&model, started) {
        (Err(expected), Err(found)) => {
            if code(expected) != code(&found) {
                return Err(format!(
                    "the model fails with {} and the session with {}: {found}",
                    code(expected),
                    code(&found)
                ));
            }
            let Err(once) = once else {
                return Err("the session fails and render_once does not".to_string());
            };
            if code(&once) != code(&found) {
                return Err("render_once fails differently".to_string());
            }
            return Ok(Compared::FailedAlike);
        }
        (Ok(_), Err(found)) => {
            return Err(format!("only the session fails: {} {found}", code(&found)))
        }
        (Err(expected), Ok(started)) => {
            // The model evaluates the whole root as one evaluation, so its calls nest through
            // every level of output. The engine runs each hole as a computation of its own, whose
            // calls nest in nothing, and bounds how deeply output nests by the instance depth.
            let nests_calls = code(expected) == "nx-ir-resource-limit:maxCallDepth";
            if !inexpressible(expected) && !nests_calls {
                return Err(format!(
                    "only the model fails: {} {expected}",
                    code(expected)
                ));
            }
            started
        }
        (Ok(_), Ok(started)) => started,
    };
    let mut mirror = HostMirror::new();
    mirror
        .apply(&batch)
        .map_err(|error| format!("the mirror refuses the first batch: {error}"))?;
    if mirror.live_nodes() as u64 != session.live_nodes() {
        return Err(format!(
            "the mirror holds {} nodes and the session counts {}",
            mirror.live_nodes(),
            session.live_nodes()
        ));
    }
    if let Ok(model) = &model {
        let expected = reference(program, model).map_err(|error| {
            format!("the reference producer refuses the model's value: {error}")
        })?;
        let found = mirror.read_tagged();
        if expected != found {
            return Err(format!("mirror\n  {found}\nmodel\n  {expected}"));
        }
    }
    let once = once.map_err(|error| format!("only render_once fails: {error}"))?;
    // NaN is unequal to itself, and is spelled alike.
    let read = mirror.read_value();
    if once.value != read && format!("{:?}", once.value) != format!("{read:?}") {
        return Err("render_once differs from the first batch's read-back".to_string());
    }
    if once.fuel != session.fuel_spent() {
        return Err(format!(
            "render_once spent {} fuel and start {}",
            once.fuel,
            session.fuel_spent()
        ));
    }
    #[cfg(feature = "metered")]
    {
        let mut session = session;
        let (once, start) = (once.report, session.take_meter_report());
        // The time of a call is no part of what the two must agree on.
        let counts = |report: &MeterReport| -> Vec<(u64, u64)> {
            report
                .flushes
                .iter()
                .map(|flush| (flush.ops, flush.cells))
                .collect()
        };
        if once.sites != start.sites || counts(&once) != counts(&start) {
            return Err("render_once and start count differently".to_string());
        }
    }
    Ok(match &model {
        Ok(_) => Compared::Built,
        Err(error) if inexpressible(error) => Compared::Inexpressible,
        Err(_) => Compared::ModelNestsCalls,
    })
}

/// The tagged value a mirror reads from the first batch of a session started for a root, which
/// `render_once` returns as a value: the form a runtime with one kind of number compares.
fn first_batch_value(
    program: &Program,
    root: &str,
    arguments: &BTreeMap<String, NxValue>,
    environment: &Environment,
) -> std::result::Result<serde_json::Value, String> {
    let options = SessionOptions::default();
    let (_, batch) = Session::start(program, root, arguments, environment.clone(), &options)
        .map_err(|error| error.to_string())?;
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).map_err(|error| error.to_string())?;
    Ok(mirror.read_tagged())
}

/// What the runtime goldens record of `render_once` for one corpus entrypoint: the rendered
/// value as a mirror's tagged read of the first batch, the fuel and the meter report, or the
/// failure.
fn render_once_record(
    program: &Program,
    root: &str,
    arguments: &BTreeMap<String, NxValue>,
    environment: &Environment,
) -> serde_json::Value {
    let options = SessionOptions::default();
    match program.render_once_reported(root, arguments, environment.clone(), &options) {
        Ok(rendered) => {
            #[allow(unused_mut)]
            let mut record = serde_json::json!({ "fuel": rendered.fuel });
            record["value"] = match first_batch_value(program, root, arguments, environment) {
                Ok(value) => value,
                Err(message) => serde_json::json!({ "unread": message }),
            };
            #[cfg(feature = "metered")]
            {
                record["meter"] =
                    serde_json::from_str(&rendered.report.to_json()).expect("a report");
            }
            record
        }
        Err(error) => serde_json::json!({ "failure": code(&error) }),
    }
}

/// Compares what `render_once` cost for a corpus program's entrypoints with
/// `specs/value-stream/render-once/<program>.json`, or writes the file with
/// `NX_UPDATE_CORPUS=1`. The default build counts no meter report and compares the rest.
fn check_render_once(
    program: &str,
    once: serde_json::Map<String, serde_json::Value>,
) -> std::result::Result<(), String> {
    if once.is_empty() {
        return Ok(());
    }
    let path = corpus_root()
        .join("../value-stream/render-once")
        .join(format!("{program}.json"));
    let pretty = |value: &serde_json::Value| {
        let mut text = serde_json::to_string_pretty(value).expect("json");
        text.push('\n');
        text
    };
    let found = serde_json::Value::Object(once);
    if std::env::var_os("NX_UPDATE_CORPUS").is_some() {
        if !cfg!(feature = "metered") {
            return Err(
                "the goldens hold meter reports: update them with --features metered".to_string(),
            );
        }
        std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory");
        std::fs::write(&path, pretty(&found)).expect("the record");
        return Ok(());
    }
    let recorded = std::fs::read_to_string(&path)
        .map_err(|error| format!("{}: {error}; run with NX_UPDATE_CORPUS=1", path.display()))?;
    let mut recorded: serde_json::Value =
        serde_json::from_str(&recorded).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut found = found;
    // A change of the counting rule leaves everything but the counts as it was.
    let without_counts = std::env::var_os("NX_COMPARE_WITHOUT_COUNTS").is_some();
    for record in [&mut recorded, &mut found] {
        for entry in record.as_object_mut().into_iter().flatten() {
            if let Some(entry) = entry.1.as_object_mut() {
                if !cfg!(feature = "metered") || without_counts {
                    entry.remove("meter");
                }
                if without_counts {
                    entry.remove("fuel");
                }
            }
        }
        if !without_counts {
            break;
        }
    }
    if pretty(&recorded) != pretty(&found) {
        return Err(format!(
            "{}: render_once costs otherwise; after an intended change run with \
             NX_UPDATE_CORPUS=1 and --features metered\n{}",
            path.display(),
            pretty(&found)
        ));
    }
    Ok(())
}

#[test]
fn every_corpus_root_builds_what_the_model_builds() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(build_the_corpus)
        .expect("a thread")
        .join()
        .expect("the corpus builds");
}

fn build_the_corpus() {
    let mut names: Vec<_> = std::fs::read_dir(corpus_root())
        .expect("the corpus")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let (mut runs, mut built, mut failures) = (0, 0, Vec::new());
    let mut inexpressible: Vec<String> = Vec::new();
    for name in names {
        let (manifest, modules) = corpus(&name);
        let mut once = serde_json::Map::new();
        for entrypoint in manifest["entrypoints"].as_array().into_iter().flatten() {
            let module = entrypoint["module"].as_str().expect("module");
            let function = entrypoint["function"].as_str().expect("function");
            let program = link(&modules, module);
            let names = parameters(&program, function);
            let arguments: BTreeMap<String, NxValue> = entrypoint
                .get("arguments")
                .and_then(|arguments| arguments.as_array())
                .into_iter()
                .flatten()
                .zip(&names)
                .map(|(argument, name)| (name.clone(), value(argument)))
                .collect();
            let environment = Environment::root(
                entrypoint
                    .get("environment")
                    .and_then(|environment| environment.as_object())
                    .into_iter()
                    .flatten()
                    .map(|(name, entry)| (name.clone(), value(entry))),
            );
            let key = match entrypoint.get("case").and_then(|case| case.as_str()) {
                Some(case) => format!("{module}::{function}#{case}"),
                None => format!("{module}::{function}"),
            };
            once.insert(
                key,
                render_once_record(&program, function, &arguments, &environment),
            );
            runs += 1;
            match compare(&program, function, &arguments, &environment) {
                Ok(Compared::Built) => built += 1,
                Ok(Compared::FailedAlike | Compared::ModelNestsCalls) => {}
                Ok(Compared::Inexpressible) => inexpressible.push(format!("{name} {function}")),
                Err(message) => failures.push(format!("{name} {module}::{function}: {message}")),
            }
        }
        for lifecycle in manifest["lifecycles"].as_array().into_iter().flatten() {
            let module = lifecycle["module"].as_str().expect("module");
            let component = lifecycle["component"].as_str().expect("component");
            let props: BTreeMap<String, NxValue> = lifecycle
                .get("props")
                .and_then(|props| props.as_object())
                .into_iter()
                .flatten()
                .map(|(key, item)| (key.clone(), value(item)))
                .collect();
            let program = link(&modules, module);
            runs += 1;
            match compare(&program, component, &props, &Environment::default()) {
                Ok(Compared::Built) => built += 1,
                Ok(Compared::FailedAlike | Compared::ModelNestsCalls) => {}
                Ok(Compared::Inexpressible) => inexpressible.push(format!("{name} <{component}>")),
                Err(message) => failures.push(format!("{name} {module} <{component}>: {message}")),
            }
        }
        if let Err(message) = check_render_once(&name, once) {
            failures.push(message);
        }
    }
    println!(
        "{runs} corpus roots: {built} built and equal to the model, {} the model cannot express, \
         the rest failing alike",
        inexpressible.len()
    );
    println!("  the model cannot express: {}", inexpressible.join(", "));
    assert!(
        failures.is_empty(),
        "{} of {runs} roots disagree:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(built > 300, "only {built} roots built");
    // Both are pinned by value in `the_roots_the_model_cannot_express_build_these_values`.
    assert_eq!(
        inexpressible,
        ["design-tokens-theme root", "handlers root"],
        "the roots the model cannot express"
    );
}

fn rendered(program: &str, root: &str) -> serde_json::Value {
    let (_, modules) = corpus(program);
    let linked = link(&modules, "main.nx");
    let value = linked
        .render_once(
            root,
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the root renders");
    serde_json::from_str(&value.to_json_string().expect("json")).expect("json")
}

/// The two roots the model cannot express are checked against values that do not come from
/// the engine: what the source says for `handlers`, and for `design-tokens-theme` the corpus's
/// own results for the environment values each button and box reads, which ordinary evaluation
/// produced in the light and the dark mode.
#[test]
fn the_roots_the_model_cannot_express_build_these_values() {
    // `root` is a `SearchBox` with its default placeholder and a handler nothing renders.
    assert_eq!(
        rendered("handlers", "root"),
        serde_json::json!({ "$type": "TextInput", "value": "Find" })
    );

    let results: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(corpus_root().join("design-tokens-theme/expected/results.json"))
            .expect("results.json"),
    )
    .expect("results.json");
    let result = |name: &str| {
        let found = &results[format!("main.nx::{name}")];
        assert!(!found.is_null(), "no result {name}");
        found.clone()
    };
    let label = serde_json::json!({
        "$type": "TextStyle", "family": "sans-serif", "lineHeight": 1.4, "size": 14.0, "weight": 500
    });
    let button = |mode: &str| {
        serde_json::json!({
            "$type": "Box",
            "fill": result(&format!("buttonFill{mode}")),
            "radius": result("buttonRadius"),
            "paddingX": 16.0,
            "paddingY": 8.0,
            "Children": [{
                "$type": "Text", "value": "Save", "color": result(&format!("buttonText{mode}")),
                "style": label
            }]
        })
    };
    assert_eq!(
        rendered("design-tokens-theme", "root"),
        serde_json::json!({
            "$type": "Box",
            "fill": result("background"),
            "radius": 0.0, "paddingX": 0.0, "paddingY": 0.0,
            "Children": [
                button(""),
                {
                    "$type": "Box",
                    "fill": result("background#rootDark"),
                    "radius": 0.0, "paddingX": 0.0, "paddingY": 0.0,
                    "Children": [button("#rootDark")]
                }
            ]
        })
    );
}
