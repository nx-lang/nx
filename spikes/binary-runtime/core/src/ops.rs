//! The binary mutation stream, the generic value differ that writes it, and the template core.
//!
//! The buffer `finish` returns is u32 cells:
//!
//! ```text
//! [opCells, newStrings, firstStringIndex, blobBytes,
//!  utf16End × newStrings,        // where each new string ends in the decoded blob
//!  blob (UTF-8, padded to 4 bytes),
//!  ops...]
//! ```
//!
//! The host decodes the blob once with one `TextDecoder.decode` and cuts strings out of it by
//! UTF-16 offsets, so a batch of new strings costs one decode, not one per string. Strings are
//! interned: an op names a string by its index, and a string the host already has is never sent
//! again.

use crate::data::Rows;
use nx_value::NxValue;
use std::collections::HashMap;

pub const ELEM: u32 = 1; // id tag
pub const TEXT: u32 = 2; // id str
pub const ATTR: u32 = 3; // id name value
pub const APPEND: u32 = 4; // parent child
pub const SET_TEXT: u32 = 5; // id str
pub const REMOVE: u32 = 6; // id
pub const CLONE: u32 = 7; // id template  (the clone's holes get ids id+1..)
pub const INSERT_BEFORE: u32 = 8; // parent child before
pub const DEL_ATTR: u32 = 9; // id name
pub const TEMPLATE: u32 = 10; // template root holeCount holeId...
pub const CLEAR: u32 = 11; // id
pub const REPLACE: u32 = 12; // old new

#[derive(Default)]
pub struct OpWriter {
    ops: Vec<u32>,
    strings: HashMap<String, u32>,
    string_count: u32,
    first_new: u32,
    blob: String,
    utf16_ends: Vec<u32>,
    utf16_len: u32,
    out: Vec<u32>,
    next_id: u32,
}

impl OpWriter {
    pub fn reset(&mut self) {
        // Node ids restart; strings stay interned, since the host keeps its table.
        self.next_id = 1;
    }

    pub fn begin(&mut self) {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        self.ops.clear();
        self.blob.clear();
        self.utf16_ends.clear();
        self.utf16_len = 0;
        self.first_new = self.string_count;
    }

    pub fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn reserve_ids(&mut self, count: u32) -> u32 {
        let id = self.next_id;
        self.next_id += count;
        id
    }

    pub fn string(&mut self, text: &str) -> u32 {
        if let Some(index) = self.strings.get(text) {
            return *index;
        }
        let index = self.string_count;
        self.string_count += 1;
        self.strings.insert(text.to_string(), index);
        self.blob.push_str(text);
        self.utf16_len += text.encode_utf16().count() as u32;
        self.utf16_ends.push(self.utf16_len);
        index
    }

    pub fn op(&mut self, cells: &[u32]) {
        self.ops.extend_from_slice(cells);
    }

    pub fn append(&mut self, parent: u32, child: u32) {
        self.op(&[APPEND, parent, child]);
    }

    pub fn finish(&mut self) -> u32 {
        let out = &mut self.out;
        out.clear();
        let new = self.utf16_ends.len() as u32;
        out.extend_from_slice(&[
            self.ops.len() as u32,
            new,
            self.first_new,
            self.blob.len() as u32,
        ]);
        out.extend_from_slice(&self.utf16_ends);
        let bytes = self.blob.as_bytes();
        for chunk in bytes.chunks(4) {
            let mut cell = [0u8; 4];
            cell[..chunk.len()].copy_from_slice(chunk);
            out.push(u32::from_le_bytes(cell));
        }
        out.extend_from_slice(&self.ops);
        out.len() as u32
    }

    pub fn ptr(&self) -> *const u32 {
        self.out.as_ptr()
    }
}

