//! `HostMirror`: a host that keeps the session's value and checks every batch semantically.
//!
//! <para>The mirror applies a batch to a copy of its state and keeps the copy only when every op
//! and the end-of-batch rule pass, so a refused batch leaves it unchanged. It reads its value
//! back as an [`NxValue`] and in the tagged JSON form the goldens record.</para>

use std::collections::{BTreeMap, HashMap, HashSet};

use nx_value::NxValue;
use serde_json::{json, Map, Value as Json};

use crate::wire::{
    decode_batch, hole_kind, occurrence, type_kind, Batch, Header, Op, Result, StreamError,
    TypeEntry, Value, FIELD_FLAG_CONTENT, NONE, TYPE_FLAG_UPDATE,
};

/// A node's key in the mirror: a wire id below `2^32`, or a key above it for a tnode a template
/// built without an id.
pub type NodeKey = u64;
const ANONYMOUS_BASE: NodeKey = 1 << 32;

/// A value as the mirror holds it: strings resolved, nodes by key.
#[derive(Debug, Clone, PartialEq)]
pub enum MValue {
    Empty,
    Bool(bool),
    Int(i64),
    Float(u64),
    Str(String),
    Case { ty: u32, index: u32 },
    Node(NodeKey),
    List(Vec<MValue>),
    Record { ty: u32, fields: Vec<(u32, MValue)> },
    Open(Vec<(String, MValue)>),
    Handler { token: u32, side: u32, action: u32 },
    Function { module: String, name: String },
}

/// A field of a type the mirror holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MField {
    pub name: String,
    pub value_kind: u32,
    pub occurrence: u32,
    pub flags: u32,
    pub action: Option<u32>,
}

/// A type the mirror holds, its strings resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MType {
    pub kind: u32,
    pub flags: u32,
    pub module: Option<String>,
    pub name: String,
    pub ns: u32,
    pub union: Option<u32>,
    pub case: Option<u32>,
    pub fields: Vec<MField>,
    pub cases: Vec<String>,
}

#[derive(Debug, Clone)]
struct MTnode {
    ty: u32,
    addressable: bool,
    parent: Option<u32>,
    field: Option<u32>,
    position: Option<u32>,
    statics: Vec<(u32, Option<u32>, MValue)>,
}

#[derive(Debug, Clone)]
struct MTemplate {
    tnodes: Vec<MTnode>,
    holes: Vec<(u32, u32, Option<u32>, u32)>,
    addressable: u32,
}

/// A node: its type (`None` for an open record), its fields and whether it is placed.
#[derive(Debug, Clone)]
pub struct MNode {
    pub ty: Option<u32>,
    pub fields: BTreeMap<u32, MValue>,
    pub named: BTreeMap<String, MValue>,
    pub placed: bool,
}

/// A realized item: a content slot a producer realized for an element node, beside its fields.
#[derive(Debug, Clone, PartialEq)]
pub struct MItem {
    /// The element node's wire id.
    pub node: u32,
    /// The element's field the item belongs to.
    pub field: u32,
    pub index: u32,
    pub content: MValue,
}

#[derive(Debug, Clone, Default)]
struct State {
    started: bool,
    epoch: u32,
    next_sequence: u32,
    strings: Vec<Option<String>>,
    types: Vec<MType>,
    templates: Vec<MTemplate>,
    nodes: HashMap<NodeKey, MNode>,
    root: Option<MValue>,
    /// The realized items by id, and how many each element node holds.
    items: BTreeMap<u32, MItem>,
    item_nodes: HashMap<NodeKey, u32>,
    next_anonymous: NodeKey,
    freed_now: HashSet<u32>,
}

/// A host that mirrors the session's value and validates semantics.
#[derive(Debug, Clone, Default)]
pub struct HostMirror {
    state: State,
}

fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(StreamError::new(message))
}

impl HostMirror {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes and applies one batch. A refused batch leaves the mirror unchanged.
    pub fn apply(&mut self, bytes: &[u8]) -> Result<()> {
        let batch = decode_batch(bytes)?;
        self.apply_batch(&batch)
    }

    /// Applies a decoded batch. A refused batch leaves the mirror unchanged.
    pub fn apply_batch(&mut self, batch: &Batch) -> Result<()> {
        let mut next = if batch.header.reset {
            State {
                next_anonymous: ANONYMOUS_BASE,
                ..State::default()
            }
        } else {
            self.state.clone()
        };
        check_header(&self.state, &batch.header)?;
        next.apply(batch)?;
        self.state = next;
        Ok(())
    }

    /// The epoch of the batches applied so far.
    pub fn epoch(&self) -> u32 {
        self.state.epoch
    }

    /// The sequence number the next batch must carry.
    pub fn next_sequence(&self) -> u32 {
        self.state.next_sequence
    }

    /// The types sent so far, by id.
    pub fn types(&self) -> &[MType] {
        &self.state.types
    }

    /// The string with this id, while it is not freed.
    pub fn string(&self, id: u32) -> Option<&str> {
        self.state
            .strings
            .get(id as usize)
            .and_then(|s| s.as_deref())
    }

    /// The number of live nodes, template-built ones without ids included.
    pub fn live_nodes(&self) -> usize {
        self.state.nodes.len()
    }

    /// A live node by wire id.
    pub fn node(&self, id: u32) -> Option<&MNode> {
        self.state.nodes.get(&NodeKey::from(id))
    }

    /// The root value.
    pub fn root(&self) -> Option<&MValue> {
        self.state.root.as_ref()
    }

