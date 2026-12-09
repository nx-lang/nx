//! The session stress test: every session script's root is driven through random taps,
//! flushes, resets, argument changes and environment changes, and after every flush the session
//! must agree with the rebuild model built from its arguments, root values and component state:
//! in the value the host's mirror reads, in the component state it holds, and in what a handler
//! of the output does when it is tapped.
//!
//! <para>An environment change draws a value for some of the environment values the program
//! declares, from a small pool by the kind of the value's default, or clears them. An argument
//! change draws from the arguments the root's script gives it. One run in three has a tight
//! `maxLiveNodes`, and half of those a tight `maxLiveItems`, so flushes that grow the output
//! fail and the session restores. After every flush the session's live items must be what a
//! walk of its tree counts. A root that
//! holds a templated list also has random items realized and released, between the taps that
//! insert, remove and edit the list's items.</para>
//!
//! <para>A run also reloads the session with its own program, at any step and with inputs not
//! yet flushed. A clone that flushes instead is the reference: when its flush succeeds, the
//! reload must report exactly the instances whose state names the program (a function, a
//! handler, markup or a component descriptor) as changed and the stateful instances under them
//! as below, every other instance must hold the state the clone holds, and with no such
//! instance the reload batch must read as the clone's reset batch. When the clone's flush
//! fails the reload must only leave a session that agrees with the model. Every other run is
//! started with `keep_undo` and has some of its flushes and resets refused and undone, half of
//! them after one more input: the session must then hold the state and the tables of a clone
//! taken at the flush before, and the mirror that never applied the undone batch must agree
//! with the model. Some of its reloads are undone too, and must give back the session a clone
//! taken before the reload holds.</para>
//!
//! <para>`NX_SESSION_STRESS_SEEDS` is how many seeds each root runs (default 4),
//! `NX_SESSION_STRESS_ITERATIONS` how many steps a seed takes (default 40), and
//! `NX_SESSION_STRESS_BASE_SEED` the first seed (default 1). A failure names the seed,
//! the step and the root, and `NX_SESSION_STRESS_SEED` runs that one seed again.</para>

mod common;

use common::model::{action, Random};
use common::{corpus_root, link, load_corpus, prepare_all, properties, CorpusProgram};
use nx_ir_runtime::{
    Environment, Program, RealizeItem, ReloadOptions, RuntimeOptions, Session, SessionOptions,
};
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
    assert_eq!(
        session.counted_live_items(),
        session.live_items(),
        "{at}: live items"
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
    reloads: u64,
    /// Reloads that reset an instance whose state names the program.
    holder_reloads: u64,
    /// Reloads whose clone's flush failed, so that only the model was checked.
    unflushed_reloads: u64,
    undone_flushes: u64,
    undone_resets: u64,
    undone_reloads: u64,
    /// Undone flushes and resets with an input taken between the call and its undo.
    undone_with_inputs: u64,
}

/// The session after an undone flush or reset holds what `earlier`, a clone taken at the
/// flush before, holds: the component state, the tables and the marks, and the numbering of
/// its next batch. The mirror, which never applied the undone batch, agrees with the model.
fn undone(
    at: &str,
    session: &Session,
    earlier: &Session,
    mirror: &HostMirror,
    random: &mut Random,
) {
    assert_eq!(session.states(), earlier.states(), "{at}: the undone state");
    assert!(
        session.holds_the_tables_of(earlier),
        "{at}: the undone session holds other tables or marks"
    );
    assert_eq!(session.epoch(), earlier.epoch(), "{at}: the epoch");
    assert_eq!(
        session.next_sequence(),
        earlier.next_sequence(),
        "{at}: the batch sequence"
    );
    assert_eq!(
        session.realized_items(),
        earlier.realized_items(),
        "{at}: the realized items"
    );
    assert_eq!(session.pending_inputs(), 0, "{at}: an input is pending");
    rebuilt(at, session, mirror, random);
}

