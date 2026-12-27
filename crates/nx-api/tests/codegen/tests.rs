use crate::support::{eval_program_artifact, EvalResult};
use nx_api::{
    build_program_artifact_from_source, build_workspace_program_artifact, NxWorkspace,
    NxWorkspaceModule, ProgramArtifact, ProgramBuildContext,
};
use nx_api::{ResolvedItemKind, RuntimeModuleId};
use nx_codegen::{
    build_codegen_program, emit_codegen_program, emit_js_program_module, emit_program,
    javascript_runtime_helper_source, CodegenDeclaration, CodegenDeclarationKind,
    CodegenEntrypoint, CodegenExpression, CodegenExpressionKind, CodegenModule,
    CodegenModuleProvenance, CodegenOptions, CodegenProgram, CodegenReference, CodegenTarget,
    CodegenTypeRef, JsProgramModuleOptions, DEFAULT_JS_PROGRAM_MODULE_NAME,
    DEFAULT_JS_PROGRAM_MODULE_RUNTIME_IMPORT_SPECIFIER, NX_JS_RUNTIME_ABI,
};
use nx_codegen::{CodegenProperty, CodegenRecordField};
use nx_diagnostics::{Severity, TextSpan};
use nx_hir::{ast, LocalDefinitionId};
use nx_types::Type;
use serde_json::Value;
use std::fs;
use std::process::Command;
use std::sync::OnceLock;
use tempfile::TempDir;

fn artifact_from_source(source: &str) -> ProgramArtifact {
    build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
        .expect("program artifact should build")
}

fn artifact_from_workspace(files: &[(&str, &str)], entry: &str) -> ProgramArtifact {
    let modules = files
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    build_workspace_program_artifact(&workspace, entry, &ProgramBuildContext::empty())
        .expect("workspace artifact")
}

fn generated_file(artifact: &ProgramArtifact, target: CodegenTarget, name: &str) -> String {
    let options = match target {
        CodegenTarget::TypeScript => CodegenOptions::typescript(),
        CodegenTarget::JavaScript => CodegenOptions::javascript(),
    };
    let output = emit_program(artifact, &options).expect("codegen output");
    output
        .files
        .into_iter()
        .find(|file| file.relative_path.to_string_lossy() == name)
        .map(|file| file.content)
        .expect("generated file")
}

fn generated_module_body(module: &str) -> &str {
    module
        .split_once("\n\n")
        .map(|(_, body)| body)
        .unwrap_or(module)
}

fn execute_generated_javascript_root(source: &str) -> String {
    let artifact = artifact_from_source(source);
    execute_generated_javascript_artifact_root(&artifact, "")
}

fn execute_generated_javascript_artifact_root(artifact: &ProgramArtifact, args: &str) -> String {
    execute_generated_javascript_artifact_script(
        artifact,
        &format!("console.log(JSON.stringify(m.root({})));", args),
    )
}

fn execute_generated_javascript_artifact_script(
    artifact: &ProgramArtifact,
    script_body: &str,
) -> String {
    execute_generated_javascript_with_transform(artifact, script_body, |source| source.to_string())
}

fn execute_generated_javascript_with_transform(
    artifact: &ProgramArtifact,
    script_body: &str,
    transform: impl Fn(&str) -> String,
) -> String {
    let output = emit_program(artifact, &CodegenOptions::javascript()).expect("js output");
    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    for file in output.files {
        fs::write(
            dir.path().join(file.relative_path),
            transform(&file.content),
        )
        .expect("generated file");
    }

    let index_url = format!("file://{}", dir.path().join("index.js").display());
    let script = format!(
        "import({:?}).then((m) => {{ {} }});",
        index_url, script_body
    );
    let output = node_command()
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .output()
        .expect("node execution");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn execute_generated_js_program_module_script(
    artifact: &ProgramArtifact,
    script_body: &str,
) -> String {
    let options = JsProgramModuleOptions {
        runtime_import_specifier: "./nx-runtime.js".to_string(),
        ..JsProgramModuleOptions::default()
    };
    let module = emit_js_program_module(artifact, &options).expect("program module output");
    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    fs::write(
        dir.path().join("nx-runtime.js"),
        javascript_runtime_helper_source(),
    )
    .expect("runtime helper");
    fs::write(dir.path().join("program.js"), module.source_text).expect("program module");

    let program_url = format!("file://{}", dir.path().join("program.js").display());
    let runtime_url = format!("file://{}", dir.path().join("nx-runtime.js").display());
    let script = format!(
        "import({:?}).then((m) => {{ {} }});",
        program_url,
        script_body.replace("__NX_RUNTIME_URL__", &runtime_url)
    );
    let output = node_command()
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .output()
        .expect("node execution");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The TypeScript compiler, from `PATH` or from the repository's own `runtime/typescript`
/// install. `tsc` is a hard requirement of these tests, so a missing one fails the run instead of
/// skipping it.
fn tsc_command() -> Command {
    let workspace_tsc = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../runtime/typescript/node_modules/.bin/tsc");
    for program in [std::path::PathBuf::from("tsc"), workspace_tsc] {
        let probe = Command::new(&program).arg("--version").output();
        if probe.is_ok_and(|output| output.status.success()) {
            return Command::new(program);
        }
    }
    panic!("`tsc` is not available: run `pnpm install` at the repository root");
}

/// Runs an ES module script next to the emitted runtime module for `target`, returning what it
/// printed. The TypeScript runtime is compiled with `tsc` first; a missing tool fails the run.
fn execute_script_against_emitted_runtime(target: CodegenTarget, script: &str) -> String {
    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    let runtime_name = format!("nx-runtime.{}", target.extension());
    fs::write(
        dir.path().join(&runtime_name),
        runtime_helper_source(target),
    )
    .expect("runtime");
    if target == CodegenTarget::TypeScript {
        let mut tsc = tsc_command();
        let output = tsc
            .current_dir(dir.path())
            .args([
                "--module",
                "ES2020",
                "--target",
                "ES2020",
                "--strict",
                &runtime_name,
            ])
            .output()
            .expect("tsc execution");
        assert!(
            output.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::write(dir.path().join("script.mjs"), script).expect("script");
    let output = node_command()
        .current_dir(dir.path())
        .arg("script.mjs")
        .output()
        .expect("node execution");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The oldest Node these tests run on, from `engines.node` in the root `package.json`.
const MINIMUM_NODE_VERSION: (u32, u32) = (22, 18);

/// What every `node` probe failure tells the developer to do. The floor is formatted from
/// `MINIMUM_NODE_VERSION`, so raising that constant updates the advice with it. CI installs the
/// Node pinned in `.github/actions/setup-rust-node/action.yaml`.
fn node_requirement() -> String {
    format!(
        "these tests need Node >= {}.{} on `PATH`, as CI uses Node 24",
        MINIMUM_NODE_VERSION.0, MINIMUM_NODE_VERSION.1
    )
}

/// A `node` command for running the generated JavaScript. Node is a hard requirement of these
/// tests, so a missing or too old one fails the run instead of skipping it. The probe runs once
/// per test binary.
fn node_command() -> Command {
    static PROBE: OnceLock<()> = OnceLock::new();
    PROBE.get_or_init(|| {
        let probe = Command::new("node").arg("--version").output();
        let reported = match probe {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).trim().to_string()
            }
            _ => panic!("`node` is not available: {}", node_requirement()),
        };
        let version = parse_node_version(&reported).unwrap_or_else(|| {
            panic!(
                "`node --version` printed {reported:?}: {}",
                node_requirement()
            )
        });
        assert!(
            version >= MINIMUM_NODE_VERSION,
            "`node` is {reported}: {}",
            node_requirement()
        );
    });
    Command::new("node")
}

/// The major and minor of a `node --version` line such as `v24.1.0`.
fn parse_node_version(reported: &str) -> Option<(u32, u32)> {
    let mut parts = reported.trim_start_matches('v').split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

pub(crate) fn assert_generated_typescript_artifact_type_checks(artifact: &ProgramArtifact) {
    let output = emit_program(artifact, &CodegenOptions::typescript()).expect("ts output");
    let mut tsc = tsc_command();

    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    for file in output.files {
        fs::write(dir.path().join(file.relative_path), file.content).expect("generated file");
    }

    let output = tsc
        .current_dir(dir.path())
        .args([
            "--noEmit",
            "--module",
            "NodeNext",
            "--moduleResolution",
            "NodeNext",
            "--target",
            "ES2020",
            "--strict",
            "index.ts",
        ])
        .output()
        .expect("tsc execution");

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A JavaScript snippet as TypeScript writes it: each `$type: "Name"` entry followed by `as const`.
fn typescript_type_tags(snippet: &str) -> String {
    let mut output = String::new();
    let mut rest = snippet;
    while let Some(start) = rest.find("$type: \"") {
        let value_start = start + "$type: \"".len();
        let value_end = value_start + rest[value_start..].find('"').expect("closing quote") + 1;
        output.push_str(&rest[..value_end]);
        output.push_str(" as const");
        rest = &rest[value_end..];
    }
    output.push_str(rest);
    output
}

fn interpreter_json_root(source: &str) -> String {
    let artifact = artifact_from_source(source);
    interpreter_json_artifact_root(&artifact)
}

fn interpreter_json_artifact_root(artifact: &ProgramArtifact) -> String {
    match eval_program_artifact(artifact) {
        EvalResult::Ok(value) => value.to_json_string().expect("interpreter json"),
        EvalResult::Err(diagnostics) => panic!("interpreter diagnostics: {:?}", diagnostics),
    }
}

/// Generated output against the interpreter's. A generated function returns an empty `T?` result
/// as `nxEmpty`, as its TypeScript signature says, where the interpreter's entry call returns the
/// host's `null`.
fn assert_json_values_eq(actual: &str, expected: &str) {
    let actual: Value = serde_json::from_str(actual).expect("actual generated json");
    let expected: Value = serde_json::from_str(expected).expect("expected interpreter json");
    if expected == Value::Null && actual == Value::Array(Vec::new()) {
        return;
    }
    assert_eq!(numbers_as_floats(actual), numbers_as_floats(expected));
}

/// `value` with every number as a float, since generated JavaScript prints a whole `float32` such
/// as `1.0` as `1`.
fn numbers_as_floats(value: Value) -> Value {
    match value {
        Value::Number(number) => number
            .as_f64()
            .and_then(serde_json::Number::from_f64)
            .map_or(Value::Number(number), Value::Number),
        Value::Array(items) => Value::Array(items.into_iter().map(numbers_as_floats).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, numbers_as_floats(value)))
                .collect(),
        ),
        other => other,
    }
}

#[test]
fn builds_codegen_program_from_inline_artifact() {
    let artifact = artifact_from_source("let root() = { 1 + 2 }");
    let program = build_codegen_program(&artifact).expect("codegen program");

    assert_eq!(program.fingerprint, artifact.fingerprint);
    assert!(program.entrypoint("root").is_some());
    // The program's own module, beside the prelude, whose source is part of every program's.
    let identities = program
        .source_entries
        .iter()
        .map(|entry| entry.identity.as_str())
        .collect::<Vec<_>>();
    assert_eq!(identities, [nx_hir::PRELUDE_MODULE_IDENTITY, "main.nx"]);
    assert_eq!(
        artifact.source_text("main.nx"),
        Some("let root() = { 1 + 2 }")
    );
    assert_eq!(
        artifact
            .source_entries()
            .iter()
            .find(|entry| entry.identity == "main.nx")
            .map(|entry| entry.source),
        Some("let root() = { 1 + 2 }")
    );
}

/// A record field read inside a component body is typed by the module that declared the field.
///
/// `Swatch.hue` is declared against `model.nx`'s `Hue`. Resolving the field's type in the consuming
/// module would let `main.nx`'s unrelated same-named `Hue` answer for it, which is exactly the
/// capture nominal identity exists to prevent.
#[test]
fn a_record_field_read_resolves_its_type_in_the_declaring_module() {
    let modules = [
        (
            "main.nx",
            "import { Swatch } from \"./model.nx\"\n             type Hue = Blue | Violet\n             external component <Paint colour?:Hue />\n             abstract external component <Node />\n             component <Chip extends Node s:Swatch /> = { <Paint colour={s.hue} /> }\n             let root() = { <Chip s=<Swatch hue={Swatch} /> /> }",
        ),
        (
            "model.nx",
            "export type Hue = Red | Green\nexport type Swatch = { hue:Hue }",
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
            .expect_err(
                "the local Hue must not answer for a field declared against model.nx's Hue",
            );

    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("main.nx:Hue")
                && diagnostic.message.contains("model.nx:Hue")),
        "expected a diagnostic distinguishing the two same-named unions: {diagnostics:?}"
    );
}

/// A written-but-empty body is the empty value, so on an optional content property it binds what
/// an absent body binds, and on a defaulted one it is refused rather than displacing the default.
/// The interpreter and code generation must agree on both.
///
/// <para>The interpreter keys on whether any content expression was written
/// (source occurrence normalization); code generation keys on whether the emitted
/// content list is non-empty, in three separate places across two crates. Nothing but this test
/// holds them together.</para>
#[test]
fn an_empty_written_body_binds_the_empty_value_and_an_absent_one_takes_the_default() {
    const WRITTEN: &str = r#"
        type A = { n: int = 1 }
        type Box = { content items?: A+ }
        let root() = { <Box>{}</Box> }
    "#;
    const OMITTED: &str = r#"
        type A = { n: int = 1 }
        type Box = { content items?: A+ }
        let root() = { <Box /> }
    "#;
    const ABSENT: &str = r#"
        type A = { n: int = 1 }
        type Box = { content items: A+ = {<A n=9 />} }
        let root() = { <Box /> }
    "#;
    const REFUSED: &str = r#"
        type A = { n: int = 1 }
        type Box = { content items: A+ = {<A n=9 />} }
        let root() = { <Box>{}</Box> }
    "#;

    // An empty optional field is an omitted key, whether the body was written empty or left out.
    for source in [WRITTEN, OMITTED] {
        assert_json_values_eq(&interpreter_json_root(source), r#"{"$type":"Box"}"#);
        assert_json_values_eq(
            &execute_generated_javascript_root(source),
            &interpreter_json_root(source),
        );
    }

    let absent = artifact_from_source(ABSENT);
    let module = generated_file(&absent, CodegenTarget::TypeScript, "m0_main.ts");
    assert!(
        !module.contains("items: []"),
        "an absent body should leave the declared default, got: {module}"
    );
    assert_json_values_eq(
        &interpreter_json_root(ABSENT),
        r#"{"$type":"Box","items":[{"$type":"A","n":9}]}"#,
    );
    assert_json_values_eq(
        &execute_generated_javascript_root(ABSENT),
        &interpreter_json_root(ABSENT),
    );

    // The empty value does not satisfy `A+`, so a written-empty body cannot reach a defaulted
    // `+` property: analysis refuses it before either engine sees it.
    let error = emit_program(
        &artifact_from_source(REFUSED),
        &CodegenOptions::javascript(),
    )
    .expect_err("a written-empty body at a defaulted `+` property is refused");
    assert!(
        error.diagnostics.iter().any(|diagnostic| {
            diagnostic.message().contains("expects A+") && diagnostic.message().contains("found {}")
        }),
        "{:?}",
        error.diagnostics
    );
}

#[test]
fn emits_typescript_with_type_syntax_and_runtime_helpers() {
    let artifact = artifact_from_source("let root() = { \"hello\" }");
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let runtime = generated_file(&artifact, CodegenTarget::TypeScript, "nx-runtime.ts");

    assert!(module.contains("export function root(): string"));
    assert!(module.contains("return \"hello\";"));
    assert!(runtime.contains("export type NxValue"));
    assert!(runtime.contains("| readonly NxValue[]"));
    assert!(runtime.contains("export function nxArraySchema"));
    assert!(runtime.contains("export function nxRecordSchema"));
    assert!(runtime.contains("export function nxEnumSchema"));
    assert!(!runtime.contains("signal"));
    assert!(!runtime.contains("subscription"));
    assert!(!runtime.contains("dispatch"));
}

#[test]
fn emits_javascript_without_typescript_only_syntax() {
    let artifact = artifact_from_source("let root() = { \"hello\" }");
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    let runtime = generated_file(&artifact, CodegenTarget::JavaScript, "nx-runtime.js");

    assert!(module.contains("export function root()"));
    assert!(!module.contains(": unknown"));
    assert!(!runtime.contains("export type"));
    assert!(!runtime.contains(": string"));
    assert!(runtime.contains("export function nxArraySchema"));
    assert!(runtime.contains("export function nxRecordSchema"));
    assert!(runtime.contains("export function nxEnumSchema"));
}

#[test]
fn javascript_output_executes_as_esm() {
    let output = execute_generated_javascript_root("let root() = { 1 + 2 }");
    assert_eq!(output, "3");
}

#[test]
fn string_plus_emits_a_text_conversion_for_each_primitive_operand() {
    let artifact = artifact_from_source(
        "let label(count:int) = { \"Total: \" + count }\n\
         let width(w:float32) = { w + \" px\" }\n\
         let root() = { label(3) }",
    );
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    let runtime = generated_file(&artifact, CodegenTarget::JavaScript, "nx-runtime.js");

    assert!(module.contains("(\"Total: \" + String(count))"), "{module}");
    // A float32 is carried as a number, so `String` would print its float64 expansion.
    assert!(module.contains("(nxFloat32Text(w) + \" px\")"), "{module}");
    assert!(module.contains("nxFloat32Text"), "{module}");
    assert!(
        runtime.contains("export function nxFloat32Text"),
        "{runtime}"
    );
}

#[test]
fn generated_javascript_prints_primitives_as_the_interpreter_does() {
    let cases = [
        "let root() = { \"Total: \" + 3 }",
        "let root() = { 1 + 2 + \" items\" }",
        "let root() = { \"n=\" + 1 + 2 }",
        "let root() = { \"on: \" + true }",
        "let root() = { \"\" + 1.0 + \" \" + 0.1 + \" \" + 1.0e21 + \" \" + 1.0e-7 + \" \" + -0.0 }",
        "let tenth: float32 = 0.1\nlet root() = { \"w=\" + tenth }",
        // A computed float32 is not rounded by JavaScript arithmetic, so the helper must round it.
        "let scaled(w:float32) = { w * 3 + \" px\" }\nlet root() = { scaled(2.3) }",
        "type Item = { title:string }\n\
         let item = <Item title=\"Rust\" />\n\
         let root() = { \"Reorder \" + item.title }",
        "let root() = { 1 + 1.5 }",
        "let root() = { 2 == 2.0 }",
        // A join is a float64, so dividing it by an int divides as floats.
        "let pick(b:boolean, n:int, x:float64) = { if b { n } else { x } }\n\
         let root() = { pick(true, 3, 1.5) / 2 }",
        // Each float32 operation rounds to a float32, so a widened or compared result agrees.
        "let scaled(w:float32): float64 = { w * 3 }\nlet root() = { scaled(2.3) }",
        "let scaled(w:float32): float64 = { w * 3 }\n\
         let root() = { scaled(2.3) == 6.899999618530273 }",
        "let steps(v:float32, d:float32): float64 = { (v + 0.1 - 0.2) / d }\n\
         let root() = { steps(2.3, 3) }",
        "let half(v:float32): float64 = { v / 2 }\nlet root() = { half(0.1) }",
        // Integer division truncates toward zero.
        "let a(n:int) = { n / 2 }\nlet root() = { a(7) + a(-7) * 10 }",
        "let q(n:int32, m:int) = { n / m }\nlet root() = { q(7, 2) }",
        // A remainder and a float32 quotient go through the same helpers.
        "let r(n:int, m:int) = { n % m }\nlet root() = { r(-7, 2) }",
        "let fr(v:float64, w:float64) = { v % w }\nlet root() = { fr(-7.5, 2.0) }",
        "let fq(a:float32, b:float32): float64 = { a / b }\nlet root() = { fq(0.1, 3) }",
        // A widened branch computes at its own type before the join widens its result.
        "let half(b:boolean, n:int, x:float64) = { if b { n / 2 } else { x } }\n\
         let root() = { half(true, 7, 0.5) + 0.25 }",
        "let pickf(b:boolean, v:float32, x:float64) = { if b { v * 3 } else { x } }\n\
         let scale(v:float32) = { pickf(true, v, 0.5) }\n\
         let root() = { scale(2.3) }",
    ];
    for source in cases {
        assert_json_values_eq(
            &execute_generated_javascript_root(source),
            &interpreter_json_root(source),
        );
    }
}

#[test]
fn emits_cross_module_imports_from_resolved_references() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { answer } from "../shared/value.nx"
let root(): int = { answer }"#,
            ),
            ("shared/value.nx", r#"export let answer: int = 42"#),
        ],
        "app/main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");

    assert!(module.contains("import { answer as m1_answer } from \"./m1_value.js\";"));
    assert!(module.contains("return m1_answer;"));
}

#[test]
fn generated_javascript_serializes_records_constant_cases_and_elements() {
    let cases = [
        r#"
type User = {
  name: string
  age: int
}
let root() = { <User name="Ada" age=42 /> }
"#,
        r#"
type Theme = light | dark
let root() = { Theme.dark }
"#,
        r#"let root() = { <div class="test" /> }"#,
    ];

    for source in cases {
        let output = execute_generated_javascript_root(source);
        assert_json_values_eq(&output, &interpreter_json_root(source));
    }
}

#[test]
fn generated_javascript_serializes_union_cases_and_defaults() {
    let cases = [
        r#"
type LoadState = idle | loading
let root(): LoadState = { LoadState.idle }
"#,
        r#"
type LoadState =
  | idle
  | failed {
      message: string
      retryable: boolean = true
    }
let root(): LoadState = { <LoadState.failed message={"Offline"} /> }
"#,
        r#"
type User = {
  name: string
  age: int = 30
}
let root() = { <User name="Bob" /> }
"#,
    ];

    for source in cases {
        let output = execute_generated_javascript_root(source);
        assert_json_values_eq(&output, &interpreter_json_root(source));
    }
}

#[test]
fn local_bindings_shadow_imported_items() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { answer } from "../shared/value.nx"
let root(answer: int): int = { answer }"#,
            ),
            ("shared/value.nx", r#"export let answer: int = 42"#),
        ],
        "app/main.nx",
    );

    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(!module.contains("m1_answer"));

    let output = execute_generated_javascript_artifact_root(&artifact, "7");
    assert_eq!(output, "7");
}

