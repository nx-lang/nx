//! Inputs of the golden streams: the rows page's schema and values, positional diff cases,
//! hand-built batches and dispatch cases.

#![allow(dead_code)]

use std::collections::HashMap;

use nx_value::NxValue;
use nx_value_stream::dispatch::encode_dispatch;
use nx_value_stream::wire::{
    hole_kind, namespace, occurrence, op_code, tag, type_kind, value_kind, Batch, Direction,
    FieldEntry, Header, Hole, Op, StaticEntry, StringSection, TemplateEntry, Tnode, TypeEntry,
    Value, ESCAPE, FIELD_FLAG_CONTENT, NONE, SMALL_INT_MAX, SMALL_INT_MIN, TYPE_FLAG_UPDATE,
};
use nx_value_stream::{HostValue, Schema};
use serde_json::json;

pub struct DiffCase {
    pub name: &'static str,
    pub description: &'static str,
    /// The corpus program whose schema to use, or `None` for the rows page.
    pub program: Option<String>,
    pub values: Vec<NxValue>,
}

pub struct HandCase {
    pub name: &'static str,
    pub description: &'static str,
    pub batches: Vec<Batch>,
}

pub struct DispatchCase {
    pub name: &'static str,
    pub description: &'static str,
    pub epoch: u32,
    pub sequence: u32,
    pub dispatches: Vec<(u32, HostValue)>,
}

// ------------------------------------------------------------------------------- the rows page

/// The element shapes of the spike's rows page (`rows.nx`), one module.
pub fn rows_schema() -> Schema {
    let mut schema = Schema::new();
    let shapes = [
        ("div", vec!["class", "content"]),
        ("h1", vec!["content"]),
        ("table", vec!["class", "content"]),
        ("tbody", vec!["content"]),
        ("tr", vec!["class", "content"]),
        ("td", vec!["class", "content"]),
        ("a", vec!["class", "content"]),
        ("span", vec!["class"]),
        ("button", vec!["disabled", "content"]),
        ("svg", vec!["content"]),
    ];
    schema.add_module_shapes(
        "rows.nx",
        shapes
            .iter()
            .map(|(tag, names)| {
                (
                    tag.to_string(),
                    names.iter().map(|n| n.to_string()).collect(),
                )
            })
            .collect(),
    );
    schema
}

/// One row as `RowView` renders it.
pub fn row(id: i64, label: &str, selected: bool) -> serde_json::Value {
    json!({
        "$type": "tr",
        "class": if selected { "danger" } else { "" },
        "content": [
            { "$type": "td", "class": "col-md-1", "content": id },
            { "$type": "td", "class": "col-md-4", "content": { "$type": "a", "class": "lbl", "content": label } },
            { "$type": "td", "class": "col-md-1", "content": { "$type": "a", "class": "remove",
              "content": { "$type": "span", "class": "glyphicon glyphicon-remove" } } },
            { "$type": "td", "class": "col-md-6" }
        ]
    })
}

/// The rows page with these rows and selection.
pub fn rows_page(rows: &[(i64, &str)], selected: i64) -> NxValue {
    let rows: Vec<_> = rows
        .iter()
        .map(|(id, label)| row(*id, label, *id == selected))
        .collect();
    let mut tbody = json!({ "$type": "tbody" });
    match rows.len() {
        0 => {}
        1 => tbody["content"] = rows[0].clone(),
        _ => tbody["content"] = json!(rows),
    }
    let page = json!({
        "$type": "div",
        "class": "container",
        "content": [
            { "$type": "div", "class": "jumbotron", "content": { "$type": "div", "class": "row",
              "content": { "$type": "div", "class": "col-md-6", "content": { "$type": "h1", "content": "NX rows" } } } },
            { "$type": "table", "class": "table table-hover table-striped test-data", "content": tbody }
        ]
    });
    NxValue::from_json_str(&page.to_string()).unwrap()
}

fn value(json: serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).unwrap()
}

const LABELS: [&str; 6] = [
    "pretty red table",
    "large blue chair",
    "big green house",
    "small pink bbq",
    "tall brown desk",
    "short white car",
];

fn rows(n: usize) -> Vec<(i64, &'static str)> {
    (0..n)
        .map(|i| (i as i64 + 1, LABELS[i % LABELS.len()]))
        .collect()
}

pub fn diff_cases() -> Vec<DiffCase> {
    let five = rows(5);
    let mut updated: Vec<(i64, String)> = five.iter().map(|(i, l)| (*i, l.to_string())).collect();
    for (index, row) in updated.iter_mut().enumerate() {
        if index % 2 == 0 {
            row.1.push_str(" !!!");
        }
    }
    let updated: Vec<(i64, &str)> = updated.iter().map(|(i, l)| (*i, l.as_str())).collect();
    let mut swapped = five.clone();
    swapped.swap(1, 3);
    vec![
        DiffCase {
            name: "rows-create",
            description: "The rows page from no rows to five.",
            program: None,
            values: vec![rows_page(&[], 0), rows_page(&five, 0)],
        },
        DiffCase {
            name: "rows-select",
            description: "Selecting row 2, then row 4: one SET of the old row's class and one of the new row's.",
            program: None,
            values: vec![rows_page(&five, 0), rows_page(&five, 2), rows_page(&five, 4)],
        },
        DiffCase {
            name: "rows-update",
            description: "Every second label gains \" !!!\": one LIST_SET per label.",
            program: None,
            values: vec![rows_page(&five, 0), rows_page(&updated, 0)],
        },
        DiffCase {
            name: "rows-swap",
            description: "Rows 2 and 4 swapped: a positional diff sets their changed fields.",
            program: None,
            values: vec![rows_page(&five, 0), rows_page(&swapped, 0)],
        },
        DiffCase {
            name: "rows-append-clear",
            description: "Five rows, then six (one splice), then none (one splice and a FREE per row).",
            program: None,
            values: vec![rows_page(&five, 0), rows_page(&rows(6), 0), rows_page(&[], 0)],
        },
        DiffCase {
            name: "rows-reuse-ids",
            description: "A row removed, then one added in the next batch: the new nodes take the freed ids.",
            program: None,
            values: vec![rows_page(&rows(3), 0), rows_page(&rows(2), 0), rows_page(&rows(3), 0)],
        },
        DiffCase {
            name: "root-changes",
            description: "Root values of each kind replaced by one another: ROOT each time.",
            program: None,
            values: vec![
                value(json!("text")),
                value(json!(5)),
                value(json!([1.5, 2])),
                value(json!([])),
                value(json!({ "$type": "span", "class": "x" })),
                value(json!({ "$type": "div" })),
            ],
        },
        DiffCase {
            name: "open-record-node",
            description: "An untyped record holding an element is an open-record node, changed by SET_NAMED.",
            program: None,
            values: vec![
                value(json!({ "label": "a", "child": { "$type": "span", "class": "x" } })),
                value(json!({ "label": "b", "child": { "$type": "span", "class": "y" }, "extra": true })),
                value(json!({ "child": { "$type": "span", "class": "y" } })),
            ],
        },
        DiffCase {
            name: "svg-namespace",
            description: "An a inside svg and an a inside div are two element types.",
            program: None,
            values: vec![
                value(json!({ "$type": "div", "content": [
                    { "$type": "svg", "content": { "$type": "a", "class": "s" } },
                    { "$type": "a", "class": "h" }
                ] })),
                value(json!({ "$type": "div", "content": [
                    { "$type": "svg", "content": { "$type": "a", "class": "s2" } },
                    { "$type": "a", "class": "h" }
                ] })),
            ],
        },
        DiffCase {
            name: "type-extension",
            description: "A property the shapes do not list extends the element type in the next batch.",
            program: None,
            values: vec![
                value(json!({ "$type": "td", "class": "a" })),
                value(json!({ "$type": "td", "class": "a", "colspan": 2 })),
            ],
        },
        DiffCase {
            name: "components-root",
            description: "The components program's root: a prop changed, a child label changed, then a child added.",
            program: Some("components".to_string()),
            values: vec![
                value(json!({ "$type": "Stack", "Spacing": 8, "Children": [
                    { "$type": "Label", "FontSize": 14, "Text": "a" },
                    { "$type": "Greeting", "name": "Ada" } ] })),
                value(json!({ "$type": "Stack", "Spacing": 4, "Children": [
                    { "$type": "Label", "FontSize": 14, "Text": "b" },
                    { "$type": "Greeting", "name": "Ada" } ] })),
                value(json!({ "$type": "Stack", "Spacing": 4, "Children": [
                    { "$type": "Label", "FontSize": 14, "Text": "b" },
                    { "$type": "Greeting", "name": "Ada" },
                    { "$type": "Label", "FontSize": 20, "Text": "c" } ] })),
            ],
        },
    ]
}