/// Dispatches one or two of the handlers `mirror` holds, each with a random action. A handler
/// may fail, and a token may be one the session no longer holds: the dispatch then changes
/// nothing, or runs nothing.
fn tap_some(session: &mut Session, mirror: &HostMirror, random: &mut Random) {
    let handlers = mirror.handlers();
    if handlers.is_empty() {
        return;
    }
    let count = 1 + random.below(2);
    let dispatches: Vec<(u32, HostValue)> = (0..count)
        .map(|_| {
            let (token, ty) = handlers[random.below(handlers.len())];
            (token, action(mirror, ty, random))
        })
        .collect();
    let bytes = encode_dispatch(
        session.epoch(),
        session.next_dispatch_sequence(),
        &dispatches,
    )
    .expect("a dispatch batch");
    let _ = session.dispatch(&bytes);
}

/// The session after an undone reload holds what `before`, a clone taken just before the
/// reload, holds, its pending inputs included.
fn put_back(at: &str, session: &Session, before: &Session) {
    assert_eq!(
        session.states(),
        before.states(),
        "{at}: the state put back"
    );
    assert!(
        session.holds_the_tables_of(before),
        "{at}: an undone reload holds other tables or marks"
    );
    assert_eq!(
        (
            session.epoch(),
            session.next_sequence(),
            session.next_dispatch_sequence(),
            session.pending_inputs(),
            session.realized_items()
        ),
        (
            before.epoch(),
            before.next_sequence(),
            before.next_dispatch_sequence(),
            before.pending_inputs(),
            before.realized_items()
        ),
        "{at}: an undone reload"
    );
}