#[test]
fn typescript_uses_js_import_specifiers_and_only_used_runtime_helpers() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { answer } from "../shared/value.nx"
let root(items: int+): int+ = { for item in items { item + answer } }"#,
            ),
            ("shared/value.nx", r#"export let answer: int = 42"#),
        ],
        "app/main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let index = generated_file(&artifact, CodegenTarget::TypeScript, "index.ts");

    assert!(module.contains("from \"./m1_value.js\";"));
    assert!(index.contains("from \"./m0_main.js\";"));
    assert!(!module.contains(".ts\""));
    assert!(module.contains("export function root(items: readonly number[]): readonly number[]"));
    // A `for` concatenates what its body yields, so it splices rather than maps, and it iterates
    // through `nxItems`, the one helper this module needs from the runtime.
    assert!(
        module.contains("return nxItems(items).flatMap((item, _index) => (item + m1_answer));"),
        "{module}"
    );
    assert!(
        module.contains("import { nxItems } from \"./nx-runtime.js\";"),
        "{module}"
    );
    assert!(!module.contains("nxArray"));
    assert!(!module.contains("nxElement"));
    assert!(!module.contains("nxRuntimeError"));

    let trivial = generated_file(
        &artifact_from_source("let root() = { \"hello\" }"),
        CodegenTarget::TypeScript,
        "m0_main.ts",
    );
    assert!(!trivial.contains("nx-runtime"));
}

#[test]
fn generated_typescript_type_checks() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { answer } from "../shared/value.nx"
type User = { name: string age: int = 0 }
let root(): User = { <User name="Ada" age={answer} /> }"#,
            ),
            ("shared/value.nx", r#"export let answer: int = 42"#),
        ],
        "app/main.nx",
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn a_type_alias_named_by_a_signature_or_field_is_declared() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { Name, Maybe, People } from "../shared/types.nx"
type Ints = int+
type R = { n:Name ps:People xs:Ints }
let count(ps:People, n:Name, xs:Ints): Maybe = {}
let root() = { 1 }"#,
            ),
            (
                "shared/types.nx",
                r#"export type Person = { name:string }
export type Name = string
export type Maybe = string?
export type People = Person+"#,
            ),
        ],
        "app/main.nx",
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    assert!(
        module.contains("type Ints = readonly number[];"),
        "{module}"
    );
}

#[test]
fn a_record_extending_an_abstract_base_is_accepted_where_the_base_is_expected() {
    let artifact = artifact_from_source(
        r#"abstract type Shape = { id:int }
type Circle extends Shape = { r:int }
type Square extends Shape = { side:int = 1 }
type Badge extends Shape = | icon { glyph:string } | dot
let idOf(s:Shape): int = { s.id }
let radius(c:Circle): int = { c.r }
let root() = {
  idOf(<Circle id={1} r={2} />) + idOf(<Square id={2} />) + idOf(<Badge.icon id={3} glyph="x" />)
    + radius(<Circle id={4} r={5} />)
}"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    for expected in [
        "export interface Shape {\n  readonly $type: string;",
        "export interface Circle extends Shape {\n  readonly $type: \"Circle\";",
        "export interface Badge_icon extends Shape {",
        "satisfies Circle as Circle",
        "satisfies Badge_icon as Badge_icon",
    ] {
        assert!(
            module.contains(expected),
            "expected {expected:?} in:\n{module}"
        );
    }
    // A plain literal is pinned only in TypeScript.
    let javascript = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(!javascript.contains("satisfies"), "{javascript}");
}

#[test]
fn a_record_extending_a_base_from_another_module_is_accepted_there() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { Shape, idOf, Badge } from "../lib/shapes.nx"
type Circle extends Shape = { r:int }
let local(s:Shape): int = { s.id }
let root() = { idOf(<Circle id={1} r={2} />) + local(<Badge.icon id={3} glyph="x" />) }"#,
            ),
            (
                "lib/shapes.nx",
                r#"export abstract type Shape = { id:int }
export let idOf(s:Shape): int = { s.id }
export type Badge extends Shape = | icon { glyph:string } | dot"#,
            ),
        ],
        "app/main.nx",
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    for expected in [
        "import type { Shape as m1_Shape }",
        "export interface Circle extends m1_Shape {",
        "satisfies Extract<m1_Badge, { readonly $type: \"Badge.icon\" }>",
    ] {
        assert!(
            module.contains(expected),
            "expected {expected:?} in:\n{module}"
        );
    }
}

#[test]
fn an_inferred_type_naming_a_derived_declaration_emits_it() {
    // Neither `Person.Property` nor `Person.Update` is written: each is only the inferred result
    // type of an update intrinsic, which the signature prints.
    let artifact = artifact_from_source(
        r#"type Person = { name:string age?:int }
let edited(a:Person, b:Person) = { changed(diff(a, b)) }
let delta(a:Person, b:Person) = { diff(a, b) }
let root() = { edited(<Person name="a" />, <Person name="b" />) }"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn generated_component_typescript_type_checks() {
    let artifact = artifact_from_source(
        r#"
type Mode = exact | fuzzy
type User = { name:string }
type LoadState =
  | ready { label:string }
external component <Question label:string />
external component <Summary mode:Mode user:User load:LoadState child:Question query:string />
component <SearchBox mode:Mode user:User load:LoadState child:Question /> = {
  state { mode:Mode = {mode} }
  <Summary mode={mode} user={user} load={load} child={child} query="docs" />
}
let root() = { 1 }
"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn materialized_record_iife_uses_collision_free_field_temps() {
    let module_id = RuntimeModuleId::new(0);
    let root_reference = CodegenReference {
        module_id,
        definition_id: LocalDefinitionId::new(0),
        name: "root".to_string(),
        kind: ResolvedItemKind::Function,
    };
    let program = CodegenProgram {
        fingerprint: 1,
        entry_identity: "main.nx".to_string(),
        boundary_subtype_modules: Vec::new(),
        modules: vec![CodegenModule {
            id: module_id,
            provenance: CodegenModuleProvenance::SourceProvider {
                identity: "main.nx".to_string(),
            },
            prepared_identity: "main.nx".to_string(),
            imports: Vec::new(),
            provides: Vec::new(),
            declarations: vec![CodegenDeclaration {
                reference: root_reference.clone(),
                span: TextSpan::default(),
                kind: CodegenDeclarationKind::Function {
                    params: Vec::new(),
                    return_type: None,
                    declared_return_type: None,
                    body: CodegenExpression {
                        expr_id: 0,
                        span: TextSpan::default(),
                        ty: None,
                        kind: CodegenExpressionKind::Record {
                            is_update: false,
                            reference: None,
                            name: "CollisionRecord".to_string(),
                            fields: vec![
                                int_field_with_default("my-field", 1),
                                int_field_with_default("my_field", 2),
                                int_field_with_default("__nx_prop_0", 3),
                            ],
                            properties: vec![CodegenProperty {
                                spread: false,
                                name: "explicit".to_string(),
                                value: int_expression(4, 4),
                                span: TextSpan::default(),
                            }],
                            content_field: None,
                            content: Vec::new(),
                        },
                    },
                },
            }],
        }],
        entrypoints: vec![CodegenEntrypoint {
            name: "root".to_string(),
            reference: root_reference,
        }],
        component_entrypoints: Vec::new(),
        source_entries: Vec::new(),
    };

    let output = emit_codegen_program(&program, &CodegenOptions::javascript()).expect("js output");
    let module = output
        .files
        .into_iter()
        .find(|file| file.relative_path.to_string_lossy() == "m0_main.js")
        .map(|file| file.content)
        .expect("generated module");

    assert!(module.contains("const __nx_prop_0 = 4;"));
    assert!(module.contains("const __nx_field_0 = 1;"));
    assert!(module.contains("const __nx_field_1 = 2;"));
    assert!(module.contains("const __nx_field_2 = 3;"));
    assert!(module.contains(
        "return { $type: \"CollisionRecord\", \"my-field\": __nx_field_0, my_field: __nx_field_1, __nx_prop_0: __nx_field_2, explicit: __nx_prop_0 };"
    ));
    assert!(!module.contains("const my_field ="));
}

fn int_field_with_default(name: &str, value: i64) -> CodegenRecordField {
    CodegenRecordField {
        name: name.to_string(),
        ty: ast::TypeRef::name("int"),
        resolved_ty: CodegenTypeRef::Primitive {
            name: "int".to_string(),
        },
        is_content: false,
        optional: false,
        is_required: false,
        default: Some(int_expression(value as u32, value)),
        owner_module_id: RuntimeModuleId::new(0),
        span: TextSpan::default(),
    }
}

fn int_expression(expr_id: u32, value: i64) -> CodegenExpression {
    CodegenExpression {
        expr_id,
        span: TextSpan::default(),
        ty: Some(Type::int()),
        kind: CodegenExpressionKind::Literal(ast::Literal::Int(value)),
    }
}

#[test]
fn cross_module_record_literals_use_declared_field_order() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { User } from "../shared/model.nx"
let root() = { <User age=42 name="Ada" /> }"#,
            ),
            (
                "shared/model.nx",
                r#"export type User = {
  name: string
  age: int
}"#,
            ),
        ],
        "app/main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");

    assert!(module.contains("return ({ $type: \"User\", name: \"Ada\", age: 42 });"));
}

#[test]
fn emits_strong_typescript_records_and_constant_unions() {
    let record_artifact = artifact_from_source(
        r#"
type User = { name: string tags: string+ age: int }
let root() = { <User age=42 name="Ada" tags={ "admin" "editor" } /> }
"#,
    );
    let record_module = generated_file(&record_artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(record_module.contains("export type User = {"));
    assert!(!record_module.contains("Readonly<{"));
    assert!(record_module.contains("readonly $type: \"User\";"));
    assert!(record_module.contains("readonly name: string;"));
    assert!(record_module.contains("readonly tags: readonly string[];"));
    assert!(record_module.contains("readonly age: number;"));
    assert!(record_module.contains("export function root(): User"));
    assert!(record_module.contains(
        "return ({ $type: \"User\" as const, name: \"Ada\", tags: [\"admin\", \"editor\"], age: 42 });"
    ));
    assert!(!record_module.contains("export const User"));
    assert!(!record_module.contains("nxArray"));
    assert!(!record_module.contains("nxRecord"));

    let constant_union_artifact = artifact_from_source(
        r#"
type Theme = light | dark
let root() = { Theme.dark }
"#,
    );
    let constant_union_module = generated_file(
        &constant_union_artifact,
        CodegenTarget::TypeScript,
        "m0_main.ts",
    );

    assert!(constant_union_module.contains("export const Theme = {"));
    assert!(constant_union_module.contains("light: \"light\","));
    assert!(constant_union_module.contains("dark: \"dark\","));
    assert!(constant_union_module.contains("} as const;"));
    assert!(constant_union_module.contains("export type Theme = typeof Theme[keyof typeof Theme];"));
    assert!(constant_union_module.contains("export function root(): Theme"));
    assert!(constant_union_module.contains("return Theme.dark;"));
    assert!(!constant_union_module.contains("nxEnum"));
}

#[test]
fn emits_supported_subset_snapshots_in_both_target_modes() {
    let cases = [
        ("primitive", "let root() = { 1 + 2 }", "return (1 + 2);"),
        (
            "call",
            r#"
let add(a:int, b:int) = { a + b }
let root() = { add(1, 2) }
"#,
            "return add(1, 2);",
        ),
        (
            "conditional",
            "let root() = { if true { 1 } else { 2 } }",
            "return (true ? 1 : 2);",
        ),
        (
            // Items splice: the flattening is what a sequence-valued item is spliced by, and it
            // is written for every sequence so that one rule covers them all.
            "array",
            "let root(): int+ = { 1 2 3 }",
            "return [1, 2, 3];",
        ),
        (
            "array that may be empty",
            "let root(): int* = { 1 2 3 }",
            "return [1, 2, 3];",
        ),
        (
            "loop",
            "let root(items:int+) = { for item, index in items { item + index } }",
            "nxItems(items).flatMap((item, index) => (item + index))",
        ),
        (
            "record",
            r#"
type User = { name: string age: int }
let root() = { <User age=42 name="Ada" /> }
"#,
            "return ({ $type: \"User\", name: \"Ada\", age: 42 });",
        ),
        (
            "enum",
            r#"
type Theme = light | dark
let root() = { Theme.dark }
"#,
            "return Theme.dark;",
        ),
        (
            // A constant union emits the same frozen value object an enum emitted, so its case
            // is reached the same way.
            "constant union",
            r#"
type LoadState = idle | loading
let root(): LoadState = { LoadState.idle }
"#,
            "return LoadState.idle;",
        ),
        (
            // A constant case of a mixed union has no value object to reach through, so it is
            // emitted as the bare string it is on the wire.
            "constant case of a mixed union",
            r#"
type Shape = point | circle { radius: float64 }
let root(): Shape = { Shape.point }
"#,
            "return \"point\";",
        ),
        (
            // A case that carries fields keeps the record representation.
            "payload case",
            r#"
type Shape = point | circle { radius: float64 }
let root(): Shape = { <Shape.circle radius=1.5 /> }
"#,
            "$type: \"Shape.circle\"",
        ),
        (
            "element",
            r#"let root() = { <div class="test" /> }"#,
            "return nxElement(\"div\", { \"class\": \"test\" }, []);",
        ),
    ];

    for (_name, source, expected) in cases {
        let artifact = artifact_from_source(source);
        let ts_module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
        let js_module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");

        // TypeScript writes an object literal's `$type` `as const`, so it keeps its literal type
        // wherever the object is not contextually typed.
        let ts_expected = typescript_type_tags(expected);
        assert!(
            ts_module.contains(&ts_expected),
            "missing TS snippet: {ts_expected}"
        );
        assert!(
            js_module.contains(expected),
            "missing JS snippet: {expected}"
        );
        assert!(!ts_module.contains(": unknown"));
        assert!(!js_module.contains(": unknown"));
        assert!(!js_module.contains("export type"));
    }
}

/// The flat sequence model in generated JavaScript: items splice, and a conditional with no
/// `else` contributes nothing where it is not taken.
#[test]
fn generated_javascript_splices_items_and_drops_an_untaken_conditional() {
    let cases = [
        // Two sequences in a braced value concatenate.
        (
            r#"let xs:string+ = {"a" "b"}
let ys:string+ = {"c"}
let root(): string+ = { xs ys }"#,
            "[\"a\",\"b\",\"c\"]",
        ),
        // A sequence and an item share one sequence.
        (
            r#"let xs:string+ = {"a" "b"}
let root(): string+ = { xs "c" }"#,
            "[\"a\",\"b\",\"c\"]",
        ),
        // A `for` concatenates what its body yields.
        (
            r#"type Row = { cells:int+ }
let rows:Row+ = { <Row cells={1 2}/> <Row cells={3 4}/> }
let root(): int+ = { for r in rows { r.cells } }"#,
            "[1,2,3,4]",
        ),
        // A conditional body contributes on the iterations it is taken, and nothing on the rest.
        (
            r#"let ns:int+ = {1 2 3 4}
let root(): int* = { for n in ns { if (n % 2 == 0) { n } } }"#,
            "[2,4]",
        ),
        // An empty item is the empty sequence, so the splice drops it.
        (
            r#"let none(): string? = {}
let root(): string* = { "a" none() }"#,
            "[\"a\"]",
        ),
        // An optional binding that holds an item is that item, and one that is empty splices
        // to nothing.
        (
            r#"let o:string? = "b"
let e:string? = {}
let root(): string* = { "a" o e }"#,
            "[\"a\",\"b\"]",
        ),
    ];

    for (source, expected) in cases {
        let artifact = artifact_from_source(source);
        assert_eq!(
            execute_generated_javascript_artifact_root(&artifact, ""),
            expected,
            "for source: {source}"
        );
    }
}

#[test]
fn an_untaken_conditional_child_emits_no_content_item() {
    let source = r#"type A = { n:int = 1 }
type Box = { content items:A+ }
let c = false
let root(): Box = { <Box><A/>{if c { <A/> }}</Box> }"#;
    let artifact = artifact_from_source(source);

    // The untaken branch is the empty list, so the splice drops it with no element form of its own.
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(
        module.contains(": nxEmpty)"),
        "expected an empty-list branch: {module}"
    );
    assert!(
        !module.contains(": null)"),
        "no null element form: {module}"
    );

    let output = execute_generated_javascript_artifact_root(&artifact, "");
    assert!(
        !output.contains("null"),
        "an untaken conditional contributes no items: {output}"
    );
    assert_eq!(
        output.matches("\"$type\"").count(),
        2,
        "one Box and one A: {output}"
    );
}

#[test]
fn generated_output_is_deterministic() {
    let artifact = artifact_from_source(
        r#"
type User = {
  name: string
  age: int
}
let root() = { <User name="Ada" age=42 /> }
"#,
    );
    let first = emit_program(&artifact, &CodegenOptions::javascript()).expect("first output");
    let second = emit_program(&artifact, &CodegenOptions::javascript()).expect("second output");

    assert_eq!(first.files, second.files);
}

#[test]
fn js_program_module_defaults_and_metadata_are_host_neutral() {
    let artifact = artifact_from_source("let root() = { 1 + 2 }");
    let module = emit_js_program_module(&artifact, &JsProgramModuleOptions::default())
        .expect("program module");

    assert_eq!(module.logical_module_name, DEFAULT_JS_PROGRAM_MODULE_NAME);
    assert_eq!(
        module.runtime_import_specifier,
        DEFAULT_JS_PROGRAM_MODULE_RUNTIME_IMPORT_SPECIFIER
    );
    assert_eq!(module.runtime_abi, NX_JS_RUNTIME_ABI);
    assert_eq!(module.program_fingerprint, artifact.fingerprint);
    assert_eq!(module.function_exports.len(), 1);
    assert_eq!(module.function_exports[0].entrypoint_name, "root");
    assert_eq!(module.function_exports[0].export_name, "root");
    assert!(module.component_exports.is_empty());
    assert!(module.source_text.contains("export function root()"));
    assert!(module
        .source_text
        .contains("export const nxProgramModuleManifest"));
    assert!(module
        .source_text
        .contains("runtimeAbi: \"nx-js-runtime-v1\""));
    assert!(!module.source_text.contains("nx-runtime.js"));
    assert!(!module.source_text.contains("from \"./m"));
}

#[test]
fn js_program_module_uses_configured_runtime_import_specifier() {
    let artifact = artifact_from_source(r#"let root() = { <div class="test" /> }"#);
    let options = JsProgramModuleOptions {
        logical_module_name: "reachme/cache/main".to_string(),
        runtime_import_specifier: "./nx-runtime.js".to_string(),
    };
    let module = emit_js_program_module(&artifact, &options).expect("program module");

    assert_eq!(module.logical_module_name, "reachme/cache/main");
    assert_eq!(module.runtime_import_specifier, "./nx-runtime.js");
    assert!(module
        .source_text
        .contains("import { nxElement } from \"./nx-runtime.js\";"));
    assert!(!module.source_text.contains("export function nxElement"));
}

#[test]
fn js_program_module_rejects_invalid_artifact_diagnostics() {
    let artifact = artifact_from_source(r#"let root(): int = { "not an int" }"#);
    let error = emit_js_program_module(&artifact, &JsProgramModuleOptions::default())
        .expect_err("invalid artifact should fail program-module codegen");

    assert!(error
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity() == Severity::Error));
}

#[test]
fn js_program_module_flattens_cross_module_values_types_unions_and_components() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { answer, add, User, Theme, LoadState, SharedBox } from "../shared/model.nx"
let root() = {
  <SharedBox
    user=<User name="Ada" />
    theme={Theme.dark}
    load=<LoadState.ready count={add(answer(), 1)} />
  />
}"#,
            ),
            (
                "shared/model.nx",
                r#"export let answer(): int = { 42 }
export let bonus: int = 1
export let add(a:int, b:int): int = { a + b }
export type Theme = light | dark
export type User = { name:string score:int = 42 }
export type LoadState = | ready { count:int }
export external component <TextInput value:string />
export component <SharedBox user:User theme:Theme load:LoadState /> = {
  <TextInput value={user.name} />
}"#,
            ),
        ],
        "app/main.nx",
    );
    let options = JsProgramModuleOptions {
        runtime_import_specifier: "./nx-runtime.js".to_string(),
        ..JsProgramModuleOptions::default()
    };
    let module = emit_js_program_module(&artifact, &options).expect("program module");

    assert!(module.source_text.contains("function answer()"));
    assert!(module.source_text.contains("const bonus = 1;"));
    assert!(module.source_text.contains("function add(a, b)"));
    assert!(module.source_text.contains("const Theme = Object.freeze"));
    assert!(module.source_text.contains("export function answer()"));
    assert!(module.source_text.contains("export function add(a, b)"));
    assert!(!module.source_text.contains("export const bonus = 1;"));
    assert!(!module
        .source_text
        .contains("export const Theme = Object.freeze"));
    assert!(module.source_text.contains("export function root()"));
    assert!(module
        .source_text
        .contains("export function SharedBox(props)"));
    assert!(module
        .source_text
        .contains("export const SharedBoxSchema = nxComponentSchema"));
    assert!(!module.source_text.contains("from \"./m"));
    assert!(!module.source_text.contains("from \"../"));

    let output = execute_generated_js_program_module_script(
        &artifact,
        "console.log(JSON.stringify(m.root()));",
    );
    assert_json_values_eq(&output, &interpreter_json_artifact_root(&artifact));
}

