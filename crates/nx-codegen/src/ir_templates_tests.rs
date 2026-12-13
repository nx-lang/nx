//! Template extraction tests, one per scenario of the `ir-templates` delta, over the explained
//! templates block; and the reader's checks of the section, each refusal with its diagnostic.

use crate::ir::NxIrEmitOptions;
use crate::{build_codegen_program, build_nx_ir_artifacts};
use nx_ir::kinds::template::{CONDITIONAL, DEFAULT, HANDLER_FIELD, ITEMS, SPREAD, VALUE};
use nx_ir::{
    explain_nx_ir, explain_nx_ir_stats, write_nx_ir_image, IrItem, NxIrArtifact, NxIrHole,
    NxIrImage, NxIrImageError, NxIrTemplates, NONE,
};
use nx_program::{
    build_program_artifact_from_source, build_workspace_program_artifact, NxWorkspace,
    NxWorkspaceModule, ProgramArtifact, ProgramBuildContext,
};

fn artifacts(artifact: &ProgramArtifact, modules: Option<Vec<String>>) -> Vec<NxIrArtifact> {
    let program = build_codegen_program(artifact).expect("codegen program");
    build_nx_ir_artifacts(
        &program,
        &NxIrEmitOptions {
            modules,
            ..NxIrEmitOptions::default()
        },
    )
    .expect("nx ir")
}

fn entry(source: &str) -> NxIrArtifact {
    let artifact =
        build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
            .expect("program artifact should build");
    artifacts(&artifact, None).remove(0)
}

fn workspace_entry(files: &[(&str, &str)], entry: &str) -> NxIrArtifact {
    let modules = files
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, entry, &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"));
    artifacts(&artifact, None).remove(0)
}

fn templates(artifact: &NxIrArtifact) -> &NxIrTemplates {
    artifact.templates.as_ref().expect("a templates section")
}

/// The explained templates block, with its lines' indentation kept.
fn block(artifact: &NxIrArtifact) -> String {
    let text = explain_nx_ir(artifact).expect("explain");
    // The image opens, so the reader accepts what the emitter wrote.
    let bytes = write_nx_ir_image(artifact).expect("image");
    NxIrImage::open(&bytes).unwrap_or_else(|error| panic!("{error}\n{text}"));
    text.split_once("\ntemplates\n")
        .map(|(_, block)| block.to_string())
        .unwrap_or_default()
}

fn assert_line(text: &str, line: &str) {
    assert!(
        text.lines().any(|candidate| candidate.trim() == line),
        "expected the line {line:?} in:\n{text}"
    );
}

/// The lines of the template whose root line is `root`.
fn template_lines<'a>(text: &'a str, root: &str) -> Vec<&'a str> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("  template ") {
            inside = false;
        }
        if line.trim().starts_with(root) && line.starts_with("    <") {
            inside = true;
        }
        if inside {
            lines.push(line.trim());
        }
    }
    lines
}

