//! Identity paths: where a component instance stands in the live tree, in terms a second build
//! of the same output gives the same instance. The rebuild model carries state from one build
//! to the next by them.
//!
//! <para>Reload paths are here too: where a component instance stands among the instances of
//! its component, in terms that hold across two programs. A reload carries state from the old
//! program's tree to the new one's by them.</para>

use super::flush::placed_slots;
use super::live::{At, BlockKind, Id, Kind, Live};
use crate::program::ProgramData;
use crate::value::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

/// One step of an identity path, from the root down.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Step {
    /// A block, by its node: a branch, an element of a sequence, the body of a loop, a provide
    /// or a component.
    Node(u32, u32),
    /// A row, by its position, or by its key when the loop has one.
    Row(u32),
    Keyed(String),
    /// A hole of a template instance, by its stream index.
    Hole(u32),
    /// An item of a leaf, by its position; for something data holds, the data by value and
    /// which of the things placed for it this is; for a fragment, the scope that made it, by
    /// that scope's own path. A fragment of the same template made by another scope is another
    /// item, as it is to a flush, which keeps an instance only for a fragment of its scope.
    Item {
        index: u32,
        data: Option<String>,
        ordinal: u32,
        creator: Option<Vec<Step>>,
    },
    /// A template instance, by its template node.
    Instance(u32, u32, u32),
    /// A component instance, by its declaration.
    Component(u32, u32),
    /// A realized item, by its element's stream node, its template field and its key.
    Realized(u32, u32, String),
}

/// How many scopes a path follows from a fragment to the scope that made it, each through its
/// own path.
const MAX_CREATORS: u32 = 8;

/// The item of a leaf being placed: the leaf, the item's position and value, and how many
/// instances it has placed so far.
#[derive(Debug)]
pub(crate) struct Placing {
    pub(crate) leaf: Id,
    pub(crate) index: u32,
    pub(crate) value: Value,
    pub(crate) next: u32,
}

/// A key in its written form, as the `nx-ir-duplicate-key` diagnostic prints it: `7`,
/// `["w1", "a@x.dev"]`, `MemberRef { workspace="w1" email="a@x.dev" }`.
pub(crate) fn written(value: &Value, out: &mut String) {
    match value {
        Value::Str(text) => {
            let _ = write!(out, "{text:?}");
        }
        Value::Seq(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                written(item, out);
            }
            out.push(']');
        }
        Value::Record(record) => {
            let _ = write!(out, "{} {{", record.type_name().unwrap_or("record"));
            for (name, value) in &record.fields {
                let _ = write!(out, " {name}=");
                written(value, out);
            }
            out.push_str(" }");
        }
        Value::Case(case) => out.push_str(&case.case),
        Value::Float(value) => {
            let _ = write!(out, "{value}");
        }
        other => signature(other, out),
    }
}

