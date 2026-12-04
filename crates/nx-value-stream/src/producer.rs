//! The reference producer: a positional diff of two NX values into a batch.
//!
//! <para>It types each value against the schema (so it knows a constant case from a string, a
//! node from an inline record and a field's index), creates new nodes children first, writes
//! `ROOT` when the root changed, then field and list changes in document order, then frees in
//! ascending node id order. Ids, strings, types and tokens are given in order of first use as the
//! batch is written, so the bytes are deterministic.</para>
//!
//! <para>Phase 3's runtime replaces this producer, not the format.</para>

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use nx_value::NxValue;

use crate::mirror::TYPE_ENTRY;
use crate::schema::{Declared, Schema, TypeKey};
use crate::wire::{
    decode_dispatch, namespace, type_kind, Batch, Direction, FieldEntry, Header, Op, Result,
    StreamError, StringSection, TypeEntry, Value, FIELD_FLAG_CONTENT, NONE, TYPE_FLAG_UPDATE,
};

fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(StreamError::new(message))
}

/// A value typed against the schema, before it has ids on the wire.
#[derive(Debug, Clone)]
enum Tv {
    Empty,
    Bool(bool),
    Int(i64),
    Float(u64),
    Str(String),
    Case(TypeKey, u32),
    Node(Box<TNode>),
    List(Vec<Tv>),
    Record(TypeKey, Vec<(u32, Tv)>),
    Open(Vec<(String, Tv)>),
    Handler { source: String, action: TypeKey },
    Function { module: String, name: String },
}

#[derive(Debug, Clone)]
struct TNode {
    /// `NONE` until the node is created.
    id: u32,
    ty: Option<TypeKey>,
    fields: Fields,
}

#[derive(Debug, Clone)]
enum Fields {
    Typed(Vec<(u32, Tv)>),
    Open(Vec<(String, Tv)>),
}

/// A value of an op, with strings and types still symbolic.
#[derive(Debug, Clone)]
enum Sv {
    Absent,
    Empty,
    Bool(bool),
    Int(i64),
    Float(u64),
    Str(String),
    Case(TypeKey, u32),
    Node(u32),
    List(Vec<Sv>),
    Record(TypeKey, Vec<(u32, Sv)>),
    Open(Vec<(String, Sv)>),
    Handler { source: String, action: TypeKey },
    Function { module: String, name: String },
}

#[derive(Debug, Clone)]
enum SOp {
    Root(Sv),
    Create {
        node: u32,
        ty: Option<TypeKey>,
        fields: Vec<(u32, Sv)>,
        named: Vec<(String, Sv)>,
    },
    Set {
        node: u32,
        field: u32,
        value: Sv,
    },
    SetNamed {
        node: u32,
        name: String,
        value: Sv,
    },
    Splice {
        node: u32,
        field: u32,
        position: u32,
        remove: u32,
        values: Vec<Sv>,
    },
    ListSet {
        node: u32,
        field: u32,
        position: u32,
        value: Sv,
    },
    Free(u32),
}

fn contains_node(value: &Tv) -> bool {
    match value {
        Tv::Node(_) => true,
        Tv::List(items) => items.iter().any(contains_node),
        Tv::Record(_, fields) => fields.iter().any(|(_, v)| contains_node(v)),
        Tv::Open(entries) => entries.iter().any(|(_, v)| contains_node(v)),
        _ => false,
    }
}

/// Equality that ignores node ids.
fn same(a: &Tv, b: &Tv) -> bool {
    match (a, b) {
        (Tv::Empty, Tv::Empty) => true,
        (Tv::Bool(x), Tv::Bool(y)) => x == y,
        (Tv::Int(x), Tv::Int(y)) => x == y,
        (Tv::Float(x), Tv::Float(y)) => x == y,
        (Tv::Str(x), Tv::Str(y)) => x == y,
        (Tv::Case(t, i), Tv::Case(u, j)) => t == u && i == j,
        (Tv::Node(x), Tv::Node(y)) => {
            x.ty == y.ty
                && match (&x.fields, &y.fields) {
                    (Fields::Typed(f), Fields::Typed(g)) => {
                        f.len() == g.len()
                            && f.iter().zip(g).all(|((i, v), (j, w))| i == j && same(v, w))
                    }
                    (Fields::Open(f), Fields::Open(g)) => {
                        f.len() == g.len()
                            && f.iter().zip(g).all(|((i, v), (j, w))| i == j && same(v, w))
                    }
                    _ => false,
                }
        }
        (Tv::List(x), Tv::List(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w))
        }
        (Tv::Record(t, f), Tv::Record(u, g)) => {
            t == u
                && f.len() == g.len()
                && f.iter().zip(g).all(|((i, v), (j, w))| i == j && same(v, w))
        }
        (Tv::Open(f), Tv::Open(g)) => {
            f.len() == g.len() && f.iter().zip(g).all(|((i, v), (j, w))| i == j && same(v, w))
        }
        (
            Tv::Handler {
                source: s,
                action: a,
            },
            Tv::Handler {
                source: t,
                action: b,
            },
        ) => s == t && a == b,
        (Tv::Function { module: m, name: n }, Tv::Function { module: o, name: p }) => {
            m == o && n == p
        }
        _ => false,
    }
}

