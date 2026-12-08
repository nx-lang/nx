//! The wire model: batches of little-endian u32 cells, their encoder and their structural decoder.
//!
//! <para>Every id here is already assigned. The decoder checks structure only: the header, the
//! section layout, op codes, value tags, operand shapes and that no id or count is `none`. What a
//! batch means against a session (liveness, ownership, the end-of-batch rule) is the mirror's
//! job.</para>
//!
//! <para>An op starts with an op word and a value with a tag cell. Both are packed cells: the low
//! four bits are the code (the op code or the value tag) and the high 28 bits an operand. Where
//! the operand is a u32 (a field, an id or a count), an operand of `ESCAPE` means it is the next
//! cell instead, and an encoder uses the escape exactly when the operand does not fit. A small int
//! is a signed 28-bit operand.</para>

use std::fmt;

/// `NXCS` as a little-endian cell.
pub const MAGIC: u32 = 0x5343_584E;
/// The format version this crate reads and writes.
pub const VERSION: u32 = 2;
/// The reserved cell for an absent optional operand. Never an id or a count.
pub const NONE: u32 = u32::MAX;
/// Bit 0 of the header's flags cell: the batch starts the session over.
pub const FLAG_RESET: u32 = 1;
/// The number of header cells.
pub const HEADER_CELLS: usize = 7;
/// Canonical NaN bits.
pub const CANONICAL_NAN: u64 = 0x7FF8_0000_0000_0000;
/// The number of low bits of a packed cell that hold its code: an op code or a value tag.
pub const CODE_BITS: u32 = 4;
/// The mask of a packed cell's code.
pub const CODE_MASK: u32 = (1 << CODE_BITS) - 1;
/// A packed cell's operand that says the operand is the next cell. The next cell is then at least
/// `ESCAPE`, so every operand has one encoding.
pub const ESCAPE: u32 = u32::MAX >> CODE_BITS;
/// The least int a small int holds.
pub const SMALL_INT_MIN: i64 = -(1 << 27);
/// The greatest int a small int holds.
pub const SMALL_INT_MAX: i64 = (1 << 27) - 1;

/// The direction cell of a batch header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// From producer to host.
    Producer = 0,
    /// A dispatch from host to producer.
    Dispatch = 1,
}

/// Type kinds: the kind cell of a type entry.
pub mod type_kind {
    pub const RECORD: u32 = 0;
    pub const UNION: u32 = 1;
    pub const UNION_CASE: u32 = 2;
    pub const EXTERNAL_COMPONENT: u32 = 3;
    pub const AUTHORED_COMPONENT: u32 = 4;
    pub const ELEMENT: u32 = 5;
    /// The reserved `$content` type of a deferred markup formula.
    pub const CONTENT: u32 = 6;
}

/// Bit 0 of a type entry's flags: the type is an update record.
pub const TYPE_FLAG_UPDATE: u32 = 1;
/// Bit 0 of a field's flags: the field is the content field.
pub const FIELD_FLAG_CONTENT: u32 = 1;

/// Value kinds: the value-kind cell of a field.
pub mod value_kind {
    pub const ANY: u32 = 0;
    pub const BOOL: u32 = 1;
    pub const INT: u32 = 2;
    pub const FLOAT: u32 = 3;
    pub const STRING: u32 = 4;
    pub const CASE: u32 = 5;
    pub const NODE: u32 = 6;
    pub const RECORD: u32 = 7;
    pub const HANDLER: u32 = 8;
    pub const FUNCTION: u32 = 9;
}

/// Occurrences: the occurrence cell of a field.
pub mod occurrence {
    pub const ONE: u32 = 0;
    pub const OPTIONAL: u32 = 1;
    pub const ONE_OR_MORE: u32 = 2;
    pub const ZERO_OR_MORE: u32 = 3;
}

/// Element namespaces.
pub mod namespace {
    pub const HTML: u32 = 0;
    pub const SVG: u32 = 1;
    pub const MATHML: u32 = 2;
}

/// Value tags: the low four bits of a value's tag cell. Tags 14 and 15 are reserved.
pub mod tag {
    pub const ABSENT: u32 = 0;
    pub const EMPTY: u32 = 1;
    pub const BOOL: u32 = 2;
    pub const INT: u32 = 3;
    pub const FLOAT: u32 = 4;
    pub const STRING: u32 = 5;
    pub const CASE: u32 = 6;
    pub const NODE: u32 = 7;
    pub const LIST: u32 = 8;
    pub const RECORD: u32 = 9;
    pub const OPEN_RECORD: u32 = 10;
    pub const HANDLER: u32 = 11;
    pub const FUNCTION: u32 = 12;
    pub const SMALL_INT: u32 = 13;
}

/// Op codes: the low four bits of an op word. Codes 0, 14 and 15 are reserved. `DISPATCH` stands
/// only in a dispatch batch, so no code has two meanings.
pub mod op_code {
    pub const ROOT: u32 = 1;
    pub const CREATE: u32 = 2;
    pub const INSTANCE: u32 = 3;
    pub const SET: u32 = 4;
    pub const SET_NAMED: u32 = 5;
    pub const LIST_SPLICE: u32 = 6;
    pub const LIST_SET: u32 = 7;
    pub const LIST_MOVE: u32 = 8;
    pub const FREE: u32 = 9;
    pub const DISPATCH: u32 = 10;
    pub const ITEM_REALIZE: u32 = 11;
    pub const ITEM_INDEX: u32 = 12;
    pub const ITEM_RELEASE: u32 = 13;
}

/// Template hole kinds.
pub mod hole_kind {
    pub const VALUE: u32 = 0;
    pub const ITEMS: u32 = 1;
}

/// A structural or semantic error in a batch, with a message that names what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamError(pub String);

impl StreamError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StreamError {}

pub type Result<T> = std::result::Result<T, StreamError>;

fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(StreamError::new(message))
}