    /// The realized items, in ascending id.
    pub fn realized_items(&self) -> impl Iterator<Item = (u32, &MItem)> {
        self.state.items.iter().map(|(id, item)| (*id, item))
    }

    /// A realized item by id.
    pub fn realized_item(&self, id: u32) -> Option<&MItem> {
        self.state.items.get(&id)
    }

    /// A realized item's content read back as [`read_value`](Self::read_value) reads the root.
    pub fn read_item_value(&self, id: u32) -> Option<NxValue> {
        self.state
            .items
            .get(&id)
            .map(|item| self.read(&item.content))
    }

    /// The realized items in tagged JSON, in ascending id: each item's id, its element's type
    /// name, its field's name, its index and its content. Handler tokens are numbered by first
    /// appearance after those of the root.
    pub fn read_items_tagged(&self) -> Json {
        let mut tokens = HashMap::new();
        if let Some(root) = &self.state.root {
            self.tagged(root, &mut tokens);
        }
        let items: Vec<Json> = self
            .state
            .items
            .iter()
            .map(|(id, item)| {
                let ty = self.state.nodes[&NodeKey::from(item.node)]
                    .ty
                    .map(|ty| &self.state.types[ty as usize]);
                json!({
                    "item": id,
                    "element": ty.map(|ty| ty.name.clone()),
                    "field": ty.map(|ty| ty.fields[item.field as usize].name.clone()),
                    "index": item.index,
                    "content": self.tagged(&item.content, &mut tokens),
                })
            })
            .collect();
        Json::Array(items)
    }

    /// The value read back: nodes resolved, `empty` as the empty sequence, and list fields by
    /// their occurrence and the element content rule. With no root, the empty value.
    pub fn read_value(&self) -> NxValue {
        match &self.state.root {
            None => NxValue::empty(),
            Some(value) => self.read(value),
        }
    }

    /// The value read back in tagged JSON: ints as decimal strings, floats as 16 hex digits of
    /// their bits, handler tokens by order of first appearance.
    pub fn read_tagged(&self) -> Json {
        let mut tokens = HashMap::new();
        match &self.state.root {
            None => json!({ "empty": true }),
            Some(value) => self.tagged(value, &mut tokens),
        }
    }

    /// The handlers the value holds, each once, in document order: pre-order, a node's fields
    /// ascending and list items in order, which is the order
    /// [`read_tagged`](Self::read_tagged) numbers them in; the root first, and then each
    /// realized item's content in ascending id. Each is its token and the id of its action type.
    pub fn handlers(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        if let Some(root) = &self.state.root {
            self.collect_handlers(root, &mut out);
        }
        for item in self.state.items.values() {
            self.collect_handlers(&item.content, &mut out);
        }
        out
    }

    /// The wire ids of the nodes whose type has a field named `field`, in document order: the
    /// root first, and then each realized item's content in ascending id. A session script
    /// names an element by its place in this list.
    pub fn nodes_with_field(&self, field: &str) -> Vec<u32> {
        let mut out = Vec::new();
        if let Some(root) = &self.state.root {
            self.collect_nodes_with(root, field, &mut out);
        }
        for item in self.state.items.values() {
            self.collect_nodes_with(&item.content, field, &mut out);
        }
        out
    }

    fn collect_nodes_with(&self, value: &MValue, field: &str, out: &mut Vec<u32>) {
        match value {
            MValue::Node(key) => {
                let node = &self.state.nodes[key];
                if let Some(ty) = node.ty {
                    let ty = &self.state.types[ty as usize];
                    if *key < ANONYMOUS_BASE && ty.fields.iter().any(|found| found.name == field) {
                        out.push(*key as u32);
                    }
                }
                node.fields
                    .values()
                    .chain(node.named.values())
                    .for_each(|value| self.collect_nodes_with(value, field, out));
            }
            MValue::List(items) => items
                .iter()
                .for_each(|item| self.collect_nodes_with(item, field, out)),
            _ => {}
        }
    }

    fn collect_handlers(&self, value: &MValue, out: &mut Vec<(u32, u32)>) {
        match value {
            MValue::Node(key) => {
                let node = &self.state.nodes[key];
                match node.ty {
                    Some(ty) => self.collect_record_handlers(
                        ty,
                        node.fields.iter().map(|(f, v)| (*f, v)),
                        out,
                    ),
                    None => node
                        .named
                        .values()
                        .for_each(|value| self.collect_handlers(value, out)),
                }
            }
            MValue::List(items) => items
                .iter()
                .for_each(|item| self.collect_handlers(item, out)),
            MValue::Record { ty, fields } => {
                self.collect_record_handlers(*ty, fields.iter().map(|(f, v)| (*f, v)), out)
            }
            MValue::Open(entries) => entries
                .iter()
                .for_each(|(_, value)| self.collect_handlers(value, out)),
            MValue::Handler { token, action, .. }
                if !out.iter().any(|(found, _)| found == token) =>
            {
                out.push((*token, *action));
            }
            _ => {}
        }
    }

    fn collect_record_handlers<'v>(
        &self,
        ty: u32,
        fields: impl Iterator<Item = (u32, &'v MValue)>,
        out: &mut Vec<(u32, u32)>,
    ) {
        let ty = &self.state.types[ty as usize];
        for (field, value) in fields {
            match read_shape(ty, &ty.fields[field as usize], value) {
                Shape::Omit | Shape::Null => {}
                Shape::Single(item) | Shape::Value(item) => self.collect_handlers(item, out),
                Shape::List(items) => items
                    .iter()
                    .for_each(|item| self.collect_handlers(item, out)),
            }
        }
    }