/// A value as an identity path tells data apart: what a host would see written, with a
/// fragment by the template node it constructs and its captures.
pub(crate) fn signature(value: &Value, out: &mut String) {
    match value {
        Value::Bool(value) => {
            let _ = write!(out, "{value}");
        }
        Value::Int(value) => {
            let _ = write!(out, "{value}");
        }
        Value::Float(value) => {
            let _ = write!(out, "f{:x}", value.to_bits());
        }
        Value::Str(text) => {
            let _ = write!(out, "{text:?}");
        }
        Value::Seq(items) => {
            out.push('[');
            for item in items.iter() {
                signature(item, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Record(record) => {
            let _ = write!(out, "{}{{", record.type_name().unwrap_or(""));
            for (name, value) in &record.fields {
                let _ = write!(out, "{name}=");
                signature(value, out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Case(case) => {
            let _ = write!(out, "{:?}", case.case);
        }
        Value::Function(function) => {
            let _ = write!(out, "fn {}::{}", function.module, function.name);
        }
        Value::Handler(handler) => {
            let _ = write!(out, "h {}::{}", handler.module, handler.node);
        }
        Value::Fragment(fragment) => {
            let _ = write!(
                out,
                "<{}.{}.{}(",
                fragment.module, fragment.template, fragment.tnode
            );
            for value in fragment.frame.iter().flatten() {
                signature(value, out);
                out.push(',');
            }
            out.push_str(")>");
        }
    }
}

impl Live {
    /// The identity path of slot `id`. `placing` is the items being placed, innermost last,
    /// for a slot whose leaf does not hold its item yet.
    pub(crate) fn path_of(&self, id: Id, placing: &[Placing]) -> Vec<Step> {
        self.path_within(At::own(id), placing, 0)
    }

    /// The identity path of `at`, a slot's own part or one of its levels: a level's is the
    /// path its placement slot had (D10).
    pub(crate) fn path_at(&self, at: At, placing: &[Placing]) -> Vec<Step> {
        self.path_within(at, placing, 0)
    }

    /// The path of the scope that made what `at` places, when a fragment did and its scope
    /// still stands. A scope is made before what it makes, so the paths end; `depth` bounds
    /// them all the same.
    fn creator_of(&self, at: At, placing: &[Placing], depth: u32) -> Option<Vec<Step>> {
        let scope = self.creator_at(at)?;
        if depth >= MAX_CREATORS
            || (scope.id == at.id && scope.level == at.level)
            || !self.alive(scope)
        {
            return None;
        }
        let place = At {
            id: scope.id,
            level: scope.level,
        };
        Some(self.path_within(place, placing, depth.saturating_add(1)))
    }

    fn path_within(&self, start: At, placing: &[Placing], depth: u32) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut at = start.id;
        let mut first = Some(start);
        while let Some(slot) = self.get(at) {
            let from = first.take().unwrap_or(At::own(at));
            if !from.is_level() {
                match &slot.kind {
                    Kind::Instance(instance) => steps.push(Step::Instance(
                        instance.made.module,
                        instance.made.template,
                        instance.made.tnode,
                    )),
                    Kind::Component(component) => {
                        steps.push(Step::Component(component.module(), component.index()));
                    }
                    Kind::Block(block) => steps.push(Step::Node(block.module, block.node)),
                    _ => {}
                }
                // A construction held directly at a block position is where the leaf it stands
                // for held it: the leaf's one item, at the position's node. Held at a level's
                // body, it is the first of its slot's numbering, as a slot held at a
                // component's body was.
                let own = At::own(at);
                if let (Some(_), Some(made)) = (self.held_at(own), self.made_at(own)) {
                    steps.push(Step::Item {
                        index: 0,
                        data: None,
                        ordinal: if slot.levels.is_empty() {
                            slot.ordinal
                        } else {
                            0
                        },
                        creator: self.creator_of(own, placing, depth),
                    });
                    steps.push(Step::Node(made.module, made.node));
                }
            }
            // The levels from the one the walk starts at outward, each as its placement slot.
            let innermost = if from.is_level() {
                usize::from(from.level).saturating_add(1)
            } else {
                slot.levels.len()
            };
            for index in (0..innermost.min(slot.levels.len())).rev() {
                let Some(level) = slot.levels.get(index) else {
                    continue;
                };
                let component = &level.component;
                steps.push(Step::Component(component.module(), component.index()));
                let place = At::level(at, index);
                if let (Some(_), Some(made)) = (&component.held, &component.made) {
                    steps.push(Step::Item {
                        index: 0,
                        data: None,
                        ordinal: if index == 0 { slot.ordinal } else { 0 },
                        creator: self.creator_of(place, placing, depth),
                    });
                    steps.push(Step::Node(made.module, made.node));
                }
            }
            match &slot.kind {
                Kind::Instance(_) | Kind::Component(_) | Kind::Block(_) | Kind::Reserved => {}
                Kind::Row(row) => steps.push(match &row.key {
                    Some(key) => {
                        let mut text = String::new();
                        signature(key, &mut text);
                        Step::Keyed(text)
                    }
                    None => Step::Row(match row.index.value {
                        Value::Int(index) => index as u32,
                        _ => 0,
                    }),
                }),
                Kind::Root(_) => {}
                Kind::Realized(realized) => steps.push(Step::Realized(
                    realized.tnode,
                    realized.template,
                    realized.key.text(),
                )),
            }
            let Some(parent) = slot.parent else {
                break;
            };
            match self.get(parent).map(|slot| &slot.kind) {
                Some(Kind::Instance(instance)) => {
                    if let Some(hole) = instance.holes.iter().position(|block| *block == at) {
                        steps.push(Step::Hole(hole as u32));
                    }
                }
                Some(Kind::Block(block)) => {
                    if let BlockKind::Leaf { items } = &block.kind {
                        let found = placing.iter().rev().find(|entry| entry.leaf == parent);
                        let step = match found {
                            Some(entry) => Some((entry.index, entry.value.clone())),
                            None => items.iter().enumerate().find_map(|(index, item)| {
                                let mut inside = Vec::new();
                                placed_slots(&item.placed, &mut inside);
                                inside
                                    .contains(&at)
                                    .then(|| (index as u32, item.value.clone()))
                            }),
                        };
                        if let Some((index, value)) = step {
                            // Data is told apart by value: a record that changes is another
                            // record, and what it held is dropped with it.
                            let data = match &value {
                                Value::Record(_) => {
                                    let mut text = String::new();
                                    signature(&value, &mut text);
                                    Some(text)
                                }
                                _ => None,
                            };
                            steps.push(Step::Item {
                                index,
                                data,
                                ordinal: slot.ordinal,
                                creator: self.creator_of(self.outer(at), placing, depth),
                            });
                        }
                    }
                }
                _ => {}
            }
            at = parent;
        }
        steps.reverse();
        steps
    }

    /// The state of every component instance as the model tells instances apart: each identity
    /// path written out, with the state values there as a host would see them written. Two
    /// sessions that hold the same instances with the same state give the same map.
    pub(crate) fn states_written(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        self.states()
            .into_iter()
            .map(|(path, values)| {
                let values = values
                    .iter()
                    .map(|value| {
                        let mut text = String::new();
                        signature(value, &mut text);
                        text
                    })
                    .collect();
                (format!("{path:?}"), values)
            })
            .collect()
    }

    /// The state of every component instance, by its identity path.
    pub(crate) fn states(&self) -> std::collections::HashMap<Vec<Step>, Vec<Value>> {
        let mut out = std::collections::HashMap::new();
        for id in self.ids() {
            // Each level is a component instance with no state, as its placement slot was.
            for index in 0..self.levels(id).len() {
                out.insert(self.path_at(At::level(id, index), &[]), Vec::new());
            }
            if let Some(component) = self.component(id) {
                out.insert(
                    self.path_of(id, &[]),
                    component
                        .state
                        .iter()
                        .map(|cell| cell.value.clone())
                        .collect(),
                );
            }
        }
        out
    }
}

/// One step of a reload path: a component instance among the instances of its component under
/// the instance that encloses it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ReloadStep {
    /// The identity of the module that declares the component, and its declared name.
    pub module: Arc<str>,
    pub name: Arc<str>,
    /// The keys of every keyed row between the enclosing instance and this one, outermost
    /// first, each as [`signature`] writes it.
    pub keys: Vec<String>,
    /// How many instances of the same component with the same keys come before it under the
    /// same enclosing instance, in tree order.
    pub ordinal: u32,
}

/// A reload path: from the root, one step for each component instance that encloses an
/// instance, and one for the instance itself. It names no program index, so it matches an
/// instance of one program with an instance of another.
pub(crate) type ReloadPath = Vec<ReloadStep>;

/// What the instances that share an ordinal count have alike: their component, by its module's
/// identity and its name, and their keys.
type InstanceKind = (Arc<str>, Arc<str>, Vec<String>);

/// The next ordinal of each kind of instance under one enclosing instance.
#[derive(Debug, Default)]
pub(crate) struct Ordinals(HashMap<InstanceKind, u32>);

impl Ordinals {
    /// The step of the next instance of a component with these keys.
    pub(crate) fn step(
        &mut self,
        module: Arc<str>,
        name: Arc<str>,
        keys: Vec<String>,
    ) -> ReloadStep {
        let next = self
            .0
            .entry((Arc::clone(&module), Arc::clone(&name), keys.clone()))
            .or_insert(0);
        let ordinal = *next;
        *next = next.saturating_add(1);
        ReloadStep {
            module,
            name,
            keys,
            ordinal,
        }
    }
}

/// A reload path written out, as a reload's report gives it: each step as the component's
/// name, then its keys, if any, in brackets, comma-separated and outermost first, then `#` and
/// the ordinal, with the steps joined by `/`: `Page#0/TodoList["a"]#0`. A name is written
/// `module::Name` where `qualified` says more than one module declares it.
pub(crate) fn written_reload_path(path: &[ReloadStep], qualified: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::new();
    for (index, step) in path.iter().enumerate() {
        if index > 0 {
            out.push('/');
        }
        if qualified(&step.name) {
            let _ = write!(out, "{}::", step.module);
        }
        out.push_str(&step.name);
        if !step.keys.is_empty() {
            let _ = write!(out, "[{}]", step.keys.join(","));
        }
        let _ = write!(out, "#{}", step.ordinal);
    }
    out
}

/// A component instance as a reload finds it in the old tree: its reload path, its
/// declaration, and its state in the declaration's order.
#[derive(Debug, Clone)]
pub(crate) struct ReloadState {
    pub path: ReloadPath,
    pub module: u32,
    pub index: u32,
    pub state: Vec<Value>,
}

/// The walk that gives each component instance its reload path.
struct ReloadWalk<'a> {
    live: &'a Live,
    program: &'a ProgramData,
    out: Vec<ReloadState>,
}

/// The instance a walk is under: its path, and the ordinals of the instances it encloses.
#[derive(Default)]
struct Enclosing {
    path: ReloadPath,
    ordinals: Ordinals,
}

impl ReloadWalk<'_> {
    /// Walks slot `id`: each of its levels as an enclosing instance in turn, outermost first,
    /// then its own part under the innermost (D10).
    fn slot(&mut self, id: Id, under: &mut Enclosing, keys: &mut Vec<String>) {
        let Some(slot) = self.live.get(id) else {
            return;
        };
        let Some((first, rest)) = slot.levels.split_first() else {
            self.own(id, under, keys);
            return;
        };
        let mut inside = self.enter(&first.component, under, keys);
        for level in rest {
            inside = self.enter(&level.component, &mut inside, &[]);
        }
        self.own(id, &mut inside, &mut Vec::new());
    }

    /// Lists component instance `component` under `under`, and returns what it encloses.
    fn enter(
        &mut self,
        component: &super::live::Component,
        under: &mut Enclosing,
        keys: &[String],
    ) -> Enclosing {
        let name = self
            .program
            .linked(component.module())
            .and_then(|linked| linked.module.declaration(component.index()))
            .map_or_else(
                || Arc::clone(component.name()),
                |found| Arc::clone(&found.name),
            );
        let step = under.ordinals.step(
            self.program.identity(component.module()),
            name,
            keys.to_vec(),
        );
        let inside = Enclosing {
            path: under.path.iter().cloned().chain([step]).collect(),
            ordinals: Ordinals::default(),
        };
        self.out.push(ReloadState {
            path: inside.path.clone(),
            module: component.module(),
            index: component.index(),
            state: component
                .state
                .iter()
                .map(|cell| cell.value.clone())
                .collect(),
        });
        inside
    }

    fn own(&mut self, id: Id, under: &mut Enclosing, keys: &mut Vec<String>) {
        let Some(slot) = self.live.get(id) else {
            return;
        };
        match &slot.kind {
            Kind::Root(root) => {
                if let Some(child) = root.child {
                    self.slot(child, under, keys);
                }
            }
            Kind::Component(component) => {
                let mut inside = self.enter(component, under, keys);
                if let Some(body) = component.body {
                    self.slot(body, &mut inside, &mut Vec::new());
                }
            }
            // The realized items of an instance are not walked: they take no part in a reload.
            Kind::Instance(instance) => {
                for hole in &instance.holes {
                    self.slot(*hole, under, keys);
                }
            }
            Kind::Block(block) => match &block.kind {
                BlockKind::Leaf { items } => {
                    let mut placed = Vec::new();
                    for item in items {
                        placed_slots(&item.placed, &mut placed);
                    }
                    for id in placed {
                        self.slot(id, under, keys);
                    }
                }
                BlockKind::If { body, .. } | BlockKind::Provide { body, .. } => {
                    if let Some(body) = body {
                        self.slot(*body, under, keys);
                    }
                }
                BlockKind::For { rows } => {
                    for row in rows {
                        self.slot(*row, under, keys);
                    }
                }
                BlockKind::Seq { elements } => {
                    for element in elements {
                        self.slot(*element, under, keys);
                    }
                }
            },
            Kind::Row(row) => {
                if let Some(key) = &row.key {
                    let mut text = String::new();
                    signature(key, &mut text);
                    keys.push(text);
                }
                if let Some(body) = row.body {
                    self.slot(body, under, keys);
                }
                if row.key.is_some() {
                    keys.pop();
                }
            }
            Kind::Realized(_) | Kind::Reserved => {}
        }
    }
}

impl Live {
    /// Every component instance outside realized items, in tree order, with its reload path
    /// and its state. `program` is the program the tree was built under.
    pub(crate) fn reload_states(&self, program: &ProgramData) -> Vec<ReloadState> {
        let mut walk = ReloadWalk {
            live: self,
            program,
            out: Vec::new(),
        };
        walk.slot(
            super::live::ROOT,
            &mut Enclosing::default(),
            &mut Vec::new(),
        );
        walk.out
    }

    /// The component instance or level that encloses `id`, a level or an own part, if any, and
    /// the keys of every keyed row between the two, outermost first. A level encloses the next
    /// level of its slot and the slot's own part.
    pub(crate) fn enclosing_instance(&self, id: At) -> (Option<At>, Vec<String>) {
        let mut keys = Vec::new();
        if id.is_level() || !self.levels(id.id).is_empty() {
            let inner = self.position(id.id, usize::from(id.level));
            if let Some(above) = self.up(inner).filter(|above| above.id == id.id) {
                return (Some(above), keys);
            }
        }
        let mut at = self.get(id.id).and_then(|slot| slot.parent);
        let mut found = None;
        while let Some(above) = at {
            let Some(slot) = self.get(above) else {
                break;
            };
            if let Some(last) = slot.levels.len().checked_sub(1) {
                if !matches!(slot.kind, Kind::Component(_)) {
                    found = Some(At::level(above, last));
                    break;
                }
            }
            match &slot.kind {
                Kind::Component(_) => {
                    found = Some(At::own(above));
                    break;
                }
                Kind::Row(row) => {
                    if let Some(key) = &row.key {
                        let mut text = String::new();
                        signature(key, &mut text);
                        keys.push(text);
                    }
                }
                _ => {}
            }
            at = slot.parent;
        }
        keys.reverse();
        (found, keys)
    }
}