/// The seven header cells, less the magic, the version and the cell count, which the encoder
/// writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub reset: bool,
    pub direction: Direction,
    pub epoch: u32,
    pub sequence: u32,
}

/// The new-strings section: the first new id and the strings, in id order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringSection {
    /// `NONE` when there are no strings.
    pub first_id: u32,
    pub strings: Vec<String>,
}

impl StringSection {
    pub fn empty() -> Self {
        Self {
            first_id: NONE,
            strings: Vec::new(),
        }
    }
}

/// A value: a tag and its payload. String, type and node operands are ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Absent,
    Empty,
    Bool(bool),
    Int(i64),
    /// The f64 bits, with NaN canonical.
    Float(u64),
    Str(u32),
    Case {
        ty: u32,
        index: u32,
    },
    Node(u32),
    /// At least one item.
    List(Vec<Value>),
    /// Fields in ascending order.
    Record {
        ty: u32,
        fields: Vec<(u32, Value)>,
    },
    /// Entries by string id, in ascending UTF-8 order of their names.
    Open(Vec<(u32, Value)>),
    Handler {
        token: u32,
        side: u32,
        action: u32,
    },
    Function {
        module: u32,
        name: u32,
    },
}

impl Value {
    /// A float value with NaN made canonical and `-0.0` kept.
    pub fn float(value: f64) -> Self {
        Value::Float(float_bits(value))
    }
}

/// The bits a float is sent as: NaN canonical, everything else as it is.
pub fn float_bits(value: f64) -> u64 {
    if value.is_nan() {
        CANONICAL_NAN
    } else {
        value.to_bits()
    }
}

/// A field of a type entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldEntry {
    pub name: u32,
    pub value_kind: u32,
    pub occurrence: u32,
    pub flags: u32,
    /// The action type of a handler field.
    pub action_type: Option<u32>,
}

/// A type entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeEntry {
    pub id: u32,
    pub kind: u32,
    pub flags: u32,
    pub module: Option<u32>,
    pub name: u32,
    pub ns: u32,
    pub union: Option<u32>,
    pub case: Option<u32>,
    pub fields: Vec<FieldEntry>,
    pub cases: Vec<u32>,
}

/// A static entry of a template tnode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StaticEntry {
    pub field: u32,
    pub position: Option<u32>,
    pub value: Value,
}

/// A template node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tnode {
    pub ty: u32,
    pub addressable: bool,
    pub parent: Option<u32>,
    pub field: Option<u32>,
    pub position: Option<u32>,
    pub statics: Vec<StaticEntry>,
}

/// A template hole.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hole {
    pub tnode: u32,
    pub field: u32,
    pub position: Option<u32>,
    pub kind: u32,
}

/// A template entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateEntry {
    pub id: u32,
    pub tnodes: Vec<Tnode>,
    pub holes: Vec<Hole>,
}

/// A `CREATE` pair's key: a field index, or a string id on an open-record node.
pub type FieldKey = u32;

/// An op of a producer batch.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Op {
    Root(Value),
    /// `ty` is `None` for an open-record node, whose keys are then string ids.
    Create {
        node: u32,
        ty: Option<u32>,
        fields: Vec<(FieldKey, Value)>,
    },
    Instance {
        base: u32,
        template: u32,
        values: Vec<Value>,
    },
    Set {
        node: u32,
        field: u32,
        value: Value,
    },
    SetNamed {
        node: u32,
        name: u32,
        value: Value,
    },
    ListSplice {
        node: u32,
        field: u32,
        position: u32,
        remove: u32,
        values: Vec<Value>,
    },
    ListSet {
        node: u32,
        field: u32,
        position: u32,
        value: Value,
    },
    ListMove {
        node: u32,
        field: u32,
        from: u32,
        to: u32,
    },
    Free(u32),
    /// Places `value` as the content of realized item `item` of field `field` of element `node`:
    /// a new id realizes the item, a realized one has its content replaced.
    ItemRealize {
        node: u32,
        field: u32,
        item: u32,
        index: u32,
        value: Value,
    },
    ItemIndex {
        item: u32,
        index: u32,
    },
    ItemRelease(u32),
}

/// A producer batch.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub header: Header,
    pub strings: StringSection,
    pub types: Vec<TypeEntry>,
    pub templates: Vec<TemplateEntry>,
    pub ops: Vec<Op>,
    /// `(first id, count)` ranges.
    pub frees: Vec<(u32, u32)>,
}

/// One `DISPATCH` op: a handler token and the action value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub token: u32,
    pub value: Value,
}

/// A dispatch batch, host to producer. Its string ids are local to the batch.
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchBatch {
    pub header: Header,
    pub strings: StringSection,
    pub dispatches: Vec<Dispatch>,
}

// ------------------------------------------------------------------------------------- encoding

fn opt(value: Option<u32>) -> u32 {
    value.unwrap_or(NONE)
}

fn write_header(out: &mut Vec<u32>, header: &Header) {
    out.push(MAGIC);
    out.push(VERSION);
    out.push(u32::from(header.reset) * FLAG_RESET);
    out.push(header.direction as u32);
    out.push(header.epoch);
    out.push(header.sequence);
    // The cell count, patched when the batch is complete.
    out.push(0);
}

fn len32(count: usize) -> u32 {
    u32::try_from(count).expect("a list longer than u32::MAX")
}

fn write_strings(out: &mut Vec<u32>, section: &StringSection) {
    if section.strings.is_empty() {
        out.push(NONE);
        out.push(0);
        return;
    }
    out.push(section.first_id);
    out.push(len32(section.strings.len()));
    let mut blob = Vec::new();
    let mut ends = Vec::with_capacity(section.strings.len());
    let mut end = 0u32;
    for string in &section.strings {
        blob.extend_from_slice(string.as_bytes());
        end += len32(string.encode_utf16().count());
        ends.push(end);
    }
    out.push(len32(blob.len()));
    out.extend_from_slice(&ends);
    while blob.len() % 4 != 0 {
        blob.push(0);
    }
    for chunk in blob.as_chunks::<4>().0 {
        out.push(u32::from_le_bytes(*chunk));
    }
}

