//! The stream-template derivation, on the templates sections the compiler emits.

use nx_change_stream::templates::{
    derive, Derivation, Derived, HoleSource, StreamTemplate, TemplateIds,
};
use nx_change_stream::wire::{hole_kind, namespace, type_kind};
use nx_change_stream::Schema;
use nx_codegen::{build_codegen_program, build_nx_ir_artifacts, NxIrEmitOptions};
use nx_ir::{IrItem, NxIrArtifact, NxIrTemplate};
use nx_program::{build_program_artifact_from_source, ProgramBuildContext};
use nx_value::NxValue;

/// The image of a one-module program, and its schema.
fn compile(source: &str) -> (NxIrArtifact, Schema) {
    let artifact =
        build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
            .expect("the program builds");
    let program = build_codegen_program(&artifact).expect("a codegen program");
    let module = build_nx_ir_artifacts(&program, &NxIrEmitOptions::default())
        .expect("an image")
        .remove(0);
    let schema = Schema::from_modules(&[&module]).expect("a schema");
    (module, schema)
}

/// The template whose root is the construction in the body of the declaration named `name`, or,
/// with `tag`, the template whose root is an element with that tag in it.
fn template<'a>(module: &'a NxIrArtifact, name: &str, tag: Option<&str>) -> &'a NxIrTemplate {
    module
        .templates
        .as_ref()
        .expect("a templates section")
        .templates
        .iter()
        .find(|t| {
            module.declaration_name(t.declaration) == Some(name)
                && tag.is_none_or(|tag| root_tag(module, t) == Some(tag))
        })
        .unwrap_or_else(|| panic!("no template of {name}"))
}

fn root_tag<'a>(module: &'a NxIrArtifact, template: &NxIrTemplate) -> Option<&'a str> {
    let node = module.nodes[template.root as usize].as_list()?;
    if node.first()?.as_int()? != nx_ir::kinds::node::ELEMENT {
        return None;
    }
    let tag = node.get(2).and_then(IrItem::as_int)?;
    Some(module.strings[tag as usize].as_str())
}

fn stream(derived: &Derived) -> &StreamTemplate {
    match &derived.root {
        Derivation::Template(t) => t,
        other => panic!("{other:?}"),
    }
}

fn field(schema: &Schema, t: &StreamTemplate, tnode: usize, name: &str) -> u32 {
    schema.get(t.tnodes[tnode].ty).field_index(name).unwrap()
}

const ROW_VIEW: &str = r#"
type Row = { id: int label: string }

let RowView(row: Row, selected: boolean) = <tr class={if selected { "danger" } else { "" }}>
  <td class="col-md-1">{row.id}</td>
  <td class="col-md-4"><a class="lbl">{row.label}</a></td>
  <td class="col-md-1"><a class="remove"><span class="glyphicon glyphicon-remove" /></a></td>
  <td class="col-md-6" />
</tr>
"#;

#[test]
fn row_view_has_three_addressable_tnodes() {
    let (module, mut schema) = compile(ROW_VIEW);
    let ir = template(&module, "RowView", None);
    let derived = derive(&mut schema, &module, ir, namespace::HTML).unwrap();
    let t = stream(&derived);
    assert_eq!(t.tnodes.len(), 8);
    let addressable: Vec<usize> = t
        .tnodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.addressable)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(addressable, [0, 1, 3]);
    let (class, content) = (
        field(&schema, t, 0, "class"),
        field(&schema, t, 0, "content"),
    );
    let holes: Vec<(u32, u32, Option<u32>, u32)> = t
        .holes
        .iter()
        .map(|h| (h.tnode, h.field, h.position, h.kind))
        .collect();
    assert_eq!(
        holes,
        [
            (0, class, None, hole_kind::VALUE),
            (1, content, Some(0), hole_kind::ITEMS),
            (3, content, Some(0), hole_kind::ITEMS)
        ]
    );
    assert_eq!(
        t.tnodes[1].statics,
        [(class, None, NxValue::String("col-md-1".into()))]
    );
    assert_eq!(t.holes[0].source, HoleSource::Hole { tnode: 0, hole: 0 });
}