// ------------------------------------------------------------------------------- hand-built

/// A session's string table, for writing batches by hand.
#[derive(Default)]
pub struct Strings {
    ids: HashMap<String, u32>,
    next: u32,
    batch_first: u32,
    batch: Vec<String>,
}

impl Strings {
    pub fn id(&mut self, s: &str) -> u32 {
        if let Some(id) = self.ids.get(s) {
            return *id;
        }
        let id = self.next;
        self.next += 1;
        self.ids.insert(s.to_string(), id);
        self.batch.push(s.to_string());
        id
    }

    pub fn str(&mut self, s: &str) -> Value {
        Value::Str(self.id(s))
    }

    /// The new strings since the last call.
    pub fn take(&mut self) -> StringSection {
        let section = if self.batch.is_empty() {
            StringSection::empty()
        } else {
            StringSection {
                first_id: self.batch_first,
                strings: std::mem::take(&mut self.batch),
            }
        };
        self.batch_first = self.next;
        section
    }

    /// Forgets a string's id, as a free does, so a later use gets a new id.
    pub fn forget(&mut self, s: &str) {
        self.ids.remove(s);
    }
}

pub fn header(epoch: u32, sequence: u32, reset: bool) -> Header {
    Header {
        reset,
        direction: Direction::Producer,
        epoch,
        sequence,
    }
}

/// A batch whose new strings are those `strings` met while its operands were built.
pub fn batch(
    header: Header,
    types: Vec<TypeEntry>,
    templates: Vec<TemplateEntry>,
    ops: Vec<Op>,
    frees: Vec<(u32, u32)>,
    strings: &mut Strings,
) -> Batch {
    Batch {
        header,
        strings: strings.take(),
        types,
        templates,
        ops,
        frees,
    }
}

pub fn element(strings: &mut Strings, id: u32, ns: u32, tag: &str, fields: &[&str]) -> TypeEntry {
    let name = strings.id(tag);
    TypeEntry {
        id,
        kind: type_kind::ELEMENT,
        flags: 0,
        module: None,
        name,
        ns,
        union: None,
        case: None,
        fields: fields
            .iter()
            .map(|f| FieldEntry {
                name: strings.id(f),
                value_kind: value_kind::ANY,
                occurrence: if *f == "content" {
                    occurrence::ZERO_OR_MORE
                } else {
                    occurrence::ONE
                },
                flags: if *f == "content" {
                    FIELD_FLAG_CONTENT
                } else {
                    0
                },
                action_type: None,
            })
            .collect(),
        cases: Vec::new(),
    }
}

pub fn field(strings: &mut Strings, name: &str, kind: u32, occ: u32) -> FieldEntry {
    FieldEntry {
        name: strings.id(name),
        value_kind: kind,
        occurrence: occ,
        flags: 0,
        action_type: None,
    }
}

pub fn declared(
    strings: &mut Strings,
    id: u32,
    kind: u32,
    name: &str,
    fields: Vec<FieldEntry>,
) -> TypeEntry {
    let module = strings.id("hand.nx");
    let name = strings.id(name);
    TypeEntry {
        id,
        kind,
        flags: 0,
        module: Some(module),
        name,
        ns: namespace::HTML,
        union: None,
        case: None,
        fields,
        cases: Vec::new(),
    }
}

fn tnode(
    ty: u32,
    addressable: bool,
    parent: Option<u32>,
    field: Option<u32>,
    position: Option<u32>,
    statics: Vec<StaticEntry>,
) -> Tnode {
    Tnode {
        ty,
        addressable,
        parent,
        field,
        position,
        statics,
    }
}

fn stat(field: u32, position: Option<u32>, value: Value) -> StaticEntry {
    StaticEntry {
        field,
        position,
        value,
    }
}

/// The `RowView` template: a `tr` with holes for its class, the id cell's text and the label's
/// text. Types: `0` tr, `1` td, `2` a, `3` span, each `[class, content]` but span `[class]`.
pub fn row_view_template(strings: &mut Strings) -> TemplateEntry {
    let (class, content) = (0, 1);
    TemplateEntry {
        id: 0,
        tnodes: vec![
            tnode(0, true, None, None, None, vec![]),
            tnode(
                1,
                true,
                Some(0),
                Some(content),
                Some(0),
                vec![stat(class, None, strings.str("col-md-1"))],
            ),
            tnode(
                1,
                false,
                Some(0),
                Some(content),
                Some(1),
                vec![stat(class, None, strings.str("col-md-4"))],
            ),
            tnode(
                2,
                true,
                Some(2),
                Some(content),
                Some(0),
                vec![stat(class, None, strings.str("lbl"))],
            ),
            tnode(
                1,
                false,
                Some(0),
                Some(content),
                Some(2),
                vec![stat(class, None, strings.str("col-md-1"))],
            ),
            tnode(
                2,
                false,
                Some(4),
                Some(content),
                Some(0),
                vec![stat(class, None, strings.str("remove"))],
            ),
            tnode(
                3,
                false,
                Some(5),
                Some(content),
                Some(0),
                vec![stat(class, None, strings.str("glyphicon glyphicon-remove"))],
            ),
            tnode(
                1,
                false,
                Some(0),
                Some(content),
                Some(3),
                vec![stat(class, None, strings.str("col-md-6"))],
            ),
        ],
        holes: vec![
            Hole {
                tnode: 0,
                field: class,
                position: None,
                kind: hole_kind::VALUE,
            },
            Hole {
                tnode: 1,
                field: content,
                position: Some(0),
                kind: hole_kind::ITEMS,
            },
            Hole {
                tnode: 3,
                field: content,
                position: Some(0),
                kind: hole_kind::ITEMS,
            },
        ],
    }
}

fn instance_rows() -> HandCase {
    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "tr", &["class", "content"]),
        element(&mut s, 1, namespace::HTML, "td", &["class", "content"]),
        element(&mut s, 2, namespace::HTML, "a", &["class", "content"]),
        element(&mut s, 3, namespace::HTML, "span", &["class"]),
        element(&mut s, 4, namespace::HTML, "tbody", &["content"]),
    ];
    let template = row_view_template(&mut s);
    let empty = s.str("");
    let ops = vec![
        Op::Instance {
            base: 0,
            template: 0,
            values: vec![empty.clone(), Value::Int(1), s.str("pretty red table")],
        },
        Op::Instance {
            base: 3,
            template: 0,
            values: vec![empty.clone(), Value::Int(2), s.str("large blue chair")],
        },
        Op::Instance {
            base: 6,
            template: 0,
            values: vec![empty.clone(), Value::Int(3), s.str("big green house")],
        },
        Op::Create {
            node: 9,
            ty: Some(4),
            fields: vec![(
                0,
                Value::List(vec![Value::Node(0), Value::Node(3), Value::Node(6)]),
            )],
        },
        Op::Root(Value::Node(9)),
    ];
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![template],
        ops,
        vec![],
        &mut s,
    );
    // Swap rows 0 and 2 with two moves, and select the new first row.
    let danger = s.str("danger");
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            Op::ListMove {
                node: 9,
                field: 0,
                from: 2,
                to: 0,
            },
            Op::ListMove {
                node: 9,
                field: 0,
                from: 1,
                to: 2,
            },
            Op::Set {
                node: 6,
                field: 0,
                value: danger,
            },
            Op::ListSet {
                node: 7,
                field: 1,
                position: 0,
                value: Value::Int(30),
            },
        ],
        vec![],
        &mut s,
    );
    // Remove the middle row, free it, and the next batch's row takes its ids.
    let b2 = batch(
        header(0, 2, false),
        vec![],
        vec![],
        vec![
            Op::ListSplice {
                node: 9,
                field: 0,
                position: 1,
                remove: 1,
                values: vec![],
            },
            Op::Free(3),
        ],
        vec![],
        &mut s,
    );
    let b3 = batch(
        header(0, 3, false),
        vec![],
        vec![],
        vec![
            Op::Instance {
                base: 3,
                template: 0,
                values: vec![Value::Absent, Value::Int(4), s.str("small pink bbq")],
            },
            Op::ListSplice {
                node: 9,
                field: 0,
                position: 2,
                remove: 0,
                values: vec![Value::Node(3)],
            },
        ],
        vec![],
        &mut s,
    );
    HandCase {
        name: "instance-rows",
        description: "RowView rows built with INSTANCE (3 ids a row), reordered with LIST_MOVE, one removed and its ids reused, and a row whose class hole is absent.",
        batches: vec![b0, b1, b2, b3],
    }
}

