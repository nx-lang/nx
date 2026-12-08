//! One test per scenario of the `value-stream` delta, plus the rules around them.

mod support;

use nx_ir::{NxIrArtifact, NxIrElementShape, NxIrModuleEntry, NxIrTemplates};
use nx_value::NxValue;
use nx_value_stream::dispatch::{encode_dispatch, HostValue};
use nx_value_stream::mirror::{HostMirror, MValue};
use nx_value_stream::schema::{element_shapes, Declared, SchemaField, SchemaType};
use nx_value_stream::wire::{
    decode_batch, namespace, occurrence, type_kind, value_kind, Op, StringSection, Value,
};
use nx_value_stream::{ReferenceProducer, Schema};
use serde_json::json;
use support::{batch, element, header, rows_page, rows_schema, Strings};

fn value(json: serde_json::Value) -> NxValue {
    NxValue::from_json_str(&json.to_string()).unwrap()
}

fn ops(bytes: &[u8]) -> Vec<Op> {
    decode_batch(bytes).unwrap().ops
}

fn string_of(bytes: &[u8], id: u32) -> String {
    let batch = decode_batch(bytes).unwrap();
    batch.strings.strings[(id - batch.strings.first_id) as usize].clone()
}

/// A mirror that has applied every batch.
fn applied(batches: &[Vec<u8>]) -> HostMirror {
    let mut mirror = HostMirror::new();
    for bytes in batches {
        mirror.apply(bytes).unwrap();
    }
    mirror
}

fn span_list(n: usize) -> serde_json::Value {
    json!({ "$type": "div", "content": (0..n).map(|i| json!({ "$type": "span", "class": format!("c{i}") })).collect::<Vec<_>>() })
}

// ----------------------------------------------------------------------------- header

#[test]
fn a_reset_starts_the_session_over() {
    let mut producer = ReferenceProducer::new(rows_schema());
    let mut mirror = HostMirror::new();
    for n in 1..=41 {
        mirror
            .apply(&producer.update(&value(span_list(n % 3 + 1))).unwrap())
            .unwrap();
    }
    assert_eq!(mirror.next_sequence(), 41);
    let reset = producer.reset().unwrap();
    let decoded = decode_batch(&reset).unwrap();
    assert!(decoded.header.reset);
    assert_eq!((decoded.header.sequence, decoded.header.epoch), (0, 1));
    mirror.apply(&reset).unwrap();
    // The new session's tables start empty: its first type is id 0 again.
    assert_eq!(decoded.types[0].id, 0);
    assert_eq!(mirror.types().len(), decoded.types.len());
    assert_eq!(mirror.read_value(), value(span_list(41 % 3 + 1)));
    assert_eq!(mirror.epoch(), 1);
}

#[test]
fn an_out_of_order_batch_is_refused() {
    let mut producer = ReferenceProducer::new(rows_schema());
    let b0 = producer.update(&value(span_list(1))).unwrap();
    let b1 = producer.update(&value(span_list(2))).unwrap();
    let _b2 = producer.update(&value(span_list(3))).unwrap();
    let b3 = producer.update(&value(span_list(4))).unwrap();
    let mut mirror = applied(&[b0, b1]);
    let error = mirror.apply(&b3).unwrap_err();
    assert!(
        error.0.contains("expected sequence 2, received 3"),
        "{error}"
    );
}

// ----------------------------------------------------------------------------- strings and ids

#[test]
fn a_batch_defines_and_uses_a_string() {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "tr", &["class"])];
    let mut filler = Vec::new();
    while s.id(&format!("filler {}", filler.len())) < 38 {
        filler.push(());
    }
    let first = s.str("first");
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![(0, first)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let danger = s.str("danger");
    assert_eq!(danger, Value::Str(40));
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![Op::Set {
            node: 0,
            field: 0,
            value: danger,
        }],
        vec![],
        &mut s,
    );
    let mirror = applied(&[b0.encode(), b1.encode()]);
    assert_eq!(
        mirror.read_value(),
        value(json!({ "$type": "tr", "class": "danger" }))
    );
}

#[test]
fn a_batch_applies_the_same_over_a_socket() {
    let mut producer = ReferenceProducer::new(rows_schema());
    let batches: Vec<Vec<u8>> = (1..4)
        .map(|n| {
            producer
                .update(&rows_page(&[(1, "a"), (2, "b"), (3, "c")][..n], 2))
                .unwrap()
        })
        .collect();
    let local = applied(&batches);
    // The bytes copied to another process, as a socket would.
    let copied: Vec<Vec<u8>> = batches.iter().map(|b| b.to_vec()).collect();
    let remote = applied(&copied);
    assert_eq!(local.read_tagged(), remote.read_tagged());
    assert_eq!(local.live_nodes(), remote.live_nodes());
}

