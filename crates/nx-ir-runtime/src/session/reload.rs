//! Hot reload: what a build under a new program takes from the tree of the old one.
//!
//! <para>A reload builds the root again under the new program, and each component instance of
//! that build is matched to at most one instance of the old tree by its reload path
//! ([`identity`](super::identity)). A matched instance keeps its whole state when its
//! component's state declaration is unchanged and every kept value fits the new program;
//! otherwise it starts from its initial state, and so does every instance below it. The build
//! lists what started over, for the reload's report.</para>
//!
//! <para>Two declarations are compared by structure, across the two programs: a type names its
//! declarations by their module's identity and their name, never by an index, so nothing here
//! assumes the two programs number anything alike.</para>

use super::engine::Engine;
use super::identity::{written_reload_path, Ordinals, ReloadPath, ReloadState};
use super::live::Id;
use crate::content::CONTENT_TYPE;
use crate::eval::{Cx, Machine};
use crate::module::{ComponentDecl, Declaration, DeclarationKind, Field, Ref, Type};
use crate::normalize::{Labeled, Path};
use crate::program::{Program, ProgramData};
use crate::value::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// How [`Session::reload`](super::Session::reload) reloads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReloadOptions {
    /// Whether every component instance starts from its initial state, whatever the new
    /// program changed. Off by default.
    pub reset_all: bool,
}

/// One component instance a reload's report names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadEntry {
    /// The component's declared name.
    pub component: String,
    /// The identity of the module that declares it.
    pub module: String,
    /// The instance's reload path written out: one step for each component instance that
    /// encloses it and one for itself, from the root's component down, joined by `/`. A step
    /// is the component's name (`module::Name` when two linked modules declare the name), the
    /// keys of the keyed rows around it in brackets, outermost first, and `#` with its ordinal
    /// among the instances of that component and those keys: `Page#0/TodoList["a"]#0`.
    pub path: String,
}

/// What a reload started over, and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReloadReport {
    /// Whether the reload was asked to reset all: every instance started over, and the lists
    /// are empty.
    pub all: bool,
    /// The matched instances that held state and started over because their component's state
    /// declaration changed or a value they held does not fit the new program, in the new
    /// tree's order. These are the roots of the resets.
    pub changed: Vec<ReloadEntry>,
    /// The matched instances that held state and started over only because an instance above
    /// them did, in the new tree's order.
    pub below: Vec<ReloadEntry>,
    /// The instances of the old tree that held state and that no instance of the new tree
    /// took, in the old tree's order: their component was renamed, moved or removed.
    pub unmatched: Vec<ReloadEntry>,
}

impl ReloadReport {
    /// The report as JSON text: `{ "all", "changed", "below", "unmatched" }`, each list entry
    /// an object `{ "component", "module", "path" }`.
    pub fn to_json(&self) -> String {
        fn quote(text: &str, out: &mut String) {
            out.push('"');
            for character in text.chars() {
                match character {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    control if (control as u32) < 0x20 => {
                        out.push_str(&format!("\\u{:04x}", control as u32));
                    }
                    other => out.push(other),
                }
            }
            out.push('"');
        }
        let mut out = format!("{{\"all\":{}", self.all);
        for (name, entries) in [
            ("changed", &self.changed),
            ("below", &self.below),
            ("unmatched", &self.unmatched),
        ] {
            out.push_str(&format!(",\"{name}\":["));
            for (index, entry) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str("{\"component\":");
                quote(&entry.component, &mut out);
                out.push_str(",\"module\":");
                quote(&entry.module, &mut out);
                out.push_str(",\"path\":");
                quote(&entry.path, &mut out);
                out.push('}');
            }
            out.push(']');
        }
        out.push('}');
        out
    }
}

/// What [`Session::reload`](super::Session::reload) returns: the reset batch that builds the
/// new program's output, and the report of what started over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reloaded {
    pub batch: Vec<u8>,
    pub report: ReloadReport,
}

/// An instance of the old tree, for the new build to take.
#[derive(Debug)]
struct Seed {
    module: u32,
    index: u32,
    state: Vec<Value>,
    taken: bool,
}

/// An instance of the new build, for the instances it encloses.
#[derive(Debug)]
struct Placed {
    path: ReloadPath,
    ordinals: Ordinals,
    /// Whether the instance or one above it started over.
    reset: bool,
}