fn open_records() -> HandCase {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "span", &["class"])];
    let class = s.str("x");
    // Names in UTF-8 order: "$type" < "a" < "z" < "é" < "😀".
    let inline = Value::Open(vec![
        (s.id("$type"), s.str("nx.int")),
        (s.id("a"), Value::Int(1)),
        (s.id("z"), Value::Bool(true)),
        (s.id("é"), s.str("accent")),
        (s.id("😀"), Value::Empty),
    ]);
    let ops = vec![
        Op::Create {
            node: 0,
            ty: Some(0),
            fields: vec![(0, class)],
        },
        Op::Create {
            node: 1,
            ty: None,
            fields: vec![(s.id("child"), Value::Node(0)), (s.id("data"), inline)],
        },
        Op::Root(Value::Node(1)),
    ];
    let b0 = batch(header(0, 0, false), types, vec![], ops, vec![], &mut s);
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            Op::SetNamed {
                node: 1,
                name: s.id("data"),
                value: Value::Absent,
            },
            Op::SetNamed {
                node: 1,
                name: s.id("label"),
                value: s.str("added"),
            },
        ],
        vec![],
        &mut s,
    );
    HandCase {
        name: "open-records",
        description: "An open-record node made by CREATE with type none, an inline open record with names in UTF-8 order and a $type entry, and SET_NAMED.",
        batches: vec![b0, b1],
    }
}

fn string_frees() -> HandCase {
    let mut s = Strings::default();
    let list = Value::List(vec![s.str("first"), s.str("second")]);
    let b0 = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(list)],
        vec![],
        &mut s,
    );
    // The root no longer uses strings 0 and 1, so the batch frees them after its ops.
    let third = s.str("third");
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![Op::Root(third)],
        vec![(0, 2)],
        &mut s,
    );
    // A string freed is never reused: "first" again takes a new id.
    s.forget("first");
    let again = s.str("first");
    let b2 = batch(
        header(0, 2, false),
        vec![],
        vec![],
        vec![Op::Root(Value::List(vec![again, Value::Str(2)]))],
        vec![],
        &mut s,
    );
    HandCase {
        name: "string-frees",
        description:
            "Strings freed after the ops that stop using them; a string sent again takes a new id.",
        batches: vec![b0, b1, b2],
    }
}

fn type_extension() -> HandCase {
    let mut s = Strings::default();
    let td = element(&mut s, 0, namespace::HTML, "td", &["class"]);
    let class = s.str("a");
    let b0 = batch(
        header(0, 0, false),
        vec![td],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, class)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let td = element(&mut s, 0, namespace::HTML, "td", &["class", "colspan"]);
    let b1 = batch(
        header(0, 1, false),
        vec![td],
        vec![],
        vec![Op::Set {
            node: 0,
            field: 1,
            value: Value::Int(2),
        }],
        vec![],
        &mut s,
    );
    HandCase {
        name: "type-extension",
        description: "The td type sent again with colspan appended, then set.",
        batches: vec![b0, b1],
    }
}

fn reset() -> HandCase {
    let mut s = Strings::default();
    let span = element(&mut s, 0, namespace::HTML, "span", &["class"]);
    let one = s.str("one");
    let b0 = batch(
        header(0, 0, false),
        vec![span],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, one)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let two = s.str("two");
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![Op::Set {
            node: 0,
            field: 0,
            value: two,
        }],
        vec![],
        &mut s,
    );
    // A reset drops every table: ids start at 0 again, in epoch 1.
    let mut s = Strings::default();
    let div = element(&mut s, 0, namespace::HTML, "div", &["content"]);
    let text = s.str("after reset");
    let b2 = batch(
        header(1, 0, true),
        vec![div],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, Value::List(vec![text]))],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let b3 = batch(
        header(1, 1, false),
        vec![],
        vec![],
        vec![Op::ListSet {
            node: 0,
            field: 0,
            position: 0,
            value: Value::Int(7),
        }],
        vec![],
        &mut s,
    );
    HandCase {
        name: "reset",
        description:
            "Two batches, then a reset in epoch 1 that starts the session over at sequence 0.",
        batches: vec![b0, b1, b2, b3],
    }
}

fn strings_unicode() -> HandCase {
    let mut s = Strings::default();
    let list = Value::List(vec![
        s.str("\u{FEFF}leading byte-order mark"),
        s.str("astral 😀 and 𝄞"),
        s.str(""),
        s.str("after \u{FEFF} inside"),
        s.str("ünïcödé"),
    ]);
    HandCase {
        name: "strings-unicode",
        description: "A leading U+FEFF, astral characters, an empty string and a U+FEFF inside a string, in one blob.",
        batches: vec![batch(header(0, 0, false), vec![], vec![], vec![Op::Root(list)], vec![], &mut s)],
    }
}

fn numbers() -> HandCase {
    let floats = [
        f64::NAN,
        -0.0,
        0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::from(0.1f32),
        f64::MIN_POSITIVE,
        1.0,
        9007199254740993.0,
    ];
    let mut items = vec![
        Value::Int(i64::MIN),
        Value::Int(i64::MAX),
        Value::Int(-1),
        Value::Int(0),
        Value::Int(9007199254740993),
        Value::Int(SMALL_INT_MIN),
        Value::Int(SMALL_INT_MAX),
        Value::Int(SMALL_INT_MIN - 1),
        Value::Int(SMALL_INT_MAX + 1),
        Value::Bool(true),
        Value::Bool(false),
    ];
    items.extend(floats.iter().map(|f| Value::float(*f)));
    HandCase {
        name: "numbers",
        description: "i64 edges, an int beyond 2^53, the small-int edges and the ints just past them, canonical NaN, -0.0, infinities, a widened float32 and bools.",
        batches: vec![batch(header(0, 0, false), vec![], vec![], vec![Op::Root(Value::List(items))], vec![], &mut Strings::default())],
    }
}

/// Node ids that do not fit in a packed cell's 28 bits, so `ROOT`'s node value and `FREE` escape.
fn escaped_ids() -> HandCase {
    let mut s = Strings::default();
    let high = ESCAPE + 1;
    let first = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![
            Op::Create {
                node: high,
                ty: None,
                fields: vec![],
            },
            Op::Root(Value::Node(high)),
        ],
        vec![],
        &mut s,
    );
    let tapped = declared(&mut s, 0, type_kind::RECORD, "Tapped", vec![]);
    let handler = Value::Handler {
        token: high,
        side: 0,
        action: 0,
    };
    let second = batch(
        header(0, 1, false),
        vec![tapped],
        vec![],
        vec![
            Op::Create {
                node: ESCAPE,
                ty: None,
                fields: vec![(s.id("a"), Value::Int(1)), (s.id("h"), handler)],
            },
            Op::Root(Value::Node(ESCAPE)),
            Op::Free(high),
        ],
        vec![],
        &mut s,
    );
    HandCase {
        name: "escaped-ids",
        description: "Node ids 0x0FFFFFFF and 0x10000000 and handler token 0x10000000, which do not fit in 28 bits: a node value, FREE and the handler's tag cell escape them.",
        batches: vec![first, second],
    }
}