#[test]
fn js_program_module_plans_collision_free_names_across_modules() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { value as One.value } from "../one/value.nx"
import { value as Two.value } from "../two/value.nx"
let root(): int = { One.value + Two.value }"#,
            ),
            ("one/value.nx", "export let value: int = 1"),
            ("two/value.nx", "export let value: int = 2"),
        ],
        "app/main.nx",
    );
    let module = emit_js_program_module(
        &artifact,
        &JsProgramModuleOptions {
            runtime_import_specifier: "./nx-runtime.js".to_string(),
            ..JsProgramModuleOptions::default()
        },
    )
    .expect("program module");

    assert!(module.source_text.contains("const value = 1;"));
    assert!(module.source_text.contains("const value_2 = 2;"));
    assert!(!module.source_text.contains("export const value = 1;"));
    assert!(!module.source_text.contains("export const value_2 = 2;"));
    assert!(module.source_text.contains("return (value + value_2);"));
    assert!(!module.source_text.contains(" as m"));

    let output = execute_generated_js_program_module_script(
        &artifact,
        "console.log(JSON.stringify(m.root()));",
    );
    assert_eq!(output, "3");
}

#[test]
fn js_program_module_component_schema_execution_uses_separate_runtime() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string />
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
let root() = { 1 }
"#,
    );
    let module = emit_js_program_module(
        &artifact,
        &JsProgramModuleOptions {
            runtime_import_specifier: "./nx-runtime.js".to_string(),
            ..JsProgramModuleOptions::default()
        },
    )
    .expect("program module");

    let search_box = module
        .component_exports
        .iter()
        .find(|export| export.component_name == "SearchBox")
        .expect("SearchBox component export");
    assert_eq!(search_box.component_export_name, "SearchBox");
    assert_eq!(search_box.schema_export_name, "SearchBoxSchema");
    assert_eq!(
        search_box.initial_state_export_name.as_deref(),
        Some("initialSearchBoxState")
    );
    assert_eq!(
        search_box.render_export_name.as_deref(),
        Some("renderSearchBox")
    );

    let output = execute_generated_js_program_module_script(
        &artifact,
        r#"console.log(JSON.stringify({
  init: m.SearchBoxSchema.initializeJson({}),
  evaluated: m.SearchBoxSchema.evaluateJson({}, { query: "docs" })
}));"#,
    );
    assert_json_values_eq(
        &output,
        r#"{
  "init": {
    "rendered": { "$type": "TextInput", "value": "Find docs" },
    "state": { "query": "Find docs" }
  },
  "evaluated": { "$type": "TextInput", "value": "docs" }
}"#,
    );
}

#[test]
fn js_program_module_cross_module_component_schema_executes_after_flattening() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { TextInput } from "../shared/ui.nx"
component <Host child:TextInput /> = { child }
let root() = { 1 }"#,
            ),
            (
                "shared/ui.nx",
                r#"export external component <TextInput value:string />"#,
            ),
        ],
        "app/main.nx",
    );
    let module = emit_js_program_module(
        &artifact,
        &JsProgramModuleOptions {
            runtime_import_specifier: "./nx-runtime.js".to_string(),
            ..JsProgramModuleOptions::default()
        },
    )
    .expect("program module");

    assert!(
        module
            .source_text
            .find("export const TextInputSchema")
            .expect("TextInput schema")
            < module
                .source_text
                .find("export const HostSchema")
                .expect("Host schema")
    );
    assert!(!module.source_text.contains("from \"./m"));

    let output = execute_generated_js_program_module_script(
        &artifact,
        r#"console.log(JSON.stringify(
  m.HostSchema.evaluateJson({ child: { $type: "TextInput", value: "docs" } })
));"#,
    );
    assert_json_values_eq(&output, r#"{ "$type": "TextInput", "value": "docs" }"#);
}

#[test]
fn js_program_module_output_is_deterministic() {
    let files = [
        (
            "app/main.nx",
            r#"import { SearchBox } from "../shared/ui.nx"
let root() = { <SearchBox /> }"#,
        ),
        (
            "shared/ui.nx",
            r#"export external component <TextInput value:string />
export component <SearchBox placeholder:string = "Find docs" /> = {
  <TextInput value={placeholder} />
}"#,
        ),
    ];
    let first_artifact = artifact_from_workspace(&files, "app/main.nx");
    let second_artifact = artifact_from_workspace(&files, "app/main.nx");
    let options = JsProgramModuleOptions {
        runtime_import_specifier: "./nx-runtime.js".to_string(),
        ..JsProgramModuleOptions::default()
    };
    let first =
        emit_js_program_module(&first_artifact, &options).expect("first JavaScript program module");
    let second = emit_js_program_module(&second_artifact, &options)
        .expect("second JavaScript program module");

    assert_eq!(first, second);
}

#[test]
fn js_program_module_reserves_runtime_helper_and_manifest_names() {
    let runtime_helper_collision = artifact_from_source(
        r#"
let nxElement() = { 1 }
let root() = { <div /> }
"#,
    );
    let options = JsProgramModuleOptions {
        runtime_import_specifier: "./nx-runtime.js".to_string(),
        ..JsProgramModuleOptions::default()
    };
    let runtime_helper_module =
        emit_js_program_module(&runtime_helper_collision, &options).expect("program module");
    assert!(runtime_helper_module
        .source_text
        .contains("import { nxElement } from \"./nx-runtime.js\";"));
    assert!(runtime_helper_module
        .source_text
        .contains("function nxElement_2()"));
    assert!(!runtime_helper_module
        .source_text
        .contains("function nxElement()"));

    let manifest_collision = artifact_from_source(
        r#"
let nxProgramModuleManifest() = { 1 }
let root() = { nxProgramModuleManifest() }
"#,
    );
    let manifest_module =
        emit_js_program_module(&manifest_collision, &options).expect("program module");
    assert!(manifest_module
        .source_text
        .contains("function nxProgramModuleManifest_2()"));
    assert!(manifest_module
        .source_text
        .contains("return nxProgramModuleManifest_2();"));
    assert!(manifest_module
        .source_text
        .contains("export const nxProgramModuleManifest = Object.freeze"));
}

#[test]
fn js_program_module_source_is_host_neutral() {
    let artifact = artifact_from_source(r#"let root() = { <div class="test" /> }"#);
    let module = emit_js_program_module(
        &artifact,
        &JsProgramModuleOptions {
            runtime_import_specifier: "./nx-runtime.js".to_string(),
            ..JsProgramModuleOptions::default()
        },
    )
    .expect("program module");
    let imports = module
        .source_text
        .lines()
        .filter(|line| line.starts_with("import "))
        .collect::<Vec<_>>();

    assert_eq!(
        imports,
        vec!["import { nxElement } from \"./nx-runtime.js\";"]
    );
    assert!(!module.source_text.contains("export default"));
    assert!(!module.source_text.contains("fetch("));
    assert!(!module.source_text.contains("WorkerCode"));
    assert!(!module.source_text.contains("actor("));
    assert!(!module.source_text.contains("setup("));
    assert!(!module.source_text.contains("require("));
    assert!(!module.source_text.contains("from \"node:"));
    assert!(!module.source_text.contains("from \"fs\""));
    assert!(!module.source_text.contains("from \"path\""));
    assert!(!module.source_text.contains("export function nxElement"));
}

#[test]
fn emits_typed_component_functions_state_helpers_and_schema_boundaries() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string />
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
let root() = { 1 }
"#,
    );
    let ts_module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let js_module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    let index = generated_file(&artifact, CodegenTarget::JavaScript, "index.js");

    for module in [&ts_module, &js_module] {
        assert!(module.contains("export function SearchBox("));
        assert!(module.contains("export function initialSearchBoxState("));
        assert!(module.contains("export function renderSearchBox("));
        assert!(module.contains("export const SearchBoxSchema"));
        assert!(!module.contains("export class SearchBox"));
        assert!(!module.contains("static initialize("));
        assert!(!module.contains("static evaluate("));
    }
    assert!(ts_module.contains("export type SearchBoxProps"));
    assert!(ts_module.contains("export type SearchBoxElement"));
    assert!(ts_module.contains("export type SearchBoxState"));
    assert!(ts_module.contains("export type TextInputElement"));
    assert!(!ts_module.contains("SearchBoxOutput"));
    assert!(index
        .contains("export { SearchBox, SearchBoxSchema, initialSearchBoxState, renderSearchBox }"));
}

#[test]
fn emits_component_module_inline_snapshot() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string />
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
let root() = { <SearchBox placeholder="Manual" /> }
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let body = generated_module_body(&module);

    assert!(body.contains("export type TextInputProps = {"));
    assert!(body.contains("export type TextInputElement = {"));
    assert!(body.contains("export function TextInput(props: TextInputProps): TextInputElement"));
    assert!(body.contains("export const TextInputSchema = nxExternalComponentSchema"));
    assert!(body.contains("const resolvedProps = resolveTextInputProps(props);"));
    assert!(body.contains("export type SearchBoxProps = {"));
    assert!(body.contains("export type SearchBoxElement = {"));
    assert!(body.contains("export type SearchBoxState = {"));
    assert!(
        body.contains("export function SearchBox(props: SearchBoxProps = {}): SearchBoxElement")
    );
    assert!(
        body.contains("return { $type: \"SearchBox\", placeholder: resolvedProps.placeholder };")
    );
    assert!(body.contains(
        "export function renderSearchBox(props: SearchBoxResolvedProps, state: SearchBoxState): TextInputElement"
    ));
    assert!(body.contains("export const SearchBoxSchema = nxComponentSchema"));
    assert!(body.contains(
        "export const SearchBoxSchema = nxComponentSchema<SearchBoxProps, SearchBoxState, TextInputElement>"
    ));
    assert!(body.contains(
        "return { rendered: renderSearchBox(resolvedProps, initialState), state: initialState };"
    ));
    assert!(body.contains("const resolvedState = state ?? initialSearchBoxState(resolvedProps);"));
    assert!(body.contains("return TextInput({ value: query });"));
    assert!(body.contains("return SearchBox({ placeholder: \"Manual\" });"));
    assert!(!body.contains("export class SearchBox"));
    assert!(!body.contains("normalizeProps"));
    assert!(!body.contains("SearchBoxOutput"));
    assert!(!body.contains("__props"));
    assert!(!body.contains("__state"));
}

#[test]
fn abstract_components_emit_contract_only_surface() {
    let artifact = artifact_from_source(
        r#"
abstract component <SearchBase placeholder:string />
component <SearchBox extends SearchBase /> = { placeholder }
let root() = { 1 }
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(module.contains("export type SearchBaseProps"));
    assert!(module.contains("type SearchBaseResolvedProps"));
    assert!(module.contains("export function SearchBox"));
    assert!(module.contains("export const SearchBoxSchema"));
    assert!(!module.contains("export function SearchBase"));
    assert!(!module.contains("export class SearchBase"));
    assert!(!module.contains("extends SearchBase"));
    assert!(!module.contains("SearchBaseState"));
}

#[test]
fn generated_javascript_component_descriptors_match_interpreter() {
    let source = r#"
external component <Question label:string />
let root() = { <Question label="Name" /> }
"#;
    let output = execute_generated_javascript_root(source);

    assert_json_values_eq(&output, &interpreter_json_root(source));
}

#[test]
fn generated_component_descriptors_apply_cross_module_inherited_defaults() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { Question } from "../shared/ui.nx"
external component <ShortTextQuestion extends Question placeholder?:string />
let root() = { <ShortTextQuestion /> }"#,
            ),
            (
                "shared/ui.nx",
                r#"export abstract external component <Question label:string = "Untitled" />"#,
            ),
        ],
        "app/main.nx",
    );
    let output = execute_generated_javascript_artifact_root(&artifact, "");

    assert_json_values_eq(
        &output,
        r#"{ "$type": "ShortTextQuestion", "label": "Untitled" }"#,
    );
    assert_json_values_eq(&output, &interpreter_json_artifact_root(&artifact));
}

#[test]
fn generated_component_descriptors_preserve_content() {
    let source = r#"
external component <Panel content body:Element />
let root() = { <Panel><span /></Panel> }
"#;
    let output = execute_generated_javascript_root(source);

    assert_json_values_eq(
        &output,
        r#"{ "$type": "Panel", "body": { "$type": "span" } }"#,
    );
}

#[test]
fn generated_parent_renders_two_external_children_of_same_type() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput id:string label:string value:string = "" />
let textInputs(): TextInput+ = {
  <TextInput id="firstName" label="First name" />
  <TextInput id="lastName" label="Last name" />
}
component <QuestionFlow /> = { textInputs() }
let root() = { 1 }
"#,
    );
    let ts_module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify(m.QuestionFlowSchema.evaluateJson({})));",
    );

    assert!(ts_module.contains("export type TextInputElement"));
    assert!(ts_module.contains("export type QuestionFlowElement"));
    assert!(ts_module.contains(
        "export function QuestionFlow(props: QuestionFlowProps = {}): QuestionFlowElement"
    ));
    assert!(ts_module.contains(
        "function renderQuestionFlow(props: QuestionFlowResolvedProps): readonly TextInputElement[]"
    ));
    assert_json_values_eq(
        &output,
        r#"[
  { "$type": "TextInput", "id": "firstName", "label": "First name", "value": "" },
  { "$type": "TextInput", "id": "lastName", "label": "Last name", "value": "" }
]"#,
    );
}