fn text_of(value: &NxValue) -> Option<String> {
    match value {
        NxValue::String(s) => Some(s.clone()),
        NxValue::Int(i) => Some(i.to_string()),
        NxValue::Int32(i) => Some(i.to_string()),
        NxValue::Float(f) => Some(f.to_string()),
        NxValue::Float32(f) => Some(f.to_string()),
        NxValue::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn content_items<'a>(value: Option<&'a NxValue>, out: &mut Vec<&'a NxValue>) {
    match value {
        None | Some(NxValue::Null) => {}
        Some(NxValue::Array(items)) => {
            for item in items {
                content_items(Some(item), out);
            }
        }
        Some(other) => out.push(other),
    }
}

/// What the host shows, as the differ last left it.
pub enum Mirror {
    Elem {
        id: u32,
        tag: String,
        attrs: Vec<(String, String)>,
        children: Vec<Mirror>,
    },
    Text {
        id: u32,
        text: String,
    },
}

fn attrs_of(properties: &std::collections::BTreeMap<String, NxValue>) -> Vec<(String, String)> {
    properties
        .iter()
        .filter(|(k, _)| k.as_str() != "content")
        .filter_map(|(k, v)| text_of(v).map(|t| (k.clone(), t)))
        .collect()
}

impl Mirror {
    pub fn id(&self) -> u32 {
        match self {
            Mirror::Elem { id, .. } | Mirror::Text { id, .. } => *id,
        }
    }

    pub fn build(value: &NxValue, w: &mut OpWriter) -> Mirror {
        match value {
            NxValue::Record {
                type_name,
                properties,
            } => {
                let id = w.new_id();
                let tag = type_name.clone().unwrap_or_else(|| "div".into());
                let t = w.string(&tag);
                w.op(&[ELEM, id, t]);
                let attrs = attrs_of(properties);
                for (k, v) in &attrs {
                    let (k, v) = (w.string(k), w.string(v));
                    w.op(&[ATTR, id, k, v]);
                }
                let mut items = Vec::new();
                content_items(properties.get("content"), &mut items);
                let children: Vec<Mirror> = items
                    .iter()
                    .map(|item| {
                        let child = Mirror::build(item, w);
                        w.append(id, child.id());
                        child
                    })
                    .collect();
                Mirror::Elem {
                    id,
                    tag,
                    attrs,
                    children,
                }
            }
            other => {
                let id = w.new_id();
                let text = text_of(other).unwrap_or_default();
                let s = w.string(&text);
                w.op(&[TEXT, id, s]);
                Mirror::Text { id, text }
            }
        }
    }

    pub fn diff(&mut self, value: &NxValue, w: &mut OpWriter, parent: u32) {
        match (&mut *self, value) {
            (
                Mirror::Elem {
                    id,
                    tag,
                    attrs,
                    children,
                },
                NxValue::Record {
                    type_name: Some(new_tag),
                    properties,
                },
            ) if tag == new_tag => {
                let id = *id;
                let new_attrs = attrs_of(properties);
                for (k, v) in &new_attrs {
                    if attrs.iter().find(|(ok, _)| ok == k).map(|(_, ov)| ov) != Some(v) {
                        let (k, v) = (w.string(k), w.string(v));
                        w.op(&[ATTR, id, k, v]);
                    }
                }
                for (k, _) in attrs.iter() {
                    if !new_attrs.iter().any(|(nk, _)| nk == k) {
                        let k = w.string(k);
                        w.op(&[DEL_ATTR, id, k]);
                    }
                }
                *attrs = new_attrs;
                let mut items = Vec::new();
                content_items(properties.get("content"), &mut items);
                let common = children.len().min(items.len());
                for (child, item) in children.iter_mut().zip(items.iter().copied()) {
                    child.diff(item, w, id);
                }
                for removed in children.drain(common..) {
                    w.op(&[REMOVE, removed.id()]);
                }
                for item in items[common..].iter().copied() {
                    let child = Mirror::build(item, w);
                    w.append(id, child.id());
                    children.push(child);
                }
            }
            (Mirror::Text { id, text }, new) if !matches!(new, NxValue::Record { .. }) => {
                let new_text = text_of(new).unwrap_or_default();
                if *text != new_text {
                    let s = w.string(&new_text);
                    w.op(&[SET_TEXT, *id, s]);
                    *text = new_text;
                }
            }
            (old, new) => {
                let built = Mirror::build(new, w);
                w.op(&[REPLACE, old.id(), built.id()]);
                let _ = parent;
                *old = built;
            }
        }
    }
}

struct RowNode {
    base: u32,
    id: i64,
    version: u32,
    label: String,
}

/// A stand-in for a runtime that keeps static structure as templates and knows which holes
/// changed. It reads the same data and writes the same kind of stream.
#[derive(Default)]
pub struct TemplateCore {
    started: bool,
    tbody: u32,
    row_template: u32,
    rows: Vec<RowNode>,
    structure: u32,
    selected: i64,
}

impl TemplateCore {
    fn elem(w: &mut OpWriter, tag: &str, class: Option<&str>) -> u32 {
        let id = w.new_id();
        let t = w.string(tag);
        w.op(&[ELEM, id, t]);
        if let Some(class) = class {
            let (k, v) = (w.string("class"), w.string(class));
            w.op(&[ATTR, id, k, v]);
        }
        id
    }

    fn start(&mut self, w: &mut OpWriter, root_parent: u32) {
        // The page: one static template, instantiated once.
        let container = Self::elem(w, "div", Some("container"));
        let jumbotron = Self::elem(w, "div", Some("jumbotron"));
        let row = Self::elem(w, "div", Some("row"));
        let col = Self::elem(w, "div", Some("col-md-6"));
        let h1 = Self::elem(w, "h1", None);
        let title = w.new_id();
        let s = w.string("NX rows");
        w.op(&[TEXT, title, s]);
        w.append(h1, title);
        w.append(col, h1);
        w.append(row, col);
        w.append(jumbotron, row);
        w.append(container, jumbotron);
        let table = Self::elem(
            w,
            "table",
            Some("table table-hover table-striped test-data"),
        );
        let tbody = Self::elem(w, "tbody", None);
        w.append(table, tbody);
        w.append(container, table);
        w.append(root_parent, container);
        self.tbody = tbody;

        // The row: a template with three holes (the row, for its class; the id; the label).
        let tr = Self::elem(w, "tr", None);
        let td1 = Self::elem(w, "td", Some("col-md-1"));
        let id_text = w.new_id();
        let empty = w.string("");
        w.op(&[TEXT, id_text, empty]);
        w.append(td1, id_text);
        let td2 = Self::elem(w, "td", Some("col-md-4"));
        let a = Self::elem(w, "a", Some("lbl"));
        let label_text = w.new_id();
        w.op(&[TEXT, label_text, empty]);
        w.append(a, label_text);
        w.append(td2, a);
        let td3 = Self::elem(w, "td", Some("col-md-1"));
        let a2 = Self::elem(w, "a", Some("remove"));
        let span = Self::elem(w, "span", Some("glyphicon glyphicon-remove"));
        w.append(a2, span);
        w.append(td3, a2);
        let td4 = Self::elem(w, "td", Some("col-md-6"));
        for td in [td1, td2, td3, td4] {
            w.append(tr, td);
        }
        self.row_template = 1;
        w.op(&[TEMPLATE, self.row_template, tr, 2, id_text, label_text]);
        self.started = true;
    }

    /// Writes the page and the row template; returns the tbody's id and the template's.
    pub fn start_public(&mut self, w: &mut OpWriter, root_parent: u32) -> (u32, u32) {
        self.start(w, root_parent);
        (self.tbody, self.row_template)
    }

    fn create_row(&mut self, w: &mut OpWriter, id: i64, label: &str, version: u32) -> RowNode {
        let base = w.reserve_ids(3);
        w.op(&[CLONE, base, self.row_template]);
        let s = w.string(&id.to_string());
        w.op(&[SET_TEXT, base + 1, s]);
        let s = w.string(label);
        w.op(&[SET_TEXT, base + 2, s]);
        RowNode {
            base,
            id,
            version,
            label: label.to_string(),
        }
    }

    pub fn sync(&mut self, data: &Rows, w: &mut OpWriter, root_parent: u32) {
        if !self.started {
            self.start(w, root_parent);
        }
        if data.structure != self.structure {
            self.structure = data.structure;
            let same_prefix = self.rows.len() <= data.rows.len()
                && self.rows.iter().zip(&data.rows).all(|(n, r)| n.id == r.id);
            if data.rows.is_empty() {
                w.op(&[CLEAR, self.tbody]);
                self.rows.clear();
            } else if same_prefix {
                for row in &data.rows[self.rows.len()..] {
                    let node = self.create_row(w, row.id, &row.label, row.version);
                    w.append(self.tbody, node.base);
                    self.rows.push(node);
                }
            } else if self.rows.len() == data.rows.len() {
                // Keyed moves: put each displaced row before the node that follows its new place.
                let moved: Vec<usize> = (0..data.rows.len())
                    .filter(|&i| self.rows[i].id != data.rows[i].id)
                    .collect();
                if moved.len() <= 2 && moved.len() == 2 {
                    let (i, j) = (moved[0], moved[1]);
                    let after_j = self.rows.get(j + 1).map(|n| n.base);
                    let node_i = self.rows[i].base;
                    let node_j = self.rows[j].base;
                    let after_i = self.rows[i + 1].base;
                    w.op(&[INSERT_BEFORE, self.tbody, node_j, after_i]);
                    match after_j {
                        Some(next) => w.op(&[INSERT_BEFORE, self.tbody, node_i, next]),
                        None => w.op(&[APPEND, self.tbody, node_i]),
                    }
                    self.rows.swap(i, j);
                } else {
                    self.rebuild(data, w);
                }
            } else {
                self.rebuild(data, w);
            }
        }
        for (node, row) in self.rows.iter_mut().zip(&data.rows) {
            if node.version != row.version {
                node.version = row.version;
                node.label = row.label.clone();
                let s = w.string(&row.label);
                w.op(&[SET_TEXT, node.base + 2, s]);
            }
        }
        if data.selected != self.selected {
            let class = w.string("class");
            if let Some(old) = self.rows.iter().find(|n| n.id == self.selected) {
                w.op(&[DEL_ATTR, old.base, class]);
            }
            if let Some(new) = self.rows.iter().find(|n| n.id == data.selected) {
                let danger = w.string("danger");
                w.op(&[ATTR, new.base, class, danger]);
            }
            self.selected = data.selected;
        }
    }

    fn rebuild(&mut self, data: &Rows, w: &mut OpWriter) {
        w.op(&[CLEAR, self.tbody]);
        self.rows.clear();
        for row in &data.rows {
            let node = self.create_row(w, row.id, &row.label, row.version);
            w.append(self.tbody, node.base);
            self.rows.push(node);
        }
    }
}