    fn read(&self, value: &MValue) -> NxValue {
        match value {
            MValue::Empty => NxValue::empty(),
            MValue::Bool(v) => NxValue::Bool(*v),
            MValue::Int(v) => NxValue::Int(*v),
            MValue::Float(bits) => NxValue::Float(f64::from_bits(*bits)),
            MValue::Str(s) => NxValue::String(s.clone()),
            MValue::Case { ty, index } => {
                NxValue::String(self.state.types[*ty as usize].cases[*index as usize].clone())
            }
            MValue::Node(key) => {
                let node = &self.state.nodes[key];
                match node.ty {
                    Some(ty) => self.read_record(ty, node.fields.iter().map(|(f, v)| (*f, v))),
                    None => self.read_open(node.named.iter().map(|(n, v)| (n.as_str(), v))),
                }
            }
            MValue::List(items) => NxValue::Array(items.iter().map(|v| self.read(v)).collect()),
            MValue::Record { ty, fields } => {
                self.read_record(*ty, fields.iter().map(|(f, v)| (*f, v)))
            }
            MValue::Open(entries) => self.read_open(entries.iter().map(|(n, v)| (n.as_str(), v))),
            MValue::Handler { token, action, .. } => {
                let mut properties = BTreeMap::new();
                properties.insert(
                    "action".to_string(),
                    NxValue::String(self.state.types[*action as usize].name.clone()),
                );
                properties.insert("token".to_string(), NxValue::String(token.to_string()));
                NxValue::Record {
                    type_name: Some("ActionHandler".to_string()),
                    properties,
                }
            }
            MValue::Function { module, name } => {
                let mut properties = BTreeMap::new();
                properties.insert("module".to_string(), NxValue::String(module.clone()));
                properties.insert("name".to_string(), NxValue::String(name.clone()));
                NxValue::Record {
                    type_name: Some("Function".to_string()),
                    properties,
                }
            }
        }
    }

    fn read_record<'v>(&self, ty: u32, fields: impl Iterator<Item = (u32, &'v MValue)>) -> NxValue {
        let ty = &self.state.types[ty as usize];
        let mut properties = BTreeMap::new();
        for (field, value) in fields {
            let def = &ty.fields[field as usize];
            match read_shape(ty, def, value) {
                Shape::Omit => {}
                Shape::Null => {
                    properties.insert(def.name.clone(), NxValue::Null);
                }
                Shape::Single(item) => {
                    properties.insert(def.name.clone(), self.read(item));
                }
                Shape::List(items) => {
                    properties.insert(
                        def.name.clone(),
                        NxValue::Array(items.iter().map(|v| self.read(v)).collect()),
                    );
                }
                Shape::Value(value) => {
                    properties.insert(def.name.clone(), self.read(value));
                }
            }
        }
        NxValue::Record {
            type_name: Some(ty.name.clone()),
            properties,
        }
    }

    fn read_open<'v>(&self, entries: impl Iterator<Item = (&'v str, &'v MValue)>) -> NxValue {
        let mut type_name = None;
        let mut properties = BTreeMap::new();
        for (name, value) in entries {
            if let (TYPE_ENTRY, MValue::Str(s)) = (name, value) {
                type_name = Some(s.clone());
                continue;
            }
            properties.insert(name.to_string(), self.read(value));
        }
        NxValue::Record {
            type_name,
            properties,
        }
    }

    fn tagged(&self, value: &MValue, tokens: &mut HashMap<u32, usize>) -> Json {
        match value {
            MValue::Empty => json!({ "empty": true }),
            MValue::Bool(v) => json!({ "bool": v }),
            MValue::Int(v) => json!({ "int": v.to_string() }),
            MValue::Float(bits) => json!({ "float": format!("{bits:016x}") }),
            MValue::Str(s) => json!({ "string": s }),
            MValue::Case { ty, index } => {
                let ty = &self.state.types[*ty as usize];
                json!({ "case": ty.cases[*index as usize], "union": ty.name })
            }
            MValue::Node(key) => {
                let node = &self.state.nodes[key];
                match node.ty {
                    Some(ty) => {
                        self.tagged_record(ty, node.fields.iter().map(|(f, v)| (*f, v)), tokens)
                    }
                    None => {
                        self.tagged_open(node.named.iter().map(|(n, v)| (n.as_str(), v)), tokens)
                    }
                }
            }
            MValue::List(items) => {
                json!({ "list": items.iter().map(|v| self.tagged(v, tokens)).collect::<Vec<_>>() })
            }
            MValue::Record { ty, fields } => {
                self.tagged_record(*ty, fields.iter().map(|(f, v)| (*f, v)), tokens)
            }
            MValue::Open(entries) => {
                self.tagged_open(entries.iter().map(|(n, v)| (n.as_str(), v)), tokens)
            }
            MValue::Handler {
                token,
                side,
                action,
            } => {
                let next = tokens.len();
                let order = *tokens.entry(*token).or_insert(next);
                json!({
                    "handler": order,
                    "side": side,
                    "action": self.state.types[*action as usize].name,
                })
            }
            MValue::Function { module, name } => {
                json!({ "function": { "module": module, "name": name } })
            }
        }
    }

    fn tagged_record<'v>(
        &self,
        ty: u32,
        fields: impl Iterator<Item = (u32, &'v MValue)>,
        tokens: &mut HashMap<u32, usize>,
    ) -> Json {
        let ty = &self.state.types[ty as usize];
        let mut out = Map::new();
        for (field, value) in fields {
            let def = &ty.fields[field as usize];
            let tagged = match read_shape(ty, def, value) {
                Shape::Omit => continue,
                Shape::Null => json!({ "null": true }),
                Shape::Single(item) | Shape::Value(item) => self.tagged(item, tokens),
                Shape::List(items) => {
                    json!({ "list": items.iter().map(|v| self.tagged(v, tokens)).collect::<Vec<_>>() })
                }
            };
            out.insert(def.name.clone(), tagged);
        }
        if ty.kind == type_kind::ELEMENT {
            json!({ "element": ty.name, "ns": ty.ns, "fields": Json::Object(out) })
        } else {
            json!({ "record": ty.name, "fields": Json::Object(out) })
        }
    }

    fn tagged_open<'v>(
        &self,
        entries: impl Iterator<Item = (&'v str, &'v MValue)>,
        tokens: &mut HashMap<u32, usize>,
    ) -> Json {
        let mut out = Map::new();
        for (name, value) in entries {
            out.insert(name.to_string(), self.tagged(value, tokens));
        }
        json!({ "open": Json::Object(out) })
    }
}

