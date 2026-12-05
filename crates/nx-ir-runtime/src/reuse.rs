//! Reusing derived results within one call.
//!
//! <para>A *derived result* is a top-level value's value checked against its type, an environment
//! value's default checked against its type, a targeted entry-module provide's value, an
//! entry-module bundle provide's bundle for the value being read, and a captured formula's value.
//! None of them reads a local slot, so the only input that can differ between two uses in one call
//! is the environment. The call keeps the last result of each, with the environment values its
//! evaluation read at any depth, each with its *token*: the identity of the topmost layer below
//! where the evaluation began that sets or caps the value, or none. A later use reuses the result
//! while every token is still the same, which costs nothing.</para>
//!
//! <para>An evaluation begins at the stack as it stands when the result is asked for, before its
//! own cap is pushed. The layers above that position are the ones the evaluation itself pushes,
//! which its identity and the layers below fix. Because the stack only grows and shrinks at the
//! top, a layer still present has the same layers beneath it as when it was pushed, so two reads
//! with the same token find the value from the same sources.</para>
//!
//! <para>A reused result's reads are reads of every derived result being evaluated around the use,
//! with their tokens computed again over the layers below where each began.</para>
//!
//! <para>In a call a session makes, the call also *tracks* what it reads, for the session's
//! records ([`crate::kept`]): each derived evaluation, each environment read and the render
//! itself keeps its direct inputs in the order it read them, the values it read at any depth,
//! and the lowest layer the call pushed itself that a read under it met. A result the session does
//! not keep, such as a formula or one evaluated under the render's own overrides, and a formula
//! entry of an entry-module bundle, which is evaluated inside the read, give their direct inputs
//! to what encloses them, so a record holds every read at any depth that no kept result stands
//! for. A reused result adds to what encloses its use exactly what evaluating it added, so the
//! session's records come out alike whether a result was evaluated or reused.</para>

use crate::environment::{EnvKey, EnvState, Layer};
use crate::error::Result;
use crate::eval::Machine;
use crate::kept::{Input, VariantId};
use crate::value::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

/// What identifies a derived result within one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Derived {
    /// A top-level value declaration: its module and declaration index.
    Value(u32, u32),
    /// An environment value's default.
    Default(EnvKey),
    /// A targeted entry-module provide, by index.
    Provide(usize),
    /// A bundle entry-module provide, by index, for the value being read.
    Bundle(usize, EnvKey),
    /// A captured formula, by the identity of the layer that holds it.
    Formula(u64),
}

/// What one derived evaluation has read so far, or read in all once kept.
#[derive(Debug, Default, Clone)]
pub(crate) struct Reads {
    /// Each value read, once, with its token over the layers below where the evaluation began.
    tokens: Vec<(EnvKey, Option<u64>)>,
}

impl Reads {
    fn note(&mut self, key: EnvKey, token: Option<u64>) {
        if self.tokens.iter().all(|(known, _)| *known != key) {
            self.tokens.push((key, token));
        }
    }
}

/// A derived result being evaluated: where it began and what it has read.
#[derive(Debug)]
pub(crate) struct Recording {
    start: usize,
    reads: Reads,
}

/// The last result of a derived result, with what its evaluation read.
#[derive(Debug)]
pub(crate) struct Kept {
    value: Value,
    reads: Reads,
    /// What the evaluation added to what tracked its use, for a call that tracks.
    tracked: Tracked,
}

/// What a derived result's use adds to what encloses it, in a call that tracks.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tracked {
    /// The session's variant of the result, when it may be kept.
    variant: Option<VariantId>,
    /// The lowest layer the call pushed, below where the evaluation began, that a read in it
    /// met: such a result is not kept.
    passed: Option<usize>,
    /// The values the evaluation read at any depth, but for those a layer the call pushed
    /// supplied wholly. `None` in a call that does not track.
    leaves: Option<Arc<BTreeSet<EnvKey>>>,
    /// The direct inputs of a result the session does not keep, which its use gives to what
    /// encloses it in place of an edge.
    inputs: Option<Arc<[Input]>>,
}

