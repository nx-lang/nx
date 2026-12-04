//! The session's side of the wire: values and ops with types and strings still symbolic, and
//! the encoder that gives them ids in order of first use.
//!
//! <para>The build path writes symbolic ops as it creates nodes, since an element type gains
//! fields while values are typed and a type entry must list every field the batch uses. Encoding
//! then walks the ops once, in order, and numbers strings, types, templates and handler tokens as
//! it meets them, so the bytes are a function of the ops alone. The reference producer of
//! `nx-value-stream` is not called: it stays a test oracle.</para>

use super::engine::{Key, Stream};
use nx_value::NxValue;
use nx_value_stream::mirror::TYPE_ENTRY;
use nx_value_stream::schema::Declared;
use nx_value_stream::wire::{
    float_bits, type_kind, Batch, Direction, FieldEntry, Header, Hole, Op, StaticEntry,
    StringSection, TemplateEntry, Tnode, TypeEntry, Value as Wire, FIELD_FLAG_CONTENT,
    TYPE_FLAG_UPDATE,
};
use nx_value_stream::{Schema, TypeKey};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// A value of an op, before its strings, types and tokens have ids.
#[derive(Debug, Clone)]
pub(crate) enum Sv {
    Absent,
    Empty,
    Bool(bool),
    Int(i64),
    Float(u64),
    Str(Arc<str>),
    Case(TypeKey, u32),
    Node(u32),
    /// At least one item.
    List(Vec<Sv>),
    /// Fields by index, ascending.
    Record(TypeKey, Vec<(u32, Sv)>),
    /// Entries by name, in ascending UTF-8 order.
    Open(Vec<(Arc<str>, Sv)>),
    Handler {
        action: TypeKey,
    },
    Function {
        module: Arc<str>,
        name: Arc<str>,
    },
}

impl Sv {
    /// Whether the value holds a node at any depth.
    pub(crate) fn holds_node(&self) -> bool {
        match self {
            Sv::Node(_) => true,
            Sv::List(items) => items.iter().any(Sv::holds_node),
            Sv::Record(_, fields) => fields.iter().any(|(_, value)| value.holds_node()),
            Sv::Open(entries) => entries.iter().any(|(_, value)| value.holds_node()),
            _ => false,
        }
    }
}

/// An op, before encoding.
#[derive(Debug)]
pub(crate) enum SOp {
    Root(Sv),
    /// A data node: a typed one by field index, or an open record by name.
    Create {
        node: u32,
        ty: Option<TypeKey>,
        fields: Vec<(u32, Sv)>,
        named: Vec<(Arc<str>, Sv)>,
    },
    Instance {
        base: u32,
        key: Key,
        stream: Rc<Stream>,
        values: Vec<Sv>,
    },
}

/// What a session has sent: the ids of its strings, types and templates, and its counters.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    strings: HashMap<Arc<str>, u32>,
    types: HashMap<TypeKey, u32>,
    templates: HashMap<Key, u32>,
    next_token: u32,
    /// The lowest node id never given out.
    pub(crate) next_node: u32,
    /// The sequence number of the next batch.
    pub(crate) sequence: u32,
}

/// One batch being encoded.
struct Encoder<'a> {
    schema: &'a Schema,
    sent: &'a mut Sent,
    first_string: u32,
    strings: Vec<String>,
    types: Vec<TypeEntry>,
    templates: Vec<TemplateEntry>,
    in_progress: HashSet<TypeKey>,
}

/// A value the schema cannot describe. The build path types every value against the schema
/// before it writes an op, so this is an engine fault and not a program's.
pub(crate) type Unencodable = String;