/// Reloads the session with its own program and checks it against a clone that flushes
/// instead. Returns the mirror of the reload batch, or `None` when the reload failed, which
/// must leave the session as it was.
fn reload(
    at: &str,
    program: &Program,
    session: &mut Session,
    random: &mut Random,
    seen: &mut Seen,
) -> Option<HostMirror> {
    let before = session.clone();
    let mut reference = session.clone();
    let flushed = reference.flush().is_ok();
    let reloaded = match session.reload(program, ReloadOptions::default()) {
        Ok(reloaded) => reloaded,
        Err(_) => {
            // A failed reload discards nothing and changes nothing.
            assert_eq!(session.states(), before.states(), "{at}: a failed reload");
            assert!(
                session.holds_the_tables_of(&before),
                "{at}: a failed reload"
            );
            assert_eq!(
                (
                    session.epoch(),
                    session.next_sequence(),
                    session.pending_inputs()
                ),
                (
                    before.epoch(),
                    before.next_sequence(),
                    before.pending_inputs()
                ),
                "{at}: a failed reload"
            );
            return None;
        }
    };
    seen.reloads += 1;
    let mut mirror = HostMirror::new();
    mirror
        .apply(&reloaded.batch)
        .unwrap_or_else(|error| panic!("{at}: the mirror refuses the reload: {error}"));
    assert_eq!(session.epoch(), before.epoch() + 1, "{at}: the epoch");
    assert_eq!(
        session.pending_inputs(),
        0,
        "{at}: a reload leaves an input"
    );
    assert!(
        session.realized_items().is_empty(),
        "{at}: a reload keeps items"
    );
    rebuilt(at, session, &mirror, random);
    if !flushed {
        // The update the reload ran first failed as the clone's flush did, so the reload went
        // on from the tree as it stood: only the model holds.
        seen.unflushed_reloads += 1;
        return Some(mirror);
    }
    let expected = reference.reload_instances();
    let holders: Vec<&str> = expected
        .iter()
        .filter(|(_, _, holder)| *holder)
        .map(|(path, _, _)| path.as_str())
        .collect();
    let under = |path: &str| {
        holders.iter().any(|holder| {
            path.strip_prefix(holder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let paths = |entries: &[nx_ir_runtime::ReloadEntry]| -> Vec<String> {
        entries.iter().map(|entry| entry.path.clone()).collect()
    };
    let report = &reloaded.report;
    assert!(!report.all, "{at}: the report");
    assert_eq!(
        paths(&report.changed),
        holders,
        "{at}: the changed instances"
    );
    let below: Vec<&str> = expected
        .iter()
        .filter(|(path, state, holder)| !holder && !state.is_empty() && under(path))
        .map(|(path, _, _)| path.as_str())
        .collect();
    assert_eq!(paths(&report.below), below, "{at}: the instances below");
    assert_eq!(report.unmatched, [], "{at}: an instance was not matched");
    // The new build holds the same instances, and each one that did not start over holds the
    // state the flushed clone holds.
    let held = session.reload_instances();
    assert_eq!(
        held.iter().map(|(path, _, _)| path).collect::<Vec<_>>(),
        expected.iter().map(|(path, _, _)| path).collect::<Vec<_>>(),
        "{at}: the reload built other instances"
    );
    for ((path, state, holder), (_, found, _)) in expected.iter().zip(&held) {
        if !holder && !under(path) {
            assert_eq!(found, state, "{at}: the state of {path}");
        }
    }
    if holders.is_empty() {
        // With every state kept, the reload batch reads what a reset of the clone writes.
        if let Ok(batch) = reference.reset() {
            let mut reset = HostMirror::new();
            reset.apply(&batch).expect("the reset batch");
            assert!(
                mirror.read_tagged() == reset.read_tagged(),
                "{at}: the reload batch reads another value than a reset's:\n{}\n{}",
                mirror.read_tagged(),
                reset.read_tagged()
            );
        }
    } else {
        seen.holder_reloads += 1;
    }
    Some(mirror)
}

fn run(at: &str, program: &Program, script: &Json, seed: u64, iterations: u64, seen: &mut Seen) {
    let root = script["root"].as_str().expect("root");
    let arguments = properties(script.get("arguments"));
    let environment = Environment::root(properties(script.get("environment")));
    let pools = Pools::of(program, script);
    let mut random = Random::seeded(seed);
    // Every other seed keeps what an undo needs, and has flushes and resets undone.
    let mut options = SessionOptions {
        keep_undo: seed % 2 == 1,
        ..SessionOptions::default()
    };
    let Ok((mut session, mut batch)) =
        Session::start(program, root, &arguments, environment.clone(), &options)
    else {
        return;
    };
    if seed.is_multiple_of(3) {
        // A tight run: the output may grow by a few nodes and no more, and in half of them by
        // a few rows and leaf items and no more. Both are checked as the output grows, so a
        // flush that builds before it drops may fail at its peak.
        options.max_live_nodes = session.live_nodes() + random.below(6) as u64;
        if seed.is_multiple_of(2) {
            options.max_live_items = session.live_items() + random.below(6) as u64;
        }
        (session, batch) = Session::start(program, root, &arguments, environment, &options)
            .expect("the session starts again");
    }
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the first batch");
    // The session as it was when its undo slot was last filled or emptied: what an undone
    // flush or reset must give back.
    let mut earlier = session.clone();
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
        // One step in sixteen reloads the session with its own program.
        if random.below(16) == 0 {
            let before = session.clone();
            if let Some(reloaded) = reload(&at, program, &mut session, &mut random, seen) {
                if options.keep_undo && random.below(3) == 0 {
                    // The host refuses the reload batch, at times after an input in the new
                    // epoch, and undoes the reload: the session before it is back, with the
                    // inputs it had pending, and the host keeps its mirror.
                    if random.below(2) == 0 {
                        tap_some(&mut session, &reloaded, &mut random);
                    }
                    session
                        .undo_flush()
                        .unwrap_or_else(|error| panic!("{at}: the undo fails: {error}"));
                    seen.undone_reloads += 1;
                    put_back(&at, &session, &before);
                    assert!(session.undo_flush().is_err(), "{at}: a second undo");
                    if session.pending_inputs() == 0 {
                        rebuilt(&at, &session, &mirror, &mut random);
                    }
                } else {
                    mirror = reloaded;
                    earlier = session.clone();
                }
            }
            continue;
        }
        // In a run that keeps its undo, one flush or reset in four is refused by the host and
        // undone. A flush with no input fills no slot, so there is none to undo.
        if options.keep_undo && random.below(8) == 0 {
            let resets = random.below(3) == 0;
            let written = if resets {
                session.reset().ok().map(Some)
            } else if session.pending_inputs() > 0 {
                session.flush().ok()
            } else {
                None
            };
            if let Some(batch) = written {
                // Half the time the host takes one more input before it undoes: after a
                // flush from the tree it shows, and after a reset from the tree the reset
                // batch builds, whose tokens are the new epoch's. The undo discards it too.
                if random.below(2) == 0 {
                    match batch.filter(|_| resets) {
                        Some(batch) => {
                            let mut reset = HostMirror::new();
                            reset.apply(&batch).expect("the reset batch");
                            tap_some(&mut session, &reset, &mut random);
                        }
                        None => tap_some(&mut session, &mirror, &mut random),
                    }
                    seen.undone_with_inputs += 1;
                }
                session
                    .undo_flush()
                    .unwrap_or_else(|error| panic!("{at}: the undo fails: {error}"));
                match resets {
                    true => seen.undone_resets += 1,
                    false => seen.undone_flushes += 1,
                }
                undone(&at, &session, &earlier, &mirror, &mut random);
                assert!(session.undo_flush().is_err(), "{at}: a second undo");
            } else {
                // The flush or the reset failed: the session is what the mirror shows.
                rebuilt(&at, &session, &mirror, &mut random);
            }
            earlier = session.clone();
            continue;
        }
        match random.below(20) {
            0..=8 => tap_some(&mut session, &mirror, &mut random),
            9..=14 => match session.flush() {
                Ok(batch) => {
                    if let Some(batch) = batch {
                        mirror
                            .apply(&batch)
                            .unwrap_or_else(|error| panic!("{at}: the mirror refuses: {error}"));
                    }
                    seen.item_failures += session.item_failures().len() as u64;
                    rebuilt(&at, &session, &mirror, &mut random);
                    earlier = session.clone();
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
                    earlier = session.clone();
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
        // The limit probes are no scripts.
        if program.file_name() == "probes" {
            continue;
        }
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
        "{runs} runs of {iterations} steps: {} environment changes, {} argument changes, {} failed flushes, {} items realized, {} released, {} item failures, {} reloads ({} with a reset instance, {} after a failed update), {} undone flushes, {} undone resets ({} after a later input), {} undone reloads",
        seen.environment_changes,
        seen.argument_changes,
        seen.failed_flushes,
        seen.realized,
        seen.released,
        seen.item_failures,
        seen.reloads,
        seen.holder_reloads,
        seen.unflushed_reloads,
        seen.undone_flushes,
        seen.undone_resets,
        seen.undone_with_inputs,
        seen.undone_reloads
    );
    // The default settings reach each kind of input the test is for.
    if only.is_none() && seeds >= 4 && iterations >= 40 {
        assert!(seen.environment_changes > 0, "no environment change");
        assert!(seen.argument_changes > 0, "no argument change");
        assert!(seen.failed_flushes > 0, "no failed flush");
        assert!(seen.realized > 0, "no item realized");
        assert!(seen.released > 0, "no item released");
        assert!(seen.item_failures > 0, "no realized item failed in a flush");
        assert!(seen.reloads > 0, "no reload");
        assert!(seen.undone_flushes > 0, "no undone flush");
        assert!(seen.undone_resets > 0, "no undone reset");
        assert!(seen.undone_with_inputs > 0, "no undo after a later input");
        assert!(seen.undone_reloads > 0, "no undone reload");
    }
}
