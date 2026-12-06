//! Identity paths: where a component instance stands in the live tree, in terms a second build
//! of the same output gives the same instance. The rebuild model carries state from one build
//! to the next by them.

use super::flush::placed_slots;
use super::live::{BlockKind, Id, Kind, Live};
use crate::value::Value;
use std::fmt::Write as _;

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
        self.path_within(id, placing, 0)
    }

    /// The path of the scope that made what slot `id` places, when a fragment did and its
    /// scope still stands. A scope is made before what it makes, so the paths end; `depth`
    /// bounds them all the same.
    fn creator_of(&self, id: Id, placing: &[Placing], depth: u32) -> Option<Vec<Step>> {
        let scope = self.made(id)?.creator?;
        if depth >= MAX_CREATORS || scope.id == id || !self.alive(scope) {
            return None;
        }
        Some(self.path_within(scope.id, placing, depth.saturating_add(1)))
    }

    fn path_within(&self, id: Id, placing: &[Placing], depth: u32) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut at = id;
        while let Some(slot) = self.get(at) {
            match &slot.kind {
                Kind::Instance(instance) => steps.push(Step::Instance(
                    instance.made.module,
                    instance.made.template,
                    instance.made.tnode,
                )),
                Kind::Component(component) => {
                    steps.push(Step::Component(component.module, component.index));
                }
                Kind::Block(block) => steps.push(Step::Node(block.module, block.node)),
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
                    realized.key.clone(),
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
                                creator: self.creator_of(at, placing, depth),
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