#[test]
fn generated_schema_boundaries_validate_missing_unknown_defaults_and_state_json() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string = "" />
type User = { name:string role:string = "guest" }
component <ElementHost child:TextInput /> = { child }
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
component <Profile user:User /> = { user }
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
	  externalDefault: m.TextInputSchema.fromJson({}),
  recordDefault: m.ProfileSchema.evaluateJson({ user: { $type: "User", name: "Ada" } }),
  missingProp: m.SearchBoxSchema.tryEvaluateJson({ placeholder: 1 }),
  unknownProp: m.TextInputSchema.tryFromJson({ value: "docs", extra: true }),
  missingElementField: m.ElementHostSchema.tryEvaluateJson({ child: { $type: "TextInput" } }),
  missingState: m.SearchBoxSchema.tryEvaluateJson({}, {})
}));"#,
    );
    let output: Value = serde_json::from_str(&output).expect("schema boundary output");

    assert_eq!(
        output["externalDefault"],
        serde_json::json!({ "$type": "TextInput", "value": "" })
    );
    assert_eq!(
        output["recordDefault"],
        serde_json::json!({ "$type": "User", "name": "Ada", "role": "guest" })
    );
    assert_eq!(output["missingProp"]["ok"], false);
    assert_eq!(
        output["missingProp"]["diagnostics"][0]["code"],
        "invalid-field"
    );
    assert_eq!(output["unknownProp"]["ok"], false);
    assert_eq!(
        output["unknownProp"]["diagnostics"][0]["code"],
        "unknown-field"
    );
    assert_eq!(output["missingElementField"]["ok"], false);
    assert_eq!(
        output["missingElementField"]["diagnostics"][0]["code"],
        "missing-field"
    );
    assert_eq!(output["missingState"]["ok"], false);
    assert_eq!(
        output["missingState"]["diagnostics"][0]["code"],
        "missing-field"
    );
}

#[test]
fn generated_record_schema_defaults_can_reference_previous_fields() {
    let artifact = artifact_from_source(
        r#"
type Pair = { a:int b:int = { a } }
type PairChoice =
  | same { a:int b:int = { a } }
component <Box p:Pair /> = { p }
component <ChoiceBox choice:PairChoice /> = { choice }
let root() = { 1 }
"#,
    );
    let ts_module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    let js_module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  record: m.BoxSchema.evaluateJson({ p: { $type: "Pair", a: 7 } }),
  union: m.ChoiceBoxSchema.evaluateJson({ choice: { $type: "PairChoice.same", a: 3 } })
}));"#,
    );

    assert!(!ts_module.contains("defaultValue: a"));
    assert!(!js_module.contains("defaultValue: a"));
    assert!(ts_module.contains("defaultFactory"));
    assert!(js_module.contains("defaultFactory"));
    assert_json_values_eq(
        &output,
        r#"{
  "record": { "$type": "Pair", "a": 7, "b": 7 },
  "union": { "$type": "PairChoice.same", "a": 3, "b": 3 }
}"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// An update record keeps the key of a field that it clears; a union case named `Update` is not one.
#[test]
fn generated_schemas_keep_what_an_update_record_clears() {
    let artifact = artifact_from_source(
        r#"
type Note = { text?: string n: int = 1 }
type Change =
  | Update { text?: string n: int = 1 }
component <Patch by: Note.Update /> = { by }
component <Changed by: Change /> = { by }
let root() = { <Change.Update /> }
let cleared() = { <Note text={} /> }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  update: m.PatchSchema.evaluateJson({ by: { $type: "Note.Update", text: null } }),
  case: m.ChangedSchema.evaluateJson({ by: { $type: "Change.Update", text: null } }),
  root: m.root()
}));"#,
    );
    assert_json_values_eq(
        &output,
        r#"{
  "update": { "$type": "Note.Update", "text": null },
  "case": { "$type": "Change.Update", "n": 1 },
  "root": { "$type": "Change.Update", "n": 1 }
}"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn generated_javascript_gives_a_json_number_the_width_of_a_float32_prop() {
    let artifact = artifact_from_source(
        r#"
component <Gauge ratio:float32 /> = { ratio * 3 == 0.3 }
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  rounded: m.GaugeSchema.evaluateJson({ ratio: 0.1 }),
  exact: m.GaugeSchema.tryEvaluateJson({ ratio: 16777216 }).ok,
  inexact: m.GaugeSchema.tryEvaluateJson({ ratio: 16777217 }).ok
}));"#,
    );

    // `0.1` is rounded on the way in, and the product on the way out, as the interpreter does.
    assert_json_values_eq(
        &output,
        r#"{ "rounded": true, "exact": true, "inexact": false }"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn generated_cross_module_component_imports_include_element_and_schema_names() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { TextInput } from "../shared/ui.nx"
component <Host child:TextInput /> = { child }
let root() = { <Host child=<TextInput value="docs" /> /> }"#,
            ),
            (
                "shared/ui.nx",
                r#"export external component <TextInput value:string />"#,
            ),
        ],
        "app/main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(module.contains("TextInput as m1_TextInput"));
    assert!(module.contains("TextInputSchema as m1_TextInputSchema"));
    assert!(module.contains("TextInputElement as m1_TextInputElement"));
    assert!(module.contains("child: m1_TextInputElement"));
    assert!(module.contains("m1_TextInputSchema.element"));
}

#[test]
fn generated_component_return_types_follow_normal_child_components() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string />
component <Child /> = { <TextInput value="docs" /> }
component <Parent /> = { <Child /> }
let root() = { 1 }
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(module.contains("export type ChildElement = {"));
    assert!(module.contains("export type ParentElement = {"));
    assert!(module.contains("export function Child(props: ChildProps = {}): ChildElement"));
    assert!(module.contains("function renderChild(props: ChildResolvedProps): TextInputElement"));
    assert!(module.contains("export function Parent(props: ParentProps = {}): ParentElement"));
    assert!(module.contains("function renderParent(props: ParentResolvedProps): ChildElement"));
}

#[test]
fn generated_component_return_types_import_external_element_names() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/main.nx",
                r#"import { TextInput } from "../shared/ui.nx"
component <Host /> = { <TextInput value="docs" /> }
let root() = { <Host /> }"#,
            ),
            (
                "shared/ui.nx",
                r#"export external component <TextInput value:string />"#,
            ),
        ],
        "app/main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(module.contains("TextInputElement as m1_TextInputElement"));
    assert!(module.contains("export type HostElement = {"));
    assert!(module.contains("export function Host(props: HostProps = {}): HostElement"));
    assert!(module.contains("function renderHost(props: HostResolvedProps): m1_TextInputElement"));
}

#[test]
fn generated_component_suffix_names_avoid_source_declaration_collisions() {
    let artifact = artifact_from_source(
        r#"
type SearchBoxProps = { label:string }
type SearchBoxElement = { label:string }
let SearchBoxSchema = { 1 }
external component <SearchBox value:string />
let root() = { 1 }
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(module.contains("export type SearchBoxProps = {"));
    assert!(module.contains("export const SearchBoxSchema: number = 1;"));
    assert!(module.contains("export type SearchBoxProps_2 = {"));
    assert!(module.contains("export type SearchBoxElement_2 = {"));
    assert!(module.contains("export const SearchBoxSchema_2 = nxExternalComponentSchema"));
    assert!(
        module.contains("export function SearchBox(props: SearchBoxProps_2): SearchBoxElement_2")
    );
}

#[test]
fn generated_normal_component_descriptor_matches_interpreter() {
    let source = r#"
component <Child label:string /> = { "rendered child" }
let root() = { <Child label="Name" /> }
"#;
    let output = execute_generated_javascript_root(source);

    assert_json_values_eq(&output, &interpreter_json_root(source));
}

#[test]
fn generated_component_bodies_return_normal_child_descriptors() {
    let artifact = artifact_from_source(
        r#"
component <Child label:string /> = { "rendered child" }
component <Parent /> = { <Child label="Name" /> }
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify(m.ParentSchema.evaluateJson({})));",
    );

    assert_json_values_eq(&output, r#"{ "$type": "Child", "label": "Name" }"#);
}

#[test]
fn generated_component_initialize_and_evaluate_materialize_state() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput value:string />
component <SearchBox placeholder:string = "Find docs" /> = {
  state { query:string = { placeholder } }
  <TextInput value={query} />
}
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  init: m.SearchBoxSchema.initializeJson({}),
  evaluated: m.SearchBoxSchema.evaluateJson({}, { query: "docs" })
}));"#,
    );

    assert_json_values_eq(
        &output,
        r#"{
  "init": {
    "rendered": { "$type": "TextInput", "value": "Find docs" },
    "state": { "query": "Find docs" }
  },
  "evaluated": { "$type": "TextInput", "value": "docs" }
}"#,
    );
}

#[test]
fn generated_component_entry_handles_constant_cases_optional_fields_and_lists() {
    let artifact = artifact_from_source(
        r#"
type Mode = exact | fuzzy
external component <Summary mode:Mode tags:string+ note?:string />
component <SearchBox tags:string+ mode:Mode = { Mode.exact } /> = {
  state {
    query?:string
    tags:string+ = {tags}
    mode:Mode = {mode}
  }
  <Summary mode={mode} tags={tags} note={query} />
}
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  omitted: m.SearchBoxSchema.evaluateJson({ tags: ["nx"] }),
  explicit: m.SearchBoxSchema.evaluateJson(
    { tags: ["nx"], mode: "exact" },
    { query: "docs", tags: ["ui"], mode: "fuzzy" }
  )
}));"#,
    );

    // An empty optional state field reaches the descriptor as an omitted key.
    assert_json_values_eq(
        &output,
        r#"{
  "omitted": { "$type": "Summary", "mode": "exact", "tags": ["nx"] },
  "explicit": { "$type": "Summary", "mode": "fuzzy", "tags": ["ui"], "note": "docs" }
}"#,
    );
}

/// The schema of a `+` prop refuses the host's empty array and `null`, where a `?:T+` prop reads
/// both as the empty value, as every decoder does at a `?` or `*` site, and an empty optional
/// prop is an omitted key.
#[test]
fn generated_schema_boundaries_decode_host_absence_by_occurrence() {
    let artifact = artifact_from_source(
        r#"
external component <Summary items:string+ tags?:string+ subtitle?:string />
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  absent: m.SummarySchema.fromJson({ items: ["a"] }),
  written: m.SummarySchema.fromJson({ items: ["a"], tags: [], subtitle: null }),
  emptyItems: m.SummarySchema.tryFromJson({ items: [] }),
  nullItems: m.SummarySchema.tryFromJson({ items: null })
}));"#,
    );
    let output: Value = serde_json::from_str(&output).expect("schema boundary output");

    assert_eq!(
        output["absent"],
        serde_json::json!({ "$type": "Summary", "items": ["a"] })
    );
    assert_eq!(output["written"], output["absent"]);
    assert_eq!(output["emptyItems"]["ok"], false);
    assert!(
        output["emptyItems"]["diagnostics"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("items")),
        "{output}"
    );
    assert_eq!(output["nullItems"]["ok"], false);
    assert!(
        output["nullItems"]["diagnostics"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("items")),
        "{output}"
    );
}

#[test]
fn generated_component_entry_rejects_invalid_constant_case_host_input() {
    let artifact = artifact_from_source(
        r#"
type Mode = exact | fuzzy
external component <Summary mode:Mode />
component <SearchBox mode:Mode = { Mode.exact } /> = {
  state { mode:Mode = {mode} }
  <Summary mode={mode} />
}
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"console.log(JSON.stringify({
  prop: m.SearchBoxSchema.tryEvaluateJson({ mode: "bogus" }),
  state: m.SearchBoxSchema.tryEvaluateJson({ mode: "exact" }, { mode: "bogus" })
}));"#,
    );
    let output: Value = serde_json::from_str(&output).expect("tryEvaluate output");

    assert_eq!(output["prop"]["ok"], false);
    assert_eq!(output["state"]["ok"], false);
    assert_eq!(output["prop"]["diagnostics"][0]["code"], "invalid-enum");
    assert_eq!(output["state"]["diagnostics"][0]["code"], "invalid-enum");
    assert!(output["prop"]["diagnostics"][0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("SearchBox props.mode")));
    assert!(output["state"]["diagnostics"][0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("SearchBox state.mode")));
}

#[test]
fn generated_component_entry_rejects_invalid_named_host_input_shapes() {
    let artifact = artifact_from_source(
        r#"
type User = { name:string }
type LoadState =
  | ready { label:string }
external component <Question label:string />
component <Host user:User load:LoadState child:Question /> = { "ok" }
let root() = { 1 }
"#,
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const valid = {
  user: { $type: "User", name: "Ada" },
  load: { $type: "LoadState.ready", label: "Ready" },
  child: { $type: "Question", label: "Name" }
};
console.log(JSON.stringify({
  record: m.HostSchema.tryEvaluateJson({ ...valid, user: { $type: "User", name: 1 } }),
  union: m.HostSchema.tryEvaluateJson({ ...valid, load: { $type: "LoadState.missing", label: "Ready" } }),
  component: m.HostSchema.tryEvaluateJson({ ...valid, child: { $type: "Question", label: "Name", extra: "nope" } })
}));"#,
    );
    let output: Value = serde_json::from_str(&output).expect("tryEvaluate output");

    assert_eq!(output["record"]["ok"], false);
    assert_eq!(output["union"]["ok"], false);
    assert_eq!(output["component"]["ok"], false);
    assert_eq!(output["record"]["diagnostics"][0]["code"], "invalid-field");
    assert_eq!(output["union"]["diagnostics"][0]["code"], "invalid-union");
    assert_eq!(
        output["component"]["diagnostics"][0]["code"],
        "unknown-field"
    );
    assert!(output["record"]["diagnostics"][0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("Host props.user.name")));
    assert!(output["union"]["diagnostics"][0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("LoadState.missing")));
    assert!(output["component"]["diagnostics"][0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("unknown field 'extra'")));
}

#[test]
fn generated_function_element_calls_remain_eager() {
    let source = r#"
external component <Question label:string />
let MakeQuestion(label:string) = { <Question label={label} /> }
let root() = { <MakeQuestion label="Name" /> }
"#;
    let output = execute_generated_javascript_root(source);

    assert_json_values_eq(&output, r#"{ "$type": "Question", "label": "Name" }"#);
}

#[test]
fn component_action_handler_bindings_fail_before_emission() {
    let artifact = artifact_from_source(
        r#"
external component <TextInput />
component <SearchBox emits { SearchSubmitted { query:string } } /> = { <TextInput /> }
action DoSearch = { query:string }
let root() = { <SearchBox onSearchSubmitted=<DoSearch query={action.query} /> /> }
"#,
    );
    let error = emit_program(&artifact, &CodegenOptions::javascript()).expect_err("codegen error");

    assert!(error
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity() == Severity::Error
            && diagnostic.code() == Some("codegen-unsupported-construct")
            && diagnostic
                .message()
                .contains("action-handler codegen is not supported")));
}

#[test]
fn action_handler_bindings_in_a_top_level_provide_fail_before_emission() {
    for provide in [
        "provide env.slot = <Field onChanged=<Edited text={action.value} /> />",
        "provide env with { slot=<Field onChanged=<Edited text={action.value} /> /> }",
    ] {
        let artifact = artifact_from_source(&format!(
            r#"
external component <Field emits {{ Changed {{ value:string }} }} />
action Edited = {{ text:string }}
environment slot: Element = <Field />
{provide}
let root() = {{ env.slot }}
"#
        ));
        for options in [CodegenOptions::javascript(), CodegenOptions::typescript()] {
            let error = emit_program(&artifact, &options).expect_err("codegen error");
            assert!(
                error.diagnostics.iter().any(|diagnostic| diagnostic
                    .message()
                    .contains("action-handler codegen is not supported")),
                "{provide}: {error:?}"
            );
        }
    }
}

/// Generated JavaScript and TypeScript for a program whose only difference is how its closed set
/// of constants is declared. The bodies carry the emitted schema; the NX IR half of this guard
/// lives with the IR tests.
fn constant_set_outputs(declaration: &str) -> (String, String) {
    let source = format!(
        r#"{declaration}
export component <Box fit:Fit /> = {{ <div /> }}
let root() = {{ <Box fit=cover /> }}
"#
    );
    let artifact = artifact_from_source(&source);
    let javascript = generated_module_body(&generated_file(
        &artifact,
        CodegenTarget::JavaScript,
        "m0_main.js",
    ))
    .to_string();
    let typescript = generated_module_body(&generated_file(
        &artifact,
        CodegenTarget::TypeScript,
        "m0_main.ts",
    ))
    .to_string();
    (javascript, typescript)
}

/// The optional leading `|` is purely syntactic: both spellings of the same constant union
/// generate identical output.
///
/// This began as the guard that an `enum` and the equivalent `type` generate the same thing —
/// which is what the unification had to establish. With `enum` removed there is one keyword left,
/// so what remains to guard is D2's two case-list spellings.
#[test]
fn both_case_list_spellings_generate_identical_javascript_and_typescript() {
    let (bare_js, bare_ts) = constant_set_outputs("export type Fit = fill | contain | cover");
    let (piped_js, piped_ts) = constant_set_outputs("export type Fit = fill | contain | cover");

    assert_eq!(bare_js, piped_js, "generated JavaScript and its schema");
    assert_eq!(bare_ts, piped_ts, "generated TypeScript and its schema");
}

// ------------------------------------------------------------------------------------------------
// Derived update records
// ------------------------------------------------------------------------------------------------

