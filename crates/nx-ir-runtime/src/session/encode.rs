//! The session's side of the wire: values and ops with types and strings still symbolic, and
//! the encoder that gives them ids in order of first use.
//!
//! <para>The build path writes symbolic ops as it creates nodes, since an element type gains
//! fields while values are typed and a type entry must list every field the batch uses. Encoding
//! then walks the ops once, in order, and numbers strings, types, templates and handler tokens as
//! it meets them, so the bytes are a function of the ops alone. The reference producer of
//! `nx-value-stream` is not called: it stays a test oracle.</para>

use super::engine::{Key, Stream};
use super::live::{SentString, Tables};
use nx_value::NxValue;
use nx_value_stream::mirror::TYPE_ENTRY;
use nx_value_stream::schema::Declared;
use nx_value_stream::schema::TypeIds;
use nx_value_stream::wire::{
    float_bits, Batch, Direction, Header, Hole, Op, StaticEntry, StringSection, TemplateEntry,
    Tnode, TypeEntry, Value as Wire,
};
use nx_value_stream::{Schema, TypeKey};
use std::collections::{HashMap, HashSet};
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
    /// A handler, by the handle the session holds it under.
    Handler {
        action: TypeKey,
        handle: u32,
    },
    Function {
        module: Arc<str>,
        name: Arc<str>,
    },
}

/// An op, before encoding.
#[derive(Debug, Clone)]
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
        stream: Arc<Stream>,
        values: Vec<Sv>,
    },
    Set {
        node: u32,
        field: u32,
        value: Sv,
    },
    ListSplice {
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
    ListMove {
        node: u32,
        field: u32,
        from: u32,
        to: u32,
    },
    Free(u32),
    ItemRealize {
        node: u32,
        field: u32,
        item: u32,
        index: u32,
        value: Sv,
    },
    ItemIndex {
        item: u32,
        index: u32,
    },
    ItemRelease(u32),
}

/// One batch being encoded.
struct Encoder<'a> {
    schema: &'a Schema,
    sent: &'a mut Tables,
    first_string: u32,
    strings: Vec<String>,
    types: Vec<TypeEntry>,
    templates: Vec<TemplateEntry>,
    in_progress: HashSet<TypeKey>,
    /// Whether the strings being met are a type's or a template's, which hold them for the
    /// session, and not a value's.
    pinning: bool,
}

/// The id of a string, sent first if it was not. A type's or a template's use holds the string
/// for the session; a value's is counted when the value is placed, and not here.
fn string_id(
    sent: &mut Tables,
    first_string: u32,
    strings: &mut Vec<String>,
    text: &str,
    pinning: bool,
) -> u32 {
    let next = first_string.saturating_add(u32::try_from(strings.len()).unwrap_or(u32::MAX));
    if let Some(entry) = sent.strings.get_mut(text) {
        entry.pinned |= pinning;
        if let Some(id) = entry.id {
            return id;
        }
        entry.id = Some(next);
    } else {
        sent.strings.insert(
            Arc::from(text),
            SentString {
                id: Some(next),
                count: 0,
                pinned: pinning,
            },
        );
    }
    sent.next_string = next.saturating_add(1);
    strings.push(text.to_string());
    next
}

pub(crate) fn each_string(value: &Sv, visit: &mut dyn FnMut(&Arc<str>)) {
    match value {
        Sv::Str(text) => visit(text),
        Sv::Function { module, name } => {
            visit(module);
            visit(name);
        }
        Sv::List(items) => items.iter().for_each(|item| each_string(item, visit)),
        Sv::Record(_, fields) => fields
            .iter()
            .for_each(|(_, value)| each_string(value, visit)),
        Sv::Open(entries) => {
            for (name, value) in entries {
                visit(name);
                each_string(value, visit);
            }
        }
        _ => {}
    }
}

/// Counts every string occurrence in a value a live node now holds.
pub(crate) fn hold_strings(sent: &mut Tables, value: &Sv) {
    each_string(value, &mut |text| match sent.strings.get_mut(text) {
        Some(entry) => entry.count = entry.count.saturating_add(1),
        None => {
            sent.strings.insert(
                Arc::clone(text),
                SentString {
                    id: None,
                    count: 1,
                    pinned: false,
                },
            );
        }
    });
}