/// The open-record entry that carries a host value's type name.
pub const TYPE_ENTRY: &str = "$type";

enum Shape<'v> {
    Omit,
    Null,
    Single(&'v MValue),
    List(&'v [MValue]),
    Value(&'v MValue),
}

/// How a field's value reads back: `empty` as the empty sequence (present and empty on an update
/// record, absent on a content field, an element's or a component's), and a list by the field's
/// occurrence, or by the element content rule.
fn read_shape<'v>(ty: &MType, field: &MField, value: &'v MValue) -> Shape<'v> {
    let content = field.flags & FIELD_FLAG_CONTENT != 0;
    let element_content = ty.kind == type_kind::ELEMENT && content;
    match value {
        MValue::Empty if ty.flags & TYPE_FLAG_UPDATE != 0 => Shape::Null,
        MValue::Empty if content => Shape::Omit,
        MValue::List(items) => {
            let single = element_content
                || field.occurrence == occurrence::ONE
                || field.occurrence == occurrence::OPTIONAL;
            if single && items.len() == 1 {
                Shape::Single(&items[0])
            } else {
                Shape::List(items)
            }
        }
        _ => Shape::Value(value),
    }
}

fn check_header(state: &State, header: &Header) -> Result<()> {
    if header.reset {
        if state.started && header.epoch != state.epoch.wrapping_add(1) {
            return err(format!(
                "a reset must raise the epoch by one: expected {}, received {}",
                state.epoch.wrapping_add(1),
                header.epoch
            ));
        }
        return Ok(());
    }
    if header.epoch != state.epoch {
        return err(format!(
            "expected epoch {}, received {}",
            state.epoch, header.epoch
        ));
    }
    if header.sequence != state.next_sequence {
        return err(format!(
            "expected sequence {}, received {}",
            state.next_sequence, header.sequence
        ));
    }
    Ok(())
}

impl State {
    fn apply(&mut self, batch: &Batch) -> Result<()> {
        if self.next_anonymous == 0 {
            self.next_anonymous = ANONYMOUS_BASE;
        }
        self.started = true;
        self.epoch = batch.header.epoch;
        self.next_sequence = batch.header.sequence.wrapping_add(1);
        self.freed_now.clear();
        if !batch.strings.strings.is_empty() {
            if batch.strings.first_id as usize != self.strings.len() {
                return err(format!(
                    "new strings start at id {}, expected {}",
                    batch.strings.first_id,
                    self.strings.len()
                ));
            }
            self.strings
                .extend(batch.strings.strings.iter().cloned().map(Some));
        }
        for entry in &batch.types {
            self.define_type(entry)?;
        }
        for entry in &batch.templates {
            self.define_template(entry)?;
        }
        for (index, op) in batch.ops.iter().enumerate() {
            self.apply_op(op)
                .map_err(|e| StreamError::new(format!("op {index}: {e}")))?;
        }
        for (first, count) in &batch.frees {
            for id in *first..first + count {
                match self.strings.get_mut(id as usize) {
                    Some(slot @ Some(_)) => *slot = None,
                    _ => return err(format!("string {id} is freed but not live")),
                }
            }
        }
        self.check_end()
    }

    fn string(&self, id: u32) -> Result<String> {
        match self.strings.get(id as usize) {
            Some(Some(s)) => Ok(s.clone()),
            Some(None) => err(format!("string {id} was freed")),
            None => err(format!("string {id} is not defined")),
        }
    }

    fn ty(&self, id: u32) -> Result<&MType> {
        self.types
            .get(id as usize)
            .ok_or_else(|| StreamError::new(format!("type {id} is not defined")))
    }