#[test]
fn a_freed_id_is_reused_in_the_next_batch() {
    let mut producer = ReferenceProducer::new(rows_schema());
    let mut list = span_list(10);
    producer.update(&value(list.clone())).unwrap();
    // Nodes 0 to 9 are the spans. Replacing span 4 with another element frees node 4; the
    // replacement cannot take id 4 in the same batch.
    list["content"][4] = json!({ "$type": "h1" });
    let freeing = producer.update(&value(list.clone())).unwrap();
    let freeing_ops = ops(&freeing);
    assert!(freeing_ops.contains(&Op::Free(4)), "{freeing_ops:?}");
    assert!(
        matches!(freeing_ops[0], Op::Create { node: 11, .. }),
        "{freeing_ops:?}"
    );
    list["content"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "$type": "span", "class": "new" }));
    let reusing = producer.update(&value(list)).unwrap();
    assert!(
        matches!(ops(&reusing)[0], Op::Create { node: 4, .. }),
        "{:?}",
        ops(&reusing)
    );
}

#[test]
fn a_node_freed_in_a_batch_cannot_be_created_in_it() {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "div", &["content"])];
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Create {
                node: 1,
                ty: Some(0),
                fields: vec![(0, Value::List(vec![Value::Node(0)]))],
            },
            Op::Root(Value::Node(1)),
        ],
        vec![],
        &mut s,
    );
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            Op::Set {
                node: 1,
                field: 0,
                value: Value::Absent,
            },
            Op::Free(0),
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Set {
                node: 1,
                field: 0,
                value: Value::List(vec![Value::Node(0)]),
            },
        ],
        vec![],
        &mut s,
    );
    let mut mirror = applied(&[b0.encode()]);
    let error = mirror.apply(&b1.encode()).unwrap_err();
    assert!(error.0.contains("freed in this batch"), "{error}");
}

// ----------------------------------------------------------------------------- schema

/// A module with no nodes whose templates section holds these element shapes.
fn artifact(identity: &str, shapes: &[(&str, &[&str])]) -> NxIrArtifact {
    let mut strings: Vec<String> = Vec::new();
    let mut string = |s: &str| -> u32 {
        if let Some(index) = strings.iter().position(|t| t == s) {
            return index as u32;
        }
        strings.push(s.to_string());
        (strings.len() - 1) as u32
    };
    let shapes = shapes
        .iter()
        .map(|(tag, names)| NxIrElementShape {
            tag: string(tag),
            names: names.iter().map(|name| string(name)).collect(),
        })
        .collect();
    NxIrArtifact {
        schema_version: 6,
        runtime_abi: String::new(),
        required_features: vec![],
        modules: vec![NxIrModuleEntry {
            identity: identity.to_string(),
            version: String::new(),
            fingerprint: 0,
        }],
        function_entrypoints: vec![],
        component_entrypoints: vec![],
        strings,
        types: vec![],
        constants: vec![],
        nodes: vec![],
        declarations: vec![],
        debug: None,
        templates: Some(NxIrTemplates {
            shapes,
            templates: vec![],
        }),
    }
}

#[test]
fn one_element_type_for_a_tag_used_in_two_modules() {
    // a: <td class="x" />; b: <td colspan={2} class="y" />.
    let a = artifact("a.nx", &[("td", &["class"])]);
    let b = artifact("b.nx", &[("td", &["colspan", "class"])]);
    let mut schema = Schema::from_modules(&[&a, &b]).unwrap();
    let td = schema.element_type(namespace::HTML, "td");
    let names: Vec<&str> = schema
        .get(td)
        .fields
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["class", "colspan"]);
}

#[test]
fn element_shapes_come_from_the_templates_section() {
    let module = artifact("m.nx", &[("td", &["title", "class"]), ("tr", &["content"])]);
    assert_eq!(
        element_shapes(&module).unwrap(),
        vec![
            (
                "td".to_string(),
                vec!["title".to_string(), "class".to_string()]
            ),
            ("tr".to_string(), vec!["content".to_string()]),
        ]
    );
    let mut bare = module.clone();
    bare.templates = None;
    assert!(element_shapes(&bare)
        .unwrap_err()
        .0
        .contains("no templates section"));
}

