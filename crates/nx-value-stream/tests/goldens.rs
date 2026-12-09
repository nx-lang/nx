//! The golden streams in `specs/value-stream/`: producer streams built from every conformance
//! corpus function result and from positional diffs, hand-built streams for what a positional
//! diff never writes, and dispatch batches.
//!
//! <para>Each directory holds an `expected.json` that maps a golden's name to its source and the
//! tagged value the mirror reads back after each batch, and a `<name>.nxcs` file with its batches
//! end to end. The tests rebuild every golden and compare it with the committed bytes. Run with
//! `NX_UPDATE_CORPUS=1` to rewrite them after an intended change, then review the diff.</para>

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nx_ir::{NxIrArtifact, NxIrImage};
use nx_value::NxValue;
use nx_value_stream::mirror::HostMirror;
use nx_value_stream::schema::{float_as_int, Declared};
use nx_value_stream::wire::{decode_batch, decode_dispatch, split_batches, type_kind};
use nx_value_stream::{dispatch, ReferenceProducer, Schema};
use serde_json::{json, Value as Json};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn goldens_dir() -> PathBuf {
    repo_root().join("specs/value-stream")
}

fn corpus_dir() -> PathBuf {
    repo_root().join("specs/ir-conformance")
}

fn update_requested() -> bool {
    std::env::var_os("NX_UPDATE_CORPUS").is_some()
}

/// A golden's file name: `/` is written `__` and `::` is written `--`.
fn file_name(key: &str) -> String {
    format!("{}.nxcs", key.replace('/', "__").replace("::", "--"))
}

/// One golden as the tests build it: its name, a source description, its batches, and the
/// tagged value after each batch. Dispatch goldens carry their inputs instead of values.
struct Golden {
    name: String,
    entry: Json,
    bytes: Vec<u8>,
}

/// Writes a directory's goldens under the update flag, or compares them with the committed ones.
fn check_dir(dir: &str, goldens: Vec<Golden>, failures: &mut Vec<String>) {
    let path = goldens_dir().join(dir);
    let mut expected = serde_json::Map::new();
    for golden in &goldens {
        expected.insert(golden.name.clone(), golden.entry.clone());
    }
    let expected_text = serde_json::to_string_pretty(&Json::Object(expected)).unwrap() + "\n";
    if update_requested() {
        if path.exists() {
            fs::remove_dir_all(&path).unwrap();
        }
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("expected.json"), &expected_text).unwrap();
        for golden in &goldens {
            fs::write(path.join(file_name(&golden.name)), &golden.bytes).unwrap();
        }
        return;
    }
    match fs::read_to_string(path.join("expected.json")) {
        Ok(text) if text == expected_text => {}
        Ok(_) => failures.push(format!("{dir}/expected.json is stale")),
        Err(_) => failures.push(format!("{dir}/expected.json is missing")),
    }
    for golden in &goldens {
        let file = path.join(file_name(&golden.name));
        match fs::read(&file) {
            Ok(bytes) if bytes == golden.bytes => {}
            Ok(_) => failures.push(format!("{dir}/{} differs", file_name(&golden.name))),
            Err(_) => failures.push(format!("{dir}/{} is missing", file_name(&golden.name))),
        }
    }
}

fn report(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "goldens are stale (run with NX_UPDATE_CORPUS=1 after an intended change):\n{}",
        failures.join("\n")
    );
}

/// Applies a golden's batches to a fresh mirror and returns the tagged value after each.
fn mirror_values(bytes: &[u8]) -> (HostMirror, Vec<Json>) {
    let (mirror, values, _) = mirror_values_and_items(bytes);
    (mirror, values)
}

/// [`mirror_values`], with the realized items after each batch.
fn mirror_values_and_items(bytes: &[u8]) -> (HostMirror, Vec<Json>, Vec<Json>) {
    let mut mirror = HostMirror::new();
    let mut values = Vec::new();
    let mut items = Vec::new();
    for batch in split_batches(bytes).unwrap() {
        mirror
            .apply(batch)
            .unwrap_or_else(|e| panic!("the mirror refuses a batch: {e}"));
        values.push(mirror.read_tagged());
        items.push(mirror.read_items_tagged());
    }
    (mirror, values, items)
}

/// Whether any batch of a golden left a realized item.
fn any_items(items: &[Json]) -> bool {
    items
        .iter()
        .any(|items| items.as_array().is_some_and(|items| !items.is_empty()))
}

// ------------------------------------------------------------------------- corpus programs

struct Program {
    name: String,
    schema: Schema,
    results: BTreeMap<String, NxValue>,
    keys: Vec<String>,
}

