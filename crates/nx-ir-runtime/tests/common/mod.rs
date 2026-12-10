//! The conformance corpus as the runtime's tests read it: from disk, with nothing of the compiler.

#![allow(dead_code)]

pub mod model;
pub mod scripts;

use nx_ir_runtime::{Environment, LinkOptions, PreparedModule, Program, RuntimeOptions};
use nx_value::NxValue;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// A function to evaluate. With arguments it is a *case*, and its case name is part of its key.
pub struct Entrypoint {
    pub module: String,
    pub function: String,
    pub case: Option<String>,
    /// The canonical values to pass by position: none for an entrypoint that is not a case.
    pub arguments: Vec<NxValue>,
    /// Whether the case is one every runtime fails alike. Its diagnostic is recorded, and no
    /// result, count or input size.
    pub fails: bool,
    /// The root environment values a case is evaluated with.
    pub environment: Environment,
}

impl Entrypoint {
    /// Evaluates the entrypoint in `program` under `options`, with its root environment values.
    pub fn evaluate(
        &self,
        program: &Program,
        options: &RuntimeOptions,
    ) -> nx_ir_runtime::Result<NxValue> {
        let options = RuntimeOptions {
            environment: self.environment.clone(),
            ..options.clone()
        };
        program.evaluate_function(&self.function, &self.arguments, &options)
    }

    /// The key results, counts, failures and input sizes are kept under: `identity::function`,
    /// and `identity::function#case` for a case.
    pub fn key(&self) -> String {
        match &self.case {
            Some(case) => format!("{}::{}#{case}", self.module, self.function),
            None => format!("{}::{}", self.module, self.function),
        }
    }
}

pub struct Lifecycle {
    pub module: String,
    pub component: String,
    pub props: BTreeMap<String, NxValue>,
    pub batches: Vec<Vec<NxValue>>,
}

pub struct CorpusProgram {
    pub name: String,
    /// Each emitted module's image, by identity: with its debug section, and stripped.
    pub images: Vec<(String, Vec<u8>)>,
    pub stripped_images: Vec<(String, Vec<u8>)>,
    pub entrypoints: Vec<Entrypoint>,
    pub lifecycles: Vec<Lifecycle>,
    pub results: serde_json::Value,
    /// The code, and the argument when it names one, of the diagnostic each case marked as one
    /// that fails fails with. Empty for a program with no such case.
    pub diagnostics: serde_json::Value,
    /// What each evaluation costs, where recorded budgets below that stop it, and, for a program
    /// that records them, the input size of each case and lifecycle step.
    pub operations: serde_json::Value,
    /// What the origins report gives for each evaluation from the images with their debug
    /// sections, keyed as `results` is: an entrypoint's entries, or a lifecycle's
    /// `{ "initial", "batches" }`.
    pub origins: serde_json::Value,
}

pub fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance")
}

pub fn value(json: &serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).expect("a canonical value")
}

pub fn properties(json: Option<&serde_json::Value>) -> BTreeMap<String, NxValue> {
    json.and_then(|json| json.as_object())
        .map(|object| {
            object
                .iter()
                .map(|(key, item)| (key.clone(), value(item)))
                .collect()
        })
        .unwrap_or_default()
}