fn theme_schema() -> (Schema, usize) {
    let mut schema = Schema::new();
    let mut theme = SchemaType::record("app.nx", "ThemeMode", vec![]);
    theme.kind = type_kind::UNION;
    theme.cases = vec!["light".into(), "dark".into()];
    theme.constant_cases = vec![true, true];
    let theme = schema.declare(theme);
    let mut mode = SchemaField::any("mode");
    mode.value_kind = value_kind::CASE;
    mode.declared = Declared::Nominal(theme);
    let mut label = SchemaField::any("label");
    label.value_kind = value_kind::STRING;
    label.declared = Declared::Str;
    let row_data = schema.declare(SchemaType::record(
        "app.nx",
        "RowData",
        vec![
            SchemaField {
                declared: Declared::Int,
                value_kind: value_kind::INT,
                ..SchemaField::any("id")
            },
            label.clone(),
        ],
    ));
    let mut row = SchemaField::any("row");
    row.value_kind = value_kind::RECORD;
    row.declared = Declared::Nominal(row_data);
    schema.declare(SchemaType::record(
        "app.nx",
        "Settings",
        vec![mode, row, label],
    ));
    (schema, theme)
}

#[test]
fn a_constant_cases_name_comes_from_the_schema() {
    let (schema, theme) = theme_schema();
    let mut producer = ReferenceProducer::new(schema);
    let bytes = producer
        .update(&value(
            json!({ "$type": "Settings", "mode": "dark", "label": "dark" }),
        ))
        .unwrap();
    let Op::Root(Value::Record { fields, .. }) = &ops(&bytes)[0] else {
        panic!("{:?}", ops(&bytes));
    };
    let theme_id = producer.type_id(theme).unwrap();
    assert_eq!(
        fields[0],
        (
            0,
            Value::Case {
                ty: theme_id,
                index: 1
            }
        )
    );
    // The same text in a string field stays a string.
    assert!(matches!(fields[1].1, Value::Str(_)));
    assert_eq!(
        applied(&[bytes]).read_value(),
        value(json!({ "$type": "Settings", "mode": "dark", "label": "dark" }))
    );
}

#[test]
fn an_svg_element_has_its_own_type() {
    let mut producer = ReferenceProducer::new(rows_schema());
    let bytes = producer
        .update(&value(json!({ "$type": "div", "content": [
            { "$type": "svg", "content": { "$type": "a" } },
            { "$type": "a" } ] })))
        .unwrap();
    let decoded = decode_batch(&bytes).unwrap();
    let mut a_types: Vec<u32> = decoded
        .types
        .iter()
        .filter(|t| string_of(&bytes, t.name) == "a")
        .map(|t| t.ns)
        .collect();
    a_types.sort_unstable();
    assert_eq!(a_types, [namespace::HTML, namespace::SVG]);
}

// ----------------------------------------------------------------------------- values

#[test]
fn a_data_record_is_inline() {
    let (schema, _) = theme_schema();
    let mut producer = ReferenceProducer::new(schema);
    let bytes = producer
        .update(&value(
            json!({ "$type": "Settings", "row": { "$type": "RowData", "id": 1, "label": "a" } }),
        ))
        .unwrap();
    let Op::Root(Value::Record { fields, .. }) = &ops(&bytes)[0] else {
        panic!("{:?}", ops(&bytes));
    };
    assert!(matches!(&fields[0].1, Value::Record { fields, .. } if fields.len() == 2));
}

#[test]
fn a_markup_formula_is_a_node_of_the_content_type() {
    // A `$content` host value is a node of the reserved type of kind 6, with module none, and the
    // mirror reads it back as the host form, its locals an open record.
    let formula = json!({
        "$type": "$content",
        "module": "main.nx",
        "declaration": "root",
        "node": 7,
        "fingerprint": "12",
        "locals": { "label": "a" }
    });
    let mut producer = ReferenceProducer::new(Schema::new());
    let bytes = producer.update(&value(json!([formula.clone()]))).unwrap();
    let batch = decode_batch(&bytes).unwrap();
    let content = batch
        .types
        .iter()
        .find(|ty| ty.kind == type_kind::CONTENT)
        .expect("the content type is sent");
    assert_eq!(content.module, None);
    assert_eq!(content.ns, namespace::HTML);
    assert_eq!(string_of(&bytes, content.name), "$content");
    assert!(
        matches!(&batch.ops[0], Op::Create { .. }),
        "{:?}",
        batch.ops
    );
    let mirror = applied(&[bytes]);
    assert_eq!(mirror.read_value(), value(json!([formula])));
}

