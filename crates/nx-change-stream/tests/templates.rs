//! The stream-template derivation, on hand-built IR templates.

use nx_change_stream::schema::{SchemaField, SchemaType};
use nx_change_stream::templates::{
    derive, Derivation, Derived, HoleSource, IrConstruct, IrHole, IrHoleKind, IrStatic, IrTemplate,
    IrTnode, StreamTemplate, TemplateIds,
};
use nx_change_stream::wire::{hole_kind, namespace, type_kind};
use nx_change_stream::Schema;
use nx_value::NxValue;

const MODULE: &str = "rows.nx";

/// The rows page's shapes, plus a Card (authored, `title` and content `body`), a Chart
/// (external, `options`), an Options record (`color`) and an Item record (`label`, `size`).
fn schema() -> (Schema, usize, usize, usize) {
    let mut schema = Schema::new();
    schema.add_module_shapes(
        MODULE,
        [
            ("tr", vec!["class", "content"]),
            ("td", vec!["class", "content"]),
            ("a", vec!["class", "content"]),
            ("span", vec!["class"]),
            ("div", vec!["content", "title"]),
            ("svg", vec!["content"]),
        ]
        .into_iter()
        .map(|(t, n)| (t.to_string(), n.into_iter().map(String::from).collect()))
        .collect(),
    );
    let mut card = SchemaType::record(
        MODULE,
        "Card",
        vec![SchemaField::any("title"), SchemaField::any("body")],
    );
    card.kind = type_kind::AUTHORED_COMPONENT;
    card.fields[1].content = true;
    let card = schema.declare(card);
    let options = schema.declare(SchemaType::record(
        MODULE,
        "Options",
        vec![SchemaField::any("color")],
    ));
    let mut chart = SchemaType::record(MODULE, "Chart", vec![SchemaField::any("options")]);
    chart.kind = type_kind::EXTERNAL_COMPONENT;
    let chart = schema.declare(chart);
    (schema, card, options, chart)
}

fn el(tag: &str, parent: Option<usize>, field: Option<u32>, position: Option<u32>) -> IrTnode {
    IrTnode {
        construct: IrConstruct::Element {
            module: MODULE.into(),
            tag: tag.into(),
        },
        parent,
        field,
        position,
        statics: vec![],
        holes: vec![],
    }
}

fn of(
    construct: IrConstruct,
    parent: Option<usize>,
    field: Option<u32>,
    position: Option<u32>,
) -> IrTnode {
    IrTnode {
        construct,
        parent,
        field,
        position,
        statics: vec![],
        holes: vec![],
    }
}

fn st(field: u32, position: Option<u32>, value: &str) -> IrStatic {
    IrStatic {
        field,
        position,
        value: NxValue::String(value.into()),
    }
}

fn hole(kind: IrHoleKind, field: Option<u32>, position: Option<u32>) -> IrHole {
    IrHole {
        kind,
        field,
        position,
    }
}

fn template(derived: &Derived) -> &StreamTemplate {
    match &derived.root {
        Derivation::Template(t) => t,
        other => panic!("{other:?}"),
    }
}

/// `RowView`'s `tr`, as `add-template-ir` gives it.
fn row_view() -> IrTemplate {
    let (class, content) = (0, 1);
    let mut tr = el("tr", None, None, None);
    tr.holes.push(hole(IrHoleKind::Value, Some(class), None));
    let mut td0 = el("td", Some(0), Some(content), Some(0));
    td0.statics.push(st(class, None, "col-md-1"));
    td0.holes
        .push(hole(IrHoleKind::Items, Some(content), Some(0)));
    let mut td1 = el("td", Some(0), Some(content), Some(1));
    td1.statics.push(st(class, None, "col-md-4"));
    let mut a1 = el("a", Some(2), Some(content), Some(0));
    a1.statics.push(st(class, None, "lbl"));
    a1.holes
        .push(hole(IrHoleKind::Items, Some(content), Some(0)));
    let mut td2 = el("td", Some(0), Some(content), Some(2));
    td2.statics.push(st(class, None, "col-md-1"));
    let mut a2 = el("a", Some(4), Some(content), Some(0));
    a2.statics.push(st(class, None, "remove"));
    let mut span = el("span", Some(5), Some(content), Some(0));
    span.statics
        .push(st(class, None, "glyphicon glyphicon-remove"));
    let mut td3 = el("td", Some(0), Some(content), Some(3));
    td3.statics.push(st(class, None, "col-md-6"));
    IrTemplate {
        tnodes: vec![tr, td0, td1, a1, td2, a2, span, td3],
    }
}