/// The `kind @node` of the hole a line shows, with its node index replaced by `n`.
fn hole_kinds(text: &str, label: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix(&format!("{label}={{hole ")))
        .map(|rest| {
            let rest = rest.split_once(": ").map(|(_, rest)| rest).unwrap_or(rest);
            rest.trim_end_matches('}')
                .split(' ')
                .map(|word| if word.starts_with('@') { "@n" } else { word })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

const ROW_VIEW: &str = r#"
type Row = { id: int label: string }

let RowView(row: Row, selected: boolean) = <tr class={if selected { "danger" } else { "" }}>
  <td class="col-md-1">{row.id}</td>
  <td class="col-md-4"><a>{row.label}</a></td>
  <td class="col-md-1"><a><span class="remove" /></a></td>
  <td class="col-md-6" />
</tr>

let page(selected: int, rows?: Row+) = <div class="container">
  <div class="jumbotron"><h1>{"NX rows"}</h1></div>
  <table class="table">
    <tbody>
      {for row in rows { RowView(row, row.id == selected) }}
    </tbody>
  </table>
</div>
"#;

#[test]
fn every_construction_belongs_to_one_template_node_and_bags_to_none() {
    let artifact = entry(
        r#"
let root(flag: boolean) = <a x=1 if flag { y=<b /> } else { y=<c /> }><d /><e><f /></e></a>
"#,
    );
    let constructions = artifact
        .nodes
        .iter()
        .filter_map(IrItem::as_list)
        .filter(|node| {
            node.first().and_then(IrItem::as_int) == Some(nx_ir::kinds::node::ELEMENT)
                && artifact.strings[node[2].as_int().unwrap() as usize] != "$bindings"
        })
        .count();
    let tnodes: usize = templates(&artifact)
        .templates
        .iter()
        .map(|template| template.nodes.len())
        .sum();
    assert_eq!(constructions, 6);
    assert_eq!(tnodes, 6);
    // `<b />` and `<c />` are values in bags, not children, so each is a root of its own.
    assert_eq!(templates(&artifact).templates.len(), 3);
}

#[test]
fn literal_properties_are_static_and_content_reads_are_items_holes() {
    let text = block(&entry(ROW_VIEW));
    let row = template_lines(&text, "<tr>");
    // The `class` string and the row's text are scalars, so their holes carry the mark.
    assert!(row
        .iter()
        .any(|line| line.starts_with("class={hole 0: value scalar @")));
    assert!(row
        .iter()
        .any(|line| *line == "content[0]=<td> @0" || line.starts_with("content[0]=<td>")));
    assert_line(&text, "class=\"col-md-1\"");
    assert!(hole_kinds(&text, "content[0]").contains(&"items scalar @n".to_string()));
}

#[test]
fn a_for_and_a_call_split_the_template() {
    let artifact = entry(ROW_VIEW);
    let text = block(&artifact);
    let page = template_lines(&text, "<div>");
    // The divs down to the tbody are one template, and the `for` is an items hole in the tbody.
    assert!(
        page.iter()
            .any(|line| line.starts_with("content[0]=<tbody>")),
        "{page:?}"
    );
    assert!(page
        .iter()
        .any(|line| line.starts_with("content[0]={hole ") && line.contains(": items @")));
    // The tr at the top of RowView's body is a root of its own, and no template node is a call.
    assert!(text.lines().any(|line| line.starts_with("    <tr> @")));
    for template in &templates(&artifact).templates {
        for tnode in &template.nodes {
            let kind = artifact.nodes[tnode.node as usize].as_list().unwrap()[0]
                .as_int()
                .unwrap();
            assert_ne!(kind, nx_ir::kinds::node::CALL);
        }
    }
}

#[test]
fn a_conditional_branch_holds_its_own_template() {
    let artifact = entry(
        r#"
type Frame = { header: object }
let root(wide: boolean) = <Frame header={if wide { <Wide /> } else { <Narrow /> }} />
"#,
    );
    let text = block(&artifact);
    assert_eq!(hole_kinds(&text, "header"), vec!["value @n".to_string()]);
    assert!(text.lines().any(|line| line.starts_with("    <Wide> @")));
    assert!(text.lines().any(|line| line.starts_with("    <Narrow> @")));
}

#[test]
fn a_constant_case_is_static_and_a_case_with_fields_is_a_child() {
    let text = block(&entry(
        r#"
type ThemeMode = light | dark
type LoadState =
  | idle
  | loaded { count: int }
type Panel = { mode: ThemeMode state: LoadState }
let root(n: int) = <Panel mode={ThemeMode.light} state=<LoadState.loaded count={n} /> />
"#,
    ));
    assert_line(&text, "mode=ThemeMode.light");
    assert!(text
        .lines()
        .any(|line| line.trim().starts_with("state=<LoadState.loaded> @")));
    assert_eq!(hole_kinds(&text, "count"), vec!["value @n".to_string()]);
}

#[test]
fn text_bound_to_a_string_content_field_is_one_value_hole() {
    let artifact = entry(
        r#"
type Card = { title: string content body: string }
let root(name: string, n: int) = <Card title="t">Hello {name} and {n}</Card>
"#,
    );
    let text = block(&artifact);
    assert_eq!(hole_kinds(&text, "body"), vec!["value @n".to_string()]);
    let template = &templates(&artifact).templates[0];
    let hole = template
        .holes
        .iter()
        .find(|hole| hole.kind == VALUE)
        .unwrap();
    let node = artifact.nodes[hole.node as usize].as_list().unwrap();
    assert_eq!(node[0].as_int(), Some(nx_ir::kinds::node::BINARY));
    assert_eq!(node[1].as_int(), Some(nx_ir::kinds::binary::CONCAT));
}

#[test]
fn a_literal_normalization_wraps_is_a_hole() {
    let text = block(&entry(
        r#"
type Tags = { many: int+ }
let root() = <Tags many=3 />
"#,
    ));
    assert_eq!(hole_kinds(&text, "many"), vec!["value @n".to_string()]);
}

#[test]
fn update_record_fields_are_holes() {
    let text = block(&entry(
        r#"
type Note = { open: boolean note?: string }
let root() = <Note.Update open={false} note={} />
"#,
    ));
    assert_eq!(hole_kinds(&text, "open"), vec!["value @n".to_string()]);
    assert_eq!(hole_kinds(&text, "note"), vec!["value @n".to_string()]);
}

#[test]
fn a_record_field_is_addressed_by_its_flattened_position() {
    let artifact = entry(
        r#"
abstract type Base = { id: int }
type Item extends Base = { label: string }
let root(name: string) = <Item id={1} label={name} />
"#,
    );
    let template = &templates(&artifact).templates[0];
    let mut fields: Vec<u32> = template
        .statics
        .iter()
        .map(|entry| entry.field)
        .chain(template.holes.iter().map(|hole| hole.field))
        .collect();
    fields.sort();
    assert_eq!(fields, vec![0, 1]);
    let text = block(&artifact);
    assert_line(&text, "id=1");
    assert_eq!(hole_kinds(&text, "label"), vec!["value @n".to_string()]);
    assert_eq!(template.statics[0].field, 0);
}

#[test]
fn element_properties_share_one_shape_per_tag() {
    let artifact = entry(
        r#"
let a() = <td class="a" />
let b(n: int) = <td class="b" colspan={n} />
"#,
    );
    let section = templates(&artifact);
    assert_eq!(section.shapes.len(), 1);
    let names: Vec<&str> = section.shapes[0]
        .names
        .iter()
        .map(|name| artifact.strings[*name as usize].as_str())
        .collect();
    assert_eq!(names, vec!["class", "colspan"]);
    for template in &section.templates {
        assert!(template
            .statics
            .iter()
            .any(|entry| entry.field == 0 && entry.position == NONE));
    }
}

#[test]
fn a_property_set_only_through_a_bag_is_in_the_shape() {
    let artifact = entry(r#"let root(selected: boolean) = <td if selected { class="danger" } />"#);
    let section = templates(&artifact);
    let names: Vec<&str> = section.shapes[0]
        .names
        .iter()
        .map(|name| artifact.strings[*name as usize].as_str())
        .collect();
    assert_eq!(names, vec!["class"]);
}

#[test]
fn a_handler_property_addresses_the_emit_list() {
    let artifact = entry(
        r#"
action Saved = { }
action Cancelled = { }
external component <Editor emits { Saved Cancelled } />
component <Dialog /> = {
  state { open: boolean = true }
  <Editor onCancelled=<State.Update open={false} /> />
}
"#,
    );
    let editor = templates(&artifact)
        .templates
        .iter()
        .find(|template| {
            artifact.strings[artifact.nodes[template.root as usize].as_list().unwrap()[2]
                .as_int()
                .unwrap() as usize]
                == "Editor"
        })
        .expect("the Editor template");
    assert_eq!(editor.holes.len(), 1);
    assert_eq!(editor.holes[0].kind, VALUE);
    assert_eq!(editor.holes[0].field, HANDLER_FIELD | 1);
    assert_eq!(editor.holes[0].field, 0x4000_0001);
    // The State.Update in the handler's body is a template whose frame names the handler.
    let update = templates(&artifact)
        .templates
        .iter()
        .find(|template| template.handler != NONE)
        .expect("a template in the handler body");
    assert_eq!(
        artifact.nodes[update.handler as usize].as_list().unwrap()[0].as_int(),
        Some(nx_ir::kinds::node::ACTION_HANDLER)
    );
    assert!(block(&artifact)
        .lines()
        .any(|line| line.trim().starts_with("onCancelled={hole 0: value @")));
}

#[test]
fn a_spread_wins_over_a_default() {
    let artifact = entry(
        r#"
type Item = { label: string size: int = 2 }
let root(more: boolean) = <Item label="a" if more { size=5 } />
"#,
    );
    let template = &templates(&artifact).templates[0];
    let spread = template
        .holes
        .iter()
        .find(|hole| hole.kind == SPREAD)
        .unwrap();
    assert_eq!(template.spread_fields[spread.extra as usize], vec![1]);
    let default = template
        .holes
        .iter()
        .find(|hole| hole.kind == DEFAULT)
        .unwrap();
    assert_eq!(default.field, 1);
    assert_eq!(default.extra & CONDITIONAL, CONDITIONAL);
    assert!(template.statics.iter().all(|entry| entry.field != 1));
    let text = block(&artifact);
    assert_eq!(
        hole_kinds(&text, "size"),
        vec!["default @n conditional".to_string()]
    );
}

#[test]
fn two_spreads_keep_written_order() {
    let artifact = entry(
        r#"let root(a: boolean, b: boolean) = <td if a { class="x" } colspan=2 if b { title="y" } />"#,
    );
    let template = &templates(&artifact).templates[0];
    let positions: Vec<u32> = template
        .holes
        .iter()
        .filter(|hole| hole.kind == SPREAD)
        .map(|hole| hole.position)
        .collect();
    assert_eq!(positions, vec![0, 2]);
}

#[test]
fn a_literal_default_becomes_a_static_entry() {
    let artifact = entry(
        r#"
type Button = { label: string size: int = 2 }
let root(text: string) = <Button label={text} />
"#,
    );
    let text = block(&artifact);
    assert_line(&text, "size=2");
}

const SWATCH: &str = r#"
type Swatch = {
  l: float32 where in 0.0..=1.0
  c: float32
  h: float32 where >= 0.0 && < 360.0
  alpha: float32 where in 0.0..=1.0 = 0.7
  steps: int32 where in 1..=10 = 4
  wide: float64 = 0.1
}
let root(hue: float32) = <Swatch l=0.623 c=0.1 h={hue} />
"#;

#[test]
fn a_float32_decimal_is_a_static_entry_rounded_when_read() {
    let artifact = entry(SWATCH);
    let text = block(&artifact);
    // A literal at a `float32` field, constrained or not, is static. The compiler writes it at the
    // field's width, `0.623` rounded to the nearest `float32`; a consumer rounds it once more, which
    // leaves it as it is.
    assert_line(&text, "l=0.6230000257492065");
    assert_line(&text, "c=0.10000000149011612");
    assert_eq!(hole_kinds(&text, "h"), vec!["value @n".to_string()]);
    // The same holds for literal defaults, and for a constrained integer the compiler checked.
    assert_line(&text, "alpha=0.699999988079071");
    assert_line(&text, "steps=4");
    assert_line(&text, "wide=0.1");
    let template = &templates(&artifact).templates[0];
    let l = template
        .statics
        .iter()
        .find(|entry| entry.field == 0)
        .unwrap();
    let node = artifact.nodes[l.node as usize].as_list().unwrap();
    let constant = artifact.constants[node[1].as_int().unwrap() as usize]
        .as_list()
        .unwrap();
    assert_eq!(constant[1], IrItem::Float(f64::from(0.623_f32)));
}

#[test]
fn an_in_range_literal_in_a_constrained_content_list_is_static() {
    // The type checker proves each item against the item type's constraint, so each is static;
    // an item outside it does not compile (`nx-types`' value-constraint tests).
    let text = block(&entry(
        r#"
type M = { content xs?: (int where in 1..=8)+ }
type F = { content ys?: (float32 where >= 0.0)+ }
let ints() = <M>{3}{8}</M>
let floats() = <F>{0.1}{2}</F>
"#,
    ));
    assert_line(&text, "xs[0]=3");
    assert_line(&text, "xs[1]=8");
    assert_line(&text, "ys[0]=0.10000000149011612");
    assert_line(&text, "ys[1]=2.0");
}

#[test]
fn a_default_that_reads_the_environment_is_a_default_hole() {
    let artifact = entry(
        r#"
environment space: float32 = 4.0
external component <Gap gap: float32 = {env.space * 2} />
let root() = <Gap />
"#,
    );
    let text = block(&artifact);
    assert_eq!(hole_kinds(&text, "gap"), vec!["default @n".to_string()]);
    let template = &templates(&artifact).templates[0];
    let hole = template
        .holes
        .iter()
        .find(|hole| hole.kind == DEFAULT)
        .unwrap();
    let component = artifact
        .declarations
        .iter()
        .filter_map(IrItem::as_list)
        .find(|declaration| artifact.strings[declaration[1].as_int().unwrap() as usize] == "Gap")
        .unwrap();
    let props = component[2].as_list().unwrap();
    assert_eq!(
        props[0].as_list().unwrap()[2].as_int(),
        Some(i64::from(hole.node))
    );
}

#[test]
fn a_linked_declarations_default_is_resolved_at_link_time() {
    let artifact = workspace_entry(
        &[
            (
                "app.nx",
                "import \"./ui.nx\"\nlet root(text: string) = <Button label={text} />\n",
            ),
            (
                "ui.nx",
                "export type Button = { label: string size: int = 2 }\n",
            ),
        ],
        "app.nx",
    );
    let template = &templates(&artifact).templates[0];
    let hole = template
        .holes
        .iter()
        .find(|hole| hole.kind == DEFAULT)
        .unwrap();
    assert_eq!(hole.node, NONE);
    assert_eq!(
        hole_kinds(&block(&artifact), "#1"),
        vec!["default linked".to_string()]
    );
}

#[test]
fn content_mixes_static_items_child_nodes_and_holes_in_order() {
    let artifact = entry(
        r#"let root(count: int, more: boolean) = <p>{"Total: "}<b>{count}</b>{if more { <i>more</i> }}</p>"#,
    );
    let template = &templates(&artifact).templates[templates(&artifact).templates.len() - 1];
    assert_eq!(template.statics[0].position, 0);
    assert_eq!(template.nodes[1].position, 1);
    let items = template.holes.iter().find(|hole| hole.tnode == 0).unwrap();
    assert_eq!((items.kind, items.position), (ITEMS, 2));
}

#[test]
fn one_item_on_a_many_valued_content_field_is_positioned() {
    let artifact = entry(
        r#"
type Panel = { content kids?: object+ }
let root(n: int) = <Panel>{n}</Panel>
"#,
    );
    let template = &templates(&artifact).templates[0];
    assert_eq!(template.holes[0].kind, ITEMS);
    assert_eq!(template.holes[0].position, 0);
}

#[test]
fn other_sections_keep_their_indices() {
    for source in [ROW_VIEW, READER, MORE_RULES] {
        let with = entry(source);
        let without = crate::ir_templates::without_templates(|| entry(source));
        assert!(without.templates.is_none());
        // Every table but the string table is the one compiling without templates gives, and the
        // string table only grows at its end.
        // A module whose holes carry a mark lists `template-marks-v1` as well, last.
        let mut tables = with.clone();
        tables.templates = None;
        tables.strings.truncate(without.strings.len());
        tables
            .required_features
            .retain(|feature| feature != nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
        assert_eq!(tables, without);
        assert!(with.strings.len() >= without.strings.len());
    }
}

#[test]
fn compilation_is_deterministic_and_appends_template_strings_last() {
    let first = entry(ROW_VIEW);
    let second = entry(ROW_VIEW);
    assert_eq!(
        write_nx_ir_image(&first).unwrap(),
        write_nx_ir_image(&second).unwrap()
    );
    // `content` is named only by the shapes, and `template-marks-v1` only by the feature list
    // because a hole carries a mark, so they are the last strings, and dropping them with the
    // section and the feature leaves the image the other sections describe.
    assert_eq!(
        &first.strings[first.strings.len() - 2..],
        ["content", nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1]
    );
    let mut without = first.clone();
    without.templates = None;
    without.strings.truncate(without.strings.len() - 2);
    without
        .required_features
        .retain(|feature| feature != nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
    let bytes = write_nx_ir_image(&without).expect("image");
    let image = NxIrImage::open(&bytes).expect("the image without its templates opens");
    assert!(!image.has_templates());
}

#[test]
fn stats_count_templates_nodes_statics_and_holes() {
    // The statistics `docs/nx-ir-format.md` gives for its worked example.
    assert_eq!(
        explain_nx_ir_stats(&entry(ROW_VIEW)).expect("stats"),
        "module main.nx\n\
         templates 2\n\
         template nodes 13 (mean 6.50 per template, max 8)\n\
         static entries 9\n\
         holes 4 (value 1, items 3, default 0 with 0 conditional, spread 0)\n\
         binding bags 0\n"
    );
}

#[test]
fn stats_reproduce_the_large_catalog_census() {
    let image = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/ir-conformance/large-catalog/expected/input.nx.nxir"),
    )
    .expect("the large-catalog image");
    assert_eq!(
        nx_ir::explain_nx_ir_image_stats(&image).expect("stats"),
        LARGE_CATALOG_STATS
    );
}

/// `nxlang ir explain --stats` of the large-catalog screen, as the PR records it.
const LARGE_CATALOG_STATS: &str = "module input.nx
templates 13
template nodes 80 (mean 6.15 per template, max 56)
static entries 243
holes 102 (value 24, items 3, default 75 with 0 conditional, spread 0)
binding bags 0
";

// ------------------------------------------------------------------------------------------------
// The reader's checks
// ------------------------------------------------------------------------------------------------

/// The image of `artifact` after `damage`, opened.
fn open_damaged(
    artifact: &NxIrArtifact,
    damage: impl FnOnce(&mut NxIrTemplates),
) -> Result<(), NxIrImageError> {
    let mut artifact = artifact.clone();
    damage(artifact.templates.as_mut().expect("templates"));
    let bytes = write_nx_ir_image(&artifact).expect("image");
    NxIrImage::open(&bytes).map(|_| ())
}

/// An image the reader refuses, as `specs/ir-templates/refused/` keeps it.
struct RefusedImage {
    name: &'static str,
    /// What the reader says of the section, without the diagnostic's frame.
    message: String,
    bytes: Vec<u8>,
}

/// A module and the revision of a library it is refused linking with, as
/// `specs/ir-templates/refused/link/` keeps the pair.
struct RefusedLink {
    name: &'static str,
    declaration: &'static str,
    message: String,
    module: Vec<u8>,
    library: Vec<u8>,
}

/// The refusals the tests below make. Each test asserts its own; the corpus test at the end of
/// the file collects them all and keeps them as files every reader runs.
#[derive(Default)]
struct Refusals {
    images: Vec<RefusedImage>,
    links: Vec<RefusedLink>,
}

impl Refusals {
    /// Asserts that the reader refuses `bytes` with `nx-ir-templates` naming `needle`.
    fn refused_image(&mut self, name: &'static str, bytes: Vec<u8>, needle: &str) {
        match NxIrImage::open(&bytes).map(|_| ()) {
            Err(NxIrImageError::Templates(message)) => {
                assert!(
                    message.contains(needle),
                    "{name}: expected {needle:?} in {message:?}"
                );
                self.images.push(RefusedImage {
                    name,
                    message,
                    bytes,
                });
            }
            other => panic!("{name}: expected nx-ir-templates naming {needle:?}, got {other:?}"),
        }
    }

    /// Asserts that the reader refuses the image of `artifact` after `damage`.
    fn refused(
        &mut self,
        name: &'static str,
        artifact: &NxIrArtifact,
        needle: &str,
        damage: impl FnOnce(&mut NxIrTemplates),
    ) {
        let mut artifact = artifact.clone();
        damage(artifact.templates.as_mut().expect("templates"));
        let bytes = write_nx_ir_image(&artifact).expect("image");
        self.refused_image(name, bytes, needle);
    }

    /// Asserts that linking `app`, compiled against `ui`, with the `ui.nx` compiled from `other`
    /// fails with `nx-ir-templates-link`, naming `app.nx`, a template and `declaration`.
    fn link_refused(
        &mut self,
        name: &'static str,
        app: &str,
        ui: &str,
        other: &str,
        declaration: &'static str,
    ) {
        let (module, library) = link_pair(app, ui, other);
        self.link_refused_images(name, module, library, declaration);
    }

    /// Asserts that linking the image `module` of `app.nx` with the image `library` of `ui.nx`
    /// fails with `nx-ir-templates-link`, naming `app.nx`, a template and `declaration`.
    fn link_refused_images(
        &mut self,
        name: &'static str,
        module: Vec<u8>,
        library: Vec<u8>,
        declaration: &'static str,
    ) {
        let error = link_images(&module, &library).expect_err("linking is refused");
        let message = templates_link_message(name, &error, declaration);
        self.links.push(RefusedLink {
            name,
            declaration,
            message,
            module,
            library,
        });
    }
}

/// Makes a test of each function that takes the refusals it makes, and collects them all.
macro_rules! refusal_tests {
    ($($name:ident),* $(,)?) => {
        mod refuses {
            $(
                #[test]
                fn $name() {
                    super::$name(&mut super::Refusals::default());
                }
            )*
        }

        fn all_refusals() -> Refusals {
            let mut sink = Refusals::default();
            $($name(&mut sink);)*
            sink
        }
    };
}

refusal_tests!(
    each_malformed_section_is_refused_with_nx_ir_templates,
    entry_rules_are_checked,
    the_reader_refuses_entries_out_of_order,
    the_reader_refuses_a_spread_list_its_bags_do_not_set,
    the_reader_refuses_a_child_cut_out_into_a_template_of_its_own,
    the_reader_refuses_template_nodes_out_of_pre_order,
    the_reader_checks_a_static_number_at_a_float32_field,
    the_reader_refuses_each_remaining_entry_rule,
    several_items_on_a_single_valued_content_field_are_positioned,
    an_empty_array_static_at_a_content_position_is_refused,
    a_section_with_cells_after_its_tables_is_refused,
    a_linked_declaration_that_lost_a_default_is_refused_at_link,
    a_linked_declaration_that_gained_a_default_is_refused_at_link,
    a_field_reference_outside_the_linked_field_list_is_refused_at_link,
    a_linked_union_case_that_is_no_longer_constant_is_refused_at_link,
    a_linked_union_case_that_became_constant_is_refused_at_link,
    a_literal_that_is_no_longer_the_linked_fields_value_is_refused_at_link,
    a_linked_content_field_that_moved_or_admits_many_is_refused_at_link,
    deferred_markup_is_checked_at_link_like_any_template,
    a_linked_emit_list_that_changed_is_refused_at_link,
    the_reader_refuses_a_mark_where_ir_templates_allows_none,
    the_reader_checks_the_marks_against_the_feature,
    a_false_alias_mark_fails_linking,
    an_alias_of_a_slot_bound_twice_fails_linking,
);

const READER: &str = r#"
type Item = { label: string size: int = 2 tone: string = "plain" }
let other() = <Item label="b" />
let root(text: string, more: boolean) = <box title="t">
  <Item label={text} if more { size=5 } />
  <span class="x">{text}</span>
</box>
"#;

#[test]
fn a_valid_section_opens_and_reads_back() {
    let artifact = entry(READER);
    let bytes = write_nx_ir_image(&artifact).expect("image");
    let image = NxIrImage::open(&bytes).expect("a valid section");
    assert!(image.has_templates());
    assert_eq!(image.templates().as_ref(), artifact.templates.as_ref());
    assert_eq!(image.to_artifact(), artifact);
    let section = templates(&artifact);
    for (index, template) in section.templates.iter().enumerate() {
        assert_eq!(image.template_for_root(template.root), Some(index));
        assert_eq!(
            image.template(index).and_then(|cells| cells.get(3)),
            Some(template.root)
        );
    }
    assert_eq!(image.template_for_root(u32::MAX - 1), None);
}

#[test]
fn an_image_without_the_section_still_opens() {
    let mut artifact = entry(READER);
    artifact.templates = None;
    let bytes = write_nx_ir_image(&artifact).expect("image");
    let image = NxIrImage::open(&bytes).expect("an image without templates");
    assert!(!image.has_templates());
    assert_eq!(image.template_count(), 0);
    assert_eq!(image.template_for_root(0), None);
}

fn each_malformed_section_is_refused_with_nx_ir_templates(sink: &mut Refusals) {
    let artifact = entry(READER);
    // A construction left out of the section, named.
    let first = templates(&artifact).templates[0]
        .nodes
        .iter()
        .map(|n| n.node)
        .min()
        .unwrap();
    sink.refused(
        "construction-left-out",
        &artifact,
        &format!("node {first} is a construction that no template node describes"),
        |t| {
            t.templates.remove(0);
        },
    );
    sink.refused(
        "templates-out-of-root-order",
        &artifact,
        "not after the template before it",
        |t| {
            t.templates.swap(0, 1);
        },
    );
    sink.refused(
        "root-not-template-node-0",
        &artifact,
        "root is not template node 0's node",
        |t| {
            t.templates[0].root += 1;
        },
    );
    sink.refused("declaration-out-of-range", &artifact, "declaration", |t| {
        t.templates[0].declaration = 99;
    });
    sink.refused(
        "handler-not-an-action-handler",
        &artifact,
        "is not an actionHandler node",
        |t| {
            t.templates[0].handler = t.templates[0].root;
        },
    );
    sink.refused("case-of-no-union", &artifact, "is not a case", |t| {
        t.templates[0].case = 0;
    });
    let last = templates(&artifact).templates.len() - 1;
    sink.refused("runs-do-not-follow", &artifact, "runs do not follow", |t| {
        t.templates[last].nodes[0].static_start = 1;
    });
    sink.refused(
        "parent-not-before-child",
        &artifact,
        "does not follow a parent before it",
        |t| {
            t.templates[last].nodes[1].parent = 1;
        },
    );
}

fn entry_rules_are_checked(sink: &mut Refusals) {
    let artifact = entry(READER);
    let last = templates(&artifact).templates.len() - 1;
    let box_template = &templates(&artifact).templates[last];
    let item = box_template
        .nodes
        .iter()
        .position(|tnode| tnode.shape == NONE)
        .expect("the Item node");
    let item_tnode = box_template.nodes[item];
    let spread = (item_tnode.hole_start..item_tnode.hole_start + item_tnode.hole_count)
        .find(|index| box_template.holes[*index as usize].kind == SPREAD)
        .unwrap() as usize;
    let default = (item_tnode.hole_start..item_tnode.hole_start + item_tnode.hole_count)
        .find(|index| box_template.holes[*index as usize].kind == DEFAULT)
        .unwrap() as usize;
    // A static entry whose node is not a literal.
    sink.refused("static-not-a-literal", &artifact, "is not a literal", |t| {
        let template = &mut t.templates[last];
        let hole = template
            .holes
            .iter()
            .find(|h| h.kind == VALUE)
            .unwrap()
            .node;
        template.statics[0].node = hole;
    });
    // A conditional default whose field no spread can set, and a default that should be.
    sink.refused(
        "default-not-conditional-under-a-spread",
        &artifact,
        "conditional",
        |t| {
            t.templates[last].holes[default].extra = 0;
        },
    );
    sink.refused(
        "spread-list-emptied",
        &artifact,
        "not the fields its bags set",
        |t| {
            t.templates[last].spread_fields[0].clear();
        },
    );
    // A spread hole's list out of range, and at another position.
    sink.refused(
        "spread-list-out-of-range",
        &artifact,
        "field list is out of range",
        |t| {
            t.templates[last].holes[spread].extra = 9;
        },
    );
    sink.refused(
        "spread-at-another-position",
        &artifact,
        "is not one spread hole",
        |t| {
            t.templates[last].holes[spread].position = 7;
        },
    );
    // A field reference with bit 31, and the handler bit on a record.
    sink.refused("field-reference-bit-31", &artifact, "bit 31", |t| {
        t.templates[last].holes[default].field |= 1 << 31;
    });
    sink.refused("handler-bit-on-a-record", &artifact, "handler bit", |t| {
        t.templates[last].holes[default].field |= HANDLER_FIELD;
    });
    // A field outside the declaration, and a property addressed as the wrong field.
    sink.refused(
        "field-outside-the-declaration",
        &artifact,
        "outside the field list",
        |t| {
            t.templates[last].holes[default].field = 9;
        },
    );
    // A default hole whose node is not the declared default, and one with node none locally.
    sink.refused(
        "default-hole-not-the-declared-default",
        &artifact,
        "not its declared default",
        |t| {
            t.templates[last].holes[default].node = t.templates[last].root;
        },
    );
    sink.refused(
        "default-hole-node-none-locally",
        &artifact,
        "not its declared default",
        |t| {
            t.templates[last].holes[default].node = NONE;
        },
    );
    // A left-out defaulted field with no default entry.
    sink.refused(
        "defaulted-field-without-an-entry",
        &artifact,
        "default entries",
        |t| {
            let template = &mut t.templates[last];
            let tnode = template.nodes[item];
            let statics =
                tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize;
            let tone = statics
                .clone()
                .find(|index| template.statics[*index].field == 2)
                .unwrap();
            template.statics.remove(tone);
            template.nodes[item].static_count -= 1;
            for later in item + 1..template.nodes.len() {
                template.nodes[later].static_start -= 1;
            }
        },
    );
    // An element without its shape, and with another tag's.
    sink.refused("element-without-a-shape", &artifact, "no shape", |t| {
        t.templates[last].nodes[0].shape = NONE;
    });
    sink.refused(
        "element-with-another-tags-shape",
        &artifact,
        "shape is not the shape",
        |t| {
            let other = t.templates[last]
                .nodes
                .iter()
                .rposition(|n| n.shape != NONE)
                .unwrap();
            t.templates[last].nodes[0].shape = t.templates[last].nodes[other].shape;
        },
    );
    // A content item at the wrong position, and an items hole where a value hole belongs.
    sink.refused(
        "content-item-at-the-wrong-position",
        &artifact,
        "wrong position",
        |t| {
            let template = &mut t.templates[last];
            let child = template.nodes.iter().position(|n| n.position == 1).unwrap();
            template.nodes[child].position = 5;
        },
    );
    sink.refused(
        "value-hole-on-many-content",
        &artifact,
        "hole where the other kind belongs",
        |t| {
            let template = &mut t.templates[last];
            let items = template.holes.iter().position(|h| h.kind == ITEMS).unwrap();
            template.holes[items].kind = VALUE;
        },
    );
    // A hole naming another template node.
    sink.refused(
        "hole-names-another-template-node",
        &artifact,
        "names another template node",
        |t| {
            t.templates[last].holes[default].tnode = 0;
        },
    );
}

// ------------------------------------------------------------------------------------------------
// The order rules, the frame of a spread, and the rules the reader enforces in depth
// ------------------------------------------------------------------------------------------------

/// The runs of every tnode of `template`, recomputed from their counts.
fn retile(template: &mut nx_ir::NxIrTemplate) {
    let (mut statics, mut holes) = (0, 0);
    for tnode in &mut template.nodes {
        tnode.static_start = statics;
        tnode.hole_start = holes;
        statics += tnode.static_count;
        holes += tnode.hole_count;
    }
}

/// The template of `artifact` whose root is the construction written in declaration `name`.
fn template_in(artifact: &NxIrArtifact, name: &str) -> usize {
    let declaration = artifact
        .declarations
        .iter()
        .position(|declaration| {
            let entry = declaration.as_list().unwrap();
            artifact.strings[entry[1].as_int().unwrap() as usize] == name
        })
        .unwrap();
    templates(artifact)
        .templates
        .iter()
        .position(|template| template.declaration as usize == declaration)
        .unwrap()
}

const ORDER: &str = r#"
let two(): int = { 2 }
type Card = { title: string body: string size: int = {two()} tone: string = "plain" }
let root(a: string, b: string) = <Card title={a} body={b} />
let tags(a: string, b: string) = <p class="x" title="y">{a}{b}</p>
let spread(on: boolean) = <td if on { class="a" title="b" } />
let nested(text: string) = <div><span><i>{text}</i></span><b /></div>
"#;

fn the_reader_refuses_entries_out_of_order(sink: &mut Refusals) {
    let artifact = entry(ORDER);
    // Two static entries swapped, so they are not sorted by field and position.
    let tags = template_in(&artifact, "tags");
    sink.refused(
        "statics-swapped",
        &artifact,
        "is not after the one before it by field",
        |t| {
            t.templates[tags].statics.swap(0, 1);
        },
    );
    // Two items holes swapped, against the order of the content items they hold.
    sink.refused(
        "items-holes-swapped",
        &artifact,
        "out of the order of the entries",
        |t| {
            t.templates[tags].holes.swap(0, 1);
        },
    );
    // A default hole moved before the value holes.
    let root = template_in(&artifact, "root");
    sink.refused(
        "default-hole-before-value-holes",
        &artifact,
        "out of the order of the entries",
        |t| {
            let template = &mut t.templates[root];
            let default = template
                .holes
                .iter()
                .position(|hole| hole.kind == DEFAULT)
                .unwrap();
            let hole = template.holes.remove(default);
            template.holes.insert(0, hole);
        },
    );
}

fn the_reader_refuses_a_spread_list_its_bags_do_not_set(sink: &mut Refusals) {
    let artifact = entry(ORDER);
    let spread = template_in(&artifact, "spread");
    // A field repeated in the list, and a field dropped from it.
    sink.refused(
        "spread-list-repeats-a-field",
        &artifact,
        "not the fields its bags set",
        |t| {
            let list = &mut t.templates[spread].spread_fields[0];
            list.push(list[0]);
        },
    );
    sink.refused(
        "spread-list-drops-a-field",
        &artifact,
        "not the fields its bags set",
        |t| {
            t.templates[spread].spread_fields[0].pop();
        },
    );
}

fn the_reader_refuses_a_child_cut_out_into_a_template_of_its_own(sink: &mut Refusals) {
    let artifact = entry(ORDER);
    let nested = template_in(&artifact, "nested");
    // The `b` child of the `div` becomes the root of a template, and the `div` holds it in an
    // items hole. The `b` template comes first, by root, so its root is what the reader refuses.
    sink.refused(
        "child-cut-into-a-template-held-by-a-hole",
        &artifact,
        "is a property value or content item of another construction",
        |t| {
            let template = &mut t.templates[nested];
            let child = template.nodes.len() - 1;
            let b = template.nodes.remove(child);
            template.holes.push(NxIrHole {
                kind: ITEMS,
                tnode: 0,
                field: b.field,
                position: b.position,
                node: b.node,
                extra: 0,
            });
            template.nodes[0].hole_count += 1;
            retile(template);
            let mut own = template.clone();
            own.root = b.node;
            own.nodes = vec![nx_ir::NxIrTemplateNode {
                parent: NONE,
                field: NONE,
                position: NONE,
                ..b
            }];
            own.statics.clear();
            own.holes.clear();
            own.spread_fields.clear();
            retile(&mut own);
            t.templates.push(own);
            t.templates.sort_by_key(|template| template.root);
        },
    );
    // The same with the hole left out: the `b` template's root is a content item of the `div`.
    sink.refused(
        "child-cut-into-a-template",
        &artifact,
        "is a property value or content item of another construction",
        |t| {
            let template = &mut t.templates[nested];
            let child = template.nodes.len() - 1;
            let b = template.nodes.remove(child);
            let mut own = template.clone();
            own.root = b.node;
            own.nodes = vec![nx_ir::NxIrTemplateNode {
                parent: NONE,
                field: NONE,
                position: NONE,
                ..b
            }];
            own.statics.clear();
            own.holes.clear();
            own.spread_fields.clear();
            retile(&mut own);
            t.templates.push(own);
            t.templates.sort_by_key(|template| template.root);
        },
    );
}

fn the_reader_refuses_template_nodes_out_of_pre_order(sink: &mut Refusals) {
    let artifact = entry(ORDER);
    let nested = template_in(&artifact, "nested");
    // `div` (0), `span` (1), `i` (2) under `span`, `b` (3): move `b` before `i`, so `i` follows a
    // node that is not its parent's subtree.
    sink.refused(
        "template-nodes-out-of-pre-order",
        &artifact,
        "is not in pre-order",
        |t| {
            let template = &mut t.templates[nested];
            template.nodes.swap(2, 3);
            for hole in &mut template.holes {
                if hole.tnode == 2 {
                    hole.tnode = 3;
                }
            }
            retile(template);
        },
    );
}

const MORE_RULES: &str = r#"
type State = | idle | loaded { count: int }
type Holder = { state: State mode: State = {State.idle} }
action Saved = { }
external component <Editor emits { Saved } />
component <Page /> = {
  state { open: boolean = true note: string = "" }
  <Editor onSaved=<State.Update open={false} /> />
}
let holder(n: int) = <Holder state=<State.loaded count={n} /> />
let cells(text: string) = <row><td class="a">{text}</td><td title="b" /></row>
let label(text: string) = <Holder state={State.idle} />
"#;

/// The image of `artifact` with the number node of `Swatch`'s static at `field` repointed at a new
/// `float` constant `value`.
fn image_with_static_number(artifact: &NxIrArtifact, field: u32, value: f64) -> Vec<u8> {
    let mut artifact = artifact.clone();
    let node = templates(&artifact).templates[0]
        .statics
        .iter()
        .find(|entry| entry.field == field)
        .expect("the static")
        .node;
    artifact.constants.push(IrItem::List(vec![
        IrItem::Int(nx_ir::kinds::constant::FLOAT),
        IrItem::Float(value),
    ]));
    let constant = (artifact.constants.len() - 1) as i64;
    artifact.nodes[node as usize] = IrItem::ints([nx_ir::kinds::node::NUMBER, constant]);
    write_nx_ir_image(&artifact).expect("image")
}

fn the_reader_checks_a_static_number_at_a_float32_field(sink: &mut Refusals) {
    let artifact = entry(SWATCH);
    // A decimal that is not a `float32` is static there: a consumer rounds it.
    NxIrImage::open(&image_with_static_number(&artifact, 0, 0.623))
        .expect("a decimal at a float32 field");
    // An integral value that is not exactly a `float32` is refused by normalization, not rounded,
    // so it is no static entry, at a constrained field, a plain one or as a default.
    for (name, field) in [
        ("static-number-inexact-at-a-constrained-float32", 0),
        ("static-number-inexact-at-a-float32", 1),
        ("static-number-inexact-as-a-float32-default", 3),
    ] {
        sink.refused_image(
            name,
            image_with_static_number(&artifact, field, 16_777_217.0),
            "is not a value a float32 field takes",
        );
    }
    // At a `float64` field the same value is the field's value.
    NxIrImage::open(&image_with_static_number(&artifact, 5, 16_777_217.0))
        .expect("an integral float64");
}

fn the_reader_refuses_each_remaining_entry_rule(sink: &mut Refusals) {
    let artifact = entry(MORE_RULES);
    let holder = template_in(&artifact, "holder");
    let cells = template_in(&artifact, "cells");
    // A static `unionCase` of a local case that is not constant: `mode`'s default names the
    // `State.loaded` construction.
    sink.refused(
        "static-union-case-not-constant",
        &artifact,
        "union case that is not constant",
        |t| {
            let template = &mut t.templates[holder];
            let loaded = template.nodes[1].node;
            template.statics[0].node = loaded;
        },
    );
    // A field both static and a hole: `mode`'s default static moved onto `state`.
    sink.refused(
        "field-static-and-set",
        &artifact,
        "has a default entry and another entry",
        |t| {
            let template = &mut t.templates[holder];
            let state = template.nodes[1].field;
            template.statics[0].field = state;
        },
    );
    // A value hole turned into an items hole on a property.
    sink.refused(
        "items-hole-on-a-property",
        &artifact,
        "is not held by one value entry",
        |t| {
            let template = &mut t.templates[holder];
            let hole = template.holes.iter().position(|h| h.kind == VALUE).unwrap();
            template.holes[hole].kind = ITEMS;
        },
    );
    // A tnode on a node that is not a construction: `label`'s root moved to its `State.idle`.
    let label = template_in(&artifact, "label");
    sink.refused(
        "template-node-on-a-constant-case",
        &artifact,
        "not a construction",
        |t| {
            let template = &mut t.templates[label];
            let idle = template.statics[0].node;
            template.root = idle;
            template.nodes[0].node = idle;
        },
    );
    // A default entry on an element: the first `td` leaves the shape's `title` out.
    sink.refused(
        "default-entry-on-an-element",
        &artifact,
        "an element has a default entry",
        |t| {
            let template = &mut t.templates[cells];
            let td = 1;
            let shape = t.shapes[template.nodes[td].shape as usize].clone();
            let title = shape
                .names
                .iter()
                .position(|name| {
                    artifact.strings.get(*name as usize).map(String::as_str) == Some("title")
                })
                .unwrap() as u32;
            let at = (template.nodes[td].hole_start + template.nodes[td].hole_count) as usize;
            template.holes.insert(
                at,
                NxIrHole {
                    kind: DEFAULT,
                    tnode: td as u32,
                    field: title,
                    position: NONE,
                    node: NONE,
                    extra: 0,
                },
            );
            template.nodes[td].hole_count += 1;
            retile(template);
        },
    );
    // A default entry on an update record (Implementation Note 1): `note` is left out.
    let handler = templates(&artifact)
        .templates
        .iter()
        .position(|template| template.handler != NONE)
        .expect("the update record's template, in the handler body");
    sink.refused(
        "default-entry-on-an-update-record",
        &artifact,
        "an update record has a default entry",
        |t| {
            let template = &mut t.templates[handler];
            let update = 0;
            let at =
                (template.nodes[update].hole_start + template.nodes[update].hole_count) as usize;
            template.holes.insert(
                at,
                NxIrHole {
                    kind: DEFAULT,
                    tnode: update as u32,
                    field: 1,
                    position: NONE,
                    node: NONE,
                    extra: 0,
                },
            );
            template.nodes[update].hole_count += 1;
            retile(template);
        },
    );
    // A child tnode whose node its parent does not hold: the second `td` hung under the first.
    sink.refused(
        "child-its-parent-does-not-hold",
        &artifact,
        "is not held by one content entry",
        |t| {
            let template = &mut t.templates[cells];
            let second = template.nodes.len() - 1;
            template.nodes[second].parent = 1;
        },
    );
}

#[test]
fn a_linked_union_case_is_accepted_as_a_static_entry_or_a_template_node() {
    let artifact = workspace_entry(
        &[
            (
                "app.nx",
                "import \"./ui.nx\"\nlet root() = <Card theme={Theme.dark} />\n",
            ),
            (
                "ui.nx",
                "export type Theme = light | dark\nexport type Card = { theme: Theme }\n",
            ),
        ],
        "app.nx",
    );
    let template = &templates(&artifact).templates[0];
    assert_eq!(
        template.statics.len(),
        1,
        "the linked constant case is static"
    );
    open_damaged(&artifact, |_| {}).expect("as a static entry");
    open_damaged(&artifact, |t| {
        let template = &mut t.templates[0];
        let entry = template.statics.remove(0);
        template.nodes[0].static_count -= 1;
        template.nodes.push(nx_ir::NxIrTemplateNode {
            node: entry.node,
            shape: NONE,
            parent: 0,
            field: entry.field,
            position: NONE,
            static_start: 0,
            static_count: 0,
            hole_start: 0,
            hole_count: 0,
        });
        retile(template);
    })
    .expect("as a template node");
}

/// `<One>{a}{b}</One>` on a single-valued content field: the type checker refuses it and
/// evaluation would reject it, so no program reaches it. The reader's rule for it is exercised on a
/// hand-built node, a second content item added to a one-item body: the `true` that `flag`
/// returns, since a node names only nodes before it.
fn several_items_on_a_single_valued_content_field_are_positioned(sink: &mut Refusals) {
    let mut artifact = entry(
        "let flag(): boolean = { true }\ntype One = { content body: object }\n\
         let root(x: int) = <One>{x}</One>\n",
    );
    let root = templates(&artifact).templates[0].root as usize;
    let literal = artifact
        .nodes
        .iter()
        .position(|node| {
            node.as_list().and_then(|node| node[0].as_int()) == Some(nx_ir::kinds::node::BOOL)
        })
        .expect("flag's literal") as i64;
    let IrItem::List(node) = &mut artifact.nodes[root] else {
        panic!("a record node");
    };
    let IrItem::List(content) = &mut node[4] else {
        panic!("a content list");
    };
    content.push(IrItem::Int(literal));
    let positioned = |t: &mut NxIrTemplates| {
        let template = &mut t.templates[0];
        let field = template.holes[0].field;
        template.holes[0].kind = ITEMS;
        template.holes[0].position = 0;
        template.statics.push(nx_ir::NxIrStaticEntry {
            field,
            position: 1,
            node: literal as u32,
        });
        template.nodes[0].static_count = 1;
        retile(template);
    };
    open_damaged(&artifact, positioned).expect("two items, positioned");
    // The same two items with the first left at position `none`, as a one-item body would be.
    sink.refused(
        "single-content-first-item-unpositioned",
        &artifact,
        "wrong position",
        |t| {
            positioned(t);
            let template = &mut t.templates[0];
            template.holes[0].kind = VALUE;
            template.holes[0].position = NONE;
        },
    );
}

/// A `{}` static at a content position (the scenario of `ir-templates`): the compiler makes `{}`
/// there an items hole, since it yields no item. The literal item of the `p` is repointed at the
/// empty array.
fn an_empty_array_static_at_a_content_position_is_refused(sink: &mut Refusals) {
    let artifact = entry("let root(x: int) = <p>{\"a\"}{x}{{}}</p>\n");
    let empty = artifact
        .nodes
        .iter()
        .position(|node| {
            node.as_list().is_some_and(|node| {
                node[0].as_int() == Some(nx_ir::kinds::node::ARRAY)
                    && node[1].as_list().is_some_and(<[IrItem]>::is_empty)
            })
        })
        .expect("the empty array") as u32;
    sink.refused(
        "empty-array-static-at-a-content-position",
        &artifact,
        "is an empty array, which yields no item, at a content position",
        |t| {
            let template = &mut t.templates[0];
            let literal = template
                .statics
                .iter()
                .position(|entry| entry.position == 0)
                .expect("the literal item");
            template.statics[literal].node = empty;
        },
    );
}

/// The header cell that holds the image's length, and the directory after the header: three cells
/// an entry, its kind, offset and length.
const IMAGE_LENGTH_AT: usize = 8;
const DIRECTORY_AT: usize = 16;

/// A section with cells after its template table: the templates section is the image's last, so
/// one cell is added to it, to its directory entry and to the image's length.
fn a_section_with_cells_after_its_tables_is_refused(sink: &mut Refusals) {
    let mut bytes = write_nx_ir_image(&entry(READER)).expect("image");
    let cell = |bytes: &[u8], at: usize| {
        u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
    };
    let count = cell(&bytes, DIRECTORY_AT - 4) as usize;
    let templates = (0..count)
        .map(|entry| DIRECTORY_AT + entry * 12)
        .find(|at| cell(&bytes, *at) == nx_ir::section::TEMPLATES)
        .expect("the templates section's directory entry");
    let (offset, length) = (cell(&bytes, templates + 4), cell(&bytes, templates + 8));
    assert_eq!((offset + length) as usize, bytes.len(), "the last section");
    bytes[templates + 8..templates + 12].copy_from_slice(&(length + 4).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    let total = bytes.len() as u32;
    bytes[IMAGE_LENGTH_AT..IMAGE_LENGTH_AT + 4].copy_from_slice(&total.to_le_bytes());
    sink.refused_image(
        "cells-after-the-template-table",
        bytes,
        "cells after the template table",
    );
}

// ------------------------------------------------------------------------------------------------
// The construction resolver
// ------------------------------------------------------------------------------------------------

/// Every `.nx` file under `root`, as `(identity, source)` with the identity relative to `root`.
fn sources_under(root: &std::path::Path, at: &std::path::Path, found: &mut Vec<(String, String)>) {
    let mut entries: Vec<_> = std::fs::read_dir(at)
        .expect("a corpus directory")
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if path.file_name().and_then(|name| name.to_str()) != Some("expected") {
                sources_under(root, &path, found);
            }
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("nx") {
            let identity = path
                .strip_prefix(root)
                .expect("a path under the root")
                .to_string_lossy()
                .replace('\\', "/");
            found.push((identity, std::fs::read_to_string(&path).expect("a source")));
        }
    }
}

/// The resolver's answers for every node of every module of a program, over the compiler's model,
/// over the images and over the decoded models, which must be the same.
///
/// <para>Returns the number of constructions compared, or `None` when the sources do not build as
/// a plain workspace, as a corpus program that takes a library does not.</para>
fn assert_resolver_models_agree(
    name: &str,
    files: &[(String, String)],
    entry: &str,
) -> Option<usize> {
    use nx_ir::construct::{describe, ArtifactSource, ImageModule, ImageSource, Resolver};

    let modules = files
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(identity.as_str(), source.as_str())
                .expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let program =
        build_workspace_program_artifact(&workspace, entry, &ProgramBuildContext::empty()).ok()?;
    let codegen = build_codegen_program(&program).ok()?;
    let (emitted, described) = crate::ir_templates::describing(|| {
        build_nx_ir_artifacts(
            &codegen,
            &NxIrEmitOptions {
                modules: Some(Vec::new()),
                ..NxIrEmitOptions::default()
            },
        )
    });
    let emitted = emitted.ok()?;
    assert_eq!(emitted.len(), described.len(), "{name}");
    let bytes: Vec<Vec<u8>> = emitted
        .iter()
        .map(|artifact| write_nx_ir_image(artifact).expect("image"))
        .collect();
    let images: Vec<ImageModule<'_>> = bytes
        .iter()
        .map(|bytes| ImageModule::new(NxIrImage::open(bytes).expect("an image that opens")))
        .collect();
    let index_of = |identity: &str| {
        emitted
            .iter()
            .position(|artifact| artifact.modules[0].identity == identity)
    };
    let mut constructions = 0;
    for (at, artifact) in emitted.iter().enumerate() {
        let identity = &artifact.modules[0].identity;
        let (described_identity, compiler) = &described[at];
        assert_eq!(described_identity, identity, "{name}");
        let nodes = artifact.nodes.len() as u32;
        let image = describe(
            &mut Resolver::new(ImageSource::with_linked(&images[at], &|from, slot| {
                let from = images.iter().position(|image| std::ptr::eq(image, from))?;
                images.get(index_of(
                    &emitted[from].modules.get(slot as usize)?.identity,
                )?)
            })),
            nodes,
        );
        let linked_model = |from: &NxIrArtifact, slot: u32| {
            emitted.get(index_of(&from.modules.get(slot as usize)?.identity)?)
        };
        let model = describe(
            &mut Resolver::new(ArtifactSource::with_linked(artifact, &linked_model)),
            nodes,
        );
        for node in 0..nodes as usize {
            assert_eq!(
                compiler[node], image[node],
                "{name}: {identity}: the compiler's model and the image disagree"
            );
            assert_eq!(
                image[node], model[node],
                "{name}: {identity}: the image and its decoded model disagree"
            );
            if compiler[node].contains(" Construction ") {
                constructions += 1;
            }
        }
    }
    Some(constructions)
}

/// A program whose constructions use everything the resolver answers about, across two modules.
const RESOLVER_FIXTURE: &[(&str, &str)] = &[
    (
        "lib.nx",
        r#"
export type Size =
  | small
  | large
  | custom { width: float32 height: float32 = 2 }
export type Label = { text: string weight: int = 400 tags?: string+ }
export action Pressed = { at: int }
export external component <Button label: string size: Size = {Size.small} ratio: float32 = 1.5
  content body?: object+ emits { Pressed Held { } } />
"#,
    ),
    (
        "main.nx",
        r#"
import "./lib.nx"

type Local = { name: string count?: int size: Size = {Size.large} }
type Shape =
  | circle
  | square { side: float64 }
action Opened = { id: int }
component <Card title: string content item: object emits { Opened } /> = { <div>{item}</div> }

let label(text: string) = <Label text={text} />
let patch() = <Label.Update weight=700 />
let sized() = <Size.custom width=1.5 />
let local(n: int) = <Local name="a" count={n} />
let shape() = <Shape.square side=2 />
let round(): Shape = { Shape.circle }
let button(s: Size) = <Button label="go" size={s}><b /><i /></Button>
let card() = <Card title="t"><p x=1 /></Card>
environment tone: string = "plain"
let deferred() = <Card title="t"><p x={env.tone} /></Card>
"#,
    ),
];

#[test]
fn the_resolver_answers_the_same_over_the_compilers_model_and_the_image() {
    let fixture: Vec<(String, String)> = RESOLVER_FIXTURE
        .iter()
        .map(|(identity, source)| (identity.to_string(), source.to_string()))
        .collect();
    let compared = assert_resolver_models_agree("fixture", &fixture, "main.nx");
    assert!(
        compared.is_some_and(|compared| compared >= 10),
        "{compared:?}"
    );

    // And every program of the conformance corpus.
    let corpus =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance");
    let mut programs: Vec<_> = std::fs::read_dir(&corpus)
        .expect("the corpus")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.join("program.json").is_file())
        .collect();
    programs.sort();
    assert!(programs.len() > 30);
    let mut constructions = 0;
    let mut built = 0;
    for program in programs {
        let name = program
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a program name")
            .to_string();
        let manifest = std::fs::read_to_string(program.join("program.json")).expect("a manifest");
        let entry = manifest
            .split_once("\"entry\"")
            .and_then(|(_, rest)| rest.split('"').nth(1))
            .unwrap_or_else(|| panic!("{name}: no entry"))
            .to_string();
        let mut files = Vec::new();
        sources_under(&program, &program, &mut files);
        if let Some(compared) = assert_resolver_models_agree(&name, &files, &entry) {
            constructions += compared;
            built += 1;
        }
    }
    assert!(
        built >= 35 && constructions > 900,
        "{built} programs, {constructions}"
    );
}

// ------------------------------------------------------------------------------------------------
// Link-time checks
// ------------------------------------------------------------------------------------------------

/// The image of every module of a two-module program, by identity.
fn program_images(app: &str, ui: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let modules = [("app.nx", app), ("ui.nx", ui)]
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, "app.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"));
    artifacts(&artifact, Some(Vec::new()))
        .iter()
        .map(|artifact| {
            (
                artifact.modules[0].identity.clone(),
                write_nx_ir_image(artifact).expect("image"),
            )
        })
        .collect()
}

/// The image of `app`, compiled against `ui`, and the image of the `ui.nx` compiled from `other`.
fn link_pair(app: &str, ui: &str, other: &str) -> (Vec<u8>, Vec<u8>) {
    let mut images = program_images(app, ui);
    let replaced = program_images("import \"./ui.nx\"\nlet unused() = 1\n", other)
        .remove("ui.nx")
        .expect("the other ui.nx");
    assert_ne!(images["ui.nx"], replaced, "the two revisions are the same");
    (images.remove("app.nx").expect("app.nx"), replaced)
}

/// Links the image of `app.nx` with the image of a `ui.nx`, allowing the version mismatch.
fn link_images(
    module: &[u8],
    library: &[u8],
) -> Result<nx_ir_runtime::Program, nx_ir_runtime::NxIrRuntimeError> {
    use nx_ir_runtime::{LinkOptions, PreparedModule, Program};

    let prepare = |bytes: &[u8]| PreparedModule::prepare(bytes.to_vec());
    let library = prepare(library)?;
    Program::link(
        &prepare(module)?,
        |identity| (identity == "ui.nx").then(|| library.clone()),
        &LinkOptions {
            allow_version_mismatch: true,
        },
    )
}

/// Links `app`, compiled against `ui`, with the `ui.nx` compiled from `other` instead, allowing
/// the version mismatch.
fn link_against(
    app: &str,
    ui: &str,
    other: &str,
) -> Result<nx_ir_runtime::Program, nx_ir_runtime::NxIrRuntimeError> {
    let (module, library) = link_pair(app, ui, other);
    link_images(&module, &library)
}

/// The message of the `nx-ir-templates-link` diagnostic of `error`, which names `app.nx`, a
/// template and `declaration`.
fn templates_link_message(
    name: &str,
    error: &nx_ir_runtime::NxIrRuntimeError,
    declaration: &str,
) -> String {
    error
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code == "nx-ir-templates-link"
                && diagnostic.message.contains("'app.nx'")
                && diagnostic.message.contains("template ")
                && diagnostic.message.contains(&format!("'{declaration}'"))
        })
        .unwrap_or_else(|| panic!("{name}: {:?}", error.diagnostics))
        .message
        .clone()
}

