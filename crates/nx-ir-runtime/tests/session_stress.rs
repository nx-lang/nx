//! The session stress test: every session script's root is driven through random taps,
//! flushes, resets, argument changes and environment changes, and after every flush the session
//! must agree with the rebuild model built from its arguments, root values and component state:
//! in the value the host's mirror reads, in the component state it holds, and in what a handler
//! of the output does when it is tapped.
//!
//! <para>An environment change draws a value for some of the environment values the program
//! declares, from a small pool by the kind of the value's default, or clears them. An argument
//! change draws from the arguments the root's script gives it. One run in three has a tight
//! `maxLiveNodes`, so flushes that grow the output fail and the session restores. A root that
//! holds a templated list also has random items realized and released, between the taps that
//! insert, remove and edit the list's items.</para>
//!
//! <para>`NX_SESSION_STRESS_SEEDS` is how many seeds each root runs (default 4),
//! `NX_SESSION_STRESS_ITERATIONS` how many steps a seed takes (default 40), and
//! `NX_SESSION_STRESS_BASE_SEED` the first seed (default 1). A failure names the seed,
//! the step and the root, and `NX_SESSION_STRESS_SEED` runs that one seed again.</para>

mod common;

use common::model::{action, Random};
use common::{corpus_root, link, load_corpus, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{Environment, Program, RealizeItem, RuntimeOptions, Session, SessionOptions};
use nx_value::NxValue;
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::fs;

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Another value of the kind of `like`, from a small pool, or `like` itself for a kind with no
/// pool.
fn drawn(like: &NxValue, random: &mut Random) -> NxValue {
    match like {
        NxValue::Bool(_) => NxValue::Bool(random.below(2) == 0),
        NxValue::Int(_) | NxValue::Int32(_) => NxValue::Int(random.below(5) as i64),
        NxValue::Float(_) | NxValue::Float32(_) => NxValue::Float(random.below(5) as f64),
        NxValue::String(_) => NxValue::String(["a", "b", "fr", ""][random.below(4)].to_string()),
        other => other.clone(),
    }
}

/// What a run draws its inputs from: each declared environment value with its default, and
/// each argument the root's script names with the values the script gives it.
struct Pools {
    environment: Vec<(String, NxValue)>,
    arguments: Vec<(String, Vec<NxValue>)>,
}

impl Pools {
    fn of(program: &Program, script: &Json) -> Pools {
        let options = RuntimeOptions::default();
        let environment = program
            .environment_names()
            .into_iter()
            .filter_map(|name| {
                let default = program.environment_value(&name, &options).ok()?;
                Some((name, default))
            })
            .collect();
        let mut arguments: Vec<(String, Vec<NxValue>)> = Vec::new();
        let steps = script["steps"].as_array().into_iter().flatten();
        let given = std::iter::once(script.get("arguments"))
            .chain(steps.map(|step| step.get("setArguments")))
            .flat_map(properties);
        for (name, value) in given {
            match arguments.iter_mut().find(|(held, _)| *held == name) {
                Some((_, values)) => values.push(value),
                None => arguments.push((name, vec![value])),
            }
        }
        Pools {
            environment,
            arguments,
        }
    }

    /// Root values for some of the declared environment values; the others are cleared.
    fn environment(&self, random: &mut Random) -> Environment {
        let mut roots = Vec::new();
        for (name, default) in &self.environment {
            if random.below(3) > 0 {
                roots.push((name.clone(), drawn(default, random)));
            }
        }
        Environment::root(roots)
    }

    /// Arguments for the root: each named one is a value its script gives, another of that
    /// kind, or left out.
    fn arguments(&self, random: &mut Random) -> BTreeMap<String, NxValue> {
        let mut arguments = BTreeMap::new();
        for (name, values) in &self.arguments {
            let value = &values[random.below(values.len())];
            match random.below(4) {
                0 => {}
                1 => {
                    arguments.insert(name.clone(), drawn(value, random));
                }
                _ => {
                    arguments.insert(name.clone(), value.clone());
                }
            }
        }
        arguments
    }
}

/// Checks the session against the rebuild model, with up to two handlers tapped.
fn rebuilt(at: &str, session: &Session, mirror: &HostMirror, random: &mut Random) {
    let (first, second, actions) = (random.next(), random.next(), random.clone());
    common::model::check(at, session, mirror, &actions, |count| {
        if count == 0 {
            Vec::new()
        } else {
            vec![first as usize % count, second as usize % count]
        }
    });
    assert_eq!(
        mirror.live_nodes() as u64,
        session.live_nodes(),
        "{at}: live nodes"
    );
}

/// What a run saw, so the test can say that the inputs it is for took place.
#[derive(Default)]
struct Seen {
    environment_changes: u64,
    argument_changes: u64,
    failed_flushes: u64,
    realized: u64,
    released: u64,
    item_failures: u64,
}

fn run(at: &str, program: &Program, script: &Json, seed: u64, iterations: u64, seen: &mut Seen) {
    let root = script["root"].as_str().expect("root");
    let arguments = properties(script.get("arguments"));
    let environment = Environment::root(properties(script.get("environment")));
    let pools = Pools::of(program, script);
    let mut random = Random::seeded(seed);
    let mut options = SessionOptions::default();
    let Ok((mut session, mut batch)) =
        Session::start(program, root, &arguments, environment.clone(), &options)
    else {
        return;
    };
    if seed.is_multiple_of(3) {
        // A tight run: the output may grow by a few nodes and no more.
        options.max_live_nodes = session.live_nodes() + random.below(6) as u64;
        (session, batch) = Session::start(program, root, &arguments, environment, &options)
            .expect("the session starts again");
    }
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the first batch");
    for step in 0..iterations {
        // Steps are counted from one, so running that many steps of the seed again reaches it.
        let at = format!("session stress, seed {seed}, step {}, {at}", step + 1);
        // A root with a templated list also has items realized and released, one step in three.
        let lists = mirror.nodes_with_field("ItemTemplate");
        if !lists.is_empty() && random.below(3) == 0 {
            let held = session.realized_items();
            if !held.is_empty() && random.below(4) == 0 {
                session
                    .release_item(held[random.below(held.len())])
                    .unwrap_or_else(|error| panic!("{at}: a release fails: {error}"));
                seen.released += 1;
                continue;
            }
            let node = lists[random.below(lists.len())];
            let index = random.below(5) as u32;
            let request = |index_param| RealizeItem {
                node,
                template: "ItemTemplate",
                items: "ItemsSource",
                index,
                item: "Item",
                index_param,
            };
            // A template may take no index, the list may be shorter, and the item may fail or
            // not fit: a refused realization changes nothing.
            let before = session.clone();
            match session
                .realize_item(request(Some("Index")))
                .or_else(|_| session.realize_item(request(None)))
            {
                Ok(_) => seen.realized += 1,
                Err(_) => {
                    assert_eq!(
                        session.realized_items(),
                        before.realized_items(),
                        "{at}: a refused realization holds an item"
                    );
                    assert_eq!(
                        session.live_nodes(),
                        before.live_nodes(),
                        "{at}: a refused realization holds nodes"
                    );
                }
            }
            continue;
        }
        match random.below(20) {
            0..=8 => {
                let handlers = mirror.handlers();
                if handlers.is_empty() {
                    continue;
                }
                let count = 1 + random.below(2);
                let dispatches: Vec<(u32, HostValue)> = (0..count)
                    .map(|_| {
                        let (token, ty) = handlers[random.below(handlers.len())];
                        (token, action(&mirror, ty, &mut random))
                    })
                    .collect();
                let bytes = encode_dispatch(
                    session.epoch(),
                    session.next_dispatch_sequence(),
                    &dispatches,
                )
                .expect("a dispatch batch");
                // A handler may fail: the dispatch then changes nothing.
                let _ = session.dispatch(&bytes);
            }
            9..=14 => match session.flush() {
                Ok(batch) => {
                    if let Some(batch) = batch {
                        mirror
                            .apply(&batch)
                            .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
                    }
                    seen.item_failures += session.item_failures().len() as u64;
                    rebuilt(&at, &session, &mirror, &mut random);
                    // Nothing changed since: a second flush has nothing to say.
                    assert!(
                        matches!(session.flush(), Ok(None)),
                        "{at}: a flush after a flush writes a batch"
                    );
                }
                Err(_) => {
                    seen.failed_flushes += 1;
                    // The session is what the host's tree shows, and its inputs are gone.
                    rebuilt(&at, &session, &mirror, &mut random);
                    assert!(
                        matches!(session.flush(), Ok(None)),
                        "{at}: a flush after a failed flush writes a batch"
                    );
                }
            },
            15 => match session.reset() {
                Ok(batch) => {
                    mirror = HostMirror::new();
                    mirror
                        .apply(&batch)
                        .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
                    rebuilt(&at, &session, &mirror, &mut random);
                }
                Err(_) => rebuilt(&at, &session, &mirror, &mut random),
            },
            16 | 17 => {
                // A value the boundary refuses changes nothing.
                if session.set_arguments(&pools.arguments(&mut random)).is_ok() {
                    seen.argument_changes += 1;
                }
            }
            _ => {
                if session
                    .set_environment(pools.environment(&mut random))
                    .is_ok()
                {
                    seen.environment_changes += 1;
                }
            }
        }
    }
}

#[test]
fn every_script_root_survives_random_inputs() {
    let corpus: BTreeMap<String, CorpusProgram> = load_corpus()
        .into_iter()
        .map(|program| (program.name.clone(), program))
        .collect();
    let seeds = setting("NX_SESSION_STRESS_SEEDS", 4);
    let iterations = setting("NX_SESSION_STRESS_ITERATIONS", 40);
    let base = setting("NX_SESSION_STRESS_BASE_SEED", 1);
    let only = std::env::var("NX_SESSION_STRESS_SEED")
        .ok()
        .and_then(|seed| seed.parse::<u64>().ok());
    match only {
        Some(seed) => println!("session stress: seed {seed}, {iterations} steps"),
        None => println!("session stress: base seed {base}, {seeds} seeds, {iterations} steps"),
    }
    let runtime = corpus_root().join("../value-stream/runtime");
    let mut scripts = Vec::new();
    for program in fs::read_dir(&runtime).expect("the scripts").flatten() {
        for file in fs::read_dir(program.path()).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !name.ends_with(".expected.json") {
                scripts.push(file.path());
            }
        }
    }
    scripts.sort();
    let mut runs = 0;
    let mut seen = Seen::default();
    for path in &scripts {
        let script: Json =
            serde_json::from_str(&fs::read_to_string(path).expect("a script")).expect("a script");
        let name = script["program"].as_str().expect("program");
        let program = corpus.get(name).expect("a corpus program");
        let modules = prepare_all(&program.images);
        let linked = link(&modules, script["module"].as_str().expect("module"));
        let at = format!("{name}/{}", script["root"].as_str().expect("root"));
        let range = match only {
            Some(seed) => seed..seed + 1,
            None => base..base + seeds,
        };
        for seed in range {
            run(&at, &linked, &script, seed, iterations, &mut seen);
            runs += 1;
        }
    }
    println!(
        "{runs} runs of {iterations} steps: {} environment changes, {} argument changes, {} failed flushes, {} items realized, {} released, {} item failures",
        seen.environment_changes,
        seen.argument_changes,
        seen.failed_flushes,
        seen.realized,
        seen.released,
        seen.item_failures
    );
    // The default settings reach each kind of input the test is for.
    if only.is_none() && seeds >= 4 && iterations >= 40 {
        assert!(seen.environment_changes > 0, "no environment change");
        assert!(seen.argument_changes > 0, "no argument change");
        assert!(seen.failed_flushes > 0, "no failed flush");
        assert!(seen.realized > 0, "no item realized");
        assert!(seen.released > 0, "no item released");
        assert!(seen.item_failures > 0, "no realized item failed in a flush");
    }
}