/// The declarations of one program that extend each declaration, by the base's key.
type Derived = HashMap<String, Vec<(String, u32, u32)>>;

/// The comparison of declarations across the old program and the new one.
#[derive(Debug)]
struct Compare {
    old: Program,
    /// What was found the same, by the declaration's key. While a declaration is compared it
    /// is held as the same, so a cycle of types ends.
    same: HashMap<String, bool>,
    /// The keys added since the question being answered began.
    visited: Vec<String>,
    derived: Option<(Derived, Derived)>,
}

/// The declarations of `program` that a reference of `module` names: its module and index.
fn resolved<'d>(
    program: &'d ProgramData,
    module: u32,
    reference: &Ref,
) -> Option<(String, u32, u32, &'d Declaration)> {
    let (target, index, declaration) = program.resolve(module, reference).ok()?;
    Some((
        format!("{}::{}", program.identity(target), declaration.name),
        target,
        index,
        declaration,
    ))
}

fn kind(program: &ProgramData, module: u32, index: u32) -> Option<&DeclarationKind> {
    program
        .linked(module)
        .and_then(|linked| linked.module.declarations.get(index as usize))
        .map(|declaration| &declaration.kind)
}

fn derived_of(program: &ProgramData) -> Derived {
    let mut derived = Derived::new();
    for (module, linked) in program.modules.iter().enumerate() {
        let module = module as u32;
        for (index, declaration) in linked.module.declarations.iter().enumerate() {
            let bases = match &declaration.kind {
                DeclarationKind::Record(record) => &record.bases,
                DeclarationKind::Union(union) => &union.bases,
                _ => continue,
            };
            let key = format!("{}::{}", program.identity(module), declaration.name);
            for base in bases.iter() {
                if let Some((base, ..)) = resolved(program, module, base) {
                    derived
                        .entry(base)
                        .or_default()
                        .push((key.clone(), module, index as u32));
                }
            }
        }
    }
    for list in derived.values_mut() {
        list.sort();
    }
    derived
}

impl Compare {
    /// Answers one question, and forgets what it assumed on the way when the answer is no: a
    /// declaration held as the same while it was compared may not be.
    fn ask(&mut self, question: impl FnOnce(&mut Self) -> bool) -> bool {
        let start = self.visited.len();
        let answer = question(self);
        if answer {
            self.visited.truncate(start);
        } else {
            for key in self.visited.drain(start..) {
                self.same.remove(&key);
            }
        }
        answer
    }

    fn types(
        &mut self,
        new: &ProgramData,
        (old_module, old): (u32, &Type),
        (new_module, found): (u32, &Type),
    ) -> bool {
        match (old, found) {
            (Type::Primitive(old), Type::Primitive(found)) => old == found,
            (
                Type::Constrained { base, interval },
                Type::Constrained {
                    base: found_base,
                    interval: found_interval,
                },
            ) => base == found_base && interval == found_interval,
            (Type::UnknownPrimitive(old), Type::UnknownPrimitive(found)) => old == found,
            (Type::Nominal(old), Type::Nominal(found)) => {
                self.references(new, (old_module, old), (new_module, found))
            }
            (
                Type::Seq {
                    item,
                    may_be_empty,
                    may_be_many,
                },
                Type::Seq {
                    item: found_item,
                    may_be_empty: found_empty,
                    may_be_many: found_many,
                },
            ) => {
                may_be_empty == found_empty
                    && may_be_many == found_many
                    && self.types(new, (old_module, item), (new_module, found_item))
            }
            (Type::Function(None), Type::Function(None)) => true,
            (Type::Function(Some(old)), Type::Function(Some(found))) => {
                old.len() == found.len()
                    && old.iter().zip(found.iter()).all(|(old, found)| {
                        old.name == found.name
                            && old.is_content == found.is_content
                            && old.is_optional == found.is_optional
                            && self.types(new, (old_module, &old.ty), (new_module, &found.ty))
                    })
            }
            _ => false,
        }
    }

    /// Whether two references name the same declaration, by module identity and name, with the
    /// same structure.
    fn references(
        &mut self,
        new: &ProgramData,
        (old_module, old): (u32, &Ref),
        (new_module, found): (u32, &Ref),
    ) -> bool {
        let program = self.old.clone();
        let Some((old_key, old_module, old_index, _)) = resolved(&program.data, old_module, old)
        else {
            return false;
        };
        let Some((new_key, new_module, new_index, _)) = resolved(new, new_module, found) else {
            return false;
        };
        old_key == new_key
            && self.declared(
                new,
                old_key,
                (old_module, old_index),
                (new_module, new_index),
            )
    }