#[test]
fn a_markup_formulas_token_is_sent_with_it() {
    // A formula an instance tree's render built carries the token the node below enters it by,
    // as a handler carries its token.
    let formula = json!({
        "$type": "$content",
        "module": "main.nx",
        "declaration": "root",
        "node": 7,
        "fingerprint": "12",
        "locals": {},
        "token": "c1-1"
    });
    let mut producer = ReferenceProducer::new(Schema::new());
    let bytes = producer.update(&value(json!([formula.clone()]))).unwrap();
    let mirror = applied(&[bytes]);
    assert_eq!(mirror.read_value(), value(json!([formula])));
}

#[test]
fn an_untyped_record_is_an_open_record() {
    let mut producer = ReferenceProducer::new(Schema::new());
    let bytes = producer
        .update(&value(json!({ "zeta": 1, "alpha": 2, "émile": 3 })))
        .unwrap();
    let Op::Root(Value::Open(entries)) = &ops(&bytes)[0] else {
        panic!("{:?}", ops(&bytes));
    };
    let names: Vec<String> = entries.iter().map(|(n, _)| string_of(&bytes, *n)).collect();
    assert_eq!(names, ["alpha", "zeta", "émile"]);
}

// ----------------------------------------------------------------------------- ops

#[test]
fn selecting_a_row_is_two_ops_in_a_fixed_order() {
    let rows = [(1, "a"), (2, "b"), (3, "c"), (4, "d")];
    let mut producer = ReferenceProducer::new(rows_schema());
    let b0 = producer.update(&rows_page(&rows, 2)).unwrap();
    let b1 = producer.update(&rows_page(&rows, 4)).unwrap();
    let ops = ops(&b1);
    assert_eq!(ops.len(), 2, "{ops:?}");
    let (
        Op::Set {
            node: m,
            field: 0,
            value: Value::Str(empty),
        },
        Op::Set {
            node: n,
            field: 0,
            value: Value::Str(danger),
        },
    ) = (&ops[0], &ops[1])
    else {
        panic!("{ops:?}");
    };
    assert_ne!(m, n);
    assert_eq!(string_of(&b0, *empty), "");
    assert_eq!(string_of(&b0, *danger), "danger");
}

#[test]
fn clearing_a_table_is_one_splice_and_frees() {
    let rows: Vec<(i64, &str)> = (1..=1000).map(|i| (i, "label")).collect();
    let mut producer = ReferenceProducer::new(rows_schema());
    let b0 = producer.update(&rows_page(&rows, 0)).unwrap();
    let b1 = producer.update(&rows_page(&[], 0)).unwrap();
    let ops = ops(&b1);
    assert!(
        matches!(ops[0], Op::ListSplice { position: 0, remove: 1000, ref values, .. } if values.is_empty()),
        "{:?}",
        ops[0]
    );
    assert_eq!(ops.len(), 1001);
    assert!(ops[1..].iter().all(|op| matches!(op, Op::Free(_))));
    let mirror = applied(&[b0, b1]);
    assert_eq!(mirror.read_value(), rows_page(&[], 0));
}

#[test]
fn a_batch_that_leaks_a_node_is_refused() {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "div", &["child"])];
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Create {
                node: 1,
                ty: Some(0),
                fields: vec![(0, Value::Node(0))],
            },
            Op::Root(Value::Node(1)),
        ],
        vec![],
        &mut s,
    );
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![Op::Set {
            node: 1,
            field: 0,
            value: Value::Int(1),
        }],
        vec![],
        &mut s,
    );
    let mut mirror = applied(&[b0.encode()]);
    let error = mirror.apply(&b1.encode()).unwrap_err();
    assert!(error.0.contains("not placed"), "{error}");
    assert_eq!(mirror.next_sequence(), 1);
}

#[test]
fn a_node_cannot_have_two_placements() {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "div", &["a", "b"])];
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Create {
                node: 1,
                ty: Some(0),
                fields: vec![(0, Value::Node(0)), (1, Value::Node(0))],
            },
            Op::Root(Value::Node(1)),
        ],
        vec![],
        &mut s,
    );
    let error = HostMirror::new().apply(&b0.encode()).unwrap_err();
    assert!(error.0.contains("already placed"), "{error}");
}

// ----------------------------------------------------------------------------- templates

