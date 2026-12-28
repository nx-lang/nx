//! NX IR emitter tests, over the explained text rather than the raw tables.
//!
//! The tables are an encoding; what a test wants to pin is what they mean. `explain_nx_ir` is the
//! one renderer of that meaning, so a test reads its output the way a person would read
//! `nxlang ir explain`, and a change to the encoding that keeps the meaning changes no test here.

use crate::ir::NxIrEmitOptions;
use crate::{build_nx_ir_artifacts, emit_nx_ir};
use nx_ir::{
    explain_nx_ir, explain_nx_ir_image, kinds, write_nx_ir_image, ExplainError, NxIrArtifact,
    NxIrImage, NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1, NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
    NX_IR_REQUIRED_FEATURE_KEYS_V1, NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
    NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1, NX_IR_REQUIRED_FEATURE_RANGES_V1,
    NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1, NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1, NX_IR_RUNTIME_ABI, NX_IR_SCHEMA_VERSION,
};
use nx_program::{
    build_program_artifact_from_source, build_workspace_program_artifact, LibraryRegistry,
    NxLibraryModule, NxLibrarySource, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use std::collections::BTreeMap;
use std::fs;
use tempfile::TempDir;

fn artifact_from_source(source: &str) -> ProgramArtifact {
    build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
        .expect("program artifact should build")
}

fn artifact_from_workspace(files: &[(&str, &str)], entry: &str) -> ProgramArtifact {
    artifact_from_workspace_with(files, entry, &ProgramBuildContext::empty())
}

fn artifact_from_workspace_with(
    files: &[(&str, &str)],
    entry: &str,
    build_context: &ProgramBuildContext,
) -> ProgramArtifact {
    let modules = files
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    build_workspace_program_artifact(&workspace, entry, build_context)
        .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"))
}

/// The entry module's artifact, without debug data.
fn entry_artifact(artifact: &ProgramArtifact) -> NxIrArtifact {
    let program = crate::build_codegen_program(artifact).expect("codegen program");
    build_nx_ir_artifacts(&program, &NxIrEmitOptions::entry_only())
        .expect("nx ir")
        .remove(0)
}

/// Every module's artifact, keyed by identity, without debug data.
fn all_artifacts(artifact: &ProgramArtifact) -> BTreeMap<String, NxIrArtifact> {
    let program = crate::build_codegen_program(artifact).expect("codegen program");
    build_nx_ir_artifacts(
        &program,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            ..NxIrEmitOptions::default()
        },
    )
    .expect("nx ir")
    .into_iter()
    .map(|artifact| (artifact.modules[0].identity.clone(), artifact))
    .collect()
}

fn explain(artifact: &NxIrArtifact) -> String {
    explain_nx_ir(artifact).expect("explain")
}

fn explain_source(source: &str) -> String {
    explain(&entry_artifact(&artifact_from_source(source)))
}

fn explain_entry(files: &[(&str, &str)], entry: &str) -> String {
    explain(&entry_artifact(&artifact_from_workspace(files, entry)))
}

/// The entry module's image, without debug data.
fn image_bytes(artifact: &ProgramArtifact) -> Vec<u8> {
    emit_nx_ir(artifact, &NxIrEmitOptions::entry_only())
        .expect("nx ir")
        .remove(0)
        .bytes
}

/// The model read back from an emitted image.
fn read_back(bytes: &[u8]) -> NxIrArtifact {
    NxIrImage::open(bytes).expect("a valid image").to_artifact()
}

fn assert_line(text: &str, line: &str) {
    assert!(
        text.lines().any(|candidate| candidate.trim_end() == line),
        "expected the line {line:?} in:\n{text}"
    );
}

fn assert_contains(text: &str, needle: &str) {
    assert!(text.contains(needle), "expected {needle:?} in:\n{text}");
}

// ------------------------------------------------------------------------------------------------
// Header, determinism and layout
// ------------------------------------------------------------------------------------------------

#[test]
fn an_artifact_carries_the_header_its_module_and_its_entrypoints() {
    let artifact = artifact_from_source("let root() = { 1 + 2 }");
    let generated = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only()).expect("nx ir");
    assert_eq!(generated.len(), 1);
    let generated = &generated[0];
    let image = NxIrImage::open(&generated.bytes).expect("a valid image");

    assert_eq!(&generated.bytes[..4], b"NXIR");
    assert_eq!(image.schema_version(), NX_IR_SCHEMA_VERSION);
    assert_eq!(image.runtime_abi(), NX_IR_RUNTIME_ABI);
    assert_eq!(
        image.required_features().collect::<Vec<_>>(),
        Vec::<&str>::new()
    );
    let modules = image.modules().collect::<Vec<_>>();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].identity, "main.nx");
    assert_eq!(modules[0].version, "");
    assert_ne!(modules[0].fingerprint, 0);
    assert_eq!(image.function_entrypoints().to_vec(), [0]);
    assert!(image.component_entrypoints().is_empty());
    assert!(!image.has_debug());

    assert_eq!(generated.identity, "main.nx");
    assert_eq!(generated.metadata.identity, "main.nx");
    assert_eq!(generated.metadata.fingerprint, modules[0].fingerprint);
    assert_eq!(generated.metadata.schema_version, NX_IR_SCHEMA_VERSION);
    assert_eq!(generated.metadata.runtime_abi, NX_IR_RUNTIME_ABI);
    assert_eq!(
        generated.metadata.function_entrypoints,
        vec!["root".to_string()]
    );
    assert!(generated.metadata.component_entrypoints.is_empty());
}

#[test]
fn an_image_reads_back_as_the_model_it_was_written_from() {
    let source = "external component <B v:int />\nlet root() = { <B v=1 /> }";
    let artifact = entry_artifact(&artifact_from_source(source));
    let bytes = write_nx_ir_image(&artifact).expect("image");
    assert_eq!(bytes.len() % 4, 0, "an image is whole cells");
    assert_eq!(read_back(&bytes), artifact);
}

/// Documentation is not executable content: a documented program emits the same NX IR as the
/// undocumented one, apart from the fingerprint, which hashes the source text.
#[test]
fn doc_comments_do_not_change_the_emitted_nx_ir() {
    let plain = r#"type Theme = light | dark
type User = {
  name:string
  score:int = 42
}
let root() = { <User name="Ada" /> }
"#;
    let documented = r#"/// A theme.
type Theme = light | dark
/// A user.
type User = {
  name:string      /// The name.
  score:int = 42   /// The score.
}
/// The root.
let root() = { <User name="Ada" /> }
"#;
    let without_fingerprints = |mut artifact: NxIrArtifact| {
        for module in &mut artifact.modules {
            module.fingerprint = 0;
        }
        artifact
    };
    assert_eq!(
        without_fingerprints(entry_artifact(&artifact_from_source(documented))),
        without_fingerprints(entry_artifact(&artifact_from_source(plain)))
    );
}

#[test]
fn nx_ir_output_is_deterministic() {
    let source = r#"
type Theme = light | dark
type User = { name:string score:int = 42 }
let root() = { <User name="Ada" /> }
"#;
    let first = image_bytes(&artifact_from_source(source));
    let second = image_bytes(&artifact_from_source(source));

    assert_eq!(first, second);
}

// ------------------------------------------------------------------------------------------------
// Emit options
// ------------------------------------------------------------------------------------------------

const CATALOG: &str =
    "export external component <SkiaLabel Text:string FontSize:int = 14 />\nexport external component <SkiaButton Text:string />";

/// The catalog at `catalog_version` and a snippet that uses it, with the catalog implicitly imported.
fn versioned_snippet_workspace(catalog_version: Option<&str>) -> ProgramArtifact {
    let mut catalog = NxWorkspaceModule::from_source("drawnui.nx", CATALOG).expect("catalog");
    if let Some(version) = catalog_version {
        catalog = catalog.with_version(version);
    }
    let input =
        NxWorkspaceModule::from_source("input.nx", "let root() = <SkiaLabel Text=\"hi\" />")
            .expect("input");
    let workspace = NxWorkspace::new(vec![catalog, input]).expect("workspace");
    build_workspace_program_artifact(
        &workspace,
        "input.nx",
        &ProgramBuildContext::empty().with_implicit_imports(["drawnui.nx"]),
    )
    .unwrap_or_else(|diagnostics| panic!("workspace artifact: {diagnostics:?}"))
}

fn snippet_workspace() -> ProgramArtifact {
    versioned_snippet_workspace(None)
}

#[test]
fn a_snippet_is_emitted_without_the_catalog_and_names_its_version() {
    let artifact = versioned_snippet_workspace(Some("9"));
    let generated = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only()).expect("nx ir");

    assert_eq!(generated.len(), 1);
    assert_eq!(generated[0].identity, "input.nx");
    let document = read_back(&generated[0].bytes);
    assert_eq!(document.modules[0].identity, "input.nx");
    assert_eq!(document.modules[1].identity, "drawnui.nx");
    assert_eq!(document.modules[1].version, "9");
    assert_eq!(document.declarations.len(), 1);
    // Nothing of the catalog rides along: not its other control, not its props.
    let strings = &document.strings;
    assert!(
        !strings.iter().any(|string| string == "SkiaButton"),
        "{strings:?}"
    );
    assert!(
        !strings.iter().any(|string| string == "FontSize"),
        "{strings:?}"
    );

    let text = explain_nx_ir_image(&generated[0].bytes).expect("explain");
    assert_contains(&text, "links drawnui.nx version \"9\" fingerprint ");
    assert_line(&text, "  <drawnui.nx:SkiaLabel Text=\"hi\" />");
}

#[test]
fn every_artifact_of_a_build_records_the_version_the_module_was_given() {
    let artifact = versioned_snippet_workspace(Some("9"));
    let generated = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");

    let versions = generated
        .iter()
        .map(|artifact| {
            let document = read_back(&artifact.bytes);
            let modules = document
                .modules
                .iter()
                .map(|module| (module.identity.clone(), module.version.clone()))
                .collect::<Vec<_>>();
            (artifact.identity.clone(), modules)
        })
        .collect::<BTreeMap<_, _>>();
    // The catalog's own artifact and the snippet's link to it agree, so the one links to the other.
    assert_eq!(
        versions["drawnui.nx"],
        vec![("drawnui.nx".to_string(), "9".to_string())]
    );
    assert_eq!(
        versions["input.nx"],
        vec![
            ("input.nx".to_string(), String::new()),
            ("drawnui.nx".to_string(), "9".to_string()),
        ]
    );
}

#[test]
fn a_program_built_under_another_version_is_another_program() {
    let unversioned = versioned_snippet_workspace(None);
    let nine = versioned_snippet_workspace(Some("9"));
    let ten = versioned_snippet_workspace(Some("10"));

    assert_ne!(unversioned.fingerprint, nine.fingerprint);
    assert_ne!(nine.fingerprint, ten.fingerprint);
    assert_eq!(
        nine.fingerprint,
        versioned_snippet_workspace(Some("9")).fingerprint
    );
}

#[test]
fn a_module_nothing_references_is_not_in_the_table() {
    let artifact = artifact_from_workspace(
        &[
            ("main.nx", "let root() = { 1 }"),
            ("other.nx", "export let answer() = { 2 }"),
        ],
        "main.nx",
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(entry.modules.len(), 1);
    assert_eq!(entry.modules[0].identity, "main.nx");
}

#[test]
fn the_entry_lists_the_modules_that_declare_its_boundary_subtypes() {
    // `f` takes the abstract `Base`. `X` is declared in a module the entry imports and never
    // references, and `Y` in a module nothing imports; a host may name either by `$type`.
    let artifact = artifact_from_workspace(
        &[
            (
                "main.nx",
                "import \"./base.nx\"\nimport \"./x.nx\"\nlet f(s:Base): string = { \"ok\" }",
            ),
            (
                "base.nx",
                "export abstract type Base = { id:int }\nexport type A extends Base = { a:string }",
            ),
            (
                "x.nx",
                "import \"./base.nx\"\nexport type X extends Base = { x:string }",
            ),
            (
                "y.nx",
                "import \"./base.nx\"\nexport type Y extends Base = { y:string }",
            ),
        ],
        "main.nx",
    );
    let artifacts = all_artifacts(&artifact);
    let table = |identity: &str| {
        artifacts[identity]
            .modules
            .iter()
            .map(|entry| entry.identity.as_str())
            .collect::<Vec<_>>()
    };
    // The referenced module first, then the declaring modules in the program's module order.
    assert_eq!(table("main.nx"), vec!["main.nx", "base.nx", "x.nx", "y.nx"]);
    // Only the entry lists them; every other image still names only what it references.
    assert_eq!(table("x.nx"), vec!["x.nx", "base.nx"]);
    assert_eq!(table("base.nx"), vec!["base.nx"]);
}

#[test]
fn a_record_applied_to_itself_without_end_emits() {
    let artifact = artifact_from_source(
        "type Box = { T:type v:T inner?:<Box T=<Box T=T /> /> }\nlet f(b:<Box T=int />): int = { 1 }",
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(entry.modules.len(), 1);
}

#[test]
fn a_function_nothing_imports_adds_nothing_to_the_entry() {
    let artifact = artifact_from_workspace(
        &[
            ("main.nx", "let root() = { 1 }"),
            (
                "tools.nx",
                "import \"./base.nx\"\nlet use(s:Base): int = { 1 }",
            ),
            (
                "base.nx",
                "export abstract type Base = { id:int }\nexport type A extends Base = { a:string }",
            ),
        ],
        "main.nx",
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(entry.modules.len(), 1);
}

#[test]
fn a_catalog_emits_as_its_own_artifact() {
    let artifact = artifact_from_workspace(&[("drawnui.nx", CATALOG)], "drawnui.nx");
    let generated = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only()).expect("nx ir");
    let document = read_back(&generated[0].bytes);

    assert_eq!(document.modules.len(), 1);
    assert_eq!(
        generated[0].metadata.component_entrypoints,
        vec!["SkiaLabel".to_string(), "SkiaButton".to_string()]
    );
    let text = explain_nx_ir_image(&generated[0].bytes).expect("explain");
    assert_line(&text, "component SkiaLabel external");
    assert_line(&text, "    FontSize: int = 14");
}

#[test]
fn every_module_can_be_emitted_with_the_entry_first() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { answer } from \"../shared/value.nx\"\nlet root() = { answer() }",
            ),
            ("shared/value.nx", "export let answer() = { 42 }"),
        ],
        "app/main.nx",
    );
    let generated = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");
    let identities = generated
        .iter()
        .map(|artifact| artifact.identity.as_str())
        .collect::<Vec<_>>();
    assert_eq!(identities, ["app/main.nx", "shared/value.nx"]);

    let named = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(vec!["shared/value.nx".to_string()]),
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].identity, "shared/value.nx");
}

#[test]
fn an_unknown_module_selection_is_refused() {
    let artifact = artifact_from_source("let root() = { 1 }");
    let error = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(vec!["missing.nx".to_string()]),
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect_err("an unknown module cannot be emitted");
    assert!(
        error.diagnostics.iter().any(|diagnostic| {
            diagnostic.code() == Some("nx-ir-unknown-module")
                && diagnostic.message().contains("missing.nx")
        }),
        "{:?}",
        error.diagnostics
    );
}

#[test]
fn the_debug_section_is_the_only_difference_between_stripped_and_debug_artifacts() {
    let artifact = snippet_workspace();
    let stripped = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only()).expect("nx ir");
    let with_debug = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            debug: true,
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");

    let stripped = read_back(&stripped[0].bytes);
    let mut with_debug = read_back(&with_debug[0].bytes);
    assert!(stripped.debug.is_none());
    let debug = with_debug.debug.take().expect("debug section");
    assert_eq!(with_debug, stripped);
    assert_eq!(debug.source, "let root() = <SkiaLabel Text=\"hi\" />");
    assert_eq!(debug.spans.declarations.len(), 1);
    assert_eq!(debug.spans.nodes.len(), stripped.nodes.len());
}