    fn bases(
        &mut self,
        new: &ProgramData,
        (old_module, old): (u32, &[Ref]),
        (new_module, found): (u32, &[Ref]),
    ) -> bool {
        old.len() == found.len()
            && old
                .iter()
                .zip(found)
                .all(|(old, found)| self.references(new, (old_module, old), (new_module, found)))
    }

    /// Whether two field lists are the same: names, types and flags, in order, since a record
    /// is addressed by index.
    fn fields(
        &mut self,
        new: &ProgramData,
        (old_module, old): (u32, &[Field]),
        (new_module, found): (u32, &[Field]),
    ) -> bool {
        old.len() == found.len()
            && old.iter().zip(found).all(|(old, found)| {
                old.name == found.name
                    && old.is_content == found.is_content
                    && old.is_required == found.is_required
                    && self.types(new, (old_module, &old.ty), (new_module, &found.ty))
            })
    }

    /// Whether the declaration `key` names has the same structure in both programs, with
    /// every declaration it reaches and every declaration that extends it.
    fn declared(
        &mut self,
        new: &ProgramData,
        key: String,
        (old_module, old_index): (u32, u32),
        (new_module, new_index): (u32, u32),
    ) -> bool {
        if let Some(same) = self.same.get(&key) {
            return *same;
        }
        self.same.insert(key.clone(), true);
        self.visited.push(key.clone());
        let program = self.old.clone();
        let old = kind(&program.data, old_module, old_index);
        let found = kind(new, new_module, new_index);
        let same = match (old, found) {
            (Some(DeclarationKind::Record(old)), Some(DeclarationKind::Record(found))) => {
                let target = match (&old.update_target, &found.update_target) {
                    (None, None) => true,
                    (Some(old), Some(found)) => {
                        self.references(new, (old_module, old), (new_module, found))
                    }
                    _ => false,
                };
                target
                    && old.is_abstract == found.is_abstract
                    && old.key_fields == found.key_fields
                    && self.fields(new, (old_module, &old.fields), (new_module, &found.fields))
                    && self.bases(new, (old_module, &old.bases), (new_module, &found.bases))
            }
            (Some(DeclarationKind::Union(old)), Some(DeclarationKind::Union(found))) => {
                old.cases.len() == found.cases.len()
                    && old.cases.iter().zip(&found.cases).all(|(old, found)| {
                        old.name == found.name
                            && old.is_constant == found.is_constant
                            && self.fields(
                                new,
                                (old_module, &old.fields),
                                (new_module, &found.fields),
                            )
                    })
                    && self.bases(new, (old_module, &old.bases), (new_module, &found.bases))
            }
            (Some(DeclarationKind::Component(old)), Some(DeclarationKind::Component(found))) => {
                old.is_abstract == found.is_abstract
                    && old.emits.len() == found.emits.len()
                    && old.emits.iter().zip(&found.emits).all(|(old, found)| {
                        old.name == found.name
                            && self.references(
                                new,
                                (old_module, &old.action),
                                (new_module, &found.action),
                            )
                    })
                    && self.fields(new, (old_module, &old.props), (new_module, &found.props))
                    && self.fields(new, (old_module, &old.state), (new_module, &found.state))
            }
            (Some(old), Some(found)) => {
                std::mem::discriminant(old) == std::mem::discriminant(found)
            }
            _ => false,
        };
        let same = same && self.extensions(new, &key);
        self.same.insert(key, same);
        same
    }

    /// Whether the declarations that extend the declaration `key` names are the same ones in
    /// both programs, with the same structure: a field typed by an abstract record may hold
    /// any of them.
    fn extensions(&mut self, new: &ProgramData, key: &str) -> bool {
        let program = self.old.clone();
        let (old, found) = self
            .derived
            .get_or_insert_with(|| (derived_of(&program.data), derived_of(new)));
        let old = old.get(key).cloned().unwrap_or_default();
        let found = found.get(key).cloned().unwrap_or_default();
        old.len() == found.len()
            && old.into_iter().zip(found).all(
                |((old_key, old_module, old_index), (new_key, new_module, new_index))| {
                    old_key == new_key
                        && self.declared(
                            new,
                            old_key,
                            (old_module, old_index),
                            (new_module, new_index),
                        )
                },
            )
    }