/// Writes a packed cell: `code` in the low four bits and `operand` above it, or the escape and
/// then `operand` in the next cell when it does not fit.
fn write_packed(out: &mut Vec<u32>, code: u32, operand: u32) {
    if operand < ESCAPE {
        out.push(code | (operand << CODE_BITS));
    } else {
        out.push(code | (ESCAPE << CODE_BITS));
        out.push(operand);
    }
}

/// Whether an int is sent as a small int.
pub fn is_small_int(value: i64) -> bool {
    (SMALL_INT_MIN..=SMALL_INT_MAX).contains(&value)
}

/// Writes a value's cells.
pub fn write_value(out: &mut Vec<u32>, value: &Value) {
    match value {
        Value::Absent => out.push(tag::ABSENT),
        Value::Empty => out.push(tag::EMPTY),
        Value::Bool(value) => out.push(tag::BOOL | (u32::from(*value) << CODE_BITS)),
        Value::Int(value) if is_small_int(*value) => {
            out.push(tag::SMALL_INT | ((*value as u32) << CODE_BITS));
        }
        Value::Int(value) => {
            out.push(tag::INT);
            write_u64(out, *value as u64);
        }
        Value::Float(bits) => {
            out.push(tag::FLOAT);
            let bits = if f64::from_bits(*bits).is_nan() {
                CANONICAL_NAN
            } else {
                *bits
            };
            write_u64(out, bits);
        }
        Value::Str(id) => write_packed(out, tag::STRING, *id),
        Value::Case { ty, index } => {
            write_packed(out, tag::CASE, *index);
            out.push(*ty);
        }
        Value::Node(id) => write_packed(out, tag::NODE, *id),
        Value::List(items) => {
            write_packed(out, tag::LIST, len32(items.len()));
            for item in items {
                write_value(out, item);
            }
        }
        Value::Record { ty, fields } => {
            write_packed(out, tag::RECORD, len32(fields.len()));
            out.push(*ty);
            for (field, value) in fields {
                out.push(*field);
                write_value(out, value);
            }
        }
        Value::Open(entries) => {
            write_packed(out, tag::OPEN_RECORD, len32(entries.len()));
            for (name, value) in entries {
                out.push(*name);
                write_value(out, value);
            }
        }
        Value::Handler {
            token,
            side,
            action,
        } => {
            write_packed(out, tag::HANDLER, *token);
            out.push(*side);
            out.push(*action);
        }
        Value::Function { module, name } => {
            write_packed(out, tag::FUNCTION, *module);
            out.push(*name);
        }
    }
}

fn write_u64(out: &mut Vec<u32>, value: u64) {
    out.push(value as u32);
    out.push((value >> 32) as u32);
}

fn write_type(out: &mut Vec<u32>, entry: &TypeEntry) {
    out.push(entry.id);
    out.push(entry.kind);
    out.push(entry.flags);
    out.push(opt(entry.module));
    out.push(entry.name);
    out.push(entry.ns);
    out.push(opt(entry.union));
    out.push(opt(entry.case));
    out.push(len32(entry.fields.len()));
    for field in &entry.fields {
        out.push(field.name);
        out.push(field.value_kind);
        out.push(field.occurrence);
        out.push(field.flags);
        out.push(opt(field.action_type));
    }
    out.push(len32(entry.cases.len()));
    out.extend_from_slice(&entry.cases);
}

fn write_template(out: &mut Vec<u32>, entry: &TemplateEntry) {
    out.push(entry.id);
    out.push(len32(entry.tnodes.len()));
    for tnode in &entry.tnodes {
        out.push(tnode.ty);
        out.push(u32::from(tnode.addressable));
        out.push(opt(tnode.parent));
        out.push(opt(tnode.field));
        out.push(opt(tnode.position));
        out.push(len32(tnode.statics.len()));
        for entry in &tnode.statics {
            out.push(entry.field);
            out.push(opt(entry.position));
            write_value(out, &entry.value);
        }
    }
    out.push(len32(entry.holes.len()));
    for hole in &entry.holes {
        out.push(hole.tnode);
        out.push(hole.field);
        out.push(opt(hole.position));
        out.push(hole.kind);
    }
}

fn write_op(out: &mut Vec<u32>, op: &Op) {
    match op {
        Op::Root(value) => {
            out.push(op_code::ROOT);
            write_value(out, value);
        }
        Op::Create { node, ty, fields } => {
            write_packed(out, op_code::CREATE, len32(fields.len()));
            out.push(*node);
            out.push(opt(*ty));
            for (field, value) in fields {
                out.push(*field);
                write_value(out, value);
            }
        }
        Op::Instance {
            base,
            template,
            values,
        } => {
            write_packed(out, op_code::INSTANCE, *template);
            out.push(*base);
            out.push(len32(values.len()));
            for value in values {
                write_value(out, value);
            }
        }
        Op::Set { node, field, value } => {
            write_packed(out, op_code::SET, *field);
            out.push(*node);
            write_value(out, value);
        }
        Op::SetNamed { node, name, value } => {
            write_packed(out, op_code::SET_NAMED, *name);
            out.push(*node);
            write_value(out, value);
        }
        Op::ListSplice {
            node,
            field,
            position,
            remove,
            values,
        } => {
            write_packed(out, op_code::LIST_SPLICE, *field);
            out.push(*node);
            out.push(*position);
            out.push(*remove);
            out.push(len32(values.len()));
            for value in values {
                write_value(out, value);
            }
        }
        Op::ListSet {
            node,
            field,
            position,
            value,
        } => {
            write_packed(out, op_code::LIST_SET, *field);
            out.push(*node);
            out.push(*position);
            write_value(out, value);
        }
        Op::ListMove {
            node,
            field,
            from,
            to,
        } => {
            write_packed(out, op_code::LIST_MOVE, *field);
            out.push(*node);
            out.push(*from);
            out.push(*to);
        }
        Op::Free(node) => write_packed(out, op_code::FREE, *node),
        Op::ItemRealize {
            node,
            field,
            item,
            index,
            value,
        } => {
            write_packed(out, op_code::ITEM_REALIZE, *field);
            out.push(*node);
            out.push(*item);
            out.push(*index);
            write_value(out, value);
        }
        Op::ItemIndex { item, index } => {
            out.push(op_code::ITEM_INDEX);
            out.push(*item);
            out.push(*index);
        }
        Op::ItemRelease(item) => {
            out.push(op_code::ITEM_RELEASE);
            out.push(*item);
        }
    }
}