#[test]
fn a_table_row_is_one_instance() {
    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "tr", &["class", "content"]),
        element(&mut s, 1, namespace::HTML, "td", &["class", "content"]),
        element(&mut s, 2, namespace::HTML, "a", &["class", "content"]),
        element(&mut s, 3, namespace::HTML, "span", &["class"]),
        element(&mut s, 4, namespace::HTML, "tbody", &["content"]),
    ];
    let template = support::row_view_template(&mut s);
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![template],
        vec![
            Op::Create {
                node: 0,
                ty: Some(4),
                fields: vec![],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let empty = s.str("");
    let label = s.str("pretty red table");
    let b1 = batch(
        header(0, 1, false),
        vec![],
        vec![],
        vec![
            Op::Instance {
                base: 1,
                template: 0,
                values: vec![empty, Value::Int(1), label],
            },
            Op::ListSplice {
                node: 0,
                field: 0,
                position: 0,
                remove: 0,
                values: vec![Value::Node(1)],
            },
        ],
        vec![],
        &mut s,
    );
    let mirror = applied(&[b0.encode(), b1.encode()]);
    // Ids only for the tr and the two nodes holding row.id and row.label.
    assert!(mirror.node(1).is_some() && mirror.node(2).is_some() && mirror.node(3).is_some());
    assert!(mirror.node(4).is_none());
    assert_eq!(
        mirror.node(2).unwrap().fields[&1],
        MValue::List(vec![MValue::Int(1)])
    );
    let expected = rows_page(&[(1, "pretty red table")], 0);
    let NxValue::Record { properties, .. } = &expected else {
        unreachable!()
    };
    let table = &properties["content"].clone();
    let NxValue::Array(parts) = table else {
        unreachable!()
    };
    let NxValue::Record { properties, .. } = &parts[1] else {
        unreachable!()
    };
    assert_eq!(mirror.read_value(), properties["content"]);
}

#[test]
fn an_instance_with_the_wrong_hole_count_is_refused() {
    let mut s = Strings::default();
    let types = vec![
        element(&mut s, 0, namespace::HTML, "tr", &["class", "content"]),
        element(&mut s, 1, namespace::HTML, "td", &["class", "content"]),
        element(&mut s, 2, namespace::HTML, "a", &["class", "content"]),
        element(&mut s, 3, namespace::HTML, "span", &["class"]),
    ];
    let template = support::row_view_template(&mut s);
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![template],
        vec![
            Op::Instance {
                base: 0,
                template: 0,
                values: vec![Value::Int(1)],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    assert!(HostMirror::new()
        .apply(&b0.encode())
        .unwrap_err()
        .0
        .contains("1 values for 3 holes"));
}

// ----------------------------------------------------------------------------- strings

#[test]
fn a_leading_byte_order_mark_survives() {
    let mut s = Strings::default();
    let list = Value::List(vec![s.str("\u{FEFF}first"), s.str("😀"), s.str("last")]);
    let b0 = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(list)],
        vec![],
        &mut s,
    );
    let decoded = decode_batch(&b0.encode()).unwrap();
    assert_eq!(decoded.strings.strings, ["\u{FEFF}first", "😀", "last"]);
    assert_eq!(
        applied(&[b0.encode()]).read_value(),
        value(json!(["\u{FEFF}first", "😀", "last"]))
    );
}

#[test]
fn a_wrong_last_offset_is_refused() {
    let b0 = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![],
        vec![],
        &mut Strings::default(),
    );
    let mut b0 = b0;
    b0.strings = StringSection {
        first_id: 0,
        strings: vec!["ab".into()],
    };
    let mut bytes = b0.encode();
    // The end offset is the cell after first id, count and byte length.
    bytes[7 * 4 + 12] = 3;
    assert!(decode_batch(&bytes)
        .unwrap_err()
        .0
        .contains("last string end offset"));
}

// ----------------------------------------------------------------------------- dispatch

fn button_schema() -> (Schema, usize) {
    let mut schema = Schema::new();
    let tapped = schema.declare(SchemaType::record("app.nx", "Button.Tapped", vec![]));
    let mut button = SchemaType::record(
        "app.nx",
        "Button",
        vec![
            SchemaField {
                value_kind: value_kind::STRING,
                declared: Declared::Str,
                ..SchemaField::any("label")
            },
            SchemaField {
                value_kind: value_kind::HANDLER,
                occurrence: occurrence::OPTIONAL,
                action: Some(tapped),
                ..SchemaField::any("onTapped")
            },
        ],
    );
    button.kind = type_kind::EXTERNAL_COMPONENT;
    schema.declare(button);
    (schema, tapped)
}