impl Encoder<'_> {
    fn string(&mut self, text: &str) -> u32 {
        if let Some(id) = self.sent.strings.get(text) {
            return *id;
        }
        let id = self
            .first_string
            .saturating_add(u32::try_from(self.strings.len()).unwrap_or(u32::MAX));
        self.sent.strings.insert(Arc::from(text), id);
        self.strings.push(text.to_string());
        id
    }

    fn ty(&mut self, key: TypeKey) -> Result<u32, Unencodable> {
        if let Some(id) = self.sent.types.get(&key) {
            return Ok(*id);
        }
        if !self.in_progress.insert(key) {
            return Err(format!(
                "type {} names itself through its union or an action type",
                self.schema.get(key).name
            ));
        }
        // A type gets its id after the types its entry names.
        let ty = self.schema.get(key).clone();
        let union = ty.union.map(|union| self.ty(union)).transpose()?;
        let mut actions = Vec::with_capacity(ty.fields.len());
        for field in &ty.fields {
            actions.push(field.action.map(|action| self.ty(action)).transpose()?);
        }
        let id = u32::try_from(self.sent.types.len()).unwrap_or(u32::MAX);
        self.sent.types.insert(key, id);
        let module = ty.module.as_deref().map(|module| self.string(module));
        let name = self.string(&ty.name);
        let fields = ty
            .fields
            .iter()
            .zip(actions)
            .map(|(field, action_type)| FieldEntry {
                name: self.string(&field.name),
                value_kind: field.value_kind,
                occurrence: field.occurrence,
                flags: if field.content { FIELD_FLAG_CONTENT } else { 0 },
                action_type,
            })
            .collect();
        let cases = ty.cases.iter().map(|case| self.string(case)).collect();
        self.types.push(TypeEntry {
            id,
            kind: ty.kind,
            flags: if ty.update { TYPE_FLAG_UPDATE } else { 0 },
            module,
            name,
            ns: ty.ns,
            union,
            case: ty.case,
            fields,
            cases,
        });
        self.in_progress.remove(&key);
        Ok(id)
    }

    fn value(&mut self, value: &Sv) -> Result<Wire, Unencodable> {
        Ok(match value {
            Sv::Absent => Wire::Absent,
            Sv::Empty => Wire::Empty,
            Sv::Bool(value) => Wire::Bool(*value),
            Sv::Int(value) => Wire::Int(*value),
            Sv::Float(bits) => Wire::Float(*bits),
            Sv::Str(text) => Wire::Str(self.string(text)),
            Sv::Case(ty, index) => Wire::Case {
                ty: self.ty(*ty)?,
                index: *index,
            },
            Sv::Node(id) => Wire::Node(*id),
            Sv::List(items) => Wire::List(self.values(items)?),
            Sv::Record(ty, fields) => Wire::Record {
                ty: self.ty(*ty)?,
                fields: self.fields(fields)?,
            },
            Sv::Open(entries) => Wire::Open(self.named(entries)?),
            Sv::Handler { action } => {
                let token = self.sent.next_token;
                self.sent.next_token = token.saturating_add(1);
                Wire::Handler {
                    token,
                    side: 0,
                    action: self.ty(*action)?,
                }
            }
            Sv::Function { module, name } => Wire::Function {
                module: self.string(module),
                name: self.string(name),
            },
        })
    }

    fn values(&mut self, values: &[Sv]) -> Result<Vec<Wire>, Unencodable> {
        values.iter().map(|value| self.value(value)).collect()
    }

    fn fields(&mut self, fields: &[(u32, Sv)]) -> Result<Vec<(u32, Wire)>, Unencodable> {
        fields
            .iter()
            .map(|(index, value)| Ok((*index, self.value(value)?)))
            .collect()
    }

    fn named(&mut self, entries: &[(Arc<str>, Sv)]) -> Result<Vec<(u32, Wire)>, Unencodable> {
        entries
            .iter()
            .map(|(name, value)| Ok((self.string(name), self.value(value)?)))
            .collect()
    }

    /// A static entry's value, which the derivation holds as the field's value at its type.
    fn static_value(&mut self, value: &NxValue, hint: Declared) -> Result<Wire, Unencodable> {
        let typed = type_static(self.schema, value, hint)?;
        self.value(&typed)
    }

    /// The id of a stream template, defining it the first time it is instantiated.
    fn template(&mut self, key: Key, stream: &Stream) -> Result<u32, Unencodable> {
        if let Some(id) = self.sent.templates.get(&key) {
            return Ok(*id);
        }
        let Stream::Template(info) = stream else {
            return Err("an instance of a derivation that is no stream template".to_string());
        };
        let mut tnodes = Vec::with_capacity(info.template.tnodes.len());
        for tnode in &info.template.tnodes {
            let ty = self.ty(tnode.ty)?;
            let mut statics = Vec::with_capacity(tnode.statics.len());
            for (field, position, value) in &tnode.statics {
                let hint = self
                    .schema
                    .get(tnode.ty)
                    .fields
                    .get(*field as usize)
                    .map_or(Declared::Any, |field| field.declared);
                statics.push(StaticEntry {
                    field: *field,
                    position: *position,
                    value: self.static_value(value, hint)?,
                });
            }
            tnodes.push(Tnode {
                ty,
                addressable: tnode.addressable,
                parent: tnode.parent,
                field: tnode.field,
                position: tnode.position,
                statics,
            });
        }
        let holes = info
            .template
            .holes
            .iter()
            .map(|hole| Hole {
                tnode: hole.tnode,
                field: hole.field,
                position: hole.position,
                kind: hole.kind,
            })
            .collect();
        // The id is taken after the types and strings the entry names, in order of first
        // instantiation.
        let id = u32::try_from(self.sent.templates.len()).unwrap_or(u32::MAX);
        self.sent.templates.insert(key, id);
        self.templates.push(TemplateEntry { id, tnodes, holes });
        Ok(id)
    }

    fn op(&mut self, op: &SOp) -> Result<Op, Unencodable> {
        Ok(match op {
            SOp::Root(value) => Op::Root(self.value(value)?),
            SOp::Create {
                node,
                ty: Some(ty),
                fields,
                ..
            } => Op::Create {
                node: *node,
                ty: Some(self.ty(*ty)?),
                fields: self.fields(fields)?,
            },
            SOp::Create {
                node,
                ty: None,
                named,
                ..
            } => Op::Create {
                node: *node,
                ty: None,
                fields: self.named(named)?,
            },
            SOp::Instance {
                base,
                key,
                stream,
                values,
            } => Op::Instance {
                base: *base,
                template: self.template(*key, stream)?,
                values: self.values(values)?,
            },
        })
    }
}