fn finish(mut cells: Vec<u32>) -> Vec<u8> {
    cells[6] = len32(cells.len());
    let mut bytes = Vec::with_capacity(cells.len() * 4);
    for cell in cells {
        bytes.extend_from_slice(&cell.to_le_bytes());
    }
    bytes
}

impl Batch {
    /// The batch's bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_header(&mut out, &self.header);
        write_strings(&mut out, &self.strings);
        out.push(len32(self.types.len()));
        for entry in &self.types {
            write_type(&mut out, entry);
        }
        out.push(len32(self.templates.len()));
        for entry in &self.templates {
            write_template(&mut out, entry);
        }
        out.push(len32(self.ops.len()));
        for op in &self.ops {
            write_op(&mut out, op);
        }
        out.push(len32(self.frees.len()));
        for (first, count) in &self.frees {
            out.push(*first);
            out.push(*count);
        }
        finish(out)
    }
}

impl DispatchBatch {
    /// The batch's bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_header(&mut out, &self.header);
        write_strings(&mut out, &self.strings);
        out.push(len32(self.dispatches.len()));
        for dispatch in &self.dispatches {
            write_packed(&mut out, op_code::DISPATCH, dispatch.token);
            write_value(&mut out, &dispatch.value);
        }
        finish(out)
    }
}

// ------------------------------------------------------------------------------------- decoding

/// The cells of a batch, read from bytes. Unaligned input is copied, which reading through
/// `u32::from_le_bytes` does in any case.
fn cells_of(bytes: &[u8]) -> Result<Vec<u32>> {
    if !bytes.len().is_multiple_of(4) {
        return err(format!(
            "a batch is a whole number of cells; {} bytes is not",
            bytes.len()
        ));
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect())
}

/// Splits a run of concatenated batches by each header's cell count.
pub fn split_batches(bytes: &[u8]) -> Result<Vec<&[u8]>> {
    let mut batches = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        if rest.len() < HEADER_CELLS * 4 {
            return err("a batch is shorter than its header");
        }
        let count = u32::from_le_bytes([rest[24], rest[25], rest[26], rest[27]]) as usize;
        let len = count
            .checked_mul(4)
            .filter(|len| *len >= HEADER_CELLS * 4 && *len <= rest.len())
            .ok_or_else(|| {
                StreamError::new(format!("a batch's cell count {count} is out of range"))
            })?;
        batches.push(&rest[..len]);
        rest = &rest[len..];
    }
    Ok(batches)
}

struct Reader<'a> {
    cells: &'a [u32],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> usize {
        self.cells.len() - self.pos
    }

    fn cell(&mut self, what: &str) -> Result<u32> {
        let cell = *self
            .cells
            .get(self.pos)
            .ok_or_else(|| StreamError::new(format!("the batch ends inside {what}")))?;
        self.pos += 1;
        Ok(cell)
    }

    /// A cell that may not be `none`.
    fn id(&mut self, what: &str) -> Result<u32> {
        let cell = self.cell(what)?;
        if cell == NONE {
            return err(format!("{what} is none at cell {}", self.pos - 1));
        }
        Ok(cell)
    }

    fn opt(&mut self, what: &str) -> Result<Option<u32>> {
        let cell = self.cell(what)?;
        Ok((cell != NONE).then_some(cell))
    }

    /// A count whose elements take at least `min_cells` cells each.
    fn count(&mut self, what: &str, min_cells: usize) -> Result<usize> {
        let count = self.id(what)? as usize;
        if count.saturating_mul(min_cells) > self.remaining() {
            return err(format!(
                "{what} {count} at cell {} runs past the batch",
                self.pos - 1
            ));
        }
        Ok(count)
    }

    /// A packed cell: its code and its 28-bit operand, at cell `at`.
    fn packed(&mut self, what: &str) -> Result<(usize, u32, u32)> {
        let at = self.pos;
        let cell = self.cell(what)?;
        Ok((at, cell & CODE_MASK, cell >> CODE_BITS))
    }

    /// A packed cell's u32 operand: the operand itself, or the next cell after the escape. The
    /// next cell is an id or a count, so not `none`, and does not fit in the packed cell.
    fn operand(&mut self, operand: u32, what: &str) -> Result<u32> {
        if operand != ESCAPE {
            return Ok(operand);
        }
        let at = self.pos;
        let cell = self.id(what)?;
        if cell < ESCAPE {
            return err(format!(
                "{what} {cell} at cell {at} follows an escape but fits in the packed cell"
            ));
        }
        Ok(cell)
    }

    /// A packed cell's count operand, whose elements take at least `min_cells` cells each.
    fn operand_count(&mut self, operand: u32, what: &str, min_cells: usize) -> Result<usize> {
        let count = self.operand(operand, what)? as usize;
        if count.saturating_mul(min_cells) > self.remaining() {
            return err(format!("{what} {count} runs past the batch"));
        }
        Ok(count)
    }

    fn flag(&mut self, what: &str) -> Result<bool> {
        match self.cell(what)? {
            0 => Ok(false),
            1 => Ok(true),
            other => err(format!("{what} is {other}, not 0 or 1")),
        }
    }

    fn u64(&mut self, what: &str) -> Result<u64> {
        let low = self.cell(what)? as u64;
        let high = self.cell(what)? as u64;
        Ok(low | (high << 32))
    }
}