#[test]
fn emit_options_parse_from_the_sdks_json_form() {
    let options =
        NxIrEmitOptions::from_json(r#"{"modules":["a.nx"],"debug":true}"#).expect("options");
    assert_eq!(options.modules, Some(vec!["a.nx".to_string()]));
    assert!(options.debug);
    assert_eq!(
        NxIrEmitOptions::from_json("").expect("empty"),
        NxIrEmitOptions::default()
    );
    assert_eq!(
        NxIrEmitOptions::from_json("{}").expect("empty object"),
        NxIrEmitOptions::default()
    );
}

#[test]
fn emit_options_refuse_a_key_they_do_not_have() {
    // A version belongs to the module, not the emit; a caller still passing `versions` hears so
    // rather than having its versions silently dropped.
    let error = NxIrEmitOptions::from_json(r#"{"versions":{"drawnui.nx":"9"}}"#)
        .expect_err("versions is not an emit option");
    assert!(error.to_string().contains("versions"), "{error}");
}

// ------------------------------------------------------------------------------------------------
// Explain
// ------------------------------------------------------------------------------------------------

// ------------------------------------------------------------------------------------------------
// Primitive-to-text conversion and numeric widening
// ------------------------------------------------------------------------------------------------

#[test]
fn a_string_plus_an_int_is_emitted_as_concat_over_a_text_node() {
    let text = explain_source("let f(count:int) = { \"Total: \" + count }\nlet root() = { f(3) }");
    // The string constant is a bare operand; only the int is wrapped, and the node names `int`.
    assert_line(&text, "  (\"Total: \" concat text<int>(count))");
}

#[test]
fn a_float32_operand_names_its_type() {
    let text = explain_source("let f(w:float32) = { w + \" px\" }\nlet root() = { 1 }");
    assert_line(&text, "  (text<float32>(w) concat \" px\")");
}

#[test]
fn every_stringifiable_primitive_names_its_own_type() {
    let text = explain_source(
        "let f(a:int32, b:int64, c:float64, d:boolean) = { \"\" + a + b + c + d }\n\
         let root() = { 1 }",
    );
    for ty in ["int32", "int64", "float64", "boolean"] {
        assert_contains(&text, &format!("text<{ty}>("));
    }
}

#[test]
fn a_string_field_access_is_emitted_as_concat_with_no_text_node() {
    let text = explain_source(
        "type Item = { title:string }\n\
         let f(item:Item) = { \"Reorder \" + item.title }\n\
         let root() = { 1 }",
    );
    assert_line(&text, "  (\"Reorder \" concat item.title)");
    assert!(
        !text.contains("text<"),
        "no operand needs a conversion:\n{text}"
    );
}

#[test]
fn a_widened_operand_carries_no_conversion_node() {
    let text = explain_source(
        "let f(n:int, x:float64) = { n + x }\n\
         let g(n:int, x:float64) = { n / x }\n\
         let h(n:int, m:int32) = { n / m }\n\
         let root() = { 1 }",
    );
    assert_line(&text, "  (n add x)");
    // The checked type of the division is float64, so it is the floating-point operator even
    // though one operand is an integer.
    assert_line(&text, "  (n div x)");
    assert_line(&text, "  (n idiv m)");
    assert!(!text.contains("text<"), "widening emits nothing:\n{text}");
}

#[test]
fn a_division_of_a_widened_join_is_the_floating_point_operator() {
    // Each join is a float64, so dividing it by an int is `div` though one branch is an int, and
    // the narrower branch is emitted as it is, with no conversion node.
    let text = explain_source(
        "let pick(b:boolean, n:int, x:float64) = { if b { n } else { x } }\n\
         let ratio(b:boolean, n:int, x:float64, d:int) = { pick(b, n, x) / d }\n\
         let arm(k:int, n:int, x:float64) = { if k is { 1 => n  else => x } }\n\
         let armRatio(k:int, n:int, x:float64, d:int) = { arm(k, n, x) / d }\n\
         let root() = { 1 }",
    );
    assert_line(&text, "  (pick(b, n, x) div d)");
    assert_line(&text, "  (arm(k, n, x) div d)");
    assert!(
        !text.contains("idiv"),
        "every division is a float one:\n{text}"
    );
    assert!(!text.contains("text<"), "widening emits nothing:\n{text}");
}

#[test]
fn float32_arithmetic_is_the_float32_operator() {
    // A runtime carries a float32 as a float64, so the operator names the rounding. A remainder is
    // exact and keeps `mod`, and float64 arithmetic over a float32 operand is plain.
    let text = explain_source(
        "let f32(v:float32, d:float32) = { v + 0.1 - 0.2 * d / 2 }\n\
         let rem(v:float32, d:float32) = { v % d }\n\
         let wide(v:float32, x:float64) = { v * x }\n\
         let root() = { 1 }",
    );
    assert_line(
        &text,
        "  ((v fadd32 0.10000000149011612) fsub32 ((0.20000000298023224 fmul32 d) fdiv32 2.0))",
    );
    assert_line(&text, "  (v mod d)");
    assert_line(&text, "  (v mul x)");
}

#[test]
fn an_operator_in_a_widened_branch_is_chosen_by_the_branch_type() {
    // The widening is applied to the branch's result, so the branch computes at its own type:
    // integer division stays `idiv`, and float32 arithmetic stays `fmul32`.
    let text = explain_source(
        "let half(b:boolean, n:int, x:float64) = { if b { n / 2 } else { x } }\n\
         let pickf(b:boolean, v:float32, x:float64) = { if b { v * 3 } else { x } }\n\
         let arm(k:int, n:int, x:float64) = { if k is { 1 => n / 2  else => x } }\n\
         let list(n:int, x:float64) = { (n / 2) x }\n\
         let root() = { 1 }",
    );
    assert_line(&text, "    (n idiv 2)");
    assert_line(&text, "    (v fmul32 3.0)");
    assert!(
        !text.contains(" div "),
        "no branch is a float division:\n{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.contains("(n idiv 2)") && line.contains('x')),
        "the list element is integer division:\n{text}"
    );
}

#[test]
fn a_constant_expression_at_a_narrow_site_is_emitted_as_its_folded_literal() {
    // Folded at the literals' own types, then given the site's width: `7 / 2` is `3`, and a
    // constant operand of a float32 product is one float32 constant.
    let text = explain_source(
        "let half(): float32 = { 7 / 2 }\n\
         let scaled(w:float32) = { w * (1.5 * 2) }\n\
         let wide() = { 7 / 2 }\n\
         let root() = { 1 }",
    );
    assert_line(&text, "  3.0");
    assert_line(&text, "  (w fmul32 3.0)");
    // Without a site to narrow to, the expression is left for evaluation.
    assert_line(&text, "  (7 idiv 2)");
}

#[test]
fn a_text_body_at_a_string_content_property_is_emitted_as_one_concat_chain() {
    let text = explain_source(
        "type Label = { content text:string }\n\
         let f(count:int) = <Label>Total: {count} left</Label>\n\
         let root() = { 1 }",
    );
    // The space before `left` is layout the grammar keeps out of the run, put back as written.
    assert_contains(
        &text,
        "(((\"Total: \" concat text<int>(count)) concat \" \") concat \"left\")",
    );
}

#[test]
fn a_text_node_is_kind_20_and_reads_back_from_the_image() {
    assert_eq!(kinds::node::TEXT, 20);
    assert_eq!(
        kinds::name(kinds::node::NAMES, kinds::node::TEXT),
        Some("text")
    );

    let artifact = artifact_from_source("let root(count:int) = { \"n=\" + count }");
    let model = entry_artifact(&artifact);
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

#[test]
fn explain_refuses_another_schema_version_naming_both() {
    let artifact = artifact_from_source("let root() = { 1 }");
    let mut bytes = image_bytes(&artifact);
    bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
    let error = explain_nx_ir_image(&bytes).expect_err("schema 3 is refused");
    assert_eq!(
        error,
        ExplainError::SchemaVersion {
            found: 3,
            supported: 6
        }
    );
    assert!(error.to_string().contains("schema version 3"));
    assert!(error.to_string().contains("schema version 6"));
}

#[test]
fn explain_annotates_declarations_with_line_and_column_when_debug_is_present() {
    let artifact = artifact_from_source("let answer() = { 1 }\n\nlet root() = { answer() }");
    let generated = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            debug: true,
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");
    let text = explain_nx_ir_image(&generated[0].bytes).expect("explain");
    assert_line(&text, "function answer() @1:1-1:21 =");
    assert_line(&text, "function root() @3:1-3:26 =");
    assert_line(&text, "  answer()");
}

/// A literal carries no span of its own; its span lives in the module's span map. Reading the node
/// instead left every literal and identifier pointing at offset zero, which is line 1 column 1 for
/// every diagnostic a runtime reports against one.
#[test]
fn explain_annotates_literal_and_identifier_nodes_with_where_they_were_written() {
    let artifact = artifact_from_source("let answer() = { 41 }\n\nlet root() = { answer() }");
    let generated = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            debug: true,
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");
    let document = read_back(&generated[0].bytes);
    let spans = &document.debug.expect("debug section").spans.nodes;
    assert!(
        !spans.is_empty() && spans.iter().all(|span| *span != [0, 0]),
        "every node span should name where it was written, but some are [0, 0]: {spans:?}"
    );
    assert!(
        spans.contains(&[17, 19]),
        "the literal 41 should be located at its own offsets: {spans:?}"
    );
}

/// `ir explain` is the support tool for artifacts another toolchain wrote or a person edited, so a
/// span that does not land on a character boundary must read as text, not panic the CLI.
#[test]
fn explain_reads_a_span_that_falls_inside_a_character() {
    let artifact = artifact_from_source("let root() = { \"héllo\" }");
    let program = crate::build_codegen_program(&artifact).expect("codegen program");
    let mut document = build_nx_ir_artifacts(
        &program,
        &NxIrEmitOptions {
            debug: true,
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir")
    .remove(0);
    // The second byte of the 'é' at offset 17, and an offset past the end of the source.
    document
        .debug
        .as_mut()
        .expect("debug section")
        .spans
        .declarations[0] = [18, 1_000_000];
    let bytes = write_nx_ir_image(&document).expect("image");
    let text = explain_nx_ir_image(&bytes).expect("explain");
    assert_line(&text, "function root() @1:18-1:25 =");
}

// ------------------------------------------------------------------------------------------------
// References
// ------------------------------------------------------------------------------------------------

/// Generated IR must contain no reference that failed to resolve to a declaration.
///
/// `Fit` is not imported by `app.nx`, so there is no visible name to resolve `cover` by. The
/// reference carries the union's declaring origin instead.
#[test]
fn a_case_of_an_unimported_union_is_referenced_by_its_declaring_module() {
    let text = explain_entry(
        &[
            (
                "app.nx",
                "import { Img } from \"./widgets.nx\"\nlet root() = { <Img fit=cover /> }",
            ),
            (
                "widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit: Fit = {Fit.fill} /> = <div fit={fit} />",
            ),
        ],
        "app.nx",
    );
    // `let <Img ... />` declares a function, so the element is a call.
    assert_line(&text, "  widgets.nx:Img(widgets.nx:Fit.cover)");
}

/// The same, for a case reached through the name a selective import alias bound.
#[test]
fn a_case_of_an_aliased_union_is_referenced_by_its_declaring_module() {
    let text = explain_entry(
        &[
            (
                "app.nx",
                "import { Img, Fit as ui.Fit } from \"./widgets.nx\"\nlet root() = { <Img fit={ui.Fit.cover} /> }",
            ),
            (
                "widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit: Fit = {Fit.fill} /> = <div fit={fit} />",
            ),
        ],
        "app.nx",
    );
    assert_line(&text, "  widgets.nx:Img(widgets.nx:Fit.cover)");
}

/// A default naming a field materialized after it cannot be emitted.
#[test]
fn a_default_naming_a_field_declared_after_it_is_refused() {
    let artifact = artifact_from_source(
        "abstract component <Node />\n\
         external component <Leaf extends Node />\n\
         component <A extends Node a:int = {b} b:int = 1 /> = { <Leaf /> }\n\
         let root() = { <A /> }",
    );

    let error = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only())
        .expect_err("a default with nothing to read should not emit");

    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message().contains("'b'")),
        "expected the unreadable name to be reported, got: {:?}",
        error.diagnostics
    );
}

/// A component body is a value position like any other, so a bare case there reaches the IR, and
/// both spellings of the case emit the same thing.
#[test]
fn a_bare_case_in_a_component_body_emits_like_the_qualified_form() {
    let preamble = "type Fit = fill | contain | cover\nexternal component <Img fit?:Fit />\nabstract external component <Node />\n";
    let bare = explain_source(&format!(
        "{preamble}component <A extends Node /> = {{ <Img fit=cover /> }}\nlet root() = {{ <A /> }}"
    ));
    let qualified = explain_source(&format!(
        "{preamble}component <A extends Node /> = {{ <Img fit={{Fit.cover}} /> }}\nlet root() = {{ <A /> }}"
    ));
    assert_line(&bare, "    <Img fit=Fit.cover />");
    // The two sources differ, so their fingerprints on the first line do; nothing else may.
    let body = |text: &str| text.lines().skip(1).collect::<Vec<_>>().join("\n");
    assert_eq!(body(&bare), body(&qualified));
}

#[test]
fn a_call_across_modules_names_the_declaring_module() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { answer } from \"../shared/value.nx\"\nlet root(): int = { answer() }",
            ),
            ("shared/value.nx", "export let answer(): int = { 42 }"),
        ],
        "app/main.nx",
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(entry.modules.len(), 2);
    assert_eq!(entry.modules[1].identity, "shared/value.nx");
    assert_line(&explain(&entry), "  shared/value.nx:answer()");
}

/// Fields are flattened into the IR, so the base chain is what tells a runtime that a value
/// stamped `User` is acceptable where a `Base` was asked for.
#[test]
fn records_and_unions_carry_their_base_chain() {
    let text = explain_entry(
        &[
            (
                "app/main.nx",
                r#"import { Base } from "../shared/model.nx"
abstract type Named extends Base = { label:string }
type User extends Named = { role:string }
type Shape extends Base =
  | circle { r:int }
  | square { s:int }
type Loose = { free:string }
let root(user: User): User = { user }"#,
            ),
            (
                "shared/model.nx",
                r#"export abstract type Base = { name:string }"#,
            ),
        ],
        "app/main.nx",
    );
    // Nearest first, and reaching past the immediate base to the one it extends.
    assert_line(&text, "record Named abstract extends shared/model.nx:Base");
    assert_line(&text, "record User extends Named, shared/model.nx:Base");
    // A union's cases all inherit the union's base, so the chain sits on the union itself.
    assert_line(&text, "union Shape extends shared/model.nx:Base");
    assert_line(&text, "record Loose");
    // Inherited fields come first, flattened into the record.
    assert_line(&text, "  name: string required");
    assert_line(&text, "  label: string required");
    assert_line(&text, "  role: string required");
}

#[test]
fn nominal_type_references_name_their_declaring_module() {
    let text = explain_entry(
        &[
            (
                "app/main.nx",
                "import { User } from \"../shared/model.nx\"\nlet root(user: User): User = { user }",
            ),
            ("shared/model.nx", "export type User = { name:string }"),
        ],
        "app/main.nx",
    );
    assert_line(
        &text,
        "function root(user: shared/model.nx:User): shared/model.nx:User =",
    );
}

#[test]
fn a_declared_element_type_is_not_shadowed_by_the_builtin_element_supertype() {
    let text = explain_entry(
        &[
            (
                "app/main.nx",
                "import { Element } from \"../shared/model.nx\"\nlet root(value: Element): Element = { value }",
            ),
            ("shared/model.nx", "export type Element = { id:string }"),
        ],
        "app/main.nx",
    );
    assert_line(
        &text,
        "function root(value: shared/model.nx:Element): shared/model.nx:Element =",
    );
}

#[test]
fn directory_loaded_cross_library_type_references_survive_per_module_emission() {
    let temp = TempDir::new().expect("temp dir");
    let dirs = ["flow-step", "ui", "question-flow", "chat-link"].map(|name| temp.path().join(name));
    for dir in &dirs {
        fs::create_dir_all(dir).expect("dir");
    }
    fs::write(
        dirs[0].join("FlowStep.nx"),
        "export type FlowStep = { id:string }",
    )
    .expect("write");
    fs::write(
        dirs[1].join("TextInput.nx"),
        "export external component <TextInput value:string />",
    )
    .expect("write");
    fs::write(
        dirs[2].join("QuestionFlow.nx"),
        "import { FlowStep } from \"../flow-step\"\nimport { TextInput } from \"../ui\"\nexport type QuestionFlow = { firstStep:FlowStep input:TextInput }",
    )
    .expect("write");
    fs::write(
        dirs[3].join("ChatLinkConfig.nx"),
        "import { QuestionFlow } from \"../question-flow\"\nexport type ChatLinkConfig = { questionFlow:QuestionFlow }",
    )
    .expect("write");

    let registry = LibraryRegistry::new();
    registry
        .load_library_from_directory(&dirs[2])
        .expect("question-flow library");
    registry
        .load_library_from_directory(&dirs[3])
        .expect("chat-link library");
    let artifact = artifact_from_workspace_with(
        &[(
            "app/main.nx",
            "import { ChatLinkConfig } from \"../chat-link\"\nlet root() = { \"ready\" }",
        )],
        "app/main.nx",
        &registry.build_context(),
    );

    let artifacts = all_artifacts(&artifact);
    let chat_link = artifacts
        .iter()
        .find(|(identity, _)| identity.ends_with("ChatLinkConfig.nx"))
        .map(|(_, artifact)| explain(artifact))
        .expect("chat-link artifact");
    let question_flow = artifacts
        .iter()
        .find(|(identity, _)| identity.ends_with("QuestionFlow.nx"))
        .map(|(_, artifact)| explain(artifact))
        .expect("question-flow artifact");

    assert_contains(&chat_link, "QuestionFlow.nx:QuestionFlow required");
    assert_contains(&question_flow, "FlowStep.nx:FlowStep required");
    assert_contains(&question_flow, "TextInput.nx:TextInput required");
}