const LINKED_BUTTON_APP: &str =
    "import \"./ui.nx\"\nlet root(text: string) = <Button label={text} />\n";

#[test]
fn another_revision_that_keeps_what_templates_assume_links() {
    link_against(
        LINKED_BUTTON_APP,
        "export type Button = { label: string size: int = 2 }\n",
        "export type Button = { label: string size: int = 3 }\nexport type Other = { x: int }\n",
    )
    .expect("the program links");
}

fn a_linked_declaration_that_lost_a_default_is_refused_at_link(sink: &mut Refusals) {
    // The scenario of `ir-templates`: `size:int = 2` compiled in, no default linked.
    sink.link_refused(
        "linked-default-lost",
        LINKED_BUTTON_APP,
        "export type Button = { label: string size: int = 2 }\n",
        "export type Button = { label: string size?: int }\n",
        "Button",
    );
}

fn a_linked_declaration_that_gained_a_default_is_refused_at_link(sink: &mut Refusals) {
    sink.link_refused(
        "linked-default-gained",
        LINKED_BUTTON_APP,
        "export type Button = { label: string size: int = 2 }\n",
        "export type Button = { label: string size: int = 2 tone: string = \"plain\" }\n",
        "Button",
    );
}

fn a_field_reference_outside_the_linked_field_list_is_refused_at_link(sink: &mut Refusals) {
    sink.link_refused(
        "linked-field-list-shortened",
        LINKED_BUTTON_APP,
        "export type Button = { label: string size: int = 2 }\n",
        "export type Button = { label: string }\n",
        "Button",
    );
}