fn schema_kinds() -> HandCase {
    let mut s = Strings::default();
    // 0: union ThemeMode = light | dark, 1: union LoadState = idle | failed { message }, 2: its
    // case type, 3: action Tapped, 4: external component Button, 5: update record, 6: Card record.
    let mut theme = declared(&mut s, 0, type_kind::UNION, "ThemeMode", vec![]);
    theme.cases = vec![s.id("light"), s.id("dark")];
    let mut load = declared(&mut s, 1, type_kind::UNION, "LoadState", vec![]);
    load.cases = vec![s.id("idle"), s.id("failed")];
    let message = field(&mut s, "message", value_kind::STRING, occurrence::ONE);
    let mut failed = declared(
        &mut s,
        2,
        type_kind::UNION_CASE,
        "LoadState.failed",
        vec![message],
    );
    failed.union = Some(1);
    failed.case = Some(1);
    let tapped = declared(&mut s, 3, type_kind::RECORD, "Tapped", vec![]);
    let label = field(&mut s, "label", value_kind::STRING, occurrence::ONE);
    let mode = field(&mut s, "mode", value_kind::CASE, occurrence::OPTIONAL);
    let mut on_tapped = field(
        &mut s,
        "onTapped",
        value_kind::HANDLER,
        occurrence::OPTIONAL,
    );
    on_tapped.action_type = Some(3);
    let render = field(&mut s, "render", value_kind::FUNCTION, occurrence::OPTIONAL);
    let tags = field(&mut s, "tags", value_kind::STRING, occurrence::ZERO_OR_MORE);
    let button = declared(
        &mut s,
        4,
        type_kind::EXTERNAL_COMPONENT,
        "Button",
        vec![label, mode, on_tapped, render, tags],
    );
    let note = field(&mut s, "note", value_kind::STRING, occurrence::OPTIONAL);
    let count = field(&mut s, "count", value_kind::INT, occurrence::OPTIONAL);
    let mut update = declared(
        &mut s,
        5,
        type_kind::RECORD,
        "State.Update",
        vec![note, count],
    );
    update.flags = TYPE_FLAG_UPDATE;
    let state = field(&mut s, "state", value_kind::ANY, occurrence::ONE);
    let patch = field(&mut s, "patch", value_kind::RECORD, occurrence::ONE);
    let one = field(&mut s, "one", value_kind::STRING, occurrence::OPTIONAL);
    let card = declared(
        &mut s,
        6,
        type_kind::RECORD,
        "Card",
        vec![state, patch, one],
    );
    let types = vec![theme, load, failed, tapped, button, update, card];
    let failed_value = Value::Record {
        ty: 2,
        fields: vec![(0, s.str("timeout"))],
    };
    let patch_value = Value::Record {
        ty: 5,
        fields: vec![(0, Value::Empty), (1, Value::Int(3))],
    };
    let ops = vec![
        Op::Create {
            node: 0,
            ty: Some(4),
            fields: vec![
                (0, s.str("Add")),
                (1, Value::Case { ty: 0, index: 1 }),
                (
                    2,
                    Value::Handler {
                        token: 0,
                        side: 0,
                        action: 3,
                    },
                ),
                (
                    3,
                    Value::Function {
                        module: s.id("hand.nx"),
                        name: s.id("renderRow"),
                    },
                ),
                (4, Value::List(vec![s.str("one")])),
            ],
        },
        Op::Create {
            node: 1,
            ty: Some(6),
            fields: vec![
                (0, failed_value),
                (1, patch_value),
                (2, Value::List(vec![s.str("single")])),
            ],
        },
        Op::Root(Value::List(vec![Value::Node(0), Value::Node(1)])),
    ];
    let b0 = batch(header(0, 0, false), types, vec![], ops, vec![], &mut s);
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            Op::Set {
                node: 0,
                field: 2,
                value: Value::Handler {
                    token: 1,
                    side: 0,
                    action: 3,
                },
            },
            Op::Set {
                node: 0,
                field: 1,
                value: Value::Absent,
            },
        ],
        vec![],
        &mut s,
    );
    HandCase {
        name: "schema-kinds",
        description: "A constant case, a union case record, a handler and a function on an external component, an update record whose empty field reads back as null, and one-item lists on * and ? fields.",
        batches: vec![b0, b1],
    }
}

fn namespaces() -> HandCase {
    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "div", &["content"]),
        element(&mut s, 1, namespace::SVG, "svg", &["content"]),
        element(&mut s, 2, namespace::SVG, "a", &["href"]),
        element(&mut s, 3, namespace::HTML, "a", &["href"]),
        element(&mut s, 4, namespace::MATHML, "math", &[]),
    ];
    let ops = vec![
        Op::Create {
            node: 0,
            ty: Some(2),
            fields: vec![(0, s.str("#svg"))],
        },
        Op::Create {
            node: 1,
            ty: Some(1),
            fields: vec![(0, Value::List(vec![Value::Node(0)]))],
        },
        Op::Create {
            node: 2,
            ty: Some(3),
            fields: vec![(0, s.str("#html"))],
        },
        Op::Create {
            node: 3,
            ty: Some(4),
            fields: vec![],
        },
        Op::Create {
            node: 4,
            ty: Some(0),
            fields: vec![(
                0,
                Value::List(vec![Value::Node(1), Value::Node(2), Value::Node(3)]),
            )],
        },
        Op::Root(Value::Node(4)),
    ];
    HandCase {
        name: "namespaces",
        description: "An SVG a and an HTML a are two types; a math element is MathML.",
        batches: vec![batch(
            header(0, 0, false),
            types,
            vec![],
            ops,
            vec![],
            &mut s,
        )],
    }
}

fn open_record_proto_name() -> HandCase {
    let mut s = Strings::default();
    // `__proto__` is an ordinary name: a JavaScript host must not treat it as the prototype.
    let inline = Value::Open(vec![(s.id("__proto__"), Value::Int(1))]);
    let b0 = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: None,
                fields: vec![(s.id("__proto__"), s.str("node")), (s.id("data"), inline)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    HandCase {
        name: "open-record-proto-name",
        description: "An open-record node and an inline open record with an entry named __proto__.",
        batches: vec![b0],
    }
}

/// The types of a templated list: `0` the external component `List` with `[ItemsSource,
/// ItemTemplate]`, `1` span with `[class]`, `2` div with `[content]` and `3` the record `Row` with
/// `[label]`.
fn list_types(s: &mut Strings) -> Vec<TypeEntry> {
    let items = field(s, "ItemsSource", value_kind::ANY, occurrence::ZERO_OR_MORE);
    let template = field(
        s,
        "ItemTemplate",
        value_kind::FUNCTION,
        occurrence::OPTIONAL,
    );
    let list = declared(
        s,
        0,
        type_kind::EXTERNAL_COMPONENT,
        "List",
        vec![items, template],
    );
    let span = element(s, 1, namespace::HTML, "span", &["class"]);
    let div = element(s, 2, namespace::HTML, "div", &["content"]);
    let label = field(s, "label", value_kind::STRING, occurrence::ONE);
    let row = declared(s, 3, type_kind::RECORD, "Row", vec![label]);
    vec![list, span, div, row]
}

/// The ops that create a `List` as node `0` over three strings.
fn list_node(s: &mut Strings) -> Op {
    let items = Value::List(vec![s.str("a"), s.str("b"), s.str("c")]);
    let template = Value::Function {
        module: s.id("hand.nx"),
        name: s.id("RowView"),
    };
    Op::Create {
        node: 0,
        ty: Some(0),
        fields: vec![(0, items), (1, template)],
    }
}

fn span_node(s: &mut Strings, node: u32, class: &str) -> Op {
    Op::Create {
        node,
        ty: Some(1),
        fields: vec![(0, s.str(class))],
    }
}

/// A page whose root is a `List`, node `0`.
fn list_page(s: &mut Strings) -> Batch {
    let types = list_types(s);
    let list = list_node(s);
    batch(
        header(0, 0, false),
        types,
        vec![],
        vec![list, Op::Root(Value::Node(0))],
        vec![],
        s,
    )
}

/// The batch that realizes item `0` of the list page at index `0`, with node `1` as its content.
fn list_item(s: &mut Strings, sequence: u32) -> Batch {
    let span = span_node(s, 1, "a");
    batch(
        header(0, sequence, false),
        vec![],
        vec![],
        vec![
            span,
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 0,
                index: 0,
                value: Value::Node(1),
            },
        ],
        vec![],
        s,
    )
}