#[test]
fn optional_unions_content_fields_and_descriptors_read_as_written() {
    let temp = TempDir::new().expect("temp dir");
    let flow_dir = temp.path().join("flow");
    let ui_dir = temp.path().join("ui");
    fs::create_dir_all(&flow_dir).expect("flow dir");
    fs::create_dir_all(&ui_dir).expect("ui dir");
    fs::write(
        flow_dir.join("Flow.nx"),
        "export type FlowCompletion = continue | end { message:string }\nexport type QuestionFlow = {\n  completion?:FlowCompletion\n  content steps:Element\n}",
    )
    .expect("flow source");
    fs::write(
        ui_dir.join("Panel.nx"),
        "export external component <Panel content body:Element />",
    )
    .expect("ui source");
    let registry = LibraryRegistry::new();
    registry
        .load_library_from_directory(&flow_dir)
        .expect("flow library");
    registry
        .load_library_from_directory(&ui_dir)
        .expect("ui library");
    let artifact = artifact_from_workspace_with(
        &[(
            "app/main.nx",
            "import { QuestionFlow } from \"../flow\"\nimport { Panel } from \"../ui\"\nlet omitted(): QuestionFlow = { <QuestionFlow><Panel><span /></Panel></QuestionFlow> }\nlet explicit(): QuestionFlow = { <QuestionFlow completion={}><Panel><span /></Panel></QuestionFlow> }\nlet root(): QuestionFlow+ = { omitted() explicit() }",
        )],
        "app/main.nx",
        &registry.build_context(),
    );

    let artifacts = all_artifacts(&artifact);
    let flow = artifacts
        .iter()
        .find(|(identity, _)| identity.ends_with("Flow.nx"))
        .map(|(_, artifact)| explain(artifact))
        .expect("flow artifact");
    assert_line(&flow, "  completion: FlowCompletion?");
    // `Element` is the top type of elements, which the IR spells as `object`.
    assert_line(&flow, "  content steps: object required");

    let main = explain(&artifacts["app/main.nx"]);
    assert_contains(&main, "Flow.nx:QuestionFlow>");
    assert_contains(&main, "Panel.nx:Panel>");
    assert_line(&main, "      <span />");
    // A written empty value is the empty sequence, not a value of its own.
    assert_contains(&main, "Flow.nx:QuestionFlow completion={}>");
    assert!(!main.contains("null"), "{main}");
}

#[test]
fn missing_semantic_data_fails_without_a_partial_artifact() {
    let mut artifact = artifact_from_source("let root() = { 42 }");
    artifact.root_modules[0].lowered_module = None;

    let error = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only())
        .expect_err("missing semantic data should fail IR emission");
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code() == Some("codegen-missing-semantic-data")),
        "diagnostics: {:?}",
        error.diagnostics
    );
}

/// A default inherited from a base component declared in another module was written in that
/// module's text, so it carries no span into this artifact's source.
#[test]
fn an_inherited_default_carries_no_span_into_the_artifact() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { Question } from \"../shared/ui.nx\"\nexternal component <ShortTextQuestion extends Question placeholder?:string />\nlet root() = { <ShortTextQuestion /> }",
            ),
            (
                "shared/ui.nx",
                "export abstract external component <Question label:string = \"Untitled\" />",
            ),
        ],
        "app/main.nx",
    );
    let generated = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            debug: true,
            ..NxIrEmitOptions::entry_only()
        },
    )
    .expect("nx ir");
    let document = read_back(&generated[0].bytes);
    let debug = document.debug.clone().expect("debug section");
    let spans = &debug.spans.nodes;
    assert!(spans.contains(&[-1, -1]), "{spans:?}");
    assert!(spans.iter().any(|span| span[0] >= 0), "{spans:?}");
    assert_eq!(spans.len(), document.nodes.len());
    let text = explain(&document);
    assert_line(&text, "    label: string = \"Untitled\"");
    assert_line(&text, "    placeholder: string?");
}

// ------------------------------------------------------------------------------------------------
// Nodes and literals
// ------------------------------------------------------------------------------------------------

#[test]
fn loops_matches_union_cases_and_big_integers_read_as_written() {
    let loops =
        explain_source("let <Labels items:int+ /> = {for item, index in items { item + index }}");
    assert_line(&loops, "  for item, index in items yield");
    assert_line(&loops, "    (item add index)");

    let matches = explain_source(
        "let root(x:int): string = {\n    if x is {\n        0 => \"zero\"\n        1, 2 => \"small\"\n        else => \"many\"\n    }\n}",
    );
    assert_line(&matches, "  if x is");
    assert_line(&matches, "    0 =>");
    assert_line(&matches, "      \"zero\"");
    assert_line(&matches, "    1 | 2 =>");
    assert_line(&matches, "    else =>");
    assert_line(&matches, "      \"many\"");

    let union = explain_source(
        "type LoadState = idle | failed { message:string }\nlet root(): LoadState = { <LoadState.failed message={\"Offline\"} /> }",
    );
    assert_line(&union, "  <LoadState.failed message=\"Offline\" />");

    let big = entry_artifact(&artifact_from_source("let root() = { 9007199254740993 }"));
    let digits = big
        .strings
        .iter()
        .position(|string| string == "9007199254740993")
        .expect("the digits are interned") as i64;
    assert_eq!(
        big.constants,
        vec![nx_ir::IrItem::ints([kinds::constant::BIGINT, digits])]
    );
    assert_line(&explain(&big), "  9007199254740993");
}

/// An expression written inside an intrinsic element carries the same operator as the same
/// expression written outside one: the division of two ints is integer division either way.
#[test]
fn a_division_inside_an_intrinsic_element_is_integer_division() {
    let inside = explain_source("let root() = <div>{7 / 2}</div>");
    assert_line(&inside, "    (7 idiv 2)");
    let outside = explain_source("let root() = { 7 / 2 }");
    assert_line(&outside, "  (7 idiv 2)");
    let real = explain_source("let root() = { 7.0 / 2.0 }");
    assert_line(&real, "  (7.0 div 2.0)");
}

fn float_property_program(literal: &str) -> String {
    format!("external component <B v:float64 />\nlet root() = {{ <B v={literal} /> }}\n")
}

/// Strips what two programs cannot share when their source text differs: the fingerprint over it.
fn without_fingerprint(artifact: &ProgramArtifact) -> NxIrArtifact {
    let mut artifact = entry_artifact(artifact);
    for module in &mut artifact.modules {
        module.fingerprint = 0;
    }
    artifact
}

#[test]
fn an_int_literal_at_a_float_site_emits_the_same_ir_as_a_real_literal() {
    assert_eq!(
        without_fingerprint(&artifact_from_source(&float_property_program("24"))),
        without_fingerprint(&artifact_from_source(&float_property_program("24.0")))
    );
    let float32 = |literal: &str| {
        format!("external component <B v:float32 />\nlet root() = {{ <B v={literal} /> }}\n")
    };
    assert_eq!(
        without_fingerprint(&artifact_from_source(&float32("24"))),
        without_fingerprint(&artifact_from_source(&float32("24.0")))
    );
    let lists = |x: &str, items: &str| {
        format!(
            "type Opts = {{ x:float64 = {x} }}\nexternal component <B v:float64+ />\nlet root() = {{ <B v={{{items}}} /> }}\n"
        )
    };
    assert_eq!(
        without_fingerprint(&artifact_from_source(&lists("0", "1 2 3"))),
        without_fingerprint(&artifact_from_source(&lists("0.0", "1.0 2.0 3.0")))
    );
}

#[test]
fn an_int_literal_at_a_float_site_is_not_emitted_as_an_integer_constant() {
    let artifact = entry_artifact(&artifact_from_source(&float_property_program("24")));
    // Asserting only equality with the real spelling would pass if both emitted an integer.
    assert_eq!(
        artifact.constants,
        vec![nx_ir::IrItem::list([
            nx_ir::IrItem::Int(kinds::constant::FLOAT),
            nx_ir::IrItem::Float(24.0)
        ])]
    );
    assert_line(&explain(&artifact), "  <B v=24.0 />");
}

#[test]
fn a_component_reads_with_its_props_state_and_body() {
    let text = explain_source(
        "external component <TextInput value:string />\ncomponent <SearchBox placeholder:string = \"Find docs\" /> = {\n  state { query:string = { placeholder } }\n  <TextInput value={query} />\n}\nlet root() = { <SearchBox /> }",
    );
    assert_line(&text, "component TextInput external");
    assert_line(&text, "component SearchBox");
    assert_line(&text, "  props");
    assert_line(&text, "    placeholder: string = \"Find docs\"");
    assert_line(&text, "  state");
    assert_line(&text, "    query: string = placeholder");
    assert_line(&text, "  body =");
    assert_line(&text, "    <TextInput value=query />");
}

#[test]
fn slots_are_declaration_local_integers() {
    let artifact = entry_artifact(&artifact_from_source(
        "let f(a:int+, b:int) = { for x in a { x + b } }\nlet g(c:int) = { c }",
    ));
    let slots = artifact
        .nodes
        .iter()
        .filter_map(|node| {
            let entry = node.as_list()?;
            (entry[0].as_int()? == kinds::node::SLOT).then(|| {
                (
                    entry[1].as_int().unwrap(),
                    artifact.strings[entry[2].as_int().unwrap() as usize].clone(),
                )
            })
        })
        .collect::<Vec<_>>();
    // `a` and `b` are parameters 0 and 1 of `f`; `x` is the next local, 2; `c` is 0 again in `g`.
    assert_eq!(
        slots,
        vec![
            (0, "a".to_string()),
            (2, "x".to_string()),
            (1, "b".to_string()),
            (0, "c".to_string()),
        ]
    );
}

#[test]
fn a_name_and_a_type_are_written_once() {
    let source = "external component <Label Text?:string />\nlet root() = { <Label Text=\"a\" /> <Label Text=\"b\" /> <Label Text=\"c\" /> }";
    let artifact = entry_artifact(&artifact_from_source(source));
    assert_eq!(
        artifact
            .strings
            .iter()
            .filter(|string| string.as_str() == "Text")
            .count(),
        1
    );
    // The prop's read type `string?` is one `seq` entry, however many props are typed by it.
    let optional_strings = artifact
        .types
        .iter()
        .filter(|ty| ty.as_list().and_then(|entry| entry[0].as_int()) == Some(kinds::ty::SEQ))
        .count();
    assert_eq!(optional_strings, 1);
}

// ------------------------------------------------------------------------------------------------
// Occurrences and the presence operators
// ------------------------------------------------------------------------------------------------

/// The `seq` entries of a type table, as their occurrence cells.
fn seq_occurrence_cells(artifact: &NxIrArtifact) -> Vec<i64> {
    let mut cells = artifact
        .types
        .iter()
        .filter_map(|ty| {
            let entry = ty.as_list()?;
            (entry[0].as_int()? == kinds::ty::SEQ).then(|| entry[2].as_int().unwrap())
        })
        .collect::<Vec<_>>();
    cells.sort_unstable();
    cells
}

/// The index of the first node of `kind`, if any.
fn node_index_of_kind(artifact: &NxIrArtifact, kind: i64) -> Option<usize> {
    artifact.nodes.iter().position(|node| {
        node.as_list()
            .and_then(|entry| entry.first())
            .and_then(nx_ir::IrItem::as_int)
            == Some(kind)
    })
}

#[test]
fn each_occurrence_is_one_seq_type() {
    assert_eq!(kinds::ty::SEQ, 5);
    assert_eq!(kinds::name(kinds::ty::NAMES, kinds::ty::SEQ), Some("seq"));
    // The retired kinds keep their numbers so no later kind reuses them, and are not named.
    assert_eq!(kinds::ty::ARRAY, 2);
    assert_eq!(kinds::ty::NULLABLE, 3);
    assert_eq!(kinds::node::NULL, 0);
    assert_eq!(kinds::name(kinds::ty::NAMES, kinds::ty::ARRAY), None);
    assert_eq!(kinds::name(kinds::ty::NAMES, kinds::ty::NULLABLE), None);
    assert_eq!(kinds::name(kinds::node::NAMES, kinds::node::NULL), None);

    let artifact = entry_artifact(&artifact_from_source(
        "type Person = { name:string }\n\
         type Book = { title:string subtitle?:string authors:Person+ tags?:string+ }\n\
         let root() = { 1 }",
    ));
    let text = explain(&artifact);
    // A field is typed by its read type: `subtitle?:string` reads as `string?`, `tags?:string+`
    // as `string*`, and neither is `required`.
    assert_line(&text, "  title: string required");
    assert_line(&text, "  subtitle: string?");
    assert_line(&text, "  authors: Person+ required");
    assert_line(&text, "  tags: string*");
    assert_eq!(
        seq_occurrence_cells(&artifact),
        [
            kinds::ty::OCCURRENCE_EMPTY,
            kinds::ty::OCCURRENCE_MANY,
            kinds::ty::OCCURRENCE_EMPTY | kinds::ty::OCCURRENCE_MANY,
        ],
        "one seq entry per occurrence: {:?}",
        artifact.types
    );
    let field_lines = text
        .lines()
        .filter(|line| line.starts_with("  "))
        .collect::<Vec<_>>()
        .join("\n");
    for word in ["nullable", "null", "[]"] {
        assert!(!field_lines.contains(word), "no {word:?} in:\n{text}");
    }
    assert!(
        artifact.required_features.is_empty(),
        "a seq type needs no feature: {:?}",
        artifact.required_features
    );
}

#[test]
fn the_presence_operators_are_nodes_behind_a_feature() {
    assert_eq!(kinds::node::EXISTS, 23);
    assert_eq!(kinds::node::OPTIONAL_MEMBER, 24);
    assert_eq!(kinds::node::COALESCE, 25);
    assert_eq!(
        kinds::name(kinds::node::NAMES, kinds::node::EXISTS),
        Some("exists")
    );
    assert_eq!(
        kinds::name(kinds::node::NAMES, kinds::node::OPTIONAL_MEMBER),
        Some("optionalMember")
    );
    assert_eq!(
        kinds::name(kinds::node::NAMES, kinds::node::COALESCE),
        Some("coalesce")
    );

    let artifact = artifact_from_source(
        "type Person = { name:string }\n\
         type Book = { author?:Person }\n\
         let byline(b:Book): string = { if b.author? { b.author.name } else { b.author?.name ?? \"anonymous\" } }\n\
         let root() = { 1 }",
    );
    let model = entry_artifact(&artifact);
    let text = explain(&model);
    assert_line(&text, "  if b.author? then");
    assert_line(&text, "    b.author.name");
    assert_line(&text, "    (b.author?.name ?? \"anonymous\")");
    assert_eq!(
        model.required_features,
        [NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1],
        "{:?}",
        model.required_features
    );

    // `[23, operand]`, `[24, base, member]` and `[25, lhs, rhs]`.
    let exists = node_of_kind(&model, kinds::node::EXISTS);
    assert_eq!(exists.len(), 2);
    let step = node_of_kind(&model, kinds::node::OPTIONAL_MEMBER);
    assert_eq!(step.len(), 3);
    assert_eq!(model.strings[step[2].as_int().unwrap() as usize], "name");
    let coalesce = node_of_kind(&model, kinds::node::COALESCE);
    assert_eq!(coalesce.len(), 3);
    assert_eq!(
        coalesce[1].as_int(),
        Some(node_index_of_kind(&model, kinds::node::OPTIONAL_MEMBER).unwrap() as i64),
        "the fallback's left operand is the step"
    );

    let bytes = image_bytes(&artifact);
    let image = NxIrImage::open(&bytes).expect("a valid image");
    assert_eq!(
        image.required_features().collect::<Vec<_>>(),
        [NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1]
    );
    assert_eq!(read_back(&bytes), model);
    assert_eq!(explain_nx_ir_image(&bytes).expect("explain"), text);
}