fn a_linked_union_case_that_is_no_longer_constant_is_refused_at_link(sink: &mut Refusals) {
    let app = "import \"./ui.nx\"\nlet root() = <Card theme={Theme.dark} />\n";
    sink.link_refused(
        "linked-case-no-longer-constant",
        app,
        "export type Theme = light | dark\nexport type Card = { theme: Theme }\n",
        "export type Theme =\n  | light\n  | dark { level?: int }\n\
         export type Card = { theme: Theme }\n",
        "Card",
    );
}

fn a_linked_union_case_that_became_constant_is_refused_at_link(sink: &mut Refusals) {
    let app = "import \"./ui.nx\"\nlet root() = <Shape.square side=2 />\n";
    sink.link_refused(
        "linked-case-became-constant",
        app,
        "export type Shape =\n  | circle\n  | square { side?: int }\n",
        "export type Shape = circle | square\n",
        "Shape",
    );
}

fn a_literal_that_is_no_longer_the_linked_fields_value_is_refused_at_link(sink: &mut Refusals) {
    let app = "import \"./ui.nx\"\nlet root() = <Button label=\"go\" size=3 />\n";
    // `3` is the value of an `int` field as it is; a `float32` field holds it converted, and a
    // list field holds it wrapped.
    for (name, other) in [
        (
            "linked-literal-at-another-type",
            "export type Button = { label: string size: string }\n",
        ),
        (
            "linked-literal-at-a-list",
            "export type Button = { label: string size: int+ }\n",
        ),
    ] {
        sink.link_refused(
            name,
            app,
            "export type Button = { label: string size: int }\n",
            other,
            "Button",
        );
    }
}