/// The type a record named `name` has in the schema: the hinted one when it has that name, or
/// the first declared record, case or component of that name.
pub(crate) fn resolve_type(schema: &Schema, name: &str, hint: Declared) -> Option<TypeKey> {
    if let Declared::Nominal(key) = hint {
        let ty = schema.get(key);
        if ty.name == name && ty.kind != type_kind::UNION {
            return Some(key);
        }
    }
    schema
        .by_name(name)
        .iter()
        .copied()
        .find(|key| schema.get(*key).kind != type_kind::UNION)
}

/// The union a constant case named `case` belongs to, and the case's index: the hinted union
/// when it has the case, or the first union named `union` that has it.
pub(crate) fn resolve_case(
    schema: &Schema,
    union: Option<&str>,
    case: &str,
    hint: Declared,
) -> Option<(TypeKey, u32)> {
    let constant = |key: TypeKey| {
        let ty = schema.get(key);
        if ty.kind != type_kind::UNION {
            return None;
        }
        let index = ty.cases.iter().position(|candidate| candidate == case)?;
        ty.constant_cases
            .get(index)
            .copied()
            .unwrap_or(false)
            .then_some((key, u32::try_from(index).unwrap_or(u32::MAX)))
    };
    if let Declared::Nominal(key) = hint {
        if let Some(found) = constant(key) {
            return Some(found);
        }
    }
    union.and_then(|union| schema.by_name(union).iter().copied().find_map(constant))
}

/// A static entry as a symbolic value. A static is a literal, a constant case or an inline
/// record with no hole, so it holds no node.
fn type_static(schema: &Schema, value: &NxValue, hint: Declared) -> Result<Sv, Unencodable> {
    Ok(match value {
        NxValue::Null => Sv::Empty,
        NxValue::Bool(value) => Sv::Bool(*value),
        NxValue::Int32(value) => Sv::Int(i64::from(*value)),
        NxValue::Int(value) => Sv::Int(*value),
        NxValue::Float32(value) => Sv::Float(float_bits(f64::from(*value))),
        NxValue::Float(value) => Sv::Float(float_bits(*value)),
        NxValue::String(text) => match resolve_case(schema, None, text, hint) {
            Some((key, index)) => Sv::Case(key, index),
            None => Sv::Str(Arc::from(text.as_str())),
        },
        NxValue::Array(items) if items.is_empty() => Sv::Empty,
        NxValue::Array(items) => Sv::List(
            items
                .iter()
                .map(|item| type_static(schema, item, hint))
                .collect::<Result<_, _>>()?,
        ),
        NxValue::Record {
            type_name,
            properties,
        } => {
            let key = type_name
                .as_deref()
                .and_then(|name| resolve_type(schema, name, hint));
            match key {
                Some(key) => {
                    let ty = schema.get(key);
                    let mut fields = Vec::with_capacity(properties.len());
                    for (name, value) in properties {
                        let Some(index) = ty.field_index(name) else {
                            return Err(format!("{} has no field {name}", ty.name));
                        };
                        let hint = ty
                            .fields
                            .get(index as usize)
                            .map_or(Declared::Any, |field| field.declared);
                        fields.push((index, type_static(schema, value, hint)?));
                    }
                    fields.sort_by_key(|(index, _)| *index);
                    Sv::Record(key, fields)
                }
                None => {
                    let mut entries: Vec<(Arc<str>, Sv)> =
                        Vec::with_capacity(properties.len().saturating_add(1));
                    if let Some(name) = type_name {
                        entries.push((Arc::from(TYPE_ENTRY), Sv::Str(Arc::from(name.as_str()))));
                    }
                    for (name, value) in properties {
                        entries.push((
                            Arc::from(name.as_str()),
                            type_static(schema, value, Declared::Any)?,
                        ));
                    }
                    entries.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
                    Sv::Open(entries)
                }
            }
        }
    })
}

/// Encodes one producer batch from `ops`, numbering what it defines in order of first use.
pub(crate) fn encode(
    schema: &Schema,
    sent: &mut Sent,
    ops: &[SOp],
    reset: bool,
    epoch: u32,
) -> Result<Vec<u8>, Unencodable> {
    let first_string = u32::try_from(sent.strings.len()).unwrap_or(u32::MAX);
    let sequence = sent.sequence;
    let mut encoder = Encoder {
        schema,
        sent,
        first_string,
        strings: Vec::new(),
        types: Vec::new(),
        templates: Vec::new(),
        in_progress: HashSet::new(),
    };
    let ops = ops
        .iter()
        .map(|op| encoder.op(op))
        .collect::<Result<Vec<_>, _>>()?;
    let batch = Batch {
        header: Header {
            reset,
            direction: Direction::Producer,
            epoch,
            sequence,
        },
        strings: if encoder.strings.is_empty() {
            StringSection::empty()
        } else {
            StringSection {
                first_id: first_string,
                strings: encoder.strings,
            }
        },
        types: encoder.types,
        templates: encoder.templates,
        ops,
        frees: Vec::new(),
    };
    sent.sequence = sequence.saturating_add(1);
    Ok(batch.encode())
}