    /// Whether a component's state declaration is unchanged: the same field names, each with
    /// a type that is the same by structure. The order of the fields does not matter.
    fn state(
        &mut self,
        new: &ProgramData,
        (old_module, old): (u32, &ComponentDecl),
        (new_module, found): (u32, &ComponentDecl),
    ) -> bool {
        old.state.len() == found.state.len()
            && found.state.iter().all(|field| {
                old.state
                    .iter()
                    .find(|old| old.name == field.name)
                    .is_some_and(|old| {
                        self.ask(|compare| {
                            compare.types(new, (old_module, &old.ty), (new_module, &field.ty))
                        })
                    })
            })
    }

    /// The declarations of a program that a value's `$type` may name: every record and union
    /// case shape of that name, and every component declared with it.
    fn named(program: &ProgramData, name: &str) -> Vec<(String, u32, u32)> {
        let mut found: Vec<(String, u32, u32)> = program
            .shapes(name)
            .map(|(module, shape)| (module, shape.declaration))
            .chain(
                program
                    .modules
                    .iter()
                    .enumerate()
                    .filter_map(|(module, linked)| {
                        let (index, declaration) = linked.module.find(name)?;
                        matches!(
                            declaration.kind,
                            DeclarationKind::Component(_) | DeclarationKind::Union(_)
                        )
                        .then_some((module as u32, index))
                    }),
            )
            .filter_map(|(module, index)| {
                let declaration = program.linked(module)?.module.declaration(index)?;
                Some((
                    format!("{}::{}", program.identity(module), declaration.name),
                    module,
                    index,
                ))
            })
            .collect();
        found.sort();
        found.dedup();
        found
    }

    /// Whether the declarations a `$type` or a union's name stands for are the same in both
    /// programs. A name neither program declares is not the same: nothing says what it holds.
    fn name(&mut self, new: &ProgramData, name: &str) -> bool {
        let program = self.old.clone();
        let old = Self::named(&program.data, name);
        let found = Self::named(new, name);
        !old.is_empty()
            && old.len() == found.len()
            && self.ask(|compare| {
                old.into_iter().zip(found).all(
                    |((old_key, old_module, old_index), (new_key, new_module, new_index))| {
                        old_key == new_key
                            && compare.declared(
                                new,
                                old_key,
                                (old_module, old_index),
                                (new_module, new_index),
                            )
                    },
                )
            })
    }

    /// The part of the value check that needs no evaluation: a kept value holds no function,
    /// handler, markup or component descriptor, which name the old program, and every record it
    /// holds is declared the same in both programs. A union case is data, as a string is.
    fn value(&mut self, new: &ProgramData, value: &Value) -> bool {
        match value {
            Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => true,
            Value::Seq(items) => items.iter().all(|item| self.value(new, item)),
            Value::Function(_) | Value::Handler(_) | Value::Fragment(_) => false,
            // A case is checked as the string it is to a host. Where a declared type names its
            // union, `state` compares that union already; where none does (an `object` field, a
            // sequence of `object`, an open record), the case is data. The TypeScript runtime
            // holds a case as its bare string and could not tell it from one there.
            Value::Case(_) => true,
            Value::Record(record) => {
                if let Some(name) = record.type_name() {
                    let old = self.old.clone();
                    if name == CONTENT_TYPE
                        || old.data.is_component_name(name)
                        || new.is_component_name(name)
                        || !self.name(new, name)
                    {
                        return false;
                    }
                }
                record
                    .fields
                    .iter()
                    .all(|(_, value)| self.value(new, value))
            }
        }
    }
}

/// Whether a state value holds something that names the program it was made under: a function,
/// a handler, markup, the descriptor of an authored component, or a record or a union case
/// whose type the program does not declare, of which nothing says what it holds. An instance
/// that holds one starts over on a reload, whatever the new program is.
fn names_program(program: &ProgramData, value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => false,
        Value::Case(case) => Compare::named(program, &case.union).is_empty(),
        Value::Seq(items) => items.iter().any(|item| names_program(program, item)),
        Value::Function(_) | Value::Handler(_) | Value::Fragment(_) => true,
        Value::Record(record) => {
            record.type_name().is_some_and(|name| {
                name == CONTENT_TYPE
                    || program.is_component_name(name)
                    || Compare::named(program, name).is_empty()
            }) || record
                .fields
                .iter()
                .any(|(_, value)| names_program(program, value))
        }
    }
}