#[test]
fn generated_javascript_keeps_absent_update_fields_absent() {
    let output = execute_generated_javascript_root(
        r#"
type User = { name:string = "anon" email?:string }
let root() = <User.Update email={} />
"#,
    );

    // A present empty field is `null`, the one place the canonical encoding writes it.
    assert_json_values_eq(&output, r#"{ "$type": "User.Update", "email": null }"#);
}

#[test]
fn generated_javascript_constructs_a_component_state_update_record() {
    let output = execute_generated_javascript_root(
        r#"
component <Counter /> = { state { count:int = 0 label:string = "x" } <Label /> }
let root() = <Counter.State.Update count=1 />
"#,
    );

    assert_json_values_eq(
        &output,
        r#"{ "$type": "Counter.State.Update", "count": 1 }"#,
    );
}

#[test]
fn generated_javascript_constructs_a_component_state_record() {
    let source = r#"
component <Counter /> = { state { count:int = 0 note?:string } <Label /> }
let root() = {apply(<Counter.State count=1 />, <Counter.State.Update count=2 />)}
"#;
    let output = execute_generated_javascript_root(source);
    assert_json_values_eq(&output, r#"{ "$type": "Counter.State", "count": 2 }"#);
    assert_json_values_eq(&output, &interpreter_json_root(source));
}

// ------------------------------------------------------------------------------------------------
// Derived property unions and update intrinsics
// ------------------------------------------------------------------------------------------------

#[test]
fn generated_javascript_serializes_a_property_case_as_its_field_name() {
    let source = r#"
type User = { name:string email?:string }
let root() = <Box key={User.Property.email} />
"#;
    let output = execute_generated_javascript_root(source);
    assert!(output.contains(r#""key":"email""#), "{}", output);
    assert_json_values_eq(&output, &interpreter_json_root(source));
}

#[test]
fn generated_javascript_applies_an_update_through_the_runtime() {
    let source = r#"
type User = { name:string email?:string }
let root() = {apply(<User name="Ada" email="x@y" />, <User.Update email={} />)}
"#;
    let artifact = artifact_from_source(source);
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(module.contains("nxApplyUpdate("), "{}", module);
    assert!(
        module.contains("nxApplyUpdate") && module.contains("./nx-runtime.js"),
        "the operation is reached through the supplied runtime: {}",
        module
    );

    // The cleared field is absent from the result's keys.
    let output = execute_generated_javascript_artifact_root(&artifact, "");
    assert_json_values_eq(&output, r#"{ "$type": "User", "name": "Ada" }"#);
    assert_json_values_eq(&output, &interpreter_json_root(source));
}

#[test]
fn generated_javascript_lists_changed_fields_in_declaration_order() {
    let source = r#"
type User = { name:string email?:string age?:int }
let root() = {changed(<User.Update age={} name="Ada" />)}
"#;
    let output = execute_generated_javascript_root(source);
    assert_json_values_eq(&output, r#"["name", "age"]"#);
    assert_json_values_eq(&output, &interpreter_json_root(source));
}

#[test]
fn generated_javascript_merges_and_diffs_like_the_interpreter() {
    let cases = [
        r#"
type User = { name:string email?:string age?:int }
let root() = {changed(merge(<User.Update age={} />, <User.Update name="Ada" />))}
"#,
        r#"
type Address = { city:string }
type User = { name:string tags:string+ home:Address }
let root() = {diff(<User name="Ada" tags={ "x" "y" } home=<Address city="Paris" /> />, <User name="Ada" tags={ "y" "x" } home=<Address city="Rome" /> />)}
"#,
        r#"
type User = { name:string email?:string }
let root() = {changed(diff(<User name="Ada" email="x@y" />, <User name="Bo" email="x@y" />))}
"#,
        // A field cleared between the two records is a present empty field of the diff.
        r#"
type User = { name:string email?:string }
let root() = {diff(<User name="Ada" email="x@y" />, <User name="Ada" />)}
"#,
        // A merge keeps a present empty field present, so it still clears when applied.
        r#"
type User = { name:string email?:string }
let root() = {apply(<User name="Ada" email="x@y" />, merge(<User.Update name="Bo" />, <User.Update email={} />))}
"#,
    ];
    for source in cases {
        let output = execute_generated_javascript_root(source);
        assert_json_values_eq(&output, &interpreter_json_root(source));
    }
}

/// An intrinsic call nested in an element property still imports its runtime helper.
#[test]
fn generated_javascript_calls_an_intrinsic_inside_an_element_property() {
    let source = r#"
type User = { name:string email?:string age?:int }
let root() = <Box keys={changed(<User.Update age={} name="Ada" />)} />
"#;
    let artifact = artifact_from_source(source);
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    // `nxCleared` writes the update record's present fields, `null` for the cleared one.
    assert!(
        module.contains("import { nxChangedFields, nxCleared, nxElement }"),
        "{}",
        module
    );

    let output = execute_generated_javascript_artifact_root(&artifact, "");
    assert_json_values_eq(&output, r#"{ "$type": "Box", "keys": ["name", "age"] }"#);
    assert_json_values_eq(&output, &interpreter_json_artifact_root(&artifact));
}

/// A property union and an update record reached through a workspace import resolve to the
/// declaring module's declarations, and `changed` carries the target's field order with it.
#[test]
fn generated_javascript_reaches_property_unions_and_intrinsics_across_workspace_modules() {
    let artifact = artifact_from_workspace(
        &[
            (
                "data.nx",
                r#"
export abstract type Named = { name:string }
export type User extends Named = { email?:string age?:int }
"#,
            ),
            (
                "main.nx",
                r#"
import { User } from "./data.nx"
let root() = <Box first={User.Property.name} keys={changed(<User.Update age={} name="Ada" />)} />
"#,
            ),
        ],
        "main.nx",
    );
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m1_main.js");
    assert!(
        module.contains(r#"["name", "email", "age"]"#),
        "the declared field order travels with the call: {}",
        module
    );
    assert!(
        module.contains("import { User_Property as m0_User_Property }"),
        "{}",
        module
    );

    let output = execute_generated_javascript_artifact_root(&artifact, "");
    assert_json_values_eq(
        &output,
        r#"{ "$type": "Box", "first": "name", "keys": ["name", "age"] }"#,
    );
    assert_json_values_eq(&output, &interpreter_json_artifact_root(&artifact));
}

/// Dividing by zero fails on every backend. Generated JavaScript would otherwise return `Infinity`
/// or `NaN`, where the interpreter and the IR runtime raise a run-time error.
#[test]
fn generated_javascript_fails_on_a_division_by_zero_like_the_interpreter() {
    let artifact = artifact_from_source(
        "let intDiv(n:int, m:int) = { n / m }\n\
         let intMod(n:int, m:int) = { n % m }\n\
         let div(x:float64, y:float64) = { x / y }\n\
         let f32Div(a:float32, b:float32) = { a / b }\n\
         let root() = { 1 }",
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"
const out = [];
for (const call of [() => m.intDiv(1, 0), () => m.intMod(1, 0), () => m.div(1.0, 0.0), () => m.f32Div(1.0, 0.0)]) {
  try {
    out.push(call());
  } catch (error) {
    out.push(error.message ?? String(error));
  }
}
console.log(JSON.stringify(out));
"#,
    );
    assert_json_values_eq(
        &output,
        r#"["Division by zero", "Division by zero", "Division by zero", "Division by zero"]"#,
    );
}

/// The JavaScript and TypeScript runtime modules are two hand-maintained copies, and nothing in
/// generated-program execution reaches every branch of their intrinsic helpers. One script run
/// against both pins each helper to the interpreter's answer for the same values — a record
/// missing an optional field, a merged `null`, an order-less `changed` — and fails the moment the
/// copies disagree.
#[test]
fn emitted_runtime_intrinsic_helpers_agree_across_targets() {
    let script = r#"
import * as rt from "./nx-runtime.js";
const user = { $type: "User", name: "Ada", email: "x@y" };
const partial = { $type: "User", name: "Ada" };
const out = [];
out.push(rt.nxApplyUpdate(user, { $type: "User.Update", email: null }));
out.push(rt.nxApplyUpdate(user, { $type: "User.Update", email: [] }));
out.push(rt.nxMergeUpdates({ $type: "User.Update", name: "Ada", email: "x@y" }, { $type: "User.Update", email: null }));
out.push(rt.nxDiffRecords(user, partial));
out.push(rt.nxDiffRecords(partial, user));
out.push(rt.nxDiffRecords(user, { $type: "User", name: "Ada", email: "x@y" }));
out.push(rt.nxChangedFields({ $type: "User.Update", email: null, name: "Ada" }, ["name", "email", "age"]));
try {
  rt.nxChangedFields({ $type: "User.Update", name: "Ada" });
  out.push("no error");
} catch (error) {
  out.push(error instanceof rt.NxRuntimeError ? error.message : String(error));
}
// The presence operators over the one empty representation and its host synonyms.
out.push([rt.nxExists("x"), rt.nxExists([]), rt.nxExists(null), rt.nxExists(undefined), rt.nxExists(["x"])]);
out.push([rt.nxStep([], "name"), rt.nxStep({ name: "Ada" }, "name"), rt.nxStep({ $type: "User" }, "email")]);
let ran = false;
out.push([rt.nxCoalesce("x", () => { ran = true; return "y"; }), ran, rt.nxCoalesce([], () => "y")]);
out.push([rt.nxItems([]), rt.nxItems("x"), rt.nxItems(["x", "y"])]);
out.push([rt.nxOptional("k", []), rt.nxOptional("k", "v"), rt.nxOptional("k", ["v"])]);
out.push([rt.nxCleared([]), rt.nxCleared("v")]);
console.log(JSON.stringify(out));
"#;
    // Applying a present empty field leaves the field absent from the result's keys; a merge and
    // a diff carry it as present and `null`.
    let expected = r#"[
        { "$type": "User", "name": "Ada" },
        { "$type": "User", "name": "Ada" },
        { "$type": "User.Update", "name": "Ada", "email": null },
        { "$type": "User.Update", "email": null },
        { "$type": "User.Update", "email": "x@y" },
        { "$type": "User.Update" },
        ["name", "email"],
        "nxChangedFields needs the update record's declared field order",
        [true, false, false, false, true],
        [[], "Ada", []],
        ["x", false, "y"],
        [[], ["x"], ["x", "y"]],
        [{}, { "k": "v" }, { "k": "v" }],
        [null, "v"]
    ]"#;

    let mut outputs = Vec::new();
    for target in [CodegenTarget::JavaScript, CodegenTarget::TypeScript] {
        let output = execute_script_against_emitted_runtime(target, script);
        assert_json_values_eq(&output, expected);
        outputs.push(output);
    }
    assert_json_values_eq(&outputs[0], &outputs[1]);
}

/// A range loop counts through the `nxRangeMap` helper rather than `Array.from`, because a range is
/// a record and not a JavaScript iterable. The values are the interpreter's.
#[test]
fn generated_code_counts_over_a_range_through_the_runtime_helper() {
    // A `for` over a range may yield nothing, so each is `int*`.
    let source = "let squares(): int* = { for i, n in 0..4 { i * i + n } }\n\
                  let pages(): int* = { for page in 1..=3 { page } }\n\
                  let none(): int* = { for i in 5..2 { i } }\n\
                  let root(): int* = { squares() }";
    let artifact = artifact_from_source(source);

    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    assert!(
        module.contains(
            "nxRangeMap(({ $type: \"Range\" as const, start: 0, end: 4, endInclusive: false }), (i, n) =>"
        ),
        "{module}"
    );
    assert!(
        !module.contains("Array.from({ $type: \"Range\""),
        "a range is not passed to Array.from:\n{module}"
    );
    assert_generated_typescript_artifact_type_checks(&artifact);

    let printed = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify([m.squares(), m.pages(), m.none()]));",
    );
    assert_json_values_eq(&printed, "[[0, 2, 6, 12], [1, 2, 3], []]");

    // The interpreter's answer for the same program, so the two backends are compared rather than
    // each pinned to a literal.
    let EvalResult::Ok(interpreted) = crate::support::eval_program_artifact(&artifact) else {
        panic!("the interpreter should evaluate the program");
    };
    assert_json_values_eq(
        &serde_json::to_string(&interpreted).expect("json"),
        "[0, 2, 6, 12]",
    );
}

#[test]
fn generated_typescript_with_property_references_and_intrinsics_type_checks() {
    let artifact = artifact_from_source(
        r#"
type User = { name:string email?:string age?:int }
let key(): User.Property = {User.Property.email}
let applied(): User = {apply(<User name="Ada" />, <User.Update email={} />)}
let merged(): User.Update = {merge(<User.Update name="Ada" />, <User.Update age=1 />)}
let changedKeys(): User.Property* = {changed(diff(<User name="Ada" />, <User name="Bo" />))}
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    assert!(module.contains("nxChangedFields("), "{}", module);
    assert_generated_typescript_artifact_type_checks(&artifact);
}

// ---------------------------------------------------------------------------------------------
// Component type parameters
// ---------------------------------------------------------------------------------------------

const GENERIC_LAYOUT: &str = "type Contact = { name:string }\n\
    external component <SkiaLayout TItem:type itemsSource?:TItem+ />\n\
    let v = <SkiaLayout TItem=Contact itemsSource={} />\n\
    let root() = { v }";

/// The executable TypeScript carries the parameter where a caller names the instantiation — the
/// `Props` type and the factory — and erases it on the serializable element type.
#[test]
fn generated_typescript_carries_a_type_parameter_generically_and_erases_it_on_the_element() {
    let artifact = artifact_from_source(GENERIC_LAYOUT);
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    // `?:TItem+` is an optional property whose value is an array; its read type `TItem*` is an
    // array that may be empty, so neither side mentions `null`.
    assert!(
        module.contains(
            "type SkiaLayoutProps<TItem = unknown> = {\n  itemsSource?: readonly TItem[];\n};"
        ),
        "{module}"
    );
    assert!(
        module.contains("function SkiaLayout<TItem = unknown>(props: SkiaLayoutProps<TItem> = {}): SkiaLayoutElement {"),
        "{module}"
    );
    assert!(
        module.contains("type SkiaLayoutElement = {\n  readonly $type: \"SkiaLayout\";\n  readonly itemsSource?: readonly unknown[];\n};"),
        "{module}"
    );
    assert!(
        !module
            .lines()
            .any(|line| line.contains("TItem:") || line.contains("TItem?:")),
        "neither type may have a member for the parameter:\n{module}"
    );

    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// A declared generic record is a real generic in the executable TypeScript, and an applied type
/// is its instantiation. Unlike a component, nothing about it is erased here: the record's own
/// values are NX values the generated module builds and reads.
#[test]
fn generated_typescript_emits_a_generic_record_and_its_instantiation() {
    let artifact = artifact_from_source(
        "type Range = { T:type start:T end:T }\n\
         type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }\n\
         let s = <Slider range={<Range T=float64 start={0} end={1} />} />\n\
         let root() = { s }",
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(
        module.contains(
            "type Range<T> = {\n  readonly $type: \"Range\";\n  readonly start: T;\n  readonly end: T;\n};"
        ),
        "{module}"
    );
    assert!(
        module.contains("readonly range: Range<number>;"),
        "{module}"
    );
    assert!(
        module.contains("readonly marks?: readonly Range<number>[];"),
        "{module}"
    );
    assert!(
        !module.lines().any(|line| line.contains("readonly T:")),
        "the record must have no member for its parameter:\n{module}"
    );

    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// A TypeScript caller gets the parameter inferred from the props it passes, and pays nothing at
/// runtime: the factory returns the erased element.
#[test]
fn generated_typescript_infers_a_type_argument_from_the_factory_call() {
    let artifact = artifact_from_source(GENERIC_LAYOUT);
    let output = emit_program(&artifact, &CodegenOptions::typescript()).expect("ts output");
    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    for file in output.files {
        fs::write(dir.path().join(file.relative_path), file.content).expect("generated file");
    }
    fs::write(
        dir.path().join("usage.ts"),
        r#"import { SkiaLayout, type SkiaLayoutProps } from "./m0_main.js";

const props: SkiaLayoutProps<{ name: string }> = { itemsSource: [{ name: "a" }] };
const typed = SkiaLayout(props);
const inferred = SkiaLayout({ itemsSource: [{ name: "a" }] });
const bare = SkiaLayout({});
const erasedProps: SkiaLayoutProps = { itemsSource: [1, "two"] };
const types: ["SkiaLayout", "SkiaLayout", "SkiaLayout"] = [typed.$type, inferred.$type, bare.$type];
const items: readonly unknown[] = inferred.itemsSource ?? [];
// A wrong item type does not fit the named instantiation.
// @ts-expect-error
const mismatched: SkiaLayoutProps<{ name: string }> = { itemsSource: [1] };
export { types, items, erasedProps, mismatched };
"#,
    )
    .expect("usage file");

    let output = tsc_command()
        .current_dir(dir.path())
        .args([
            "--noEmit",
            "--module",
            "NodeNext",
            "--moduleResolution",
            "NodeNext",
            "--target",
            "ES2020",
            "--strict",
            "usage.ts",
        ])
        .output()
        .expect("tsc execution");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let rendered = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify([m.SkiaLayout({}).$type, m.root()]));",
    );
    assert_json_values_eq(&rendered, r#"["SkiaLayout", { "$type": "SkiaLayout" }]"#);
}

const GENERIC_STATEFUL_LIST: &str = "external component <Label text?:string />\n\
    component <List TItem:type items?:TItem+ /> = { state { sel?:TItem } <Label /> }\n";

/// State is a snapshot the host holds as data, and its instantiation was fixed at an NX use site
/// the host never sees, so the state type erases the parameter the way the element type does.
#[test]
fn generated_typescript_erases_a_type_parameter_on_the_state_type() {
    let artifact = artifact_from_source(&format!(
        "{GENERIC_STATEFUL_LIST}let root() = {{ <List items={{}} /> }}"
    ));
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(
        module.contains("type ListState = {\n  readonly sel?: unknown;\n};"),
        "{module}"
    );
    assert!(
        !module
            .lines()
            .any(|line| line.contains("TItem:") || line.contains("TItem?:")),
        "no type may have a member for the parameter:\n{module}"
    );

    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// The update record copies the state annotations, and outside the component the parameter is not
/// a type, so the record erases it to the top type in every target rather than failing to build.
#[test]
fn an_update_record_of_a_generic_component_erases_the_parameter() {
    let artifact = artifact_from_source(&format!(
        "{GENERIC_STATEFUL_LIST}let u = <List.State.Update sel={{}} />\nlet root() = {{ u }}"
    ));
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");

    assert!(
        module.contains(
            "type List_State_Update = {\n  readonly $type: \"List.State.Update\";\n  readonly sel?: object | null;\n};"
        ),
        "{module}"
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// An optional prop's key present with no value, present with `null`, or present with an empty
/// array resolves to the empty value, the same as an absent key, and the descriptor carries no key
/// for it. The rule is the resolver's, not a generic component's, so it is pinned on an ordinary
/// component.
#[test]
fn an_optional_prop_present_with_no_value_resolves_to_the_empty_value() {
    let artifact =
        artifact_from_source("external component <Box label?:string />\nlet root() = { <Box /> }");
    let rendered = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify([m.Box({ label: undefined }), m.Box({ label: null }), m.Box({ label: [] }), m.Box({}), m.root()]));",
    );
    assert_json_values_eq(
        &rendered,
        r#"[{ "$type": "Box" }, { "$type": "Box" }, { "$type": "Box" }, { "$type": "Box" }, { "$type": "Box" }]"#,
    );
    assert_json_values_eq(
        &execute_generated_javascript_artifact_root(&artifact, ""),
        &interpreter_json_artifact_root(&artifact),
    );
}

// ------------------------------------------------------------------------------------------------
// Presence operators
// ------------------------------------------------------------------------------------------------

/// The presence test, the step, the fallback and the `{}` pattern evaluate in generated JavaScript
/// to what the interpreter evaluates them to, over the one empty representation.
#[test]
fn generated_javascript_evaluates_the_presence_operators_like_the_interpreter() {
    let cases = [
        (
            r#"type Person = { name:string }
type Book = { title:string author?:Person }
let root() = { <Box has={<Book title="A" />.author?} /> }"#,
            r#"{ "$type": "Box", "has": false }"#,
        ),
        (
            r#"type Person = { name:string }
type Book = { title:string author?:Person }
let root() = { <Box has={<Book title="A" author=<Person name="Ada" /> />.author?} /> }"#,
            r#"{ "$type": "Box", "has": true }"#,
        ),
        (
            r#"type Person = { name:string }
type Book = { author?:Person }
let root() = { <Box name={<Book />.author?.name ?? "anonymous"} /> }"#,
            r#"{ "$type": "Box", "name": "anonymous" }"#,
        ),
        (
            r#"type Person = { name:string }
type Book = { author?:Person }
let root() = { <Box name={<Book author=<Person name="Ada" /> />.author?.name ?? "anonymous"} /> }"#,
            r#"{ "$type": "Box", "name": "Ada" }"#,
        ),
        // A `?:T+` field reads as `T*`: empty when omitted, the array when written.
        (
            r#"type Book = { tags?:string+ }
let root() = { <Box none={<Book />.tags?} some={<Book tags={"x" "y"} />.tags?} /> }"#,
            r#"{ "$type": "Box", "none": false, "some": true }"#,
        ),
        // `??` binds above arithmetic.
        (
            r#"let f(o?:int): int = { 10 + o ?? 5 }
let root() = { f({}) + f(1) }"#,
            "26",
        ),
    ];
    // The `{}` match pattern has no case here: executable source codegen does not support match
    // expressions, so the conformance corpus covers it through the IR runtime instead.
    for (source, expected) in cases {
        let output = execute_generated_javascript_root(source);
        assert_json_values_eq(&output, expected);
        assert_json_values_eq(&output, &interpreter_json_root(source));
    }
}

/// The fallback runs only when the left operand is empty.
#[test]
fn generated_javascript_evaluates_the_fallback_lazily() {
    let artifact = artifact_from_source(
        "let fail(): int = { 1 / 0 }\n\
         let f(o?:int): int = { o ?? fail() }\n\
         let root() = { f(1) }",
    );
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(
        module.contains("nxCoalesce(o, () => fail())"),
        "the fallback is a thunk: {module}"
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const out = [m.root()];
try {
  out.push(m.f([]));
} catch (error) {
  out.push(error.message ?? String(error));
}
console.log(JSON.stringify(out));"#,
    );
    assert_json_values_eq(&output, r#"[1, "Division by zero"]"#);
    assert_json_values_eq(
        &execute_generated_javascript_artifact_root(&artifact, ""),
        &interpreter_json_artifact_root(&artifact),
    );
}

/// `==` compares by value in every engine: two empty optionals are equal, records compare by
/// their fields, and a sequence by its items.
#[test]
fn generated_javascript_equality_is_structural_like_the_interpreter() {
    let prelude = "type P = { name:string nick?:string }\n\
         let same(a:P, b:P) = { a.nick == b.nick }\n";
    let cases = [
        (
            "let root() = { same(<P name=\"x\" />, <P name=\"y\" />) }",
            "true",
        ),
        (
            "let root() = { same(<P name=\"x\" nick=\"n\" />, <P name=\"y\" />) }",
            "false",
        ),
        (
            "let root() = { <P name=\"x\" nick=\"n\" /> == <P name=\"x\" nick=\"n\" /> }",
            "true",
        ),
        (
            "let root() = { <P name=\"x\" /> != <P name=\"y\" /> }",
            "true",
        ),
        (
            "let xs:int+ = { 1 2 }\nlet ys:int+ = { 1 2 }\nlet root() = { xs == ys }",
            "true",
        ),
    ];
    for (body, expected) in cases {
        let source = format!("{prelude}{body}");
        let output = execute_generated_javascript_root(&source);
        assert_json_values_eq(&output, expected);
        assert_json_values_eq(&output, &interpreter_json_root(&source));
    }

    // Two exactly-one primitives still compare with `===`.
    let artifact =
        artifact_from_source("let f(a:int, b:int) = { a == b }\nlet root() = { f(1, 1) }");
    let module = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js");
    assert!(module.contains("(a === b)"), "{module}");
    assert!(!module.contains("nxValuesEqual"), "{module}");
}

/// The runtime's equality treats every value as a sequence: an item equals a one-element array
/// holding an equal item, and every spelling of the empty value is the one empty.
#[test]
fn emitted_runtime_equality_treats_an_item_as_a_sequence_of_one() {
    for target in [CodegenTarget::JavaScript, CodegenTarget::TypeScript] {
        let output = execute_script_against_emitted_runtime(
            target,
            "import { nxValuesEqual as eq } from './nx-runtime.js';\n\
             console.log(JSON.stringify([eq(1, [1]), eq([1], 1), eq(1, [1, 1]), eq([], null), \
             eq(undefined, []), eq([], [[]]), eq({ $type: 'P', a: 1 }, { $type: 'P', a: [1] }), \
             eq({ $type: 'P' }, { $type: 'P', a: 1 })]));",
        );
        assert_json_values_eq(
            &output,
            "[true, true, false, true, true, false, true, false]",
        );
    }
}

/// An occurrence decision reads the alias-resolved type, so `type Ints = int+` lifts exactly as
/// `int+` does, and a call argument and a `??` fallback are lifted to the sequence their site
/// binds.
#[test]
fn generated_javascript_lifts_through_aliases_arguments_and_fallbacks() {
    let prelude = "type Ints = int+\n\
         type R = { xs:Ints }\n\
         type O = { xs?:Ints }\n\
         type Item = { n:int }\n\
         type Items = Item+\n\
         type Box = { content items:Items }\n\
         external component <Ext xs?:Ints />\n\
         let f(xs?:int+) = { xs ?? 5 }\n\
         let p(xs:int+) = { xs }\n\
         type S = { xs:int+ }\n\
         let k(xs?:int+) = <S xs={xs ?? 5} />\n";
    for body in [
        "let root() = <R xs={3} />",
        "let root() = <O xs={3} />",
        "let root() = <Box><Item n=1 /></Box>",
        "let root() = <Ext xs={3} />",
        "let root() = { f(3) }",
        "let root() = { f({}) }",
        "let root() = { p(5) }",
        "let root() = { k({}) }",
    ] {
        let source = format!("{prelude}{body}");
        assert_json_values_eq(
            &execute_generated_javascript_root(&source),
            &interpreter_json_root(&source),
        );
    }
}

/// A `for` over an optional yields its body's value unchanged, so an item stays an item in
/// generated JavaScript exactly as in the interpreter, and an empty optional yields `{}`.
#[test]
fn generated_javascript_for_over_an_optional_yields_its_item() {
    let prelude = "type Person = { name:string }\n\
         let name(p?:Person) = { for x in p { x.name } }\n\
         let names(ps:Person+) = { for x in ps { x.name } }\n";
    for body in [
        "let root() = { name(<Person name=\"Ada\" />) }",
        "let root() = { name({}) }",
        "let root() = { name(<Person name=\"Ada\" />) == \"Ada\" }",
        "let root() = { names(<Person name=\"Ada\" />) }",
    ] {
        let source = format!("{prelude}{body}");
        assert_json_values_eq(
            &execute_generated_javascript_root(&source),
            &interpreter_json_root(&source),
        );
    }
}

/// A record reached through a component's props is validated at each field's read type, so an
/// optional `+` field admits `[]` and `null`, and either is dropped as an empty optional field is.
#[test]
fn generated_record_schemas_validate_optional_fields_at_the_read_type() {
    let artifact = artifact_from_source(
        "type Book = { title:string tags?:string+ sub?:string }\n\
         external component <Ext b:Book />\n\
         component <Show book:Book /> = { <Ext b={book} /> }\n\
         let root() = { <Show book={<Book title=\"x\" />} /> }",
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const out = [];
for (const book of [
  { $type: "Book", title: "x", tags: [] },
  { $type: "Book", title: "x", sub: null },
  { $type: "Book", title: "x", tags: "a" },
]) {
  out.push(m.ShowSchema.initializeJson({ book }).rendered);
}
console.log(JSON.stringify(out));"#,
    );
    assert_json_values_eq(
        &output,
        r#"[
          { "$type": "Ext", "b": { "$type": "Book", "title": "x" } },
          { "$type": "Ext", "b": { "$type": "Book", "title": "x" } },
          { "$type": "Ext", "b": { "$type": "Book", "title": "x", "tags": ["a"] } }
        ]"#,
    );
}

/// An empty optional state field is an omitted key in generated code, as it is in the IR runtime,
/// and reads as the empty value in the render.
#[test]
fn generated_initial_state_omits_an_empty_optional_field() {
    let artifact = artifact_from_source(
        "external component <Ext label?:string />\n\
         component <Card title?:string /> = { state { sel?:string tags?:string+ n:int = 1 } \
         <Ext label={sel ?? title} /> }\n\
         let root() = { <Card /> }",
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const a = m.CardSchema.initializeJson({ title: "t" });
const b = m.CardSchema.evaluateJson({}, { n: 2, sel: "s" });
console.log(JSON.stringify([a.state, a.rendered, b]));"#,
    );
    assert_json_values_eq(
        &output,
        r#"[{ "n": 1 }, { "$type": "Ext", "label": "t" }, { "$type": "Ext", "label": "s" }]"#,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// Loops, `??` and `?.` type-check under `--strict`: the runtime helpers carry the item and member
/// types through rather than widening them to `NxValue`.
#[test]
fn generated_typescript_type_checks_loops_and_occurrence_operators() {
    let artifact = artifact_from_source(
        "let inc(xs:int+): int+ = { for x in xs { x + 1 } }\n\
         type P = { nick?:string }\n\
         let n(p:P): string = { p.nick ?? \"none\" }\n\
         let s(p?:P): string? = { p?.nick }\n\
         let m(p?:P): string = { p?.nick ?? \"d\" }\n\
         let e(a:P, b:P): boolean = { a.nick == b.nick }\n\
         let root() = { inc(1) }",
    );
    assert_generated_typescript_artifact_type_checks(&artifact);

    // `?.` into a `*` member, a `for` over an optional member, chained fallbacks, an optional
    // member read into an optional field, and a conditional record at a `?` and a `*` site.
    let artifact = artifact_from_source(
        "type Person = { name:string nick?:string tags?:string+ }\n\
         type Book = { title:string author?:Person subtitle?:string }\n\
         type Item = { n:int }\n\
         type Opt = { content one?:Item }\n\
         type Star = { content items?:Item+ }\n\
         let bk() = <Book title=\"T\" author={<Person name=\"Ada\" />} />\n\
         let tags(): string* = { bk().author?.tags }\n\
         let authorName(): string? = { for t in bk().author { t.name } }\n\
         let subtitle(): string = { bk().subtitle ?? bk().subtitle ?? \"x\" }\n\
         let copied(): Person = <Person name=\"A\" nick={bk().subtitle} />\n\
         let one(c:boolean): Opt = <Opt>{if c { <Item n=1 /> }}</Opt>\n\
         let star(c:boolean): Star = <Star>{if c { <Item n=1 /> }}</Star>\n\
         let root() = { tags() }",
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
    assert_json_values_eq(
        &execute_generated_javascript_artifact_script(
            &artifact,
            "console.log(JSON.stringify([m.tags(), m.authorName(), m.subtitle(), m.copied(), \
             m.one(true), m.one(false), m.star(true), m.star(false)]));",
        ),
        r#"[[], "Ada", "x", { "$type": "Person", "name": "A" },
            { "$type": "Opt", "one": { "$type": "Item", "n": 1 } }, { "$type": "Opt" },
            { "$type": "Star", "items": [{ "$type": "Item", "n": 1 }] }, { "$type": "Star" }]"#,
    );
}

/// An element call may leave out an optional parameter, which binds the empty value.
#[test]
fn generated_javascript_element_call_omits_an_optional_parameter() {
    let prelude = "let <Row Item:string Note?:string />: string = { Item + (Note ?? \"-none\") }\n";
    for body in [
        "let root() = { <Row Item=\"x\" /> }",
        "let root() = { <Row Item=\"x\" Note=\"y\" /> }",
    ] {
        let source = format!("{prelude}{body}");
        assert_json_values_eq(
            &execute_generated_javascript_root(&source),
            &interpreter_json_root(&source),
        );
    }
}

/// A match whose arms test only union cases, as `@nx/design`'s mode-dependent defaults do, is
/// emitted, agrees with the interpreter, and type-checks as TypeScript.
#[test]
fn generated_code_supports_a_match_on_union_cases() {
    let source = "type Mode = light | dark | dim\n\
         let name(m:Mode) = { if m is { light => \"day\" dark, dim => \"night\" } }\n\
         let fallback(m:Mode) = { if m is { light => 1 else => 2 } }\n\
         let root() = { name(Mode.light) + name(Mode.dim) + fallback(Mode.dark) }";
    assert_json_values_eq(
        &execute_generated_javascript_root(source),
        &interpreter_json_root(source),
    );
    assert_generated_typescript_artifact_type_checks(&artifact_from_source(source));
}

/// A program that reads `@nx/design` tokens generates JavaScript that follows the mode. Its
/// TypeScript does not type-check yet: a `Color` there is `@nx/color`'s, which the file does not
/// import (`specs/env-future.md`, "Design Tokens").
#[test]
fn generated_javascript_reads_design_tokens_in_both_modes() {
    let source = "import \"@nx/design\"\n\
         let accent() = { env.color.accent }\n\
         let root() = { <Pair light={accent()} dark={provide env.colorMode=dark { accent() }} gap={env.space.md} /> }\n\
         type Pair = { light: Color dark: Color gap: Spacing }";
    assert_json_values_eq(
        &execute_generated_javascript_root(source),
        &interpreter_json_root(source),
    );
}

/// Executable source codegen supports only matches on union cases, so a `{}` pattern is refused
/// with a diagnostic rather than emitted; the IR runtime evaluates it.
#[test]
fn generated_javascript_refuses_a_match_on_the_empty_pattern() {
    let error = emit_program(
        &artifact_from_source(
            "type Person = { name:string }\n\
             type Book = { author?:Person }\n\
             let root() = { if <Book />.author is { {} => \"anonymous\" else => \"named\" } }",
        ),
        &CodegenOptions::javascript(),
    )
    .expect_err("a match is refused");
    assert!(
        error.diagnostics.iter().any(|diagnostic| diagnostic
            .message()
            .contains("not supported by executable source codegen")),
        "{:?}",
        error.diagnostics
    );
}

/// Generated TypeScript for a function reference site type-checks whatever function is bound
/// there: a paren function of one or of several parameters, an element function, and one whose
/// result NX admits by the one-level lift or under `object*`.
#[test]
fn generated_typescript_for_function_reference_sites_type_checks() {
    let source = "type Args = { q:string }\n\
         type AnyFn = <function ... />: object*\n\
         type Tool = { fn: <function ... />: object* build: <function ... />: Args }\n\
         type Kit = { all:AnyFn+ many: <function ... />: string* }\n\
         let double(n:int): int = {n * 2}\n\
         let add(a:int, b:int): int = {a + b}\n\
         let greet(name:string, loud?:boolean): string = {name}\n\
         let <Row Item:object Index:int />: string = \"r\"\n\
         let makeArgs(q:string): Args = <Args q={q} />\n\
         let pass(f:AnyFn): AnyFn = {f}\n\
         let same(f:AnyFn, g:AnyFn): boolean = {f == g}\n\
         let tool() = <Tool fn={double} build={makeArgs} />\n\
         let kit() = <Kit all={double add Row} many={greet} />\n\
         let root() = <Tool fn={pass(add)} build={makeArgs} />\n";
    let artifact = artifact_from_source(source);
    let output = emit_program(&artifact, &CodegenOptions::typescript()).expect("ts output");
    let text: String = output
        .files
        .iter()
        .map(|file| file.content.as_str())
        .collect();
    assert!(text.contains("(...args: never[]) => unknown"), "{text}");
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn a_record_with_a_property_list_condition_keeps_the_active_binding() {
    let artifact = artifact_from_source(
        r#"
type Theme = { accent:string muted?:string }
let flag = true
let root() = { <Theme accent="c" if flag { muted="d" } /> }
"#,
    );
    assert_json_values_eq(
        &execute_generated_javascript_artifact_root(&artifact, ""),
        r#"{"$type":"Theme","accent":"c","muted":"d"}"#,
    );
}

#[test]
fn standard_math_codegen_keeps_authored_same_named_functions() {
    assert_eq!(
        execute_generated_javascript_root(
            r#"import "@nx/math" as math
let cos(x:float64):float64 = { x + 10.0 }
let root():float64 = { cos(2.0) + math.cos(0.0) }
"#
        ),
        "13"
    );
}

#[test]
fn color_transport_typescript_exports_numerical_records_and_typechecks() {
    let artifact = artifact_from_source(
        r##"import "@nx/color" as c
export type Brand = { accent:c.Color }
let root() = <Brand accent=#1234/>
"##,
    );
    let output = emit_program(&artifact, &CodegenOptions::typescript()).expect("color TS");
    let declarations = output
        .files
        .iter()
        .map(|file| file.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        declarations.contains("interface Color") || declarations.contains("type Color"),
        "canonical exported Color: {declarations}"
    );
    assert!(declarations.contains("r: number"), "numeric color channel");
    assert!(
        declarations.contains("a?: number") || declarations.contains("a: number"),
        "numeric alpha"
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// Generated JavaScript checks a value bound to a constrained site as the IR runtimes do, and both
/// targets type-check.
#[test]
fn generated_javascript_checks_a_value_constraint() {
    let artifact = artifact_from_source(
        "type Unit = float64 where >= 0.0 && < 1.0\n\
         let fade(amount: Unit) = { amount }\n\
         let twice(x: float64) = { fade(x * 2.0) }\n\
         let root(x: float64) = { twice(x) }\n",
    );
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify(m.root(0.25))); \
         for (const x of [0.5, NaN]) { \
           try { m.root(x); console.log(\"passed\"); } \
           catch (error) { console.log(String(error.message ?? error)); } \
         }",
    );
    let lines = output.lines().collect::<Vec<_>>();
    assert_eq!(lines[0], "0.5", "{output}");
    for line in &lines[1..] {
        assert!(
            line.contains("amount") && !line.contains("passed"),
            "{output}"
        );
    }
    assert_generated_typescript_artifact_type_checks(&artifact);
}

fn runtime_helper_source(target: CodegenTarget) -> String {
    generated_file(
        &artifact_from_source(""),
        target,
        &format!("nx-runtime.{}", target.extension()),
    )
}

#[test]
fn conditional_properties_preserve_values_across_executable_backends() {
    let source = r#"
        type User = { name:string = "Default" note?:string }
        type State = ready | failed { message:string }
        type Result = | ok { value:int }
        external component <Card title:string things:int+ />
        let greet(name:string = "Default"): string = { name }
        let state:State = <State.failed message="offline" />
        let root(): object = {
            <results
                intrinsic=<button before=1 if true { label="Save" } else { label={1 / 0} }
                    if { true => tone="first" true => tone={1 / 0} } after=2 />
                record=<User if false { name="ignored" } if true { note={} } />
                union=<Result.ok if true { value=7 } else { value={1 / 0} } />
                card=<Card if true { title="Hello" things=1 } else { title="Other" things=2 } />
                greeting={<greet if false { name="ignored" } />}
                nested=<notice if true { if state is {
                    State.failed => label={state.message}
                    else => label="ready"
                } } />
            />
        }
    "#;
    let expected = serde_json::json!({
        "$type":"results",
        "intrinsic":{"$type":"button","before":1,"label":"Save","tone":"first","after":2},
        "record":{"$type":"User","name":"Default"},
        "union":{"$type":"Result.ok","value":7},
        "card":{"$type":"Card","title":"Hello","things":[1]},
        "greeting":"Default",
        "nested":{"$type":"notice","label":"offline"}
    });
    let artifact = artifact_from_source(source);
    assert_json_values_eq(
        &interpreter_json_artifact_root(&artifact),
        &expected.to_string(),
    );
    assert_json_values_eq(
        &execute_generated_javascript_artifact_root(&artifact, ""),
        &expected.to_string(),
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn conditional_property_images_and_source_grow_linearly() {
    fn sizes(count: usize, shape: &str) -> (usize, usize) {
        let entries = match shape {
            "nested" => (0..count).fold(String::new(), |nested, index| {
                format!("if true {{ p{index}=1 {nested} }} else {{ p{index}=2 }}")
            }),
            "condition-list" => (0..count)
                .map(|index| format!("if {{ true => p{index}=1 else => p{index}=2 }}"))
                .collect::<Vec<_>>()
                .join(" "),
            _ => (0..count)
                .map(|index| format!("if true {{ p{index}=1 }} else {{ p{index}=2 }}"))
                .collect::<Vec<_>>()
                .join(" "),
        };
        let artifact = artifact_from_source(&format!("let root() = <box {entries} />"));
        let output =
            nx_codegen::emit_nx_ir(&artifact, &nx_codegen::NxIrEmitOptions::default()).expect("ir");
        let image_size = output.iter().map(|file| file.bytes.len()).sum();
        let source_size = generated_file(&artifact, CodegenTarget::JavaScript, "m0_main.js").len();
        (image_size, source_size)
    }
    for shape in ["independent", "nested", "condition-list"] {
        let small = sizes(4, shape);
        let medium = sizes(8, shape);
        let large = sizes(12, shape);
        // Compare equal-sized increments so fixed module overhead cannot mask expansion.
        // A few bytes of tolerance allow decimal indices and offsets to gain a digit.
        assert!(
            large.0 - medium.0 <= medium.0 - small.0 + 64,
            "{shape} IR growth is not linear: {small:?}, {medium:?}, {large:?}"
        );
        assert!(
            large.1 - medium.1 <= medium.1 - small.1 + 64,
            "{shape} source growth is not linear: {small:?}, {medium:?}, {large:?}"
        );
    }
}

#[test]
fn record_call_diagnostics_use_semantic_targets_and_caller_locations() {
    for target in ["User", "Alias", "Model.User"] {
        for arguments in ["", "1"] {
            let source = format!("import {{ User, User as Model.User }} from \"./model.nx\"\ntype Alias = User\nlet root() = {{ {target}({arguments}) }}");
            let workspace = NxWorkspace::new(vec![
                NxWorkspaceModule::from_source("main.nx", source.as_str()).unwrap(),
                NxWorkspaceModule::from_source("model.nx", "abstract type Base = { age:int = 30 }\nexport type User extends Base = { name:string = \"Bob\" }").unwrap(),
            ]).unwrap();
            let errors = build_workspace_program_artifact(
                &workspace,
                "main.nx",
                &ProgramBuildContext::empty(),
            )
            .expect_err("record call rejected");
            assert_eq!(errors.len(), 1, "{target}: {errors:?}");
            assert_eq!(
                errors[0].code.as_deref(),
                Some("record-construction-requires-element")
            );
            assert_eq!(errors[0].labels[0].file, "main.nx");
            assert_eq!(
                &source[errors[0].labels[0].span.start_byte as usize
                    ..errors[0].labels[0].span.end_byte as usize],
                format!("{target}({arguments})")
            );
        }
    }
}

#[test]
fn conditional_properties_evaluate_once_in_authored_order_for_each_target() {
    let source = r#"
        type Data = { z:int a:int y:int }
        type Choice = | item { z:int a:int y:int }
        external component <Card z:int a:int y:int />
        let mark(n:int): int = { n }
        let guard(n:int): boolean = { mark(n) > 0 }
        let target(z:int, a:int, y:int): int = { z + a + y }
        let makeIntrinsic(): object = <box z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeRecord(): Data = <Data z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeUnion(): Choice = <Choice.item z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeComponent() = <Card z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeFunction(): int = <target z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeUpdate() = <Data.Update z={mark(1)} if guard(2) { a={mark(3)} } else { a=0 } y={mark(4)} />
        let makeDirectUpdate() = <Data.Update z={mark(1)} a={mark(2)} y={mark(3)} />
        let root() = { 0 }
    "#;
    let artifact = artifact_from_source(source);
    let output = execute_generated_javascript_with_transform(
        &artifact,
        r#"
const events = [];
for (const name of ["makeIntrinsic", "makeRecord", "makeUnion", "makeComponent", "makeFunction", "makeUpdate", "makeDirectUpdate"]) {
  globalThis.__nx_events = [];
  m[name]();
  events.push(globalThis.__nx_events);
}
console.log(JSON.stringify(events));
"#,
        |source| {
            source.replace(
                "export function mark(n) {",
                "export function mark(n) { globalThis.__nx_events.push(n);",
            )
        },
    );
    assert_json_values_eq(
        &output,
        "[[1,2,3,4],[1,2,3,4],[1,2,3,4],[1,2,3,4],[1,2,3,4],[1,2,3,4],[1,2,3]]",
    );
}

#[test]
fn conditional_record_defaults_read_selected_previous_fields_and_preserve_user_names() {
    let source = r#"
        type Pair = { a:int = 2 b:int = { a + 1 } }
        let make(__nx_input:int, __nx_match:int): Pair = {
            <Pair if __nx_match > 0 { a={__nx_input} } />
        }
        let root() = { make(7, 1) }
    "#;
    let artifact = artifact_from_source(source);
    let expected = r#"{"$type":"Pair","a":7,"b":8}"#;
    assert_json_values_eq(&interpreter_json_artifact_root(&artifact), expected);
    assert_json_values_eq(
        &execute_generated_javascript_artifact_root(&artifact, ""),
        expected,
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

#[test]
fn conditional_properties_preserve_updates_numeric_matches_and_content() {
    let declarations = r#"
        type User = { note?: string }
        let patch(active: boolean) = <User.Update if active { note={} } />
        let numeric(n: int): object = <box if n is { > 1 => value="large" else => value="small" } />
        let content(active: boolean): object = <box if active { tone="warm" }><child /></box>
    "#;
    let cases = [
        (
            "patch(true)",
            serde_json::json!({ "$type": "User.Update", "note": null }),
        ),
        (
            "patch(false)",
            serde_json::json!({ "$type": "User.Update" }),
        ),
        (
            "numeric(0)",
            serde_json::json!({ "$type": "box", "value": "small" }),
        ),
        (
            "numeric(2)",
            serde_json::json!({ "$type": "box", "value": "large" }),
        ),
        (
            "content(true)",
            serde_json::json!({
                "$type": "box", "tone": "warm", "content": { "$type": "child" }
            }),
        ),
        (
            "content(false)",
            serde_json::json!({
                "$type": "box", "content": { "$type": "child" }
            }),
        ),
    ];
    for (call, expected) in cases {
        let artifact = artifact_from_source(&format!(
            "{declarations}\nlet root(): object = {{ {call} }}"
        ));
        assert_json_values_eq(
            &interpreter_json_artifact_root(&artifact),
            &expected.to_string(),
        );
        assert_json_values_eq(
            &execute_generated_javascript_artifact_root(&artifact, ""),
            &expected.to_string(),
        );
        assert_generated_typescript_artifact_type_checks(&artifact);
    }
}

// ------------------------------------------------------------------------------------------------
// Environment values in generated code
// ------------------------------------------------------------------------------------------------

const ENVIRONMENT_SOURCE: &str = r#"
type Mode = light | dark
type Size = { width:int height:int }
environment locale: string = "en-US"
environment colorMode: Mode = light
environment size: Size = <Size width=10 height=20 />
environment label: string = { env.locale + "!" }
let theme: env.Update = <env.Update locale="de-DE" />
provide env.size.width = 12
component <Badge /> = { <Text value={env.locale} /> }
component <Swatch /> = { <Text value={if env.colorMode == Mode.dark { "night" } else { "day" }} /> }
external component <Text value:string />
let label() = { provide env.locale="fr-FR" { env.locale } }
let shout() = { provide env.locale="fr-FR" { env.label } }
let size() = { provide env.size.height=5 { env.size } }
let mode() = { env.colorMode }
let wrapped() = { provide env.colorMode=dark { <Badge env.locale="it-IT" /> } }
let bundle() = { theme }
"#;

/// What the IR runtime gives for `function` under the root values `roots`, as JSON.
fn ir_environment_result(function: &str, roots: &[(&str, serde_json::Value)]) -> Value {
    let program = crate::ir_runtime_tests::program(ENVIRONMENT_SOURCE);
    let environment = nx_ir_runtime::Environment::root(roots.iter().map(|(name, value)| {
        (
            *name,
            nx_value::NxValue::from_json_str(&value.to_string()).expect("root value"),
        )
    }));
    let options = nx_ir_runtime::RuntimeOptions {
        environment,
        ..nx_ir_runtime::RuntimeOptions::default()
    };
    let value = program
        .evaluate_function(function, &[], &options)
        .unwrap_or_else(|error| panic!("{function}: {error}"));
    serde_json::from_str(&value.to_json_string().expect("json")).expect("json value")
}

#[test]
fn a_generated_function_reads_a_provided_value() {
    let artifact = artifact_from_source(ENVIRONMENT_SOURCE);
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        "console.log(JSON.stringify([m.label(), m.shout(), m.size(), m.mode(), m.wrapped(), m.bundle()]));",
    );
    let actual: Value = serde_json::from_str(&output).expect("json output");
    let expected = Value::Array(
        ["label", "shout", "size", "mode", "wrapped", "bundle"]
            .iter()
            .map(|function| ir_environment_result(function, &[]))
            .collect(),
    );
    assert_eq!(actual, expected);
    assert_eq!(actual[0], "fr-FR");
    assert_eq!(
        actual[2],
        serde_json::json!({ "$type": "Size", "width": 12, "height": 5 })
    );
}

#[test]
fn a_generated_component_reads_a_root_value_as_the_ir_runtime_does() {
    let artifact = artifact_from_source(ENVIRONMENT_SOURCE);
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const dark = m.nxEnvironment({ colorMode: "dark" });
           const swatch = m.SwatchSchema.initializeJson({}, { environment: dark }).rendered;
           const mode = m.nxWithEnvironment(dark, () => m.mode());
           const wrapped = m.wrapped();
           const badge = m.BadgeSchema.evaluateJson(wrapped, undefined, { environment: m.nxEnvironment().enter(wrapped) });
           // A `$env` entry with a path is checked against the field it names, as the runtimes check it.
           const size = wrapped.$env.find((entry) => entry.value.endsWith("::colorMode")).value.replace("::colorMode", "::size");
           const sized = (path, to) => m.nxEnvironment().enter({ $type: "Badge", $env: [{ value: size, path, to }] });
           const narrow = m.nxWithEnvironment(sized(["width"], 3), () => m.size());
           const errors = [];
           for (const run of [
             () => m.nxWithEnvironment(m.nxEnvironment({ colourMode: "dark" }), () => m.mode()),
             () => m.nxWithEnvironment(m.nxEnvironment({ colorMode: "dim" }), () => m.mode()),
             () => m.nxEnvironment().enter({ $type: "Badge", $env: 5 }),
             () => m.nxWithEnvironment(sized(["width"], "wide"), () => m.size()),
             () => m.nxWithEnvironment(sized(["depth"], 3), () => m.size()),
           ]) {
             try { run(); errors.push("none"); } catch (error) { errors.push(error.diagnostics[0].code); }
           }
           console.log(JSON.stringify({ swatch, mode, badge, narrow, errors }));"#,
    );
    let actual: Value = serde_json::from_str(&output).expect("json output");
    assert_eq!(
        actual["swatch"],
        serde_json::json!({ "$type": "Text", "value": "night" })
    );
    assert_eq!(
        actual["mode"],
        ir_environment_result("mode", &[("colorMode", serde_json::json!("dark"))])
    );
    // The descriptor's `$env` is what `enter` reads, so the child renders in it.
    assert_eq!(
        actual["badge"],
        serde_json::json!({ "$type": "Text", "value": "it-IT" })
    );
    assert_eq!(
        actual["errors"],
        serde_json::json!([
            "nx-ir-environment-name",
            "invalid-enum",
            "nx-ir-boundary-type",
            "invalid-field",
            "nx-ir-environment"
        ])
    );
    assert_eq!(
        actual["narrow"],
        serde_json::json!({ "$type": "Size", "width": 3, "height": 5 })
    );
}

#[test]
fn generated_environment_typescript_type_checks() {
    assert_generated_typescript_artifact_type_checks(&artifact_from_source(ENVIRONMENT_SOURCE));
}

/// Spec: "A read of an imported value", through an alias, and "A later override applies on an
/// earlier one", in generated JavaScript.
#[test]
fn a_read_through_an_alias_and_stacked_overrides_run_in_generated_code() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/design.nx",
                "export type Size = { width:int height:int }\nexport environment space: int = 4\nexport environment size: Size = <Size width=10 height=20 />",
            ),
            (
                "app/main.nx",
                "import \"./design.nx\" as design\nlet gap() = { env.space }\nlet sized() = { provide env.size=<design.Size width=1 height=2 /> env.size.width=9 { \"\" + env.size.width + \",\" + env.size.height } }",
            ),
        ],
        "app/main.nx",
    );
    let output = execute_generated_js_program_module_script(
        &artifact,
        r#"console.log(JSON.stringify([m.gap(), m.sized()]));"#,
    );
    assert_eq!(output, r#"[4,"9,2"]"#);
}

/// Spec: "An unknown and an ambiguous read": the error names both modules.
#[test]
fn an_ambiguous_read_names_both_modules() {
    let modules = [
        ("a.nx", "export environment colorMode: string = \"light\""),
        ("b.nx", "export environment colorMode: string = \"dark\""),
        (
            "app.nx",
            "import \"./a.nx\"\nimport \"./b.nx\"\nlet root() = { env.colorMode }",
        ),
    ]
    .iter()
    .map(|(identity, source)| NxWorkspaceModule::from_source(*identity, *source).expect("module"))
    .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let diagnostics =
        build_workspace_program_artifact(&workspace, "app.nx", &ProgramBuildContext::empty())
            .expect_err("the read is ambiguous");
    let ambiguous = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("ambiguous-environment-value"))
        .unwrap_or_else(|| panic!("{diagnostics:?}"));
    assert!(
        ambiguous.message.contains("a.nx") && ambiguous.message.contains("b.nx"),
        "{}",
        ambiguous.message
    );
}

#[test]
fn a_program_module_takes_the_entry_modules_provides() {
    let artifact = artifact_from_workspace(
        &[
            (
                "app/design.nx",
                "export environment space: int = 4\nexport environment radius: int = 2",
            ),
            (
                "app/main.nx",
                "import \"./design.nx\"\nprovide env.space = 8\nlet sizes() = { \"\" + env.space + \",\" + env.radius }",
            ),
        ],
        "app/main.nx",
    );
    let output = execute_generated_js_program_module_script(
        &artifact,
        r#"import("__NX_RUNTIME_URL__").then((runtime) => {
             const rooted = runtime.nxWithEnvironment(runtime.nxEnvironment({ radius: 3 }), () => m.sizes());
             console.log(JSON.stringify([m.sizes(), rooted]));
           });"#,
    );
    assert_eq!(output, r#"["8,2","8,3"]"#);
}

fn codegen_error_codes(artifact: &ProgramArtifact) -> Vec<String> {
    match build_codegen_program(artifact) {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.code().map(str::to_string))
            .collect(),
    }
}

#[test]
fn a_default_that_reads_itself_is_an_environment_cycle() {
    let artifact = artifact_from_source(
        "environment a: int = { env.b + 1 }
environment b: int = { env.a + 1 }
environment c: int = { twice() }
let twice(): int = { env.c * 2 }
environment d: int = 4
provide env.d = { env.d + 1 }
let root() = { env.d }",
    );
    let error = build_codegen_program(&artifact).expect_err("cycles are refused");
    let messages = error
        .diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().unwrap_or_default().to_string(),
                diagnostic.message().to_string(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(messages.len(), 3, "{messages:?}");
    assert!(messages.iter().all(|(code, _)| code == "environment-cycle"));
    assert!(messages[0].1.contains("'a'") && messages[0].1.contains("'b'"));
    assert!(messages[2].1.contains("'twice'"));
    // A provide that reads the value it sets sees the sources after it, and is no cycle.
    let artifact = artifact_from_source(
        "environment d: int = 4\nprovide env.d = { env.d + 1 }\nlet root() = { env.d }",
    );
    assert_eq!(codegen_error_codes(&artifact), Vec::<String>::new());
}

#[test]
fn an_override_that_reads_a_value_whose_default_reads_it_is_an_environment_cycle() {
    // `b`'s default reads `a`, so an override of `a` that reads `b` reaches `a` again.
    for body in [
        "let root() = { provide env.a={env.b} { env.a } }",
        "let root() = { <Card env.a={env.b} /> }",
        "let theme: env.Update = <env.Update a={env.b} />\nlet root() = { provide env with theme { env.a } }",
        "provide env.a = { env.b }\nlet root() = { env.a }",
        "provide env with { a={env.b} }\nlet root() = { env.b }",
        "let theme: env.Update = <env.Update />\nprovide env with theme with { a={env.b} }\nlet root() = { env.b }",
    ] {
        let artifact = artifact_from_source(&format!(
            "environment a: int = 1\nenvironment b: int = {{ env.a + 1 }}\ncomponent <Card /> = {{ <span a={{env.a}} /> }}\n{body}"
        ));
        assert_eq!(
            codegen_error_codes(&artifact),
            vec!["environment-cycle".to_string()],
            "{body}"
        );
    }
    // An override that reads only the value it sets sees the sources outside it.
    let artifact = artifact_from_source(
        "environment a: int = 1\nlet root() = { provide env.a={env.a + 1} { env.a } }",
    );
    assert_eq!(codegen_error_codes(&artifact), Vec::<String>::new());
}

#[test]
fn a_provide_in_an_imported_module_is_refused() {
    let modules = [
        (
            "theme.nx",
            "export environment space: int = 4\nprovide env.space = 8",
        ),
        (
            "app.nx",
            "import \"./theme.nx\"\nlet root() = { env.space }",
        ),
    ]
    .iter()
    .map(|(identity, source)| NxWorkspaceModule::from_source(*identity, *source).expect("module"))
    .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let diagnostics =
        build_workspace_program_artifact(&workspace, "app.nx", &ProgramBuildContext::empty())
            .expect_err("the provide is refused");
    let refused = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("provide-outside-main-module"))
        .unwrap_or_else(|| panic!("{diagnostics:?}"));
    assert_eq!(refused.labels[0].file, "theme.nx");
    // The module nothing imports may hold them.
    let modules = [(
        "theme.nx",
        "export environment space: int = 4\nprovide env.space = 8\nlet root() = { env.space }",
    )]
    .iter()
    .map(|(identity, source)| NxWorkspaceModule::from_source(*identity, *source).expect("module"))
    .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    build_workspace_program_artifact(&workspace, "theme.nx", &ProgramBuildContext::empty())
        .expect("a main module's provide is allowed");
}

/// The stripped image of a one-module program, explained, without the fingerprint, which hashes
/// the source text.
fn explained_stripped_image(source: &str) -> String {
    let codegen = build_codegen_program(&artifact_from_source(source)).expect("codegen program");
    let artifacts = nx_codegen::build_nx_ir_artifacts(
        &codegen,
        &nx_codegen::NxIrEmitOptions {
            modules: Some(vec!["main.nx".to_string()]),
            debug: false,
        },
    )
    .expect("artifacts");
    nx_ir::explain_nx_ir(&artifacts[0])
        .expect("explain")
        .lines()
        .filter(|line| !line.contains("fingerprint"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_with_emits_the_image_of_its_apply_or_merge_form() {
    const TYPES: &str = "type Address = { city:string zip?:string }\n\
                         type User = { name:string address:Address }\n\
                         let ada(): User = { <User name=\"Ada\" address=<Address city=\"London\" /> /> }\n";
    for (with, written) in [
        (
            "let f() = { ada() with { name=\"Kai\" } }",
            "let f() = { apply(ada(), <User.Update name=\"Kai\" />) }",
        ),
        (
            "let f() = { ada() with <User.Update name=\"Kai\" /> }",
            "let f() = { apply(ada(), <User.Update name=\"Kai\" />) }",
        ),
        (
            "let f(p: User.Update) = { p with { name=\"Kai\" } }",
            "let f(p: User.Update) = { merge(p, <User.Update name=\"Kai\" />) }",
        ),
    ] {
        assert_eq!(
            explained_stripped_image(&format!("{TYPES}{with}")),
            explained_stripped_image(&format!("{TYPES}{written}")),
            "{with}"
        );
    }
}

#[test]
fn generated_typescript_with_values_computed_at_each_read_type_checks() {
    let artifact = artifact_from_source(
        r#"
environment space: int = 4
environment gap: int = 0
type Insets = { top:int bottom:int }
let tv: int = { env.space * 3 }
let doubled: int = { tv * 2 }
let insets: Insets = <Insets top={env.space} bottom={tv} />
let plain: int = { 7 }
let named(): int = { provide env.gap={tv} { provide env.space=1 { env.gap } } }
let direct(): int = { tv + doubled + plain + insets.top }
"#,
    );
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m0_main.ts");
    assert!(
        module.contains("const tv = nxValueThunk((): number => ("),
        "{}",
        module
    );
    assert!(module.contains("const plain: number = 7;"), "{}", module);
    assert!(module.contains("tv() + doubled()"), "{}", module);
    assert_generated_typescript_artifact_type_checks(&artifact);
}

// ------------------------------------------------------------------------------------------------
// Derived results reused within one call in generated code
// ------------------------------------------------------------------------------------------------

/// Runs `script_body` over generated JavaScript with the program as `m` and the generated helpers
/// as `rt`, whose test-only evaluation counter it can read.
fn execute_generated_javascript_with_helpers(
    artifact: &ProgramArtifact,
    script_body: &str,
) -> String {
    let output = emit_program(artifact, &CodegenOptions::javascript()).expect("js output");
    let dir = TempDir::new().expect("temp dir");
    fs::write(dir.path().join("package.json"), r#"{ "type": "module" }"#).expect("package file");
    for file in output.files {
        fs::write(dir.path().join(file.relative_path), file.content).expect("generated file");
    }
    let url = |file: &str| format!("file://{}", dir.path().join(file).display());
    let script = format!(
        "Promise.all([import({:?}), import({:?})]).then(([m, rt]) => {{ {} }});",
        url("index.js"),
        url("nx-runtime.js"),
        script_body
    );
    let output = node_command()
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .output()
        .expect("node execution");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

const REUSE_SOURCE: &str = r#"
type Mode = light | dark
type Colors = { accent:string surface:string }
environment colorMode: Mode = light
environment color: Colors = {
  if env.colorMode == Mode.dark { <Colors accent="navy" surface="black" /> }
  else { <Colors accent="blue" surface="white" /> }
}
environment space: int = 4
let tv: int = { env.space * 3 }
let both(): string+ = { env.color.accent env.color.surface }
let darkAccent(): string = { provide env.colorMode=dark { env.color.accent } }
let darkBoth(): string+ = { env.color.accent darkAccent() }
let inner(): int = { provide env.space=1 { tv } }
let pair(): int+ = { tv inner() }
let thrice(): int+ = { tv tv tv }
"#;

/// What the IR runtime gives for `function` of [`REUSE_SOURCE`], as JSON.
fn ir_reuse_result(function: &str) -> Value {
    let program = crate::ir_runtime_tests::program(REUSE_SOURCE);
    let value = program
        .evaluate_function(function, &[], &nx_ir_runtime::RuntimeOptions::default())
        .unwrap_or_else(|error| panic!("{function}: {error}"));
    serde_json::from_str(&value.to_json_string().expect("json")).expect("json value")
}

#[test]
fn generated_code_evaluates_a_default_once_in_one_environment() {
    let artifact = artifact_from_source(REUSE_SOURCE);
    let output = execute_generated_javascript_with_helpers(
        &artifact,
        r#"const counted = (name) => {
             rt.nxCountEvaluations();
             const value = m.nxWithEnvironment(undefined, () => m[name]());
             return { value, evaluations: rt.nxEvaluationCount() };
           };
           const before = rt.nxEvaluationCount();
           console.log(JSON.stringify({
             before: before === undefined ? "off" : before,
             both: counted("both"),
             darkBoth: counted("darkBoth"),
             pair: counted("pair"),
             thrice: counted("thrice"),
             again: counted("thrice"),
           }));"#,
    );
    let actual: Value = serde_json::from_str(&output).expect("json output");
    // The counter is off until a test turns it on.
    assert_eq!(actual["before"], "off");
    // `color`'s default and `colorMode`'s, which it reads, each once.
    assert_eq!(actual["both"]["evaluations"], 2);
    assert_eq!(actual["both"]["value"], ir_reuse_result("both"));
    // A new override of `colorMode` evaluates `color`'s default again; `colorMode` is then the
    // override's, so its default is not evaluated a second time.
    assert_eq!(actual["darkBoth"]["evaluations"], 3);
    assert_eq!(actual["darkBoth"]["value"], ir_reuse_result("darkBoth"));
    assert_eq!(
        actual["darkBoth"]["value"],
        serde_json::json!(["blue", "navy"])
    );
    // A value thunk follows a new override of what it reads.
    assert_eq!(actual["pair"]["value"], serde_json::json!([12, 3]));
    assert_eq!(actual["pair"]["value"], ir_reuse_result("pair"));
    assert_eq!(actual["pair"]["evaluations"], 3);
    // `tv` and `space`'s default once, however often `tv` is read; and again in the next call,
    // since a result is not kept from one call to the next.
    assert_eq!(actual["thrice"]["evaluations"], 2);
    assert_eq!(actual["again"]["evaluations"], 2);
    assert_eq!(actual["thrice"]["value"], ir_reuse_result("thrice"));
}

const PLACED_MARKUP_SOURCE: &str = r#"
external component <Panel content children?:object+ />

environment surface: string = "light"

component <Box content body:object+ /> = { provide env.surface="box" { <Panel>{body}</Panel> } }

let unrendered() = { <Box><b tone={env.surface} /></Box> }

let inDark(piece: object) = { provide env.surface="dark" { <Panel>{piece}</Panel> } }

let placed() = { inDark(<b tone={env.surface} />) }
"#;

#[test]
fn generated_markup_is_placed_and_refuses_to_serialize_naming_its_holder() {
    let artifact = artifact_from_source(PLACED_MARKUP_SOURCE);
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"let message = "none";
           try { JSON.stringify(m.unrendered()); } catch (error) { message = error.message; }
           console.log(JSON.stringify({ placed: m.placed(), message }));"#,
    );
    let actual: Value = serde_json::from_str(&output).expect("json output");
    assert_eq!(
        actual["placed"],
        serde_json::json!({ "$type": "Panel", "children": [{ "$type": "b", "tone": "dark" }] })
    );
    let message = actual["message"].as_str().expect("message");
    assert!(
        message.contains("'body'") && message.contains("'Box'"),
        "{message}"
    );
}

#[test]
fn generated_markup_typescript_type_checks() {
    assert_generated_typescript_artifact_type_checks(&artifact_from_source(PLACED_MARKUP_SOURCE));
}

const RENDERED_MARKUP_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
component <Box content body:object+ /> = { provide env.surface="box" { <Panel>{body}</Panel> } }
component <Keeper /> = {
  state { seed:object = <b tone={env.surface} /> given?:object }
  <Panel>
    {provide env.surface="later" { <Panel>{seed}</Panel> }}
    {provide env.surface="later" { <Panel>{given}</Panel> }}
  </Panel>
}
let unrendered() = { <Box><b tone={env.surface} /></Box> }
let boxed(tone: string) = { <Box><b tone={env.surface} size={tone} /></Box> }
"#;

/// Review RF33: a render function places its output, as an entrypoint does, so the content a
/// host hands `Box` reads `Box`'s provide; and state holds no formula, so a default's markup and
/// the markup a host's state holds are settled where the state starts and where it is read.
#[test]
fn generated_render_functions_place_markup_and_state_is_settled() {
    let artifact = artifact_from_source(RENDERED_MARKUP_SOURCE);
    let output = execute_generated_javascript_artifact_script(
        &artifact,
        r#"const body = m.unrendered().body;
           const { state } = m.KeeperSchema.initializeJson({});
           console.log(JSON.stringify({
             box: m.BoxSchema.evaluateJson({ body }),
             seed: state.seed,
             keeper: m.KeeperSchema.evaluateJson({}, { seed: state.seed, given: body }),
           }));"#,
    );
    let actual: Value = serde_json::from_str(&output).expect("json output");
    let b = |tone: &str| serde_json::json!({ "$type": "b", "tone": tone });
    assert_eq!(
        actual["box"],
        serde_json::json!({ "$type": "Panel", "children": [b("box")] })
    );
    assert_eq!(actual["seed"], b("light"));
    assert_eq!(
        actual["keeper"],
        serde_json::json!({ "$type": "Panel", "children": [
            { "$type": "Panel", "children": [b("light")] },
            { "$type": "Panel", "children": [b("light")] },
        ] })
    );
}

#[test]
fn generated_rendered_markup_typescript_type_checks() {
    assert_generated_typescript_artifact_type_checks(&artifact_from_source(RENDERED_MARKUP_SOURCE));
}

/// A signature can have a type that the module doesn't import, now that values and functions have
/// inferred types across files.
#[test]
fn generated_typescript_imports_an_inferred_type_from_where_it_is_declared() {
    let a = "export type Palette = { red: int }\n\
             export type Shape = | circle { r: int } | square { side: int } | none\n\
             export type Pair = { T:type first: T second: T }\n\
             export abstract component <Base />\n\
             export external component <Leaf extends Base label: string />\n\
             export let palette = <Palette red={1} />\n\
             export let shape = <Shape.circle r={1} />\n\
             export let nothing = {Shape.none}\n\
             export let pair = <Pair T=Palette first={palette} second={palette} />\n\
             export let leaf() = <Leaf label=\"a\" />\n";
    let main = "import { palette, shape, nothing, pair, leaf } from \"./a.nx\"\n\
                export let get() = { palette }\n\
                export let round() = { shape }\n\
                export let none() = { nothing }\n\
                export let both() = { pair }\n\
                export let many() = { palette palette }\n\
                export let view() = { leaf() }\n\
                export let half = { palette.red / 2 }\n";
    let artifact = artifact_from_workspace(&[("a.nx", a), ("main.nx", main)], "main.nx");
    let module = generated_file(&artifact, CodegenTarget::TypeScript, "m1_main.ts");
    assert!(module.contains("import type { Palette as "), "{module}");
    assert_generated_typescript_artifact_type_checks(&artifact);

    // Every one of those names may mean something else in the module.
    let taken = format!(
        "{main}type Palette = {{ other: string }}\n\
         type Shape = | circle {{ other: string }} | square {{ other: string }}\n\
         type Pair = {{ other: string }}\n\
         external component <Leaf other: string />\n\
         export let mine(): Palette = <Palette other=\"x\" />\n"
    );
    let artifact = artifact_from_workspace(&[("a.nx", a), ("main.nx", &taken)], "main.nx");
    assert_eq!(
        generated_file(&artifact, CodegenTarget::TypeScript, "m1_main.ts")
            .lines()
            .filter(|line| line.starts_with("export function get"))
            .collect::<Vec<_>>(),
        module
            .lines()
            .filter(|line| line.starts_with("export function get"))
            .collect::<Vec<_>>()
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// A generated `const` can't be read above its line, so what a value reads comes before it.
#[test]
fn a_generated_value_can_read_what_is_declared_below_it() {
    let source = "let card = <Card width={size} title={heading()} />\n\
                  let mode = {Mode.dark}\n\
                  let theme = <env.Update shade={mode} />\n\
                  let dot = <Dot r={size} />\n\
                  let size = 12\n\
                  let heading() = { \"Size \" + unit }\n\
                  let unit = { twice(size) }\n\
                  let twice(n: int): int = { n * 2 }\n\
                  external component <Dot r: int />\n\
                  environment shade: Mode = light\n\
                  type Card = { width: int title: string }\n\
                  type Mode = light | dark\n\
                  let shaded() = { provide env with theme { env.shade } }\n\
                  type Read = { card: Card mode: Mode shaded: Mode dot: Dot }\n\
                  let root() = <Read card={card} mode={mode} shaded={shaded()} dot={dot} />\n";
    let artifact = artifact_from_source(source);
    let expected = concat!(
        r#"{"$type":"Read","card":{"$type":"Card","width":12,"title":"Size 24"},"#,
        r#""mode":"dark","shaded":"dark","dot":{"$type":"Dot","r":12}}"#
    );
    assert_eq!(execute_generated_javascript_root(source), expected);
    assert_eq!(
        execute_generated_js_program_module_script(
            &artifact,
            "console.log(JSON.stringify(m.root()));"
        ),
        expected
    );
    assert_generated_typescript_artifact_type_checks(&artifact);

    // Declarations that need no move stay in source order.
    let source =
        "let size = 12\nlet width = { size }\ntype Mode = light | dark\nlet root() = { width }\n";
    let module = generated_file(
        &artifact_from_source(source),
        CodegenTarget::JavaScript,
        "m0_main.js",
    );
    let order: Vec<_> = ["const size", "const width", "const Mode", "function root"]
        .iter()
        .map(|declaration| module.find(declaration).expect("the declaration"))
        .collect();
    assert!(order.is_sorted(), "{module}");
}

/// Which of two files that import each other loads first depends on who imports them, so a value
/// that reads the other file is computed when it is read.
#[test]
fn generated_files_that_import_each_other_load_in_either_order() {
    let main = "import \"./b.nx\"\n\
                export let a = { b + 1 }\n\
                export let c = 1\n\
                let above = { a + c }\n\
                export let root() = <Read a={a} above={above} bright={bright} />\n\
                export type Read = { a: int above: int bright: Mode }\n";
    let b = "import \"./main.nx\"\n\
             export type Mode = light | dark\n\
             export let b = { next() }\n\
             export let bright = { Mode.light }\n\
             let next() = { c + 1 }\n";
    let artifact = artifact_from_workspace(&[("main.nx", main), ("b.nx", b)], "main.nx");
    let expected = r#"{"$type":"Read","a":3,"above":4,"bright":"light"}"#;
    let script = "console.log(JSON.stringify(m.root()));";
    for first in ["m0_main.js", "m1_b.js"] {
        let result = execute_generated_javascript_with_transform(&artifact, script, |source| {
            match source.contains("export { root }") {
                true => format!("import \"./{first}\";\n{source}"),
                false => source.to_string(),
            }
        });
        assert_eq!(result, expected, "{first} loads first");
    }
    assert_eq!(
        execute_generated_js_program_module_script(&artifact, script),
        expected
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// TypeScript forgets what a test found of a value that each read computes.
#[test]
fn a_generated_value_computed_at_each_read_type_checks_once_tested() {
    let main = "import \"./b.nx\"\nimport \"./c.nx\" as other\n\
                export let base = 3\n\
                type Box = { padding: float64 = 0  margin: int = 0 }\n\
                environment flag: boolean = true\n\
                let local: Look? = { if env.flag { <Look padding=4 /> } }\n\
                let shape: other.Shape = { if env.flag { other.shape } else { other.Shape.none } }\n\
                export let root(): Box+ = {\n\
                  <Box ...look /> <Box ...theme.look /> <Box ...held /> <Box ...local />\n\
                  <Box padding={ if base > 1 && look? { look.padding } else { 0 } } />\n\
                  <Box padding={ if theme.look? { theme.look.padding } else { 0 } } />\n\
                  <Box padding={ if theme.inner.look? { theme.inner.look.padding } else { 0 } } />\n\
                  <Box padding={ if !look? { 0 } else { look.padding } } />\n\
                  <Box if theme.changes? { ...theme.changes } />\n\
                  <Box padding={ if held.padding? { held.padding } else { 0 } } />\n\
                  <Box padding={ if shape is { circle => shape.r else => 0 } } />\n\
                  <Box padding={ if other.shape is { circle => other.shape.r else => 0 } } />\n\
                  <Box padding={ if other.maybe is { circle => other.maybe.r else => 0 } } />\n\
                }\n";
    let b = "import \"./main.nx\"\n\
             export type Look = { padding: int }\n\
             type Inner = { look?: Look }\n\
             type Theme = { look?: Look  inner: Inner  changes?: Look.Update }\n\
             export let look = { if base > 1 { <Look padding={base} /> } }\n\
             export let held = <Look.Update padding={base} />\n\
             export let theme = <Theme look=<Look padding={base} /> changes={held}\n\
               inner=<Inner look=<Look padding={base} /> /> />\n";
    let c = "import \"./main.nx\"\n\
             export type Shape = | none | circle { r: int }\n\
             export let shape: Shape = <Shape.circle r={base} />\n\
             export let maybe: Shape? = { if base > 1 { shape } }\n";
    let modules = [("main.nx", main), ("b.nx", b), ("c.nx", c)];
    let artifact = artifact_from_workspace(&modules, "main.nx");
    let script = "console.log(m.root().map((box) => box.padding).join());";
    assert_eq!(
        execute_generated_js_program_module_script(&artifact, script),
        "3,3,3,4,3,3,3,3,3,3,3,3,3"
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
}

/// An arm can read the value it matched in another environment, so what it declares again for
/// TypeScript computes it again too.
#[test]
fn an_arm_reads_a_value_computed_at_each_read_again() {
    let source = "environment flag: boolean = true\n\
                  type Shape = | none | circle { r: int } | square { side: int }\n\
                  let shape: Shape = { if env.flag { <Shape.circle r=3 /> } else { <Shape.square side=7 /> } }\n\
                  let again(): Shape = { if shape is {\n\
                    circle => provide env.flag=false { shape } else => Shape.none } }\n\
                  let side(): int = { if again() is { square => 7 else => 0 } }\n\
                  let root(): int = { if shape is { circle => shape.r + side() else => 0 } }\n";
    let artifact = artifact_from_source(source);
    assert_eq!(
        execute_generated_js_program_module_script(&artifact, "console.log(m.root());"),
        "10"
    );
    assert_generated_typescript_artifact_type_checks(&artifact);
    let output = emit_program(&artifact, &CodegenOptions::typescript()).expect("ts output");
    let arms = (output.files.iter()).map(|file| {
        file.content
            .matches("const shape = __nx$read as () =>")
            .count()
    });
    assert_eq!(arms.sum::<usize>(), 2);
}

/// A value may hold a function that reads it back when it is called.
#[test]
fn a_generated_value_that_names_a_function_reading_it_back_is_computed_when_it_is_read() {
    let holds_a_function = "type Menu = { count: int  pick: <function i:int />: int }\n\
                            let menu = <Menu count=2 pick={select} />\n\
                            let select(i: int): int = { total + i }\n\
                            let total: int = { menu.count + 1 }\n\
                            let after = { total }\n\
                            let root(): int = { after }\n";
    let never_calls = "let a: int = { if true { 1 } else { f() } }\n\
                       let f(): int = { b }\n\
                       let b: int = { a + 2 }\n\
                       let root(): int = { b }\n";
    for source in [holds_a_function, never_calls] {
        let artifact = artifact_from_source(source);
        assert_eq!(execute_generated_javascript_root(source), "3");
        assert_eq!(
            execute_generated_js_program_module_script(&artifact, "console.log(m.root());"),
            "3"
        );
    }
    assert_generated_typescript_artifact_type_checks(&artifact_from_source(never_calls));
}