fn read_header(reader: &mut Reader<'_>, expected: Direction) -> Result<Header> {
    let magic = reader.cell("the header")?;
    if magic != MAGIC {
        return err(format!("bad magic {magic:#010x}"));
    }
    let version = reader.cell("the header")?;
    if version != VERSION {
        return err(format!("unsupported version {version}"));
    }
    let flags = reader.cell("the header")?;
    if flags & !FLAG_RESET != 0 {
        return err(format!("reserved flag bits are set: {flags:#x}"));
    }
    let direction = match reader.cell("the header")? {
        0 => Direction::Producer,
        1 => Direction::Dispatch,
        other => return err(format!("unknown direction {other}")),
    };
    if direction != expected {
        return err(format!(
            "expected a {} batch, got direction {}",
            if expected == Direction::Producer {
                "producer"
            } else {
                "dispatch"
            },
            direction as u32
        ));
    }
    let epoch = reader.cell("the header")?;
    let sequence = reader.cell("the header")?;
    let count = reader.cell("the header")? as usize;
    if count != reader.cells.len() {
        return err(format!(
            "the header's cell count is {count}, the batch has {}",
            reader.cells.len()
        ));
    }
    let reset = flags & FLAG_RESET != 0;
    if reset && sequence != 0 {
        return err(format!("a reset batch has sequence {sequence}, not 0"));
    }
    Ok(Header {
        reset,
        direction,
        epoch,
        sequence,
    })
}

fn read_strings(reader: &mut Reader<'_>) -> Result<StringSection> {
    let first_id = reader.cell("the string section")?;
    let count = reader.count("the string count", 1)?;
    if count == 0 {
        if first_id != NONE {
            return err("an empty string section's first id is not none");
        }
        return Ok(StringSection::empty());
    }
    if first_id == NONE {
        return err("a string section with strings has first id none");
    }
    if (first_id as u64) + (count as u64) > NONE as u64 {
        return err("the string ids run past the id space");
    }
    let byte_len = reader.id("the string blob length")? as usize;
    let mut ends = Vec::with_capacity(count);
    for _ in 0..count {
        ends.push(reader.cell("a string end offset")?);
    }
    let blob_cells = byte_len.div_ceil(4);
    if blob_cells > reader.remaining() {
        return err("the string blob runs past the batch");
    }
    let mut blob = Vec::with_capacity(blob_cells * 4);
    for _ in 0..blob_cells {
        blob.extend_from_slice(&reader.cell("the string blob")?.to_le_bytes());
    }
    if blob[byte_len..].iter().any(|byte| *byte != 0) {
        return err("the string blob's padding is not zero");
    }
    blob.truncate(byte_len);
    let text = String::from_utf8(blob)
        .map_err(|_| StreamError::new("the string blob is not valid UTF-8"))?;
    // Cut the blob at the UTF-16 offsets, the way a JavaScript host does.
    let units: Vec<u16> = text.encode_utf16().collect();
    if ends.last().copied() != Some(len32(units.len())) {
        return err(format!(
            "the last string end offset is {}, the blob has {} UTF-16 units",
            ends.last().copied().unwrap_or(0),
            units.len()
        ));
    }
    let mut strings = Vec::with_capacity(count);
    let mut start = 0usize;
    for end in ends {
        let end = end as usize;
        if end < start {
            return err("string end offsets decrease");
        }
        if end > units.len() {
            return err(format!(
                "a string end offset is {end}, past the blob's {} UTF-16 units",
                units.len()
            ));
        }
        let string = String::from_utf16(&units[start..end])
            .map_err(|_| StreamError::new("a string end offset splits a surrogate pair"))?;
        strings.push(string);
        start = end;
    }
    Ok(StringSection { first_id, strings })
}

/// Where a value is read, which decides what it may hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// `SET`, `SET_NAMED` or an `INSTANCE` value: `absent` is allowed.
    Field,
    /// Anywhere else a value stands: `ROOT`, `CREATE`, a list op.
    Value,
    /// Inside a list, record or open record.
    Nested,
    /// A list item: never `absent`, `empty` or a list.
    Item,
    /// A template static: no nodes or handlers.
    Static,
    /// A dispatch value: no nodes, handlers or functions.
    Dispatch,
}

fn no_operand(at: usize, operand: u32, what: &str) -> Result<()> {
    if operand != 0 {
        return err(format!(
            "{what} at cell {at} sets reserved bits: operand {operand:#x}"
        ));
    }
    Ok(())
}