/// The component instances a reload would match, in tree order, for the tests: each one's
/// reload path written out, its state values as a host would see them written, and whether a
/// value of its state names the program, so that a reload with the same program resets it.
pub(crate) fn instances(
    program: &ProgramData,
    live: &super::live::Live,
) -> Vec<(String, Vec<String>, bool)> {
    live.reload_states(program)
        .into_iter()
        .map(|state| {
            let values = state
                .state
                .iter()
                .map(|value| {
                    let mut text = String::new();
                    super::identity::signature(value, &mut text);
                    text
                })
                .collect();
            let holder = state
                .state
                .iter()
                .any(|value| names_program(program, value));
            (
                written_reload_path(&state.path, &|name| declared_twice(program, name)),
                values,
                holder,
            )
        })
        .collect()
}

/// What the build of a reload holds: the state of the old tree by reload path, where each
/// instance it has started stands, and what it found started over.
#[derive(Debug)]
pub(crate) struct Build {
    compare: Compare,
    seeds: HashMap<ReloadPath, Seed>,
    /// The paths of the old tree's instances, in tree order.
    order: Vec<ReloadPath>,
    placed: HashMap<Id, Placed>,
    /// The ordinals of the instances no instance encloses.
    root: Ordinals,
    changed: Vec<ReloadEntry>,
    below: Vec<ReloadEntry>,
}

/// Whether more than one linked module of `program` declares a component named `name`.
fn declared_twice(program: &ProgramData, name: &str) -> bool {
    program
        .modules
        .iter()
        .filter(|linked| {
            linked.module.find(name).is_some_and(|(_, declaration)| {
                matches!(declaration.kind, DeclarationKind::Component(_))
            })
        })
        .count()
        > 1
}

fn entry(program: &ProgramData, path: &[super::identity::ReloadStep]) -> Option<ReloadEntry> {
    let last = path.last()?;
    Some(ReloadEntry {
        component: last.name.to_string(),
        module: last.module.to_string(),
        path: written_reload_path(path, &|name| declared_twice(program, name)),
    })
}

fn component(program: &ProgramData, module: u32, index: u32) -> Option<&ComponentDecl> {
    match &program.linked(module)?.module.declaration(index)?.kind {
        DeclarationKind::Component(component) => Some(component),
        _ => None,
    }
}

impl Build {
    /// The build of a reload from the old program's instances. With none, every instance of
    /// the new build starts from its initial state and nothing is listed.
    pub(crate) fn new(old: &Program, states: Vec<ReloadState>) -> Build {
        let order = states.iter().map(|state| state.path.clone()).collect();
        let seeds = states
            .into_iter()
            .map(|state| {
                (
                    state.path,
                    Seed {
                        module: state.module,
                        index: state.index,
                        state: state.state,
                        taken: false,
                    },
                )
            })
            .collect();
        Build {
            compare: Compare {
                old: old.clone(),
                same: HashMap::new(),
                visited: Vec::new(),
                derived: None,
            },
            seeds,
            order,
            placed: HashMap::new(),
            root: Ordinals::default(),
            changed: Vec::new(),
            below: Vec::new(),
        }
    }

    /// The lists of the report, once the build is done: `changed`, `below` and `unmatched`.
    pub(crate) fn report(self) -> ReloadReport {
        let old = &self.compare.old.data;
        let unmatched = self
            .order
            .iter()
            .filter(|path| {
                self.seeds.get(*path).is_some_and(|seed| {
                    !seed.taken
                        && component(old, seed.module, seed.index)
                            .is_some_and(|component| !component.state.is_empty())
                })
            })
            .filter_map(|path| entry(old, path))
            .collect();
        ReloadReport {
            all: false,
            changed: self.changed,
            below: self.below,
            unmatched,
        }
    }
}