fn button(token: &str) -> NxValue {
    value(json!({ "$type": "Button", "label": "Add",
        "onTapped": { "$type": "ActionHandler", "action": "Button.Tapped", "token": token } }))
}

#[test]
fn a_stale_token_does_nothing() {
    let (schema, tapped) = button_schema();
    let mut producer = ReferenceProducer::new(schema);
    producer.update(&button("h1-1")).unwrap();
    // An equal handler keeps its token, so the re-render writes no op.
    assert!(ops(&producer.update(&button("h1-1")).unwrap()).is_empty());
    producer.update(&button("h2-1")).unwrap();
    let action = HostValue::Record {
        ty: producer.type_id(tapped).unwrap(),
        fields: vec![],
    };
    let outcome = producer
        .receive_dispatch(&encode_dispatch(0, 0, &[(0, action.clone()), (1, action)]).unwrap())
        .unwrap();
    assert_eq!(outcome.stale.len(), 1);
    assert_eq!(outcome.stale[0].token, 0);
    assert_eq!(outcome.events.len(), 1);
    assert_eq!(outcome.events[0].handler, "h2-1");
    assert_eq!(
        outcome.events[0].value,
        value(json!({ "$type": "Button.Tapped" }))
    );
}

#[test]
fn a_handler_that_returns_gets_a_new_token() {
    let (schema, tapped) = button_schema();
    let mut producer = ReferenceProducer::new(schema);
    producer.update(&button("h1-1")).unwrap();
    producer.update(&button("h2-1")).unwrap();
    let bytes = producer.update(&button("h1-1")).unwrap();
    // h1 left the value and came back: it gets token 2, never its old token 0.
    let Op::Set {
        value: Value::Handler { token, .. },
        ..
    } = &ops(&bytes)[0]
    else {
        panic!("{:?}", ops(&bytes))
    };
    assert_eq!(*token, 2);
    let action = HostValue::Record {
        ty: producer.type_id(tapped).unwrap(),
        fields: vec![],
    };
    // A late dispatch for the dropped token 0 stays stale.
    let outcome = producer
        .receive_dispatch(&encode_dispatch(0, 0, &[(0, action.clone()), (2, action)]).unwrap())
        .unwrap();
    assert_eq!(outcome.stale.len(), 1);
    assert_eq!(outcome.stale[0].token, 0);
    assert_eq!(outcome.events[0].token, 2);
}

#[test]
fn a_dispatch_batch_is_taken_whole_or_not_at_all() {
    let (schema, tapped) = button_schema();
    let mut producer = ReferenceProducer::new(schema);
    producer.update(&button("h1-1")).unwrap();
    let button_type = producer.type_id(tapped).unwrap() + 1;
    let action = HostValue::Record {
        ty: producer.type_id(tapped).unwrap(),
        fields: vec![],
    };
    // The second dispatch's value is a Button record, not the handler's Button.Tapped action.
    let wrong = HostValue::Record {
        ty: button_type,
        fields: vec![],
    };
    let error = producer
        .receive_dispatch(&encode_dispatch(0, 0, &[(0, action.clone()), (0, wrong)]).unwrap())
        .unwrap_err();
    assert!(error.0.contains("dispatch 1"), "{error}");
    // The failed batch consumed no sequence number, so batch 0 is still the next one.
    let outcome = producer
        .receive_dispatch(&encode_dispatch(0, 0, &[(0, action)]).unwrap())
        .unwrap();
    assert_eq!(outcome.events.len(), 1);
    // A scalar is not an action value either.
    assert!(producer
        .receive_dispatch(&encode_dispatch(0, 1, &[(0, HostValue::Int(1))]).unwrap())
        .is_err());
}

#[test]
fn a_list_item_is_never_empty_or_a_list() {
    let mut producer = ReferenceProducer::new(Schema::new());
    for bad in [json!([[1], 2]), json!([null, 2])] {
        assert!(producer.update(&value(bad)).is_err());
    }
    let nested = HostValue::List(vec![HostValue::List(vec![HostValue::Int(1)])]);
    assert!(encode_dispatch(0, 0, &[(0, nested)]).is_err());
    let empty_item = HostValue::List(vec![HostValue::Empty]);
    assert!(encode_dispatch(0, 0, &[(0, empty_item)]).is_err());
}