const CARD: &str = r#"
component <Card title: object content body?: object+ /> = {
  <section>{body}</section>
}

let hole() = <div><Card title="Hi" /></div>
let props() = <div><Card title=<span class="t" />><a class="x" /></Card></div>
let alone() = <Card title="Hi"><a class="x" /></Card>
"#;

#[test]
fn a_component_in_a_template_becomes_a_hole() {
    let (module, mut schema) = compile(CARD);
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "hole", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    assert_eq!(t.tnodes.len(), 1);
    assert_eq!(t.holes.len(), 1);
    let content = field(&schema, t, 0, "content");
    assert_eq!(
        (t.holes[0].field, t.holes[0].position, t.holes[0].kind),
        (content, Some(0), hole_kind::ITEMS)
    );
    assert_eq!(t.holes[0].source, HoleSource::Component { tnode: 1 });
}

#[test]
fn an_authored_components_content_is_its_own_template_and_its_props_are_not_structure() {
    let (module, mut schema) = compile(CARD);
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "props", None),
        namespace::HTML,
    )
    .unwrap();
    assert_eq!(stream(&derived).tnodes.len(), 1);
    assert_eq!(derived.content.len(), 1);
    // The div (0), the Card (1), its title's span (2) and its content's a (3).
    assert_eq!(derived.content[0].0, 3);
    let body = stream(&derived.content[0].1);
    assert_eq!(schema.get(body.tnodes[0].ty).name, "a");
    assert_eq!(
        body.tnodes[0].statics,
        [(0, None, NxValue::String("x".into()))]
    );
}

#[test]
fn an_authored_component_at_the_root_has_no_template() {
    let (module, mut schema) = compile(CARD);
    let card = schema.by_module_name("main.nx", "Card").unwrap();
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "alone", None),
        namespace::HTML,
    )
    .unwrap();
    assert_eq!(derived.root, Derivation::ComponentBody { component: card });
    assert_eq!(derived.content.len(), 1);
}

const RECORDS: &str = r#"
type Options = { color: string }
external component <Chart options: Options />

let options(c: string) = <Options color={c} />
let fixed() = <Chart options=<Options color="red" /> />
let held(c: string) = <Chart options=<Options color={c} /> />
"#;

#[test]
fn a_template_of_inline_records_is_sent_inline() {
    let (module, mut schema) = compile(RECORDS);
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "options", None),
        namespace::HTML,
    )
    .unwrap();
    assert_eq!(derived.root, Derivation::Inline);
}