fn list_like(value: &Tv) -> Option<&[Tv]> {
    match value {
        Tv::Empty => Some(&[]),
        Tv::List(items) => Some(items),
        _ => None,
    }
}

/// A dispatch the producer accepted: the handler's token and source token, and the action value.
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchEvent {
    pub token: u32,
    /// The handler as the value named it (its `token` property).
    pub handler: String,
    pub value: NxValue,
}

/// A dispatch the producer ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleDispatch {
    pub token: u32,
    pub reason: String,
}

/// What the producer did with a dispatch batch.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DispatchOutcome {
    pub events: Vec<DispatchEvent>,
    pub stale: Vec<StaleDispatch>,
}

/// The reference producer: one session with one host.
#[derive(Debug, Clone)]
pub struct ReferenceProducer {
    schema: Schema,
    epoch: u32,
    sequence: u32,
    reset_next: bool,
    dispatch_sequence: u32,
    // Session tables.
    type_ids: HashMap<TypeKey, u32>,
    types_by_id: Vec<TypeKey>,
    sent_fields: Vec<usize>,
    strings: HashMap<String, u32>,
    next_string: u32,
    tokens: HashMap<String, u32>,
    next_token: u32,
    held: HashMap<u32, String>,
    /// The action type of each held handler, which a dispatch's value must have.
    held_actions: HashMap<u32, TypeKey>,
    // Node ids.
    live: HashSet<u32>,
    free_heap: BinaryHeap<Reverse<u32>>,
    next_fresh: u32,
    freed_pending: Vec<u32>,
    // The current value.
    current: Option<Tv>,
    current_source: Option<NxValue>,
}

/// One batch being built.
#[derive(Default)]
struct Pending {
    creates: Vec<SOp>,
    root: Option<SOp>,
    changes: Vec<SOp>,
    frees: Vec<u32>,
}