    fn define_type(&mut self, entry: &TypeEntry) -> Result<()> {
        let mut fields = Vec::with_capacity(entry.fields.len());
        for field in &entry.fields {
            if let Some(action) = field.action_type {
                self.ty(action)?;
            }
            fields.push(MField {
                name: self.string(field.name)?,
                value_kind: field.value_kind,
                occurrence: field.occurrence,
                flags: field.flags,
                action: field.action_type,
            });
        }
        let mut cases = Vec::with_capacity(entry.cases.len());
        for case in &entry.cases {
            cases.push(self.string(*case)?);
        }
        if let (Some(union), Some(case)) = (entry.union, entry.case) {
            let union_ty = self.ty(union)?;
            if union_ty.kind != type_kind::UNION || case as usize >= union_ty.cases.len() {
                return err(format!(
                    "type {} names case {case} of type {union}, which is not such a case",
                    entry.id
                ));
            }
        }
        let ty = MType {
            kind: entry.kind,
            flags: entry.flags,
            module: entry.module.map(|m| self.string(m)).transpose()?,
            name: self.string(entry.name)?,
            ns: entry.ns,
            union: entry.union,
            case: entry.case,
            fields,
            cases,
        };
        let id = entry.id as usize;
        if id == self.types.len() {
            self.types.push(ty);
            return Ok(());
        }
        let Some(old) = self.types.get(id) else {
            return err(format!(
                "type id {id} skips ahead; the next new type is {}",
                self.types.len()
            ));
        };
        let same_head = old.kind == ty.kind
            && old.flags == ty.flags
            && old.module == ty.module
            && old.name == ty.name
            && old.ns == ty.ns
            && old.union == ty.union
            && old.case == ty.case
            && old.cases == ty.cases;
        if !same_head
            || ty.fields.len() < old.fields.len()
            || ty.fields[..old.fields.len()] != old.fields[..]
        {
            return err(format!(
                "type {id} is sent again with a change other than appended fields"
            ));
        }
        self.types[id] = ty;
        Ok(())
    }

    fn define_template(&mut self, entry: &crate::wire::TemplateEntry) -> Result<()> {
        if entry.id as usize != self.templates.len() {
            return err(format!(
                "template id {} is not the next id, {}",
                entry.id,
                self.templates.len()
            ));
        }
        let mut tnodes = Vec::with_capacity(entry.tnodes.len());
        for (index, tnode) in entry.tnodes.iter().enumerate() {
            let ty = self.ty(tnode.ty)?;
            if ty.kind == type_kind::UNION {
                return err(format!("template {}: tnode {index} is a union", entry.id));
            }
            if let (Some(parent), Some(field)) = (tnode.parent, tnode.field) {
                let parent_ty = self.ty(entry.tnodes[parent as usize].ty)?;
                if field as usize >= parent_ty.fields.len() {
                    return err(format!(
                        "template {}: tnode {index}'s field {field} is out of range",
                        entry.id
                    ));
                }
            }
            let field_count = ty.fields.len();
            let mut statics = Vec::with_capacity(tnode.statics.len());
            for entry_static in &tnode.statics {
                if entry_static.field as usize >= field_count {
                    return err(format!(
                        "template {}: a static's field {} is out of range",
                        entry.id, entry_static.field
                    ));
                }
                let value = self.resolve(&entry_static.value, false)?;
                statics.push((entry_static.field, entry_static.position, value));
            }
            tnodes.push(MTnode {
                ty: tnode.ty,
                addressable: tnode.addressable,
                parent: tnode.parent,
                field: tnode.field,
                position: tnode.position,
                statics,
            });
        }
        for hole in &entry.holes {
            let ty = self.ty(tnodes[hole.tnode as usize].ty)?;
            if hole.field as usize >= ty.fields.len() {
                return err(format!(
                    "template {}: a hole's field {} is out of range",
                    entry.id, hole.field
                ));
            }
        }
        let addressable = tnodes.iter().filter(|t| t.addressable).count() as u32;
        self.templates.push(MTemplate {
            tnodes,
            holes: entry
                .holes
                .iter()
                .map(|h| (h.tnode, h.field, h.position, h.kind))
                .collect(),
            addressable,
        });
        Ok(())
    }

    /// Resolves a value's ids. Nodes must be live; placing them is separate.
    fn resolve(&self, value: &Value, allow_nodes: bool) -> Result<MValue> {
        Ok(match value {
            Value::Absent => return err("absent where a value is required"),
            Value::Empty => MValue::Empty,
            Value::Bool(v) => MValue::Bool(*v),
            Value::Int(v) => MValue::Int(*v),
            Value::Float(bits) => MValue::Float(*bits),
            Value::Str(id) => MValue::Str(self.string(*id)?),
            Value::Case { ty, index } => {
                let union = self.ty(*ty)?;
                if union.kind != type_kind::UNION || *index as usize >= union.cases.len() {
                    return err(format!("case {index} of type {ty} is not a union case"));
                }
                MValue::Case {
                    ty: *ty,
                    index: *index,
                }
            }
            Value::Node(id) => {
                if !allow_nodes {
                    return err(format!("node {id} inside an inline record"));
                }
                if !self.nodes.contains_key(&NodeKey::from(*id)) {
                    return err(format!("node {id} is not live"));
                }
                MValue::Node(NodeKey::from(*id))
            }
            Value::List(items) => MValue::List(
                items
                    .iter()
                    .map(|v| self.resolve(v, allow_nodes))
                    .collect::<Result<_>>()?,
            ),
            Value::Record { ty, fields } => {
                let record = self.ty(*ty)?;
                if !matches!(record.kind, type_kind::RECORD | type_kind::UNION_CASE) {
                    return err(format!(
                        "an inline record of type {ty}, which is not a record"
                    ));
                }
                let mut out = Vec::with_capacity(fields.len());
                for (field, value) in fields {
                    if *field as usize >= record.fields.len() {
                        return err(format!("field {field} of type {ty} is out of range"));
                    }
                    out.push((*field, self.resolve(value, false)?));
                }
                MValue::Record {
                    ty: *ty,
                    fields: out,
                }
            }
            Value::Open(entries) => {
                let mut out: Vec<(String, MValue)> = Vec::with_capacity(entries.len());
                for (name, value) in entries {
                    let name = self.string(*name)?;
                    if out.last().is_some_and(|(last, _)| *last >= name) {
                        return err("an open record's names are not ascending");
                    }
                    out.push((name, self.resolve(value, false)?));
                }
                MValue::Open(out)
            }
            Value::Handler {
                token,
                side,
                action,
            } => {
                self.ty(*action)?;
                MValue::Handler {
                    token: *token,
                    side: *side,
                    action: *action,
                }
            }
            Value::Function { module, name } => MValue::Function {
                module: self.string(*module)?,
                name: self.string(*name)?,
            },
        })
    }