#[test]
fn an_inline_record_folds_into_its_parent() {
    let (module, mut schema) = compile(RECORDS);
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "fixed", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    assert_eq!(t.tnodes.len(), 1);
    assert_eq!(
        schema.get(t.tnodes[0].ty).kind,
        type_kind::EXTERNAL_COMPONENT
    );
    let NxValue::Record {
        type_name,
        properties,
    } = &t.tnodes[0].statics[0].2
    else {
        panic!("{:?}", t.tnodes[0].statics)
    };
    assert_eq!(type_name.as_deref(), Some("Options"));
    assert_eq!(properties["color"], NxValue::String("red".into()));

    let derived = derive(
        &mut schema,
        &module,
        template(&module, "held", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    assert_eq!(t.holes.len(), 1);
    assert_eq!(t.holes[0].source, HoleSource::InlineRecord { tnode: 1 });
    assert_eq!(t.holes[0].kind, hole_kind::VALUE);
}

#[test]
fn a_spread_is_a_value_hole_per_field_and_shared_fields_merge() {
    // `size` has two sources: the spread, and the default when the spread does not set it.
    let (module, mut schema) = compile(
        r#"
external component <Item label: string size: int = 2 />
let shared(more: boolean) = <Item label="a" if more { size=5 } />
let alone(on: boolean) = <td if on { class="a" title="b" } />
"#,
    );
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "shared", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    let (label, size) = (field(&schema, t, 0, "label"), field(&schema, t, 0, "size"));
    assert_eq!(
        t.tnodes[0].statics,
        [(label, None, NxValue::String("a".into()))]
    );
    assert_eq!(t.holes.len(), 1);
    assert_eq!(t.holes[0].field, size);
    assert_eq!(
        t.holes[0].source,
        HoleSource::Merged(vec![
            HoleSource::SpreadField {
                tnode: 0,
                hole: 0,
                field: size
            },
            HoleSource::Hole { tnode: 0, hole: 1 },
        ])
    );

    // A spread alone: one value hole per field it can set.
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "alone", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    assert_eq!(t.holes.len(), 2);
    assert!(t
        .holes
        .iter()
        .all(|h| h.kind == hole_kind::VALUE && h.position.is_none()));
}

#[test]
fn a_default_becomes_a_value_hole() {
    let (module, mut schema) = compile(
        r#"
let base = 2
type Item = { label: string size: int = {base * 2} }
external component <Chart item: Item />
let root(text: string) = <Chart item=<Item label={text} /> />
"#,
    );
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "root", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    // The Item holds a hole, so it is one value hole in the Chart's field.
    assert_eq!(t.holes.len(), 1);
    assert_eq!(t.holes[0].kind, hole_kind::VALUE);
    assert_eq!(t.holes[0].source, HoleSource::InlineRecord { tnode: 1 });

    let (module, mut schema) = compile(
        r#"
let base = 2
external component <Chart label: string size: int = {base * 2} />
let root(text: string) = <Chart label={text} />
"#,
    );
    let ir = template(&module, "root", None);
    let derived = derive(&mut schema, &module, ir, namespace::HTML).unwrap();
    let t = stream(&derived);
    let size = field(&schema, t, 0, "size");
    let default = t.holes.iter().find(|h| h.field == size).unwrap();
    assert_eq!(default.kind, hole_kind::VALUE);
    assert_eq!(default.source, HoleSource::Hole { tnode: 0, hole: 1 });
}

#[test]
fn a_number_at_a_float32_field_is_read_rounded() {
    let (module, mut schema) = compile(
        r#"
type Swatch = { l: float32 where in 0.0..=1.0 c: float32 w: float64 n: int alpha: float32 = 0.7 }
external component <Paint swatch: Swatch />
let root() = <Paint swatch=<Swatch l=0.623 c=0.1 w=2 n=3 /> />
"#,
    );
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "root", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    let NxValue::Record { properties, .. } = &t.tnodes[0].statics[0].2 else {
        panic!("{:?}", t.tnodes[0].statics)
    };
    assert_eq!(properties["l"], NxValue::Float32(0.623));
    assert_eq!(f64::from(0.623f32), 0.6230000257492065);
    assert_eq!(properties["c"], NxValue::Float32(0.1));
    assert_eq!(properties["alpha"], NxValue::Float32(0.7));
    assert_eq!(properties["w"], NxValue::Float(2.0));
    assert_eq!(properties["n"], NxValue::Int(3));
}

#[test]
fn each_namespace_context_is_its_own_template() {
    let (module, mut schema) = compile(
        r#"
let icon() = <svg><a class="x" /></svg>
let link() = <a class="y" />
"#,
    );
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "icon", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    assert_eq!(schema.get(t.tnodes[1].ty).ns, namespace::SVG);

    let a = template(&module, "link", Some("a"));
    let in_svg = derive(&mut schema, &module, a, namespace::SVG).unwrap();
    let in_html = derive(&mut schema, &module, a, namespace::HTML).unwrap();
    assert_ne!(stream(&in_svg).tnodes[0].ty, stream(&in_html).tnodes[0].ty);
    let mut ids = TemplateIds::default();
    assert_eq!(ids.id("main.nx", 7, namespace::SVG), (0, true));
    assert_eq!(ids.id("main.nx", 7, namespace::HTML), (1, true));
    assert_eq!(ids.id("main.nx", 7, namespace::SVG), (0, false));
}

/// A corpus program's images, in link order.
fn corpus_program(dir: &std::path::Path) -> Vec<NxIrArtifact> {
    let program: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("program.json")).unwrap()).unwrap();
    let mut entries: Vec<_> = std::fs::read_dir(dir.join("expected"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(".stripped.nxir"))
        .collect();
    entries.sort();
    let modules: Vec<NxIrArtifact> = entries
        .iter()
        .map(|path| {
            nx_ir::NxIrImage::open(&std::fs::read(path).unwrap())
                .unwrap()
                .to_artifact()
        })
        .collect();
    let order = nx_change_stream::link_order(&modules, program["entry"].as_str().unwrap());
    order
        .into_iter()
        .map(|index| modules[index].clone())
        .collect()
}

fn corpus_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance")
}