impl ReferenceProducer {
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            epoch: 0,
            sequence: 0,
            reset_next: false,
            dispatch_sequence: 0,
            type_ids: HashMap::new(),
            types_by_id: Vec::new(),
            sent_fields: Vec::new(),
            strings: HashMap::new(),
            next_string: 0,
            tokens: HashMap::new(),
            next_token: 0,
            held: HashMap::new(),
            held_actions: HashMap::new(),
            live: HashSet::new(),
            free_heap: BinaryHeap::new(),
            next_fresh: 0,
            freed_pending: Vec::new(),
            current: None,
            current_source: None,
        }
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The tokens of the handlers in the current value, with the handler each names.
    pub fn held_tokens(&self) -> &HashMap<u32, String> {
        &self.held
    }

    /// The wire id the session gave a type, if it has sent it.
    pub fn type_id(&self, key: TypeKey) -> Option<u32> {
        self.type_ids.get(&key).copied()
    }

    /// The batch that takes the host from the current value to `value`: a build when there is
    /// no current value, a positional diff otherwise.
    pub fn update(&mut self, value: &NxValue) -> Result<Vec<u8>> {
        let mut new = self.type_value(value, Declared::Any, namespace::HTML)?;
        let mut pending = Pending::default();
        match self.current.take() {
            None => {
                let sv = self.create(&mut new, &mut pending);
                pending.root = Some(SOp::Root(sv));
            }
            Some(mut old) => {
                if let (Tv::Node(o), Tv::Node(n)) = (&mut old, &mut new) {
                    if o.ty == n.ty {
                        self.diff_node(o, n, &mut pending);
                    } else {
                        self.replace_root(&old, &mut new, &mut pending);
                    }
                } else if same(&old, &new) {
                    new = old;
                } else {
                    self.replace_root(&old, &mut new, &mut pending);
                }
            }
        }
        self.current = Some(new);
        self.current_source = Some(value.clone());
        self.finish(pending)
    }

    /// Starts the session over: a reset batch with a new epoch that builds the current value.
    pub fn reset(&mut self) -> Result<Vec<u8>> {
        let source = self.current_source.clone().unwrap_or_else(NxValue::empty);
        let schema = self.schema.clone();
        let epoch = self.epoch + 1;
        *self = ReferenceProducer::new(schema);
        self.epoch = epoch;
        self.reset_next = true;
        self.update(&source)
    }

    fn replace_root(&mut self, old: &Tv, new: &mut Tv, pending: &mut Pending) {
        let sv = self.create(new, pending);
        pending.root = Some(SOp::Root(sv));
        self.detach(old, pending);
    }

    // ------------------------------------------------------------------------------- typing

    fn type_value(&mut self, value: &NxValue, hint: Declared, ns: u32) -> Result<Tv> {
        Ok(match value {
            NxValue::Null => Tv::Empty,
            NxValue::Bool(v) => Tv::Bool(*v),
            NxValue::Int32(v) => Tv::Int(i64::from(*v)),
            NxValue::Int(v) => Tv::Int(*v),
            NxValue::Float32(v) => Tv::Float(crate::wire::float_bits(f64::from(*v))),
            NxValue::Float(v) => Tv::Float(crate::wire::float_bits(*v)),
            NxValue::String(s) => match hint {
                Declared::Nominal(key) => {
                    let ty = self.schema.get(key);
                    match ty.cases.iter().position(|c| c == s) {
                        Some(index) if ty.kind == type_kind::UNION && ty.constant_cases[index] => {
                            Tv::Case(key, index as u32)
                        }
                        _ => Tv::Str(s.clone()),
                    }
                }
                _ => Tv::Str(s.clone()),
            },
            NxValue::Array(items) => {
                if items.is_empty() {
                    Tv::Empty
                } else {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        let typed = self.type_value(item, hint, ns)?;
                        if matches!(typed, Tv::List(_) | Tv::Empty) {
                            return err("a list holds an empty value or a list");
                        }
                        out.push(typed);
                    }
                    Tv::List(out)
                }
            }
            NxValue::Record {
                type_name,
                properties,
            } => self.type_record(type_name.as_deref(), properties, hint, ns)?,
        })
    }

    fn resolve_type(&self, name: &str, hint: Declared) -> Option<TypeKey> {
        if let Declared::Nominal(key) = hint {
            let ty = self.schema.get(key);
            if ty.name == name && ty.kind != type_kind::UNION {
                return Some(key);
            }
        }
        self.schema
            .by_name(name)
            .iter()
            .copied()
            .find(|key| self.schema.get(*key).kind != type_kind::UNION)
    }

    fn type_record(
        &mut self,
        type_name: Option<&str>,
        properties: &BTreeMap<String, NxValue>,
        hint: Declared,
        ns: u32,
    ) -> Result<Tv> {
        let Some(name) = type_name else {
            return self.type_open(None, properties, ns);
        };
        let key = if name == crate::schema::CONTENT_TYPE {
            Some(self.schema.content_type())
        } else {
            self.resolve_type(name, hint)
        };
        if key.is_none() {
            if name == "Function" {
                if let (Some(NxValue::String(module)), Some(NxValue::String(fname)), 2) = (
                    properties.get("module"),
                    properties.get("name"),
                    properties.len(),
                ) {
                    return Ok(Tv::Function {
                        module: module.clone(),
                        name: fname.clone(),
                    });
                }
            }
            if name == "ActionHandler" {
                if let (Some(NxValue::String(action)), Some(NxValue::String(token))) =
                    (properties.get("action"), properties.get("token"))
                {
                    let Some(action) = self.resolve_type(action, Declared::Any) else {
                        return err(format!(
                            "a handler names action {action}, which is not a type"
                        ));
                    };
                    return Ok(Tv::Handler {
                        source: token.clone(),
                        action,
                    });
                }
            }
            if self.schema.is_element_tag(name) {
                return self.type_element(name, properties, ns);
            }
            return self.type_open(Some(name), properties, ns);
        }
        let key = key.unwrap();
        let ty = self.schema.get(key).clone();
        let mut fields = Vec::with_capacity(properties.len());
        for (prop, value) in properties {
            let Some(index) = ty.field_index(prop) else {
                return err(format!("{name} has no field {prop}"));
            };
            let field = &ty.fields[index as usize];
            let typed = if prop == "$env" {
                self.type_value(value, Declared::Any, ns)?
            } else {
                self.type_value(value, field.declared, ns)?
            };
            fields.push((index, typed));
        }
        fields.sort_by_key(|(index, _)| *index);
        if ty.is_node_kind() || fields.iter().any(|(_, v)| contains_node(v)) {
            Ok(Tv::Node(Box::new(TNode {
                id: NONE,
                ty: Some(key),
                fields: Fields::Typed(fields),
            })))
        } else {
            Ok(Tv::Record(key, fields))
        }
    }

    fn type_open(
        &mut self,
        type_name: Option<&str>,
        properties: &BTreeMap<String, NxValue>,
        ns: u32,
    ) -> Result<Tv> {
        let mut entries: Vec<(String, Tv)> = Vec::with_capacity(properties.len() + 1);
        if let Some(name) = type_name {
            entries.push((TYPE_ENTRY.to_string(), Tv::Str(name.to_string())));
        }
        for (prop, value) in properties {
            entries.push((prop.clone(), self.type_value(value, Declared::Any, ns)?));
        }
        entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        if entries.iter().any(|(_, v)| contains_node(v)) {
            Ok(Tv::Node(Box::new(TNode {
                id: NONE,
                ty: None,
                fields: Fields::Open(entries),
            })))
        } else {
            Ok(Tv::Open(entries))
        }
    }

    fn type_element(
        &mut self,
        tag: &str,
        properties: &BTreeMap<String, NxValue>,
        ns: u32,
    ) -> Result<Tv> {
        let ns = match tag {
            "svg" => namespace::SVG,
            "math" => namespace::MATHML,
            _ => ns,
        };
        let child_ns = if ns == namespace::SVG && tag == "foreignObject" {
            namespace::HTML
        } else {
            ns
        };
        let key = self.schema.element_type(ns, tag);
        let mut fields = Vec::with_capacity(properties.len());
        for (prop, value) in properties {
            let index = self.schema.element_field(key, prop);
            let mut typed = self.type_value(value, Declared::Any, child_ns)?;
            if self.schema.get(key).fields[index as usize].content
                && !matches!(typed, Tv::List(_) | Tv::Empty)
            {
                typed = Tv::List(vec![typed]);
            }
            fields.push((index, typed));
        }
        fields.sort_by_key(|(index, _)| *index);
        Ok(Tv::Node(Box::new(TNode {
            id: NONE,
            ty: Some(key),
            fields: Fields::Typed(fields),
        })))
    }

    // ------------------------------------------------------------------------------- nodes

    fn alloc(&mut self) -> u32 {
        let id = match self.free_heap.peek() {
            Some(Reverse(free)) if *free < self.next_fresh => {
                let id = *free;
                self.free_heap.pop();
                id
            }
            _ => {
                let id = self.next_fresh;
                self.next_fresh += 1;
                id
            }
        };
        self.live.insert(id);
        id
    }

    /// Creates every node of a new value, children first, and returns the value for its op.
    fn create(&mut self, value: &mut Tv, pending: &mut Pending) -> Sv {
        match value {
            Tv::Node(node) => {
                let (fields, named) = match &mut node.fields {
                    Fields::Typed(fields) => (
                        fields
                            .iter_mut()
                            .map(|(index, v)| (*index, self.create(v, pending)))
                            .collect(),
                        Vec::new(),
                    ),
                    Fields::Open(entries) => (
                        Vec::new(),
                        entries
                            .iter_mut()
                            .map(|(name, v)| (name.clone(), self.create(v, pending)))
                            .collect(),
                    ),
                };
                let id = self.alloc();
                node.id = id;
                pending.creates.push(SOp::Create {
                    node: id,
                    ty: node.ty,
                    fields,
                    named,
                });
                Sv::Node(id)
            }
            Tv::List(items) => {
                Sv::List(items.iter_mut().map(|v| self.create(v, pending)).collect())
            }
            Tv::Record(ty, fields) => Sv::Record(
                *ty,
                fields
                    .iter_mut()
                    .map(|(i, v)| (*i, self.create(v, pending)))
                    .collect(),
            ),
            Tv::Open(entries) => Sv::Open(
                entries
                    .iter_mut()
                    .map(|(n, v)| (n.clone(), self.create(v, pending)))
                    .collect(),
            ),
            Tv::Empty => Sv::Empty,
            Tv::Bool(v) => Sv::Bool(*v),
            Tv::Int(v) => Sv::Int(*v),
            Tv::Float(v) => Sv::Float(*v),
            Tv::Str(s) => Sv::Str(s.clone()),
            Tv::Case(t, i) => Sv::Case(*t, *i),
            Tv::Handler { source, action } => Sv::Handler {
                source: source.clone(),
                action: *action,
            },
            Tv::Function { module, name } => Sv::Function {
                module: module.clone(),
                name: name.clone(),
            },
        }
    }

    /// Detaches a replaced value: frees its top-level nodes, and releases every id under them.
    fn detach(&mut self, value: &Tv, pending: &mut Pending) {
        match value {
            Tv::Node(node) => {
                pending.frees.push(node.id);
                self.release(node);
            }
            Tv::List(items) => {
                for item in items {
                    self.detach(item, pending);
                }
            }
            _ => {}
        }
    }

    fn release(&mut self, node: &TNode) {
        self.live.remove(&node.id);
        self.freed_pending.push(node.id);
        let values: Vec<&Tv> = match &node.fields {
            Fields::Typed(f) => f.iter().map(|(_, v)| v).collect(),
            Fields::Open(f) => f.iter().map(|(_, v)| v).collect(),
        };
        for value in values {
            self.release_value(value);
        }
    }

    fn release_value(&mut self, value: &Tv) {
        match value {
            Tv::Node(node) => self.release(node),
            Tv::List(items) => {
                for item in items {
                    self.release_value(item);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------------- diff

    fn diff_node(&mut self, old: &mut TNode, new: &mut TNode, pending: &mut Pending) {
        new.id = old.id;
        let id = old.id;
        match (&mut old.fields, &mut new.fields) {
            (Fields::Typed(old_fields), Fields::Typed(new_fields)) => {
                let mut olds: BTreeMap<u32, Tv> = std::mem::take(old_fields).into_iter().collect();
                let mut keys: Vec<u32> = olds.keys().copied().collect();
                keys.extend(new_fields.iter().map(|(i, _)| *i));
                keys.sort_unstable();
                keys.dedup();
                // An element's content holds no items whether it is absent or empty, so the
                // diff reads an absent content field as empty and changes it by splices.
                let content = old.ty.and_then(|ty| {
                    let ty = self.schema.get(ty);
                    (ty.kind == type_kind::ELEMENT)
                        .then(|| ty.fields.iter().position(|f| f.content))
                        .flatten()
                        .map(|index| index as u32)
                });
                let mut virtual_empty = Tv::Empty;
                for key in keys {
                    let mut old_value = olds.remove(&key);
                    let mut new_value = new_fields
                        .iter_mut()
                        .find(|(i, _)| *i == key)
                        .map(|(_, v)| v);
                    if Some(key) == content {
                        if old_value.is_none() {
                            old_value = Some(Tv::Empty);
                        }
                        if new_value.is_none() {
                            new_value = Some(&mut virtual_empty);
                        }
                    }
                    match (old_value, new_value) {
                        (Some(old_value), None) => {
                            pending.changes.push(SOp::Set {
                                node: id,
                                field: key,
                                value: Sv::Absent,
                            });
                            self.detach(&old_value, pending);
                        }
                        (None, Some(new_value)) => {
                            let sv = self.create(new_value, pending);
                            pending.changes.push(SOp::Set {
                                node: id,
                                field: key,
                                value: sv,
                            });
                        }
                        (Some(mut old_value), Some(new_value)) => {
                            self.diff_field(id, key, &mut old_value, new_value, pending);
                        }
                        (None, None) => {}
                    }
                }
            }
            (Fields::Open(old_entries), Fields::Open(new_entries)) => {
                let mut olds: BTreeMap<String, Tv> =
                    std::mem::take(old_entries).into_iter().collect();
                let mut names: Vec<String> = olds.keys().cloned().collect();
                names.extend(new_entries.iter().map(|(n, _)| n.clone()));
                names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
                names.dedup();
                for name in names {
                    let old_value = olds.remove(&name);
                    let new_value = new_entries
                        .iter_mut()
                        .find(|(n, _)| *n == name)
                        .map(|(_, v)| v);
                    match (old_value, new_value) {
                        (Some(old_value), None) => {
                            pending.changes.push(SOp::SetNamed {
                                node: id,
                                name,
                                value: Sv::Absent,
                            });
                            self.detach(&old_value, pending);
                        }
                        (None, Some(new_value)) => {
                            let sv = self.create(new_value, pending);
                            pending.changes.push(SOp::SetNamed {
                                node: id,
                                name,
                                value: sv,
                            });
                        }
                        (Some(mut old_value), Some(new_value)) => {
                            if let (Tv::Node(o), Tv::Node(n)) = (&mut old_value, &mut *new_value) {
                                if o.ty == n.ty {
                                    self.diff_node(o, n, pending);
                                    continue;
                                }
                            }
                            if same(&old_value, new_value) {
                                *new_value = old_value;
                                continue;
                            }
                            let sv = self.create(new_value, pending);
                            pending.changes.push(SOp::SetNamed {
                                node: id,
                                name,
                                value: sv,
                            });
                            self.detach(&old_value, pending);
                        }
                        (None, None) => {}
                    }
                }
            }
            _ => unreachable!("nodes of one type have one kind of fields"),
        }
    }

    fn diff_field(
        &mut self,
        id: u32,
        field: u32,
        old: &mut Tv,
        new: &mut Tv,
        pending: &mut Pending,
    ) {
        if let (Tv::Node(o), Tv::Node(n)) = (&mut *old, &mut *new) {
            if o.ty == n.ty {
                self.diff_node(o, n, pending);
                return;
            }
        }
        if same(old, new) {
            *new = old.clone();
            return;
        }
        if let (Some(old_items), Some(_)) = (list_like(old), list_like(new)) {
            let mut old_items = old_items.to_vec();
            let Tv::List(new_items) = new else {
                // A list cleared to the empty value: one splice.
                pending.changes.push(SOp::Splice {
                    node: id,
                    field,
                    position: 0,
                    remove: old_items.len() as u32,
                    values: Vec::new(),
                });
                for item in &old_items {
                    self.detach(item, pending);
                }
                return;
            };
            let common = old_items.len().min(new_items.len());
            for (position, (old_item, new_item)) in old_items
                .iter_mut()
                .zip(new_items.iter_mut())
                .enumerate()
                .take(common)
            {
                if let (Tv::Node(o), Tv::Node(n)) = (&mut *old_item, &mut *new_item) {
                    if o.ty == n.ty {
                        self.diff_node(o, n, pending);
                        continue;
                    }
                }
                if same(old_item, new_item) {
                    *new_item = old_item.clone();
                    continue;
                }
                let sv = self.create(new_item, pending);
                pending.changes.push(SOp::ListSet {
                    node: id,
                    field,
                    position: position as u32,
                    value: sv,
                });
                self.detach(old_item, pending);
            }
            if new_items.len() > common {
                let values = new_items[common..]
                    .iter_mut()
                    .map(|v| self.create(v, pending))
                    .collect();
                pending.changes.push(SOp::Splice {
                    node: id,
                    field,
                    position: common as u32,
                    remove: 0,
                    values,
                });
            } else if old_items.len() > common {
                pending.changes.push(SOp::Splice {
                    node: id,
                    field,
                    position: common as u32,
                    remove: (old_items.len() - common) as u32,
                    values: Vec::new(),
                });
                for item in &old_items[common..] {
                    self.detach(item, pending);
                }
            }
            return;
        }
        let sv = self.create(new, pending);
        pending.changes.push(SOp::Set {
            node: id,
            field,
            value: sv,
        });
        self.detach(old, pending);
    }

    // ------------------------------------------------------------------------------- encoding

    fn finish(&mut self, pending: Pending) -> Result<Vec<u8>> {
        let mut ops = pending.creates;
        ops.extend(pending.root);
        ops.extend(pending.changes);
        let mut frees = pending.frees;
        frees.sort_unstable();
        ops.extend(frees.into_iter().map(SOp::Free));

        let mut encoder = Encoder {
            new_strings: Vec::new(),
            first_string: self.next_string,
            types: Vec::new(),
            in_progress: HashSet::new(),
        };
        // Types sent before and since extended are sent again first, in id order.
        for id in 0..self.types_by_id.len() {
            let key = self.types_by_id[id];
            if self.schema.get(key).fields.len() > self.sent_fields[id] {
                let entry = self.type_entry(key, id as u32, &mut encoder)?;
                self.sent_fields[id] = self.schema.get(key).fields.len();
                encoder.types.push(entry);
            }
        }
        let wire_ops: Vec<Op> = ops
            .iter()
            .map(|op| self.wire_op(op, &mut encoder))
            .collect::<Result<_>>()?;
        let header = Header {
            reset: self.reset_next,
            direction: Direction::Producer,
            epoch: self.epoch,
            sequence: self.sequence,
        };
        let batch = Batch {
            header,
            strings: if encoder.new_strings.is_empty() {
                StringSection::empty()
            } else {
                StringSection {
                    first_id: encoder.first_string,
                    strings: encoder.new_strings,
                }
            },
            types: encoder.types,
            templates: Vec::new(),
            ops: wire_ops,
            frees: Vec::new(),
        };
        self.reset_next = false;
        self.sequence += 1;
        for id in self.freed_pending.drain(..) {
            self.free_heap.push(Reverse(id));
        }
        self.held.clear();
        self.held_actions.clear();
        let mut handlers = Vec::new();
        if let Some(current) = &self.current {
            collect_handlers(current, &mut handlers);
        }
        for (source, action) in handlers {
            if let Some(token) = self.tokens.get(&source) {
                self.held.insert(*token, source);
                self.held_actions.insert(*token, action);
            }
        }
        // A handler that left the value drops its token. If it comes back it gets a new one, so a
        // late dispatch for the old token stays stale: tokens are never reused.
        let held = &self.held;
        self.tokens.retain(|_, token| held.contains_key(token));
        Ok(batch.encode())
    }

    fn meet_string(&mut self, s: &str, encoder: &mut Encoder) -> u32 {
        if let Some(id) = self.strings.get(s) {
            return *id;
        }
        let id = self.next_string;
        self.next_string += 1;
        self.strings.insert(s.to_string(), id);
        encoder.new_strings.push(s.to_string());
        id
    }

    fn meet_type(&mut self, key: TypeKey, encoder: &mut Encoder) -> Result<u32> {
        if let Some(id) = self.type_ids.get(&key) {
            return Ok(*id);
        }
        if !encoder.in_progress.insert(key) {
            // A type gets its id after the types its entry names, so such a cycle has no order.
            return err(format!(
                "type {} names itself through its union or an action type",
                self.schema.get(key).name
            ));
        }
        let ty = self.schema.get(key).clone();
        if let Some(union) = ty.union {
            self.meet_type(union, encoder)?;
        }
        for field in &ty.fields {
            if let Some(action) = field.action {
                self.meet_type(action, encoder)?;
            }
        }
        let id = self.assign_type_id(key);
        let entry = self.type_entry(key, id, encoder)?;
        encoder.types.push(entry);
        encoder.in_progress.remove(&key);
        Ok(id)
    }

    /// The wire id of a type an entry names, which must have been sent before it.
    fn sent_type(&self, key: TypeKey) -> Result<u32> {
        self.type_ids.get(&key).copied().ok_or_else(|| {
            StreamError::new(format!(
                "type {} is named before it was sent",
                self.schema.get(key).name
            ))
        })
    }

    fn assign_type_id(&mut self, key: TypeKey) -> u32 {
        let id = self.types_by_id.len() as u32;
        self.type_ids.insert(key, id);
        self.types_by_id.push(key);
        self.sent_fields.push(self.schema.get(key).fields.len());
        id
    }

    fn type_entry(&mut self, key: TypeKey, id: u32, encoder: &mut Encoder) -> Result<TypeEntry> {
        let ty = self.schema.get(key).clone();
        let module = ty.module.as_ref().map(|m| self.meet_string(m, encoder));
        let name = self.meet_string(&ty.name, encoder);
        let mut fields = Vec::with_capacity(ty.fields.len());
        for field in &ty.fields {
            let name = self.meet_string(&field.name, encoder);
            let action_type = field.action.map(|a| self.sent_type(a)).transpose()?;
            fields.push(FieldEntry {
                name,
                value_kind: field.value_kind,
                occurrence: field.occurrence,
                flags: if field.content { FIELD_FLAG_CONTENT } else { 0 },
                action_type,
            });
        }
        let cases = ty
            .cases
            .iter()
            .map(|c| self.meet_string(c, encoder))
            .collect();
        Ok(TypeEntry {
            id,
            kind: ty.kind,
            flags: if ty.update { TYPE_FLAG_UPDATE } else { 0 },
            module,
            name,
            ns: ty.ns,
            union: ty.union.map(|u| self.sent_type(u)).transpose()?,
            case: ty.case,
            fields,
            cases,
        })
    }

    fn wire_value(&mut self, value: &Sv, encoder: &mut Encoder) -> Result<Value> {
        Ok(match value {
            Sv::Absent => Value::Absent,
            Sv::Empty => Value::Empty,
            Sv::Bool(v) => Value::Bool(*v),
            Sv::Int(v) => Value::Int(*v),
            Sv::Float(v) => Value::Float(*v),
            Sv::Str(s) => Value::Str(self.meet_string(s, encoder)),
            Sv::Case(ty, index) => Value::Case {
                ty: self.meet_type(*ty, encoder)?,
                index: *index,
            },
            Sv::Node(id) => Value::Node(*id),
            Sv::List(items) => Value::List(self.wire_values(items, encoder)?),
            Sv::Record(ty, fields) => {
                let ty = self.meet_type(*ty, encoder)?;
                Value::Record {
                    ty,
                    fields: self.wire_fields(fields, encoder)?,
                }
            }
            Sv::Open(entries) => Value::Open(self.wire_named(entries, encoder)?),
            Sv::Handler { source, action } => {
                let token = match self.tokens.get(source) {
                    Some(token) => *token,
                    None => {
                        let token = self.next_token;
                        self.next_token += 1;
                        self.tokens.insert(source.clone(), token);
                        token
                    }
                };
                Value::Handler {
                    token,
                    side: 0,
                    action: self.meet_type(*action, encoder)?,
                }
            }
            Sv::Function { module, name } => Value::Function {
                module: self.meet_string(module, encoder),
                name: self.meet_string(name, encoder),
            },
        })
    }

    fn wire_values(&mut self, values: &[Sv], encoder: &mut Encoder) -> Result<Vec<Value>> {
        values.iter().map(|v| self.wire_value(v, encoder)).collect()
    }

    fn wire_fields(
        &mut self,
        fields: &[(u32, Sv)],
        encoder: &mut Encoder,
    ) -> Result<Vec<(u32, Value)>> {
        fields
            .iter()
            .map(|(i, v)| Ok((*i, self.wire_value(v, encoder)?)))
            .collect()
    }

    fn wire_named(
        &mut self,
        entries: &[(String, Sv)],
        encoder: &mut Encoder,
    ) -> Result<Vec<(u32, Value)>> {
        entries
            .iter()
            .map(|(n, v)| {
                let name = self.meet_string(n, encoder);
                Ok((name, self.wire_value(v, encoder)?))
            })
            .collect()
    }

    fn wire_op(&mut self, op: &SOp, encoder: &mut Encoder) -> Result<Op> {
        Ok(match op {
            SOp::Root(value) => Op::Root(self.wire_value(value, encoder)?),
            SOp::Create {
                node,
                ty,
                fields,
                named,
            } => {
                let ty = ty.map(|t| self.meet_type(t, encoder)).transpose()?;
                let fields = if ty.is_some() {
                    self.wire_fields(fields, encoder)?
                } else {
                    self.wire_named(named, encoder)?
                };
                Op::Create {
                    node: *node,
                    ty,
                    fields,
                }
            }
            SOp::Set { node, field, value } => Op::Set {
                node: *node,
                field: *field,
                value: self.wire_value(value, encoder)?,
            },
            SOp::SetNamed { node, name, value } => {
                let name = self.meet_string(name, encoder);
                Op::SetNamed {
                    node: *node,
                    name,
                    value: self.wire_value(value, encoder)?,
                }
            }
            SOp::Splice {
                node,
                field,
                position,
                remove,
                values,
            } => Op::ListSplice {
                node: *node,
                field: *field,
                position: *position,
                remove: *remove,
                values: self.wire_values(values, encoder)?,
            },
            SOp::ListSet {
                node,
                field,
                position,
                value,
            } => Op::ListSet {
                node: *node,
                field: *field,
                position: *position,
                value: self.wire_value(value, encoder)?,
            },
            SOp::Free(node) => Op::Free(*node),
        })
    }

    // ------------------------------------------------------------------------------- dispatch

    /// Takes a dispatch batch from the host. A dispatch from an earlier epoch, or naming a token
    /// the producer no longer holds, is ignored and reported as stale.
    ///
    /// <para>The batch is taken whole or not at all: every held dispatch's value is converted and
    /// checked against its handler's action type before the dispatch sequence advances, so an
    /// error consumes no sequence number and drops no event.</para>
    pub fn receive_dispatch(&mut self, bytes: &[u8]) -> Result<DispatchOutcome> {
        let batch = decode_dispatch(bytes)?;
        let mut outcome = DispatchOutcome::default();
        if batch.header.epoch < self.epoch {
            for dispatch in &batch.dispatches {
                outcome.stale.push(StaleDispatch {
                    token: dispatch.token,
                    reason: format!(
                        "epoch {} is older than the session's epoch {}",
                        batch.header.epoch, self.epoch
                    ),
                });
            }
            return Ok(outcome);
        }
        if batch.header.epoch > self.epoch {
            return err(format!(
                "a dispatch from epoch {}, after the session's epoch {}",
                batch.header.epoch, self.epoch
            ));
        }
        if batch.header.sequence != self.dispatch_sequence {
            return err(format!(
                "expected dispatch sequence {}, received {}",
                self.dispatch_sequence, batch.header.sequence
            ));
        }
        for (index, dispatch) in batch.dispatches.iter().enumerate() {
            let Some(handler) = self.held.get(&dispatch.token).cloned() else {
                outcome.stale.push(StaleDispatch {
                    token: dispatch.token,
                    reason: format!("token {} is not held", dispatch.token),
                });
                continue;
            };
            let action = self.held_actions[&dispatch.token];
            let sent_type = match &dispatch.value {
                Value::Record { ty, .. } => self.types_by_id.get(*ty as usize).copied(),
                _ => None,
            };
            if sent_type != Some(action) {
                return err(format!(
                    "dispatch {index}: token {} takes a {} record",
                    dispatch.token,
                    self.schema.get(action).name
                ));
            }
            let value = self
                .dispatch_value(&dispatch.value, &batch.strings.strings)
                .map_err(|e| StreamError::new(format!("dispatch {index}: {e}")))?;
            outcome.events.push(DispatchEvent {
                token: dispatch.token,
                handler,
                value,
            });
        }
        self.dispatch_sequence += 1;
        Ok(outcome)
    }

    fn dispatch_value(&self, value: &Value, strings: &[String]) -> Result<NxValue> {
        let string = |id: u32| strings[id as usize].clone();
        let ty = |id: u32| -> Result<TypeKey> {
            self.types_by_id
                .get(id as usize)
                .copied()
                .ok_or_else(|| StreamError::new(format!("type {id} was not sent")))
        };
        Ok(match value {
            Value::Empty | Value::Absent => NxValue::empty(),
            Value::Bool(v) => NxValue::Bool(*v),
            Value::Int(v) => NxValue::Int(*v),
            Value::Float(bits) => NxValue::Float(f64::from_bits(*bits)),
            Value::Str(id) => NxValue::String(string(*id)),
            Value::Case { ty: t, index } => {
                let union = self.schema.get(ty(*t)?);
                NxValue::String(
                    union
                        .cases
                        .get(*index as usize)
                        .cloned()
                        .ok_or_else(|| StreamError::new("a case index is out of range"))?,
                )
            }
            Value::List(items) => NxValue::Array(
                items
                    .iter()
                    .map(|v| self.dispatch_value(v, strings))
                    .collect::<Result<_>>()?,
            ),
            Value::Record { ty: t, fields } => {
                let record = self.schema.get(ty(*t)?);
                let mut properties = BTreeMap::new();
                for (field, value) in fields {
                    let def = record
                        .fields
                        .get(*field as usize)
                        .ok_or_else(|| StreamError::new("a field is out of range"))?;
                    properties.insert(def.name.clone(), self.dispatch_value(value, strings)?);
                }
                NxValue::Record {
                    type_name: Some(record.name.clone()),
                    properties,
                }
            }
            Value::Open(entries) => {
                // As in the mirror, a `$type` string entry is the value's type name.
                let mut type_name = None;
                let mut properties = BTreeMap::new();
                for (name, value) in entries {
                    let name = string(*name);
                    if let (TYPE_ENTRY, Value::Str(id)) = (name.as_str(), value) {
                        type_name = Some(string(*id));
                        continue;
                    }
                    properties.insert(name, self.dispatch_value(value, strings)?);
                }
                NxValue::Record {
                    type_name,
                    properties,
                }
            }
            Value::Node(_) | Value::Handler { .. } | Value::Function { .. } => {
                return err("a dispatch value holds a node, handler or function")
            }
        })
    }
}

struct Encoder {
    new_strings: Vec<String>,
    first_string: u32,
    types: Vec<TypeEntry>,
    in_progress: HashSet<TypeKey>,
}

fn collect_handlers(value: &Tv, out: &mut Vec<(String, TypeKey)>) {
    match value {
        Tv::Handler { source, action } => out.push((source.clone(), *action)),
        Tv::Node(node) => match &node.fields {
            Fields::Typed(f) => f.iter().for_each(|(_, v)| collect_handlers(v, out)),
            Fields::Open(f) => f.iter().for_each(|(_, v)| collect_handlers(v, out)),
        },
        Tv::List(items) => items.iter().for_each(|v| collect_handlers(v, out)),
        Tv::Record(_, fields) => fields.iter().for_each(|(_, v)| collect_handlers(v, out)),
        Tv::Open(entries) => entries.iter().for_each(|(_, v)| collect_handlers(v, out)),
        _ => {}
    }
}

/// The reference producer's two batches for a pair of values: the build of `old`, then the
/// positional diff to `new`.
pub fn diff_values(schema: &Schema, old: &NxValue, new: &NxValue) -> Result<Vec<Vec<u8>>> {
    let mut producer = ReferenceProducer::new(schema.clone());
    let build = producer.update(old)?;
    let diff = producer.update(new)?;
    Ok(vec![build, diff])
}
