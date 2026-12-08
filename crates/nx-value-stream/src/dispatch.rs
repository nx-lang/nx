//! Dispatch batches from the host's side: the action values a host sends back, and their encoder.

use serde_json::{json, Value as Json};

use crate::wire::{
    float_bits, Direction, Dispatch, DispatchBatch, Header, Result, StreamError, StringSection,
    Value,
};

/// An action value as a host builds it: strings inline, types by the session's wire ids. It can
/// hold no nodes, handlers or functions.
#[derive(Debug, Clone, PartialEq)]
pub enum HostValue {
    Empty,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Case {
        ty: u32,
        index: u32,
    },
    List(Vec<HostValue>),
    Record {
        ty: u32,
        fields: Vec<(u32, HostValue)>,
    },
    Open(Vec<(String, HostValue)>),
}

struct Strings {
    list: Vec<String>,
}

impl Strings {
    fn id(&mut self, s: &str) -> u32 {
        match self.list.iter().position(|x| x == s) {
            Some(index) => index as u32,
            None => {
                self.list.push(s.to_string());
                (self.list.len() - 1) as u32
            }
        }
    }
}

fn wire(value: &HostValue, strings: &mut Strings) -> Result<Value> {
    Ok(match value {
        HostValue::Empty => Value::Empty,
        HostValue::Bool(v) => Value::Bool(*v),
        HostValue::Int(v) => Value::Int(*v),
        HostValue::Float(v) => Value::Float(float_bits(*v)),
        HostValue::Str(s) => Value::Str(strings.id(s)),
        HostValue::Case { ty, index } => Value::Case {
            ty: *ty,
            index: *index,
        },
        HostValue::List(items) if items.is_empty() => Value::Empty,
        HostValue::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if matches!(item, HostValue::Empty | HostValue::List(_)) {
                    return Err(StreamError::new("a list item is never empty or a list"));
                }
                out.push(wire(item, strings)?);
            }
            Value::List(out)
        }
        HostValue::Record { ty, fields } => {
            let mut fields: Vec<&(u32, HostValue)> = fields.iter().collect();
            fields.sort_by_key(|(field, _)| *field);
            Value::Record {
                ty: *ty,
                fields: fields
                    .into_iter()
                    .map(|(f, v)| Ok((*f, wire(v, strings)?)))
                    .collect::<Result<_>>()?,
            }
        }
        HostValue::Open(entries) => {
            let mut entries: Vec<&(String, HostValue)> = entries.iter().collect();
            entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            Value::Open(
                entries
                    .into_iter()
                    .map(|(name, v)| {
                        let name = strings.id(name);
                        Ok((name, wire(v, strings)?))
                    })
                    .collect::<Result<_>>()?,
            )
        }
    })
}

/// Encodes a dispatch batch. String ids are local to the batch, from `0` in order of first use.
/// It refuses a value with a list item that is empty or a list, which no decoder accepts.
pub fn encode_dispatch(
    epoch: u32,
    sequence: u32,
    dispatches: &[(u32, HostValue)],
) -> Result<Vec<u8>> {
    let mut strings = Strings { list: Vec::new() };
    let dispatches = dispatches
        .iter()
        .map(|(token, value)| {
            Ok(Dispatch {
                token: *token,
                value: wire(value, &mut strings)?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(DispatchBatch {
        header: Header {
            reset: false,
            direction: Direction::Dispatch,
            epoch,
            sequence,
        },
        strings: if strings.list.is_empty() {
            StringSection::empty()
        } else {
            StringSection {
                first_id: 0,
                strings: strings.list,
            }
        },
        dispatches,
    }
    .encode())
}

/// A host value in the goldens' JSON form.
pub fn host_value_to_json(value: &HostValue) -> Json {
    match value {
        HostValue::Empty => json!({ "empty": true }),
        HostValue::Bool(v) => json!({ "bool": v }),
        HostValue::Int(v) => json!({ "int": v.to_string() }),
        HostValue::Float(v) => json!({ "float": format!("{:016x}", float_bits(*v)) }),
        HostValue::Str(s) => json!({ "string": s }),
        HostValue::Case { ty, index } => json!({ "case": [ty, index] }),
        HostValue::List(items) => {
            json!({ "list": items.iter().map(host_value_to_json).collect::<Vec<_>>() })
        }
        HostValue::Record { ty, fields } => json!({
            "record": ty,
            "fields": fields.iter().map(|(f, v)| json!([f, host_value_to_json(v)])).collect::<Vec<_>>(),
        }),
        HostValue::Open(entries) => json!({
            "open": entries.iter().map(|(n, v)| json!([n, host_value_to_json(v)])).collect::<Vec<_>>(),
        }),
    }
}

/// Reads a host value from the goldens' JSON form.
pub fn host_value_from_json(json: &Json) -> Option<HostValue> {
    let object = json.as_object()?;
    let key = if object.contains_key("record") {
        "record"
    } else {
        object.keys().next()?.as_str()
    };
    let payload = object.get(key)?;
    Some(match key {
        "empty" => HostValue::Empty,
        "bool" => HostValue::Bool(payload.as_bool()?),
        "int" => HostValue::Int(payload.as_str()?.parse().ok()?),
        "float" => HostValue::Float(f64::from_bits(
            u64::from_str_radix(payload.as_str()?, 16).ok()?,
        )),
        "string" => HostValue::Str(payload.as_str()?.to_string()),
        "case" => {
            let pair = payload.as_array()?;
            HostValue::Case {
                ty: pair.first()?.as_u64()? as u32,
                index: pair.get(1)?.as_u64()? as u32,
            }
        }
        "list" => HostValue::List(
            payload
                .as_array()?
                .iter()
                .map(host_value_from_json)
                .collect::<Option<_>>()?,
        ),
        "record" => HostValue::Record {
            ty: payload.as_u64()? as u32,
            fields: object
                .get("fields")?
                .as_array()?
                .iter()
                .map(|pair| {
                    let pair = pair.as_array()?;
                    Some((
                        pair.first()?.as_u64()? as u32,
                        host_value_from_json(pair.get(1)?)?,
                    ))
                })
                .collect::<Option<_>>()?,
        },
        "open" => HostValue::Open(
            payload
                .as_array()?
                .iter()
                .map(|pair| {
                    let pair = pair.as_array()?;
                    Some((
                        pair.first()?.as_str()?.to_string(),
                        host_value_from_json(pair.get(1)?)?,
                    ))
                })
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}