/// What a track is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackKind {
    /// The render itself: its record is the node's.
    Render,
    /// A derived evaluation that began at this position of the stack.
    Derived(usize),
    /// One environment read.
    Read,
}

/// What one tracked part of a call has read.
#[derive(Debug)]
pub(crate) struct Track {
    kind: TrackKind,
    /// The direct inputs, in the order they were read. A read's are those of what it evaluated
    /// on its way that no kept result stands for, such as a formula entry of a bundle.
    inputs: Vec<Input>,
    /// The variants a read used on its way to the value.
    edges: Vec<VariantId>,
    leaves: BTreeSet<EnvKey>,
    /// The lowest position of a layer the call pushed that a read under the track met, outside
    /// a derived evaluation that began below it.
    low: Option<usize>,
    /// A read's direct inputs that came from the sources of layers the call pushed itself, which
    /// the value found beneath those layers does not stand for.
    own_inputs: Vec<Input>,
}

impl Track {
    pub(crate) fn new(kind: TrackKind) -> Self {
        Self {
            kind,
            inputs: Vec::new(),
            edges: Vec::new(),
            leaves: BTreeSet::new(),
            low: None,
            own_inputs: Vec::new(),
        }
    }

    fn input_all(&mut self, input: Option<Input>) {
        if let Some(input) = input {
            self.input(input);
        }
    }

    /// Whether a read under the track met a layer the call pushed itself.
    pub(crate) fn met_own_layer(&self) -> bool {
        self.low.is_some()
    }

    /// The direct inputs the track recorded, in the order they were read.
    pub(crate) fn into_inputs(self) -> Vec<Input> {
        self.inputs
    }

    pub(crate) fn input(&mut self, input: Input) {
        let known = self.inputs.iter().any(|known| match (known, &input) {
            (Input::Edge(known), Input::Edge(new)) => known == new,
            (Input::Around(_), Input::Around(_)) | (Input::Place(_), Input::Place(_)) => true,
            (
                Input::Root { key: known, .. }
                | Input::Override { key: known, .. }
                | Input::Unchecked { key: known },
                Input::Root { key: new, .. }
                | Input::Override { key: new, .. }
                | Input::Unchecked { key: new },
            ) => known == new,
            _ => false,
        });
        if !known {
            self.inputs.push(input);
        }
    }

    fn edge(&mut self, variant: VariantId) {
        match self.kind {
            TrackKind::Read => {
                if !self.edges.contains(&variant) {
                    self.edges.push(variant);
                }
            }
            TrackKind::Render | TrackKind::Derived(_) => self.input(Input::Edge(variant)),
        }
    }
}

/// How one environment read found its value, for its track.
#[derive(Debug, Default)]
pub(crate) struct ReadInfo {
    /// The position of a layer the call pushed that set the value wholly, when one did.
    pub own_whole: Option<usize>,
    /// The lowest position of a layer the call pushed that the read met.
    pub low: Option<usize>,
    /// Whether a layer of the place, one the host gave, sets the value wholly or at a path.
    pub host: bool,
    /// Whether the read met a cap of the value: it is a read inside one of its own sources.
    pub capped: bool,
    /// The value found beneath the overrides the call pushed itself.
    pub beneath: Option<Value>,
}

fn lowest(left: Option<usize>, right: Option<usize>) -> Option<usize> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, right) => left.or(right),
    }
}