    fn place(&mut self, value: &MValue) -> Result<()> {
        match value {
            MValue::Node(key) => {
                let node = self
                    .nodes
                    .get_mut(key)
                    .ok_or_else(|| StreamError::new(format!("node {key} is not live")))?;
                if node.placed {
                    return err(format!("node {key} is already placed"));
                }
                node.placed = true;
            }
            MValue::List(items) => {
                for item in items {
                    self.place(item)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Detaches the nodes a value places. A template node without an id can never be detached:
    /// nothing could free it or place it again.
    fn detach(&mut self, value: &MValue) -> Result<()> {
        match value {
            MValue::Node(key) => {
                if *key >= ANONYMOUS_BASE {
                    return err(format!(
                        "the op detaches node {key}, a template node without an id"
                    ));
                }
                if let Some(node) = self.nodes.get_mut(key) {
                    node.placed = false;
                }
            }
            MValue::List(items) => {
                for item in items {
                    self.detach(item)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn new_id(&self, id: u32) -> Result<NodeKey> {
        if id == NONE {
            return err("a node id is none");
        }
        let key = NodeKey::from(id);
        if self.nodes.contains_key(&key) {
            return err(format!("node {id} is already live"));
        }
        if self.freed_now.contains(&id) {
            return err(format!("node {id} was freed in this batch"));
        }
        Ok(key)
    }

    fn typed_node(&self, id: u32, field: u32) -> Result<NodeKey> {
        let key = NodeKey::from(id);
        let node = self
            .nodes
            .get(&key)
            .ok_or_else(|| StreamError::new(format!("node {id} is not live")))?;
        let Some(ty) = node.ty else {
            return err(format!("node {id} is an open record; use SET_NAMED"));
        };
        if field as usize >= self.types[ty as usize].fields.len() {
            return err(format!("field {field} of node {id} is out of range"));
        }
        Ok(key)
    }

    fn list_items(&self, key: NodeKey, field: u32) -> Result<Option<Vec<MValue>>> {
        match self.nodes[&key].fields.get(&field) {
            None => Ok(None),
            Some(MValue::Empty) => Ok(Some(Vec::new())),
            Some(MValue::List(items)) => Ok(Some(items.clone())),
            Some(_) => err(format!("field {field} of node {key} does not hold a list")),
        }
    }

    fn store_list(&mut self, key: NodeKey, field: u32, items: Vec<MValue>, was_present: bool) {
        let fields = &mut self.nodes.get_mut(&key).expect("a live node").fields;
        if items.is_empty() {
            if was_present {
                fields.insert(field, MValue::Empty);
            }
        } else {
            fields.insert(field, MValue::List(items));
        }
    }

    fn apply_op(&mut self, op: &Op) -> Result<()> {
        match op {
            Op::Root(value) => {
                let value = self.resolve(value, true)?;
                if let Some(old) = self.root.take() {
                    self.detach(&old)?;
                }
                self.place(&value)?;
                self.root = Some(value);
            }
            Op::Create { node, ty, fields } => {
                let key = self.new_id(*node)?;
                let mut created = MNode {
                    ty: *ty,
                    fields: BTreeMap::new(),
                    named: BTreeMap::new(),
                    placed: false,
                };
                match ty {
                    Some(ty) => {
                        let def = self.ty(*ty)?;
                        if def.kind == type_kind::UNION {
                            return err(format!("CREATE of node {node} with union type {ty}"));
                        }
                        let count = def.fields.len();
                        for (field, value) in fields {
                            if *field as usize >= count {
                                return err(format!(
                                    "CREATE {node}: field {field} is out of range"
                                ));
                            }
                            let value = self.resolve(value, true)?;
                            self.place(&value)?;
                            created.fields.insert(*field, value);
                        }
                    }
                    None => {
                        for (name, value) in fields {
                            let name = self.string(*name)?;
                            if created
                                .named
                                .keys()
                                .next_back()
                                .is_some_and(|last| *last >= name)
                            {
                                return err(format!("CREATE {node}: names are not ascending"));
                            }
                            let value = self.resolve(value, true)?;
                            self.place(&value)?;
                            created.named.insert(name, value);
                        }
                    }
                }
                self.nodes.insert(key, created);
            }
            Op::Instance {
                base,
                template,
                values,
            } => self.instance(*base, *template, values)?,
            Op::Set { node, field, value } => {
                let key = self.typed_node(*node, *field)?;
                let value = match value {
                    Value::Absent => None,
                    other => Some(self.resolve(other, true)?),
                };
                if let Some(old) = self.nodes.get_mut(&key).unwrap().fields.remove(field) {
                    self.detach(&old)?;
                }
                if let Some(value) = value {
                    self.place(&value)?;
                    self.nodes
                        .get_mut(&key)
                        .unwrap()
                        .fields
                        .insert(*field, value);
                }
            }
            Op::SetNamed { node, name, value } => {
                let key = NodeKey::from(*node);
                match self.nodes.get(&key) {
                    None => return err(format!("node {node} is not live")),
                    Some(n) if n.ty.is_some() => {
                        return err(format!(
                            "SET_NAMED on node {node}, which is not an open record"
                        ))
                    }
                    Some(_) => {}
                }
                let name = self.string(*name)?;
                let value = match value {
                    Value::Absent => None,
                    other => Some(self.resolve(other, true)?),
                };
                if let Some(old) = self.nodes.get_mut(&key).unwrap().named.remove(&name) {
                    self.detach(&old)?;
                }
                if let Some(value) = value {
                    self.place(&value)?;
                    self.nodes.get_mut(&key).unwrap().named.insert(name, value);
                }
            }
            Op::ListSplice {
                node,
                field,
                position,
                remove,
                values,
            } => {
                let key = self.typed_node(*node, *field)?;
                let existing = self.list_items(key, *field)?;
                let was_present = existing.is_some();
                let mut items = existing.unwrap_or_default();
                let (position, remove) = (*position as usize, *remove as usize);
                if position > items.len() || position + remove > items.len() {
                    return err(format!(
                        "LIST_SPLICE at {position} removing {remove} of {} items",
                        items.len()
                    ));
                }
                let inserted = values
                    .iter()
                    .map(|v| self.resolve(v, true))
                    .collect::<Result<Vec<_>>>()?;
                let removed: Vec<MValue> = items
                    .splice(position..position + remove, inserted.clone())
                    .collect();
                for value in &removed {
                    self.detach(value)?;
                }
                for value in &inserted {
                    self.place(value)?;
                }
                self.store_list(key, *field, items, was_present);
            }
            Op::ListSet {
                node,
                field,
                position,
                value,
            } => {
                let key = self.typed_node(*node, *field)?;
                let mut items = self.list_items(key, *field)?.unwrap_or_default();
                let position = *position as usize;
                if position >= items.len() {
                    return err(format!("LIST_SET at {position} of {} items", items.len()));
                }
                let value = self.resolve(value, true)?;
                let old = std::mem::replace(&mut items[position], value.clone());
                self.detach(&old)?;
                self.place(&value)?;
                self.store_list(key, *field, items, true);
            }
            Op::ListMove {
                node,
                field,
                from,
                to,
            } => {
                let key = self.typed_node(*node, *field)?;
                let mut items = self.list_items(key, *field)?.unwrap_or_default();
                let (from, to) = (*from as usize, *to as usize);
                if from >= items.len() || to >= items.len() {
                    return err(format!("LIST_MOVE {from} to {to} of {} items", items.len()));
                }
                let item = items.remove(from);
                items.insert(to, item);
                self.store_list(key, *field, items, true);
            }
            Op::Free(node) => {
                let key = NodeKey::from(*node);
                match self.nodes.get(&key) {
                    None => return err(format!("FREE of node {node}, which is not live")),
                    Some(n) if n.placed => {
                        return err(format!("FREE of node {node}, which is placed"))
                    }
                    Some(_) => {}
                }
                self.release(key)?;
            }
            Op::ItemRealize {
                node,
                field,
                item,
                index,
                value,
            } => {
                let key = NodeKey::from(*node);
                let ty = match self.nodes.get(&key) {
                    None => return err(format!("ITEM_REALIZE on node {node}, which is not live")),
                    Some(found) => found.ty.map(|ty| &self.types[ty as usize]),
                };
                let Some(ty) = ty.filter(|ty| {
                    matches!(ty.kind, type_kind::ELEMENT | type_kind::EXTERNAL_COMPONENT)
                }) else {
                    return err(format!(
                        "ITEM_REALIZE on node {node}, which is not of an element type"
                    ));
                };
                if *field as usize >= ty.fields.len() {
                    return err(format!(
                        "ITEM_REALIZE: field {field} of node {node} is out of range"
                    ));
                }
                let value = self.resolve(value, true)?;
                match self.items.get(item) {
                    Some(held) if held.node != *node || held.field != *field => {
                        return err(format!(
                            "ITEM_REALIZE of item {item}, which is realized under node {} field {}",
                            held.node, held.field
                        ));
                    }
                    Some(held) => {
                        let old = held.content.clone();
                        self.detach(&old)?;
                    }
                    None => *self.item_nodes.entry(key).or_default() += 1,
                }
                self.place(&value)?;
                self.items.insert(
                    *item,
                    MItem {
                        node: *node,
                        field: *field,
                        index: *index,
                        content: value,
                    },
                );
            }
            Op::ItemIndex { item, index } => match self.items.get_mut(item) {
                Some(held) => held.index = *index,
                None => return err(format!("ITEM_INDEX of item {item}, which is not realized")),
            },
            Op::ItemRelease(item) => {
                let Some(held) = self.items.remove(item) else {
                    return err(format!(
                        "ITEM_RELEASE of item {item}, which is not realized"
                    ));
                };
                self.detach(&held.content)?;
                let key = NodeKey::from(held.node);
                if let Some(count) = self.item_nodes.get_mut(&key) {
                    *count -= 1;
                    if *count == 0 {
                        self.item_nodes.remove(&key);
                    }
                }
            }
        }
        Ok(())
    }

    /// Releases a node and every node in its fields. A node that holds realized items cannot be
    /// released: the items are released first.
    fn release(&mut self, key: NodeKey) -> Result<()> {
        let Some(node) = self.nodes.remove(&key) else {
            return Ok(());
        };
        if self.item_nodes.contains_key(&key) {
            return err(format!(
                "FREE releases node {key}, which has realized items"
            ));
        }
        if key < ANONYMOUS_BASE {
            self.freed_now.insert(key as u32);
        }
        let mut children = Vec::new();
        for value in node.fields.values().chain(node.named.values()) {
            collect_nodes(value, &mut children);
        }
        for child in children {
            self.release(child)?;
        }
        Ok(())
    }

    fn instance(&mut self, base: u32, template: u32, values: &[Value]) -> Result<()> {
        let tpl = self
            .templates
            .get(template as usize)
            .ok_or_else(|| StreamError::new(format!("template {template} is not defined")))?
            .clone();
        if values.len() != tpl.holes.len() {
            return err(format!(
                "INSTANCE of template {template} has {} values for {} holes",
                values.len(),
                tpl.holes.len()
            ));
        }
        if (base as u64) + (tpl.addressable as u64) > NONE as u64 {
            return err("INSTANCE's ids run past the id space");
        }
        for offset in 0..tpl.addressable {
            self.new_id(base + offset)?;
        }
        let mut keys = Vec::with_capacity(tpl.tnodes.len());
        let mut next_id = base;
        for tnode in &tpl.tnodes {
            if tnode.addressable {
                keys.push(NodeKey::from(next_id));
                next_id += 1;
            } else {
                keys.push(self.next_anonymous);
                self.next_anonymous += 1;
            }
        }
        // Entries per (tnode, field): (position, items), where a single-valued entry has none.
        let mut entries: BTreeMap<(usize, u32), Vec<Entry>> = BTreeMap::new();
        for (index, tnode) in tpl.tnodes.iter().enumerate() {
            for (field, position, value) in &tnode.statics {
                entries
                    .entry((index, *field))
                    .or_default()
                    .push((*position, vec![value.clone()]));
            }
            if let (Some(parent), Some(field)) = (tnode.parent, tnode.field) {
                entries
                    .entry((parent as usize, field))
                    .or_default()
                    .push((tnode.position, vec![MValue::Node(keys[index])]));
            }
        }
        let mut hole_values = Vec::with_capacity(values.len());
        for ((tnode, field, position, kind), value) in tpl.holes.iter().zip(values) {
            let resolved = match value {
                Value::Absent if *kind == hole_kind::VALUE => None,
                Value::Absent => return err("an items hole's value is absent"),
                other => Some(self.resolve(other, true)?),
            };
            if let Some(resolved) = resolved {
                hole_values.push(resolved.clone());
                let items = if *kind == hole_kind::ITEMS {
                    match resolved {
                        MValue::Empty => Vec::new(),
                        MValue::List(items) => items,
                        single => vec![single],
                    }
                } else {
                    vec![resolved]
                };
                entries
                    .entry((*tnode as usize, *field))
                    .or_default()
                    .push((*position, items));
            }
        }
        for value in &hole_values {
            self.place(value)?;
        }
        for (index, tnode) in tpl.tnodes.iter().enumerate() {
            self.nodes.insert(
                keys[index],
                MNode {
                    ty: Some(tnode.ty),
                    fields: BTreeMap::new(),
                    named: BTreeMap::new(),
                    placed: index != 0,
                },
            );
        }
        for ((tnode, field), mut list) in entries {
            let value = if list.iter().any(|(p, _)| p.is_none()) {
                if list.len() != 1 {
                    return err(format!(
                        "template {template}: field {field} of tnode {tnode} has several sources"
                    ));
                }
                list.pop().unwrap().1.pop().unwrap()
            } else {
                list.sort_by_key(|(p, _)| *p);
                if list.windows(2).any(|w| w[0].0 == w[1].0) {
                    return err(format!(
                        "template {template}: two entries share a position in field {field}"
                    ));
                }
                let items: Vec<MValue> = list.into_iter().flat_map(|(_, items)| items).collect();
                if items.is_empty() {
                    MValue::Empty
                } else {
                    MValue::List(items)
                }
            };
            self.nodes
                .get_mut(&keys[tnode])
                .unwrap()
                .fields
                .insert(field, value);
        }
        Ok(())
    }

    /// Every live node is placed, the root or a realized item's content, and reachable from one
    /// of those once.
    fn check_end(&self) -> Result<()> {
        let mut unplaced: Vec<NodeKey> = self
            .nodes
            .iter()
            .filter(|(_, n)| !n.placed)
            .map(|(k, _)| *k)
            .collect();
        if !unplaced.is_empty() {
            unplaced.sort_unstable();
            return err(format!(
                "the batch ends with node {} live but not placed",
                unplaced[0]
            ));
        }
        let mut seen = HashSet::new();
        let mut stack = Vec::new();
        if let Some(root) = &self.root {
            collect_nodes(root, &mut stack);
        }
        for item in self.items.values() {
            collect_nodes(&item.content, &mut stack);
        }
        while let Some(key) = stack.pop() {
            if !seen.insert(key) {
                return err(format!("node {key} is reached twice"));
            }
            let node = &self.nodes[&key];
            for value in node.fields.values().chain(node.named.values()) {
                collect_nodes(value, &mut stack);
            }
        }
        if seen.len() != self.nodes.len() {
            return err(
                "some live nodes are placed in a cycle neither the root nor a realized item reaches",
            );
        }
        Ok(())
    }
}

/// One source of a template field: a position (`None` for a single-valued field) and its items.
type Entry = (Option<u32>, Vec<MValue>);

fn collect_nodes(value: &MValue, out: &mut Vec<NodeKey>) {
    match value {
        MValue::Node(key) => out.push(*key),
        MValue::List(items) => {
            for item in items {
                collect_nodes(item, out);
            }
        }
        _ => {}
    }
}