#[test]
fn the_empty_pattern_is_a_pattern_form() {
    let artifact = artifact_from_source(
        "let f(o?:int): int = { if o is { {} => 0 else => o } }\nlet root() = { f(1) }",
    );
    let model = entry_artifact(&artifact);
    let text = explain(&model);
    assert_line(&text, "  if o is");
    assert_line(&text, "    {} =>");
    assert_line(&text, "      0");
    assert_line(&text, "    else =>");
    assert_line(&text, "      o");
    assert_eq!(
        model.required_features,
        [NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1],
        "{:?}",
        model.required_features
    );
    // The pattern is the empty `array` node; no node kind stands for a null value.
    assert!(
        model.nodes.iter().any(|node| {
            node.as_list().is_some_and(|entry| {
                entry[0].as_int() == Some(kinds::node::ARRAY) && entry.len() == 2
            })
        }),
        "{:?}",
        model.nodes
    );
    assert!(node_index_of_kind(&model, kinds::node::NULL).is_none());
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

/// A parameter declared `p?:T` is typed by its read type, `T?`, like a field or a prop, so a
/// runtime normalizes an omitted argument to the empty value.
#[test]
fn an_optional_parameter_is_typed_by_its_read_type() {
    let artifact = entry_artifact(&artifact_from_source(
        "let f(o?:int): int = { o ?? 0 }\nlet root() = { f(1) }",
    ));
    let text = explain(&artifact);
    assert_contains(&text, "function f(o?: int): int =");
    assert_eq!(
        seq_occurrence_cells(&artifact),
        [kinds::ty::OCCURRENCE_EMPTY]
    );
}

/// A function or value carries its declared result type, which a runtime normalizes the result
/// to, and marks a result whose type, declared or inferred, is a standalone `T?`, which an entry
/// call returns to the host as `null`.
#[test]
fn a_declaration_carries_its_declared_result_and_whether_it_is_optional() {
    let artifact = entry_artifact(&artifact_from_source(
        "let many(): int+ = { 5 }
         let maybe(): string? = { if false { \"a\" } }
         let inferred() = { if false { 1 } }
         let plain() = { 1 }
         let ones: int* = { 1 }
         let root() = { many() }",
    ));
    let text = explain(&artifact);
    assert_line(&text, "function many(): int+ =");
    assert_line(&text, "function maybe(): string? (optional result) =");
    assert_line(&text, "function inferred() (optional result) =");
    assert_line(&text, "function plain() =");
    assert_line(&text, "value ones: int* =");
    let image = image_bytes(&artifact_from_source(
        "let maybe(): string? = { {} }\nlet root() = { maybe() }",
    ));
    let read = read_back(&image);
    let maybe = read
        .declarations
        .iter()
        .filter_map(nx_ir::IrItem::as_list)
        .find(|entry| {
            entry[1]
                .as_int()
                .is_some_and(|index| read.strings[index as usize] == "maybe")
        })
        .expect("function declaration");
    assert_eq!(maybe[5].as_int(), Some(kinds::declaration::RESULT_OPTIONAL));
}

/// The flags cells of each parameter of the declaration named `name`.
fn declaration_param_flags(artifact: &NxIrArtifact, name: &str) -> Vec<i64> {
    let entry = artifact
        .declarations
        .iter()
        .filter_map(nx_ir::IrItem::as_list)
        .find(|entry| {
            entry[0].as_int() == Some(kinds::declaration::FUNCTION)
                && entry[1]
                    .as_int()
                    .is_some_and(|index| artifact.strings[index as usize] == name)
        })
        .expect("function declaration");
    entry[2]
        .as_list()
        .expect("parameter list")
        .iter()
        .map(|param| {
            param.as_list().expect("parameter")[3]
                .as_int()
                .expect("flags")
        })
        .collect()
}

/// A declaration's parameter carries the flags a function type's parameter does, so a runtime
/// binding a call by name knows an optional parameter may be left out.
#[test]
fn a_function_parameter_carries_its_optional_and_content_flags() {
    let artifact = entry_artifact(&artifact_from_source(
        "let <Row Item:string Note?:string content Body?:string />: string = { Item }\n\
         let root() = { <Row Item=\"x\" /> }",
    ));
    assert_eq!(
        declaration_param_flags(&artifact, "Row"),
        [
            0,
            kinds::ty::FUNCTION_PARAM_OPTIONAL,
            kinds::ty::FUNCTION_PARAM_CONTENT | kinds::ty::FUNCTION_PARAM_OPTIONAL,
        ]
    );
}

/// A parameter's default is a node of the declaring function, and an element call that leaves a
/// parameter out passes `-1` in its place, so the function fills it with the default it declares.
#[test]
fn a_parameter_default_is_the_functions_and_a_call_leaves_the_parameter_out() {
    let artifact = entry_artifact(&artifact_from_source(
        "let f(a:int, b:int = { a + 1 }, c?:int) = { a }\n\
         let root() = { <f a=1 c=2 /> }",
    ));
    let entry = artifact
        .declarations
        .iter()
        .filter_map(nx_ir::IrItem::as_list)
        .find(|entry| {
            entry[0].as_int() == Some(kinds::declaration::FUNCTION)
                && entry[1]
                    .as_int()
                    .is_some_and(|index| artifact.strings[index as usize] == "f")
        })
        .expect("function declaration");
    let defaults = entry[2]
        .as_list()
        .expect("parameter list")
        .iter()
        .map(|param| {
            param.as_list().expect("parameter")[2]
                .as_int()
                .expect("default")
        })
        .collect::<Vec<_>>();
    assert_eq!(defaults[0], -1);
    assert!(defaults[1] >= 0, "b's default is a node");
    assert_eq!(defaults[2], -1);

    let call_args = artifact
        .nodes
        .iter()
        .filter_map(nx_ir::IrItem::as_list)
        .find(|node| node[0].as_int() == Some(kinds::node::CALL))
        .map(|node| {
            node[2]
                .as_list()
                .expect("arguments")
                .iter()
                .map(|arg| arg.as_int().expect("argument"))
                .collect::<Vec<_>>()
        })
        .expect("call node");
    assert_eq!(call_args.len(), 3);
    assert_eq!(call_args[1], -1);
}

#[test]
fn a_program_without_the_operators_lists_no_occurrence_feature() {
    let artifact = entry_artifact(&artifact_from_source(
        "type Book = { subtitle?:string tags:string+ }\nlet root() = { <Book tags={\"a\"} /> }",
    ));
    assert!(
        artifact.required_features.is_empty(),
        "{:?}",
        artifact.required_features
    );
    assert_eq!(
        seq_occurrence_cells(&artifact),
        [kinds::ty::OCCURRENCE_EMPTY, kinds::ty::OCCURRENCE_MANY]
    );
}

/// A written `{}` is the empty `array` node wherever it appears, and reads back as `{}`.
#[test]
fn a_written_empty_value_is_an_empty_array_node() {
    let text = explain_source(
        "type Book = { title:string author?:string tags?:string+ }\n\
         let root() = <Book title=\"C\" author={} tags={} />",
    );
    assert_line(&text, "  <Book title=\"C\" author={} tags={} />");
    assert!(!text.contains("null"), "{text}");
}

/// The retired kinds are not laid out by schema 5: a model carrying one cannot be written, and the
/// explainer reports it as malformed rather than rendering it.
#[test]
fn the_retired_kinds_are_refused_as_malformed() {
    let model = entry_artifact(&artifact_from_source(
        "type Book = { tags:string+ }\nlet root() = { 1 }",
    ));
    let seq_index = model
        .types
        .iter()
        .position(|ty| ty.as_list().and_then(|entry| entry[0].as_int()) == Some(kinds::ty::SEQ))
        .expect("the seq type");
    let item = model.types[seq_index].as_list().unwrap()[1]
        .as_int()
        .unwrap();

    for retired in [kinds::ty::ARRAY, kinds::ty::NULLABLE] {
        let mut doctored = model.clone();
        doctored.types[seq_index] = nx_ir::IrItem::ints([retired, item]);
        let error = write_nx_ir_image(&doctored).expect_err("a retired type kind is not written");
        assert!(
            error.to_string().contains(&format!("kind {retired}")),
            "{error}"
        );
        let error = explain_nx_ir(&doctored).expect_err("a retired type kind is malformed");
        assert!(
            matches!(&error, ExplainError::Malformed(message) if message.contains("retired")),
            "{error}"
        );
    }

    let number_index =
        node_index_of_kind(&model, kinds::node::NUMBER).expect("the literal 1 is a number node");
    let mut doctored = model.clone();
    doctored.nodes[number_index] = nx_ir::IrItem::ints([kinds::node::NULL]);
    let error = write_nx_ir_image(&doctored).expect_err("a null node is not written");
    assert!(error.to_string().contains("kind 0"), "{error}");
    let error = explain_nx_ir(&doctored).expect_err("a null node is malformed");
    assert!(
        matches!(&error, ExplainError::Malformed(message) if message.contains("retired")),
        "{error}"
    );
}

// ------------------------------------------------------------------------------------------------
// Derived declarations and intrinsics
// ------------------------------------------------------------------------------------------------

#[test]
fn a_referenced_update_record_is_declared_with_its_own_schema() {
    let artifact = artifact_from_source(
        "type User = { name:string = \"anon\" email?:string }\nlet patch() = <User.Update email={} />",
    );
    let entry = entry_artifact(&artifact);
    let text = explain(&entry);
    assert_line(&text, "record User.Update update of User");
    // Every update field may be absent and none has a default, so the lines carry neither; the
    // `?` on `email` is the clearable mark copied from the target's optional field.
    let update_lines = text
        .lines()
        .skip_while(|line| *line != "record User.Update update of User")
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .collect::<Vec<_>>();
    assert_eq!(update_lines, vec!["  name: string", "  email: string?"]);
    assert_line(&text, "  <User.Update email={} />");
    assert!(entry
        .required_features
        .contains(&NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1.to_string()));
}

#[test]
fn derived_declarations_a_program_never_references_are_omitted() {
    let entry = entry_artifact(&artifact_from_source(
        "type User = { name:string }\nlet user() = <User name=\"Ada\" />",
    ));
    let text = explain(&entry);
    assert!(!text.contains("User.Update"), "{text}");
    assert!(!text.contains("User.Property"), "{text}");
    assert!(
        entry.required_features.is_empty(),
        "{:?}",
        entry.required_features
    );
}

#[test]
fn an_update_construction_names_the_update_record() {
    let text = explain_source(
        "component <Counter step:int = 1 /> = { state { count:int = 0 label:string = \"x\" } <Label /> }\nlet reset() = <Counter.State.Update count=1 />",
    );
    assert_line(&text, "record Counter.State.Update update of Counter.State");
    assert_line(&text, "  <Counter.State.Update count=1 />");
    // A referenced state update brings its state record, and the component names it.
    assert_line(&text, "record Counter.State");
    assert_line(&text, "component Counter state Counter.State");
}

/// A component whose state nothing patches or names emits no state record and names none.
#[test]
fn a_component_without_a_referenced_state_record_names_none() {
    let text = explain_source(
        "component <Counter /> = { state { count:int = 0 } <Label /> }\nlet root() = { <Counter /> }",
    );
    assert_line(&text, "component Counter");
    assert!(!text.contains("Counter.State"), "{text}");
}

#[test]
fn a_referenced_property_union_is_declared_with_its_target_and_cases() {
    let entry = entry_artifact(&artifact_from_source(
        "abstract type Named = { name:string }\ntype User extends Named = { email?:string }\nlet key() = {User.Property.email}",
    ));
    let text = explain(&entry);
    assert_line(&text, "union User.Property property of User");
    // Inherited fields first, in declaration order; every case is constant.
    let cases = text
        .lines()
        .skip_while(|line| *line != "union User.Property property of User")
        .skip(1)
        .take_while(|line| line.starts_with("  case"))
        .collect::<Vec<_>>();
    assert_eq!(cases, vec!["  case name constant", "  case email constant"]);
    assert_line(&text, "  User.Property.email");
    assert!(entry
        .required_features
        .contains(&NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1.to_string()));
    assert!(
        !entry
            .required_features
            .contains(&NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1.to_string()),
        "naming a field is not calling an intrinsic"
    );
}

#[test]
fn an_intrinsic_call_is_distinct_from_a_function_call() {
    let entry = entry_artifact(&artifact_from_source(
        "type User = { name:string }\nlet same(user:User) = {user}\nlet v() = {apply(<User name=\"Ada\" />, <User.Update name=\"Bo\" />)}\nlet w() = {same(<User name=\"Ada\" />)}\nlet c() = {changed(<User.Update name=\"Bo\" />)}",
    ));
    let text = explain(&entry);
    assert_line(
        &text,
        "  apply(<User name=\"Ada\" />, <User.Update name=\"Bo\" />)",
    );
    assert_line(&text, "  same(<User name=\"Ada\" />)");
    // `changed` carries the target's declared field order with it.
    assert_line(
        &text,
        "  changed(<User.Update name=\"Bo\" />) ordering name",
    );
    assert!(entry
        .required_features
        .contains(&NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1.to_string()));
    assert!(entry
        .required_features
        .contains(&NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1.to_string()));
}

// ------------------------------------------------------------------------------------------------
// Component type parameters
// ------------------------------------------------------------------------------------------------

/// NX IR carries no component type parameters: the prop schema is erased to the top type, and
/// the descriptor carries no property for the argument the source bound.
#[test]
fn a_component_type_parameter_is_erased() {
    let text = explain_source(
        "type Contact = { name:string }\nexternal component <SkiaLayout TItem:type itemsSource?:TItem+ />\nlet v = <SkiaLayout TItem=Contact itemsSource={} />\nlet root() = { v }",
    );
    // The prop is typed by its read type: `?:TItem+` reads as `TItem*`, erased to `object*`.
    assert_line(&text, "    itemsSource: object*");
    assert_line(&text, "  <SkiaLayout itemsSource={} />");
    assert!(!text.contains("TItem"), "{text}");
}

#[test]
fn a_state_update_record_of_a_generic_component_erases_the_parameter() {
    let text = explain_source(
        "external component <Label text?:string />\ncomponent <List TItem:type items?:TItem+ /> = { state { sel?:TItem } <Label /> }\nlet u = <List.State.Update sel={} />\nlet root() = { u }",
    );
    assert_line(&text, "record List.State.Update update of List.State");
    assert_line(&text, "  sel: object?");
    assert!(!text.contains("TItem"), "{text}");
}

// ------------------------------------------------------------------------------------------------
// Record type parameters
// ------------------------------------------------------------------------------------------------

/// NX IR carries no record type parameters: a parameter-typed field is the top type, and the
/// declaration has no entry for the parameter itself.
#[test]
fn a_record_type_parameter_is_erased_from_the_field_schema() {
    let text = explain_source(
        "type Range = { T:type start:T end:T endInclusive:boolean }\n\
         let r = <Range T=int start={1} end={5} endInclusive={false} />\n\
         let root() = { r }",
    );
    assert_line(&text, "  start: object required");
    assert_line(&text, "  end: object required");
    assert_line(&text, "  endInclusive: boolean required");
    assert!(!text.contains("T:"), "{text}");
}

/// An applied type is the nominal reference to its record, under every wrapper.
#[test]
fn an_applied_type_is_a_nominal_reference() {
    let text = explain_source(
        "type Range = { T:type start:T end:T }\n\
         type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }\n\
         let s = <Slider range={<Range T=float64 start={0} end={1} />} />\n\
         let root() = { s }",
    );
    assert_line(&text, "  range: Range required");
    assert_line(&text, "  marks: Range*");
}

/// A construction carries its fields and nothing for the type argument the source bound.
#[test]
fn a_generic_record_construction_omits_the_type_argument() {
    let text = explain_source(
        "type Range = { T:type start:T end:T }\n\
         let r = <Range T=int start={1} end={5} />\n\
         let root() = { r }",
    );
    assert_contains(&text, "start=");
    assert_contains(&text, "end=");
    assert!(!text.contains("T="), "{text}");
}

/// The update companion of a generic record erases the parameter the same way its record does.
#[test]
fn the_update_companion_of_a_generic_record_erases_the_parameter() {
    let text = explain_source(
        "type Range = { T:type start:T end:T }\n\
         let u = <Range.Update T=int end={9} />\n\
         let root() = { u }",
    );
    assert_line(&text, "record Range.Update update of Range");
    assert_line(&text, "  end: object");
    assert!(!text.contains("T="), "{text}");
}

/// Adding generic records does not change the schema version, and an image for a program with one
/// is as deterministic as any other.
#[test]
fn a_program_with_generic_records_keeps_the_schema_version() {
    let source = "type Range = { T:type start:T end:T }\n\
         let r = <Range T=int start={1} end={5} />\n\
         let root() = { r }";
    let artifact = artifact_from_source(source);
    let generated = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only()).expect("nx ir");
    let image = NxIrImage::open(&generated[0].bytes).expect("a valid image");
    assert_eq!(image.schema_version(), NX_IR_SCHEMA_VERSION);
    assert_eq!(image.runtime_abi(), NX_IR_RUNTIME_ABI);
    assert_eq!(
        image.required_features().collect::<Vec<_>>(),
        Vec::<&str>::new(),
        "a generic record needs no feature an older consumer would not know"
    );
    assert_eq!(
        image_bytes(&artifact_from_source(source)),
        image_bytes(&artifact_from_source(source))
    );
}

// ------------------------------------------------------------------------------------------------
// Action handlers and component emits
// ------------------------------------------------------------------------------------------------

const COUNTER_SOURCE: &str = r#"
action Reset = { }
external component <Button label:string emits { Tapped { } } />
component <Counter emits { Reset ValueChanged { value:int } } /> = {
  state { count:int = 0 }
  <Button label="Add" onTapped=<State.Update count={count + 1} /> />
}
component <Plain /> = { <Button label="x" /> }
"#;

const SEARCH_SOURCE: &str = r#"
external component <TextInput />
component <SearchBox emits { SearchSubmitted { searchString:string } } /> = { <TextInput /> }
action DoSearch = { search:string }
let root() = { <SearchBox onSearchSubmitted=<DoSearch search={action.searchString} /> /> }
"#;

/// The node with `kind`, and its entry, from an artifact's node table.
fn node_of_kind(artifact: &NxIrArtifact, kind: i64) -> &[nx_ir::IrItem] {
    artifact
        .nodes
        .iter()
        .filter_map(|node| node.as_list())
        .find(|node| node[0].as_int() == Some(kind))
        .unwrap_or_else(|| panic!("no node of kind {kind}"))
}

#[test]
fn component_declarations_carry_their_emits_in_declaration_order() {
    let text = explain_source(COUNTER_SOURCE);
    let counter = text
        .split("\ncomponent Counter state Counter.State\n")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .expect("the Counter declaration");
    assert_contains(
        counter,
        "  emits\n    Reset = Reset\n    ValueChanged = Counter.ValueChanged\n  body =",
    );
    // An inline emit's record is an ordinary record of the module.
    assert_line(&text, "record Counter.ValueChanged");
    let plain = text
        .split("\ncomponent Plain\n")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .expect("the Plain declaration");
    assert!(!plain.contains("emits"), "{plain}");
}

#[test]
fn an_inherited_emit_references_its_declaring_module() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { Base } from \"../ui/base.nx\"\nexternal component <Button extends Base />\nlet root() = { <Button /> }",
            ),
            (
                "ui/base.nx",
                "export abstract external component <Base emits { Tapped { } } />",
            ),
        ],
        "app/main.nx",
    );
    let text = explain(&entry_artifact(&artifact));
    assert_line(&text, "    Tapped = ui/base.nx:Base.Tapped");
}