fn load_program(dir: &Path) -> Option<Program> {
    let program: Json =
        serde_json::from_str(&fs::read_to_string(dir.join("program.json")).ok()?).ok()?;
    let results_text = fs::read_to_string(dir.join("expected/results.json")).ok()?;
    let results: BTreeMap<String, NxValue> = serde_json::from_str(&results_text).unwrap();
    let mut artifacts: Vec<NxIrArtifact> = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dir.join("expected"))
        .unwrap()
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".stripped.nxir") {
            let bytes = fs::read(entry.path()).unwrap();
            artifacts.push(NxIrImage::open(&bytes).unwrap().to_artifact());
        }
    }
    let entry = program["entry"].as_str()?.to_string();
    let order = nx_value_stream::link_order(&artifacts, &entry);
    let linked: Vec<&NxIrArtifact> = order.iter().map(|i| &artifacts[*i]).collect();
    let schema = Schema::from_modules(&linked).unwrap();
    let mut keys = Vec::new();
    for entrypoint in program["entrypoints"].as_array().into_iter().flatten() {
        let mut key = format!(
            "{}::{}",
            entrypoint["module"].as_str().unwrap(),
            entrypoint["function"].as_str().unwrap()
        );
        if let Some(case) = entrypoint["case"].as_str() {
            key = format!("{key}#{case}");
        }
        if results.contains_key(&key) && !keys.contains(&key) {
            keys.push(key);
        }
    }
    Some(Program {
        name: dir.file_name()?.to_string_lossy().to_string(),
        schema,
        results,
        keys,
    })
}

fn corpus_programs() -> Vec<Program> {
    let mut dirs: Vec<_> = fs::read_dir(corpus_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.path().join("program.json").exists())
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.iter().filter_map(|dir| load_program(dir)).collect()
}

/// A float as a read-back may hold it: the int the untyped-position rule writes it as, where
/// it would write one. A read-back does not say which positions were typed, so the comparison
/// takes an integral float and its int as one number everywhere.
fn number(value: f64) -> NxValue {
    match float_as_int(value, Declared::Any) {
        Some(int) => NxValue::Int(int),
        None if value.is_nan() => NxValue::Float(f64::NAN),
        None => NxValue::Float(value),
    }
}

/// Normalizes a value for comparison with a read-back: `null` as the empty value, `int32` and
/// `float32` widened, an integral float as its int, and handler tokens renumbered by order of
/// first appearance.
fn normalize(value: &NxValue, tokens: &mut Vec<String>) -> NxValue {
    match value {
        NxValue::Null => NxValue::empty(),
        NxValue::Int32(v) => NxValue::Int(i64::from(*v)),
        NxValue::Float32(v) => number(f64::from(*v)),
        NxValue::Float(v) => number(*v),
        NxValue::Array(items) => {
            NxValue::Array(items.iter().map(|v| normalize(v, tokens)).collect())
        }
        NxValue::Record {
            type_name,
            properties,
        } => {
            let mut out = BTreeMap::new();
            for (name, value) in properties {
                let value = if type_name.as_deref() == Some("ActionHandler") && name == "token" {
                    let token = format!("{value:?}");
                    let order = tokens.iter().position(|t| *t == token).unwrap_or_else(|| {
                        tokens.push(token);
                        tokens.len() - 1
                    });
                    NxValue::Int(order as i64)
                } else {
                    normalize(value, tokens)
                };
                out.insert(name.clone(), value);
            }
            NxValue::Record {
                type_name: type_name.clone(),
                properties: out,
            }
        }
        other => other.clone(),
    }
}

fn same_value(a: &NxValue, b: &NxValue) -> bool {
    let (a, b) = (normalize(a, &mut Vec::new()), normalize(b, &mut Vec::new()));
    // NaN compares unequal to itself; compare through JSON text, which spells it alike.
    a == b || format!("{a:?}") == format!("{b:?}")
}

fn producer_goldens(failures: &mut Vec<String>) -> usize {
    let mut count = 0;
    for program in corpus_programs() {
        let mut goldens = Vec::new();
        for key in &program.keys {
            let value = &program.results[key];
            let mut producer = ReferenceProducer::new(program.schema.clone());
            let bytes = producer
                .update(value)
                .unwrap_or_else(|e| panic!("{}/{key}: the producer fails: {e}", program.name));
            let mut again = ReferenceProducer::new(program.schema.clone());
            assert_eq!(
                again.update(value).unwrap(),
                bytes,
                "{}/{key}: two runs write different bytes",
                program.name
            );
            let (mirror, values) = mirror_values(&bytes);
            let read = mirror.read_value();
            if !same_value(&read, value) {
                failures.push(format!(
                    "{}/{key}: the mirror reads back\n  {}\nnot\n  {}",
                    program.name,
                    read.to_json_string().unwrap(),
                    value.to_json_string().unwrap()
                ));
            }
            goldens.push(Golden {
                name: key.clone(),
                entry: json!({ "source": format!("{}/{key}", program.name), "values": values }),
                bytes,
            });
            count += 1;
        }
        check_dir(&format!("producer/{}", program.name), goldens, failures);
    }
    count
}

