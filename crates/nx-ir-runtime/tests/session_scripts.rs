//! Session scripts and the runtime goldens (`specs/value-stream/README.md`): every script under
//! `specs/value-stream/runtime/` is run through a session, and the batches the session writes
//! and what a mirror reads after each step must be the recorded ones, byte for byte.
//!
//! <para>With `NX_UPDATE_CORPUS=1` and `--features metered` the test writes them instead, and
//! first writes a script for every component lifecycle of the conformance corpus and for the
//! roots listed here. Each step's meter report is recorded with it; the default build counts
//! none, and compares everything else.</para>

mod common;

use common::scripts::{on_a_deep_stack, pretty, run, run_watched, without_meter, PROBING};
use common::{corpus_root, load_corpus, CorpusProgram};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Function roots that have a script beside the corpus lifecycles: `(program, module, function)`.
const FUNCTION_ROOTS: &[(&str, &str, &str)] = &[
    ("rows", "main.nx", "fourRows"),
    ("rows-function", "main.nx", "fourRows"),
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
    on_a_deep_stack(run_every_session_script);
}

fn run_every_session_script() {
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
        // A script tuned to a fuel count is compared once its limit is tuned again.
        if std::env::var_os("NX_COMPARE_WITHOUT_COUNTS").is_some()
            && script["options"].get("maxFuel").is_some()
        {
            println!("tuned to fuel: {}", path.display());
            continue;
        }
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
        if std::env::var_os("NX_COMPARE_WITHOUT_COUNTS").is_some() {
            let recorded: Json = serde_json::from_str(&recorded).expect("the expectations");
            assert_eq!(
                pretty(&without_counts(recorded)),
                pretty(&without_counts(expected.clone())),
                "{}",
                expected_path.display()
            );
        } else if cfg!(feature = "metered") {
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

/// What a run recorded, without its fuel and meter counts: what a change of the counting rule
/// leaves as it was (`NX_COMPARE_WITHOUT_COUNTS`).
fn without_counts(recorded: Json) -> Json {
    let mut recorded = without_meter(recorded);
    if let Some(start) = recorded["start"].as_object_mut() {
        start.remove("fuel");
    }
    for step in recorded["steps"].as_array_mut().into_iter().flatten() {
        if let Some(step) = step.as_object_mut() {
            step.remove("fuel");
        }
    }
    recorded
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
fn identity(session: &nx_ir_runtime::Session) -> Json {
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
    on_a_deep_stack(record_the_identity_paths);
}

fn record_the_identity_paths() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    let mut programs: BTreeMap<String, BTreeMap<String, Json>> = BTreeMap::new();
    for path in scripts_on_disk() {
        let script: Json =
            serde_json::from_str(&fs::read_to_string(&path).expect("a script")).expect("a script");
        let name = path
            .file_name()
            .expect("a script's name")
            .to_string_lossy()
            .trim_end_matches(".json")
            .to_string();
        let program = script["program"].as_str().expect("program").to_string();
        // A script tuned to a fuel count is compared once its limit is tuned again.
        if std::env::var_os("NX_COMPARE_WITHOUT_COUNTS").is_some()
            && script["options"].get("maxFuel").is_some()
        {
            let recorded: Json = serde_json::from_str(
                &fs::read_to_string(identity_root().join(format!("{program}.json")))
                    .expect("the identity record"),
            )
            .expect("the identity record");
            programs
                .entry(program)
                .or_default()
                .insert(name.clone(), recorded[&name].clone());
            continue;
        }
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
        programs
            .entry(program)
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

/// Collects every file path under `dir`, relative to `root`, with `/` between its components.
fn walked_paths(root: &Path, dir: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("the directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            walked_paths(root, &path, found);
        } else {
            let relative = path.strip_prefix(root).expect("under the root");
            let names: Vec<_> = relative
                .components()
                .map(|name| name.as_os_str().to_string_lossy().to_string())
                .collect();
            found.push(names.join("/"));
        }
    }
}

/// The paths git tracks or would track (untracked files that are not ignored), or `None` where git
/// or its index is not available (a source archive). The index keeps both spellings of a clash
/// even on a volume that can hold only one of them, which the disk does not.
fn tracked_paths(repository: &Path) -> Option<Vec<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repository)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let paths: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// The groups of files and directories among `paths` (and every directory above them) whose
/// spellings differ only by case, each group sorted.
fn case_clashes(paths: &[String]) -> Vec<Vec<String>> {
    let mut spellings: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in paths {
        for (at, character) in path.char_indices().chain([(path.len(), '/')]) {
            if character == '/' {
                let prefix = &path[..at];
                spellings
                    .entry(prefix.to_lowercase())
                    .or_default()
                    .insert(prefix.to_string());
            }
        }
    }
    spellings
        .into_values()
        .filter(|found| found.len() > 1)
        .map(|found| found.into_iter().collect())
        .collect()
}

/// Script and golden names come from module and root names, and their directories from program
/// names, which may differ only by case (a component `Page` and a function `page`). macOS and
/// Windows checkouts can't hold two such files or directories side by side, so no two paths may
/// differ only by case in any component.
///
/// <para>The paths are the ones git tracks in the whole repository, so the test can fail on those
/// systems too; without git it walks `specs/` on the disk, which shows a clash only on a
/// case-sensitive volume.</para>
#[test]
fn no_spec_paths_differ_only_by_case() {
    let repository = corpus_root().join("../..");
    let paths = tracked_paths(&repository).unwrap_or_else(|| {
        let specs = corpus_root().join("..");
        let mut found = Vec::new();
        walked_paths(&specs, &specs, &mut found);
        found
    });
    assert!(paths.len() > 100, "only {} paths were found", paths.len());
    let clashes = case_clashes(&paths);
    assert!(
        clashes.is_empty(),
        "paths that differ only by case: {clashes:?}"
    );
}

/// `case_clashes` names files and directories alike, and nothing else.
#[test]
fn case_clashes_cover_files_and_directories() {
    let paths = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert!(case_clashes(&paths(&["a/b.json", "a/c.json", "A.json", "b/a"])).is_empty());
    assert_eq!(
        case_clashes(&paths(&[
            "rows/main.nx--Page.json",
            "rows/main.nx--page.json"
        ])),
        vec![paths(&[
            "rows/main.nx--Page.json",
            "rows/main.nx--page.json"
        ])]
    );
    // Directories that hold no file of the same name.
    assert_eq!(
        case_clashes(&paths(&["runtime/Rows/a.json", "runtime/rows/b.json"])),
        vec![paths(&["runtime/Rows", "runtime/rows"])]
    );
    assert_eq!(
        case_clashes(&paths(&["X/y/one", "x/Y/two"])),
        vec![paths(&["X", "x"]), paths(&["X/y", "x/Y"])]
    );
}

/// The run a failed flush made before it failed, which the session reports nothing of (review
/// RF89): the hand-made image of a stateless `Shell` whose body names an abstract `Missing`
/// (`specs/ir-templates/run/`, review RF65) fails its flush once `on` places `Shell`. The
/// diagnostic, the fuel and the meter events the failed run charged, the fuel the session reports
/// after it and the tree after the rollback are the same with `Shell` folded and with folding
/// off (a level bound of 0), and are recorded in `failed-call.json`, which TypeScript's
/// `templates.test.mjs` checks in its metered build. A failed run leaves the fuel the session
/// reports where the start left it, in both runtimes (review RF87).
#[cfg(feature = "metered")]
#[test]
fn a_failed_flush_charges_what_the_unfolded_engine_charged() {
    use nx_ir_runtime::{Environment, Program, Session, SessionOptions};
    let dir = corpus_root().join("../ir-templates/run");
    let image = fs::read(dir.join("body-naming-an-abstract-component.nxir")).expect("the image");
    let program = Program::prepare(image).expect("the program");
    let off = common::properties(Some(&json!({ "on": false })));
    let on = common::properties(Some(&json!({ "on": true })));
    let run = |unfolded: bool| -> Json {
        nx_ir_runtime::set_fold_bounds(unfolded.then_some((Some(0), None, None)));
        let (mut session, _) = Session::start(
            &program,
            "page",
            &off,
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the session starts");
        let start = session.fuel_spent();
        let _ = session.take_meter_report();
        let _ = session.take_failed_call();
        session.set_arguments(&on).expect("set the arguments");
        let before = session.fuel_spent();
        let failure = session.flush().expect_err("the flush fails");
        nx_ir_runtime::set_fold_bounds(None);
        let (fuel, report) = session.take_failed_call().expect("the failed run");
        assert_eq!(
            session.fuel_spent(),
            before,
            "the failed flush moved the fuel"
        );
        let diagnostic = &failure.error.diagnostics[0];
        json!({
            "code": diagnostic.code,
            "message": diagnostic.message,
            "fuel": fuel,
            "meter": serde_json::from_str::<Json>(&report.to_json()).expect("a report")["sites"],
            "startFuel": start,
            "fuelAfter": session.fuel_spent(),
            "liveNodes": session.live_nodes(),
        })
    };
    let folded = run(false);
    let unfolded = run(true);
    assert_eq!(
        folded, unfolded,
        "the fold moved what the failed run charged"
    );
    let recorded = json!({ "body-naming-an-abstract-component": folded });
    let path = dir.join("failed-call.json");
    if updating() {
        fs::write(&path, pretty(&recorded)).expect("failed-call.json");
    }
    let held: Json =
        serde_json::from_str(&fs::read_to_string(&path).expect("failed-call.json")).expect("json");
    assert_eq!(
        held, recorded,
        "failed-call.json is stale; run with NX_UPDATE_CORPUS=1"
    );
}