fn a_linked_content_field_that_moved_or_admits_many_is_refused_at_link(sink: &mut Refusals) {
    let app = "import \"./ui.nx\"\nlet root() = <Stack gap=1><a /></Stack>\n";
    let ui = "export external component <Stack gap: int content child: object />\n";
    for (name, other) in [
        // Many items: a single item is positioned.
        (
            "linked-content-field-admits-many",
            "export external component <Stack gap: int content child: object+ />\n",
        ),
        // No content field.
        (
            "linked-content-field-gone",
            "export external component <Stack gap: int child: object />\n",
        ),
        // Another field is the content field.
        (
            "linked-content-field-moved",
            "export external component <Stack content gap: int child: object />\n",
        ),
    ] {
        sink.link_refused(name, app, ui, other, "Stack");
    }
}

fn deferred_markup_is_checked_at_link_like_any_template(sink: &mut Refusals) {
    // The `a` reads the environment in a function, so it is an `envContent` node's body and the
    // root of a template of its own, inside the content of a linked component.
    let app = "import \"./ui.nx\"\nenvironment tone: string = \"plain\"\n\
               let root() = <Stack gap=1><a x={env.tone} /></Stack>\n";
    let ui = "export external component <Stack gap: int content child: object />\n";
    let images = program_images(app, ui);
    let image = NxIrImage::open(&images["app.nx"]).expect("an image that opens");
    let artifact = image.to_artifact();
    assert!(
        artifact.nodes.iter().any(|node| {
            node.as_list()
                .and_then(|cells| cells.first())
                .and_then(IrItem::as_int)
                == Some(nx_ir::kinds::node::ENV_CONTENT)
        }),
        "the fixture holds no envContent node"
    );
    link_against(
        app,
        ui,
        "export external component <Stack gap: int content child: object />\n\
         export type Other = { x: int }\n",
    )
    .expect("the program links");
    sink.link_refused(
        "deferred-markup-content-admits-many",
        app,
        ui,
        "export external component <Stack gap: int content child: object+ />\n",
        "Stack",
    );
}

