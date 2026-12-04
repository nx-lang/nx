//! The session stress test: every session script's root is driven through random taps,
//! flushes, resets and inputs, and after every flush the host's mirror must read what the
//! rebuild model builds from the session's arguments, root values and component state.
//!
//! <para>`NX_SESSION_STRESS_SEEDS` is how many seeds each root runs (default 4),
//! `NX_SESSION_STRESS_ITERATIONS` how many steps a seed takes (default 40), and
//! `NX_SESSION_STRESS_BASE_SEED` the first seed (default 1). A failure names the seed,
//! the step and the root, and `NX_SESSION_STRESS_SEED` runs that one seed again.</para>

mod common;

use common::{corpus_root, link, load_corpus, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{Environment, Session, SessionOptions};
use nx_value_stream::wire::{occurrence, value_kind};
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::fs;

/// A small deterministic generator: the same seed gives the same run on every platform.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// An action of the type a handler accepts, with a value for each field by its kind.
fn action(mirror: &HostMirror, ty: u32, random: &mut Random) -> HostValue {
    let found = &mirror.types()[ty as usize];
    let fields = found
        .fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            let one = match field.value_kind {
                value_kind::BOOL => HostValue::Bool(random.below(2) == 0),
                value_kind::INT => HostValue::Int(random.below(5) as i64),
                value_kind::FLOAT => HostValue::Float(random.below(5) as f64),
                value_kind::STRING | value_kind::ANY => {
                    HostValue::Str(["a", "b", "docs", ""][random.below(4)].to_string())
                }
                _ => return None,
            };
            Some((
                index as u32,
                match field.occurrence {
                    occurrence::ONE | occurrence::OPTIONAL => one,
                    _ => HostValue::List(vec![one]),
                },
            ))
        })
        .collect();
    HostValue::Record { ty, fields }
}

/// Checks the mirror against the rebuild model.
fn rebuilt(at: &str, session: &Session, mirror: &HostMirror) {
    let batch = session
        .rebuild()
        .unwrap_or_else(|error| panic!("{at}: the rebuild fails: {error}"));
    let mut model = HostMirror::new();
    model
        .apply(&batch)
        .unwrap_or_else(|error| panic!("{at}: the mirror refuses the rebuild: {error}"));
    let (read, built) = (mirror.read_tagged(), model.read_tagged());
    assert!(
        read == built,
        "{at}: the mirror reads another value than the rebuild model:\n{read}\n{built}"
    );
    assert_eq!(
        mirror.live_nodes() as u64,
        session.live_nodes(),
        "{at}: live nodes"
    );
}

fn run(at: &str, program: &nx_ir_runtime::Program, script: &Json, seed: u64, iterations: u64) {
    let root = script["root"].as_str().expect("root");
    let arguments = properties(script.get("arguments"));
    let environment = Environment::root(properties(script.get("environment")));
    let options = SessionOptions::default();
    let Ok((mut session, batch)) =
        Session::start(program, root, &arguments, environment.clone(), &options)
    else {
        return;
    };
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the first batch");
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for step in 0..iterations {
        // Steps are counted from one, so running that many steps of the seed again reaches it.
        let at = format!("session stress, seed {seed}, step {}, {at}", step + 1);
        match random.below(20) {
            0..=10 => {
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
            11..=16 => match session.flush() {
                Ok(batch) => {
                    if let Some(batch) = batch {
                        mirror
                            .apply(&batch)
                            .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
                    }
                    rebuilt(&at, &session, &mirror);
                    // Nothing changed since: a second flush has nothing to say.
                    assert!(
                        matches!(session.flush(), Ok(None)),
                        "{at}: a flush after a flush writes a batch"
                    );
                }
                Err(_) => rebuilt(&at, &session, &mirror),
            },
            17 => match session.reset() {
                Ok(batch) => {
                    mirror = HostMirror::new();
                    mirror
                        .apply(&batch)
                        .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
                    rebuilt(&at, &session, &mirror);
                }
                Err(_) => rebuilt(&at, &session, &mirror),
            },
            18 => {
                let _ = session.set_arguments(&arguments);
            }
            _ => {
                let _ = session.set_environment(environment.clone());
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
            run(&at, &linked, &script, seed, iterations);
            runs += 1;
        }
    }
    println!("{runs} runs of {iterations} steps");
}