#[test]
fn a_handler_bound_to_an_inherited_emit_references_the_emit_module_action() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { Base } from \"../ui/base.nx\"\naction Log = { }\nexternal component <Button extends Base />\nlet root() = { <Button onTapped=<Log /> /> }",
            ),
            (
                "ui/base.nx",
                "export abstract external component <Base emits { Tapped { } } />",
            ),
        ],
        "app/main.nx",
    );
    let text = explain(&entry_artifact(&artifact));
    assert_line(
        &text,
        "    onTapped=handler Button.Tapped action@0:ui/base.nx:Base.Tapped =>",
    );
}

#[test]
fn a_handler_names_the_component_its_descriptor_names() {
    // An aliased import beside a local component of the same name: the handler on `ui.Button`
    // answers the imported component, as the descriptor does, not the local one.
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { Button as ui.Button } from \"../ui/button.nx\"\naction Log = { }\nexternal component <Button emits { Tapped { } } />\nlet root() = { <ui.Button onTapped=<Log /> /> }",
            ),
            (
                "ui/button.nx",
                "export external component <Button emits { Tapped { } } />",
            ),
        ],
        "app/main.nx",
    );
    let text = explain(&entry_artifact(&artifact));
    assert_line(&text, "  <ui/button.nx:Button");
    assert_line(
        &text,
        "    onTapped=handler ui/button.nx:Button.Tapped action@0:ui/button.nx:Button.Tapped =>",
    );
}

#[test]
fn an_intrinsic_call_inside_a_handler_lists_the_intrinsic_feature() {
    let artifact = entry_artifact(&artifact_from_source(
        r#"
type User = { name:string }
external component <Button emits { Tapped { } } />
component <Editor /> = {
  state { user:User = <User name="a" /> }
  <Button onTapped=<State.Update user={apply(user, <User.Update name="b" />)} /> />
}
"#,
    ));
    assert!(
        artifact
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1),
        "{:?}",
        artifact.required_features
    );
}

#[test]
fn a_handler_bound_inside_a_component_body_is_encoded_with_its_owner() {
    let artifact = entry_artifact(&artifact_from_source(COUNTER_SOURCE));
    assert_eq!(
        artifact.required_features,
        [
            NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
            NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1
        ]
    );
    let text = explain(&artifact);
    assert_line(
        &text,
        "      onTapped=handler Button.Tapped action@1:Button.Tapped owner Counter =>",
    );
    assert_line(
        &text,
        "        <Counter.State.Update count=(count add 1) />",
    );

    // `[19, ref, str, ref, slot, ref?, node]`: `Counter`'s frame is its one state field at slot
    // 0, so `action` takes slot 1 and the body reads `count` through slot 0.
    let handler = node_of_kind(&artifact, kinds::node::ACTION_HANDLER);
    assert_eq!(handler.len(), 9);
    assert_eq!(
        artifact.strings[handler[2].as_int().unwrap() as usize],
        "Button"
    );
    assert_eq!(
        artifact.strings[handler[3].as_int().unwrap() as usize],
        "Tapped"
    );
    assert_eq!(
        artifact.strings[handler[5].as_int().unwrap() as usize],
        "Button.Tapped"
    );
    assert_eq!(handler[6].as_int(), Some(1), "the action slot");
    let owner = handler[7].as_list().expect("owner reference");
    assert_eq!(
        artifact.strings[owner[1].as_int().unwrap() as usize],
        "Counter"
    );
    let count = node_of_kind(&artifact, kinds::node::SLOT);
    assert_eq!(count[1].as_int(), Some(0));
    assert_eq!(
        artifact.strings[count[2].as_int().unwrap() as usize],
        "count"
    );
}

#[test]
fn a_handler_bound_outside_a_component_body_has_no_owner() {
    let artifact = entry_artifact(&artifact_from_source(SEARCH_SOURCE));
    let text = explain(&artifact);
    assert_line(
        &text,
        "    onSearchSubmitted=handler SearchBox.SearchSubmitted action@0:SearchBox.SearchSubmitted =>",
    );
    assert_line(&text, "      <DoSearch search=action.searchString />");
    let handler = node_of_kind(&artifact, kinds::node::ACTION_HANDLER);
    // `root` has no parameters, so `action` is the frame's first slot.
    assert_eq!(handler[6].as_int(), Some(0));
    assert_eq!(handler[7].as_list(), Some(&[][..]), "no owner");
    let action = node_of_kind(&artifact, kinds::node::SLOT);
    assert_eq!(action[1].as_int(), Some(0));
    assert_eq!(
        artifact.strings[action[2].as_int().unwrap() as usize],
        "action"
    );
}

#[test]
fn a_program_without_handlers_lists_no_handler_feature() {
    let artifact = entry_artifact(&artifact_from_source(
        "external component <Button label:string emits { Tapped { } } />\nlet root() = { <Button label=\"x\" /> }",
    ));
    assert!(
        artifact.required_features.is_empty(),
        "{:?}",
        artifact.required_features
    );
}

/// A handler of the shape `component_action_handler_bindings_fail_before_emission` in `tests.rs`
/// refuses for the JavaScript target emits an image here.
#[test]
fn a_handler_emits_an_image_that_reads_back() {
    let artifact = artifact_from_source(SEARCH_SOURCE);
    let bytes = image_bytes(&artifact);
    let image = NxIrImage::open(&bytes).expect("a valid image");
    assert_eq!(
        image.required_features().collect::<Vec<_>>(),
        [NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1]
    );
    assert_eq!(read_back(&bytes), entry_artifact(&artifact));
    assert_eq!(
        explain_nx_ir_image(&bytes).expect("explain"),
        explain(&entry_artifact(&artifact))
    );
}

// ------------------------------------------------------------------------------------------------
// Function types and function values
// ------------------------------------------------------------------------------------------------

const TEMPLATE_LIST: &str =
    "external component <List ItemTemplate?:<function Item:object Index:int />: string />\n";

#[test]
fn a_function_typed_prop_is_a_function_type_in_nx_spelling() {
    assert_eq!(kinds::ty::FUNCTION, 4);
    assert_eq!(
        kinds::name(kinds::ty::NAMES, kinds::ty::FUNCTION),
        Some("function")
    );
    let text = explain_source(&format!("{TEMPLATE_LIST}let root() = {{ 1 }}"));
    // An optional prop is typed by its read type, so the function type sits under `?`,
    // parenthesized.
    assert_contains(
        &text,
        "ItemTemplate: (<function Item:object Index:int />: string)?",
    );
    assert!(!text.contains("=>"), "{text}");

    // One function type, one spelling: the explained artifact reads a type table and the checker
    // reads a `Type`, and both assemble the text through `nx_hir::ast::spell_function_type`.
    let checked = nx_types::Type::optional(nx_types::Type::function(
        vec![
            nx_types::FunctionParam::new("Item", nx_types::Type::named("object")),
            nx_types::FunctionParam::new("Index", nx_types::Type::int()),
        ],
        nx_types::Type::string(),
    ));
    assert_contains(&text, &format!("ItemTemplate: {checked}"));
}

// ------------------------------------------------------------------------------------------------
// The function reference type
// ------------------------------------------------------------------------------------------------

fn type_entries_of_kind(model: &NxIrArtifact, kind: i64) -> Vec<Vec<i64>> {
    model
        .types
        .iter()
        .filter_map(|entry| entry.as_list())
        .filter(|entry| entry.first().and_then(|k| k.as_int()) == Some(kind))
        .map(|entry| entry.iter().filter_map(|cell| cell.as_int()).collect())
        .collect()
}

#[test]
fn a_function_reference_field_is_typed_by_the_function_reference_kind() {
    assert_eq!(kinds::ty::ANY_FUNCTION, 6);
    assert_eq!(
        kinds::name(kinds::ty::NAMES, kinds::ty::ANY_FUNCTION),
        Some("anyFunction")
    );
    let artifact = artifact_from_source(
        "type AnyFn = <function ... />: object*\ntype Tool = { fn:AnyFn extra?:AnyFn+ }\n\
         let root() = { 1 }",
    );
    let model = entry_artifact(&artifact);
    let text = explain(&model);
    assert_contains(&text, "fn: <function ... />: object*");
    assert_contains(&text, "extra: (<function ... />: object*)*");

    // One entry, whose operand is `object*`, and no function type with no parameters.
    let entries = type_entries_of_kind(&model, kinds::ty::ANY_FUNCTION);
    assert_eq!(entries.len(), 1, "{:?}", model.types);
    let result = model.types[entries[0][1] as usize]
        .as_list()
        .expect("result type entry");
    assert_eq!(result[0].as_int(), Some(kinds::ty::SEQ));
    assert_eq!(
        result[2].as_int(),
        Some(kinds::ty::OCCURRENCE_EMPTY | kinds::ty::OCCURRENCE_MANY)
    );
    assert!(type_entries_of_kind(&model, kinds::ty::FUNCTION).is_empty());
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

#[test]
fn a_stated_result_is_the_function_reference_entrys_operand() {
    let model = entry_artifact(&artifact_from_source(
        "type Args = { q:string }\n\
         type Tool = { build: <function ... />: Args any: <function ... />: object* }\n\
         let root() = { 1 }",
    ));
    let text = explain(&model);
    assert_contains(&text, "build: <function ... />: Args");
    assert_contains(&text, "any: <function ... />: object*");
    let entries = type_entries_of_kind(&model, kinds::ty::ANY_FUNCTION);
    assert_eq!(entries.len(), 2, "{:?}", model.types);
    let result_kinds: Vec<_> = entries
        .iter()
        .map(|entry| {
            model.types[entry[1] as usize].as_list().expect("entry")[0]
                .as_int()
                .expect("kind")
        })
        .collect();
    assert!(
        result_kinds.contains(&kinds::ty::NOMINAL),
        "{result_kinds:?}"
    );
    assert!(result_kinds.contains(&kinds::ty::SEQ), "{result_kinds:?}");
}

#[test]
fn a_module_that_uses_the_function_reference_type_lists_its_feature() {
    let model = entry_artifact(&artifact_from_source(
        "type Tool = { fn: <function ... />: object* }\nlet double(n:int): int = {n * 2}\n\
         let root() = <Tool fn={double} />",
    ));
    let text = explain(&model);
    assert_contains(&text, "<Tool fn=double />");
    for feature in [
        NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
        NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
    ] {
        assert!(
            model.required_features.contains(&feature.to_string()),
            "{:?}",
            model.required_features
        );
    }

    // A module that only declares a field of the type binds no function value.
    let declared = entry_artifact(&artifact_from_source(
        "type Tool = { fn: <function ... />: object* }\nlet root() = { 1 }",
    ));
    assert_eq!(
        declared.required_features,
        vec![NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1.to_string()]
    );
}

#[test]
fn a_module_without_the_function_reference_type_does_not_list_its_feature() {
    let model = entry_artifact(&artifact_from_source(&format!(
        "{TEMPLATE_LIST}let <Row Item:object Index:int />: string = \"r\"\n\
         let root() = <List ItemTemplate={{Row}} />"
    )));
    assert!(
        !model
            .required_features
            .contains(&NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1.to_string()),
        "{:?}",
        model.required_features
    );
    assert!(type_entries_of_kind(&model, kinds::ty::ANY_FUNCTION).is_empty());
}

#[test]
fn two_identical_function_types_share_one_table_entry() {
    let artifact = artifact_from_source(
        "external component <List RowTemplate:<function Item:object />: string HeaderTemplate:<function Item:object />: string />\n\
         let root() = { 1 }",
    );
    let model = entry_artifact(&artifact);
    let function_types = model
        .types
        .iter()
        .filter(|entry| {
            entry
                .as_list()
                .and_then(|entry| entry.first())
                .and_then(|k| k.as_int())
                == Some(kinds::ty::FUNCTION)
        })
        .count();
    assert_eq!(function_types, 1, "{:?}", model.types);
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

#[test]
fn a_type_parameter_inside_a_function_type_is_erased() {
    let text = explain_source(
        "external component <SkiaLayout TItem:type ItemTemplate?:<function Item:TItem Index:int />: object />\n\
         let root() = { 1 }",
    );
    assert_contains(
        &text,
        "ItemTemplate: (<function Item:object Index:int />: object)?",
    );
    assert!(!text.contains("TItem"), "{text}");
}

#[test]
fn a_function_bound_to_a_prop_is_a_reference_and_needs_the_feature() {
    let source = "let <Row Item:object />: string = \"r\"\n\
         external component <List ItemTemplate?:<function Item:object />: string />\n\
         let root() = <List ItemTemplate={Row} />"
        .to_string();
    let model = entry_artifact(&artifact_from_source(&source));
    let text = explain(&model);
    // A same-module reference renders unqualified, as every reference does.
    assert_contains(&text, "<List ItemTemplate=Row />");
    assert!(
        model
            .required_features
            .contains(&NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1.to_string()),
        "{:?}",
        model.required_features
    );
}

#[test]
fn a_call_of_a_function_typed_binding_is_a_named_call() {
    assert_eq!(kinds::node::NAMED_CALL, 21);
    assert_eq!(
        kinds::name(kinds::node::NAMES, kinds::node::NAMED_CALL),
        Some("namedCall")
    );
    let artifact = artifact_from_source(
        "component <Section Row:<function Item:object Index:int />: string /> = { <Row Item=\"a\" Index=1 /> }\n\
         let root() = { 1 }",
    );
    let model = entry_artifact(&artifact);
    let text = explain(&model);
    assert_contains(&text, "<Row Item=\"a\" Index=1 />");
    let named_calls = model
        .nodes
        .iter()
        .filter(|entry| {
            entry
                .as_list()
                .and_then(|entry| entry.first())
                .and_then(|k| k.as_int())
                == Some(kinds::node::NAMED_CALL)
        })
        .count();
    assert_eq!(named_calls, 1, "{text}");
    assert!(model
        .required_features
        .contains(&NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1.to_string()));
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

#[test]
fn a_call_of_a_top_level_let_of_function_type_is_a_named_call_on_a_reference() {
    // The callee is a declaration, not a lexical binding, so it emits the same reference node a
    // bare identifier would.
    let artifact = artifact_from_source(
        "external component <Box Label?:string />\n\
         let <Wrap Item:object />: string = \"w\"\n\
         let F: <function Item:object />: string = {Wrap}\n\
         let root() = <Box Label=<F Item=\"x\" /> />",
    );
    let model = entry_artifact(&artifact);
    let text = explain(&model);
    assert_contains(&text, "<F Item=\"x\" />");
    let named_calls = model
        .nodes
        .iter()
        .filter(|entry| {
            entry
                .as_list()
                .and_then(|entry| entry.first())
                .and_then(|k| k.as_int())
                == Some(kinds::node::NAMED_CALL)
        })
        .count();
    assert_eq!(named_calls, 1, "{text}");
    assert_eq!(read_back(&image_bytes(&artifact)), model);
}

#[test]
fn a_program_without_function_values_lists_no_new_feature() {
    // Functions declared and called, one of them by element, but never named as a value.
    let model = entry_artifact(&artifact_from_source(
        "let <Row Item:object />: string = \"r\"\nlet double(n:int): int = {n * 2}\n\
         let root() = { <Row Item=1 /> double(2) }",
    ));
    assert!(
        !model
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1),
        "{:?}",
        model.required_features
    );
    assert!(
        model.required_features.is_empty(),
        "{:?}",
        model.required_features
    );
}

// ------------------------------------------------------------------------------------------------
// The prelude as a linked module
// ------------------------------------------------------------------------------------------------

#[test]
fn a_range_expression_links_against_the_prelude() {
    let artifact = artifact_from_source("let r() = { 1..5 }\nlet root() = { r() }");
    let entry = entry_artifact(&artifact);

    assert_eq!(entry.modules[0].identity, "main.nx");
    let prelude = entry
        .modules
        .iter()
        .skip(1)
        .find(|entry| entry.identity == nx_hir::PRELUDE_MODULE_IDENTITY)
        .expect("the module table lists the prelude");
    assert_eq!(
        prelude.version,
        nx_hir::PRELUDE_VERSION,
        "the image records the prelude's contract version, so a runtime whose built-in prelude is \
         another contract is rejected by the ordinary version check"
    );

    let text = explain_nx_ir(&entry).expect("explain");
    assert_contains(
        &text,
        "<@nx/prelude.nx:Range start=1 end=5 endInclusive=false />",
    );
    assert!(
        !text.contains("record Range"),
        "the module's own declaration list does not include Range:\n{text}"
    );
}

#[test]
fn the_prelude_image_holds_the_declaration_once() {
    let artifact = artifact_from_source("let r() = { 1..5 }\nlet root() = { r() }");
    let program = crate::build_codegen_program(&artifact).expect("codegen program");
    let mut images = build_nx_ir_artifacts(
        &program,
        &NxIrEmitOptions {
            modules: Some(vec![nx_hir::PRELUDE_MODULE_IDENTITY.to_string()]),
            ..NxIrEmitOptions::default()
        },
    )
    .expect("nx ir");
    assert_eq!(images.len(), 1);
    let image = images.remove(0);
    assert_eq!(image.modules[0].identity, nx_hir::PRELUDE_MODULE_IDENTITY);

    let text = explain_nx_ir(&image).expect("explain");
    assert_line(&text, "record Range");
    assert_line(&text, "  start: object required");
    assert_line(&text, "  end: object required");
    assert_line(&text, "  endInclusive: boolean required");
    assert_contains(&text, "record Range.Update update of Range");
    assert_contains(&text, "union Range.Property property of Range");
}

#[test]
fn every_module_emission_includes_the_prelude_only_when_used() {
    let using = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { span } from \"../shared/value.nx\"\nlet root() = { span() }",
            ),
            ("shared/value.nx", "export let span() = { 1..5 }"),
        ],
        "app/main.nx",
    );
    assert!(
        all_artifacts(&using).contains_key(nx_hir::PRELUDE_MODULE_IDENTITY),
        "a program that reaches a prelude declaration emits the prelude"
    );

    let unused = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import { answer } from \"../shared/value.nx\"\nlet root() = { answer() }",
            ),
            ("shared/value.nx", "export let answer() = { 42 }"),
        ],
        "app/main.nx",
    );
    let identities = all_artifacts(&unused).keys().cloned().collect::<Vec<_>>();
    assert_eq!(
        identities,
        ["app/main.nx".to_string(), "shared/value.nx".to_string()],
        "a program that reaches none leaves the prelude out"
    );
}