fn a_linked_emit_list_that_changed_is_refused_at_link(sink: &mut Refusals) {
    let app = r#"import "./ui.nx"
component <Dialog /> = {
  state { open: boolean = true }
  <Editor onCancelled=<State.Update open={false} /> />
}
"#;
    let ui = "export action Saved = { }\nexport action Cancelled = { }\n\
              export external component <Editor emits { Saved Cancelled } />\n";
    // The handler reference names emit 1, which is gone.
    sink.link_refused(
        "linked-emit-list-shortened",
        app,
        ui,
        "export action Saved = { }\nexport action Cancelled = { }\n\
         export external component <Editor emits { Saved } />\n",
        "Editor",
    );
}

#[test]
fn a_markup_formula_is_a_hole_whose_body_roots_a_template_of_its_own() {
    let artifact = entry(
        r#"
environment surface: string = "light"
type Frame = { header: object }
let root() = <Frame header=<Banner tone={env.surface} /> />
"#,
    );
    let text = block(&artifact);
    // The formula is a value hole of the record, and the markup it captures roots its own template.
    assert_eq!(hole_kinds(&text, "header"), vec!["value @n".to_string()]);
    assert!(
        text.lines().any(|line| line.starts_with("    <Banner> @")),
        "{text}"
    );
    let formula = artifact
        .nodes
        .iter()
        .position(|node| {
            node.as_list()
                .and_then(|cells| cells.first())
                .and_then(IrItem::as_int)
                == Some(nx_ir::kinds::node::ENV_CONTENT)
        })
        .expect("an envContent node");
    for template in &templates(&artifact).templates {
        assert!(template
            .nodes
            .iter()
            .all(|tnode| tnode.node as usize != formula));
    }
}

// ------------------------------------------------------------------------------------------------
// The marks
// ------------------------------------------------------------------------------------------------

/// The rows of the js-framework-benchmark page, with the row a stateless component.
const ROWS: &str = r#"
type RowData = { id:int label:string }
type Table = { rows?:RowData+ }

component <RowView row:RowData selected:boolean /> = {
  <tr class={if selected { "danger" } else { "" }}>
    <td class="col-md-1">{row.id}</td>
    <td class="col-md-4"><a class="lbl">{row.label}</a></td>
  </tr>
}

component <Main rows?:RowData+ /> = {
  state { table:Table = <Table rows={rows} /> selected:int = 0 }
  <tbody>
    {for row in table.rows key row.id {
      <RowView row={row} selected={row.id == selected} />
    }}
  </tbody>
}
"#;

/// Links the one image of a program that imports nothing.
fn link_alone(bytes: &[u8]) -> Result<nx_ir_runtime::Program, nx_ir_runtime::NxIrRuntimeError> {
    use nx_ir_runtime::{LinkOptions, PreparedModule, Program};

    Program::link(
        &PreparedModule::prepare(bytes.to_vec())?,
        |_| None,
        &LinkOptions::default(),
    )
}