pub fn load_corpus() -> Vec<CorpusProgram> {
    let root = corpus_root();
    let mut names: Vec<String> = fs::read_dir(&root)
        .expect("the corpus directory")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let dir = root.join(&name);
            let read_json = |path: PathBuf| -> serde_json::Value {
                serde_json::from_str(
                    &fs::read_to_string(&path)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
                )
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            };
            let manifest = read_json(dir.join("program.json"));
            let text =
                |json: &serde_json::Value, key: &str| json[key].as_str().expect(key).to_string();
            let images = |suffix: &str| -> Vec<(String, Vec<u8>)> {
                manifest["emit"]
                    .as_array()
                    .expect("emit")
                    .iter()
                    .map(|identity| {
                        let identity = identity.as_str().expect("identity").to_string();
                        let path = dir
                            .join("expected")
                            .join(format!("{}{suffix}", identity.replace('/', "__")));
                        let bytes = fs::read(&path)
                            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                        (identity, bytes)
                    })
                    .collect()
            };
            CorpusProgram {
                images: images(".nxir"),
                stripped_images: images(".stripped.nxir"),
                entrypoints: manifest["entrypoints"]
                    .as_array()
                    .map(|entrypoints| {
                        entrypoints
                            .iter()
                            .map(|entrypoint| {
                                let module = text(entrypoint, "module");
                                let function = text(entrypoint, "function");
                                let case = entrypoint
                                    .get("case")
                                    .map(|case| case.as_str().expect("a case name").to_string());
                                let arguments = entrypoint.get("arguments").map(|arguments| {
                                    arguments
                                        .as_array()
                                        .expect("a list of arguments")
                                        .iter()
                                        .map(value)
                                        .collect::<Vec<_>>()
                                });
                                assert_eq!(
                                    arguments.is_some(),
                                    case.is_some(),
                                    "{name} {module}::{function}: `arguments` and `case` go together"
                                );
                                let fails = entrypoint
                                    .get("fails")
                                    .is_some_and(|fails| fails.as_bool().expect("`fails`"));
                                assert!(
                                    !fails || arguments.is_some(),
                                    "{name} {module}::{function}: only a case is marked `fails`"
                                );
                                let environment = Environment::root(
                                    entrypoint
                                        .get("environment")
                                        .and_then(|environment| environment.as_object())
                                        .into_iter()
                                        .flatten()
                                        .map(|(name, entry)| (name.clone(), value(entry))),
                                );
                                Entrypoint {
                                    module,
                                    function,
                                    case,
                                    arguments: arguments.unwrap_or_default(),
                                    fails,
                                    environment,
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                lifecycles: manifest["lifecycles"]
                    .as_array()
                    .map(|lifecycles| {
                        lifecycles
                            .iter()
                            .map(|lifecycle| Lifecycle {
                                module: text(lifecycle, "module"),
                                component: text(lifecycle, "component"),
                                props: properties(lifecycle.get("props")),
                                batches: lifecycle["batches"]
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
                                    .collect(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                results: read_json(dir.join("expected").join("results.json")),
                diagnostics: Some(dir.join("expected").join("diagnostics.json"))
                    .filter(|path| path.exists())
                    .map_or(serde_json::json!({}), read_json),
                operations: read_json(dir.join("expected").join("operations.json")),
                origins: read_json(dir.join("expected").join("origins.json")),
                name,
            }
        })
        .collect()
}

/// Prepares a program's images and returns a function that links any one of them against the
/// rest. Only the program's own modules are supplied, so an image that names the prelude links
/// it through the runtime's built-in one.
pub fn prepare_all(images: &[(String, Vec<u8>)]) -> BTreeMap<String, PreparedModule> {
    images
        .iter()
        .map(|(identity, bytes)| {
            let module = PreparedModule::prepare(bytes.clone())
                .unwrap_or_else(|error| panic!("{identity}: {error}"));
            (identity.clone(), module)
        })
        .collect()
}

pub fn link(modules: &BTreeMap<String, PreparedModule>, entry: &str) -> Program {
    let module = modules
        .get(entry)
        .unwrap_or_else(|| panic!("the corpus emits no image for {entry}"));
    Program::link(
        module,
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .unwrap_or_else(|error| panic!("{entry}: {error}"))
}

/// Canonical equality: numbers by value, so `3` and `3.0` are one value, records by their
/// fields whatever their order, and a wide integer in either of its spellings.
pub fn canonical_eq(left: &NxValue, right: &NxValue) -> bool {
    // An integer outside JavaScript's safe range is `{ "$type": "nx.int", "value": "<digits>" }`
    // in canonical JSON; in Rust it is the integer.
    let wide = |value: &NxValue| match value {
        NxValue::Record {
            type_name: Some(name),
            properties,
        } if name == "nx.int" => match properties.get("value") {
            Some(NxValue::String(digits)) => digits.parse::<i64>().ok(),
            _ => None,
        },
        NxValue::Int(value) => Some(*value),
        _ => None,
    };
    if let (Some(left), Some(right)) = (wide(left), wide(right)) {
        return left == right;
    }
    let number = |value: &NxValue| match value {
        NxValue::Int32(value) => Some(f64::from(*value)),
        NxValue::Int(value) => Some(*value as f64),
        NxValue::Float32(value) => Some(f64::from(*value)),
        NxValue::Float(value) => Some(*value),
        _ => None,
    };
    if let (Some(left), Some(right)) = (number(left), number(right)) {
        return left == right;
    }
    match (left, right) {
        (NxValue::Array(left), NxValue::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| canonical_eq(left, right))
        }
        (
            NxValue::Record {
                type_name: left_type,
                properties: left,
            },
            NxValue::Record {
                type_name: right_type,
                properties: right,
            },
        ) => {
            left_type == right_type
                && left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| canonical_eq(value, other))
                })
        }
        _ => left == right,
    }
}

pub fn json(value: &NxValue) -> String {
    value
        .to_json_string()
        .unwrap_or_else(|error| format!("<{error}>"))
}