#[test]
fn producer_goldens_round_trip_every_corpus_result() {
    let mut failures = Vec::new();
    let count = producer_goldens(&mut failures);
    assert!(count > 100, "only {count} corpus results");
    report(failures);
}

// ------------------------------------------------------------------------- positional diffs

fn diff_goldens(failures: &mut Vec<String>) {
    let programs = corpus_programs();
    let mut goldens = Vec::new();
    for case in support::diff_cases() {
        let schema = match &case.program {
            Some(name) => programs
                .iter()
                .find(|p| p.name == *name)
                .unwrap_or_else(|| panic!("no corpus program {name}"))
                .schema
                .clone(),
            None => support::rows_schema(),
        };
        let mut producer = ReferenceProducer::new(schema);
        let mut bytes = Vec::new();
        for value in &case.values {
            bytes.extend(producer.update(value).unwrap());
        }
        let (mirror, values) = mirror_values(&bytes);
        let last = case.values.last().unwrap();
        if !same_value(&mirror.read_value(), last) {
            failures.push(format!("diff {}: the last read-back differs", case.name));
        }
        goldens.push(Golden {
            name: case.name.to_string(),
            entry: json!({
                "source": case.description,
                "inputs": case.values.iter().map(|v| serde_json::from_str::<Json>(&v.to_json_string().unwrap()).unwrap()).collect::<Vec<_>>(),
                "values": values,
            }),
            bytes,
        });
    }
    check_dir("diffs", goldens, failures);
}

#[test]
fn positional_diff_goldens() {
    let mut failures = Vec::new();
    diff_goldens(&mut failures);
    report(failures);
}

// ------------------------------------------------------------------------- hand-built and dispatch

#[test]
fn hand_built_goldens() {
    let mut failures = Vec::new();
    let mut goldens = Vec::new();
    for case in support::hand_cases() {
        let mut bytes = Vec::new();
        for batch in &case.batches {
            bytes.extend(batch.encode());
        }
        let (_, values, items) = mirror_values_and_items(&bytes);
        let mut entry = json!({ "source": case.description, "values": values });
        // The realized items after each batch, for a golden that realizes any.
        if any_items(&items) {
            entry["items"] = Json::Array(items);
        }
        goldens.push(Golden {
            name: case.name.to_string(),
            entry,
            bytes,
        });
    }
    check_dir("hand", goldens, &mut failures);
    report(failures);
}

#[test]
fn dispatch_goldens() {
    let mut failures = Vec::new();
    let mut goldens = Vec::new();
    for case in support::dispatch_cases() {
        let bytes = dispatch::encode_dispatch(case.epoch, case.sequence, &case.dispatches).unwrap();
        decode_dispatch(&bytes).unwrap();
        goldens.push(Golden {
            name: case.name.to_string(),
            entry: json!({
                "source": case.description,
                "epoch": case.epoch,
                "sequence": case.sequence,
                "dispatches": case.dispatches.iter().map(|(token, value)| json!({
                    "token": token,
                    "value": dispatch::host_value_to_json(value),
                })).collect::<Vec<_>>(),
            }),
            bytes,
        });
    }
    check_dir("dispatch", goldens, &mut failures);
    report(failures);
}

// ------------------------------------------------------------------------- refused batches