/// The holes of the template node whose line is `root`, each `label={hole k: kind marks @n}` as
/// its line prints it, with the node index replaced by `n`.
fn holes_under(text: &str, root: &str) -> Vec<String> {
    template_lines(text, root)
        .into_iter()
        .filter(|line| line.contains("={hole "))
        .map(|line| {
            line.split(' ')
                .map(|word| if word.starts_with('@') { "@n}" } else { word })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

fn has_marks_feature(artifact: &NxIrArtifact) -> bool {
    artifact
        .required_features
        .iter()
        .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1)
}

#[test]
fn attributes_and_text_of_a_row_are_scalar() {
    let artifact = entry(ROWS);
    let text = block(&artifact);
    assert_eq!(
        holes_under(&text, "<tr>"),
        vec![
            "class={hole 0: value scalar @n}",
            "content[0]={hole 1: items scalar @n}",
            "content[0]={hole 2: items scalar @n}",
        ],
        "{text}"
    );
    assert!(has_marks_feature(&artifact));
    let explained = explain_nx_ir(&artifact).expect("explain");
    assert!(
        explained
            .lines()
            .any(|line| line.starts_with("requires ") && line.ends_with(" template-marks-v1")),
        "{explained}"
    );
}

#[test]
fn a_content_if_is_not_scalar_in_an_items_hole() {
    let artifact = entry(
        r#"let root(done: boolean, count: int) = <tr><td>{if done { "yes" } else { "no" }}</td><td>{count}</td></tr>"#,
    );
    let text = block(&artifact);
    assert_eq!(
        hole_kinds(&text, "content[0]"),
        vec!["items @n".to_string(), "items scalar @n".to_string()],
        "{text}"
    );
}

#[test]
fn a_prop_passed_straight_through_is_an_alias() {
    let artifact = entry(ROWS);
    let text = block(&artifact);
    assert_eq!(
        holes_under(&text, "<RowView>"),
        vec![
            "row={hole 0: value alias @n}",
            "selected={hole 1: value @n}"
        ],
        "{text}"
    );
    link_alone(&write_nx_ir_image(&artifact).expect("image")).expect("linking confirms the mark");
}

#[test]
fn a_prop_passed_from_another_module_is_an_alias_linking_confirms() {
    let ui = "export type RowData = { id:int label:string }\n\
              export component <RowView row:RowData index:int /> = { <tr><td>{row.label}</td></tr> }\n";
    let app = "import \"./ui.nx\"\n\
               let page(rows?:RowData+) = <tbody>{for row, i in rows { <RowView row={row} index={i} /> }}</tbody>\n";
    let images = program_images(app, ui);
    let module = &images["app.nx"];
    let explained = nx_ir::explain_nx_ir_image(module).expect("explain");
    // A linked declaration's fields print by index.
    assert!(
        explained.contains("#0={hole 0: value alias @"),
        "{explained}"
    );
    assert!(
        explained.contains("#1={hole 1: value alias @"),
        "{explained}"
    );
    link_images(module, &images["ui.nx"]).expect("linking confirms both marks");
}

#[test]
fn a_widened_prop_is_not_an_alias() {
    let artifact = entry(
        r#"
component <Gauge size:float64 /> = { <div>{size}</div> }
let root(count:int) = <Gauge size={count} />
"#,
    );
    let text = block(&artifact);
    assert_eq!(
        holes_under(&text, "<Gauge>"),
        vec!["size={hole 0: value @n}"],
        "{text}"
    );
}

#[test]
fn a_module_with_no_mark_lists_no_feature() {
    // A record's holes and an element's object-valued content carry no mark.
    let artifact = entry(
        r#"
type Item = { label: string size: int = 2 }
let root(text: string, more: boolean) = <box><Item label={text} if more { size=5 } />{if more { <i /> }}</box>
"#,
    );
    assert!(!has_marks_feature(&artifact));
    for template in &templates(&artifact).templates {
        for hole in &template.holes {
            if matches!(hole.kind, VALUE | ITEMS) {
                assert_eq!(hole.extra, 0);
            }
        }
    }
}

const MARK_RULES: &str = r#"
type Tags = { names: string+ }
component <Badge size:int tone?:int /> = { <b>{size}</b> }
type Holder = { cell: int }
let tags(names: string+) = <Tags names={names} />
let badge(size: int, big: boolean) = <Badge size={size} if big { tone=1 } />
let attribute(c: string, wide: boolean) = <div title={c} if wide { class="wide" } />
let pick(done: boolean) = <td>{if done { "yes" } else { "no" }}</td>
let path(holder: Holder) = <Badge size={holder.cell} />
"#;

/// `artifact` with the bag of declaration `name`'s spread setting `to` where it set `from`, and
/// its spread hole listing the field of `to`: NX source cannot set one field both plainly and
/// through a spread, and an image can.
fn spread_over(artifact: &NxIrArtifact, name: &str, from: &str, to: &str) -> NxIrArtifact {
    let mut artifact = artifact.clone();
    let index = |value: &str| artifact.strings.iter().position(|s| s == value).unwrap() as i64;
    let (from, to) = (index(from), index(to));
    let template = template_in(&artifact, name);
    let bag = artifact
        .nodes
        .iter()
        .position(|node| {
            let node = node.as_list().unwrap();
            node[0].as_int() == Some(nx_ir::kinds::node::ELEMENT)
                && artifact.strings[node[2].as_int().unwrap() as usize] == "$bindings"
                && node[3]
                    .as_list()
                    .unwrap()
                    .iter()
                    .any(|property| property.as_list().unwrap()[0].as_int() == Some(from))
        })
        .expect("the bag");
    let IrItem::List(node) = &mut artifact.nodes[bag] else {
        unreachable!()
    };
    let IrItem::List(properties) = &mut node[3] else {
        unreachable!()
    };
    for property in properties {
        let IrItem::List(property) = property else {
            unreachable!()
        };
        if property[0].as_int() == Some(from) {
            property[0] = IrItem::Int(to);
        }
    }
    let t = &mut artifact.templates.as_mut().unwrap().templates[template];
    let field = t
        .holes
        .iter()
        .find(|hole| hole.kind == VALUE)
        .unwrap()
        .field;
    t.spread_fields[0] = vec![field];
    artifact
}

fn the_reader_refuses_a_mark_where_ir_templates_allows_none(sink: &mut Refusals) {
    let rows = entry(ROWS);
    let row = templates(&rows)
        .templates
        .iter()
        .position(|template| {
            template
                .holes
                .iter()
                .any(|hole| hole.extra & nx_ir::kinds::template::ALIAS != 0)
        })
        .expect("the RowView template");
    let tr = templates(&rows)
        .templates
        .iter()
        .position(|template| {
            template
                .holes
                .iter()
                .any(|hole| hole.extra & nx_ir::kinds::template::SCALAR != 0)
        })
        .expect("the tr template");
    let rules = entry(MARK_RULES);
    let mark = |name: &str, kind: u32, extra: u32| {
        let template = template_in(&rules, name);
        let hole = templates(&rules).templates[template]
            .holes
            .iter()
            .position(|hole| hole.kind == kind)
            .unwrap_or_else(|| panic!("{name}: no hole of kind {kind}"));
        move |t: &mut NxIrTemplates| t.templates[template].holes[hole].extra = extra
    };
    let with_feature = |artifact: &NxIrArtifact| {
        let mut artifact = artifact.clone();
        if !has_marks_feature(&artifact) {
            artifact
                .required_features
                .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
            artifact
                .strings
                .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
        }
        artifact
    };
    let rules = with_feature(&rules);
    use nx_ir::kinds::template::{ALIAS, SCALAR};
    sink.refused(
        "scalar-on-a-many-valued-value-hole",
        &rules,
        "is marked scalar on a field that admits many values",
        mark("tags", VALUE, SCALAR),
    );
    sink.refused(
        "scalar-on-a-component-hole",
        &rules,
        "is marked scalar on a node that is not an element",
        mark("badge", VALUE, SCALAR),
    );
    sink.refused(
        "scalar-on-a-field-a-spread-sets",
        &spread_over(&rules, "attribute", "class", "title"),
        "is marked scalar on a field a spread can set",
        mark("attribute", VALUE, SCALAR),
    );
    sink.refused(
        "scalar-on-an-items-hole-of-an-if",
        &rules,
        "is marked scalar, but its node",
        mark("pick", ITEMS, SCALAR),
    );
    sink.refused(
        "alias-on-a-field-a-spread-sets",
        &spread_over(&rules, "badge", "tone", "size"),
        "is marked alias on a prop a spread can set",
        mark("badge", VALUE, ALIAS),
    );
    sink.refused(
        "alias-on-a-member-path",
        &rules,
        "is marked alias, but its node",
        mark("path", VALUE, ALIAS),
    );
    sink.refused(
        "alias-on-an-element-hole",
        &rows,
        "is marked alias, but it is not a value hole of a component's prop",
        |t| {
            let hole = t.templates[tr]
                .holes
                .iter()
                .position(|hole| hole.kind == VALUE)
                .unwrap();
            t.templates[tr].holes[hole].extra = ALIAS;
        },
    );
    sink.refused(
        "a-mark-with-an-unknown-bit",
        &rows,
        "carries a bit that is no mark",
        |t| {
            let hole = t.templates[row]
                .holes
                .iter()
                .position(|hole| hole.extra & ALIAS != 0)
                .unwrap();
            t.templates[row].holes[hole].extra |= 4;
        },
    );
}

fn the_reader_checks_the_marks_against_the_feature(sink: &mut Refusals) {
    let rows = entry(ROWS);
    let mut without = rows.clone();
    without
        .required_features
        .retain(|feature| feature != nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
    sink.refused_image(
        "a-mark-without-the-feature",
        write_nx_ir_image(&without).expect("image"),
        "requires the feature 'template-marks-v1' the module does not list",
    );
    let mut unmarked = rows.clone();
    for template in &mut unmarked.templates.as_mut().unwrap().templates {
        for hole in &mut template.holes {
            if matches!(hole.kind, VALUE | ITEMS) {
                hole.extra = 0;
            }
        }
    }
    sink.refused_image(
        "the-feature-without-a-mark",
        write_nx_ir_image(&unmarked).expect("image"),
        "but no hole carries a mark",
    );
}

fn a_false_alias_mark_fails_linking(sink: &mut Refusals) {
    // The scenario of `ir-templates`: a hand-made image marks alias a prop `size:float64` given
    // an `int` parameter.
    let app = "import \"./ui.nx\"\nlet root(count:int) = <Gauge size={count} />\n";
    let ui = "export component <Gauge size:float64 /> = { <div>{size}</div> }\n";
    let modules = [("app.nx", app), ("ui.nx", ui)]
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let program =
        build_workspace_program_artifact(&workspace, "app.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"));
    let mut images = artifacts(&program, Some(Vec::new()));
    let library = images
        .iter()
        .find(|artifact| artifact.modules[0].identity == "ui.nx")
        .map(|artifact| write_nx_ir_image(artifact).expect("image"))
        .expect("ui.nx");
    let module = images
        .iter_mut()
        .find(|artifact| artifact.modules[0].identity == "app.nx")
        .expect("app.nx");
    assert!(!has_marks_feature(module));
    let hole = templates(module).templates[0]
        .holes
        .iter()
        .position(|hole| hole.kind == VALUE)
        .expect("the size hole");
    module.templates.as_mut().unwrap().templates[0].holes[hole].extra =
        nx_ir::kinds::template::ALIAS;
    module
        .required_features
        .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
    module
        .strings
        .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
    let module = write_nx_ir_image(module).expect("image");
    NxIrImage::open(&module).expect("the reader accepts the mark");
    sink.link_refused_images("alias-declared-types-differ", module, library, "Gauge");
    let message = &sink.links.last().unwrap().message;
    assert!(
        message.contains("prop 'size'") && message.contains("is not the prop's declared type"),
        "{message}"
    );
}

fn an_alias_of_a_slot_bound_twice_fails_linking(sink: &mut Refusals) {
    // `x={x}` reads the leading parameter `x` and is marked alias. Renumbering the loop's item slot
    // to `x`'s makes the loop bind the slot again, so the engine, which resolves a slot nearest
    // first, would read the item where linking confirmed the parameter.
    let app = "import \"./ui.nx\"\nlet page(x:int, ss:string+) = <div>{for s in ss { <V x={x} /> }}</div>\n";
    let ui = "export component <V x:int /> = { <b title={x}>{x}</b> }\n";
    let modules = [("app.nx", app), ("ui.nx", ui)]
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let program =
        build_workspace_program_artifact(&workspace, "app.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"));
    let mut images = artifacts(&program, Some(Vec::new()));
    let library = images
        .iter()
        .find(|artifact| artifact.modules[0].identity == "ui.nx")
        .map(|artifact| write_nx_ir_image(artifact).expect("image"))
        .expect("ui.nx");
    let module = images
        .iter_mut()
        .find(|artifact| artifact.modules[0].identity == "app.nx")
        .expect("app.nx");
    assert!(has_marks_feature(module), "x={{x}} is marked alias");
    let before = write_nx_ir_image(module).expect("image");
    link_images(&before, &library).expect("the compiled pair links");
    let for_node = module
        .nodes
        .iter()
        .position(|node| node.as_list().unwrap()[0].as_int() == Some(nx_ir::kinds::node::FOR))
        .expect("the loop");
    let IrItem::List(node) = &mut module.nodes[for_node] else {
        unreachable!()
    };
    assert_eq!(
        node[1].as_int(),
        Some(2),
        "the loop's item slot follows x and ss"
    );
    node[1] = IrItem::Int(0);
    let module = write_nx_ir_image(module).expect("image");
    NxIrImage::open(&module).expect("the reader accepts the renumbered loop");
    sink.link_refused_images("alias-of-a-slot-bound-twice", module, library, "V");
    let message = &sink.links.last().unwrap().message;
    assert!(
        message.contains("prop 'x'") && message.contains("more than one binder"),
        "{message}"
    );
}

// ------------------------------------------------------------------------------------------------
// The refused images, kept as files
// ------------------------------------------------------------------------------------------------

/// `specs/ir-templates/refused/`: the images above that a reader refuses, and under `link/` the
/// pairs linking refuses, with `refused.json` naming each one's diagnostic.
fn refused_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-templates/refused")
}

/// The identities of a link pair's two images, which name their files in the pair's directory.
const LINK_MODULE: &str = "app.nx";
const LINK_LIBRARY: &str = "ui.nx";

/// The diagnostic the Rust runtime reports for the image, as `(code, message)`.
fn prepare_refusal(bytes: &[u8]) -> (String, String) {
    let error = nx_ir_runtime::PreparedModule::prepare(bytes.to_vec())
        .expect_err("the runtime refuses the image");
    assert_eq!(error.diagnostics.len(), 1, "{:?}", error.diagnostics);
    let diagnostic = &error.diagnostics[0];
    (diagnostic.code.to_string(), diagnostic.message.to_string())
}