fn read_value(reader: &mut Reader<'_>, place: Place, depth: usize) -> Result<Value> {
    if depth > 512 {
        return err("values nest deeper than 512");
    }
    let (at, tag, operand) = reader.packed("a value")?;
    let value = match tag {
        tag::ABSENT => {
            no_operand(at, operand, "absent")?;
            if place != Place::Field {
                return err(format!(
                    "absent at cell {at}, where only a field's value may be absent"
                ));
            }
            Value::Absent
        }
        tag::EMPTY => {
            no_operand(at, operand, "empty")?;
            Value::Empty
        }
        tag::BOOL => match operand {
            0 => Value::Bool(false),
            1 => Value::Bool(true),
            other => return err(format!("a bool at cell {at} is {other}, not 0 or 1")),
        },
        tag::SMALL_INT => Value::Int(i64::from((reader.cells[at] as i32) >> CODE_BITS)),
        tag::INT => {
            no_operand(at, operand, "an int")?;
            let value = reader.u64("an int")? as i64;
            if is_small_int(value) {
                return err(format!(
                    "an int at cell {at} is {value}, which is sent as a small int"
                ));
            }
            Value::Int(value)
        }
        tag::FLOAT => {
            no_operand(at, operand, "a float")?;
            let bits = reader.u64("a float")?;
            if f64::from_bits(bits).is_nan() && bits != CANONICAL_NAN {
                return err(format!("a NaN at cell {at} is not canonical"));
            }
            Value::Float(bits)
        }
        tag::STRING => Value::Str(reader.operand(operand, "a string id")?),
        tag::CASE => {
            let index = reader.operand(operand, "a case index")?;
            Value::Case {
                ty: reader.id("a case's type")?,
                index,
            }
        }
        tag::NODE => {
            if matches!(place, Place::Static | Place::Dispatch) {
                return err(format!("a node at cell {at} where nodes are not allowed"));
            }
            Value::Node(reader.operand(operand, "a node id")?)
        }
        tag::LIST => {
            let count = reader.operand_count(operand, "a list count", 1)?;
            if count == 0 {
                return err(format!(
                    "a list at cell {at} has no items; the empty value is tag 1"
                ));
            }
            let item_place = match place {
                Place::Static | Place::Dispatch => place,
                _ => Place::Item,
            };
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                let item = read_value(reader, item_place, depth + 1)?;
                // Everywhere, statics and dispatch values included, a list item is never empty
                // or a list.
                if matches!(item, Value::Empty | Value::List(_)) {
                    return err(format!(
                        "a list item in the list at cell {at} is empty or a list"
                    ));
                }
                items.push(item);
            }
            Value::List(items)
        }
        tag::RECORD => {
            let count = reader.operand_count(operand, "a record's field count", 2)?;
            let ty = reader.id("a record's type")?;
            let mut fields = Vec::with_capacity(count);
            let mut last = None;
            for _ in 0..count {
                let field = reader.id("a record field")?;
                if last.is_some_and(|last| field <= last) {
                    return err(format!("a record's fields at cell {at} are not ascending"));
                }
                last = Some(field);
                fields.push((field, read_value(reader, nested(place), depth + 1)?));
            }
            Value::Record { ty, fields }
        }
        tag::OPEN_RECORD => {
            let count = reader.operand_count(operand, "an open record's entry count", 2)?;
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let name = reader.id("an open record name")?;
                entries.push((name, read_value(reader, nested(place), depth + 1)?));
            }
            Value::Open(entries)
        }
        tag::HANDLER => {
            if matches!(place, Place::Static | Place::Dispatch) {
                return err(format!(
                    "a handler at cell {at} where handlers are not allowed"
                ));
            }
            let token = reader.operand(operand, "a handler token")?;
            let side = reader.cell("a handler side")?;
            if side > 1 {
                return err(format!("a handler side is {side}, not 0 or 1"));
            }
            Value::Handler {
                token,
                side,
                action: reader.id("a handler's action type")?,
            }
        }
        tag::FUNCTION => {
            if place == Place::Dispatch {
                return err(format!("a function at cell {at} in a dispatch value"));
            }
            Value::Function {
                module: reader.operand(operand, "a function's module")?,
                name: reader.id("a function's name")?,
            }
        }
        other => return err(format!("unknown value tag {other} at cell {at}")),
    };
    if place == Place::Item && matches!(value, Value::Empty | Value::List(_)) {
        return err(format!("a list item at cell {at} is empty or a list"));
    }
    Ok(value)
}

fn nested(place: Place) -> Place {
    match place {
        Place::Static | Place::Dispatch => place,
        _ => Place::Nested,
    }
}

fn read_type(reader: &mut Reader<'_>) -> Result<TypeEntry> {
    let id = reader.id("a type id")?;
    let kind = reader.cell("a type kind")?;
    if kind > type_kind::CONTENT {
        return err(format!("type {id} has unknown kind {kind}"));
    }
    let flags = reader.cell("a type's flags")?;
    if flags & !TYPE_FLAG_UPDATE != 0 {
        return err(format!("type {id} sets reserved flag bits {flags:#x}"));
    }
    let module = reader.opt("a type's module")?;
    let name = reader.id("a type's name")?;
    let ns = reader.cell("a type's namespace")?;
    if ns > namespace::MATHML || (kind != type_kind::ELEMENT && ns != namespace::HTML) {
        return err(format!("type {id} has namespace {ns}"));
    }
    if matches!(kind, type_kind::ELEMENT | type_kind::CONTENT) != module.is_none() {
        return err(format!(
            "type {id}: an element or the content type has module none, and every other kind has a \
             module"
        ));
    }
    let union = reader.opt("a type's union")?;
    let case = reader.opt("a type's case")?;
    if (kind == type_kind::UNION_CASE) != (union.is_some() && case.is_some())
        || union.is_some() != case.is_some()
    {
        return err(format!(
            "type {id}: union and case are present exactly on a union-case type"
        ));
    }
    let count = reader.count("a type's field count", 5)?;
    let mut fields = Vec::with_capacity(count);
    for _ in 0..count {
        let name = reader.id("a field name")?;
        let value_kind = reader.cell("a field's value kind")?;
        if value_kind > value_kind::FUNCTION {
            return err(format!(
                "type {id} has a field of unknown value kind {value_kind}"
            ));
        }
        let occurrence = reader.cell("a field's occurrence")?;
        if occurrence > occurrence::ZERO_OR_MORE {
            return err(format!(
                "type {id} has a field of unknown occurrence {occurrence}"
            ));
        }
        let field_flags = reader.cell("a field's flags")?;
        if field_flags & !FIELD_FLAG_CONTENT != 0 {
            return err(format!("type {id} has a field with reserved flag bits set"));
        }
        let action_type = reader.opt("a field's action type")?;
        if action_type.is_some() != (value_kind == value_kind::HANDLER) {
            return err(format!(
                "type {id}: a field names an action type exactly when it is a handler field"
            ));
        }
        fields.push(FieldEntry {
            name,
            value_kind,
            occurrence,
            flags: field_flags,
            action_type,
        });
    }
    let case_count = reader.count("a type's case count", 1)?;
    if case_count > 0 && kind != type_kind::UNION {
        return err(format!("type {id} lists cases but is not a union"));
    }
    let mut cases = Vec::with_capacity(case_count);
    for _ in 0..case_count {
        cases.push(reader.id("a case name")?);
    }
    Ok(TypeEntry {
        id,
        kind,
        flags,
        module,
        name,
        ns,
        union,
        case,
        fields,
        cases,
    })
}