/// Takes back the count of every string occurrence in a value a live node no longer holds.
pub(crate) fn release_strings(sent: &mut Tables, value: &Sv) {
    each_string(value, &mut |text| {
        if let Some(entry) = sent.strings.get_mut(text) {
            entry.count = entry.count.saturating_sub(1);
        }
    });
}

/// A value the schema cannot describe. The build path types every value against the schema
/// before it writes an op, so this is an engine fault and not a program's.
pub(crate) type Unencodable = String;

/// The session's id tables, as the schema's shared type order reads and gives them.
struct Ids<'a> {
    sent: &'a mut Tables,
    first_string: u32,
    strings: &'a mut Vec<String>,
}

impl TypeIds for Ids<'_> {
    fn sent(&self, key: TypeKey) -> Option<u32> {
        self.sent.types.get(&key).copied()
    }

    fn assign(&mut self, key: TypeKey, _fields: usize) -> u32 {
        let id = u32::try_from(self.sent.types.len()).unwrap_or(u32::MAX);
        self.sent.types.insert(key, id);
        id
    }

    fn string(&mut self, text: &str) -> u32 {
        string_id(self.sent, self.first_string, self.strings, text, true)
    }
}

impl Encoder<'_> {
    fn string(&mut self, text: &str) -> u32 {
        string_id(
            self.sent,
            self.first_string,
            &mut self.strings,
            text,
            self.pinning,
        )
    }

    /// The wire id of a type, sent first if it was not, in the order the reference producer
    /// sends types in: the schema's.
    fn ty(&mut self, key: TypeKey) -> Result<u32, Unencodable> {
        if let Some(id) = self.sent.types.get(&key) {
            return Ok(*id);
        }
        let mut ids = Ids {
            sent: self.sent,
            first_string: self.first_string,
            strings: &mut self.strings,
        };
        self.schema
            .send_type(key, &mut ids, &mut self.in_progress, &mut self.types)
            .map_err(|error| error.0)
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
            Sv::Handler { action, handle } => {
                let token = self.sent.next_token;
                self.sent.next_token = token.saturating_add(1);
                if let Some(held) = self.sent.held.get_mut(handle) {
                    if let Some(old) = held.token.replace(token) {
                        self.sent.tokens.remove(&old);
                    }
                }
                self.sent.tokens.insert(token, *handle);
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
        let outer = std::mem::replace(&mut self.pinning, true);
        let value = self.value(&typed);
        self.pinning = outer;
        value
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
            SOp::Set { node, field, value } => Op::Set {
                node: *node,
                field: *field,
                value: self.value(value)?,
            },
            SOp::ListSplice {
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
                values: self.values(values)?,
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
                value: self.value(value)?,
            },
            SOp::ListMove {
                node,
                field,
                from,
                to,
            } => Op::ListMove {
                node: *node,
                field: *field,
                from: *from,
                to: *to,
            },
            SOp::Free(node) => Op::Free(*node),
            SOp::ItemRealize {
                node,
                field,
                item,
                index,
                value,
            } => Op::ItemRealize {
                node: *node,
                field: *field,
                item: *item,
                index: *index,
                value: self.value(value)?,
            },
            SOp::ItemIndex { item, index } => Op::ItemIndex {
                item: *item,
                index: *index,
            },
            SOp::ItemRelease(item) => Op::ItemRelease(*item),
        })
    }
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
        NxValue::String(text) => match schema.resolve_case(text, hint) {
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
                .and_then(|name| schema.resolve_type(name, hint));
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

/// Encodes one producer batch from `ops`, numbering what it defines in order of first use, and
/// lists as freed every string no live value holds once the ops are applied. `None` when the
/// batch would say nothing: no op, type, template, string or free.
pub(crate) fn encode(
    schema: &Schema,
    sent: &mut Tables,
    ops: &[SOp],
    reset: bool,
    epoch: u32,
    sequence: u32,
) -> Result<Option<Vec<u8>>, Unencodable> {
    let first_string = sent.next_string;
    let mut encoder = Encoder {
        schema,
        sent,
        first_string,
        strings: Vec::new(),
        types: Vec::new(),
        templates: Vec::new(),
        in_progress: HashSet::new(),
        pinning: false,
    };
    let ops = ops
        .iter()
        .map(|op| encoder.op(op))
        .collect::<Result<Vec<_>, _>>()?;
    let Encoder {
        strings,
        types,
        templates,
        ..
    } = encoder;
    // Two passes over the whole string table: one to list the freed ids, one to drop them.
    super::probe::strings_visited(sent.strings.len().saturating_mul(2));
    let mut freed: Vec<u32> = sent
        .strings
        .values()
        .filter(|entry| entry.count == 0 && !entry.pinned)
        .filter_map(|entry| entry.id)
        .collect();
    // A string no value holds any more is forgotten, sent or not.
    sent.strings
        .retain(|_, entry| entry.count != 0 || entry.pinned);
    freed.sort_unstable();
    let mut frees: Vec<(u32, u32)> = Vec::new();
    for id in freed {
        match frees.last_mut() {
            Some((first, count)) if first.saturating_add(*count) == id => {
                *count = count.saturating_add(1);
            }
            _ => frees.push((id, 1)),
        }
    }
    if !reset
        && ops.is_empty()
        && strings.is_empty()
        && types.is_empty()
        && templates.is_empty()
        && frees.is_empty()
    {
        return Ok(None);
    }
    let batch = Batch {
        header: Header {
            reset,
            direction: Direction::Producer,
            epoch,
            sequence,
        },
        strings: if strings.is_empty() {
            StringSection::empty()
        } else {
            StringSection {
                first_id: first_string,
                strings,
            }
        },
        types,
        templates,
        ops,
        frees,
    };
    Ok(Some(batch.encode()))
}

/// A dispatch value as the runtime reads a host's value: strings from the batch's own table,
/// types by the ids the session sent them with.
pub(crate) fn dispatch_value(
    schema: &Schema,
    types: &HashMap<u32, TypeKey>,
    value: &Wire,
    strings: &[String],
) -> Result<nx_value::NxValue, Unencodable> {
    use nx_value::NxValue;
    let string = |id: u32| {
        strings
            .get(id as usize)
            .cloned()
            .ok_or_else(|| format!("string {id} is not in the batch"))
    };
    let ty = |id: u32| {
        types
            .get(&id)
            .copied()
            .ok_or_else(|| format!("type {id} was not sent"))
    };
    Ok(match value {
        Wire::Empty | Wire::Absent => NxValue::empty(),
        Wire::Bool(value) => NxValue::Bool(*value),
        Wire::Int(value) => NxValue::Int(*value),
        Wire::Float(bits) => NxValue::Float(f64::from_bits(*bits)),
        Wire::Str(id) => NxValue::String(string(*id)?),
        Wire::Case { ty: union, index } => NxValue::String(
            schema
                .get(ty(*union)?)
                .cases
                .get(*index as usize)
                .cloned()
                .ok_or_else(|| "a case index is out of range".to_string())?,
        ),
        Wire::List(items) => NxValue::Array(
            items
                .iter()
                .map(|item| dispatch_value(schema, types, item, strings))
                .collect::<Result<_, _>>()?,
        ),
        Wire::Record { ty: record, fields } => {
            let record = schema.get(ty(*record)?);
            let mut properties = std::collections::BTreeMap::new();
            for (field, value) in fields {
                let found = record
                    .fields
                    .get(*field as usize)
                    .ok_or_else(|| "a field is out of range".to_string())?;
                properties.insert(
                    found.name.clone(),
                    dispatch_value(schema, types, value, strings)?,
                );
            }
            NxValue::Record {
                type_name: Some(record.name.clone()),
                properties,
            }
        }
        Wire::Open(entries) => {
            let mut type_name = None;
            let mut properties = std::collections::BTreeMap::new();
            for (name, value) in entries {
                let name = string(*name)?;
                if let ("$type", Wire::Str(id)) = (name.as_str(), value) {
                    type_name = Some(string(*id)?);
                    continue;
                }
                properties.insert(name, dispatch_value(schema, types, value, strings)?);
            }
            NxValue::Record {
                type_name,
                properties,
            }
        }
        Wire::Node(_) | Wire::Handler { .. } | Wire::Function { .. } => {
            return Err("a dispatch value holds a node, handler or function".to_string())
        }
    })
}