/// Every refusal the tests of this file make is a file under `specs/ir-templates/refused/`, which
/// every reader of the format runs: an image a reader refuses with `nx-ir-templates`, or a module
/// and the library revision linking refuses with `nx-ir-templates-link`. `refused.json` names each
/// one's diagnostic. With `NX_UPDATE_CORPUS=1` the test writes the files; otherwise it checks that
/// they are what the tests build, and that the Rust runtime refuses each file as recorded.
#[test]
fn the_refused_images_are_the_committed_files() {
    use serde_json::{json, Map, Value};

    let refusals = all_refusals();
    let mut files: std::collections::BTreeMap<String, &[u8]> = std::collections::BTreeMap::new();
    let mut images = Map::new();
    for image in &refusals.images {
        let (code, message) = prepare_refusal(&image.bytes);
        assert_eq!(code, "nx-ir-templates", "{}", image.name);
        assert!(
            message.contains(&image.message),
            "{}: {message}",
            image.name
        );
        let file = format!("{}.nxir", image.name);
        assert!(
            files.insert(file.clone(), &image.bytes).is_none(),
            "two refused images are named {}",
            image.name
        );
        images.insert(
            image.name.to_string(),
            json!({ "file": file, "code": code, "message": message }),
        );
    }
    let mut links = Map::new();
    for link in &refusals.links {
        let module = format!("link/{}/{LINK_MODULE}.nxir", link.name);
        let library = format!("link/{}/{LINK_LIBRARY}.nxir", link.name);
        assert!(
            files.insert(module.clone(), &link.module).is_none(),
            "two refused links are named {}",
            link.name
        );
        files.insert(library.clone(), &link.library);
        links.insert(
            link.name.to_string(),
            json!({
                "module": module,
                "library": library,
                "code": "nx-ir-templates-link",
                "names": [LINK_MODULE, "template ", link.declaration],
                "message": link.message,
            }),
        );
    }
    let expected = serde_json::to_string_pretty(&Value::Object(Map::from_iter([
        ("images".to_string(), Value::Object(images)),
        ("links".to_string(), Value::Object(links)),
    ])))
    .expect("json")
        + "\n";

    let dir = refused_dir();
    if std::env::var_os("NX_UPDATE_CORPUS").is_some() {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("remove the refused images");
        }
        for (file, bytes) in &files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().expect("a directory")).expect("create");
            std::fs::write(path, bytes).expect("write a refused image");
        }
        std::fs::write(dir.join("refused.json"), &expected).expect("write refused.json");
    }

    let mut failures = Vec::new();
    match std::fs::read_to_string(dir.join("refused.json")) {
        Ok(text) if text == expected => {}
        Ok(_) => failures.push("refused.json is stale".to_string()),
        Err(_) => failures.push("refused.json is missing".to_string()),
    }
    for (file, bytes) in &files {
        match std::fs::read(dir.join(file)) {
            Ok(found) if found == *bytes => {}
            Ok(_) => failures.push(format!("{file} differs")),
            Err(_) => failures.push(format!("{file} is missing")),
        }
    }
    // A file no test builds any more is left over from an earlier set.
    let mut pending = vec![dir.clone()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(&dir)
                .expect("under the directory")
                .to_string_lossy()
                .replace('\\', "/");
            if relative != "refused.json" && !files.contains_key(&relative) {
                failures.push(format!("{relative} is no refusal of the tests"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "specs/ir-templates/refused is stale (run with NX_UPDATE_CORPUS=1 after an intended \
         change):\n{}",
        failures.join("\n")
    );

    // The Rust runtime refuses every file as it is committed.
    let recorded: Value = serde_json::from_str(&expected).expect("json");
    let read = |file: &Value| {
        std::fs::read(dir.join(file.as_str().expect("a file name"))).expect("a committed file")
    };
    for (name, entry) in recorded["images"].as_object().expect("images") {
        let (code, message) = prepare_refusal(&read(&entry["file"]));
        assert_eq!(
            (code.as_str(), message.as_str()),
            (
                entry["code"].as_str().unwrap(),
                entry["message"].as_str().unwrap()
            ),
            "{name}"
        );
    }
    for (name, entry) in recorded["links"].as_object().expect("links") {
        let error = link_images(&read(&entry["module"]), &read(&entry["library"]))
            .expect_err("linking is refused");
        let found = error.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "nx-ir-templates-link"
                && diagnostic.message == entry["message"].as_str().unwrap()
                && entry["names"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|part| diagnostic.message.contains(part.as_str().unwrap()))
        });
        assert!(found, "{name}: {:?}", error.diagnostics);
    }
}

/// Images every reader opens and every runtime links, and that fail when a session runs them:
/// `specs/ir-templates/run/`, with `run.json` naming each one's root and the diagnostic the Rust
/// runtime reports.
fn run_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-templates/run")
}

/// A hand-made image marks scalar a value hole whose node gives an element: the reader and the
/// link accept the mark, which no rule of the format can refute, and the value entry fails the
/// build with `nx-ir-templates-scalar` after its hole run, in `render_once` as in a session.
#[test]
fn a_false_scalar_mark_fails_the_build() {
    use nx_ir::kinds::template::{SCALAR, VALUE};
    use nx_ir_runtime::{Environment, Session, SessionOptions};
    use serde_json::json;

    let mut artifact = entry(
        r#"
let bold() = <b />
let page() = <p title={bold()} />
"#,
    );
    let template = template_in(&artifact, "page");
    let templates = artifact.templates.as_mut().expect("templates");
    let hole = templates.templates[template]
        .holes
        .iter()
        .position(|hole| hole.kind == VALUE)
        .expect("the title hole");
    assert_eq!(
        templates.templates[template].holes[hole].extra, 0,
        "no mark yet"
    );
    templates.templates[template].holes[hole].extra = SCALAR;
    if !has_marks_feature(&artifact) {
        artifact
            .required_features
            .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
        artifact
            .strings
            .push(nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1.to_string());
    }
    let bytes = write_nx_ir_image(&artifact).expect("image");
    let program = link_alone(&bytes).expect("the image opens and links");
    let arguments = std::collections::BTreeMap::new();
    let options = SessionOptions::default();
    let once = program
        .render_once("page", &arguments, Environment::default(), &options)
        .expect_err("render_once fails");
    let Err(error) = Session::start(
        &program,
        "page",
        &arguments,
        Environment::default(),
        &options,
    ) else {
        panic!("the session's start fails");
    };
    let diagnostic = |error: &nx_ir_runtime::NxIrRuntimeError| {
        assert_eq!(error.diagnostics.len(), 1, "{:?}", error.diagnostics);
        let diagnostic = &error.diagnostics[0];
        (diagnostic.code.to_string(), diagnostic.message.to_string())
    };
    let (code, message) = diagnostic(&error);
    assert_eq!(diagnostic(&once), (code.clone(), message.clone()));
    assert_eq!(code, "nx-ir-templates-scalar", "{message}");

    let name = "false-scalar-on-an-element-value";
    run_entry(
        name,
        &bytes,
        json!({ "file": format!("{name}.nxir"), "root": "page", "code": code, "message": message }),
    );
}

/// The entry `name` of `run.json`: written with `NX_UPDATE_CORPUS`, beside the entries other tests
/// write, and required otherwise.
fn run_entry(name: &str, bytes: &[u8], entry: serde_json::Value) {
    let dir = run_dir();
    let file = format!("{name}.nxir");
    let path = dir.join("run.json");
    if std::env::var_os("NX_UPDATE_CORPUS").is_some() {
        let mut runs: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&path)
            .ok()
            .map(|text| serde_json::from_str(&text).expect("run.json"))
            .unwrap_or_default();
        runs.insert(name.to_string(), entry.clone());
        let mut text = serde_json::to_string_pretty(&runs).expect("run.json");
        text.push('\n');
        std::fs::create_dir_all(&dir).expect("the run directory");
        std::fs::write(dir.join(&file), bytes).expect("write the image");
        std::fs::write(&path, text).expect("write run.json");
    }
    assert_eq!(
        std::fs::read(dir.join(&file)).ok().as_deref(),
        Some(bytes),
        "{file} is not what the test builds; run with NX_UPDATE_CORPUS=1"
    );
    let runs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("run.json")).expect("json");
    assert_eq!(
        runs.get(name),
        Some(&entry),
        "run.json's {name} is stale; run with NX_UPDATE_CORPUS=1"
    );
}

/// A hand-made image whose stateless `Shell` has a body naming `Missing`, compiled concrete and
/// then marked abstract in the image, which the compiler refuses to write (review RF65): the
/// image opens and links, and `Shell` folds (an abstract target ends its chain, counted 0) and
/// fails where `Missing` is placed, with `nx-ir-component`, as the unfolded engine did. The session
/// starts with `on` false, so nothing places `Shell`, and its fuel is recorded; setting `on` and
/// flushing fails, and the session holds the tree it held before. A failed run leaves the fuel the
/// session reports where the call before it left it, in both runtimes (review RF87); what the
/// failed run charged, and that the unfolded engine charged the same, is `failed-call.json`'s,
/// which `nx-ir-runtime`'s metered `session_scripts` writes (review RF89).
#[test]
fn a_body_naming_an_abstract_component_fails_where_it_is_placed() {
    use nx_ir::kinds::{component::ABSTRACT, declaration::COMPONENT};
    use nx_ir_runtime::{Environment, Session, SessionOptions};
    use nx_value::NxValue;
    use serde_json::json;

    let mut artifact = entry(
        r#"
component <Missing /> = { <b>missing</b> }
component <Shell /> = { <Missing /> }
let page(on:boolean) = <div><p>head</p>{if on { <Shell /> } else { <i>off</i> }}</div>
"#,
    );
    let name = artifact
        .strings
        .iter()
        .position(|text| text == "Missing")
        .expect("the name") as i64;
    let declaration = artifact
        .declarations
        .iter_mut()
        .find_map(|declaration| match declaration {
            IrItem::List(items)
                if items[0].as_int() == Some(COMPONENT) && items[1].as_int() == Some(name) =>
            {
                Some(items)
            }
            _ => None,
        })
        .expect("Missing's declaration");
    let flags = declaration[5].as_int().expect("flags");
    assert_eq!(flags & ABSTRACT, 0, "compiled concrete");
    declaration[5] = IrItem::Int(flags | ABSTRACT);
    let bytes = write_nx_ir_image(&artifact).expect("image");
    let program = link_alone(&bytes).expect("the image opens and links");

    let options = SessionOptions::default();
    let off = std::collections::BTreeMap::from([("on".to_string(), NxValue::Bool(false))]);
    let on = std::collections::BTreeMap::from([("on".to_string(), NxValue::Bool(true))]);
    let once = program
        .render_once("page", &on, Environment::default(), &options)
        .expect_err("render_once fails");
    let Ok((mut session, _)) =
        Session::start(&program, "page", &off, Environment::default(), &options)
    else {
        panic!("the session starts with nothing placing Shell");
    };
    let start_fuel = session.fuel_spent();
    let live_nodes = session.live_nodes();
    session.set_arguments(&on).expect("set the arguments");
    let failure = session.flush().expect_err("the flush fails");
    let diagnostic = |error: &nx_ir_runtime::NxIrRuntimeError| {
        assert_eq!(error.diagnostics.len(), 1, "{:?}", error.diagnostics);
        let diagnostic = &error.diagnostics[0];
        (diagnostic.code.to_string(), diagnostic.message.to_string())
    };
    let (code, message) = diagnostic(&failure.error);
    assert_eq!(diagnostic(&once), (code.clone(), message.clone()));
    assert_eq!(code, "nx-ir-component", "{message}");
    assert_eq!(
        session.live_nodes(),
        live_nodes,
        "the tree after the rollback"
    );
    assert!(
        matches!(session.flush(), Ok(None)),
        "nothing is left to flush"
    );

    run_entry(
        "body-naming-an-abstract-component",
        &bytes,
        json!({
            "file": "body-naming-an-abstract-component.nxir",
            "root": "page",
            "start": { "arguments": { "on": false }, "fuel": start_fuel, "liveNodes": live_nodes },
            "update": { "arguments": { "on": true } },
            "code": code,
            "message": message,
            "liveNodes": live_nodes,
        }),
    );
}