#[test]
fn a_dispatch_from_before_a_reset_is_stale() {
    let (schema, tapped) = button_schema();
    let mut producer = ReferenceProducer::new(schema);
    producer.update(&button("h1-1")).unwrap();
    producer.reset().unwrap();
    let action = HostValue::Record {
        ty: producer.type_id(tapped).unwrap(),
        fields: vec![],
    };
    let outcome = producer
        .receive_dispatch(&encode_dispatch(0, 0, &[(0, action.clone())]).unwrap())
        .unwrap();
    assert!(outcome.events.is_empty());
    assert!(outcome.stale[0].reason.contains("epoch 0"));
    // In the new epoch, dispatch sequences start at 0 again.
    let outcome = producer
        .receive_dispatch(&encode_dispatch(1, 0, &[(0, action)]).unwrap())
        .unwrap();
    assert_eq!(outcome.events.len(), 1);
}

#[test]
fn a_handler_type_is_sent_before_the_handler() {
    let (schema, tapped) = button_schema();
    let mut producer = ReferenceProducer::new(schema);
    let bytes = producer.update(&button("h1-1")).unwrap();
    let decoded = decode_batch(&bytes).unwrap();
    let action_id = producer.type_id(tapped).unwrap();
    // The action type gets its id before the component type whose field names it.
    assert_eq!(decoded.types[0].id, action_id);
    assert_eq!(decoded.types[1].fields[1].action_type, Some(action_id));
}

// ----------------------------------------------------------------------------- validation

#[test]
fn a_malformed_batch_leaves_the_mirror_unchanged() {
    let mut s = Strings::default();
    let types = vec![element(&mut s, 0, namespace::HTML, "div", &["class"])];
    let b0 = batch(
        header(0, 0, false),
        types,
        vec![],
        vec![
            Op::Create {
                node: 0,
                ty: Some(0),
                fields: vec![],
            },
            Op::Root(Value::Node(0)),
        ],
        vec![],
        &mut s,
    );
    let mut mirror = applied(&[b0.encode()]);
    let before = mirror.read_tagged();
    let (x, y) = (s.str("x"), s.str("y"));
    let b1 = batch(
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
                node: 7,
                field: 0,
                value: Value::Int(1),
            },
        ],
        vec![],
        &mut s,
    );
    let error = mirror.apply(&b1.encode()).unwrap_err();
    assert!(error.0.contains("op 2"), "{error}");
    assert_eq!(mirror.read_tagged(), before);
    assert_eq!(mirror.next_sequence(), 1);
}

#[test]
fn structural_errors_are_refused() {
    let good = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(Value::Int(1))],
        vec![],
        &mut Strings::default(),
    )
    .encode();
    // Every cut of the batch is refused.
    for len in (0..good.len()).step_by(4) {
        assert!(
            decode_batch(&good[..len]).is_err(),
            "a batch cut to {len} bytes decodes"
        );
    }
    let mut bad = good.clone();
    bad[8] = 2; // a reserved flag bit
    assert!(decode_batch(&bad).is_err());
    // A string end offset past the blob, before a last offset that matches, is refused, not a
    // panic.
    let mut s = Strings::default();
    let two = Value::List(vec![s.str("a"), s.str("b")]);
    let mut strings = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(two)],
        vec![],
        &mut s,
    )
    .encode();
    strings[40..44].copy_from_slice(&100u32.to_le_bytes());
    assert!(decode_batch(&strings)
        .unwrap_err()
        .0
        .contains("past the blob"));
    assert!(HostMirror::new().apply(&strings).is_err());
    let mut bad = good.clone();
    bad[4 * 12] = 14; // op code 14 is reserved
    assert!(
        decode_batch(&bad).unwrap_err().0.contains("op code"),
        "{:?}",
        decode_batch(&bad)
    );
}

/// The cells of a one-op batch's op, after the header (7), the empty string section (2), the type
/// and template counts and the op count (1 each).
fn op_cells(op: Op) -> Vec<u32> {
    let bytes = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![op.clone()],
        vec![],
        &mut Strings::default(),
    )
    .encode();
    let cells: Vec<u32> = bytes
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(decode_batch(&bytes).unwrap().ops, vec![op]);
    // Less the free section's count.
    cells[12..cells.len() - 1].to_vec()
}

#[test]
fn an_op_word_packs_the_op_code_and_the_field() {
    // SET of string 40 on node 7's field 2: the op word, the node and the string's tag cell.
    let cells = op_cells(Op::Set {
        node: 7,
        field: 2,
        value: Value::Str(40),
    });
    assert_eq!(cells, vec![0x24, 7, 0x285]);
}

