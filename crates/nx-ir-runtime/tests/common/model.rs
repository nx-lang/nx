//! The rebuild model as the session tests check a session against it: the output built again
//! from the session's arguments, root values and component state.
//!
//! <para>The mirror must read the value the model builds, the two must hold the same component
//! state by identity path, and a handler tapped in a clone of the session must do what the
//! handler at the same place of the model does: leave the same effects for the host and the same
//! state behind. The last is what tells a handler a flush kept with a stale capture, a stale
//! override or another owner from the handler a build makes there.</para>

use nx_ir_runtime::Session;
use nx_value_stream::wire::{occurrence, value_kind};
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};

/// A small deterministic generator: the same seed gives the same run on every platform.
#[derive(Clone)]
pub struct Random(pub u64);

impl Random {
    pub fn seeded(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }
}

/// An action of the type a handler accepts, with a value for each field by its kind.
pub fn action(mirror: &HostMirror, ty: u32, random: &mut Random) -> HostValue {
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

/// The mirror of a session's rebuild model, and the model as a session.
fn model(at: &str, session: &Session) -> (Session, HostMirror) {
    let (model, batch) = session
        .rebuilt()
        .unwrap_or_else(|error| panic!("{at}: the rebuild fails: {error}"));
    let mut mirror = HostMirror::new();
    mirror
        .apply(&batch)
        .unwrap_or_else(|error| panic!("{at}: the mirror refuses the rebuild: {error}"));
    (model, mirror)
}

/// Taps handler `index` of the output, in document order, with an action `random` draws.
/// Returns what the dispatch left for the host, or the code it failed with.
fn tap(session: &mut Session, mirror: &HostMirror, index: usize, random: &mut Random) -> String {
    let (token, ty) = mirror.handlers()[index];
    let bytes = encode_dispatch(
        session.epoch(),
        session.next_dispatch_sequence(),
        &[(token, action(mirror, ty, random))],
    )
    .expect("a dispatch batch");
    match session.dispatch(&bytes) {
        Ok(outcome) => format!("{outcome:?}"),
        Err(error) => format!("failed: {}", error.diagnostics[0].code),
    }
}

/// Checks a session whose every batch `mirror` applied against the rebuild model. `handlers`
/// picks which handlers of the output are tapped, given how many there are; `random` draws
/// their actions.
pub fn check(
    at: &str,
    session: &Session,
    mirror: &HostMirror,
    random: &Random,
    handlers: impl FnOnce(usize) -> Vec<usize>,
) {
    let (built, built_mirror) = model(at, session);
    let (read, modeled) = (mirror.read_tagged(), built_mirror.read_tagged());
    assert!(
        read == modeled,
        "{at}: the mirror reads another value than the rebuild model:\n{read}\n{modeled}"
    );
    let (read, modeled) = (mirror.read_items_tagged(), built_mirror.read_items_tagged());
    assert!(
        read == modeled,
        "{at}: the mirror reads other realized items than the rebuild model:\n{read}\n{modeled}"
    );
    assert_eq!(
        session.states(),
        built.states(),
        "{at}: the session holds other component state than the rebuild model"
    );
    let count = mirror.handlers().len();
    assert_eq!(
        count,
        built_mirror.handlers().len(),
        "{at}: the output holds other handlers than the rebuild model's"
    );
    for index in handlers(count) {
        // The same action for both: each draws from its own copy of the generator.
        let (mut held, mut fresh) = (session.clone(), built.clone());
        let did = tap(&mut held, mirror, index, &mut random.clone());
        let does = tap(&mut fresh, &built_mirror, index, &mut random.clone());
        assert_eq!(
            did, does,
            "{at}: handler {index} leaves other effects than the rebuild model's"
        );
        assert_eq!(
            held.states(),
            fresh.states(),
            "{at}: handler {index} leaves other state than the rebuild model's"
        );
    }
}

/// Every handler when there are few, and otherwise that many spread over the output.
pub fn spread(limit: usize) -> impl FnOnce(usize) -> Vec<usize> {
    move |count| {
        if count <= limit {
            (0..count).collect()
        } else {
            (0..limit).map(|pick| pick * count / limit).collect()
        }
    }
}