/// An alias is written as the type it stands for, so a runtime whose prelude has no `Percentage`
/// still links the image.
#[test]
fn a_field_typed_by_the_prelude_s_percentage_is_a_number() {
    let text =
        explain_source("type Bill = { tax:Percentage }\nlet b(): Bill = { <Bill tax=8% /> }");
    assert!(text.contains("  tax: float64 required"), "{text}");
    assert!(text.contains("<Bill tax=0.08 />"), "{text}");
    assert!(!text.contains(nx_hir::PRELUDE_MODULE_IDENTITY), "{text}");
}

/// An image that references no prelude declaration is what it was before the prelude existed, which
/// is what the conformance corpus asserts byte for byte; here the check is that its module table
/// names only the modules it links.
#[test]
fn an_unused_prelude_leaves_no_trace() {
    let entry = entry_artifact(&artifact_from_source("let root() = { 42 }"));
    let identities = entry
        .modules
        .iter()
        .map(|entry| entry.identity.as_str())
        .collect::<Vec<_>>();
    assert_eq!(identities, ["main.nx"]);
}

/// The prelude's image is written under a name derived from its identity, and that name is legal on
/// every platform NX supports.
#[test]
fn the_prelude_identity_is_a_valid_file_name_everywhere() {
    for component in nx_hir::PRELUDE_MODULE_IDENTITY.split('/') {
        assert!(!component.is_empty());
        assert!(
            !component.contains(['<', '>', ':', '"', '|', '?', '*', '\\']),
            "'{component}' would not be a legal file name on Windows"
        );
        assert!(
            !component.chars().any(|character| character.is_control()),
            "'{component}' holds a control character"
        );
        assert!(
            !component.ends_with('.') && !component.ends_with(' '),
            "'{component}' would be rewritten by Windows"
        );
    }
}

// ------------------------------------------------------------------------------------------------
// A standard library as a linked module
// ------------------------------------------------------------------------------------------------

const AGENT_MODULE: &str = "@nx/agent/agent.nx";

const AGENT_PROGRAM: &str =
    "import \"@nx/agent\"\nlet root() = { <Agent name=\"support\">Be brief.</Agent> }";

fn agent_library_image(artifact: &ProgramArtifact) -> Vec<u8> {
    let mut images = emit_nx_ir(
        artifact,
        &NxIrEmitOptions {
            modules: Some(vec![AGENT_MODULE.to_string()]),
            debug: true,
        },
    )
    .expect("nx ir");
    assert_eq!(images.len(), 1);
    let image = images.remove(0);
    assert_eq!(image.identity, AGENT_MODULE);
    assert_eq!(image.metadata.identity, AGENT_MODULE);
    image.bytes
}

#[test]
fn a_program_that_uses_the_agent_library_links_it_and_copies_nothing() {
    let entry = entry_artifact(&artifact_from_source(AGENT_PROGRAM));
    let library = entry
        .modules
        .iter()
        .skip(1)
        .find(|entry| entry.identity == AGENT_MODULE)
        .expect("the module table lists the agent library");
    let version = nx_program::standard_library_entry("@nx/agent")
        .expect("the agent library")
        .version();
    assert_eq!(library.version, version);
    assert_eq!(version.len(), 16);
    assert!(version
        .chars()
        .all(|digit| digit.is_ascii_digit() || ('a'..='f').contains(&digit)));

    let text = explain(&entry);
    assert_contains(&text, "@nx/agent/agent.nx:Agent");
    assert!(
        !text.contains("record Agent"),
        "the entry holds none of the library's declarations:\n{text}"
    );
}

#[test]
fn the_library_image_is_emitted_when_named_and_with_every_module() {
    let artifact = artifact_from_source(AGENT_PROGRAM);
    let every = all_artifacts(&artifact);
    assert_eq!(
        every.keys().map(String::as_str).collect::<Vec<_>>(),
        [AGENT_MODULE, "main.nx"]
    );
    let library = &every[AGENT_MODULE];
    assert_eq!(
        library.modules[0].version,
        nx_program::standard_library_entry("@nx/agent")
            .expect("the agent library")
            .version(),
        "the library image records its own version"
    );
    let text = explain(library);
    assert_line(&text, "record Agent");
    assert_line(&text, "record Tool abstract");

    // The image does not depend on the program it was emitted from.
    let other = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                "import \"@nx/agent\"\nimport \"./tools.nx\"\nlet root(): Tool+ = { tools() }",
            ),
            (
                "app/tools.nx",
                "import { Tool, WebSearchTool } from \"@nx/agent\"\nexport let tools(): Tool+ = { <WebSearchTool /> }",
            ),
        ],
        "app/main.nx",
    );
    assert_eq!(agent_library_image(&artifact), agent_library_image(&other));
}

#[test]
fn the_library_image_requires_the_function_reference_type_and_an_entry_does_not() {
    let artifact = artifact_from_source(AGENT_PROGRAM);
    let every = all_artifacts(&artifact);
    let requires = |identity: &str| {
        every[identity]
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1)
    };
    assert!(requires(AGENT_MODULE));
    assert!(
        !requires("main.nx"),
        "an entry whose own type table holds no function reference type does not list the feature"
    );
    assert_contains(
        &explain(&every[AGENT_MODULE]),
        NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
    );
}

/// A program that imports no standard library emits what it emitted before they existed. The
/// conformance corpus holds that byte for byte; here the check is that no library module is linked
/// or emitted, even for a module that declares one of the library's names itself.
#[test]
fn a_program_that_imports_no_standard_library_emits_none() {
    let artifact =
        artifact_from_source("type Tool = { label:string }\nlet root() = { <Tool label=\"x\" /> }");
    let every = all_artifacts(&artifact);
    assert_eq!(
        every.keys().map(String::as_str).collect::<Vec<_>>(),
        ["main.nx"]
    );
    assert_eq!(
        every["main.nx"]
            .modules
            .iter()
            .map(|entry| entry.identity.as_str())
            .collect::<Vec<_>>(),
        ["main.nx"]
    );
}

// ------------------------------------------------------------------------------------------------
// Iterating a range
// ------------------------------------------------------------------------------------------------

#[test]
fn a_range_loop_is_a_for_range_node() {
    let entry = entry_artifact(&artifact_from_source(
        "let squares() = { for i, n in 0..4 { i * i + n } }\nlet root() = { squares() }",
    ));

    let text = explain_nx_ir(&entry).expect("explain");
    assert_contains(
        &text,
        "for i, n in <@nx/prelude.nx:Range start=0 end=4 endInclusive=false /> yield",
    );
    assert!(
        entry.nodes.iter().any(|node| {
            node.as_list()
                .and_then(|entry| entry.first())
                .and_then(nx_ir::IrItem::as_int)
                == Some(kinds::node::FOR_RANGE)
        }),
        "the body is a forRange node"
    );
    assert!(
        entry
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_RANGES_V1),
        "{:?}",
        entry.required_features
    );
}

#[test]
fn building_a_range_without_iterating_needs_no_feature() {
    let entry = entry_artifact(&artifact_from_source(
        "let r() = { 1..=5 }\nlet root() = { r() }",
    ));
    assert!(
        !entry
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_RANGES_V1),
        "{:?}",
        entry.required_features
    );
}

#[test]
fn a_list_loop_is_unchanged_by_ranges() {
    let entry = entry_artifact(&artifact_from_source(
        "let doubled(items:int+) = { for item in items { item * 2 } }\n\
         let root() = { doubled({ 1 2 }) }",
    ));
    assert!(
        entry.nodes.iter().any(|node| {
            node.as_list()
                .and_then(|entry| entry.first())
                .and_then(nx_ir::IrItem::as_int)
                == Some(kinds::node::FOR)
        }),
        "a list loop stays a for node"
    );
    assert!(
        !entry
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_RANGES_V1),
        "{:?}",
        entry.required_features
    );
}

#[test]
fn iterating_a_range_does_not_change_the_schema_version() {
    let with_range = entry_artifact(&artifact_from_source(
        "let root() = { for i in 0..4 { i } }",
    ));
    let without = entry_artifact(&artifact_from_source("let root() = { 42 }"));

    assert_eq!(with_range.schema_version, NX_IR_SCHEMA_VERSION);
    assert_eq!(with_range.schema_version, without.schema_version);
    assert_eq!(NX_IR_SCHEMA_VERSION, 6);
}

// ------------------------------------------------------------------------------------------------
// Libraries loaded from memory
// ------------------------------------------------------------------------------------------------

const QUESTION_FLOW_ROOT: &str = "libraries/question-flow";
const CHAT_LINK_ROOT: &str = "libraries/chat-link";
const STEP_SOURCE: &str = "export type Step = { id:string }";
const QUESTION_FLOW_SOURCE: &str = "export type QuestionFlow = { firstStep:Step }";
const CHAT_LINK_SOURCE: &str =
    "import \"../question-flow\"\nexport type ChatLinkConfig = { title:string questionFlow:QuestionFlow }";
const TENANT_SOURCE: &str = "let root() = <ChatLinkConfig title=\"Hi\" questionFlow={<QuestionFlow firstStep={<Step id=\"a\" />} />} />";

fn in_memory_libraries(question_flow_version: Option<&str>) -> Vec<NxLibrarySource> {
    let mut question_flow = NxLibrarySource::new(
        QUESTION_FLOW_ROOT,
        vec![
            NxLibraryModule::new("Step.nx", STEP_SOURCE),
            NxLibraryModule::new("QuestionFlow.nx", QUESTION_FLOW_SOURCE),
        ],
    );
    if let Some(version) = question_flow_version {
        question_flow = question_flow.with_version(version);
    }
    vec![
        question_flow,
        NxLibrarySource::new(
            CHAT_LINK_ROOT,
            vec![NxLibraryModule::new("ChatLinkConfig.nx", CHAT_LINK_SOURCE)],
        ),
    ]
}

fn in_memory_registry(question_flow_version: Option<&str>) -> LibraryRegistry {
    let registry = LibraryRegistry::new();
    registry
        .load_libraries_from_sources(&in_memory_libraries(question_flow_version))
        .unwrap_or_else(|diagnostics| panic!("libraries: {diagnostics:?}"));
    registry
}

fn implicitly_importing(registry: &LibraryRegistry) -> ProgramBuildContext {
    registry
        .build_context()
        .with_implicit_imports([CHAT_LINK_ROOT, QUESTION_FLOW_ROOT])
}

/// The images `emit_nx_ir` produces for every module of the program, keyed by identity.
fn all_images(artifact: &ProgramArtifact) -> BTreeMap<String, Vec<u8>> {
    emit_nx_ir(
        artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            ..NxIrEmitOptions::default()
        },
    )
    .expect("nx ir")
    .into_iter()
    .map(|generated| (generated.identity, generated.bytes))
    .collect()
}

#[test]
fn a_library_module_image_is_the_same_whichever_program_emitted_it() {
    let registry = in_memory_registry(Some("3"));
    let context = implicitly_importing(&registry);
    let plain = all_images(&artifact_from_workspace_with(
        &[("chat-link.nx", TENANT_SOURCE)],
        "chat-link.nx",
        &context,
    ));
    // This program also reaches a derived declaration of the library, which a program-wide
    // selection would add to the library's image only here.
    let reaching = all_images(&artifact_from_workspace_with(
        &[(
            "chat-link.nx",
            &format!("{TENANT_SOURCE}\nlet key() = {{Step.Property.id}}"),
        )],
        "chat-link.nx",
        &context,
    ));

    for identity in [
        "libraries/question-flow/QuestionFlow.nx",
        "libraries/question-flow/Step.nx",
        "libraries/chat-link/ChatLinkConfig.nx",
    ] {
        let lhs = plain
            .get(identity)
            .unwrap_or_else(|| panic!("{identity} in {:?}", plain.keys()));
        let rhs = reaching.get(identity).expect("the same library module");
        assert_eq!(lhs, rhs, "{identity} differs between the two programs");
    }

    let step = read_back(&plain["libraries/question-flow/Step.nx"]);
    assert_eq!(step.modules[0].identity, "libraries/question-flow/Step.nx");
    assert_eq!(step.modules[0].version, "3");
    let chat_link = read_back(&plain["libraries/chat-link/ChatLinkConfig.nx"]);
    assert_eq!(chat_link.modules[0].version, "");
    assert!(
        chat_link.modules.iter().any(|entry| entry.identity
            == "libraries/question-flow/QuestionFlow.nx"
            && entry.version == "3"),
        "{:?}",
        chat_link.modules
    );
}

#[test]
fn a_library_module_fingerprints_its_own_source() {
    let emit = |source: &str| {
        let registry = LibraryRegistry::new();
        registry
            .load_library_from_sources(&NxLibrarySource::new(
                QUESTION_FLOW_ROOT,
                vec![NxLibraryModule::new("Step.nx", source)],
            ))
            .expect("library");
        let artifact = artifact_from_workspace_with(
            &[("main.nx", "let root() = <Step id=\"a\" />")],
            "main.nx",
            &registry
                .build_context()
                .with_implicit_imports([QUESTION_FLOW_ROOT]),
        );
        read_back(&all_images(&artifact)["libraries/question-flow/Step.nx"]).modules[0].fingerprint
    };
    assert_ne!(
        emit(STEP_SOURCE),
        emit("export type Step = { id:string label?:string }")
    );
}