/// Every refused golden: the mirror applies its prefix, then refuses the last batch and stays
/// unchanged. A structural refusal is `decode_batch`'s; a semantic one decodes and the mirror
/// refuses it. A dispatch refusal is a dispatch batch with no prefix that `decode_dispatch`
/// refuses. The JavaScript tests run the same files through `decodeBatch` and `HostMirror`.
#[test]
fn refused_goldens() {
    let mut failures = Vec::new();
    let mut goldens = Vec::new();
    for case in support::refused_cases() {
        let mut bytes = Vec::new();
        for batch in &case.prefix {
            bytes.extend(batch.encode());
        }
        let refused_at = bytes.len();
        if case.kind == support::DISPATCH {
            assert!(
                decode_dispatch(&case.refused).is_err(),
                "{}: decode_dispatch accepts the batch",
                case.name
            );
            bytes.extend(&case.refused);
            goldens.push(Golden {
                name: case.name.to_string(),
                entry: json!({
                    "source": case.description,
                    "kind": case.kind,
                    "refusedAt": refused_at,
                    "values": [],
                }),
                bytes,
            });
            continue;
        }
        let (mut mirror, values) = mirror_values(&bytes);
        let before = (
            mirror.read_tagged(),
            mirror.read_items_tagged(),
            mirror.epoch(),
            mirror.next_sequence(),
        );
        let decoded = decode_batch(&case.refused);
        match case.kind {
            support::STRUCTURAL => assert!(
                decoded.is_err(),
                "{}: decode_batch accepts a structurally refused batch",
                case.name
            ),
            _ => {
                if let Err(e) = decoded {
                    panic!("{}: a semantic case does not decode: {e}", case.name);
                }
            }
        }
        let error = mirror.apply(&case.refused);
        assert!(
            error.is_err(),
            "{}: the mirror accepts the batch",
            case.name
        );
        assert_eq!(
            (
                mirror.read_tagged(),
                mirror.read_items_tagged(),
                mirror.epoch(),
                mirror.next_sequence()
            ),
            before,
            "{}: a refused batch changed the mirror",
            case.name
        );
        bytes.extend(&case.refused);
        goldens.push(Golden {
            name: case.name.to_string(),
            entry: json!({
                "source": case.description,
                "kind": case.kind,
                "refusedAt": refused_at,
                "values": values,
            }),
            bytes,
        });
    }
    check_dir("refused", goldens, &mut failures);
    report(failures);
}

// ------------------------------------------------------------------------- the committed goldens

/// Every committed golden: the mirror reads back its recorded values, and decoding and encoding
/// each batch again gives its bytes.
#[test]
fn committed_goldens_apply_and_reencode() {
    let root = goldens_dir();
    let mut dirs = vec![root.join("hand"), root.join("diffs"), root.join("dispatch")];
    let mut producer: Vec<_> = fs::read_dir(root.join("producer"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    producer.sort();
    dirs.extend(producer);
    let mut checked = 0;
    for dir in dirs {
        let expected: serde_json::Map<String, Json> =
            serde_json::from_str(&fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
        let is_dispatch = dir.ends_with("dispatch");
        for (name, entry) in &expected {
            let bytes = fs::read(dir.join(file_name(name))).unwrap();
            for batch in split_batches(&bytes).unwrap() {
                let reencoded = if is_dispatch {
                    decode_dispatch(batch).unwrap().encode()
                } else {
                    decode_batch(batch).unwrap().encode()
                };
                assert_eq!(
                    reencoded,
                    batch,
                    "{}: {name} re-encodes differently",
                    dir.display()
                );
            }
            if !is_dispatch {
                let (_, values, items) = mirror_values_and_items(&bytes);
                assert_eq!(
                    &Json::Array(values),
                    &entry["values"],
                    "{}: {name}",
                    dir.display()
                );
                assert_eq!(any_items(&items), entry.get("items").is_some());
                if let Some(expected) = entry.get("items") {
                    assert_eq!(&Json::Array(items), expected, "{}: {name}", dir.display());
                }
            }
            checked += 1;
        }
    }
    assert!(checked > 100);
}

/// Whether a stream defines a type of kind `6`, the `$content` type of a deferred markup formula.
fn defines_content_type(bytes: &[u8]) -> bool {
    split_batches(bytes).unwrap().into_iter().any(|batch| {
        decode_batch(batch)
            .unwrap()
            .types
            .iter()
            .any(|ty| ty.kind == type_kind::CONTENT)
    })
}

/// The reference producer writes a `$content` record where a value holds markup that waits for a
/// place, and the mirror reads it. A session places every such formula itself, so no session
/// stream defines the type.
#[test]
fn a_content_type_is_read_from_a_producer_stream_and_no_session_stream_holds_one() {
    let dir = goldens_dir().join("producer/environment-placed-content");
    let expected: serde_json::Map<String, Json> =
        serde_json::from_str(&fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
    let mut with_content = 0;
    for (name, entry) in &expected {
        let bytes = fs::read(dir.join(file_name(name))).unwrap();
        if defines_content_type(&bytes) {
            let (_, values) = mirror_values(&bytes);
            assert_eq!(&Json::Array(values), &entry["values"], "{name}");
            with_content += 1;
        }
    }
    assert!(with_content > 0, "no producer golden holds a content type");

    let mut sessions = 0;
    for program in fs::read_dir(goldens_dir().join("runtime"))
        .unwrap()
        .flatten()
    {
        for file in fs::read_dir(program.path()).unwrap().flatten() {
            let path = file.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "nxcs")
            {
                assert!(
                    !defines_content_type(&fs::read(&path).unwrap()),
                    "{} defines a content type",
                    path.display()
                );
                sessions += 1;
            }
        }
    }
    assert!(sessions >= 15, "only {sessions} session streams");
}