#[test]
fn a_field_that_does_not_fit_escapes() {
    let cells = op_cells(Op::Set {
        node: 7,
        field: 0x1000_0000,
        value: Value::Empty,
    });
    assert_eq!(cells, vec![0xFFFF_FFF4, 0x1000_0000, 7, 1]);
    // The largest field that fits does not escape.
    let cells = op_cells(Op::Set {
        node: 7,
        field: 0x0FFF_FFFE,
        value: Value::Empty,
    });
    assert_eq!(cells, vec![0xFFFF_FFE4, 7, 1]);
}

#[test]
fn small_ints_take_one_cell_and_large_ints_three() {
    assert_eq!(op_cells(Op::Root(Value::Int(5))), vec![1, 0x5D]);
    assert_eq!(op_cells(Op::Root(Value::Int(-1))), vec![1, 0xFFFF_FFFD]);
    assert_eq!(
        op_cells(Op::Root(Value::Int(-(1 << 27)))),
        vec![1, 0x8000_000D]
    );
    assert_eq!(
        op_cells(Op::Root(Value::Int((1 << 27) - 1))),
        vec![1, 0x7FFF_FFFD]
    );
    assert_eq!(
        op_cells(Op::Root(Value::Int(1 << 27))),
        vec![1, 3, 0x0800_0000, 0]
    );
    assert_eq!(
        op_cells(Op::Root(Value::Int(-(1 << 27) - 1))),
        vec![1, 3, 0xF7FF_FFFF, 0xFFFF_FFFF]
    );
}

#[test]
fn packed_cells_refuse_reserved_bits_and_bad_escapes() {
    let refused = |cells: &[u32], message: &str| {
        let bytes = batch(
            header(0, 0, false),
            vec![],
            vec![],
            vec![Op::Free(0)],
            vec![],
            &mut Strings::default(),
        )
        .encode();
        let mut all: Vec<u32> = bytes
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        all.splice(12..13, cells.iter().copied());
        all[6] = all.len() as u32;
        let bytes: Vec<u8> = all.iter().flat_map(|c| c.to_le_bytes()).collect();
        let error = decode_batch(&bytes).unwrap_err();
        assert!(error.0.contains(message), "{error}");
    };
    refused(&[0x11, 0x5D], "reserved bits");
    refused(&[1, 0x11], "reserved bits");
    refused(&[1, 0x13, 0, 0], "reserved bits");
    refused(&[1, 0x22], "not 0 or 1");
    refused(&[0xFFFF_FFF9, 5], "fits in the packed cell");
    refused(&[0xFFFF_FFF9, 0xFFFF_FFFF], "none");
    refused(&[1, 3, 5, 0], "small int");
    refused(&[1, 14], "unknown value tag 14");
    refused(&[15], "unknown op code 15");
}

#[test]
fn absent_is_refused_outside_set_and_value_holes() {
    let ok = batch(
        header(0, 0, false),
        vec![],
        vec![],
        vec![Op::Root(Value::Absent)],
        vec![],
        &mut Strings::default(),
    );
    assert!(decode_batch(&ok.encode()).unwrap_err().0.contains("absent"));
}

// ----------------------------------------------------------------------------- determinism

#[test]
fn two_runs_write_the_same_bytes() {
    let rows: Vec<(i64, &str)> = (1..=50).map(|i| (i, "label")).collect();
    let run = || {
        let mut producer = ReferenceProducer::new(rows_schema());
        let mut out = producer.update(&rows_page(&rows, 3)).unwrap();
        out.extend(producer.update(&rows_page(&rows[..20], 7)).unwrap());
        out
    };
    assert_eq!(run(), run());
}

#[test]
fn nan_and_negative_zero_are_deterministic() {
    let mut producer = ReferenceProducer::new(Schema::new());
    let nan_a = f64::from_bits(0x7FF0_0000_0000_0001);
    let bytes = producer
        .update(&NxValue::Array(vec![
            NxValue::Float(nan_a),
            NxValue::Float(-0.0),
            NxValue::Float32(0.1),
        ]))
        .unwrap();
    let Op::Root(Value::List(items)) = &ops(&bytes)[0] else {
        panic!()
    };
    assert_eq!(items[0], Value::Float(0x7FF8_0000_0000_0000));
    assert_eq!(items[1], Value::Float((-0.0f64).to_bits()));
    assert_eq!(items[2], Value::Float(f64::from(0.1f32).to_bits()));
}