#[test]
fn an_implicitly_imported_library_compiles_as_its_written_wildcard_import() {
    let registry = in_memory_registry(None);
    let implicit = artifact_from_workspace_with(
        &[("chat-link.nx", TENANT_SOURCE)],
        "chat-link.nx",
        &implicitly_importing(&registry),
    );
    let written = artifact_from_workspace_with(
        &[(
            "chat-link.nx",
            &format!(
                "import \"./libraries/chat-link\"\nimport \"./libraries/question-flow\"\n{TENANT_SOURCE}"
            ),
        )],
        "chat-link.nx",
        &registry.build_context(),
    );

    // The entry's own text differs by the import lines, so its fingerprint does; everything it
    // compiles to does not.
    let without_fingerprint = |mut artifact: NxIrArtifact| {
        artifact.modules[0].fingerprint = 0;
        artifact
    };
    assert_eq!(
        without_fingerprint(entry_artifact(&implicit)),
        without_fingerprint(entry_artifact(&written))
    );
    let implicit_images = all_images(&implicit);
    let written_images = all_images(&written);
    for (identity, image) in &implicit_images {
        if identity.starts_with("libraries/") {
            assert_eq!(Some(image), written_images.get(identity), "{identity}");
        }
    }
}

#[test]
fn in_memory_and_directory_loads_of_the_same_sources_emit_the_same_ir() {
    let temp = TempDir::new().expect("temp dir");
    let question_flow_dir = temp.path().join(QUESTION_FLOW_ROOT);
    let chat_link_dir = temp.path().join(CHAT_LINK_ROOT);
    fs::create_dir_all(&question_flow_dir).expect("dir");
    fs::create_dir_all(&chat_link_dir).expect("dir");
    fs::write(question_flow_dir.join("Step.nx"), STEP_SOURCE).expect("write");
    fs::write(
        question_flow_dir.join("QuestionFlow.nx"),
        QUESTION_FLOW_SOURCE,
    )
    .expect("write");
    fs::write(chat_link_dir.join("ChatLinkConfig.nx"), CHAT_LINK_SOURCE).expect("write");

    let directory_registry = LibraryRegistry::new();
    directory_registry
        .load_library_from_directory(&question_flow_dir)
        .expect("question-flow");
    directory_registry
        .load_library_from_directory(&chat_link_dir)
        .expect("chat-link");
    let memory_registry = in_memory_registry(None);

    let tenant = [("chat-link.nx", TENANT_SOURCE)];
    let from_directory = all_images(&artifact_from_workspace_with(
        &tenant,
        "chat-link.nx",
        &implicitly_importing(&directory_registry),
    ));
    let from_memory = all_images(&artifact_from_workspace_with(
        &tenant,
        "chat-link.nx",
        &implicitly_importing(&memory_registry),
    ));

    // A directory load names a library by its canonical path, an in-memory load by its logical
    // root. With that spelling, and the fingerprints that hash it, set aside, the images agree.
    let prefix = format!(
        "{}/",
        fs::canonicalize(temp.path()).expect("canonical").display()
    );
    let normalized = |bytes: &[u8]| {
        let mut artifact = read_back(bytes);
        for string in &mut artifact.strings {
            if let Some(rest) = string.strip_prefix(&prefix) {
                *string = rest.to_string();
            }
        }
        for entry in &mut artifact.modules {
            if let Some(rest) = entry.identity.strip_prefix(&prefix) {
                entry.identity = rest.to_string();
            }
            entry.fingerprint = 0;
        }
        artifact
    };
    let from_directory = from_directory
        .iter()
        .map(|(identity, bytes)| {
            (
                identity
                    .strip_prefix(&prefix)
                    .unwrap_or(identity)
                    .to_string(),
                normalized(bytes),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let from_memory = from_memory
        .iter()
        .map(|(identity, bytes)| (identity.clone(), normalized(bytes)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        from_directory.keys().collect::<Vec<_>>(),
        from_memory.keys().collect::<Vec<_>>()
    );
    assert_eq!(from_directory, from_memory);

    // The same broken tenant reports the same diagnostics against either.
    let broken = NxWorkspace::new(vec![NxWorkspaceModule::from_source(
        "chat-link.nx",
        "let root() = <ChatLinkConfig title={1} />",
    )
    .expect("module")])
    .expect("workspace");
    let directory_diagnostics =
        nx_program::validate_workspace(&broken, &implicitly_importing(&directory_registry));
    let memory_diagnostics =
        nx_program::validate_workspace(&broken, &implicitly_importing(&memory_registry));
    assert!(!memory_diagnostics.is_empty());
    assert_eq!(directory_diagnostics, memory_diagnostics);
}

// ---- Value constraints --------------------------------------------------------------------------

/// The cells of every constrained type entry of `artifact`, `[7, base, low, high, flags]`, with the
/// base's name and each bound as a number in place of their indexes.
fn constrained_entries(artifact: &NxIrArtifact) -> Vec<(String, Option<f64>, Option<f64>, i64)> {
    let int = |item: &nx_ir::IrItem| match item {
        nx_ir::IrItem::Int(value) => *value,
        other => panic!("not an int cell: {other:?}"),
    };
    let bound = |index: i64| -> Option<f64> {
        (index >= 0).then(|| {
            let constant = artifact.constants[index as usize]
                .as_list()
                .expect("constant");
            match (&constant[0], &constant[1]) {
                (nx_ir::IrItem::Int(0), nx_ir::IrItem::Int(value)) => *value as f64,
                (nx_ir::IrItem::Int(2), nx_ir::IrItem::Float(value)) => *value,
                other => panic!("not a numeric constant: {other:?}"),
            }
        })
    };
    artifact
        .types
        .iter()
        .filter_map(|entry| {
            let cells = entry.as_list()?;
            (int(&cells[0]) == 7).then(|| {
                let base = artifact.types[int(&cells[1]) as usize]
                    .as_list()
                    .expect("base entry");
                assert_eq!(int(&base[0]), 0, "the base is a primitive");
                let name = artifact.strings[int(&base[1]) as usize].clone();
                (
                    name,
                    bound(int(&cells[2])),
                    bound(int(&cells[3])),
                    int(&cells[4]),
                )
            })
        })
        .collect()
}

#[test]
fn a_constrained_parameter_is_a_kind_7_entry_behind_its_feature() {
    let artifact = entry_artifact(&artifact_from_source(
        "let fade(amount: float32 where in 0.0..=1.0) = { amount }",
    ));
    assert!(
        artifact
            .required_features
            .iter()
            .any(|feature| feature == "constraints-v1"),
        "{:?}",
        artifact.required_features
    );
    assert_eq!(
        constrained_entries(&artifact),
        [("float32".to_string(), Some(0.0), Some(1.0), 0)]
    );
    // A module with no constraint lists no feature for one.
    let plain = entry_artifact(&artifact_from_source(
        "let fade(amount: float32) = { amount }",
    ));
    assert!(!plain
        .required_features
        .iter()
        .any(|feature| feature == "constraints-v1"));
}

#[test]
fn an_open_end_and_an_exclusive_end() {
    let artifact = entry_artifact(&artifact_from_source(
        "type Unit = float64 where > 0.0\nlet u(x: Unit) = { x }\n\
         type Count = int where > 0 && < 10\nlet c(n: Count) = { n }\n\
         type Below = float32 where < 0.1\nlet b(x: Below) = { x }",
    ));
    let entries = constrained_entries(&artifact);
    assert!(
        entries.contains(&("float64".to_string(), Some(0.0), None, 1)),
        "{entries:?}"
    );
    // An integer's exclusive ends are written as the inclusive ends next to them.
    assert!(
        entries.contains(&("int".to_string(), Some(1.0), Some(9.0), 0)),
        "{entries:?}"
    );
    // A float32 bound is written already rounded.
    assert!(
        entries.contains(&("float32".to_string(), None, Some(0.1f32 as f64), 2)),
        "{entries:?}"
    );
}

#[test]
fn a_check_is_written_where_a_value_enters_a_constrained_site_and_only_there() {
    let text = explain_source(
        "let fade(amount: float64 where in 0.0..=1.0) = { inner(amount) }\n\
         let inner(a: float64 where in 0.0..=1.0) = { a }\n\
         let twice(x: float64) = { fade(x * 2.0) }\n\
         let safe(x: float64) = { if x is { in 0.0..=1.0 => fade(x) else => 0.0 } }",
    );
    assert_contains(
        &text,
        "fade((check amount: (x mul 2.0) as float64 where in 0.0..=1.0))",
    );
    // The body relies on its parameter, and an arm narrows its scrutinee: neither checks again.
    assert_eq!(text.matches("check ").count(), 1, "{text}");
}

#[test]
fn no_check_where_the_type_already_satisfies_the_site() {
    for source in [
        // A constrained value where its base, or a wider type, is expected.
        "type Ratio = float32 where in 0.0..=1.0\nlet wide(x: float64) = { x }\nlet f(r: Ratio) = { wide(r) }",
        // A narrower interval where a wider one is expected.
        "type Ratio = float32 where in 0.0..=1.0\nlet g(x: float64 where >= 0.0) = { x }\nlet f(r: Ratio) = { g(r) }",
        // An integer's exclusive end is the inclusive end next to it.
        "type A = int where > 0\ntype B = int where >= 1\nlet f(a: A) = { a }\nlet g(b: B) = { f(b) }",
    ] {
        let text = explain_source(source);
        assert!(!text.contains("check "), "{source}\n{text}");
    }
}

#[test]
fn a_default_that_reads_a_sibling_field_is_checked_when_its_type_does_not_prove_it() {
    let text = explain_source(
        "let abs0(x: int): int where >= 0 = { if x < 0 { 0 - x } else { x } }\n\
         type Box = { a: int where >= 0  same: int where >= 0 = {a}  less: int where >= 0 = {a - 1}  \
         viaFn: int where >= 0 = {abs0(a)} }\n\
         let main(): Box = <Box a=1 />",
    );
    assert_contains(&text, "same: int where >= 0 = a");
    assert_contains(&text, "less: int where >= 0 = (check less: (a sub 1)");
    assert_contains(&text, "viaFn: int where >= 0 = abs0(a)");
}

#[test]
fn a_default_reads_its_sibling_not_a_top_level_value_of_the_same_name() {
    // The top-level `a` would prove the default; the sibling it reads at run time does not.
    for source in [
        "let a: int where >= 0 = 5\n\
         type Box = { a: int  c: int where >= 0 = {a} }\n\
         let main(): Box = <Box a=1 />",
        "let a: int where >= 0 = 5\n\
         type Shape =\n\
         \x20 | dot { a: int  c: int where >= 0 = {a} }\n\
         let main(): Shape = <Shape.dot a=1 />",
        // A field the case inherits from the union's abstract base.
        "let a: int where >= 0 = 5\n\
         abstract type Base = { a: int }\n\
         type Shape extends Base =\n\
         \x20 | dot { r: int  c: int where >= 0 = {a} }\n\
         let main(): Shape = <Shape.dot a=1 r=2 />",
    ] {
        let text = explain_source(source);
        assert_contains(&text, "(check c: a as int where >= 0)");
    }
}

#[test]
fn a_sequence_is_checked_by_one_node_over_its_items() {
    let text = explain_source(
        "type Score = int where >= 0\nlet scores(xs: int+): Score+ = { for x in xs { x - 1 } }",
    );
    assert_contains(&text, "check result:");
    assert_contains(&text, "as int where >= 0");
    assert_eq!(text.matches("check ").count(), 1, "{text}");
}

#[test]
fn alternatives_in_one_arm_are_two_interval_patterns() {
    let text =
        explain_source("let flag(n: int) = { if n is { < 0, > 100 => \"out\" else => \"in\" } }");
    assert_contains(&text, "<= -1 | >= 101 =>");
    let artifact = entry_artifact(&artifact_from_source(
        "let flag(n: int) = { if n is { < 0, > 100 => \"out\" else => \"in\" } }",
    ));
    let entries = constrained_entries(&artifact);
    assert!(
        entries.contains(&("int".to_string(), None, Some(-1.0), 0)),
        "{entries:?}"
    );
    assert!(
        entries.contains(&("int".to_string(), Some(101.0), None, 0)),
        "{entries:?}"
    );
}

#[test]
fn a_constrained_alias_from_another_module_is_written_as_its_entry() {
    let artifact = artifact_from_workspace(
        &[
            ("lib.nx", "export type Ratio = float32 where in 0.0..=1.0\n"),
            (
                "main.nx",
                "import \"./lib.nx\"\nlet fade(amount: Ratio) = { amount }\nlet twice(x: float32) = { fade(x * 2.0) }\n",
            ),
        ],
        "main.nx",
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(
        constrained_entries(&entry),
        [("float32".to_string(), Some(0.0), Some(1.0), 0)]
    );
    assert_contains(&explain(&entry), "check amount:");
}

#[test]
fn a_constrained_alias_from_a_library_read_as_an_interface_is_written_as_its_entry() {
    let temp = TempDir::new().expect("temp dir");
    let units = temp.path().join("units");
    fs::create_dir_all(&units).expect("dir");
    fs::write(
        units.join("Ratio.nx"),
        "export type Ratio = float64 where in 0.0..=1.0",
    )
    .expect("write");
    let registry = LibraryRegistry::new();
    registry
        .load_library_from_directory(&units)
        .expect("units library");
    let artifact = artifact_from_workspace_with(
        &[(
            "app/main.nx",
            "import { Ratio } from \"../units\"\nlet fade(amount: Ratio) = { amount }\nlet twice(x: float64) = { fade(x * 2.0) }",
        )],
        "app/main.nx",
        &registry.build_context(),
    );
    let entry = entry_artifact(&artifact);
    assert_eq!(
        constrained_entries(&entry),
        [("float64".to_string(), Some(0.0), Some(1.0), 0)]
    );
    assert_contains(&explain(&entry), "check amount:");
}

// ------------------------------------------------------------------------------------------------
// Loop keys
// ------------------------------------------------------------------------------------------------

/// The `for` and `forRange` node entries of an artifact, in node order.
fn loop_nodes(artifact: &NxIrArtifact) -> Vec<Vec<i64>> {
    artifact
        .nodes
        .iter()
        .filter_map(|node| {
            let entry = node.as_list()?;
            let kind = entry.first()?.as_int()?;
            (kind == kinds::node::FOR || kind == kinds::node::FOR_RANGE)
                .then(|| entry.iter().filter_map(nx_ir::IrItem::as_int).collect())
        })
        .collect()
}

fn lists_keys(artifact: &NxIrArtifact) -> bool {
    artifact
        .required_features
        .iter()
        .any(|feature| feature == NX_IR_REQUIRED_FEATURE_KEYS_V1)
}

const KEYED_MEMBER: &str = "type Member = { key email email: string name: string }\n";

#[test]
fn a_loop_over_keyed_items_carries_the_key() {
    let entry = entry_artifact(&artifact_from_source(&format!(
        "{KEYED_MEMBER}let names(members: Member+) = {{ for m in members {{ m.name }} }}\n\
         let root() = {{ names(<Member email=\"a\" name=\"A\" />) }}"
    )));
    let text = explain(&entry);
    assert_contains(&text, "for m in members key m.email yield");
    assert!(lists_keys(&entry), "{:?}", entry.required_features);
    let loops = loop_nodes(&entry);
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].len(), 8, "{loops:?}");
    // The key follows the body in the node table, and is a member read of the item slot.
    let (body, key) = (loops[0][6], loops[0][7]);
    assert!(key > body);
    let key_node = entry.nodes[key as usize].as_list().expect("key node");
    assert_eq!(key_node[0].as_int(), Some(kinds::node::MEMBER));
    let base = entry.nodes[key_node[1].as_int().unwrap() as usize]
        .as_list()
        .expect("slot node");
    assert_eq!(base[0].as_int(), Some(kinds::node::SLOT));
    assert_eq!(base[1].as_int(), Some(loops[0][1]));
}

#[test]
fn a_composite_key_is_an_array_of_field_reads() {
    let text = explain_source(
        "type Member = { key { workspace email } email: string workspace: string }\n\
         let names(members: Member+) = { for m in members { m.email } }\n\
         let root() = { names(<Member email=\"a\" workspace=\"w\" />) }",
    );
    assert_contains(&text, "for m in members key [m.workspace, m.email] yield");
}

#[test]
fn a_written_key_on_a_range() {
    let entry = entry_artifact(&artifact_from_source(
        "let stars(count: int) = { for i in 0..count key i { i } }\nlet root() = { stars(3) }",
    ));
    let loops = loop_nodes(&entry);
    assert_eq!(loops[0][0], kinds::node::FOR_RANGE);
    let key = entry.nodes[loops[0][7] as usize].as_list().expect("key");
    assert_eq!(key[0].as_int(), Some(kinds::node::SLOT));
    assert_eq!(key[1].as_int(), Some(loops[0][1]));
    assert!(lists_keys(&entry));
    assert!(entry
        .required_features
        .iter()
        .any(|feature| feature == NX_IR_REQUIRED_FEATURE_RANGES_V1));
}

#[test]
fn a_loop_with_no_key_is_emitted_as_before() {
    let source = "let squares() = { for i in 0..4 { i * i } }\nlet root() = { squares() }";
    let entry = entry_artifact(&artifact_from_source(source));
    assert!(!lists_keys(&entry));
    assert_eq!(loop_nodes(&entry)[0].len(), 7);
    // A keyed record elsewhere in the module changes nothing for a loop over other items.
    let with_keyed_record =
        entry_artifact(&artifact_from_source(&format!("{KEYED_MEMBER}{source}")));
    assert!(!lists_keys(&with_keyed_record));
    assert_eq!(loop_nodes(&with_keyed_record)[0].len(), 7);
}

#[test]
fn a_loop_over_an_optional_keyed_item_carries_the_key() {
    let text = explain_source(&format!(
        "{KEYED_MEMBER}let name(m?: Member) = {{ for x in m {{ x.name }} }}\n\
         let root() = {{ name(<Member email=\"a\" name=\"A\" />) }}"
    ));
    assert_contains(&text, "for x in m key x.email yield");
}

#[test]
fn a_with_binding_is_never_keyed() {
    let entry = entry_artifact(&artifact_from_source(&format!(
        "{KEYED_MEMBER}let renamed(m: Member) = {{ m with {{ name=\"B\" }} }}\n\
         let root() = {{ renamed(<Member email=\"a\" name=\"A\" />) }}"
    )));
    assert!(!lists_keys(&entry), "{:?}", entry.required_features);
    assert!(loop_nodes(&entry).iter().all(|entry| entry.len() == 7));
}

#[test]
fn keyed_images_are_deterministic_and_read_back() {
    let source = format!(
        "{KEYED_MEMBER}let names(members: Member+) = {{ for m, i in members key {{ m.email i }} {{ m.name }} }}\n\
         let root() = {{ names(<Member email=\"a\" name=\"A\" />) }}"
    );
    let first = image_bytes(&artifact_from_source(&source));
    let second = image_bytes(&artifact_from_source(&source));
    assert_eq!(first, second);
    let text = explain(&read_back(&first));
    assert_contains(&text, "for m, i in members key [m.email, i] yield");
}

#[test]
fn a_key_is_a_child_for_static_analysis() {
    let files = [
        (
            "lib.nx",
            "export let slug(title: string) = { title + \"-\" }",
        ),
        (
            "main.nx",
            "import \"./lib.nx\" as lib\n\
             export environment gap: int = 0\n\
             type Post = { title?: string }\n\
             let pick(xs: int+): int = { 1 }\n\
             let slugs(posts: Post+, weight: int) = {\n\
               provide env.gap={pick(for p in posts key { lib.slug(p.title ?? \"\") weight } { env.gap })} {\n\
                 env.gap\n\
               }\n\
             }\n\
             let root() = { slugs(<Post title=\"a\" />, 2) }",
        ),
    ];
    let artifact = artifact_from_workspace(&files, "main.nx");
    let entry = entry_artifact(&artifact);
    assert!(lists_keys(&entry), "{:?}", entry.required_features);
    assert!(entry
        .required_features
        .iter()
        .any(|feature| feature == NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1));
    assert!(
        entry
            .modules
            .iter()
            .any(|module| module.identity == "lib.nx"),
        "{:?}",
        entry.modules
    );
    // The override holding the loop is a formula; its key reads `weight`, which the runtime
    // captures by walking the key as a child of the loop.
    let text = explain(&entry);
    assert_contains(&text, "provide env.gap:=pick(");
    assert_contains(&text, "key [lib.nx:slug((p.title ?? \"\")), weight] yield");
}

/// A key travels with its record across modules: a record imported through a namespace and a base
/// in another module supply their key, and a subtype there can't declare another. A range loop
/// takes a written key.
#[test]
fn keys_cross_modules_and_ranges_take_a_written_key() {
    let model = (
        "model.nx",
        "export abstract type Entity = { key id id: string }\n\
         export type Tag = { key name name: string color: string }",
    );
    let main = "import \"./model.nx\" as model\n\
                type Member extends model.Entity = { name: string }\n\
                let a(ms: Member+) = { for m in ms { m.name } }\n\
                let b(tags: model.Tag+) = { for t in tags { t.color } }\n\
                let c(n: int) = { for i in 0..n key i { i } }";
    let entry = entry_artifact(&artifact_from_workspace(
        &[model, ("main.nx", main)],
        "main.nx",
    ));
    let text = explain(&entry);
    assert_contains(&text, "for m in ms key m.id yield");
    assert_contains(&text, "for t in tags key t.name yield");
    assert_contains(&text, " key i yield");

    let modules = [
        model,
        (
            "main.nx",
            "import \"./model.nx\" as model\n\
                    type Member extends model.Entity = { key name name: string }",
        ),
    ]
    .iter()
    .map(|(identity, source)| {
        NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
    })
    .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let diagnostics =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .expect_err("a second key below a keyed base");
    assert!(
        diagnostics.iter().any(
            |diagnostic| diagnostic.code.as_deref() == Some("redeclared-key")
                && diagnostic.message.contains("Entity")
        ),
        "{diagnostics:?}"
    );
}

/// A key of several lines is explained below the loop's header, deeper than the body, with `yield`
/// back at the header's depth.
#[test]
fn a_multi_line_key_is_explained_below_the_header() {
    let entry = entry_artifact(&artifact_from_source(
        "let f(items: string+, c: boolean) = { for s, i in items key if c { s } else { \"x\" } { s } }",
    ));
    let text = explain(&entry);
    let at = text.find("for s, i in items key").expect(&text);
    let lines = text[at..].lines().take(7).collect::<Vec<_>>();
    let header = &text[text[..at].rfind('\n').map_or(0, |n| n + 1)..at];
    let depth = header.len();
    let indent = |n: usize| " ".repeat(depth + n);
    assert_eq!(
        lines,
        [
            "for s, i in items key".to_string(),
            format!("{}if c then", indent(4)),
            format!("{}s", indent(6)),
            format!("{}else", indent(4)),
            format!("{}\"x\"", indent(6)),
            format!("{}yield", indent(0)),
            format!("{}s", indent(2)),
        ],
        "{text}"
    );
}

#[test]
fn a_construction_inside_a_key_is_a_template_root() {
    let entry = entry_artifact(&artifact_from_source(
        "type Tag = { name: string }\n\
         let label(tag: Tag) = { tag.name }\n\
         let names(items: string+) = { for s in items key label(<Tag name={s} />) { s } }\n\
         let root() = { names({ \"a\" \"b\" }) }",
    ));
    let templates = entry.templates.as_ref().expect("templates");
    let loops = loop_nodes(&entry);
    let key = loops[0][7] as usize;
    // The construction is the call's argument, so it precedes the key node.
    let construction = (0..key)
        .rev()
        .find(|&index| {
            entry.nodes[index]
                .as_list()
                .and_then(|entry| entry.first())
                .and_then(nx_ir::IrItem::as_int)
                == Some(kinds::node::RECORD)
        })
        .expect("record construction");
    assert!(
        templates
            .templates
            .iter()
            .any(|template| template.root as usize == construction),
        "{templates:?}"
    );
}

#[test]
fn a_key_without_the_feature_is_refused() {
    let mut entry = entry_artifact(&artifact_from_source(&format!(
        "{KEYED_MEMBER}let names(members: Member+) = {{ for m in members {{ m.name }} }}\n\
         let root() = {{ names(<Member email=\"a\" name=\"A\" />) }}"
    )));
    entry
        .required_features
        .retain(|feature| feature != NX_IR_REQUIRED_FEATURE_KEYS_V1);
    let bytes = write_nx_ir_image(&entry).expect("the writer does not check features");
    let error = NxIrImage::open(&bytes).expect_err("a key without keys-v1 is malformed");
    assert!(error.to_string().contains("keys-v1"), "{error}");
    let error = explain_nx_ir_image(&bytes).expect_err("explain refuses it too");
    assert!(format!("{error:?}").contains("keys-v1"), "{error:?}");
}

#[test]
fn a_keyed_record_lists_its_key_fields() {
    let entry = entry_artifact(&artifact_from_source(
        "abstract type Tenant = { key { workspace email } email: string workspace: string }\n\
         type Admin extends Tenant = { level: int }\n\
         type Plain = { name: string }\n\
         let root() = { <Admin email=\"a\" workspace=\"w\" level={1} /> }\n\
         let plain() = { <Plain name=\"p\" /> }",
    ));
    assert_contains(&explain(&entry), "key [1, 0]");
    assert!(
        entry
            .required_features
            .iter()
            .any(|feature| feature == NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1),
        "{:?}",
        entry.required_features
    );
    let records: Vec<usize> = entry
        .declarations
        .iter()
        .filter_map(nx_ir::IrItem::as_list)
        .filter(|cells| {
            cells.first().and_then(nx_ir::IrItem::as_int) == Some(kinds::declaration::RECORD)
        })
        .map(<[nx_ir::IrItem]>::len)
        .collect();
    // Tenant and Admin carry the list, Admin's in the base's written order. Plain carries none.
    assert_eq!(
        records.iter().filter(|len| **len == 7).count(),
        2,
        "{records:?}"
    );
    assert!(records.contains(&6), "{records:?}");
}

#[test]
fn key_fields_without_the_feature_are_refused() {
    let mut entry = entry_artifact(&artifact_from_source(&format!(
        "{KEYED_MEMBER}let root() = {{ <Member email=\"a\" name=\"A\" /> }}"
    )));
    entry
        .required_features
        .retain(|feature| feature != NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1);
    let bytes = write_nx_ir_image(&entry).expect("the writer does not check features");
    let error = NxIrImage::open(&bytes).expect_err("key fields need record-keys-v1");
    assert!(error.to_string().contains("record-keys-v1"), "{error}");
}

// ---------------------------------------------------------------------------------------------
// Markup formulas: markup whose own read set is not empty and whose place is not known.
// ---------------------------------------------------------------------------------------------

/// The explained text of the top-level declaration whose header starts with `header`.
fn declaration_text<'a>(text: &'a str, header: &str) -> &'a str {
    let start = text
        .find(&format!("\n{header}"))
        .unwrap_or_else(|| panic!("no declaration '{header}' in:\n{text}"))
        + 1;
    let rest = &text[start..];
    let end = rest[1..]
        .find("\n\n")
        .map(|end| end + 1)
        .unwrap_or(rest.len());
    &rest[..end]
}

const MARKUP_PRELUDE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
component <Icon /> = { <i tone={env.surface} /> }
type Slot = { body: object }
"#;

fn markup_text(source: &str) -> String {
    explain_source(&format!("{MARKUP_PRELUDE}{source}"))
}

#[test]
fn markup_in_a_component_bodys_output_is_not_a_formula() {
    let text = markup_text(
        r#"component <Card /> = { provide env.surface="dark" { if true { <Panel><b tone={env.surface} /></Panel> } } }"#,
    );
    assert!(
        !declaration_text(&text, "component Card").contains("content {"),
        "{text}"
    );
    assert!(!text.contains("environment-v4"), "{text}");
}

#[test]
fn markup_in_an_authored_components_content_is_a_formula() {
    let text = markup_text(
        r#"component <Box content children?:object+ /> = { <div>{children}</div> }
component <Card /> = { <Box><b tone={env.surface} /><b tone="fixed" /></Box> }"#,
    );
    let card = declaration_text(&text, "component Card");
    assert_eq!(card.matches("content {").count(), 1, "{card}");
    assert!(text.contains("environment-v4"), "{text}");
}

#[test]
fn markup_a_function_returns_or_passes_is_a_formula() {
    let text = markup_text(
        r#"let mark() = { <b tone={env.surface} /> }
let quiet() = { <b tone="fixed" /> }
let passed(piece: object) = { piece }
let call() = { passed(<em tone={env.surface} />) }"#,
    );
    assert!(
        declaration_text(&text, "function mark").contains("content {"),
        "{text}"
    );
    assert!(
        !declaration_text(&text, "function quiet").contains("content {"),
        "{text}"
    );
    assert!(
        declaration_text(&text, "function call").contains("content {"),
        "{text}"
    );
}

#[test]
fn markup_in_a_record_field_or_a_list_item_is_a_formula() {
    let text = markup_text(
        r#"let slot() = { <Slot body=<b tone={env.surface} /> /> }
let items() = { <b tone={env.surface} /> <em tone="fixed" /> }"#,
    );
    let slot = declaration_text(&text, "function slot");
    assert_eq!(slot.matches("content {").count(), 1, "{slot}");
    // The record is data: it is not a formula itself.
    assert!(slot.trim_start().contains("<Slot"), "{slot}");
    let items = declaration_text(&text, "function items");
    assert_eq!(items.matches("content {").count(), 1, "{items}");
}

#[test]
fn an_element_that_only_holds_a_formula_is_not_one() {
    let text = markup_text(r#"let wrapped() = { <div><span tone={env.surface} /></div> }"#);
    let wrapped = declaration_text(&text, "function wrapped");
    assert_eq!(wrapped.matches("content {").count(), 1, "{wrapped}");
    let div = wrapped.find("<div").expect("div");
    let content = wrapped.find("content {").expect("formula");
    assert!(div < content, "the div holds the formula:\n{wrapped}");
}

#[test]
fn a_read_only_a_handler_makes_does_not_make_markup_a_formula() {
    let text = markup_text(
        r#"external component <Button label:string emits { Tapped { } } />
action Ping = { mode: string }
component <Card emits { Pinged { mode: string } } /> = { <Box>{"x"}</Box> }
component <Box content children?:object+ /> = { <div>{children}</div> }
component <Page /> = {
  state { last: string = "" }
  <Box><Button label="go" onTapped=<State.Update last={env.surface} /> /></Box>
}"#,
    );
    assert!(
        !declaration_text(&text, "component Page").contains("content {"),
        "{text}"
    );
}

#[test]
fn a_prop_default_that_reads_the_environment_makes_a_use_a_formula() {
    let text = markup_text(
        r#"component <Tinted tone: string = {env.surface} /> = { <i tone={tone} /> }
let tinted() = { <Tinted /> }
let given() = { <Tinted tone="fixed" /> }"#,
    );
    assert!(
        declaration_text(&text, "function tinted").contains("content {"),
        "{text}"
    );
    // Construction evaluates the default only for a prop the use leaves out, but the analysis is
    // static: the use names a component whose defaults read, so it is a formula either way.
    assert!(
        declaration_text(&text, "function given").contains("content {"),
        "{text}"
    );
}

#[test]
fn a_use_of_a_component_is_a_formula_only_by_its_own_reads() {
    let text = markup_text(r#"let icon() = { <Icon /> }"#);
    assert!(
        !declaration_text(&text, "function icon").contains("content {"),
        "{text}"
    );
}

#[test]
fn a_top_level_value_holding_markup_holds_a_formula() {
    let text = markup_text(r#"let header = <h1 tone={env.surface} />"#);
    assert!(
        declaration_text(&text, "value header").contains("content {"),
        "{text}"
    );
}

#[test]
fn an_equality_of_markup_counts_as_a_read() {
    let text = markup_text(r#"let same(piece: object) = { <b ok={piece == <i />} /> }"#);
    assert!(
        declaration_text(&text, "function same").contains("content {"),
        "{text}"
    );
}

/// Decision 1b's text and external-argument operations never reach markup: joining markup to a
/// string is refused, and an external function is one of the standard ones, none of which takes
/// markup. So `node_reads` counts neither.
#[test]
fn markup_has_no_text_form_and_no_external_function_takes_it() {
    let artifact = artifact_from_source(&format!(
        "{MARKUP_PRELUDE}let label(piece: object) = {{ <b text={{\"\" + piece}} /> }}"
    ));
    let error = crate::build_codegen_program(&artifact).expect_err("markup has no text form");
    assert!(format!("{error:?}").contains("only a string, a number or a boolean has a text form"));
    let artifact = artifact_from_source(&format!(
        "{MARKUP_PRELUDE}external describe(piece: object): string"
    ));
    let error = crate::build_codegen_program(&artifact).expect_err("no such external function");
    assert!(format!("{error:?}").contains("No runtime implementation is registered"));
}

/// Review RF38: an alias of a markup type is markup, so `==` on a value of it is a read.
#[test]
fn an_alias_of_a_markup_type_is_markup() {
    let text = markup_text(
        r#"type Shown = Icon
type Holder = { shown: Shown }
let same(piece: Shown) = { <b ok={piece == <Icon />} /> }
let held(holder: Holder) = { <b ok={holder == <Holder shown=<Icon /> />} /> }"#,
    );
    for header in ["function same", "function held"] {
        assert!(
            declaration_text(&text, header).contains("content {"),
            "{header}: {text}"
        );
    }
}

/// A record field typed `object` may hold markup, so `==` on the record is a read.
#[test]
fn a_record_with_an_object_field_may_hold_markup() {
    let text = markup_text(r#"let same(slot: Slot) = { <b ok={slot == <Slot body=<i /> />} /> }"#);
    assert!(
        declaration_text(&text, "function same").contains("content {"),
        "{text}"
    );
}