impl EnvState {
    /// Pushes a layer, giving it the next identity of the call.
    pub(crate) fn push(&mut self, layer: Layer) {
        self.layers.push(layer);
        self.ids.push(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
    }

    /// Drops the layers above `depth`.
    pub(crate) fn truncate(&mut self, depth: usize) {
        self.layers.truncate(depth);
        self.ids.truncate(depth);
    }

    /// The identity of the layer at `position`.
    pub(crate) fn id(&self, position: usize) -> Option<u64> {
        self.ids.get(position).copied()
    }

    /// The token of `key` over the layers below `start`: the identity of the topmost of them that
    /// sets or caps `key`, or none.
    pub(crate) fn token(&self, key: EnvKey, start: usize) -> Option<u64> {
        let below = self.layers.get(..start).unwrap_or(&self.layers);
        below
            .iter()
            .rposition(|layer| match layer {
                Layer::Set { key: set, .. } => *set == key,
                Layer::Cap { key: capped, .. } => *capped == key,
            })
            .and_then(|position| self.id(position))
    }

    /// How many direct inputs the innermost track holds, for [`take_own_inputs`].
    ///
    /// [`take_own_inputs`]: Self::take_own_inputs
    pub(crate) fn inputs_mark(&self) -> Option<(usize, usize)> {
        self.tracks
            .last()
            .map(|track| (track.inputs.len(), track.edges.len()))
    }

    /// Moves the direct inputs and edges the innermost track, a read's, recorded since `mark`
    /// among the inputs of the sources of the call's own layers.
    pub(crate) fn take_own_inputs(&mut self, mark: Option<(usize, usize)>) {
        let (Some((inputs, edges)), Some(track)) = (mark, self.tracks.last_mut()) else {
            return;
        };
        if inputs < track.inputs.len() {
            let own: Vec<Input> = track.inputs.drain(inputs..).collect();
            track.own_inputs.extend(own);
        }
        if edges < track.edges.len() {
            let own: Vec<Input> = track.edges.drain(edges..).map(Input::Edge).collect();
            track.own_inputs.extend(own);
        }
    }

    /// Notes a read of `key` in every derived evaluation under way.
    pub(crate) fn note_read(&mut self, key: EnvKey) {
        if self.evaluating.is_empty() {
            return;
        }
        let tokens: Vec<Option<u64>> = self
            .evaluating
            .iter()
            .map(|recording| self.token(key, recording.start))
            .collect();
        for (recording, token) in self.evaluating.iter_mut().zip(tokens) {
            recording.reads.note(key, token);
        }
    }

    /// Adds to the innermost track what a derived result's use adds: its variant as an edge,
    /// or, for a result the session does not keep, its direct inputs; the lowest layer the call
    /// pushed that it met; and the values it read.
    fn add_use(&mut self, tracked: &Tracked) {
        let Some(top) = self.tracks.last_mut() else {
            return;
        };
        let leaves = tracked.leaves.as_deref();
        top.leaves.extend(leaves.into_iter().flatten().copied());
        top.low = lowest(top.low, tracked.passed);
        match tracked.variant {
            Some(variant) => top.edge(variant),
            None => {
                for input in tracked.inputs.iter().flat_map(|inputs| inputs.iter()) {
                    top.input(input.clone());
                }
            }
        }
    }

    /// Ends the track of a read of `key` that found its value as `info` says, and adds the read
    /// to the track around it.
    ///
    /// <para>A read no layer of the place sets is a root read, followed by the direct inputs of
    /// what it evaluated on its way that no kept result stands for. A read a layer of the place
    /// sets is an override-supplied read, whose value stands for everything beneath the call's
    /// own layers, followed in the same way by the direct inputs of what it evaluated, the
    /// formulas of those layers included. When a source of it was evaluated under a layer the
    /// call pushed itself, the value it found is not one a lookup at the place gives, so the read
    /// counts as changed at every check, beside those direct inputs. A read the call's own layer
    /// sets wholly, and a read inside a source that is not one of the call's own layers, add only
    /// what they evaluated; a read inside the source of a layer the call pushed itself goes on
    /// beneath that layer and is a read of its own.</para>
    pub(crate) fn end_read(&mut self, key: EnvKey, info: ReadInfo) {
        let Some(track) = self.tracks.pop() else {
            return;
        };
        let Some(parent) = self.tracks.last_mut() else {
            return;
        };
        let Track {
            inputs: nested_inputs,
            edges,
            mut leaves,
            low: nested,
            own_inputs,
            ..
        } = track;
        if info.own_whole.is_none() {
            leaves.insert(key);
        }
        parent.leaves.extend(leaves.iter().copied());
        // What the read met on its way, nested evaluations included.
        parent.low = lowest(parent.low, lowest(nested, info.low));
        let (own, forward_edges, forward_inputs) = if info.own_whole.is_some() || info.capped {
            (None, true, true)
        } else if info.host {
            if nested.is_some() {
                // A source was evaluated under a layer the call pushed itself: what it found
                // there cannot be compared with a lookup at the place.
                (Some(Input::Unchecked { key }), true, true)
            } else {
                // The value found beneath the call's own layers stands for the place's sources,
                // but not for the formulas of the call's own path overrides on top of it, whose
                // direct inputs alone follow it.
                let own = info.beneath.map(|value| Input::Override {
                    key,
                    value,
                    lookup: leaves.into_iter().collect(),
                });
                parent.input_all(own);
                for input in own_inputs {
                    parent.input(input);
                }
                return;
            }
        } else {
            let own = Input::Root {
                key,
                edges: Arc::from(edges.as_slice()),
            };
            (Some(own), false, true)
        };
        if let Some(own) = own {
            parent.input(own);
        }
        if forward_edges {
            for edge in edges {
                parent.edge(edge);
            }
        }
        if forward_inputs {
            for input in own_inputs.into_iter().chain(nested_inputs) {
                parent.input(input);
            }
        }
    }

    /// Enters variant `variant` of the session's kept results into the call's reuse as the result
    /// of `derived`, as if it had been evaluated at the call's start: its reads with the tokens
    /// they have at a use that begins at `start`.
    pub(crate) fn enter_kept(
        &mut self,
        derived: Derived,
        start: usize,
        value: Value,
        variant: VariantId,
        leaves: BTreeSet<EnvKey>,
    ) {
        let tokens = leaves
            .iter()
            .map(|key| (*key, self.token(*key, start)))
            .collect();
        self.derived.insert(
            derived,
            Kept {
                value,
                reads: Reads { tokens },
                tracked: Tracked {
                    variant: Some(variant),
                    passed: None,
                    leaves: Some(Arc::new(leaves)),
                    inputs: None,
                },
            },
        );
    }

    /// Drops the call's last result of `derived` from its own reuse.
    pub(crate) fn forget(&mut self, derived: &Derived) {
        self.derived.remove(derived);
    }

    /// The session's variant the call's last result of `derived` is.
    pub(crate) fn resolved(&self, derived: &Derived) -> Option<VariantId> {
        self.derived
            .get(derived)
            .and_then(|kept| kept.tracked.variant)
    }

    /// The kept result of `derived` when every value it read has the same token at a use that
    /// begins at `start`. Its reads are then added to every derived evaluation under way and to
    /// what tracks the use, as evaluating it would have added them.
    pub(crate) fn reuse(&mut self, derived: &Derived, start: usize) -> Option<Value> {
        let kept = self.derived.get(derived)?;
        if kept
            .reads
            .tokens
            .iter()
            .any(|(key, token)| self.token(*key, start) != *token)
        {
            return None;
        }
        let value = kept.value.clone();
        let reads = kept.reads.clone();
        let tracked = kept.tracked.clone();
        for (key, _) in &reads.tokens {
            self.note_read(*key);
        }
        self.add_use(&tracked);
        Some(value)
    }
}

impl Machine<'_> {
    /// `derived`'s kept result when it can be reused here, or else `work` evaluated, kept and
    /// returned. A failure ends the call, so it is never kept.
    ///
    /// <para>In a call a session makes, a result the call has not kept may be taken
    /// from the session's, and one the call evaluates is offered to the session.</para>
    pub(crate) fn derived(
        &self,
        derived: Derived,
        work: impl FnOnce() -> Result<Value>,
    ) -> Result<Value> {
        // The rebuild model evaluates every use.
        let fresh = self.engine.is_some_and(|engine| engine.fresh.get());
        let start = {
            let mut state = self.env.borrow_mut();
            let start = state.layers.len();
            if !fresh {
                if let Some(value) = state.reuse(&derived, start) {
                    return Ok(value);
                }
            }
            start
        };
        if !fresh {
            if let Some(value) = self.take_kept(derived, start)? {
                return Ok(value);
            }
        }
        let tracks = {
            let mut state = self.env.borrow_mut();
            state.evaluating.push(Recording {
                start,
                reads: Reads::default(),
            });
            let tracks = state.tracks.len();
            if self.session.is_some() {
                state.tracks.push(Track::new(TrackKind::Derived(start)));
            }
            tracks
        };
        // What the evaluation makes may hold the overrides around the use, as a fragment or a
        // handler that captures them does, or the environment of the use, as data does. No
        // read stands for either, so each is an input of the result's record of its own.
        let outer_captured = self.captured.replace(false);
        let outer_data = self.made_data.replace(false);
        let outer_scoped = self.made_scoped.replace(false);
        let result = work();
        let captured = self.captured.get() && self.engine.is_some();
        let data = self.made_data.get() && self.engine.is_some();
        self.captured.set(outer_captured || self.captured.get());
        self.made_data.set(outer_data || self.made_data.get());
        // A fragment or a handler made on the way belongs to the scope of the computation
        // running, so the result is kept for that scope alone, and outside any scope not at all.
        let scoped = self.made_scoped.get() && self.engine.is_some();
        self.made_scoped.set(outer_scoped || self.made_scoped.get());
        let scope = if scoped { self.scope_now() } else { None };
        let (recording, track) = {
            let mut state = self.env.borrow_mut();
            let recording = state.evaluating.pop();
            let track = if self.session.is_some() {
                state.tracks.truncate(tracks.saturating_add(1));
                let track = state.tracks.pop();
                state.tracks.truncate(tracks);
                track
            } else {
                None
            };
            (recording, track)
        };
        let value = result?;
        let tracked = match track {
            Some(track) => {
                // A layer at or above where the evaluation began is its own.
                let passed = track.low.filter(|position| *position < start);
                // Under a provide the call pushed itself, what was captured is no place's.
                let placed = !((captured || data) && self.provides_its_own())
                    && !(scoped && scope.is_none())
                    && !fresh;
                let mut inputs = track.inputs;
                if placed && captured {
                    inputs.push(Input::Around(self.overrides_around()));
                }
                if let (true, true, Some(session)) = (placed, data, self.session) {
                    inputs.push(Input::Place(session.place()));
                }
                let inputs: Arc<[Input]> = Arc::from(inputs);
                let variant = match passed {
                    None if placed => self.keep(derived, &value, Arc::clone(&inputs), scope)?,
                    _ => None,
                };
                Tracked {
                    variant,
                    passed,
                    leaves: Some(Arc::new(track.leaves)),
                    inputs: variant.is_none().then_some(inputs),
                }
            }
            None => Tracked::default(),
        };
        let mut state = self.env.borrow_mut();
        state.add_use(&tracked);
        // A fragment holds the environment it was made in, which is no read the result records:
        // a result that holds one is the result of this use only.
        let reusable = !captured
            && !data
            && !scoped
            && !fresh
            && (self.engine.is_none() || !crate::value::holds_fragment(&value));
        if let Some(recording) = recording.filter(|recording| reusable && recording.start == start)
        {
            state.derived.insert(
                derived,
                Kept {
                    value: value.clone(),
                    reads: recording.reads,
                    tracked,
                },
            );
        }
        Ok(value)
    }
}