#[test]
fn every_corpus_template_derives() {
    let mut dirs: Vec<_> = std::fs::read_dir(corpus_dir())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("program.json").exists())
        .collect();
    dirs.sort();
    let mut derived = 0;
    for dir in dirs {
        let modules = corpus_program(&dir);
        let linked: Vec<&NxIrArtifact> = modules.iter().collect();
        let mut schema = Schema::from_modules(&linked).unwrap();
        for module in &modules {
            for ir in &module.templates.as_ref().unwrap().templates {
                derive(&mut schema, module, ir, namespace::HTML).unwrap_or_else(|e| {
                    panic!("{}: template at node {}: {e:?}", dir.display(), ir.root)
                });
                derived += 1;
            }
        }
    }
    assert!(derived > 100, "only {derived} templates derived");
}

/// Renames the declaration a construction node references to one no schema holds.
fn rename_reference(module: &mut NxIrArtifact, node: u32) {
    module.strings.push("Missing".to_string());
    let name = (module.strings.len() - 1) as i64;
    let IrItem::List(entry) = &mut module.nodes[node as usize] else {
        panic!("node {node} is not a list")
    };
    // A reference is two operands in the model: the slot, then the name.
    entry[2] = IrItem::Int(name);
}

/// The `two-module` corpus program's images and schema, and `app/main.nx`'s index in them.
fn two_module() -> (Vec<NxIrArtifact>, Schema) {
    let modules = corpus_program(&corpus_dir().join("two-module"));
    let schema = Schema::from_modules(&modules.iter().collect::<Vec<_>>()).unwrap();
    (modules, schema)
}