fn realized_items() -> HandCase {
    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    // Two items are realized, for indexes 0 and 2: the list's value does not change.
    let first = span_node(&mut s, 1, "a");
    let third = span_node(&mut s, 2, "c");
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            first,
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 0,
                index: 0,
                value: Value::Node(1),
            },
            third,
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 1,
                index: 2,
                value: Value::Node(2),
            },
        ],
        vec![],
        &mut s,
    );
    // Item 0's content is replaced, and item 1 moves to index 1.
    let again = span_node(&mut s, 3, "A");
    let b2 = batch(
        header(0, 2, false),
        vec![],
        vec![],
        vec![
            again,
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 0,
                index: 0,
                value: Value::Node(3),
            },
            Op::ItemIndex { item: 1, index: 1 },
            Op::Free(1),
        ],
        vec![],
        &mut s,
    );
    // Item 0 is released, which detaches its content.
    let b3 = batch(
        header(0, 3, false),
        vec![],
        vec![],
        vec![Op::ItemRelease(0), Op::Free(3)],
        vec![],
        &mut s,
    );
    // The released id is realized again, and an item's content may be inline or empty.
    let reused = span_node(&mut s, 1, "a2");
    let text = s.str("text");
    let b4 = batch(
        header(0, 4, false),
        vec![],
        vec![],
        vec![
            reused,
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 0,
                index: 0,
                value: Value::Node(1),
            },
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 2,
                index: 1,
                value: Value::Empty,
            },
            Op::ItemRealize {
                node: 0,
                field: 1,
                item: 3,
                index: 2,
                value: text,
            },
        ],
        vec![],
        &mut s,
    );
    // A reset releases every item: the new session's list has none.
    let mut s = Strings::default();
    let types = list_types(&mut s);
    let list = list_node(&mut s);
    let b5 = batch(
        header(1, 0, true),
        types,
        vec![],
        vec![list, Op::Root(Value::Node(0))],
        vec![],
        &mut s,
    );
    HandCase {
        name: "realized-items",
        description: "Items of a list realized, replaced, re-indexed and released, a released id \
                      realized again, inline and empty content, and a reset with items realized.",
        batches: vec![b0, b1, b2, b3, b4, b5],
    }
}

pub fn hand_cases() -> Vec<HandCase> {
    vec![
        instance_rows(),
        open_records(),
        open_record_proto_name(),
        string_frees(),
        type_extension(),
        reset(),
        strings_unicode(),
        numbers(),
        escaped_ids(),
        schema_kinds(),
        namespaces(),
        realized_items(),
    ]
}

// ------------------------------------------------------------------------------- dispatch

pub fn dispatch_cases() -> Vec<DispatchCase> {
    vec![
        DispatchCase {
            name: "tapped",
            description: "Tapped { } for token 0: no strings, so the string section is none and 0.",
            epoch: 0,
            sequence: 0,
            dispatches: vec![(
                0,
                HostValue::Record {
                    ty: 3,
                    fields: vec![],
                },
            )],
        },
        DispatchCase {
            name: "text-input",
            description:
                "Two dispatches with batch-local strings, one reused, in epoch 1 at sequence 4.",
            epoch: 1,
            sequence: 4,
            dispatches: vec![
                (
                    7,
                    HostValue::Record {
                        ty: 2,
                        fields: vec![(0, HostValue::Str("héllo 😀".into()))],
                    },
                ),
                (
                    9,
                    HostValue::Open(vec![
                        ("value".into(), HostValue::Str("héllo 😀".into())),
                        ("key".into(), HostValue::Str("\u{FEFF}Enter".into())),
                    ]),
                ),
            ],
        },
        DispatchCase {
            name: "values",
            description:
                "Every value a dispatch may hold: ints, floats, a case, a list and the empty value.",
            epoch: 0,
            sequence: 1,
            dispatches: vec![(
                3,
                HostValue::Record {
                    ty: 5,
                    fields: vec![
                        (0, HostValue::Int(i64::MIN)),
                        (1, HostValue::Float(-0.0)),
                        (2, HostValue::Float(f64::NAN)),
                        (3, HostValue::Case { ty: 0, index: 1 }),
                        (
                            4,
                            HostValue::List(vec![HostValue::Bool(true), HostValue::Int(2)]),
                        ),
                        (5, HostValue::Empty),
                    ],
                },
            )],
        },
        DispatchCase {
            name: "escaped-token",
            description: "A dispatch for token 0x10000000, which does not fit in the op word's 28 bits, so it escapes.",
            epoch: 0,
            sequence: 0,
            dispatches: vec![(
                ESCAPE + 1,
                HostValue::Record {
                    ty: 3,
                    fields: vec![],
                },
            )],
        },
    ]
}

// ------------------------------------------------------------------------------- refused

/// What kind of refusal a refused golden expects: `decode_batch` refuses a structural one, and
/// the mirror refuses a semantic one that decodes.
pub const STRUCTURAL: &str = "structural";
pub const SEMANTIC: &str = "semantic";

/// A batch both mirrors must refuse, after a prefix of batches they apply.
pub struct RefusedCase {
    pub name: &'static str,
    pub description: &'static str,
    pub kind: &'static str,
    pub prefix: Vec<Batch>,
    pub refused: Vec<u8>,
}

fn set_cell(bytes: &mut [u8], cell: usize, value: u32) {
    bytes[cell * 4..cell * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn cell_at(bytes: &[u8], cell: usize) -> u32 {
    u32::from_le_bytes(bytes[cell * 4..cell * 4 + 4].try_into().unwrap())
}

/// A one-span page: type `0` span with `[class]`, node `0` as the root.
fn span_page(s: &mut Strings) -> Batch {
    let span = element(s, 0, namespace::HTML, "span", &["class"]);
    let class = s.str("a");
    batch(
        header(0, 0, false),
        vec![span],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, class)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        s,
    )
}

/// A div holding a span: types `0` span `[class]` and `1` div `[content]`, nodes `0` span and
/// `1` div, the root.
fn div_page(s: &mut Strings) -> Batch {
    let span = element(s, 0, namespace::HTML, "span", &["class"]);
    let div = element(s, 1, namespace::HTML, "div", &["content"]);
    batch(
        header(0, 0, false),
        vec![span, div],
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Create {
                node: 1,
                ty: Some(1),
                fields: vec![(0, Value::List(vec![Value::Node(0)]))],
            },
            Op::Root(Value::Node(1)),
        ],
        vec![],
        s,
    )
}

fn ops_batch(s: &mut Strings, epoch: u32, sequence: u32, ops: Vec<Op>) -> Vec<u8> {
    batch(
        header(epoch, sequence, false),
        vec![],
        vec![],
        ops,
        vec![],
        s,
    )
    .encode()
}

fn structural(name: &'static str, description: &'static str, refused: Vec<u8>) -> RefusedCase {
    RefusedCase {
        name,
        description,
        kind: STRUCTURAL,
        prefix: vec![],
        refused,
    }
}

fn root_batch(value: Value, s: &mut Strings) -> Vec<u8> {
    batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(value)],
        vec![],
        s,
    )
    .encode()
}