impl<'p> Engine<'p> {
    /// The state a component instance starts with in the build of a reload: the state of the
    /// old tree's instance at its reload path when its declaration is unchanged, its values
    /// fit the new program and no instance above it started over, and `initial` otherwise.
    /// Outside a reload, `initial`. Fails when a kept value cannot be checked against its new
    /// type for another reason than the type refusing it, as when the check reaches a limit:
    /// the reload then fails, and no instance starts over for it.
    pub(crate) fn reload_state(
        &self,
        machine: &Machine<'p>,
        cx: Cx,
        id: Id,
        declared: &ComponentDecl,
        initial: Vec<Value>,
    ) -> crate::Result<Vec<Value>> {
        let mut slot = self.reload.borrow_mut();
        let Some(build) = slot.as_mut() else {
            return Ok(initial);
        };
        let name = self
            .program
            .linked(cx.module)
            .and_then(|linked| linked.module.declaration(cx.declaration))
            .map(|declaration| Arc::clone(&declaration.name));
        let Some(name) = name else {
            return Ok(initial);
        };
        let module = self.program.identity(cx.module);
        let (parent, keys) = self.live.borrow().enclosing_instance(id);
        let (mut path, above, step) = match parent.and_then(|parent| build.placed.get_mut(&parent))
        {
            Some(under) => (
                under.path.clone(),
                under.reset,
                under.ordinals.step(module, Arc::clone(&name), keys),
            ),
            None => (
                Vec::new(),
                false,
                build.root.step(module, Arc::clone(&name), keys),
            ),
        };
        path.push(step);
        // The old instance at the path, when its component still stands in the old program.
        let seed = build.seeds.get_mut(&path).map(|seed| {
            seed.taken = true;
            (seed.module, seed.index, seed.state.clone())
        });
        let old_program = build.compare.old.clone();
        let matched = seed.and_then(|(module, index, state)| {
            Some((module, component(&old_program.data, module, index)?, state))
        });
        // The values the instance keeps, in the new declaration's order, when its declaration
        // is unchanged and they hold nothing of the old program. This is asked under an
        // instance that started over too: the report tells such an instance, which would have
        // started over by itself, from one that starts over only for what is above it.
        let mut held = false;
        let candidate = matched.and_then(|(old_module, old, state)| {
            held = !old.state.is_empty() || !declared.state.is_empty();
            if !build
                .compare
                .state(self.program, (old_module, old), (cx.module, declared))
            {
                return None;
            }
            declared
                .state
                .iter()
                .map(|field| {
                    let at = old.state.iter().position(|old| old.name == field.name)?;
                    let value = state.get(at)?;
                    build
                        .compare
                        .ask(|compare| compare.value(self.program, value))
                        .then(|| value.clone())
                })
                .collect::<Option<Vec<Value>>>()
        });
        let was_matched = build.seeds.contains_key(&path);
        drop(slot);
        // Each kept value is normalized against the new field's type, as a prop is at a
        // component's boundary. The build is not borrowed meanwhile: a default may evaluate.
        let kept = match candidate {
            Some(values) => {
                let label = Labeled(&name, " state");
                let root = Path::Root(&label);
                let mut kept = Some(Vec::with_capacity(values.len()));
                for (field, value) in declared.state.iter().zip(values) {
                    let path = Path::Field(&root, &field.name);
                    match machine.normalize(cx, &field.ty, value, &path) {
                        Ok(value) => kept.iter_mut().for_each(|kept| kept.push(value.clone())),
                        // The new type refuses the value: the instance starts over.
                        Err(error) if refused_by_type(&error) => {
                            kept = None;
                            break;
                        }
                        // A limit, or a fault of the image: no verdict on the value.
                        Err(error) => return Err(error),
                    }
                }
                kept
            }
            None => None,
        };
        let mut slot = self.reload.borrow_mut();
        let Some(build) = slot.as_mut() else {
            return Ok(initial);
        };
        let own = was_matched && kept.is_none();
        if held && was_matched {
            if own {
                build.changed.extend(entry(self.program, &path));
            } else if above {
                build.below.extend(entry(self.program, &path));
            }
        }
        let reset = above || own;
        build.placed.insert(
            id,
            Placed {
                path,
                ordinals: Ordinals::default(),
                reset,
            },
        );
        Ok(match kept {
            Some(kept) if !reset => kept,
            _ => initial,
        })
    }
}

/// Whether `error` is a boundary's refusal of a value: the value is of another type than the
/// one declared, lacks a field, breaks a constraint or holds a function where none may cross.
/// A kept state value refused so no longer fits its field. Any other error of the check, a
/// limit among them, says nothing of the value.
pub(crate) fn refused_by_type(error: &crate::NxIrRuntimeError) -> bool {
    error.diagnostics.first().is_some_and(|diagnostic| {
        diagnostic.limit.is_none()
            && (diagnostic.code.starts_with("nx-ir-boundary-")
                || diagnostic.code == "nx-ir-function-value")
    })
}