#[test]
fn a_linked_modules_template_reads_its_declarations_and_defaults() {
    let (modules, mut schema) = two_module();
    let main = &modules[0];
    assert_eq!(main.modules[0].identity, "app/main.nx");
    // <Card Title={nameOf(user())} />: Card is declared in shared/model.nx, and its Theme default
    // is a default hole whose node is none.
    let derived = derive(
        &mut schema,
        main,
        template(main, "root", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    let card = schema.get(t.tnodes[0].ty);
    assert_eq!(
        (card.name.as_str(), card.module.as_deref(), card.kind),
        (
            "Card",
            Some("shared/model.nx"),
            type_kind::EXTERNAL_COMPONENT
        )
    );
    let holes: Vec<_> = t
        .holes
        .iter()
        .map(|h| (h.field, h.kind, h.source.clone()))
        .collect();
    assert_eq!(
        holes,
        [
            (0, hole_kind::VALUE, HoleSource::Hole { tnode: 0, hole: 0 }),
            (1, hole_kind::VALUE, HoleSource::Hole { tnode: 0, hole: 1 }),
        ]
    );
    // <Card Title="hi" Theme={Theme.dark} />: a linked union's constant case is a static entry.
    let derived = derive(
        &mut schema,
        main,
        template(main, "card", None),
        namespace::HTML,
    )
    .unwrap();
    assert_eq!(
        stream(&derived).tnodes[0].statics,
        [
            (0, None, NxValue::String("hi".into())),
            (1, None, NxValue::String("dark".into()))
        ]
    );
}

/// `card`'s template with its `Theme.dark` static entry held as a child tnode instead, as the
/// section may hold a linked union's constant case.
fn card_with_case_tnode(main: &NxIrArtifact) -> (NxIrTemplate, u32) {
    let mut ir = template(main, "card", None).clone();
    let case = ir.statics.remove(1);
    ir.nodes[0].static_count = 1;
    ir.nodes.push(nx_ir::NxIrTemplateNode {
        node: case.node,
        shape: nx_ir::NONE,
        parent: 0,
        field: case.field,
        position: nx_ir::NONE,
        static_start: 1,
        static_count: 0,
        hole_start: 0,
        hole_count: 0,
    });
    (ir, case.node)
}

#[test]
fn a_linked_constant_case_held_as_a_tnode_is_a_static_value() {
    let (modules, mut schema) = two_module();
    let (ir, _) = card_with_case_tnode(&modules[0]);
    let derived = derive(&mut schema, &modules[0], &ir, namespace::HTML).unwrap();
    let t = stream(&derived);
    assert_eq!(t.tnodes.len(), 1);
    assert!(t.holes.is_empty());
    assert_eq!(
        t.tnodes[0].statics,
        [
            (0, None, NxValue::String("hi".into())),
            (1, None, NxValue::String("dark".into()))
        ]
    );
}

#[test]
fn a_union_case_the_schema_does_not_hold_is_one_hole() {
    let (mut modules, mut schema) = two_module();
    let (ir, node) = card_with_case_tnode(&modules[0]);
    rename_reference(&mut modules[0], node);
    let derived = derive(&mut schema, &modules[0], &ir, namespace::HTML).unwrap();
    let t = stream(&derived);
    assert_eq!(
        t.tnodes[0].statics,
        [(0, None, NxValue::String("hi".into()))]
    );
    let holes: Vec<_> = t
        .holes
        .iter()
        .map(|h| (h.field, h.position, h.kind, h.source.clone()))
        .collect();
    assert_eq!(
        holes,
        [(
            1,
            None,
            hole_kind::VALUE,
            HoleSource::InlineRecord { tnode: 1 }
        )]
    );
}

#[test]
fn a_record_the_schema_does_not_hold_is_one_hole() {
    // <Chart options=<Options color="red" /> />, with Options renamed to a type no schema holds:
    // the record has no holes, but it is still one hole that carries the whole value.
    let (mut module, mut schema) = compile(RECORDS);
    let ir = template(&module, "fixed", None).clone();
    rename_reference(&mut module, ir.nodes[1].node);
    let derived = derive(&mut schema, &module, &ir, namespace::HTML).unwrap();
    let t = stream(&derived);
    assert_eq!(t.tnodes.len(), 1);
    assert!(t.tnodes[0].statics.is_empty());
    let holes: Vec<_> = t
        .holes
        .iter()
        .map(|h| (h.field, h.position, h.kind, h.source.clone()))
        .collect();
    assert_eq!(
        holes,
        [(
            0,
            None,
            hole_kind::VALUE,
            HoleSource::InlineRecord { tnode: 1 }
        )]
    );
}

#[test]
fn a_prelude_range_is_one_hole() {
    let (module, mut schema) = compile(
        r#"
external component <Paint r: object />
let root(n: int) = <Paint r={1..n} />
"#,
    );
    let derived = derive(
        &mut schema,
        &module,
        template(&module, "root", None),
        namespace::HTML,
    )
    .unwrap();
    let t = stream(&derived);
    let holes: Vec<_> = t.holes.iter().map(|h| (h.kind, h.source.clone())).collect();
    assert_eq!(
        holes,
        [(hole_kind::VALUE, HoleSource::InlineRecord { tnode: 1 })]
    );
}

#[test]
fn template_ids_are_per_module() {
    // Both modules of `two-module` have a template 0; each gets its own id.
    let (modules, _) = two_module();
    let mut ids = TemplateIds::default();
    let [main, shared] = [&modules[0], &modules[1]].map(|m| m.modules[0].identity.as_str());
    assert_eq!(shared, "shared/model.nx");
    assert_eq!(ids.id(main, 0, namespace::HTML), (0, true));
    assert_eq!(ids.id(shared, 0, namespace::HTML), (1, true));
    assert_eq!(ids.id(main, 0, namespace::HTML), (0, false));
    assert_eq!(ids.id(main, 0, namespace::SVG), (2, true));
}