fn position_key(position: Option<u32>) -> i64 {
    position.map_or(-1, i64::from)
}

fn read_template(reader: &mut Reader<'_>) -> Result<TemplateEntry> {
    let id = reader.id("a template id")?;
    let count = reader.count("a template's tnode count", 6)?;
    if count == 0 {
        return err(format!("template {id} has no tnodes"));
    }
    let mut tnodes = Vec::with_capacity(count);
    for index in 0..count {
        let ty = reader.id("a tnode's type")?;
        let addressable = reader.flag("a tnode's addressable flag")?;
        let parent = reader.opt("a tnode's parent")?;
        let field = reader.opt("a tnode's field")?;
        let position = reader.opt("a tnode's position")?;
        if index == 0 {
            if parent.is_some() || field.is_some() || position.is_some() {
                return err(format!(
                    "template {id}'s root has a parent, field or position"
                ));
            }
        } else if parent.is_none_or(|parent| parent as usize >= index) || field.is_none() {
            return err(format!(
                "template {id}: tnode {index} needs an earlier parent and a field"
            ));
        }
        let statics_count = reader.count("a tnode's static count", 3)?;
        let mut statics = Vec::with_capacity(statics_count);
        for _ in 0..statics_count {
            let field = reader.id("a static's field")?;
            let position = reader.opt("a static's position")?;
            let value = read_value(reader, Place::Static, 0)?;
            statics.push(StaticEntry {
                field,
                position,
                value,
            });
        }
        if statics.windows(2).any(|w| {
            (w[0].field, position_key(w[0].position)) >= (w[1].field, position_key(w[1].position))
        }) {
            return err(format!(
                "template {id}: tnode {index}'s statics are not sorted"
            ));
        }
        tnodes.push(Tnode {
            ty,
            addressable,
            parent,
            field,
            position,
            statics,
        });
    }
    let hole_count = reader.count("a template's hole count", 4)?;
    let mut holes = Vec::with_capacity(hole_count);
    for _ in 0..hole_count {
        let tnode = reader.id("a hole's tnode")?;
        if tnode as usize >= tnodes.len() {
            return err(format!(
                "template {id}: a hole names tnode {tnode}, out of range"
            ));
        }
        let field = reader.id("a hole's field")?;
        let position = reader.opt("a hole's position")?;
        let kind = reader.cell("a hole's kind")?;
        match kind {
            hole_kind::VALUE if position.is_some() => {
                return err(format!("template {id}: a value hole has a position"));
            }
            hole_kind::ITEMS if position.is_none() => {
                return err(format!("template {id}: an items hole has no position"));
            }
            hole_kind::VALUE | hole_kind::ITEMS => {}
            other => return err(format!("template {id}: unknown hole kind {other}")),
        }
        holes.push(Hole {
            tnode,
            field,
            position,
            kind,
        });
    }
    let key = |h: &Hole| (h.tnode, h.field, position_key(h.position));
    if holes.windows(2).any(|w| key(&w[0]) >= key(&w[1])) {
        return err(format!("template {id}: holes are not sorted"));
    }
    for (index, tnode) in tnodes.iter().enumerate() {
        let holds_hole = holes.iter().any(|h| h.tnode as usize == index);
        if tnode.addressable != (index == 0 || holds_hole) {
            return err(format!(
                "template {id}: tnode {index} is addressable exactly when it is the root or holds a hole"
            ));
        }
    }
    Ok(TemplateEntry { id, tnodes, holes })
}

fn read_op(reader: &mut Reader<'_>) -> Result<Op> {
    let (at, code, operand) = reader.packed("an op")?;
    Ok(match code {
        op_code::ROOT => {
            no_operand(at, operand, "ROOT")?;
            Op::Root(read_value(reader, Place::Value, 0)?)
        }
        op_code::CREATE => {
            let count = reader.operand_count(operand, "CREATE's field count", 2)?;
            let node = reader.id("CREATE's node")?;
            let ty = reader.opt("CREATE's type")?;
            let mut fields = Vec::with_capacity(count);
            for _ in 0..count {
                let field = reader.id("a CREATE field")?;
                if ty.is_some() && fields.last().is_some_and(|(last, _)| field <= *last) {
                    return err(format!("CREATE at cell {at}: fields are not ascending"));
                }
                fields.push((field, read_value(reader, Place::Value, 0)?));
            }
            Op::Create { node, ty, fields }
        }
        op_code::INSTANCE => {
            let template = reader.operand(operand, "INSTANCE's template")?;
            let base = reader.id("INSTANCE's base")?;
            let count = reader.count("INSTANCE's hole count", 1)?;
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(read_value(reader, Place::Field, 0)?);
            }
            Op::Instance {
                base,
                template,
                values,
            }
        }
        op_code::SET => {
            let field = reader.operand(operand, "SET's field")?;
            Op::Set {
                node: reader.id("SET's node")?,
                field,
                value: read_value(reader, Place::Field, 0)?,
            }
        }
        op_code::SET_NAMED => {
            let name = reader.operand(operand, "SET_NAMED's name")?;
            Op::SetNamed {
                node: reader.id("SET_NAMED's node")?,
                name,
                value: read_value(reader, Place::Field, 0)?,
            }
        }
        op_code::LIST_SPLICE => {
            let field = reader.operand(operand, "LIST_SPLICE's field")?;
            let node = reader.id("LIST_SPLICE's node")?;
            let position = reader.id("LIST_SPLICE's position")?;
            let remove = reader.id("LIST_SPLICE's remove count")?;
            let count = reader.count("LIST_SPLICE's insert count", 1)?;
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(read_value(reader, Place::Item, 0)?);
            }
            Op::ListSplice {
                node,
                field,
                position,
                remove,
                values,
            }
        }
        op_code::LIST_SET => {
            let field = reader.operand(operand, "LIST_SET's field")?;
            Op::ListSet {
                node: reader.id("LIST_SET's node")?,
                field,
                position: reader.id("LIST_SET's position")?,
                value: read_value(reader, Place::Item, 0)?,
            }
        }
        op_code::LIST_MOVE => {
            let field = reader.operand(operand, "LIST_MOVE's field")?;
            Op::ListMove {
                node: reader.id("LIST_MOVE's node")?,
                field,
                from: reader.id("LIST_MOVE's from")?,
                to: reader.id("LIST_MOVE's to")?,
            }
        }
        op_code::FREE => Op::Free(reader.operand(operand, "FREE's node")?),
        op_code::ITEM_REALIZE => {
            let field = reader.operand(operand, "ITEM_REALIZE's field")?;
            Op::ItemRealize {
                node: reader.id("ITEM_REALIZE's node")?,
                field,
                item: reader.id("ITEM_REALIZE's item")?,
                index: reader.id("ITEM_REALIZE's index")?,
                value: read_value(reader, Place::Value, 0)?,
            }
        }
        op_code::ITEM_INDEX => {
            no_operand(at, operand, "ITEM_INDEX")?;
            Op::ItemIndex {
                item: reader.id("ITEM_INDEX's item")?,
                index: reader.id("ITEM_INDEX's index")?,
            }
        }
        op_code::ITEM_RELEASE => {
            no_operand(at, operand, "ITEM_RELEASE")?;
            Op::ItemRelease(reader.id("ITEM_RELEASE's item")?)
        }
        other => return err(format!("unknown op code {other} at cell {at}")),
    })
}