#[test]
fn row_view_has_three_addressable_tnodes() {
    let (mut schema, ..) = schema();
    let derived = derive(&mut schema, &row_view(), namespace::HTML).unwrap();
    let t = template(&derived);
    assert_eq!(t.tnodes.len(), 8);
    let addressable: Vec<usize> = t
        .tnodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.addressable)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(addressable, [0, 1, 3]);
    let holes: Vec<(u32, u32, Option<u32>, u32)> = t
        .holes
        .iter()
        .map(|h| (h.tnode, h.field, h.position, h.kind))
        .collect();
    assert_eq!(
        holes,
        [
            (0, 0, None, hole_kind::VALUE),
            (1, 1, Some(0), hole_kind::ITEMS),
            (3, 1, Some(0), hole_kind::ITEMS)
        ]
    );
    assert_eq!(
        t.tnodes[1].statics,
        [(0, None, NxValue::String("col-md-1".into()))]
    );
}

#[test]
fn a_component_in_a_template_becomes_a_hole() {
    // <div><Card title="Hi" /></div>, with Card authored.
    let (mut schema, card, ..) = schema();
    let mut card_node = of(IrConstruct::Component(card), Some(0), Some(0), Some(0));
    card_node.statics.push(st(0, None, "Hi"));
    let ir = IrTemplate {
        tnodes: vec![el("div", None, None, None), card_node],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    let t = template(&derived);
    assert_eq!(t.tnodes.len(), 1);
    assert_eq!(t.holes.len(), 1);
    assert_eq!(
        (t.holes[0].field, t.holes[0].position, t.holes[0].kind),
        (0, Some(0), hole_kind::ITEMS)
    );
    assert_eq!(t.holes[0].source, HoleSource::Component { tnode: 1 });
}

#[test]
fn an_authored_components_content_is_its_own_template_and_its_props_are_not_structure() {
    // <div><Card title=<span class="t" />><a class="x" /></Card></div>
    let (mut schema, card, ..) = schema();
    let mut title = el("span", Some(1), Some(0), None);
    title.statics.push(st(0, None, "t"));
    let mut body = el("a", Some(1), Some(1), Some(0));
    body.statics.push(st(0, None, "x"));
    let ir = IrTemplate {
        tnodes: vec![
            el("div", None, None, None),
            of(IrConstruct::Component(card), Some(0), Some(0), Some(0)),
            title,
            body,
        ],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    assert_eq!(template(&derived).tnodes.len(), 1);
    assert_eq!(derived.content.len(), 1);
    assert_eq!(derived.content[0].0, 3);
    let body = template(&derived.content[0].1);
    assert_eq!(schema.get(body.tnodes[0].ty).name, "a");
}

#[test]
fn an_authored_component_at_the_root_has_no_template() {
    let (mut schema, card, ..) = schema();
    let ir = IrTemplate {
        tnodes: vec![
            of(IrConstruct::Component(card), None, None, None),
            el("a", Some(0), Some(1), Some(0)),
        ],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    assert_eq!(derived.root, Derivation::ComponentBody { component: card });
    assert_eq!(derived.content.len(), 1);
}

#[test]
fn a_template_of_inline_records_is_sent_inline() {
    let (mut schema, _, options, _) = schema();
    let mut record = of(IrConstruct::Record(options), None, None, None);
    record.holes.push(hole(IrHoleKind::Value, Some(0), None));
    let derived = derive(
        &mut schema,
        &IrTemplate {
            tnodes: vec![record],
        },
        namespace::HTML,
    )
    .unwrap();
    assert_eq!(derived.root, Derivation::Inline);
}

#[test]
fn an_inline_record_folds_into_its_parent() {
    // <Chart options=<Options color="red" /> /> and <Chart options=<Options color={c} /> />.
    let (mut schema, _, options, chart) = schema();
    let mut static_options = of(IrConstruct::Record(options), Some(0), Some(0), None);
    static_options.statics.push(st(0, None, "red"));
    let ir = IrTemplate {
        tnodes: vec![
            of(IrConstruct::Component(chart), None, None, None),
            static_options,
        ],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    let t = template(&derived);
    assert_eq!(t.tnodes.len(), 1);
    let NxValue::Record {
        type_name,
        properties,
    } = &t.tnodes[0].statics[0].2
    else {
        panic!()
    };
    assert_eq!(type_name.as_deref(), Some("Options"));
    assert_eq!(properties["color"], NxValue::String("red".into()));

    let mut holed_options = of(IrConstruct::Record(options), Some(0), Some(0), None);
    holed_options
        .holes
        .push(hole(IrHoleKind::Value, Some(0), None));
    let ir = IrTemplate {
        tnodes: vec![
            of(IrConstruct::Component(chart), None, None, None),
            holed_options,
        ],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    let t = template(&derived);
    assert_eq!(t.holes.len(), 1);
    assert_eq!(t.holes[0].source, HoleSource::InlineRecord { tnode: 1 });
    assert_eq!(t.holes[0].kind, hole_kind::VALUE);
}

#[test]
fn a_spread_is_a_value_hole_per_field_and_shared_fields_merge() {
    // <div title="x" if a { title="y" content-less } />: title has a static and a spread source.
    let (mut schema, ..) = schema();
    let mut div = el("div", None, None, None);
    div.statics.push(st(1, None, "x"));
    div.holes
        .push(hole(IrHoleKind::Spread { fields: vec![1] }, None, Some(1)));
    let derived = derive(
        &mut schema,
        &IrTemplate { tnodes: vec![div] },
        namespace::HTML,
    )
    .unwrap();
    let t = template(&derived);
    assert!(t.tnodes[0].statics.is_empty());
    assert_eq!(t.holes.len(), 1);
    let title = schema.get(t.tnodes[0].ty).field_index("title").unwrap();
    assert_eq!(t.holes[0].field, title);
    assert_eq!(
        t.holes[0].source,
        HoleSource::Merged(vec![
            HoleSource::Static {
                tnode: 0,
                field: title
            },
            HoleSource::SpreadField {
                tnode: 0,
                hole: 0,
                field: title
            },
        ])
    );

    // A spread alone: one value hole per field it can set.
    let mut td = el("td", None, None, None);
    td.holes.push(hole(
        IrHoleKind::Spread { fields: vec![0, 1] },
        None,
        Some(0),
    ));
    let t = derive(
        &mut schema,
        &IrTemplate { tnodes: vec![td] },
        namespace::HTML,
    )
    .unwrap();
    let t = template(&t);
    assert_eq!(t.holes.len(), 2);
    assert!(t
        .holes
        .iter()
        .all(|h| h.kind == hole_kind::VALUE && h.position.is_none()));
}

#[test]
fn a_default_becomes_a_value_hole() {
    let (mut schema, _, _, chart) = schema();
    let mut node = of(IrConstruct::Component(chart), None, None, None);
    node.holes.push(hole(
        IrHoleKind::Default { conditional: false },
        Some(0),
        None,
    ));
    let derived = derive(
        &mut schema,
        &IrTemplate { tnodes: vec![node] },
        namespace::HTML,
    )
    .unwrap();
    let t = template(&derived);
    assert_eq!(t.holes[0].kind, hole_kind::VALUE);
    assert_eq!(t.holes[0].source, HoleSource::Hole { tnode: 0, hole: 0 });
}

#[test]
fn each_namespace_context_is_its_own_template() {
    // <svg><a class="x" /></svg> in HTML: the a is SVG. An <a /> template alone in an SVG context
    // and in an HTML context gives two templates with two types.
    let (mut schema, ..) = schema();
    let ir = IrTemplate {
        tnodes: vec![
            el("svg", None, None, None),
            el("a", Some(0), Some(0), Some(0)),
        ],
    };
    let derived = derive(&mut schema, &ir, namespace::HTML).unwrap();
    let t = template(&derived);
    assert_eq!(schema.get(t.tnodes[1].ty).ns, namespace::SVG);

    let a = IrTemplate {
        tnodes: vec![el("a", None, None, None)],
    };
    let in_svg = derive(&mut schema, &a, namespace::SVG).unwrap();
    let in_html = derive(&mut schema, &a, namespace::HTML).unwrap();
    assert_ne!(
        template(&in_svg).tnodes[0].ty,
        template(&in_html).tnodes[0].ty
    );
    let mut ids = TemplateIds::default();
    assert_eq!(ids.id(7, namespace::SVG), (0, true));
    assert_eq!(ids.id(7, namespace::HTML), (1, true));
    assert_eq!(ids.id(7, namespace::SVG), (0, false));
}