fn structural_cases() -> Vec<RefusedCase> {
    let mut out = Vec::new();
    let mut s = Strings::default();
    let two = Value::List(vec![s.str("a"), s.str("b")]);
    let good = root_batch(two, &mut s);
    // Cells: the header (0-6), first id (7), count (8), blob length (9), end offsets (10, 11).
    let mut bytes = good.clone();
    set_cell(&mut bytes, 10, 100);
    out.push(structural(
        "string-end-past-blob",
        "A string end offset past the blob's UTF-16 length, before a last offset that matches.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 7, NONE - 1);
    out.push(structural(
        "string-ids-past-id-space",
        "Two new strings from first id 0xFFFFFFFE, which run past the id space.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 10, 2);
    set_cell(&mut bytes, 11, 1);
    out.push(structural(
        "string-ends-decrease",
        "String end offsets that decrease.",
        bytes,
    ));
    let mut bytes = good.clone();
    // The blob "ab" is the low two bytes of cell 12.
    bytes[48] = 0xFF;
    out.push(structural(
        "string-blob-invalid-utf8",
        "A string blob that is not valid UTF-8.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 0, 0);
    out.push(structural(
        "bad-magic",
        "A header whose magic is not NXCS.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 1, 1);
    out.push(structural("bad-version", "A header with version 1.", bytes));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 2, 2);
    out.push(structural(
        "reserved-flag",
        "A reserved flag bit set.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 3, 2);
    out.push(structural(
        "bad-direction",
        "A direction that is neither 0 nor 1.",
        bytes,
    ));
    let mut bytes = good.clone();
    set_cell(&mut bytes, 6, (good.len() / 4) as u32 + 1);
    out.push(structural(
        "cell-count-mismatch",
        "A header whose cell count is not the batch's.",
        bytes,
    ));
    let mut bytes = good.clone();
    bytes.truncate(bytes.len() - 4);
    set_cell(&mut bytes, 6, (good.len() / 4) as u32 - 1);
    out.push(structural(
        "truncated",
        "A batch cut short inside its free section, its header's cell count matching.",
        bytes,
    ));
    let mut s = Strings::default();
    let mut reset = batch(
        header(0, 1, true),
        vec![],
        vec![],
        vec![Op::Root(Value::Int(1))],
        vec![],
        &mut s,
    )
    .encode();
    set_cell(&mut reset, 5, 1);
    out.push(structural(
        "reset-with-sequence",
        "A reset batch whose sequence is not 0.",
        reset,
    ));
    let mut s = Strings::default();
    let mut bytes = root_batch(Value::Int(1), &mut s);
    // The ops follow the header (7), the empty string section (2), types (1) and templates (1).
    assert_eq!(u32::from_le_bytes(bytes[44..48].try_into().unwrap()), 1);
    // Op code 14 is reserved.
    set_cell(&mut bytes, 12, 14);
    out.push(structural(
        "unknown-op-code",
        "An op word whose op code does not exist.",
        bytes,
    ));
    let mut s = Strings::default();
    let mut bytes = root_batch(Value::Int(1), &mut s);
    // Tag 14 is reserved.
    set_cell(&mut bytes, 13, 14);
    out.push(structural(
        "unknown-value-tag",
        "A value tag that does not exist.",
        bytes,
    ));
    let mut s = Strings::default();
    let mut bytes = root_batch(Value::Int(1), &mut s);
    set_cell(&mut bytes, 12, op_code::ROOT | (1 << 4));
    out.push(structural(
        "op-word-reserved-bits",
        "A ROOT op word with operand bits set, where ROOT has no operand.",
        bytes,
    ));
    let mut s = Strings::default();
    let mut bytes = root_batch(Value::Empty, &mut s);
    set_cell(&mut bytes, 13, tag::EMPTY | (1 << 4));
    out.push(structural(
        "value-reserved-bits",
        "An empty value whose tag cell sets operand bits, where empty has no operand.",
        bytes,
    ));
    let mut s = Strings::default();
    let mut bytes = root_batch(Value::Bool(true), &mut s);
    set_cell(&mut bytes, 13, tag::BOOL | (2 << 4));
    out.push(structural(
        "bool-operand",
        "A bool whose operand is neither 0 nor 1.",
        bytes,
    ));
    out.push(structural(
        "bad-escape",
        "A SET whose op word escapes its field index, then gives field 3, which fits in the op word.",
        {
            let mut s = Strings::default();
            let mut bytes = ops_batch(
                &mut s,
                0,
                0,
                vec![Op::Set {
                    node: 0,
                    field: ESCAPE,
                    value: Value::Int(1),
                }],
            );
            // SET's op word (12) escapes, and the field index follows (13).
            assert_eq!(cell_at(&bytes, 12), op_code::SET | (ESCAPE << 4));
            set_cell(&mut bytes, 13, 3);
            bytes
        },
    ));
    out.push(structural(
        "escape-none",
        "A string value whose tag cell escapes its id, then gives none.",
        {
            let mut bytes = root_batch(Value::Str(ESCAPE), &mut Strings::default());
            // ROOT (12), the escaped string tag (13), the id (14).
            set_cell(&mut bytes, 14, NONE);
            bytes
        },
    ));
    out.push(structural(
        "string-needless-escape",
        "A string value whose tag cell escapes its id, then gives id 3, which fits in the tag cell.",
        {
            let mut bytes = root_batch(Value::Str(ESCAPE), &mut Strings::default());
            // ROOT (12), the escaped string tag (13), the id (14).
            set_cell(&mut bytes, 14, 3);
            bytes
        },
    ));
    for (name, description, value) in [
        (
            "int-not-small-min",
            "An int written as a 64-bit int that is -2^27, the least small int.",
            SMALL_INT_MIN,
        ),
        (
            "int-not-small-max",
            "An int written as a 64-bit int that is 2^27 - 1, the greatest small int.",
            SMALL_INT_MAX,
        ),
    ] {
        let mut bytes = root_batch(Value::Int(1 << 40), &mut Strings::default());
        // ROOT (12), the int tag (13), the low word (14) and the high word (15).
        set_cell(&mut bytes, 14, value as u32);
        set_cell(&mut bytes, 15, (value >> 32) as u32);
        out.push(structural(name, description, bytes));
    }
    out.push(structural(
        "int-not-small",
        "An int written as a 64-bit int that fits in a small int.",
        {
            let mut bytes = root_batch(Value::Int(1 << 40), &mut Strings::default());
            // ROOT (12), the int tag (13), the low word (14) and the high word (15).
            set_cell(&mut bytes, 14, 5);
            set_cell(&mut bytes, 15, 0);
            bytes
        },
    ));
    out.push(structural(
        "absent-root",
        "absent as the value of ROOT, where only a field's value may be absent.",
        root_batch(Value::Absent, &mut Strings::default()),
    ));
    out.push(structural(
        "empty-list",
        "A list with no items, where the empty value is tag 1.",
        root_batch(Value::List(vec![]), &mut Strings::default()),
    ));
    out.push(structural(
        "list-item-empty",
        "A list whose item is empty.",
        root_batch(
            Value::List(vec![Value::Int(1), Value::Empty]),
            &mut Strings::default(),
        ),
    ));
    out.push(structural(
        "list-item-list",
        "A list whose item is a list.",
        root_batch(
            Value::List(vec![Value::List(vec![Value::Int(1)])]),
            &mut Strings::default(),
        ),
    ));
    out.push(structural(
        "nan-not-canonical",
        "A NaN whose bits are not 0x7FF8000000000000.",
        {
            let mut bytes = root_batch(Value::Float(0), &mut Strings::default());
            // ROOT (12), the float tag (13), the low word (14) and the high word (15).
            set_cell(&mut bytes, 14, 1);
            set_cell(&mut bytes, 15, 0x7FF0_0000);
            bytes
        },
    ));
    out.push(structural(
        "handler-side",
        "A handler whose side is neither 0 nor 1.",
        {
            let mut bytes = root_batch(
                Value::Handler {
                    token: 0,
                    side: 1,
                    action: 0,
                },
                &mut Strings::default(),
            );
            // ROOT (12), the handler tag with its token (13), side (14).
            set_cell(&mut bytes, 14, 2);
            bytes
        },
    ));
    out.push(structural(
        "record-fields-not-ascending",
        "A record value whose fields are not in ascending order.",
        root_batch(
            Value::Record {
                ty: 0,
                fields: vec![(1, Value::Int(1)), (0, Value::Int(2))],
            },
            &mut Strings::default(),
        ),
    ));
    let mut s = Strings::default();
    let span = element(&mut s, 0, namespace::HTML, "span", &["class"]);
    let template = TemplateEntry {
        id: 0,
        tnodes: vec![tnode(
            0,
            true,
            None,
            None,
            None,
            vec![stat(
                0,
                None,
                Value::List(vec![Value::List(vec![Value::Int(1)])]),
            )],
        )],
        holes: vec![],
    };
    out.push(structural(
        "static-list-item-list",
        "A template static whose list holds a list: the list item rule holds in statics too.",
        batch(
            header(0, 0, false),
            vec![span],
            vec![template],
            vec![],
            vec![],
            &mut s,
        )
        .encode(),
    ));
    let mut s = Strings::default();
    let span = element(&mut s, 0, namespace::HTML, "span", &["class"]);
    let template = TemplateEntry {
        id: 0,
        tnodes: vec![tnode(
            0,
            true,
            None,
            None,
            None,
            vec![stat(0, None, Value::Node(0))],
        )],
        holes: vec![],
    };
    out.push(structural(
        "static-node",
        "A template static that holds a node.",
        batch(
            header(0, 0, false),
            vec![span],
            vec![template],
            vec![],
            vec![],
            &mut s,
        )
        .encode(),
    ));
    out
}

fn semantic(
    name: &'static str,
    description: &'static str,
    prefix: Vec<Batch>,
    refused: Vec<u8>,
) -> RefusedCase {
    RefusedCase {
        name,
        description,
        kind: SEMANTIC,
        prefix,
        refused,
    }
}

fn semantic_cases() -> Vec<RefusedCase> {
    let mut out = Vec::new();

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    let b1 = batch(header(0, 1, false), vec![], vec![], vec![], vec![], &mut s);
    let b3 = ops_batch(&mut s, 0, 3, vec![]);
    out.push(semantic(
        "out-of-order",
        "Batch 3 after batches 0 and 1.",
        vec![b0, b1],
        b3,
    ));

    let mut s = Strings::default();
    out.push(semantic(
        "first-batch-sequence",
        "A fresh host's first batch with sequence 1.",
        vec![],
        root_batch_with(&mut s, header(0, 1, false)),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    out.push(semantic(
        "wrong-epoch",
        "A batch in epoch 1 that is not a reset, after epoch 0's batch 0.",
        vec![b0],
        ops_batch(&mut s, 1, 1, vec![]),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    out.push(semantic(
        "reset-skips-epoch",
        "A reset in epoch 2 after epoch 0: a later reset raises the epoch by one.",
        vec![b0],
        root_batch_with(&mut Strings::default(), header(2, 0, true)),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    let x = s.str("x");
    let y = s.str("y");
    out.push(semantic(
        "atomic-refusal",
        "A batch whose third op names a node that is not live: its first two ops are not applied.",
        vec![b0],
        batch(
            header(0, 1, false),
            vec![],
            vec![],
            vec![
                Op::Set {
                    node: 0,
                    field: 0,
                    value: x,
                },
                Op::Set {
                    node: 0,
                    field: 0,
                    value: y,
                },
                Op::Set {
                    node: 5,
                    field: 0,
                    value: Value::Int(1),
                },
            ],
            vec![],
            &mut s,
        )
        .encode(),
    ));

    let mut s = Strings::default();
    let b0 = div_page(&mut s);
    out.push(semantic(
        "leaked-node",
        "A SET that replaces a node-valued field, with the old node neither freed nor placed.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![Op::Set {
                node: 1,
                field: 0,
                value: Value::Empty,
            }],
        ),
    ));

    let mut s = Strings::default();
    let b0 = div_page(&mut s);
    out.push(semantic(
        "placed-twice",
        "A node placed in a second list position while it is still placed.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![Op::ListSplice {
                node: 1,
                field: 0,
                position: 1,
                remove: 0,
                values: vec![Value::Node(0)],
            }],
        ),
    ));

    let mut s = Strings::default();
    let b0 = div_page(&mut s);
    out.push(semantic(
        "free-placed",
        "FREE of a node that is still placed.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![Op::Free(0)]),
    ));

    let mut s = Strings::default();
    let b0 = div_page(&mut s);
    out.push(semantic(
        "id-freed-in-batch",
        "A node id reused in the batch that frees it: freed ids are free from the next batch.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![
                Op::ListSplice {
                    node: 1,
                    field: 0,
                    position: 0,
                    remove: 1,
                    values: vec![],
                },
                Op::Free(0),
                Op::Create {
                    node: 0,
                    ty: Some(0),
                    fields: vec![],
                },
                Op::ListSplice {
                    node: 1,
                    field: 0,
                    position: 0,
                    remove: 0,
                    values: vec![Value::Node(0)],
                },
            ],
        ),
    ));

    let mut s = Strings::default();
    let b0 = div_page(&mut s);
    let child = field(&mut s, "child", value_kind::ANY, occurrence::ONE);
    let record = declared(&mut s, 2, type_kind::RECORD, "Box", vec![child]);
    out.push(semantic(
        "node-in-inline-record",
        "An inline record that holds a node.",
        vec![b0],
        batch(
            header(0, 1, false),
            vec![record],
            vec![],
            vec![
                Op::Create {
                    node: 2,
                    ty: Some(0),
                    fields: vec![],
                },
                Op::ListSet {
                    node: 1,
                    field: 0,
                    position: 0,
                    value: Value::Record {
                        ty: 2,
                        fields: vec![(0, Value::Node(2))],
                    },
                },
                Op::Free(0),
            ],
            vec![],
            &mut s,
        )
        .encode(),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    out.push(semantic(
        "field-out-of-range",
        "A SET of a field the node's type does not have.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![Op::Set {
                node: 0,
                field: 1,
                value: Value::Int(1),
            }],
        ),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    let changed = element(&mut s, 0, namespace::HTML, "span", &["title"]);
    out.push(semantic(
        "type-changed",
        "A type sent again with a field renamed instead of fields appended.",
        vec![b0],
        batch(
            header(0, 1, false),
            vec![changed],
            vec![],
            vec![],
            vec![],
            &mut s,
        )
        .encode(),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    out.push(semantic(
        "type-not-defined",
        "A CREATE whose type was never sent.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![
                Op::Create {
                    node: 1,
                    ty: Some(7),
                    fields: vec![],
                },
                Op::Free(1),
            ],
        ),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    out.push(semantic(
        "string-not-defined",
        "A SET to a string id the session never defined.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![Op::Set {
                node: 0,
                field: 0,
                value: Value::Str(40),
            }],
        ),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![],
        vec![(2, 1)],
        &mut s,
    );
    out.push(semantic(
        "string-used-after-free",
        "A string used in the batch after the batch that freed it.",
        vec![b0, b1],
        ops_batch(
            &mut s,
            0,
            2,
            vec![Op::Set {
                node: 0,
                field: 0,
                value: Value::Str(2),
            }],
        ),
    ));

    let mut s = Strings::default();
    let b0 = span_page(&mut s);
    let mut gap = Strings::default();
    let late = gap.str("late");
    let mut bytes = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![Op::Set {
            node: 0,
            field: 0,
            value: late,
        }],
        vec![],
        &mut gap,
    );
    bytes.strings.first_id = 9;
    out.push(semantic(
        "strings-skip-ahead",
        "New strings whose first id is not the next string id.",
        vec![b0],
        {
            let mut b = bytes;
            if let Op::Set { value, .. } = &mut b.ops[0] {
                *value = Value::Str(9);
            }
            b.encode()
        },
    ));

    // A RowView row at ids 0-2, then a splice that removes the second td, which has no id.
    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "tr", &["class", "content"]),
        element(&mut s, 1, namespace::HTML, "td", &["class", "content"]),
        element(&mut s, 2, namespace::HTML, "a", &["class", "content"]),
        element(&mut s, 3, namespace::HTML, "span", &["class"]),
    ];
    let template = row_view_template(&mut s);
    let label = s.str("label");
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![template],
        vec![
            Op::Instance {
                base: 0,
                template: 0,
                values: vec![Value::Absent, Value::Int(1), label],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    out.push(semantic(
        "detach-template-node",
        "A LIST_SPLICE that removes a template node without an id, which nothing could free or place again.",
        vec![b0],
        ops_batch(
            &mut s,
            0,
            1,
            vec![Op::ListSplice {
                node: 0,
                field: 1,
                position: 1,
                remove: 1,
                values: vec![],
            }],
        ),
    ));

    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "tr", &["class", "content"]),
        element(&mut s, 1, namespace::HTML, "td", &["class", "content"]),
        element(&mut s, 2, namespace::HTML, "a", &["class", "content"]),
        element(&mut s, 3, namespace::HTML, "span", &["class"]),
    ];
    let template = row_view_template(&mut s);
    out.push(semantic(
        "instance-hole-count",
        "An INSTANCE with two values for a template of three holes.",
        vec![],
        batch(
            header(0, 0, false),
            types,
            vec![template],
            vec![
                Op::Instance {
                    base: 0,
                    template: 0,
                    values: vec![Value::Absent, Value::Int(1)],
                },
                Op::Root(Value::Node(0)),
            ],
            vec![],
            &mut s,
        )
        .encode(),
    ));
    out
}

/// Batches that misuse realized items, each after the list page.
fn item_cases(out: &mut Vec<RefusedCase>) {
    let realize = |node: u32, field: u32, item: u32, value: Value| Op::ItemRealize {
        node,
        field,
        item,
        index: 0,
        value,
    };

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    out.push(semantic(
        "item-element-not-live",
        "ITEM_REALIZE on a node that is not live.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![realize(9, 1, 0, Value::Empty)]),
    ));

    // A page whose list holds a `Row` data node, node `1`.
    let mut s = Strings::default();
    let types = list_types(&mut s);
    let label = s.str("r");
    let template = Value::Function {
        module: s.id("hand.nx"),
        name: s.id("RowView"),
    };
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 1,
                ty: Some(3),
                fields: vec![(0, label)],
            },
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, Value::List(vec![Value::Node(1)])), (1, template)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    out.push(semantic(
        "item-not-element",
        "ITEM_REALIZE on a record node, which is not of an element type.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![realize(1, 0, 0, Value::Empty)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    out.push(semantic(
        "item-foreign-field",
        "ITEM_REALIZE naming a field the element's type does not have.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![realize(0, 5, 0, Value::Empty)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    let b1 = list_item(&mut s, 1);
    out.push(semantic(
        "item-realized-elsewhere",
        "ITEM_REALIZE of a realized id under another field of its element.",
        vec![b0, b1],
        ops_batch(&mut s, 0, 2, vec![realize(0, 0, 0, Value::Empty)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    out.push(semantic(
        "item-index-not-realized",
        "ITEM_INDEX of an item that is not realized.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![Op::ItemIndex { item: 7, index: 1 }]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    out.push(semantic(
        "item-release-not-realized",
        "ITEM_RELEASE of an item that is not realized.",
        vec![b0],
        ops_batch(&mut s, 0, 1, vec![Op::ItemRelease(7)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    let b1 = list_item(&mut s, 1);
    out.push(semantic(
        "item-element-freed",
        "FREE of an element with a realized item that no op released.",
        vec![b0, b1],
        ops_batch(&mut s, 0, 2, vec![Op::Root(Value::Empty), Op::Free(0)]),
    ));

    // A div, node `2`, that holds the list.
    let mut s = Strings::default();
    let types = list_types(&mut s);
    let list = list_node(&mut s);
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            list,
            Op::Create {
                node: 2,
                ty: Some(2),
                fields: vec![(0, Value::List(vec![Value::Node(0)]))],
            },
            Op::Root(Value::Node(2)),
        ],
        vec![],
        &mut s,
    );
    let b1 = list_item(&mut s, 1);
    out.push(semantic(
        "item-element-freed-in-subtree",
        "FREE of a node whose content holds a list with a realized item that no op released.",
        vec![b0, b1],
        ops_batch(&mut s, 0, 2, vec![Op::Root(Value::Empty), Op::Free(2)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    let b1 = list_item(&mut s, 1);
    out.push(semantic(
        "item-content-leaked",
        "ITEM_RELEASE whose batch neither frees nor places the item's content.",
        vec![b0, b1],
        ops_batch(&mut s, 0, 2, vec![Op::ItemRelease(0)]),
    ));

    let mut s = Strings::default();
    let b0 = list_page(&mut s);
    let b1 = list_item(&mut s, 1);
    out.push(RefusedCase {
        name: "reset-with-item-op",
        description: "A reset batch that holds a realized-item op: a reset releases every item.",
        kind: STRUCTURAL,
        prefix: vec![b0, b1],
        refused: batch(
            header(1, 0, true),
            vec![],
            vec![],
            vec![Op::Root(Value::Empty), Op::ItemRelease(0)],
            vec![],
            &mut Strings::default(),
        )
        .encode(),
    });
}

fn root_batch_with(s: &mut Strings, header: Header) -> Vec<u8> {
    batch(
        header,
        vec![],
        vec![],
        vec![Op::Root(Value::Int(1))],
        vec![],
        s,
    )
    .encode()
}

pub fn refused_cases() -> Vec<RefusedCase> {
    let mut cases = structural_cases();
    cases.extend(semantic_cases());
    item_cases(&mut cases);
    cases.extend(dispatch_refusals());
    cases
}

/// A dispatch batch the producer's decoder refuses: `decode_dispatch` and `decodeDispatch`.
pub const DISPATCH: &str = "dispatch";

/// Dispatch batches every producer refuses. Cells: the header (0-6), the empty string section
/// (7, 8), the dispatch count (9), then the op word (10).
fn dispatch_refusals() -> Vec<RefusedCase> {
    let tapped = || HostValue::Record {
        ty: 3,
        fields: vec![],
    };
    let refusal = |name, description, refused| RefusedCase {
        name,
        description,
        kind: DISPATCH,
        prefix: vec![],
        refused,
    };
    let mut out = Vec::new();
    let mut bytes = encode_dispatch(0, 0, &[(0, tapped())]).unwrap();
    assert_eq!(cell_at(&bytes, 10), op_code::DISPATCH);
    set_cell(&mut bytes, 10, op_code::SET);
    out.push(refusal(
        "dispatch-op-code",
        "A dispatch batch whose op word has op code 4, SET, not DISPATCH.",
        bytes,
    ));
    let mut bytes = encode_dispatch(0, 0, &[(ESCAPE + 1, tapped())]).unwrap();
    // The escaped op word (10) and the token (11).
    assert_eq!(cell_at(&bytes, 11), ESCAPE + 1);
    set_cell(&mut bytes, 11, 5);
    out.push(refusal(
        "dispatch-needless-escape",
        "A DISPATCH whose op word escapes its token, then gives token 5, which fits in the op word.",
        bytes,
    ));
    let mut bytes = encode_dispatch(0, 0, &[(0, HostValue::Int(3))]).unwrap();
    // The op word (10) and the small int's tag cell (11).
    assert_eq!(cell_at(&bytes, 11), tag::SMALL_INT | (3 << 4));
    set_cell(&mut bytes, 11, tag::NODE | (3 << 4));
    out.push(refusal(
        "dispatch-node",
        "A dispatch value that is a node, which a dispatch never holds.",
        bytes,
    ));
    out
}