/// The name of a realized-item op, or `None` for any other op.
pub fn item_op_name(op: &Op) -> Option<&'static str> {
    match op {
        Op::ItemRealize { .. } => Some("ITEM_REALIZE"),
        Op::ItemIndex { .. } => Some("ITEM_INDEX"),
        Op::ItemRelease(_) => Some("ITEM_RELEASE"),
        _ => None,
    }
}

/// Decodes a producer batch, validating its structure.
pub fn decode_batch(bytes: &[u8]) -> Result<Batch> {
    let cells = cells_of(bytes)?;
    let mut reader = Reader {
        cells: &cells,
        pos: 0,
    };
    let header = read_header(&mut reader, Direction::Producer)?;
    let strings = read_strings(&mut reader)?;
    let count = reader.count("the type count", 10)?;
    let mut types = Vec::with_capacity(count);
    for _ in 0..count {
        types.push(read_type(&mut reader)?);
    }
    let count = reader.count("the template count", 3)?;
    let mut templates = Vec::with_capacity(count);
    for _ in 0..count {
        templates.push(read_template(&mut reader)?);
    }
    let count = reader.count("the op count", 1)?;
    let mut ops = Vec::with_capacity(count);
    for _ in 0..count {
        let op = read_op(&mut reader)?;
        if header.reset {
            if let Some(name) = item_op_name(&op) {
                return err(format!("a reset batch holds {name}"));
            }
        }
        ops.push(op);
    }
    let count = reader.count("the free count", 2)?;
    let mut frees = Vec::with_capacity(count);
    for _ in 0..count {
        let first = reader.id("a freed range's first id")?;
        let count = reader.id("a freed range's count")?;
        if count == 0 || (first as u64) + (count as u64) > NONE as u64 {
            return err(format!(
                "the freed range ({first}, {count}) is empty or out of range"
            ));
        }
        frees.push((first, count));
    }
    if reader.remaining() != 0 {
        return err(format!(
            "{} cells follow the free section",
            reader.remaining()
        ));
    }
    Ok(Batch {
        header,
        strings,
        types,
        templates,
        ops,
        frees,
    })
}

/// Decodes a dispatch batch, validating its structure.
pub fn decode_dispatch(bytes: &[u8]) -> Result<DispatchBatch> {
    let cells = cells_of(bytes)?;
    let mut reader = Reader {
        cells: &cells,
        pos: 0,
    };
    let header = read_header(&mut reader, Direction::Dispatch)?;
    if header.reset {
        return err("a dispatch batch cannot reset the session");
    }
    let strings = read_strings(&mut reader)?;
    if !strings.strings.is_empty() && strings.first_id != 0 {
        return err("a dispatch batch's string ids start at 0");
    }
    let count = reader.count("the dispatch count", 2)?;
    let mut dispatches = Vec::with_capacity(count);
    for _ in 0..count {
        let (at, code, operand) = reader.packed("a dispatch op")?;
        if code != op_code::DISPATCH {
            return err(format!("op code {code} at cell {at} in a dispatch batch"));
        }
        let token = reader.operand(operand, "a dispatch token")?;
        let value = read_value(&mut reader, Place::Dispatch, 0)?;
        let local = strings.strings.len() as u32;
        if !strings_within(&value, local) {
            return err(format!(
                "a dispatch value at cell {at} names a string outside the batch"
            ));
        }
        dispatches.push(Dispatch { token, value });
    }
    if reader.remaining() != 0 {
        return err(format!(
            "{} cells follow the dispatch ops",
            reader.remaining()
        ));
    }
    Ok(DispatchBatch {
        header,
        strings,
        dispatches,
    })
}

fn strings_within(value: &Value, count: u32) -> bool {
    match value {
        Value::Str(id) => *id < count,
        Value::List(items) => items.iter().all(|v| strings_within(v, count)),
        Value::Record { fields, .. } => fields.iter().all(|(_, v)| strings_within(v, count)),
        Value::Open(entries) => entries
            .iter()
            .all(|(name, v)| *name < count && strings_within(v, count)),
        _ => true,
    }
}
