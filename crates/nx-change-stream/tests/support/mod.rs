//! Inputs of the golden streams: the rows page's schema and values, positional diff cases,
//! hand-built batches and dispatch cases.

#![allow(dead_code)]

use std::collections::HashMap;

use nx_change_stream::wire::{
    hole_kind, namespace, occurrence, type_kind, value_kind, Batch, Direction, FieldEntry, Header,
    Hole, Op, StaticEntry, StringSection, TemplateEntry, Tnode, TypeEntry, Value,
    FIELD_FLAG_CONTENT, TYPE_FLAG_UPDATE,
};
use nx_change_stream::{HostValue, Schema};
use nx_value::NxValue;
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
        Value::Bool(true),
        Value::Bool(false),
    ];
    items.extend(floats.iter().map(|f| Value::float(*f)));
    HandCase {
        name: "numbers",
        description: "i64 edges, an int beyond 2^53, canonical NaN, -0.0, infinities, a widened float32 and bools.",
        batches: vec![batch(header(0, 0, false), vec![], vec![], vec![Op::Root(Value::List(items))], vec![], &mut Strings::default())],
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

pub fn hand_cases() -> Vec<HandCase> {
    vec![
        instance_rows(),
        open_records(),
        string_frees(),
        type_extension(),
        reset(),
        strings_unicode(),
        numbers(),
        schema_kinds(),
        namespaces(),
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
    ]
}
